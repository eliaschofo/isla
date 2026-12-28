//! Las fechas, siempre en la hora de acá. Un día es cuántos van desde 1970; un momento, los segundos.
use windows::Win32::System::SystemInformation::GetLocalTime;

pub const DIA: i64 = 86400;
const DIAS: [&str; 7] = ["domingo", "lunes", "martes", "miércoles", "jueves", "viernes", "sábado"];
const MESES: [&str; 12] = ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"];

pub fn dia(año: i64, mes: i64, d: i64) -> i64 {
    // El año empieza en marzo: así el día que sobra cae al final.
    let a = año - (mes < 3) as i64;
    let en_el_año = (153 * (mes + if mes < 3 { 9 } else { -3 }) + 2) / 5 + d - 1;
    365 * a + a.div_euclid(4) - a.div_euclid(100) + a.div_euclid(400) + en_el_año - 719468
}
/// Año, mes y día.
pub fn partes(k: i64) -> (i64, i64, i64) {
    let z = k + 719468;
    let (era, d) = (z.div_euclid(146097), z.rem_euclid(146097));
    let a = (d - d / 1460 + d / 36524 - d / 146096) / 365;
    let d = d - (365 * a + a / 4 - a / 100);
    let m = (5 * d + 2) / 153;
    let mes = m + if m < 10 { 3 } else { -9 };
    (a + era * 400 + (mes < 3) as i64, mes, d - (153 * m + 2) / 5 + 1)
}
/// El domingo es el cero.
pub fn de_la_semana(k: i64) -> usize {
    (k + 4).rem_euclid(7) as usize
}
/// El primero de este mes, o del que está a tantos meses.
pub fn primero(k: i64, corrido: i64) -> i64 {
    let (a, m, _) = partes(k);
    let m = a * 12 + m - 1 + corrido;
    dia(m.div_euclid(12), m.rem_euclid(12) + 1, 1)
}

pub fn ya() -> i64 {
    let t = unsafe { GetLocalTime() };
    dia(t.wYear as i64, t.wMonth as i64, t.wDay as i64) * DIA + t.wHour as i64 * 3600 + t.wMinute as i64 * 60 + t.wSecond as i64
}
pub fn hoy() -> i64 {
    ya().div_euclid(DIA)
}
/// Cuánto hay que sumarle a la hora de Greenwich para tener la de acá.
fn corrimiento() -> i64 {
    let d = ya() - crate::util::hora() as i64;
    (d + 450).div_euclid(900) * 900
}
pub fn de_unix(s: f64) -> i64 {
    s as i64 + corrimiento()
}
/// La que Windows le pone a un archivo o a un aviso: décimas de microsegundo desde 1601.
pub fn de_windows(t: i64) -> i64 {
    de_unix((t / 10_000_000 - 11_644_473_600) as f64)
}
pub fn de_archivo(t: std::io::Result<std::time::SystemTime>) -> i64 {
    t.ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| de_unix(d.as_secs_f64()))
}

/// «2026-12-27» o «2026-12-27T21:12:55»: el momento, o las cero de ese día.
pub fn leer(s: &str) -> Option<i64> {
    let n = |a: usize, b: usize| s.get(a..b)?.parse::<i64>().ok();
    let (a, m, d) = (n(0, 4)?, n(5, 7)?, n(8, 10)?);
    ((1..=12).contains(&m) && (1..=31).contains(&d)).then(|| dia(a, m, d) * DIA + n(11, 13).unwrap_or(0) * 3600 + n(14, 16).unwrap_or(0) * 60 + n(17, 19).unwrap_or(0))
}
/// Y al revés. De algo de todo el día va sólo la fecha.
pub fn escribir(t: i64, con_hora: bool) -> String {
    let ((a, m, d), s) = (partes(t.div_euclid(DIA)), t.rem_euclid(DIA));
    if con_hora { format!("{a:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{a:04}-{m:02}-{d:02}") }
}

/// «9:05»
pub fn hora(t: i64) -> String {
    let s = t.rem_euclid(DIA);
    format!("{}:{:02}", s / 3600, s / 60 % 60)
}
/// «jueves 5»
pub fn con_dia(k: i64) -> String {
    format!("{} {}", DIAS[de_la_semana(k)], partes(k).2)
}
/// «jueves 5 de febrero»
pub fn entera(k: i64) -> String {
    format!("{} de {}", con_dia(k), MESES[partes(k).1 as usize - 1])
}
/// «5/2»
pub fn corta(k: i64) -> String {
    let (_, m, d) = partes(k);
    format!("{d}/{m}")
}
/// «5 feb»
pub fn con_mes(k: i64) -> String {
    let (_, m, d) = partes(k);
    format!("{d} {}", &MESES[m as usize - 1][..3])
}
/// «Febrero 2027»
pub fn mes(k: i64) -> String {
    let (a, m, _) = partes(k);
    mayuscula(&format!("{} {a}", MESES[m as usize - 1]))
}
pub fn mayuscula(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |p| p.to_uppercase().chain(c).collect())
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn ida_y_vuelta() {
        assert_eq!((dia(1970, 1, 1), dia(2026, 12, 28), dia(2000, 2, 29)), (0, 20815, 11016));
        for k in (-800_000..900_000).step_by(37) {
            let (a, m, d) = partes(k);
            assert_eq!(dia(a, m, d), k);
        }
        assert_eq!((con_dia(20815), entera(20815), corta(20815), mes(20815)), ("lunes 28".into(), "lunes 28 de diciembre".into(), "28/12".into(), "Diciembre 2026".into()));
        assert_eq!((partes(primero(20815, 2)), partes(primero(20815, -12)), partes(primero(20815, 0))), ((2027, 2, 1), (2025, 12, 1), (2026, 12, 1)));
        let t = leer("2026-12-28T09:05:00").unwrap();
        assert_eq!((hora(t), escribir(t, true), escribir(t, false)), ("9:05".into(), "2026-12-28T09:05:00".into(), "2026-12-28".into()));
        assert_eq!((leer(""), leer("2026-13-01"), leer("2026-12-28")), (None, None, Some(20815 * DIA)));
    }
}
