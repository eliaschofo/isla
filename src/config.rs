//! Lo que es de cada uno vive en `config.json`, al lado del programa. Sin archivo anda igual: lo que no está dicho, no aparece.
use crate::json::Json;
use crate::util::*;
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::OnceLock;
use std::time::Duration;

/// El camino va con puntos: `config("clima.latitud")`.
pub fn config(camino: &str) -> &'static Json {
    static C: OnceLock<Json> = OnceLock::new();
    let todo = C.get_or_init(|| match std::fs::read_to_string(raiz().join("config.json")) {
        Ok(s) => Json::leer(&s).unwrap_or_else(|| {
            anotar("config.json no se entiende: sigo sin él");
            Json::Nada
        }),
        Err(_) => Json::Nada,
    });
    camino.split('.').fold(todo, |j, k| j.en(k))
}

/// El programa que config.json dice para esto, sin ventana y atrás de todo lo demás. Se lo nombra con todo lo que lleva: `["python", "-I", "agenda.py"]`.
fn programa(cual: &str, dice: Stdio) -> Option<Child> {
    let lleva: Vec<&str> = config(cual).lista().iter().map(Json::texto).collect();
    let (p, resto) = lleva.split_first()?;
    let mut c = Command::new(p);
    c.args(resto).current_dir(raiz()).stdin(Stdio::null()).stdout(dice).stderr(Stdio::null());
    let c = c.creation_flags(0x0800_4000).spawn(); // sin consola, con menos prioridad
    c.map_err(|e| anotar(format!("no pude correr {cual}: {e}"))).ok()
}
/// Lo corre y espera a que termine, hasta tres minutos. Tarda: siempre aparte.
pub fn correr(cual: &str) {
    if let Some(p) = programa(cual, Stdio::null()) {
        esperar(cual, p, 180_000);
    }
}
fn esperar(cual: &str, mut p: Child, ms: u64) {
    let hasta = ahora() + ms;
    while let Ok(None) = p.try_wait() {
        if ahora() > hasta {
            _ = p.kill();
            return anotar(format!("{cual} no terminaba: lo corté"));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}
/// Lo corre y devuelve lo que contesta, que entra en un renglón. Si no está o no contesta, nada.
pub fn preguntar(cual: &str) -> String {
    let Some(mut p) = programa(cual, Stdio::piped()) else { return String::new() };
    let sale = p.stdout.take();
    esperar(cual, p, 25_000);
    let mut s = String::new();
    _ = sale.map(|mut x| x.read_to_string(&mut s));
    s.trim().to_string()
}
/// Lo larga y sigue.
pub fn largar(cual: &'static str) {
    aparte(move || _ = programa(cual, Stdio::null()));
}
