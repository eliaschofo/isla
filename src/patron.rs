//! Expresiones de la ICU de Windows. Las posiciones, igual que las del texto que lee Windows, cuentan unidades de UTF-16.
use std::ops::Range;
use std::sync::Mutex;
use windows::Win32::Globalization::*;

struct Expresion(*mut URegularExpression);
impl Drop for Expresion {
    fn drop(&mut self) {
        unsafe { uregex_close(self.0) }
    }
}
// ICU deja cambiar de hilo mientras nadie la esté usando. La original sólo se toca bajo el candado, para sacar una copia.
unsafe impl Send for Expresion {}
pub struct Patron(Mutex<Expresion>);

pub fn literal(s: &str) -> String {
    format!(r"\Q{}\E", s.replace(r"\E", r"\E\\E\Q"))
}

pub struct Coincidencia {
    pub tramo: Range<usize>,
    pub grupos: Vec<String>,
}

impl Patron {
    pub fn nuevo(s: &str, igual: bool) -> Self {
        let p: Vec<_> = s.encode_utf16().collect();
        let mut e = U_ZERO_ERROR;
        let opciones = if igual { UREGEX_CASE_INSENSITIVE.0 as u32 } else { 0 };
        let r = unsafe { uregex_open(p.as_ptr(), p.len() as i32, opciones, std::ptr::null_mut(), &mut e) };
        assert!(!r.is_null() && e.0 <= 0, "no se pudo armar el patrón ({})", e.0);
        Self(Mutex::new(Expresion(r)))
    }

    // Cada búsqueda tiene su cursor. La copia se cierra antes de soltar el texto que ICU toma prestado.
    fn recorrer(&self, t: &[u16], mut ver: impl FnMut(*mut URegularExpression, Range<usize>) -> bool) {
        let mut e = U_ZERO_ERROR;
        unsafe {
            let r = uregex_clone(self.0.lock().unwrap().0, &mut e);
            if r.is_null() {
                return;
            }
            let _copia = Expresion(r);
            uregex_setText(r, t.as_ptr(), t.len() as i32, &mut e);
            uregex_setTimeLimit(r, 1000, &mut e);
            while uregex_findNext(r, &mut e) != 0 && e.0 <= 0 {
                let a = uregex_start(r, 0, &mut e) as usize;
                let b = uregex_end(r, 0, &mut e) as usize;
                if e.0 > 0 || a > b || b > t.len() || !ver(r, a..b) {
                    break;
                }
            }
        }
    }

    pub fn coincide(&self, s: &str) -> bool {
        self.indice(&s.encode_utf16().collect::<Vec<_>>()).is_some()
    }
    pub fn indice(&self, t: &[u16]) -> Option<usize> {
        let mut i = None;
        self.recorrer(t, |_, tramo| {
            i = Some(tramo.start);
            false
        });
        i
    }
    pub fn primera(&self, s: &str) -> Option<Coincidencia> {
        let t: Vec<_> = s.encode_utf16().collect();
        let mut una = None;
        self.recorrer(&t, |r, tramo| unsafe {
            let mut e = U_ZERO_ERROR;
            let grupos = (0..=uregex_groupCount(r, &mut e))
                .map(|i| {
                    let a = uregex_start(r, i, &mut e) as usize;
                    let b = uregex_end(r, i, &mut e) as usize;
                    String::from_utf16_lossy(t.get(a..b).unwrap_or_default())
                })
                .collect();
            una = Some(Coincidencia { tramo, grupos });
            false
        });
        una
    }
    pub fn todas(&self, t: &[u16]) -> Vec<Range<usize>> {
        let mut v = vec![];
        self.recorrer(t, |_, tramo| {
            v.push(tramo);
            true
        });
        v
    }
    pub fn reemplazar(&self, s: &str, mut con: impl FnMut(&str) -> String) -> String {
        let t: Vec<_> = s.encode_utf16().collect();
        let mut sale = String::new();
        let mut desde = 0;
        self.recorrer(&t, |_, tramo| {
            sale.push_str(&String::from_utf16_lossy(&t[desde..tramo.start]));
            desde = tramo.end;
            sale.push_str(&con(&String::from_utf16_lossy(&t[tramo])));
            true
        });
        sale.push_str(&String::from_utf16_lossy(&t[desde..]));
        sale
    }
}

macro_rules! patron {
    ($s:expr, $igual:expr) => {{
        static P: std::sync::LazyLock<$crate::patron::Patron> = std::sync::LazyLock::new(|| $crate::patron::Patron::nuevo($s, $igual));
        &*P
    }};
    ($s:expr) => {
        $crate::patron::patron!($s, true)
    };
}
pub(crate) use patron;

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn grupos_y_posiciones() {
        let p = patron!(r"(?<!\w-)(código)(s)?");
        let s = "🙂CÓDIGO y códigos";
        let m = p.primera(s).unwrap();
        assert_eq!(m.tramo, 2..8);
        assert_eq!(m.grupos, ["CÓDIGO", "CÓDIGO", ""]);
        assert!(!p.coincide("codigo x-código"));
        assert_eq!(p.reemplazar(s, str::to_uppercase), "🙂CÓDIGO y CÓDIGOS");
        assert!(Patron::nuevo(&literal(r".\E"), false).coincide(r".\E"));
        std::thread::scope(|h| {
            for _ in 0..4 {
                h.spawn(|| assert_eq!(p.todas(&s.encode_utf16().collect::<Vec<_>>()), [2..8, 11..18]));
            }
        });
    }
}
