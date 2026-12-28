//! El mouse, el teclado y el foco de las pruebas. Corren en un escritorio que nadie ve, porque los de verdad son de quien está usando la PC: la prueba
//! anota acá dónde está el mouse, qué tiene apretado y qué ventana está adelante, y la isla se lo pregunta a esto en vez de a Windows.
use crate::util::*;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicI32, Ordering::*};
use windows::Win32::Foundation::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

/// En una memoria que comparten la prueba y la isla, en este orden.
#[repr(C)]
pub struct Mentira {
    x: AtomicI32,
    y: AtomicI32,
    apretadas: AtomicI32,
    se_apretaron: AtomicI32,
    adelante: AtomicI32,
    sin_tocar: AtomicI32,
}

pub fn hay() -> Option<&'static Mentira> {
    static DONDE: OnceLock<usize> = OnceLock::new();
    let p = *DONDE.get_or_init(|| {
        let Ok(n) = std::env::var("ISLA_MOUSE") else { return 0 };
        unsafe { OpenFileMappingW(FILE_MAP_WRITE.0, false, &HSTRING::from(n)).map_or(0, |m| MapViewOfFile(m, FILE_MAP_WRITE, 0, 0, size_of::<Mentira>()).Value as usize) }
    });
    unsafe { (p as *const Mentira).as_ref() }
}

fn bit(t: VIRTUAL_KEY) -> i32 {
    [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON, VK_ESCAPE].iter().position(|x| *x == t).map_or(0, |i| 1 << i)
}
impl Mentira {
    pub fn raton(&self) -> POINT {
        POINT { x: self.x.load(Relaxed), y: self.y.load(Relaxed) }
    }
    pub fn apretada(&self, t: VIRTUAL_KEY) -> bool {
        self.apretadas.load(Relaxed) & bit(t) != 0
    }
    pub fn se_apreto(&self, t: VIRTUAL_KEY) -> bool {
        self.se_apretaron.fetch_and(!bit(t), Relaxed) & bit(t) != 0 || self.apretada(t)
    }
    /// Hace cuánto que no toca nada, en milésimas.
    pub fn sin_tocar(&self) -> u32 {
        self.sin_tocar.load(Relaxed) as u32
    }
    pub fn adelante(&self) -> HWND {
        hw(self.adelante.load(Relaxed) as isize)
    }
    /// Los mismos avisos que manda Windows cuando cambia la de adelante.
    pub fn traer(&self, h: HWND) {
        let antes = self.adelante();
        if antes == h {
            return;
        }
        self.adelante.store(h.0 as i32, Relaxed);
        unsafe {
            for (v, si) in [(antes, WA_INACTIVE), (h, WA_ACTIVE)] {
                if GetWindowThreadProcessId(v, None) == GetCurrentThreadId() {
                    SendMessageW(v, WM_ACTIVATE, Some(WPARAM(si as usize)), None);
                }
            }
        }
    }
}
