//! Quien escribe lo que uno dice: Scribe v3 Live, de ElevenLabs, el que menos erra. Cada vez manda la frase entera de nuevo, corregida. Sale lo que suena mientras uno habla, y nada más.
use super::oreja::{HZ, PASO};
use super::palabras::llano;
use super::*;
use crate::json::a_base64;
use crate::util::{escapado, pcw, wide};
use std::collections::VecDeque;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering::*};
use windows::Win32::Networking::WinHttp::*;
use windows::core::*;

pub enum Llega {
    /// Se abrió una conexión, y cuántas frases de las que oyó ya se habían dado por dichas: ésas por acá no van.
    Abrio(u32),
    Cosa(Json),
    Cerro,
    /// No es la red: la llave, el cupo o lo que se pidió. Insistir no lo arregla.
    NoQuiere,
}
enum Manda {
    Sonido(Vec<i16>),
    /// Eso ya salió, o no iba: lo que diga ahora es otra frase. Y si había oído algo de ésa.
    Tramo(bool),
    /// Ésta no contesta: que abra otra.
    Otra,
}

/// Cuánto hace que calló: se lo apura, y no se le manda más nada. Recién abierto, un rato va todo.
const GOLPE: u64 = 160;
const CALLA: u64 = 1200;
const TEMPRANO: u64 = 2000;
/// De a veinte milésimas: lo que va de antes de que empiece a hablar, y la frase más larga que se guarda.
const ANTES: usize = 40;
const CON_RUIDO: usize = 15;
const TOPE: usize = 3000;
/// Un golpe de silencio: con eso suelta la última palabra tres décimas antes.
const SILENCIO: usize = HZ as usize * 2 / 5;
const TARDA: u64 = 150;
const SE_CAYO: u64 = 1500;
const NO_CONTESTA: u64 = 2500;
const SEGURO: f64 = 0.6;

pub struct Escriba {
    manda: Sender<Manda>,
    /// Cuándo sonó lo primero que oyó.
    abrio: u64,
    // la conexión
    via: u32,
    pub sirve: bool,
    oyo: u64,
    // lo que oye
    recien: VecDeque<Vec<i16>>,
    sueltas: usize,
    pasa: bool,
    hay: bool,
    suena: u64,
    /// Cada vez que uno vuelve a hablar es otro.
    episodio: u32,
    golpeo: Option<(u64, u32)>,
    ya_golpeo: bool,
    // lo que escribe
    pub texto: String,
    cerrado: String,
    va: String,
    /// Las dos primeras veces todavía oyó muy poco y pone cualquier cosa.
    van: u32,
    /// Las frases que se dieron por dichas, y las que todavía no contestó: lo que llega antes de eso es de la vieja.
    dichas: u32,
    callan: u32,
    cerre: u64,
    completa: Option<u32>,
    fin: Option<(u32, f64)>,
}

impl Escriba {
    pub fn abrir(nombres: &[String], avisa: Sender<Ev>) -> Escriba {
        let (manda, faltan) = channel();
        let pide = format!("/v1/speech-to-text/realtime?model_id=scribe_v3_live&audio_format=pcm_{HZ}&language_code=es{}", palabras(nombres));
        hilo("escriba", move || llevar(&pide, faltan, avisa));
        Escriba::nueva(manda)
    }
    /// Una que no llama a nadie, y lo que le hubiera mandado.
    #[cfg(test)]
    pub fn de_prueba() -> (Escriba, impl FnMut() -> Vec<Vec<i16>>) {
        let (manda, faltan) = channel();
        (Escriba::nueva(manda), move || faltan.try_iter().filter_map(|m| if let Manda::Sonido(s) = m { Some(s) } else { None }).collect())
    }
    fn nueva(manda: Sender<Manda>) -> Escriba {
        Escriba {
            manda,
            abrio: 0,
            via: 0,
            sirve: false,
            oyo: 0,
            recien: VecDeque::new(),
            sueltas: 0,
            pasa: false,
            hay: false,
            suena: 0,
            episodio: 0,
            golpeo: None,
            ya_golpeo: false,
            texto: String::new(),
            cerrado: String::new(),
            va: String::new(),
            van: 0,
            dichas: 0,
            callan: 0,
            cerre: 0,
            completa: None,
            fin: None,
        }
    }

    /// ¿Ya escribió todo lo que uno dijo?
    pub fn entera(&self) -> bool {
        self.completa == Some(self.episodio) && !self.texto.is_empty()
    }
    /// Con uno ya callado, cuánto le parece que terminó la idea, de 0 a 1. En una pausa del medio da menos de la mitad.
    pub fn termino(&self) -> f64 {
        self.fin.filter(|f| f.0 == self.episodio).map_or(1., |f| f.1)
    }
    /// Escribió algo más bajo que lo que acá se tomó por voz: cuándo fue.
    pub fn voz(&self) -> u64 {
        self.suena
    }

    fn mandar(&mut self, s: Vec<i16>) {
        self.hay = true;
        _ = self.manda.send(Manda::Sonido(s));
    }

    /// Cada veinte milésimas de micrófono, que sonaron a las `ya`. `voz`: la última vez que se lo oyó. `mutis`: si hay ruido, cuánto después de que calla va silencio en lugar de lo que suena.
    pub fn oye(&mut self, b: Vec<i16>, voz: u64, mutis: Option<u64>, ya: u64) {
        if self.abrio == 0 {
            self.abrio = ya;
        }
        let (callado, nada) = (ya.saturating_sub(voz), voz < self.abrio); // recién abierto no se sabe qué es voz y qué es fondo: va todo
        self.recien.push_back(b.clone());
        if self.recien.len() > ANTES {
            self.recien.pop_front();
        }
        self.sueltas += 1;
        if if nada { ya.saturating_sub(self.abrio) < TEMPRANO } else { callado < 60 } {
            if !nada {
                self.suena = voz;
                if std::mem::take(&mut self.ya_golpeo) {
                    self.episodio += 1;
                }
            }
            if !std::mem::replace(&mut self.pasa, true) {
                let n = self.sueltas.min(if mutis.is_some() { CON_RUIDO } else { ANTES }).min(self.recien.len());
                let antes: Vec<i16> = self.recien.iter().skip(self.recien.len() - n).take(n - 1).flatten().copied().collect();
                self.mandar(antes);
            }
        } else if nada || callado >= CALLA {
            self.pasa = false;
        }
        if !self.pasa {
            return;
        }
        self.sueltas = 0;
        self.mandar(if !nada && mutis.is_some_and(|m| callado >= m) { vec![0; PASO] } else { b });
        if !nada && callado >= GOLPE && !self.ya_golpeo {
            self.ya_golpeo = true;
            self.golpeo = Some((ahora(), self.episodio));
            self.mandar(vec![0; SILENCIO]);
        }
    }

    pub fn latir(&mut self) {
        if let Some((t, e)) = self.golpeo
            && self.sirve
            && e == self.episodio
            && self.completa != Some(e)
            && self.oyo < t
            && ahora() - t > NO_CONTESTA
        {
            self.sirve = false;
            _ = self.manda.send(Manda::Otra);
        }
    }

    pub fn tramo(&mut self) {
        let hay = std::mem::take(&mut self.hay);
        if hay {
            (self.dichas, self.callan, self.cerre) = (self.dichas + 1, self.callan + 1, ahora());
        }
        _ = self.manda.send(Manda::Tramo(hay));
        (self.pasa, self.van, self.completa, self.fin) = (false, 0, None, None);
        self.sueltas = (self.sueltas + CON_RUIDO).min(self.recien.len()); // por si justo empezó a decir otra cosa
        for t in [&mut self.cerrado, &mut self.va, &mut self.texto] {
            t.clear();
        }
    }

    /// Devuelve si cambió lo escrito.
    pub fn llego(&mut self, via: u32, que: Llega) -> bool {
        let ya = ahora();
        let d = match que {
            Llega::Abrio(ya) => {
                (self.via, self.sirve, self.callan, self.van) = (via, false, self.dichas - ya, 0);
                self.cerrado.clear();
                self.va.clear();
                return false;
            }
            Llega::Cosa(d) if via == self.via => d,
            Llega::Cerro if via == self.via => {
                self.sirve = false;
                return false;
            }
            _ => return false,
        };
        self.oyo = ya;
        let t = d.en("text").texto().trim();
        match d.en("message_type").texto() {
            "session_started" => {
                self.sirve = true;
                false
            }
            "partial_transcript" => {
                if self.callan > 0 && ya.saturating_sub(self.cerre) < SE_CAYO || t.is_empty() {
                    return false;
                }
                self.callan = 0;
                let p = d.en("turn_probability").num().unwrap_or(0.);
                let callado = self.golpeo.is_some_and(|(k, e)| e == self.episodio && ya.saturating_sub(k) >= TARDA);
                let media = callado && p == 0.; // lo escribió con el golpe ya oído; y ahí, cero es que lo mandó por la mitad
                if callado && !media {
                    self.fin = Some((self.episodio, p));
                }
                self.van += 1;
                let toda = callado && !media && (p >= SEGURO || llano(t) == llano(&self.va));
                let cambio = (callado || self.van > 2) && self.escribe(format!("{} {t}", self.cerrado).trim().into(), toda, media);
                if !media {
                    self.va = t.into();
                }
                cambio
            }
            "committed_transcript" => {
                if self.callan > 0 {
                    self.callan -= 1;
                    return false;
                }
                self.cerrado = format!("{} {t}", self.cerrado).trim().into(); // lo que cierra solo cada medio minuto
                self.va.clear();
                self.van = 0;
                !self.cerrado.is_empty() && self.escribe(self.cerrado.clone(), false, false)
            }
            _ => false,
        }
    }

    /// Con uno callado, a veces retrocede o cambia de idea: una vez que está escrita, sólo vale si agrega.
    fn escribe(&mut self, t: String, toda: bool, media: bool) -> bool {
        let estaba = self.completa == Some(self.episodio);
        let (es, habia) = (llano(&t), llano(&self.texto));
        let vale = if estaba { es.len() > habia.len() + 3 } else { toda || !self.ya_golpeo || es.len() >= habia.len() || !media && !habia.starts_with(&es) };
        if vale {
            self.texto = t;
        }
        if toda {
            self.completa = Some(self.episodio);
        }
        vale || toda && !estaba
    }
}

/// Lo que conviene que sepa escribir. Hasta cien, y mil letras entre todas.
fn palabras(n: &[String]) -> String {
    let (mut o, mut cuantas, mut letras) = (String::new(), 0, 0);
    for x in n {
        let l = x.chars().count();
        if cuantas < 100 && letras + l <= 1000 && (2..50).contains(&l) && x.chars().all(|c| c.is_alphanumeric() || " .&/-".contains(c)) {
            (cuantas, letras) = (cuantas + 1, letras + l);
            o += &format!("&keyterms={}", escapado(x));
        }
    }
    o
}

// --- la conexión ---

/// Un websocket, con los certificados y el proxy de Windows. Se lee en un hilo y se escribe en otro; cerrarlo suelta a los dos.
struct Via {
    casa: [AtomicPtr<c_void>; 2],
    ws: AtomicPtr<c_void>,
    muerta: AtomicBool,
}
enum NoAbre {
    Red(String),
    NoQuiere(String),
}
impl From<Error> for NoAbre {
    fn from(e: Error) -> Self {
        NoAbre::Red(e.to_string())
    }
}
fn hay(p: *mut c_void) -> Result<*mut c_void> {
    if p.is_null() { Err(Error::from_thread()) } else { Ok(p) }
}

impl Via {
    fn abrir(pide: &str, llave: &str) -> std::result::Result<Via, NoAbre> {
        unsafe {
            let v = Via { casa: [AtomicPtr::default(), AtomicPtr::default()], ws: AtomicPtr::default(), muerta: AtomicBool::new(false) };
            let s = hay(WinHttpOpen(w!("Isla"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0))?;
            v.casa[0].store(s, Release);
            WinHttpSetTimeouts(s, 4000, 4000, 5000, 5000)?;
            let c = hay(WinHttpConnect(s, w!("api.elevenlabs.io"), 443, 0))?;
            v.casa[1].store(c, Release);
            let ruta = wide(pide);
            let r = hay(WinHttpOpenRequest(c, w!("GET"), pcw(&ruta), None, None, std::ptr::null(), WINHTTP_FLAG_SECURE))?;
            let abre = || -> std::result::Result<*mut c_void, NoAbre> {
                WinHttpSetOption(Some(r), WINHTTP_OPTION_UPGRADE_TO_WEB_SOCKET, None)?;
                let h: Vec<u16> = format!("xi-api-key: {llave}").encode_utf16().collect();
                WinHttpSendRequest(r, Some(&h), None, 0, 0, 0)?;
                WinHttpReceiveResponse(r, std::ptr::null_mut())?;
                let (mut estado, mut n) = (0u32, 4u32);
                WinHttpQueryHeaders(r, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, None, Some(&mut estado as *mut _ as _), &mut n, std::ptr::null_mut())?;
                WinHttpSetOption(Some(r), WINHTTP_OPTION_RECEIVE_TIMEOUT, Some(&0u32.to_le_bytes()))?; // desde acá lo hereda el websocket, que entre frase y frase no dice nada
                match estado {
                    101 => Ok(hay(WinHttpWebSocketCompleteUpgrade(r, None))?),
                    400..500 if estado != 429 => Err(NoAbre::NoQuiere(estado.to_string())),
                    _ => Err(NoAbre::Red(estado.to_string())),
                }
            };
            let ws = abre();
            _ = WinHttpCloseHandle(r);
            let ws = ws?;
            v.ws.store(ws, Release);
            Ok(v)
        }
    }

    fn sonido(&self, b: &[i16], cierra: bool) -> bool {
        let b: Vec<u8> = b.iter().flat_map(|x| x.to_le_bytes()).collect();
        let m = format!("{{\"message_type\":\"input_audio_chunk\",\"audio_base_64\":\"{}\",\"commit\":{cierra},\"sample_rate\":{HZ}}}", a_base64(&b));
        let ws = self.ws.load(Acquire);
        !ws.is_null() && !self.muerta.load(Acquire) && unsafe { WinHttpWebSocketSend(ws, WINHTTP_WEB_SOCKET_UTF8_MESSAGE_BUFFER_TYPE, Some(m.as_bytes())) } == 0
    }

    fn leer(&self) -> Option<Json> {
        let (mut junto, mut b) = (vec![], vec![0u8; 16384]);
        loop {
            let (mut n, mut que) = (0, Default::default());
            let ws = self.ws.load(Acquire);
            if ws.is_null() || unsafe { WinHttpWebSocketReceive(ws, b.as_mut_ptr() as _, b.len() as u32, &mut n, &mut que) } != 0 || que == WINHTTP_WEB_SOCKET_CLOSE_BUFFER_TYPE {
                return None;
            }
            junto.extend_from_slice(&b[..n as usize]);
            if que == WINHTTP_WEB_SOCKET_UTF8_MESSAGE_BUFFER_TYPE {
                return Json::leer(&String::from_utf8_lossy(&junto));
            }
        }
    }

    fn cerrar(&self) {
        self.muerta.store(true, Release);
        for m in [&self.ws, &self.casa[1], &self.casa[0]] {
            let p = m.swap(std::ptr::null_mut(), AcqRel);
            if !p.is_null() {
                _ = unsafe { WinHttpCloseHandle(p) };
            }
        }
    }
}
impl Drop for Via {
    fn drop(&mut self) {
        self.cerrar();
    }
}

/// Abre, y le va dando lo que se oye. Si se corta, por la otra va de nuevo la frase entera.
fn llevar(pide: &str, faltan: Receiver<Manda>, avisa: Sender<Ev>) {
    let llave = llave("Che oído");
    let no = |avisa: &Sender<Ev>, via, por: &str| {
        anotar(format!("ElevenLabs no escribe: {por}"));
        _ = avisa.send(Ev::Escribe(via, Llega::NoQuiere));
    };
    let mut frase: Vec<i16> = vec![];
    let (mut falla, mut dichas) = (0, 0);
    for via in 1.. {
        if falla > 0 {
            std::thread::sleep(Duration::from_millis([300, 300, 2000, 2000, 15_000][falla.min(5) - 1]));
        }
        falla += 1;
        let v = match Via::abrir(pide, &llave) {
            Ok(v) => Arc::new(v),
            Err(NoAbre::NoQuiere(por)) => return no(&avisa, via, &por),
            Err(NoAbre::Red(por)) => {
                anotar(format!("ElevenLabs no contesta: {por}"));
                // Mientras tanto uno sigue hablando, o ya se fue.
                loop {
                    match faltan.try_recv() {
                        Ok(Manda::Sonido(s)) => frase.extend(s),
                        Ok(Manda::Tramo(hay)) => {
                            dichas += hay as u32;
                            frase.clear()
                        }
                        Ok(Manda::Otra) => {}
                        Err(std::sync::mpsc::TryRecvError::Empty) => break,
                        Err(_) => return,
                    }
                }
                continue;
            }
        };
        // Lo que se juntó mientras abría. Si ya salió, no hace falta que lo escriba: llegaría como si lo dijera de nuevo.
        loop {
            match faltan.try_recv() {
                Ok(Manda::Sonido(s)) => frase.extend(s),
                Ok(Manda::Tramo(hay)) => {
                    dichas += hay as u32;
                    frase.clear()
                }
                Ok(Manda::Otra) => {}
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(_) => return v.cerrar(),
            }
        }
        _ = avisa.send(Ev::Escribe(via, Llega::Abrio(dichas)));
        let (lee, avisa_lee) = (v.clone(), avisa.clone());
        hilo("escriba, lee", move || {
            while let Some(d) = lee.leer() {
                let que = d.en("message_type").texto().to_string();
                if ["auth_error", "quota_exceeded", "unaccepted_terms", "invalid_request", "input_error"].contains(&&*que) {
                    no(&avisa_lee, via, &que);
                    break;
                }
                _ = avisa_lee.send(Ev::Escribe(via, Llega::Cosa(d)));
            }
            lee.cerrar();
            _ = avisa_lee.send(Ev::Escribe(via, Llega::Cerro));
        });
        let empezo = ahora();
        let mut anda = v.sonido(&[0; 2 * HZ as usize], false); // hasta que no oyó dos segundos de algo, no escribe
        let mut van = 0;
        let mut dado = ahora();
        while anda && !v.muerta.load(Acquire) {
            let x = if van < frase.len() { faltan.try_recv().ok() } else {
                match faltan.recv_timeout(Duration::from_millis(250)) {
                    Err(RecvTimeoutError::Disconnected) => return v.cerrar(), // si no, el que lee se queda esperando
                    x => x.ok(),
                }
            };
            match x {
                Some(Manda::Sonido(s)) => {
                    frase.extend(s);
                    // Lo que haya llegado junto, va junto.
                }
                Some(Manda::Tramo(hay)) => {
                    if hay {
                        dichas += 1;
                        anda = v.sonido(&[0; SILENCIO], true); // con menos de tres décimas para cerrar, se enoja y corta
                        dado = ahora();
                    }
                    frase.clear();
                    van = 0;
                    continue;
                }
                Some(Manda::Otra) => break,
                None => {}
            }
            if van < frase.len() {
                let hasta = frase.len().min(van + 18_000);
                anda = v.sonido(&frase[van..hasta], false);
                (van, dado) = (hasta, ahora());
            } else if ahora() - dado > 10_000 {
                anda = v.sonido(&[0; PASO], false); // a los quince segundos sin nada, corta
                dado = ahora();
            }
            if frase.len() > TOPE * PASO {
                let n = TOPE * PASO / 6;
                frase.drain(..n);
                van = van.saturating_sub(n);
            }
        }
        v.cerrar();
        if ahora() - empezo > 5000 {
            falla = 1;
        }
    }
}
