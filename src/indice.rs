//! Los nombres de los archivos, para que la lupa los encuentre al instante. Sólo nombres, nunca lo de adentro. Se rehace cada seis horas de uso,
//! en segundo plano y sin apuro. Dónde mirar y qué saltear se dice en `config.json`.
use crate::catalogo::plano;
use crate::config::config;
use crate::sistema::base_nueva;
use crate::util::*;
use std::collections::HashSet;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;

const TOPE: usize = 400_000;
const HONDO: u32 = 9;
/// Lo que arman los programas.
const FUERA: [&str; 13] = ["node_modules", "__pycache__", "venv", "site-packages", "dist", "build", "target", "cache", "caches", "tmp", "temp", "logs", "$recycle.bin"];

pub fn rehacer() {
    _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) }; // atrás de todo, también en el disco
    let mut donde: Vec<PathBuf> = config("archivos.donde").lista().iter().map(|x| PathBuf::from(x.texto())).collect();
    if donde.is_empty() {
        donde = [&FOLDERID_Desktop, &FOLDERID_Downloads, &FOLDERID_Documents, &FOLDERID_Pictures, &FOLDERID_Videos, &FOLDERID_Music, &FOLDERID_SkyDrive].into_iter().filter_map(|c| unsafe { SHGetKnownFolderPath(c, KF_FLAG_DEFAULT, None) }.ok()).map(|p| PathBuf::from(prestado(p))).collect();
    }
    let mut hechas = HashSet::new();
    donde.retain(|d| std::fs::canonicalize(d).is_ok_and(|r| hechas.insert(r)));
    let fuera: HashSet<String> = FUERA.iter().map(|x| x.to_string()).chain(config("archivos.fuera").lista().iter().map(|x| x.texto().to_lowercase())).collect();
    let (va, medio) = (datos("archivos.db"), datos("archivos.nuevo"));
    _ = std::fs::remove_file(&medio);
    let bien = base_nueva(&medio.to_string_lossy(), "create table archivos(nombre text, carpeta text, plano text, tocado int)", "insert into archivos values(?,?,?,?)", |sumar| {
        let mut n = 0;
        for d in &donde {
            recorrer(d, 0, &fuera, &mut |nombre, carpeta, tocado| {
                sumar(&[nombre, carpeta, &plano(nombre), &tocado.to_string()]);
                n += 1;
                n < TOPE
            });
        }
    });
    // Si justo se la está leyendo, no se la puede cambiar: se prueba un rato.
    let puesto = bien && (0..20).any(|_| std::fs::rename(&medio, &va).is_ok() || { std::thread::sleep(std::time::Duration::from_millis(300)); false });
    if !puesto {
        anotar("no pude rehacer el índice de archivos");
    }
}

/// `f` recibe el nombre, su carpeta y cuándo se lo tocó, en segundos desde 1970. Si dice que no, se termina.
fn recorrer(en: &Path, nivel: u32, fuera: &HashSet<String>, f: &mut impl FnMut(&str, &str, i64) -> bool) -> bool {
    let Ok(hay) = std::fs::read_dir(en) else { return true };
    let carpeta = en.to_string_lossy();
    for x in hay.flatten() {
        let nombre = x.file_name().to_string_lossy().to_string();
        let (Ok(tipo), Ok(m)) = (x.file_type(), x.metadata()) else { continue };
        let bajo = nombre.to_lowercase();
        if nombre.starts_with(['.', '~', '$']) || fuera.contains(&bajo) || bajo == "desktop.ini" || tipo.is_symlink() && !tipo.is_file() {
            continue;
        }
        if !f(&nombre, &carpeta, m.last_write_time() as i64 / 10_000_000 - 11_644_473_600) || tipo.is_dir() && nivel < HONDO && !recorrer(&x.path(), nivel + 1, fuera, f) {
            return false;
        }
    }
    true
}
