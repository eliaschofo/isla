//! Las apps: cuáles están fijas, qué ventanas tiene abiertas cada una, y la barra de Windows, que sigue viva atrás.
use crate::agentes;
use crate::config::config;
use crate::lienzo::Foto;
use crate::procesos;
use crate::sistema::*;
use crate::util::*;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use windows::Win32::Foundation::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

pub const TIENDA: &str = r"shell:AppsFolder\";

/// Un ícono de la barra: una app o, si se la dejó fija, una carpeta, un archivo, un hilo o un sitio.
#[derive(Clone, Default)]
pub struct App {
    pub id: u64,
    /// Cómo la llama Windows, o su ruta.
    pub clave: String,
    /// Su programa, si se sabe.
    pub exe: String,
    pub nombre: String,
    pub abrir: String,
    pub imagen: String,
    /// Cómo se guarda.
    pub renglon: String,
    pub fija: bool,
    pub titila: bool,
    pub carpeta: bool,
    /// Ya se fue a buscar el ícono, haya o no.
    pub cargado: bool,
    pub icono: Option<Arc<Foto>>,
    /// De la más reciente a la más vieja.
    pub ventanas: Vec<isize>,
}
impl App {
    /// Abrirla de nuevo da otra ventana. En las demás sólo trae la que ya está.
    pub fn varias(&self) -> bool {
        ["firefox.exe", "zen.exe", "chrome.exe", "msedge.exe", "explorer.exe", "code.exe"].iter().any(|x| self.exe.ends_with(&format!("\\{x}")))
    }
    pub fn misma(&self, b: &App) -> bool {
        self.clave == b.clave || !self.exe.is_empty() && self.exe == b.exe
    }

    /// De un renglón guardado, o de lo que se trae arrastrando: qué abre y, si se los quiere otros, su nombre y su dibujo.
    pub fn de(renglon: &str) -> App {
        let p: Vec<&str> = renglon.split('\t').collect();
        let l = p[0];
        let mut a = App { id: numero(), abrir: l.into(), imagen: p.get(2).unwrap_or(&l).to_string(), renglon: renglon.into(), clave: l.to_lowercase(), nombre: p.get(1).unwrap_or(&"").to_string(), ..Default::default() };
        if l.contains("://") {
            return a;
        }
        if Path::new(l).is_dir() {
            a.carpeta = true;
            a.nombre = nombre_de_carpeta(l);
            return a;
        }
        let de_tienda = l.strip_prefix(TIENDA);
        let atajo = l.to_lowercase().ends_with(".lnk");
        if a.nombre.is_empty() {
            a.nombre = if de_tienda.is_some() { nombre_de(l) } else { Path::new(l).file_stem().unwrap_or_default().to_string_lossy().into() };
        }
        let id = de_tienda.map(String::from).unwrap_or_else(|| if atajo { id_de(l) } else { String::new() });
        if !id.is_empty() {
            a.clave = id.to_lowercase();
        }
        let exe = if id == "Microsoft.Windows.Explorer" {
            format!(r"{}\explorer.exe", std::env::var("SystemRoot").unwrap_or_default())
        } else if de_tienda.is_none() && !atajo {
            l.into()
        } else if ordenes_de(l).is_empty() {
            destino_de(l)
        } else {
            String::new() // un atajo con órdenes propias no es ese programa: no junta sus ventanas
        };
        if exe.to_lowercase().ends_with(".exe") && Path::new(&exe).exists() {
            a.exe = exe.to_lowercase();
        }
        a
    }
}
/// La raíz de un disco no tiene nombre: va la letra.
pub fn nombre_de_carpeta(c: &str) -> String {
    Path::new(c).file_name().map_or_else(|| format!("Disco {}", c.chars().next().unwrap_or('?')), |n| n.to_string_lossy().into())
}
pub fn numero() -> u64 {
    static N: AtomicU64 = AtomicU64::new(1);
    N.fetch_add(1, Ordering::Relaxed)
}
fn esta(r: &str) -> bool {
    r.starts_with(TIENDA) || r.contains("://") || Path::new(r).exists()
}

/// Las que uno tenía fijas en la barra de Windows. Las de la tienda no dejan atajo: ésas se arrastran.
fn de_la_de_windows() -> String {
    let c = Path::new(&std::env::var_os("APPDATA").unwrap_or_default()).join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar");
    let mut v: Vec<String> = std::fs::read_dir(c).into_iter().flatten().flatten().map(|f| f.path().to_string_lossy().into()).filter(|r: &String| r.to_lowercase().ends_with(".lnk")).collect();
    v.sort();
    v.join("\n")
}
/// Las que quedaron fijas la última vez, y los renglones de las que están en un disco que hoy no está: no se ven, pero siguen guardadas.
pub fn leer_fijas() -> (Vec<App>, Vec<String>) {
    let (hay, faltan): (Vec<String>, Vec<String>) = std::fs::read_to_string(datos("fijas.txt")).unwrap_or_else(|_| de_la_de_windows()).trim_start_matches('\u{feff}').lines().filter(|l| !l.trim().is_empty()).map(String::from).partition(|l| esta(l.split('\t').next().unwrap()));
    (hay.iter().map(|l| App { fija: true, ..App::de(l) }).collect(), faltan)
}

/// Lo que se sabe de una ventana de las que van en la barra.
pub struct Una {
    h: isize,
    ruta: String,
    /// El nombre que Windows le da a su programa, y el que se puso la ventana, que manda.
    id: String,
    suyo: String,
    nombre: String,
    /// Un sitio que el navegador abrió solo en su ventana, como si fuera una app.
    sitio: bool,
}
/// La ventana dice qué es: un sitio lleva su dirección en el medio («chrome.ar.sitio/pagina.userdata.perfil») o el código de la app. Lo demás es el navegador.
fn de_sitio(ruta: &str, suyo: &str) -> bool {
    [r"\chrome.exe", r"\msedge.exe"].iter().any(|n| ruta.ends_with(n)) && (suyo.contains('/') || suyo.contains("._crx_"))
}
#[derive(Clone)]
struct Programa {
    ruta: String,
    id: String,
    /// El que lleva escrito adentro: «chrome.exe» puede ser Chrome o Helium.
    nombre: String,
    /// Un navegador manejado por un programa no es de nadie.
    automatico: bool,
}

/// Todas las ventanas de este momento. Pregunta de a una y puede tardar, así que corre aparte.
fn mirar_todas() -> Vec<Una> {
    static PROGRAMAS: Mutex<Option<HashMap<u32, Programa>>> = Mutex::new(None);
    let mut sabidos = PROGRAMAS.lock().unwrap();
    let antes = sabidos.take().unwrap_or_default();
    let mut ahora = HashMap::new();
    let mut v = vec![];
    cada_ventana(|h| {
        if !de_barra(h) {
            return true;
        }
        let pid = pid(h);
        let p = ahora.entry(pid).or_insert_with(|| {
            antes.get(&pid).cloned().unwrap_or_else(|| {
                let r = ruta(pid);
                let nombre = Some(procesos::producto(&r)).filter(|n| !n.is_empty() && !n.contains("Windows®")).unwrap_or_else(|| Path::new(&r).file_stem().unwrap_or_default().to_string_lossy().into());
                Programa { id: id_de_programa(pid), nombre, automatico: r.to_lowercase().ends_with("chrome.exe") && linea(pid).contains("--remote-debugging-"), ruta: r }
            })
        });
        if p.ruta.is_empty() || p.automatico {
            return true;
        }
        let (suyo, ruta) = (id_de_app(h), p.ruta.to_lowercase());
        let id = if ruta.ends_with("applicationframehost.exe") { suyo.clone() } else { p.id.clone() };
        let suyo = suyo.to_lowercase();
        let sitio = de_sitio(&ruta, &suyo);
        let nombre = if id.is_empty() && !sitio { p.nombre.clone() } else { titulo(h) };
        v.push(Una { h: h.0 as isize, ruta: p.ruta.clone(), id, suyo, nombre, sitio });
        true
    });
    *sabidos = Some(ahora);
    v
}

/// El escritorio de Windows, y lo que uno tenga puesto de fondo: `escritorios` en config.json, por la clase de su ventana.
fn es_fondo(clase: &str) -> bool {
    ["Progman", "WorkerW"].contains(&clase) || config("escritorios").lista().iter().any(|x| x.texto() == clase)
}
const DE_WINDOWS: [&str; 4] = ["Shell_TrayWnd", "Shell_SecondaryTrayWnd", "Windows.UI.Core.CoreWindow", "XamlExplorerHostIslandWindow"];
/// Las que un usuario llamaría «una ventana»: ni ayudas, ni diálogos de otra, ni lo de Windows.
fn de_barra(h: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(h).as_bool() {
            return false;
        }
        let ex = WINDOW_EX_STYLE(GetWindowLongPtrW(h, GWL_EXSTYLE) as u32);
        if !ex.contains(WS_EX_APPWINDOW) && ((ex & (WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW)).0 != 0 || GetWindow(h, GW_OWNER).is_ok()) {
            return false;
        }
        let c = clase(h);
        !DE_WINDOWS.contains(&c.as_str()) && !es_fondo(&c) && !tapada(h) && !titulo(h).is_empty()
    }
}
/// Las mismas, por proceso.
pub fn de_cada_uno() -> HashMap<u32, Vec<isize>> {
    let mut m: HashMap<u32, Vec<isize>> = HashMap::new();
    cada_ventana(|h| {
        if de_barra(h) {
            m.entry(pid(h)).or_default().push(h.0 as isize);
        }
        true
    });
    m
}

#[derive(Default)]
pub struct Ventanas {
    pub apps: Vec<App>,
    /// Las fijas que hoy no están, y si ya se leyó cuáles eran.
    faltan: Vec<String>,
    leidas: bool,
    /// Las que abrió la isla para que uno haga algo.
    pub propias: HashSet<isize>,
    titilan: HashSet<isize>,
}

/// Que se vuelvan a mirar todas. Si ya se están mirando, se miran otra vez al terminar.
pub fn refrescar() {
    static MIRA: AtomicBool = AtomicBool::new(false);
    static OTRA: AtomicBool = AtomicBool::new(false);
    if MIRA.swap(true, Ordering::AcqRel) {
        OTRA.store(true, Ordering::Release);
        return;
    }
    aparte(|| {
        loop {
            OTRA.store(false, Ordering::Release);
            let v = mirar_todas();
            avisar(|i| i.ventanas_de_ahora(v));
            if !OTRA.load(Ordering::Acquire) {
                break;
            }
        }
        MIRA.store(false, Ordering::Release);
    });
}

impl Ventanas {
    pub fn nuevas(fijas: Vec<App>, faltan: Vec<String>) -> Ventanas {
        let v = Ventanas { apps: fijas, faltan, leidas: true, ..Default::default() };
        v.apps.iter().for_each(|a| vestir(a, 0));
        v
    }
    pub fn app(&self, id: u64) -> Option<&App> {
        self.apps.iter().find(|a| a.id == id)
    }
    pub fn de_ventana(&self, h: isize) -> Option<&App> {
        self.apps.iter().find(|a| a.ventanas.contains(&h))
    }

    pub fn actualizar(&mut self, v: Vec<Una>) {
        for a in &mut self.apps {
            a.ventanas.clear();
            a.titila = false;
        }
        for u in v {
            let ruta = u.ruta.to_lowercase();
            let clave = if u.sitio { u.suyo.split('/').next().unwrap().to_string() } else if u.id.is_empty() { ruta.clone() } else { u.id.to_lowercase() };
            let n = self.apps.iter().position(|a| !u.suyo.is_empty() && a.clave == u.suyo).or_else(|| self.apps.iter().position(|a| a.clave == clave || !u.sitio && a.exe == ruta));
            let n = n.unwrap_or_else(|| {
                // Un sitio no se sabe abrir de nuevo desde acá: está mientras está su ventana, con el dibujo que ella trae.
                let que = if u.sitio { String::new() } else if u.id.is_empty() { u.ruta.clone() } else { format!("{TIENDA}{}", u.id) };
                let a = App { id: numero(), clave, exe: if u.id.is_empty() && !u.sitio { ruta } else { String::new() }, nombre: u.nombre, abrir: que.clone(), imagen: que.clone(), renglon: que, ..Default::default() };
                vestir(&a, u.h);
                self.apps.push(a);
                self.apps.len() - 1
            });
            self.apps[n].ventanas.push(u.h);
            self.apps[n].titila |= self.titilan.contains(&u.h);
        }
        self.apps.retain(|a| a.fija || !a.ventanas.is_empty());
    }

    /// Le cambió el título o el dibujo a una ventana. Importa si de ahí sale su ícono.
    pub fn cambio(&self, h: isize) {
        if let Some(a) = self.de_ventana(h).filter(|a| a.abrir.is_empty()) {
            vestir(a, h);
        }
    }
    pub fn titila(&mut self, h: isize, si: bool) {
        if si {
            self.titilan.insert(h);
        } else {
            self.titilan.remove(&h);
        }
    }

    /// La deja de ese lado de la raya, antes de esa otra o al final. Si ya estaba en la barra, se muda.
    pub fn poner(&mut self, mut a: App, fija: bool, antes_de: Option<u64>) {
        if !self.leidas {
            return; // recién prendida, todavía no sabe cuáles había: guardaría la lista sin ellas
        }
        let fija = fija && !a.abrir.is_empty();
        if fija && !a.fija && a.abrir.to_lowercase().ends_with(".lnk") {
            // El atajo queda copiado: el del escritorio lo puede borrar cualquiera.
            let nombre = Path::new(&a.abrir).file_name().unwrap_or_default().to_owned();
            let copia = datos("atajos").join(nombre);
            _ = std::fs::create_dir_all(datos("atajos"));
            match std::fs::copy(&a.abrir, &copia) {
                Ok(_) => {
                    let c = copia.to_string_lossy().to_string();
                    if a.clave == a.abrir.to_lowercase() {
                        a.clave = c.to_lowercase();
                    }
                    (a.abrir, a.imagen, a.renglon) = (c.clone(), c.clone(), c);
                }
                Err(e) if copia.to_string_lossy() != a.abrir.as_str() => anotar(format!("atajo: {e}")),
                Err(_) => {}
            }
        }
        self.apps.retain(|b| {
            let es = b.id == a.id || b.misma(&a);
            if es && b.id != a.id {
                a.ventanas = b.ventanas.clone();
                a.icono = a.icono.take().or_else(|| b.icono.clone());
            }
            !es
        });
        a.fija = fija;
        if a.icono.is_none() {
            vestir(&a, 0);
        }
        let donde = antes_de.and_then(|x| self.apps.iter().position(|b| b.id == x)).unwrap_or_else(|| if fija { self.apps.iter().filter(|b| b.fija).count() } else { self.apps.len() });
        self.apps.insert(donde, a);
        let todas: Vec<&str> = self.apps.iter().filter(|b| b.fija).map(|b| b.renglon.as_str()).chain(self.faltan.iter().map(String::as_str)).collect();
        guardar("fijas.txt", todas.join("\r\n") + "\r\n");
    }
    pub fn fijar(&mut self, id: u64, si: bool) {
        let Some(a) = self.app(id).cloned() else { return };
        let antes = if si { None } else { self.apps.iter().find(|x| !x.fija && x.id != id).map(|x| x.id) };
        self.poner(a, si, antes);
    }
}

/// El dibujo que uno le puso a un programa. En `datos/dibujos.txt`, uno por renglón: su ruta, un tabulador y la del dibujo.
fn propio(exe: &str) -> Option<&'static String> {
    static PROPIOS: OnceLock<HashMap<String, String>> = OnceLock::new();
    let lee = || std::fs::read_to_string(datos("dibujos.txt")).unwrap_or_default().trim_start_matches('\u{feff}').lines().filter_map(|l| l.split_once('\t')).map(|(de, a)| (de.to_lowercase(), a.trim().into())).collect();
    PROPIOS.get_or_init(lee).get(exe)
}
/// Su ícono: el que uno le puso, el del programa o el que trae la ventana. Sale del disco.
pub fn dibujo_de(a: &App, h: isize) -> Option<Arc<Foto>> {
    propio(&a.exe).into_iter().chain([&a.imagen]).filter(|i| !i.is_empty()).find_map(|i| crate::retrato(i)).or_else(|| if h == 0 { None } else { icono_de_ventana(hw(h)) })
}
/// La barra no lo espera.
fn vestir(a: &App, h: isize) {
    let a = a.clone();
    aparte(move || {
        let f = dibujo_de(&a, h);
        avisar(move |i| i.vestida(a.id, f));
    });
}

/// Tocar una app: la abre, la trae, pasa a su otra ventana o, si ya está adelante, la guarda. Es para hacer cuando la isla no está ocupada.
pub fn tocar(abre: String, suyas: Vec<isize>, adelante: isize) {
    match suyas[..] {
        [] => aparte(move || _ = abrir(&abre, "")),
        [una] if una == adelante => _ = unsafe { ShowWindowAsync(hw(una), SW_MINIMIZE) },
        _ => traer(hw(if suyas[0] == adelante { suyas[suyas.len() - 1] } else { suyas[0] })),
    }
}

// --- la barra de Windows ---

/// La de la pantalla principal. Las de las otras quedan como están: ahí la isla no vive.
fn la_de_windows() -> Option<HWND> {
    unsafe { FindWindowW(w!("Shell_TrayWnd"), None).ok() }
}
pub fn esconder_la_de_windows() {
    la_de_windows().filter(|h| unsafe { IsWindowVisible(*h) }.as_bool()).map(|h| unsafe { ShowWindowAsync(h, SW_HIDE) });
}
pub fn mostrar_la_de_windows() {
    la_de_windows().map(|h| unsafe { ShowWindowAsync(h, SW_SHOWNA) });
}
/// Se la está usando (los iconitos, el volumen): el mouse encima o el foco adentro.
pub fn la_de_windows_en_uso() -> bool {
    let c = clase(adelante());
    let p = raton();
    ["Shell_TrayWnd", "TopLevelWindowForOverflowXamlIsland", "NotifyIconOverflowWindow", "XamlExplorerHostIslandWindow", "#32768"].contains(&c.as_str())
        || la_de_windows().and_then(lugar).is_some_and(|r| p.x >= r.left - 4 && p.x < r.right + 4 && p.y >= r.top - 4 && p.y < r.bottom + 4)
}
pub fn en_escritorio(h: HWND) -> bool {
    es_fondo(&clase(h))
}
/// Algo ocupa toda la pantalla (un video, un juego): ahí la barra no sube.
pub fn pantalla_llena(h: HWND, propias: &[isize]) -> bool {
    if h.is_invalid() || propias.contains(&(h.0 as isize)) || unsafe { IsZoomed(h) }.as_bool() {
        return false;
    }
    if en_escritorio(h) || ["Windows.UI.Core.CoreWindow", "XamlExplorerHostIslandWindow"].contains(&clase(h).as_str()) {
        return false;
    }
    let (w, a) = crate::vista::pantalla();
    let ocupa = lugar(h).is_some_and(|r| r.left <= 0 && r.top <= 0 && r.right - r.left >= w && r.bottom - r.top >= a);
    let exe = || ruta(pid(h)).to_lowercase();
    ocupa && !config("de_la_casa").lista().iter().any(|x| exe().ends_with(&format!("\\{}", x.texto())))
}
/// Chrome maneja su propia escondida: no se la toca.
pub fn es_de_agentes(h: HWND) -> bool {
    agentes::hay() && agentes::escondida(h) && agentes::es(pid(h))
}
/// La tecla que muestra el escritorio, y también deja todo como estaba.
pub fn al_escritorio() {
    tecla_con_windows(VK_D);
}
