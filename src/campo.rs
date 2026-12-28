//! Donde se escribe: un renglón con su cursor, lo elegido, el portapapeles y el deshacer. Es uno solo para todo: la lupa, una clave y lo que se anota.
use crate::letras::*;
use crate::lienzo::*;
use crate::placa::*;
use crate::*;

/// Cómo estaba antes de un cambio.
#[derive(Clone)]
struct Paso {
    letras: Vec<char>,
    en: usize,
    de: usize,
}

pub struct Campo {
    letras: Vec<char>,
    /// Dónde está el cursor y desde dónde se viene eligiendo, contado en letras. Iguales, no hay nada elegido.
    en: usize,
    de: usize,
    /// Cuántas letras entran.
    tope: usize,
    /// Se ven puntos y no se copia.
    secreto: bool,
    antes: Vec<Paso>,
    despues: Vec<Paso>,
    /// Lo último fue una letra: la que sigue se deshace con ella.
    seguido: bool,
    /// La primera mitad de una letra que Windows manda en dos.
    mitad: u16,
    /// Cuánto está corrido para que el cursor se vea.
    corrida: f32,
    /// Cambia cada vez que el cursor se mueve: mientras, no titila.
    vuelta: u32,
    /// El último toque, para saber si es el segundo o el tercero.
    toque: (u64, u32, usize),
}

fn con(t: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(t.0 as i32) < 0 }
}
/// Va pegada a la de adelante: una tilde suelta, el color de una mano.
fn pegada(c: char) -> bool {
    matches!(c as u32, 0x300..=0x36F | 0x200D | 0xFE00..=0xFE0F | 0x1F3FB..=0x1F3FF)
}

impl Campo {
    pub fn nuevo(tope: usize, secreto: bool) -> Campo {
        Campo { letras: vec![], en: 0, de: 0, tope, secreto, antes: vec![], despues: vec![], seguido: false, mitad: 0, corrida: 0., vuelta: 0, toque: (0, 0, 0) }
    }
    pub fn texto(&self) -> String {
        self.letras.iter().collect()
    }
    pub fn vacio(&self) -> bool {
        self.letras.is_empty()
    }
    /// Lo cambia entero, con el cursor al final. Lo de antes no se puede deshacer.
    pub fn poner(&mut self, s: &str) {
        *self = Campo { letras: s.chars().take(self.tope).collect(), vuelta: self.vuelta + 1, ..Campo::nuevo(self.tope, self.secreto) };
        (self.en, self.de) = (self.letras.len(), self.letras.len());
    }

    fn elegido(&self) -> std::ops::Range<usize> {
        self.en.min(self.de)..self.en.max(self.de)
    }
    fn guardar_paso(&mut self) {
        self.despues.clear();
        self.antes.push(Paso { letras: self.letras.clone(), en: self.en, de: self.de });
        if self.antes.len() > 100 {
            self.antes.remove(0);
        }
    }
    /// Pone esto en lugar de lo elegido, hasta donde entre.
    fn meter(&mut self, s: &str) {
        let r = self.elegido();
        let cabe = self.tope - (self.letras.len() - r.len());
        let s: Vec<char> = s.chars().map(|c| if c.is_whitespace() { ' ' } else { c }).filter(|c| !c.is_control()).take(cabe).collect();
        self.en = r.start + s.len();
        self.de = self.en;
        self.letras.splice(r, s);
        self.vuelta += 1;
    }
    fn ir(&mut self, a: usize, elige: bool) {
        self.en = a.min(self.letras.len());
        if !elige {
            self.de = self.en;
        }
        self.seguido = false;
        self.vuelta += 1;
    }
    /// La letra de al lado, sin partir las que son una sola.
    fn vecina(&self, i: usize, adelante: bool) -> usize {
        let v = &self.letras;
        let mut j = i;
        loop {
            j = if adelante { (j + 1).min(v.len()) } else { j.saturating_sub(1) };
            if j == 0 || j >= v.len() || !pegada(v[j]) && v[j - 1] != '\u{200D}' {
                return j;
            }
        }
    }
    /// La punta de la palabra para ese lado. En una clave, la punta de todo: no cuenta dónde hay espacios.
    fn palabra(&self, i: usize, adelante: bool) -> usize {
        let v = &self.letras;
        if self.secreto {
            return if adelante { v.len() } else { 0 };
        }
        let clase = |c: char| if c.is_whitespace() { 0 } else if c.is_alphanumeric() || c == '_' { 1 } else { 2 };
        let mut j = i;
        if adelante {
            while j < v.len() && clase(v[j]) == clase(v[i.min(v.len() - 1)]) {
                j += 1;
            }
            while j < v.len() && clase(v[j]) == 0 {
                j += 1;
            }
        } else {
            while j > 0 && clase(v[j - 1]) == 0 {
                j -= 1;
            }
            let que = if j > 0 { clase(v[j - 1]) } else { 0 };
            while j > 0 && clase(v[j - 1]) == que {
                j -= 1;
            }
        }
        j
    }
    fn borrar_hasta(&mut self, a: usize) {
        if self.elegido().is_empty() {
            self.de = a;
        }
        if !self.elegido().is_empty() {
            self.guardar_paso();
            self.meter("");
        }
        self.seguido = false;
    }

    /// Lo que se escribe. Devuelve si cambió algo.
    pub fn letra(&mut self, c: u16) -> bool {
        let s = match c {
            0xD800..=0xDBFF => {
                self.mitad = c;
                return false;
            }
            0xDC00..=0xDFFF => String::from_utf16_lossy(&[std::mem::take(&mut self.mitad), c]),
            0..=31 | 127 => return false,
            _ => String::from_utf16_lossy(&[c]),
        };
        if self.letras.len() - self.elegido().len() >= self.tope {
            return false; // no entra más
        }
        if !(self.seguido && c != 32) {
            self.guardar_paso();
        }
        self.meter(&s);
        self.seguido = c != 32;
        true
    }

    /// Una tecla que no escribe. Devuelve si era para el campo.
    pub fn tecla(&mut self, t: VIRTUAL_KEY, yo: HWND) -> bool {
        let (ctrl, shift) = (con(VK_CONTROL) && !con(VK_MENU), con(VK_SHIFT));
        let r = self.elegido();
        match t {
            VK_LEFT if !shift && !r.is_empty() && !ctrl => self.ir(r.start, false),
            VK_RIGHT if !shift && !r.is_empty() && !ctrl => self.ir(r.end, false),
            VK_LEFT | VK_RIGHT => {
                let si = t == VK_RIGHT;
                self.ir(if ctrl { self.palabra(self.en, si) } else { self.vecina(self.en, si) }, shift);
            }
            VK_HOME => self.ir(0, shift),
            VK_END => self.ir(self.letras.len(), shift),
            VK_BACK => self.borrar_hasta(if ctrl { self.palabra(self.en, false) } else { self.en.saturating_sub(1) }),
            VK_DELETE if !shift => self.borrar_hasta(if ctrl { self.palabra(self.en, true) } else { self.vecina(self.en, true) }),
            VK_A if ctrl => (self.de, self.en, self.vuelta) = (0, self.letras.len(), self.vuelta + 1),
            VK_C | VK_X | VK_INSERT if ctrl => {
                if !r.is_empty() && !self.secreto {
                    if sistema::copiar(yo, &self.letras[r].iter().collect::<String>(), false) && t == VK_X {
                        self.borrar_hasta(self.en);
                    }
                }
            }
            VK_V if ctrl => self.pegar(),
            VK_INSERT if shift => self.pegar(),
            VK_Z if ctrl && !shift => self.volver(false),
            VK_Y if ctrl => self.volver(true),
            VK_Z if ctrl => self.volver(true),
            _ => return false,
        }
        true
    }
    fn pegar(&mut self) {
        let s = sistema::pegar();
        if !s.is_empty() {
            self.guardar_paso();
            self.meter(s.trim_end_matches(['\r', '\n']));
            self.seguido = false;
        }
    }
    fn volver(&mut self, adelante: bool) {
        let (de, a) = if adelante { (&mut self.despues, &mut self.antes) } else { (&mut self.antes, &mut self.despues) };
        if let Some(p) = de.pop() {
            a.push(Paso { letras: std::mem::replace(&mut self.letras, p.letras), en: self.en, de: self.de });
            (self.en, self.de, self.seguido) = (p.en, p.de, false);
            self.vuelta += 1;
        }
    }

    // --- dónde cae cada letra ---

    fn a_la_vista(&self) -> String {
        if self.secreto { "●".repeat(self.letras.len()) } else { self.texto() }
    }
    fn x_de(&self, h: &Hecha, i: usize) -> f32 {
        let en = if self.secreto { i } else { self.letras[..i].iter().map(|c| c.len_utf16()).sum() };
        let (mut x, mut y, mut m) = (0., 0., Default::default());
        _ = unsafe { h.puesta.HitTestTextPosition(en as u32, false, &mut x, &mut y, &mut m) };
        x
    }
    fn en_x(&self, l: &Letras, como: Letra, x: f32) -> usize {
        let h = l.armar(&self.a_la_vista(), como, f32::MAX, 1);
        let (mut cola, mut adentro, mut m) = (BOOL(0), BOOL(0), Default::default());
        _ = unsafe { h.puesta.HitTestPoint(x + self.corrida, 1., &mut cola, &mut adentro, &mut m) };
        let en = (m.textPosition + if cola.as_bool() { m.length } else { 0 }) as usize;
        if self.secreto {
            return en.min(self.letras.len());
        }
        let mut va = 0;
        self.letras.iter().position(|c| {
            va += c.len_utf16();
            va > en
        })
        .unwrap_or(self.letras.len())
    }
    /// El mouse apretó ahí, contando desde donde empieza el campo. El segundo toque elige la palabra y el tercero, todo.
    pub fn apretar(&mut self, l: &Letras, como: Letra, x: f32) {
        let (i, ya) = (self.en_x(l, como, x), ahora());
        let van = if ya - self.toque.0 < unsafe { GetDoubleClickTime() } as u64 && i.abs_diff(self.toque.2) <= 1 { self.toque.1 + 1 } else { 1 };
        self.toque = (ya, van, i);
        match van {
            1 => self.ir(i, con(VK_SHIFT)),
            2 => {
                self.ir(self.palabra(self.vecina(i, true), false).min(i), false);
                self.ir(self.palabra(self.en, true), true);
                while self.en > self.de && self.letras[self.en - 1].is_whitespace() {
                    self.en -= 1; // el espacio de atrás no es de la palabra
                }
            }
            _ => (self.de, self.en, self.vuelta) = (0, self.letras.len(), self.vuelta + 1),
        }
    }
    pub fn arrastrar(&mut self, l: &Letras, como: Letra, x: f32) {
        if self.toque.1 == 1 {
            let i = self.en_x(l, como, x);
            if i != self.en {
                self.ir(i, true);
            }
        }
    }
}

/// Cómo se ve un campo.
pub struct Escrito<'a> {
    pub nombre: &'a str,
    pub como: Letra,
    /// Lo que dice cuando está vacío.
    pub pista: (&'a str, Letra),
    /// Tiene el teclado.
    pub activo: bool,
    /// Pedazos de otro color: de qué letra a qué letra.
    pub marcas: &'a [(usize, usize, Tinta)],
}

impl Lienzo {
    pub fn campo(&mut self, clave: &'static str, m: Marco, c: &mut Campo, q: Que, e: Escrito) {
        self.toca(m, q, e.nombre, Papel::Campo);
        if c.vacio() {
            self.texto_en(m, e.pista.0, e.pista.1, crate::SUAVE, Al::Izq);
        }
        let h = self.letras.armar(&c.a_la_vista(), e.como, f32::MAX, 1);
        let alto = self.alto(e.como);
        let y = apoyo(&m, &self.letras.armar("X", e.como, f32::MAX, 1)) - m.y;
        let cursor = c.x_de(&h, c.en);
        // Que el cursor se vea, y que no sobre lugar vacío a la derecha.
        c.corrida = c.corrida.clamp((cursor - m.w + 2.).max(0.), cursor).min((h.w + 2. - m.w).max(0.));
        let (corrida, r) = (c.corrida, c.elegido());
        let c = &*c;
        self.capa((clave, 1), m, 0., |l| {
            if !r.is_empty() && e.activo {
                let (a, b) = (c.x_de(&h, r.start), c.x_de(&h, r.end));
                l.caja(Marco::nuevo(a - corrida, y, b - a, alto), 3., crate::SUAVE.al(0.4));
            }
            // Todo el renglón es una sola pieza: cada color se dibuja por su ventanita, así ninguna letra se corre.
            let mut desde = 0;
            for (a, b, t) in e.marcas.iter().copied().chain([(c.letras.len(), c.letras.len(), crate::TEXTO)]) {
                for (a, b, t) in [(desde, a, crate::TEXTO), (a, b, t)] {
                    if b > a {
                        let fin = if b == c.letras.len() { m.w } else { c.x_de(&h, b) - corrida };
                        let de = c.x_de(&h, a) - corrida;
                        l.recortado(Marco::nuevo(de, 0., fin - de, m.h), 0., |l| l.cosa(Cosa::Texto(-corrida, y, h.clone(), t)));
                    }
                }
                desde = b;
            }
            if e.activo {
                let k = l.capa((clave, 2), Marco::nuevo((cursor - corrida).round(), y, 1., alto), 0., |l| l.caja(Marco::nuevo(0., 0., 1., alto), 0., crate::TEXTO));
                (k.mueve.0, k.titila) = (VIVO, Some(Pulso::Cursor(c.vuelta)));
            }
        })
        .recorta = true;
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    fn escribir(c: &mut Campo, s: &str) {
        s.encode_utf16().for_each(|x| _ = c.letra(x));
    }
    #[test]
    fn se_escribe_y_se_deshace() {
        let mut c = Campo::nuevo(12, false);
        escribir(&mut c, "hola mundo 👍🏽 sobra");
        assert_eq!(c.texto(), "hola mundo 👍");
        c.volver(false);
        assert_eq!(c.texto(), "hola mundo ");
        c.volver(true);
        assert_eq!(c.texto(), "hola mundo 👍");
        c.poner("uno dos");
        c.borrar_hasta(c.palabra(c.en, false));
        assert_eq!(c.texto(), "uno ");
        c.poner("a👍🏽b");
        assert_eq!(c.vecina(1, true), 3); // la mano y su color son una letra
        assert_eq!(c.vecina(3, false), 1);
    }
    #[test]
    fn el_mouse_cae_donde_corresponde() {
        let l = Letras::nuevas().unwrap();
        let mut c = Campo::nuevo(200, false);
        c.poner("una cena, mañana");
        let h = l.armar(&c.texto(), letra(17.), f32::MAX, 1);
        for i in 0..=c.letras.len() {
            assert_eq!(c.en_x(&l, letra(17.), c.x_de(&h, i) + 0.1), i);
        }
        let x = c.x_de(&h, 6);
        c.apretar(&l, letra(17.), x);
        c.apretar(&l, letra(17.), x);
        assert_eq!(c.letras[c.elegido()].iter().collect::<String>(), "cena");
    }
}
