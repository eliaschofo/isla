//! Una charla, del lado de la oreja y la boca: cuándo terminó de hablar uno, cuándo le habla encima a Che, y qué se ve mientras tanto.
use super::boca::{Boca, Paso};
use super::escriba::{Escriba, Llega};
use super::mesa::{Che, Como, oidas};
use super::oreja::{HZ, Oreja, PASO};
use super::palabras::*;
use super::*;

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

pub struct Oido {
    oreja: Oreja,
    escriba: Escriba,
    quiere: bool,
    // lo que suena, en decibeles: el fondo, y qué tan fuerte habla uno
    fondo: f32,
    voz: f32,
    nivel: f32,
    recien: [f32; 30],
    /// Desde que dio algo: hay micrófonos que arrancan mudos.
    cuadros: usize,
    abrio: u64,
    tardo: u64,
    seguidas: u32,
    ventana: Vec<i16>,
    desde_tono: u64,
    hasta_tono: u64,
    sonoras: u32,
    pub hay_voz: bool,
    pub ultima_voz: u64,
    ultima_suya: u64,
    /// Cuándo volvió a haber voz después de un rato callado.
    retomo: u64,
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
        if self.cuadros > 50 {
            anotar(format!("el micrófono dio sonido a los {} ms, y oyó {} s: fondo {:.0} dB, voz {:.0} dB", self.tardo, self.cuadros / 50, self.fondo, self.voz));
        } else if self.cuadros == 0 && ahora() - self.abrio > 1000 {
            anotar(format!("el micrófono no dio nada en {} ms", ahora() - self.abrio));
        }
    }
}

impl Oido {
    pub fn abrir(vez: u32, nombres: &[String], avisa: Sender<Ev>) -> Oido {
        Oido {
            escriba: Escriba::abrir(nombres, avisa.clone()),
            oreja: Oreja::abrir(vez, avisa),
            quiere: true,
            fondo: 0.,
            voz: 0.,
            nivel: 0.,
            recien: [0.; 30],
            cuadros: 0,
            abrio: ahora(),
            tardo: 0,
            seguidas: 0,
            ventana: vec![0; 2 * PASO],
            desde_tono: 0,
            hasta_tono: 0,
            sonoras: 0,
            hay_voz: false,
            ultima_voz: 0,
            ultima_suya: 0,
            retomo: 0,
            dice: String::new(),
            ultimo_cambio: 0,
            adelanto: String::new(),
            entregado: 0,
            encima: false,
            paciencia: NORMAL,
            apurado: false,
        }
    }

    fn cuadro(&mut self, b: Vec<i16>) {
        let ya = ahora();
        let rms = (b.iter().map(|x| (*x as f64).powi(2)).sum::<f64>() / b.len() as f64).sqrt();
        let db = (20. * (rms + 1.).log10()) as f32;
        let mudo = db < 7.;
        if self.cuadros == 0 {
            if mudo {
                return;
            }
            self.tardo = ya - self.abrio;
        }
        if !mudo {
            // Lo primero que se oye es lo de fondo: uno recién apretó.
            self.fondo += (db - self.fondo) * if self.cuadros < 12 { 1. / (self.cuadros + 1) as f32 } else if db < self.fondo { 0.06 } else if self.hay_voz { 0.002 } else { 0.03 };
        }
        self.recien[self.cuadros % 30] = db;
        self.cuadros += 1;
        self.seguidas = if db > (self.fondo + if self.hay_voz { 7. } else { 11. }).max(self.voz - 15.).max(26.) { self.seguidas + 1 } else { 0 };
        if self.voz > 0. && db >= self.voz - 9. {
            self.ultima_suya = ya;
        }
        self.ventana.drain(..PASO);
        self.ventana.extend_from_slice(&b);
        // Un «sí» suelto suena más bajo que una frase: con que se despegue del fondo alcanza, si es una voz.
        if db > (self.fondo + 8.).max(28.) && (self.fondo <= 38. || db > self.voz - 15.) && tono(&self.ventana) {
            if ya.saturating_sub(self.hasta_tono) > 150 {
                (self.desde_tono, self.sonoras) = (ya, 0);
            }
            (self.hasta_tono, self.sonoras) = (ya, self.sonoras + 1);
        }
        if self.seguidas >= if self.hay_voz { 1 } else { 3 } {
            if ya.saturating_sub(self.ultima_voz) > 500 {
                self.retomo = ya;
            }
            (self.hay_voz, self.ultima_voz) = (true, ya);
        } else if ya.saturating_sub(self.ultima_voz) > 160 {
            self.hay_voz = false;
        }
        self.nivel = ((db - self.fondo - 6.) / 34.).clamp(0., 1.);
        let ruido = self.voz > 0. && self.fondo > 38.;
        let suya = self.ultima_voz.max(if self.sonoras >= 3 { self.hasta_tono } else { 0 });
        self.escriba.oye(b, if ruido { suya.min(self.ultima_suya + 340) } else { suya }, ruido); // con ruido, algo mucho más bajo que su voz no es uno
    }

    /// Se escribió otra palabra: de ahí sale qué tan fuerte habla uno. Con un video sonando atrás, el puro volumen no alcanza.
    fn escribio(&mut self) {
        if self.cuadros < 12 {
            return;
        }
        let pico = self.recien.iter().fold(0f32, |a, b| a.max(*b));
        self.voz = if self.voz == 0. { pico } else { self.voz + (pico - self.voz) * 0.4 };
        if !self.hay_voz {
            self.fondo = self.fondo.min(pico - 12.);
        }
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

fn sin_punto(t: &str) -> &str {
    t.trim_end_matches(['.', ',', ';', ':', '!', '?', '…'])
}

impl Che {
    pub(super) fn sonando(&self) -> bool {
        self.boca.as_ref().is_some_and(Boca::sonando)
    }

    pub(super) fn cuadro(&mut self, vez: u32, s: Vec<i16>) {
        if let Some(o) = self.oido.as_mut().filter(|o| o.oreja.vez == vez) {
            o.cuadro(s);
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
        o.ultima_voz = o.ultima_voz.max(o.escriba.voz()); // a veces oye algo más bajo que lo que acá se tomó por voz
        let t = o.escriba.texto.clone();
        if t == o.dice {
            return;
        }
        if !igual(&t, &o.dice) {
            o.ultimo_cambio = ya;
            o.escribio();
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
            if d.is_none_or(|d| !eco(&t, &d.texto) && (d.pregunta || corta(&llano(&t)) || carta && afirma(&t))) {
                let id = d.map_or(0, |d| d.id);
                self.interrumpir(id);
            }
            return;
        }
        if o.encima && self.dichos.iter().rev().take(3).any(|d| eco(&t, &d.texto)) {
            return o.soltar(); // era la cola de su propia voz
        }
        (self.avisa)(cosa! { "que" => "suyo", "t" => sin_punto(&t), "fin" => false });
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
        let callado = self.oido.as_ref().is_none_or(|o| !o.hay_voz && ya.saturating_sub(o.ultima_voz) >= NORMAL);
        let e = if suena { 2 } else if callado && self.pensando() { 1 } else { 0 };
        if self.oido.is_none() && self.boca.is_some() && !suena && e == 0 && ya.saturating_sub(self.ultimo) > 1500 {
            self.boca = None; // se quedó escribiendo: el caño del sonido no hace falta
        }
        if (self.oido.is_some() || suena) && ya.saturating_sub(self.conto) >= 30 || e != self.estado {
            let v = match (e, &self.boca, &self.oido) {
                (2, Some(b), _) => b.nivel(),
                (0, _, Some(o)) => o.nivel,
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
        let (ya, suena) = (ahora(), self.sonando());
        let Some(o) = &mut self.oido else { return };
        if o.dice.is_empty() {
            return;
        }
        let callado = if o.hay_voz { 0 } else { ya.saturating_sub(o.ultima_voz) };
        let igual_hace = ya.saturating_sub(o.ultimo_cambio);
        if suena {
            // Dijo «ajá» mientras Che hablaba: no era para contestarle. Un «gracias» sí: capaz que con eso terminaron.
            if callado > 700 || igual_hace > NORMAL + RUIDO {
                let (t, desde) = (o.dice.clone(), o.ultima_voz);
                o.soltar();
                if self.corta.is_none() && self.puede_cortar() && despide(&t) && !self.dichos.iter().rev().take(3).any(|d| eco(&t, &d.texto)) {
                    (self.avisa)(cosa! { "que" => "suyo", "t" => sin_punto(&t), "fin" => true });
                    self.pedir(t, true, desde);
                }
            }
            return;
        }
        let (t, llaman) = (o.dice.clone(), llama(&o.dice));
        let toda = o.escriba.entera();
        let falta = !toda && callado < if llaman { 500 } else { TARDA } && igual_hace < TARDA;
        if !falta && (toda || callado >= ADELANTA && igual_hace >= ASIENTA || callado >= SEGURO && igual_hace >= QUIETA || igual_hace >= 450) && !igual(&t, &o.adelanto) {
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
        if callado >= calla && !falta || o.hay_voz && igual_hace >= espera + RUIDO && ya.saturating_sub(o.retomo) >= 2 * NORMAL && (ya.saturating_sub(o.ultima_suya) >= 300 || igual_hace >= espera + 4 * RUIDO) {
            self.entregar(t);
        }
    }

    fn entregar(&mut self, t: String) {
        let Some(o) = &mut self.oido else { return };
        let desde = o.ultima_voz;
        o.soltar();
        o.apurado = true;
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
