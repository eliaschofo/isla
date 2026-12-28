//! Lo que suena en otras compus (`musica.otras`), como si fuera de acá. A una Mac se entra por `ssh` y sin instalarle nada: `mac.py` viaja en el pedido,
//! cuenta cada cambio en un renglón de JSON y recibe las órdenes. Si nadie toca un botón, sólo mira. Si se corta, lo suyo se va de la barra y se prueba de
//! nuevo, cada vez más espaciado; subir la barra lo apura. Con `corre` en vez de `ssh` se habla igual con cualquier otro programa.
use crate::config::config;
use crate::cosa;
use crate::json::*;
use crate::musica::{Donde, de_afuera};
use crate::util::*;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::mpsc::{SyncSender, sync_channel};
use std::thread::{Thread, current, park_timeout};
use std::time::Duration;

/// Cuánto se espera para probar de nuevo, en segundos: de poco a cinco minutos.
const ESPERA: (u64, u64) = (5, 300);
/// Más que esto en un renglón no es de los nuestros. Con la tapa andan por los diez mil.
const MUCHO: u64 = 1 << 20;

/// Lo que se sabe de cada una: por dónde hablarle mientras contesta, y quién la atiende.
struct Linea {
    /// Escribe un hilo aparte: si el caño se llena, acá no espera nadie.
    cable: Option<SyncSender<String>>,
    /// Si no hay cable: cuándo se probó la última vez.
    probo: u64,
    atiende: Thread,
    /// Cuánto le lleva el reloj de acá al de allá, contando lo que tarda un renglón en llegar: lo menos que se vio.
    adelanta: f64,
}
static LINEAS: Mutex<Vec<Option<Linea>>> = Mutex::new(vec![]);

pub fn cual(n: usize) -> &'static Json {
    const NADA: Json = Json::Nada;
    config("musica.otras").lista().get(n).unwrap_or(&NADA)
}

pub fn empezar() {
    for n in 0..config("musica.otras").lista().len() {
        LINEAS.lock().unwrap().push(None);
        hilo("música de otra", move || atender(n));
    }
}
fn atender(n: usize) {
    LINEAS.lock().unwrap()[n] = Some(Linea { cable: None, probo: 0, atiende: current(), adelanta: 0. });
    let mut espera = ESPERA.0;
    loop {
        let desde = ahora();
        escuchar(n);
        de_afuera(Donde::Otra(n), &Json::Nada);
        espera = if ahora() - desde > 60_000 { ESPERA.0 } else { (espera * 2).min(ESPERA.1) };
        park_timeout(Duration::from_secs(espera));
    }
}
fn con_la_linea(n: usize, f: impl FnOnce(&mut Linea)) {
    LINEAS.lock().unwrap().get_mut(n).and_then(Option::as_mut).map(f);
}

/// Hasta que se corte.
fn escuchar(n: usize) {
    con_la_linea(n, |l| l.probo = ahora());
    let c = cual(n);
    let mut p = match c.en("ssh").texto() {
        "" => {
            let lleva: Vec<&str> = c.en("corre").lista().iter().map(Json::texto).collect();
            let Some((p, resto)) = lleva.split_first() else { return };
            let mut p = Command::new(p);
            p.args(resto).current_dir(raiz());
            p
        }
        quien => {
            let mut p = Command::new(std::env::var("SystemRoot").unwrap_or_default() + r"\System32\OpenSSH\ssh.exe");
            for o in ["BatchMode=yes", "StrictHostKeyChecking=yes", "ConnectTimeout=20", "ServerAliveInterval=15", "ServerAliveCountMax=4"] {
                p.args(["-o", o]);
            }
            p.args(["-T", quien]).arg(format!("exec python3 -u -c 'import base64,sys;exec(base64.b64decode(sys.argv[1]))' {}", a_base64(include_bytes!("mac.py"))));
            p
        }
    };
    let p = p.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(0x0800_0000).spawn();
    let Ok(mut p) = p.map_err(|e| anotar(format!("música de otra compu: {e}"))) else { return };
    let (mut entrada, (di, oye)) = (p.stdin.take().unwrap(), sync_channel::<String>(8));
    hilo("órdenes a otra", move || _ = oye.iter().try_for_each(|r| entrada.write_all(r.as_bytes())));
    con_la_linea(n, |l| (l.cable, l.adelanta) = (Some(di), f64::MAX));
    let (mut r, mut contesta) = (BufReader::new(p.stdout.take().unwrap()), false);
    loop {
        let mut b = vec![];
        if !r.by_ref().take(MUCHO).read_until(b'\n', &mut b).is_ok_and(|_| b.ends_with(b"\n")) {
            break;
        }
        if let Some(x) = Json::leer(&String::from_utf8_lossy(&b)) {
            let reloj = x.en("reloj").num();
            con_la_linea(n, |l| {
                l.adelanta = reloj.map_or(0., |r| l.adelanta.min(hora() - r));
                if !contesta {
                    decir(l, cosa! {}); // la primera puede haber tardado: con otra ya se sabe mejor qué hora es allá
                }
            });
            if !std::mem::replace(&mut contesta, true) {
                anotar(format!("música: contesta {}", c.en("nombre").texto()));
            }
            de_afuera(Donde::Otra(n), &x);
        }
        std::thread::sleep(Duration::from_millis(30)); // si cuenta sin parar, que espere del otro lado y no acá
    }
    con_la_linea(n, |l| l.cable = None);
    _ = (p.kill(), p.wait());
    if contesta {
        anotar(format!("música: se cortó {}", c.en("nombre").texto()));
    }
}

fn decir(l: &Linea, x: Json) {
    l.cable.as_ref().map(|c| c.try_send(format!("{x}\n")));
}
/// Que sepan que acá hay alguien: si en tres minutos no oyen nada, se van. Contestan lo que está sonando.
pub fn latir() {
    LINEAS.lock().unwrap().iter().flatten().for_each(|l| decir(l, cosa! {}));
}
/// Lo que se tocó acá, para el programa que se estaba viendo. Lleva la hora de allá en que se lo tocó: si llega muy tarde, no se le hace caso.
pub fn mandar(n: usize, orden: &'static str, app: &str) {
    con_la_linea(n, |l| decir(l, cosa! { "orden" => orden, "app" => app, "cuando" => hora() - l.adelanta }));
}
/// Subió la barra: a la que no contestaba se la prueba ya.
pub fn apurar() {
    LINEAS.lock().unwrap().iter().flatten().filter(|l| l.cable.is_none() && ahora() - l.probo > 20_000).for_each(|l| l.atiende.unpark());
}
