//! La pantalla del celular, colgada de su botón: se la ve y se la usa desde acá, y la de verdad queda apagada. No instala nada ni pide permiso: del otro lado
//! corre el servidor de scrcpy (Apache 2.0), que entra por adb. Acá no hay ventana ajena: el video es una capa más de la barra, y lo que uno toca y escribe
//! vuelve por la misma puerta. Con el mouse sobre el botón ya se va prendiendo, sin despertar al teléfono; guardada sigue cinco minutos, así volver es al
//! toque, y después se corta y él queda como estaba.
use crate::barra::*;
use crate::cine::{self, Cine};
use crate::config::config;
use crate::letras::*;
use crate::*;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

/// El protocolo cambia con cada versión: el archivo que dice `celular.servidor` tiene que ser el de ésta.
const VERSION: &str = "5.1";
/// Lo que manda el teléfono, de punta a punta, y lo que se muestra: la mitad justa, así cada punto de acá sale de cuatro de allá.
const MANDA: u32 = 1920;
const LARGO: f32 = 960.;
const REDONDA: f32 = 30.;
const SIGUE: u32 = 300_000;
/// En su carpeta de paso. Al arrancar el servidor borra el archivo del que salió, así que se le da una copia.
const ALLA: &str = "/data/local/tmp/isla-celu";

pub fn hay() -> bool {
    !config("celular.adb").texto().is_empty()
}

/// Lo que une con el teléfono. Al soltarla se corta todo, y el servidor se va solo.
pub struct Linea {
    manda: Sender<Vec<u8>>,
    _puertas: Vec<Puerta>,
}
/// Una conexión que se cierra al soltarla, aunque otro la esté leyendo.
struct Puerta(TcpStream);
impl Drop for Puerta {
    fn drop(&mut self) {
        _ = self.0.shutdown(Shutdown::Both);
    }
}

#[derive(Default)]
pub struct Celu {
    pub viendo: bool,
    /// Lo que se ve de él, en nuestros puntos de la pantalla.
    donde: Marco,
    linea: Option<Linea>,
    llamando: bool,
    pantalla: Option<Pantalla>,
    /// Por qué no se ve.
    dice: &'static str,
    con_foco: bool,
    desde: u64,
    /// Cuándo se la guardó, o se la empezó a prender por las dudas.
    guardada: u64,
    /// Dónde está el dedo.
    dedo: Option<(i32, i32)>,
    /// La primera mitad de una letra que Windows manda en dos.
    mitad: u16,
}

// --- lo que se le dice al teléfono: un byte dice qué es, y las cifras van con la parte grande adelante ---

fn mensaje(de: u8, partes: &[&[u8]]) -> Vec<u8> {
    let mut m = vec![de];
    partes.iter().for_each(|p| m.extend_from_slice(p));
    m
}
fn tecla(accion: u8, cual: i32, con: i32) -> Vec<u8> {
    mensaje(0, &[&[accion], &cual.to_be_bytes(), &[0; 4], &con.to_be_bytes()])
}
fn texto(s: &str) -> Vec<u8> {
    mensaje(1, &[&(s.len() as u32).to_be_bytes(), s.as_bytes()])
}
fn lugar((x, y): (i32, i32), p: &Pantalla) -> Vec<u8> {
    [&x.to_be_bytes()[..], &y.to_be_bytes(), &(p.w as u16).to_be_bytes(), &(p.h as u16).to_be_bytes()].concat()
}
/// Un dedo: cero lo apoya, uno lo levanta y dos lo corre.
fn dedo(accion: u8, en: (i32, i32), p: &Pantalla) -> Vec<u8> {
    let fuerza: u16 = if accion == 1 { 0 } else { u16::MAX };
    mensaje(2, &[&[accion], &(-2i64).to_be_bytes(), &lugar(en, p), &fuerza.to_be_bytes(), &[0; 8]])
}
fn rueda(clics: f32, en: (i32, i32), p: &Pantalla) -> Vec<u8> {
    let v = (clics / 16. * 32768.).clamp(-32768., 32767.) as i16;
    mensaje(3, &[&lugar(en, p), &[0; 2], &v.to_be_bytes(), &[0; 4]])
}
/// Deja este texto en su portapapeles y lo pega.
fn pegar(s: &str) -> Vec<u8> {
    mensaje(9, &[&[0; 8], &[1], &(s.len() as u32).to_be_bytes(), s.as_bytes()])
}
const ATRAS: i32 = 4;
const INICIO: i32 = 3;
const DESPERTAR: i32 = 224;
const AL_CORTAR: &str = "power_off_on_close=true";

/// Cuál es la llamada que vale: la que se corta puede tardar en enterarse.
static VEZ: AtomicU32 = AtomicU32::new(0);
/// Desde cuándo se lo está mirando, o cero.
static MIRANDO: AtomicU64 = AtomicU64::new(0);

type R<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// Con qué arranca su servidor. Samsung copia la orden entera en 256 letras sin mirar si entra, y si no entra el servidor se muere: va sólo lo que hace falta.
fn orden(cual: u32, extra: &str) -> String {
    format!("app_process / com.genymobile.scrcpy.Server {VERSION} scid={cual:08x} audio=false max_size={MANDA} max_fps=60 video_bit_rate=12000000 tunnel_forward=true keep_active=true power_on=false {extra}")
}
/// Arranca el servidor en el teléfono y devuelve su consola. Mientras esté abierta, él vive.
fn prender(serie: &str, cual: u32, extra: &str) -> R<TcpStream> {
    let jar = std::fs::read(raiz().join(config("celular.servidor").texto()))?;
    // Si estaba dormido, al cortar se duerme de nuevo; si uno lo estaba usando, vuelve a verse.
    let orden = format!(
        "shell:[ \"$(stat -c %s {ALLA}.jar 2>/dev/null)\" = {} ] || {{ echo falta; exit; }}; cp {ALLA}.jar {ALLA}-{cual:08x}.jar; dumpsys power 2>/dev/null | grep -q mWakefulness=Awake && D= || D={AL_CORTAR}; echo va; CLASSPATH={ALLA}-{cual:08x}.jar exec {} $D",
        jar.len(),
        orden(cual, extra)
    );
    for _ in 0..2 {
        let mut s = adb::por(serie, &orden)?;
        s.set_read_timeout(Some(Duration::from_secs(12)))?;
        let (mut l, mut c) = (vec![], [0]);
        while c[0] != b'\n' && s.read(&mut c)? == 1 {
            l.push(c[0]);
        }
        if l == b"va\n" {
            s.set_read_timeout(None)?;
            return Ok(s);
        }
        adb::dejar(serie, &jar, &format!("{ALLA}.jar"))?;
    }
    Err("no pude dejarle el servidor".into())
}

/// La llamada entera, hasta que se corta. `atendio` recibe con qué hablarle y `cada` cada cuadro que se ve, y si es el primero de ese tamaño.
fn transmitir(de_nuevo: bool, extra: &str, atendio: impl FnOnce(Linea), cada: impl FnMut(&Cine, u32, u32, bool)) -> R<()> {
    let serie = adb::cual(de_nuevo)?;
    let cual = (hora() * 1e6) as u64 as u32 & 0x7FFF_FFFF;
    let consola = Puerta(prender(&serie, cual, extra)?);
    let dijo = Arc::new(Mutex::new((String::new(), false)));
    let (mut lee, su) = (consola.0.try_clone()?, dijo.clone());
    hilo("celular, consola", move || {
        let mut b = [0; 2048];
        while let Ok(n @ 1..) = lee.read(&mut b) {
            let (t, mut su) = (String::from_utf8_lossy(&b[..n]), su.lock().unwrap());
            if su.0.is_empty() && let Some(l) = t.lines().find(|l| !l.trim().is_empty() && !l.contains("INFO:") && !l.contains("DEBUG:")) {
                su.0 = l.chars().take(200).collect();
            }
        }
        su.lock().unwrap().1 = true;
    });
    let (puerta, hasta) = (format!("localabstract:scrcpy_{cual:08x}"), ahora() + 12_000);
    let video = loop {
        match adb::por(&serie, &puerta) {
            Ok(s) => break s,
            Err(_) if ahora() < hasta && !dijo.lock().unwrap().1 => std::thread::sleep(Duration::from_millis(30)), // todavía está arrancando
            Err(e) => return Err(format!("el servidor no atendió: {e} {}", dijo.lock().unwrap().0).into()),
        }
    };
    let mut control = adb::por(&serie, &puerta)?;
    let (manda, sale) = channel::<Vec<u8>>();
    let linea = Linea { manda, _puertas: vec![Puerta(video.try_clone()?), Puerta(control.try_clone()?), consola] };
    let oye = control.try_clone()?;
    hilo("celular, oye", move || _ = oir(oye));
    hilo("celular, manda", move || while sale.recv().is_ok_and(|m| control.write_all(&m).is_ok()) {});
    atendio(linea);
    let cuadro = Arc::new(AtomicU64::new(ahora()));
    seguir_ahi(serie, video.try_clone()?, Arc::downgrade(&cuadro));
    ver(video, &cuadro, cada).map_err(|e| format!("{e} {}", dijo.lock().unwrap().0).trim_end().to_string().into())
}
/// Quieto no manda nada, y si se fue de la red tampoco: mientras uno lo mira y no llega ningún cuadro, se le pregunta.
fn seguir_ahi(serie: String, video: TcpStream, cuadro: std::sync::Weak<AtomicU64>) {
    hilo("celular, sigue ahí", move || {
        let mut supe = ahora();
        while let Some(c) = cuadro.upgrade() {
            let (mirando, ya) = (MIRANDO.load(Ordering::Acquire), ahora());
            supe = supe.max(c.load(Ordering::Acquire));
            drop(c);
            // Al volver a mostrarlo, enseguida; si no, cada diez segundos.
            if mirando != 0 && ya > supe + if mirando > supe { 1500 } else { 10_000 } {
                if !adb::contesta(&serie) {
                    _ = video.shutdown(Shutdown::Both);
                    return anotar("celular: dejó de contestar");
                }
                supe = ahora();
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    });
}

/// Lee el video hasta que se corta.
fn ver(mut s: TcpStream, cuadro: &AtomicU64, mut cada: impl FnMut(&Cine, u32, u32, bool)) -> R<()> {
    let mut cabeza = [0; 12];
    s.read_exact(&mut [0; 65])?; // un saludo y cómo se llama
    s.read_exact(&mut cabeza[..4])?;
    if cabeza[..4] != *b"h264" {
        return Err("manda un video que no es H.264".into());
    }
    let placa = cine::placa()?;
    let mut cine: Option<(Cine, u32, u32, bool)> = None;
    let mut b = vec![];
    loop {
        s.read_exact(&mut cabeza)?;
        let n = |i: usize| u32::from_be_bytes(cabeza[i..i + 4].try_into().unwrap());
        if n(0) >> 31 == 1 {
            // Empieza, o lo giraron: el video que sigue tiene este tamaño.
            cine = Some((Cine::nuevo(&placa, n(4), n(8))?, n(4), n(8), true));
            b.clear();
            continue;
        }
        cuadro.store(ahora(), Ordering::Release);
        if n(8) > 16 << 20 {
            return Err("el video vino cortado".into());
        }
        let (como_es, ya) = (n(0) >> 30 & 1 == 1, b.len());
        b.resize(ya + n(8) as usize, 0);
        s.read_exact(&mut b[ya..])?;
        if como_es {
            continue; // cómo está hecho el video: va adelante del cuadro que sigue
        }
        if let Some((c, w, h, primero)) = &mut cine
            && c.dar(&b)?
        {
            cada(c, *w, *h, std::mem::take(primero));
        }
        b.clear();
    }
}

/// Lo que él cuenta: lo que se copió allá queda copiado acá.
fn oir(mut s: TcpStream) -> std::io::Result<()> {
    let mut leer = |n: usize| {
        let mut b = vec![0; n];
        s.read_exact(&mut b).map(|_| b)
    };
    loop {
        match leer(1)?[0] {
            0 => {
                let n = u32::from_be_bytes(leer(4)?.try_into().unwrap()) as usize;
                let t = String::from_utf8_lossy(&leer(n.min(1 << 20))?).into_owned();
                avisar(move |i| _ = sistema::copiar(i.vistas[BARRA].h, &t, false));
            }
            1 => _ = leer(8)?,
            _ => return Ok(()),
        }
    }
}

impl Isla {
    /// Tocar el botón la muestra; tocarlo de nuevo la guarda.
    pub fn ver_celu(&mut self) {
        if self.p.viendo {
            return self.guardar_celu(true);
        }
        self.guardar_colgada();
        let ya = ahora();
        (self.p.viendo, self.p.con_foco, self.p.desde, self.p.guardada, self.p.dice, self.b.arriba) = (true, false, ya, 0, "", Arriba::Nada);
        MIRANDO.store(ya, Ordering::Release);
        self.medir_celu();
        self.vistas[BARRA].ver(true);
        if self.p.linea.is_some() { self.despertar_celu() } else { self.llamar_celu() }
        self.al_frente(self.vistas[BARRA].h.0 as isize, 8);
        self.dentro_de(50, move |i| i.mirar_celu(ya));
        self.ensuciar(BARRA);
    }
    /// El mouse se paró en el botón: por si lo toca, se va llamando. Si no lo toca, se corta.
    pub fn preparar_celu(&mut self) {
        if self.p.linea.is_none() && !self.p.llamando {
            self.llamar_celu();
            self.cortar_celu_en(20_000);
        }
    }
    fn llamar_celu(&mut self) {
        if std::mem::replace(&mut self.p.llamando, true) {
            return;
        }
        let vez = VEZ.fetch_add(1, Ordering::AcqRel) + 1;
        hilo("celular", move || {
            _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL) };
            for de_nuevo in [false, true] {
                let (vale, mut se_vio) = (|| VEZ.load(Ordering::Acquire) == vez, false);
                let r = transmitir(de_nuevo, config("celular.extra").texto(), |l| avisar(move |i| i.atendio_el_celu(vez, l)), |c, w, h, primero| {
                    if primero {
                        se_vio = true;
                        let p = Pantalla { id: ventanas::numero(), cadena: c.cadena.clone(), w, h };
                        avisar(move |i| i.se_ve_el_celu(vez, p));
                    }
                });
                if vale() && let Err(e) = r {
                    anotar(format!("celular: {e}"));
                }
                if se_vio || !vale() {
                    break;
                }
            }
            avisar(move |i| i.se_corto_el_celu(vez));
        });
    }
    fn atendio_el_celu(&mut self, vez: u32, l: Linea) {
        if vez == VEZ.load(Ordering::Acquire) {
            self.p.linea = Some(l);
            if self.p.viendo {
                self.despertar_celu();
            }
        }
    }
    fn se_ve_el_celu(&mut self, vez: u32, p: Pantalla) {
        if vez == VEZ.load(Ordering::Acquire) {
            self.p.pantalla = Some(p);
            self.medir_celu();
            self.ensuciar(BARRA);
        }
    }
    fn se_corto_el_celu(&mut self, vez: u32) {
        if vez != VEZ.load(Ordering::Acquire) {
            return;
        }
        let andaba = self.p.pantalla.take().is_some();
        (self.p.linea, self.p.llamando, self.p.dedo) = (None, false, None);
        if self.p.viendo && andaba {
            self.llamar_celu(); // se cayó mientras uno lo miraba
        } else if self.p.viendo {
            self.p.dice = "No llego al celular";
            let desde = self.p.desde;
            self.dentro_de(2500, move |i| {
                if i.p.desde == desde {
                    i.guardar_celu(true);
                }
            });
        }
        self.ensuciar(BARRA);
    }
    pub fn guardar_celu(&mut self, vuelve: bool) {
        if !std::mem::take(&mut self.p.viendo) {
            return;
        }
        MIRANDO.store(0, Ordering::Release);
        self.levantar_dedo();
        self.cortar_celu_en(SIGUE);
        self.descolgar();
        if vuelve {
            self.volver();
        }
    }
    fn cortar_celu_en(&mut self, ms: u32) {
        let ya = ahora();
        self.p.guardada = ya;
        self.dentro_de(ms, move |i| {
            if i.p.guardada == ya {
                VEZ.fetch_add(1, Ordering::AcqRel);
                (i.p.linea, i.p.pantalla, i.p.llamando) = (None, None, false);
            }
        });
    }
    /// Se fue el foco a otra ventana: se guarda.
    fn mirar_celu(&mut self, desde: u64) {
        if !self.p.viendo || self.p.desde != desde {
            return;
        }
        let f = sistema::adelante();
        self.p.con_foco |= f == self.vistas[BARRA].h;
        if (self.p.con_foco || ahora() - desde >= 3000) && !f.is_invalid() && !self.en_la_isla(f) {
            return self.guardar_celu(false);
        }
        self.dentro_de(50, move |i| i.mirar_celu(desde));
    }

    // --- cómo se ve ---

    /// Arriba de su botón, del tamaño justo o lo que entre. Acostado cambia de forma, y el marco lo sigue.
    fn medir_celu(&mut self) {
        let ((ancho, alto), k) = (self.pantalla(), self.vistas[BARRA].k);
        let (w, h) = self.p.pantalla.as_ref().map_or((9., 20.), |p| (p.w as f32, p.h as f32));
        let e = (LARGO / w.max(h)).min((alto - 2. * ENTRE - MUELLE - 24.) / h).min((ancho - 28.) / w);
        let (w, h) = ((w * e).round(), (h * e).round());
        let boton = self.vistas[BARRA].botones().into_iter().find(|b| b.1.que == Que::Celular).map(|b| (b.0.x + b.0.w / 2.) / k);
        let medio = boton.unwrap_or(ancho / 2.);
        self.p.donde = Marco::nuevo((medio - w / 2.).min(ancho - w - 14.).max(14.).round(), alto - 2. * ENTRE - MUELLE - 3. - h, w, h);
    }
    pub fn dibujar_celu(&self, l: &mut Lienzo) {
        if !self.p.viendo {
            return;
        }
        let m = self.en_la_barra(self.p.donde.con(3.));
        let (w, h) = (m.w - 6., m.h - 6.);
        let c = l.tarjeta("celular", m, REDONDA + 3., |l| match &self.p.pantalla {
            Some(p) => {
                let c = l.capa("celular, vidrio", Marco::nuevo(3., 3., w, h), 0., |l| {
                    let todo = Marco::nuevo(0., 0., w, h);
                    l.toca(todo, Que::PantallaDelCelu, "Pantalla del celular", Papel::Boton);
                    let c = l.capa("celular, video", todo, 0., |_| {});
                    (c.pantalla, c.nace) = (Some(p.clone()), Some(ASOMA));
                });
                (c.recorta, c.redonda) = (true, REDONDA);
            }
            None if self.p.dice.is_empty() => {
                let c = l.capa("celular, espera", Marco::nuevo((m.w - 20.) / 2., (m.h - 20.) / 2., 20., 20.), 0., |l| telefonito(l, 0., 0., SUAVE));
                (c.titila, c.se_va) = (Some(Pulso::Espera), Some(ASOMA));
            }
            None => l.texto_en(Marco::nuevo(3., 3., w, h), self.p.dice, letra(13.5), SUAVE, Al::Medio),
        });
        (c.mueve, c.nace, c.se_va) = ((RESORTE, RESORTE), Some(BROTA), Some(ASOMA));
    }

    // --- el mouse y el teclado ---

    fn al_celu(&self, m: Vec<u8>) {
        if let Some(l) = &self.p.linea {
            _ = l.manda.send(m);
        }
    }
    fn tecla_al_celu(&self, cual: i32, con: i32) {
        self.al_celu(tecla(0, cual, con));
        self.al_celu(tecla(1, cual, con));
    }
    /// Lo despierta con la pantalla apagada. Si se mira una pantalla aparte, la suya no se toca.
    fn despertar_celu(&self) {
        if config("celular.extra").texto().is_empty() {
            self.al_celu(vec![10, 0]);
            self.tecla_al_celu(DESPERTAR, 0);
        }
    }
    /// Ese lugar de la pantalla de acá, en puntos de la de allá.
    fn en_el_celu(&self, (x, y): (f32, f32)) -> Option<(i32, i32)> {
        let (p, d) = (self.p.pantalla.as_ref()?, self.p.donde);
        let en = |v: f32, de: f32, w: f32, hay: u32| ((v - de) / w * hay as f32).clamp(0., hay as f32 - 1.) as i32;
        Some((en(x, d.x, d.w, p.w), en(y, d.y, d.h, p.h)))
    }
    pub fn dedo_en_el_celu(&mut self, p: (f32, f32), apoya: bool) {
        if let (Some(en), Some(v)) = (self.en_el_celu(p), &self.p.pantalla) {
            if apoya {
                self.al_celu(dedo(0, en, v));
                self.al_frente(self.vistas[BARRA].h.0 as isize, 1);
            } else if self.p.dedo.is_some_and(|d| d != en) {
                self.al_celu(dedo(2, en, v));
            }
            self.p.dedo = Some(en);
        }
    }
    pub fn levantar_dedo(&mut self) {
        if let (Some(en), Some(v)) = (self.p.dedo.take(), &self.p.pantalla) {
            self.al_celu(dedo(1, en, v));
        }
    }
    pub fn rueda_en_el_celu(&self, clics: f32) {
        if let (Some(en), Some(v)) = (self.en_el_celu(self.raton()), &self.p.pantalla) {
            self.al_celu(rueda(clics, en, v));
        }
    }
    pub fn atras_en_el_celu(&self) {
        self.tecla_al_celu(ATRAS, 0);
    }
    pub fn inicio_en_el_celu(&self) {
        self.tecla_al_celu(INICIO, 0);
    }
    pub fn tecla_en_el_celu(&mut self, t: VIRTUAL_KEY) {
        let con = |t: VIRTUAL_KEY| unsafe { GetKeyState(t.0 as i32) < 0 };
        let (ctrl, mayus) = (con(VK_CONTROL) && !con(VK_MENU), con(VK_SHIFT));
        let cual = match t {
            VK_V if ctrl => {
                let t = sistema::pegar();
                return if !t.is_empty() { self.al_celu(pegar(&t)) };
            }
            VK_C | VK_X if ctrl => return self.al_celu(vec![8, if t == VK_C { 1 } else { 2 }]), // él contesta con lo copiado
            VK_LEFT => 21,
            VK_RIGHT => 22,
            VK_UP => 19,
            VK_DOWN => 20,
            VK_TAB => 61,
            VK_RETURN => 66,
            VK_BACK => 67,
            VK_PRIOR => 92,
            VK_NEXT => 93,
            VK_ESCAPE => 111,
            VK_DELETE => 112,
            VK_HOME => 122,
            VK_END => 123,
            _ if ctrl && (VK_A.0..=VK_Z.0).contains(&t.0) => 29 + (t.0 - VK_A.0) as i32,
            _ => return, // las demás escriben, y llegan como letras
        };
        self.tecla_al_celu(cual, if ctrl { 0x3000 } else { 0 } | if mayus { 0x41 } else { 0 });
    }
    pub fn letra_en_el_celu(&mut self, c: u16) {
        match c {
            0xD800..=0xDBFF => self.p.mitad = c,
            0..=31 | 127 => {}
            _ => {
                let antes = if (0xDC00..=0xDFFF).contains(&c) { std::mem::take(&mut self.p.mitad) } else { 0 };
                self.al_celu(texto(&String::from_utf16_lossy(&[antes, c][(antes == 0) as usize..])));
            }
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn mensajes() {
        let p = |s: &str| (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect::<Vec<_>>();
        assert_eq!(tecla(1, 66, 0x41), p("00010000004200000000000000 41".replace(' ', "").as_str()));
        assert_eq!(texto("ñ"), p("0100000002c3b1"));
        assert_eq!(rueda(1., (260, 1026), &pantalla_de(1080, 1920)), p("0300000104000004020438078000000800 00000000".replace(' ', "").as_str()));
        assert_eq!(dedo(0, (100, 200), &pantalla_de(1080, 1920)), p("0200fffffffffffffffe00000064000000c804380780ffff0000000000000000"));
        assert_eq!(pegar("ab"), p("0900000000000000000100000002 6162".replace(' ', "").as_str()));
    }
    fn pantalla_de(w: u32, h: u32) -> Pantalla {
        let d = cine::placa().unwrap();
        Pantalla { id: 1, cadena: Cine::nuevo(&d, w, h).unwrap().cadena, w, h }
    }
    #[test]
    fn la_orden_entra() {
        assert!(format!("{} {AL_CORTAR}", orden(u32::MAX, "new_display=1080x2400/420")).len() < 256);
    }
    /// Con el teléfono de verdad, en una pantalla aparte: la suya ni se entera. `ISLA_RAIZ=… cargo test de_verdad -- --ignored`, y deja lo que vio en esa raíz.
    #[test]
    #[ignore]
    fn celular_de_verdad() {
        unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED).unwrap() };
        let (t0, linea, mut n) = (ahora(), Arc::new(Mutex::new(None)), 0);
        let su = linea.clone();
        let r = transmitir(false, "new_display=1080x2400/420", |l| {
            println!("atendió a los {} ms", ahora() - t0);
            *su.lock().unwrap() = Some(l);
        }, |c, w, h, primero| {
            n += 1;
            if primero {
                println!("primer cuadro, {w}x{h}, a los {} ms", ahora() - t0);
            }
            if ahora() - t0 > 6000 && linea.lock().unwrap().is_some() {
                let (w, h, px) = c.copia().unwrap();
                imagen::guardar_png(&raiz().join("celular.png").to_string_lossy(), w, h, &px).unwrap();
                linea.lock().unwrap().take(); // cortar
            } else if ahora() - t0 > 2500 && n % 20 == 0 {
                // que se mueva algo, así siguen llegando cuadros
                let p = Pantalla { id: 1, cadena: c.cadena.clone(), w, h };
                if let Some(l) = &*linea.lock().unwrap() {
                    _ = l.manda.send(rueda(-1., (w as i32 / 2, h as i32 / 2), &p));
                }
            }
        });
        println!("{n} cuadros; terminó: {r:?}");
        assert!(n > 0);
    }
}
