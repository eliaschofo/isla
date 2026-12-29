//! Una charla, del lado de la oreja y la boca: cuándo terminó de hablar uno, cuándo le habla encima a Che, y qué se ve mientras tanto.
use super::boca::{Boca, Paso};
use super::escriba::{Escriba, Llega};
use super::mesa::{Che, Como, Dicho, oidas};
use super::oreja::{HZ, Oreja, PASO};
use super::palabras::*;
use super::*;
use std::collections::VecDeque;

// Cuándo empieza a pensar. Lo último que uno dice se escribe un rato después de callarse, y adelantarse mal sale caro: se espera a que esté quieto; menos, si ya hace rato que calló.
const ADELANTA: u64 = 260;
const ASIENTA: u64 = 150;
const SEGURO: u64 = 330;
const QUIETA: u64 = 70;
// Cuánto silencio alcanza para dar por terminado lo que dijo: una orden suelta, lo de siempre, y si quedó colgado en un «de» o un «y».
const FACIL: u64 = 430;
const NORMAL: u64 = 600;
const HABLANDO: u64 = 700;
const COLGADO: u64 = 1500;
// Uno piensa en voz alta, con pausas de más de un segundo. Mientras la cabeza no tenga qué contestar, esperarlo no demora nada. Si lo cortó igual, la próxima lo espera más.
const PIENSA: u64 = 2400;
const A_MITAD: u64 = 6000;
const MAS: u64 = 600;
const PACIENTE: u64 = 2600;
/// Con ruido no hay silencio: ahí cuenta cuánto hace que no se escribe nada nuevo.
const RUIDO: u64 = 300;
/// Hasta cuándo se espera a quien escribe, desde que uno calló; y cuánto más se le da a uno si por cómo lo dijo parece que sigue.
const TARDA: u64 = 800;
const SIGUE: u64 = 2200;
const SIGUE_FACIL: u64 = 1000;
/// Lo que tarda en llegar al micrófono lo último que dijo Che.
const COLA: u64 = 400;
/// Por cómo lo dijo está a medio decir: ni se empieza a pensar hasta que haga un rato que calló.
const A_MEDIAS: f64 = 0.3;
const PAUSA: u64 = 900;
/// Dijo «che» y nada más: cuánto se espera, por si sigue, antes de saludarlo. Si con el ruido no se sabe, hasta acá.
const SALUDO: u64 = 1100;
const SALUDO_CON_RUIDO: u64 = 4000;
/// Una palabra sola que terminó antes de esto es el «che», haya escrito lo que haya escrito.
const ES_EL_CHE: u64 = 250;
/// Quien le presta el micrófono dejó de pasarle lo que oye.
const SE_CORTO: u64 = 500;

/// Más bajo que esto, el micrófono todavía no da nada.
const MUDO: f32 = 7.;
/// El fondo se mira de a cien milésimas, y valen las de los últimos cuatro segundos.
const MIRA: usize = 5;
const MIRADAS: usize = 40;

/// Lo que suena donde está uno, en decibeles: qué es el fondo, qué es de los demás y qué es lo que dice uno. Es la misma regla que la del teléfono, y tiene que dar lo mismo.
#[derive(Default)]
pub struct Pieza {
    /// Lo más callado de los últimos segundos. Un promedio no sirve: lo sube la propia voz, y con ruido termina arriba de lo que uno dice.
    fondo: f32,
    potencia: VecDeque<f64>,
    miradas: VecDeque<f32>,
    /// Lo más fuerte que suena cuando uno calla. Si se despega del fondo hay gente, o una tele: un ventilador es parejo.
    otros: f32,
    gente: bool,
    /// Qué tan fuerte habla uno.
    voz: f32,
    nivel: f32,
    recien: [f32; 30],
    cuadros: usize,
    seguidas: u32,
    ventana: Vec<i16>,
    hasta_tono: u64,
    sonoras: u32,
    pub hay_voz: bool,
    pub ultima_voz: u64,
    ultima_suya: u64,
    /// Cuándo volvió a haber voz después de un rato callado.
    retomo: u64,
}

impl Pieza {
    /// Veinte milésimas, y a qué hora sonaron. Dice si el micrófono ya da algo.
    fn oye(&mut self, b: &[i16], ya: u64) -> bool {
        let p = b.iter().map(|x| (*x as f64).powi(2)).sum::<f64>() / b.len() as f64;
        let db = (20. * (p.sqrt() + 1.).log10()) as f32;
        if self.cuadros == 0 && db < MUDO {
            return false;
        }
        self.recien[self.cuadros % 30] = db;
        self.cuadros += 1;
        if db >= MUDO {
            self.mirar_el_fondo(p);
        }
        if self.voz > 0. {
            if db >= self.voz - 9. {
                self.ultima_suya = ya;
            }
            // Hace un rato que uno calla: esto es de otro.
            if ya.saturating_sub(self.ultima_suya) > 400 && db < self.voz - 6. {
                self.otros += (db - self.otros) * if db > self.otros { 0.35 } else { 0.004 };
            }
        }
        self.gente = self.voz > 0. && self.otros - self.fondo > 9.;
        let arriba = |del_fondo: f32, de_otros: f32| db > (self.fondo + del_fondo).max(26.) && db > self.voz - 15. && (!self.gente || db > self.otros + de_otros);
        let fuerte = arriba(if self.hay_voz { 6. } else { 9. }, 3.);
        // Un «sí» suelto suena más bajo que una frase: con que se despegue apenas alcanza, si es una voz.
        let apenas = arriba(4., 1.);
        self.ventana.drain(..self.ventana.len().saturating_sub(PASO));
        self.ventana.resize(PASO, 0);
        self.ventana.extend_from_slice(b);
        let apenas = apenas && tono(&self.ventana);
        self.seguidas = if fuerte { self.seguidas + 1 } else { 0 };
        if apenas {
            self.sonoras = if ya.saturating_sub(self.hasta_tono) > 150 { 1 } else { self.sonoras + 1 };
            self.hasta_tono = ya;
        }
        if self.seguidas >= if self.hay_voz { 1 } else { 3 } || apenas && self.sonoras >= 3 {
            if ya.saturating_sub(self.ultima_voz) > 500 {
                self.retomo = ya;
            }
            (self.hay_voz, self.ultima_voz) = (true, ya);
        } else if ya.saturating_sub(self.ultima_voz) > 160 {
            self.hay_voz = false;
        }
        self.nivel = ((db - self.fondo - 6.) / 34.).clamp(0., 1.);
        true
    }
    fn mirar_el_fondo(&mut self, p: f64) {
        self.potencia.push_back(p);
        if self.potencia.len() > MIRA {
            self.potencia.pop_front();
        }
        let n = self.potencia.len();
        // Mientras no hay ninguna entera, vale la que se está mirando.
        let m = if n == MIRA || self.miradas.len() < 2 { (10. * (self.potencia.iter().sum::<f64>() / n as f64 + 1.).log10()) as f32 } else { f32::MAX };
        match self.miradas.back_mut() {
            Some(u) => *u = u.min(m),
            None => self.miradas.push_back(m),
        }
        if self.cuadros % MIRA == 0 {
            self.miradas.push_back(m);
            if self.miradas.len() > MIRADAS + 1 {
                self.miradas.pop_front();
            }
        }
        self.fondo = self.miradas.iter().fold(f32::MAX, |a, b| a.min(*b)) + 1.;
    }
    /// La última vez que habló uno. Con gente, algo mucho más bajo que su voz no es uno.
    fn suya(&self) -> u64 {
        if self.gente { self.ultima_voz.min(self.ultima_suya + 340) } else { self.ultima_voz }
    }
    /// Si hay ruido, cuánto después de que uno calla no se lo escucha más: con gente hablando, enseguida.
    fn mutis(&self) -> Option<u64> {
        let ruido = self.voz > 0. && self.fondo.max(if self.gente { self.otros } else { 0. }) > 38.;
        ruido.then_some(if self.gente { 240 } else { 600 })
    }
    /// Para el registro.
    fn dice(&self) -> String {
        let otros = if self.gente { format!(", los demás {:.0}", self.otros) } else { String::new() };
        format!("fondo {:.0} dB{otros}, voz {:.0}", self.fondo, self.voz)
    }
    /// Se escribió otra palabra: de ahí sale qué tan fuerte habla uno. Con un video sonando atrás, el puro volumen no alcanza.
    fn escribio(&mut self) {
        if self.cuadros >= 12 {
            let pico = self.recien.iter().fold(0f32, |a, b| a.max(*b));
            self.voz = if self.voz == 0. { pico } else { self.voz + (pico - self.voz) * 0.4 };
        }
    }
    /// Cambió el micrófono: cuánto suena cada cosa se aprende otra vez.
    fn de_nuevo(&mut self) {
        *self = Pieza { ultima_voz: self.ultima_voz, retomo: self.retomo, ..Default::default() };
    }
}

pub struct Oido {
    oreja: Oreja,
    escriba: Escriba,
    quiere: bool,
    pub pieza: Pieza,
    abrio: u64,
    /// Lo que tardó el micrófono en dar algo: los hay que arrancan mudos.
    tardo: Option<u64>,
    /// Cuándo terminó de decir «che», si lo llamó así y todavía no dijo otra cosa.
    pub llamo: u64,
    /// Ya le dijo algo desde que se abrió, y lo último fue «che» y nada más.
    hablo: bool,
    saludo: bool,
    /// Sigue por el micrófono que oyó su nombre, y no por el de acá: desde cuándo no le llega nada de ahí, y lo que no alcanzó para un cuadro.
    presta: bool,
    llego: u64,
    junta: Vec<i16>,
    // lo que va diciendo
    pub dice: String,
    ultimo_cambio: u64,
    adelanto: String,
    entregado: u64,
    /// Empezó a decirlo con Che hablando.
    encima: bool,
    paciencia: u64,
    apurado: bool,
}

/// Cómo oyó, sin nada de lo que se dijo: con esto se sabe si el micrófono sirve.
impl Drop for Oido {
    fn drop(&mut self) {
        match self.tardo {
            Some(t) if self.pieza.cuadros > 50 => anotar(format!("el micrófono dio sonido a los {t} ms, y oyó {} s: {}", self.pieza.cuadros / 50, self.pieza.dice())),
            None if ahora() - self.abrio > 1000 => anotar(format!("el micrófono no dio nada en {} ms", ahora() - self.abrio)),
            _ => {}
        }
    }
}

impl Oido {
    /// `llamo`: a qué hora terminó de decir «che», si lo llamó así.
    pub fn abrir(vez: u32, nombres: &[String], avisa: Sender<Ev>, llamo: u64) -> Oido {
        Oido::nuevo(Escriba::abrir(nombres, avisa.clone()), Oreja::abrir(vez, avisa), llamo)
    }
    fn nuevo(escriba: Escriba, oreja: Oreja, llamo: u64) -> Oido {
        Oido {
            oreja,
            escriba,
            quiere: true,
            pieza: Pieza::default(),
            abrio: ahora(),
            tardo: None,
            llamo,
            hablo: false,
            saludo: false,
            presta: llamo > 0,
            llego: 0,
            junta: vec![],
            dice: String::new(),
            ultimo_cambio: 0,
            adelanto: String::new(),
            entregado: 0,
            encima: false,
            paciencia: NORMAL,
            apurado: false,
        }
    }

    fn cuadro(&mut self, b: Vec<i16>, ya: u64) {
        if self.pieza.oye(&b, ya) {
            self.escriba.oye(b, self.pieza.suya(), self.pieza.mutis(), ya);
        }
    }
    /// Del micrófono de acá. Mientras le pasan lo que oye el otro, no cuenta. Dice si dejaron de pasárselo.
    fn de_aca(&mut self, b: Vec<i16>, ya: u64) -> bool {
        if self.tardo.is_none() && b.iter().any(|x| x.unsigned_abs() > 2) {
            self.tardo = Some(ya.saturating_sub(self.abrio));
        }
        if self.presta && ahora().saturating_sub(self.llego.max(self.abrio)) < SE_CORTO {
            return false;
        }
        let corto = self.devolver();
        self.cuadro(b, ya);
        corto
    }
    /// Del que oyó su nombre: lo que vino pegado al «che», y lo que siga hasta que termine de decirlo. Abrir otro tarda, y eso se perdía. `ya`: a qué hora sonó lo último.
    fn prestado(&mut self, son: &[i16], ya: u64) {
        if !self.presta {
            return;
        }
        if std::mem::replace(&mut self.llego, ahora()) == 0 {
            self.pieza.de_nuevo();
        }
        self.junta.extend_from_slice(son);
        let junta = std::mem::take(&mut self.junta);
        let (enteros, resto) = junta.as_chunks::<PASO>();
        for (k, c) in enteros.iter().enumerate() {
            self.cuadro(c.to_vec(), ya.saturating_sub(20 * (enteros.len() - 1 - k) as u64));
        }
        self.junta = resto.to_vec();
    }
    /// Desde ahora, por el de acá. Dice si era del otro.
    fn devolver(&mut self) -> bool {
        let presta = std::mem::take(&mut self.presta);
        if presta && self.llego > 0 {
            self.pieza.de_nuevo();
        }
        presta
    }
    /// Lo llamó, y no dijo otra cosa.
    fn llamo_nomas(&self) -> bool {
        self.dice.is_empty() || llama(&self.dice) || !llano(&self.dice).contains(' ') && self.pieza.ultima_voz < self.llamo + ES_EL_CHE
    }

    /// Eso ya salió, o no iba.
    fn soltar(&mut self) {
        self.escriba.tramo();
        self.dice.clear();
        self.adelanto.clear();
        self.encima = false;
        self.entregado = ahora();
    }

    /// No había terminado: se lo cortó por la mitad.
    fn esperarlo_mas(&mut self) {
        if std::mem::take(&mut self.apurado) {
            self.paciencia = (self.paciencia.max(NORMAL) + MAS).min(PACIENTE);
        }
    }
}

/// ¿Lo que sonó es alguien hablando? Una voz se repite entre 75 y 350 veces por segundo; un roce, no.
fn tono(v: &[i16]) -> bool {
    (HZ as usize / 350..=HZ as usize / 75).any(|k| {
        let (mut xy, mut xx, mut yy) = (0f64, 1f64, 1f64);
        for i in (0..v.len() - k).step_by(2) {
            let (x, y) = (v[i] as f64, v[i + k] as f64);
            (xy, xx, yy) = (xy + x * y, xx + x * x, yy + y * y);
        }
        xy > 0.6 * (xx * yy).sqrt()
    })
}

/// Lo que se oyó, ¿es de lo último que dijo Che?
fn es_lo_de_antes(t: &str, dichos: &[Dicho]) -> bool {
    dichos.iter().rev().take(3).any(|d| eco(t, &d.texto))
}
/// Es la cola de su propia voz, que volvió por el micrófono: desde que se calló no habló nadie.
fn es_la_cola(o: &Oido, dichos: &[Dicho], callo: u64) -> bool {
    (o.encima || o.pieza.ultima_voz < callo + COLA) && es_lo_de_antes(&o.dice, dichos)
}

fn sin_punto(t: &str) -> &str {
    t.trim_end_matches(['.', ',', ';', ':', '!', '?', '…'])
}

impl Che {
    pub(super) fn sonando(&self) -> bool {
        self.boca.as_ref().is_some_and(Boca::sonando)
    }

    pub(super) fn cuadro(&mut self, vez: u32, ya: u64, s: Vec<i16>) {
        if let Some(o) = self.oido.as_mut().filter(|o| o.oreja.vez == vez)
            && o.de_aca(s, ya)
        {
            (self.avisa)(cosa! { "que" => "devuelve" });
        }
    }
    pub(super) fn prestado(&mut self, s: &[i16], ya: u64) {
        if let Some(o) = &mut self.oido {
            o.prestado(s, ya);
        }
    }
    pub(super) fn sordo(&mut self, vez: u32, por: String) {
        if self.oido.as_ref().is_some_and(|o| o.oreja.vez == vez) {
            anotar(format!("el micrófono no anda: {por}"));
            self.oido = None;
            (self.avisa)(cosa! { "que" => "oye", "si" => false });
            (self.avisa)(cosa! { "que" => "dice", "t" => "No me anda el micrófono" });
        }
    }

    pub(super) fn escribieron(&mut self, via: u32, l: Llega) {
        let Some(o) = &mut self.oido else { return };
        if let Llega::NoQuiere = l {
            if std::mem::take(&mut o.quiere) {
                self.oido = None;
                (self.avisa)(cosa! { "que" => "oye", "si" => false });
                (self.avisa)(cosa! { "que" => "dice", "t" => "El dictado no anda: escribime" });
            }
            return;
        }
        if o.escriba.llego(via, l) {
            self.cambio();
        }
    }

    /// Cambió lo que se lleva escrito.
    fn cambio(&mut self) {
        let (ya, suena, pensando, carta) = (ahora(), self.sonando(), self.estado == 1, self.espera_que_conteste());
        let Some(o) = &mut self.oido else { return };
        o.pieza.ultima_voz = o.pieza.ultima_voz.max(o.escriba.voz()); // a veces oye algo más bajo que lo que acá se tomó por voz
        let t = o.escriba.texto.clone();
        if t == o.dice {
            return;
        }
        if o.saludo && o.dice.is_empty() && !llano(&t).contains(' ') && o.pieza.ultima_voz <= o.entregado {
            return o.soltar(); // el «che» que ya se contestó: se escribió tarde
        }
        if !igual(&t, &o.dice) {
            o.ultimo_cambio = ya;
            o.pieza.escribio();
        }
        if o.dice.is_empty() {
            o.encima = suena;
        }
        o.dice = t.clone();
        self.ultimo = ya;
        if self.corta.is_some() {
            if despide(&t) {
                return; // se están despidiendo los dos
            }
            self.no_corta();
        }
        let Some(o) = &mut self.oido else { return };
        if pensando && !suena && ya.saturating_sub(o.entregado) < 3000 {
            o.esperarlo_mas();
        }
        if suena {
            let d = self.dichos.iter().rev().find(|d| d.voz && !d.callado && self.boca.as_ref().is_some_and(|b| b.cuanto(d.id).is_some_and(|c| c.0 > 0. || c.1 > 0.)));
            // Lo escrito llega tarde: lo que volvió puede ser de lo que ya terminó de decir. Una o dos palabras las repite cualquiera, y ahí cuenta sólo lo de ahora.
            let propia = d.is_some_and(|d| eco(&t, &d.texto)) || llano(&t).split(' ').count() > 2 && es_lo_de_antes(&t, &self.dichos);
            if !propia && d.is_none_or(|d| d.pregunta || corta(&llano(&t), d.saluda) || carta && afirma(&t)) {
                let id = d.map_or(0, |d| d.id);
                self.interrumpir(id);
            }
            return;
        }
        if es_la_cola(o, &self.dichos, self.callo) {
            return o.soltar();
        }
        (self.avisa)(cosa! { "que" => "suyo", "t" => sin_punto(&t), "fin" => false });
        if corta(&llano(&t), true) {
            self.no_saludar(); // ya está diciendo qué quiere: primero él
        }
        let Some(o) = &mut self.oido else { return };
        if !o.adelanto.is_empty() && !igual(&t, &o.adelanto) {
            o.adelanto.clear();
            self.arrepentir();
        }
    }

    fn interrumpir(&mut self, id: u32) {
        let mut oyo = String::new();
        if let (Some(d), Some(b)) = (self.dichos.iter().find(|d| d.id == id), &self.boca) {
            let letras: Vec<char> = d.texto.chars().collect();
            let mut van = b.cuanto(id).map_or(0, |c| oidas(letras.len(), c));
            while van > 0 && van < letras.len() && letras[van] != ' ' {
                van += 1;
            }
            oyo = letras[..van].iter().collect::<String>().trim_end_matches([' ', '.', ',', ';', ':']).into();
            let t = if van == letras.len() || van == 0 { oyo.clone() } else { format!("{oyo}…") };
            (self.avisa)(cosa! { "que" => "che", "id" => id, "van" => t.chars().count(), "t" => t });
        }
        self.interrumpieron(id, &oyo);
        if let Some(o) = &mut self.oido {
            o.esperarlo_mas();
            o.encima = false;
            (self.avisa)(cosa! { "que" => "suyo", "t" => sin_punto(&o.dice), "fin" => false });
        }
    }

    pub(super) fn latir_charla(&mut self) {
        let ya = ahora();
        if let Some(o) = &mut self.oido {
            o.escriba.latir();
        }
        self.revisar();
        let suena = self.sonando();
        let callado = self.oido.as_ref().is_none_or(|o| !o.pieza.hay_voz && ya.saturating_sub(o.pieza.ultima_voz) >= NORMAL);
        let e = if suena { 2 } else if callado && self.pensando() { 1 } else { 0 };
        if self.oido.is_none() && self.boca.is_some() && !suena && e == 0 && ya.saturating_sub(self.ultimo) > 1500 {
            self.boca = None; // se quedó escribiendo: el caño del sonido no hace falta
        }
        if (self.oido.is_some() || suena) && ya.saturating_sub(self.conto) >= 30 || e != self.estado {
            let v = match (e, &self.boca, &self.oido) {
                (2, Some(b), _) => b.nivel(),
                (0, _, Some(o)) => o.pieza.nivel,
                _ => 0.,
            };
            (self.estado, self.conto) = (e, ya);
            (self.avisa)(cosa! { "que" => "nivel", "v" => (v * 100.).round() / 100., "e" => e as u32 });
            if suena && let Some(id) = self.dichos.iter().find(|d| d.voz && !d.callado && self.boca.as_ref().is_some_and(|b| b.cuanto(d.id).is_some_and(|c| c.0 > 0.))).map(|d| d.id) {
                self.mostrar(id);
            }
        }
    }

    /// ¿Ya terminó de decirlo?
    fn revisar(&mut self) {
        let (ya, suena, guardado, le_toca, recien) = (ahora(), self.sonando(), self.hay_saludo(), self.le_toca(), self.recien());
        let Some(o) = &mut self.oido else { return };
        // Lo llamó diciéndolo, o tocó el botón y es lo primero que dice. Un «che» suelto a veces sale escrito «sí».
        let primero = !o.hablo && recien && (llama(&o.dice) || !le_toca && acusa(&o.dice) && llano(&o.dice).chars().count() <= 3);
        if primero || o.llamo > 0 && o.llamo_nomas() {
            // Antes de saludarlo, que no esté por pedirle algo.
            let desde = o.llamo.max(o.pieza.ultima_voz);
            let (desde, espera) = if o.pieza.hay_voz || desde == 0 { (o.llamo.max(o.ultimo_cambio), if o.pieza.hay_voz { SALUDO_CON_RUIDO } else { SALUDO }) } else { (desde, SALUDO) };
            if ya.saturating_sub(desde) >= espera {
                self.entregar("Che".into());
            } else if !guardado && !igual("Che", &o.adelanto) {
                o.adelanto = "Che".into();
                self.adelantar("Che".into());
            }
            return;
        }
        if o.dice.is_empty() {
            return;
        }
        let callado = if o.pieza.hay_voz { 0 } else { ya.saturating_sub(o.pieza.ultima_voz) };
        let igual_hace = ya.saturating_sub(o.ultimo_cambio);
        if suena {
            // Dijo «ajá» mientras Che hablaba: no era para contestarle. Un «gracias» sí: capaz que con eso terminaron.
            if callado > 700 || igual_hace > NORMAL + RUIDO {
                let (t, desde) = (o.dice.clone(), o.pieza.ultima_voz);
                o.soltar();
                if self.corta.is_none() && self.puede_cortar() && despide(&t) && !es_lo_de_antes(&t, &self.dichos) {
                    (self.avisa)(cosa! { "que" => "suyo", "t" => sin_punto(&t), "fin" => true });
                    self.pedir(t, true, desde);
                }
            }
            return;
        }
        if es_la_cola(o, &self.dichos, self.callo) {
            return o.soltar();
        }
        let (t, llaman) = (o.dice.clone(), llama(&o.dice));
        let toda = o.escriba.entera();
        let falta = !toda && callado < if llaman { 500 } else { TARDA } && igual_hace < TARDA;
        let sigue = o.escriba.termino() < A_MEDIAS && callado < PAUSA;
        if !falta && !sigue && (toda || callado >= ADELANTA && igual_hace >= ASIENTA || callado >= SEGURO && igual_hace >= QUIETA || igual_hace >= 450) && !igual(&t, &o.adelanto) {
            o.adelanto = t.clone();
            self.adelantar(t.clone());
        }
        let como = self.como(&t);
        let Some(o) = &self.oido else { return };
        let facil = como == Como::Facil;
        let espera = match como {
            Como::Piensa => PIENSA,
            Como::AMitad => A_MITAD,
            _ if cuelga(&t) => COLGADO,
            Como::Facil => FACIL,
            _ => o.paciencia.max(HABLANDO),
        };
        let calla = if o.escriba.termino() < 0.45 && !llaman { espera.max(if facil { SIGUE_FACIL } else { SIGUE }) } else { espera };
        let calla = calla.max(if o.llamo > 0 { SALUDO } else { 0 }); // lo que empezó con «che» puede seguir
        let p = &o.pieza;
        if callado >= calla && !falta || p.hay_voz && igual_hace >= espera + RUIDO && ya.saturating_sub(p.retomo) >= 2 * NORMAL && (ya.saturating_sub(p.ultima_suya) >= 300 || igual_hace >= espera + 4 * RUIDO) {
            self.entregar(t);
        }
    }

    fn entregar(&mut self, t: String) {
        let Some(o) = &mut self.oido else { return };
        let desde = o.pieza.ultima_voz.max(std::mem::take(&mut o.llamo));
        anotar(format!("terminó de decirlo: {} palabras, a {} ms de callarse, terminado {:.2}; {}", llano(&t).split(' ').count(), ahora().saturating_sub(desde), o.escriba.termino(), o.pieza.dice()));
        o.soltar();
        (o.hablo, o.saludo) = (true, llama(&t));
        o.apurado = !o.saludo; // seguir después del «che» no es que se lo haya cortado
        if o.devolver() {
            (self.avisa)(cosa! { "que" => "devuelve" });
        }
        (self.avisa)(cosa! { "que" => "suyo", "t" => sin_punto(&t), "fin" => true });
        self.pedir(t, true, desde);
    }

    pub(super) fn de_la_boca(&mut self, p: Paso) {
        self.ultimo = ahora();
        match p {
            Paso::Empezo(id) => {
                if let Some(d) = self.dichos.iter().find(|d| d.id == id) {
                    anotar(format!("Che suena, {} letras", d.texto.chars().count()));
                }
                self.mostrar(id);
            }
            Paso::Termino(id) => {
                self.callo = ahora();
                if let Some(o) = &mut self.oido {
                    o.paciencia = o.paciencia.saturating_sub(MAS / 2).max(NORMAL);
                }
                if let Some(d) = self.dichos.iter_mut().find(|d| d.id == id) {
                    d.voz = false; // ya se oyó entero
                }
                self.mostrar(id);
            }
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::path::Path;

    const EMPIEZA: u64 = 100_000;
    fn hora(k: usize) -> u64 {
        EMPIEZA + 20 * (k as u64 + 1)
    }
    fn un_oido(llamo: u64) -> (Oido, impl FnMut() -> Vec<Vec<i16>>) {
        let (escriba, salio) = Escriba::de_prueba();
        (Oido::nuevo(escriba, Oreja { vez: 1, basta: Default::default() }, llamo), salio)
    }
    /// Un ventilador a `fondo` decibeles, y encima una voz grave a `voz` en los cuadros que diga `habla`.
    fn suena(cuadros: usize, fondo: f32, voz: f32, habla: impl Fn(usize) -> bool) -> Vec<Vec<i16>> {
        let (mut n, de) = (1u32, |db: f32| 10f32.powf(db / 20.));
        let ruido = |n: &mut u32| {
            *n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (*n >> 8) as f32 / (1 << 23) as f32 - 1.
        };
        let mut cuadro = |k: usize| {
            let mut uno = |i: usize| {
                let t = (k * PASO + i) as f32 / HZ as f32 * std::f32::consts::TAU * 125.;
                let v = if habla(k) { (t.sin() + (2. * t).sin() + (3. * t).sin()) * de(voz) / 1.5f32.sqrt() } else { 0. };
                (v + ruido(&mut n) * 3f32.sqrt() * de(fondo)) as i16
            };
            (0..PASO).map(&mut uno).collect()
        };
        (0..cuadros).map(&mut cuadro).collect()
    }

    #[test]
    fn la_propia_voz_no_sube_el_fondo() {
        // Medio segundo de ventilador y doce de alguien que casi no para, diez decibeles arriba. Cada segundo, un respiro.
        let mut p = Pieza::default();
        let habla = |k: usize| k >= 25 && k % 50 < 42;
        let (mut oyo, mut hablo) = (0, 0);
        for (k, b) in suena(625, 56., 66., habla).iter().enumerate() {
            p.oye(b, hora(k));
            if k == 60 {
                p.escribio();
            }
            hablo += habla(k) as u32;
            oyo += (habla(k) && p.hay_voz) as u32;
        }
        assert!((56. ..58.5).contains(&p.fondo), "el fondo, a {}", p.fondo);
        assert!(!p.gente && p.mutis() == Some(600), "es un ventilador");
        assert!(oyo * 100 > hablo * 95, "oyó {oyo} de {hablo}");
    }
    #[test]
    fn oye_por_el_que_oyo_su_nombre_hasta_que_lo_devuelve() {
        let (mut o, mut salio) = un_oido(EMPIEZA);
        let van = suena(100, 30., 70., |k| k >= 10);
        // Llega de a pedazos que no son cuadros justos, y el de acá ya anda: cuenta uno solo.
        for (k, c) in van[..50].concat().chunks(700).enumerate() {
            o.prestado(c, hora(k * 2 + 1));
            o.de_aca(vec![9; PASO], hora(k * 2 + 1));
        }
        let fue = salio().concat();
        assert_eq!((o.pieza.cuadros, fue.len()), (50, 50 * PASO));
        assert!(o.pieza.hay_voz && fue == van[..50].concat());
        assert!(o.devolver() && !o.devolver());
        assert_eq!((o.pieza.cuadros, o.pieza.voz), (0, 0.), "con otro micrófono se aprende de nuevo");
        o.prestado(&van[60], hora(60));
        assert_eq!(o.pieza.cuadros, 0, "lo que venía en camino ya no va");
        o.de_aca(van[61].clone(), hora(61));
        assert_eq!(o.pieza.cuadros, 1);
    }
    #[test]
    fn lo_llamo_y_nada_mas() {
        let (mut o, _) = un_oido(EMPIEZA);
        assert!(o.llamo_nomas());
        for (dice, cuando, nomas) in [("Che.", 900, true), ("Sé.", 100, true), ("Sé.", 900, false), ("Che, qué", 100, false)] {
            (o.dice, o.pieza.ultima_voz) = (dice.into(), EMPIEZA + cuando);
            assert_eq!(o.llamo_nomas(), nomas, "{dice} a los {cuando}");
        }
    }
    /// Cuadro por cuadro contra lo que da la regla del teléfono, con ruido parejo, con una tele y sin nada. Son voces de OpenSLR 61. `SONES` es la carpeta.
    #[test]
    #[ignore = "necesita los sonidos, que no van en el repo público"]
    fn da_lo_mismo_que_el_telefono() {
        let carpeta = std::env::var("SONES").unwrap_or(concat!(env!("CARGO_MANIFEST_DIR"), "/pruebas/che/oido").into());
        for cual in ["nadie", "rosa56", "rosa60", "tele50", "tele58"] {
            let en = |x: &str| Path::new(&carpeta).join(format!("{cual}.{x}"));
            let son: Vec<i16> = std::fs::read(en("pcm")).unwrap().chunks_exact(2).map(|x| i16::from_le_bytes([x[0], x[1]])).collect();
            let pide = Json::leer(&std::fs::read_to_string(en("json")).unwrap()).unwrap();
            let escribio: Vec<usize> = pide.en("escribio_despues_del_cuadro").lista().iter().map(|k| k.num().unwrap() as usize).collect();
            let ((mut o, mut salio), mut fue, mut peor, mut otros) = (un_oido(0), vec![], 0f64, [0; 3]);
            for (k, (b, pide)) in son.chunks_exact(PASO).zip(pide.en("cuadros").lista()).enumerate() {
                o.cuadro(b.to_vec(), hora(k));
                let (p, pide): (_, Vec<f64>) = (&o.pieza, pide.lista().iter().map(|x| x.num().unwrap()).collect());
                let ultima = if p.ultima_voz == 0 { -1. } else { (p.ultima_voz - EMPIEZA) as f64 / 20. };
                otros[0] += (p.hay_voz != (pide[0] == 1.) || ultima != pide[1]) as u32;
                otros[1] += (p.gente != (pide[2] == 1.)) as u32;
                peor = [p.fondo, p.otros, p.voz].iter().zip(&pide[3..]).map(|(a, b)| (*a as f64 - b).abs()).fold(peor, f64::max);
                // Lo que salió en este cuadro: antes puede ir lo guardado, y después el golpe de silencio.
                let mut va = salio();
                va.pop_if(|s| s.len() > PASO && s.iter().all(|x| *x == 0));
                fue.push(match va.pop() {
                    None => '-',
                    Some(_) if b.iter().all(|x| *x == 0) => '?', // de por sí no sonaba nada: da igual
                    Some(s) if s.iter().all(|x| *x == 0) => '0',
                    _ => 'v',
                });
                let guardado = va.iter().map(Vec::len).sum::<usize>() / PASO;
                let n = fue.len() - 1;
                fue[n - guardado..n].fill('v');
                if escribio.contains(&k) {
                    o.pieza.escribio();
                }
            }
            otros[2] = fue.iter().zip(pide.en("sale").texto().chars()).filter(|(a, b)| *a != b && (**a != '?' || *b == '-')).count() as u32;
            eprintln!("{cual}: {} cuadros; distintos la voz {}, la gente {}, lo que sale {}; los niveles a {peor:.3} dB", fue.len(), otros[0], otros[1], otros[2]);
            assert!(otros.iter().all(|n| *n <= 3) && peor < 0.1, "{cual}");
        }
    }
}
