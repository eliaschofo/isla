//! Lo que cuelga de la pastilla de la música: la ventana de su programa sin el borde ni los botones, con el marco de la casa. Tocar la pastilla de nuevo,
//! o ir a otra ventana, la guarda, y sigue sonando. Guardada vuelve a ser una ventana entera: si se la abre por otro lado, sale como siempre.
//! Cómo es se dice en `musica.colgar`: lo que se ve (`ancho` y `alto`), el borde que no se ve (`costado`) y la tira de los botones (`arriba`).
use crate::barra::*;
use crate::config::config;
use crate::*;
use std::sync::atomic::{AtomicU32, Ordering};
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;

const REDONDA: f32 = 20.;
/// Con la PC cargada hay programas que tardan más de un minuto en abrir.
const ABRE: u32 = 180_000;
/// Cuánto más allá del borde de la pantalla se la acomoda.
const LEJOS: i32 = 100;
/// Lo que tarda en destaparse.
const DESTAPA: u32 = 240;

fn medida(cual: &str) -> f32 {
    config("musica.colgar").en(cual).num().unwrap_or(0.) as f32
}
pub fn hay() -> bool {
    medida("ancho") > 0. && !musica::siempre().is_empty()
}

#[derive(Default)]
pub struct Colgada {
    pub ventana: isize,
    pub puesta: bool,
    /// Lo que se ve de ella, en nuestros puntos de la pantalla.
    donde: Marco,
    con_foco: bool,
    desde: u64,
    retoque: u64,
    /// Cuándo quedó en su lugar; cero, todavía viene. Y qué ventana estaba adelante al pedirla.
    llego: u64,
    era: isize,
    /// Hasta cuándo se espera que abra, y si se la pidió entera.
    espera: u64,
    grande: bool,
}
impl Colgada {
    pub fn abriendo(&self) -> bool {
        ahora() < self.espera
    }
    pub fn a_la_vista(&self) -> bool {
        self.ventana != 0 && unsafe { IsWindowVisible(hw(self.ventana)) }.as_bool()
    }
    /// Está abierto, aunque su ventana no se vea, o por abrir.
    pub fn abierta(&self) -> bool {
        self.abriendo() || unsafe { IsWindow(Some(hw(self.ventana))) }.as_bool()
    }
    /// Su ventana, se vea o no.
    pub fn buscar(&mut self) -> bool {
        if hay() && (self.ventana == 0 || !unsafe { IsWindow(Some(hw(self.ventana))) }.as_bool()) {
            self.ventana = 0;
            sistema::cada_ventana(|h| {
                if es_suya(h) && !sistema::titulo(h).is_empty() {
                    self.ventana = h.0 as isize;
                }
                self.ventana == 0
            });
        }
        self.ventana != 0
    }
}
fn es_suya(h: HWND) -> bool {
    let suelta = unsafe { GetWindow(h, GW_OWNER) }.is_err();
    suelta && sistema::id_de_programa(sistema::pid(h)).eq_ignore_ascii_case(musica::siempre())
}

static PEDIDO: AtomicU32 = AtomicU32::new(0);
static HECHO: AtomicU32 = AtomicU32::new(0);
/// Lo que se le pide a esa ventana va de a uno, aparte y esperando a que conteste: si no, lo que se le dejó dicho se cruza con lo que viene después. Vale el último pedido, y el
/// que quedó viejo se corta entre un paso y el otro: con la PC cargada cada uno lleva segundos.
fn en_orden(f: impl FnOnce(&dyn Fn() -> bool) + Send + 'static) {
    static FILA: Fila = Fila::nueva("colgada");
    let mio = PEDIDO.fetch_add(1, Ordering::AcqRel) + 1;
    FILA.pedir(move || {
        let vale = || PEDIDO.load(Ordering::Acquire) == mio;
        if vale() {
            f(&vale)
        }
        HECHO.store(mio, Ordering::Release);
    });
}
/// Todavía está con lo último que se le pidió.
fn en_eso() -> bool {
    HECHO.load(Ordering::Acquire) != PEDIDO.load(Ordering::Acquire)
}
/// Lo que Windows le agrega alrededor: el borde, una raya fina, la sombra que va con las puntas redondas y ese fondo que toma del escritorio. Nada de eso respeta el recorte y
/// asomaría por arriba como un techo, así que colgada va pelada. Suelta vuelve a tener lo que había pedido.
unsafe fn pedir(h: HWND, que: DWMWINDOWATTRIBUTE, v: u32) {
    _ = unsafe { DwmSetWindowAttribute(h, que, (&raw const v).cast(), 4) };
}
unsafe fn vestida(h: HWND, si: bool) {
    static TRAIA: [(DWMWINDOWATTRIBUTE, u32, AtomicU32); 2] = [
        (DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_NONE.0 as u32, AtomicU32::new(DWMSBT_AUTO.0 as u32)),
        (DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND.0 as u32, AtomicU32::new(DWMWCP_DEFAULT.0 as u32)),
    ];
    unsafe {
        pedir(h, DWMWA_NCRENDERING_POLICY, if si { DWMNCRP_USEWINDOWSTYLE } else { DWMNCRP_DISABLED }.0 as u32);
        pedir(h, DWMWA_BORDER_COLOR, if si { DWMWA_COLOR_DEFAULT } else { DWMWA_COLOR_NONE });
        for (que, sin, tenia) in &TRAIA {
            let mut v = *sin;
            if !si && DwmGetWindowAttribute(h, *que, (&raw mut v).cast(), 4).is_ok() && v != *sin {
                tenia.store(v, Ordering::Relaxed);
            }
            pedir(h, *que, if si { tenia.load(Ordering::Relaxed) } else { *sin });
        }
    }
}
/// Entera, como la hizo su programa.
unsafe fn entera(h: HWND, ya: bool) {
    unsafe {
        vestida(h, true);
        SetWindowRgn(h, None, ya);
    }
}
/// Ni agrandada ni en la barra.
unsafe fn normal(h: HWND) {
    unsafe {
        if IsZoomed(h).as_bool() || IsIconic(h).as_bool() {
            _ = ShowWindow(h, SW_RESTORE);
        }
    }
}
impl Isla {
    /// Tocar la pastilla la muestra; tocarla de nuevo la guarda. Cerrado, su ícono salta a la pastilla y el programa se abre ahí mismo.
    pub fn ver_colgada(&mut self, grande: bool) {
        self.guardar_celu(false); // cuelga una cosa por vez
        self.c.grande = grande;
        if !self.c.buscar() {
            self.c.espera = ahora() + ABRE as u64;
            aparte(|| _ = sistema::abrir(&format!("{}{}", ventanas::TIENDA, musica::siempre()), ""));
            self.dentro_de(ABRE + 500, |_| musica::elegir());
            musica::elegir();
            self.esperar_colgada();
        } else if grande {
            self.soltar_colgada();
        } else if self.c.puesta && if self.c.llego == 0 { ahora() - self.c.desde > 600 } else { sistema::adelante().0 as isize == self.c.ventana } {
            self.guardar_colgada();
        } else if !self.c.puesta || self.c.llego != 0 {
            self.colgar();
        }
        self.ensuciar(BARRA);
    }
    /// Su ventana existe un rato antes de que su programa la muestre: se la deja acomodada desde ahí, así sale recortada desde el primer cuadro.
    fn esperar_colgada(&mut self) {
        if self.c.abriendo() {
            if self.c.buscar() && !self.c.grande && !self.c.puesta {
                self.c.donde = self.su_marco();
                let (en_su_lugar, recortada) = self.como_quedo();
                if !(en_su_lugar && recortada) && !en_eso() && ahora() - self.c.retoque >= 350 {
                    self.acomodar_colgada(false);
                }
            }
            self.dentro_de(100, |i| i.esperar_colgada());
        }
    }
    /// Apareció una ventana: puede ser la que se estaba esperando.
    pub fn nacio_la_colgada(&mut self, h: isize) {
        if self.c.abriendo() && es_suya(hw(h)) {
            (self.c.espera, self.c.ventana) = (0, h);
            if self.c.grande { self.soltar_colgada() } else { self.colgar() }
        } else if es_suya(hw(h)) {
            self.c.buscar(); // la abrieron por otro lado: si después la esconden, sigue abierta
        }
    }

    /// Dónde va, arriba de la pastilla.
    fn su_marco(&self) -> Marco {
        let (w, h) = self.pantalla();
        let (an, al) = (medida("ancho"), medida("alto").min(h - 2. * ENTRE - MUELLE - 24.));
        let x = (self.percha() - an / 2.).min(w - an - 14.).max(14.).round();
        Marco::nuevo(x, h - 2. * ENTRE - MUELLE - 3. - al, an, al)
    }
    /// Para las fotos: el marco solo.
    pub fn ensayar_colgada(&mut self, puesta: bool, llego: u64) {
        (self.c.puesta, self.c.donde, self.c.llego) = (puesta, self.su_marco(), llego);
    }
    fn colgar(&mut self) {
        self.c.donde = self.su_marco();
        let ya = ahora();
        (self.c.puesta, self.c.con_foco, self.c.desde, self.c.llego, self.c.era) = (true, false, ya, 0, sistema::adelante().0 as isize);
        self.acomodar_colgada(true);
        self.vistas[BARRA].ver(true);
        musica::elegir();
        self.mirar_colgada(ya);
    }
    fn acomodar_colgada(&mut self, mostrar: bool) {
        let (h, d, k) = (self.c.ventana, self.c.donde, self.vistas[BARRA].k);
        let p = |v: f32| (v * k).round() as i32;
        let (costado, arriba, x, y, w, a, r) = (p(medida("costado")), p(medida("arriba")), p(d.x), p(d.y), p(d.w), p(d.h), p(2. * REDONDA));
        self.c.retoque = ahora();
        en_orden(move |vale| unsafe {
            let h = hw(h);
            normal(h);
            vestida(h, false);
            pedir(h, DWMWA_TRANSITIONS_FORCEDISABLED, !mostrar as u32); // al nacer la muestra su programa, sin tapa: que no se vea crecer adentro del marco
            let (x, y, an, al) = (x - costado, y - arriba, w + 2 * costado, a + arriba + costado);
            let mover = |x: i32| _ = SetWindowPos(h, None, x, y, an, al, SWP_NOACTIVATE | SWP_NOZORDER);
            // Primero el tamaño: cuando cambia, Windows le pone un recorte suyo. Si está a la vista, eso le pasa fuera de la pantalla.
            let afuera = IsWindowVisible(h).as_bool() && sistema::lugar(h).is_none_or(|r| (r.left, r.top, r.right - r.left, r.bottom - r.top) != (x, y, an, al));
            mover(if afuera { GetSystemMetrics(SM_XVIRTUALSCREEN) - an - LEJOS } else { x });
            if vale() {
                SetWindowRgn(h, Some(CreateRoundRectRgn(costado, arriba, costado + w + 1, arriba + a + 1, r, r)), true);
            }
            if vale() && afuera {
                mover(x);
            }
            if vale() && mostrar {
                _ = ShowWindow(h, SW_SHOWNA);
            }
        });
    }
    pub fn guardar_colgada(&mut self) {
        if std::mem::take(&mut self.c.puesta) {
            let (h, d, k) = (self.c.ventana, self.c.donde, self.vistas[BARRA].k);
            en_orden(move |vale| unsafe {
                _ = ShowWindow(hw(h), SW_HIDE);
                if vale() {
                    entera(hw(h), false);
                    if sistema::lugar(hw(h)).is_some_and(|r| r.right < GetSystemMetrics(SM_XVIRTUALSCREEN)) {
                        _ = SetWindowPos(hw(h), None, (d.x * k) as i32, (d.y * k) as i32, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER);
                    }
                }
            });
            self.descolgar();
        }
    }
    /// Vuelve a ser una ventana más, en el medio de la pantalla.
    fn soltar_colgada(&mut self) {
        let (h, k, (w, a)) = (self.c.ventana, self.vistas[BARRA].k, pantalla());
        let (an, al) = (((1280. * k) as i32).min(w - 32), ((820. * k) as i32).min(a - 100));
        en_orden(move |_| unsafe {
            entera(hw(h), true);
            normal(hw(h));
            _ = SetWindowPos(hw(h), None, (w - an) / 2, ((a - (70. * k) as i32 - al) / 2).max(16), an, al, SWP_SHOWWINDOW | SWP_NOACTIVATE | SWP_NOZORDER);
        });
        self.c.puesta = false;
        self.descolgar();
        self.al_frente(h, 8);
    }
    /// Ya no hay nada colgado: si la barra está abajo, su ventana se va con ella.
    pub fn descolgar(&mut self) {
        musica::elegir();
        self.dentro_de(160, |i| {
            if !i.b.abierta && !i.algo_cuelga() {
                i.vistas[BARRA].ver(false);
            }
        });
    }
    pub fn algo_cuelga(&self) -> bool {
        self.c.puesta || self.p.viendo
    }

    /// Si está justo donde va, y si está recortada.
    fn como_quedo(&self) -> (bool, bool) {
        let (h, k, d) = (hw(self.c.ventana), self.vistas[BARRA].k, self.c.donde);
        let p = |v: f32| (v * k).round() as i32;
        let (costado, arriba) = (p(medida("costado")), p(medida("arriba")));
        let mut c = RECT::default();
        let recortada = unsafe { GetWindowRgnBox(h, &mut c) }.0 > 1 && (c.left, c.top, c.right, c.bottom) == (costado, arriba, costado + p(d.w), arriba + p(d.h));
        let normal = unsafe { !IsZoomed(h).as_bool() && !IsIconic(h).as_bool() };
        (normal && sistema::lugar(h).is_some_and(|r| (r.left, r.top, r.right - r.left) == (p(d.x) - costado, p(d.y) - arriba, p(d.w) + 2 * costado)), recortada)
    }
    /// Si se fue el foco a otra ventana se guarda; si el programa se movió solo al abrir, se lo corrige.
    fn mirar_colgada(&mut self, desde: u64) {
        if !self.c.puesta || self.c.desde != desde {
            return;
        }
        let (f, h, ya) = (sistema::adelante(), hw(self.c.ventana), ahora());
        if !unsafe { IsWindow(Some(h)) }.as_bool() {
            (self.c.puesta, self.c.ventana) = (false, 0);
            return self.descolgar(); // la cerraron
        }
        self.c.con_foco |= f == h;
        let (en_su_lugar, recortada) = self.como_quedo();
        let en_su_lugar = en_su_lugar && unsafe { IsWindowVisible(h) }.as_bool();
        let ajena = !f.is_invalid() && f != h && !self.en_la_isla(f) && sistema::pid(f) != sistema::pid(h);
        if self.c.llego == 0 {
            // Con la PC cargada puede tardar varios segundos. Si mientras tanto uno se puso con otra cosa, no se le cruza.
            if ajena && f.0 as isize != self.c.era {
                return self.guardar_colgada();
            }
            if en_su_lugar && recortada {
                self.c.llego = ya;
                self.al_frente(self.c.ventana, 8);
                self.ensuciar(BARRA);
                self.dentro_de(DESTAPA, |i| i.ensuciar(BARRA));
            }
        } else if ajena && (self.c.con_foco || ya - self.c.llego >= 3000) {
            return self.guardar_colgada();
        } else if !en_su_lugar && ya - self.c.llego >= 6000 && !en_eso() {
            // Más tarde es que la agrandó o la cerró uno, con el teclado: que siga su camino.
            let h = self.c.ventana;
            en_orden(move |_| unsafe { entera(hw(h), true) });
            self.c.puesta = false;
            return self.descolgar();
        }
        if !(en_su_lugar && recortada) && !en_eso() && ya - self.c.retoque >= 350 {
            self.acomodar_colgada(true);
        }
        self.dentro_de(50, move |i| i.mirar_colgada(desde));
    }
    /// La trae adelante, insistiendo: mientras abre, otro programa puede tomar el teclado.
    pub fn al_frente(&mut self, h: isize, veces: u32) {
        if sistema::adelante().0 as isize == h || !unsafe { IsWindow(Some(hw(h))) }.as_bool() {
            return;
        }
        self.despues.push(Box::new(move || {
            sistema::pedir_turno();
            sistema::traer(hw(h));
        }));
        if veces > 1 {
            self.dentro_de(120, move |i| i.al_frente(h, veces - 1));
        }
    }

    /// Su marco: una tarjeta como las demás con el hueco donde va ella. Pisa un punto del recorte, que Windows hace a los escalones. Mientras viene está tapado.
    pub fn dibujar_colgada(&self, l: &mut Lienzo) {
        if self.c.puesta {
            let m = self.en_la_barra(self.c.donde.con(3.));
            let dentro = Marco::nuevo(4., 4., m.w - 8., m.h - 8.);
            let c = l.tarjeta("colgada", m, REDONDA + 3., |l| {
                l.cosa(Cosa::Hueco(dentro, REDONDA - 1.));
                if self.c.llego == 0 {
                    let tapa = dentro.con(1.); // pisa el filo del hueco, que si no se le ve
                    let c = l.capa("colgada, tapa", tapa, 0., |l| {
                        l.caja(Marco::nuevo(0., 0., tapa.w, tapa.h), REDONDA, FONDO);
                        if let Some(i) = self.icono_de_siempre() {
                            let c = l.capa("colgada, espera", Marco::nuevo((tapa.w - 24.) / 2., (tapa.h - 24.) / 2., 24., 24.), 0., |l| l.foto(Marco::nuevo(0., 0., 24., 24.), 0., i));
                            c.titila = Some(Pulso::Espera);
                        }
                    });
                    c.se_va = Some(ASOMA);
                }
            });
            if self.c.llego != 0 && ahora() - self.c.llego >= DESTAPA as u64 - 20 {
                c.hueco = Some((Marco::nuevo(6., 6., m.w - 12., m.h - 12.), REDONDA - 3.));
            }
            (c.nace, c.se_va) = (Some(ASOMA), Some(ASOMA));
        }
    }
    /// Un lugar de la pantalla, contado desde la esquina de la ventana de la barra.
    pub fn en_la_barra(&self, m: Marco) -> Marco {
        let (w, h) = self.pantalla();
        m.corrido((ANCHO - w) / 2., ALTO - h)
    }
}
