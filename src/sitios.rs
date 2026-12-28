//! De qué sitio es un código y con qué dibujo se muestra.
use crate::{
    imagen,
    lienzo::Foto,
    patron::{Patron, literal, patron},
    red,
    util::*,
};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, mpsc};
use std::time::Duration;

const MENSAJERAS: &[&str] = &[
    "gmail",
    "1password",
    "com.google.android.apps.messaging",
    "com.samsung.android.messaging",
    "com.whatsapp",
    "com.whatsapp.w4b",
    "org.telegram.messenger",
    "com.google.android.gm",
    "com.microsoft.office.outlook",
];
const PERSONALES: &[&str] = &["gmail.com", "hotmail.com", "outlook.com", "yahoo.com", "yahoo.com.ar"];

struct Marca {
    dominio: String,
    otros: Vec<String>,
    nombres: Vec<Patron>,
}
fn marcas(s: &str) -> Vec<Marca> {
    s.trim_start_matches('\u{feff}')
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let mut p = l.split('\t');
            let dominio = p.next()?.to_string();
            let nombres = p
                .next()?
                .split(',')
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .map(|n| Patron::nuevo(&format!(r"(?<!\w){}(?!\w)", literal(n.trim_start_matches('='))), !n.starts_with('=')))
                .collect();
            let otros = p.next().into_iter().flat_map(|s| s.split(',')).map(|s| s.trim().to_string()).collect();
            Some(Marca { dominio, nombres, otros })
        })
        .collect()
}
static MARCAS: LazyLock<Vec<Marca>> = LazyLock::new(|| marcas(&std::fs::read_to_string(raiz().join("origenes/marcas.txt")).unwrap_or_default()));

pub fn canonico(host: &str) -> String {
    let h = host.trim_matches('.').to_lowercase();
    let mut p = h.rsplit('.');
    let ultimo = p.next().unwrap_or_default();
    let Some(anterior) = p.next() else { return h };
    let mut d = format!("{anterior}.{ultimo}");
    if ultimo.encode_utf16().count() == 2
        && matches!(anterior, "com" | "net" | "org" | "gob" | "gov" | "edu" | "co" | "ac" | "mil" | "int" | "tur")
        && let Some(uno) = p.next()
    {
        d = format!("{uno}.{d}");
    }
    MARCAS.iter().find(|m| m.dominio == d || m.otros.contains(&d)).map_or(d, |m| m.dominio.clone())
}

fn nombrada(s: &str) -> Option<String> {
    if s.is_empty() {
        return None;
    }
    let t: Vec<_> = s.encode_utf16().collect();
    let mut mejor = None;
    let mut donde = usize::MAX;
    for m in MARCAS.iter() {
        for n in &m.nombres {
            if let Some(i) = n.indice(&t)
                && i < donde
            {
                mejor = Some(m.dominio.clone());
                donde = i;
                if i == 0 {
                    return mejor;
                }
            }
        }
    }
    mejor
}

/// Primero lo que dice el navegador. Después el nombre del remitente, su correo y por último el mensaje.
pub fn cual(texto: &str, de: &str) -> String {
    if let Some(m) = patron!(r"(?m)^@([\w.-]+\.\w+) #\w", false).primera(texto) {
        return canonico(&m.grupos[1]);
    }
    let mail = patron!(r"<?[^\s<@]+@([\w.-]+\.\w+)>?\s*$", false).primera(de);
    let nombre = mail.as_ref().map(|m| String::from_utf16_lossy(&de.encode_utf16().take(m.tramo.start).collect::<Vec<_>>()));
    if let Some(n) = nombrada(nombre.as_deref().unwrap_or(de)) {
        return n;
    }
    if let Some(m) = mail {
        let d = canonico(&m.grupos[1]);
        if !PERSONALES.contains(&d.as_str()) {
            return d;
        }
    }
    nombrada(texto).unwrap_or_default()
}

/// Lo que dice cualquier mensaje con un código. Un sitio que se llame así no puede quedarse con los de los demás.
const DE_CUALQUIERA: &str = "acceso access account accounts aplicacion app apps auth cliente clave code codes codigo confirm confirma confirmar contact contacto contrasena cuenta cuentas device email equipo gracias hello help hola id info ingreso ingresar inicia iniciar link login mail mensaje mobile movil new nuevo numero online otp pass password phone pin portal registro secure security seguridad seguro service servicio sesion sign signin sms soporte support team telefono thanks the token user usuario valid verificacion verificar verification verify web welcome your";

/// ¿El mensaje nombra a ese sitio? Si no está entre las marcas, tiene que decir su nombre como palabra entera.
pub fn nombra(texto: &str, dominio: &str) -> bool {
    if let Some(m) = MARCAS.iter().find(|m| m.dominio == dominio) {
        return m.nombres.iter().any(|n| n.coincide(texto));
    }
    let p = dominio.split('.').next().unwrap_or_default();
    p.encode_utf16().count() > 2 && !DE_CUALQUIERA.split(' ').any(|x| x == p) && Patron::nuevo(&format!(r"(?<!\w){}(?!\w)", literal(p)), true).coincide(texto)
}

type Fotos = HashMap<String, Arc<Foto>>;
static ORIGENES: LazyLock<Fotos> = LazyLock::new(|| {
    std::fs::read_dir(raiz().join("origenes"))
        .into_iter()
        .flatten()
        .filter_map(|f| {
            let ruta = f.ok()?.path();
            if ruta.extension()? != "png" {
                return None;
            }
            Some((ruta.file_stem()?.to_str()?.into(), imagen::de_archivo(ruta, 0)?))
        })
        .collect()
});

pub fn icono(dominio: &str, app: &str, celu: Option<Arc<Foto>>) -> Option<Arc<Foto>> {
    if !dominio.is_empty()
        && (celu.is_none() || MENSAJERAS.contains(&app))
        && let Some(i) = del(dominio)
    {
        return Some(i);
    }
    celu.or_else(|| ORIGENES.get(app).cloned())
}

fn del(dominio: &str) -> Option<Arc<Foto>> {
    static HAY: LazyLock<Mutex<Fotos>> = LazyLock::new(Default::default);
    if let Some(i) = ORIGENES.get(dominio) {
        return Some(i.clone());
    }
    if let Some(i) = HAY.lock().unwrap().get(dominio) {
        return Some(i.clone());
    }
    if !dominio.chars().all(|c| c.is_alphanumeric() || ".-_".contains(c)) || dominio.len() > 253 {
        return None;
    }
    let f = datos("iconos").join(format!("{dominio}.png"));
    if !f.exists() {
        // Se lo pedimos a Google para que quien mandó el mail no se entere de que llegó. Si tarda, el código sale igual.
        let url = format!("https://t2.gstatic.com/faviconV2?client=SOCIAL&type=FAVICON&fallback_opts=TYPE,SIZE,URL&size=128&url=https://{dominio}");
        let archivo = f.clone();
        let (s, r) = mpsc::channel();
        aparte(move || {
            // Entero y que sea un dibujo: uno roto quedaría para siempre.
            if let Ok((200, b)) = red::pedir("GET", &url, "", "", 8000)
                && imagen::leer(&b, 0).is_some()
            {
                let medio = archivo.with_extension("nuevo");
                _ = std::fs::create_dir_all(datos("iconos"));
                _ = std::fs::write(&medio, b).and_then(|_| std::fs::rename(&medio, &archivo));
            }
            _ = s.send(());
        });
        _ = r.recv_timeout(Duration::from_millis(1200));
    }
    let i = legible(imagen::de_archivo(f, 0)?);
    HAY.lock().unwrap().insert(dominio.into(), i.clone());
    Some(i)
}

/// La foto ya viene multiplicada por el alfa. Si es oscura y sin fondo va sobre blanco, con un octavo de margen de cada lado.
fn legible(i: Arc<Foto>) -> Arc<Foto> {
    let (mut luz, mut tapa) = (0., 0.);
    for p in i.px.chunks_exact(4) {
        tapa += p[3] as f64;
        luz += 0.114 * p[0] as f64 + 0.587 * p[1] as f64 + 0.299 * p[2] as f64;
    }
    if tapa > 0.9 * 255. * i.w as f64 * i.h as f64 || luz > 0.35 * tapa {
        return i;
    }
    let lado = i.w.max(i.h).div_ceil(6) * 8;
    let margen = lado / 8;
    let ancho = lado - 2 * margen;
    let mut px = vec![255; lado as usize * lado as usize * 4];
    for y in 0..ancho {
        for x in 0..ancho {
            let a = ((y * i.h / ancho * i.w + x * i.w / ancho) * 4) as usize;
            let b = (((y + margen) * lado + x + margen) * 4) as usize;
            for k in 0..3 {
                px[b + k] = i.px[a + k].saturating_add(255 - i.px[a + 3]);
            }
        }
    }
    Foto::nueva(lado, lado, px)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn dominios_y_marcas() {
        assert_eq!(canonico(".login.ejemplo.COM.ar."), "ejemplo.com.ar");
        let m = marcas("ejemplo.test\t=Marca, Otra marca\totro.test");
        assert!(m[0].nombres[0].coincide("Marca"));
        assert!(!m[0].nombres[0].coincide("marca"));
        assert!(m[0].nombres[1].coincide("OTRA MARCA"));
        assert_eq!(cual("mensaje\n@a.ejemplo.test #abcd", "info@otro.test"), "ejemplo.test");
        assert_eq!(cual("", "🙂 <info@uno.otro.co.uk>"), "otro.co.uk");
        assert!(nombra("Tu código de Ejemplito es 123456", "ejemplito.test") && nombra("entrá en ejemplito.test", "ejemplito.test"));
        assert!(!nombra("Tu código de Ejemplito es 123456", "ejemplo.test") && !nombra("Tu código de Ejemplito es 123456", "jemplit.test"));
        assert!(!nombra("Your code is 123456", "code.test") && !nombra("Your account", "account.test"));
    }
    #[test]
    fn blanco_atras() {
        let f = legible(Foto::nueva(1, 1, vec![0, 0, 0, 128]));
        assert_eq!(&f.px[..4], &[255; 4]);
        assert_eq!(&f.px[36..40], &[127, 127, 127, 255]);
    }
}
