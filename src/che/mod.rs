//! Che en la PC: el mismo que vive en el teléfono, con otro cuerpo. De acá son el micrófono, la boca, la cabeza y quien escribe lo que uno dice; su guión, sus datos, sus herramientas y
//! su voz salen del servicio de Che, por el mismo cable que usa el teléfono. Se prende al llamarlo. No sabe de pantallas: cuenta lo que pasa y otro lo dibuja.
use crate::config::config;
use crate::cosa;
use crate::json::{Json, de_base64};
use crate::util::{ahora, anotar, datos};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::*;

mod boca;
mod cabeza;
mod cable;
mod charla;
mod escriba;
mod estira;
mod mesa;
mod oreja;
mod palabras;
mod puerta;
mod sabe;
mod saludo;
pub use palabras::llama;

/// Todo lo que pasa llega acá y se atiende de a uno: la charla entera es de un solo hilo, y nadie espera a nadie.
pub enum Ev {
    Orden(Orden),
    Cable(cable::Llega),
    /// Un renglón de la cabeza, y de cuál; nada, cuando se cerró.
    Cabeza(u32, Option<Json>),
    /// La cabeza pide que se haga algo, y espera ahí mismo cómo salió.
    Pide(String, Json, Sender<Json>),
    /// Cómo salió: de qué respuesta, cuál de las cosas que hizo, y qué comando espera un sí.
    Hecho(u32, usize, String, Option<String>),
    /// Lo que hay que mostrarle, y de qué respuesta.
    Fotos(u32, Vec<Json>),
    /// Veinte milésimas de micrófono: de qué vez que se abrió, y a qué hora sonaron.
    Cuadro(u32, u64, Vec<i16>),
    Sordo(u32, String),
    Escribe(u32, escriba::Llega),
    Boca(boca::Paso),
}

/// Lo que se le puede pedir.
pub enum Orden {
    /// Que vaya abriendo la cabeza y el cable. No oye.
    Preparar,
    /// Empieza la charla, oyendo o por escrito. El número lo pone quien llama, y vuelve cuando la charla termina. `che`: a qué hora terminó de decir «che», si lo llamó así. Lo que siga va con
    /// eso, y si no sigue nada se lo saluda.
    Llamar { oye: bool, n: u32, che: u64 },
    /// Lo que oye el micrófono que oyó su nombre, y a qué hora sonó lo último: hasta que termine lo primero que dice, se lo sigue por ahí.
    Son(Vec<i16>, u64),
    Texto(String),
    Oye(bool),
    /// Si está adelante, o quedó en la esquina.
    Grande(bool),
    Calla,
    Cortar,
    Salir,
}

/// Una de sus llaves, guardada en Windows por su servicio. `che.llaves` dice cómo empiezan sus nombres.
fn llave(cual: &str) -> String {
    crate::sistema::credencial(&format!("{}{cual}", config("che.llaves").texto()))
}

/// Un hilo de los que no pueden esperar: la voz de uno y la de él van antes que cualquier otra cosa que haga la PC.
fn hilo(nombre: &str, f: impl FnOnce() + Send + 'static) {
    _ = std::thread::Builder::new().name(format!("che, {nombre}")).stack_size(512 << 10).spawn(move || unsafe {
        _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
        f()
    });
}

/// Una clave que no se repite ni se adivina.
fn azar(letras: usize) -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut s = String::new();
    while s.len() < letras {
        s += &format!("{:016x}", std::collections::hash_map::RandomState::new().build_hasher().finish());
    }
    s.truncate(letras);
    s
}

/// `dice` recibe lo que pasa. `suyo {t, fin}`: lo que uno va diciendo, y si ya salió. `che {id, t, van}`: lo que él dice, y cuántas letras se oyeron. `nivel {v, e}`: qué tan fuerte suena, y si
/// oye (0), piensa (1) o habla (2). `muestra {id, fotos}`: una foto o varias juntas, cada una con su archivo (`ruta`), lo que mide (`an`, `al`) y qué es (`pie`). `oye {si}`: si el micrófono
/// está abierto. `devuelve`: no hace falta que le pasen más `son`. `dice {t}`: algo que no lo dice Che. `cerro`. `despues {quien, t, hilo, fotos}`: contestaron con la charla cerrada. `antes {charlas}`: las que ya tuvieron, de la más vieja a la
/// última. `salio`.
pub fn prender(dice: impl Fn(Json) + Send + 'static) -> Sender<Ev> {
    let (entra, sale) = channel();
    let e = entra.clone();
    hilo("mesa", move || {
        let mut c = mesa::Che::nuevo(e, Box::new(dice));
        while c.vive {
            match sale.recv_timeout(Duration::from_millis(c.cada())) {
                Ok(x) => c.atender(x),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            while c.vive && let Ok(x) = sale.try_recv() {
                c.atender(x);
            }
            c.latir();
        }
    });
    entra
}

/// `isla --che`: el motor solo, para quien lo maneje desde afuera. Un renglón de JSON por cosa, de ida y de vuelta.
pub fn suelto() {
    use std::io::{BufRead, Write};
    let (listo, espera) = channel();
    let entra = prender(move |d| {
        let mut o = std::io::stdout().lock();
        let fin = d.en("que").texto() == "salio";
        if writeln!(o, "{d}").and_then(|_| o.flush()).is_err() || fin {
            _ = listo.send(());
        }
    });
    hilo("órdenes", move || {
        for l in std::io::stdin().lock().lines().map_while(Result::ok) {
            let d = Json::leer(&l).unwrap_or_default();
            let o = match d.en("que").texto() {
                "preparar" => Orden::Preparar,
                "llamar" => Orden::Llamar { oye: d.en("oye").si(), n: d.en("n").num().unwrap_or(0.) as u32, che: d.en("che").num().unwrap_or(0.) as u64 },
                "son" => Orden::Son(de_base64(d.en("b").texto()).chunks_exact(2).map(|x| i16::from_le_bytes([x[0], x[1]])).collect(), d.en("t").num().unwrap_or(0.) as u64),
                "texto" => Orden::Texto(d.en("t").texto().into()),
                "oye" => Orden::Oye(d.en("si").si()),
                "grande" => Orden::Grande(d.en("si").si()),
                "calla" => Orden::Calla,
                "cortar" => Orden::Cortar,
                _ => continue,
            };
            _ = entra.send(Ev::Orden(o));
        }
        _ = entra.send(Ev::Orden(Orden::Salir)); // se fue quien lo manejaba
    });
    _ = espera.recv();
}
