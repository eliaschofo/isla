//! Lo que se lee en la barra: cuánto trabajan el procesador y la placa de video, la memoria y la temperatura de afuera. Mide sólo con la barra arriba.
use crate::config::config;
use crate::procesos::{Cuenta, Grupo};
use crate::red;
use crate::util::*;
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::SystemInformation::*;
use windows::Win32::System::Threading::GetSystemTimes;
use windows::core::*;

/// Lo que no se pudo leer queda vacío.
#[derive(Default, Clone)]
pub struct Medidas {
    /// De cien.
    pub cpu: Option<i32>,
    pub placa: Option<i32>,
    /// No hay de dónde sacarlo: ese dato no se muestra.
    pub sin_nvidia: bool,
    /// En GB.
    pub ram: f64,
}

#[derive(Default)]
struct Turno {
    mirando: bool,
    ya: bool,
}
static TURNO: Mutex<Turno> = Mutex::new(Turno { mirando: false, ya: false });
static TIMBRE: Condvar = Condvar::new();

pub fn mirar(si: bool) {
    let mut t = TURNO.lock().unwrap();
    t.mirando = si;
    t.ya |= si;
    TIMBRE.notify_all();
}
/// Que mida ahora mismo: algo cambió.
pub fn ya() {
    TURNO.lock().unwrap().ya = true;
    TIMBRE.notify_all();
}

pub fn empezar() {
    hilo("clima", || {
        let mut afuera = Afuera::default();
        while afuera.sabe_donde() {
            let (dice, espera) = afuera.leer();
            avisar(|i| {
                i.afuera = dice;
                i.ensuciar(crate::BARRA);
            });
            std::thread::sleep(espera);
            let t = TURNO.lock().unwrap();
            drop(TIMBRE.wait_while(t, |t| !t.mirando)); // que la próxima la pida quien la mira
        }
    });
    hilo("medidas", || {
        let mut cuenta = Cuenta::default();
        let mut placa = Nvidia::abrir();
        let mut m = Medidas { ram: ram(), sin_nvidia: placa.is_none(), ..Default::default() };
        let mut reabre = Instant::now();
        let mut antes = (0, 0);
        contar(&m, Some(cuenta.leer())); // antes de que la levanten, así la primera vez ya está
        loop {
            let recien = {
                let mut t = TURNO.lock().unwrap();
                let recien = !t.mirando;
                while !t.mirando {
                    t = TIMBRE.wait(t).unwrap();
                }
                t.ya = false;
                recien
            };
            if recien {
                antes = (0, 0);
                cpu(&mut antes);
            }
            let grupos = cuenta.leer();
            m.ram = ram();
            contar(&m, Some(grupos));
            if !m.sin_nvidia && placa.is_none() && Instant::now() > reabre {
                placa = Nvidia::abrir();
                reabre = Instant::now() + Duration::from_secs(30);
            }
            m.placa = placa.as_mut().and_then(|p| p.uso());
            if m.placa.is_none() {
                placa = None; // le cambiaron el controlador, o se cayó
            }
            if recien {
                std::thread::sleep(Duration::from_millis(150));
            }
            m.cpu = cpu(&mut antes).or(m.cpu);
            contar(&m, None);
            // Al subir, dos seguidas: el procesador de cada programa sale de comparar.
            let t = TURNO.lock().unwrap();
            _ = TIMBRE.wait_timeout_while(t, Duration::from_millis(if recien { 600 } else { 2000 }), |t| !t.ya && t.mirando);
        }
    });
}
fn contar(m: &Medidas, grupos: Option<Vec<Grupo>>) {
    let m = m.clone();
    avisar(move |i| i.midio(m, grupos));
}

fn ram() -> f64 {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    if unsafe { GlobalMemoryStatusEx(&mut m) }.is_ok() { (m.ullTotalPhys - m.ullAvailPhys) as f64 / (1u64 << 30) as f64 } else { 0. }
}

/// Cuánto trabajó desde la última vez que se miró. La primera sólo toma el punto de partida.
fn cpu(antes: &mut (u64, u64)) -> Option<i32> {
    let (mut q, mut n, mut u) = Default::default();
    unsafe { GetSystemTimes(Some(&mut q), Some(&mut n), Some(&mut u)).ok()? };
    let v = |f: FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
    let (quieto, todo) = (v(q), v(n) + v(u)); // el tiempo quieto viene contado adentro del núcleo
    let (a, b) = std::mem::replace(antes, (quieto, todo));
    (b != 0 && todo > b).then(|| (100. - 100. * (quieto - a) as f64 / (todo - b) as f64).round().clamp(0., 100.) as i32)
}

/// Las NVIDIA cuentan cuánto trabajan por su propia biblioteca. Con otra placa, ese dato no aparece.
struct Nvidia {
    h: *mut std::ffi::c_void,
    uso: unsafe extern "C" fn(*mut std::ffi::c_void, *mut [u32; 2]) -> i32,
    cierra: unsafe extern "C" fn() -> i32,
}
impl Drop for Nvidia {
    fn drop(&mut self) {
        unsafe { (self.cierra)() };
    }
}
impl Nvidia {
    fn abrir() -> Option<Nvidia> {
        unsafe {
            let m = LoadLibraryExW(w!("nvml.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
            let init: unsafe extern "C" fn() -> i32 = std::mem::transmute(GetProcAddress(m, s!("nvmlInit_v2"))?);
            let cual: unsafe extern "C" fn(u32, *mut *mut std::ffi::c_void) -> i32 = std::mem::transmute(GetProcAddress(m, s!("nvmlDeviceGetHandleByIndex_v2"))?);
            let uso = std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "C" fn(*mut std::ffi::c_void, *mut [u32; 2]) -> i32>(GetProcAddress(m, s!("nvmlDeviceGetUtilizationRates"))?);
            let cierra: unsafe extern "C" fn() -> i32 = std::mem::transmute(GetProcAddress(m, s!("nvmlShutdown"))?);
            let mut h = std::ptr::null_mut();
            (init() == 0 && cual(0, &mut h) == 0).then_some(Nvidia { h, uso, cierra })
        }
    }
    fn uso(&mut self) -> Option<i32> {
        let mut u = [0; 2];
        (unsafe { (self.uso)(self.h, &mut u) } == 0).then_some(u[0] as i32)
    }
}

/// La temperatura del lugar que diga `config.json`, con las coordenadas redondeadas. Cada cuarto de hora como mucho.
#[derive(Default)]
struct Afuera {
    dice: String,
    leida: Option<Instant>,
}
impl Afuera {
    fn sabe_donde(&self) -> bool {
        config("clima.latitud").num().is_some() && config("clima.longitud").num().is_some()
    }
    /// Lo que se muestra, y hasta cuándo sirve.
    fn leer(&mut self) -> (String, Duration) {
        let (a, o) = (config("clima.latitud").num().unwrap_or(0.), config("clima.longitud").num().unwrap_or(0.));
        let url = format!("https://api.open-meteo.com/v1/forecast?latitude={a:.1}&longitude={o:.1}&current=temperature_2m");
        let espera = match red::pedir_json("GET", &url, "", "", 6000).and_then(|j| j.en("current").en("temperature_2m").num()) {
            Some(g) => {
                self.dice = format!("{:.0}°", g.round() + 0.); // sin «-0°»
                self.leida = Some(Instant::now());
                15
            }
            None => {
                if self.leida.is_none_or(|l| l.elapsed() > Duration::from_secs(3600)) {
                    self.dice.clear();
                }
                2 // sin internet: prueba en dos minutos
            }
        };
        (self.dice.clone(), Duration::from_secs(espera * 60))
    }
}
