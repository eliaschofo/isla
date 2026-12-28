//! Lo que se puede encontrar: las apps, los hilos de T3, los archivos por su nombre y, para cuando no se escribió nada, lo que uno usa siempre:
//! sus apps, sus carpetas y lo último que abrió, bajó o capturó. Se lee aparte, antes de que haga falta.
use crate::config::config;
use crate::fecha;
use crate::sistema::*;
use crate::t3;
use crate::util::*;
use crate::ventanas::{App, TIENDA};
use std::collections::{HashMap, HashSet};
use std::fs::Metadata;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::*;
use windows::core::*;

/// Algo que se puede abrir, y cómo se lo muestra.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Hallazgo {
    pub que: String,
    pub donde: String,
    /// Una ruta que Windows sabe dibujar. Con «t3:», un proyecto; con «ver:», lo que el archivo tiene adentro.
    pub imagen: String,
    /// Qué es, como se lo guarda en la barra.
    pub renglon: String,
    /// Sólo de una app: su programa, vacío si no se sabe.
    pub exe: Option<String>,
    pub carpeta: bool,
    pub puntos: i32,
    pub abre: Abre,
}
#[derive(Clone, Default, Debug, PartialEq)]
pub enum Abre {
    /// Lo que dice su renglón.
    #[default]
    Eso,
    Ventana(isize),
    /// Una dirección de internet.
    Web(String),
    /// Esa carpeta, en el Explorador.
    Carpeta(String),
}

/// Todo lo que se leyó. Lo que no cambió viene igual.
#[derive(Clone, Default)]
pub struct Catalogo {
    /// Cada app: su nombre y cómo la llama Windows.
    pub apps: Vec<(String, String)>,
    /// Las de uno, en el orden en que quedaron: cómo la llama Windows y su programa. Las nuevas van al final, así ninguna se mueve.
    pub suyas: Vec<(String, String)>,
    pub hilos: Vec<Hallazgo>,
    pub carpetas: Vec<Hallazgo>,
    pub recientes: Vec<Hallazgo>,
}
impl Catalogo {
    /// Las de uno que siguen instaladas.
    pub fn sus_apps(&self) -> Vec<Hallazgo> {
        let nombres: HashMap<&str, &str> = self.apps.iter().map(|a| (a.1.as_str(), a.0.as_str())).collect();
        self.suyas.iter().filter_map(|(id, exe)| Some(Hallazgo { que: nombres.get(id.as_str())?.to_string(), imagen: format!("{TIENDA}{id}"), renglon: format!("{TIENDA}{id}"), exe: Some(exe.clone()), ..Default::default() })).collect()
    }
    /// La que se abre buscándola queda a mano, al final.
    pub fn sumar(&mut self, renglon: &str) {
        if let Some(id) = renglon.strip_prefix(TIENDA)
            && !self.suyas.is_empty()
            && !self.suyas.iter().any(|x| x.0 == id)
        {
            self.suyas.push((id.into(), String::new()));
            self.guardar();
            let id = id.to_string();
            aparte(move || {
                let exe = App::de(&format!("{TIENDA}{id}")).exe;
                avisar(move |i| {
                    if let Some(x) = i.l.catalogo.suyas.iter_mut().find(|x| x.0 == id) {
                        x.1 = exe;
                        i.l.catalogo.guardar();
                    }
                });
            });
        }
    }
    pub fn sacar(&mut self, renglon: &str) {
        self.suyas.retain(|x| Some(x.0.as_str()) != renglon.strip_prefix(TIENDA));
        self.guardar();
    }
    /// Va antes de esa otra o, sin otra, al final. Las que están en la barra no se ven, pero tienen su lugar: por eso se dice con cuál y no con cuántas.
    pub fn mudar(&mut self, renglon: &str, antes: Option<&str>) {
        mudar(&mut self.suyas, renglon, antes);
        self.guardar();
    }
    fn guardar(&self) {
        guardar("inicio.txt", self.suyas.iter().map(|(a, b)| format!("{a}\t{b}\r\n")).collect());
    }
}
fn mudar(v: &mut Vec<(String, String)>, renglon: &str, antes: Option<&str>) {
    let cual = |v: &[(String, String)], r: &str| v.iter().position(|x| Some(x.0.as_str()) == r.strip_prefix(TIENDA));
    let Some(k) = cual(v, renglon) else { return };
    let x = v.remove(k);
    v.insert(antes.and_then(|r| cual(v, r)).unwrap_or(v.len()), x);
}

/// Lee lo que pudo haber cambiado. Cada parte llega cuando está.
pub fn refrescar() {
    static CUANDO: AtomicU64 = AtomicU64::new(0);
    let (ya, era) = (ahora(), CUANDO.load(Ordering::Relaxed));
    if era != 0 && ya - era < 15000 || CUANDO.compare_exchange(era, ya, Ordering::Relaxed, Ordering::Relaxed).is_err() {
        return;
    }
    aparte(|| {
        static LEE: Mutex<Option<Lector>> = Mutex::new(None);
        if let Ok(mut l) = LEE.try_lock() {
            l.get_or_insert_with(|| Lector { apps: leer_pares("apps.txt"), cuando_apps: 0, cuando_archivos: 0, primera: true, destinos: HashMap::new(), tira: None }).leer();
        }
    });
}
struct Lector {
    apps: Vec<(String, String)>,
    cuando_apps: u64,
    cuando_archivos: u64,
    primera: bool,
    /// A dónde va cada atajo de los recientes que ya se leyó.
    destinos: HashMap<String, String>,
    /// De cuándo son los dibujos de los proyectos.
    tira: Option<SystemTime>,
}
impl Lector {
    fn leer(&mut self) {
        let hilos = t3::hilos();
        avisar(|i| {
            if let Some(h) = hilos {
                i.l.catalogo.hilos = h;
                i.pintar_inicio();
            }
        });
        let tira = std::fs::metadata(raiz().join("iconos.png")).and_then(|m| m.modified()).ok();
        if std::mem::replace(&mut self.tira, tira) != tira && !self.primera {
            avisar(|i| i.olvidar_dibujos("t3:"));
        }
        let ya = ahora();
        if self.cuando_apps == 0 || ya - self.cuando_apps > 3_600_000 {
            self.cuando_apps = ya;
            let v = de_windows();
            if !v.is_empty() && v != self.apps {
                guardar("apps.txt", v.iter().map(|(a, b)| format!("{a}\t{b}\r\n")).collect());
                self.apps = v;
            }
        }
        let suyas = std::mem::take(&mut self.primera).then(|| self.las_suyas());
        let apps = self.apps.clone();
        avisar(|i| {
            i.l.catalogo.apps = apps;
            if let Some(s) = suyas {
                i.l.catalogo.suyas = s;
            }
            i.pintar_inicio();
        });
        let recientes = self.recientes();
        avisar(|i| {
            i.l.catalogo.recientes = recientes;
            i.pintar_inicio();
        });
        let carpetas = carpetas();
        avisar(|i| {
            i.l.catalogo.carpetas = carpetas;
            i.pintar_inicio();
        });
        // El índice de los archivos sirve unas horas, también si la isla se prendió de nuevo.
        let hace = std::fs::metadata(datos("archivos.db")).ok().and_then(|m| m.modified().ok()?.elapsed().ok()).map_or(u64::MAX, |d| d.as_secs());
        if hace > 6 * 3600 && (self.cuando_archivos == 0 || ya - self.cuando_archivos > 3_600_000) {
            self.cuando_archivos = ya;
            hilo("índice", crate::indice::rehacer);
        }
    }

    fn las_suyas(&self) -> Vec<(String, String)> {
        if datos("inicio.txt").exists() {
            return leer_pares("inicio.txt");
        }
        let v: Vec<(String, String)> = usadas(&self.apps).into_iter().map(|id| (App::de(&format!("{TIENDA}{id}")).exe, id)).map(|(exe, id)| (id, exe)).collect();
        guardar("inicio.txt", v.iter().map(|(a, b)| format!("{a}\t{b}\r\n")).collect());
        v
    }

    /// Lo que abrió, bajó o capturó: fotos, videos, audios, documentos y zips.
    fn recientes(&mut self) -> Vec<Hallazgo> {
        let mut van: HashMap<String, i64> = HashMap::new();
        let mut sumar = |r: String, t: i64| {
            if FOTOS.contains(&tipo(&r).as_str()) || OTROS.contains(&tipo(&r).as_str()) {
                let x = van.entry(r).or_insert(t);
                *x = t.max(*x);
            }
        };
        let mut atajos: Vec<(PathBuf, i64)> = conocida(&FOLDERID_Recent).map(|c| archivos_de(&c)).unwrap_or_default().into_iter().filter(|(p, _)| tipo(&p.to_string_lossy()) == ".lnk").map(|(p, m)| (p, fecha::de_archivo(m.modified()))).collect();
        atajos.sort_by_key(|x| -x.1);
        let sabidos = std::mem::take(&mut self.destinos);
        let mut destinos = HashMap::new();
        for (p, t) in atajos.into_iter().take(150) {
            let clave = format!("{}{t}", p.display());
            let a = sabidos.get(&clave).cloned().unwrap_or_else(|| std::fs::read(&p).ok().and_then(|b| destino(&b)).unwrap_or_default());
            sumar(a.clone(), t);
            destinos.insert(clave, a);
        }
        self.destinos = destinos;
        for c in [&FOLDERID_Downloads, &FOLDERID_Screenshots] {
            for (p, m) in conocida(c).map(|c| archivos_de(&c)).unwrap_or_default() {
                sumar(p.to_string_lossy().into(), cuando(&m));
            }
        }
        // Lo que uno dijo que no aparezca acá, y lo que arman los programas.
        let fuera: Vec<String> = config("sin_mostrar").lista().iter().map(|x| x.texto().to_lowercase()).chain(["appdata".into(), "temp".into()]).collect();
        let mut v: Vec<(String, i64)> = van.into_iter().filter(|(r, _)| !Path::new(r).parent().is_some_and(|p| p.iter().any(|x| fuera.contains(&x.to_string_lossy().to_lowercase())))).collect();
        v.sort_by_key(|x| -x.1);
        v.into_iter().filter_map(|(r, _)| Some((std::fs::metadata(&r).ok().filter(|m| m.is_file())?, r))).take(36).map(|(m, r)| archivo(&r, &m, sintetico(&r), |_, suyo| suyo)).collect()
    }
}

fn leer_pares(nombre: &str) -> Vec<(String, String)> {
    std::fs::read_to_string(datos(nombre)).unwrap_or_default().trim_start_matches('\u{feff}').lines().filter(|l| !l.is_empty()).map(|l| l.split_once('\t').unwrap_or((l, ""))).map(|(a, b)| (a.into(), b.into())).collect()
}

// --- las apps ---

/// Las que Windows tiene en su menú, sin los manuales ni los desinstaladores.
fn de_windows() -> Vec<(String, String)> {
    let mut v = vec![];
    adentro_de("shell:AppsFolder", |c| {
        let (nombre, id) = (se_llama(c, SIGDN_NORMALDISPLAY), se_llama(c, SIGDN_PARENTRELATIVEPARSING));
        let (n, i) = (plano(&nombre), id.to_lowercase());
        let sobra = ["desinstalar", "uninstall", "manual", "readme", "leame", "release notes", "documentation"].iter().any(|x| n.contains(x)) || n.split(|c: char| !c.is_alphanumeric()).any(|p| p == "docs");
        if !(nombre.is_empty() || id.is_empty() || nombre.starts_with('.') || sobra || [".htm", ".html", ".txt", ".chm", ".pdf", ".url"].iter().any(|x| i.ends_with(x))) {
            v.push((nombre.replace('\t', " "), id));
        }
    });
    v
}

/// La primera vez, las que se abrieron en los últimos seis meses según Windows, de la más reciente a la más vieja.
fn usadas(apps: &[(String, String)]) -> Vec<String> {
    let mut hasta: HashMap<String, i64> = HashMap::new();
    let usos = r"Software\Microsoft\Windows\CurrentVersion\Explorer\UserAssist";
    for g in ramas(usos) {
        for (n, b) in valores(&format!(r"{usos}\{g}\Count")) {
            // Los guarda con el abecedario corrido trece lugares.
            let id: String = n.chars().map(|c| match c {
                'a'..='z' => ((c as u8 - b'a' + 13) % 26 + b'a') as char,
                'A'..='Z' => ((c as u8 - b'A' + 13) % 26 + b'A') as char,
                c => c,
            })
            .collect();
            if let Some(t) = b.get(60..68) {
                let t = i64::from_le_bytes(t.try_into().unwrap());
                let x = hasta.entry(id.to_lowercase()).or_default();
                *x = t.max(*x);
            }
        }
    }
    let desde = fecha::ya() - 182 * fecha::DIA;
    let mut v: Vec<(i64, String)> = apps.iter().filter(|a| ![".cmd", ".bat", ".msc", ".ps1"].iter().any(|x| a.1.to_lowercase().ends_with(x))).filter_map(|a| Some((*hasta.get(&a.1.to_lowercase())?, a.1.clone()))).filter(|x| fecha::de_windows(x.0) > desde).collect();
    v.sort_by_key(|x| -x.0);
    v.into_iter().map(|x| x.1).collect()
}
fn abrir_rama(r: &str) -> Option<HKEY> {
    let (r, mut k) = (wide(r), HKEY::default());
    unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, pcw(&r), None, KEY_READ, &mut k) }.is_ok().then_some(k)
}
fn ramas(r: &str) -> Vec<String> {
    let Some(k) = abrir_rama(r) else { return vec![] };
    let v = (0..).map_while(|i| {
        let (mut b, mut n) = ([0u16; 256], 256);
        unsafe { RegEnumKeyExW(k, i, Some(PWSTR(b.as_mut_ptr())), &mut n, None, None, None, None) }.is_ok().then(|| de_wide(&b))
    })
    .collect();
    _ = unsafe { RegCloseKey(k) };
    v
}
fn valores(r: &str) -> Vec<(String, Vec<u8>)> {
    let Some(k) = abrir_rama(r) else { return vec![] };
    let v = (0..).map_while(|i| {
        let (mut n, mut largo, mut b, mut m) = ([0u16; 1024], 1024, [0u8; 512], 512);
        let e = unsafe { RegEnumValueW(k, i, Some(PWSTR(n.as_mut_ptr())), &mut largo, None, None, Some(b.as_mut_ptr()), Some(&mut m)) };
        match e {
            ERROR_SUCCESS => Some((de_wide(&n), b[..m as usize].to_vec())),
            ERROR_NO_MORE_ITEMS => None,
            _ => Some((String::new(), vec![])), // uno que no entra no es de los que se buscan
        }
    })
    .collect();
    _ = unsafe { RegCloseKey(k) };
    v
}

// --- las carpetas ---

fn conocida(cual: &GUID) -> Option<PathBuf> {
    unsafe { SHGetKnownFolderPath(cual, KF_FLAG_DEFAULT, None) }.ok().map(prestado).filter(|s| !s.is_empty()).map(PathBuf::from)
}
/// Como se la dice, y no como está en el disco.
pub fn nombre_de_carpeta(r: &str) -> String {
    let r = r.trim_end_matches('\\');
    for (c, n) in [(&FOLDERID_Desktop, "Escritorio"), (&FOLDERID_Documents, "Documentos"), (&FOLDERID_Pictures, "Imágenes"), (&FOLDERID_Music, "Música"), (&FOLDERID_Videos, "Videos"), (&FOLDERID_Downloads, "Descargas")] {
        if conocida(c).is_some_and(|c| c.to_string_lossy().eq_ignore_ascii_case(r)) {
            return n.into();
        }
    }
    if let Some(n) = Path::new(r).file_name() {
        return n.to_string_lossy().into();
    }
    let (raiz, mut b) = (wide(&format!("{r}\\")), [0; 64]);
    _ = unsafe { GetVolumeInformationW(pcw(&raiz), Some(&mut b), None, None, None, None) };
    Some(de_wide(&b)).filter(|n| !n.is_empty()).unwrap_or_else(|| format!("Disco {}", r.chars().next().unwrap_or('?')))
}
fn carpeta(r: &str, dibujo: String) -> Hallazgo {
    Hallazgo { que: nombre_de_carpeta(r), imagen: dibujo, renglon: r.into(), carpeta: true, ..Default::default() }
}

/// Las que están fijas en el Explorador, las que más se usan y los discos. Una vacía no aparece.
fn carpetas() -> Vec<Hallazgo> {
    let mut v = vec![];
    adentro_de("shell:::{3936E9E4-D92C-4EEE-A85A-BC16D5EA0819}", |c| {
        let r = se_llama(c, SIGDN_FILESYSPATH);
        if !r.is_empty() && std::fs::read_dir(&r).is_ok_and(|d| d.flatten().any(|x| x.metadata().is_ok_and(|m| se_ve(&x.file_name().to_string_lossy(), &m)))) {
            v.push(carpeta(&r, r.clone()));
        }
    });
    let hay = unsafe { GetLogicalDrives() };
    for i in (0..26).filter(|i| hay & 1 << i != 0) {
        let r = format!("{}:\\", (b'A' + i) as char);
        let (w, mut total) = (wide(&r), 0);
        if unsafe { GetDiskFreeSpaceExW(pcw(&w), None, Some(&mut total), None) }.is_ok() && total > 1 << 30 {
            v.push(carpeta(&r, r.clone()));
        }
    }
    distintos(&mut v); // un disco también puede estar fijo
    v
}

const TOPE: usize = 120;
/// Primero las carpetas, en el orden del Explorador, y después los archivos, del más nuevo al más viejo. Nada si no se la puede leer.
pub fn de_adentro(r: &str) -> Option<Vec<Hallazgo>> {
    let (mut dirs, mut son): (Vec<(PathBuf, Metadata)>, Vec<(PathBuf, Metadata)>) = std::fs::read_dir(r).ok()?.flatten().filter_map(|x| Some((x.path(), x.metadata().ok()?))).filter(|(p, m)| se_ve(&nombre(p), m)).partition(|x| x.1.is_dir());
    dirs.sort_by(|a, b| {
        let (a, b) = (wide(&nombre(&a.0)), wide(&nombre(&b.0)));
        unsafe { StrCmpLogicalW(pcw(&a), pcw(&b)) }.cmp(&0)
    });
    son.sort_by_key(|x| -cuando(&x.1));
    let mut tipos: HashMap<String, String> = HashMap::new();
    let mut uno = |tipo: String, suyo: String| tipos.entry(tipo).or_insert(suyo).clone(); // un dibujo por tipo: no se lee cada archivo
    let mut v: Vec<Hallazgo> = dirs.iter().map(|(p, _)| p.to_string_lossy().to_string()).map(|p| carpeta(&p, uno(String::new(), p.clone()))).collect();
    v.extend(son.iter().map(|(p, m)| archivo(&p.to_string_lossy(), m, nombre(p), &mut uno)));
    if v.len() > TOPE {
        let mas = v.len() - TOPE;
        v.truncate(TOPE);
        v.push(Hallazgo { que: format!("y {mas} más"), abre: Abre::Carpeta(r.into()), ..Default::default() });
    }
    Some(v)
}

// --- los archivos ---

const FOTOS: [&str; 14] = [".jpg", ".jpeg", ".png", ".webp", ".gif", ".bmp", ".heic", ".tif", ".tiff", ".mp4", ".mov", ".mkv", ".webm", ".avi"];
const OTROS: [&str; 20] = [".pdf", ".doc", ".docx", ".xls", ".xlsx", ".csv", ".ppt", ".pptx", ".zip", ".rar", ".7z", ".mp3", ".wav", ".m4a", ".flac", ".ogg", ".opus", ".psd", ".ai", ".svg"];
const PROPIO: [&str; 4] = [".exe", ".lnk", ".url", ".ico"];

fn nombre(p: &Path) -> String {
    p.file_name().unwrap_or_default().to_string_lossy().into()
}
/// Su terminación, con el punto y en minúsculas.
pub fn tipo(r: &str) -> String {
    r.rsplit(['\\', '/']).next().and_then(|n| n.rfind('.').map(|i| n[i..].to_lowercase())).unwrap_or_default()
}
fn se_ve(nombre: &str, m: &Metadata) -> bool {
    m.file_attributes() & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM).0 == 0 && !nombre.starts_with(['.', '~'])
}
/// Uno bajado puede traer la fecha de donde vino: vale la más nueva de las dos.
fn cuando(m: &Metadata) -> i64 {
    fecha::de_archivo(m.created()).max(fecha::de_archivo(m.modified()))
}
fn archivos_de(c: &Path) -> Vec<(PathBuf, Metadata)> {
    std::fs::read_dir(c).map(|d| d.flatten().filter_map(|x| Some((x.path(), x.metadata().ok()?))).filter(|(p, m)| m.is_file() && se_ve(&nombre(p), m)).collect()).unwrap_or_default()
}
fn archivo(r: &str, m: &Metadata, que: String, mut uno: impl FnMut(String, String) -> String) -> Hallazgo {
    let t = tipo(r);
    // En la nube, o en un disco que duerme: verlo por adentro sería ir a buscarlo.
    let lejos = m.file_attributes() & (FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS | FILE_ATTRIBUTE_RECALL_ON_OPEN).0 != 0 || config("discos_que_duermen").lista().iter().any(|d| r.starts_with(d.texto()));
    let imagen = if FOTOS.contains(&t.as_str()) && !lejos {
        format!("ver:{r}")
    } else if PROPIO.contains(&t.as_str()) {
        r.into()
    } else {
        uno(t, r.into())
    };
    Hallazgo { que, imagen, renglon: r.into(), ..Default::default() }
}

/// A dónde va un atajo, leído del archivo: son ciento cincuenta y preguntárselo a Windows tarda mucho más. Nada si no es a un archivo.
fn destino(b: &[u8]) -> Option<String> {
    let n16 = |i: usize| Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?) as usize);
    let n32 = |i: usize| Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize);
    let como = *b.get(0x14)?;
    if como & 2 == 0 {
        return None;
    }
    let i = 0x4C + if como & 1 != 0 { 2 + n16(0x4C)? } else { 0 };
    if b.get(i + 8)? & 1 == 0 {
        return None;
    }
    let ancho = n32(i + 4)? >= 0x24; // con letras de más, viene escrito también en Unicode
    let en = |x: usize| {
        let de = i + n32(i + x)?;
        Some(if ancho {
            de_wide(&b.get(de..)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>())
        } else {
            b.get(de..)?.iter().take_while(|c| **c != 0).map(|c| *c as char).collect()
        })
    };
    Some(en(if ancho { 0x1C } else { 0x10 })? + &en(if ancho { 0x20 } else { 0x18 })?)
}

/// Lo que lo distingue: sin la terminación, que ya la dice el dibujo, y de una captura, una foto de WhatsApp o una del celular, cuándo fue.
pub fn sintetico(r: &str) -> String {
    let n = Path::new(r).file_stem().unwrap_or_default().to_string_lossy().to_string();
    let va = || {
        let (que, resto) = ["Captura de pantalla", "Screenshot", "WhatsApp Image", "WhatsApp Video", "IMG", "VID", "PXL"].iter().find_map(|q| Some((*q, n.strip_prefix(q)?))).unwrap_or(("", &n));
        let mut s = resto.trim_start_matches([' ', '_', '-']);
        let cifras = |s: &mut &str, k: usize| {
            let x = s.get(..k)?.parse::<i64>().ok().filter(|_| s.as_bytes()[..k].iter().all(u8::is_ascii_digit))?;
            *s = &s[k..];
            Some(x)
        };
        let a = cifras(&mut s, 4).filter(|a| (2000..2100).contains(a))?;
        s = s.strip_prefix('-').unwrap_or(s);
        let m = cifras(&mut s, 2).filter(|m| (1..=12).contains(m))?;
        s = s.strip_prefix('-').unwrap_or(s);
        let d = cifras(&mut s, 2).filter(|d| (1..=31).contains(d))?;
        let sin = s.trim_start_matches(|c: char| !c.is_ascii_digit());
        if sin.len() == s.len() {
            return None;
        }
        s = sin;
        let h = cifras(&mut s, 2).filter(|h| *h < 24)?;
        s = s.strip_prefix(['.', '-', ':']).unwrap_or(s);
        let min = cifras(&mut s, 2).filter(|m| *m < 60)?;
        let k = fecha::dia(a, m, d);
        let es = match que {
            "WhatsApp Image" | "WhatsApp Video" => "WhatsApp",
            "Captura de pantalla" | "Screenshot" => "Captura",
            _ if [".mp4", ".mov"].contains(&tipo(r).as_str()) => "Video",
            _ => "Foto",
        };
        Some(format!("{es}{} {h}:{min:02}", if k == fecha::hoy() { String::new() } else { format!(" del {}", fecha::corta(k)) }))
    };
    va().unwrap_or(n)
}

// --- buscar ---

/// Sin tildes ni mayúsculas.
pub fn plano(s: &str) -> String {
    let base = |c: char| match c {
        'á' | 'à' | 'ä' | 'â' | 'ã' | 'å' | 'ā' | 'ă' | 'ą' => 'a',
        'é' | 'è' | 'ë' | 'ê' | 'ē' | 'ę' | 'ě' => 'e',
        'í' | 'ì' | 'ï' | 'î' | 'ī' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' | 'õ' | 'ō' | 'ő' => 'o',
        'ú' | 'ù' | 'ü' | 'û' | 'ū' | 'ů' | 'ű' => 'u',
        'ý' | 'ÿ' => 'y',
        'ñ' | 'ń' | 'ň' => 'n',
        'ç' | 'ć' | 'č' => 'c',
        'š' | 'ś' | 'ş' => 's',
        'ž' | 'ź' | 'ż' => 'z',
        c => c,
    };
    s.chars().flat_map(char::to_lowercase).filter(|c| !('\u{300}'..='\u{36F}').contains(c)).map(base).collect()
}
pub fn palabras(s: &str) -> Vec<String> {
    plano(s).split_whitespace().map(String::from).collect()
}

/// Cero si falta alguna palabra. Vale más si el nombre empieza así y cuanto más corto es.
pub fn parecido(nombre: &str, palabras: &[String]) -> i32 {
    let n = plano(nombre);
    let mut p = 0;
    for w in palabras {
        let Some(i) = n.find(w.as_str()) else { return 0 };
        let entera = n.match_indices(w.as_str()).any(|(j, _)| !n[..j].chars().next_back().is_some_and(char::is_alphanumeric));
        p += if i == 0 { 60 } else if entera { 45 } else { 18 };
    }
    (p / palabras.len().max(1) as i32 + if n == palabras.join(" ") { 30 } else { 0 } - (n.chars().count() as i32 / 8).min(12)).max(1)
}

/// Los archivos cuyo nombre tiene todas las palabras, de los tocados hace menos a los más viejos.
pub fn archivos(palabras: &[String]) -> Vec<Hallazgo> {
    let donde = vec!["plano like ? escape '|'"; palabras.len()].join(" and ");
    let con: Vec<String> = palabras.iter().map(|p| format!("%{}%", p.replace('|', "||").replace('%', "|%").replace('_', "|_"))).collect();
    let con: Vec<&str> = con.iter().map(String::as_str).collect();
    let filas = consultar(&datos("archivos.db").to_string_lossy(), &format!("select nombre, carpeta from archivos where {donde} order by tocado desc limit 12"), &con).unwrap_or_default();
    let casa = std::env::var("USERPROFILE").unwrap_or_default();
    filas.into_iter().map(|f| {
        let r = Path::new(&f[1]).join(&f[0]).to_string_lossy().to_string();
        let corta = f[1].strip_prefix(&casa).unwrap_or(&f[1]).trim_matches('\\');
        let ultima = corta.rsplit('\\').next().unwrap_or("");
        Hallazgo { puntos: parecido(&f[0], palabras) - 12, donde: if ultima.is_empty() { corta } else { ultima }.into(), que: f[0].clone(), imagen: r.clone(), renglon: r, ..Default::default() }
    })
    .collect()
}

/// Una dirección de internet, como se la escribe a mano: «sitio.com», «https://sitio.com/algo».
pub fn direccion(s: &str) -> Option<String> {
    let (con, resto) = match s.split_once("://") {
        Some((p, r)) if ["http", "https"].contains(&p.to_lowercase().as_str()) => (true, r),
        Some(_) => return None,
        None => (false, s),
    };
    let casa = resto.split('/').next()?;
    let (casa, puerto) = casa.split_once(':').unwrap_or((casa, "1"));
    let partes: Vec<&str> = casa.split('.').collect();
    let bien = !s.contains(char::is_whitespace) && partes.len() > 1 && partes.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_')) && puerto.parse::<u16>().is_ok();
    let fin = partes.last()?;
    (bien && fin.len() > 1 && fin.chars().all(|c| c.is_ascii_alphabetic())).then(|| if con { s.into() } else { format!("https://{s}") })
}

/// Un programita suelto no se corre de un toque: se lo muestra donde está.
pub fn programita(r: &str) -> bool {
    r.as_bytes().get(1) == Some(&b':') && [".cmd", ".bat", ".com", ".scr", ".vbs", ".vbe", ".js", ".jse", ".wsf", ".hta", ".msc", ".reg"].contains(&tipo(r).as_str())
}

/// Sin repetir y en orden.
pub fn distintos(v: &mut Vec<Hallazgo>) {
    let mut hay = HashSet::new();
    v.retain(|h| hay.insert((h.renglon.clone(), h.que.clone())));
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn se_parece() {
        let p = palabras("Qué  música");
        assert_eq!(p, ["que", "musica"]);
        assert!(parecido("Música que suena", &p) > parecido("Lo que hay de musicales", &p));
        assert_eq!(parecido("Otra cosa", &p), 0);
        assert!(parecido("fire", &palabras("fire")) > parecido("Firefox", &palabras("fire")));
    }
    #[test]
    fn cambiar_de_lugar() {
        let queda = |que: &str, antes: Option<&str>| {
            let mut v: Vec<(String, String)> = "a b c d".split(' ').map(|x| (x.into(), format!("{x}.exe"))).collect();
            mudar(&mut v, &format!("{TIENDA}{que}"), antes.map(|x| format!("{TIENDA}{x}")).as_deref());
            assert!(v.iter().all(|x| x.1 == format!("{}.exe", x.0)));
            v.into_iter().map(|x| x.0).collect::<String>()
        };
        assert_eq!([queda("d", Some("b")), queda("a", Some("d")), queda("b", None), queda("x", Some("a"))], ["adbc", "bcad", "acdb", "abcd"]);
    }
    #[test]
    fn direcciones() {
        assert_eq!(direccion("ejemplo.com/algo?x=1").as_deref(), Some("https://ejemplo.com/algo?x=1"));
        assert_eq!(direccion("http://un-sitio.com.ar:8080").as_deref(), Some("http://un-sitio.com.ar:8080"));
        for x in ["hola", "hola mundo.com", "3.5", "archivo.", "ftp://a.com"] {
            assert_eq!(direccion(x), None, "{x}");
        }
    }
    #[test]
    fn nombres_de_fotos() {
        let k = fecha::partes(fecha::hoy());
        assert_eq!(sintetico(&format!(r"C:\a\Captura de pantalla {:04}-{:02}-{:02} 091530.png", k.0, k.1, k.2)), "Captura 9:15");
        assert_eq!(sintetico(r"C:\a\WhatsApp Image 2025-02-07 at 21.05.33.jpeg"), "WhatsApp del 7/2 21:05");
        assert_eq!(sintetico(r"C:\a\PXL_20250207_210533123.mp4"), "Video del 7/2 21:05");
        assert_eq!(sintetico(r"C:\a\20250207_210533.jpg"), "Foto del 7/2 21:05");
        for x in ["informe 2025", "20259907_210533", "2025-02-07", "IMG_nuevo"] {
            assert_eq!(sintetico(&format!(r"C:\a\{x}.jpg")), x);
        }
    }
}
