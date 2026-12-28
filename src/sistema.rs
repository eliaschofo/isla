//! Lo que se le pregunta y se le pide a Windows. Nada de esto sabe de la isla.
use crate::imagen;
use crate::lienzo::Foto;
use crate::mentira;
use crate::util::*;
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::Arc;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Security::Credentials::*;
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::ProcessStatus::QueryWorkingSet;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::PropertiesSystem::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

// --- ventanas ---

pub fn titulo(h: HWND) -> String {
    let mut b = [0; 512];
    let n = unsafe { GetWindowTextW(h, &mut b) };
    String::from_utf16_lossy(&b[..n as usize])
}
pub fn clase(h: HWND) -> String {
    let mut b = [0; 128];
    let n = unsafe { GetClassNameW(h, &mut b) };
    String::from_utf16_lossy(&b[..n as usize])
}
pub fn pid(h: HWND) -> u32 {
    let mut p = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut p)) };
    p
}
/// Existe pero no se ve: está en otro escritorio o la app la tiene suspendida.
pub fn tapada(h: HWND) -> bool {
    let mut v = 0u32;
    unsafe { DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut v as *mut _ as *mut _, 4).is_ok() && v != 0 }
}
pub fn lugar(h: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(h, &mut r).ok()? };
    Some(r)
}
pub fn raton() -> POINT {
    if let Some(m) = mentira::hay() {
        return m.raton();
    }
    let mut p = POINT::default();
    _ = unsafe { GetCursorPos(&mut p) };
    p
}
/// Con los botones del mouse dados vuelta, Windows cuenta los de verdad.
fn cual(t: VIRTUAL_KEY) -> i32 {
    let vuelta = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    (match t {
        VK_LBUTTON if vuelta => VK_RBUTTON,
        VK_RBUTTON if vuelta => VK_LBUTTON,
        _ => t,
    })
    .0 as i32
}
pub fn apretada(t: VIRTUAL_KEY) -> bool {
    mentira::hay().map_or_else(|| unsafe { GetAsyncKeyState(cual(t)) as u16 & 0x8000 != 0 }, |m| m.apretada(t))
}
/// Apretada ahora o desde la última vez que se preguntó.
pub fn se_apreto(t: VIRTUAL_KEY) -> bool {
    mentira::hay().map_or_else(|| unsafe { GetAsyncKeyState(cual(t)) as u16 & 0x8001 != 0 }, |m| m.se_apreto(t))
}
pub fn adelante() -> HWND {
    mentira::hay().map_or_else(|| unsafe { GetForegroundWindow() }, |m| m.adelante())
}
/// Está la pantalla de entrar.
pub fn trabada() -> bool {
    let h = adelante();
    h.is_invalid() || ruta(pid(h)).to_lowercase().ends_with(r"\lockapp.exe")
}
/// De la más reciente a la más vieja, hasta que `f` diga que no.
pub fn cada_ventana(mut f: impl FnMut(HWND) -> bool) {
    unsafe extern "system" fn paso(h: HWND, l: LPARAM) -> BOOL {
        let f = unsafe { &mut *(l.0 as *mut &mut dyn FnMut(HWND) -> bool) };
        f(h).into()
    }
    let mut f: &mut dyn FnMut(HWND) -> bool = &mut f;
    _ = unsafe { EnumWindows(Some(paso), LPARAM(&mut f as *mut _ as isize)) };
}
/// La trae adelante, también si estaba minimizada.
pub fn traer(h: HWND) {
    if let Some(m) = mentira::hay() {
        return m.traer(h);
    }
    unsafe {
        if IsIconic(h).as_bool() {
            _ = ShowWindowAsync(h, SW_RESTORE);
        }
        if !SetForegroundWindow(h).as_bool() {
            SwitchToThisWindow(h, true);
        }
    }
}
pub fn cerrar(h: HWND) {
    _ = unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) };
}
/// Un movimiento de cero: ni se nota, pero Windows sólo le deja cambiar la ventana de adelante al que tuvo la última entrada.
pub fn pedir_turno() {
    unsafe { mouse_event(MOUSEEVENTF_MOVE, 0, 0, 0, 0) };
}
/// Windows y otra tecla, como si se apretaran.
pub fn tecla_con_windows(t: VIRTUAL_KEY) {
    unsafe {
        for (t, como) in [(VK_LWIN, KEYBD_EVENT_FLAGS(0)), (t, KEYBD_EVENT_FLAGS(0)), (t, KEYEVENTF_KEYUP), (VK_LWIN, KEYEVENTF_KEYUP)] {
            keybd_event(t.0 as u8, 0, como, 0);
        }
    }
}
/// Hace cuántos segundos que nadie toca el teclado ni el mouse.
pub fn quieto() -> u32 {
    if mentira::hay().is_some() { 0 } else { sin_tocar() / 1000 } // el de la prueba está ahí
}
/// Lo mismo, en milésimas.
pub fn sin_tocar() -> u32 {
    if let Some(m) = mentira::hay() {
        return m.sin_tocar();
    }
    let mut t = LASTINPUTINFO { cbSize: 8, dwTime: 0 };
    if unsafe { GetLastInputInfo(&mut t) }.as_bool() { (ahora() as u32).wrapping_sub(t.dwTime) } else { 0 }
}

// --- abrir ---

/// De la web. Lo que llega de afuera (una cita, un aviso) se abre sólo si lo es: cualquier otra cosa, Windows la ejecuta.
pub fn es_web(que: &str) -> bool {
    ["https://", "http://"].iter().any(|p| que.get(..p.len()).is_some_and(|x| x.eq_ignore_ascii_case(p)))
}
pub fn abrir(que: &str, con: &str) -> bool {
    unsafe {
        _ = AllowSetForegroundWindow(ASFW_ANY);
        let (q, c) = (wide(que), wide(con));
        let mut i = SHELLEXECUTEINFOW { cbSize: size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC, lpFile: pcw(&q), lpParameters: pcw(&c), nShow: SW_SHOWNORMAL.0, ..Default::default() };
        match ShellExecuteExW(&mut i) {
            Ok(()) => true,
            Err(e) => {
                let que = que.split_once("://").map_or(que.into(), |(a, b)| format!("{a}://{}", b.split(['/', '?', '#']).next().unwrap_or(""))); // la dirección lleva lo que uno buscó
                anotar(format!("no pude abrir {que}: {e}"));
                false
            }
        }
    }
}

// --- procesos ---

struct Suelto(HANDLE);
impl Drop for Suelto {
    fn drop(&mut self) {
        _ = unsafe { CloseHandle(self.0) };
    }
}
fn proceso(pid: u32, acceso: PROCESS_ACCESS_RIGHTS) -> Option<Suelto> {
    unsafe { OpenProcess(acceso, false, pid).ok().map(Suelto) }
}

/// Con qué archivo se abrió.
pub fn ruta(pid: u32) -> String {
    let Some(h) = proceso(pid, PROCESS_QUERY_LIMITED_INFORMATION) else { return String::new() };
    let (mut b, mut n) = ([0; 1024], 1024);
    unsafe { if QueryFullProcessImageNameW(h.0, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).is_ok() { String::from_utf16_lossy(&b[..n as usize]) } else { String::new() } }
}
/// El nombre de la app si vino empaquetada: su ruta cambia con cada versión y el nombre no.
pub fn id_de_programa(pid: u32) -> String {
    let Some(h) = proceso(pid, PROCESS_QUERY_LIMITED_INFORMATION) else { return String::new() };
    let (mut b, mut n) = ([0; 512], 512);
    unsafe { if GetApplicationUserModelId(h.0, &mut n, Some(PWSTR(b.as_mut_ptr()))) == ERROR_SUCCESS { de_wide(&b) } else { String::new() } }
}

#[link(name = "ntdll", kind = "raw-dylib")]
unsafe extern "system" {
    fn NtQueryInformationProcess(h: HANDLE, que: i32, b: *mut c_void, n: u32, leidos: *mut u32) -> i32;
}

/// La línea con la que se abrió; vacía si no se puede leer.
pub fn linea(pid: u32) -> String {
    let Some(h) = proceso(pid, PROCESS_QUERY_LIMITED_INFORMATION) else { return String::new() };
    let mut b = vec![0u64; 8200];
    let mut n = 0;
    unsafe {
        if NtQueryInformationProcess(h.0, 60, b.as_mut_ptr() as _, 65600, &mut n) != 0 {
            return String::new();
        }
        let u = &*(b.as_ptr() as *const UNICODE_STRING);
        if u.Length == 0 || u.Buffer.is_null() { String::new() } else { String::from_utf16_lossy(std::slice::from_raw_parts(u.Buffer.0, u.Length as usize / 2)) }
    }
}

/// Una variable del entorno con el que se abrió un programa; sin nombre, la carpeta en la que está. Del resto no sale nada: ahí viajan claves.
pub fn de_entorno(pid: u32, variable: &str) -> String {
    fn va(pid: u32, variable: &str) -> Option<String> {
        let h = proceso(pid, PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ)?;
        let leer = |a: u64, n: usize| {
            let mut b = vec![0u8; n];
            (a != 0 && unsafe { ReadProcessMemory(h.0, a as _, b.as_mut_ptr() as _, n, None).is_ok() }).then_some(b)
        };
        let u64_en = |b: &[u8], i: usize| u64::from_le_bytes(b[i..i + 8].try_into().unwrap());
        let texto = |b: &[u8]| String::from_utf16_lossy(&b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>());
        let mut basico = [0u64; 6];
        let mut n = 0;
        if unsafe { NtQueryInformationProcess(h.0, 0, basico.as_mut_ptr() as _, 48, &mut n) } != 0 {
            return None;
        }
        let d = leer(u64_en(&leer(basico[1] + 0x20, 8)?, 0), 0x3F8)?;
        if variable.is_empty() {
            return Some(texto(&leer(u64_en(&d, 0x40), u16::from_le_bytes([d[0x38], d[0x39]]) as usize)?));
        }
        let n = u64_en(&d, 0x3F0);
        if n == 0 || n > 1 << 20 {
            return None;
        }
        let e = texto(&leer(u64_en(&d, 0x80), n as usize)?);
        e.split('\0').find_map(|x| x.strip_prefix(variable)?.strip_prefix('=').map(str::to_string))
    }
    va(pid, variable).unwrap_or_default()
}

pub struct Proceso {
    pub padre: u32,
    pub exe: String,
}
pub fn procesos() -> HashMap<u32, Proceso> {
    let mut d = HashMap::new();
    unsafe {
        let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).map(Suelto) else { return d };
        let mut p = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut hay = Process32FirstW(s.0, &mut p).is_ok();
        while hay {
            d.insert(p.th32ProcessID, Proceso { padre: p.th32ParentProcessID, exe: de_wide(&p.szExeFile) });
            hay = Process32NextW(s.0, &mut p).is_ok();
        }
    }
    d
}

/// Con el procesador lleno, la isla pasa primero. El piso de memoria es lo que después puede clavar.
pub fn apurarse() {
    unsafe {
        let yo = GetCurrentProcess();
        _ = SetPriorityClass(yo, HIGH_PRIORITY_CLASS);
        _ = SetProcessWorkingSetSizeEx(yo, 96 << 20, 256 << 20, QUOTA_LIMITS_HARDWS_MIN_ENABLE | QUOTA_LIMITS_HARDWS_MAX_DISABLE);
    }
}
/// Lo que ya usó se queda en memoria. Con el piso solo no alcanza: con la PC llena Windows la achica igual, y abrir algo después de un rato lo va a buscar al disco.
pub fn clavar() {
    let mut b = vec![0usize; 65536]; // la primera dice cuántas son; las demás, qué páginas tiene adentro
    unsafe {
        if QueryWorkingSet(GetCurrentProcess(), b.as_mut_ptr() as _, (b.len() * 8) as u32).is_err() {
            return;
        }
        let n = b[0].min(b.len() - 1);
        let p = &mut b[1..=n];
        p.iter_mut().for_each(|x| *x >>= 12);
        p.sort_unstable();
        let mut i = 0;
        while i < n {
            let mut j = i + 1;
            while j < n && p[j] == p[j - 1] + 1 {
                j += 1;
            }
            _ = VirtualLock((p[i] << 12) as _, (j - i) << 12);
            i = j;
        }
    }
}

// --- lo que el Explorador sabe de las cosas ---

/// Cualquier cosa que el Explorador sepa mostrar: un archivo, una carpeta o una app («shell:AppsFolder\…»).
pub fn cosa(ruta: &str) -> Option<IShellItem2> {
    let r = wide(ruta);
    unsafe { SHCreateItemFromParsingName(pcw(&r), None).ok() }
}
/// Lo que hay adentro de una carpeta, también de las que son sólo de Windows, como la de las apps.
pub fn adentro_de(carpeta: &str, mut f: impl FnMut(&IShellItem)) {
    let mut va = || -> Result<()> {
        unsafe {
            let e: IEnumShellItems = cosa(carpeta).ok_or_else(Error::empty)?.BindToHandler(None, &BHID_EnumItems)?;
            loop {
                let mut uno = [None];
                e.Next(&mut uno, None)?;
                match uno[0].take() {
                    Some(c) => f(&c),
                    None => return Ok(()),
                }
            }
        }
    };
    if let Err(e) = va() {
        anotar(format!("no pude ver {carpeta}: {e}"));
    }
}
pub fn se_llama(c: &IShellItem, como: SIGDN) -> String {
    unsafe { c.GetDisplayName(como) }.map(prestado).unwrap_or_default()
}
fn dato(ruta: &str, de: u128, cual: u32) -> String {
    let k = PROPERTYKEY { fmtid: GUID::from_u128(de), pid: cual };
    cosa(ruta).and_then(|c| unsafe { c.GetString(&k).ok() }).map(prestado).unwrap_or_default()
}
const ID_DE_APP: u128 = 0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3;
/// De un atajo o de una app: qué programa abre, con qué órdenes, cómo la llama Windows y cómo se llama. Vacío si no lo tiene.
pub fn destino_de(l: &str) -> String {
    dato(l, 0xB9B4B3FC_2B51_4A42_B5D8_324146AFCF25, 2)
}
pub fn ordenes_de(l: &str) -> String {
    dato(l, 0x436F2667_14E2_4FEB_B30A_146C53B5B674, 100)
}
pub fn id_de(l: &str) -> String {
    dato(l, ID_DE_APP, 5)
}
pub fn nombre_de(l: &str) -> String {
    dato(l, 0xB725F130_47EF_101A_A5F1_02608C9EEBAC, 10)
}
/// El nombre con el que Windows junta las ventanas de una app en la barra.
pub fn id_de_app(h: HWND) -> String {
    unsafe {
        let Ok(p) = SHGetPropertyStoreForWindow::<IPropertyStore>(h) else { return String::new() };
        let k = PROPERTYKEY { fmtid: GUID::from_u128(ID_DE_APP), pid: 5 };
        let Ok(v) = p.GetValue(&k) else { return String::new() };
        if v.is_empty() { String::new() } else { PropVariantToStringAlloc(&v).map(prestado).unwrap_or_default() }
    }
}

/// El dibujo de un programa o de una app. Con `adentro`, de una foto o un video se ve lo que tiene.
pub fn icono(ruta: &str, lado: i32, adentro: bool) -> Option<Arc<Foto>> {
    let r = wide(ruta);
    unsafe {
        let f: IShellItemImageFactory = SHCreateItemFromParsingName(pcw(&r), None).ok()?;
        let pedir = || f.GetImage(SIZE { cx: lado, cy: lado }, if adentro { SIIGBF_RESIZETOFIT } else { SIIGBF_ICONONLY });
        // Con la PC llena a veces contesta que no y al rato sí.
        let b = pedir().or_else(|_| {
            Sleep(250);
            pedir()
        });
        let b = b.inspect_err(|e| anotar(format!("sin ícono, {e}: {ruta}"))).ok()?;
        let foto = de_mapa(b);
        _ = DeleteObject(b.into());
        if adentro { foto } else { foto.map(justa) }
    }
}
/// Un dibujo como lo quiere el Windows de antes.
pub fn a_mapa(f: &Foto) -> Option<HBITMAP> {
    let como = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: f.w as i32, biHeight: -(f.h as i32), biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
    let mut bits = std::ptr::null_mut();
    unsafe {
        let b = CreateDIBSection(None, &como, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        std::ptr::copy_nonoverlapping(f.px.as_ptr(), bits as *mut u8, f.px.len());
        Some(b)
    }
}
/// Lo que muestra la pantalla en ese pedazo, uno de cada nueve puntos.
pub fn lo_que_se_ve(x: i32, y: i32, w: i32, h: i32) -> Vec<u32> {
    unsafe {
        let pantalla = GetDC(None);
        let d = CreateCompatibleDC(Some(pantalla));
        let como = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let (mut bits, mut v) = (std::ptr::null_mut(), vec![]);
        if let Ok(b) = CreateDIBSection(Some(d), &como, DIB_RGB_COLORS, &mut bits, None, 0) {
            let era = SelectObject(d, b.into());
            if BitBlt(d, 0, 0, w, h, Some(pantalla), x, y, SRCCOPY).is_ok() {
                let p = std::slice::from_raw_parts(bits as *const u32, (w * h) as usize);
                v = (0..h).step_by(3).flat_map(|j| (0..w).step_by(3).map(move |i| p[(j * w + i) as usize])).collect();
            }
            SelectObject(d, era);
            _ = DeleteObject(b.into());
        }
        _ = DeleteDC(d);
        ReleaseDC(None, pantalla);
        v
    }
}
/// Los puntos de un mapa de bits de Windows, que vienen de abajo para arriba.
pub fn de_mapa(b: HBITMAP) -> Option<Arc<Foto>> {
    unsafe {
        let mut m = BITMAP::default();
        if GetObjectW(b.into(), size_of::<BITMAP>() as i32, Some(&mut m as *mut _ as *mut _)) == 0 || m.bmBitsPixel != 32 || m.bmBits.is_null() {
            return None;
        }
        let (w, h, paso) = (m.bmWidth as usize, m.bmHeight as usize, m.bmWidthBytes as usize);
        let mut px = Vec::with_capacity(w * h * 4);
        for y in (0..h).rev() {
            px.extend_from_slice(std::slice::from_raw_parts((m.bmBits as *const u8).add(y * paso), w * 4));
        }
        // Hay íconos que llegan sin multiplicar por su transparencia: tomados como los demás, el borde queda blanco entero y el dibujo engorda.
        if px.chunks_exact(4).any(|p| p[0].max(p[1]).max(p[2]) > p[3]) {
            for p in px.chunks_exact_mut(4) {
                let a = p[3] as u32;
                p[..3].iter_mut().for_each(|c| *c = ((*c as u32 * a + 127) / 255) as u8);
            }
        }
        Some(Foto::nueva(w as u32, h as u32, px))
    }
}
/// Una marca suelta en medio de mucho aire se ve más chica que las demás: se le recorta lo que sobra.
fn justa(f: Arc<Foto>) -> Arc<Foto> {
    let (w, h) = (f.w as usize, f.h as usize);
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for (i, p) in f.px.chunks_exact(4).enumerate().filter(|(_, p)| p[3] > 24) {
        _ = p;
        (x0, x1, y0, y1) = (x0.min(i % w), x1.max(i % w + 1), y0.min(i / w), y1.max(i / w + 1));
    }
    let mide = x1.max(x0) - x0;
    let mide = mide.max(y1.max(y0) - y0);
    if w != h || mide == 0 || mide * 5 >= w * 4 {
        return f;
    }
    let l = (mide as f32 / 0.92).round() as usize;
    let (x, y) = (((x0 + x1).saturating_sub(l) / 2).min(w - l), ((y0 + y1).saturating_sub(l) / 2).min(h - l));
    Foto::nueva(l as u32, l as u32, (y..y + l).flat_map(|r| f.px[(r * w + x) * 4..(r * w + x + l) * 4].iter().copied()).collect())
}
/// El ícono que trae puesto la ventana, para lo que no tiene uno propio en disco.
pub fn icono_de_ventana(h: HWND) -> Option<Arc<Foto>> {
    unsafe {
        let mut i = 0;
        SendMessageTimeoutW(h, WM_GETICON, WPARAM(1), LPARAM(0), SMTO_ABORTIFHUNG, 200, Some(&mut i));
        if i == 0 {
            i = GetClassLongPtrW(h, GCLP_HICON);
        }
        if i == 0 { None } else { imagen::de_icono(HICON(i as _)) }
    }
}

// --- claves y portapapeles ---

/// Lo guardado en el Administrador de credenciales con ese nombre; vacío si no está.
pub fn credencial(nombre: &str) -> String {
    let n = wide(nombre);
    let mut c = std::ptr::null_mut();
    unsafe {
        if CredReadW(pcw(&n), CRED_TYPE_GENERIC, None, &mut c).is_err() {
            return String::new();
        }
        let x = &*c;
        let s = if x.CredentialBlobSize == 0 { String::new() } else { String::from_utf8_lossy(std::slice::from_raw_parts(x.CredentialBlob, x.CredentialBlobSize as usize)).into_owned() };
        CredFree(c as _);
        s
    }
}

fn poner(formato: u32, b: &[u8]) -> bool {
    unsafe {
        let Ok(g) = GlobalAlloc(GMEM_MOVEABLE, b.len()) else { return false };
        std::ptr::copy_nonoverlapping(b.as_ptr(), GlobalLock(g) as *mut u8, b.len());
        _ = GlobalUnlock(g);
        SetClipboardData(formato, Some(HANDLE(g.0))).is_ok()
    }
}
/// Otro programa lo puede tener agarrado un momento.
fn abrir_portapapeles(h: Option<HWND>) -> bool {
    (0..20).any(|i| unsafe {
        if i > 0 {
            Sleep(10);
        }
        OpenClipboard(h).is_ok()
    })
}
/// Con `secreto`, no queda en el historial ni va a la nube.
pub fn copiar(h: HWND, t: &str, secreto: bool) -> bool {
    unsafe {
        if !abrir_portapapeles(Some(h)) {
            return false;
        }
        _ = EmptyClipboard();
        if secreto {
            for f in [w!("ExcludeClipboardContentFromMonitorProcessing"), w!("CanIncludeInClipboardHistory"), w!("CanUploadToCloudClipboard")] {
                poner(RegisterClipboardFormatW(f), &[0; 4]);
            }
        }
        let b: Vec<u8> = wide(t).iter().flat_map(|c| c.to_le_bytes()).collect();
        let bien = poner(13, &b);
        _ = CloseClipboard();
        bien
    }
}
/// El texto que hay para pegar. A veces lo escribe recién ahí el programa de donde se copió: si está trabado no se lo espera más que esto.
pub fn pegar() -> String {
    let (s, r) = std::sync::mpsc::channel();
    hilo("pegar", move || _ = s.send(lo_copiado()));
    r.recv_timeout(std::time::Duration::from_millis(600)).unwrap_or_default()
}
fn lo_copiado() -> String {
    unsafe {
        if !abrir_portapapeles(None) {
            return String::new();
        }
        let mut s = String::new();
        if let Ok(x) = GetClipboardData(13) {
            let g = HGLOBAL(x.0);
            let p = GlobalLock(g) as *const u16;
            if !p.is_null() {
                s = de_wide(std::slice::from_raw_parts(p, GlobalSize(g) / 2));
                _ = GlobalUnlock(g);
            }
        }
        _ = CloseClipboard();
        s
    }
}

// --- SQLite, el que trae Windows ---

#[link(name = "winsqlite3", kind = "raw-dylib")]
unsafe extern "C" {
    fn sqlite3_open_v2(ruta: *const u8, db: *mut *mut c_void, como: i32, vfs: *const u8) -> i32;
    fn sqlite3_close_v2(db: *mut c_void) -> i32;
    fn sqlite3_busy_timeout(db: *mut c_void, ms: i32) -> i32;
    fn sqlite3_prepare_v2(db: *mut c_void, sql: *const u8, n: i32, s: *mut *mut c_void, resto: *mut *const u8) -> i32;
    fn sqlite3_step(s: *mut c_void) -> i32;
    fn sqlite3_finalize(s: *mut c_void) -> i32;
    fn sqlite3_reset(s: *mut c_void) -> i32;
    fn sqlite3_column_count(s: *mut c_void) -> i32;
    fn sqlite3_column_text(s: *mut c_void, i: i32) -> *const u8;
    fn sqlite3_column_bytes(s: *mut c_void, i: i32) -> i32;
    fn sqlite3_bind_text(s: *mut c_void, i: i32, t: *const u8, n: i32, suelta: isize) -> i32;
}

/// Una base nueva con una tabla. `f` recibe con qué sumarle cada fila.
pub fn base_nueva(archivo: &str, tabla: &str, fila: &str, f: impl FnOnce(&mut dyn FnMut(&[&str]))) -> bool {
    let (a, fila) = (format!("{archivo}\0"), format!("{fila}\0"));
    unsafe {
        let mut db = std::ptr::null_mut();
        let mut bien = sqlite3_open_v2(a.as_ptr(), &mut db, 6, std::ptr::null()) == 0;
        let correr = |sql: &str| {
            let (sql, mut s) = (format!("{sql}\0"), std::ptr::null_mut());
            let r = sqlite3_prepare_v2(db, sql.as_ptr(), -1, &mut s, std::ptr::null_mut()) == 0 && [100, 101].contains(&sqlite3_step(s));
            sqlite3_finalize(s);
            r
        };
        let mut s = std::ptr::null_mut();
        bien = bien && correr("pragma journal_mode=off") && correr("begin") && correr(tabla) && sqlite3_prepare_v2(db, fila.as_ptr(), -1, &mut s, std::ptr::null_mut()) == 0;
        if bien {
            f(&mut |son| {
                for (i, x) in son.iter().enumerate() {
                    sqlite3_bind_text(s, i as i32 + 1, x.as_ptr(), x.len() as i32, -1);
                }
                sqlite3_step(s);
                sqlite3_reset(s);
            });
        }
        sqlite3_finalize(s);
        bien = bien && correr("commit");
        sqlite3_close_v2(db);
        bien
    }
}

/// Una consulta de sólo lectura. Nada es que no se pudo, que no es lo mismo que no haya nada.
pub fn consultar(archivo: &str, sql: &str, con: &[&str]) -> Option<Vec<Vec<String>>> {
    let uri = format!("file:{}?mode=ro\0", archivo.replace('\\', "/").replace(' ', "%20"));
    let sql = format!("{sql}\0");
    unsafe {
        let mut db = std::ptr::null_mut();
        if sqlite3_open_v2(uri.as_ptr(), &mut db, 0x41, std::ptr::null()) != 0 {
            sqlite3_close_v2(db);
            return None;
        }
        sqlite3_busy_timeout(db, 1500);
        let mut s = std::ptr::null_mut();
        let mut filas = None;
        if sqlite3_prepare_v2(db, sql.as_ptr(), -1, &mut s, std::ptr::null_mut()) == 0 {
            for (i, x) in con.iter().enumerate() {
                sqlite3_bind_text(s, i as i32 + 1, x.as_ptr(), x.len() as i32, -1);
            }
            let mut van = vec![];
            let fin = loop {
                match sqlite3_step(s) {
                    100 => van.push(
                        (0..sqlite3_column_count(s))
                            .map(|i| {
                                let t = sqlite3_column_text(s, i);
                                if t.is_null() { String::new() } else { String::from_utf8_lossy(std::slice::from_raw_parts(t, sqlite3_column_bytes(s, i) as usize)).into_owned() }
                            })
                            .collect(),
                    ),
                    r => break r,
                }
            };
            filas = (fin == 101).then_some(van);
        }
        sqlite3_finalize(s);
        sqlite3_close_v2(db);
        filas
    }
}
