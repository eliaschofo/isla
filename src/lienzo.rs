//! El lienzo donde cada parte cuenta cómo se ve. No dibuja: anota. Con lo anotado se sabe si algo cambió (y si no, la placa ni se entera),
//! qué botón hay abajo del mouse y qué le contesta la ventana a un lector de pantalla. Se cuenta todo de nuevo cada vez: nada queda viejo.
use crate::Que;
use crate::letras::*;
use crate::placa::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::Hasher;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::core::Interface;
use windows_numerics::{Matrix3x2, Vector2};

/// Una imagen: cuatro bytes por punto (azul, verde, rojo, alfa), con el color ya multiplicado por el alfa. Se arma en cualquier hilo.
pub struct Foto {
    pub id: u64,
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}
impl Foto {
    pub fn nueva(w: u32, h: u32, px: Vec<u8>) -> Arc<Foto> {
        static CUANTAS: AtomicU64 = AtomicU64::new(1);
        Arc::new(Foto { id: CUANTAS.fetch_add(1, Ordering::Relaxed), w, h, px })
    }
    /// De acá, todo lo alto y esto de ancho.
    pub fn pedazo(&self, x: u32, w: u32) -> Arc<Foto> {
        let (de, a) = (x as usize * 4, (x + w) as usize * 4);
        Foto::nueva(w, self.h, self.px.chunks_exact(self.w as usize * 4).flat_map(|r| &r[de..a]).copied().collect())
    }
}

#[derive(Clone)]
pub enum Cosa {
    Sombra(Marco, f32),
    Caja(Marco, f32, Tinta),
    /// Una línea de este ancho, por adentro del marco.
    Borde(Marco, f32, Tinta, f32),
    Texto(f32, f32, Rc<Hecha>, Tinta),
    /// Lo que va atrás de un texto que flota: él mismo en tres vueltas a su alrededor, cada una más lejos y más suave. Corre lo que haya abajo sin una sombra grande.
    Halo(f32, f32, Rc<Hecha>, Tinta),
    /// Atrás de un renglón que flota: una mancha sin borde.
    Niebla(Marco, Tinta),
    /// La foto llena el marco y lo que sobra se recorta.
    Foto(Marco, f32, Arc<Foto>, f32),
    /// Va de un color al otro, de arriba abajo: cada uno con su lugar, de 0 a 1.
    Velo(Marco, Vec<(f32, Tinta)>),
    /// De acá hasta que se suelta, sólo se ve lo que cae adentro de este marco, con las puntas así de redondas.
    Recorte(Marco, f32),
    /// De acá hasta que se suelta, lo de adentro del marco se ve más o menos según qué tan cerca esté de un punto o del otro: cada paso con su lugar y cuánto se ve.
    Mascara(Marco, [(f32, f32); 2], Vec<(f32, f32)>),
    Suelta,
    /// Una línea que pasa por estos puntos.
    Trazo(Vec<(f32, f32)>, Tinta, f32),
    /// Un dibujo hecho de líneas, escrito como en un SVG: dónde va su cero, cuánto se agranda, su color y lo gruesa que es la línea.
    Camino(&'static str, (f32, f32), f32, Tinta, f32),
    /// Una línea suave que en las puntas se desvanece, trazada tres veces: lo ancho que es todo, y el grosor y el color de cada una.
    Hilo(Vec<(f32, f32)>, f32, [(f32, Tinta); 3]),
    /// Un agujero: por ahí se ve lo de atrás.
    Hueco(Marco, f32),
}
impl Cosa {
    fn firma(&self, h: &mut Firma) {
        let mut m = |m: &Marco| [m.x, m.y, m.w, m.h].map(|v| h.write_u32(v.to_bits()));
        match self {
            Cosa::Sombra(a, r) => (m(a), h.write_u32(r.to_bits()), h.write_u8(1)).2,
            Cosa::Caja(a, r, t) => (m(a), h.write_u32(r.to_bits()), h.write_u32(t.0), h.write_u8(2)).3,
            Cosa::Borde(a, r, t, g) => (m(a), h.write_u32(r.to_bits()), h.write_u32(t.0), h.write_u32(g.to_bits()), h.write_u8(3)).4,
            Cosa::Texto(x, y, s, t) => (h.write_u32(x.to_bits()), h.write_u32(y.to_bits()), h.write_u64(s.firma), h.write_u32(t.0), h.write_u8(4)).4,
            Cosa::Halo(x, y, s, t) => (h.write_u32(x.to_bits()), h.write_u32(y.to_bits()), h.write_u64(s.firma), h.write_u32(t.0), h.write_u8(14)).4,
            Cosa::Niebla(a, t) => (m(a), h.write_u32(t.0), h.write_u8(15)).2,
            Cosa::Foto(a, r, f, al) => (m(a), h.write_u32(r.to_bits()), h.write_u64(f.id), h.write_u32(al.to_bits()), h.write_u8(5)).4,
            Cosa::Velo(a, v) => (m(a), v.iter().for_each(|p| (h.write_u32(p.0.to_bits()), h.write_u32(p.1.0)).1), h.write_u8(6)).2,
            Cosa::Recorte(a, r) => (m(a), h.write_u32(r.to_bits()), h.write_u8(7)).2,
            Cosa::Suelta => h.write_u8(8),
            Cosa::Trazo(v, t, g) => (v.iter().for_each(|p| (h.write_u32(p.0.to_bits()), h.write_u32(p.1.to_bits())).1), h.write_u32(t.0), h.write_u32(g.to_bits()), h.write_u8(9)).3,
            Cosa::Hueco(a, r) => (m(a), h.write_u32(r.to_bits()), h.write_u8(10)).2,
            Cosa::Mascara(a, p, v) => (m(a), p.iter().chain(v).for_each(|p| (h.write_u32(p.0.to_bits()), h.write_u32(p.1.to_bits())).1), h.write_u8(11)).2,
            Cosa::Camino(s, p, e, t, g) => (h.write(s.as_bytes()), [p.0, p.1, *e, *g].iter().for_each(|v| h.write_u32(v.to_bits())), h.write_u32(t.0), h.write_u8(12)).3,
            Cosa::Hilo(v, w, t) => (v.iter().for_each(|p| (h.write_u32(p.0.to_bits()), h.write_u32(p.1.to_bits())).1), h.write_u32(w.to_bits()), t.iter().for_each(|x| (h.write_u32(x.0.to_bits()), h.write_u32(x.1.0)).1), h.write_u8(13)).3,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Papel {
    Boton,
    /// Se arrastra de punta a punta: lleva lo que vale, de cero a cien.
    Corredera(i32),
    /// Donde se escribe.
    Campo,
    /// Un botón que se vuelve campo al tocarlo.
    Renglon,
}

#[derive(Clone)]
pub struct Boton {
    pub m: Marco,
    pub que: Que,
    pub nombre: String,
    pub papel: Papel,
}

/// Cómo se llama una capa. Con el mismo nombre en el dibujo siguiente, es la misma.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct Clave(pub &'static str, pub u64);
impl From<&'static str> for Clave {
    fn from(s: &'static str) -> Clave {
        Clave(s, 0)
    }
}
impl From<(&'static str, u64)> for Clave {
    fn from(s: (&'static str, u64)) -> Clave {
        Clave(s.0, s.1)
    }
}

/// Desde dónde viene algo cuando aparece, o hacia dónde se va: corrido, achicado, transparente.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Gesto {
    pub x: f32,
    pub y: f32,
    pub escala: f32,
    pub opacidad: f32,
}
/// Aparece donde va, de a poco.
pub const ASOMA: Gesto = Gesto { x: 0., y: 0., escala: 1., opacidad: 0. };
/// Brota: un poco más chico y más abajo.
pub const BROTA: Gesto = Gesto { x: 0., y: 10., escala: 0.94, opacidad: 0. };

/// Algo que se mueve entero, sin volver a dibujarse. Lo que tiene adentro va con ella.
#[derive(Clone)]
pub struct Capa {
    pub clave: Clave,
    pub padre: Option<usize>,
    /// Dónde está, contando desde la que la contiene.
    pub m: Marco,
    /// Lo que se le deja alrededor para la sombra.
    pub aire: f32,
    pub cosas: Vec<Cosa>,
    pub botones: Vec<Boton>,
    /// Lo que se sale de ella no se ve, y con las puntas así de redondas.
    pub recorta: bool,
    pub redonda: f32,
    /// Lo que muestra lo dibuja otro.
    pub pantalla: Option<Pantalla>,
    /// Tapa lo de atrás: un clic en su fondo no lo atraviesa.
    pub maciza: bool,
    /// Por acá sí: abajo hay una ventana de otro programa.
    pub hueco: Option<(Marco, f32)>,
    /// Cómo va a su lugar si cambió, a lo ancho y a lo alto.
    pub mueve: (Forma, Forma),
    pub nace: Option<Gesto>,
    pub se_va: Option<Gesto>,
    pub opacidad: f32,
    /// Su tamaño, alrededor de `centro`, que se cuenta desde su esquina.
    pub escala: f32,
    pub centro: (f32, f32),
    pub titila: Option<Pulso>,
}
impl Capa {
    pub fn firma(&self) -> u64 {
        let mut h = Firma::default();
        self.cosas.iter().for_each(|c| c.firma(&mut h));
        h.finish()
    }
}

/// La sombra se ve hasta acá: 18 de desenfoque y 4 de caída.
pub const AIRE: f32 = 22.;

/// Los valores que se dibujan de nuevo en cada cuadro mientras cambian.
pub type Movidas = Rc<RefCell<HashMap<Clave, (Valor, bool)>>>;

pub struct Lienzo {
    pub letras: Rc<Letras>,
    pub capas: Vec<Capa>,
    abiertas: Vec<usize>,
    /// Lo que tiene el mouse encima.
    pub encima: Option<Que>,
    /// Lo que está apretado.
    pub aprieta: Option<Que>,
    movidas: Movidas,
    /// Algo no llegó: hay que dibujar otro cuadro.
    pub sigue: bool,
    quieta: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Al {
    Izq,
    Medio,
    Der,
}

impl Lienzo {
    pub fn nuevo(letras: &Rc<Letras>, movidas: &Movidas, encima: Option<Que>, quieta: bool) -> Lienzo {
        Lienzo { letras: letras.clone(), capas: vec![], abiertas: vec![], encima, aprieta: None, movidas: movidas.clone(), sigue: false, quieta }
    }

    /// Otro lienzo de la misma ventana, para dibujar lo que va atrás sabiendo ya dónde quedó lo de adelante. Se junta con `debajo`.
    pub fn otro(&self) -> Lienzo {
        Lienzo { letras: self.letras.clone(), capas: vec![], abiertas: vec![], encima: self.encima.clone(), aprieta: self.aprieta.clone(), movidas: self.movidas.clone(), sigue: false, quieta: self.quieta }
    }
    pub fn debajo(&mut self, o: Lienzo) {
        let n = o.capas.len();
        self.capas.iter_mut().for_each(|c| c.padre = c.padre.map(|i| i + n));
        self.capas.splice(0..0, o.capas);
        self.sigue |= o.sigue;
    }
    /// Dónde quedó ese botón, contando desde la esquina de la ventana.
    pub fn lugar(&self, que: &Que) -> Option<Marco> {
        let (i, b) = self.capas.iter().enumerate().find_map(|(i, c)| Some((i, c.botones.iter().find(|b| b.que == *que)?)))?;
        Some(self.en_ventana(i, b.m))
    }
    pub fn lugar_de(&self, clave: impl Into<Clave>) -> Option<Marco> {
        let clave = clave.into();
        let i = self.capas.iter().position(|c| c.clave == clave)?;
        Some(self.en_ventana(i, Marco::nuevo(0., 0., self.capas[i].m.w, self.capas[i].m.h)))
    }
    fn en_ventana(&self, i: usize, m: Marco) -> Marco {
        let m = m.corrido(self.capas[i].m.x, self.capas[i].m.y);
        self.capas[i].padre.map_or(m, |j| self.en_ventana(j, m))
    }

    /// Lo que vale ahora algo que va hacia `a`. La primera vez ya está ahí.
    pub fn va(&mut self, clave: impl Into<Clave>, a: f32, forma: Forma) -> f32 {
        self.va_desde(clave, a, a, forma)
    }
    /// Lo mismo, pero la primera vez sale de `de`.
    pub fn va_desde(&mut self, clave: impl Into<Clave>, de: f32, a: f32, forma: Forma) -> f32 {
        let clave = clave.into();
        let mut m = self.movidas.borrow_mut();
        let v = m.entry(clave).or_insert((Valor::quieto(de), true));
        v.1 = true;
        if v.0.a != a {
            v.0 = v.0.hacia(a, if self.quieta { Forma::Ya } else { forma }, 0.1);
        }
        self.sigue |= v.0.falta() > 0.;
        v.0.ahora()
    }

    /// Una capa nueva, adentro de la que esté abierta. En `f` el cero es su esquina. Devuelve cuál es, por si hay que decirle algo más.
    pub fn capa(&mut self, clave: impl Into<Clave>, m: Marco, aire: f32, f: impl FnOnce(&mut Self)) -> &mut Capa {
        let i = self.capas.len();
        self.capas.push(Capa { clave: clave.into(), padre: self.abiertas.last().copied(), m, aire, cosas: vec![], botones: vec![], recorta: false, redonda: 0., pantalla: None, maciza: false, hueco: None, mueve: (Forma::Ya, Forma::Ya), nace: None, se_va: None, opacidad: 1., escala: 1., centro: (m.w / 2., m.h / 2.), titila: None });
        self.abiertas.push(i);
        f(self);
        self.abiertas.pop();
        &mut self.capas[i]
    }

    /// Dibuja algo antes de saber cuánto va a medir la tarjeta donde va. Se lo pone ahí con `pegar`.
    pub fn suelto(&mut self, f: impl FnOnce(&mut Self)) -> Capa {
        self.capa("", Marco::default(), 0., f);
        self.capas.pop().unwrap()
    }
    pub fn pegar(&mut self, c: Capa) {
        let i = *self.abiertas.last().expect("no hay ninguna capa abierta");
        self.capas[i].cosas.extend(c.cosas);
        self.capas[i].botones.extend(c.botones);
    }

    /// Una caja suelta: su sombra, su fondo y su línea. La línea deja ver lo de atrás, por eso el fondo no llega hasta ella.
    pub fn tarjeta(&mut self, clave: impl Into<Clave>, m: Marco, radio: f32, f: impl FnOnce(&mut Self)) -> &mut Capa {
        self.tarjeta_en(clave, m, radio, crate::FONDO, f)
    }
    pub fn tarjeta_en(&mut self, clave: impl Into<Clave>, m: Marco, radio: f32, fondo: Tinta, f: impl FnOnce(&mut Self)) -> &mut Capa {
        let c = self.capa(clave, m, AIRE, |l| {
            let m = Marco::nuevo(0., 0., m.w, m.h);
            l.cosa(Cosa::Sombra(m, radio));
            l.caja(m.con(-1.), radio - 1., fondo);
            f(l);
            l.borde(m, radio, crate::BORDE);
        });
        c.maciza = true;
        c
    }

    pub fn cosa(&mut self, c: Cosa) {
        let i = *self.abiertas.last().expect("no hay ninguna capa abierta");
        self.capas[i].cosas.push(c);
    }
    pub fn caja(&mut self, m: Marco, radio: f32, t: Tinta) {
        if t.0 >> 24 > 0 && m.w > 0. && m.h > 0. {
            self.cosa(Cosa::Caja(m, radio, t));
        }
    }
    pub fn borde(&mut self, m: Marco, radio: f32, t: Tinta) {
        self.cosa(Cosa::Borde(m, radio, t, 1.));
    }
    /// De un color al otro, de arriba abajo.
    pub fn velo(&mut self, m: Marco, a: Tinta, b: Tinta) {
        self.cosa(Cosa::Velo(m, vec![(0., a), (1., b)]));
    }
    pub fn foto(&mut self, m: Marco, radio: f32, f: &Arc<Foto>) {
        self.cosa(Cosa::Foto(m, radio, f.clone(), 1.));
    }
    pub fn recortado(&mut self, m: Marco, radio: f32, f: impl FnOnce(&mut Self)) {
        self.cosa(Cosa::Recorte(m, radio));
        f(self);
        self.cosa(Cosa::Suelta);
    }

    /// Cuánto ocupa de ancho.
    pub fn mide(&self, s: &str, l: Letra) -> f32 {
        self.letras.armar(s, l, f32::MAX, 1).w
    }
    /// El alto de un renglón de estas letras.
    pub fn alto(&self, l: Letra) -> f32 {
        self.letras.armar("X", l, f32::MAX, 1).h
    }

    /// Desde esa esquina, sin tope. Devuelve dónde termina.
    pub fn texto(&mut self, x: f32, y: f32, s: &str, l: Letra, t: Tinta) -> f32 {
        let h = self.letras.armar(s, l, f32::MAX, 1);
        let w = h.w;
        self.cosa(Cosa::Texto(x, y, h, t));
        x + w
    }
    /// En el medio de alto; de ancho, donde diga. Lo que no entra termina en puntos suspensivos.
    pub fn texto_en(&mut self, m: Marco, s: &str, l: Letra, t: Tinta, al: Al) {
        if s.is_empty() || m.w < 1. {
            return;
        }
        let h = self.letras.armar(s, l, m.w.ceil(), 1);
        let x = match al {
            Al::Izq => m.x,
            Al::Medio => m.x + ((m.w - h.w) / 2.).round(),
            Al::Der => m.der() - h.w,
        };
        let y = apoyo(&m, &h);
        self.cosa(Cosa::Texto(x, y, h, t));
    }
    /// Uno seguido del otro, cada uno con su color, en el mismo renglón. Lo que no entra termina en puntos suspensivos.
    pub fn texto_doble(&mut self, m: Marco, a: (&str, Tinta), b: (&str, Tinta), l: Letra) {
        let w = self.mide(a.0, l).min(m.w);
        self.texto_en(m, a.0, l, a.1, Al::Izq);
        self.texto_en(Marco { x: m.x + w, w: m.w - w, ..m }, b.0, l, b.1, Al::Izq);
    }
    /// En varios renglones. Devuelve lo que ocupó, de ancho y de alto.
    pub fn parrafo(&mut self, x: f32, y: f32, w: f32, s: &str, l: Letra, t: Tinta, renglones: u32) -> (f32, f32) {
        let h = self.letras.armar(s, l, w, renglones);
        let mide = (h.w, h.h);
        self.cosa(Cosa::Texto(x, y, h, t));
        mide
    }
    /// Un ícono de la tipografía de Windows, en el medio del marco.
    pub fn dibujo(&mut self, m: Marco, cual: &str, cuerpo: f32, t: Tinta) {
        self.texto_en(m.con(8.), cual, dibujo(cuerpo), t, Al::Medio);
    }

    /// Un lugar que se toca. Devuelve si el mouse está encima.
    pub fn toca(&mut self, m: Marco, que: Que, nombre: impl Into<String>, papel: Papel) -> bool {
        let si = self.encima.as_ref() == Some(&que);
        let i = *self.abiertas.last().expect("no hay ninguna capa abierta");
        self.capas[i].botones.push(Boton { m, que, nombre: nombre.into(), papel });
        si
    }
    /// Cuánto se ve lo que hay en un botón: apretado, un poco menos.
    pub fn peso(&self, que: &Que) -> f32 {
        if self.aprieta.as_ref() == Some(que) { 0.7 } else { 1. }
    }
    /// Un botón sin fondo propio: se le prende de a poco con el mouse encima.
    pub fn vivo(&mut self, m: Marco, radio: f32, que: Que, nombre: impl Into<String>) -> bool {
        let si = self.toca(m, que.clone(), nombre, Papel::Boton);
        self.prender(m, radio, &que, si);
        si
    }
    pub fn prender(&mut self, m: Marco, radio: f32, que: &Que, si: bool) {
        let v = self.va(("vivo", firma_de(que)), si as u8 as f32, Forma::Recta(if si { 70. } else { 130. }));
        let t = crate::PRENDIDA.al(v * self.peso(que));
        self.caja(m, radio, t);
    }
    /// Un botón con su fondo: uno quieto y otro con el mouse encima.
    pub fn boton(&mut self, m: Marco, radio: f32, que: Que, nombre: impl Into<String>, quieto: Tinta, encima: Tinta) -> bool {
        let si = self.toca(m, que, nombre, Papel::Boton);
        self.caja(m, radio, if si { encima } else { quieto });
        si
    }
}

/// En el medio de alto, con el renglón donde se apoyan las letras en un punto entero: dos cuerpos distintos al lado quedan a la par.
pub fn apoyo(m: &Marco, h: &Hecha) -> f32 {
    (m.y + (m.h - h.h) / 2. + h.pie).round() - h.pie
}

/// Pasa lo anotado al lienzo de verdad. `base` lo ubica en la superficie y lo agranda si la pantalla lo pide.
pub fn pintar(p: &Placa, dc: &ID2D1DeviceContext, base: &Matrix3x2, k: f32, aire: f32, cosas: &[Cosa]) {
    let base = Matrix3x2::translation(aire, aire) * Matrix3x2::scale(k, k) * *base;
    let tinta = |t: Tinta| {
        unsafe { p.pincel.SetColor(&t.a_d2d()) };
        &p.pincel
    };
    let redonda = |m: &Marco, r: f32| D2D1_ROUNDED_RECT { rect: m.a_d2d(), radiusX: r, radiusY: r };
    let mut recortes = vec![];
    unsafe {
        dc.SetTransform(&base);
        for c in cosas {
            match c {
                Cosa::Sombra(m, r) => {
                    if let Ok(s) = p.sombra(*r, k) {
                        nueve(dc, &s, &m.corrido(0., 4.), DESENFOQUE, *r, 1.);
                    }
                }
                Cosa::Niebla(m, t) => {
                    if let Ok(s) = p.niebla(*t, k) {
                        nueve(dc, &s, m, NIEBLA, 0., (t.0 >> 24) as f32 / 255.);
                    }
                }
                Cosa::Caja(m, 0., t) => dc.FillRectangle(&m.a_d2d(), tinta(*t)),
                Cosa::Caja(m, r, t) => dc.FillRoundedRectangle(&redonda(m, r.min(m.w / 2.).min(m.h / 2.)), tinta(*t)),
                Cosa::Borde(m, r, t, g) => dc.DrawRoundedRectangle(&redonda(&m.con(-g / 2.), (r.min(m.w / 2.).min(m.h / 2.) - g / 2.).max(0.)), tinta(*t), *g, None),
                Cosa::Texto(x, y, h, t) => dc.DrawTextLayout(Vector2 { x: *x, y: *y }, &h.puesta, tinta(*t), D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT),
                Cosa::Halo(x, y, h, t) => {
                    for (r, a) in [(1., 0.5), (2., 0.35), (4., 0.15)] {
                        for i in 0..8 {
                            let (s, c) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                            dc.DrawTextLayout(Vector2 { x: x + r * c, y: y + r * s }, &h.puesta, tinta(t.al(a)), D2D1_DRAW_TEXT_OPTIONS_NONE);
                        }
                    }
                }
                Cosa::Foto(m, r, f, a) => {
                    let Some(b) = p.subida(f) else { continue };
                    let (w, h) = (f.w as f32, f.h as f32);
                    let e = (m.w / w).max(m.h / h);
                    let (sx, sy) = ((w - m.w / e) / 2., (h - m.h / e) / 2.);
                    if *r <= 0. {
                        let de = Marco::nuevo(sx, sy, m.w / e, m.h / e).a_d2d();
                        dc.DrawBitmap(&b, Some(&m.a_d2d()), *a, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, Some(&de), None);
                        continue;
                    }
                    let mm = Matrix3x2::translation(-sx, -sy) * Matrix3x2::scale(e, e) * Matrix3x2::translation(m.x, m.y);
                    let modo = D2D1_BITMAP_BRUSH_PROPERTIES1 { extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC };
                    if let Ok(x) = dc.CreateBitmapBrush(&b, Some(&modo), Some(&D2D1_BRUSH_PROPERTIES { opacity: *a, transform: mm })) {
                        dc.FillRoundedRectangle(&redonda(m, *r), &x);
                    }
                }
                Cosa::Velo(m, v) => {
                    if let Ok(g) = degrade(dc, v, (m.x, m.y), (m.x, m.aba())) {
                        dc.FillRectangle(&m.a_d2d(), &g);
                    }
                }
                Cosa::Mascara(m, [a, b], v) => {
                    let v: Vec<_> = v.iter().map(|(p, k)| (*p, Tinta(0xFFFFFFFF).al(*k))).collect();
                    let g = degrade(dc, &v, *a, *b).ok().and_then(|g| g.cast::<ID2D1Brush>().ok());
                    recortes.push(true);
                    let como = D2D1_LAYER_PARAMETERS1 {
                        contentBounds: m.a_d2d(),
                        geometricMask: std::mem::ManuallyDrop::new(None),
                        maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                        maskTransform: Matrix3x2::identity(),
                        opacity: 1.,
                        opacityBrush: std::mem::ManuallyDrop::new(g),
                        layerOptions: D2D1_LAYER_OPTIONS1_NONE,
                    };
                    dc.PushLayer(&como, None);
                    _ = std::mem::ManuallyDrop::into_inner(como.opacityBrush);
                }
                Cosa::Camino(s, (x, y), e, t, g) => {
                    let Some(f) = p.camino(s) else { continue };
                    dc.SetTransform(&(Matrix3x2::scale(*e, *e) * Matrix3x2::translation(*x, *y) * base));
                    dc.DrawGeometry(&f, tinta(*t), *g, &p.punta);
                    dc.SetTransform(&base);
                }
                Cosa::Hilo(v, w, trazos) => {
                    let Ok(f) = hilar(&p.fabrica, v) else { continue };
                    for (g, t) in trazos {
                        if let Ok(x) = degrade(dc, &[(0., t.al(0.)), (0.14, *t), (0.86, *t), (1., t.al(0.))], (0., 0.), (*w, 0.)) {
                            dc.DrawGeometry(&f, &x, *g, &p.punta);
                        }
                    }
                }
                Cosa::Recorte(m, r) => {
                    let forma = if *r > 0. { p.fabrica.CreateRoundedRectangleGeometry(&redonda(m, *r)).ok() } else { None };
                    recortes.push(forma.is_some());
                    match forma {
                        Some(g) => {
                            let como = D2D1_LAYER_PARAMETERS1 {
                                contentBounds: m.a_d2d(),
                                geometricMask: std::mem::ManuallyDrop::new(g.cast().ok()),
                                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                                maskTransform: Matrix3x2::identity(),
                                opacity: 1.,
                                opacityBrush: std::mem::ManuallyDrop::new(None),
                                layerOptions: D2D1_LAYER_OPTIONS1_NONE,
                            };
                            dc.PushLayer(&como, None);
                            _ = std::mem::ManuallyDrop::into_inner(como.geometricMask);
                        }
                        None => dc.PushAxisAlignedClip(&m.a_d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE),
                    }
                }
                Cosa::Suelta => match recortes.pop() {
                    Some(true) => dc.PopLayer(),
                    Some(false) => dc.PopAxisAlignedClip(),
                    None => {}
                },
                Cosa::Hueco(m, r) => {
                    dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_COPY);
                    dc.FillRoundedRectangle(&redonda(m, *r), tinta(Tinta(0)));
                    dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
                }
                Cosa::Trazo(v, t, g) => {
                    let t = tinta(*t);
                    v.windows(2).for_each(|x| dc.DrawLine(Vector2 { x: x[0].0, y: x[0].1 }, Vector2 { x: x[1].0, y: x[1].1 }, t, *g, &p.punta));
                }
            }
        }
    }
}

/// Con qué se pinta algo que va de un color al otro, de un punto al otro.
fn degrade(dc: &ID2D1DeviceContext, pasos: &[(f32, Tinta)], a: (f32, f32), b: (f32, f32)) -> windows::core::Result<ID2D1LinearGradientBrush> {
    let pasos: Vec<_> = pasos.iter().map(|(p, t)| D2D1_GRADIENT_STOP { position: *p, color: t.a_d2d() }).collect();
    let (rt, v): (&ID2D1RenderTarget, _) = (dc, |p: (f32, f32)| Vector2 { x: p.0, y: p.1 });
    unsafe {
        let g = rt.CreateGradientStopCollection(&pasos, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
        dc.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: v(a), endPoint: v(b) }, None, &g)
    }
}

/// La sombra en nueve pedazos: las esquinas van como son y el resto se estira.
unsafe fn nueve(dc: &ID2D1DeviceContext, s: &ID2D1Bitmap1, m: &Marco, borde: f32, radio: f32, alfa: f32) {
    unsafe {
        let esquina = borde + radio.max(borde);
        let lado = s.GetSize().width;
        let e = lado / (2. * esquina + 1.); // con la pantalla agrandada la sombra viene hecha a ese tamaño
        let (fx, fy) = ([m.x - borde, m.x - borde + esquina, m.der() + borde - esquina, m.der() + borde], [m.y - borde, m.y - borde + esquina, m.aba() + borde - esquina, m.aba() + borde]);
        let t = [0., esquina * e, (esquina + 1.) * e, lado];
        // Si la caja es más chica que dos esquinas, se tocan en el medio.
        let junta = |f: [f32; 4]| if f[2] < f[1] { let c = (f[1] + f[2]) / 2.; ([f[0], c, c, f[3]], (f[1] - c) * e) } else { (f, 0.) };
        let ((fx, cx), (fy, cy)) = (junta(fx), junta(fy));
        let tx = [t[0], t[1] - cx, t[2] + cx, t[3]];
        let ty = [t[0], t[1] - cy, t[2] + cy, t[3]];
        for i in 0..3 {
            for j in 0..3 {
                let a = D2D_RECT_F { left: fx[i], top: fy[j], right: fx[i + 1], bottom: fy[j + 1] };
                if a.right > a.left && a.bottom > a.top {
                    let de = D2D_RECT_F { left: tx[i], top: ty[j], right: tx[i + 1], bottom: ty[j + 1] };
                    dc.DrawBitmap(s, Some(&a), alfa, D2D1_INTERPOLATION_MODE_LINEAR, Some(&de), None);
                }
            }
        }
    }
}

/// Los valores que nadie pidió en este dibujo ya no son de nada: se olvidan.
pub fn olvidar(m: &Movidas) {
    m.borrow_mut().retain(|_, v| std::mem::replace(&mut v.1, false));
}
