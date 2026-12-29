//! Con la charla cerrada, decir «che» abre a Che. Todo pasa acá adentro: primero se busca un sonido corto y solo, que casi no da trabajo; una red chiquita dice si fue «che» y otra, si es la
//! voz de uno. De lo que oye no guarda ni manda nada; de cada «che» de uno queda el dibujo en `datos/nombre`, para conocerlo. Es el oído del teléfono, y los primeros dibujos vienen de ahí,
//! pero con redes propias: la compu tiene el ventilador al lado del micrófono y a uno más lejos. Oye mientras uno la está usando, y nunca por un auricular sin
//! cable: abrirle el micrófono arruina lo que uno viene escuchando.
use crate::config::config;
use crate::json::a_base64;
use crate::util::*;
use crate::{cosa, habla, red, salida, sistema};
use std::f32::consts::PI;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::channel;
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::core::*;

const HZ: u32 = 16000;
/// Un cuadro: diez milésimas.
const PASO: usize = 160;
/// Lo que mide un dibujo.
const CUADROS: usize = 64;
const BANDAS: usize = 40;
/// Cada cuánto se vacía el micrófono, en milésimas: en silencio, y con algo sonando.
const DE_A: (u64, u64) = (400, 60);
/// Contesta la compu si uno la tocó hace menos que esto, en segundos. Si no, el teléfono.
const USANDO: u32 = 60;
const VUELVE: u64 = 700;
const INSISTE: u64 = 30_000;
/// Cuánto después de que se callan los parlantes vuelve al oído pelado.
const SE_CALLAN: u64 = 30_000;
const DIA: u64 = 86_400_000;
/// Desde cuánto es seguro que fue «che», y desde cuánto puede ser si la voz es bien la de uno.
const SEGURO: f32 = 0.9;
const PARECE: f32 = 0.3;
/// Desde acá queda anotado aunque no alcance: si era uno, dice qué faltó.
const CASI: f32 = 0.2;
/// Cuánto se tiene que parecer a uno, según cuánto se parecen entre sí los suyos. Con más de esto rechaza al que es, y a otros los deja pasar casi igual.
const CORTE: (f32, f32) = (0.3, 0.42);
const MARGEN: f32 = 0.08;
/// Los primeros, dichos a propósito; y cuántos se guardan de los que lo llamaron de verdad.
const VECES: usize = 10;
const DE_VERDAD: usize = 20;
/// El que no llegó, y al ratito tocó el botón: era él.
const LO_TOCO: u64 = 12_000;
const QUIZAS: f32 = 0.35;

// --- la red ---

/// Lo que hace cada capa: cada canal por su lado; lo negativo a cero; guarda lo que le entró; y se lo suma a lo que sale.
const SUELTA: usize = 1;
const CORTA: usize = 2;
const RECUERDA: usize = 4;
const SUMA: usize = 8;

struct Capa {
    entra: usize,
    sale: usize,
    alto: usize,
    ancho: usize,
    salto: usize,
    aire: usize,
    que: usize,
    pesos: Vec<f32>,
    sesgo: Vec<f32>,
}
struct Red(Vec<Capa>);
impl Red {
    fn leer(b: &[u8]) -> Option<Red> {
        let mut va = b.chunks_exact(2).map(|x| u16::from_be_bytes([x[0], x[1]]));
        let capas = (0..va.next()?).map(|_| {
            let mut n = || va.next().map(usize::from);
            let (entra, sale, alto, ancho, salto, aire, que) = (n()?, n()?, n()?, n()?, n()?, n()?, n()?);
            let cuantos = sale * if que & SUELTA != 0 { 1 } else { entra } * alto * ancho;
            let mut leer = |n| Some(va.by_ref().take(n).map(medio).collect::<Vec<_>>()).filter(|v| v.len() == n);
            Some(Capa { entra, sale, alto, ancho, salto, aire, que, pesos: leer(cuantos)?, sesgo: leer(sale)? })
        });
        capas.collect::<Option<Vec<_>>>().map(Red)
    }
    /// Lo que contesta, y lo que sabía justo antes: con eso se compara un sonido con otro.
    fn pasar(&self, dibujo: &[f32]) -> (Vec<f32>, Vec<f32>) {
        let (mut x, mut alto, mut ancho) = (dibujo.to_vec(), CUADROS, BANDAS);
        let (mut antes, mut sabia) = (vec![], vec![]);
        for (k, c) in self.0.iter().enumerate() {
            if c.que & RECUERDA != 0 {
                antes.clone_from(&x);
            }
            if k + 1 == self.0.len() {
                sabia.clone_from(&x);
                x.iter_mut().for_each(|v| *v = v.max(0.));
            }
            let (al, an) = ((alto + 2 * c.aire - c.alto) / c.salto + 1, (ancho + 2 * c.aire - c.ancho) / c.salto + 1);
            let mut y = vec![0f32; c.sale * al * an];
            let mut pesos = c.pesos.iter();
            for (o, y) in y.chunks_exact_mut(al * an).enumerate() {
                for i in if c.que & SUELTA != 0 { o..o + 1 } else { 0..c.entra } {
                    for (ky, kx) in (0..c.alto).flat_map(|a| (0..c.ancho).map(move |b| (a, b))) {
                        let w = pesos.next().unwrap();
                        // De qué columna a cuál, sin salirse del dibujo.
                        let (desde, hasta) = (c.aire.saturating_sub(kx).div_ceil(c.salto), an.min((ancho + c.aire).saturating_sub(kx).div_ceil(c.salto)));
                        for v in 0..al {
                            let f = v * c.salto + ky;
                            if desde >= hasta || f < c.aire || f - c.aire >= alto {
                                continue;
                            }
                            let de = (i * alto + f - c.aire) * ancho + desde * c.salto + kx - c.aire;
                            y[v * an + desde..v * an + hasta].iter_mut().zip(x[de..].iter().step_by(c.salto)).for_each(|(y, x)| *y += w * x);
                        }
                    }
                }
                for z in y {
                    *z += c.sesgo[o];
                    if c.que & CORTA != 0 {
                        *z = z.max(0.);
                    }
                }
            }
            if c.que & SUMA != 0 {
                y.iter_mut().zip(&antes).for_each(|(y, a)| *y += a);
            }
            (x, alto, ancho) = (y, al, an);
        }
        (x, sabia)
    }
}
/// Un número de 16 bits.
fn medio(h: u16) -> f32 {
    let (e, m) = (h as u32 >> 10 & 31, h as u32 & 1023);
    let f = if e == 0 { m as f32 / (1 << 24) as f32 } else { f32::from_bits(e + 112 << 23 | m << 13) };
    if h >> 15 == 1 { -f } else { f }
}

// --- el dibujo ---

const VENTANA: usize = 400;
const FFT: usize = 512;

/// Cuánto suena en cada altura, cuadro por cuadro. Los números son con los que se entrenaron las redes.
struct Lapiz {
    campana: Vec<f32>,
    giros: Vec<(f32, f32)>,
    /// Cada altura: de qué frecuencia arranca, y cuánto toma de ésa y de las que siguen.
    alturas: Vec<(usize, Vec<f32>)>,
}
impl Lapiz {
    fn nuevo() -> Lapiz {
        let mel = |f: f64| 2595. * (1. + f / 700.).log10();
        let (a, b) = (mel(80.), mel(7600.));
        let c: Vec<f64> = (0..BANDAS + 2).map(|i| 700. * (10f64.powf((a + (b - a) * i as f64 / (BANDAS + 1) as f64) / 2595.) - 1.)).collect();
        let altura = |m: usize| {
            let toma = |k: usize| {
                let f = k as f64 * HZ as f64 / FFT as f64;
                ((f - c[m]) / (c[m + 1] - c[m])).min((c[m + 2] - f) / (c[m + 2] - c[m + 1])).max(0.) as f32
            };
            let de = (0..=FFT / 2).find(|k| toma(*k) > 0.).unwrap_or(0);
            (de, (de..=FFT / 2).map(toma).take_while(|t| *t > 0.).collect())
        };
        Lapiz {
            campana: (0..VENTANA).map(|i| 0.5 - 0.5 * (2. * PI * i as f32 / VENTANA as f32).cos()).collect(),
            giros: (0..FFT / 2).map(|i| (2. * PI * i as f32 / FFT as f32).sin_cos()).map(|(s, c)| (c, -s)).collect(),
            alturas: (0..BANDAS).map(altura).collect(),
        }
    }
    /// `son` da la vuelta. Van los cuadros que siguen a `desde`, y llegaron `hasta`. Va sin los graves, que son del ventilador y taparían lo demás. Lo más fuerte es 1, y 39 dB más abajo, 0: así
    /// da lo mismo de cuán lejos hable.
    fn dibujar(&self, son: &[i16], desde: usize, hasta: usize) -> Vec<f32> {
        let mut m = vec![0f32; CUADROS * BANDAS];
        for (c, m) in m.chunks_exact_mut(BANDAS).enumerate() {
            let a = (desde + c) * PASO;
            let mut x = [(0f32, 0f32); FFT];
            for i in 0..VENTANA {
                let k = a + i;
                if k > (VENTANA - PASO) / 2 && k - (VENTANA - PASO) / 2 < hasta * PASO {
                    let k = k - (VENTANA - PASO) / 2;
                    x[i].0 = (son[k % son.len()] as f32 - 0.97 * son[(k - 1) % son.len()] as f32) * self.campana[i];
                }
            }
            self.fourier(&mut x);
            for (m, (de, toma)) in m.iter_mut().zip(&self.alturas) {
                let s: f64 = toma.iter().zip(&x[*de..]).map(|(t, (r, i))| (t * (r * r + i * i)) as f64).sum();
                *m = (1. + s).ln() as f32;
            }
        }
        parejas(m)
    }
    /// Uno que dibujó el teléfono, que los hace con los graves, como si fuera de acá. Lo que allá era silencio, acá también.
    fn del_celu(&self, b: &[u8]) -> Vec<f32> {
        let queda = |(de, toma): &(usize, Vec<f32>)| {
            let q = toma.iter().enumerate().map(|(k, t)| t * (1. + 0.97 * 0.97 - 1.94 * (2. * PI * (de + k) as f32 / FFT as f32).cos())).sum::<f32>();
            (q / toma.iter().sum::<f32>()).ln()
        };
        let queda: Vec<f32> = self.alturas.iter().map(queda).collect();
        parejas(b.iter().enumerate().map(|(i, v)| if *v == 0 { -30. } else { *v as f32 / 255. * 9. + queda[i % BANDAS] }).collect())
    }
    fn fourier(&self, x: &mut [(f32, f32); FFT]) {
        for i in 0..FFT {
            let j = i.reverse_bits() >> (usize::BITS - FFT.trailing_zeros());
            if i < j {
                x.swap(i, j);
            }
        }
        let mut l = 2;
        while l <= FFT {
            for (i, k) in (0..FFT).step_by(l).flat_map(|i| (0..l / 2).map(move |k| (i, k))) {
                let ((c, s), (p, q)) = (self.giros[k * (FFT / l)], (i + k, i + k + l / 2));
                let (a, b) = (x[p], (x[q].0 * c - x[q].1 * s, x[q].0 * s + x[q].1 * c));
                (x[p], x[q]) = ((a.0 + b.0, a.1 + b.1), (a.0 - b.0, a.1 - b.1));
            }
            l *= 2;
        }
    }
}

/// Entre 0 y 1: lo más fuerte es 1.
fn parejas(mut m: Vec<f32>) -> Vec<f32> {
    let tope = m.iter().copied().fold(f32::MIN, f32::max);
    m.iter_mut().for_each(|v| *v = (*v - tope + 9.).max(0.) / 9.);
    m
}

// --- el sonido suelto ---

/// Busca un sonido corto, con silencio a los dos lados o algo mucho más bajo. Un «che» dicho para llamar es eso; un «che, vení», no.
struct Suelto {
    son: Vec<i16>,
    fuerza: [f32; GUARDA],
    pisos: [f32; GUARDA],
    cuadros: usize,
    /// De cuál a cuál fue el último que encontró.
    empezo: usize,
    ultimo: usize,
    fuerte: usize,
    /// Dónde empezó uno que ya está: se espera a que entre todo.
    falta: Option<usize>,
    piso: f32,
    pico: f32,
    previa: i16,
    junto: usize,
}
const GUARDA: usize = 256;
/// Cuánto silencio va antes y después, cuánto puede durar, y cuánto entra en el dibujo de lo de antes.
const ANTES: usize = 25;
const DESPUES: usize = 28;
const DURA: (usize, usize) = (5, 60);
const ENTRA: usize = 14;
/// Cuántos cuadros sueltos se le perdonan al silencio de después; al de antes, uno más.
const FLOJO: usize = 2;
/// Cuánto más bajo que el pico ya es silencio, y cuánto tiene que sobresalir algo de lo demás para contar, en dB. Medido con música, radio y el ventilador atrás.
const BAJA: f32 = 12.;
const PISO: f32 = 5.;
const PICO: f32 = 8.;

impl Suelto {
    fn nuevo() -> Suelto {
        Suelto { son: vec![0; GUARDA * PASO], fuerza: [0.; GUARDA], pisos: [0.; GUARDA], cuadros: 0, empezo: 0, ultimo: 0, fuerte: 0, falta: None, piso: 0., pico: 0., previa: 0, junto: 0 }
    }
    /// Si está sonando algo.
    fn activo(&self) -> bool {
        self.falta.is_some() || self.cuadros > 0 && self.cuadros - self.fuerte < DESPUES + 10
    }
    /// `hay` recibe el dibujo de cada uno que encuentra, qué tan fuerte sonó y cuánto suena lo demás.
    fn oye(&mut self, lapiz: &Lapiz, x: &[i16], hay: &mut impl FnMut(Vec<f32>, f32, f32)) {
        for v in x {
            let n = self.son.len();
            self.son[(self.cuadros * PASO + self.junto) % n] = *v;
            self.junto += 1;
            if self.junto == PASO {
                self.junto = 0;
                self.cuadro();
                if let Some(s) = self.falta.take_if(|s| self.cuadros > *s + CUADROS - ENTRA) {
                    hay(lapiz.dibujar(&self.son, s - ENTRA, self.cuadros), self.pico, self.pisos[s % GUARDA]);
                }
            }
        }
    }
    fn cuadro(&mut self) {
        let t = self.cuadros;
        let mut s = 0f64;
        for v in &self.son[t % GUARDA * PASO..][..PASO] {
            s += (*v as f64 - 0.97 * self.previa as f64).powi(2);
            self.previa = *v;
        }
        let e = (10. * (s / PASO as f64 + 1.).log10()) as f32;
        self.piso = match t {
            0..30 if t == 0 || e < self.piso || self.piso < 1. => e,
            0..30 => self.piso,
            _ => self.piso + if e < self.piso { 0.2 * (e - self.piso) } else { (e - self.piso).min(0.03) },
        };
        (self.fuerza[t % GUARDA], self.pisos[t % GUARDA]) = (e, self.piso);
        if e > self.piso + PISO {
            self.fuerte = t;
        }
        self.cuadros += 1;
        if self.falta.is_none() && t >= ANTES + DURA.1 + DESPUES {
            self.buscar(t);
        }
    }
    fn buscar(&mut self, t: usize) {
        let en = |k: usize| self.fuerza[k % GUARDA];
        let f = t - DESPUES;
        let pico = (f + 1 - DURA.1..=f).map(en).fold(0., f32::max);
        let suelo = self.pisos[f % GUARDA];
        let u = (suelo + PISO).max(pico - BAJA);
        if en(f) <= u || pico < suelo + PICO || (f + 1..=t).filter(|k| en(*k) > u).count() > FLOJO {
            return;
        }
        let (mut s, mut calla) = (f, 0);
        for k in (f - DURA.1..=f).rev() {
            if calla == 6 {
                break;
            }
            (s, calla) = if en(k) > u { (k, 0) } else { (s, calla + 1) };
        }
        if s <= self.ultimo || !(DURA.0..=DURA.1).contains(&(f + 1 - s)) || (s - ANTES..s).filter(|k| en(*k) > u).count() > FLOJO + 1 {
            return;
        }
        (self.empezo, self.ultimo, self.pico, self.falta) = (s, f, pico, Some(s));
    }
    /// Lo que se oyó desde un poco antes de ése.
    fn desde_ese(&self) -> Vec<i16> {
        let (n, hasta) = (self.son.len(), self.cuadros * PASO + self.junto);
        ((self.empezo.saturating_sub(20) * PASO).max(hasta.saturating_sub(n))..hasta).map(|i| self.son[i % n]).collect()
    }
    /// Hace cuánto terminó ése, en milésimas.
    fn hace(&self) -> u64 {
        ((self.cuadros - 1 - self.ultimo) * PASO + self.junto) as u64 * 1000 / HZ as u64
    }
}

// --- su voz ---

/// Los que dijo a propósito en el teléfono, los que ya lo llamaron allá, y los que lo llamaron acá.
const DEL_CELU: &str = "nombre/nombre";
const DEL_CELU_MAS: &str = "nombre/nombre.mas";
const DE_ACA: &str = "nombre/de-aca";
const APAGADO: &str = "nombre/apagado";

/// Cómo suena uno: lo que tienen en común sus «che», y cuánto hay que parecerse.
struct Suya {
    suena: Vec<f32>,
    corte: f32,
}
fn dibujos(cual: &str) -> Vec<Vec<u8>> {
    std::fs::read(datos(cual)).unwrap_or_default().chunks_exact(CUADROS * BANDAS).map(<[u8]>::to_vec).collect()
}
fn sena(voz: &Red, dibujo: &[f32]) -> Vec<f32> {
    parejo(voz.pasar(dibujo).1)
}
fn parejo(mut x: Vec<f32>) -> Vec<f32> {
    let s = x.iter().map(|v| v * v).sum::<f32>().max(1e-9).sqrt();
    x.iter_mut().for_each(|v| *v /= s);
    x
}
fn parecido(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}
fn conocer(voz: &Red, lapiz: &Lapiz) -> Option<Suya> {
    let mut hay = dibujos(DEL_CELU);
    if hay.len() < VECES {
        return None;
    }
    hay.extend(dibujos(DEL_CELU_MAS));
    let de_aca = |b: Vec<u8>| b.iter().map(|v| *v as f32 / 255.).collect();
    let van: Vec<Vec<f32>> = hay.iter().map(|b| lapiz.del_celu(b)).chain(dibujos(DE_ACA).into_iter().map(de_aca)).map(|d| sena(voz, &d)).collect();
    let mut todos = vec![0f32; van[0].len()];
    van.iter().for_each(|v| todos.iter_mut().zip(v).for_each(|(t, v)| *t += v));
    // Cada uno contra los otros: cuánto se parece uno a sí mismo.
    let mut cada: Vec<f32> = van.iter().map(|v| parecido(v, &parejo(todos.iter().zip(v).map(|(t, v)| t - v).collect()))).collect();
    cada.sort_by(f32::total_cmp);
    Some(Suya { suena: parejo(todos), corte: (cada[cada.len() / 10] - MARGEN).clamp(CORTE.0, CORTE.1) })
}

/// De los que recién parecieron un «che», el que más suena a uno: si resulta que lo era, sirve para conocerlo mejor.
struct Ultimo {
    dibujo: Vec<u8>,
    cuando: u64,
    suyo: f32,
}
static ULTIMO: Mutex<Option<Ultimo>> = Mutex::new(None);
/// Hay una charla: el micrófono es de ella. Y cuándo terminó la última.
static EN_CHARLA: AtomicBool = AtomicBool::new(false);
static TERMINO: AtomicU64 = AtomicU64::new(0);
/// La charla la abrió su nombre, y todavía oye por el mismo micrófono.
static PRESTA: AtomicBool = AtomicBool::new(false);

fn aprender(b: Vec<u8>) {
    aparte(move || {
        let mut van = dibujos(DE_ACA);
        van.push(b);
        let nuevos = van[van.len().saturating_sub(DE_VERDAD)..].concat();
        if let Err(e) = std::fs::write(datos(DE_ACA), nuevos) {
            anotar(format!("su nombre: no pude guardar cómo lo dijo: {e}"));
        }
    });
}
/// Se abrió una charla. Si fue con el botón, el «che» que no alcanzó era de uno.
pub fn abrio(diciendolo: bool) {
    EN_CHARLA.store(true, Relaxed);
    let u = ULTIMO.lock().unwrap().take_if(|_| !diciendolo);
    if let Some(u) = u.filter(|u| ahora() - u.cuando < LO_TOCO && u.suyo >= QUIZAS) {
        aprender(u.dibujo);
    }
}
/// Terminó. Si la abrió diciéndolo y siguió hablando, estuvo bien.
pub fn cerro(hablo: bool) {
    TERMINO.store(ahora(), Relaxed);
    EN_CHARLA.store(false, Relaxed);
    devolver();
    if let Some(u) = ULTIMO.lock().unwrap().take().filter(|_| hablo) {
        aprender(u.dibujo);
    }
}

/// La charla ya oye por el suyo.
pub fn devolver() {
    PRESTA.store(false, Relaxed);
}

// --- prenderlo ---

/// Si ya conoce a alguien.
pub fn hay() -> bool {
    config("che.nombre.redes").hay() && habla::hay() && datos(DEL_CELU).is_file()
}
static PRENDIDO: AtomicBool = AtomicBool::new(false);
pub fn prendido() -> bool {
    PRENDIDO.load(Relaxed)
}
pub fn prender(si: bool) {
    PRENDIDO.store(si, Relaxed);
    _ = if si { std::fs::remove_file(datos(APAGADO)) } else { std::fs::write(datos(APAGADO), "") };
}

pub fn empezar() {
    let donde = config("che.nombre.redes").texto();
    if donde.is_empty() || !habla::hay() {
        return;
    }
    PRENDIDO.store(!datos(APAGADO).exists(), Relaxed);
    hilo("che, su nombre", move || {
        let leer = |cual: &str| std::fs::read(raiz().join(donde).join(cual)).ok().and_then(|b| Red::leer(&b));
        let (Some(palabra), Some(voz)) = (leer("che.bin"), leer("voz.bin")) else { return anotar("su nombre: no encontré las redes") };
        let (lapiz, mut fallo, mut pidio, mut sono) = (Lapiz::nuevo(), String::new(), None, None);
        loop {
            dormir(500);
            // Los que fue aprendiendo el teléfono.
            if pidio.is_none_or(|t| ahora() - t > DIA) {
                pidio = Some(ahora());
                al_celular(r#"{"que":"dibujos"}"#);
            }
            // Cada vez que abre se fija de nuevo cómo suena uno: pudo aprender algo, acá o allá.
            let Some(suya) = conviene().then(|| conocer(&voz, &lapiz)).flatten() else { continue };
            let mut o = Oido { palabra: &palabra, voz: &voz, lapiz: &lapiz, suya, raton: (POINT::default(), 0), sueltos: 0 };
            if let Err(e) = o.escuchar(&mut sono) {
                if fallo != e.message() {
                    fallo = e.message();
                    anotar(format!("su nombre: no pude oír: {fallo}"));
                }
                dormir(INSISTE);
            }
        }
    });
}
fn conviene() -> bool {
    prendido() && !EN_CHARLA.load(Relaxed) && ahora().saturating_sub(TERMINO.load(Relaxed)) > VUELVE && sistema::quieto() < USANDO
}
fn dormir(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}
fn al_celular(que: &'static str) {
    let puerta = config("che.nombre.celular").texto();
    if !puerta.is_empty() {
        aparte(move || _ = red::pedir("POST", &format!("{puerta}/nombre"), "Content-Type: application/json", que, 10_000));
    }
}
/// Si ya está hablando con Che por el teléfono.
fn hablan_por_el_celular() -> bool {
    let puerta = config("che.nombre.celular").texto();
    !puerta.is_empty() && red::pedir_json("GET", &format!("{puerta}/estado"), "", "", 500).is_some_and(|e| e.en("charla").si())
}

struct Oido<'a> {
    palabra: &'a Red,
    voz: &'a Red,
    lapiz: &'a Lapiz,
    suya: Suya,
    /// Dónde estaba el mouse, y cuándo se movió: lo otro que uno toca es el teclado.
    raton: (POINT, u64),
    sueltos: u32,
}
impl Oido<'_> {
    /// `sono`: la última vez que salió algo por los parlantes.
    fn escuchar(&mut self, sono: &mut Option<u64>) -> Result<()> {
        let prueba = config("che.nombre.oye").texto(); // para probar sin nadie hablando
        if !prueba.is_empty() {
            self.de_archivo(prueba);
            return Ok(());
        }
        // Con algo sonando en los parlantes hace falta el oído que se los saca, que cuesta ocho veces más que el pelado.
        let suenan = |s: &Option<u64>| s.is_some_and(|t| ahora() - t < SE_CALLAN);
        let (limpio, mut suelto) = (suenan(sono), Suelto::nuevo());
        let micro = Micro::abrir(limpio)?;
        while conviene() && suenan(sono) == limpio && !micro.otra.hay() {
            dormir(if suelto.activo() { DE_A.1 } else { DE_A.0 });
            let (son, llego) = (micro.vaciar()?, ahora());
            if let Some(a) = self.oir(&mut suelto, &son, llego, || micro.otro_oye().unwrap_or(false)) {
                prestar(&a, suelto.desde_ese(), llego, || micro.vaciar())?;
                break;
            }
            if micro.suenan_los_parlantes() {
                *sono = Some(ahora());
            }
        }
        let minutos = suelto.cuadros / 6000;
        if minutos >= 10 {
            anotar(format!("su nombre: {minutos} min oyendo, {} sonidos sueltos, la pieza a {:.0} dB", self.sueltos, suelto.piso));
        }
        Ok(())
    }
    fn de_archivo(&mut self, cual: &str) {
        let b = std::fs::read(cual).unwrap_or_default();
        let mut suelto = Suelto::nuevo();
        let mut va = b.chunks(PASO * 2 * 6).map(|c| c.chunks_exact(2).map(|x| i16::from_le_bytes([x[0], x[1]])).collect::<Vec<i16>>());
        while conviene() && let Some(son) = va.next() {
            dormir(DE_A.1);
            let llego = ahora();
            if let Some(a) = self.oir(&mut suelto, &son, llego, || false) {
                _ = prestar(&a, suelto.desde_ese(), llego, || Ok(va.next().unwrap_or_else(|| vec![0; PASO * 6])));
                return;
            }
        }
        while conviene() {
            dormir(DE_A.0);
        }
    }

    /// Lo que sonó hasta las `llego`. Si lo llamó, por dónde pasarle lo que siga diciendo.
    fn oir(&mut self, suelto: &mut Suelto, son: &[i16], llego: u64, otro: impl Fn() -> bool) -> Option<habla::Cola> {
        let p = sistema::raton();
        if p != self.raton.0 {
            self.raton = (p, ahora());
        }
        let mut hay = vec![];
        suelto.oye(self.lapiz, son, &mut |d, pico, piso| hay.push((d, pico - piso)));
        let lo_llamo = hay.into_iter().any(|(dibujo, sobra)| self.sonido(&dibujo, sobra, &otro));
        if !lo_llamo {
            return None;
        }
        let ((da, llega), escribe, fin) = (channel(), sistema::sin_tocar() < 1500 && ahora() - self.raton.1 > 2000, llego.saturating_sub(suelto.hace()));
        PRESTA.store(true, Relaxed);
        avisar(move |i| i.lo_llamo(escribe, fin, da));
        llega.recv_timeout(Duration::from_secs(2)).ok()
    }
    /// Dice si era uno llamándolo.
    fn sonido(&mut self, dibujo: &[f32], sobra: f32, otro: impl Fn() -> bool) -> bool {
        self.sueltos += 1;
        let es = 1. / (1. + (-self.palabra.pasar(dibujo).0[0]).exp());
        if es < CASI {
            return false;
        }
        // Cuanto menos claro el «che», más tiene que ser su voz.
        let (suyo, pide) = (parecido(&sena(self.voz, dibujo), &self.suya.suena), self.suya.corte + (SEGURO - es).max(0.) / 2.);
        let porque_no = || {
            Some(if sistema::trabada() { "la sesión está trabada" } else if otro() { "otro programa usa el micrófono" } else if hablan_por_el_celular() { "está hablando por el teléfono" } else { return None })
        };
        let es_el = es >= PARECE && suyo >= pide;
        let no = es_el.then(porque_no).flatten();
        let como = if let Some(no) = no { format!(", pero {no}") } else if es_el { ": se abre".into() } else { String::new() };
        anotar(format!("su nombre: {} «che», {es:.2}; su voz, {suyo:.2} de {pide:.2}; {sobra:.0} dB arriba de lo demás{como}", if es < PARECE { "apenas" } else if es < SEGURO { "quizás" } else { "oyó" }));
        let mut u = ULTIMO.lock().unwrap();
        if es_el || u.as_ref().is_none_or(|u| suyo > u.suyo || ahora() - u.cuando >= LO_TOCO) {
            *u = Some(Ultimo { dibujo: dibujo.iter().map(|v| (v * 255.).round() as u8).collect(), cuando: ahora(), suyo });
        }
        drop(u);
        if !es_el || no.is_some() || EN_CHARLA.swap(true, Relaxed) {
            return false;
        }
        al_celular(r#"{"que":"lo_tome","cuerpo":"pc"}"#); // que también lo oyó, y no tiene que contestar
        true
    }
}

/// Le va pasando a la charla lo que oye el mismo micrófono, desde el «che»: abrir otro tarda, y lo que uno dice pegado se perdía. Hasta que lo devuelve, que es cuando uno terminó de decirlo.
fn prestar(a: &habla::Cola, mut son: Vec<i16>, mut llego: u64, mut mas: impl FnMut() -> Result<Vec<i16>>) -> Result<()> {
    while PRESTA.load(Relaxed) && EN_CHARLA.load(Relaxed) {
        if !son.is_empty() {
            let b: Vec<u8> = son.iter().flat_map(|x| x.to_le_bytes()).collect();
            _ = a.send((0, cosa! { "que" => "son", "t" => llego, "b" => a_base64(&b) }.to_string()));
        }
        dormir(DE_A.1);
        (son, llego) = (mas()?, ahora());
    }
    Ok(())
}

/// Junta solo hasta dos segundos, y se lo vacía cada tanto: en silencio casi no hay trabajo.
struct Micro {
    otra: salida::Otra,
    cuales: IMMDeviceEnumerator,
    _abierto: IAudioClient2,
    entra: IAudioCaptureClient,
    parlantes: Option<IAudioMeterInformation>,
}
impl Micro {
    /// `limpio`: sin lo que sale por los parlantes, como lo pide el dictado (oreja.rs). Si no, tal cual entra.
    fn abrir(limpio: bool) -> Result<Micro> {
        unsafe {
            let cuales: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let otra = salida::Otra::desde_ahora(&cuales)?;
            // El de siempre. Uno sin cable no: abrirlo le baja la calidad a lo que uno está escuchando. Si es ése, otro.
            let hay = cuales.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
            let todos = cuales.GetDefaultAudioEndpoint(eCapture, eConsole).into_iter().chain((0..hay.GetCount()?).filter_map(|i| hay.Item(i).ok()));
            let c: IAudioClient2 = todos.into_iter().find(|d| !salida::sin_cable(d)).ok_or(ERROR_NOT_FOUND)?.Activate(CLSCTX_ALL, None)?;
            let (como, opciones) = if limpio { (AudioCategory_VoiceTyping, AUDCLNT_STREAMOPTIONS_NONE) } else { (AudioCategory_Other, AUDCLNT_STREAMOPTIONS_RAW) };
            c.SetClientProperties(&AudioClientProperties { cbSize: size_of::<AudioClientProperties>() as u32, eCategory: como, Options: opciones, ..Default::default() })?;
            let f = WAVEFORMATEX { wFormatTag: 1, nChannels: 1, nSamplesPerSec: HZ, nAvgBytesPerSec: HZ * 2, nBlockAlign: 2, wBitsPerSample: 16, cbSize: 0 };
            c.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, 20_000_000, 0, &f, None)?;
            let entra = c.GetService()?;
            c.Start()?;
            // Lo que va a un auricular sin cable no suena en la pieza.
            let parlantes = cuales.GetDefaultAudioEndpoint(eRender, eConsole).ok().filter(|d| !salida::sin_cable(d)).and_then(|d| d.Activate(CLSCTX_ALL, None).ok());
            Ok(Micro { otra, cuales, _abierto: c, entra, parlantes })
        }
    }
    fn suenan_los_parlantes(&self) -> bool {
        self.parlantes.as_ref().is_some_and(|p| unsafe { p.GetPeakValue() }.is_ok_and(|v| v > 0.001))
    }
    fn vaciar(&self) -> Result<Vec<i16>> {
        let mut son = vec![];
        unsafe {
            while self.entra.GetNextPacketSize()? > 0 {
                let (mut p, mut n, mut como) = (std::ptr::null_mut(), 0, 0);
                self.entra.GetBuffer(&mut p, &mut n, &mut como, None, None)?;
                let mudo = como & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
                son.extend((0..n as usize).map(|i| if mudo { 0 } else { *(p as *const i16).add(i) }));
                self.entra.ReleaseBuffer(n)?;
            }
        }
        Ok(son)
    }
    /// Si otro programa está oyendo por algún micrófono: una llamada, un dictado, una grabación.
    fn otro_oye(&self) -> Result<bool> {
        unsafe {
            let hay = self.cuales.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
            for i in 0..hay.GetCount()? {
                let m: IAudioSessionManager2 = hay.Item(i)?.Activate(CLSCTX_ALL, None)?;
                let son = m.GetSessionEnumerator()?;
                for k in 0..son.GetCount()? {
                    let s: IAudioSessionControl2 = son.GetSession(k)?.cast()?;
                    if s.GetState()? == AudioSessionStateActive && s.GetProcessId()? != std::process::id() {
                        return Ok(true);
                    }
                }
            }
        }
        Ok(false)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::json::Json;
    use std::path::PathBuf;

    /// Un ruidito, y encima un sonido de `largo` cuadros en `en`.
    fn con(sones: &[(usize, usize)], cuadros: usize) -> Vec<i16> {
        let mut x: Vec<i16> = (0..cuadros * PASO).map(|i| (i * 7919 % 13) as i16 - 6).collect();
        for (en, largo) in sones {
            for i in en * PASO..(en + largo) * PASO {
                x[i] = ((i as f32 * 0.9).sin() * 6000.) as i16;
            }
        }
        x
    }
    fn oidos(x: &[i16]) -> usize {
        let (l, mut s, mut n) = (Lapiz::nuevo(), Suelto::nuevo(), 0);
        x.chunks(700).for_each(|c| s.oye(&l, c, &mut |_, _, _| n += 1));
        n
    }
    #[test]
    fn oye_lo_corto_y_solo() {
        assert_eq!(oidos(&con(&[(200, 25)], 400)), 1);
        assert_eq!(oidos(&con(&[(200, 25), (400, 30)], 600)), 2);
        assert_eq!(oidos(&con(&[(200, 25), (235, 80)], 500)), 0, "seguido de más, no llama a nadie");
        assert_eq!(oidos(&con(&[(200, 120)], 500)), 0, "largo");
        assert_eq!(oidos(&con(&[], 500)), 0);
    }
    /// Para `pruebas/llamar.py`: los «che» de una voz de mentira, dibujados. `SON` es la grabación y `DIBUJOS`, a dónde van.
    #[test]
    #[ignore = "escribe un archivo"]
    fn dibuja_una_voz() {
        let son: Vec<i16> = std::fs::read(std::env::var("SON").unwrap()).unwrap().chunks_exact(2).map(|x| i16::from_le_bytes([x[0], x[1]])).collect();
        let (l, mut s, mut van) = (Lapiz::nuevo(), Suelto::nuevo(), vec![]);
        s.oye(&l, &son, &mut |d, _, _| van.extend(d.iter().map(|v| (v * 255.).round() as u8)));
        eprintln!("{} dibujos", van.len() / CUADROS / BANDAS);
        std::fs::write(std::env::var("DIBUJOS").unwrap(), van).unwrap();
    }
    #[test]
    fn los_numeros_chicos() {
        assert_eq!([0x3C00, 0xC000, 0x3555, 0, 1].map(medio), [1., -2., 0.33325195, 0., 5.9604645e-8]);
    }
    #[test]
    fn el_dibujo_va_de_cero_a_uno() {
        let d = Lapiz::nuevo().dibujar(&con(&[(20, 25)], GUARDA), 6, 6 + CUADROS);
        assert!(d.len() == CUADROS * BANDAS && d.iter().all(|v| (0. ..=1.).contains(v)) && d.contains(&1.));
    }
    /// Con el micrófono de verdad, sin guardar ni mandar nada: cuánto tarda en dar sonido, qué tan fuerte suena la pieza y cuántos sonidos sueltos encuentra en veinte segundos.
    #[test]
    #[ignore = "abre el micrófono"]
    fn oye_la_pieza() {
        unsafe { _ = CoInitializeEx(None, COINIT_MULTITHREADED) };
        for limpio in [false, true] {
            let t = std::time::Instant::now();
            let (m, l, mut s, mut n, mut dio) = (Micro::abrir(limpio).unwrap(), Lapiz::nuevo(), Suelto::nuevo(), vec![], None);
            while t.elapsed() < Duration::from_secs(20) {
                dormir(DE_A.1);
                let x = m.vaciar().unwrap();
                dio = dio.or(x.iter().any(|v| v.unsigned_abs() > 2).then(|| t.elapsed()));
                s.oye(&l, &x, &mut |_, pico, piso| n.push(pico - piso));
            }
            eprintln!("limpio {limpio}: dio sonido a los {dio:.1?}; la pieza a {:.0} dB; sueltos {n:.0?}; otro oye {:?}; suenan los parlantes {}", s.piso, m.otro_oye(), m.suenan_los_parlantes());
            assert!(s.cuadros > 1700);
        }
    }
    /// La pieza sin nadie, altura por altura, por el oído pelado y por el que saca los parlantes: sólo promedios, no guarda ni manda nada. Con eso se prueba aparte cuánto pierde un «che».
    #[test]
    #[ignore = "abre el micrófono"]
    fn como_suena_la_pieza() {
        unsafe { _ = CoInitializeEx(None, COINIT_MULTITHREADED) };
        let l = Lapiz::nuevo();
        for limpio in [false, true] {
            let (m, mut s, mut x) = (Micro::abrir(limpio).unwrap(), Suelto::nuevo(), vec![]);
            dormir(1800);
            m.vaciar().unwrap();
            dormir(1800);
            m.vaciar().unwrap(); // que se asiente
            for _ in 0..8 {
                dormir(1500);
                x.extend(m.vaciar().unwrap());
            }
            s.oye(&l, &x, &mut |_, _, _| ());
            let mut van = vec![vec![]; BANDAS];
            for c in 0..(x.len() - VENTANA) / PASO {
                let mut f = [(0f32, 0f32); FFT];
                (0..VENTANA).for_each(|i| f[i].0 = x[c * PASO + i] as f32 * l.campana[i]);
                l.fourier(&mut f);
                van.iter_mut().zip(&l.alturas).for_each(|(v, (de, t))| v.push(t.iter().zip(&f[*de..]).map(|(t, (r, i))| t * (r * r + i * i)).sum::<f32>()));
            }
            van.iter_mut().for_each(|v| v.sort_by(f32::total_cmp));
            let fila = |f: &dyn Fn(&[f32]) -> f32| van.iter().map(|v| format!("{:.4e}", f(v))).collect::<Vec<_>>().join(", ");
            let en = |p: f32| move |v: &[f32]| v[(p * (v.len() - 1) as f32) as usize];
            eprintln!(r#"{{"limpio": {limpio}, "piso": {:.2}, "cuadros": {}, "media": [{}], "q50": [{}], "q90": [{}], "q99": [{}]}}"#, s.piso, van[0].len(), fila(&|v| v.iter().sum::<f32>() / v.len() as f32), fila(&en(0.5)), fila(&en(0.9)), fila(&en(0.99)));
        }
    }
    /// Con uno adelante diciendo «che»: de cada sonido, qué tan fuerte llegó, cuánto pareció un «che» y cuánto su voz, por el oído pelado y por el que saca los parlantes. Sólo números: no guarda
    /// ni manda nada. `ISLA_RAIZ` es la isla de uno, y `SEGUNDOS`, cuánto escucha.
    #[test]
    #[ignore = "abre el micrófono, y hace falta uno que hable"]
    fn su_nombre_de_verdad() {
        let dura = std::env::var("SEGUNDOS").map_or(60, |s| s.parse().unwrap());
        let leer = |c: &str| Red::leer(&std::fs::read(raiz().join(config("che.nombre.redes").texto()).join(c)).unwrap()).unwrap();
        std::thread::scope(|donde| {
            for limpio in [false, true] {
                donde.spawn(move || {
                    unsafe { _ = CoInitializeEx(None, COINIT_MULTITHREADED) };
                    let (palabra, voz, l, mut s) = (leer("che.bin"), leer("voz.bin"), Lapiz::nuevo(), Suelto::nuevo());
                    let (suya, m, t) = (conocer(&voz, &l).unwrap(), Micro::abrir(limpio).unwrap(), std::time::Instant::now());
                    let (mut fuerzas, mut visto, como) = (vec![], 0, if limpio { "limpio" } else { "pelado" });
                    eprintln!("{como}: pide {:.2}", suya.corte);
                    while t.elapsed() < Duration::from_secs(dura) {
                        dormir(DE_A.1);
                        s.oye(&l, &m.vaciar().unwrap(), &mut |d, pico, piso| {
                            let es = 1. / (1. + (-palabra.pasar(&d).0[0]).exp());
                            eprintln!("{} {como}: {:.0} dB arriba de {piso:.0}; «che» {es:.2}; su voz {:.2}", ya_dice(), pico - piso, parecido(&sena(&voz, &d), &suya.suena));
                        });
                        (visto..s.cuadros).for_each(|k| fuerzas.push(s.fuerza[k % GUARDA] - s.pisos[k % GUARDA]));
                        visto = s.cuadros;
                    }
                    fuerzas.sort_by(f32::total_cmp);
                    let en = |p: f32| fuerzas[(p * (fuerzas.len() - 1) as f32) as usize];
                    eprintln!("{como}: la pieza a {:.0} dB; arriba de eso, la mitad del tiempo {:.0}, el 90 % {:.0}, el 97 % {:.0}, el 99 % {:.0}", s.piso, en(0.5), en(0.9), en(0.97), en(0.99));
                });
            }
        });
    }
    /// Contra lo que daban al entrenarlas, sonido por sonido. `NOMBRE` es la carpeta de la prueba que sale con ellas, y `REDES` la de las redes.
    #[test]
    #[ignore = "necesita la grabación de prueba y las redes, que no van en el repo"]
    fn da_lo_mismo_que_al_entrenarlas() {
        let carpeta = |v: &str| PathBuf::from(std::env::var(v).unwrap());
        let son: Vec<i16> = std::fs::read(carpeta("NOMBRE").join("che.pcm")).unwrap().chunks_exact(2).map(|x| i16::from_le_bytes([x[0], x[1]])).collect();
        for cual in ["che", "voz"] {
            let red = Red::leer(&std::fs::read(carpeta("REDES").join(format!("{cual}.bin"))).unwrap()).unwrap();
            let pide = Json::leer(&std::fs::read_to_string(carpeta("NOMBRE").join(format!("{cual}.json"))).unwrap()).unwrap();
            let (l, mut s, mut da) = (Lapiz::nuevo(), Suelto::nuevo(), vec![]);
            let t = std::time::Instant::now();
            for c in son.chunks(960) {
                s.oye(&l, c, &mut |d, pico, _| {
                    let (dice, sabia) = red.pasar(&d);
                    da.push([&[pico, dice[0]], &sabia[..4]].concat());
                });
            }
            eprintln!("{cual}: {} sonidos en {:?}, de {} s", da.len(), t.elapsed(), son.len() / HZ as usize);
            assert_eq!(da.len(), pide.lista().len());
            let peor = da.iter().zip(pide.lista()).flat_map(|(a, b)| a.iter().zip(b.lista()).map(|(a, b)| (*a as f64 - b.num().unwrap()).abs()).collect::<Vec<_>>()).fold(0., f64::max);
            eprintln!("lo que más se aparta: {peor:.4}");
            assert!(peor < 0.02);
        }
    }
}
