//! Los programas que están abiertos, juntos: del que más memoria tiene al que menos, cada uno con sus partes (un script, una ventana, un agente).
//! Los cuenta el hilo de las medidas; la barra sólo mira lo último.
use crate::sistema::*;
use crate::t3;
use crate::util::*;
use crate::ventanas;
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::Arc;
use std::time::Instant;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::SystemInformation::GetWindowsDirectoryW;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::ExtractIconExW;
use windows::core::*;

/// Un proceso. `hilo` y `nombre` se averiguan la primera vez que hacen falta.
#[derive(Clone, Default)]
pub struct Uno {
    pub pid: u32,
    pub padre: u32,
    pub nace: i64,
    usado: i64,
    paso: i64,
    pub mb: f64,
    pub exe: String,
    pub ruta: String,
    hilo: Option<String>,
    nombre: Option<String>,
    pub archivo: String,
}

/// Un renglón: un programa o una de sus partes.
#[derive(Clone, Default)]
pub struct Grupo {
    pub clave: String,
    pub nombre: String,
    /// El programa, si trae ícono.
    pub imagen: String,
    /// Qué hilo de T3 lo abrió, y cómo se llama.
    pub hilo: String,
    pub de: String,
    pub mb: f64,
    /// Nada es que todavía no se midió.
    pub cpu: Option<f64>,
    pub son: Vec<Arc<Uno>>,
    pub ventanas: Vec<isize>,
    pub partes: Vec<Grupo>,
}
impl Grupo {
    /// Lo que dura un suspiro, un comando de un agente, no llega a la lista.
    pub fn asentado(&self) -> bool {
        let hace = hora_de_archivo() - 30_000_000;
        self.son.iter().any(|u| u.nace < hace)
    }
    pub fn de_windows(&self) -> bool {
        self.nombre == "Windows" || self.nombre == "Antivirus"
    }
}
/// De cuántos hilos distintos son sus procesos.
pub fn hilos(g: &[Grupo]) -> usize {
    g.iter().flat_map(|g| &g.son).filter_map(|u| u.hilo.as_deref()).filter(|h| !h.is_empty()).collect::<std::collections::HashSet<_>>().len()
}
fn hora_de_archivo() -> i64 {
    let f = unsafe { windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime() };
    (f.dwHighDateTime as i64) << 32 | f.dwLowDateTime as i64
}

#[link(name = "ntdll", kind = "raw-dylib")]
unsafe extern "system" {
    fn NtQuerySystemInformation(que: i32, b: *mut c_void, n: u32, leidos: *mut u32) -> i32;
}

pub struct Cuenta {
    antes: HashMap<u32, Uno>,
    medido: Option<Instant>,
    lugar: usize,
    unidades: Vec<(String, String)>,
    /// De cada archivo, cómo se llama el programa y de dónde sale su ícono.
    programas: HashMap<String, (String, String)>,
    titulos: HashMap<String, (String, String)>,
    titulados: Instant,
    windows: String,
    nucleos: f64,
}
impl Default for Cuenta {
    fn default() -> Cuenta {
        let unidades = ('A'..='Z')
            .filter_map(|l| {
                let u = format!("{l}:");
                let (w, mut b) = (wide(&u), [0; 300]);
                (unsafe { QueryDosDeviceW(pcw(&w), Some(&mut b)) } > 0).then(|| (de_wide(&b).to_lowercase() + "\\", u))
            })
            .collect();
        let mut b = [0; 260];
        unsafe { GetWindowsDirectoryW(Some(&mut b)) };
        let nucleos = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
        Cuenta { antes: HashMap::new(), medido: None, lugar: 2 << 20, unidades, programas: HashMap::new(), titulos: HashMap::new(), titulados: Instant::now(), windows: de_wide(&b).to_lowercase() + "\\", nucleos }
    }
}

const DE_AGENTES: &str = "De los agentes";
const CONSOLAS: [&str; 5] = ["bash.exe", "sh.exe", "cmd.exe", "pwsh.exe", "powershell.exe"];
const SCRIPTS: &str = "py pyw mjs cjs js ts sh ps1 bat cmd";
const OBRAS: &str = "mp4 mov mkv webm mp3 wav m4a png jpg jpeg webp gif exr pdf docx xlsx pptx blend aep psd";

impl Cuenta {
    /// Una foto de todos de una vez. Cuánto procesador usa cada uno sale de compararla con la anterior.
    pub fn leer(&mut self) -> Vec<Grupo> {
        let ya = Instant::now();
        const NO_ENTRAN: i32 = 0xC000_0004_u32 as i32;
        let b = loop {
            let (mut b, mut n) = (vec![0u64; self.lugar / 8], 0);
            match unsafe { NtQuerySystemInformation(5, b.as_mut_ptr() as _, (b.len() * 8) as u32, &mut n) } {
                0 => break b,
                NO_ENTRAN if self.lugar < 64 << 20 => self.lugar *= 2,
                _ => return vec![],
            }
        };
        let mut son = HashMap::with_capacity(self.antes.len() + 32);
        let mut p = b.as_ptr() as *const u8;
        loop {
            // SYSTEM_PROCESS_INFORMATION: cada uno dice a cuánto está el que sigue.
            let (u32_en, i64_en) = (|i: usize| unsafe { *(p.add(i) as *const u32) }, |i: usize| unsafe { *(p.add(i) as *const i64) });
            let (paso, pid, nace, usado) = (u32_en(0), u32_en(0x50), i64_en(0x20), i64_en(0x28) + i64_en(0x30));
            if pid != 0 {
                let mut u = match self.antes.remove(&pid) {
                    Some(u) if u.nace == nace => u,
                    _ => {
                        let nombre = unsafe { &*(p.add(0x38) as *const UNICODE_STRING) };
                        let exe = if nombre.Buffer.is_null() { String::new() } else { String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(nombre.Buffer.0, nombre.Length as usize / 2) }) };
                        Uno { pid, nace, padre: u32_en(0x58), exe, ruta: self.ruta(pid), ..Default::default() }
                    }
                };
                (u.paso, u.usado, u.mb) = (usado - u.usado, usado, i64_en(8) as f64 / 1048576.);
                son.insert(pid, u);
            }
            if paso == 0 {
                break;
            }
            p = unsafe { p.add(paso as usize) };
        }
        let segundos = self.medido.map_or(f64::MAX, |m| (ya - m).as_secs_f64());
        self.medido = Some(ya);
        self.antes = son;
        if self.titulados.elapsed().as_secs() > 1800 {
            self.titulos.clear(); // por si a un hilo le cambió el nombre
            self.titulados = Instant::now();
        }
        self.juntar((segundos < 10.).then_some(segundos))
    }

    fn juntar(&mut self, segundos: Option<f64>) -> Vec<Grupo> {
        let ventanas = ventanas::de_cada_uno();
        let mut hijos: HashMap<u32, Vec<u32>> = HashMap::new();
        for u in self.antes.values() {
            if let Some(p) = self.de_quien(u) {
                hijos.entry(p).or_default().push(u.pid);
            }
        }
        let mut grupos: HashMap<String, Grupo> = HashMap::new();
        let mut cual_parte: HashMap<u32, usize> = HashMap::new();
        let mut todos: Vec<u32> = self.antes.keys().copied().collect();
        todos.sort_unstable();
        for pid in todos {
            let x = &self.antes[&pid];
            if x.exe == "Memory Compression" {
                continue; // no es un programa: es memoria de los demás, apretada
            }
            let (mb, paso) = (x.mb, x.paso);
            let mut raiz = pid;
            while self.antes[&raiz].exe == "msedgewebview2.exe"
                && let Some(p) = self.de_quien(&self.antes[&raiz])
            {
                raiz = p; // es la ventana de otra app: va con ella
            }
            let (nombre, imagen) = self.programa(raiz);
            let clave = nombre.to_lowercase();
            let nuevo = !grupos.contains_key(&clave);
            if nuevo {
                grupos.insert(clave.clone(), Grupo { clave: nombre.clone(), nombre: nombre.clone(), cpu: segundos.map(|_| 0.), ..Default::default() });
            }
            let de_windows = grupos[&clave].de_windows();
            let mut parte = None;
            if !de_windows {
                while let Some(p) = self.de_quien(&self.antes[&raiz])
                    && self.programa(p).0 == nombre
                {
                    raiz = p; // va con el primero de los suyos: ése es el que alguien abrió
                }
                parte = Some(match cual_parte.get(&raiz) {
                    Some(i) => *i,
                    None => {
                        let q = self.parte(raiz, &nombre, &ventanas, &hijos);
                        let g = grupos.get_mut(&clave).unwrap();
                        let i = g.partes.iter().position(|o| o.clave == q.clave).unwrap_or_else(|| {
                            g.partes.push(Grupo { cpu: g.cpu.map(|_| 0.), ..q });
                            g.partes.len() - 1
                        });
                        cual_parte.insert(raiz, i);
                        i
                    }
                });
            }
            let u = Arc::new(self.antes[&pid].clone());
            let suyas = ventanas.get(&pid).cloned().unwrap_or_default();
            let g = grupos.get_mut(&clave).unwrap();
            if g.imagen.is_empty() {
                g.imagen = imagen;
            }
            let sumar = |g: &mut Grupo| {
                g.son.push(u.clone());
                g.ventanas.extend(&suyas);
                g.mb += mb;
                if let (Some(c), Some(s)) = (&mut g.cpu, segundos) {
                    *c += paso as f64 / (s * 1e5 * self.nucleos);
                }
            };
            sumar(g);
            if let Some(i) = parte {
                sumar(&mut g.partes[i]);
            }
        }
        let mut v: Vec<Grupo> = grupos.into_values().collect();
        for g in v.iter_mut().filter(|g| !g.partes.is_empty()) {
            g.partes.sort_by(|a, b| b.mb.total_cmp(&a.mb));
            let h = g.partes[0].hilo.clone();
            if !h.is_empty() && g.partes.iter().all(|p| p.hilo == h) {
                g.de = self.titulo(&h).0; // todo es del mismo: se ve sin desplegarlo
                g.hilo = h;
            }
        }
        v.sort_by(|a, b| b.mb.total_cmp(&a.mb));
        v
    }

    /// El que lo abrió, si sigue ahí. Windows reusa los números: uno más nuevo que él no puede ser.
    fn de_quien(&self, u: &Uno) -> Option<u32> {
        let p = self.antes.get(&u.padre)?;
        (p.nace <= u.nace && p.pid != u.pid).then_some(p.pid)
    }

    /// Dónde está el programa, también si corre con otros permisos.
    fn ruta(&self, pid: u32) -> String {
        #[repr(C)]
        struct Pregunta {
            pid: usize,
            nombre: UNICODE_STRING,
        }
        let mut b = [0u16; 1024];
        let mut q = Pregunta { pid: pid as usize, nombre: UNICODE_STRING { Length: 0, MaximumLength: 2046, Buffer: PWSTR(b.as_mut_ptr()) } };
        let mut n = 0;
        if unsafe { NtQuerySystemInformation(88, &mut q as *mut _ as _, size_of::<Pregunta>() as u32, &mut n) } != 0 || q.nombre.Buffer.is_null() {
            return String::new(); // los de adentro de Windows no salen de un archivo
        }
        let s = String::from_utf16_lossy(&b[..q.nombre.Length as usize / 2]);
        let baja = s.to_lowercase();
        for (de, a) in &self.unidades {
            if baja.starts_with(de) && s.is_char_boundary(de.len() - 1) {
                return format!("{a}{}", &s[de.len() - 1..]);
            }
        }
        s
    }

    /// Cómo se llama y de dónde sale su ícono. Las piezas de Windows van todas juntas.
    fn programa(&mut self, pid: u32) -> (String, String) {
        let ruta = self.antes[&pid].ruta.clone();
        if let Some(q) = self.programas.get(&ruta) {
            return q.clone();
        }
        let baja = ruta.to_lowercase();
        let n = if baja.contains("\\windows defender\\") {
            "Antivirus".into()
        } else if baja.ends_with("\\powershell.exe") {
            "PowerShell".into()
        } else if !ruta.contains('\\') || baja.starts_with(&self.windows) {
            "Windows".into()
        } else if ruta.contains("\\Git\\") {
            "Git".into()
        } else {
            let n = producto(&ruta);
            let n = if n.contains("Windows®") { "Windows".into() } else { n.replace(" (Beta)", "").replace(".Root", "").trim().to_string() };
            if n.is_empty() { sin_extension(&ruta).into() } else { n }
        };
        let img = if n == "Windows" || n == "Antivirus" {
            String::new()
        } else if tiene_icono(&ruta) {
            ruta.clone()
        } else if ruta.contains("\\WindowsApps\\") {
            // Las de la Store no traen el ícono en el programa.
            Some(id_de_programa(pid)).filter(|i| !i.is_empty()).map_or(String::new(), |i| format!("shell:AppsFolder\\{i}"))
        } else {
            String::new()
        };
        self.programas.insert(ruta, (n.clone(), img.clone()));
        (n, img)
    }

    // --- qué es cada parte ---

    /// El hilo si es un agente; si no, el script, la ventana o el programa a secas. Las que son lo mismo del mismo hilo van en un renglón.
    fn parte(&mut self, pid: u32, programa: &str, ventanas: &HashMap<u32, Vec<isize>>, hijos: &HashMap<u32, Vec<u32>>) -> Grupo {
        let hilo = self.de_hilo(pid);
        let (de, proyecto) = self.titulo(&hilo);
        let mut g = Grupo { hilo, de, ..Default::default() };
        let v = ventanas.get(&pid).and_then(|v| v.first().copied());
        let exe = self.antes[&pid].exe.clone();
        if exe == "claude.exe" && !g.de.is_empty() {
            g.nombre = std::mem::replace(&mut g.de, proyecto); // hay hilos que se llaman igual en dos proyectos
            g.clave = "agente".into();
        } else {
            g.nombre = self.que(pid, hijos, 0);
            g.clave = g.nombre.clone();
            if g.nombre.is_empty() {
                match v {
                    None => {
                        g.nombre = sin_extension(&exe).into();
                        g.clave = g.nombre.clone();
                    }
                    Some(v) => {
                        g.clave = pid.to_string();
                        g.nombre = titulo(HWND(v as _)).replace(&format!(" - {programa}"), "").replace(&format!(" — {programa}"), "");
                    }
                }
            } else if g.nombre == DE_AGENTES && v.is_some() {
                g.nombre = "Tuyo y de los agentes".into();
            }
        }
        g.clave = format!("{}|{}", g.clave, g.hilo);
        g
    }

    /// T3 se lo deja dicho a cada agente que abre y de ahí lo hereda todo lo que cuelga de él, también lo que quedó huérfano.
    fn de_hilo(&mut self, pid: u32) -> String {
        if !t3::hay() {
            return String::new();
        }
        if let Some(h) = &self.antes[&pid].hilo {
            return h.clone();
        }
        let p = self.de_quien(&self.antes[&pid]).filter(|p| !self.antes[p].exe.starts_with("T3 Code"));
        let h = match p {
            Some(p) => self.de_hilo(p),
            None => de_entorno(pid, "T3CODE_THREAD_ID"),
        };
        self.antes.get_mut(&pid).unwrap().hilo = Some(h.clone());
        h
    }

    /// Cómo se llama un hilo y de qué proyecto es.
    fn titulo(&mut self, hilo: &str) -> (String, String) {
        if hilo.is_empty() {
            return Default::default();
        }
        if let Some(t) = self.titulos.get(hilo) {
            return t.clone();
        }
        let t = t3::nombre_de(hilo);
        self.titulos.insert(hilo.into(), t.clone());
        t
    }

    /// Una consola a la que le pasaron una orden suelta es lo que está corriendo adentro.
    fn que(&mut self, pid: u32, hijos: &HashMap<u32, Vec<u32>>, hondo: u32) -> String {
        let u = self.antes.get_mut(&pid).unwrap();
        if u.nombre.is_none() {
            nombrar(u);
        }
        let n = u.nombre.clone().unwrap();
        if !n.is_empty() || hondo > 8 || !CONSOLAS.contains(&u.exe.to_lowercase().as_str()) {
            return n;
        }
        hijos.get(&pid).into_iter().flatten().find_map(|h| Some(self.que(*h, hijos, hondo + 1)).filter(|x| !x.is_empty())).unwrap_or_default()
    }
}

/// El último script de la línea con la que se abrió (los anteriores son el que lo lanza) o, si no hay, la obra: el video, la foto, el documento.
fn nombrar(u: &mut Uno) {
    u.nombre = Some(String::new());
    let l = linea(u.pid);
    let p: Vec<String> = piezas(&l).skip(1).map(|x| x.replace('"', "")).collect();
    let exe = u.exe.to_lowercase();
    if exe == "chrome.exe" || exe == "msedge.exe" {
        let d = p.iter().find_map(|x| x.strip_prefix("--user-data-dir="));
        u.nombre = Some(match d {
            Some(d) => {
                let s: Vec<&str> = d.split(['/', '\\']).filter(|x| !x.is_empty()).collect();
                s[s.len().saturating_sub(2)..].join(" ")
            }
            None if crate::agentes::hay() && crate::agentes::de_google(&ruta(u.pid)) => DE_AGENTES.into(),
            None => String::new(),
        });
        return;
    }
    let suelta = |x: &String| ["-c", "-lc", "/c", "-command"].contains(&x.to_lowercase().as_str());
    if CONSOLAS.contains(&exe.as_str()) && p.iter().any(suelta) {
        return;
    }
    let Some(a) = p.iter().rfind(|x| es_archivo(x, SCRIPTS)).or_else(|| p.iter().rfind(|x| es_archivo(x, OBRAS))) else { return };
    u.archivo = a.replace('/', "\\");
    // De una herramienta de node, cuál es.
    let i = u.archivo.to_ascii_lowercase().rfind("node_modules\\");
    let q: Vec<&str> = u.archivo[i.map_or(0, |i| i + 13)..].split('\\').collect();
    u.nombre = Some(if i.is_none() || q.len() == 1 { q[q.len() - 1].into() } else if q[0].starts_with('@') { format!("{}/{}", q[0], q[1]) } else { q[0].into() });
}

/// Una línea de órdenes, en pedazos: lo que va entre comillas no se parte.
fn piezas(l: &str) -> impl Iterator<Item = &str> {
    let mut adentro = false;
    l.split(move |c: char| {
        adentro ^= c == '"';
        !adentro && c.is_whitespace()
    })
    .filter(|x| !x.is_empty())
}
/// Los scripts que nombra una línea de órdenes, sin nada más de ella.
pub fn scripts(l: &str) -> String {
    let p: Vec<String> = piezas(l).skip(1).map(|x| x.replace('"', "")).filter(|x| es_archivo(x, SCRIPTS)).collect();
    p.join(" ")
}
/// Un archivo a secas, no una opción ni un pedazo de programa.
fn es_archivo(s: &str, extensiones: &str) -> bool {
    let resto = if s.len() > 2 && s.as_bytes()[1] == b':' && s.as_bytes()[0].is_ascii_alphabetic() { &s[2..] } else { s };
    let Some((antes, e)) = resto.rsplit_once('.') else { return false };
    !s.starts_with('-') && !antes.is_empty() && !antes.contains([':', '*', '?', '<', '>', '|', ';', '&', '$', '(', ')', '{', '}', '=', ',', '\r', '\n']) && extensiones.split(' ').any(|x| e.eq_ignore_ascii_case(x))
}

fn sin_extension(r: &str) -> &str {
    let n = r.rsplit('\\').next().unwrap_or(r);
    n.rsplit_once('.').map_or(n, |x| x.0)
}
fn tiene_icono(r: &str) -> bool {
    let w = wide(r);
    unsafe { ExtractIconExW(pcw(&w), -1, None, None, 0) > 0 }
}
/// El nombre del producto, que el programa lleva escrito adentro.
pub fn producto(ruta: &str) -> String {
    let r = wide(ruta);
    unsafe {
        let n = GetFileVersionInfoSizeW(pcw(&r), None);
        let mut b = vec![0u8; n as usize];
        if n == 0 || GetFileVersionInfoW(pcw(&r), None, n, b.as_mut_ptr() as _).is_err() {
            return String::new();
        }
        let (mut p, mut k) = (std::ptr::null_mut(), 0);
        if !VerQueryValueW(b.as_ptr() as _, w!("\\VarFileInfo\\Translation"), &mut p, &mut k).as_bool() || k < 4 {
            return String::new();
        }
        let (idioma, letras) = (*(p as *const u16), *(p as *const u16).add(1));
        let q = wide(&format!("\\StringFileInfo\\{idioma:04x}{letras:04x}\\ProductName"));
        if !VerQueryValueW(b.as_ptr() as _, pcw(&q), &mut p, &mut k).as_bool() || k == 0 {
            return String::new();
        }
        de_wide(std::slice::from_raw_parts(p as *const u16, k as usize))
    }
}

/// Lo que se muestra al abrir su carpeta: su script; si es de un agente, donde está trabajando; si no, el programa.
pub fn donde(g: &Grupo) -> String {
    let Some(u) = g.son.iter().find(|u| !u.archivo.is_empty()).or(g.son.first()) else { return String::new() };
    let alli = if !u.archivo.is_empty() || !g.hilo.is_empty() { de_entorno(u.pid, "") } else { String::new() };
    let a = std::path::Path::new(&alli).join(&u.archivo);
    if !u.archivo.is_empty() && a.is_file() {
        return format!("/select,\"{}\"", a.display());
    }
    if !g.hilo.is_empty() && std::path::Path::new(&alli).is_dir() {
        return format!("\"{}\"", alli.trim_end_matches('\\'));
    }
    if std::path::Path::new(&u.ruta).is_file() { format!("/select,\"{}\"", u.ruta) } else { String::new() }
}

// --- terminarlos ---

struct Agarrado(HANDLE);
impl Drop for Agarrado {
    fn drop(&mut self) {
        _ = unsafe { CloseHandle(self.0) };
    }
}
/// Con permiso para terminarlo, y que sea el mismo que se vio en la lista.
fn agarrar(u: &Uno) -> Option<Agarrado> {
    unsafe {
        let h = Agarrado(OpenProcess(PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, false, u.pid).ok()?);
        let (mut nace, mut a, mut b, mut c) = Default::default();
        GetProcessTimes(h.0, &mut nace, &mut a, &mut b, &mut c).ok()?;
        ((nace.dwHighDateTime as i64) << 32 | nace.dwLowDateTime as i64 == u.nace).then_some(h)
    }
}
pub fn se_puede(g: &Grupo) -> bool {
    let yo = std::process::id();
    !g.de_windows() && g.son.iter().all(|u| u.pid != yo) && g.son.iter().any(|u| agarrar(u).is_some())
}
/// Todos los del renglón, primero el que abrió a los demás. Vuelve cuando ya no están: se llama aparte.
pub fn terminar(g: &Grupo) {
    let mut son: Vec<_> = g.son.iter().collect();
    son.sort_by_key(|u| u.nace);
    for u in son {
        if let Some(h) = agarrar(u) {
            unsafe {
                if TerminateProcess(h.0, 1).is_ok() {
                    WaitForSingleObject(h.0, 1000);
                }
            }
        }
    }
}

#[cfg(test)]
mod prueba {
    use super::*;
    #[test]
    fn pedazos_y_archivos() {
        let p: Vec<_> = piezas(r#""C:\Un lugar\python.exe" -u  "G:\con espacio\algo.py" --x="a b""#).collect();
        assert_eq!(p, [r#""C:\Un lugar\python.exe""#, "-u", r#""G:\con espacio\algo.py""#, r#"--x="a b""#]);
        assert!(es_archivo(r"G:\con espacio\algo.py", SCRIPTS) && es_archivo("x.MP4", OBRAS));
        assert!(!es_archivo("-x.py", SCRIPTS) && !es_archivo("import a;b.py", SCRIPTS) && !es_archivo(".py", SCRIPTS));
    }
}
