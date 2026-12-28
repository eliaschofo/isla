//! Lo que se abre con la tecla de Windows y otra: `"atajos": { "lupa": "S", "che": "Alt+C" }` en `config.json`.
//!
//! Cada combinación es del primero que la pide, y el Explorador pide casi todas. Al entrar a Windows la isla prende antes que él, y esto es lo primero que hace. Si llegó tarde, espera a
//! que él se reinicie: las toma en el hueco, y él sigue sin ellas. Las que son de otra parte de Windows, como la C sola, no se sueltan. Agarrar la tecla antes que él se puede, mirando
//! todo lo que se escribe en la PC: es lo que hace un programa que roba claves, y el antivirus no los distingue.
use crate::config::config;
use crate::util::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// El Explorador, si está: para enterarse cuando se vaya.
fn explorador() -> Option<HANDLE> {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(GetShellWindow(), Some(&mut pid));
        OpenProcess(PROCESS_SYNCHRONIZE, false, pid).ok()
    }
}
/// «S» es Windows y S; «Alt+C», Windows, Alt y C.
fn leer(t: &str) -> Option<(HOT_KEY_MODIFIERS, char)> {
    let t = t.to_uppercase();
    let (con, c) = t.rsplit_once('+').unwrap_or(("", &t));
    let c = c.trim().chars().next().filter(char::is_ascii_alphanumeric)?;
    Some(([("ALT", MOD_ALT), ("CTRL", MOD_CONTROL), ("MAY", MOD_SHIFT), ("SHIFT", MOD_SHIFT)].iter().filter(|x| con.contains(x.0)).fold(MOD_WIN | MOD_NOREPEAT, |a, x| a | x.1), c))
}

pub fn tomar() {
    let mut faltan: Vec<_> = (0..).zip(["atajos.lupa", "atajos.che"]).filter_map(|(n, cual)| Some((n, leer(config(cual).texto())?, config(cual).texto()))).collect();
    if faltan.is_empty() {
        return;
    }
    hilo("atajos", move || unsafe {
        _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        let pedir = |faltan: &mut Vec<(i32, (HOT_KEY_MODIFIERS, char), &str)>| faltan.retain(|&(n, (con, c), _)| RegisterHotKey(None, n, con, c as u32).is_err());
        pedir(&mut faltan);
        if !faltan.is_empty() {
            anotar(format!("Windows + {} ya es de otro: espero a que se reinicie el Explorador", faltan.iter().map(|f| f.2).collect::<Vec<_>>().join(", ")));
        }
        loop {
            let e = if faltan.is_empty() { None } else { explorador() };
            let hasta = if faltan.is_empty() || e.is_some() { INFINITE } else { 2000 };
            let r = MsgWaitForMultipleObjects(e.as_ref().map(std::slice::from_ref), false, hasta, QS_ALLINPUT);
            if let Some(e) = e {
                if r == WAIT_OBJECT_0 {
                    let t = ahora();
                    while !faltan.is_empty() && ahora() - t < 3000 {
                        pedir(&mut faltan);
                        Sleep(5);
                    }
                    if faltan.is_empty() {
                        anotar("ya son de la isla");
                    }
                }
                _ = CloseHandle(e);
            } else {
                pedir(&mut faltan);
            }
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                if m.message == WM_HOTKEY {
                    mandar(WM_HOTKEY, m.wParam.0);
                }
            }
        }
    });
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn se_leen() {
        let base = MOD_WIN | MOD_NOREPEAT;
        assert_eq!(leer("s"), Some((base, 'S')));
        assert_eq!(leer("Alt+C"), Some((base | MOD_ALT, 'C')));
        assert_eq!(leer("Ctrl + Mayús + 4"), Some((base | MOD_CONTROL | MOD_SHIFT, '4')));
        assert_eq!((leer(""), leer("+"), leer("ñ")), (None, None, None));
    }
}
