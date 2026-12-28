//! Lo que Che tiene a mano sin preguntarle a nadie: la agenda, los hilos, su memoria y lo que su servicio le cuente. Llega cuando cambia. Cada bloque lleva la hora en que se leyó de verdad.
use super::*;
use crate::fecha;
use crate::util::hora;

#[derive(Default)]
struct Bloque {
    cual: String,
    texto: String,
    falla: String,
    t: f64,
    cada: f64,
    /// Lo que ya se le contó a la cabeza: después va sólo lo nuevo.
    contado: (String, String),
}
#[derive(Default)]
pub struct Sabe {
    bloques: Vec<Bloque>,
    /// Id, nombre y frente.
    pub hilos: Vec<(String, String, String)>,
    /// Lo que conviene que sepa escribir quien escucha.
    pub nombres: Vec<String>,
    pub guion: String,
    pub herramientas: Vec<Json>,
    /// El de Che en T3, donde quedan las charlas.
    pub hilo: String,
}

/// Lo que es del teléfono y acá no está.
const DEL_CELU: [&str; 5] = ["celu", "pantalla", "pasar", "nombre", "dirigir"];

/// «21:05», «ayer 21:05», «martes 22/12 21:05»
pub fn cuando(t: f64) -> String {
    let t = fecha::de_unix(t);
    let dia = t.div_euclid(fecha::DIA);
    let de = match fecha::hoy() - dia {
        0 => String::new(),
        1 => "ayer ".into(),
        _ => format!("{}/{} ", fecha::con_dia(dia), fecha::partes(dia).1),
    };
    format!("{de}{:0>5}", fecha::hora(t))
}
/// «Es lunes 04/01/2027, 03:42.»
pub fn es() -> String {
    let t = fecha::ya();
    let k = t.div_euclid(fecha::DIA);
    let (a, m, d) = fecha::partes(k);
    format!("Es {} {d:02}/{m:02}/{a}, {:0>5}.", fecha::con_dia(k).split(' ').next().unwrap_or(""), fecha::hora(t))
}
/// «03:42»
pub fn reloj(t: f64) -> String {
    format!("{:0>5}", fecha::hora(fecha::de_unix(t)))
}

impl Bloque {
    fn titulo(&self) -> String {
        let de = if self.t == 0. { String::new() } else { format!("leído {}", cuando(self.t)) };
        let como = if !self.falla.is_empty() {
            if self.t == 0. { "NO CONTESTA".into() } else { format!("NO CONTESTA; lo último es de {}", cuando(self.t)) }
        } else if hora() - self.t > (2. * self.cada).max(900.) {
            format!("VIEJO, {de}")
        } else {
            de
        };
        format!("[{} · {como}]", self.cual)
    }
    fn vacio(&self) -> bool {
        self.texto.is_empty() && self.falla.is_empty()
    }
}

impl Sabe {
    pub fn llego(&mut self, d: &Json) {
        for (c, x) in d.en("bloques").pares() {
            let i = self.bloques.iter().position(|b| b.cual == *c).unwrap_or_else(|| {
                self.bloques.push(Bloque { cual: c.clone(), ..Default::default() });
                self.bloques.len() - 1
            });
            let b = &mut self.bloques[i];
            b.t = x.en("t").num().unwrap_or(b.t);
            if x.en("texto").hay() {
                (b.texto, b.falla, b.cada) = (x.en("texto").texto().into(), x.en("falla").texto().into(), x.en("cada").num().unwrap_or(0.));
            }
        }
        if d.en("orden").hay() {
            let o: Vec<&str> = d.en("orden").lista().iter().map(Json::texto).collect();
            self.bloques.sort_by_key(|b| o.iter().position(|x| *x == b.cual).unwrap_or(99));
        }
        if d.en("hilos").hay() {
            self.hilos = d.en("hilos").lista().iter().map(|h| h.lista()).filter(|h| h.len() > 2).map(|h| (h[0].texto().into(), h[1].texto().into(), h[2].texto().into())).collect();
        }
        if d.en("nombres").hay() {
            self.nombres = d.en("nombres").lista().iter().map(|n| n.texto().into()).collect();
        }
        if d.en("hilo").hay() {
            self.hilo = d.en("hilo").texto().into();
        }
        let g = d.en("guion");
        if g.hay() {
            self.guion = g.en("che").texto().into();
            self.herramientas = g.en("herramientas").en("che").lista().iter().filter(|h| !DEL_CELU.contains(&h.en("name").texto())).cloned().collect();
        }
    }

    /// Está mirando algo que espera su respuesta, como una carta de otro programa: ahí un «dale» suelto es la respuesta, y no hay que tomarlo por un «ajá».
    pub fn espera_que_conteste(&self) -> bool {
        self.bloques.iter().any(|b| b.texto.starts_with("Tiene adelante"))
    }

    /// Para el principio: todo.
    pub fn todo(&mut self) -> String {
        let mut van = vec![];
        for b in &mut self.bloques {
            b.contado = (b.texto.clone(), b.falla.clone());
            if !b.vacio() {
                van.push(format!("{}\n{}", b.titulo(), b.texto).trim_end().to_string());
            }
        }
        van.join("\n\n")
    }
    /// Lo que cambió desde la última vez: sólo los renglones nuevos. Lo que contestan los hilos se lo cuenta la charla apenas llega.
    pub fn cambios(&mut self) -> String {
        let mut van = vec![];
        for b in self.bloques.iter_mut().filter(|b| b.cual != "recados") {
            if b.vacio() || b.texto == b.contado.0 && b.falla == b.contado.1 {
                continue;
            }
            let (antes, falla) = std::mem::replace(&mut b.contado, (b.texto.clone(), b.falla.clone()));
            let nuevos: Vec<&str> = b.texto.lines().filter(|r| !antes.lines().any(|a| a == *r)).collect();
            if !nuevos.is_empty() || b.falla != falla {
                van.push(format!("{}\n{}", b.titulo(), nuevos.join("\n")).trim_end().to_string());
            }
        }
        van.join("\n")
    }
}
