//! Lo que usan todos: trabajar aparte sin frenar la pantalla, el registro, y pasar textos de ida y vuelta a Windows.
use crate::Isla;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::path::PathBuf;
use std::sync::Mutex;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::SystemInformation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

/// Algo que hay que hacer en el hilo de la pantalla.
pub type Encargo = Box<dyn FnOnce(&mut Isla) + Send>;
type Trabajo = Box<dyn FnOnce() + Send>;

/// Llegó un encargo de otro hilo.
pub const LLEGO: u32 = WM_APP + 1;
static VENTANA: AtomicIsize = AtomicIsize::new(0);
static ENCARGOS: OnceLock<(Sender<Encargo>, Mutex<Receiver<Encargo>>)> = OnceLock::new();
static TRABAJOS: OnceLock<Sender<Trabajo>> = OnceLock::new();

fn encargos() -> &'static (Sender<Encargo>, Mutex<Receiver<Encargo>>) {
    ENCARGOS.get_or_init(|| {
        let (a, b) = channel();
        (a, Mutex::new(b))
    })
}

pub fn atiende(h: HWND) {
    VENTANA.store(h.0 as isize, Ordering::Release);
    despertar();
}
fn despertar() {
    mandar(LLEGO, 0);
}
/// Desde cualquier hilo, un aviso como los que manda Windows.
pub fn mandar(m: u32, w: usize) {
    let h = VENTANA.load(Ordering::Acquire);
    if h != 0 {
        _ = unsafe { PostMessageW(Some(HWND(h as _)), m, WPARAM(w), LPARAM(0)) };
    }
}

/// Desde cualquier hilo: que la isla haga esto apenas pueda.
pub fn avisar(f: impl FnOnce(&mut Isla) + Send + 'static) {
    _ = encargos().0.send(Box::new(f));
    despertar();
}
pub fn proximo_encargo() -> Option<Encargo> {
    encargos().1.lock().unwrap().try_recv().ok()
}

/// Lo que puede tardar (disco, radios, red) va en otro hilo, atrás de todo lo demás. Son cuatro: una fila larga no puede llenar la PC.
pub fn aparte(f: impl FnOnce() + Send + 'static) {
    let s = TRABAJOS.get_or_init(|| {
        let (s, r) = channel::<Trabajo>();
        let r = std::sync::Arc::new(Mutex::new(r));
        for i in 0..4 {
            let r = r.clone();
            hilo(&format!("aparte {i}"), move || {
                loop {
                    let t = r.lock().unwrap().recv();
                    match t {
                        Ok(t) => t(),
                        Err(_) => return,
                    }
                }
            });
        }
        s
    });
    _ = s.send(Box::new(f));
}

/// Un trabajador que atiende de a uno y en orden. Lo que se le pide a la ventana de otro programa va así: si está trabado, no frena a la barra ni a nadie más.
pub struct Fila(&'static str, OnceLock<Sender<Trabajo>>);
impl Fila {
    pub const fn nueva(nombre: &'static str) -> Fila {
        Fila(nombre, OnceLock::new())
    }
    pub fn pedir(&self, f: impl FnOnce() + Send + 'static) {
        let s = self.1.get_or_init(|| {
            let (s, r) = channel::<Trabajo>();
            hilo(self.0, move || r.into_iter().for_each(|t| t()));
            s
        });
        _ = s.send(Box::new(f));
    }
}

/// Uno propio, para lo que espera o escucha todo el tiempo.
pub fn hilo(nombre: &str, f: impl FnOnce() + Send + 'static) {
    _ = std::thread::Builder::new().name(nombre.into()).stack_size(512 << 10).spawn(move || unsafe {
        _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
        f()
    });
}

/// La carpeta donde está el programa. Al lado viven `datos` y `config.json`.
pub fn raiz() -> &'static PathBuf {
    static R: OnceLock<PathBuf> = OnceLock::new();
    R.get_or_init(|| std::env::var_os("ISLA_RAIZ").map(PathBuf::from).or_else(|| Some(std::env::current_exe().ok()?.parent()?.to_path_buf())).unwrap_or_default())
}
pub fn datos(nombre: &str) -> PathBuf {
    raiz().join("datos").join(nombre)
}

/// Una línea en `datos/isla.log`. Nunca lleva lo que uno escribe, lee ni copia: sólo qué pasó.
pub fn anotar(s: impl AsRef<str>) {
    use std::io::Write;
    static TURNO: Mutex<()> = Mutex::new(());
    let _t = TURNO.lock();
    let f = datos("isla.log");
    if std::fs::metadata(&f).is_ok_and(|m| m.len() > 1 << 20) {
        _ = std::fs::rename(&f, datos("isla.antes.log"));
    }
    if let Ok(mut a) = std::fs::OpenOptions::new().create(true).append(true).open(f) {
        _ = writeln!(a, "{} {}", ya_dice(), s.as_ref());
    }
}
/// La fecha y la hora de este momento, para los registros.
pub fn ya_dice() -> String {
    let t = unsafe { GetLocalTime() };
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}
/// Este momento como nombre de archivo: el orden de los nombres es el de los momentos.
pub fn sello() -> String {
    let t = unsafe { GetLocalTime() };
    format!("{:04}{:02}{:02}-{:02}{:02}{:02}-{:03}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds)
}
/// Suma un renglón a un archivo de `datos`. Al pasar el mega queda la mitad más nueva.
pub fn agregar(nombre: &str, renglon: &str) {
    use std::io::Write;
    let f = datos(nombre);
    if std::fs::metadata(&f).is_ok_and(|m| m.len() > 1 << 20)
        && let Ok(b) = std::fs::read(&f)
    {
        let medio = b.len() / 2;
        let de = medio + b[medio..].iter().position(|c| *c == b'\n').map_or(0, |i| i + 1);
        _ = std::fs::write(&f, &b[de..]);
    }
    if let Ok(mut a) = std::fs::OpenOptions::new().create(true).append(true).open(f) {
        _ = writeln!(a, "{renglon}");
    }
}
/// Guarda un archivo de `datos` sin que la pantalla lo espere. Si se lo cambia dos veces seguidas gana la última, y nunca queda a medio escribir.
pub fn guardar(nombre: &str, contenido: String) {
    static FALTAN: Mutex<Vec<(String, String)>> = Mutex::new(vec![]);
    static ESCRIBE: Mutex<()> = Mutex::new(());
    let mut f = FALTAN.lock().unwrap();
    f.retain(|x| x.0 != nombre);
    f.push((nombre.into(), contenido));
    aparte(|| {
        let _e = ESCRIBE.lock();
        for (nombre, contenido) in std::mem::take(&mut *FALTAN.lock().unwrap()) {
            let (va, medio) = (datos(&nombre), datos(&format!("{nombre}.nuevo")));
            if let Err(e) = std::fs::write(&medio, contenido).and_then(|_| std::fs::rename(&medio, &va)) {
                anotar(format!("no pude guardar {nombre}: {e}"));
            }
        }
    });
}

/// Una ventana como se la guarda: un número pasa de un hilo a otro.
pub fn hw(h: isize) -> HWND {
    HWND(h as _)
}

/// La hora de este momento, en segundos desde 1970.
pub fn hora() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0., |d| d.as_secs_f64())
}

/// Milisegundos desde que se prendió la PC.
pub fn ahora() -> u64 {
    unsafe { GetTickCount64() }
}

thread_local!(static LENTOS: std::cell::RefCell<Vec<(String, u64)>> = const { std::cell::RefCell::new(vec![]) });
/// Lo que el hilo de la barra le pide a Windows o a la placa, con nombre: si tardó, queda para decir en qué se fue la demora (main.rs).
pub fn paso<T>(que: impl std::fmt::Display, f: impl FnOnce() -> T) -> T {
    let desde = ahora();
    let r = f();
    let tardo = ahora() - desde;
    if tardo > 150 {
        LENTOS.with(|l| l.borrow_mut().push((que.to_string(), tardo)));
    }
    r
}
/// Los pasos que tardaron desde la última vez que se preguntó.
pub fn lentos() -> Vec<(String, u64)> {
    LENTOS.with(|l| std::mem::take(&mut *l.borrow_mut()))
}

/// Los segundos que hace que se prendió la isla, finos: para lo que se mueve cuadro por cuadro.
pub fn preciso() -> f64 {
    static I: OnceLock<std::time::Instant> = OnceLock::new();
    I.get_or_init(std::time::Instant::now).elapsed().as_secs_f64()
}

/// Un texto como va adentro de una dirección de internet.
pub fn escapado(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Un texto como lo quiere Windows, con su cero al final.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub fn pcw(v: &[u16]) -> PCWSTR {
    PCWSTR(v.as_ptr())
}
/// Y al revés, hasta el primer cero.
pub fn de_wide(v: &[u16]) -> String {
    String::from_utf16_lossy(&v[..v.iter().position(|c| *c == 0).unwrap_or(v.len())])
}
/// Un texto que Windows pidió prestada la memoria para darlo: se copia y se devuelve.
pub fn prestado(p: PWSTR) -> String {
    unsafe {
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}
