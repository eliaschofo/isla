//! La islita de la derecha: Wi-Fi, Bluetooth, volumen, brillo, luz nocturna y Configuración, cada uno dibujado como está. Arrimar el mouse al
//! volumen o al brillo le hace crecer la tira, más alta cuanto más cerca. Tocar el Wi-Fi o el Bluetooth abre su lista, para elegir ahí mismo.
//! Tocar la hora, para apagar.
use crate::barra::*;
use crate::campo::*;
use crate::equipo::{Aparato, Equipo, Red};
use crate::letras::*;
use crate::lienzo::*;
use crate::placa::*;
use crate::util::*;
use crate::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Mando {
    Volumen,
    Brillo,
    Noche,
    Wifi,
    Bluetooth,
    Configuracion,
}
impl Mando {
    pub const TODOS: [Mando; 6] = [Mando::Volumen, Mando::Brillo, Mando::Noche, Mando::Wifi, Mando::Bluetooth, Mando::Configuracion];
    pub fn nombre(self) -> &'static str {
        ["Volumen", "Brillo", "Luz nocturna", "Wi-Fi", "Bluetooth", "Configuración"][self as usize]
    }
    pub fn con_tira(self) -> bool {
        matches!(self, Mando::Volumen | Mando::Brillo)
    }
    /// Su dibujo, y si está prendido.
    pub fn como_esta(self, e: &Equipo) -> (&'static str, bool) {
        match self {
            Mando::Volumen if e.mudo || e.volumen == 0 => ("\u{E74F}", !e.mudo),
            Mando::Volumen => (if e.volumen < 34 { "\u{E993}" } else if e.volumen < 67 { "\u{E994}" } else { "\u{E995}" }, true),
            Mando::Brillo => ("\u{E706}", true),
            Mando::Noche => ("\u{E708}", e.noche),
            Mando::Wifi => (senal(e.rayas), e.wifi && !e.red.is_empty()),
            Mando::Bluetooth => ("\u{E702}", e.bluetooth),
            Mando::Configuracion => ("\u{E713}", true),
        }
    }
}
/// El Wi-Fi con esa cantidad de rayas.
fn senal(rayas: u8) -> &'static str {
    ["\u{E872}", "\u{E872}", "\u{E873}", "\u{E874}", "\u{E701}"][rayas.min(4) as usize]
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Energia {
    Apagar,
    Reiniciar,
    Suspender,
    Bloquear,
}
impl Energia {
    const TODAS: [Energia; 4] = [Energia::Apagar, Energia::Reiniciar, Energia::Suspender, Energia::Bloquear];
    fn nombre(self) -> &'static str {
        ["Apagar", "Reiniciar", "Suspender", "Bloquear"][self as usize]
    }
}

/// Lo que se levanta de la islita de la derecha y de la hora.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Panel {
    Wifi,
    Bluetooth,
    Energia,
    /// La del volumen y la del brillo, que crecen de a una.
    Tiras,
}

#[derive(Default)]
pub struct Ajustes {
    /// En qué orden se muestran las redes o los aparatos: los que ya están no se mueven mientras uno los mira.
    orden: Vec<String>,
    /// Desde cuándo se buscan redes; cero, ya se buscaron.
    busca: u64,
    /// La opción que se tocó y todavía no se sabe si salió, y qué decir en su renglón mientras tanto o al final.
    pedida: String,
    como_va: String,
    espera: bool,
    /// Lo que mide cada tira ahora.
    altos: [f32; 2],
    /// Apagar o reiniciar, esperando el sí: cuál, desde cuándo y cuántos hilos corta.
    pub duda: Option<(Energia, u64, u32)>,
    /// La red de la que se está escribiendo la clave.
    pub clave: Option<(Red, Campo)>,
}

const FILA: f32 = 30.;
const ANCHO_LISTA: f32 = 300.;
const RENGLONES: usize = 7;
/// Las tiras: el ancho, el alto con la barrita entera, el aire de las puntas y la perilla.
const GROSOR: f32 = 38.;
const LARGO: f32 = 158.;
const PUNTA: f32 = 13.;
const BOLA: f32 = 14.;
const CRECE: Forma = Forma::Resorte(55., 1.);
const VINCULAR: &str = "Vincular otro";

/// Un renglón de la lista: sin nombre, es sólo algo que se dice.
struct Fila {
    nombre: String,
    cual: &'static str,
    dice: String,
}
const CANDADO: &str = "\u{E72E}";

impl Isla {
    // --- levantar ---

    /// De a uno, arriba de lo suyo. Tocar el mismo lo guarda.
    pub fn levantar(&mut self, p: Panel, sobre: Sobre) {
        self.a.duda = None;
        let estaba = self.b.arriba == Arriba::Panel(p);
        (self.b.arriba, self.b.sobre) = (if estaba { Arriba::Nada } else { Arriba::Panel(p) }, Some(sobre));
        self.ensuciar(BARRA);
        if estaba {
            return;
        }
        if p != Panel::Tiras {
            self.ver_procesos(false);
        }
        equipo::leer(self.en_lista());
        if self.en_lista() {
            self.a.orden.clear();
            self.a.busca = if p == Panel::Wifi { ahora() } else { 0 };
            if !self.a.espera {
                self.a.pedida.clear();
            }
            self.ordenar_opciones();
        }
        if p == Panel::Wifi {
            equipo::buscar_redes();
            self.dentro_de(2400, |i| equipo::leer(i.en_lista())); // a los dos segundos ya se sabe qué hay
        }
    }
    pub fn en_lista(&self) -> bool {
        matches!(self.b.arriba, Arriba::Panel(Panel::Wifi | Panel::Bluetooth))
    }
    pub fn latir_ajustes(&mut self) {
        if self.b.latidos % 2 == 0 && (self.en_lista() || self.b.arriba == Arriba::Panel(Panel::Tiras)) || self.b.latidos % 10 == 0 {
            equipo::leer(self.en_lista());
        }
    }

    pub fn panel(&mut self, l: &mut Lienzo, barra: &Lienzo, p: Panel, medio: f32) {
        match p {
            Panel::Wifi => self.lista(l, Mando::Wifi, medio),
            Panel::Bluetooth => self.lista(l, Mando::Bluetooth, medio),
            Panel::Energia => self.energia(l, medio),
            Panel::Tiras => self.tiras(l, barra),
        }
    }

    pub fn tocar_mando(&mut self, m: Mando) {
        let e = &mut self.equipo;
        match m {
            Mando::Volumen => {
                e.mudo = !e.mudo;
                equipo::poner_mudo(e.mudo);
            }
            Mando::Brillo => {}
            Mando::Noche => {
                e.noche = !e.noche;
                equipo::poner_noche(e.noche);
            }
            Mando::Wifi => self.levantar(Panel::Wifi, Sobre::Boton(Que::Mando(m))),
            Mando::Bluetooth => self.levantar(Panel::Bluetooth, Sobre::Boton(Que::Mando(m))),
            Mando::Configuracion => self.ir_a_windows("ms-settings:"),
        }
    }
    fn ir_a_windows(&mut self, donde: &'static str) {
        self.abrir(false);
        aparte(move || _ = sistema::abrir(donde, ""));
    }

    pub fn tocar_ajuste(&mut self, q: Que) {
        match q {
            Que::Palanca(m) => {
                let e = &mut self.equipo;
                let si = if m == Mando::Wifi { &mut e.wifi } else { &mut e.bluetooth };
                *si = !*si;
                equipo::poner_radio(m == Mando::Wifi, *si);
            }
            Que::Opcion(n) => self.elegir_opcion(n),
            Que::Energia(e @ (Energia::Apagar | Energia::Reiniciar)) => {
                self.a.duda = Some((e, ahora(), 0));
                aparte(|| {
                    let n = equipo::trabajando();
                    avisar(move |i| {
                        if let Some(d) = &mut i.a.duda {
                            d.2 = n;
                            i.ensuciar(BARRA);
                        }
                    });
                });
            }
            Que::Energia(e) => {
                self.abrir(false);
                if e == Energia::Suspender { equipo::suspender() } else { equipo::bloquear() }
            }
            Que::NoEnergia => self.a.duda = None,
            Que::SiEnergia => {
                // El segundo toque de un doble clic no dice que sí.
                if let Some((e, desde, _)) = self.a.duda
                    && ahora() - desde >= 500
                {
                    self.abrir(false);
                    equipo::apagar(e == Energia::Reiniciar);
                }
            }
            _ => {}
        }
    }

    // --- las tiras ---

    fn con_tira(&self) -> impl Iterator<Item = Mando> + use<> {
        let brillo = self.equipo.brillo.is_some();
        [Mando::Volumen, Mando::Brillo].into_iter().filter(move |m| *m == Mando::Volumen || brillo)
    }
    /// De cero a uno: entera en todo el ancho de su botón y un poco más, y de ahí cae. Entre las dos no se reparten: en la mitad del camino cambia
    /// una por la otra. `b`: su botón. `p`: el mouse, contado desde el mismo lugar.
    fn cercania(&self, m: Mando, b: Marco, p: (f32, f32)) -> f32 {
        if b.w == 0. || p.1 < b.y - 24. - LARGO {
            return 0.;
        }
        let d = p.0 - (b.x + b.w / 2.);
        if self.equipo.brillo.is_some() && (d > 0.) == (m == Mando::Volumen) {
            return if m == Mando::Volumen && d <= 22. || m == Mando::Brillo && d > -22. { 1. } else { 0. };
        }
        let t = ((44. - d.abs()) / 18.).clamp(0., 1.); // la llena llega a 26 y en 44, que ya es el medio del botón de al lado, no queda nada
        t * t * (3. - 2. * t)
    }
    /// El mouse bajó cerca del volumen o del brillo. Para abajo vale hasta el borde de la pantalla: cuenta desde que la barra empieza a subir.
    pub fn asomar_tiras(&mut self) {
        let (p, m) = (self.raton(), self.donde("mandos"));
        if m.w == 0. || p.1 < self.pantalla().1 - FRANJA - 22. {
            return;
        }
        let son = self.mandos();
        let cerca = self.con_tira().any(|x| {
            let i = son.iter().position(|y| *y == x).unwrap_or(0);
            self.cercania(x, Marco::nuevo(m.x + 8. + 44. * i as f32, m.y + 8., 42., 46.), p) > 0.
        });
        if cerca {
            self.levantar(Panel::Tiras, Sobre::Islita("mandos"));
        }
    }

    /// De nada a entera: primero es un puntito que sale de la barra y después se estira, con su perilla siempre a la vista.
    fn tiras(&mut self, l: &mut Lienzo, barra: &Lienzo) {
        let (p, (w, h)) = (self.raton(), self.pantalla());
        let p = (p.0 - (w - ANCHO) / 2., p.1 - (h - ALTO));
        let en_mano = match &self.apretado {
            Some(Apretado { que: Que::Tira(m), .. }) => Some(*m),
            _ => None,
        };
        let mut queda = false;
        for m in self.con_tira() {
            let Some(b) = barra.lugar(&Que::Mando(m)) else { continue };
            let meta = en_mano.map_or_else(|| self.cercania(m, b, p), |x| (x == m) as u8 as f32) * LARGO;
            let alto = l.va_desde(("tira", m as u64), 0., meta, CRECE);
            queda |= meta > 0. || alto > 0.;
            if alto < 1. {
                continue;
            }
            let (h, va) = (alto.max(GROSOR), if m == Mando::Volumen { self.equipo.volumen } else { self.equipo.brillo.unwrap_or(0) });
            self.a.altos[m as usize] = h;
            let c = l.capa(("tira", m as u64), Marco::nuevo(b.x + (b.w - GROSOR) / 2., PISO - LARGO, GROSOR, LARGO), AIRE, |l| {
                let caja = Marco::nuevo(0., LARGO - h, GROSOR, h);
                l.cosa(Cosa::Sombra(caja, 19.));
                l.caja(caja.con(-1.), 18., FONDO);
                l.toca(caja, Que::Tira(m), if m == Mando::Volumen { "Cuánto volumen" } else { "Cuánto brillo" }, Papel::Corredera(va));
                let v = l.va(("cuánto", m as u64), va as f32, if en_mano == Some(m) { Forma::Ya } else { VIVO }).clamp(0., 100.);
                let (pie, y) = (LARGO - 1. - PUNTA, camino(h) * v / 100.);
                l.caja(Marco::nuevo(17., LARGO - h + 1. + PUNTA, 4., h - 2. - 2. * PUNTA), 2., VACIA);
                l.caja(Marco::nuevo(17., pie - y - BOLA / 2., 4., y + BOLA / 2.), 2., TEXTO);
                l.caja(Marco::nuevo(12., pie - y - BOLA, BOLA, BOLA), BOLA / 2., TEXTO);
                l.borde(caja, 19., BORDE);
            });
            (c.maciza, c.se_va, c.escala, c.centro) = (true, Some(ASOMA), (alto / GROSOR).min(1.), (GROSOR / 2., LARGO));
        }
        if !queda && self.b.arriba == Arriba::Panel(Panel::Tiras) {
            self.b.arriba = Arriba::Nada;
        }
    }
    /// `y`: a qué altura de la pantalla está el mouse.
    pub fn correr_tira(&mut self, m: Mando, y: f32) {
        let (pie, largo) = (self.pantalla().1 - ALTO + PISO - 1. - PUNTA - BOLA / 2., camino(self.a.altos[m as usize]));
        if largo > 0. {
            self.poner_tira(m, ((pie - y) / largo * 100.).round() as i32);
        }
    }
    pub fn rodar_tira(&mut self, m: Mando, clics: f32) {
        if m.con_tira() && self.b.arriba == Arriba::Panel(Panel::Tiras) {
            let va = if m == Mando::Volumen { self.equipo.volumen } else { self.equipo.brillo.unwrap_or(0) };
            self.poner_tira(m, va + if clics > 0. { 2 } else { -2 });
        }
    }
    pub fn poner_tira(&mut self, m: Mando, v: i32) {
        let (e, v) = (&mut self.equipo, v.clamp(if m == Mando::Volumen { 0 } else { 5 }, 100)); // con el brillo en cero no se ve cómo subirlo
        if m == Mando::Volumen && v != e.volumen {
            (e.volumen, e.mudo) = (v, e.mudo && v == 0);
            equipo::poner_volumen(v);
        } else if m == Mando::Brillo && e.brillo != Some(v) {
            e.brillo = Some(v);
            equipo::poner_brillo(v);
        }
    }

    // --- las listas: redes y aparatos ---

    /// Lo nuevo va al final. Las redes se ordenan una vez más, cuando termina de buscar.
    pub fn ordenar_opciones(&mut self) {
        let hay: Vec<&String> = match self.b.arriba {
            Arriba::Panel(Panel::Wifi) => self.equipo.redes.iter().map(|r| &r.nombre).collect(),
            Arriba::Panel(Panel::Bluetooth) => self.equipo.aparatos.iter().map(|a| &a.nombre).collect(),
            _ => return,
        };
        let a = &mut self.a;
        if a.busca != 0 && ahora() - a.busca > 2300 {
            a.busca = 0;
            a.orden.clear();
        }
        if a.orden.is_empty() || a.busca == 0 {
            for n in hay {
                if !a.orden.contains(n) {
                    a.orden.push(n.clone());
                }
            }
        }
    }
    fn filas(&self, wifi: bool) -> Vec<Fila> {
        let (e, a) = (&self.equipo, &self.a);
        let nota = |s: &str| Fila { nombre: String::new(), cual: "", dice: s.into() };
        if !if wifi { e.wifi } else { e.bluetooth } {
            return vec![nota("Está apagado")];
        }
        let como = |n: &str, dice: &str| if *n == a.pedida { a.como_va.clone() } else { dice.into() };
        let red = |r: &Red| Fila {
            nombre: r.nombre.clone(),
            cual: senal((r.fuerza.saturating_sub(1) / 25 + 1) as u8),
            dice: como(&r.nombre, if r.puesta { "Conectada" } else if r.candado && r.perfil.is_empty() { CANDADO } else { "" }),
        };
        let aparato = |x: &Aparato| Fila { nombre: x.nombre.clone(), cual: if x.suena { "\u{E7F6}" } else { "\u{E702}" }, dice: como(&x.nombre, if x.puesto { "Conectado" } else { "" }) };
        let mut v: Vec<Fila> = a.orden.iter().filter_map(|n| if wifi { e.redes.iter().find(|r| r.nombre == *n).map(red) } else { e.aparatos.iter().find(|x| x.nombre == *n).map(aparato) }).collect();
        if !wifi {
            v.push(Fila { nombre: VINCULAR.into(), cual: "\u{E710}", dice: String::new() });
        } else if a.busca != 0 {
            v.push(nota("Buscando"));
        }
        v
    }

    fn lista(&mut self, l: &mut Lienzo, m: Mando, medio: f32) {
        let wifi = m == Mando::Wifi;
        let filas = self.filas(wifi);
        let alto = 18. + FILA * if wifi { RENGLONES } else { RENGLONES.min(self.equipo.aparatos.len().max(1) + 1) } as f32;
        let (w, h) = (ANCHO_LISTA + 2., alto + 40.);
        let mut r = self.rollos.remove("opciones").unwrap_or_default();
        let mut clave = self.a.clave.take(); // se escribe en ella mientras se mira lo demás
        let c = l.tarjeta(m.nombre(), Marco::nuevo((medio - w / 2.).round(), PISO - h, w, h), 20., |l| {
            l.texto_en(Marco::nuevo(18., 3., 200., 40.), m.nombre(), fuerte(14.), TEXTO, Al::Izq);
            palanca(l, Marco::nuevo(w - 18. - 36., 13., 36., 20.), m, if wifi { self.equipo.wifi } else { self.equipo.bluetooth });
            l.rollo("opciones", &mut r, Marco::nuevo(1., 39., ANCHO_LISTA, alto), (8., 10.), (0., 19.), FILA * filas.len() as f32, |l| {
                for (i, f) in filas.iter().enumerate() {
                    match &mut clave {
                        Some((r, c)) if r.nombre == f.nombre => renglon_de_clave(l, &r.nombre, c, FILA * i as f32),
                        _ => renglon(l, f, FILA * i as f32),
                    }
                }
            });
        });
        (c.nace, c.se_va) = (Some(BROTA), Some(ASOMA));
        self.rollos.insert("opciones", r);
        self.a.clave = clave;
    }

    fn elegir_opcion(&mut self, n: String) {
        if self.a.espera {
            return;
        }
        if n == VINCULAR {
            return self.ir_a_windows("ms-settings:bluetooth");
        }
        if self.b.arriba == Arriba::Panel(Panel::Bluetooth) {
            if let Some(x) = self.equipo.aparatos.iter().find(|x| x.nombre == n && x.suena).cloned() {
                self.pedir_opcion(n, if x.puesto { "Soltando" } else { "Conectando" }, move || if equipo::poner_aparato(&x, !x.puesto) { "" } else { "No contesta" });
            }
            return;
        }
        let Some(r) = self.equipo.redes.iter().find(|r| r.nombre == n && !r.puesta).cloned() else { return };
        if !r.candado && r.perfil.is_empty() && self.a.pedida != n {
            (self.a.pedida, self.a.como_va) = (n, "Es abierta, ¿entrar?".into()); // el primer toque no lo saca de la suya
        } else if r.candado && r.perfil.is_empty() {
            self.pedir_clave(r);
        } else {
            self.entrar_a(r, String::new());
        }
    }
    /// En su mismo renglón. Enter la manda; Escape o tocar otra cosa lo deja como estaba.
    fn pedir_clave(&mut self, r: Red) {
        self.a.pedida.clear();
        self.a.clave = Some((r, Campo::nuevo(63, true)));
        self.tomar_teclado(BARRA);
    }
    pub fn mouse_en_la_clave(&mut self, x: f32, arrastra: bool) {
        if let Some((_, c)) = &mut self.a.clave {
            if arrastra { c.arrastrar(&self.letras, letra(13.), x) } else { c.apretar(&self.letras, letra(13.), x) }
        }
    }
    pub fn tecla_en_la_clave(&mut self, t: VIRTUAL_KEY) {
        let yo = self.vistas[BARRA].h;
        let Some((r, c)) = &mut self.a.clave else { return };
        match t {
            VK_ESCAPE => self.soltar_teclado(true),
            VK_RETURN if c.vacio() => {}
            VK_RETURN => {
                let (r, c) = (r.clone(), c.texto());
                self.soltar_teclado(true);
                self.entrar_a(r, c);
            }
            _ => _ = c.tecla(t, yo),
        }
        self.ensuciar(BARRA);
    }
    pub fn letra_en_la_clave(&mut self, letra: u16) {
        if self.a.clave.as_mut().is_some_and(|c| c.1.letra(letra)) {
            self.ensuciar(BARRA);
        }
    }
    pub fn entrar_a(&mut self, r: Red, clave: String) {
        self.pedir_opcion(r.nombre.clone(), "Entrando", move || match equipo::entrar(&r, &clave) {
            true => "",
            false if clave.is_empty() => "No se pudo",
            false => "No es esa clave",
        });
    }
    /// Lo hace aparte y lo va diciendo en su renglón. Si salió bien no dice nada: ya se ve.
    fn pedir_opcion(&mut self, nombre: String, mientras: &str, hacer: impl FnOnce() -> &'static str + Send + 'static) {
        (self.a.espera, self.a.pedida, self.a.como_va) = (true, nombre, mientras.into());
        hilo("conectar", move || {
            let fin = hacer();
            avisar(move |i| {
                i.a.espera = false;
                i.a.como_va = fin.into();
                if fin.is_empty() {
                    i.a.pedida.clear();
                }
                equipo::leer(i.en_lista());
                i.ensuciar(BARRA);
            });
        });
    }

    // --- apagar ---

    /// Apagar y reiniciar cortan lo que esté trabajando: preguntan antes y dicen cuánto es. El sí queda lejos del primer toque.
    fn energia(&mut self, l: &mut Lienzo, medio: f32) {
        let duda = self.a.duda;
        let c = l.tarjeta("apagar", Marco::nuevo((medio - 169.).round(), PISO - 50., 338., 50.), 20., |l| {
            let texto = |l: &mut Lienzo, m: Marco, q: Que, t: &str| {
                l.vivo(m, 14., q.clone(), t);
                let al = l.peso(&q);
                l.texto_en(Marco { h: m.h - 1., ..m }, t, letra(13.), TEXTO.al(al), Al::Medio);
            };
            let Some((e, _, hilos)) = duda else {
                for (i, e) in Energia::TODAS.into_iter().enumerate() {
                    texto(l, Marco::nuevo(7. + 81. * i as f32, 7., 81., 36.), Que::Energia(e), e.nombre());
                }
                return;
            };
            let dice = match hilos {
                0 => format!("¿{} la PC?", e.nombre()),
                1 => "Hay 1 hilo trabajando".into(),
                n => format!("Hay {n} hilos trabajando"),
            };
            l.texto_en(Marco::nuevo(19., 7., 180., 35.), &dice, letra(13.), TEXTO, Al::Izq);
            let w = l.mide(e.nombre(), fuerte(13.)) + 32.;
            let m = Marco::nuevo(328. - w, 10., w, 30.);
            l.boton(m, 14., Que::SiEnergia, format!("{} ahora", e.nombre()), CLARO, BLANCO);
            l.texto_en(Marco { h: 29., ..m }, e.nombre(), fuerte(13.), OSCURO, Al::Medio);
            texto(l, Marco::nuevo(m.x - 52., 7., 48., 36.), Que::NoEnergia, "No");
        });
        (c.nace, c.se_va) = (Some(BROTA), Some(ASOMA));
    }
}

/// Lo que camina la perilla en una tira de ese alto.
fn camino(alto: f32) -> f32 {
    (alto - 2. - 2. * PUNTA - BOLA).max(0.)
}

/// La perilla que prende y apaga: el color va con ella.
fn palanca(l: &mut Lienzo, m: Marco, cual: Mando, si: bool) {
    let q = Que::Palanca(cual);
    l.toca(m, q.clone(), format!("Prender o apagar {}", cual.nombre()), Papel::Boton);
    let (x, al) = (l.va(("palanca", cual as u64), if si { 19. } else { 3. }, VIVO), l.peso(&q));
    let t = ((x - 3.) / 16.).clamp(0., 1.);
    l.caja(m, 10., VACIA.hacia(CLARO, t).al(al));
    l.caja(Marco::nuevo(m.x + x, m.y + 3., 14., 14.), 7., TEXTO.hacia(OSCURO, t).al(al));
}

fn renglon_de_clave(l: &mut Lienzo, red: &str, c: &mut Campo, y: f32) {
    let w = ANCHO_LISTA - 20.;
    l.capa(("opción", firma_de(red)), Marco::nuevo(10., y, w, FILA), 0., |l| {
        l.caja(Marco::nuevo(0., 0., w, FILA), 9., ELEGIDA);
        l.texto_en(Marco::nuevo(9., 0., 18., 29.), CANDADO, dibujo(12.), SUAVE, Al::Izq);
        let nombre = format!("Clave de {red}");
        l.campo("clave", Marco::nuevo(40., 0., w - 49., 29.), c, Que::Clave, Escrito { nombre: &nombre, como: letra(13.), pista: (&nombre, letra(13.)), activo: true, marcas: &[] });
    })
    .mueve.1 = RESORTE;
}
fn renglon(l: &mut Lienzo, f: &Fila, y: f32) {
    if f.nombre.is_empty() {
        l.capa("nota de la lista", Marco::nuevo(17., y + 6., ANCHO_LISTA - 34., FILA), 0., |l| l.texto_en(Marco::nuevo(0., 0., ANCHO_LISTA - 34., FILA), &f.dice, letra(13.), SUAVE, Al::Izq)).mueve.1 = RESORTE;
        return;
    }
    let (w, q) = (ANCHO_LISTA - 20., Que::Opcion(f.nombre.clone()));
    let nombre = match f.dice.as_str() {
        "" => f.nombre.clone(),
        CANDADO => format!("{}, pide clave", f.nombre),
        d => format!("{}, {d}", f.nombre),
    };
    let c = l.capa(("opción", firma_de(&f.nombre)), Marco::nuevo(10., y, w, FILA), 0., |l| {
        let m = Marco::nuevo(0., 0., w, FILA);
        if f.dice == "Conectada" {
            l.toca(m, q.clone(), nombre, Papel::Boton); // ya está adentro: no hay nada que hacerle
        } else {
            l.vivo(m, 9., q.clone(), nombre);
        }
        let al = l.peso(&q);
        l.texto_en(Marco::nuevo(7., 0., 18., 29.), f.cual, dibujo(15.), TEXTO.al(al), Al::Izq);
        let como = if f.dice == CANDADO { dibujo(12.) } else { letra(12.5) };
        let dice = if f.dice.is_empty() { 0. } else { l.mide(&f.dice, como) + 10. };
        l.texto_en(Marco::nuevo(w - 7. - dice, 0., dice, 29.), &f.dice, como, SUAVE.al(al), Al::Der);
        l.texto_en(Marco::nuevo(36., 0., w - 43. - dice, 29.), &f.nombre, letra(13.), TEXTO.al(al), Al::Izq);
    });
    (c.mueve.1, c.nace, c.se_va) = (RESORTE, Some(ASOMA), Some(ASOMA));
}
