//! Las letras. DirectWrite las mide y las acomoda; cada renglón se arma una vez y se guarda, porque la barra dice casi siempre lo mismo.
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use windows::Win32::Graphics::DirectWrite::*;
use windows::core::*;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Familia {
    Texto,
    /// Los íconos de Windows, que son una tipografía.
    Dibujos,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Letra {
    pub familia: Familia,
    pub cuerpo: f32,
    pub fuerte: bool,
    pub fina: bool,
    /// Las cifras, todas del mismo ancho: una columna de números no baila.
    pub pareja: bool,
    /// Pegadas al borde derecho del ancho que se les dio.
    pub der: bool,
    /// De un renglón al otro. Con cero, lo que corresponde al cuerpo.
    pub alto: f32,
}
impl Letra {
    pub const fn pareja(self) -> Letra {
        Letra { pareja: true, ..self }
    }
    /// Lo más fino que trae la letra de Windows.
    pub const fn fina(self) -> Letra {
        Letra { fina: true, ..self }
    }
    pub const fn a_la_derecha(self) -> Letra {
        Letra { der: true, ..self }
    }
    pub const fn de_alto(self, alto: f32) -> Letra {
        Letra { alto, ..self }
    }
}
pub const fn letra(cuerpo: f32) -> Letra {
    Letra { familia: Familia::Texto, cuerpo, fuerte: false, fina: false, pareja: false, der: false, alto: 0. }
}
pub const fn fuerte(cuerpo: f32) -> Letra {
    Letra { fuerte: true, ..letra(cuerpo) }
}
pub const fn dibujo(cuerpo: f32) -> Letra {
    Letra { familia: Familia::Dibujos, ..letra(cuerpo) }
}

/// Un texto ya acomodado, con lo que mide.
pub struct Hecha {
    pub puesta: IDWriteTextLayout,
    pub w: f32,
    pub h: f32,
    /// Del techo al renglón donde se apoyan.
    pub pie: f32,
    /// Con esto se sabe si es el mismo sin comparar las letras.
    pub firma: u64,
    /// Lo que dice. Un dibujo no dice nada.
    pub dice: String,
    usada: Cell<u32>,
}
impl Hecha {
    /// Dónde empieza esa letra (contada como las cuenta Windows, de a 16 bits): a qué distancia de la izquierda y del techo.
    pub fn donde(&self, n: usize) -> (f32, f32) {
        let (mut x, mut y, mut m) = (0., 0., DWRITE_HIT_TEST_METRICS::default());
        _ = unsafe { self.puesta.HitTestTextPosition(n as u32, false, &mut x, &mut y, &mut m) };
        (x, m.top)
    }
    /// Cada renglón: dónde empieza, a qué altura y cuánto mide.
    pub fn renglones(&self) -> Vec<(f32, f32, f32)> {
        let mut n = 0;
        _ = unsafe { self.puesta.HitTestTextRange(0, u32::MAX, 0., 0., None, &mut n) }; // avisa que no entran, y cuántos son
        let mut v = vec![DWRITE_HIT_TEST_METRICS::default(); n as usize];
        _ = unsafe { self.puesta.HitTestTextRange(0, u32::MAX, 0., 0., Some(&mut v), &mut n) };
        v.iter().filter(|m| m.width > 0.).map(|m| (m.left, m.top, m.width)).collect()
    }
}

pub struct Letras {
    pub dw: IDWriteFactory,
    formatos: RefCell<HashMap<(Familia, u32, bool, bool), (IDWriteTextFormat, IDWriteInlineObject)>>,
    hechas: RefCell<HashMap<u64, Rc<Hecha>>>,
    vuelta: Cell<u32>,
}

impl Letras {
    pub fn nuevas() -> Result<Letras> {
        Ok(Letras { dw: unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? }, formatos: RefCell::default(), hechas: RefCell::default(), vuelta: Cell::new(0) })
    }

    fn formato(&self, l: Letra) -> Result<(IDWriteTextFormat, IDWriteInlineObject)> {
        let clave = (l.familia, l.cuerpo.to_bits(), l.fuerte, l.fina);
        if let Some(f) = self.formatos.borrow().get(&clave) {
            return Ok(f.clone());
        }
        let nombre = match l.familia {
            Familia::Texto => w!("Segoe UI Variable Text"),
            Familia::Dibujos => w!("Segoe Fluent Icons"),
        };
        let peso = if l.fuerte { DWRITE_FONT_WEIGHT_SEMI_BOLD } else if l.fina { DWRITE_FONT_WEIGHT_LIGHT } else { DWRITE_FONT_WEIGHT_NORMAL };
        let f = unsafe {
            let f = self.dw.CreateTextFormat(nombre, None, peso, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, l.cuerpo, w!("es-AR"))?;
            f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let puntos = self.dw.CreateEllipsisTrimmingSign(&f)?;
            (f, puntos)
        };
        self.formatos.borrow_mut().insert(clave, f.clone());
        Ok(f)
    }

    /// `ancho`: hasta dónde llega; lo que no entra termina en puntos suspensivos. `renglones`: en cuántos se puede partir.
    pub fn armar(&self, s: &str, l: Letra, ancho: f32, renglones: u32) -> Rc<Hecha> {
        let firma = firma_de(&(s, l.familia, l.cuerpo.to_bits(), (l.fuerte, l.fina, l.pareja, l.der, l.alto.to_bits()), ancho.to_bits(), renglones));
        let vuelta = self.vuelta.get();
        if let Some(x) = self.hechas.borrow().get(&firma) {
            x.usada.set(vuelta);
            return x.clone();
        }
        let x = Rc::new(self.hacer(s, l, ancho, renglones, firma).expect("DirectWrite no pudo acomodar un texto"));
        x.usada.set(vuelta);
        self.hechas.borrow_mut().insert(firma, x.clone());
        x
    }

    fn hacer(&self, s: &str, l: Letra, ancho: f32, renglones: u32, firma: u64) -> Result<Hecha> {
        unsafe {
            let (f, puntos) = self.formato(l)?;
            let a: Vec<u16> = s.encode_utf16().collect();
            let puesta = self.dw.CreateTextLayout(&a, &f, ancho.min(1e6), 1e6)?;
            if ancho < 1e6 {
                if renglones > 1 {
                    puesta.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
                    // Todos a la misma distancia y en puntos enteros, aunque uno lleve un dibujito de otra tipografía.
                    let alto = if l.alto > 0. { l.alto } else { (l.cuerpo * 1.36).round() };
                    puesta.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, alto, (alto * 0.78).round())?;
                }
                puesta.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &puntos)?;
            }
            if l.der {
                puesta.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING)?;
            }
            if l.pareja {
                let t = self.dw.CreateTypography()?;
                t.AddFontFeature(DWRITE_FONT_FEATURE { nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, parameter: 1 })?;
                puesta.SetTypography(&t, DWRITE_TEXT_RANGE { startPosition: 0, length: a.len() as u32 })?;
            }
            let mut m = DWRITE_TEXT_METRICS::default();
            puesta.GetMetrics(&mut m)?;
            if renglones > 1 && m.lineCount > renglones {
                // El alto justo de los que entran: el que sigue no se ve y el último lleva los puntos.
                let alto = m.height / m.lineCount as f32 * renglones as f32;
                puesta.SetMaxHeight(alto)?;
                puesta.GetMetrics(&mut m)?;
                m.height = alto;
            }
            let (mut r, mut n) = ([DWRITE_LINE_METRICS::default(); 1], 0);
            _ = puesta.GetLineMetrics(Some(&mut r), &mut n); // si hay más de uno avisa que no entran, y el primero queda
            Ok(Hecha { puesta, w: m.widthIncludingTrailingWhitespace.min(ancho).ceil(), h: m.height, pie: r[0].baseline, firma, dice: if l.familia == Familia::Dibujos { String::new() } else { s.into() }, usada: Cell::new(0) })
        }
    }

    /// Tira lo que hace rato que no se dibuja. Se llama de vez en cuando, con todo quieto.
    pub fn limpiar(&self) {
        let v = self.vuelta.get().wrapping_add(1);
        self.vuelta.set(v);
        self.hechas.borrow_mut().retain(|_, x| v.wrapping_sub(x.usada.get()) < 3 || Rc::strong_count(x) > 1);
    }
}

/// Un resumen rápido de cualquier cosa, para saber si cambió (FxHash).
#[derive(Default)]
pub struct Firma(u64);
pub fn firma_de(x: &(impl Hash + ?Sized)) -> u64 {
    let mut h = Firma::default();
    x.hash(&mut h);
    h.finish()
}
impl Hasher for Firma {
    fn write(&mut self, b: &[u8]) {
        for t in b.chunks(8) {
            let mut x = [0; 8];
            x[..t.len()].copy_from_slice(t);
            self.write_u64(u64::from_le_bytes(x));
        }
    }
    fn write_u8(&mut self, n: u8) {
        self.write_u64(n as u64);
    }
    fn write_u32(&mut self, n: u32) {
        self.write_u64(n as u64);
    }
    fn write_usize(&mut self, n: usize) {
        self.write_u64(n as u64);
    }
    fn write_u64(&mut self, n: u64) {
        self.0 = (self.0.rotate_left(5) ^ n).wrapping_mul(0x517cc1b727220a95);
    }
    fn finish(&self) -> u64 {
        self.0
    }
}
