//! El cable con el servicio de Che: de ahí vienen su guión, sus datos y su voz, y para allá van los encargos. Cada cosa lleva un byte que dice qué es, cuatro con el largo, y lo que sea.
use super::*;
use std::collections::HashMap;
use std::io::{BufReader, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

pub enum Llega {
    Esta(bool),
    Cosa(Json),
    /// Un pedazo de su voz, y de cuál de las cosas que dijo. Vacío: no viene más.
    Sonido(u32, Vec<u8>),
}

#[derive(Default)]
struct Adentro {
    sale: Mutex<Option<TcpStream>>,
    esperan: Mutex<HashMap<String, Sender<Json>>>,
    /// Lo que dejó encargado y todavía no se sabe cómo salió. Queda escrito: si se corta la luz, sale después, y el servicio no lo hace dos veces.
    cola: Mutex<Vec<Json>>,
    basta: AtomicBool,
}
#[derive(Clone)]
pub struct Cable(Arc<Adentro>);

const COLA: &str = "che-cola.json";

impl Cable {
    pub fn tender(avisa: Sender<Ev>) -> Cable {
        let cola = std::fs::read_to_string(datos(COLA)).ok().and_then(|s| Json::leer(&s)).map_or(vec![], |j| j.lista().to_vec());
        let c = Cable(Arc::new(Adentro { cola: Mutex::new(cola), ..Default::default() }));
        let yo = c.clone();
        hilo("cable", move || {
            while !yo.0.basta.load(Relaxed) {
                _ = yo.una_vez(&avisa);
                yo.0.sale.lock().unwrap().take();
                yo.0.esperan.lock().unwrap().clear(); // quien esperaba algo se entera de que no va a venir
                if avisa.send(Ev::Cable(Llega::Esta(false))).is_err() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(400));
            }
        });
        c
    }

    fn una_vez(&self, avisa: &Sender<Ev>) -> std::io::Result<()> {
        let s = TcpStream::connect(("127.0.0.1", config("che.cable").num().unwrap_or(4797.) as u16))?;
        s.set_nodelay(true)?;
        s.set_write_timeout(Some(Duration::from_secs(3)))?;
        let mut lee = BufReader::new(s.try_clone()?);
        *self.0.sale.lock().unwrap() = Some(s);
        self.mandar(&cosa! { "que" => "hola", "cuerpo" => "pc", "puede" => vec![Json::from("cortar"), "mostrar".into()], "llave" => llave("Che llave"), "sabe" => cosa! {}, "despierto" => true });
        loop {
            let mut h = [0; 5];
            lee.read_exact(&mut h)?;
            let mut b = vec![0; (u32::from_be_bytes([h[1], h[2], h[3], h[4]]) as usize).min(64 << 20)];
            lee.read_exact(&mut b)?;
            let l = match h[0] {
                0 => {
                    let d = Json::leer(&String::from_utf8_lossy(&b)).unwrap_or_default();
                    match d.en("que").texto() {
                        "hola" => {
                            for x in self.0.cola.lock().unwrap().iter() {
                                self.mandar(x);
                            }
                            Llega::Esta(true)
                        }
                        "salio" => {
                            let id = d.en("id").texto();
                            self.saco(id);
                            let e = self.0.esperan.lock().unwrap().remove(id);
                            if let Some(e) = e {
                                _ = e.send(d);
                            }
                            continue;
                        }
                        _ => Llega::Cosa(d),
                    }
                }
                1 if b.len() >= 4 => Llega::Sonido(u32::from_be_bytes([b[0], b[1], b[2], b[3]]), b.split_off(4)),
                _ => continue,
            };
            if avisa.send(Ev::Cable(l)).is_err() {
                return Ok(());
            }
        }
    }

    pub fn mandar(&self, d: &Json) -> bool {
        let t = d.to_string();
        let mut b = vec![0];
        b.extend((t.len() as u32).to_be_bytes());
        b.extend(t.as_bytes());
        let mut sale = self.0.sale.lock().unwrap();
        let bien = sale.as_mut().is_some_and(|s| s.write_all(&b).is_ok());
        if !bien && let Some(s) = sale.take() {
            _ = s.shutdown(Shutdown::Both); // el que lee no se entera solo
        }
        bien
    }

    fn escribir(cola: &[Json]) {
        let f = datos(COLA);
        _ = if cola.is_empty() { std::fs::remove_file(f) } else { std::fs::write(f, Json::Lista(cola.to_vec()).to_string()) };
    }
    fn saco(&self, id: &str) {
        let mut c = self.0.cola.lock().unwrap();
        let antes = c.len();
        c.retain(|x| x.en("id").texto() != id);
        if c.len() != antes {
            Cable::escribir(&c);
        }
    }

    fn pedir(&self, hace: &str, d: Json, cola: bool) -> (Receiver<Json>, bool) {
        let (id, (dice, oye)) = (azar(12), channel());
        self.0.esperan.lock().unwrap().insert(id.clone(), dice);
        let e = cosa! { "que" => "encargo", "id" => id, "hace" => hace, "d" => d, "cola" => cola };
        if cola {
            let mut c = self.0.cola.lock().unwrap();
            c.push(e.clone());
            Cable::escribir(&c);
        }
        (oye, self.mandar(&e))
    }
    /// Algo que se hace una sola vez, aunque el servicio no esté: sale cuando vuelve. Dice si ya fue.
    pub fn encargar(&self, hace: &str, d: Json) -> (Receiver<Json>, bool) {
        self.pedir(hace, d, true)
    }
    /// Algo que se quiere saber ahora. Espera: nunca desde la mesa.
    pub fn preguntar(&self, hace: &str, d: Json, ms: u64) -> Result<Json, String> {
        let (oye, fue) = self.pedir(hace, d, false);
        let r = if fue { oye.recv_timeout(Duration::from_millis(ms)).ok() } else { None };
        r.ok_or_else(|| "el servicio de Che no contesta".into())
    }

    pub fn soltar(&self) {
        self.0.basta.store(true, Relaxed);
        if let Some(s) = self.0.sale.lock().unwrap().take() {
            _ = s.shutdown(Shutdown::Both);
        }
    }
}
