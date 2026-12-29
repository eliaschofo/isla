//! La isla: una barra para Windows dibujada en la placa. En reposo no se ve nada; sube al tocar el borde de abajo.
//! Acá está lo que la hace andar: la fila de mensajes, el mouse, los relojes y quién dibuja qué. Cada parte tiene su archivo.
#![windows_subsystem = "windows"]
mod accesible;
mod adb;
mod agenda;
mod agentes;
mod ajustes;
mod arrastre;
mod atajos;
mod avisos;
mod barra;
mod campo;
mod catalogo;
mod celu;
mod che;
mod cine;
mod codigos;
mod colgada;
mod config;
mod equipo;
mod fecha;
mod fotos;
mod habla;
mod hora;
mod imagen;
mod indice;
mod json;
mod letras;
mod lienzo;
mod lupa;
mod medidas;
mod mentira;
mod musica;
mod nombre;
mod nota;
mod otras;
mod patron;
mod placa;
mod procesos;
mod puerta;
mod red;
mod rollo;
mod salida;
mod sistema;
mod sitios;
mod t3;
mod tareas;
mod util;
mod ventanas;
mod vista;

use lienzo::*;
use placa::*;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;
use util::*;
use vista::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::DirectComposition::DCompositionWaitForCompositorClock;
use windows::Win32::Graphics::Gdi::ValidateRect;
use windows::Win32::System::Diagnostics::Debug::{EXCEPTION_POINTERS, SetUnhandledExceptionFilter};
use windows::Win32::System::Ole::OleInitialize;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

pub const FONDO: Tinta = Tinta(0xFF1C1C1F);
pub const BORDE: Tinta = Tinta(0x33FFFFFF);
pub const TEXTO: Tinta = Tinta(0xFFFAFAFA);
pub const SUAVE: Tinta = Tinta(0xFFA1A1AA);
pub const ACENTO: Tinta = Tinta(0xFFFBBF24);
pub const CLARO: Tinta = Tinta(0xFFF4F4F5);
pub const BLANCO: Tinta = Tinta(0xFFFFFFFF);
pub const OSCURO: Tinta = Tinta(0xFF18181B);
pub const RAYA: Tinta = Tinta(0x26FFFFFF);
pub const PRENDIDA: Tinta = Tinta(0x1FFFFFFF);
pub const VACIA: Tinta = Tinta(0x40FFFFFF);
/// Más clara que el fondo: lo que está elegido o va encima de otra cosa.
pub const ELEGIDA: Tinta = Tinta(0xFF36363B);
pub const NADA: Tinta = Tinta(0);

/// Todo lo que se puede tocar.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Que {
    // la barra
    Maquina,
    /// Lo que suena en algún lado, por el número de su fuente.
    Musica(u64, musica::Boton),
    Escritorio,
    Buscar,
    Che,
    Celular,
    /// Lo que se ve de él: ahí adentro el mouse es un dedo.
    PantallaDelCelu,
    App(u64),
    Reloj,
    Mando(ajustes::Mando),
    // lo que se levanta arriba
    Orden(barra::Orden),
    Ventana(isize),
    CerrarVentana(isize),
    Tira(ajustes::Mando),
    Palanca(ajustes::Mando),
    Opcion(String),
    Energia(ajustes::Energia),
    SiEnergia,
    NoEnergia,
    // los procesos
    Tarea(u64),
    HacerTarea(tareas::Hacer),
    SiTerminar,
    NoTerminar,
    /// Donde se escribe la clave de una red.
    Clave,
    L(lupa::Toca),
    H(hora::Toca),
    C(habla::Toca),
    A(avisos::Toca),
    /// La barrita de una lista que se corre.
    Carril(&'static str),
}

/// Las ventanas, de a una por lugar de la pantalla.
pub const BARRA: usize = 0;
pub const LUPA: usize = 1;
pub const RINCON: usize = 2;
pub const CHE: usize = 3;
pub const ESQUINA: usize = 4;
pub const FOTO: usize = 5;
pub const CUANTAS: usize = 6;

/// Lo que está apretado con el mouse.
pub struct Apretado {
    pub v: usize,
    pub que: Que,
    /// Su lugar y el del mouse al apretar, en la pantalla.
    pub m: Marco,
    pub de: (f32, f32),
}

pub struct Isla {
    pub placa: Placa,
    pub letras: Rc<letras::Letras>,
    pub vistas: Vec<Vista>,
    movidas: Vec<Movidas>,
    /// Las que hay que volver a dibujar, y las que tienen algo que cambia en cada cuadro: un bit por ventana.
    sucias: u32,
    /// Desde cuándo no hay con qué dibujar.
    sin_placa: u64,
    siguen: u32,
    asienta: [u64; CUANTAS],
    pub encima: Option<(usize, Que)>,
    pub apretado: Option<Apretado>,
    luego: Vec<(u64, Box<dyn FnOnce(&mut Isla)>)>,
    /// Lo que tiene que correr cuando la isla no está ocupada: Windows puede volver a llamarla mientras tanto.
    pub despues: Vec<Box<dyn FnOnce()>>,
    pub rollos: std::collections::HashMap<&'static str, rollo::Rollo>,

    pub ventanas: ventanas::Ventanas,
    pub medidas: medidas::Medidas,
    /// La temperatura, como se la muestra.
    pub afuera: String,
    pub grupos: Vec<procesos::Grupo>,
    pub equipo: equipo::Equipo,
    /// Lo que hay para escuchar. El primero es el de la pastilla.
    pub discos: Vec<Arc<musica::Disco>>,
    pub b: barra::Barra,
    pub a: ajustes::Ajustes,
    pub t: tareas::Tareas,
    pub l: lupa::Lupa,
    pub h: hora::Hora,
    pub c: colgada::Colgada,
    pub p: celu::Celu,
    pub q: habla::Habla,
    pub e: avisos::Esquina,
    pub d: arrastre::Arrastre,
}

thread_local! {
    static YO: RefCell<Option<Box<Isla>>> = const { RefCell::new(None) };
    static FILA: RefCell<VecDeque<(isize, u32, WPARAM, LPARAM)>> = const { RefCell::new(VecDeque::new()) };
    static CURSOR: Cell<HCURSOR> = const { Cell::new(HCURSOR(std::ptr::null_mut())) };
}

/// Cambió la ventana de adelante, y un globo de Chrome apareció: los avisa Windows.
const ADELANTE: u32 = WM_APP + 2;
const GLOBO: u32 = WM_APP + 3;
const LATIDO: usize = 1;
const CERCA: usize = 2;
const LUEGO: usize = 3;

/// Los avisos de Windows que tienen nombre en vez de número.
fn con_nombre(cual: usize) -> u32 {
    static M: std::sync::OnceLock<[u32; 3]> = std::sync::OnceLock::new();
    M.get_or_init(|| [w!("SHELLHOOK"), w!("TaskbarCreated"), w!("Isla.Foto")].map(|n| unsafe { RegisterWindowMessageW(n) }))[cual]
}

pub unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // También los que otro programa manda y se queda esperando: entran sin pasar por la fila.
    paso(format_args!("{m:#x}"), || unsafe { contestar(h, m, w, l) })
}
unsafe fn contestar(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                _ = ValidateRect(Some(h), None);
                LRESULT(0)
            }
            // Un clic acá no le saca el foco a lo que se está escribiendo.
            WM_MOUSEACTIVATE if GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_NOACTIVATE.0 != 0 => LRESULT(MA_NOACTIVATE as isize),
            WM_SETCURSOR if l.0 as u32 & 0xFFFF == HTCLIENT => {
                SetCursor(Some(CURSOR.get()));
                LRESULT(1)
            }
            // Windows le pasa el teclado a la ventana recién en el suyo.
            WM_ACTIVATE => {
                llego(h.0 as isize, m, w, l);
                DefWindowProcW(h, m, w, l)
            }
            WM_MOUSEMOVE | WM_MOUSELEAVE | WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP | WM_MOUSEWHEEL | WM_CAPTURECHANGED | WM_KEYDOWN | WM_CHAR | WM_CLOSE | WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE
            | WM_TIMER | WM_HOTKEY | LLEGO | ADELANTE | GLOBO => {
                llego(h.0 as isize, m, w, l);
                LRESULT(0)
            }
            WM_GETOBJECT if l.0 as i32 == UiaRootObjectId && GetWindowLongPtrW(h, GWLP_USERDATA) != 0 => UiaReturnRawElementProvider(h, w, l, &accesible::de(h)),
            _ if m >= 0xC000 && (0..3).any(|n| m == con_nombre(n)) => {
                llego(h.0 as isize, m, w, l);
                LRESULT(0)
            }
            _ => DefWindowProcW(h, m, w, l),
        }
    }
}
fn llego(h: isize, m: u32, w: WPARAM, l: LPARAM) {
    FILA.with(|f| f.borrow_mut().push_back((h, m, w, l)));
    vaciar();
}

/// Atiende lo que haya en la fila. Si la isla está ocupada (Windows llama de vuelta en medio de un pedido) queda para cuando termine.
pub fn vaciar() {
    loop {
        let despues = YO.with(|y| {
            let mut y = y.try_borrow_mut().ok()?;
            let i = y.as_mut()?;
            while let Some((h, m, w, l)) = FILA.with(|f| f.borrow_mut().pop_front()) {
                paso("atender", || i.mensaje(h, m, w, l));
            }
            paso("pintar", || i.pintar());
            Some(std::mem::take(&mut i.despues))
        });
        let Some(v) = despues else { return };
        let nada = v.is_empty();
        v.into_iter().for_each(|f| paso("después", f));
        if nada && FILA.with(|f| f.borrow().is_empty()) {
            return;
        }
    }
}
/// La isla, si no está ocupada. Es para lo que corre afuera de ella.
pub fn con<R>(f: impl FnOnce(&mut Isla) -> R) -> Option<R> {
    YO.with(|y| Some(f(y.try_borrow_mut().ok()?.as_mut()?)))
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let a: Vec<&str> = a.iter().skip(1).map(String::as_str).collect();
    _ = std::fs::create_dir_all(datos(""));
    match a[..] {
        ["--che"] => return che::suelto(),
        ["--codigos", archivo] => std::process::exit(codigos::probar(archivo)),
        _ => {}
    }
    unsafe {
        _ = OleInitialize(None);
        match a[..] {
            ["--salir"] => {
                if let Ok(s) = OpenEventW(EVENT_MODIFY_STATE, false, &a_la_vista_de_todos("Salir")) {
                    _ = SetEvent(s);
                }
                return ventanas::mostrar_la_de_windows();
            }
            ["--foto", carpeta, ref resto @ ..] => {
                if let Ok(i) = Isla::nueva() {
                    atiende(i.vistas[BARRA].h);
                    YO.with(|y| *y.borrow_mut() = Some(Box::new(i)));
                    fotos::sacar(carpeta, resto.first().unwrap_or(&""));
                }
                return despedir();
            }
            _ => {}
        }
        // Una sola a la vez.
        let Ok(_unica) = CreateMutexW(None, true, &a_la_vista_de_todos("Unica")) else { return };
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
        atajos::tomar(); // antes que nada: el Explorador está por pedir los mismos
        std::panic::set_hook(Box::new(|p| {
            ventanas::mostrar_la_de_windows();
            anotar(format!("se cayó: {p}"));
        }));
        SetUnhandledExceptionFilter(Some(se_cayo));
        sistema::apurarse();
        if let Err(e) = prender() {
            anotar(format!("no pudo prenderse: {e}"));
        }
    }
    ventanas::mostrar_la_de_windows();
    despedir();
}
/// Cómo se llaman las cosas que ven los otros programas. Una de prueba, con su carpeta aparte, tiene las suyas: no se cruza con la que está en uso.
fn a_la_vista_de_todos(que: &str) -> HSTRING {
    std::env::var("ISLA_RAIZ").map_or_else(|_| format!("Isla.{que}"), |r| format!("Isla.{que}.{:x}", letras::firma_de(&r))).into()
}
/// Una falla que no es de Rust (un controlador, una parte de Windows) tampoco deja sin barra: vuelve la de siempre hasta que ésta se prende de nuevo.
unsafe extern "system" fn se_cayo(e: *const EXCEPTION_POINTERS) -> i32 {
    ventanas::mostrar_la_de_windows();
    let r = unsafe { &*(*e).ExceptionRecord };
    anotar(format!("se cayó: {:#x} en {:?}", r.ExceptionCode.0, r.ExceptionAddress));
    0
}
/// Lo mismo si deja de contestar. Con la PC llena puede tardar veinte segundos: recién al minuto vuelve la de Windows, y a los tres se apaga para que
/// la prendan de nuevo.
fn vigilar() {
    hilo("vigía", || {
        let (mut era, mut quieta) = (0, 0);
        loop {
            unsafe { Sleep(5000) };
            let va = barra::PULSO.load(std::sync::atomic::Ordering::Relaxed);
            if va != era {
                if quieta >= 12 {
                    anotar("volvió a contestar"); // el latido esconde la de Windows
                }
                (era, quieta) = (va, 0);
                continue;
            }
            quieta += 1;
            if quieta == 12 {
                ventanas::mostrar_la_de_windows();
                anotar("hace un minuto que no contesto");
            } else if quieta == 36 {
                anotar("sigo sin contestar: me apago");
                std::process::exit(1);
            }
        }
    });
}

/// Cuánto esperó cada mensaje hasta que la barra lo atendió. Si estaba a la vista, o el que esperaba era el mouse o una tecla, y pasaron más de 400 ms,
/// queda anotado con lo que la tenía ocupada.
#[derive(Default)]
struct Demora {
    /// Lo que más tardó desde que no esperaba nadie: qué mensaje, y cuánto. Cero es dibujar.
    larga: (u32, u64),
    /// Hasta cuándo ya se contó: los que esperaban juntos son la misma demora.
    contada: u64,
}
impl Demora {
    fn sumar(&mut self, que: u32, desde: u64) {
        let tardo = ahora() - desde;
        if tardo > self.larga.1 {
            self.larga = (que, tardo);
        }
    }
    fn atender(&mut self, m: &MSG) {
        let t = ahora();
        let espero = (t as u32).wrapping_sub(m.time) as i32;
        if espero < 50 {
            self.larga = (0, 0);
            lentos();
        } else if espero > 400 && t - espero as u64 >= self.contada && (matches!(m.message, WM_KEYFIRST..=WM_KEYLAST | WM_MOUSEFIRST..=WM_MOUSELAST) || con(|i| i.b.abierta).unwrap_or(false)) {
            self.contada = t;
            let en: String = lentos().iter().map(|(que, ms)| format!(", {que} {ms}")).collect();
            anotar(format!("la barra estuvo {espero} ms sin contestar; {} en {:#x}{en}", self.larga.1, self.larga.0));
        }
        unsafe {
            _ = TranslateMessage(m);
            DispatchMessageW(m);
        }
        self.sumar(m.message, t);
    }
}

/// Suelta lo suyo mientras el programa sigue entero: durante el cierre de Windows la placa ya no tiene con quién, y se cae.
fn despedir() {
    drop(YO.with(|y| y.borrow_mut().take()));
}

unsafe fn prender() -> Result<()> {
    unsafe {
        let i = Isla::nueva()?;
        let yo = i.vistas[BARRA].h;
        YO.with(|y| *y.borrow_mut() = Some(Box::new(i)));
        atiende(yo);
        _ = RegisterShellHookWindow(yo);
        SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(aviso_de_windows), 0, 0, WINEVENT_OUTOFCONTEXT);
        if agentes::hay() {
            SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, None, Some(aviso_de_windows), 0, 0, WINEVENT_OUTOFCONTEXT);
        }
        let salir = CreateEventW(None, false, false, &a_la_vista_de_todos("Salir"))?;
        let (salir, este) = (salir.0 as isize, GetCurrentThreadId());
        hilo("salir", move || {
            WaitForSingleObject(HANDLE(salir as _), INFINITE);
            _ = PostThreadMessageW(este, WM_QUIT, WPARAM(0), LPARAM(0));
        });
        con(|i| i.arrancar()).unwrap_or(Ok(()))?;
        vaciar();
        anotar("prendida");
        let (mut m, mut rapidas, mut demora) = (MSG::default(), 0, Demora::default());
        loop {
            if con(|i| i.siguen != 0).unwrap_or(false) {
                while paso("mirar la fila", || PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool()) {
                    if m.message == WM_QUIT {
                        return Ok(());
                    }
                    demora.atender(&m);
                }
                let desde = ahora();
                con(|i| {
                    i.sucias |= i.siguen;
                    i.pintar();
                });
                demora.sumar(0, desde);
                // El cuadro que viene, a la velocidad del monitor. Con la pantalla apagada puede no haber ninguno, o contestar enseguida.
                let t = std::time::Instant::now();
                paso("esperar el cuadro", || DCompositionWaitForCompositorClock(None, 50));
                rapidas = if t.elapsed().as_micros() < 500 { rapidas + 1 } else { 0 };
                if rapidas > 3 {
                    Sleep(15);
                }
                continue;
            }
            if !GetMessageW(&mut m, None, 0, 0).as_bool() {
                return Ok(());
            }
            demora.atender(&m);
        }
    }
}
unsafe extern "system" fn aviso_de_windows(_: HWINEVENTHOOK, que: u32, h: HWND, objeto: i32, _: i32, _: u32, _: u32) {
    if objeto == 0 {
        llego(h.0 as isize, if que == EVENT_SYSTEM_FOREGROUND { ADELANTE } else { GLOBO }, WPARAM(0), LPARAM(0));
    }
}

impl Isla {
    pub fn nueva() -> Result<Isla> {
        let placa = Placa::nueva()?;
        let mut si = BOOL(1);
        _ = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut si as *mut _ as _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
        placa.quieta.set(!si.as_bool());
        let vistas = [("Isla", false), ("Buscar", true), ("Calendario", false), ("Che", true), ("Avisos", false), ("Foto", false)].iter().map(|(n, escribe)| Vista::nueva(&placa, n, *escribe)).collect::<Result<Vec<_>>>()?;
        let mut i = Isla {
            placa,
            letras: Rc::new(letras::Letras::nuevas()?),
            movidas: vistas.iter().map(|_| Movidas::default()).collect(),
            vistas,
            sucias: 0,
            sin_placa: 0,
            siguen: 0,
            asienta: [0; CUANTAS],
            encima: None,
            apretado: None,
            luego: vec![],
            despues: vec![],
            rollos: Default::default(),
            ventanas: Default::default(),
            medidas: Default::default(),
            afuera: String::new(),
            grupos: vec![],
            equipo: Default::default(),
            discos: vec![],
            b: Default::default(),
            a: Default::default(),
            t: Default::default(),
            l: Default::default(),
            h: Default::default(),
            c: Default::default(),
            p: Default::default(),
            q: Default::default(),
            e: Default::default(),
            d: Default::default(),
        };
        i.acomodar();
        Ok(i)
    }

    fn arrancar(&mut self) -> Result<()> {
        unsafe { CURSOR.set(LoadCursorW(None, IDC_ARROW).unwrap_or_default()) };
        self.b.yo = self.vistas.iter().map(|v| v.h.0 as isize).collect();
        self.poner_umbral()?; // sin él no hay cómo levantarla: antes de esconder la de Windows
        ventanas::esconder_la_de_windows();
        vigilar();
        agentes::esconder_las_que_volvieron();
        agentes::primera();
        agentes::globos().into_iter().for_each(|h| self.dentro_de(500, move |i| i.mirar_cartel(h, ahora() - 500)));
        self.c.buscar(); // puede haber quedado abierta y guardada
        self.juntar();
        self.empezar_avisos();
        codigos::empezar();
        puerta::abrir(musica::mandar);
        arrastre::recibir_en(self.vistas[BARRA].h.0 as isize);
        self.latir_cada(1000);
        self.cambio_la_de_adelante();
        self.dentro_de(6000, |_| aparte(sistema::clavar));
        Ok(())
    }
    /// La misma tecla lo abre y lo cierra.
    fn atajo(&mut self, n: usize) {
        sistema::pedir_turno();
        match n {
            0 if self.l.visible => self.cerrar_lupa(true),
            0 => self.tocar(Que::Buscar),
            1 if self.q.visible => self.cerrar_che(true),
            1 if habla::hay() => self.tocar(Que::Che),
            _ => {}
        }
    }
    /// Pide todo lo que se muestra. Va llegando de a poco.
    pub fn juntar(&mut self) {
        aparte(|| {
            let (fijas, faltan) = ventanas::leer_fijas();
            avisar(|i| {
                i.ventanas = ventanas::Ventanas::nuevas(fijas, faltan);
                i.pintar_inicio();
            });
            ventanas::refrescar();
        });
        medidas::empezar();
        musica::empezar();
        nombre::empezar();
        salida::empezar();
        equipo::leer(true);
        catalogo::refrescar();
        aparte(agenda::leer);
        self.ensuciar(BARRA);
    }

    /// Cada ventana en su lugar, según la pantalla de ahora.
    fn acomodar(&mut self) {
        let k = escala();
        let (w, h) = pantalla();
        let caja = |x: f32, an: f32, al: f32| RECT { left: x.round() as i32, top: h - (al * k).round() as i32, right: (x + an * k).round() as i32, bottom: h };
        let p = &self.placa;
        self.vistas[BARRA].ubicar(p, caja((w as f32 - barra::ANCHO * k) / 2., barra::ANCHO, barra::ALTO));
        self.vistas[LUPA].ubicar(p, caja((w as f32 - lupa::ANCHO * k) / 2., lupa::ANCHO, lupa::ALTO));
        self.vistas[RINCON].ubicar(p, caja(0., hora::ANCHO, hora::ALTO));
        self.vistas[CHE].ubicar(p, caja((w as f32 - habla::ANCHO * k) / 2., habla::ANCHO, habla::ALTO));
        let (an, al) = habla::ESQUINERA;
        self.vistas[ESQUINA].ubicar(p, caja(w as f32 - an * k, an, al));
        self.vistas[FOTO].ubicar(p, RECT { left: 0, top: 0, right: w, bottom: h });
        self.sucias = (1 << CUANTAS) - 1;
    }

    pub fn ensuciar(&mut self, v: usize) {
        self.sucias |= 1 << v;
    }
    /// Otro cuadro de lo que está cambiando, cuando la vuelta de siempre no corre.
    pub fn seguir_dibujando(&mut self) {
        self.sucias |= self.siguen;
    }
    /// Dentro de un rato, si la isla sigue prendida.
    pub fn dentro_de(&mut self, ms: u32, f: impl FnOnce(&mut Isla) + 'static) {
        self.luego.push((ahora() + ms as u64, Box::new(f)));
        self.poner_reloj();
    }
    fn poner_reloj(&mut self) {
        let yo = Some(self.vistas[BARRA].h);
        match self.luego.iter().map(|x| x.0).min() {
            Some(t) => _ = unsafe { SetTimer(yo, LUEGO, t.saturating_sub(ahora()).max(1) as u32, None) },
            None => _ = unsafe { KillTimer(yo, LUEGO) },
        }
    }
    /// Cada cuánto se mira lo que Windows no avisa.
    pub fn latir_cada(&mut self, ms: u32) {
        unsafe { SetTimer(Some(self.vistas[BARRA].h), LATIDO, ms, None) };
    }
    /// Mirar el mouse seguido: sólo con la barra arriba.
    pub fn mirar_cerca(&mut self, si: bool) {
        let yo = Some(self.vistas[BARRA].h);
        _ = unsafe { if si { SetTimer(yo, CERCA, 30, None) as i32 } else { KillTimer(yo, CERCA).is_ok() as i32 } };
    }
    /// El mouse, en nuestros puntos de la pantalla.
    pub fn raton(&self) -> (f32, f32) {
        let (p, k) = (sistema::raton(), self.vistas[BARRA].k);
        (p.x as f32 / k, p.y as f32 / k)
    }
    pub fn pantalla(&self) -> (f32, f32) {
        let ((w, h), k) = (pantalla(), self.vistas[BARRA].k);
        (w as f32 / k, h as f32 / k)
    }

    // --- dibujar ---

    fn pintar(&mut self) {
        if self.sucias == 0 {
            return;
        }
        if !self.placa.viva() && !self.tomar_otra_placa() {
            return;
        }
        // La barra va primero: lo que ella corre de lugar se dibuja en este mismo cuadro. La esquina, dos veces si lo que mide la hace correrse.
        for v in (0..CUANTAS).chain([ESQUINA]) {
            if self.sucias & 1 << v == 0 {
                continue;
            }
            self.sucias &= !(1 << v);
            let mut l = self.lienzo(v);
            match v {
                BARRA => self.dibujar_barra(&mut l),
                LUPA => self.l.dibujar(&mut l, &mut self.rollos),
                RINCON => self.h.dibujar(&mut l),
                CHE => self.dibujar_che(&mut l),
                ESQUINA => self.dibujar_esquina(&mut l),
                FOTO => self.dibujar_foto(&mut l),
                _ => unreachable!(),
            }
            olvidar(&self.movidas[v]);
            self.siguen = self.siguen & !(1 << v) | (l.sigue as u32) << v;
            if !self.vistas[v].mostrar(&self.placa, l.capas) {
                self.dentro_de(250, move |i| i.ensuciar(v));
            }
            match v {
                BARRA => self.rodear(),
                ESQUINA => self.mover_umbral(),
                _ => {}
            }
            let falta = self.vistas[v].falta();
            if falta > 0. {
                let t = ahora() + falta as u64 + 20;
                self.asienta[v] = t;
                self.dentro_de(falta as u32 + 25, move |i| {
                    if i.asienta[v] == t {
                        i.vistas[v].asentar(&i.placa);
                        i.reapuntar(v);
                    }
                });
            }
        }
    }
    fn tomar_otra_placa(&mut self) -> bool {
        self.vistas.iter_mut().for_each(Vista::soltar);
        self.placa.soltar();
        let otra = match Placa::nueva() {
            Ok(p) => p,
            Err(e) => {
                if self.sin_placa == 0 {
                    self.sin_placa = ahora();
                    anotar(format!("la placa no contesta: {e}"));
                } else if ahora() - self.sin_placa > 60_000 {
                    ventanas::mostrar_la_de_windows();
                    anotar("hace un minuto que no puedo dibujar: me apago");
                    std::process::exit(1);
                }
                return false;
            }
        };
        self.sin_placa = 0;
        otra.quieta.set(self.placa.quieta.get());
        self.placa = otra;
        self.sucias = (1 << CUANTAS) - 1;
        anotar("la placa se había caído: la tomé de nuevo");
        true
    }
    pub fn lienzo(&self, v: usize) -> Lienzo {
        let encima = self.encima.as_ref().filter(|e| e.0 == v).map(|e| e.1.clone());
        let mut l = Lienzo::nuevo(&self.letras, &self.movidas[v], encima, self.placa.quieta.get());
        l.aprieta = self.apretado.as_ref().filter(|a| a.v == v).map(|a| a.que.clone());
        l
    }

    // --- lo que llega ---

    fn mensaje(&mut self, h: isize, m: u32, w: WPARAM, l: LPARAM) {
        let en = ((l.0 & 0xFFFF) as i16 as f32, (l.0 >> 16 & 0xFFFF) as i16 as f32);
        let v = self.vistas.iter().position(|v| v.h.0 as isize == h);
        match (m, v) {
            (LLEGO, _) => {
                while let Some(f) = proximo_encargo() {
                    f(self);
                }
            }
            (ADELANTE, _) => self.cambio_la_de_adelante(),
            (GLOBO, _) => {
                if agentes::correr_globo(hw(h)) {
                    self.dentro_de(500, move |i| i.mirar_cartel(h, ahora() - 500));
                }
            }
            (WM_TIMER, _) => match w.0 {
                LATIDO => self.latir(),
                CERCA => self.mirar_mouse(),
                LUEGO => {
                    let ya = ahora();
                    let (van, quedan) = std::mem::take(&mut self.luego).into_iter().partition(|x| x.0 <= ya);
                    self.luego = quedan;
                    let mut van: Vec<_> = van;
                    van.sort_by_key(|x| x.0);
                    van.into_iter().for_each(|x| (x.1)(self));
                    self.poner_reloj();
                }
                _ => {}
            },
            (WM_HOTKEY, _) => self.atajo(w.0),
            (WM_DISPLAYCHANGE | WM_DPICHANGED, _) => self.acomodar(),
            (WM_MOUSEMOVE, None) if self.es_el_umbral(h) => self.toco_el_borde(),
            (WM_MOUSEMOVE, Some(v)) => {
                if w.0 & 1 == 0 {
                    self.se_perdio(); // se movió sin nada apretado: lo soltó donde Windows no avisa
                }
                self.movio(v, en)
            }
            (WM_MOUSELEAVE, Some(v)) => {
                if v == LUPA {
                    self.apuntar_en_la_lupa(None, None);
                }
                if self.apretado.is_none() && self.encima.as_ref().is_some_and(|e| e.0 == v) {
                    self.poner_encima(None);
                }
            }
            (WM_LBUTTONDOWN | WM_LBUTTONDBLCLK, Some(v)) => {
                self.movio(v, en);
                let r = self.vistas[v].r;
                if v == LUPA && self.apreto_en_la_lupa(self.vistas[v].en(en.0, en.1, true).map(|b| b.0.que.clone()).as_ref()) {
                    return;
                }
                if let Some((b, x, y)) = self.vistas[v].en(en.0, en.1, true) {
                    let k = self.vistas[v].k;
                    let de = ((en.0 + r.left as f32) / k, (en.1 + r.top as f32) / k);
                    let a = Apretado { v, que: b.que.clone(), m: b.m.corrido(de.0 - x, de.1 - y), de };
                    unsafe { SetCapture(self.vistas[v].h) };
                    self.apreto(&a);
                    self.apretado = Some(a);
                } else {
                    self.apreto_nada(v);
                }
                self.ensuciar(v);
            }
            (WM_LBUTTONUP, Some(v)) => {
                if let Some(a) = self.apretado.take() {
                    _ = unsafe { ReleaseCapture() };
                    self.ensuciar(v);
                    self.solto(&a);
                    if self.soltar_app(true) || self.soltar_lo_que_lleva() || self.soltar_aviso() {
                        return self.movio(v, en); // no fue un toque
                    }
                    let escribia = self.escribiendo();
                    let sigue = matches!(a.que, Que::Clave | Que::H(hora::Toca::Campo | hora::Toca::En(true, _)));
                    if self.vistas[a.v].en(en.0, en.1, true).is_some_and(|b| b.0.que == a.que) {
                        self.tocar(a.que);
                    }
                    if !sigue && escribia.is_some() && self.escribiendo() == escribia {
                        self.soltar_teclado(true); // tocar otra cosa deja de escribir, y eso que se tocó igual anda
                    }
                    self.movio(v, en);
                }
            }
            (WM_CAPTURECHANGED, Some(v)) => {
                if self.apretado.as_ref().is_some_and(|a| a.v == v) {
                    self.se_perdio();
                }
            }
            (WM_RBUTTONUP, Some(v)) if self.apretado.is_none() => {
                let q = self.vistas[v].en(en.0, en.1, true).map(|b| b.0.que.clone());
                self.tocar_con_el_derecho(v, q);
            }
            (WM_MBUTTONUP, Some(v)) => {
                if let Some(q) = self.vistas[v].en(en.0, en.1, true).map(|b| b.0.que.clone()) {
                    self.tocar_con_el_del_medio(q);
                }
            }
            (WM_MOUSEWHEEL, Some(v)) => {
                let r = self.vistas[v].r;
                self.rodar(v, en.0 - r.left as f32, en.1 - r.top as f32, (w.0 >> 16) as i16 as f32 / 120.);
            }
            (WM_KEYDOWN, Some(RINCON)) => self.tecla_en_la_nota(VIRTUAL_KEY(w.0 as u16)),
            (WM_CHAR, Some(RINCON)) => self.letra_en_la_nota(w.0 as u16),
            (WM_KEYDOWN, Some(BARRA)) if self.p.viendo && self.a.clave.is_none() => self.tecla_en_el_celu(VIRTUAL_KEY(w.0 as u16)),
            (WM_CHAR, Some(BARRA)) if self.p.viendo && self.a.clave.is_none() => self.letra_en_el_celu(w.0 as u16),
            (WM_KEYDOWN, Some(BARRA)) => self.tecla_en_la_clave(VIRTUAL_KEY(w.0 as u16)),
            (WM_CHAR, Some(BARRA)) => self.letra_en_la_clave(w.0 as u16),
            (WM_ACTIVATE, Some(BARRA | RINCON)) if w.0 & 0xFFFF == WA_INACTIVE as usize => self.soltar_teclado(false),
            (WM_KEYDOWN, Some(LUPA)) => self.tecla_en_la_lupa(VIRTUAL_KEY(w.0 as u16)),
            (WM_CHAR, Some(LUPA)) => self.letra_en_la_lupa(w.0 as u16),
            (WM_ACTIVATE, Some(LUPA)) if w.0 & 0xFFFF == WA_INACTIVE as usize => self.salio_de_la_lupa(),
            (WM_CLOSE, Some(LUPA)) => self.cerrar_lupa(true),
            (WM_KEYDOWN, Some(CHE)) => self.tecla_en_che(VIRTUAL_KEY(w.0 as u16)),
            (WM_CHAR, Some(CHE)) => self.letra_en_che(w.0 as u16),
            (WM_ACTIVATE, Some(CHE)) if w.0 & 0xFFFF == WA_INACTIVE as usize => self.achicar_che(),
            (WM_CLOSE, Some(CHE)) => self.cerrar_che(true),
            _ if m == con_nombre(0) => self.paso_en_windows(w.0 as u32, l.0),
            _ if m == con_nombre(1) => {
                // El Explorador se reinició: trae su barra de nuevo y se olvidó de quién escuchaba.
                ventanas::esconder_la_de_windows();
                _ = unsafe { RegisterShellHookWindow(self.vistas[BARRA].h) };
            }
            _ if m == con_nombre(2) && mentira::hay().is_some() => self.despues.push(Box::new(|| fotos::retratar(&raiz().join("foto.png").to_string_lossy()))),
            _ => {}
        }
    }

    // --- el mouse ---

    /// Lo que estaba apretado se soltó sin que llegara el aviso, o se lo quedó otro programa: no fue un toque y nada queda agarrado.
    pub fn se_perdio(&mut self) {
        let Some(a) = self.apretado.take() else { return };
        self.solto(&a);
        self.arrepentirse();
        self.dejar_el_aviso();
        if unsafe { GetCapture() } == self.vistas[a.v].h {
            _ = unsafe { ReleaseCapture() };
        }
        self.ensuciar(a.v);
    }

    fn movio(&mut self, v: usize, en: (f32, f32)) {
        if let Some(a) = self.apretado.take() {
            let p = self.raton();
            self.arrastro(&a, p);
            self.apretado.get_or_insert(a);
            return;
        }
        if v == BARRA && self.b.arriba == barra::Arriba::Panel(ajustes::Panel::Tiras) {
            self.ensuciar(v); // su alto depende de dónde está el mouse
        }
        let q = self.vistas[v].en(en.0, en.1, false).map(|b| (b.0.que.clone(), b.0.papel));
        let cursor = match q {
            Some((_, Papel::Campo | Papel::Renglon)) => IDC_IBEAM,
            Some((_, Papel::Corredera(_))) => IDC_HAND,
            _ => IDC_ARROW,
        };
        CURSOR.set(unsafe { LoadCursorW(None, cursor).unwrap_or_default() });
        if v == LUPA {
            self.apuntar_en_la_lupa(Some(en), q.as_ref().map(|q| &q.0));
        }
        self.poner_encima(q.map(|q| (v, q.0)));
        if mentira::hay().is_some() {
            return; // Windows avisaría enseguida que el mouse salió: el de verdad está en otro lado
        }
        let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.vistas[v].h, dwHoverTime: 0 };
        _ = unsafe { TrackMouseEvent(&mut t) };
    }
    /// Algo se corrió abajo del mouse quieto: queda marcado lo que hay ahora ahí.
    fn reapuntar(&mut self, v: usize) {
        let (p, r) = (sistema::raton(), self.vistas[v].r);
        if self.apretado.is_none() && unsafe { WindowFromPoint(p) } == self.vistas[v].h {
            self.movio(v, ((p.x - r.left) as f32, (p.y - r.top) as f32));
        }
    }
    pub fn poner_encima(&mut self, q: Option<(usize, Que)>) {
        if q == self.encima {
            return;
        }
        for v in [&q, &self.encima].into_iter().flatten().map(|x| x.0).collect::<Vec<_>>() {
            self.ensuciar(v);
        }
        self.encima = q;
        if let Some((_, q)) = self.encima.clone() {
            self.entro(q);
        }
    }

    pub fn vestida(&mut self, id: u64, f: Option<Arc<Foto>>) {
        let igual = |a: &ventanas::App| a.cargado && a.icono.as_ref().map(|x| &x.px) == f.as_ref().map(|x| &x.px);
        if let Some(a) = self.ventanas.apps.iter_mut().find(|a| a.id == id && !igual(a)) {
            (a.icono, a.cargado) = (f, true);
            self.ensuciar(BARRA);
        }
    }
}

/// El dibujo de lo que sea: un proyecto de T3 («t3:»), lo que un archivo tiene adentro («ver:»), un sitio o algo que Windows sabe dibujar. Tarda: se
/// pide aparte.
pub fn retrato(que: &str) -> Option<Arc<Foto>> {
    match que.split_once(':') {
        Some(("t3", p)) => t3::icono(p),
        Some(("ver", r)) => sistema::icono(r, 64, true),
        _ if que.contains("://") => None,
        _ => sistema::icono(que, 64, false),
    }
}
