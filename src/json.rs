//! JSON, lo justo: leer lo que llega y escribir lo que se manda.
use std::fmt::Write;

#[derive(Clone, Debug, PartialEq, Default)]
pub enum Json {
    #[default]
    Nada,
    Si(bool),
    Num(f64),
    Texto(String),
    Lista(Vec<Json>),
    Cosa(Vec<(String, Json)>),
}

impl Json {
    pub fn leer(s: &str) -> Option<Json> {
        let mut l = Lector { b: s.trim_start_matches('\u{feff}').as_bytes(), i: 0 };
        let v = l.valor(0)?;
        l.aire();
        (l.i == l.b.len()).then_some(v)
    }

    /// Lo que hay con ese nombre. Si no está, nada: se puede seguir preguntando para adentro.
    pub fn en(&self, k: &str) -> &Json {
        const NADA: Json = Json::Nada;
        match self {
            Json::Cosa(v) => v.iter().find(|x| x.0 == k).map_or(&NADA, |x| &x.1),
            _ => &NADA,
        }
    }
    pub fn texto(&self) -> &str {
        match self {
            Json::Texto(s) => s,
            _ => "",
        }
    }
    pub fn num(&self) -> Option<f64> {
        match self {
            Json::Num(n) => Some(*n),
            Json::Texto(s) => s.parse().ok(),
            _ => None,
        }
    }
    pub fn si(&self) -> bool {
        *self == Json::Si(true)
    }
    pub fn hay(&self) -> bool {
        *self != Json::Nada
    }
    pub fn lista(&self) -> &[Json] {
        match self {
            Json::Lista(v) => v,
            _ => &[],
        }
    }
    pub fn pares(&self) -> &[(String, Json)] {
        match self {
            Json::Cosa(v) => v,
            _ => &[],
        }
    }
}

impl std::fmt::Display for Json {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Json::Nada => f.write_str("null"),
            Json::Si(b) => write!(f, "{b}"),
            Json::Num(n) => write!(f, "{n}"),
            Json::Texto(s) => f.write_str(&escapar(s)),
            Json::Lista(v) => {
                f.write_char('[')?;
                for (i, x) in v.iter().enumerate() {
                    write!(f, "{}{x}", if i > 0 { "," } else { "" })?;
                }
                f.write_char(']')
            }
            Json::Cosa(v) => {
                f.write_char('{')?;
                for (i, (k, x)) in v.iter().enumerate() {
                    write!(f, "{}{}:{x}", if i > 0 { "," } else { "" }, escapar(k))?;
                }
                f.write_char('}')
            }
        }
    }
}

impl From<&str> for Json {
    fn from(s: &str) -> Json {
        Json::Texto(s.into())
    }
}
impl From<String> for Json {
    fn from(s: String) -> Json {
        Json::Texto(s)
    }
}
impl From<bool> for Json {
    fn from(b: bool) -> Json {
        Json::Si(b)
    }
}
impl From<Vec<Json>> for Json {
    fn from(v: Vec<Json>) -> Json {
        Json::Lista(v)
    }
}
macro_rules! numeros {
    ($($t:ty)*) => { $(impl From<$t> for Json { fn from(n: $t) -> Json { Json::Num(n as f64) } })* };
}
numeros!(f64 f32 i64 u64 i32 u32 usize);
/// `cosa! { "que" => "di", "id" => 3 }`
#[macro_export]
macro_rules! cosa {
    ($($k:expr => $v:expr),* $(,)?) => { $crate::json::Json::Cosa(vec![$((String::from($k), $crate::json::Json::from($v))),*]) };
}

/// En letras de a seis bits, para lo que sólo lleva texto.
pub fn a_base64(b: &[u8]) -> String {
    const L: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut o = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = c.iter().fold(0u32, |n, x| n << 8 | *x as u32) << (8 * (3 - c.len()));
        for i in 0..4 {
            o.push(if i > c.len() { '=' } else { L[(n >> (18 - 6 * i) & 63) as usize] as char });
        }
    }
    o
}
/// Y al revés. Lo que no es de esas, se saltea.
pub fn de_base64(s: &str) -> Vec<u8> {
    let (mut v, mut n, mut bits) = (vec![], 0u32, 0);
    for c in s.bytes() {
        let x = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => continue,
        };
        n = n << 6 | x as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            v.push((n >> bits) as u8);
        }
    }
    v
}
pub fn escapar(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' | '\\' => o.extend(['\\', c]),
            '\n' => o.push_str("\\n"),
            c if c < ' ' => _ = write!(o, "\\u{:04x}", c as u32),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

struct Lector<'a> {
    b: &'a [u8],
    i: usize,
}
impl Lector<'_> {
    fn aire(&mut self) {
        while self.b.get(self.i).is_some_and(|c| c.is_ascii_whitespace()) {
            self.i += 1;
        }
    }
    fn es(&mut self, c: u8) -> Option<()> {
        self.aire();
        (self.b.get(self.i) == Some(&c)).then(|| self.i += 1)
    }
    fn palabra(&mut self, p: &str, v: Json) -> Option<Json> {
        self.b[self.i..].starts_with(p.as_bytes()).then(|| {
            self.i += p.len();
            v
        })
    }
    fn valor(&mut self, hondo: u32) -> Option<Json> {
        if hondo > 64 {
            return None;
        }
        self.aire();
        match *self.b.get(self.i)? {
            b'{' => {
                self.i += 1;
                let mut v = vec![];
                if self.es(b'}').is_some() {
                    return Some(Json::Cosa(v));
                }
                loop {
                    self.aire();
                    let k = self.cadena()?;
                    self.es(b':')?;
                    v.push((k, self.valor(hondo + 1)?));
                    if self.es(b',').is_none() {
                        self.es(b'}')?;
                        return Some(Json::Cosa(v));
                    }
                }
            }
            b'[' => {
                self.i += 1;
                let mut v = vec![];
                if self.es(b']').is_some() {
                    return Some(Json::Lista(v));
                }
                loop {
                    v.push(self.valor(hondo + 1)?);
                    if self.es(b',').is_none() {
                        self.es(b']')?;
                        return Some(Json::Lista(v));
                    }
                }
            }
            b'"' => self.cadena().map(Json::Texto),
            b't' => self.palabra("true", Json::Si(true)),
            b'f' => self.palabra("false", Json::Si(false)),
            b'n' => self.palabra("null", Json::Nada),
            _ => {
                let de = self.i;
                while self.b.get(self.i).is_some_and(|c| matches!(c, b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E')) {
                    self.i += 1;
                }
                std::str::from_utf8(&self.b[de..self.i]).ok()?.parse().ok().map(Json::Num)
            }
        }
    }
    fn cadena(&mut self) -> Option<String> {
        if self.b.get(self.i) != Some(&b'"') {
            return None;
        }
        self.i += 1;
        let mut o = vec![];
        loop {
            match *self.b.get(self.i)? {
                b'"' => {
                    self.i += 1;
                    return String::from_utf8(o).ok();
                }
                b'\\' => {
                    let c = *self.b.get(self.i + 1)?;
                    self.i += 2;
                    match c {
                        b'n' => o.push(b'\n'),
                        b't' => o.push(b'\t'),
                        b'r' => o.push(b'\r'),
                        b'b' => o.push(8),
                        b'f' => o.push(12),
                        b'u' => {
                            let mut n = self.hexa()?;
                            if (0xD800..0xDC00).contains(&n) && self.b.get(self.i..self.i + 2) == Some(b"\\u") {
                                self.i += 2;
                                n = 0x10000 + ((n - 0xD800) << 10) + self.hexa()?.checked_sub(0xDC00)?;
                            }
                            let c = char::from_u32(n).unwrap_or('\u{fffd}');
                            o.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
                        }
                        c => o.push(c),
                    }
                }
                c => {
                    o.push(c);
                    self.i += 1;
                }
            }
        }
    }
    fn hexa(&mut self) -> Option<u32> {
        let n = u32::from_str_radix(std::str::from_utf8(self.b.get(self.i..self.i + 4)?).ok()?, 16).ok()?;
        self.i += 4;
        Some(n)
    }
}

#[cfg(test)]
mod prueba {
    use super::*;
    #[test]
    fn ida_y_vuelta() {
        let s = r#" {"a":[1,-2.5e3,true,null,"ñ\"\n\u00e1\ud83d\ude00"],"b":{}} "#;
        let v = Json::leer(s).unwrap();
        assert_eq!(v.en("a").lista()[4].texto(), "ñ\"\ná😀");
        assert_eq!(v.en("a").lista()[1].num(), Some(-2500.));
        assert_eq!(Json::leer(&v.to_string()), Some(v));
        assert_eq!(Json::leer("{\"a\":1} x"), None);
        assert_eq!(cosa! { "a" => 1, "b" => vec![true.into(), "x".into()] }.to_string(), r#"{"a":1,"b":[true,"x"]}"#);
    }
    #[test]
    fn de_a_seis() {
        for n in 0..70usize {
            let b: Vec<u8> = (0..n).map(|i| (i * 37 + n) as u8).collect();
            assert_eq!(de_base64(&a_base64(&b)), b);
        }
        assert_eq!((a_base64(b"che"), a_base64(b"chee")), ("Y2hl".into(), "Y2hlZQ==".into()));
    }
}
