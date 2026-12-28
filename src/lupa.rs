//! La lupa: apps, ventanas, hilos, archivos y la web en un solo renglón, en el mismo lugar donde está la barra. Sin escribir nada muestra por dónde
//! empezar: sus apps, que se acomodan arrastrándolas, sus carpetas, lo último que usó y sus hilos; tocar una carpeta muestra ahí mismo lo que tiene
//! adentro. Escribiendo, lo que más se parece queda pegado a lo que se escribe y cada resultado flota suelto.
use crate::barra::{CELDA, ENTRE, MUELLE, lupa};
use crate::campo::*;
use crate::catalogo::*;
use crate::letras::*;
use crate::lienzo::*;
use crate::placa::*;
use crate::util::*;
use crate::ventanas::{App, TIENDA};
use crate::*;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Sender, channel};

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Toca {
    Campo,
    /// Algo de una de las tarjetas: de cuál, y qué.
    Punto(usize, u64),
    Hallado(u64),
    Atras,
    AlExplorador,
    // lo que se puede hacer con el que está marcado
    Sacar,
    Abrir,
    EnSuCarpeta,
    Dejar,
}

/// Una de sus apps cambiando de lugar.
struct Mudanza {
    cual: u64,
    /// De qué punto suyo se la agarró, y de dónde salió.
    agarre: (f32, f32),
    estaba: usize,
    /// Por dónde va el mouse. Sin él ya se la soltó: está yendo a su lugar.
    raton: Option<(f32, f32)>,
    /// Cuál de las veces se la soltó.
    vez: u64,
}

pub struct Lupa {
    pub catalogo: Catalogo,
    pub visible: bool,
    /// Ya se eligió algo: no se ve nada, pero queda un momento atajando el segundo toque de un doble clic.
    ida: bool,
    /// Cuántas veces se abrió.
    apertura: u32,
    pub campo: Campo,
    /// Las cuatro para empezar y la de la carpeta abierta.
    tarjetas: [Vec<Hallazgo>; 5],
    /// La carpeta que se está viendo y por cuál se entró.
    carpeta: String,
    entrada: String,
    titulo: String,
    /// Por qué no hay nada adentro.
    nota: &'static str,
    /// Cuándo cambió de carpeta.
    entro: u64,
    marcado: Option<(usize, u64)>,
    /// Arriba del marcado, lo que se puede hacer con él.
    opciones: bool,
    muda: Option<Mudanza>,
    hallados: Vec<Hallazgo>,
    elegido: usize,
    /// Cuántas búsquedas van: lo que contesta una vieja no sirve.
    pedido: u32,
    dibujos: HashMap<String, Option<Arc<Foto>>>,
    pedidos: HashSet<String>,
    raton: (f32, f32),
}
impl Default for Lupa {
    fn default() -> Lupa {
        Lupa {
            catalogo: Catalogo::default(),
            visible: false,
            ida: false,
            apertura: 0,
            campo: Campo::nuevo(200, false),
            tarjetas: Default::default(),
            carpeta: String::new(),
            entrada: String::new(),
            titulo: String::new(),
            nota: "",
            entro: 0,
            marcado: None,
            opciones: false,
            muda: None,
            hallados: vec![],
            elegido: 0,
            pedido: 0,
            dibujos: HashMap::new(),
            pedidos: HashSet::new(),
            raton: (0., 0.),
        }
    }
}

pub const ANCHO: f32 = 1104.;
pub const ALTO: f32 = 600.;
/// Las cuatro con sus huecos, y la de la carpeta abierta, que ocupa las dos de la derecha.
const EN: [f32; 5] = [20., 299., 513., 813., 513.];
const ANCHOS: [f32; 5] = [271., 206., 292., 271., 571.];
const ROLLOS: [&str; 5] = ["sus apps", "sus carpetas", "lo último", "sus hilos", "adentro"];
const LAS_SUYAS: usize = 0;
const CARPETAS: usize = 1;
const LO_ULTIMO: usize = 2;
const HILOS: usize = 3;
const ADENTRO: usize = 4;
const ALTO_TARJETA: f32 = 322.;
const ARRIBA: f32 = ALTO - 2. * ENTRE - MUELLE - ALTO_TARJETA;
const ALTO_PUNTO: f32 = 34.;
const LADO_APP: f32 = 51.;
const ALTO_TITULO: f32 = 37.;
const AIRE_DE_LISTA: f32 = 7.;
const ANCHO_CAMPO: f32 = 640.;
const DEL_CAMPO: Letra = letra(17.);
/// Cuántos resultados entran, con la web.
const ENTRAN: usize = 8;
/// Desde cuánto más abajo sube todo.
const HUNDIDA: f32 = MUELLE + 30.;

/// Van en dos columnas: la carpeta abierta y, para quien no usa T3, lo último, que ocupa también el lugar de los hilos.
fn de_a_dos(i: usize) -> bool {
    i == ADENTRO || i == LO_ULTIMO && !t3::hay()
}
fn ancho(i: usize) -> f32 {
    ANCHOS[if de_a_dos(i) { ADENTRO } else { i }]
}

type Rollos = HashMap<&'static str, rollo::Rollo>;

/// El lugar de una app que quedó así de lejos del de la primera, de las `n` que hay.
fn mas_cerca(x: f32, y: f32, n: usize) -> usize {
    let en = |v: f32| (v / LADO_APP).round().max(0.) as usize;
    (en(y) * 5 + en(x).min(4)).min(n - 1)
}

/// Lo mismo, aunque cambie de lugar.
fn id(h: &Hallazgo) -> u64 {
    match &h.abre {
        Abre::Web(_) => firma_de(&h.donde),
        Abre::Ventana(v) => firma_de(v),
        _ => firma_de(&(h.renglon.as_str(), h.que.as_str())),
    }
}

// --- cómo se ve ---

impl Lupa {
    pub fn faltan_dibujos(&self) -> bool {
        !self.pedidos.is_empty()
    }
    pub fn dibujar(&mut self, l: &mut Lienzo, rollos: &mut Rollos) {
        let (arriba, empieza) = (self.visible && !self.ida, self.empieza());
        let y = if self.visible { 0. } else { HUNDIDA };
        // Suben todas juntas, las del medio un poco más rápido.
        let sube = |c: &mut Capa, fuerza: f32, si: bool| {
            c.mueve.1 = if arriba { Forma::Resorte(fuerza, 0.84) } else { Forma::Arranca(130.) };
            c.opacidad = (arriba && si) as u8 as f32;
        };
        if self.ida {
            let m = Marco::nuevo(EN[0], ARRIBA, ANCHO - 2. * EN[0], ALTO - ARRIBA);
            l.capa("ataja", m, 0., |l| l.caja(Marco::nuevo(0., 0., m.w, m.h), 0., Tinta(0x01000000))).maciza = true;
        }
        for i in 0..5 {
            let si = empieza && self.esta(i);
            sube(self.tarjeta(l, rollos, i, y), [24., 27., 27., 24., 26.][i], si);
        }
        for (k, h) in self.hallados.iter().enumerate() {
            let m = Marco::nuevo((ANCHO - ANCHO_CAMPO) / 2., ALTO - 2. * ENTRE - MUELLE - 44. - 50. * k as f32 + y, ANCHO_CAMPO, 44.);
            let c = self.hallado(l, h, m, k == self.elegido);
            (c.nace, c.se_va) = (Some(ASOMA), Some(ASOMA));
            sube(c, 34., true);
        }
        let campo = &mut self.campo;
        let c = l.tarjeta("lo que se busca", Marco::nuevo((ANCHO - ANCHO_CAMPO) / 2., ALTO - ENTRE - MUELLE + y, ANCHO_CAMPO, MUELLE), 20., |l| {
            lupa(l, 21., 21., SUAVE);
            l.campo("lupa, campo", Marco::nuevo(57., 8., ANCHO_CAMPO - 78., MUELLE - 17.), campo, Que::L(Toca::Campo), Escrito { nombre: "Buscar", como: DEL_CAMPO, pista: ("Buscar", DEL_CAMPO), activo: arriba, marcas: &[] });
        });
        sube(c, 30., true);
        if arriba && empieza {
            self.cartel(l, rollos);
            self.la_mano(l, rollos);
        }
    }
    fn empieza(&self) -> bool {
        self.campo.texto().trim().is_empty()
    }
    /// Con una carpeta abierta, lo de adentro tapa las dos de la derecha.
    fn esta(&self, i: usize) -> bool {
        i <= CARPETAS || (i == ADENTRO) != self.carpeta.is_empty() && (i != HILOS || t3::hay())
    }

    /// El lugar de cada uno en su lista, y lo que mide la lista entera.
    fn en_su_lista(i: usize, k: usize) -> Marco {
        let f = k as f32;
        match i {
            LAS_SUYAS => Marco::nuevo(9. + LADO_APP * (f % 5.), 2. + LADO_APP * (f / 5.).floor(), CELDA, CELDA),
            _ if de_a_dos(i) => {
                let w = (ancho(i) - 18.) / 2.;
                Marco::nuevo(6. + (w * (f % 2.)).round(), ALTO_PUNTO * (f / 2.).floor(), w.floor(), ALTO_PUNTO)
            }
            _ => Marco::nuevo(6., ALTO_PUNTO * f, ancho(i) - 18., ALTO_PUNTO),
        }
    }
    fn largo(&self, i: usize) -> f32 {
        let n = self.tarjetas[i].len() as f32;
        match i {
            LAS_SUYAS => LADO_APP * (n / 5.).ceil(),
            _ if de_a_dos(i) => ALTO_PUNTO * (n / 2.).ceil(),
            _ => ALTO_PUNTO * n,
        }
    }
    /// Y en la ventana.
    fn en_ventana(rollos: &Rollos, i: usize, k: usize) -> Marco {
        let corrida = rollos.get(ROLLOS[i]).map_or(0., |r| r.corrida);
        let techo = if i == ADENTRO { ALTO_TITULO + 4. } else { AIRE_DE_LISTA };
        Self::en_su_lista(i, k).corrido(EN[i] + 1., ARRIBA + 1. + techo - corrida)
    }
    fn cual(&self, i: usize, q: u64) -> Option<usize> {
        self.tarjetas[i].iter().position(|h| id(h) == q)
    }
    /// De qué punto se tiene agarrada a la app que cambia de lugar, si sigue en la mano.
    pub fn agarre(&self) -> Option<(f32, f32)> {
        self.muda.as_ref().filter(|m| m.raton.is_some()).map(|m| m.agarre)
    }
    /// Se va para la barra, agarrada del mismo punto. Mientras la lupa se guarda, su lugar queda abierto.
    pub fn se_va(&mut self) -> Option<(f32, f32)> {
        let m = self.muda.as_mut()?;
        m.raton.take().map(|_| m.agarre)
    }
    fn correr_app(&mut self, de: usize, a: usize) {
        let v = &mut self.tarjetas[LAS_SUYAS];
        let h = v.remove(de);
        v.insert(a.min(v.len()), h); // mientras tanto pudo irse otra a la barra
    }
    /// Cómo se guardaría en la barra eso que se agarró, cómo se llama y su dibujo.
    pub fn agarrado(&self, q: &Toca) -> Option<(String, String, Option<Arc<Foto>>)> {
        let h = match q {
            Toca::Punto(i, q) => &self.tarjetas[*i][self.cual(*i, *q)?],
            Toca::Hallado(q) => self.hallados.iter().find(|h| id(h) == *q)?,
            _ => return None,
        };
        (!h.renglon.is_empty()).then(|| (h.renglon.clone(), h.que.clone(), self.dibujos.get(&h.imagen).cloned().flatten()))
    }
    /// El marcado y su lugar en la ventana.
    fn el_marcado(&self, rollos: &Rollos) -> Option<(&Hallazgo, Marco)> {
        let (i, q) = self.marcado?;
        let k = self.cual(i, q)?;
        Some((&self.tarjetas[i][k], Self::en_ventana(rollos, i, k)))
    }

    fn tarjeta<'a>(&self, l: &'a mut Lienzo, rollos: &mut Rollos, i: usize, y: f32) -> &'a mut Capa {
        let (w, adentro) = (ancho(i), i == ADENTRO);
        let techo = if adentro { ALTO_TITULO } else { 0. };
        l.tarjeta(("empezar", i as u64), Marco::nuevo(EN[i], ARRIBA + y, w, ALTO_TARJETA), 20., |l| {
            if adentro {
                let q = Que::L(Toca::Atras);
                l.vivo(Marco::nuevo(8., 6., 32., 30.), 10., q.clone(), "Volver");
                let t = SUAVE.al(l.peso(&q));
                l.cosa(Cosa::Trazo(vec![(26., 15.5), (20.5, 21.), (26., 26.5)], t, 1.6));
                l.texto_en(Marco::nuevo(46., 5., w - 97., 32.), &self.titulo, fuerte(14.), TEXTO, Al::Izq);
                let (q, m) = (Que::L(Toca::AlExplorador), Marco::nuevo(w - 40., 6., 32., 30.));
                l.vivo(m, 10., q.clone(), "Abrir en el Explorador");
                let t = TEXTO.al(l.peso(&q));
                l.dibujo(m, "\u{E8A7}", 13., t);
                l.texto_en(Marco::nuevo(16., 46., 300., 20.), self.nota, letra(13.5), SUAVE, Al::Izq);
            }
            let (aire, redonda) = if adentro { (4., 0.) } else { (AIRE_DE_LISTA, 19.) };
            let r = rollos.entry(ROLLOS[i]).or_default();
            l.rollo(ROLLOS[i], r, Marco::nuevo(1., 1. + techo, w - 2., ALTO_TARJETA - 2. - techo), (aire, AIRE_DE_LISTA), (redonda, 19.), self.largo(i), |l| self.puntos(l, i));
        })
    }
    fn puntos(&self, l: &mut Lienzo, i: usize) {
        let radio = if i == LAS_SUYAS { 13. } else { 10. };
        // La carpeta por la que se entró queda prendida. El resalte se desliza de uno a otro.
        if i == CARPETAS
            && let Some(k) = self.tarjetas[i].iter().position(|h| h.renglon == self.entrada && !self.carpeta.is_empty())
        {
            let m = Self::en_su_lista(i, k);
            let c = l.capa("por donde se entró", m, 0., |l| l.caja(Marco::nuevo(0., 0., m.w, m.h), radio, ELEGIDA));
            (c.mueve.1, c.nace, c.se_va) = (VIVO, Some(ASOMA), Some(ASOMA));
        }
        if let Some((_, q)) = self.marcado.filter(|x| x.0 == i)
            && let Some(k) = self.cual(i, q)
        {
            let m = Self::en_su_lista(i, k);
            let c = l.capa((ROLLOS[i], 6), m, 0., |l| l.caja(Marco::nuevo(0., 0., m.w, m.h), radio, PRENDIDA));
            (c.mueve, c.nace, c.se_va) = ((VIVO, VIVO), Some(ASOMA), Some(ASOMA));
        }
        if i == LAS_SUYAS {
            // Cada una en su capa: cuando otra le pide el lugar, se corre. La que cambia de lugar va aparte.
            for (k, h) in self.tarjetas[i].iter().enumerate().filter(|(_, h)| self.muda.as_ref().is_none_or(|m| m.cual != id(h))) {
                l.capa(("suya", id(h)), Self::en_su_lista(i, k), 0., |l| self.app(l, h, 28.)).mueve = (RESORTE, RESORTE);
            }
            return;
        }
        l.capa((ROLLOS[i], 7), Marco::nuevo(0., 0., ancho(i) - 2., self.largo(i)), 0., |l| {
            for (k, h) in self.tarjetas[i].iter().enumerate() {
                self.punto(l, i, h, Self::en_su_lista(i, k));
            }
        });
    }
    /// Una app es su ícono solo.
    fn app(&self, l: &mut Lienzo, h: &Hallazgo, lado: f32) {
        let m = Marco::nuevo(0., 0., CELDA, CELDA);
        l.toca(m, Que::L(Toca::Punto(LAS_SUYAS, id(h))), h.que.clone(), Papel::Boton);
        if let Some(Some(f)) = self.dibujos.get(&h.imagen) {
            l.foto(m.con((lado - CELDA) / 2.), 0., f);
        }
    }
    /// La que cambia de lugar va arriba de todo, colgada del mouse. Cuando se la suelta, viaja hasta el suyo.
    fn la_mano(&self, l: &mut Lienzo, rollos: &Rollos) {
        let Some((m, k)) = self.muda.as_ref().and_then(|m| Some((m, self.cual(LAS_SUYAS, m.cual)?))) else { return };
        let lugar = match m.raton {
            // El mouse se puede ir de la ventana; ella no.
            Some((x, y)) => Marco::nuevo((x - m.agarre.0).clamp(0., ANCHO - CELDA), (y - m.agarre.1).clamp(0., ALTO - CELDA), CELDA, CELDA),
            None => Self::en_ventana(rollos, LAS_SUYAS, k),
        };
        let c = l.capa(("en la mano", m.cual), lugar, 0., |l| {
            let lado = l.va_desde(("en la mano", m.cual), 28., if m.raton.is_some() { 31. } else { 28. }, VIVO);
            self.app(l, &self.tarjetas[LAS_SUYAS][k], lado);
        });
        if m.raton.is_none() {
            c.mueve = (RESORTE, RESORTE);
        }
    }
    /// Lo que no es una app: su dibujo y su nombre.
    fn punto(&self, l: &mut Lienzo, i: usize, h: &Hallazgo, m: Marco) {
        l.toca(m, Que::L(Toca::Punto(i, id(h))), h.que.clone(), Papel::Boton);
        let con_dibujo = !h.imagen.is_empty();
        if let Some(Some(f)) = self.dibujos.get(&h.imagen) {
            let suya = h.imagen.starts_with("ver:"); // lo que tiene adentro llena el cuadradito
            l.foto(if suya { Marco::nuevo(m.x + 7., m.y + 5., 24., 24.) } else { Marco::nuevo(m.x + 9., m.y + 7., 20., 20.) }, if suya { 5. } else { 0. }, f);
        }
        let x = m.x + if con_dibujo { 39. } else { 9. };
        let d = if h.donde.is_empty() { 0. } else { l.mide(&h.donde, letra(12.5)) + 10. };
        l.texto_en(Marco::nuevo(x, m.y, m.der() - 9. - d - x, ALTO_PUNTO - 1.), &h.que, letra(13.5), if con_dibujo { TEXTO } else { SUAVE }, Al::Izq);
        l.texto_en(Marco::nuevo(m.der() - 9. - d, m.y, d, ALTO_PUNTO), &h.donde, letra(12.5), SUAVE, Al::Der);
    }

    fn hallado<'a>(&self, l: &'a mut Lienzo, h: &Hallazgo, m: Marco, elegido: bool) -> &'a mut Capa {
        let q = id(h);
        let t = l.va(("elegido", q), if elegido { 100. } else { 0. }, Forma::Recta(80.));
        l.tarjeta_en(("hallado", q), m, 14., FONDO.hacia(ELEGIDA, t / 100.), |l| {
            l.toca(Marco::nuevo(0., 0., m.w, m.h), Que::L(Toca::Hallado(q)), h.que.clone(), Papel::Boton);
            if h.imagen.is_empty() {
                lupa(l, 15., 12., SUAVE);
            } else if let Some(Some(f)) = self.dibujos.get(&h.imagen) {
                l.foto(Marco::nuevo(15., 11., 22., 22.), 0., f);
            }
            let d = l.mide(&h.donde, letra(12.5)) + 14.;
            l.texto_en(Marco::nuevo(49., 1., m.w - 66. - d, 42.), &h.que, letra(14.), TEXTO, Al::Izq);
            l.texto_en(Marco::nuevo(m.w - 17. - d, 1., d, 42.), &h.donde, letra(12.5), SUAVE, Al::Der);
        })
    }

    /// Arriba del que está marcado: cómo se llama la app, que el ícono solo no siempre alcanza, o qué se puede hacer.
    fn cartel(&self, l: &mut Lienzo, rollos: &Rollos) {
        let Some((h, m)) = self.el_marcado(rollos).filter(|(_, m)| m.y >= ARRIBA && m.aba() <= ARRIBA + ALTO_TARJETA) else { return };
        let en = |w: f32, h: f32| ((m.x + m.w / 2. - w / 2.).clamp(2., ANCHO - w - 2.).round(), (m.y - h - 3.).max(0.).round());
        if self.opciones {
            let mut van = vec![("Dejar en la barra", Toca::Dejar)];
            if h.exe.is_some() {
                van.insert(0, ("Sacar de acá", Toca::Sacar));
            } else if h.carpeta {
                van.insert(0, ("Abrir en el Explorador", Toca::Abrir));
            } else if !h.renglon.contains("://") {
                van.insert(0, ("Ver en su carpeta", Toca::EnSuCarpeta));
            }
            barra::opciones(l, ("cartel", 1), (10., ELEGIDA), van.into_iter().map(|(t, q)| (t.into(), Que::L(q))).collect(), en);
        } else if h.exe.is_some() {
            let w = (l.mide(&h.que, letra(13.)) + 24.).min(560.);
            let (x, y) = en(w, 30.);
            let c = l.tarjeta_en("cartel", Marco::nuevo(x, y, w, 30.), 10., ELEGIDA, |l| l.texto_en(Marco::nuevo(12., 0., w - 24., 29.), &h.que, letra(13.), TEXTO, Al::Izq));
            (c.maciza, c.mueve, c.nace, c.se_va) = (false, (VIVO, VIVO), Some(ASOMA), Some(ASOMA));
        }
    }
}

/// Lo de los dos lados, según cuánto se parece. La web, al final.
fn mezclar(van: Vec<Hallazgo>, son: impl IntoIterator<Item = Hallazgo>) -> Vec<Hallazgo> {
    let (web, mut v): (Vec<Hallazgo>, Vec<Hallazgo>) = van.into_iter().partition(|h| h.puntos == -1);
    v.extend(son);
    v.sort_by_key(|h| -h.puntos);
    distintos(&mut v);
    v.truncate(ENTRAN - web.len());
    v.extend(web);
    v
}

// --- los dibujos: de a uno y sin apuro, los nombres no esperan ---

/// Las carpetas que se fueron abriendo: lo que se pidió para una que ya no se mira no se dibuja.
static VEZ: AtomicU32 = AtomicU32::new(0);

fn dibujante() -> &'static Sender<(String, Option<u32>)> {
    static D: OnceLock<Sender<(String, Option<u32>)>> = OnceLock::new();
    D.get_or_init(|| {
        let (s, r) = channel::<(String, Option<u32>)>();
        hilo("dibujante", move || {
            while let Ok((que, vez)) = r.recv() {
                let f = vez.is_none_or(|v| v == VEZ.load(Ordering::Relaxed)).then(|| retrato(&que));
                avisar(move |i| {
                    i.l.pedidos.remove(&que);
                    if let Some(f) = f {
                        i.l.dibujos.insert(que, f);
                        i.ensuciar(LUPA);
                    }
                });
            }
        });
        s
    })
}

impl Isla {
    fn pedir_dibujo(&mut self, que: &str, vez: Option<u32>) {
        if que.is_empty() || self.l.dibujos.contains_key(que) || !self.l.pedidos.insert(que.into()) {
            return;
        }
        if self.l.dibujos.len() > 700 {
            // Los de carpetas y búsquedas viejas.
            let hay: HashSet<&String> = self.l.tarjetas.iter().flatten().chain(&self.l.hallados).map(|h| &h.imagen).collect();
            self.l.dibujos.retain(|k, _| hay.contains(k));
        }
        _ = dibujante().send((que.into(), vez));
    }
    /// Cambiaron los que empiezan así: se piden de nuevo.
    pub fn olvidar_dibujos(&mut self, de: &str) {
        self.l.dibujos.retain(|k, _| !k.starts_with(de));
        for h in self.l.tarjetas.concat() {
            self.pedir_dibujo(&h.imagen, None);
        }
    }

    // --- abrir y cerrar ---

    /// Con una carpeta, directo a lo que tiene adentro.
    pub fn abrir_lupa(&mut self, en: &str) {
        self.abrir(false);
        catalogo::refrescar();
        if self.l.muda.take().is_some() {
            self.pintar_inicio();
        }
        self.l.apertura += 1;
        (self.l.visible, self.l.ida) = (true, false);
        self.l.entrada = en.into();
        self.abrir_aca(en);
        self.l.entro = 0;
        let (p, r) = (sistema::raton(), self.vistas[LUPA].r);
        self.l.raton = ((p.x - r.left) as f32, (p.y - r.top) as f32); // aparecer abajo del mouse quieto no es que él apunte
        for r in ROLLOS {
            self.rollos.entry(r).or_default().correr(0.);
        }
        self.l.campo.poner("");
        self.buscar();
        self.vistas[LUPA].ver(true);
        let h = self.vistas[LUPA].h.0 as isize;
        self.despues.push(Box::new(move || sistema::traer(hw(h))));
        self.ensuciar(LUPA);
    }
    /// Con `vuelve`, a la ventana que estaba adelante.
    pub fn cerrar_lupa(&mut self, vuelve: bool) {
        if !self.l.visible {
            return;
        }
        if self.apretado.as_ref().is_some_and(|a| a.v == LUPA) {
            self.se_perdio();
        }
        self.l.visible = false;
        self.marcar(None);
        self.ensuciar(LUPA);
        let cual = self.l.apertura;
        self.dentro_de(150, move |i| {
            if i.l.apertura == cual {
                (i.l.ida, i.l.muda) = (false, None);
                i.vistas[LUPA].ver(false);
                i.pintar_inicio();
            }
        });
        if vuelve {
            self.volver();
        }
    }
    /// Perdió el teclado: uno se fue a otro lado. Si es porque eligió algo, se cierra sola.
    pub fn salio_de_la_lupa(&mut self) {
        if !self.l.ida {
            self.cerrar_lupa(false);
        }
    }
    fn dejar_la_lupa(&mut self) {
        self.marcar(None);
        self.l.ida = true;
        let cual = self.l.apertura;
        self.dentro_de(350, move |i| {
            if i.l.apertura == cual {
                i.cerrar_lupa(false);
            }
        });
        self.ensuciar(LUPA);
    }

    /// Lo que hay para empezar. Mientras se la mira nada cambia de lugar: lo nuevo queda para la próxima vez.
    pub fn pintar_inicio(&mut self) {
        let c = &self.l.catalogo;
        for (i, v) in [self.sin_las_fijas(), c.carpetas.clone(), c.recientes.clone(), c.hilos.clone()].into_iter().enumerate() {
            if !self.l.visible || self.l.tarjetas[i].is_empty() {
                self.llenar(i, v);
            }
        }
    }
    /// Sus apps, sin las que ya están en la barra.
    fn sin_las_fijas(&self) -> Vec<Hallazgo> {
        let fijas: Vec<&App> = self.ventanas.apps.iter().filter(|a| a.fija).collect();
        let es = |h: &Hallazgo, a: &App| h.renglon.strip_prefix(TIENDA).is_some_and(|x| x.to_lowercase() == a.clave) || h.exe.as_ref().is_some_and(|x| !x.is_empty() && *x == a.exe);
        self.l.catalogo.sus_apps().into_iter().filter(|h| !fijas.iter().any(|a| es(h, a))).collect()
    }
    fn llenar(&mut self, i: usize, son: Vec<Hallazgo>) {
        if son == self.l.tarjetas[i] {
            return;
        }
        for h in &son {
            self.pedir_dibujo(&h.imagen, (i == ADENTRO).then(|| VEZ.load(Ordering::Relaxed)));
        }
        self.l.tarjetas[i] = son;
        self.ensuciar(LUPA);
    }

    // --- las carpetas ---

    /// Lo de adentro, en el lugar de las dos tarjetas de la derecha. Sin nada, vuelve a como empezó.
    fn abrir_aca(&mut self, r: &str) {
        let turno = VEZ.fetch_add(1, Ordering::Relaxed) + 1;
        self.l.pedidos.clear();
        self.marcar(None);
        self.l.entro = ahora();
        self.l.carpeta = r.into();
        self.ensuciar(LUPA);
        if r.is_empty() {
            return; // lo que había adentro se va fundiendo: queda hasta que se abra otra
        }
        self.l.titulo = Path::new(r).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        (self.l.tarjetas[ADENTRO], self.l.nota) = (vec![], "");
        self.rollos.entry(ROLLOS[ADENTRO]).or_default().correr(0.);
        let r = r.to_string();
        aparte(move || {
            let (son, titulo) = (de_adentro(&r), nombre_de_carpeta(&r));
            avisar(move |i| {
                if turno != VEZ.load(Ordering::Relaxed) {
                    return;
                }
                i.l.titulo = titulo;
                i.l.nota = match &son {
                    None => "No se puede leer",
                    Some(v) if v.is_empty() => "Vacía",
                    _ => "",
                };
                i.llenar(ADENTRO, son.unwrap_or_default());
                i.ensuciar(LUPA);
            });
        });
    }
    fn atras(&mut self) {
        let r = self.l.carpeta.clone();
        let mas_arriba = Path::new(&r).parent().map(|p| p.to_string_lossy().to_string());
        self.abrir_aca(&mas_arriba.filter(|_| r != self.l.entrada).unwrap_or_default());
    }

    // --- lo que se toca ---

    pub fn tocar_lupa(&mut self, q: Toca) {
        let uno = self.l.el_marcado(&self.rollos).map(|x| x.0.clone());
        match (q, uno) {
            (Toca::Punto(i, q), _) => {
                if let Some(k) = self.l.cual(i, q) {
                    self.tocar_punto(self.l.tarjetas[i][k].clone(), i);
                }
            }
            (Toca::Hallado(q), _) => {
                if let Some(h) = self.l.hallados.iter().find(|h| id(h) == q).cloned() {
                    self.ir(h);
                }
            }
            (Toca::Atras, _) => self.atras(),
            (Toca::AlExplorador, _) => {
                self.dejar_la_lupa();
                en_el_explorador(self.l.carpeta.clone(), false);
            }
            (Toca::Sacar, Some(h)) => {
                self.l.catalogo.sacar(&h.renglon);
                self.marcar(None);
                self.llenar(LAS_SUYAS, self.sin_las_fijas());
            }
            (Toca::Abrir | Toca::EnSuCarpeta, Some(h)) => {
                self.dejar_la_lupa();
                en_el_explorador(h.renglon, !h.carpeta);
            }
            (Toca::Dejar, Some(h)) => {
                self.marcar(None);
                aparte(move || {
                    let a = App::de(&h.renglon);
                    avisar(move |i| {
                        i.ventanas.poner(a, true, None);
                        ventanas::refrescar();
                        i.llenar(LAS_SUYAS, i.sin_las_fijas());
                        i.ensuciar(BARRA);
                    });
                });
            }
            _ => {}
        }
    }
    /// Una carpeta se abre ahí mismo; tocada de nuevo, o con doble clic, en el Explorador.
    fn tocar_punto(&mut self, h: Hallazgo, i: usize) {
        if i > CARPETAS && ahora() - self.l.entro < 400 {
            return; // el segundo toque de un doble clic, que ya cae sobre otra cosa
        }
        if !h.carpeta {
            return self.ir(h);
        }
        if i == CARPETAS {
            if h.renglon == self.l.carpeta {
                self.dejar_la_lupa();
                return en_el_explorador(h.renglon, false);
            }
            self.l.entrada = h.renglon.clone();
        }
        self.abrir_aca(&h.renglon);
    }
    /// Lo abre y desaparece.
    fn ir(&mut self, h: Hallazgo) {
        self.l.catalogo.sumar(&h.renglon);
        self.dejar_la_lupa();
        match h.abre {
            Abre::Ventana(v) => self.despues.push(Box::new(move || sistema::traer(hw(v)))),
            Abre::Web(d) => aparte(move || _ = sistema::abrir(&d, "")),
            Abre::Carpeta(r) => en_el_explorador(r, false),
            Abre::Eso => {
                let r = h.renglon.split('\t').next().unwrap_or("").to_string();
                if programita(&r) { en_el_explorador(r, true) } else { aparte(move || _ = sistema::abrir(&r, "")) }
            }
        }
    }

    // --- acomodar las apps ---

    /// Una de sus apps, llevada con el mouse, cambia de lugar ahí mismo: las demás se corren y le abren uno. Afuera de su tarjeta la espera el de antes.
    /// Devuelve si sigue en la lupa: bajando hasta donde se escribe, ya va para la barra.
    pub fn acomodar_app(&mut self, a: &Apretado, p: (f32, f32)) -> bool {
        let Que::L(Toca::Punto(LAS_SUYAS, q)) = a.que else { return false };
        let v = &self.vistas[LUPA];
        let (x, y) = (p.0 - v.r.left as f32 / v.k, p.1 - v.r.top as f32 / v.k);
        let Some(k) = self.l.cual(LAS_SUYAS, q).filter(|_| y < ALTO - ENTRE - MUELLE) else { return false };
        if self.l.agarre().is_none() {
            self.marcar(None);
            self.poner_encima(None);
            self.l.muda = Some(Mudanza { cual: q, agarre: (a.de.0 - a.m.x, a.de.1 - a.m.y), estaba: k, raton: None, vez: 0 });
        }
        let Some(m) = &mut self.l.muda else { return false };
        m.raton = Some((x, y));
        let (agarre, mut va) = (m.agarre, m.estaba);
        if Marco::nuevo(EN[LAS_SUYAS], ARRIBA, ancho(LAS_SUYAS), ALTO_TARJETA).con(ENTRE).tiene(x, y) {
            let primera = Lupa::en_ventana(&self.rollos, LAS_SUYAS, 0);
            va = mas_cerca(x - agarre.0 - primera.x, y - agarre.1 - primera.y, self.l.tarjetas[LAS_SUYAS].len());
            let m = Lupa::en_su_lista(LAS_SUYAS, va);
            self.rollos.entry(ROLLOS[LAS_SUYAS]).or_default().que_se_vea(m.y, m.aba());
        }
        self.l.correr_app(k, va);
        self.ensuciar(LUPA);
        true
    }
    /// Se soltó la que cambiaba de lugar: queda ahí para siempre o, si no `queda`, vuelve a donde estaba. Devuelve si había una: entonces no fue un toque.
    pub fn soltar_app(&mut self, queda: bool) -> bool {
        let Some(m) = self.l.muda.as_mut().filter(|m| m.raton.is_some()) else { return false };
        let vez = ventanas::numero();
        (m.raton, m.vez) = (None, vez);
        let (q, estaba) = (m.cual, m.estaba);
        if let Some(k) = self.l.cual(LAS_SUYAS, q).filter(|k| *k != estaba) {
            if queda {
                let v = &self.l.tarjetas[LAS_SUYAS];
                self.l.catalogo.mudar(&v[k].renglon, v.get(k + 1).map(|h| h.renglon.as_str()));
            } else {
                self.l.correr_app(k, estaba);
            }
        }
        self.dentro_de(600, move |i| {
            if i.l.muda.as_ref().is_some_and(|m| m.vez == vez) {
                i.l.muda = None; // ya llegó: vuelve a estar con las otras
                i.ensuciar(LUPA);
            }
        });
        self.ensuciar(LUPA);
        true
    }

    // --- apuntar ---

    fn marcar(&mut self, q: Option<(usize, u64)>) {
        if q != self.l.marcado || self.l.opciones {
            (self.l.marcado, self.l.opciones) = (q, false);
            self.ensuciar(LUPA);
        }
    }
    /// El mouse anduvo por la lupa; sin lugar, se fue. Que la lista se corra abajo de él no es apuntar.
    pub fn apuntar_en_la_lupa(&mut self, en: Option<(f32, f32)>, q: Option<&Que>) {
        let p = en.unwrap_or((-1., -1.));
        if p == std::mem::replace(&mut self.l.raton, p) || self.l.opciones {
            return;
        }
        let k = self.vistas[LUPA].k;
        match q {
            Some(Que::L(Toca::Punto(i, x))) => self.marcar(Some((*i, *x))),
            Some(Que::L(Toca::Hallado(x))) => {
                if let Some(n) = self.l.hallados.iter().position(|h| id(h) == *x)
                    && n != self.l.elegido
                {
                    self.l.elegido = n;
                    self.ensuciar(LUPA);
                }
            }
            _ if !Marco::nuevo(EN[0], ARRIBA, ANCHO - 2. * EN[0], ALTO_TARJETA).tiene(p.0 / k, p.1 / k) => self.marcar(None),
            _ => {}
        }
    }
    /// Con las opciones a la vista, tocar afuera sólo las cierra. Devuelve si era eso.
    pub fn apreto_en_la_lupa(&mut self, q: Option<&Que>) -> bool {
        let sobra = self.l.opciones && !matches!(q, Some(Que::L(Toca::Sacar | Toca::Abrir | Toca::EnSuCarpeta | Toca::Dejar)));
        if sobra {
            self.marcar(None);
        }
        sobra
    }
    pub fn derecho_en_la_lupa(&mut self, q: Option<Que>) {
        self.marcar(None);
        if let Some(Que::L(Toca::Punto(i, x))) = q
            && self.l.cual(i, x).is_some_and(|k| !self.l.tarjetas[i][k].renglon.is_empty())
        {
            (self.l.marcado, self.l.opciones) = (Some((i, x)), true);
            self.ensuciar(LUPA);
        }
    }

    /// Con las flechas, a lo más cercano para ese lado. Desde donde se escribe se entra por abajo, y bajando de más se vuelve.
    fn moverse(&mut self, x: f32, y: f32) {
        let l = &self.l;
        let son: Vec<(usize, usize, Marco)> = (0..5).filter(|i| l.esta(*i)).flat_map(|i| (0..l.tarjetas[i].len()).map(move |k| (i, k))).map(|(i, k)| (i, k, Lupa::en_ventana(&self.rollos, i, k))).collect();
        let medio = |m: &Marco| (m.x + m.w / 2., m.y + m.h / 2.);
        let ven = son.iter().filter(|s| s.2.y > ARRIBA - 2. && s.2.aba() < ARRIBA + ALTO_TARJETA + 2.);
        let cerca = |v: Vec<(f32, usize, usize)>| v.into_iter().min_by(|a, b| a.0.total_cmp(&b.0)).map(|v| (v.1, v.2));
        let de = l.marcado.and_then(|(i, q)| son.iter().find(|s| s.0 == i && l.cual(i, q) == Some(s.1)));
        let va = match de {
            None if y > 0. => return,
            None => cerca(ven.map(|s| ((ARRIBA + ALTO_TARJETA - s.2.aba()) * 4. + (medio(&s.2).0 - ANCHO / 2.).abs(), s.0, s.1)).collect()),
            Some(d) => {
                let (c, w) = (medio(&d.2), d.2.w / 2.);
                let falta = |s: &(usize, usize, Marco)| (medio(&s.2).0 - c.0, medio(&s.2).1 - c.1);
                if x != 0. {
                    cerca(ven.filter(|s| falta(s).0 * x > w).map(|s| (falta(s).0 * x + 3. * falta(s).1.abs(), s.0, s.1)).collect())
                } else {
                    cerca(son.iter().filter(|s| s.0 == d.0 && falta(s).1 * y > 1. && falta(s).0.abs() < w).map(|s| (falta(s).1 * y, s.0, s.1)).collect())
                }
            }
        };
        match va {
            Some((i, k)) => {
                let m = Lupa::en_su_lista(i, k);
                self.rollos.entry(ROLLOS[i]).or_default().que_se_vea(m.y, m.aba());
                self.marcar(Some((i, id(&self.l.tarjetas[i][k]))));
            }
            None if y > 0. => self.marcar(None),
            None => {}
        }
    }

    // --- el teclado ---

    pub fn tecla_en_la_lupa(&mut self, t: VIRTUAL_KEY) {
        if !self.l.visible || self.l.ida {
            return;
        }
        if self.apretado.is_some() {
            // Con el mouse apretado el teclado espera; Escape suelta lo que sea, y no fue un toque.
            if t == VK_ESCAPE {
                self.se_perdio();
            }
            return;
        }
        let (empieza, vuelve) = (self.l.empieza(), sistema::apretada(VK_SHIFT));
        match t {
            VK_ESCAPE => {
                if self.l.opciones {
                    self.marcar(None);
                } else if !self.l.campo.vacio() {
                    self.l.campo.poner("");
                    self.buscar();
                } else if !self.l.carpeta.is_empty() {
                    self.abrir_aca("");
                } else {
                    self.cerrar_lupa(true);
                }
            }
            VK_LEFT if empieza => self.moverse(-1., 0.),
            VK_RIGHT if empieza => self.moverse(1., 0.),
            VK_TAB if empieza => self.moverse(if vuelve { -1. } else { 1. }, 0.),
            VK_UP if empieza => self.moverse(0., -1.),
            VK_DOWN if empieza => self.moverse(0., 1.),
            VK_RETURN if empieza => {
                if let Some((i, q)) = self.l.marcado {
                    self.tocar_lupa(Toca::Punto(i, q));
                }
            }
            VK_BACK if self.l.campo.vacio() => {
                if !self.l.carpeta.is_empty() {
                    self.atras();
                }
            }
            VK_UP | VK_DOWN | VK_TAB => {
                let sube = t == VK_UP || t == VK_TAB && !vuelve;
                self.l.elegido = if sube { (self.l.elegido + 1).min(self.l.hallados.len().saturating_sub(1)) } else { self.l.elegido.saturating_sub(1) };
            }
            VK_RETURN => {
                if let Some(h) = self.l.hallados.get(self.l.elegido).cloned() {
                    self.ir(h);
                }
            }
            _ => {
                let era = self.l.campo.texto();
                self.l.campo.tecla(t, self.vistas[LUPA].h);
                if era != self.l.campo.texto() {
                    self.buscar();
                }
            }
        }
        self.ensuciar(LUPA);
    }
    pub fn letra_en_la_lupa(&mut self, c: u16) {
        if self.l.visible && !self.l.ida && self.apretado.is_none() && self.l.campo.letra(c) {
            self.buscar();
            self.ensuciar(LUPA);
        }
    }
    /// El mouse en el campo pone el cursor; si sigue apretado, elige.
    pub fn mouse_en_la_lupa(&mut self, x: f32, sigue: bool) {
        let c = &mut self.l.campo;
        if sigue { c.arrastrar(&self.letras, DEL_CAMPO, x) } else { c.apretar(&self.letras, DEL_CAMPO, x) }
        self.ensuciar(LUPA);
    }

    // --- buscar ---

    fn buscar(&mut self) {
        self.l.pedido += 1;
        let (turno, texto) = (self.l.pedido, self.l.campo.texto().trim().to_string());
        self.marcar(None);
        self.l.elegido = 0;
        if texto.is_empty() {
            return self.mostrar_hallados(vec![]);
        }
        let p = palabras(&texto);
        let ya = self.rapidos(&texto, &p);
        // Los archivos salen de una base: si contesta tarde se suman, y mientras tanto quedan los de antes que siguen sirviendo.
        let quedan = self.l.hallados.iter().filter(|h| h.renglon.as_bytes().get(1) == Some(&b':')).map(|h| Hallazgo { puntos: parecido(&h.que, &p) - 12, ..h.clone() }).filter(|h| h.puntos > -12);
        let v = mezclar(ya.clone(), quedan);
        self.mostrar_hallados(v);
        self.dentro_de(90, move |i| {
            if turno == i.l.pedido {
                aparte(move || {
                    let son = if texto.chars().count() > 1 { archivos(&p) } else { vec![] };
                    avisar(move |i| {
                        if turno == i.l.pedido {
                            i.mostrar_hallados(mezclar(ya, son));
                        }
                    });
                });
            }
        });
    }
    /// Lo que ya está en memoria: ventanas, hilos y apps. La web cierra siempre la lista.
    fn rapidos(&self, texto: &str, p: &[String]) -> Vec<Hallazgo> {
        let mut v = vec![];
        for a in &self.ventanas.apps {
            for h in &a.ventanas {
                let que = sistema::titulo(hw(*h));
                let n = parecido(&que, p).max(if a.ventanas.len() == 1 { parecido(&a.nombre, p) } else { 0 });
                if n > 0 {
                    v.push(Hallazgo { que, donde: "abierta".into(), imagen: a.imagen.clone(), renglon: a.renglon.clone(), puntos: n + 6, abre: Abre::Ventana(*h), ..Default::default() });
                }
            }
        }
        for h in &self.l.catalogo.hilos {
            let n = parecido(&h.que, p);
            if n > 0 {
                v.push(Hallazgo { puntos: n + 8, ..h.clone() });
            }
        }
        for (nombre, id) in &self.l.catalogo.apps {
            let n = parecido(nombre, p);
            if n > 0 {
                let r = format!("{TIENDA}{id}");
                v.push(Hallazgo { que: nombre.clone(), donde: "app".into(), imagen: r.clone(), renglon: r, puntos: n + 4, ..Default::default() });
            }
        }
        if let Some(d) = direccion(texto) {
            v.push(Hallazgo { que: texto.into(), donde: "abrir".into(), puntos: 999, abre: Abre::Web(d), ..Default::default() });
        }
        v.push(Hallazgo { que: texto.into(), donde: "Google".into(), puntos: -1, abre: Abre::Web(format!("https://www.google.com/search?q={}", escapado(texto))), ..Default::default() });
        v
    }
    /// El que estaba elegido lo sigue estando, aunque cambie de lugar.
    fn mostrar_hallados(&mut self, v: Vec<Hallazgo>) {
        let era = self.l.hallados.get(self.l.elegido).map(id).filter(|_| self.l.elegido > 0);
        self.l.elegido = era.and_then(|e| v.iter().position(|h| id(h) == e)).unwrap_or(0);
        for h in &v {
            self.pedir_dibujo(&h.imagen, None);
        }
        self.l.hallados = v;
        self.ensuciar(LUPA);
    }

    /// Para mirarla sin prenderla: con esto escrito o, con «carpeta:», adentro de una de las suyas; y uno marcado, con sus opciones o sin ellas.
    pub fn ensayar_lupa(&mut self, escribe: &str, marca: Option<(usize, usize, bool)>) {
        (self.l.visible, self.l.ida) = (true, false);
        self.pintar_inicio();
        let r = escribe.strip_prefix("carpeta:").and_then(|c| self.l.tarjetas[CARPETAS].iter().find(|h| h.que == c)).map(|h| h.renglon.clone()).unwrap_or_default();
        self.l.campo.poner(if escribe.starts_with("carpeta:") { "" } else { escribe });
        self.l.entrada = r.clone();
        self.abrir_aca(&r);
        self.buscar();
        if let Some((i, k, opciones)) = marca {
            (self.l.marcado, self.l.opciones) = (self.l.tarjetas[i].get(k).map(|h| (i, id(h))), opciones);
        }
        self.ensuciar(LUPA);
    }
}

/// La muestra; con `elegido`, abre donde está y la deja marcada.
pub fn en_el_explorador(r: String, elegido: bool) {
    aparte(move || _ = sistema::abrir("explorer.exe", &format!("{}\"{r}\"", if elegido { "/select," } else { "" })));
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn el_lugar_mas_cercano() {
        let en = |c: f32, f: f32| mas_cerca(LADO_APP * c, LADO_APP * f, 12);
        assert_eq!([en(0., 0.), en(4., 1.), en(1., 2.)], [0, 9, 11]);
        // Hasta la mitad del camino es el suyo; más allá, el de al lado.
        assert_eq!([en(1.4, 0.), en(1.6, 0.), en(0., 0.6)], [1, 2, 5]);
        // Pasarse para un costado no cambia de renglón, y después de la última no hay nada.
        assert_eq!([en(-0.7, 1.), en(4.8, 0.), en(3., 2.), en(2., 5.)], [5, 4, 11, 11]);
    }
}
