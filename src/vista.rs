//! Una ventana sin marco hecha de capas. Compara lo que hay con lo que tiene que haber y le toca a la placa sólo lo que cambió.
use crate::lienzo::*;
use crate::placa::*;
use crate::util::*;
use std::collections::HashMap;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

struct Puesta {
    z: Pieza,
    firma: u64,
    m: Marco,
    opacidad: f32,
    escala: f32,
    recorta: bool,
    se_va: Option<Gesto>,
    titila: Option<Pulso>,
    /// La pantalla que muestra, y de qué tamaño.
    pantalla: Option<(u64, f32, f32)>,
}
/// Lo que ya no está pero todavía se ve, con todo lo que tenía adentro.
struct Ida {
    clave: Clave,
    x: Puesta,
    padre: Option<Clave>,
    hasta: u64,
    /// Por dónde se la vio, en puntos de la ventana.
    ve: Marco,
}
/// Lo que tarda en borrarse lo que se fue, y en verse lo que llega.
const SE_VA: f32 = 110.;
const LLEGA: f32 = 130.;

pub struct Vista {
    pub h: HWND,
    /// Cuántos puntos de la pantalla hay por cada uno de los nuestros.
    pub k: f32,
    /// Dónde está en la pantalla, en puntos de la pantalla.
    pub r: RECT,
    pub capas: Vec<Capa>,
    escena: Option<Escena>,
    puestas: HashMap<Clave, Puesta>,
    orden: Vec<(Clave, Option<Clave>)>,
    yendose: Vec<Ida>,
    /// Lo que se toca, cada pedazo con su hueco.
    region: Vec<(RECT, Option<(RECT, i32)>)>,
    pub visible: bool,
}

/// La de la pantalla principal, que es donde vive la isla.
pub fn escala() -> f32 {
    let (mut x, mut y) = (96, 96);
    _ = unsafe { GetDpiForMonitor(MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY), MDT_EFFECTIVE_DPI, &mut x, &mut y) };
    x as f32 / 96.
}
pub fn pantalla() -> (i32, i32) {
    unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}

impl Vista {
    /// `escribe`: es de las que reciben el teclado. Las otras se tocan sin sacarle el foco a lo que uno está usando.
    pub fn nueva(p: &Placa, nombre: &str, escribe: bool) -> Result<Vista> {
        unsafe {
            let yo = GetModuleHandleW(None)?;
            let clase = w!("Isla");
            let c = WNDCLASSW { lpfnWndProc: Some(crate::proc), hInstance: yo.into(), lpszClassName: clase, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() };
            RegisterClassW(&c); // la segunda vez dice que ya está, y está bien
            let mut estilo = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
            if !escribe {
                estilo |= WS_EX_NOACTIVATE;
            }
            let t = wide(nombre);
            let h = CreateWindowExW(estilo, clase, pcw(&t), WS_POPUP, 0, 0, 1, 1, None, None, Some(yo.into()), None)?;
            SetWindowLongPtrW(h, GWLP_USERDATA, 1); // ésta tiene qué contar
            Ok(Vista { h, k: escala(), r: RECT::default(), capas: vec![], escena: Some(p.escena(h)?), puestas: HashMap::new(), orden: vec![], yendose: vec![], region: vec![], visible: false })
        }
    }

    /// Lo próximo que se muestre se dibuja entero.
    fn olvidar(&mut self) {
        self.puestas.clear();
        self.yendose.clear();
        self.orden.clear();
    }
    /// La placa se cayó. Todas las ventanas sueltan lo suyo antes de tomar otra: Windows no deja que una tenga dos.
    pub fn soltar(&mut self) {
        self.olvidar();
        self.escena = None;
    }

    /// En puntos de la pantalla. Con otra escala, lo dibujado ya no sirve.
    pub fn ubicar(&mut self, p: &Placa, r: RECT) {
        let k = escala();
        if k != self.k {
            self.k = k;
            self.olvidar();
            _ = self.escena.as_ref().map(|e| e.vaciar(p));
        }
        if r != self.r {
            self.r = r;
            _ = paso("ubicar", || unsafe { SetWindowPos(self.h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOREDRAW) });
        }
    }

    pub fn ver(&mut self, si: bool) {
        if si != self.visible {
            self.visible = si;
            let que = if si { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW };
            _ = paso("ver", || unsafe { SetWindowPos(self.h, Some(HWND_TOPMOST), 0, 0, 0, 0, que | SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER) });
        }
    }
    /// Otra ventana de las que van siempre arriba pudo haberla tapado.
    pub fn arriba(&self) {
        if self.visible {
            _ = paso("arriba", || unsafe { SetWindowPos(self.h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER) });
        }
    }

    /// Dice si pudo: con la placa recién caída puede que haya que probar de nuevo.
    pub fn mostrar(&mut self, p: &Placa, capas: Vec<Capa>) -> bool {
        if self.escena.is_none() {
            self.escena = p.escena(self.h).inspect_err(|e| anotar(format!("una ventana quedó sin placa: {e}"))).ok();
        }
        let Some(escena) = &self.escena else { return false };
        let ya = ahora();
        let se_fueron = self.yendose.len();
        self.yendose.retain(|x| x.hasta > ya);
        let orden: Vec<_> = capas.iter().map(|c| (c.clave, c.padre.map(|i| capas[i].clave))).collect();
        let rearmar = orden != self.orden || se_fueron != self.yendose.len();
        if rearmar {
            escena.vaciar(p);
            self.puestas.values().chain(self.yendose.iter().map(|x| &x.x)).for_each(|x| x.z.vaciar(p));
            // Lo que se va se lleva lo que tiene adentro. Van en orden: primero la que contiene.
            let se_van: Vec<(Clave, Option<Clave>, Marco)> = (0..self.orden.len()).filter(|i| !orden.iter().any(|o| o.0 == self.orden[*i].0)).map(|i| (self.orden[i].0, self.orden[i].1, self.visto(i, true, true))).collect();
            let hasta = ya + SE_VA as u64;
            for (clave, padre, ve) in se_van {
                let Some(mut x) = self.puestas.remove(&clave).filter(|_| self.visible && !p.quieta.get()) else { continue };
                let con_ella = self.yendose.iter().any(|d| Some(d.clave) == padre && d.hasta == hasta);
                match x.se_va.filter(|_| !con_ella) {
                    Some(g) => {
                        let (a, b) = (x.z.x.a + g.x * self.k, x.z.y.a + g.y * self.k);
                        x.z.mover_x(p, a, RESORTE);
                        x.z.mover_y(p, b, RESORTE);
                        if g.escala != 1. {
                            x.z.agrandar(p, x.escala * g.escala, (x.m.w * self.k / 2., x.m.h * self.k / 2.), RESORTE);
                        }
                        x.z.fundir(p, x.opacidad * g.opacidad, Forma::Recta(SE_VA));
                    }
                    None if !con_ella => continue,
                    None => {}
                }
                self.yendose.push(Ida { clave, x, padre, hasta, ve });
            }
        }
        for c in &capas {
            let nueva = !self.puestas.contains_key(&c.clave);
            if nueva {
                let Ok(z) = p.pieza() else { return false };
                self.puestas.insert(c.clave, Puesta { z, firma: 0, m: Marco::default(), opacidad: 1., escala: 1., recorta: false, se_va: None, titila: None, pantalla: None });
            }
            let mut x = self.puestas.remove(&c.clave).unwrap();
            if rearmar {
                match c.padre {
                    Some(j) => x.z.colgar(p, &self.puestas[&capas[j].clave].z),
                    None => escena.sumar(p, &x.z),
                }
            }
            let firma = c.firma();
            if c.cosas.is_empty() && x.firma != 0 {
                x.z.borrar(p); // tenía algo y ya no
                x.firma = 0;
            }
            if !c.cosas.is_empty() && (firma != x.firma || c.m.w != x.m.w || c.m.h != x.m.h) {
                let k = self.k;
                let (w, h) = (((c.m.w + 2. * c.aire) * k).ceil() as u32, ((c.m.h + 2. * c.aire) * k).ceil() as u32);
                if let Err(e) = x.z.dibujar(p, w, h, |dc, base| pintar(p, dc, base, k, c.aire, &c.cosas)) {
                    anotar(format!("no se pudo dibujar {:?}: {e}", c.clave));
                }
                x.firma = firma;
            }
            // El cero de adentro de una capa está corrido por el aire que se le dejó a su sombra.
            let suyo = c.padre.map_or(0., |j| capas[j].aire);
            let (a, b) = (((c.m.x - c.aire + suyo) * self.k).round(), ((c.m.y - c.aire + suyo) * self.k).round());
            let centro = ((c.aire + c.centro.0) * self.k, (c.aire + c.centro.1) * self.k);
            if nueva {
                let g = c.nace.filter(|_| self.visible).unwrap_or(Gesto { opacidad: 1., ..ASOMA });
                x.z.mover_x(p, a + g.x * self.k, Forma::Ya);
                x.z.mover_y(p, b + g.y * self.k, Forma::Ya);
                x.z.fundir(p, c.opacidad * g.opacidad, Forma::Ya);
                if g.escala * c.escala != 1. {
                    x.z.agrandar(p, g.escala * c.escala, centro, Forma::Ya);
                }
            }
            let (como_x, como_y) = if nueva { (RESORTE, RESORTE) } else { c.mueve };
            if x.z.x.a != a {
                x.z.mover_x(p, a, como_x);
            }
            if x.z.y.a != b {
                x.z.mover_y(p, b, como_y);
            }
            if x.z.escala.a != c.escala {
                x.z.agrandar(p, c.escala, centro, como_y);
            }
            if x.z.opacidad.a != c.opacidad {
                x.z.fundir(p, c.opacidad, Forma::Recta(LLEGA));
            }
            if c.recorta != x.recorta || c.recorta && (c.m.w, c.m.h) != (x.m.w, x.m.h) {
                x.z.recortar(p, c.recorta.then(|| (Marco::nuevo(0., 0., (c.m.w * self.k).round(), (c.m.h * self.k).round()), c.redonda * self.k)));
                x.recorta = c.recorta;
            }
            if c.titila != x.titila {
                x.z.latir(p, c.titila);
            }
            let pantalla = c.pantalla.as_ref().map(|s| (s.id, (c.m.w * self.k).round() / s.w as f32, (c.m.h * self.k).round() / s.h as f32));
            if pantalla != x.pantalla {
                x.z.mostrar(p, c.pantalla.as_ref().zip(pantalla).map(|(s, (_, a, b))| (&s.cadena, a, b)));
                x.pantalla = pantalla;
            }
            (x.m, x.opacidad, x.escala, x.se_va, x.titila) = (c.m, c.opacidad, c.escala, c.se_va, c.titila);
            self.puestas.insert(c.clave, x);
        }
        if rearmar {
            for d in &self.yendose {
                let suya = |c: Clave| self.yendose.iter().find(|o| o.clave == c && o.hasta == d.hasta).map(|o| &o.x).or_else(|| self.puestas.get(&c));
                match d.padre {
                    None => escena.sumar(p, &d.x.z),
                    Some(c) => _ = suya(c).map(|o| d.x.z.colgar(p, &o.z)),
                }
            }
        }
        self.capas = capas;
        self.orden = orden;
        self.ajustar_region();
        p.mandar();
        true
    }

    /// Los milisegundos que faltan para que todo esté en su lugar.
    pub fn falta(&self) -> f32 {
        self.puestas.values().map(|x| x.z.falta()).chain(self.yendose.iter().map(|_| SE_VA)).fold(0., f32::max)
    }

    /// Dónde está el cero de adentro de esa capa, en puntos de la ventana. Con `ya`, ahora mismo, aunque se esté moviendo; si no, donde va a quedar.
    fn origen(&self, i: usize, ya: bool) -> (f32, f32) {
        let c = &self.capas[i];
        let (px, py, suyo) = c.padre.map_or((0., 0., 0.), |j| {
            let (x, y) = self.origen(j, ya);
            (x, y, self.capas[j].aire)
        });
        let Some(x) = self.puestas.get(&c.clave) else { return (px, py) };
        let (a, b) = if ya { (x.z.x.ahora(), x.z.y.ahora()) } else { (x.z.x.a, x.z.y.a) };
        (px + a + (c.aire - suyo) * self.k, py + b + (c.aire - suyo) * self.k)
    }

    /// Lo que se ve de esa capa, en puntos de la ventana.
    fn visto(&self, i: usize, ya: bool, con_aire: bool) -> Marco {
        let c = &self.capas[i];
        let (x, y) = self.origen(i, ya);
        let mut m = Marco::nuevo(x, y, c.m.w * self.k, c.m.h * self.k);
        if con_aire && c.aire > 0. {
            // Hasta donde la sombra se nota. Más allá es lo de atrás, y un clic ahí es para lo de atrás.
            m = Marco::nuevo(m.x - 12. * self.k, m.y - 8. * self.k, m.w + 24. * self.k, m.h + 24. * self.k);
        }
        let mut de = c.padre;
        while let Some(j) = de {
            if self.capas[j].recorta {
                m = m.cruce(&self.visto(j, ya, false));
                break;
            }
            de = self.capas[j].padre;
        }
        m
    }

    /// Se ve algo de ella: ni ella ni las que la contienen están apagadas. Con `ya`, también si todavía se está fundiendo.
    fn se_ve(&self, i: usize, ya: bool) -> bool {
        let c = &self.capas[i];
        (c.opacidad > 0. || ya && self.puestas.get(&c.clave).is_some_and(|x| x.z.opacidad.falta() > 0.)) && c.padre.is_none_or(|j| self.se_ve(j, ya))
    }

    /// El lugar de una capa en la pantalla, donde está o donde va a quedar.
    pub fn donde(&self, clave: impl Into<Clave>) -> Option<Marco> {
        let clave = clave.into();
        let i = self.capas.iter().position(|c| c.clave == clave)?;
        Some(self.visto(i, false, false).corrido(self.r.left as f32, self.r.top as f32))
    }

    /// El botón que hay en ese punto de la ventana, y dónde está el punto adentro de su capa, en puntos nuestros. Se toca lo que se ve ahora mismo (`ya`);
    /// apuntar es a lo que va a quedar ahí cuando termine de moverse.
    pub fn en(&self, x: f32, y: f32, ya: bool) -> Option<(&Boton, f32, f32)> {
        for (i, c) in self.capas.iter().enumerate().rev() {
            if c.cosas.is_empty() && c.botones.is_empty() || !self.visto(i, ya, false).tiene(x, y) || !self.se_ve(i, false) {
                continue;
            }
            let (ox, oy) = self.origen(i, ya);
            let (a, b) = ((x - ox) / self.k, (y - oy) / self.k);
            if let Some(t) = c.botones.iter().rev().find(|t| t.m.tiene(a, b)) {
                return Some((t, a, b));
            }
            if c.maciza {
                return None;
            }
        }
        None
    }
    /// La capa más alta que hay en ese punto, para saber cuál corre la rueda.
    pub fn capas_en(&self, x: f32, y: f32) -> impl Iterator<Item = &Capa> {
        self.capas.iter().enumerate().rev().filter(move |(i, _)| self.visto(*i, true, false).tiene(x, y) && self.se_ve(*i, false)).map(|(_, c)| c)
    }

    /// Todo lo que se toca, con su lugar en la pantalla.
    pub fn botones(&self) -> Vec<(Marco, Boton)> {
        let mut v = vec![];
        for (i, c) in self.capas.iter().enumerate().filter(|(i, c)| !c.botones.is_empty() && self.se_ve(*i, false)) {
            let (ox, oy) = self.origen(i, false);
            let ve = self.visto(i, false, false);
            for b in &c.botones {
                let m = Marco::nuevo(ox + b.m.x * self.k, oy + b.m.y * self.k, b.m.w * self.k, b.m.h * self.k).cruce(&ve);
                if m.w > 0. && m.h > 0. {
                    v.push((m.corrido(self.r.left as f32, self.r.top as f32), b.clone()));
                }
            }
        }
        v
    }

    /// Todo lo que está escrito, con su lugar en la pantalla.
    pub fn textos(&self) -> Vec<(Marco, String)> {
        let mut v = vec![];
        for (i, c) in self.capas.iter().enumerate().filter(|(i, c)| !c.cosas.is_empty() && self.se_ve(*i, false)) {
            let ((ox, oy), ve) = (self.origen(i, false), self.visto(i, false, false));
            for t in &c.cosas {
                if let Cosa::Texto(x, y, t, _) = t
                    && !t.dice.is_empty()
                {
                    let m = Marco::nuevo(ox + x * self.k, oy + y * self.k, t.w * self.k, t.h * self.k).cruce(&ve);
                    let x = (m.corrido(self.r.left as f32, self.r.top as f32), t.dice.clone());
                    if m.w > 0. && m.h > 0. && !v.contains(&x) {
                        v.push(x); // lo que aparece de a poco está dibujado dos veces en el mismo lugar
                    }
                }
            }
        }
        v
    }

    /// El clic pasa de largo por donde no hay nada. La región también corta lo que se ve, así que va con la sombra, y mientras algo se mueve cubre todo el viaje.
    fn ajustar_region(&mut self) {
        let mut r: Vec<(RECT, Option<(RECT, i32)>)> = vec![];
        let van = (0..self.capas.len()).filter(|i| !self.capas[*i].cosas.is_empty() && self.se_ve(*i, true)).map(|i| {
            let hueco = self.capas[i].hueco.map(|(m, radio)| {
                let ((x, y), p) = (self.origen(i, false), |v: f32| (v * self.k).round() as i32);
                let (x, y) = (x.round() as i32 + p(m.x), y.round() as i32 + p(m.y));
                (RECT { left: x, top: y, right: x + p(m.w), bottom: y + p(m.h) }, p(2. * radio))
            });
            (self.visto(i, true, true), self.visto(i, false, true), hueco)
        });
        let se_van = self.yendose.iter().map(|d| (d.ve, d.x.se_va.map_or(d.ve, |g| d.ve.corrido(g.x * self.k, g.y * self.k)), None));
        for (a, b, hueco) in van.chain(se_van) {
            let m = RECT { left: a.x.min(b.x).floor() as i32, top: a.y.min(b.y).floor() as i32, right: a.der().max(b.der()).ceil() as i32, bottom: a.aba().max(b.aba()).ceil() as i32 };
            if m.right > m.left && m.bottom > m.top && !r.iter().any(|(o, h)| h.is_none() && o.left <= m.left && o.top <= m.top && o.right >= m.right && o.bottom >= m.bottom) {
                r.push((m, hueco));
            }
        }
        if r == self.region {
            return;
        }
        unsafe {
            let todo = CreateRectRgn(0, 0, 0, 0);
            for (m, hueco) in &r {
                let x = CreateRectRgnIndirect(m);
                if let Some((o, d)) = hueco {
                    let y = CreateRoundRectRgn(o.left, o.top, o.right + 1, o.bottom + 1, *d, *d);
                    CombineRgn(Some(x), Some(x), Some(y), RGN_DIFF);
                    _ = DeleteObject(y.into());
                }
                CombineRgn(Some(todo), Some(todo), Some(x), RGN_OR);
                _ = DeleteObject(x.into());
            }
            paso("región", || SetWindowRgn(self.h, Some(todo), false));
        }
        self.region = r;
    }

    /// Se terminó de mover: la región vuelve a su tamaño justo y lo que se fue se suelta.
    pub fn asentar(&mut self, p: &Placa) {
        if self.yendose.is_empty() {
            self.ajustar_region();
        } else {
            self.mostrar(p, self.capas.clone());
        }
    }

    /// Lo mismo que se ve, en una imagen de `w` por `h` puntos con el cero en la esquina de la ventana.
    pub fn retratar(&self, p: &Placa, dc: &windows::Win32::Graphics::Direct2D::ID2D1DeviceContext) {
        use windows::Win32::Graphics::Direct2D::*;
        use windows_numerics::Matrix3x2;
        for (i, c) in self.capas.iter().enumerate().filter(|(i, c)| !c.cosas.is_empty() && self.se_ve(*i, false)) {
            let (x, y) = self.origen(i, false);
            let ve = self.visto(i, false, true);
            unsafe {
                let base = Matrix3x2::translation(self.r.left as f32, self.r.top as f32);
                dc.SetTransform(&base);
                dc.PushAxisAlignedClip(&ve.a_d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                pintar(p, dc, &(Matrix3x2::translation(x - c.aire * self.k, y - c.aire * self.k) * base), self.k, c.aire, &c.cosas);
                dc.SetTransform(&base);
                dc.PopAxisAlignedClip();
            }
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::*;
    /// Si la placa se cae, todas las ventanas toman otra. Windows no deja que una tenga dos: la de antes tiene que haberse soltado del todo.
    #[test]
    fn otra_placa() {
        let mut i = Isla::nueva().unwrap();
        for _ in 0..3 {
            i.sucias = (1 << CUANTAS) - 1;
            i.pintar();
            assert!(i.vistas.iter().all(|v| v.escena.is_some()));
            assert!(i.placa.escena(i.vistas[LUPA].h).is_err());
            assert!(i.tomar_otra_placa());
            assert!(i.vistas.iter().all(|v| v.escena.is_none()));
        }
    }
    /// Lo que se escribió no queda abajo de la pista cuando se lo borra.
    #[test]
    fn capa_que_se_vacia() {
        let mut i = Isla::nueva().unwrap();
        for tiene in [true, false, true] {
            let mut l = i.lienzo(LUPA);
            l.capa("letras", Marco::nuevo(0., 0., 20., 20.), 0., |l| {
                if tiene {
                    l.caja(Marco::nuevo(0., 0., 20., 20.), 0., TEXTO);
                }
            });
            assert!(i.vistas[LUPA].mostrar(&i.placa, l.capas));
            assert_eq!(i.vistas[LUPA].puestas[&"letras".into()].z.dibujada(), tiene);
        }
    }
}
