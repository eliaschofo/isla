//! La puerta local. Un pedido por conexión, con un límite para leerlo entero. Los que esperan un código dejan lugar para el que lo trae.
use crate::{codigos, config::config, habla, json::Json, musica, util::*};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

type Mandar = fn(&str) -> String;
type Respuesta = (u16, String);
const MAXIMO: usize = 4 << 20;
const CABECERAS: usize = 16 << 10;
const TIEMPO: Duration = Duration::from_secs(5);
static ABIERTAS: AtomicUsize = AtomicUsize::new(0);
static ESPERANDO: AtomicUsize = AtomicUsize::new(0);

struct Lugar(&'static AtomicUsize);
impl Lugar {
    fn tomar(fila: &'static AtomicUsize, tope: usize) -> Option<Self> {
        fila.try_update(Ordering::Relaxed, Ordering::Relaxed, |n| (n < tope).then_some(n + 1)).ok()?;
        Some(Self(fila))
    }
}
impl Drop for Lugar {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

fn puerto() -> u16 {
    config("codigos.puerto").num().unwrap_or(4796.) as u16
}

pub fn abrir(mandar: Mandar) {
    let Ok(puerta) = TcpListener::bind((Ipv4Addr::LOCALHOST, puerto())) else {
        return anotar("códigos: no pude abrir la puerta local");
    };
    hilo("puerta", move || {
        for entrada in puerta.incoming() {
            let Ok(mut c) = entrada else {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            };
            let Some(lugar) = Lugar::tomar(&ABIERTAS, 16) else { continue };
            hilo("pedido local", move || {
                let _lugar = lugar;
                atender(&mut c, mandar);
            });
        }
    });
}

fn atender(c: &mut TcpStream, mandar: Mandar) {
    let (estado, dice) = leer(c, mandar).unwrap_or_else(|e| (e, String::new()));
    let que = match estado {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        408 => "Request Timeout",
        409 => "Conflict",
        413 => "Content Too Large",
        503 => "Service Unavailable",
        _ => "Internal Server Error",
    };
    if c.set_write_timeout(Some(TIEMPO)).is_ok() {
        _ = write!(c, "HTTP/1.1 {estado} {que}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{dice}", dice.len());
    }
}

fn leer(c: &mut TcpStream, mandar: Mandar) -> Result<Respuesta, u16> {
    let direccion = c.local_addr().map_err(|_| 400u16)?.to_string();
    let hasta = Instant::now() + TIEMPO;
    let mut b = vec![];
    let mut mas = |b: &mut Vec<u8>, falta: usize| -> Result<(), u16> {
        let queda = hasta.saturating_duration_since(Instant::now());
        if queda.is_zero() {
            return Err(408);
        }
        c.set_read_timeout(Some(queda)).map_err(|_| 400u16)?;
        let mut trozo = [0; 8192];
        let largo = falta.min(trozo.len());
        let n = c.read(&mut trozo[..largo]).map_err(|e| match e.kind() {
            std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => 408u16,
            _ => 400,
        })?;
        if n == 0 {
            return Err(400);
        }
        b.extend_from_slice(&trozo[..n]);
        Ok(())
    };
    let fin = loop {
        let n = b.len();
        if n >= CABECERAS {
            return Err(413);
        }
        mas(&mut b, CABECERAS - n)?;
        let desde = n.saturating_sub(3);
        if let Some(i) = b[desde..].windows(4).position(|x| x == b"\r\n\r\n") {
            break desde + i + 4;
        }
    };
    let encabezado = std::str::from_utf8(&b[..fin - 4]).map_err(|_| 400u16)?.to_string();
    let mut lineas = encabezado.split("\r\n");
    let mut pedido = lineas.next().unwrap_or_default().split(' ');
    let metodo = pedido.next().ok_or(400u16)?;
    let ruta = pedido.next().ok_or(400u16)?;
    if !matches!(pedido.next(), Some("HTTP/1.0" | "HTTP/1.1")) || pedido.next().is_some() || !ruta.starts_with('/') {
        return Err(400);
    }
    let (mut isla, mut host, mut largo) = (false, None, None);
    for l in lineas {
        let (k, v) = l.split_once(':').ok_or(400u16)?;
        if k.is_empty() || k.bytes().any(|x| x <= 32 || x >= 127) {
            return Err(400);
        }
        let v = v.trim_matches([' ', '\t']);
        match k.to_ascii_lowercase().as_str() {
            "origin" => return Err(403),
            "x-isla" => isla = true,
            "host" => {
                if host.replace(v).is_some() {
                    return Err(403);
                }
            }
            "transfer-encoding" => return Err(400),
            "content-length" => {
                if largo.is_some() || v.is_empty() || !v.bytes().all(|x| x.is_ascii_digit()) {
                    return Err(400);
                }
                largo = Some(v.parse::<usize>().map_err(|_| 413u16)?);
            }
            _ => {}
        }
    }
    if !isla || host != Some(direccion.as_str()) {
        return Err(403);
    }
    let largo = largo.unwrap_or(0);
    if largo > MAXIMO - fin {
        return Err(413);
    }
    let total = fin + largo;
    while b.len() < total {
        let falta = total - b.len();
        mas(&mut b, falta)?;
    }
    let cuerpo = std::str::from_utf8(&b[fin..total]).map_err(|_| 400u16)?;
    contestar(metodo, ruta, cuerpo, mandar)
}

// El límite del pedido alcanza para los bytes que viajaron. Una imagen comprimida puede pedir mucha más memoria al abrirse.
fn cabe_imagen(s: &str) -> bool {
    use windows::Win32::Graphics::Imaging::*;
    use windows::Win32::System::Com::*;
    let b = crate::json::de_base64(s);
    let medida = || -> windows::core::Result<(u32, u32)> {
        unsafe {
            let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let flujo = f.CreateStream()?;
            flujo.InitializeFromMemory(&b)?;
            let cuadro = f.CreateDecoderFromStream(&flujo, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
            let (mut w, mut h) = (0, 0);
            cuadro.GetSize(&mut w, &mut h)?;
            Ok((w, h))
        }
    };
    medida().is_ok_and(|(w, h)| w > 0 && h > 0 && u64::from(w) * u64::from(h) <= 4 << 20)
}

fn contestar(metodo: &str, ruta: &str, cuerpo: &str, mandar: Mandar) -> Result<Respuesta, u16> {
    let (camino, consulta) = ruta.split_once('?').unwrap_or((ruta, ""));
    let sitio = consulta
        .split('&')
        .filter_map(|p| p.split_once('='))
        .find(|(k, _)| k.eq_ignore_ascii_case("sitio"))
        .map(|(_, v)| codigos::desescapar(&v.replace('+', " ")))
        .unwrap_or_default();
    let mut dice = String::new();
    match (metodo, camino) {
        ("POST", "/che") if habla::hay() => {
            if !habla::que_venga() {
                return Err(503);
            }
        }
        ("POST", "/llego" | "/suena" | "/musica") => {
            let mut d = Json::leer(cuerpo).ok_or(500u16)?;
            if let Json::Cosa(campos) = &mut d {
                for (k, v) in campos {
                    if matches!((camino, k.as_str()), ("/llego", "icono") | ("/suena", "tapa")) && !v.texto().is_empty() && !cabe_imagen(v.texto()) {
                        *v = Json::Nada;
                    }
                }
            }
            match camino {
                "/llego" => codigos::del_celular(&d),
                "/suena" => musica::de_afuera(musica::Donde::Celu, &d),
                _ => {
                    let orden = d.en("orden").texto();
                    if !matches!(orden, "contar" | "seguir" | "pausar" | "otro" | "anterior") {
                        return Err(400);
                    }
                    dice = mandar(orden);
                    if dice.is_empty() {
                        return Err(404);
                    }
                }
            }
        }
        (_, "/codigo.js") => dice = std::fs::read_to_string(raiz().join("codigo.js")).map_err(|_| 500u16)?.trim_start_matches('\u{feff}').replace(":4796/", &format!(":{}/", puerto())),
        (_, "/espero") if !sitio.is_empty() => codigos::espero(&sitio),
        (_, "/para") if !sitio.is_empty() => {
            let _lugar = Lugar::tomar(&ESPERANDO, 12).ok_or(503u16)?;
            return Ok(codigos::para(&sitio));
        }
        _ => return Err(404),
    }
    Ok((200, dice))
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::net::Shutdown;
    use std::thread;

    fn pedir(ruta: &str, cabeceras: &str, cuerpo: &str) -> Respuesta {
        let puerta = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let direccion = puerta.local_addr().unwrap();
        let h = thread::spawn(move || {
            let (mut c, _) = puerta.accept().unwrap();
            atender(&mut c, |orden| if orden == "contar" { "suena".into() } else { String::new() });
        });
        let mut c = TcpStream::connect(direccion).unwrap();
        c.set_read_timeout(Some(Duration::from_secs(55))).unwrap();
        let cabeceras = cabeceras.replace("{host}", &direccion.to_string());
        write!(c, "{ruta} HTTP/1.1\r\n{cabeceras}\r\n\r\n{cuerpo}").unwrap();
        c.shutdown(Shutdown::Write).unwrap();
        let mut r = String::new();
        c.read_to_string(&mut r).unwrap();
        h.join().unwrap();
        let (a, b) = r.split_once("\r\n\r\n").unwrap();
        (a.split_whitespace().nth(1).unwrap().parse().unwrap(), b.into())
    }

    const BIEN: &str = "Host: {host}\r\nX-Isla: 1";
    fn post(ruta: &str, cuerpo: &str) -> Respuesta {
        pedir(&format!("POST {ruta}"), &format!("{BIEN}\r\nContent-Length: {}", cuerpo.len()), cuerpo)
    }

    #[test]
    fn solo_la_isla() {
        for h in ["Host: {host}", "X-Isla: 1", "Host: otro\r\nX-Isla: 1", "Host: {host}\r\nX-Isla: 1\r\noRiGiN:", "Host: {host}\r\nHost: otro\r\nX-Isla: 1"] {
            assert_eq!(pedir("GET /espero?sitio=ejemplo.test", h, "").0, 403);
        }
    }

    #[test]
    fn cortado_y_demasiado_grande() {
        assert_eq!(pedir("POST /llego", &format!("{BIEN}\r\nContent-Length: 20"), "{}").0, 400);
        assert_eq!(pedir("POST /llego", &format!("{BIEN}\r\nContent-Length: {}", MAXIMO + 1), "").0, 413);
        assert_eq!(post("/musica", r#"{"orden":"contar"}"#), (200, "suena".into()));
        assert_eq!(post("/musica", r#"{"orden":"seguir"}"#).0, 404);
        assert_eq!(post("/musica", r#"{"orden":"otra"}"#).0, 400);
    }

    #[test]
    fn espera_y_recibe() {
        assert_eq!(pedir("GET /espero?sitio=pruebaazul.test", BIEN, "").0, 200);
        let h = thread::spawn(|| pedir("GET /para?sitio=pruebaazul.test", BIEN, ""));
        thread::sleep(Duration::from_millis(100));
        assert_eq!(post("/llego", r#"{"texto":"Pruebaazul: tu código es 123456","de":"azul","app":"prueba"}"#).0, 200);
        let (estado, valor) = h.join().unwrap();
        assert_eq!(estado, 200);
        assert!(valor == "123456");
    }

    #[test]
    fn el_de_plata_se_queda() {
        assert_eq!(post("/llego", r#"{"texto":"Banco Pruebaroja: tu código es 654321","de":"roja","app":"prueba"}"#).0, 200);
        assert_eq!(pedir("GET /para?sitio=pruebaroja.test", BIEN, "").0, 409);
    }

    #[test]
    fn sin_novedades() {
        assert_eq!(pedir("GET /para?sitio=pruebaverde.test", BIEN, ""), (408, "todavía no llegó".into()));
    }
}
