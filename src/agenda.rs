//! Las citas de todos los calendarios. Las junta un programa aparte, el que diga `agenda.traer` en config.json: las deja en `datos/agenda.json` y
//! lleva lo que encuentre en `datos/por-subir`. Lo que se anota acá se ve enseguida, aunque todavía no haya llegado a ningún lado.
use crate::config::{config, correr, largar};
use crate::fecha::{self, DIA};
use crate::json::*;
use crate::placa::Tinta;
use crate::util::*;
use crate::*;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cita {
    pub desde: i64,
    pub hasta: i64,
    pub entero: bool,
    pub que: String,
    /// El nombre del lugar, y el mismo con la dirección.
    pub donde: String,
    pub lugar: String,
    pub detalle: String,
    /// Su página.
    pub abrir: String,
    /// De qué calendario es, y el color con que se lo muestra.
    pub de: String,
    pub tinta: Tinta,
    /// Sólo de lo que se puede corregir desde acá.
    pub id: String,
    /// De cuál es, si se repite.
    pub serie: String,
    /// Cuándo se la anotó, si todavía no llegó a su calendario.
    pub anotada: f64,
    /// Recién escrita: se la está pasando en limpio.
    pub en_limpio: bool,
    /// Las reservas comunes de ese día, que van juntas.
    pub son: Vec<Reserva>,
}
/// Una reserva: a qué hora y cuántos son.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reserva {
    pub cuando: i64,
    pub personas: u32,
}
impl Cita {
    fn leer(x: &Json) -> Cita {
        let t = |k: &str| x.en(k).texto().to_string();
        let cuando = |k: &str| fecha::leer(x.en(k).texto()).unwrap_or(0);
        let todo = t("detalle");
        let todo = todo.trim();
        // Su página puede venir sola en el último renglón.
        let (antes, ultimo) = todo.rsplit_once('\n').unwrap_or(("", todo));
        let suya = ultimo.starts_with("https://") && !ultimo.contains(' ');
        let (mut abrir, detalle) = if suya { (ultimo.to_string(), antes.trim().to_string()) } else { (t("abrir"), todo.to_string()) };
        if !crate::sistema::es_web(&abrir) {
            abrir.clear();
        }
        let (desde, hasta) = (cuando("desde"), cuando("hasta"));
        let reserva = |r: &Json| {
            let (h, m) = r.en("hora").texto().split_once(':')?;
            let (h, m): (i64, i64) = (h.parse().ok()?, m.get(..2)?.parse().ok()?);
            Some(Reserva { cuando: desde.div_euclid(DIA) * DIA + h * 3600 + m * 60, personas: r.en("personas").num()? as u32 })
        };
        let son = x.en("son").lista().iter().filter_map(reserva).collect();
        Cita { desde, hasta, entero: x.en("entero").si(), que: t("que"), donde: t("donde"), lugar: t("lugar"), detalle, abrir, de: t("de"), tinta: de_color(x.en("color").texto()), id: t("id"), serie: t("serie"), son, ..Default::default() }
    }
    /// Pasa algo de ella ese día.
    pub fn toca(&self, dia: i64) -> bool {
        self.desde < (dia + 1) * DIA && (self.hasta > dia * DIA || self.desde >= dia * DIA)
    }
    /// Hace rato que está anotada y su calendario todavía no la tiene.
    pub fn sin_subir(&self) -> bool {
        self.anotada > 0. && hora() - self.anotada > 15.
    }
    /// Cuál es, para reconocerla en el dibujo que sigue.
    pub fn firma(&self) -> u64 {
        if self.id.is_empty() { letras::firma_de(&(&self.que, self.desde, &self.de)) } else { letras::firma_de(&self.id) }
    }
    /// Lo demás que se sabe: la dirección y sus notas.
    pub fn notas(&self) -> String {
        let calle = self.lugar.strip_prefix(&self.donde).and_then(|l| l.strip_prefix(", ")).unwrap_or("");
        [calle, &self.detalle].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join("\n")
    }
}

/// Un calendario donde se puede anotar, con el nombre corto que lleva su botón.
#[derive(Clone, Debug, PartialEq)]
pub struct Cuaderno {
    pub nombre: String,
    pub dice: String,
    pub tinta: Tinta,
}

fn de_color(s: &str) -> Tinta {
    match (u32::from_str_radix(s.trim_start_matches('#'), 16), s.len()) {
        (Ok(n), 7) => Tinta(0xFF000000 | n),
        (Ok(n), 9) => Tinta(n),
        _ => Tinta(0xFF808080),
    }
}

/// Un cambio que todavía no subió, encima de lo que hay.
fn aplicar(l: &mut Vec<Cita>, cuadernos: &[Cuaderno], x: &Json, cuando: f64) {
    let t = |k: &str| x.en(k).texto();
    let hacer = t("hacer");
    if hacer == "cambiar" && !x.en("desde").hay() {
        // La serie entera: el texto de cada una.
        let n = Cita::leer(x);
        for y in l.iter_mut().filter(|y| y.serie == t("id")) {
            (y.que, y.donde, y.lugar, y.detalle, y.abrir) = (n.que.clone(), n.donde.clone(), n.lugar.clone(), n.detalle.clone(), n.abrir.clone());
        }
        return;
    }
    let cual = t(if hacer == "mover" { "era" } else { "id" });
    let era = l.iter().find(|y| !y.id.is_empty() && y.id == cual).cloned();
    if let Some(e) = &era {
        let en_mas = !e.serie.is_empty() && (hacer == "cortar" || !t("repite").is_empty());
        l.retain(|y| y.id != e.id && !(en_mas && y.serie == e.serie && y.desde >= e.desde));
    }
    if hacer == "borrar" || hacer == "cortar" {
        return;
    }
    let Some(en) = cuadernos.iter().find(|c| c.nombre == t("en")) else { return };
    let mut c = Cita::leer(x);
    (c.de, c.tinta, c.entero, c.anotada) = (en.nombre.clone(), en.tinta, t("desde").len() == 10, cuando);
    if let Some(e) = era {
        if hacer == "cambiar" {
            c.serie = e.serie;
        }
        if !x.en("detalle").hay() {
            (c.lugar, c.detalle, c.abrir) = (e.lugar, e.detalle, e.abrir);
        }
    }
    let en = l.partition_point(|y| y.desde <= c.desde);
    l.insert(en, c);
}

// --- los archivos ---

/// Lo que hay en esa carpeta de `datos`. El nombre empieza con la hora: van en el orden en que se dejaron.
fn dejados(carpeta: &str) -> Vec<PathBuf> {
    let mut v: Vec<_> = std::fs::read_dir(datos(carpeta)).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
    v.sort();
    v
}
fn dejar(carpeta: &str, nombre: &str, que: &str) -> PathBuf {
    let f = datos(carpeta).join(format!("{nombre}.json"));
    let medio = f.with_extension("json.tmp"); // el programa que los lee no lo agarra a medio escribir
    if let Err(e) = std::fs::create_dir_all(datos(carpeta)).and_then(|_| std::fs::write(&medio, que)).and_then(|_| std::fs::rename(&medio, &f)) {
        anotar(format!("no pude dejar algo en {carpeta}: {e}"));
    }
    f
}
fn cambio(f: &Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(f).and_then(|m| m.modified()).ok()
}
fn leer_json(f: &Path) -> Option<Json> {
    Json::leer(&std::fs::read_to_string(f).ok()?)
}

/// Lee todo de nuevo si algún archivo cambió. Tarda: siempre aparte.
pub fn leer() {
    static LEIDA: Mutex<String> = Mutex::new(String::new());
    let mut leida = LEIDA.lock().unwrap(); // de a una: la última que llega a la pantalla es la más nueva
    let (todo, faltan) = (datos("agenda.json"), dejados("por-subir"));
    // Se pasan en limpio en un par de segundos; las de hace más de un minuto quedaron como se las escribió.
    let limpiando: Vec<String> = dejados("por-limpiar")
        .iter()
        .filter(|f| cambio(f).and_then(|t| t.elapsed().ok()).is_some_and(|t| t.as_secs() < 60))
        .filter_map(|f| Some(f.file_stem()?.to_str()?.split_once('~')?.1.to_string()))
        .collect();
    let firma = format!("{:?} {:?} {faltan:?} {limpiando:?}", cambio(&todo), cambio(&datos("calendarios.json")));
    if firma == *leida {
        return;
    }
    let citas = if todo.exists() { leer_json(&todo) } else { Some(Json::Nada) };
    let Some(citas) = citas else { return }; // no se entiende: queda lo de antes
    let cuadernos: Vec<Cuaderno> = leer_json(&datos("calendarios.json")).unwrap_or_default().lista().iter().filter(|x| x.en("anota").si())
        .map(|x| Cuaderno { nombre: x.en("nombre").texto().into(), dice: x.en("dice").texto().into(), tinta: de_color(x.en("color").texto()) }).collect();
    let mut l: Vec<Cita> = citas.en("citas").lista().iter().map(Cita::leer).collect();
    l.sort_by_key(|c| c.desde);
    for f in &faltan {
        if let Some(x) = leer_json(f) {
            let cuando = cambio(f).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0., |d| d.as_secs_f64());
            aplicar(&mut l, &cuadernos, &x, cuando);
        }
    }
    l.iter_mut().for_each(|c| c.en_limpio = !c.id.is_empty() && limpiando.contains(&c.id));
    let debe = !faltan.is_empty();
    *leida = firma;
    avisar(move |i| i.llego_la_agenda(l, cuadernos, debe));
}

/// Que el programa lleve lo que falta y traiga lo nuevo. De a uno: lo que se le pide mientras trabaja se le pide de nuevo cuando termina.
fn traer() {
    static EN_ESO: Mutex<(bool, bool)> = Mutex::new((false, false));
    if !config("agenda.traer").hay() {
        return;
    }
    let mut e = EN_ESO.lock().unwrap();
    if e.0 {
        e.1 = true;
        return;
    }
    e.0 = true;
    hilo("agenda", || {
        loop {
            correr("agenda.traer");
            leer();
            let mut e = EN_ESO.lock().unwrap();
            *e = (e.1, false);
            if !e.0 {
                return;
            }
        }
    });
}

impl Isla {
    /// Con el calendario a la vista se lo pide cada cinco minutos; si no, cada media hora. Con algo sin subir, cada uno.
    pub fn mirar_agenda(&mut self) {
        let cada = if self.h.debe { 1 } else if self.h.asomada { 5 } else { 30 };
        if self.h.pedida == 0 || ahora() - self.h.pedida > cada * 60_000 {
            self.h.pedida = ahora();
            traer();
        }
    }

    /// Anotar, cambiar, pasar a otro calendario o borrar se ve ya y queda escrito en la PC; a su calendario va aparte, y sin internet espera. `era`: la
    /// que reemplaza. `limpiar`: lo que se escribió, para pasarlo en limpio antes de llevarlo.
    pub fn subir(&mut self, hacer: &str, c: &Cita, repite: &str, era: Option<&Cita>, limpiar: Option<String>) {
        let mut x = format!("{{\"hacer\":{},\"en\":{},\"id\":{}", escapar(hacer), escapar(&c.de), escapar(&c.id));
        if hacer != "borrar" && hacer != "cortar" {
            let cuando = |t| escapar(&fecha::escribir(t, !c.entero));
            x += &format!(",\"que\":{},\"donde\":{},\"desde\":{},\"hasta\":{}", escapar(&c.que), escapar(&c.donde), cuando(c.desde), cuando(c.hasta));
        }
        if !repite.is_empty() {
            x += &format!(",\"repite\":{}", escapar(repite));
        }
        if let Some(e) = era {
            x += &format!(",\"sale\":{},\"era\":{}", escapar(&e.de), escapar(&e.id));
        }
        x.push('}');
        let limpiar = limpiar.filter(|_| config("agenda.limpiar").hay());
        aplicar(&mut self.h.citas, &self.h.cuadernos, &Json::leer(&x).unwrap_or_default(), hora());
        if limpiar.is_some() {
            self.h.citas.iter_mut().filter(|y| y.id == c.id).for_each(|y| y.en_limpio = true);
        }
        (self.h.debe, self.h.pedida) = (true, ahora());
        self.ensuciar(RINCON);
        let (sello, id) = (sello(), c.id.clone());
        hilo("anotar", move || {
            dejar("por-subir", &sello, &x);
            if let Some(t) = limpiar {
                let f = dejar("por-limpiar", &format!("{sello}~{id}"), &t);
                largar("agenda.limpiar");
                leer();
                for _ in 0..620 {
                    if !f.exists() {
                        break; // quedó, o al minuto sube tal como se la escribió
                    }
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
            }
            leer();
            traer();
        });
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    fn cita(id: &str, serie: &str, d: i64) -> Cita {
        Cita { id: id.into(), serie: serie.into(), que: id.into(), desde: d * DIA, hasta: d * DIA + 3600, lugar: "Casa, Calle 1".into(), donde: "Casa".into(), detalle: "traer algo".into(), ..Default::default() }
    }
    fn quedan(cambio: &str) -> Vec<Cita> {
        let mut l = vec![cita("a", "", 1), cita("s1", "s", 2), cita("s2", "s", 3), cita("s3", "s", 4)];
        let suyo = Cuaderno { nombre: "mío".into(), dice: "Mío".into(), tinta: Tinta(1) };
        aplicar(&mut l, &[suyo], &Json::leer(cambio).unwrap(), 5.);
        l
    }
    fn nombres(l: &[Cita]) -> String {
        l.iter().map(|c| c.que.as_str()).collect::<Vec<_>>().join(" ")
    }
    #[test]
    fn lo_que_no_subio_ya_se_ve() {
        let l = quedan(r#"{"hacer":"anotar","en":"mío","id":"n","que":"n","donde":"","desde":"1970-01-03T12:00:00","hasta":"1970-01-03T13:00:00"}"#);
        assert_eq!(nombres(&l), "a s1 n s2 s3");
        assert_eq!((l[2].tinta, l[2].entero, l[2].anotada), (Tinta(1), false, 5.));
        // Cambiar una conserva lo que no se tocó; borrar una de una serie deja las otras; cortarla, las de antes.
        let l = quedan(r#"{"hacer":"cambiar","en":"mío","id":"s2","que":"otra","donde":"Casa","desde":"1970-01-04","hasta":"1970-01-05"}"#);
        assert_eq!((nombres(&l), l[2].notas(), l[2].serie.as_str(), l[2].entero), ("a s1 otra s3".into(), "Calle 1\ntraer algo".into(), "s", true));
        assert_eq!(nombres(&quedan(r#"{"hacer":"borrar","en":"mío","id":"s2"}"#)), "a s1 s3");
        assert_eq!(nombres(&quedan(r#"{"hacer":"cortar","en":"mío","id":"s2"}"#)), "a s1");
        // Pasarla a otro calendario la reemplaza, y si de ahí en más se repite, se lleva las que siguen.
        assert_eq!(nombres(&quedan(r#"{"hacer":"mover","en":"mío","id":"x","era":"a","que":"x","donde":"","desde":"1970-01-02","hasta":"1970-01-03"}"#)), "x s1 s2 s3");
        assert_eq!(nombres(&quedan(r#"{"hacer":"mover","en":"mío","id":"x","era":"s2","que":"x","donde":"","repite":"FREQ=WEEKLY","desde":"1970-01-04","hasta":"1970-01-05"}"#)), "a s1 x");
        // La serie entera cambia de nombre sin moverse.
        assert_eq!(nombres(&quedan(r#"{"hacer":"cambiar","id":"s","que":"danza","donde":""}"#)), "a danza danza danza");
    }
    #[test]
    fn se_entiende_lo_que_trae() {
        let c = Cita::leer(&Json::leer(r##"{"que":"Cena","desde":"2026-12-28T21:00:00","hasta":"2026-12-28T23:00:00","detalle":"va Ana\nhttps://ejemplo.com/a","color":"#7DA7FF"}"##).unwrap());
        assert_eq!((c.detalle.as_str(), c.abrir.as_str(), c.tinta), ("va Ana", "https://ejemplo.com/a", Tinta(0xFF7DA7FF)));
        let d = fecha::dia(2026, 12, 28);
        assert_eq!((c.toca(d - 1), c.toca(d), c.toca(d + 1)), (false, true, false));
        let entera = Cita { desde: d * DIA, hasta: (d + 2) * DIA, entero: true, ..Default::default() };
        assert_eq!((entera.toca(d - 1), entera.toca(d), entera.toca(d + 1), entera.toca(d + 2)), (false, true, true, false));
        let c = Cita::leer(&Json::leer(r#"{"que":"2 reservas","desde":"2026-12-28T19:00:00","son":[{"hora":"19:00","personas":6},{"hora":"20:30","personas":"3"}]}"#).unwrap());
        assert_eq!(c.son, [(19 * 3600, 6), (20 * 3600 + 1800, 3)].map(|(s, personas)| Reserva { cuando: d * DIA + s, personas }));
    }
}
