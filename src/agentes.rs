//! Para quien trabaja con agentes en su propia PC, si `config.json` lo pide: el Chrome que comparten vive fuera de la pantalla y sin botón,
//! y las terminales que abren solos no saltan a la cara.
use crate::config::config;
use crate::sistema::*;
use crate::util::*;
use crate::vista::pantalla;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

const LEJOS: i32 = -6000;
const CROMO: &str = "Chrome_WidgetWin_1";
/// Lo que ocupan las pestañas: cuando se la trae no se ven, porque su cruz cerraría las de todos.
const PESTANAS: i32 = 42;

pub fn hay() -> bool {
    config("chrome_de_agentes").si()
}
/// Helium también se llama chrome.exe.
pub fn de_google(ruta: &str) -> bool {
    ruta.to_ascii_lowercase().ends_with(r"\google\chrome\application\chrome.exe")
}
/// Es el que usa el perfil de siempre: los que maneja un programa llevan su propia carpeta.
pub fn es(pid: u32) -> bool {
    if !hay() || !de_google(&ruta(pid)) {
        return false;
    }
    let l = linea(pid);
    !l.is_empty() && !l.contains("--user-data-dir") && !l.contains("--type=")
}
fn suya(h: HWND) -> bool {
    clase(h) == CROMO && titulo(h).ends_with("Google Chrome") && es(pid(h))
}
/// Una minimizada también está lejos, pero ésa la minimizó uno.
pub fn escondida(h: HWND) -> bool {
    lugar(h).is_some_and(|r| r.right <= LEJOS + 3000) && !unsafe { IsIconic(h) }.as_bool()
}
/// La de uno, a la vista.
pub fn de_uno(h: HWND) -> bool {
    hay() && suya(h) && !escondida(h)
}
fn tamano() -> (i32, i32) {
    let (w, h) = pantalla();
    (w, h - 40)
}
/// Al reiniciar, Chrome devuelve la escondida a la pantalla: clavada en la esquina y con su tamaño de siempre.
pub fn volvio(h: HWND) -> bool {
    let (w, a) = tamano();
    !unsafe { IsZoomed(h) }.as_bool() && lugar(h) == Some(RECT { left: 0, top: 0, right: w, bottom: a })
}

/// Un diálogo o un globo («¿Deseas abandonar el sitio?», las descargas) de una ventana escondida: Chrome lo trae a la pantalla.
/// Va con su ventana, donde el agente lo contesta igual. Dice si era uno.
pub fn correr_globo(h: HWND) -> bool {
    unsafe {
        if clase(h) == CROMO
            && let Ok(d) = GetWindow(h, GW_OWNER)
            && IsWindowVisible(h).as_bool()
            && escondida(d)
        {
            if !escondida(h) {
                _ = SetWindowPos(h, None, LEJOS + 60, 60, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
            }
            return true;
        }
    }
    false
}
/// Espera respuesta: su ventana está trabada, y con ella todas las de ese Chrome, también las de uno. Un globo no traba nada.
pub fn cartel(h: HWND) -> bool {
    unsafe { IsWindowVisible(h).as_bool() && GetWindow(h, GW_OWNER).is_ok_and(|d| escondida(d) && !IsWindowEnabled(d).as_bool()) }
}
/// Los que ya estaban.
pub fn globos() -> Vec<isize> {
    let mut v = vec![];
    if hay() {
        cada_ventana(|h| {
            if correr_globo(h) {
                v.push(h.0 as isize);
            }
            true
        });
    }
    v
}

fn cada_una(mut f: impl FnMut(HWND) -> bool) {
    cada_ventana(|h| !unsafe { IsWindowVisible(h) }.as_bool() || !suya(h) || f(h));
}
pub fn esconder_las_que_volvieron() {
    if hay() {
        CHROME.pedir(|| {
            cada_una(|h| {
                if volvio(h) {
                    esconder(h);
                }
                true
            })
        });
    }
}
/// Chrome abre las pestañas nuevas en la última ventana que tuvo el foco. Cuando uno deja la suya se le hace creer que fue la escondida,
/// sin darle el foco: si no, las de los agentes le caen encima.
pub fn primera() {
    if hay() {
        CHROME.pedir(|| {
            cada_una(|h| {
                if !escondida(h) {
                    return true;
                }
                for a in [1, 0] {
                    unsafe { SendMessageTimeoutW(h, WM_ACTIVATE, WPARAM(a), LPARAM(0), SMTO_ABORTIFHUNG, 1000, None) };
                }
                false
            })
        });
    }
}

/// Lo que se le pide a ese Chrome va de a uno y aparte: si está trabado, la barra no lo espera.
static CHROME: Fila = Fila::nueva("chrome de agentes");

pub fn esconder(h: HWND) {
    let h = h.0 as isize;
    CHROME.pedir(move || unsafe {
        let h = hw(h);
        SetWindowRgn(h, None, false);
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
        let (fuera, barra) = (WS_EX_TOOLWINDOW.0 as isize, WS_EX_APPWINDOW.0 as isize);
        if ex & fuera == 0 {
            _ = ShowWindow(h, SW_HIDE);
            SetWindowLongPtrW(h, GWL_EXSTYLE, (ex | fuera) & !barra);
        }
        let (w, a) = tamano();
        let p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, showCmd: SW_SHOWNOACTIVATE.0 as u32, rcNormalPosition: RECT { left: LEJOS, top: 0, right: LEJOS + w, bottom: a }, ..Default::default() };
        _ = SetWindowPlacement(h, &p);
        _ = SetWindowPos(h, None, LEJOS, 0, w, a, SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW);
    });
}
/// La trae del mismo tamaño, así a ningún agente se le mueve la página, y recortada debajo de las pestañas.
pub fn mostrar(h: HWND) {
    let (h, (w, a)) = (h.0 as isize, tamano());
    CHROME.pedir(move || unsafe {
        let h = hw(h);
        _ = SetWindowPos(h, None, 0, 8 - PESTANAS, w, a, SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        SetWindowRgn(h, Some(CreateRoundRectRgn(16, PESTANAS, w - 16, a - 8, 28, 28)), true);
        _ = SetForegroundWindow(h);
    });
}

/// Quedó casi afuera: Chrome abre las nuevas al lado de la escondida.
pub fn afuera(h: HWND) -> bool {
    lugar(h).is_some_and(|r| r.right < 400 || r.left > pantalla().0 - 400)
}
pub fn a_pantalla(h: HWND) {
    let (h, (w, a)) = (h.0 as isize, tamano());
    CHROME.pedir(move || unsafe {
        let h = hw(h);
        _ = SetWindowPos(h, None, 120, 60, w - 240, a - 140, SWP_NOZORDER | SWP_SHOWWINDOW);
        _ = ShowWindow(h, SW_MAXIMIZE);
        _ = SetForegroundWindow(h);
    });
}

/// Deja adelante la pestaña que tiene ese título y dice en qué ventana está; cero si ya la cerraron. Tarda: se pide aparte.
pub fn con_pestana(cual: &str) -> isize {
    let cual = cual.to_lowercase();
    let mut es = 0;
    cada_una(|h| {
        match unsafe { elegir_pestana(h, &cual) } {
            Ok(true) => es = h.0 as isize,
            Ok(false) => {}
            Err(e) => anotar(format!("pestaña: {e}")),
        }
        es == 0
    });
    es
}
unsafe fn elegir_pestana(h: HWND, cual: &str) -> Result<bool> {
    unsafe {
        let u: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
        let solapa = u.CreatePropertyCondition(UIA_ControlTypePropertyId, &UIA_TabItemControlTypeId.0.into())?;
        let todas = u.ElementFromHandle(h)?.FindAll(TreeScope_Descendants, &solapa)?;
        for i in 0..todas.Length()? {
            let t = todas.GetElement(i)?;
            if String::from_utf16_lossy(&t.CurrentName()?).to_lowercase().contains(cual) {
                t.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)?.Select()?;
                return Ok(true);
            }
        }
        Ok(false)
    }
}

/// Una terminal que abrió un agente o una tarea se esconde. La que abre uno, no.
pub fn mirar_terminal(h: HWND) {
    let nuestros = config("terminales_de_agentes").lista();
    if nuestros.is_empty() || clase(h) != "ConsoleWindowClass" {
        return;
    }
    let h = h.0 as isize;
    aparte(move || {
        let h = HWND(h as _);
        let todos = procesos();
        let (mut p, mut cadena, mut lineas) = (pid(h), vec![], vec![]);
        for i in 0..12 {
            let Some(x) = todos.get(&p) else { break }; // huérfana: la abrió algo que ya no está
            let exe = x.exe.to_lowercase();
            cadena.push(format!("{}({p})", x.exe));
            if i < 3 {
                lineas.push(crate::procesos::scripts(&linea(p)));
            }
            if nuestros.iter().any(|n| n.texto() == exe) {
                break;
            }
            if exe == "explorer.exe" || exe == "isla.exe" {
                return; // la abrió uno, desde el escritorio o desde acá
            }
            p = x.padre;
        }
        _ = unsafe { ShowWindowAsync(h, SW_HIDE) };
        // Para arreglarla donde nace: qué la abrió y con qué script. La orden entera no, que puede llevar una clave.
        agregar("terminales.tsv", &format!("{}\t{}\t{}", ya_dice(), cadena.join(" < "), lineas.join(" || ")));
    });
}
