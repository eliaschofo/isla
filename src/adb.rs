//! El teléfono, por adb y sin su programa: el servidor de adb atiende en esta PC y todo se le pide por ahí. No se lo apaga: es uno para todos.
use crate::config::*;
use std::io::{Error, Read, Result, Write};
use std::net::TcpStream;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::time::Duration;

fn mal(que: impl Into<String>) -> Error {
    Error::other(que.into())
}
/// Un texto con su largo adelante, en cuatro letras.
fn texto(s: &mut TcpStream) -> Result<String> {
    let mut n = [0; 4];
    s.read_exact(&mut n)?;
    let n = std::str::from_utf8(&n).ok().and_then(|n| usize::from_str_radix(n, 16).ok()).ok_or_else(|| mal("adb contestó cualquier cosa"))?;
    let mut b = vec![0; n];
    s.read_exact(&mut b)?;
    Ok(String::from_utf8_lossy(&b).into_owned())
}
fn pedir(s: &mut TcpStream, que: &str) -> Result<()> {
    s.write_all(format!("{:04x}{que}", que.len()).as_bytes())?;
    let mut r = [0; 4];
    s.read_exact(&mut r)?;
    if r == *b"OKAY" { Ok(()) } else { Err(mal(texto(s).unwrap_or_default())) }
}
/// Si no está prendido, se lo prende.
fn servidor() -> Result<TcpStream> {
    let ir = || TcpStream::connect_timeout(&([127, 0, 0, 1], 5037).into(), Duration::from_secs(2));
    let s = ir().or_else(|_| {
        Command::new(config("celular.adb").texto()).arg("start-server").creation_flags(0x0800_0000).status()?;
        ir()
    })?;
    s.set_nodelay(true)?;
    // Con el teléfono lejos, adb acepta el pedido y no contesta más.
    s.set_read_timeout(Some(Duration::from_secs(10)))?;
    s.set_write_timeout(Some(Duration::from_secs(10)))?;
    Ok(s)
}

/// Por dónde se llega al teléfono: el cable si está, y si no el aire. Si no aparece, o se lo pide de nuevo, `celular.buscar` dice cuál es.
pub fn cual(de_nuevo: bool) -> Result<String> {
    let mut s = servidor()?;
    pedir(&mut s, "host:devices")?;
    let son = texto(&mut s)?;
    let mut son: Vec<&str> = son.lines().filter_map(|l| l.split_once('\t')).filter(|x| x.1 == "device" && !x.0.starts_with("emulator-")).map(|x| x.0).collect();
    son.sort_by_key(|x| x.contains(':'));
    match son.first() {
        Some(x) if !de_nuevo => Ok(x.to_string()),
        _ => Some(preguntar("celular.buscar")).filter(|x| !x.is_empty()).ok_or_else(|| mal("no hay ningún teléfono")),
    }
}
fn hasta(serie: &str, que: &str, espera: u64) -> Result<TcpStream> {
    let mut s = servidor()?;
    s.set_read_timeout(Some(Duration::from_secs(espera)))?;
    pedir(&mut s, &format!("host:transport:{serie}"))?;
    pedir(&mut s, que)?;
    Ok(s)
}
/// Una conexión directa con algo del teléfono: una orden, una puerta suya. Lo que sigue puede estar callado todo lo que quiera.
pub fn por(serie: &str, que: &str) -> Result<TcpStream> {
    let s = hasta(serie, que, 10)?;
    s.set_read_timeout(None)?;
    Ok(s)
}
/// Sigue ahí. Si se fue de la red, lo que estaba abierto no se entera.
pub fn contesta(serie: &str) -> bool {
    hasta(serie, "shell:true", 4).is_ok()
}
/// Le deja este archivo.
pub fn dejar(serie: &str, archivo: &[u8], donde: &str) -> Result<()> {
    let mut s = hasta(serie, "sync:", 20)?;
    let mut va = |que: &[u8; 4], n: usize, b: &[u8]| s.write_all(&[que, &(n as u32).to_le_bytes()[..], b].concat());
    let donde = format!("{donde},33188"); // un archivo común, que todos leen
    va(b"SEND", donde.len(), donde.as_bytes())?;
    for p in archivo.chunks(64 << 10) {
        va(b"DATA", p.len(), p)?;
    }
    va(b"DONE", crate::util::hora() as usize, &[])?;
    let mut r = [0; 8];
    s.read_exact(&mut r)?;
    if r[..4] == *b"OKAY" { Ok(()) } else { Err(mal("el teléfono no quiso el archivo")) }
}
