//! Lo que uno escribe en un día del calendario, separado en qué es, a qué hora y si se repite.
use crate::fecha::{self, DIA};

/// «19:30 danza», «dentista a las 10», «feria de 10 a 14», «cena 21hs», «danza los martes y jueves 19 a 21». Sin hora es de todo el día, y sin fin dura
/// una hora.
#[derive(Clone, PartialEq, Debug)]
pub struct Nota {
    pub que: String,
    pub desde: i64,
    pub hasta: i64,
    pub entero: bool,
    /// La regla, como se la escribe en un calendario.
    pub repite: String,
    /// Los pedazos que son la hora y cada cuánto: de qué letra a qué letra.
    pub marcas: Vec<(usize, usize)>,
}

// Cada una mira si en ese lugar dice algo y devuelve dónde sigue lo demás.

fn espacios(t: &[char], i: usize) -> usize {
    i + t[i..].iter().take_while(|c| c.is_whitespace()).count()
}
fn dice(t: &[char], i: usize, que: &str) -> Option<usize> {
    let n = que.chars().count();
    (t.len() >= i + n && que.chars().zip(&t[i..]).all(|(a, b)| a == *b)).then_some(i + n)
}
/// Una de estas palabras, y espacio.
fn palabra(t: &[char], i: usize, son: &[&str]) -> Option<usize> {
    son.iter().find_map(|p| dice(t, i, p).map(|j| (j, espacios(t, j))).filter(|(j, k)| k > j).map(|x| x.1))
}
fn termina(t: &[char], i: usize) -> bool {
    match t.get(i) {
        None => true,
        Some('.') => !t.get(i + 1).is_some_and(char::is_ascii_digit),
        Some(c) => c.is_whitespace() || ",;)".contains(*c),
    }
}

#[derive(Clone, Copy)]
struct Hora {
    h: i64,
    /// Los minutos y con qué se los separó.
    m: Option<(char, i64)>,
}
fn hora(t: &[char], i: usize) -> Option<(usize, Hora)> {
    let cifra = |i: usize| t.get(i).and_then(|c| c.to_digit(10)).map(i64::from);
    let (mut j, mut h) = (i + 1, cifra(i)?);
    if let Some(d) = cifra(j) {
        (j, h) = (j + 1, h * 10 + d);
    }
    let m = t.get(j).filter(|c| ":.".contains(**c)).and_then(|c| Some((*c, cifra(j + 1).filter(|d| *d < 6)? * 10 + cifra(j + 2)?)));
    Some((if m.is_some() { j + 3 } else { j }, Hora { h, m }))
}
/// «hs» y parecidas atrás de una hora, si terminan ahí. Sin nada, la hora misma tiene que terminar.
fn unidad(t: &[char], i: usize, son: &[&'static str]) -> Option<(usize, &'static str)> {
    let j = espacios(t, i);
    son.iter().find_map(|u| dice(t, j, u).filter(|k| termina(t, *k)).map(|k| (k, *u))).or_else(|| termina(t, i).then_some((i, "")))
}

/// Lo que se entendió de una hora: cuándo empieza y, si lo dice, cuándo termina.
type Horario = (Hora, Option<Hora>);

/// «de 10 a 14», «19:30-21:00», «9 a 11hs». Con días dichos alcanza «19 a 21»; sin nada de eso, «3 a 5» no es una hora.
fn rango(t: &[char], i: usize, con_dias: bool) -> Option<(usize, Option<Horario>)> {
    let de = palabra(t, i, &["de", "desde"]).map(|j| palabra(t, j, &["la", "las"]).unwrap_or(j));
    let (j, a) = hora(t, de.unwrap_or(i))?;
    let j = espacios(t, j);
    for s in ["horas", "hs", "h", ""] {
        let Some(k) = dice(t, j, s).map(|k| espacios(t, k)) else { continue };
        for une in ["hasta", "a", "-", "–"] {
            let Some(k) = dice(t, k, une).map(|k| espacios(t, k)) else { continue };
            let las = palabra(t, k, &["la", "las"]);
            let Some((k, b)) = hora(t, las.unwrap_or(k)) else { continue };
            if let Some((fin, s2)) = unidad(t, k, &["horas", "hs", "h"]) {
                let clara = a.m.is_some() || b.m.is_some() || (!s.is_empty() || !s2.is_empty() || con_dias) && a.h > 6;
                let es = a.h < 24 && b.h <= 24 && (de.is_some() || las.is_none() && clara);
                return Some((fin, es.then_some((a, Some(b)))));
            }
        }
    }
    None
}
/// «a las 10», «21:30», «21hs», «5 pm». Un número suelto no es una hora: «mesa 12», «2 hs» de clase, «15.50» de plata.
fn sola(t: &[char], i: usize) -> Option<(usize, Option<Horario>)> {
    let de = palabra(t, i, &["a", "desde"]).and_then(|j| palabra(t, j, &["la", "las"]));
    let (j, mut a) = hora(t, de.unwrap_or(i))?;
    let (fin, s) = unidad(t, j, &["horas", "hs", "h", "am", "pm"])?;
    let es = match s {
        "am" | "pm" => {
            let es = (1..=12).contains(&a.h);
            a.h = a.h % 12 + if s == "pm" { 12 } else { 0 };
            es
        }
        _ => a.h < 24 && (de.is_some() || a.m.is_some_and(|m| m.0 == ':') || !s.is_empty() && (a.h > 6 || a.m.is_some())),
    };
    Some((fin, es.then_some((a, None))))
}

/// Qué días, con el domingo en cero: «los martes y jueves», «cada domingo», «todas las semanas» (que no dice cuáles).
fn cada(t: &[char], i: usize) -> Option<(usize, Vec<usize>)> {
    const DIAS: [(&str, usize); 13] = [("domingos", 0), ("domingo", 0), ("lunes", 1), ("martes", 2), ("miércoles", 3), ("miercoles", 3), ("jueves", 4), ("viernes", 5), ("sábados", 6), ("sabados", 6), ("sábado", 6), ("sabado", 6), ("", 7)];
    let dia = |i: usize| DIAS.iter().filter(|d| d.1 < 7).find_map(|(d, n)| Some((dice(t, i, d)?, *n)));
    let todas = palabra(t, i, &["todas"]).and_then(|j| palabra(t, j, &["las"])).and_then(|j| dice(t, j, "semanas")).or_else(|| palabra(t, i, &["cada"]).and_then(|j| dice(t, j, "semana")));
    if let Some(fin) = todas.filter(|j| termina(t, *j)) {
        return Some((fin, vec![]));
    }
    let de = palabra(t, i, &["cada"]).or_else(|| palabra(t, palabra(t, i, &["todos"]).unwrap_or(i), &["los"]))?;
    let (mut fin, uno) = dia(de)?;
    let mut son = vec![uno];
    loop {
        let j = espacios(t, fin);
        let sigue = if t.get(j) == Some(&',') { Some(espacios(t, j + 1)) } else if j > fin { palabra(t, j, &["y"]) } else { None };
        let Some((j, d)) = sigue.and_then(dia) else { break };
        (fin, _) = (j, son.push(d));
    }
    termina(t, fin).then_some((fin, son))
}

/// Todas las que hay, de izquierda a derecha y sin pisarse. Sólo empiezan donde empieza una palabra.
fn buscar<T>(t: &[char], f: impl Fn(usize) -> Option<(usize, T)>) -> Vec<(usize, usize, T)> {
    let (mut v, mut i) = (vec![], 0);
    while i < t.len() {
        let hay = if i == 0 || t[i - 1].is_whitespace() { f(i) } else { None };
        i = match hay {
            Some((fin, x)) => {
                v.push((i, fin, x));
                fin
            }
            None => i + 1,
        };
    }
    v
}

impl Nota {
    /// `dia`: en cuál se la está anotando.
    pub fn leer(s: &str, mut dia: i64) -> Nota {
        let letras: Vec<char> = s.chars().collect();
        let t: Vec<char> = letras.iter().map(|c| c.to_lowercase().next().unwrap_or(*c)).collect();
        let cada = buscar(&t, |i| cada(&t, i)).into_iter().next();
        let clara = |v: Vec<(usize, usize, Option<Horario>)>| v.into_iter().find_map(|(a, b, x)| Some((a, b, x?)));
        let hora = clara(buscar(&t, |i| rango(&t, i, cada.is_some()))).or_else(|| clara(buscar(&t, |i| sola(&t, i))));

        let mut marcas: Vec<(usize, usize)> = hora.iter().map(|x| (x.0, x.1)).chain(cada.iter().map(|x| (x.0, x.1))).collect();
        marcas.sort();
        let sin: String = letras.iter().enumerate().filter(|(i, _)| !marcas.iter().any(|m| m.0 <= *i && *i < m.1)).map(|x| x.1).collect();
        let que = sin.split_whitespace().collect::<Vec<_>>().join(" ").trim_matches([' ', ',', ';', '-', '–', ':']).to_string();
        let mut n = Nota { que, desde: dia * DIA, hasta: (dia + 1) * DIA, entero: true, repite: String::new(), marcas };
        if n.que.is_empty() {
            return Nota { que: s.trim().into(), marcas: vec![], ..n }; // una hora sola no dice qué es
        }
        if let Some((_, _, mut son)) = cada {
            son.sort_by_key(|d| (d + 6) % 7);
            son.dedup();
            while !son.is_empty() && !son.contains(&fecha::de_la_semana(dia)) {
                dia += 1; // «los martes» anotado un lunes arranca mañana
            }
            let cuales: Vec<&str> = son.iter().map(|d| ["SU", "MO", "TU", "WE", "TH", "FR", "SA"][*d]).collect();
            n.repite = format!("FREQ=WEEKLY{}{}", if son.is_empty() { "" } else { ";BYDAY=" }, cuales.join(","));
            (n.desde, n.hasta) = (dia * DIA, (dia + 1) * DIA);
        }
        if let Some((_, _, (a, b))) = hora {
            let en = |x: Hora| dia * DIA + x.h * 3600 + x.m.map_or(0, |m| m.1) * 60;
            (n.entero, n.desde) = (false, en(a));
            n.hasta = b.map_or((n.desde + 3600).min(n.hasta), en);
            if n.hasta <= n.desde {
                n.hasta += DIA; // «de 23 a 2»
            }
        }
        n
    }
}

/// Como se la escribiría, para corregirla en su renglón.
pub fn decir(que: &str, desde: i64, hasta: i64, entero: bool) -> String {
    let hasta = if hasta == desde + 3600 || hasta <= desde { String::new() } else { format!(" a {}", fecha::hora(hasta)) };
    if entero { que.into() } else { format!("{}{hasta} {que}", fecha::hora(desde)) }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn lo_que_entiende() {
        let dia = fecha::dia(2026, 12, 30); // un miércoles
        for c in [
            "danza 19:30|danza|19:30 a 20:30",
            "19:30 danza|danza|19:30 a 20:30",
            "danza 19:30 a 21|danza|19:30 a 21:00",
            "feria de 10 a 14|feria|10:00 a 14:00",
            "19:30-21:00 danza|danza|19:30 a 21:00",
            "dentista a las 10|dentista|10:00 a 11:00",
            "cena 21hs con Ana|cena con Ana|21:00 a 22:00",
            "cena 21 hs|cena|21:00 a 22:00",
            "gym 7am|gym|7:00 a 8:00",
            "café 5 pm|café|17:00 a 18:00",
            "fiesta de 23 a 2|fiesta|23:00 a 2:00",
            "fiesta 23:30|fiesta|23:30 a 0:00",
            "danza de las 19 a las 21|danza|19:00 a 21:00",
            "mesa 12 a las 21:30|mesa 12|21:30 a 22:30",
            "turno 9.30 hs|turno|9:30 a 10:30",
            "danza, 19:30|danza|19:30 a 20:30",
            "cumple de mamá a la 1|cumple de mamá|1:00 a 2:00",
            "danza 9 a 11hs|danza|9:00 a 11:00",
            "danza 19 hasta 21 hs|danza|19:00 a 21:00",
            "cumple de mamá|cumple de mamá|día",
            "pagar 1.500|pagar 1.500|día",
            "pagar 15.50|pagar 15.50|día",
            "mesa 12|mesa 12|día",
            "clase 2 hs|clase 2 hs|día",
            "comprar 3 a 5 kilos|comprar 3 a 5 kilos|día",
            "tel 11 4242 1010|tel 11 4242 1010|día",
            "19:30|19:30|día",
            "viaje 28/12|viaje 28/12|día",
            "danza 25:00|danza 25:00|día",
            "piso 3b 10-12-2026|piso 3b 10-12-2026|día",
            "danza los martes y jueves 19:30 a 21|danza|19:30 a 21:00|31/12 FREQ=WEEKLY;BYDAY=TU,TH",
            "19:30 danza todos los miércoles|danza|19:30 a 20:30|30/12 FREQ=WEEKLY;BYDAY=WE",
            "todos los lunes, miercoles y viernes 9:00 gym|gym|9:00 a 10:00|30/12 FREQ=WEEKLY;BYDAY=MO,WE,FR",
            "cada domingo feria de 10 a 14|feria|10:00 a 14:00|3/1 FREQ=WEEKLY;BYDAY=SU",
            "danza todas las semanas 19:30|danza|19:30 a 20:30|30/12 FREQ=WEEKLY",
            "danza los martes y jueves 19 a 21|danza|19:00 a 21:00|31/12 FREQ=WEEKLY;BYDAY=TU,TH",
            "los martes comprar 3 a 5 kilos|comprar 3 a 5 kilos|día|5/1 FREQ=WEEKLY;BYDAY=TU",
            "los sábados ensayo|ensayo|día|2/1 FREQ=WEEKLY;BYDAY=SA",
            "los martes 19:30|los martes 19:30|día",
            "cena con los Martínez 21:00|cena con los Martínez|21:00 a 22:00",
            "martes de milonga|martes de milonga|día",
        ] {
            let p: Vec<&str> = c.split('|').collect();
            let n = Nota::leer(p[0], dia);
            let da = if n.entero { "día".into() } else { format!("{} a {}", fecha::hora(n.desde), fecha::hora(n.hasta)) };
            let repite = if n.repite.is_empty() { String::new() } else { format!("{} {}", fecha::corta(n.desde.div_euclid(DIA)), n.repite) };
            assert_eq!((n.que.as_str(), da.as_str(), repite.as_str()), (p[1], p[2], *p.get(3).unwrap_or(&"")), "«{}»", p[0]);
            // Ida y vuelta: abrir un renglón y no tocarlo lo deja igual.
            let v = Nota::leer(&decir(&n.que, n.desde, n.hasta, n.entero), n.desde.div_euclid(DIA));
            assert_eq!((v.que, v.desde, v.hasta), (n.que, n.desde, n.hasta), "de vuelta «{}»", p[0]);
        }
    }
}
