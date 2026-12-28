//! Por donde la cabeza pide que se haga algo: un servidor mínimo, sólo para adentro de esta PC, que habla lo que Claude usa para sus herramientas (MCP). La dirección lleva una clave que
//! cambia cada vez que se prende: ningún otro programa le puede hablar.
use super::*;
use std::io::{BufRead, BufReader, Error, Read, Result, Write};
use std::net::{TcpListener, TcpStream};

pub struct Puerta {
    pub donde: String,
    pub tiene: Arc<Mutex<Vec<Json>>>,
}

impl Puerta {
    pub fn abrir(avisa: Sender<Ev>) -> Result<Puerta> {
        let (o, clave, tiene) = (TcpListener::bind(("127.0.0.1", 0))?, azar(32), Arc::new(Mutex::new(vec![])));
        let p = Puerta { donde: format!("http://127.0.0.1:{}/{clave}", o.local_addr()?.port()), tiene: tiene.clone() };
        hilo("puerta", move || {
            for s in o.incoming().flatten() {
                let (avisa, clave, tiene) = (avisa.clone(), clave.clone(), tiene.clone());
                hilo("pide", move || _ = atender(s, &clave, &tiene, &avisa));
            }
        });
        Ok(p)
    }
}

fn renglon(e: &mut impl BufRead) -> Result<String> {
    let mut b = vec![];
    if e.take(16384).read_until(b'\n', &mut b)? == 0 {
        return Err(Error::other("cerró"));
    }
    Ok(String::from_utf8_lossy(&b).trim_end().into())
}

fn atender(mut s: TcpStream, clave: &str, tiene: &Mutex<Vec<Json>>, avisa: &Sender<Ev>) -> Result<()> {
    s.set_nodelay(true)?;
    let mut e = BufReader::new(s.try_clone()?);
    loop {
        let pide = renglon(&mut e)?;
        let (mut largo, mut a_pedazos) = (0u64, false);
        loop {
            let h = renglon(&mut e)?.to_ascii_lowercase();
            match h.split_once(':') {
                Some(("content-length", n)) => largo = n.trim().parse().unwrap_or(0),
                Some(("transfer-encoding", c)) => a_pedazos = c.contains("chunked"),
                None => break,
                _ => {}
            }
        }
        let mut b = vec![];
        if a_pedazos {
            loop {
                let n = u64::from_str_radix(renglon(&mut e)?.split(';').next().unwrap_or(""), 16).map_err(Error::other)?;
                (&mut e).take(n).read_to_end(&mut b)?;
                renglon(&mut e)?;
                if n == 0 || b.len() > 1 << 20 {
                    break;
                }
            }
        } else {
            (&mut e).take(largo.min(1 << 20)).read_to_end(&mut b)?;
        }
        let mut p = pide.split(' ');
        let (como, donde) = (p.next().unwrap_or(""), p.next().unwrap_or(""));
        let (estado, r) = if donde.strip_prefix('/') != Some(clave) {
            ("404 Not Found", None)
        } else if como != "POST" {
            (if como == "DELETE" { "200 OK" } else { "405 Method Not Allowed" }, None)
        } else {
            let r = cada(&Json::leer(&String::from_utf8_lossy(&b)).unwrap_or_default(), tiene, avisa);
            (if r.is_some() { "200 OK" } else { "202 Accepted" }, r)
        };
        let r = r.map_or(String::new(), |r| r.to_string());
        let tipo = if r.is_empty() { "" } else { "Content-Type: application/json\r\n" };
        s.write_all(format!("HTTP/1.1 {estado}\r\n{tipo}Content-Length: {}\r\n\r\n{r}", r.len()).as_bytes())?;
    }
}

fn cada(m: &Json, tiene: &Mutex<Vec<Json>>, avisa: &Sender<Ev>) -> Option<Json> {
    if !m.en("id").hay() {
        return None;
    }
    let p = m.en("params");
    let r = match m.en("method").texto() {
        "initialize" => {
            let v = p.en("protocolVersion").texto();
            cosa! { "protocolVersion" => if v.is_empty() { "2025-06-18" } else { v }, "capabilities" => cosa! { "tools" => cosa! {} }, "serverInfo" => cosa! { "name" => "che", "version" => "4" } }
        }
        "tools/list" => cosa! { "tools" => tiene.lock().unwrap().clone() },
        "tools/call" => {
            let (dice, oye) = channel();
            _ = avisa.send(Ev::Pide(p.en("name").texto().into(), p.en("arguments").clone(), dice));
            oye.recv().unwrap_or_else(|_| texto("no salió: se cortó", true))
        }
        "ping" => cosa! {},
        x => return Some(cosa! { "jsonrpc" => "2.0", "id" => m.en("id").clone(), "error" => cosa! { "code" => -32601, "message" => format!("no existe {x}") } }),
    };
    Some(cosa! { "jsonrpc" => "2.0", "id" => m.en("id").clone(), "result" => r })
}

/// Lo que se le contesta a la cabeza.
pub fn texto(t: &str, mal: bool) -> Json {
    cosa! { "content" => vec![cosa! { "type" => "text", "text" => t }], "isError" => mal }
}
