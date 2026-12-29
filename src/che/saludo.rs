//! Lo que contesta si lo llaman y nada más. Lo piensa antes, uno para cada vez, y espera acá con su voz: sale sin preguntarle a nadie.
use super::palabras::limpio;
use super::*;
use crate::util::Fila;

const SON: &str = "che/saludo.pcm";
/// Los últimos que hubo, de un renglón cada uno. Si está el sonido, el de más abajo todavía no se usó.
const TEXTOS: &str = "che/saludos.txt";
const CUANTOS: usize = 5;
/// De a uno: guardarlo y sacarlo no se pueden cruzar.
static DISCO: Fila = Fila::nueva("el saludo de Che");

#[derive(Default)]
pub struct Saludo {
    textos: Vec<String>,
    son: Vec<u8>,
    listo: bool,
    /// Qué respuesta lo está pensando, y con qué número se pidió su voz.
    pub piensa: u32,
    pub llega: u32,
    /// Una vez por charla: si no sale, no insiste.
    pub probo: bool,
}

impl Saludo {
    pub fn leer() -> Saludo {
        let textos: Vec<String> = std::fs::read_to_string(datos(TEXTOS)).unwrap_or_default().lines().map(String::from).collect();
        let son = std::fs::read(datos(SON)).unwrap_or_default();
        Saludo { listo: !textos.is_empty() && !son.is_empty(), textos, son, ..Default::default() }
    }
    pub fn hay(&self) -> bool {
        self.listo
    }
    pub fn pide(&self) -> String {
        let ya: Vec<String> = self.textos.iter().map(|t| format!("«{t}»")).collect();
        let ya = if ya.is_empty() { String::new() } else { format!(" Ya usaste {}.", ya.join(", ")) };
        format!("(Ya cortó. Escribí sólo lo que le contestás cuando te llama con un «che» o un «hola» y nada más: hasta seis palabras, que valgan a cualquier hora, sin ningún dato y sin repetir los que ya usaste.{ya} Queda guardado con tu voz y le suena al instante.)")
    }
    /// Lo que escribió, si sirve. Le falta la voz, que llega con el número `id`.
    pub fn penso(&mut self, t: &str, id: u32) -> Option<String> {
        let t = limpio(t).trim().to_string();
        if t.chars().count() > 90 || !t.contains(char::is_alphanumeric) {
            return None;
        }
        self.textos.push(t.clone());
        self.son.clear();
        (self.listo, self.llega) = (false, id);
        Some(t)
    }
    /// Un pedazo de su voz. Vacío: ya está entera.
    pub fn sumar(&mut self, b: &[u8]) {
        if !b.is_empty() {
            return self.son.extend(b);
        }
        self.llega = 0;
        if self.son.is_empty() {
            return;
        }
        self.listo = true;
        anotar(format!("Che ya tiene el próximo saludo, de {:.1} s", self.son.len() as f32 / 2. / super::boca::HZ as f32));
        self.textos.drain(..self.textos.len().saturating_sub(CUANTOS));
        let (textos, son) = (self.textos.join("\n"), self.son.clone());
        DISCO.pedir(move || {
            if let Err(e) = std::fs::write(datos(TEXTOS), textos).and_then(|_| std::fs::write(datos(SON), son)) {
                anotar(format!("Che no pudo guardar su saludo: {e}"));
            }
        });
    }
    /// Se usa una vez.
    pub fn usar(&mut self) -> Option<(String, Vec<u8>)> {
        std::mem::take(&mut self.listo).then(|| {
            DISCO.pedir(|| _ = std::fs::remove_file(datos(SON)));
            (self.textos.last().cloned().unwrap_or_default(), std::mem::take(&mut self.son))
        })
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn lo_que_sirve_de_saludo() {
        let mut s = Saludo::default();
        assert!(!s.pide().contains("Ya usaste"));
        for t in ["·", "", &"a".repeat(91)] {
            assert_eq!(s.penso(t, 1), None, "{t}");
        }
        assert_eq!(s.penso(" Acá ando, tirá.\n", 7).as_deref(), Some("Acá ando, tirá."));
        assert!(s.llega == 7 && s.pide().contains("Ya usaste «Acá ando, tirá.»."));
        assert!(!s.hay() && s.usar().is_none(), "todavía no tiene voz");
    }
}
