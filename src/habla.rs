//! Che en la PC: el mismo del teléfono. Su botón lo llama, y se le habla o se le escribe en una caja como la de la lupa. Arriba va lo que se dicen: lo de uno a la derecha, sin globos, lo
//! último es lo que se lee y para arriba se apaga. Tocarlo abre la charla entera. Si Che muestra una foto va ahí, como otra cosa que dijo, y tocarla la agranda. Si estaban hablando y uno
//! se va a otra ventana, sigue en la esquina.
//! El oído, la voz y la cabeza son el motor (`che`), que corre aparte: si se cae, la barra ni se entera. Con él se habla en renglones de JSON.
use crate::barra::{ENTRE, MUELLE};
use crate::campo::*;
use crate::config::config;
use crate::cosa;
use crate::json::Json;
use crate::letras::*;
use crate::*;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};

pub const ANCHO: f32 = 940.;
pub const ALTO: f32 = 780.;
/// Lo que mide la ventana de la esquina.
pub const ESQUINERA: (f32, f32) = (720., 760.);
const CAJA: f32 = 640.;
const A_LA_CAJA: f32 = (ANCHO - CAJA) / 2.;
/// Lo más alta que se hace la charla entera, y desde cuánto se olvida lo de más atrás.
const DE_LA_CHARLA: f32 = 600.;
const MEMORIA: f32 = 8000.;
/// Desde cuánto más abajo sube todo.
const HUNDIDA: f32 = MUELLE + 30.;
const DEL_CAMPO: Letra = letra(17.);
const PASTILLA: (f32, f32) = (107., 40.);
const ROLLO: &str = "la charla entera";
const BORRADOR: &str = "borrador.txt";

/// Lo que se toca.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Toca {
    Campo,
    Oye,
    /// Lo que se van diciendo: abre la charla entera, y la flecha la vuelve a achicar.
    Charla,
    Achicar,
    /// Una foto, por su archivo.
    Foto(String),
    /// La que se ve en grande, y lo que tiene atrás.
    Grande,
    Atras,
    // en la esquina
    Volver,
    Cortar,
}

/// Está configurado: hay un Che del otro lado.
pub fn hay() -> bool {
    config("che.cable").hay()
}

// --- el motor ---

/// Lo que cambia treinta veces por segundo: se lee de acá, sin hacer fila.
#[derive(Default)]
struct Voz {
    nivel: AtomicU32,
    estado: AtomicU8,
}
impl Voz {
    fn nivel(&self) -> f32 {
        f32::from_bits(self.nivel.load(Ordering::Relaxed))
    }
    /// Oye (0), piensa (1) o habla (2).
    fn estado(&self) -> u8 {
        self.estado.load(Ordering::Relaxed)
    }
    fn poner(&self, nivel: f32, estado: u8) {
        self.nivel.store(nivel.to_bits(), Ordering::Relaxed);
        self.estado.store(estado, Ordering::Relaxed);
    }
}

/// Por dónde se le dicen las cosas: el número de la llamada, si es una, y el renglón.
pub type Cola = Sender<(u32, String)>;

/// Se prende cuando se le pide algo, y se va solo cuando hace rato que nadie lo llama.
#[derive(Default)]
struct Motor {
    cola: Option<Cola>,
    voz: Arc<Voz>,
    /// Cuántas veces se lo llamó: lo que cuente de una llamada anterior ya no importa.
    llamada: u32,
}
impl Motor {
    /// `che`: a qué hora terminó de decir «che», si lo llamó así.
    fn llamar(&mut self, oye: bool, che: u64) {
        self.llamada += 1;
        let n = self.llamada;
        self.encolar(n, cosa! { "que" => "llamar", "oye" => oye, "n" => n, "che" => che });
    }
    fn mandar(&mut self, que: Json) {
        self.encolar(0, que);
    }
    fn encolar(&mut self, n: u32, que: Json) {
        let voz = &self.voz;
        let cola = self.cola.get_or_insert_with(|| {
            let ((va, llega), voz) = (channel(), voz.clone());
            hilo("che, órdenes", move || llevar(llega, voz));
            va
        });
        _ = cola.send((n, que.to_string()));
    }
    fn pedir(&mut self, que: &str) {
        self.mandar(cosa! { "que" => que });
    }
}
fn llevar(llega: Receiver<(u32, String)>, voz: Arc<Voz>) {
    let mut motor: Option<(Child, ChildStdin, Arc<AtomicU32>)> = None;
    for (n, l) in llega {
        let fue = (0..2).any(|_| {
            if !motor.as_mut().is_some_and(|m| matches!(m.0.try_wait(), Ok(None))) {
                motor = prender(&voz);
            }
            let fue = motor.as_mut().is_some_and(|m| {
                m.2.fetch_max(n, Ordering::AcqRel);
                writeln!(m.1, "{l}").and_then(|_| m.1.flush()).is_ok()
            });
            if !fue {
                motor = None;
            }
            fue
        });
        if !fue {
            nombre::devolver();
            avisar(|i| i.de_che(cosa! { "que" => "dice", "t" => "No arranca" }));
        }
    }
}
/// Con él va el número de la última llamada que se le hizo.
fn prender(voz: &Arc<Voz>) -> Option<(Child, ChildStdin, Arc<AtomicU32>)> {
    const SIN_CONSOLA: u32 = 0x0800_0000;
    let p = std::env::current_exe().and_then(|yo| Command::new(yo).arg("--che").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(SIN_CONSOLA).spawn());
    let mut p = p.map_err(|e| anotar(format!("Che no arranca: {e}"))).ok()?;
    let (entra, sale, voz, llamada) = (p.stdin.take()?, p.stdout.take()?, voz.clone(), Arc::new(AtomicU32::new(0)));
    let suya = llamada.clone();
    hilo("che, lo que cuenta", move || {
        for d in BufReader::new(sale).lines().map_while(std::result::Result::ok).filter_map(|l| Json::leer(&l)) {
            if d.en("que").texto() == "nivel" {
                voz.poner(d.en("v").num().unwrap_or(0.) as f32, d.en("e").num().unwrap_or(0.) as u8);
            } else {
                avisar(move |i| i.de_che(d));
            }
        }
        voz.poner(0., 0);
        let n = suya.load(Ordering::Acquire);
        avisar(move |i| i.de_che(cosa! { "que" => "salio", "n" => n }));
    });
    Some((p, entra, llamada))
}

// --- la cuerda ---

/// Un pedazo de cuerda quieto, para el botón. Entra en un cuadrado de 24.
pub const CUERDA: &str = "M2,12 C4.4,12 5,9.6 6.6,7.4 C8.2,5.2 9.8,5.8 11.2,9 C12.4,11.8 13,15.6 14.8,17.4 C16.4,18.8 17.8,17 19,14.6 C19.8,13 20.6,12 22,12";
/// Los dos micrófonos y la flecha son de Lucide (TERCEROS.md).
const MICROFONO: &str = "M12,19 V22 M19,10 V12 A7,7 0 0 1 5,12 V10 M12,2 A3,3 0 0 1 15,5 V12 A3,3 0 0 1 9,12 V5 A3,3 0 0 1 12,2 Z";
const SIN_MICROFONO: &str = "M12,19 V22 M15,9.34 V5 A3,3 0 0 0 9.32,3.67 M16.95,16.95 A7,7 0 0 1 5,12 V10 M18.89,13.23 A7,7 0 0 0 19,12 V10 M2,2 L22,22 M9,9 V12 A3,3 0 0 0 14.12,14.12";

/// Un poco más cerca de `a` en cada cuadro. `suave`: cuánto por segundo.
fn hacia(va: f32, a: f32, dt: f32, suave: f32) -> f32 {
    va + (a - va) * (1. - (-dt * suave).exp())
}

/// Su seña: vibra blanca con la voz de uno y ámbar con la de él, y una cuenta la recorre mientras piensa.
#[derive(Default)]
struct Cuerda {
    fuerza: f32,
    ambar: f32,
    piensa: f32,
    fase: f64,
}
impl Cuerda {
    fn pasar(&mut self, dt: f32, nivel: f32, estado: u8) {
        self.fuerza = hacia(self.fuerza, nivel, dt, if nivel > self.fuerza { 26. } else { 8. });
        self.ambar = hacia(self.ambar, (estado != 0) as u8 as f32, dt, 9.);
        self.piensa = hacia(self.piensa, (estado == 1) as u8 as f32, dt, 9.);
        self.fase += dt as f64;
    }
    fn dibujar(&self, l: &mut Lienzo, an: f32, al: f32) {
        const PUNTOS: usize = 48;
        let ritmo = |v: f64, mas: f64| (self.fase * v + mas).cos() as f32;
        let (medio, cuenta) = (al / 2., 0.5 - 0.42 * ritmo(2.5, 0.));
        let alto = (medio - 2.5) * (self.fuerza * 1.15).min(1.);
        let ondas = [(2., ritmo(9.5, 0.) * 0.52), (3., ritmo(15.1, 1.) * 0.36), (5., ritmo(24.7, 2.) * 0.24), (9., ritmo(38.3, 0.) * 0.10)];
        let respira = 1.3 * (self.fase * 1.7).sin() as f32;
        let v: Vec<(f32, f32)> = (0..=PUNTOS)
            .map(|i| {
                let u = i as f32 / PUNTOS as f32;
                let s = |n: f32| (std::f32::consts::PI * u * n).sin();
                let d = (u - cuenta) / 0.07;
                (u * an, medio + alto * ondas.iter().map(|(n, k)| s(*n) * k).sum::<f32>() + respira * s(1.) - self.piensa * 3. * (-d * d).exp() * s(1.))
            })
            .collect();
        let bola = v[(cuenta * PUNTOS as f32).round() as usize];
        let (t, brillo) = (TEXTO.hacia(ACENTO, self.ambar), 0.35 + 0.65 * (self.fuerza * 2.2).min(1.));
        l.cosa(Cosa::Hilo(v, an, [(5., t.al(0.10 * brillo)), (3., t.al(0.20 * brillo)), (1.6, t.al(0.45 + 0.55 * brillo))]));
        if self.piensa > 0.02 {
            for (r, a) in [(4., 0.235), (2.2, 1.)] {
                l.caja(Marco::nuevo(bola.0 - r, bola.1 - r, 2. * r, 2. * r), r, ACENTO.al(a * self.piensa));
            }
        }
    }
}

// --- lo que se dicen ---

const RENGLON: f32 = 29.;
/// De lo que se dijeron, cuánto queda a mano para cuando se levanta.
const GUARDA: usize = 24;
const DE_LOS_DICHOS: Letra = letra(22.).de_alto(RENGLON).fina();
/// Lo que separa dos cosas del mismo, y lo que uno dijo de lo que dijo el otro.
const ENTRE_DICHOS: f32 = 16.;
const ENTRE_LOS_DOS: f32 = 23.;
/// Cada cosa va en su globo, del color de la barra: se lee igual sobre lo que sea, y lo de alrededor queda como estaba. Lo que le sobra a la letra a los lados y arriba, y lo
/// redondo que es.
const GLOBO: (f32, f32) = (14., 6.);
const REDONDO: f32 = 18.;
/// Cuántos renglones se ven, y en cuántos de arriba se va. La letra se apaga de a poco: a los `LEJOS` renglones de lo último queda así de tenue. Con el mouse encima brilla todo, sube un poco
/// y se ve mucho más para arriba.
const SE_VE: (f32, f32) = (7.5, 20.);
const SE_VA: f32 = 2.5;
const LEJOS: (f32, f32) = (6., 0.38);
const SUBE: f32 = 7.;
/// Con la rueda se corre ahí mismo: cuánto por clic, y a los cuántos segundos de sacar el mouse vuelve a lo último. Una vuelta que llegó arriba no sigue de largo: la charla entera la abre
/// otra, que arranque después de esto.
const POR_CLIC: f32 = 3. * RENGLON;
const VUELVE: f32 = 2.5;
const OTRA_VUELTA: u64 = 300;
/// Lo que a cada uno le queda libre del lado del otro, y lo que mide un renglón.
const SANGRIA: f32 = 60.;
const COLUMNA: f32 = CAJA - 2. * GLOBO.0 - SANGRIA;
/// Dónde empieza la caja, dónde termina lo escrito y desde dónde ya no se ve.
const DE_LA_CAJA: f32 = ALTO - ENTRE - MUELLE;
const PISO: f32 = DE_LA_CAJA - ENTRE - GLOBO.1;
const TECHO: f32 = PISO - (1. + SE_VE.1) * RENGLON;

fn curva(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// Lo más alta que se ve una foto: entre lo que se van diciendo, y en la charla entera. Y lo redonda que es.
const DE_FOTO: (f32, f32) = (200., 360.);
const PUNTA: f32 = 16.;
const DEL_PIE: Letra = letra(13.).de_alto(18.);

/// Una foto que mostró: su archivo y qué es.
#[derive(Clone, PartialEq, Debug)]
struct Muestra {
    ruta: String,
    pie: String,
}
/// Separa lo escrito de las fotos, que van como «![qué es](su archivo)».
fn con_fotos(t: &str) -> (String, Vec<Muestra>) {
    let (mut queda, mut son, mut r) = (String::new(), vec![], t);
    while let Some((a, m, b)) = r.find("![").and_then(|a| {
        let m = a + r[a..].find("](")?;
        Some((a, m, m + r[m..].find(')')?))
    }) {
        queda += &r[..a];
        son.push(Muestra { pie: r[a + 2..m].trim().into(), ruta: r[m + 2..b].trim().into() });
        r = &r[b + 1..];
    }
    (format!("{queda}{r}").trim().into(), son)
}

/// Lo que se sabe del archivo de una foto.
#[derive(Default)]
struct Retrato {
    /// Lo que mide. En cero, todavía no se sabe.
    w: f32,
    h: f32,
    /// Sus puntos, mientras haga falta verla.
    foto: Option<Arc<Foto>>,
    /// Ya se la fue a buscar.
    viene: bool,
    no_esta: bool,
}
type Retratos = HashMap<String, Retrato>;

/// Una foto en su lugar, con su pie abajo. Sin alto, el archivo ya no está y queda el pie solo.
struct Cuadro {
    m: Marco,
    ruta: String,
    dice: String,
    pie: Option<Rc<Hecha>>,
}
/// Las que van juntas, en fila y a la misma altura. Devuelve también lo que ocupa todo de alto. `k`: cuántos puntos de la foto entran en uno nuestro.
fn colgar(l: &Letras, fotos: &[Muestra], hay: &Retratos, k: f32, (ancho, alto): (f32, f32)) -> (Vec<Cuadro>, f32) {
    const ENTRE_FOTOS: f32 = 8.;
    let mide: Vec<Option<(f32, f32)>> = fotos
        .iter()
        .map(|f| match hay.get(&f.ruta) {
            Some(r) if r.no_esta => None,
            Some(r) if r.h > 0. => Some(((r.w / r.h).clamp(0.45, 3.4), r.h / k)), // de una muy larga se ve un pedazo
            _ => Some((4. / 3., alto)),
        })
        .collect();
    let (juntas, aire) = (mide.iter().flatten().map(|m| m.0).sum::<f32>(), ENTRE_FOTOS * mide.iter().flatten().count().saturating_sub(1) as f32);
    let a = mide.iter().flatten().map(|m| m.1).fold(alto, f32::min).max(40.).min((ancho - aire) / juntas.max(0.01)).floor();
    let (mut x, mut ocupa) = (0., 0f32);
    let mut v: Vec<Cuadro> = fotos
        .iter()
        .zip(&mide)
        .map(|(f, mide)| {
            let m = mide.map_or(Marco::default(), |(p, _)| Marco::nuevo(x, 0., (p * a).round(), a));
            let dice = if f.pie.is_empty() && m.h == 0. { "La foto ya no está" } else { &f.pie };
            let pie = (!dice.is_empty()).then(|| l.armar(dice, DEL_PIE, if m.h > 0. && fotos.len() > 1 { m.w } else { ancho }, 2));
            if m.h > 0. {
                ocupa = ocupa.max(m.h + pie.as_ref().map_or(0., |p| p.h + 7.));
                x += m.w + ENTRE_FOTOS;
            }
            Cuadro { m, ruta: f.ruta.clone(), dice: dice.into(), pie }
        })
        .collect();
    // De las que ya no están queda el pie, abajo de las otras.
    for c in v.iter_mut().filter(|c| c.m.h == 0.) {
        c.m.y = if ocupa > 0. { ocupa + 4. } else { 0. };
        ocupa = c.m.y + c.pie.as_ref().map_or(0., |p| p.h);
    }
    (v, ocupa)
}
impl Cuadro {
    fn dibujar(&self, l: &mut Lienzo, (x, y): (f32, f32), hay: &Retratos, a: f32) {
        let m = self.m.corrido(x, y);
        if m.h > 0. {
            let que = Que::C(Toca::Foto(self.ruta.clone()));
            let si = l.toca(m, que.clone(), if self.dice.is_empty() { "Ver la foto en grande".into() } else { format!("Ver en grande: {}", self.dice) }, Papel::Boton);
            match hay.get(&self.ruta).and_then(|r| r.foto.as_ref()) {
                Some(f) => {
                    let llega = l.va_desde(("foto que llega", firma_de(&self.ruta)), 0., 1., Forma::Recta(160.));
                    l.cosa(Cosa::Foto(m, PUNTA, f.clone(), a * llega));
                }
                None => l.caja(m, PUNTA, Tinta(0x40808080).al(a)),
            }
            l.prender(m, PUNTA, &que, si);
            l.borde(m, PUNTA, BORDE.al(a));
        }
        if let Some(h) = &self.pie {
            let y = m.aba() + if m.h > 0. { 7. } else { 0. };
            l.cosa(Cosa::Texto(m.x + 6., y, h.clone(), SUAVE.al(a)));
        }
    }
}

/// Algo que se dijo. El cero es lo de uno; los de abajo de cero, algo que no lo dice ninguno de los dos, como que no anda el micrófono.
struct Dicho {
    id: i64,
    clave: u64,
    texto: String,
    /// Hasta qué letra se oyó.
    van: usize,
    letras: Rc<Hecha>,
    renglones: u32,
    /// Dónde está cada renglón y cuánto mide.
    lugares: Vec<(f32, f32, f32)>,
    /// Hasta qué renglón se muestra, y dónde se corta lo oído: en cuál y a qué distancia de su punta.
    hasta: u32,
    corte: Option<(f32, f32)>,
    /// Si en vez de decir algo mostró fotos: cuáles, dónde va cada una y lo que ocupan.
    fotos: Vec<Muestra>,
    cuadros: Vec<Cuadro>,
    alto: f32,
    /// Lo que va midiendo su globo, cuánto se ve, y dónde empieza lo escrito.
    an: f32,
    al: f32,
    ve: f32,
    brillo: f32,
    arriba: f32,
}
impl Dicho {
    fn alto(&self) -> f32 {
        if self.fotos.is_empty() { self.hasta as f32 * RENGLON } else { self.alto }
    }
    fn ancho(&self) -> f32 {
        let renglones = self.lugares.iter().take(self.hasta as usize).map(|r| r.2);
        let fotos = self.cuadros.iter().map(|c| c.m.der().max(c.pie.as_ref().map_or(0., |p| c.m.x + 12. + p.w)));
        renglones.chain(fotos).fold(0., f32::max).ceil()
    }
    /// En su globo, que crece desde abajo con lo suyo adentro. `alza`: cuánto se está mirando la charla. `techo`: ahí ya no se ve; el que sólo asoma el borde de abajo se va entero.
    fn dibujar(&self, l: &mut Lienzo, y0: f32, alza: f32, techo: f32, hay: &Retratos) {
        let (suyo, es_foto) = (self.id == 0, !self.fotos.is_empty());
        let ve = self.ve * curva((self.arriba + self.al + GLOBO.1 - techo) / (SE_VA * RENGLON));
        let (lado, punta, a) = (if es_foto { GLOBO.1 } else { GLOBO.0 }, if es_foto { PUNTA + GLOBO.1 } else { REDONDO }, ve * (self.brillo + (1. - self.brillo) * alza));
        let w = self.an + 2. * lado;
        let g = Marco::nuevo(if suyo { CAJA - w } else { 0. }, self.arriba.round() + y0 - GLOBO.1, w, self.al * self.ve + 2. * GLOBO.1);
        l.caja(g, punta, if suyo { ELEGIDA } else { FONDO }.al(ve));
        l.borde(g, punta, BORDE.al(ve));
        l.recortado(g.con(-GLOBO.1 / 2.), 0., |l| {
            let y = g.y + GLOBO.1;
            if es_foto {
                return self.cuadros.iter().for_each(|c| c.dibujar(l, (g.x + lado, y), hay, a));
            }
            let (x, tinta) = (if suyo { g.der() - lado - COLUMNA } else { lado }, if self.id < 0 { SUAVE } else { TEXTO });
            let Some((cy, cx)) = self.corte else { return l.cosa(Cosa::Texto(x, y, self.letras.clone(), tinta.al(a))) };
            // Lo que todavía no se oyó, más tenue: se dibuja dos veces, cada una por sus ventanitas.
            let (yc, sigue, tenue) = (y + cy, y + cy + RENGLON, tinta.al(0.5));
            for (m, t) in [(Marco::nuevo(g.x, g.y, w, yc - g.y), tinta), (Marco::nuevo(g.x, yc, x + cx - g.x, RENGLON), tinta), (Marco::nuevo(x + cx, yc, g.der() - x - cx, RENGLON), tenue), (Marco::nuevo(g.x, sigue, w, g.aba() - sigue), tenue)] {
                if m.w > 0. && m.h > 0. {
                    l.recortado(m, 0., |l| l.cosa(Cosa::Texto(x, y, self.letras.clone(), t.al(a))));
                }
            }
        });
    }
    /// Cuánto lo separa del que sigue.
    fn aire(&self, sigue: &Dicho) -> f32 {
        if (self.id == 0) != (sigue.id == 0) { ENTRE_LOS_DOS } else { ENTRE_DICHOS }
    }
}

/// Lo que se van diciendo, flotando sobre lo que haya abajo. El renglón de más abajo es el que se está diciendo; los de arriba se van apagando.
#[derive(Default)]
struct Dichos {
    son: Vec<Dicho>,
    /// Lo que uno está diciendo todavía.
    abierto: Option<u64>,
    cuenta: u64,
    avisos: i64,
    /// Desde cuál se ve.
    desde: usize,
    /// El mouse está encima, y cuánto va de eso.
    encima: bool,
    alza: f32,
    /// Cuánto se lo corrió para ver lo de antes, cuánto va de eso, cuándo giró la rueda y hace cuánto que no le interesa a nadie.
    corrida: f32,
    corrido: f32,
    giro: u64,
    solo: f32,
    /// El de más arriba de los que se ven, y dónde iría sin correr nada: corrido, se queda quieto aunque abajo sigan hablando.
    mira: Option<(u64, f32)>,
    /// Lo que ocupan las fotos que se acaban de mostrar: lo de más arriba se apaga igual que si no estuvieran.
    corre: f32,
}
impl Dichos {
    fn hay(&self) -> bool {
        !self.son.is_empty()
    }
    /// Es otra charla, y sigue donde quedó la de antes: lo que se dijeron se ve entero, y ya no cambia.
    fn siguen(&mut self) {
        const DE_ANTES: i64 = 1 << 40; // los números de lo que venga empiezan de nuevo
        self.abierto = None;
        self.son.retain(|d| d.id >= 0);
        for d in &mut self.son {
            (d.van, d.corte, d.hasta) = (usize::MAX, None, d.renglones);
            if d.id > 0 {
                d.id |= DE_ANTES;
            }
        }
    }
    /// Algo que se dijo antes, y no se estaba viendo.
    fn de_antes(&mut self, l: &Letras, suyo: bool, t: &str) {
        let ((t, fotos), id) = (con_fotos(t), if suyo { 0 } else { i64::MAX });
        if !t.is_empty() {
            let cual = self.nuevo(l, id);
            self.poner(l, cual, &t, usize::MAX);
        }
        self.mostrar(l, id, fotos);
    }
    /// Lo que muestra Che. Dónde va cada una lo dice `colgar`.
    fn mostrar(&mut self, l: &Letras, id: i64, fotos: Vec<Muestra>) {
        if !fotos.is_empty() {
            let cual = self.nuevo(l, id);
            self.son.iter_mut().filter(|d| d.clave == cual).for_each(|d| d.fotos = fotos.clone());
        }
    }
    fn colgar(&mut self, l: &Letras, hay: &Retratos, k: f32) {
        for d in self.son.iter_mut().filter(|d| !d.fotos.is_empty()) {
            (d.cuadros, d.alto) = colgar(l, &d.fotos, hay, k, (COLUMNA, DE_FOTO.0));
        }
    }
    /// Lo que va diciendo uno: cambia hasta que sale.
    fn suyo(&mut self, l: &Letras, t: &str, fin: bool) {
        if t.is_empty() {
            let cual = self.abierto.take();
            return self.son.retain(|d| Some(d.clave) != cual);
        }
        let cual = self.abierto.filter(|k| self.son.iter().any(|d| d.clave == *k)).unwrap_or_else(|| self.nuevo(l, 0));
        self.poner(l, cual, t, usize::MAX);
        self.abierto = (!fin).then_some(cual);
    }
    /// Lo que dice Che. `van`: hasta qué letra se oyó.
    fn che(&mut self, l: &Letras, id: i64, t: &str, van: usize) {
        if t.is_empty() {
            return self.son.retain(|d| d.id != id);
        }
        let cual = self.son.iter().find(|d| d.id == id).map(|d| d.clave).unwrap_or_else(|| self.nuevo(l, id));
        self.poner(l, cual, t, van);
    }
    fn avisar(&mut self, l: &Letras, t: &str) {
        self.avisos -= 1;
        let cual = self.nuevo(l, self.avisos);
        self.poner(l, cual, t, usize::MAX);
    }

    fn nuevo(&mut self, l: &Letras, id: i64) -> u64 {
        self.cuenta += 1;
        let d = Dicho { id, clave: self.cuenta, texto: String::new(), van: 0, letras: l.armar("", DE_LOS_DICHOS, COLUMNA, 1), renglones: 0, lugares: vec![], hasta: 0, corte: None, fotos: vec![], cuadros: vec![], alto: 0., an: 0., al: 0., ve: 0., brillo: 1., arriba: PISO };
        // Si uno ya empezó con lo que sigue, lo de Che va arriba de eso.
        let en = self.son.iter().position(|d| id > 0 && Some(d.clave) == self.abierto).unwrap_or(self.son.len());
        self.son.insert(en, d);
        if self.son.len() > GUARDA {
            self.son.remove(0);
        }
        self.cuenta
    }
    fn poner(&mut self, l: &Letras, cual: u64, t: &str, van: usize) {
        let Some(d) = self.son.iter_mut().find(|d| d.clave == cual) else { return };
        let van = van.min(t.chars().count());
        let van = if van == 0 { 0 } else { van + t.chars().skip(van).take_while(|c| *c != ' ').count() }; // la palabra que se está oyendo va entera
        if d.renglones > 0 && van == d.van && t == d.texto {
            return;
        }
        let suyo = d.id == 0;
        if t != d.texto {
            d.texto = t.into();
            d.letras = l.armar(t, if suyo { DE_LOS_DICHOS.a_la_derecha() } else { DE_LOS_DICHOS }, COLUMNA, 999);
            d.renglones = ((d.letras.h / RENGLON).round() as u32).max(1);
            d.lugares = d.letras.renglones();
        }
        let en = |n: usize| d.letras.donde(t.chars().take(n).map(char::len_utf16).sum());
        d.van = van;
        d.corte = (van < t.chars().count()).then(|| en(van)).map(|(x, y)| ((y / RENGLON).round() * RENGLON, x));
        let oido = (en(van.saturating_sub(1)).1 / RENGLON).round() as u32 + 1;
        d.hasta = if suyo { d.renglones } else { oido.max(d.hasta).min(d.renglones) };
    }

    /// Un cuadro más. Devuelve si ya está todo en su lugar.
    fn mover(&mut self, dt: f32) -> bool {
        let mut quieto = true;
        let mut va = |v: f32, a: f32, suave: f32, basta: f32| {
            if (a - v).abs() < basta {
                return a;
            }
            quieto = false;
            hacia(v, a, dt, suave)
        };
        self.solo = if self.encima { 0. } else { self.solo + dt };
        self.corrida = if self.solo > VUELVE { 0. } else { self.corrida.min(self.tope()) };
        self.alza = va(self.alza, (self.encima || self.corrida > 0.) as u8 as f32, 11., 0.004);
        self.corrido = va(self.corrido, self.corrida, 14., 0.5);
        let recien: f32 = self.son.iter().rev().take(2).filter(|d| !d.fotos.is_empty()).map(|d| d.alto + ENTRE_DICHOS).sum();
        self.corre = va(self.corre, recien, 14., 0.5);
        let (mut y, n) = (PISO, self.son.len());
        let mut mira = self.mira.take().filter(|m| self.son.iter().any(|d| d.clave == m.0));
        self.desde = 0;
        for i in (0..n).rev() {
            let aire = if i > 0 { self.son[i - 1].aire(&self.son[i]) } else { 0. };
            let d = &mut self.son[i];
            let (ancho, alto) = (d.ancho(), d.alto());
            d.an = if d.an == 0. { ancho } else { va(d.an, ancho, 18., 0.5) };
            d.al = if d.al == 0. { alto } else { va(d.al, alto, 14., 0.5) };
            d.ve = if d.ve < 1. && self.corrido > 0. && n - i > 2 { 1. } else { va(d.ve, 1., 11., 0.01) }; // lo de antes ya estaba: sólo crece lo que se acaba de decir
            d.arriba = y - d.al * d.ve;
            y = d.arriba - aire * d.ve;
            if let Some((_, era)) = mira.take_if(|m| m.0 == d.clave) {
                let crecio = era - d.arriba;
                (self.corrida, self.corrido) = (self.corrida + crecio, self.corrido + crecio);
            }
            if mira.is_none() && y + self.corrido < TECHO - self.corre {
                self.desde = i; // los de más arriba ya no se ven
                break;
            }
        }
        self.mira = self.son.get(self.desde).filter(|_| self.corrida > 0.).map(|d| (d.clave, d.arriba));
        for d in &mut self.son[self.desde..] {
            let lejos = (PISO - self.corre - d.arriba - d.al) / RENGLON; // una foto recién mostrada no cuenta: se mira, y no apaga lo de arriba
            d.brillo = va(d.brillo, 1. - (1. - LEJOS.1) * curva(lejos / LEJOS.0), 8., 0.01);
            d.arriba += self.corrido;
        }
        quieto
    }

    /// Hasta dónde se corre: ahí ya se lee entero lo más viejo que hay a mano.
    fn tope(&self) -> f32 {
        let mide = self.son.iter().map(Dicho::alto).sum::<f32>() + self.son.windows(2).map(|w| w[0].aire(&w[1])).sum::<f32>();
        (mide - self.corre - (1. + SE_VE.1 - SE_VA) * RENGLON).max(0.)
    }
    /// Devuelve si se corrió, o si es la misma vuelta que lo trajo hasta la punta.
    fn rodar(&mut self, clics: f32) -> bool {
        let sigue = ahora() - std::mem::replace(&mut self.giro, ahora()) < OTRA_VUELTA;
        let va = (self.corrida + clics * POR_CLIC).clamp(0., self.tope());
        self.solo = 0.;
        std::mem::replace(&mut self.corrida, va) != va || sigue
    }
    /// Cuántos quedaron abajo de lo que se ve.
    fn abajo(&self) -> usize {
        self.son.iter().rev().take_while(|d| self.corrida > 0. && d.arriba > PISO - RENGLON).filter(|d| d.id >= 0).count()
    }
    fn al_final(&mut self) {
        (self.corrida, self.corrido, self.mira) = (0., 0., None);
    }

    /// Desde dónde para arriba ya no se ve.
    fn techo(&self) -> f32 {
        PISO - self.corre - (1. + SE_VE.0 + (SE_VE.1 - SE_VE.0) * self.alza) * RENGLON
    }

    fn dibujar(&self, l: &mut Lienzo, hay: &Retratos) {
        if !self.hay() {
            return;
        }
        let (cielo, sube) = ((((TECHO - self.corre) / 48.).floor() * 48.).max(0.), if self.encima { SUBE } else { 0. });
        let m = Marco::nuevo(A_LA_CAJA, cielo, CAJA, PISO + GLOBO.1 + SUBE - cielo);
        let c = l.capa("che, dichos", m.corrido(0., -sube), 0., |l| {
            let (y0, techo, piso) = (-m.y, self.techo(), PISO + GLOBO.1);
            let ve = self.son[self.desde..].iter().map(|d| d.arriba - GLOBO.1).fold(PISO, f32::min).max(techo);
            l.toca(Marco::nuevo(0., ve + y0, m.w, piso + sube - ve), Que::C(Toca::Charla), "Ver la charla entera", Papel::Boton);
            // En las puntas se va: arriba siempre, y contra la caja sólo si se lo corrió. Cada paso, con su lugar entre el techo y el piso.
            let (alto, borde) = (piso - techo, 34. * (self.corrido / RENGLON).min(1.));
            let arriba = (0..=6).map(|i| i as f32 / 6.).map(|t| (t * SE_VA * RENGLON / alto, curva(t)));
            let abajo = [(1. - borde / alto, 1.), (1. - borde / 2. / alto, 0.5), (1., 0.)].into_iter().filter(|_| borde > 0.);
            l.cosa(Cosa::Mascara(Marco::nuevo(0., 0., m.w, m.h), [(0., techo + y0), (0., piso + y0)], arriba.chain(abajo).collect()));
            self.son[self.desde..].iter().for_each(|d| d.dibujar(l, y0, self.alza, techo, hay));
            l.cosa(Cosa::Suelta);
        });
        c.mueve.1 = RESORTE;
    }
}

/// Una charla de antes: cuándo fue, si fue en el teléfono y qué se dijeron. El que va con `true` es uno.
struct Pasada {
    t: i64,
    celu: bool,
    son: Vec<(bool, String)>,
    /// Terminó recién: del otro lado puede no figurar todavía.
    recien: bool,
}
/// «—lo que dijo él» y «**Che:** lo que dijo Che», un renglón cada uno; lo que no empieza así es la continuación.
fn partir(t: &str) -> Vec<(bool, String)> {
    let mut v: Vec<(bool, String)> = vec![];
    for r in t.lines() {
        if let Some(x) = r.strip_prefix('—') {
            v.push((true, x.trim().into()));
        } else if let Some(x) = r.strip_prefix("**Che:**") {
            v.push((false, x.replace(" (lo cortó)", "").trim().into()));
        } else if let Some(u) = v.last_mut().filter(|_| !r.trim().is_empty()) {
            u.1 += &format!("\n{r}");
        }
    }
    v
}

/// Lo que hay en la charla entera, cada cosa en su lugar. Lo de uno va en un globo; lo de Che, suelto.
enum Puesto {
    Texto(f32, f32, Rc<Hecha>, Tinta),
    Globo(Marco),
    Cuadro(f32, f32, Cuadro),
}
impl Puesto {
    fn bajar(self, b: f32) -> Puesto {
        match self {
            Puesto::Texto(x, y, h, t) => Puesto::Texto(x, y + b, h, t),
            Puesto::Globo(m) => Puesto::Globo(m.corrido(0., b)),
            Puesto::Cuadro(x, y, c) => Puesto::Cuadro(x, y + b, c),
        }
    }
    fn dibujar(&self, l: &mut Lienzo, hay: &Retratos) {
        match self {
            Puesto::Texto(x, y, h, t) => l.cosa(Cosa::Texto(*x, *y, h.clone(), *t)),
            Puesto::Globo(m) => l.caja(*m, 18., ELEGIDA),
            Puesto::Cuadro(x, y, c) => c.dibujar(l, (*x, *y), hay, 1.),
        }
    }
}
/// La charla entera: qué hay, lo que mide de alto, y dónde termina cada cosa que se dijo, de la última para atrás.
struct Entera {
    son: Vec<Puesto>,
    largo: f32,
    terminan: Vec<f32>,
}
const LEIDA: Letra = letra(16.).de_alto(24.);
const FLECHA: &str = "M6,9 L12,15 L18,9";

/// La foto en grande, sobre todo lo demás.
struct Grande {
    ruta: String,
    /// La chica, hasta que llega la entera.
    foto: Arc<Foto>,
    mide: (f32, f32),
    /// De dónde salió, en la pantalla: de ahí crece y ahí vuelve.
    de: Marco,
    zoom: f32,
    /// Cuánto se corrió del medio.
    corrida: (f32, f32),
    /// Dónde se la agarró, cuánto estaba corrida, y si ya se movió: entonces no fue un clic.
    agarre: Option<((f32, f32), (f32, f32), bool)>,
    se_va: bool,
}
impl Grande {
    /// Con cuánto entra entera en la pantalla. Una chica no se estira más del doble.
    fn entra(&self, (w, h): (f32, f32)) -> f32 {
        const LIBRE: f32 = 48.;
        ((w - 2. * LIBRE) / self.mide.0).min((h - 2. * LIBRE) / self.mide.1).min(2.)
    }
    fn marco(&self, p: (f32, f32)) -> Marco {
        let e = self.entra(p) * self.zoom;
        let (an, al) = (self.mide.0 * e, self.mide.1 * e);
        Marco::nuevo((p.0 - an) / 2. + self.corrida.0, (p.1 - al) / 2. + self.corrida.1, an, al)
    }
    /// Que no se vaya de la pantalla: para el lado que entra entera, queda en el medio.
    fn acotar(&mut self, p: (f32, f32)) {
        let m = self.marco(p);
        let (x, y) = (((m.w - p.0) / 2.).max(0.), ((m.h - p.1) / 2.).max(0.));
        self.corrida = (self.corrida.0.clamp(-x, x), self.corrida.1.clamp(-y, y));
    }
    /// Lo que está abajo del mouse sigue ahí.
    fn acercar(&mut self, cuanto: f32, (x, y): (f32, f32), p: (f32, f32)) {
        let va = (self.zoom * cuanto).clamp(1., (4. / self.entra(p)).max(4.));
        let k = 1. - va / self.zoom;
        let (cx, cy) = (p.0 / 2. + self.corrida.0, p.1 / 2. + self.corrida.1);
        self.corrida = (self.corrida.0 + (x - cx) * k, self.corrida.1 + (y - cy) * k);
        (self.zoom, self.agarre) = (va, None);
        self.acotar(p);
    }
}

// --- todo junto ---

#[derive(Default)]
pub struct Habla {
    motor: Motor,
    /// Hay una charla, a la vista o en la esquina.
    charla: bool,
    oyendo: bool,
    /// Lo que uno está diciendo todavía puede cambiar.
    dictando: bool,
    /// Le habló, o prendió el micrófono a mano. Al abrirla se prende solo, así que con eso no alcanza para saber que charla.
    hablada: bool,
    /// Cuándo alguno de los dos dijo algo.
    dijeron: u64,
    pub visible: bool,
    vez: u32,
    campo: Option<Campo>,
    cuerda: Cuerda,
    dichos: Dichos,
    /// Lo de esta charla: cero es lo de uno. Y las que ya tuvieron.
    dicho: Vec<(i64, String)>,
    antes: Vec<Pasada>,
    /// La charla entera, si se la está mirando.
    entera: Option<Entera>,
    /// Las fotos que nombra cualquiera de las dos.
    fotos: Retratos,
    grande: Option<Grande>,
    pub esquina: bool,
    /// El cuadro anterior.
    ultimo: f64,
}
impl Habla {
    /// Los segundos que pasaron desde el cuadro anterior.
    fn paso(&mut self) -> f32 {
        let ya = preciso();
        let dt = ya - std::mem::replace(&mut self.ultimo, ya);
        if dt > 0.2 { 0.016 } else { dt.min(0.05) as f32 }
    }
    fn latir(&mut self, quieta: bool) {
        let (nivel, estado) = (self.motor.voz.nivel(), self.motor.voz.estado());
        let dt = self.paso();
        if quieta {
            (0..40).for_each(|_| self.cuerda.pasar(0.02, nivel, estado));
            _ = (self.dichos.mover(10.), self.dichos.mover(10.));
            return;
        }
        self.cuerda.pasar(dt, nivel, estado);
        self.dichos.mover(dt);
    }

    /// Todo lo que se dijeron, acomodado de la última para atrás hasta donde entra.
    fn acomodar(&self, l: &Letras, k: f32) -> Entera {
        const W: f32 = CAJA - 2.;
        const LADO: f32 = 24.;
        /// De quién es, lo que ocupa de alto y lo que lleva.
        type Bloque = (Option<bool>, f32, Vec<Puesto>);
        let cuando = |t: &str| -> Bloque {
            let h = l.armar(t, letra(12.), W, 1);
            (None, h.h, vec![Puesto::Texto(((W - h.w) / 2.).round(), 0., h, SUAVE)])
        };
        // De abajo para arriba: primero lo último.
        let dicho = |suyo: bool, t: &str| -> Vec<Bloque> {
            let (t, fotos) = con_fotos(t);
            let mut v: Vec<Bloque> = vec![];
            if !fotos.is_empty() {
                let (son, alto) = colgar(l, &fotos, &self.fotos, k, (W - 2. * LADO, DE_FOTO.1));
                v.push((Some(suyo), alto, son.into_iter().map(|c| Puesto::Cuadro(LADO, 0., c)).collect()));
            }
            if !t.is_empty() && suyo {
                let h = l.armar(&t, LEIDA, 400., 999);
                let w = h.w.ceil() + 30.;
                let m = Marco::nuevo(W - LADO + 6. - w, 0., w, h.h + 17.);
                v.push((Some(true), m.h, vec![Puesto::Globo(m), Puesto::Texto(m.x + 15., 7., h, TEXTO)]));
            } else if !t.is_empty() {
                let h = l.armar(&t, LEIDA, 540., 999);
                v.push((Some(false), h.h, vec![Puesto::Texto(LADO, 0., h, TEXTO)]));
            }
            v
        };
        let mut v: Vec<Bloque> = self.dicho.iter().rev().flat_map(|(id, t)| dicho(*id == 0, t)).collect();
        if !self.dicho.is_empty() && !self.antes.is_empty() {
            v.push(cuando("ahora"));
        }
        for c in self.antes.iter().rev().filter(|c| !c.son.is_empty()) {
            if v.iter().map(|x| x.1).sum::<f32>() > MEMORIA {
                break;
            }
            v.extend(c.son.iter().rev().flat_map(|(suyo, t)| dicho(*suyo, t)));
            v.push(cuando(&se_dijo(c.t, c.celu)));
        }
        // Entre dos cosas del mismo hay poco aire; cuando cambia el que habla, más; entre una charla y otra, más todavía.
        let (mut y, mut antes, mut son, mut terminan) = (4., None, vec![], vec![]);
        for (de, alto, cosas) in v.into_iter().rev() {
            y += match (antes, de) {
                (None, _) => 0.,
                (_, None) => 30.,
                (Some(None), _) => 14.,
                (Some(a), b) => if a == b { 8. } else { 20. },
            };
            son.extend(cosas.into_iter().map(|p| p.bajar(y)));
            (y, antes) = (y + alto, Some(de));
            if de.is_some() {
                terminan.insert(0, y + 4.);
            }
        }
        Entera { son, largo: y + 4., terminan }
    }
}
/// «14:05», «ayer 9:30 en el teléfono», «lunes 21/12 18:00».
fn se_dijo(t: i64, celu: bool) -> String {
    let k = t.div_euclid(fecha::DIA);
    let dia = match fecha::hoy() - k {
        0 => String::new(),
        1 => "ayer ".into(),
        _ => format!("{} {} ", fecha::con_dia(k).split(' ').next().unwrap_or_default(), fecha::corta(k)),
    };
    format!("{dia}{}{}", fecha::hora(t), if celu { " en el teléfono" } else { "" })
}

impl Isla {
    // --- cómo se ve ---

    pub fn dibujar_che(&mut self, l: &mut Lienzo) {
        let q = &mut self.q;
        // Se levanta desde los dos renglones de abajo, y sigue así mientras el mouse ande por lo que se dicen.
        let y = (sistema::raton().y - self.vistas[CHE].r.top) as f32 / self.vistas[CHE].k;
        q.dichos.encima = matches!(l.encima, Some(Que::C(Toca::Charla | Toca::Foto(_)))) && (q.dichos.encima || self.placa.quieta.get() || y > PISO - 2. * RENGLON);
        let (y, forma) = if q.visible { (0., Forma::Resorte(30., 0.84)) } else { (HUNDIDA, Forma::Arranca(130.)) };
        if q.visible {
            q.latir(self.placa.quieta.get());
            l.sigue = true; // la cuerda se mueve siempre
        }
        let (rollo, fotos) = (self.rollos.entry(ROLLO).or_default(), &q.fotos);
        let c = l.capa("che", Marco::nuevo(0., y, ANCHO, ALTO), 0., |l| {
            match &q.entera {
                Some(Entera { son, largo, .. }) => {
                    let alto = (largo + 28.).min(DE_LA_CHARLA);
                    let c = l.tarjeta("che, charla", Marco::nuevo(A_LA_CAJA, DE_LA_CAJA - ENTRE - alto, CAJA, alto), 20., |l| {
                        l.rollo(ROLLO, rollo, Marco::nuevo(1., 1., CAJA - 2., alto - 2.), (13., 13.), (19., 19.), *largo, |l| son.iter().for_each(|p| p.dibujar(l, fotos)));
                    });
                    (c.nace, c.se_va) = (Some(Gesto { y: 14., ..ASOMA }), Some(ASOMA));
                    let c = l.tarjeta("che, achicar", Marco::nuevo(A_LA_CAJA + CAJA + ENTRE, DE_LA_CAJA - ENTRE - alto, 40., 40.), 20., |l| {
                        l.vivo(Marco::nuevo(1., 1., 38., 38.), 19., Que::C(Toca::Achicar), "Achicar la charla");
                        l.cosa(Cosa::Camino(FLECHA, (11., 11.), 18. / 24., SUAVE.al(l.peso(&Que::C(Toca::Achicar))), 2.));
                    });
                    (c.nace, c.se_va) = (Some(Gesto { y: 14., ..ASOMA }), Some(ASOMA));
                }
                None => q.dichos.dibujar(l, fotos),
            }
            let campo = q.campo.get_or_insert_with(donde_se_escribe);
            l.tarjeta("che, caja", Marco::nuevo(A_LA_CAJA, DE_LA_CAJA, CAJA, MUELLE), 20., |l| {
                l.campo("che, campo", Marco::nuevo(69., 8., CAJA - 131., MUELLE - 17.), campo, Que::C(Toca::Campo), Escrito { nombre: "Decile a Che", como: DEL_CAMPO, pista: (if q.oyendo { "Te escucho" } else { "Escribime" }, DEL_CAMPO), activo: q.visible, marcas: &[] });
                let m = Marco::nuevo(CAJA - 50., 12., 38., 38.);
                l.vivo(m, 19., Que::C(Toca::Oye), if q.oyendo { "Apagar el micrófono" } else { "Prender el micrófono" });
                let (cual, t) = if q.oyendo { (MICROFONO, TEXTO) } else { (SIN_MICROFONO, SUAVE) };
                l.cosa(Cosa::Camino(cual, (m.x + 9.5, m.y + 9.5), 19. / 24., t.al(l.peso(&Que::C(Toca::Oye))), 2.));
            });
            // Va aparte de la caja: si se moviera adentro habría que volver a dibujarla en cada cuadro.
            l.capa("che, cuerda", Marco::nuevo(A_LA_CAJA + 19., DE_LA_CAJA + (MUELLE - 26.) / 2., 34., 26.), 0., |l| q.cuerda.dibujar(l, 34., 26.));
        });
        (c.mueve.1, c.opacidad) = (forma, q.visible as u8 as f32);
    }

    /// La foto en grande crece desde donde estaba, y al soltarla vuelve ahí.
    pub fn dibujar_foto(&mut self, l: &mut Lienzo) {
        let (w, h) = self.pantalla();
        let Some(g) = &self.q.grande else { return };
        let todo = Marco::nuevo(0., 0., w, h);
        let c = l.capa("foto, atrás", todo, 0., |l| {
            l.caja(todo, 0., Tinta(0xDE000000));
            l.toca(todo, Que::C(Toca::Atras), "Cerrar la foto", Papel::Boton);
        });
        (c.nace, c.opacidad) = (Some(ASOMA), !g.se_va as u8 as f32);
        let (a, punta, forma) = (if g.se_va { g.de } else { g.marco((w, h)) }, if g.se_va { PUNTA } else { 8. }, if g.agarre.is_some_and(|a| a.2) { Forma::Ya } else { JUSTO });
        let mut va = |k: &'static str, de: f32, a: f32| l.va_desde(k, de, a, forma);
        let m = Marco::nuevo(va("foto, x", g.de.x, a.x), va("foto, y", g.de.y, a.y), va("foto, ancho", g.de.w, a.w).max(1.), va("foto, alto", g.de.h, a.h).max(1.));
        let punta = va("foto, punta", PUNTA, punta);
        l.capa("foto", todo, 0., |l| {
            l.foto(m, punta, &g.foto);
            l.toca(m, Que::C(Toca::Grande), "La foto, en grande", Papel::Boton);
        });
    }

    /// La charla que sigue mientras uno hace otra cosa: abajo de todo lo que espera, contra esa esquina. Devuelve su ancho.
    pub fn pastilla_de_che(&mut self, l: &mut Lienzo, der: f32, aba: f32) -> Option<f32> {
        let (q, (w, h)) = (&mut self.q, PASTILLA);
        if !q.esquina {
            return None;
        }
        q.latir(self.placa.quieta.get());
        l.sigue = true;
        let c = l.tarjeta("che, pastilla", Marco::nuevo(der - w, aba - h, w, h), 20., |l| {
            l.vivo(Marco::nuevo(1., 1., 70., 38.), 19., Que::C(Toca::Volver), "Volver a Che");
            l.vivo(Marco::nuevo(71., 1., 35., 38.), 19., Que::C(Toca::Cortar), "Cortar");
            let (x, y, t) = (83.5, 16., SUAVE.al(l.peso(&Que::C(Toca::Cortar))));
            l.cosa(Cosa::Trazo(vec![(x, y), (x + 8., y + 8.)], t, 1.4));
            l.cosa(Cosa::Trazo(vec![(x + 8., y), (x, y + 8.)], t, 1.4));
            l.capa("che, cuerda chica", Marco::nuevo(15., 9., 48., 22.), 0., |l| q.cuerda.dibujar(l, 48., 22.));
        });
        c.mueve.1 = RESORTE;
        (c.nace, c.se_va) = (Some(Gesto { x: 36., ..ASOMA }), Some(ASOMA));
        avisos::llevado(c, &self.e, &Que::C(Toca::Volver));
        Some(w)
    }

    // --- llamarlo y cortar ---

    pub fn abrir_che(&mut self) {
        self.abrir(false);
        self.cerrar_lupa(false);
        self.sobra_lo_de_che(i64::MAX);
        if !self.q.charla {
            self.empezar_charla(self.escrito().is_empty(), 0); // lo que quedó a medio escribir sigue ahí
        }
        self.mostrar_che();
    }
    fn empezar_charla(&mut self, oye: bool, che: u64) {
        let q = &mut self.q;
        (q.charla, q.oyendo, q.dictando, q.hablada) = (true, oye, false, false);
        q.dichos.siguen();
        q.motor.llamar(oye, che);
        self.la_ultima();
        nombre::abrio(che > 0);
    }
    /// Dijo «che», y terminó de decirlo a las `che`. Por `sigue` va lo que siga oyendo ese micrófono. Si está escribiendo en otro lado no se le saca el teclado: la charla arranca en la esquina.
    pub fn lo_llamo(&mut self, escribe: bool, che: u64, sigue: Sender<Cola>) {
        if self.q.charla {
            return;
        }
        self.sobra_lo_de_che(i64::MAX);
        self.empezar_charla(true, che);
        if let Some(c) = &self.q.motor.cola {
            _ = sigue.send(c.clone());
        }
        if escribe {
            return self.a_la_esquina();
        }
        sistema::pedir_turno();
        self.abrir(false);
        self.cerrar_lupa(false);
        self.mostrar_che();
    }
    /// La barra recién prendida no vio la última que tuvieron acá: la muestra como quedó.
    fn la_ultima(&mut self) {
        let q = &mut self.q;
        if q.charla && !q.dichos.hay() && let Some(u) = q.antes.iter().rev().find(|c| !c.celu) {
            u.son.iter().skip(u.son.len().saturating_sub(GUARDA)).for_each(|(suyo, t)| q.dichos.de_antes(&self.letras, *suyo, t));
            self.colgar_fotos();
        }
    }
    /// El mouse se quedó en su botón: que se vaya despertando.
    pub fn preparar_che(&mut self) {
        if !self.q.charla {
            self.q.motor.pedir("preparar");
        }
    }
    pub fn en_charla(&self) -> bool {
        self.q.charla
    }

    fn mostrar_che(&mut self) {
        self.en_la_esquina(false);
        if !self.q.charla || self.q.visible {
            return;
        }
        self.q.visible = true;
        self.q.vez += 1;
        self.vistas[CHE].ver(true);
        let h = self.vistas[CHE].h.0 as isize;
        self.despues.push(Box::new(move || sistema::traer(hw(h))));
        self.ensuciar(CHE);
        self.ensuciar(BARRA);
    }
    fn guardar_che(&mut self) {
        self.sacar_foto();
        self.ver_entera(false);
        self.guardar_borrador();
        self.q.visible = false;
        let vez = self.q.vez;
        self.dentro_de(150, move |i| {
            if i.q.vez == vez && !i.q.visible {
                i.vistas[CHE].ver(false);
            }
        });
        self.ensuciar(CHE);
        self.ensuciar(BARRA);
    }
    fn en_la_esquina(&mut self, si: bool) {
        if si == self.q.esquina {
            return;
        }
        self.q.esquina = si;
        if self.q.charla {
            self.q.motor.mandar(cosa! { "que" => "grande", "si" => !si });
        }
        self.ver_la_esquina();
    }
    /// Uno se fue a otra ventana. Si estaban hablando, la charla sigue en la esquina. Si no, terminó: lo que Che esté por contestar llega como un aviso.
    pub fn achicar_che(&mut self) {
        if !self.q.visible {
            return;
        }
        if !self.q.charla || !self.q.hablada || !self.q.oyendo && self.q.motor.voz.estado() == 0 {
            return self.cerrar_che(false);
        }
        self.guardar_che();
        self.a_la_esquina();
    }
    fn a_la_esquina(&mut self) {
        self.en_la_esquina(true);
        self.q.dijeron = ahora();
        self.apagarse_sola(self.q.vez);
    }
    /// En la esquina se apaga cuando ya nadie dice nada: al minuto, o apenas Che termina si el micrófono está apagado.
    fn apagarse_sola(&mut self, vez: u32) {
        const CALLADOS: u64 = 60_000;
        if !self.q.esquina || self.q.vez != vez {
            return;
        }
        if self.q.motor.voz.estado() != 0 {
            self.q.dijeron = ahora();
        }
        if ahora() - self.q.dijeron > if self.q.oyendo { CALLADOS } else { 1500 } {
            return self.cerrar_che(false);
        }
        self.dentro_de(1000, move |i| i.apagarse_sola(vez));
    }
    pub fn cerrar_che(&mut self, vuelve: bool) {
        if self.termino_la_charla() {
            self.q.motor.pedir("cortar");
        }
        self.sacar_che(vuelve);
    }
    /// La charla terminó, la haya cortado uno o Che. Devuelve si había una.
    fn termino_la_charla(&mut self) -> bool {
        if !std::mem::take(&mut self.q.charla) {
            return false;
        }
        let son: Vec<_> = std::mem::take(&mut self.q.dicho).into_iter().map(|(id, t)| (id == 0, t)).collect();
        nombre::cerro(son.iter().any(|(suyo, t)| *suyo && !che::llama(t)));
        if !son.is_empty() {
            self.q.antes.push(Pasada { t: fecha::ya(), celu: false, son, recien: true });
        }
        true
    }
    fn sacar_che(&mut self, vuelve: bool) {
        self.q.oyendo = false;
        self.en_la_esquina(false);
        self.ensuciar(BARRA);
        if !self.q.visible {
            return;
        }
        self.guardar_che();
        if vuelve {
            self.volver();
        }
    }
    fn oir(&mut self, si: bool) {
        if self.q.charla {
            self.q.oyendo = si;
            self.q.motor.mandar(cosa! { "que" => "oye", "si" => si });
            self.ensuciar(CHE);
        }
    }

    // --- el mouse y el teclado ---

    pub fn tocar_che(&mut self, q: Toca) {
        match q {
            Toca::Campo => {}
            Toca::Oye => {
                self.oir(!self.q.oyendo);
                self.q.hablada |= self.q.oyendo;
            }
            Toca::Charla => self.ver_entera(true),
            Toca::Achicar => self.ver_entera(false),
            Toca::Foto(ruta) => self.ver_foto(ruta),
            Toca::Grande => {
                if !self.q.grande.as_mut().and_then(|g| g.agarre.take()).is_some_and(|a| a.2) {
                    self.soltar_foto();
                }
            }
            Toca::Atras => self.soltar_foto(),
            Toca::Volver => self.mostrar_che(),
            Toca::Cortar => self.cerrar_che(false),
        }
    }
    /// Un clic en la sombra es irse. En la caja o en la charla, no es nada.
    pub fn apreto_al_lado_de_che(&mut self) {
        let (v, p) = (&self.vistas[CHE], sistema::raton());
        let adentro = v.capas_en((p.x - v.r.left) as f32, (p.y - v.r.top) as f32).any(|c| c.maciza);
        if !adentro {
            self.achicar_che();
        }
    }
    pub fn mouse_en_che(&mut self, x: f32, sigue: bool) {
        if let Some(c) = &mut self.q.campo {
            if sigue { c.arrastrar(&self.letras, DEL_CAMPO, x) } else { c.apretar(&self.letras, DEL_CAMPO, x) }
        }
        self.ensuciar(CHE);
    }
    /// La rueda corre lo que se dicen ahí mismo. Cuando no queda más para arriba, otra vuelta abre la charla entera. Devuelve si era eso.
    pub fn rueda_en_che(&mut self, clics: f32) -> bool {
        if self.q.entera.is_some() {
            return false;
        }
        let corrio = self.q.dichos.rodar(clics);
        if !corrio && clics > 0. {
            self.ver_entera(true);
        }
        corrio || clics > 0.
    }

    // --- las fotos ---

    /// Acomoda las que se ven con lo que se sabe de cada una, y sale a buscar lo que falta.
    fn colgar_fotos(&mut self) {
        self.q.dichos.colgar(&self.letras, &self.q.fotos, self.vistas[CHE].k);
        let en_la_entera = self.q.entera.iter().flat_map(|e| &e.son).filter_map(|p| if let Puesto::Cuadro(_, _, c) = p { Some(&c.ruta) } else { None });
        let van = self.q.dichos.son.iter().flat_map(|d| &d.fotos).map(|f| &f.ruta).chain(en_la_entera).cloned().collect();
        self.traer_fotos(van, true);
    }
    /// `verlas`: también sus puntos, y no sólo lo que miden. Tarda, así que va aparte.
    fn traer_fotos(&mut self, cuales: Vec<String>, verlas: bool) {
        let lado = (DE_FOTO.1 * self.vistas[CHE].k) as u32;
        for ruta in cuales {
            let r = self.q.fotos.entry(ruta.clone()).or_default();
            if r.viene || r.no_esta || r.foto.is_some() || !verlas && r.h > 0. {
                continue;
            }
            r.viene = true;
            aparte(move || {
                let mide = imagen::mide(&ruta);
                let foto = mide.filter(|_| verlas).and_then(|_| imagen::de_archivo(&ruta, lado));
                avisar(move |i| i.llego_la_foto(ruta, mide, foto, verlas));
            });
        }
    }
    fn llego_la_foto(&mut self, ruta: String, mide: Option<(u32, u32)>, foto: Option<Arc<Foto>>, verlas: bool) {
        let r = self.q.fotos.entry(ruta).or_default();
        let ahora = mide.map_or((0., 0.), |(w, h)| (w as f32, h as f32));
        let salto = (r.w, r.h) != ahora;
        ((r.w, r.h), r.viene, r.no_esta, r.foto) = (ahora, false, mide.is_none() || verlas && foto.is_none(), foto);
        if salto {
            self.reacomodar();
        }
        self.colgar_fotos();
        if self.q.visible {
            self.ensuciar(CHE);
        }
    }
    /// Las que llegan con lo que dice: ya se sabe lo que miden, así que nada salta cuando se ven. Devuelve también cómo se anotan.
    fn recibir_fotos(&mut self, d: &Json) -> (Vec<Muestra>, String) {
        let mut son = vec![];
        for f in d.lista().iter().filter(|f| !f.en("ruta").texto().is_empty()) {
            let m = Muestra { ruta: f.en("ruta").texto().into(), pie: f.en("pie").texto().replace('[', "(").replace(']', ")").trim().into() };
            let r = self.q.fotos.entry(m.ruta.clone()).or_default();
            if r.h == 0. {
                (r.w, r.h) = (f.en("an").num().unwrap_or(0.) as f32, f.en("al").num().unwrap_or(0.) as f32);
            }
            son.push(m);
        }
        let t = son.iter().map(|m| format!("![{}]({})", m.pie, m.ruta)).collect::<Vec<_>>().join(" ");
        (son, t)
    }

    /// En grande, desde donde está.
    fn ver_foto(&mut self, ruta: String) {
        let k = self.vistas[CHE].k;
        let Some((mide, foto)) = self.q.fotos.get(&ruta).and_then(|r| Some(((r.w / k, r.h / k), r.foto.clone()?))) else { return };
        let Some(de) = self.donde_esta(&ruta) else { return };
        self.q.grande = Some(Grande { ruta: ruta.clone(), foto, mide, de, zoom: 1., corrida: (0., 0.), agarre: None, se_va: false });
        self.vistas[FOTO].ver(true);
        self.vistas[FOTO].arriba();
        aparte(move || {
            let entera = imagen::de_archivo(&ruta, 0);
            avisar(move |i| {
                if let (Some(g), Some(f)) = (i.q.grande.as_mut().filter(|g| g.ruta == ruta), entera) {
                    g.foto = f;
                    i.ensuciar(FOTO);
                }
            });
        });
        self.ensuciar(FOTO);
    }
    /// Lo que se ve de esa foto en la pantalla.
    fn donde_esta(&self, ruta: &str) -> Option<Marco> {
        let (v, k) = (&self.vistas[CHE], self.vistas[CHE].k);
        let m = v.botones().into_iter().find(|b| matches!(&b.1.que, Que::C(Toca::Foto(r)) if r == ruta))?.0;
        Some(Marco::nuevo(m.x / k, m.y / k, m.w / k, m.h / k))
    }
    fn soltar_foto(&mut self) {
        let Some(ruta) = self.q.grande.as_ref().filter(|g| !g.se_va).map(|g| g.ruta.clone()) else { return };
        let de = self.donde_esta(&ruta);
        if let Some(g) = &mut self.q.grande {
            (g.se_va, g.de, g.agarre) = (true, de.unwrap_or(g.de), None);
        }
        self.dentro_de(280, |i| {
            if i.q.grande.as_ref().is_some_and(|g| g.se_va) {
                i.sacar_foto();
            }
        });
        self.ensuciar(FOTO);
    }
    fn sacar_foto(&mut self) {
        if self.q.grande.take().is_some() {
            self.vistas[FOTO].ver(false);
            self.ensuciar(FOTO);
        }
    }
    pub fn mouse_en_la_foto(&mut self, p: (f32, f32), sigue: bool) {
        let pantalla = self.pantalla();
        let Some(g) = &mut self.q.grande else { return };
        if !sigue {
            g.agarre = Some((p, g.corrida, false));
        } else if let Some((de, era, movio)) = &mut g.agarre {
            let (x, y) = (p.0 - de.0, p.1 - de.1);
            *movio |= x.abs() + y.abs() > 4.;
            if *movio {
                g.corrida = (era.0 + x, era.1 + y);
                g.acotar(pantalla);
            }
        }
        self.ensuciar(FOTO);
    }
    /// La rueda la acerca adonde está el mouse. Devuelve si era eso.
    pub fn rueda_en_la_foto(&mut self, clics: f32) -> bool {
        let (p, pantalla) = (self.raton(), self.pantalla());
        let Some(g) = &mut self.q.grande else { return false };
        if !g.se_va {
            g.acercar(1.25f32.powf(clics), p, pantalla);
            self.ensuciar(FOTO);
        }
        true
    }

    fn escribirle(&mut self, t: &str) {
        self.q.campo.get_or_insert_with(donde_se_escribe).poner(t);
    }
    fn escrito(&self) -> String {
        self.q.campo.as_ref().map(Campo::texto).unwrap_or_default()
    }
    fn guardar_borrador(&self) {
        let t = self.escrito();
        aparte(move || _ = if t.trim().is_empty() { std::fs::remove_file(datos(BORRADOR)) } else { std::fs::write(datos(BORRADOR), t) });
    }
    pub fn letra_en_che(&mut self, c: u16) {
        if self.q.visible && self.q.grande.is_none() && self.q.campo.as_mut().is_some_and(|x| x.letra(c)) {
            self.escribio();
        }
    }
    /// Si escribe, las teclas no son voz.
    fn escribio(&mut self) {
        if self.q.oyendo && !self.escrito().is_empty() {
            self.oir(false);
        }
        self.ensuciar(CHE);
    }
    pub fn tecla_en_che(&mut self, t: VIRTUAL_KEY) {
        if !self.q.visible {
            return;
        }
        if self.q.grande.is_some() {
            if t == VK_ESCAPE {
                self.soltar_foto();
            }
            return;
        }
        match t {
            VK_ESCAPE if self.q.entera.is_some() => self.ver_entera(false),
            VK_ESCAPE => self.cerrar_che(true),
            VK_RETURN => {
                let t = self.escrito().trim().to_string();
                if !t.is_empty() && self.q.charla {
                    self.escribirle("");
                    self.guardar_borrador();
                    self.q.motor.mandar(cosa! { "que" => "texto", "t" => t });
                    self.al_final();
                }
            }
            VK_UP | VK_PRIOR | VK_DOWN | VK_NEXT => {
                let paso = [(VK_UP, -60.), (VK_PRIOR, -360.), (VK_DOWN, 60.), (VK_NEXT, 360.)].iter().find(|x| x.0 == t).map_or(0., |x| x.1);
                if self.q.entera.is_some() {
                    let r = self.rollos.entry(ROLLO).or_default();
                    r.correr(r.corrida + paso);
                } else if paso < 0. {
                    self.ver_entera(true);
                }
            }
            _ => {
                let yo = self.vistas[CHE].h;
                if let Some(c) = &mut self.q.campo {
                    c.tecla(t, yo);
                }
                self.escribio();
            }
        }
        self.ensuciar(CHE);
    }

    // --- la charla entera ---

    fn ver_entera(&mut self, si: bool) {
        if si == self.q.entera.is_some() || si && self.q.dicho.is_empty() && self.q.antes.is_empty() {
            return;
        }
        self.q.entera = si.then(|| self.q.acomodar(&self.letras, self.vistas[CHE].k));
        if !si {
            // Las que ya no se ven sueltan sus puntos.
            let q = &mut self.q;
            q.fotos.iter_mut().filter(|(r, _)| !q.dichos.son.iter().any(|d| d.fotos.iter().any(|f| f.ruta == **r))).for_each(|(_, x)| x.foto = None);
        }
        self.colgar_fotos();
        if let Some(e) = &self.q.entera {
            let hasta = e.terminan.get(self.q.dichos.abajo()).copied().unwrap_or(e.largo); // lo que se estaba leyendo sigue a la vista
            let r = self.rollos.entry(ROLLO).or_default();
            r.corrida = 0.;
            r.que_se_vea(hasta, hasta);
        }
        self.q.dichos.al_final();
        self.ensuciar(CHE);
    }
    /// Lo mismo, con algo que cambió. Lo nuevo se ve solo si uno no se había ido a leer lo de antes.
    fn reacomodar(&mut self) {
        if self.q.entera.is_some() {
            let abajo = self.rollos.entry(ROLLO).or_default().al_final();
            self.q.entera = Some(self.q.acomodar(&self.letras, self.vistas[CHE].k));
            if abajo {
                self.al_final();
            }
        }
    }
    fn al_final(&mut self) {
        if let Some(Entera { largo, .. }) = &self.q.entera {
            self.rollos.entry(ROLLO).or_default().que_se_vea(*largo, *largo);
        }
    }

    // --- lo que cuenta el motor ---

    fn de_che(&mut self, d: Json) {
        let (l, t) = (self.letras.clone(), d.en("t").texto());
        if matches!(d.en("que").texto(), "suyo" | "che" | "muestra") {
            self.q.dijeron = ahora();
        }
        match d.en("que").texto() {
            "suyo" => {
                let fin = d.en("fin").si();
                self.q.hablada |= self.q.oyendo && !t.is_empty(); // si escribe, el micrófono está apagado
                self.q.dichos.suyo(&l, t, fin);
                self.anotar_dicho(0, t, self.q.dictando);
                self.q.dictando = !fin && !t.is_empty();
            }
            "che" => {
                let (id, van) = (d.en("id").num().unwrap_or(1.) as i64, d.en("van").num().unwrap_or(0.) as usize);
                self.q.dichos.che(&l, id, t, van);
                self.anotar_dicho(id, t, true);
            }
            "muestra" => {
                let (id, (fotos, t)) = (d.en("id").num().unwrap_or(1.) as i64, self.recibir_fotos(d.en("fotos")));
                self.q.dichos.mostrar(&l, id, fotos);
                self.anotar_dicho(id, &t, false);
                self.colgar_fotos();
            }
            "dice" => self.q.dichos.avisar(&l, t),
            "oye" if self.q.charla => {
                self.q.oyendo = d.en("si").si();
                if !self.q.oyendo {
                    nombre::devolver();
                }
            }
            "devuelve" => nombre::devolver(),
            "antes" => {
                let una = |c: &Json| Pasada { t: fecha::de_unix(c.en("t").num().unwrap_or(0.)), celu: c.en("cuerpo").texto().is_empty(), son: partir(c.en("texto").texto()), recien: false };
                let mut son: Vec<Pasada> = d.en("charlas").lista().iter().map(una).collect();
                son.extend(self.q.antes.pop().filter(|u| u.recien && son.iter().all(|c| c.t < u.t - 60)));
                let en_el_celu = son.iter().filter(|c| c.celu).map(|c| c.t).max();
                self.q.antes = son;
                self.sobra_lo_de_che(en_el_celu.unwrap_or(0));
                let fotos = self.q.antes.iter().flat_map(|c| &c.son).flat_map(|(_, t)| con_fotos(t).1).map(|f| f.ruta).collect();
                self.traer_fotos(fotos, false);
                self.la_ultima();
            }
            "cerro" | "salio" if self.q.charla && d.en("n").num() == Some(self.q.motor.llamada as f64) => {
                self.termino_la_charla();
                self.sacar_che(sistema::adelante() == self.vistas[CHE].h);
            }
            "despues" => {
                // Terminó de contestar con la charla cerrada: al volver a abrirla está ahí.
                let (fotos, como) = self.recibir_fotos(d.en("fotos"));
                if d.en("quien").texto() == "Che" {
                    let t = format!("{t}\n{como}");
                    self.q.dichos.de_antes(&l, false, &t);
                    if let Some(u) = self.q.antes.last_mut().filter(|u| u.recien) {
                        u.son.push((false, t.trim().into()));
                    }
                    self.colgar_fotos();
                }
                let t = if t.is_empty() { fotos.first().map_or("", |f| if f.pie.is_empty() { "Mandó una foto" } else { &f.pie }) } else { t };
                lo_de_despues(d.en("quien").texto().into(), t.into(), d.en("hilo").texto().into())
            }
            _ => {}
        }
        if self.q.visible {
            self.ensuciar(CHE);
        }
    }
    /// Lo que se dijo en esta charla. `mismo`: es el que se venía diciendo, corregido.
    fn anotar_dicho(&mut self, id: i64, t: &str, mismo: bool) {
        let v = &mut self.q.dicho;
        match v.iter().rposition(|x| mismo && x.0 == id) {
            Some(i) if v[i].1 == t => return,
            Some(i) if t.is_empty() => _ = v.remove(i),
            Some(i) => v[i].1 = t.into(),
            None if t.is_empty() => return,
            None => v.push((id, t.into())),
        }
        self.reacomodar();
    }

    /// Para las fotos: sin prender el motor, como si estuviera pasando eso.
    pub fn ensayar_che(&mut self, caso: &str) {
        let q = &mut self.q;
        (q.charla, q.oyendo, q.visible) = (true, true, true);
        let duda = "Quedan dos, según el sistema: se vendieron dos sin cargar la compra, así que hay que mirar la heladera antes de ofrecerla.";
        let ficticio = [("suyo", 0, "¿Cuántas porciones de torta me quedan?", 99), ("che", 3, duda, 44)];
        let largo = [
            ("suyo", 0, "Che, ¿a qué hora cierra la ferretería?", 99), ("che", 1, "A las siete. Los sábados, a la una.", 99), ("suyo", 0, "¿Y tengo tiempo de pasar antes de ir a guitarra?", 99),
            ("che", 2, "Justo. Si salís seis y cuarto llegás bien, y de ahí a lo de Ana son diez minutos caminando. Llevate la lista: faltan tarugos del ocho y una llave de paso.", 199),
            ("suyo", 0, "Dale, avisame seis menos diez", 99), ("che", 1 << 20, "Listo, te aviso.", 99), ("suyo", 0, "¿Cuántas porciones de torta me quedan?", 99), ("che", 3, duda, 130), ("suyo", 0, "Bueno, que mañana temprano las cuenten.", 99), ("che", 5, "Va, se lo paso.", 15), ("suyo", 0, "Y qué tengo hoy", 99), ("che", 7, "A las cinco viene el plomero, y a las siete y media tenés guitarra en lo de Ana.", 60)];
        let (son, nivel, estado): (&[_], f32, u8) = match caso {
            "llama" => (&[], 0.5, 0),
            "piensa" => (&ficticio[..1], 0., 1),
            "contesta" => (&ficticio, 0.6, 2),
            _ => (&largo, 0.6, 2),
        };
        q.motor.voz.poner(nivel, estado);
        let foto = |n: usize, an: i32, al: i32, pie: &str| cosa! { "ruta" => de_muestra(n), "an" => an, "al" => al, "pie" => pie };
        let mut va = |que: &str, id: i64, t: &str| self.de_che(cosa! { "que" => que, "id" => id, "t" => t, "van" => 999, "fin" => true });
        if caso == "foto" || caso == "grande" || caso.contains("con fotos") {
            va("suyo", 0, "Mostrame cómo quedó la vidriera");
            va("che", 2, "A ver.");
            self.de_che(cosa! { "que" => "muestra", "id" => 4, "fotos" => vec![foto(1, 1536, 1024, "La vidriera, hoy 13:20")] });
            self.de_che(cosa! { "que" => "che", "id" => 5, "t" => "Ahí la tenés, con el cartel nuevo.", "van" => 999 });
        }
        if caso == "fotos" || caso.contains("con fotos") {
            self.de_che(cosa! { "que" => "suyo", "t" => "¿Y las otras dos?", "fin" => true });
            self.de_che(cosa! { "que" => "muestra", "id" => 6, "fotos" => vec![foto(2, 900, 1600, "El cartel, de cerca"), foto(3, 1600, 900, "Las ventas de la semana")] });
        }
        for (que, id, t, van) in son.iter().filter(|_| !caso.contains("foto") && caso != "grande") {
            self.de_che(cosa! { "que" => *que, "id" => *id, "t" => *t, "van" => *van, "fin" => true });
        }
        match caso {
            "escribe" => {
                self.escribirle("y mañana?");
                self.q.oyendo = false;
                self.q.motor.voz.poner(0., 0);
            }
            "entera" | "entera, con fotos" => {
                let texto = "—Che, qué hora es\n**Che:** Las once y cuarto.\n—Acordate de comprar pilas\n**Che:** Anotado.";
                self.de_che(cosa! { "que" => "antes", "charlas" => vec![cosa! { "t" => hora() - 27. * 3600., "cuerpo" => "", "texto" => texto }] });
                self.ver_entera(true);
            }
            "encima" => self.encima = Some((CHE, Que::C(Toca::Charla))),
            "corrida" | "corrida, con fotos" | "corrida-arriba" | "corrida-apenas" => {
                self.encima = Some((CHE, Que::C(Toca::Charla)));
                self.q.dichos.rodar(if caso == "corrida-arriba" { 99. } else if caso == "corrida-apenas" { 0.1 } else { 2. });
            }
            "grande" => self.dentro_de(150, |i| i.ver_foto(de_muestra(1))),
            "esquina" => (self.q.visible, self.q.esquina) = (false, true),
            _ => {}
        }
        self.ensuciar(CHE);
        self.ensuciar(ESQUINA);
    }
}

/// Para las fotos: imágenes inventadas, en la carpeta de prueba.
fn de_muestra(n: usize) -> String {
    raiz().join(format!("muestra-{n}.jpg")).to_string_lossy().replace('\\', "/")
}

/// Otro programa pide que venga, como con su botón. Si ya había una charla, trae ésa. Devuelve si quedó adelante. Con la PC trabada no viene: abriría el micrófono sin que nadie lo vea.
pub fn que_venga() -> bool {
    let espera = || std::thread::sleep(std::time::Duration::from_millis(15));
    // Entre una ventana y otra, por un instante, no hay ninguna adelante.
    if (0..10).all(|_| sistema::trabada() && (espera(), true).1) {
        return false;
    }
    let (va, llega) = channel();
    avisar(move |i| {
        sistema::pedir_turno();
        i.abrir_che();
        _ = va.send(i.vistas[CHE].h.0 as isize);
    });
    let Ok(h) = llega.recv_timeout(std::time::Duration::from_secs(3)) else { return false };
    (0..100).any(|_| {
        espera();
        sistema::adelante().0 as isize == h
    })
}

/// Con lo que quedó sin mandar, aunque en el medio se haya reiniciado la barra.
fn donde_se_escribe() -> Campo {
    let mut c = Campo::nuevo(4000, false);
    c.poner(&std::fs::read_to_string(datos(BORRADOR)).unwrap_or_default());
    c
}

/// Contestaron con la charla ya cerrada: queda en la esquina, y tocarlo abre ese hilo.
fn lo_de_despues(quien: String, t: String, hilo: String) {
    aparte(move || {
        let t = t.lines().find(|l| !l.trim().is_empty()).unwrap_or_default().trim();
        let corto: String = t.chars().take(140).collect();
        let t = if corto.len() < t.len() { format!("{}…", corto.trim_end()) } else { corto };
        let j = cosa! { "texto" => t, "quien" => quien, "proyecto" => t3::nombre_de(&hilo).1, "tipo" => "abrir", "destino" => t3::enlace(&hilo), "creado" => fecha::escribir(fecha::ya(), true) };
        let a = raiz().join("avisos");
        let (medio, va) = (a.join(format!("che-{}.tmp", sello())), a.join(format!("che-{}.json", sello())));
        if let Err(e) = std::fs::create_dir_all(&a).and_then(|_| std::fs::write(&medio, j.to_string())).and_then(|_| std::fs::rename(&medio, &va)) {
            anotar(format!("Che: no pude dejar el aviso: {e}"));
        }
    });
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use windows::Win32::Graphics::Direct2D::*;

    #[test]
    fn se_parte_la_charla() {
        let v = partir("—Che, qué hora es\n**Che:** Las once (lo cortó)\ny cuarto.\n\n—Gracias");
        assert_eq!(v, [(true, "Che, qué hora es".to_string()), (false, "Las once\ny cuarto.".to_string()), (true, "Gracias".to_string())]);
        assert!(partir("algo suelto").is_empty());
    }

    #[test]
    fn las_fotos_se_separan_de_lo_escrito() {
        let una = |pie: &str, ruta: &str| Muestra { ruta: ruta.into(), pie: pie.into() };
        assert_eq!(con_fotos("Ahí van ![El cartel](G:/a/1.jpg) ![](G:/a/2.jpg)"), ("Ahí van".into(), vec![una("El cartel", "G:/a/1.jpg"), una("", "G:/a/2.jpg")]));
        assert_eq!(con_fotos("¡Mirá! [esto](x) no es una"), ("¡Mirá! [esto](x) no es una".into(), vec![]));
        assert_eq!(partir("—Mostrame\n**Che:** ![El cartel](G:/a/1.jpg)")[1], (false, "![El cartel](G:/a/1.jpg)".to_string()));
    }

    /// Las que van juntas quedan a la misma altura y no se pasan del ancho, y una que ya no está no ocupa más que su pie.
    #[test]
    fn las_fotos_entran() {
        let (l, mut hay) = (Letras::nuevas().unwrap(), Retratos::new());
        for (r, w, h) in [("ancha", 1600., 900.), ("alta", 1080., 2400.), ("larguísima", 1080., 9000.), ("chica", 90., 60.)] {
            hay.insert(r.into(), Retrato { w, h, ..Default::default() });
        }
        hay.insert("perdida".into(), Retrato { no_esta: true, ..Default::default() });
        let van = |r: &[&str]| r.iter().map(|r| Muestra { ruta: (*r).into(), pie: "algo".into() }).collect::<Vec<_>>();
        let (una, alto) = colgar(&l, &van(&["ancha"]), &hay, 1., (540., 200.));
        assert_eq!((una[0].m.w, una[0].m.h), (356., 200.));
        assert!(alto > 215. && alto < 230., "la foto y su pie: {alto}");
        let (tres, _) = colgar(&l, &van(&["ancha", "alta", "larguísima"]), &hay, 1., (540., 360.));
        assert!(tres.iter().all(|c| c.m.h == tres[0].m.h) && tres[2].m.der() <= 541. && tres[2].m.der() > 530., "{:?}", tres.iter().map(|c| c.m).collect::<Vec<_>>());
        assert_eq!(colgar(&l, &van(&["chica"]), &hay, 1., (540., 200.)).0[0].m.h, 60., "una chica no se estira");
        let (sola, alto) = colgar(&l, &van(&["perdida"]), &hay, 1., (540., 200.));
        assert!(sola[0].m.h == 0. && alto < 25. && sola[0].pie.is_some());
        let (con, junto) = colgar(&l, &van(&["perdida", "ancha", "alta"]), &hay, 1., (540., 200.));
        assert!(con[1].m.x == 0. && con[2].m.der() <= 540. && con[0].m.y > con[1].m.aba() && (junto - con[0].m.y - alto).abs() < 0.1, "el de la que falta, abajo de las otras: {:?} {junto}", con[0].m);
    }

    /// Al acercarla, lo que está abajo del mouse sigue ahí; no se va de la pantalla, y al alejarla queda en el medio.
    #[test]
    fn la_foto_se_acerca() {
        let nada = Foto::nueva(1, 1, vec![0; 4]);
        let mut g = Grande { ruta: String::new(), foto: nada, mide: (1500., 1000.), de: Marco::default(), zoom: 1., corrida: (0., 0.), agarre: None, se_va: false };
        let p = (1920., 1080.);
        let entera = g.marco(p);
        assert!((entera.h - 984.).abs() < 0.1 && (entera.x + entera.w / 2. - 960.).abs() < 0.1, "{entera:?}");
        let (x, y) = (1200., 500.);
        let en = |m: Marco| ((x - m.x) / m.w, (y - m.y) / m.h);
        let era = en(entera);
        g.acercar(2.5, (x, y), p);
        let ahora = en(g.marco(p));
        assert!((era.0 - ahora.0).abs() < 1e-3 && (era.1 - ahora.1).abs() < 1e-3, "{era:?} {ahora:?}");
        g.corrida = (9e9, -9e9);
        g.acotar(p);
        let m = g.marco(p);
        assert!(m.x.abs() < 0.5 && (m.aba() - 1080.).abs() < 0.5, "{m:?}");
        g.acercar(0.01, (0., 0.), p);
        assert_eq!((g.zoom, g.corrida), (1., (0., 0.)));
    }

    /// Lo último queda apoyado en el piso, lo de arriba se apaga, y lo que Che todavía no dijo no ocupa lugar.
    #[test]
    fn se_acomoda_lo_que_se_dicen() {
        let l = Letras::nuevas().unwrap();
        let mut d = Dichos::default();
        d.suyo(&l, "Che, cuántas", false);
        d.suyo(&l, "Che, ¿cuántas quedan?", true);
        assert_eq!((d.son.len(), d.abierto), (1, None));
        let largo = "Quedan dos según el sistema, pero se vendieron dos sin cargar la compra, así que alguien tiene que mirar la heladera antes de ofrecerlas y avisar a los demás";
        d.che(&l, 3, largo, 6);
        assert_eq!((d.son[1].van, d.son[1].hasta), (6, 1), "se oyó una palabra: un solo renglón");
        assert!(d.son[1].renglones >= 3 && d.son[1].corte.is_some_and(|c| c.0 == 0. && c.1 > 20.));
        d.che(&l, 3, largo, 90);
        assert!(d.son[1].hasta >= 2, "ya va por el segundo renglón");
        for _ in 0..200 {
            d.mover(0.016);
        }
        assert!(d.mover(0.016), "no se queda quieto");
        assert_eq!(d.son[1].arriba, PISO - d.son[1].hasta as f32 * RENGLON);
        d.che(&l, 3, largo, 9999);
        assert_eq!((d.son[1].hasta, d.son[1].corte), (d.son[1].renglones, None));
        d.suyo(&l, "esto", false);
        d.che(&l, 5, "Va.", 0);
        assert_eq!(d.son.iter().map(|x| x.id).collect::<Vec<_>>(), [0, 3, 5, 0], "lo que uno está diciendo queda abajo");
        d.suyo(&l, "", false);
        assert_eq!(d.son.len(), 3);
    }

    /// Con la rueda se corre ahí mismo hasta que se lee lo más viejo. Mientras tanto, lo que se está mirando no se mueve aunque sigan hablando, y al sacar el mouse vuelve a lo último.
    #[test]
    fn se_corre_con_la_rueda() {
        let l = Letras::nuevas().unwrap();
        let mut d = Dichos::default();
        let quieto = |d: &mut Dichos, s: f32| (0..(s / 0.016) as usize).for_each(|_| _ = d.mover(0.016));
        d.suyo(&l, "Che", true);
        assert!(!d.rodar(1.), "entra todo: la rueda es para abrir la charla entera");
        for i in 1..=20 {
            d.che(&l, i, "Uno.", 99);
            d.suyo(&l, "Otro.", true);
        }
        (d.encima, d.giro) = (true, 0);
        quieto(&mut d, 1.);
        assert_eq!(d.abajo(), 0);
        assert!(d.rodar(2.));
        quieto(&mut d, 1.);
        assert_eq!(d.corrido, 2. * POR_CLIC);
        assert!(d.abajo() > 2, "lo último quedó abajo de lo que se ve");
        let mira = |d: &Dichos| d.son.iter().find(|x| x.id == 14).unwrap().arriba;
        let era = mira(&d);
        d.che(&l, 21, "Esto lo dice mientras uno lee lo de antes, y ocupa más de un renglón: por eso se nota si se corre algo de lugar.", 999);
        quieto(&mut d, 0.1);
        assert!((mira(&d) - era).abs() < 0.01, "mientras crece: {} {era}", mira(&d));
        quieto(&mut d, 1.);
        assert!((mira(&d) - era).abs() < 0.01, "{} {era}", mira(&d));
        assert!(d.rodar(99.) && d.rodar(1.), "la misma vuelta no abre la charla entera");
        quieto(&mut d, 1.);
        assert!((d.son[0].arriba - d.techo() - SE_VA * RENGLON).abs() < 1., "lo más viejo se lee del todo: {} {}", d.son[0].arriba, d.techo());
        d.giro = 0;
        assert!(!d.rodar(1.), "otra vuelta, sí");
        d.encima = false;
        quieto(&mut d, VUELVE - 0.5);
        assert!(d.corrido > 0.);
        quieto(&mut d, 1.5);
        assert_eq!((d.corrido, d.son[23].arriba), (0., PISO - d.son[23].alto()));
    }

    /// Los dibujos entran en su cuadrado de 24: ninguna curva se fue de lugar.
    #[test]
    fn los_dibujos_entran() {
        unsafe {
            let f: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).unwrap();
            for s in [CUERDA, MICROFONO, SIN_MICROFONO] {
                // son trazos sin relleno: lo que ocupan se sabe con la línea puesta
                let r = placa::trazar(&f, s).unwrap().GetWidenedBounds(0.01, None, None, 0.05).unwrap();
                assert!(r.left >= 1.9 && r.top >= 1.9 && r.right <= 22.1 && r.bottom <= 22.1 && r.right - r.left > 13., "{r:?}");
            }
        }
    }
}
