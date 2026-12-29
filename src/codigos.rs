//! Códigos de ingreso. Quedan en memoria unos minutos. Sólo suben a la esquina los que hacen falta en la PC.
use crate::{
    config::config,
    cosa, imagen,
    json::{Json, de_base64},
    lienzo::Foto,
    patron::{Patron, literal, patron},
    red, sistema, sitios,
    util::*,
};
use std::collections::HashMap;
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::{Arc, Condvar, LazyLock, Mutex};
use std::time::{Duration, SystemTime};
use windows::Win32::Foundation::HWND;
use windows::Win32::Globalization::u_isdigit;
use windows::Win32::Security::Cryptography::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Accessibility::*;

const VIDA: u64 = 300_000;
const YA_COPIADO: u64 = 30_000;
const AUSENTE: u32 = 180;
const NO_SON_INGRESO: &[&str] = &["t3 code (beta)", "t3 code", "windowsterminal", "conhost", "explorer", "cmd", "pwsh", "powershell", "isla", ""];

static INGRESO: LazyLock<Patron> = LazyLock::new(|| {
    Patron::nuevo(
        r"inici\w+ sesi|sesi[oó]n|sign.?in|log.?in\b|log.?on\b|ingres|acced|verif|autentic|authentic|two.factor|two.step|\b2fa\b|dos pasos|one.time|\botp\b|(?:enter|security|confirmation) code|c[oó]digo de|identi(?:dad|ty)|cuentas de google|google accounts|cuenta (?:de )?microsoft|microsoft account|confirm access|checkpoint|check your (?:email|inbox)",
        true,
    )
});
static PIDE_CODIGO: LazyLock<Patron> = LazyLock::new(|| Patron::nuevo(r"c[oó]digo|\bcode\b|otp|\botc\b|2fa|one.time|verif|autentic|authentic|token|\bpin\b|d[ií]git|x{4,}", true));
static PLATA: LazyLock<Patron> = LazyLock::new(|| {
    Patron::nuevo(
        r"\b(banco|bank\w*|galicia|santander|bbva|macro|icbc|hsbc|supervielle|brubank|ual[aá]|naranja ?x|mercado ?pago|cuenta dni|lemon|binance|ripio|visa|mastercard|amex|payway|prisma|paypal|transfer\w*|compra|compras|pago|pagos|payment|purchase|tarjeta|cbu|cvu)\b",
        true,
    )
});
static NAVEGADOR: LazyLock<Patron> = LazyLock::new(|| Patron::nuevo(r"\s[-–—]\s(Google Chrome|Mozilla Firefox|Microsoft\W+Edge|Helium|Zen Browser)\b.*$", false));
static AJENO: LazyLock<Patron> = LazyLock::new(|| {
    Patron::nuevo(
        r"https?://\S+|c[oó]digos? (?:de |del |para )?(?:descuento|promo\w*|cup[oó]n|postal|barras?|seguimiento|reserva|pedido|operaci[oó]n|autorizaci[oó]n|entrega|retiro|producto|referencia|art[ií]culo|cliente|[aá]rea|pa[ií]s|qr)\b|\b(?:promo\w*|discount|coupon|tracking|zip|postal|area|country|order|booking|reference|source|qr|bar|status|error|dress)[ -]?codes?\b|\+?\d[\d ()-]{8,}\d",
        true,
    )
});
static CLAVE: LazyLock<Patron> = LazyLock::new(|| {
    Patron::nuevo(
        r"c[oó]digos?\b|\bcodes?\b|\bclaves?\b|passcode|one.?time pass\w*|\bpin\b|\botp\b|\btoken\b|contrase[nñ]a (?:de un solo uso|temporal|din[aá]mica|provisoria|[uú]nica)|n[uú]mero de (?:verificaci[oó]n|seguridad)|(?:verification|security) number",
        true,
    )
});
static ENTRAR: LazyLock<Patron> = LazyLock::new(|| {
    Patron::nuevo(
        r"verific|verify|ingres[aáeo]|acce(?:so|der|d[eé]|ss)|sesi[oó]n|sign.?in|log.?in\b|segurid|security|identi(?:dad|ty)|autentic|authentic|(?:\bno|\bnot|n't|never|nunca)\W+(?:\w+\W+){0,2}(?:compart|share)|one.?time|un solo uso|temporal\b|temporary|passcode|\botp\b|\b2fa\b|two.factor",
        true,
    )
});
static OFERTA: LazyLock<Patron> = LazyLock::new(|| Patron::nuevo(r"descuento|% ?off|cup[oó]n|coupon|discount|promo|env[ií]o gratis|repartidor|oferta", true));
static SUELTO: LazyLock<Patron> = LazyLock::new(|| {
    Patron::nuevo(
        r"(?<![\w$€#/%&=+@])(?<!\d[.,: -])(?<!\w-)(?<!\*{3})(?:\d{3}[ -]\d{3}|\d{4} \d{4}|\d{4,8}|[A-Z0-9]{3,4}-[A-Z0-9]{3,4}|(?=[A-Z]*\d)(?=\d*[A-Z])[A-Z0-9]{5,8})(?![\w%]|[.,:/ -]\d)",
        false,
    )
});

fn cifra(c: char) -> bool {
    unsafe { u_isdigit(c as i32) != 0 }
}

/// Busca el número más cerca de la palabra «código». La distancia se mide sobre el mensaje ya limpio.
fn sacar(texto: &str) -> String {
    if let Some(m) = patron!(r"(?m)^@[\w.-]+ #(\w{4,10})\b", false).primera(texto).or_else(|| patron!(r"\bG-(\d{6})\b", false).primera(texto)) {
        return m.grupos[1].clone();
    }
    let t = patron!(r"(?<!\d[ \n]?)\b\d(?:[ \n]\d){3,7}\b(?![ \n]?\d)", false).reemplazar(texto, |x| x.replace([' ', '\n'], ""));
    let t = AJENO.reemplazar(&t, |_| " ".into());
    let entra = ENTRAR.coincide(&t);
    let oferta = OFERTA.coincide(&t);
    if !entra && (oferta || t.encode_utf16().count() > 200) {
        return String::new();
    }
    if entra && let Some(m) = patron!(r"\b(?:us[aáe]|enter|ingres[aá]|escrib[ií])\w* (?:el |the )?(\d{4,8}) (?:para|to|as|como)\b").primera(&t) {
        return m.grupos[1].clone();
    }

    let t: Vec<_> = t.encode_utf16().collect();
    let claves = CLAVE.todas(&t);
    let (mut mejor, mut menos) = (String::new(), 71);
    for c in SUELTO.todas(&t) {
        let v = String::from_utf16_lossy(&t[c.clone()]);
        let cifras = v.chars().all(|x| cifra(x) || matches!(x, ' ' | '-'));
        if oferta && !cifras {
            continue;
        }
        // Antes del número gana la última clave que terminó. Después, la primera, con ocho de recargo.
        let i = claves.partition_point(|k| k.end <= c.start);
        let mut puntos = 999;
        if i > 0 {
            puntos = puntos.min((c.start - claves[i - 1].end) as i32);
        }
        let j = claves.partition_point(|k| k.start < c.start.max(c.end.saturating_sub(8)));
        if let Some(k) = claves.get(j) {
            puntos = puntos.min((k.start + 8 - c.end) as i32);
        }
        if cifras && v.chars().filter(|&x| cifra(x)).count() == 6 {
            puntos -= 15;
        }
        if !cifras {
            puntos += 15;
        }
        if patron!(r"^(19|20)\d\d$", false).coincide(&v) {
            puntos += 60;
        }
        // Solo en su renglón, aunque venga citado. Si el de arriba habla del código, lo largo de esa frase no cuenta.
        let renglon = |hasta: usize| t[..hasta].iter().rposition(|&x| x == 10).map_or(0, |n| n + 1);
        let ini = renglon(c.start);
        if t[ini..c.start].iter().all(|x| [32, 62].contains(x)) && (c.end == t.len() || t[c.end] == 10) {
            if i > 0 && claves[i - 1].start >= renglon(ini.saturating_sub(1)) {
                puntos = puntos.min(60);
            }
            puntos -= 20;
        }
        if puntos < menos {
            menos = puntos;
            mejor = if cifras { v.replace([' ', '-'], "") } else { v };
        }
    }
    mejor
}

pub fn probar(archivo: &str) -> i32 {
    let Ok(s) = std::fs::read_to_string(archivo) else { return 1 };
    let (mut mal, mut van) = (0, 0);
    for (n, l) in s.trim_start_matches('\u{feff}').lines().enumerate() {
        let Some((p, t)) = l.split_once('\t') else { continue };
        let (espera, da) = if let Some(resto) = p.strip_prefix("totp ") {
            let (seg, espera) = resto.split_once(' ').unwrap_or_default();
            (espera, seg.parse().ok().and_then(|seg| totp(t, seg)).unwrap_or_default())
        } else if let Some(d) = p.strip_prefix("sitio") {
            let (de, texto) = t.split_once('|').unwrap_or_default();
            (d.trim(), sitios::cual(&texto.trim().replace("\\n", "\n"), de.trim()))
        } else {
            (p, sacar(&t.replace("\\n", "\n")))
        };
        van += 1;
        if da != espera {
            mal += 1;
            println!("falló el renglón {}", n + 1);
        }
    }
    println!("{} de {van} bien", van - mal);
    i32::from(mal != 0)
}

/// Un valor de la dirección. En la consulta HTTP el signo más vale un espacio, en una semilla se deja como está.
pub(crate) fn desescapar(s: &str) -> String {
    let mut b = s.as_bytes();
    let mut sale = Vec::with_capacity(b.len());
    while let Some((&x, resto)) = b.split_first() {
        if x == b'%'
            && let [a, c, cola @ ..] = resto
            && let (Some(a), Some(c)) = ((*a as char).to_digit(16), (*c as char).to_digit(16))
        {
            sale.push((a * 16 + c) as u8);
            b = cola;
        } else {
            sale.push(x);
            b = resto;
        }
    }
    String::from_utf8_lossy(&sale).into_owned()
}

/// RFC 6238. La semilla puede venir sola o en una dirección otpauth.
fn totp(semilla: &str, segundos: u64) -> Option<String> {
    let dato = |cual: &str, falta: &str| {
        semilla
            .split(['?', '&'])
            .skip(1)
            .filter_map(|p| p.split_once('='))
            .find(|(k, v)| k.eq_ignore_ascii_case(cual) && !v.is_empty())
            .map_or_else(|| falta.into(), |(_, v)| desescapar(v))
    };
    let (mut clave, mut junta, mut tiene) = (vec![], 0u16, 0);
    for c in dato("secret", semilla).bytes().map(|c| c.to_ascii_uppercase()) {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'2'..=b'7' => c - b'2' + 26,
            _ => continue,
        };
        junta = junta << 5 | v as u16;
        tiene += 5;
        if tiene >= 8 {
            tiene -= 8;
            clave.push((junta >> tiene) as u8);
        }
    }
    let cifras: u32 = dato("digits", "6").trim().parse().ok()?;
    let paso = segundos.checked_div(dato("period", "30").trim().parse().ok()?)?.to_be_bytes();
    let (con, largo) = match dato("algorithm", "SHA1").to_ascii_uppercase().as_str() {
        "SHA256" => (BCRYPT_HMAC_SHA256_ALG_HANDLE, 32),
        "SHA512" => (BCRYPT_HMAC_SHA512_ALG_HANDLE, 64),
        _ => (BCRYPT_HMAC_SHA1_ALG_HANDLE, 20),
    };
    let mut r = [0; 64];
    unsafe {
        BCryptHash(con, Some(&clave), &paso, &mut r[..largo]).ok().ok()?;
    }
    let i = (r[largo - 1] & 15) as usize;
    let n = (u32::from_be_bytes(r[i..i + 4].try_into().ok()?) & 0x7fff_ffff) % 10u32.checked_pow(cifras)?;
    Some(format!("{n:0ancho$}", ancho = cifras as usize))
}

pub struct Visto {
    pub id: String,
    pub texto: String,
    pub icono: Option<Arc<Foto>>,
    pub copiado: bool,
}

#[derive(Default)]
struct Codigo {
    id: String,
    valor: String,
    de: String,
    dice: String,
    sitio: String,
    semilla: String,
    icono: Option<Arc<Foto>>,
    llego: u64,
    hasta: u64,
    listo: bool,
    plata: bool,
    de_otro: bool,
    en_el_celu: bool,
    usado: bool,
    arriba: bool,
    copiado: bool,
}

impl Codigo {
    fn actual(&self) -> Option<String> {
        if self.semilla.is_empty() { Some(self.valor.clone()) } else { totp(&self.semilla, hora() as u64) }
    }
    fn es_de(&self, dominio: &str) -> bool {
        self.sitio == dominio || sitios::nombra(&self.dice, dominio)
    }
    fn visto(&self) -> Option<Visto> {
        let mut texto = self.actual()?;
        let n = texto.chars().count();
        if matches!(n, 6 | 8)
            && texto.chars().all(cifra)
            && let Some((i, _)) = texto.char_indices().nth(n / 2)
        {
            texto.insert(i, ' ');
        }
        Some(Visto { id: self.id.clone(), texto, icono: self.icono.clone(), copiado: self.copiado })
    }
}

struct Espera {
    dominio: String,
    desde: u64,
    hasta: u64,
}

struct Pedida {
    hasta: u64,
    semilla: Option<String>,
}

#[derive(Default)]
struct Codigos {
    cuantos: u64,
    hay: Vec<Codigo>,
    esperan: HashMap<String, Espera>,
    pedidas: HashMap<String, Pedida>,
    firma: String,
    ventana: isize,
    titulo: String,
    programa: String,
    llena: bool,
    pedido: bool,
}

static MESA: LazyLock<Mutex<Codigos>> = LazyLock::new(Default::default);
static LLEGO: Condvar = Condvar::new();

fn cambio() {
    avisar(|i| i.cambiaron_los_codigos());
}

impl Codigos {
    fn de_un_agente(&self, c: &Codigo, ya: u64) -> bool {
        !self.pedido && !c.plata && c.semilla.is_empty() && self.esperan.values().any(|e| e.hasta > ya && c.es_de(&e.dominio))
    }

    fn limpiar(&mut self, ya: u64) {
        // El mismo puede volver por otra vía después de vencer. La semilla, en cambio, se guarda sólo en la cuenta mientras sirve.
        self.hay.retain(|c| if c.semilla.is_empty() { ya <= c.llego + 2 * VIDA } else { ya < c.hasta });
        self.esperan.retain(|_, e| e.hasta >= ya);
        self.pedidas.retain(|_, p| p.hasta >= ya);
    }

    fn vivos(&mut self, ya: u64, quieto: u32) -> Vec<Visto> {
        self.limpiar(ya);
        for c in &mut self.hay {
            if c.listo && ya < c.hasta && (self.pedido || (!c.de_otro && !c.en_el_celu && quieto < AUSENTE)) {
                c.arriba = true;
            }
        }
        let mut firma = String::new();
        let mut vistos = vec![];
        for c in &self.hay {
            if c.arriba
                && !c.usado
                && ya < c.hasta
                && !self.de_un_agente(c, ya)
                && let Some(v) = c.visto()
            {
                firma.push_str(&format!("{}{}{}|", v.id, v.texto, v.copiado));
                vistos.push(v);
            }
        }
        self.firma = firma;
        vistos
    }

    fn copiar(&mut self, id: &str, ya: u64) -> Option<String> {
        let c = self.hay.iter_mut().find(|c| c.id == id && !c.usado && ya < c.hasta)?;
        let v = c.actual()?;
        c.copiado = true;
        c.hasta = ya + YA_COPIADO;
        Some(v)
    }

    fn sumar(&mut self, mut n: Codigo, ya: u64) -> Option<String> {
        self.limpiar(ya);
        if !n.valor.is_empty()
            && let Some(c) = self.hay.iter_mut().find(|c| c.valor == n.valor)
        {
            // A veces el segundo aviso es el que trae el nombre del banco.
            if n.plata && !c.plata {
                c.plata = true;
                c.de_otro = false;
                cambio();
            }
            return None;
        }
        for c in &mut self.hay {
            if c.de == n.de {
                c.hasta = ya;
            }
        }
        n.de_otro = self.de_un_agente(&n, ya);
        n.en_el_celu &= !self.pedido;
        self.cuantos += 1;
        let id = format!("codigo {}", self.cuantos);
        n.id = id.clone();
        self.hay.push(n);
        Some(id)
    }

    fn hace_falta(&self, ya: u64) -> bool {
        self.pedido || self.esperan.values().any(|e| e.hasta > ya) || (!self.llena && !NO_SON_INGRESO.contains(&self.programa.as_str()) && sistema::quieto() < AUSENTE)
    }
}

pub fn mira(h: HWND, llena: bool, pedido: bool) -> bool {
    let ventana = h.0 as isize;
    let distinta = MESA.lock().unwrap().ventana != ventana;
    let programa = distinta.then(|| {
        let ruta = sistema::ruta(sistema::pid(h));
        std::path::Path::new(&ruta).file_stem().unwrap_or_default().to_string_lossy().to_lowercase()
    });
    let titulo = NAVEGADOR.reemplazar(&sistema::titulo(h), |_| String::new());
    let mut m = MESA.lock().unwrap();
    if let Some(p) = programa {
        m.programa = p;
    }
    m.ventana = ventana;
    m.titulo = titulo;
    m.llena = llena;
    m.pedido = pedido;
    let era = std::mem::take(&mut m.firma);
    m.vivos(ahora(), sistema::quieto());
    era != m.firma
}
pub fn vivos() -> Vec<Visto> {
    MESA.lock().unwrap().vivos(ahora(), sistema::quieto())
}
pub fn copiar(id: &str) -> Option<String> {
    MESA.lock().unwrap().copiar(id, ahora())
}
/// Se lo sacó de encima: no vuelve a saltar.
pub fn descartar(id: &str) {
    if let Some(c) = MESA.lock().unwrap().hay.iter_mut().find(|c| c.id == id) {
        c.usado = true;
    }
}
pub fn no_copio(id: &str) {
    if let Some(c) = MESA.lock().unwrap().hay.iter_mut().find(|c| c.id == id) {
        c.copiado = false;
    }
}

fn llego(texto: &str, de: &str, app: &str, icono: Option<Arc<Foto>>, cuando: f64, usando: bool, semilla: String) {
    let ya = ahora();
    let edad = ((hora() - cuando).max(0.) * 1000.) as u64;
    if edad >= VIDA {
        return;
    }
    let (valor, sitio) = if semilla.is_empty() {
        let v = sacar(texto);
        if v.is_empty() {
            return;
        }
        (v, sitios::cual(texto, de))
    } else {
        (String::new(), sitios::canonico(de))
    };
    let en = texto[..texto.find(&valor).unwrap_or(0)].encode_utf16().count();
    let cerca: Vec<_> = texto.encode_utf16().skip(en.saturating_sub(160)).take(330).collect();
    let n = Codigo {
        valor,
        semilla,
        sitio: sitio.clone(),
        de: format!("{app} {de}"),
        dice: format!("{de} {texto}"),
        llego: ya.saturating_sub(edad),
        hasta: ya + VIDA - edad,
        plata: PLATA.coincide(&format!("{de} {}", String::from_utf16_lossy(&cerca))),
        en_el_celu: usando && sistema::quieto() > 15,
        ..Default::default()
    };
    let Some(id) = MESA.lock().unwrap().sumar(n, ahora()) else { return };
    LLEGO.notify_all();
    // El que espera ya lo tiene. A la esquina sube con su ícono puesto.
    let origen = match app {
        "gmail" => "Gmail",
        "1password" => "1Password",
        _ => "la app del celular",
    };
    anotar(format!("códigos: llegó uno de {origen}"));
    let icono = sitios::icono(&sitio, app, icono);
    if let Some(c) = MESA.lock().unwrap().hay.iter_mut().find(|c| c.id == id) {
        c.icono = icono;
        c.listo = true;
    }
    cambio();
}

pub(crate) fn del_celular(d: &Json) {
    if d.pares().iter().any(|(k, _)| k == "semilla") {
        let mut m = MESA.lock().unwrap();
        if let Some(p) = m.pedidas.get_mut(d.en("id").texto())
            && p.hasta >= ahora()
        {
            p.semilla = Some(d.en("semilla").texto().into());
        }
        return;
    }
    let icono = d.en("icono").texto();
    let icono = if icono.is_empty() { None } else { imagen::leer(&de_base64(icono), 0) };
    let cuando = d.en("cuando").num().filter(|n| *n > 0.).unwrap_or_else(hora);
    let usando = d.en("usando");
    llego(d.en("texto").texto(), d.en("de").texto(), d.en("app").texto(), icono, cuando, usando.si() || usando.texto() == "True", String::new());
}

pub(crate) fn espero(sitio: &str) {
    let dominio = sitios::canonico(sitio);
    let mut m = MESA.lock().unwrap();
    let ya = ahora();
    m.limpiar(ya);
    m.esperan.insert(sitio.into(), Espera { dominio, desde: ya, hasta: ya + 180_000 });
    drop(m);
    cambio();
}

pub(crate) fn para(sitio: &str) -> (u16, String) {
    let dominio = sitios::canonico(sitio);
    let mut m = MESA.lock().unwrap();
    let ya = ahora();
    let tope = ya + 45_000;
    m.limpiar(ya);
    let e = m.esperan.entry(sitio.into()).or_insert_with(|| Espera { dominio: dominio.clone(), desde: ya.saturating_sub(120_000), hasta: ya });
    let desde = e.desde;
    cambio();
    loop {
        let ya = ahora();
        if let Some(e) = m.esperan.get_mut(sitio)
            && e.desde == desde
        {
            e.hasta = ya + 90_000;
        }
        if let Some(c) = m.hay.iter_mut().rev().find(|c| !c.usado && c.semilla.is_empty() && ya < c.hasta && c.llego + 30_000 > desde && c.es_de(&dominio)) {
            if c.plata {
                return (409, "ese es de plata: lo ponés vos, que ya lo tenés en la esquina".into());
            }
            c.usado = true;
            cambio();
            return (200, c.valor.clone());
        }
        if ya >= tope {
            return (408, "todavía no llegó".into());
        }
        m = LLEGO.wait_timeout(m, Duration::from_millis(tope - ya)).unwrap().0;
    }
}

// --- los mails ---

pub fn empezar() {
    for nombre in config("codigos.correos").lista().iter().map(Json::texto).filter(|s| !s.is_empty()) {
        hilo("códigos de correo", move || correo(nombre));
    }
    if !config("codigos.uno").lista().is_empty() {
        hilo("códigos de 1Password", mirar_un_pass);
    }
}

fn revisar(url: &str, clave: &str, vistos: &[Json]) -> Option<Vec<Json>> {
    let cuerpo = cosa! { "clave" => clave, "vistos" => vistos.to_vec() };
    let r = red::pedir_json("POST", url, "Content-Type: text/plain\r\n", &cuerpo.to_string(), 20_000)?;
    if r.pares().iter().any(|(k, _)| k == "error") {
        return None;
    }
    let (Json::Lista(ids), Json::Lista(mails)) = (r.en("ids"), r.en("mails")) else { return None };
    for m in mails {
        let cuando = m.en("cuando").num()? / 1000.;
        llego(m.en("texto").texto(), m.en("de").texto(), "gmail", None, cuando, false, String::new());
    }
    Some(ids.clone())
}

fn correo(nombre: &str) {
    let d = sistema::credencial(nombre);
    let Some((url, clave)) = d.split_once('#') else { return anotar("códigos: falta la dirección de correo") };
    let (mut vistos, mut proxima, mut mal) = (vec![], 0, false);
    loop {
        let ya = ahora();
        if ya >= proxima && MESA.lock().unwrap().hace_falta(ya) {
            if let Some(ids) = revisar(url, clave, &vistos) {
                vistos = ids;
                mal = false;
            } else {
                if !mal {
                    anotar("códigos: el correo no contestó");
                }
                mal = true;
            }
            proxima = ahora() + if mal { 25_000 } else { 5000 };
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

// --- 1Password ---

/// Igual que config::correr, pero acá se le agrega qué cuenta buscar y hace falta saber si terminó bien.
fn correr(cual: &str, con: &[&str]) -> bool {
    let mut partes = config(cual).lista().iter().map(Json::texto);
    let Some(programa) = partes.next() else { return false };
    let Ok(mut p) =
        Command::new(programa).args(partes).args(con).current_dir(raiz()).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(0x0800_4000).spawn()
    else {
        anotar("códigos: no pude abrir 1Password");
        return false;
    };
    let hasta = ahora() + 180_000;
    loop {
        match p.try_wait() {
            Ok(Some(r)) => return r.success(),
            Ok(None) if ahora() < hasta => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                _ = p.kill();
                return false;
            }
        }
    }
}

/// Las cuentas que llevan código, y cómo se reconoce su sitio en un título. Se leen de nuevo sólo si cambió el archivo.
#[derive(Default)]
struct Cuentas {
    de: Option<SystemTime>,
    son: Vec<(Json, Patron)>,
}
impl Cuentas {
    fn leer(&mut self) {
        let f = datos("con-codigo.json");
        let de = f.metadata().and_then(|m| m.modified()).ok();
        if de == self.de {
            return;
        }
        let l = std::fs::read_to_string(&f).ok().and_then(|s| Json::leer(&s)).unwrap_or_default();
        let una = |x: &Json| Some((x.clone(), Some(x.en("sitio").texto()).filter(|s| !s.is_empty()).map(|s| Patron::nuevo(&format!(r"\b{}\b", literal(s)), true))?));
        (self.de, self.son) = (de, l.lista().iter().filter_map(una).collect());
    }
    fn de_titulo(&mut self, t: &str) -> Vec<Json> {
        self.leer();
        let buscar = |c: &Cuentas| c.son.iter().filter(|x| x.1.coincide(t)).map(|x| x.0.clone()).collect::<Vec<_>>();
        let l = buscar(self);
        let reciente = self.de.is_some_and(|d| d.elapsed().map_or(true, |e| e.as_secs() < 86400));
        if !l.is_empty() || reciente || !correr("codigos.lista", &[]) {
            return l;
        }
        self.leer();
        buscar(self)
    }
}

fn buscar(cuenta: &Json) {
    let id = cuenta.en("id").texto().to_string();
    let boveda = cuenta.en("boveda").texto().to_string();
    let mut m = MESA.lock().unwrap();
    if m.pedidas.contains_key(&id) {
        return;
    }
    m.pedidas.insert(id.clone(), Pedida { hasta: ahora() + 600_000, semilla: None });
    drop(m);
    hilo("1Password", move || _ = correr("codigos.uno", &[&id, &boveda])); // espera a que uno lo desbloquee
}

/// Leemos sólo el campo donde está el cursor, y sólo si el título ya coincidió con una cuenta.
fn campo(u: &IUIAutomation) -> windows::core::Result<Option<(IUIAutomationElement, bool)>> {
    unsafe {
        let e = u.GetFocusedElement()?;
        if e.CurrentControlType()? != UIA_EditControlTypeId
            || !PIDE_CODIGO.coincide(&format!("{} {} {}", e.CurrentName()?.display(), e.CurrentAutomationId()?.display(), e.CurrentHelpText()?.display()))
        {
            return Ok(None);
        }
        let vacio = e.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId).and_then(|p| p.CurrentValue()).is_ok_and(|v| de_wide(&v).trim().is_empty());
        Ok(Some((e, vacio)))
    }
}

/// Si la página nombra a otro usuario de ese sitio, esta cuenta no es.
fn en_la_pagina(u: &IUIAutomation, campo: &IUIAutomationElement, otros: &[Json]) -> windows::core::Result<bool> {
    if otros.is_empty() {
        return Ok(false);
    }
    let otros: Vec<_> = otros.iter().map(|x| x.texto().to_lowercase()).collect();
    unsafe {
        let padres = u.ControlViewWalker()?;
        let mut d = campo.clone();
        while d.CurrentControlType()? != UIA_DocumentControlTypeId {
            let Ok(p) = padres.GetParentElement(&d) else { return Ok(false) };
            d = p;
        }
        let pedido = u.CreateCacheRequest()?;
        pedido.AddProperty(UIA_NamePropertyId)?;
        let l = d.FindAllBuildCache(TreeScope_Descendants, &u.CreateTrueCondition()?, &pedido)?;
        for i in 0..l.Length()? {
            let nombre = de_wide(&l.GetElement(i)?.CachedName()?).to_lowercase();
            if otros.iter().any(|x| nombre.contains(x)) {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

#[derive(Default)]
struct Pagina {
    era: String,
    listo: bool,
    vacio: Option<u64>,
    /// De cada cuenta, si la página nombra a otra de ese sitio. Se la recorre una vez.
    otras: HashMap<String, bool>,
}

impl Pagina {
    fn mirar(&mut self, u: &IUIAutomation, cuentas: &mut Cuentas) -> windows::core::Result<()> {
        let mut m = MESA.lock().unwrap();
        let ya = ahora();
        m.limpiar(ya);
        let t = m.titulo.clone();
        let mut puesto = m.hay.iter_mut().rev().find(|c| !c.semilla.is_empty() && ya < c.hasta);
        if self.era != t {
            *self = Self { era: t.clone(), ..Default::default() };
            if let Some(c) = puesto.take() {
                c.hasta = ya;
                cambio();
            }
        }
        let id = puesto.map(|c| c.id.clone());
        if (self.listo && id.is_none()) || NO_SON_INGRESO.contains(&m.programa.as_str()) {
            return Ok(());
        }
        drop(m);
        if sistema::quieto() > 90 || !INGRESO.coincide(&t) {
            return Ok(());
        }
        let l = cuentas.de_titulo(&t);
        if l.is_empty() {
            self.listo = true;
            return Ok(());
        }
        for cuenta in &l {
            buscar(cuenta);
        }
        let Some((campo, falta)) = campo(u)? else {
            self.vacio = None;
            return Ok(());
        };
        if !falta {
            self.listo = true;
            if let Some(id) = id
                && let Some(c) = MESA.lock().unwrap().hay.iter_mut().find(|c| c.id == id)
            {
                c.hasta = ahora();
                cambio();
            }
            return Ok(());
        }
        let ya = ahora();
        if id.is_some() || ya - *self.vacio.get_or_insert(ya) < 2500 {
            return Ok(());
        }
        for cuenta in l {
            let cual = cuenta.en("id").texto();
            if !self.otras.contains_key(cual) {
                self.otras.insert(cual.into(), en_la_pagina(u, &campo, cuenta.en("otros").lista())?);
            }
            if self.otras[cual] {
                continue;
            }
            let m = MESA.lock().unwrap();
            if m.titulo != t {
                return Ok(());
            }
            let Some(semilla) = m.pedidas.get(cual).and_then(|p| p.semilla.clone()) else { return Ok(()) };
            drop(m);
            llego("", cuenta.en("dominio").texto(), "1password", None, hora(), false, semilla);
            break;
        }
        self.listo = true;
        Ok(())
    }
}

fn mirar_un_pass() {
    let u: windows::core::Result<IUIAutomation> = unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) };
    let Ok(u) = u else { return anotar("códigos: no puedo mirar las páginas") };
    let (mut pagina, mut cuentas) = (Pagina::default(), Cuentas::default());
    loop {
        if let Err(e) = pagina.mirar(&u, &mut cuentas)
            && e.code().0 as u32 != UIA_E_ELEMENTNOTAVAILABLE
        {
            anotar("códigos: no pude leer el campo de 1Password");
            std::thread::sleep(Duration::from_secs(5));
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn ejemplo(valor: &str, de: &str) -> Codigo {
        Codigo { valor: valor.into(), de: de.into(), sitio: "ejemplo.test".into(), listo: true, llego: 1, hasta: VIDA + 1, ..Default::default() }
    }

    #[test]
    fn vence_a_los_cinco_minutos() {
        let mut m = Codigos::default();
        m.sumar(ejemplo("123456", "uno"), 1);
        assert_eq!(m.vivos(VIDA, 0).len(), 1);
        assert!(m.vivos(VIDA + 1, 0).is_empty());
    }

    #[test]
    fn dos_vias_y_reenvio() {
        let mut m = Codigos::default();
        m.sumar(ejemplo("123456", "uno"), 1);
        assert!(m.sumar(ejemplo("123456", "otro"), 2).is_none());
        assert_eq!(m.vivos(2, 0).len(), 1);
        let id = m.sumar(ejemplo("234567", "uno"), 3).unwrap();
        let v = m.vivos(3, 0);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].id, id);
    }

    #[test]
    fn agente_y_plata() {
        let mut m = Codigos::default();
        m.esperan.insert("ejemplo.test".into(), Espera { dominio: "ejemplo.test".into(), desde: 1, hasta: 100 });
        m.sumar(ejemplo("123456", "uno"), 1);
        assert!(m.vivos(2, 0).is_empty());
        m.sumar(Codigo { plata: true, ..ejemplo("654321", "otro") }, 3);
        assert_eq!(m.vivos(4, 0).len(), 1);
        m.pedido = true;
        assert_eq!(m.vivos(5, 0).len(), 2);
        m.pedido = false;
        m.sumar(Codigo { plata: true, ..ejemplo("123456", "segunda vía") }, 6);
        assert!(m.hay[0].plata && !m.hay[0].de_otro);
        assert_eq!(m.vivos(7, 0).len(), 2);
    }

    #[test]
    fn copiado() {
        let mut m = Codigos::default();
        let id = m.sumar(ejemplo("12345678", "uno"), 1).unwrap();
        assert!(m.vivos(1, 0)[0].texto == "1234 5678");
        assert!(m.copiar(&id, 2).as_deref() == Some("12345678"));
        assert!(m.vivos(30_001, 0)[0].copiado);
        assert!(m.vivos(30_002, 0).is_empty());
        assert!(m.copiar(&id, 30_003).is_none());
    }

    #[test]
    fn correo_local() {
        use std::io::{BufRead, BufReader, Read, Write};
        use std::net::TcpListener;
        let local = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let url = format!("http://{}/correo", local.local_addr().unwrap());
        let h = std::thread::spawn(move || {
            let (mut c, _) = local.accept().unwrap();
            c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut r = BufReader::new(&c);
            let mut largo = 0;
            for (i, l) in r.by_ref().lines().enumerate() {
                let l = l.unwrap();
                if i == 0 {
                    assert!(l.starts_with("POST /correo "));
                }
                if l.is_empty() {
                    break;
                }
                if let Some(n) = l.to_ascii_lowercase().strip_prefix("content-length:") {
                    largo = n.trim().parse().unwrap();
                }
            }
            let mut b = vec![0; largo];
            r.read_exact(&mut b).unwrap();
            let d = Json::leer(std::str::from_utf8(&b).unwrap()).unwrap();
            assert!(d.en("clave").texto() == "prueba" && d.en("vistos").lista() == [Json::from("antes")]);
            let mail = cosa! { "de" => "buzón de prueba", "texto" => "Tu código de ingreso es 345678", "cuando" => hora()*1000. };
            let respuesta = cosa! { "ids" => vec![Json::from("ahora")], "mails" => vec![mail] }.to_string();
            write!(c, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{respuesta}", respuesta.len()).unwrap();
        });
        let ids = revisar(&url, "prueba", &[Json::from("antes")]);
        h.join().unwrap();
        assert!(ids == Some(vec![Json::from("ahora")]));
        assert!(MESA.lock().unwrap().hay.iter().any(|c| c.valor == "345678" && c.listo));
    }
}
