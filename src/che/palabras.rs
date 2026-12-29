//! Lo que se entiende sin preguntarle a la cabeza: si lo llaman, si es un «ajá», si que pare, si chau. Se mira sin tildes y de a palabras enteras.

use crate::patron::patron;

/// Sin tildes, sin signos y en minúscula: para comparar lo que se dijo.
pub fn llano(t: &str) -> String {
    let mut o = String::with_capacity(t.len());
    for c in t.chars().flat_map(char::to_lowercase) {
        let c = match c {
            'á' | 'à' | 'ä' | 'â' | 'ã' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            '\u{300}'..='\u{36f}' => continue,
            c if c.is_ascii_alphanumeric() => c,
            _ => ' ',
        };
        if c != ' ' || !o.is_empty() && !o.ends_with(' ') {
            o.push(c);
        }
    }
    o.truncate(o.trim_end().len());
    o
}
pub fn igual(a: &str, b: &str) -> bool {
    llano(a) == llano(b)
}

const CUELGAN: &str = "y e o u de del que el la los las un una con para por pero porque a al en mi tu su se me le lo es son eh este como cuando donde entre sin sobre hasta desde muy tipo osea ponele";
const ACUSAN: &str = "aja claro si ok okey dale mm mmm mhm ah bien bueno joya listo perfecto genial buenisimo obvio tal cual posta exacto jaja jajaja ja ahi va de una uh che";
const FRENAN: &str = "para pare no espera basta callate frena escucha escuchame corta banca cortala stop";
const VOCATIVO: &str = "che bueno listo dale ok okey no si ya gracias joya genial perfecto buenisimo y a ver";
const ACUSE: &str = "che listo dale ok okey bueno joya genial perfecto buenisimo gracias claro si ah aja mhm mm mmm";
const MURMURA: &str = "che listo dale ok okey bueno claro si ah aja mhm mm mmm ya bien capaz disculpa disculpame perdon perdona perdoname pf pff uf uff uh uhh eh ehh";
const CHAU: &[&str] = &["chau", "chauu", "chao", "adios", "corta", "cortala", "cortalo", "cuelga", "colga", "podes cortar", "puedes cortar", "nos vemos", "hasta luego", "hasta manana", "hasta despues", "eso es todo", "era eso", "nada mas"];
const COLA_CHAU: &str = "che gracias chau nomas por ahora";
const TERMINAN: &str = "che bueno listo dale ok okey no si ya esta eso es todo era nada mas muchas mil gracias por para joya genial perfecto buenisimo barbaro de una muy bien chau chauu chao nos vemos hablamos ahora nomas";
const A_CIERRE: &[&str] = &["gracias", "listo", "ya esta", "es todo", "era eso", "nada mas", "joya", "genial", "perfecto", "buenisimo", "barbaro", "chau", "chauu", "chao", "nos vemos", "hablamos"];
const FRENA: &[&str] = &["para", "frena", "basta", "callate", "silencio", "espera", "banca", "deja", "dejalo", "dejala", "detente"];
const COLA_FRENA: &str = "che un poco toque segundo cacho momento ahi ya asi";

fn es(p: &str, de: &str) -> bool {
    de.split(' ').any(|x| x == p)
}
fn todas(t: &str, de: &str) -> bool {
    !t.is_empty() && t.split(' ').all(|p| es(p, de))
}
/// ¿Es una de esas frases, con un «che, bueno» adelante o un «gracias» atrás?
fn orden(texto: &str, frases: &[&str], cola: &str) -> bool {
    let t = llano(texto);
    let mut t = t.as_str();
    loop {
        if frases.iter().any(|f| t.strip_prefix(f).is_some_and(|r| r.is_empty() || r.starts_with(' ') && todas(r.trim_start(), cola))) {
            return true;
        }
        match t.split_once(' ') {
            Some((p, resto)) if es(p, VOCATIVO) => t = resto,
            _ => return false,
        }
    }
}

/// Lo llama y nada más.
pub fn llama(t: &str) -> bool {
    todas(&llano(t), "che chee hola ola holas hey ey buenas")
}
pub fn acusa(t: &str) -> bool {
    todas(&llano(t), ACUSE)
}
/// Con algo en marcha, tampoco pide nada.
pub fn murmura(t: &str) -> bool {
    todas(&llano(t), MURMURA)
}
pub fn chau(t: &str) -> bool {
    orden(t, CHAU, COLA_CHAU)
}
/// Suena a que terminaron. Si terminaron o no, no sale de la palabra: lo decide la cabeza, que sabe de qué venían hablando.
pub fn despide(t: &str) -> bool {
    let l = llano(t);
    chau(t) || todas(&l, TERMINAN) && A_CIERRE.iter().any(|f| format!(" {l} ").contains(&format!(" {f} ")))
}
pub fn frena(t: &str) -> bool {
    orden(t, FRENA, COLA_FRENA)
}
/// Un sí para algo que lo esperaba, sin peros. Empieza por ahí: ni «¿qué pasa si lo borro?» ni «si lo borro se arregla» lo son.
pub fn afirma(t: &str) -> bool {
    let si = patron!(concat!(
        r"^\W*(s[ií]+|sep|sip|dale|sale(?=\W*(?:$|porfa|por favor|che|dale))|ok|okey|okay|de una|va(?!\W+a\b)|bueno|joya|perfecto|genial|buen[ií]simo|claro|obvio|exacto|correcto|afirmativo|(?:as[ií] )?est[aá] bien",
        r"|porfa|por favor|por supuesto|adelante|met[eé]le|hac[eé]lo|(?:mand|envi|borr|elimin|public|llam|confirm)[aá](?:l[aeo]s?|sel[ao]s?|mel[ao]s?)?)(?!\w)"
    ));
    let duda = patron!(concat!(
        r"[¿?]|(?<!\w)(no|nunca|par[aá]|fren[aá]|esper[aá]|banc[aá]|cambi[aá]\w*|agreg[aá]\w*|pon[eé]\w*|sac[aá]\w*|mejor|todav[ií]a|antes|pero|primero|en vez|en lugar|qu[eé]|cu[aá]l|qui[eé]n)(?!\w)",
        r"|^\W*si +(?!(?:s[ií]|dale|sale|che|ok|okey|okay|de una|claro|obvio|bueno|joya|perfecto|genial|porfa|por favor|por supuesto|est[aá] bien|gracias|adelante|met[eé]le|hac[eé]lo|(?:mand|envi|borr|elimin|public|llam|confirm)[aá](?:l[aeo]s?|sel[ao]s?|mel[ao]s?)?)(?!\w))"
    ));
    si.coincide(t) && !duda.coincide(t)
}
/// Quedó en un «de» o un «y»: no terminó.
pub fn cuelga(t: &str) -> bool {
    let t = llano(t);
    t.contains(' ') && t.rsplit(' ').next().is_some_and(|p| es(p, CUELGAN))
}
/// Con él hablando: ¿es para cortarlo, o sólo dice «ajá»? Si lo está saludando, alcanza con una palabra.
pub fn corta(t: &str, saluda: bool) -> bool {
    let p: Vec<&str> = t.split(' ').filter(|p| !p.is_empty()).collect();
    p.iter().any(|p| es(p, FRENAN)) || (saluda || p.len() >= 2) && !p.iter().all(|p| es(p, ACUSAN))
}

/// ¿Es su propia voz, que volvió por el micrófono? Sus palabras, en el mismo orden. La última puede haber llegado por la mitad.
pub fn eco(oyo: &str, dijo: &str) -> bool {
    let (oyo, dijo) = (llano(oyo), llano(dijo));
    let (n, d): (Vec<_>, Vec<_>) = (oyo.split(' ').collect(), dijo.split(' ').collect());
    let van = |(i, j): (usize, usize)| {
        let k = n[i..].iter().zip(&d[j..]).take_while(|(a, b)| a == b).count();
        k + (k >= 2 && i + k + 1 == n.len() && d.get(j + k).is_some_and(|p| p.starts_with(n[i + k]))) as usize
    };
    let mejor = (0..n.len()).flat_map(|i| (0..d.len()).map(move |j| (i, j))).map(van).max().unwrap_or(0);
    mejor == n.len() || mejor >= 3 && mejor as f32 >= n.len() as f32 * 0.7
}

/// Lo que no se dice en voz alta.
pub fn limpio(t: &str) -> String {
    let mut o = String::with_capacity(t.len());
    let mut r = t;
    while let Some(c) = r.chars().next() {
        // [así](https://…) es «así»
        if c == '[' && let Some(k) = r.find("](") && let Some(f) = r[k..].find(')') && !r[1..k].contains(['[', '\n']) {
            o.push_str(&r[1..k]);
            r = &r[k + f + 1..];
            continue;
        }
        if r.starts_with("http://") || r.starts_with("https://") {
            r = &r[r.find(char::is_whitespace).unwrap_or(r.len())..];
            continue;
        }
        match c {
            '\n' => {
                if o.trim_end().chars().last().is_some_and(|x| !".:;,!?…".contains(x)) {
                    o.truncate(o.trim_end().len());
                    o.push('.');
                }
                o.push(' ');
            }
            '*' | '_' | '`' | '#' | '«' | '»' | '~' | '|' | '[' | ']' | '\u{fe0f}' | '\u{2190}'..='\u{2bff}' | '\u{1f000}'..='\u{1faff}' => {}
            c => o.push(c),
        }
        r = &r[c.len_utf8()..];
    }
    o.split_whitespace().collect::<Vec<_>>().join(" ")
}
/// Hasta tantas letras, sin cortar una palabra.
pub fn corto(t: &str, letras: usize) -> String {
    let t = limpio(t);
    match t.char_indices().nth(letras) {
        None => t,
        Some((i, _)) => format!("{}…", &t[..t[..i].rfind(' ').unwrap_or(i)]),
    }
}

/// Hasta dónde llega la primera frase que ya está entera: con ella alcanza para ir empezando a decir. `n`: desde cuántas letras una coma también sirve.
pub fn frase(t: &str, n: usize) -> Option<usize> {
    let renglon = &t[..t.find('\n').unwrap_or(t.len())];
    let sigue = |i: usize| t[i..].chars().next().is_some_and(char::is_whitespace);
    let mut i = 0;
    while let Some(k) = renglon[i..].find(['.', '!', '?', '…']) {
        let resto = &renglon[i + k..];
        let j = i + k + resto.len() - resto.trim_start_matches(['.', '!', '?', '…']).trim_start_matches(['"', '»', '”', ')']).len();
        if sigue(j) {
            return Some(j);
        }
        i = j;
    }
    renglon.char_indices().skip(n).find(|&(i, c)| matches!(c, ',' | ';' | ':') && sigue(i + 1)).map(|(i, _)| i + 1).or_else(|| (renglon.len() < t.len()).then_some(renglon.len() + 1))
}
/// ¿Tiene algo que se pueda decir? «·» y «…» solos, no.
pub fn se_dice(t: &str) -> bool {
    t.contains(char::is_alphanumeric)
}

// --- de quién habla ---

fn suyas(t: &str) -> Vec<String> {
    llano(t).split(' ').filter(|p| !p.is_empty() && !es(p, "de del la el los las lo al y en hilo un una")).map(String::from).collect()
}
/// Qué tanto se parecen dos palabras, de 0 a 1: el doble de lo que comparten en orden, sobre el largo de las dos.
fn parecidas(a: &[u8], b: &[u8]) -> f32 {
    fn comparten(a: &[u8], b: &[u8]) -> usize {
        let (mut mejor, mut x, mut y) = (0, 0, 0);
        for i in 0..a.len() {
            for j in 0..b.len() {
                let k = a[i..].iter().zip(&b[j..]).take_while(|(p, q)| p == q).count();
                if k > mejor {
                    (mejor, x, y) = (k, i, j);
                }
            }
        }
        if mejor == 0 { 0 } else { mejor + comparten(&a[..x], &b[..y]) + comparten(&a[x + mejor..], &b[y + mejor..]) }
    }
    2. * comparten(a, b) as f32 / (a.len() + b.len()).max(1) as f32
}
/// El hilo del que habla: su id y su nombre. Con varios que se llaman igual, manda el frente. Si no queda claro, cuáles hay.
pub fn cual_hilo(nombre: &str, hilos: &[(String, String, String)]) -> Result<(String, String), String> {
    let busca = suyas(nombre);
    let mut puntos: Vec<(f32, &str, String)> = vec![];
    for (id, n, frente) in hilos {
        let solo = hilos.iter().filter(|h| h.1 == *n).count() == 1;
        let como = if solo { n.clone() } else { format!("{n} de {frente}") };
        for x in [solo.then(|| suyas(n)), Some(suyas(&format!("{n} {frente}")))].into_iter().flatten() {
            let van = busca.iter().filter(|p| x.iter().any(|q| *p == q || p.len() > 3 && parecidas(p.as_bytes(), q.as_bytes()) >= 0.8)).count() as f32;
            if van > 0. && van >= busca.len() as f32 / 2. {
                puntos.push((if busca == x { 3. } else { van / busca.len() as f32 + van / x.len() as f32 / 2. }, id, como.clone()));
            }
        }
    }
    puntos.sort_by(|a, b| b.0.total_cmp(&a.0));
    if let Some(p) = puntos.first()
        && puntos.iter().find(|q| q.1 != p.1).is_none_or(|q| p.0 >= 1. && p.0 - q.0 > 0.15)
    {
        return Ok((p.1.into(), p.2.clone()));
    }
    let mut hay: Vec<String> = if puntos.is_empty() { hilos.iter().map(|h| h.1.clone()).collect() } else { puntos.into_iter().map(|p| p.2).collect() };
    let mut vistos = std::collections::HashSet::new();
    hay.retain(|x| vistos.insert(x.clone()));
    hay.truncate(12);
    Err(format!("no sé cuál es «{nombre}»: hay {}", hay.join(", ")))
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn que_quiso_decir() {
        assert!(llama("¡Che!") && llama("hola, che") && !llama("che, qué hora es"));
        assert!(chau("bueno, chau") && chau("listo gracias nos vemos") && chau("Chau, gracias.") && !chau("cortá el video"));
        assert!(despide("listo, bueno, ya está") && despide("gracias, che") && despide("no, nada, era eso") && despide("chau") && !despide("ajá") && !despide("dale") && !despide("gracias, y decile que venga"));
        assert!(frena("pará un toque") && frena("che, basta") && !frena("para mañana qué tengo"));
        assert!(acusa("dale, joya") && !acusa("dale, mandalo"));
        assert!(murmura("uh, disculpá") && murmura("capaz") && !murmura("capaz mañana"));
        for t in "sí|Sí.|si|sí, sí|si dale|si, borralo|si borralo|dale|dale mandalo|dale, sale|ok|de una|mandalo|borrá|perfecto|bueno dale|Sale porfa.|sale|porfa|por favor|va|sí, está bien|así está bien".split('|') {
            assert!(afirma(t), "es un sí: {t}");
        }
        for t in "no|no, pará|mm|¿qué pasa si lo borro?|qué pasa si lo borro|si lo borro se arregla|si borrás eso me quedo sin nada|¿sí?|¿seguro?|sí, pero cambiale la hora|dale pero sin el chau|esperá|mejor mañana|¿qué dice?|sigamos|vale la pena|va a llover|bancá|sale ocho lucas|por favor no|borraste cualquiera|mandaste mal|obvio que no|contame de qué se trata".split('|') {
            assert!(!afirma(t), "no es un sí: {t}");
        }
        assert!(cuelga("fijate si el") && !cuelga("fijate eso") && !cuelga("de"));
        assert!(corta("no", false) && corta("che pero qué", false) && !corta("aja si", false) && !corta("bueno", false));
        assert!(corta("fijate", true) && !corta("fijate", false) && !corta("che", true) && !corta("", true));
        assert!(eco("cinco según el sistema", "Cincuenta y cinco, según el sistema.") && !eco("cuántos hay de", "Cincuenta y cinco, según el sistema."));
        assert!(eco("Se me cor", "Se me corta la voz, bancame.") && !eco("se me ocurre", "Se me corta la voz, bancame.") && !eco("no", "Nosotros dos."));
    }
    #[test]
    fn frases() {
        let corta = |t: &str, n| frase(t, n).map(|i| t[..i].to_string());
        assert_eq!(corta("Y, siete te quedan. Fij", 5), Some("Y, siete te quedan.".into()));
        assert_eq!(corta("cincuenta y cinco, según", 5), Some("cincuenta y cinco,".into()));
        assert_eq!(corta("Y, siete", 5), None);
        assert_eq!(corta("Son 2.300 pesos", 5), None);
        assert_eq!(corta("a ver\n", 5), Some("a ver\n".into()));
        assert_eq!(limpio("**Hola** [acá](https://x.y/z) mirá https://a.b\nchau 🙂"), "Hola acá mirá. chau");
    }
    #[test]
    fn hilos() {
        let h = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());
        let l = [h("1", "Ventas", "Local"), h("2", "Diseño y Marca", "Local"), h("3", "Operación", "Local"), h("4", "Ventas mayoristas", "Depósito"), h("5", "PC", "Casa")];
        assert_eq!(cual_hilo("ventas", &l).unwrap().0, "1");
        assert_eq!(cual_hilo("el de diseño", &l).unwrap().0, "2");
        assert_eq!(cual_hilo("la pc", &l).unwrap().0, "5");
        assert!(cual_hilo("sueldos", &l).unwrap_err().contains("Operación"));
    }
}
