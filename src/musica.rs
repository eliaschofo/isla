//! Lo que suena, esté donde esté: un programa o una página en esta PC, el celular si hay uno que lo cuente, y otras compus (`musica.otras`). Van
//! todos, en orden: el primero es el de la pastilla y los demás suben de ella. El programa de siempre (`musica.siempre`) está mientras esté abierto,
//! aunque no tenga nada puesto; cerrado es un ícono más de la barra.
use crate::agentes;
use crate::celu;
use crate::config::config;
use crate::cosa;
use crate::imagen;
use crate::json::*;
use crate::letras::firma_de;
use crate::lienzo::Foto;
use crate::otras;
use crate::placa::Tinta;
use crate::red;
use crate::sistema::*;
use crate::util::*;
use crate::ventanas::TIENDA;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Sesion, GlobalSystemMediaTransportControlsSessionManager as Sesiones, GlobalSystemMediaTransportControlsSessionPlaybackStatus as Estado,
    MediaPropertiesChangedEventArgs, PlaybackInfoChangedEventArgs, TimelinePropertiesChangedEventArgs,
};
use windows::Storage::Streams::DataReader;
use windows::Win32::UI::WindowsAndMessaging::{IsWindow, IsWindowVisible};
use windows::core::*;

/// Dónde suena.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Donde {
    #[default]
    Aca,
    Celu,
    /// Otra compu, por su lugar en `musica.otras`.
    Otra(usize),
}
/// Lo que se le puede tocar a lo que suena.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Boton {
    /// Ir a donde está.
    Ir,
    Anterior,
    Seguir,
    Otro,
}
/// Los que le sirven ahora: no aparece uno que no anda.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
struct Puede {
    anterior: bool,
    seguir: bool,
    otro: bool,
}

/// Un tema en un lugar. No cambia: con cada novedad se arma otro. Las horas van en segundos.
#[derive(Clone, Default)]
pub struct Disco {
    pub donde: Donde,
    /// El programa, como lo llama Windows o como se llama allá.
    pub app: String,
    cual: String,
    pub tema: String,
    pub quien: String,
    pub suena: bool,
    puede: Puede,
    /// Si es una página, el programa del navegador; y su ventana, si se sabe cuál es.
    pub navegador: Option<&'static str>,
    pub ventana: isize,
    sesion: Option<Sesion>,
    pub tapa: Option<Arc<Foto>>,
    pub tinta: Option<Tinta>,
    va: f64,
    dura: f64,
    cuando: f64,
    desde: f64,
    sono: f64,
    /// Lo de afuera: cuándo se supo por última vez.
    supo: f64,
}
impl Disco {
    fn segundo(&self) -> f64 {
        self.va + if self.suena { hora() - self.cuando } else { 0. }
    }
    /// De cero a uno, por dónde va.
    pub fn avance(&self) -> f32 {
        if self.dura < 1. { 0. } else { (self.segundo() / self.dura).clamp(0., 1.) as f32 }
    }
    fn al_reves(&self) -> Disco {
        let ya = hora();
        let mut d = Disco { va: if self.dura < 1. { self.segundo() } else { self.avance() as f64 * self.dura }, cuando: ya, suena: !self.suena, ..self.clone() };
        *(if d.suena { &mut d.desde } else { &mut d.sono }) = ya;
        d
    }
    /// Desde cuándo suena o hasta cuándo sonó, según lo que se sabía.
    fn contar(&mut self, era: Option<&Disco>) {
        let ya = hora();
        if self.suena {
            self.desde = era.filter(|e| e.sigue(ya)).map_or(ya, |e| e.desde);
        } else {
            (self.desde, self.sono) = era.map_or((0., 0.), |e| (e.desde, if e.suena { ya } else { e.sono }));
        }
    }
    /// Entre un tema y otro hay reproductores que dicen que pararon: por ese momento no cambia nada.
    fn sigue(&self, ya: f64) -> bool {
        self.suena || ya - self.sono < UN_SUSPIRO
    }
    fn fuente(&self) -> Fuente {
        (self.donde, if self.donde == Donde::Aca { self.app.clone() } else { String::new() })
    }
    /// El número de ese programa en ese lugar: con eso un botón sabe de quién es. Si allá pasó a sonar otro, el que se estaba apretando ya no está.
    pub fn id(&self) -> u64 {
        firma_de(&(self.donde, &self.app))
    }
    pub fn de_siempre(&self) -> bool {
        self.donde == Donde::Aca && self.app == siempre()
    }
    /// Lo que suena acá o en el celular, lo último que arrancó primero; lo que se pausó recién; lo de otra compu, que en un local suena todo el día; y lo callado.
    fn turno(&self, ya: f64) -> (u8, f64) {
        match (self.sigue(ya), self.donde) {
            (true, Donde::Otra(_)) => (1, self.desde),
            (true, _) => (3, self.desde),
            (false, Donde::Aca | Donde::Celu) if ya - self.sono < SE_OLVIDA => (2, self.sono),
            _ => (0, self.sono),
        }
    }
    fn contado(&self) -> String {
        let app = if titulo(hw(self.ventana)).contains("YouTube") { "YouTube".into() } else { nombre_de(&format!("{TIENDA}{}", self.app)) };
        cosa! { "app" => app, "tema" => self.tema.clone(), "quien" => self.quien.clone(), "suena" => self.suena, "va" => (self.avance() as f64 * self.dura).floor(), "dura" => self.dura.floor() }.to_string()
    }
    /// Con esto se sabe si es otro tema.
    pub fn firma(&self) -> u64 {
        firma_de(&(self.fuente(), &self.tema, &self.quien))
    }
    /// Si ese botón le sirve. Con el programa de siempre abierto y sin nada puesto, el de seguir le pide lo último.
    pub fn puede(&self, b: Boton) -> bool {
        match b {
            Boton::Ir => match self.donde {
                Donde::Aca => self.sesion.is_some() || self.de_siempre(),
                Donde::Celu => self.atiende() && celu::hay(),
                Donde::Otra(_) => false,
            },
            Boton::Anterior => self.puede.anterior,
            Boton::Seguir => self.puede.seguir || self.de_siempre(),
            Boton::Otro => self.puede.otro,
        }
    }
    /// Hay a quién pedirle. Con el programa cerrado, abierto sin nada puesto, o si se cortó, no.
    pub fn atiende(&self) -> bool {
        self.donde != Donde::Aca && self.puede != Puede::default() || self.sesion.is_some()
    }
    /// El mismo tema, donde quedó, sin nadie que lo toque.
    fn cerrado(&self) -> Disco {
        Disco { sesion: None, puede: Puede::default(), ..if self.suena { self.al_reves() } else { self.clone() } }
    }
    /// Lo que vuelve a la fila cuando ya no queda ninguno: el dibujo de su programa.
    pub fn sin_tapa(&self) -> Disco {
        Disco { tapa: None, tinta: None, ..self.cerrado() }
    }
    /// Si no es acá, dónde: el dibujo del aparato, y cómo se lo nombra.
    pub fn aparato(&self) -> &'static str {
        match self.donde {
            Donde::Aca => "",
            Donde::Celu => "\u{E8EA}",
            Donde::Otra(n) => Some(otras::cual(n).en("dibujo").texto()).filter(|d| !d.is_empty()).unwrap_or("\u{E7F8}"),
        }
    }
    pub fn en(&self) -> String {
        match self.donde {
            Donde::Aca => String::new(),
            Donde::Celu => " en el celular".into(),
            Donde::Otra(n) => format!(" en {}", otras::cual(n).en("nombre").texto()),
        }
    }
}

/// De dónde sale: un programa de acá, el celular u otra compu.
type Fuente = (Donde, String);
/// Callado hace más de esto, se lo suelta.
const SE_OLVIDA: f64 = 600.;
const UN_SUSPIRO: f64 = 2.;

struct Sabe {
    todas: Option<Sesiones>,
    /// Mientras están acá avisan de sus cambios. Con cada una, cómo se deja de oírla.
    oidas: Vec<(Sesion, [i64; 3])>,
    hay: Vec<Arc<Disco>>,
}
static SABE: Mutex<Sabe> = Mutex::new(Sabe { todas: None, oidas: vec![], hay: vec![] });
/// Cuándo se le pidió música al programa cerrado. Apenas abra, que siga.
static PEDIDO: AtomicU64 = AtomicU64::new(0);

pub fn siempre() -> &'static str {
    config("musica.siempre").texto()
}

/// El de siempre sin nada puesto: su nombre y nada más.
pub fn sin_abrir() -> Disco {
    Disco { app: siempre().into(), tema: nombre_de(&format!("{TIENDA}{}", siempre())), ..Default::default() }
}

/// Para las fotos: temas inventados. El primero, con la tapa que haya en `muestra.png`.
pub fn de_muestra() -> Vec<Arc<Disco>> {
    let (todo, solo) = (Puede { anterior: true, seguir: true, otro: true }, Puede { anterior: false, seguir: true, otro: true });
    let disco = |donde, app: &str, tema: &str, quien: &str, suena, va, puede| Disco { donde, app: app.into(), tema: tema.into(), quien: quien.into(), suena, va, dura: 200., cuando: hora(), puede, ..Default::default() };
    let mut son = vec![
        disco(Donde::Aca, "de muestra", "Luna llena", "Los del patio", true, 84., todo),
        disco(Donde::Celu, "", "Volver tarde a casa (en vivo)", "Marea baja", true, 131., solo),
        disco(Donde::Otra(0), "", "Domingo de lluvia", "Trío del fondo", false, 46., todo),
    ];
    _ = std::fs::read(raiz().join("muestra.png")).map(|b| vestir(&b, &mut son[0]));
    son.into_iter().map(Arc::new).collect()
}

pub fn empezar() {
    hilo("música", || {
        if !siempre().is_empty() {
            poner(&(Donde::Aca, siempre().into()), Some(sin_abrir()));
        }
        enganchar();
    });
    al_celular("contar");
    otras::empezar();
}
/// Recién entrado a Windows, el que sabe qué suena puede no estar todavía. Y si se cae, vuelve.
fn enganchar() {
    let ir = || {
        let t = Sesiones::RequestAsync()?.join()?;
        t.SessionsChanged(&TypedEventHandler::new(|_, _| {
            aparte(buscar);
            Ok(())
        }))?;
        SABE.lock().unwrap().todas = Some(t);
        Result::Ok(())
    };
    while let Err(e) = ir() {
        anotar(format!("música: {e}"));
        std::thread::sleep(std::time::Duration::from_secs(20));
    }
    buscar();
}

/// Los que hay, en orden. Un rato después de callarse se van; el de siempre se queda mientras esté abierto, y eso lo sabe la barra.
pub fn elegir() {
    let son = en_orden(&SABE.lock().unwrap().hay, hora());
    avisar(|i| i.suena(son));
}
fn en_orden(hay: &[Arc<Disco>], ya: f64) -> Vec<Arc<Disco>> {
    let mut son: Vec<_> = hay.iter().filter(|d| d.suena || d.de_siempre() || ya - d.sono < SE_OLVIDA).cloned().collect();
    son.sort_by(|a, b| b.turno(ya).partial_cmp(&a.turno(ya)).unwrap());
    son
}
/// Mientras uno los mira nadie cambia de lugar, para que un clic no caiga en otro: el que se fue queda sin botones, y el que llega va al final.
pub fn en_su_lugar(estaban: &[Arc<Disco>], mut son: Vec<Arc<Disco>>) -> Vec<Arc<Disco>> {
    let mut v: Vec<_> = estaban.iter().map(|d| son.iter().position(|x| x.fuente() == d.fuente()).map_or_else(|| Arc::new(d.cerrado()), |i| son.remove(i))).collect();
    v.append(&mut son);
    v
}

fn poner(cual: &Fuente, d: Option<Disco>) {
    {
        let mut s = SABE.lock().unwrap();
        s.hay.retain(|x| x.fuente() != *cual);
        s.hay.extend(d.map(Arc::new));
    }
    elegir();
}
fn de(cual: &Fuente) -> Option<Arc<Disco>> {
    SABE.lock().unwrap().hay.iter().find(|x| x.fuente() == *cual).cloned()
}

// --- en la PC: lo mismo que Windows les da a las teclas de música, así que anda con el programa tapado o minimizado ---

fn buscar() {
    let r = (|| {
        let Some(t) = SABE.lock().unwrap().todas.clone() else { return Ok(()) };
        let mut son: Vec<Sesion> = vec![];
        let todas = t.GetSessions().inspect_err(|_| {
            if SABE.lock().unwrap().todas.take().is_some() {
                hilo("música", enganchar);
            }
        })?;
        for s in todas {
            let app = s.SourceAppUserModelId()?;
            match son.iter().position(|x| x.SourceAppUserModelId().is_ok_and(|a| a == app)) {
                None => son.push(s),
                Some(i) if !es_de_uno(&son[i]) && es_de_uno(&s) => son[i] = s,
                _ => {}
            }
        }
        let oir = |s: &Sesion| {
            Ok((s.clone(), [
                s.MediaPropertiesChanged(&TypedEventHandler::new(novedad::<MediaPropertiesChangedEventArgs>))?,
                s.PlaybackInfoChanged(&TypedEventHandler::new(novedad::<PlaybackInfoChangedEventArgs>))?,
                s.TimelinePropertiesChanged(&TypedEventHandler::new(novedad::<TimelinePropertiesChangedEventArgs>))?,
            ]))
        };
        let oidas = son.iter().map(oir).collect::<Result<Vec<_>>>()?;
        let apps: Vec<String> = son.iter().filter_map(|s| Some(s.SourceAppUserModelId().ok()?.to_string_lossy())).collect();
        let antes = {
            let mut s = SABE.lock().unwrap();
            s.hay.retain(|d| d.donde != Donde::Aca || apps.contains(&d.app) || d.de_siempre());
            s.hay.iter_mut().filter(|d| d.atiende() && d.de_siempre() && !apps.contains(&d.app)).for_each(|d| *d = Arc::new(sin_abrir()));
            std::mem::replace(&mut s.oidas, oidas)
        };
        for (s, [a, b, c]) in antes {
            _ = (s.RemoveMediaPropertiesChanged(a), s.RemovePlaybackInfoChanged(b), s.RemoveTimelinePropertiesChanged(c)); // o contarían cada cosa dos veces
        }
        son.into_iter().for_each(|s| leer(&s, Por::Lista));
        elegir();
        Result::Ok(())
    })();
    if let Err(e) = r {
        anotar(format!("música: {e}"));
    }
}
fn novedad<T: RuntimeType>(s: Ref<Sesion>, _: Ref<T>) -> Result<()> {
    let s = s.ok()?.clone();
    aparte(move || leer(&s, Por::Novedad));
    Ok(())
}
/// Por qué se la lee: cambió algo suyo, cambió la lista (y entonces puede ser otra que se llama igual), o a ver si ya dice qué es.
#[derive(Clone, Copy, PartialEq)]
enum Por {
    Novedad,
    Lista,
    Insistir,
}
/// El Chrome de los agentes se presenta igual que el de uno. El de uno es el que se venía oyendo, o el que tiene su página adelante en una ventana.
fn es_de_uno(s: &Sesion) -> bool {
    let va = || -> Result<bool> {
        let (app, p) = (s.SourceAppUserModelId()?.to_string_lossy(), s.TryGetMediaPropertiesAsync()?.join()?);
        let titulo = p.Title()?.to_string_lossy();
        let cual = format!("{titulo}|{}", p.Artist()?.to_string_lossy());
        let exe = navegador_de(&app.to_lowercase());
        Ok(de(&(Donde::Aca, app)).is_some_and(|d| d.cual == cual) || !titulo.is_empty() && exe.is_some_and(|exe| su_ventana(&titulo, exe) != 0))
    };
    va().unwrap_or(false)
}

/// Cómo se presentan los navegadores, y su programa. Firefox y Zen, con el número que les puso el instalador.
const NAVEGADORES: [(&str, &str); 9] = [
    ("chrome", "chrome.exe"),
    ("msedge", "msedge.exe"),
    ("brave", "brave.exe"),
    ("opera", "opera.exe"),
    ("vivaldi", "vivaldi.exe"),
    ("firefox", "firefox.exe"),
    ("308046b0af4a39cb", "firefox.exe"),
    ("zen.exe", "zen.exe"),
    ("f0dc299d809b9700", "zen.exe"),
];
fn navegador_de(app: &str) -> Option<&'static str> {
    NAVEGADORES.iter().find(|n| app.contains(n.0)).map(|n| n.1)
}
/// Lo que suena ahí es un mensaje, una llamada o un juego.
const AJENAS: [&str; 8] = ["whatsapp", "telegram", "discord", "slack", "teams", "steam", "zap", "t3code"];

/// Un tema, y no el audio de un chat, un video suelto o el ruido de una página. Cuando la página no dice de quién es, el navegador pone su dirección.
fn es_musica(app: &str, navegador: bool, d: &Disco) -> bool {
    let suelto = d.dura > 0. && d.dura < 60.;
    let firmado = !d.quien.is_empty() && !es_un_sitio(&d.quien);
    !d.tema.is_empty() && if navegador { firmado && !suelto } else { !AJENAS.iter().any(|x| app.contains(x)) && (firmado || d.quien.is_empty() && d.dura >= 60.) }
}
/// Todavía no dice qué es. Al abrir, el de siempre se presenta un momento con su dirección.
fn sin_nombre(d: &Disco) -> bool {
    d.tema.is_empty() || es_un_sitio(&d.tema) && (d.quien.is_empty() || es_un_sitio(&d.quien))
}
fn es_un_sitio(quien: &str) -> bool {
    let q = quien.to_lowercase();
    let fin = q.rsplit('.').next().unwrap_or("");
    !q.contains(' ') && (q.starts_with("localhost") || q.contains("://") || q.contains('.') && (["com", "ar", "net", "org", "tv", "io", "app", "dev", "co", "gg", "ai", "fm", "me", "be"].contains(&fin) || q.chars().all(|c| c.is_ascii_digit() || ".:".contains(c))))
}

fn leer(s: &Sesion, por: Por) {
    static DE_A_UNA: Mutex<()> = Mutex::new(());
    let _uno = DE_A_UNA.lock();
    let r = (|| {
        let app = s.SourceAppUserModelId()?.to_string_lossy();
        let (chica, yo) = (app.to_lowercase(), (Donde::Aca, app.clone()));
        let navegador = navegador_de(&chica);
        let suyos = config("musica.programas").lista();
        if navegador.is_none() && !suyos.is_empty() && !suyos.iter().any(|p| chica.contains(&p.texto().to_lowercase())) {
            return Ok(());
        }
        let era = de(&yo);
        let p = s.TryGetMediaPropertiesAsync()?.join()?;
        let t = s.GetTimelineProperties()?;
        let (titulo, quien) = (medido(&p.Title()?.to_string_lossy()), medido(&p.Artist()?.to_string_lossy()));
        let segundos = |t: windows::Foundation::TimeSpan| t.duration as f64 / 1e7;
        let (como, si) = (s.GetPlaybackInfo()?, app == siempre()); // el de siempre dice que no puede cambiar de tema, y puede
        let b = como.Controls()?;
        let mut d = Disco {
            cual: format!("{titulo}|{quien}"),
            tema: sin_invitados(&titulo),
            quien,
            sesion: Some(s.clone()),
            navegador,
            suena: como.PlaybackStatus()? == Estado::Playing,
            puede: Puede { anterior: si || b.IsPreviousEnabled()?, seguir: si || b.IsPlayEnabled()? || b.IsPauseEnabled()? || b.IsPlayPauseToggleEnabled()?, otro: si || b.IsNextEnabled()? },
            va: segundos(t.Position()?),
            dura: segundos(t.EndTime()?),
            cuando: Some((t.LastUpdatedTime()?.universal_time - 116_444_736_000_000_000) as f64 / 1e7).filter(|c| *c > 0.).unwrap_or_else(hora),
            app: app.clone(),
            ..Default::default()
        };
        d.contar(era.as_deref());
        if si {
            let espera = ahora().saturating_sub(PEDIDO.load(Ordering::Acquire)) < 30_000;
            if d.suena || espera && b.IsPlayEnabled()? {
                PEDIDO.store(0, Ordering::Release);
                if !d.suena {
                    let s = s.clone();
                    aparte(move || _ = s.TryPlayAsync().and_then(|x| x.join()));
                }
            }
        }
        if si && sin_nombre(&d) {
            if let Some(e) = era.filter(|_| !d.suena) {
                poner(&yo, Some(e.cerrado()));
            }
            return Ok(());
        }
        let mut sirve = si || es_musica(&chica, navegador.is_some(), &d);
        if let Some(exe) = navegador.filter(|_| sirve) {
            d.ventana = su_ventana(&titulo, exe);
            if let Some(e) = &era
                && d.ventana == 0
                && (e.cual == d.cual || por != Por::Lista && unsafe { IsWindow(Some(hw(e.ventana))) }.as_bool())
            {
                d.ventana = e.ventana; // pasó al siguiente con la pestaña tapada
            }
            if d.ventana == 0 && !agentes::hay() {
                d.ventana = su_ventana("", exe); // la última que se usó: sin agentes, cualquiera es de uno
            }
            // El Chrome de los agentes es otro, pero se presenta igual: sin una ventana a la vista no es de uno.
            sirve = d.ventana != 0 || ["zen.exe", "firefox.exe"].contains(&exe);
        }
        if !sirve {
            // Entre un tema y otro puede quedar un momento sin nombre, y la ventana tarda en decir el suyo. De cada programa insiste uno solo, por más que
            // el sitio avise a cada rato: mientras, queda lo que había.
            static INSISTEN: Mutex<Vec<String>> = Mutex::new(vec![]);
            if por == Por::Insistir || !d.suena && era.is_none() {
                poner(&yo, None);
                return Ok(());
            }
            let mut van = INSISTEN.lock().unwrap();
            if !van.contains(&app) {
                van.push(app.clone());
                let s = s.clone();
                hilo("música", move || {
                    for _ in 0..3 {
                        std::thread::sleep(std::time::Duration::from_millis(1500));
                        leer(&s, Por::Insistir);
                    }
                    INSISTEN.lock().unwrap().retain(|a| *a != app);
                });
            }
            return Ok(());
        }
        match era.filter(|e| e.cual == d.cual && e.tapa.is_some()) {
            Some(e) => (d.tapa, d.tinta) = (e.tapa.clone(), e.tinta),
            None => {
                let tapa = || -> Result<Vec<u8>> {
                    let a = p.Thumbnail()?.OpenReadAsync()?.join()?;
                    let l = DataReader::CreateDataReader(&a.GetInputStreamAt(0)?)?;
                    let n = l.LoadAsync(a.Size()? as u32)?.join()?;
                    let mut b = vec![0; n as usize];
                    l.ReadBytes(&mut b)?;
                    Ok(b)
                };
                _ = tapa().map(|b| vestir(&b, &mut d)); // sin ella, igual se cuenta qué suena
            }
        }
        poner(&yo, Some(d));
        Result::Ok(())
    })();
    if let Err(e) = r {
        anotar(format!("música: {e}"));
    }
}

/// Una página puede poner de título lo que quiera, también un libro entero.
fn medido(s: &str) -> String {
    s.chars().take(300).collect()
}

/// Le saca el «(feat. Fulano)» de atrás: en la pastilla no entra.
fn sin_invitados(s: &str) -> String {
    let mut s = s.to_string();
    while let Some((a, b)) = s.match_indices(['(', '[']).find_map(|(i, _)| {
        let adentro = s[i + 1..].to_lowercase();
        let es = ["feat", "ft", "with"].iter().any(|p| adentro.strip_prefix(p).is_some_and(|r| !r.starts_with(|c: char| c.is_alphanumeric())));
        es.then(|| s[i..].find([')', ']']).map(|f| (i, i + f + 1))).flatten()
    }) {
        s = format!("{}{}", s[..a].trim_end(), &s[b..]);
    }
    s
}

/// La ventana de ese navegador que tiene esa página adelante. Las de los agentes no cuentan.
fn su_ventana(tema: &str, exe: &str) -> isize {
    let mut esta = 0;
    cada_ventana(|h| {
        if unsafe { IsWindowVisible(h) }.as_bool() && titulo(h).contains(tema) && !(agentes::hay() && agentes::escondida(h)) && ruta(pid(h)).to_lowercase().ends_with(exe) {
            esta = h.0 as isize;
        }
        esta == 0
    });
    esta
}

// --- en el celular y en otras compus ---

/// Lo cuenta el de allá cada vez que algo cambia. Vacío, no queda nada o se cortó. El que no dice qué botones le sirven los tiene todos.
pub fn de_afuera(donde: Donde, x: &Json) {
    let (yo, app) = ((donde, String::new()), x.en("app").texto());
    if app.is_empty() {
        return poner(&yo, None);
    }
    let (cifra, si) = (|k| x.en(k).num().unwrap_or(0.), |k| !x.en(k).hay() || x.en(k).si());
    let era = de(&yo);
    let oye = donde != Donde::Celu || !config("celular.musica").texto().is_empty();
    let mut d = Disco {
        donde,
        app: app.into(),
        tema: sin_invitados(&medido(x.en("tema").texto())),
        quien: medido(x.en("quien").texto()),
        suena: x.en("suena").si(),
        puede: Puede { anterior: oye && si("anterior"), seguir: oye && si("seguir"), otro: oye && si("otro") },
        va: cifra("va"),
        dura: cifra("dura"),
        cuando: x.en("cuando").num().unwrap_or_else(hora),
        supo: hora(),
        ..Default::default()
    };
    d.cual = format!("{app}|{}|{}", d.tema, d.quien);
    d.contar(era.as_deref());
    let tapa = x.en("tapa").texto();
    if !tapa.is_empty() {
        vestir(&de_base64(tapa), &mut d);
    } else if let Some(e) = era.filter(|e| e.cual == d.cual) {
        (d.tapa, d.tinta) = (e.tapa.clone(), e.tinta);
    }
    // El celular ya manda sólo lo que es música.
    let chica = app.to_lowercase();
    let sirve = if donde == Donde::Celu { !d.tema.is_empty() } else { es_musica(&chica, ["firefox", "chrome", "safari", "webkit", "edge", "opera", "brave", "zen", "arc"].iter().any(|n| chica.contains(n)), &d) };
    poner(&yo, sirve.then_some(d));
}

/// El celular que se quedó sin señal no avisa. Si ese tema ya tendría que haber terminado, o hace mucho que no cuenta nada, se le pregunta: el que no está sale.
pub fn revisar() {
    let sin_novedad = |d: Arc<Disco>| d.suena && (d.dura > 0. && d.segundo() > d.dura + 5. || hora() - d.supo > 900.);
    if de(&(Donde::Celu, String::new())).is_some_and(sin_novedad) {
        al_celular("contar");
    }
}
fn al_celular(orden: &'static str) {
    let puerta = config("celular.musica").texto();
    if !puerta.is_empty() {
        aparte(move || {
            // Sin puerta o sin teléfono no hay a quién mandarle.
            if !red::pedir("POST", puerta, "Content-Type: application/json", &format!("{{\"orden\":\"{orden}\"}}"), 6000).is_ok_and(|r| r.0 == 200) {
                poner(&(Donde::Celu, String::new()), None);
            }
        });
    }
}

// --- la tapa y los botones ---

/// La tapa, chica, y su color: el promedio de lo que tiene más tinta.
fn vestir(b: &[u8], d: &mut Disco) {
    let Some(f) = imagen::leer(b, 120) else { return };
    let mut s = [0f64; 4];
    for p in f.px.chunks_exact(4) {
        let (mas, menos) = (*p[..3].iter().max().unwrap() as f64, *p[..3].iter().min().unwrap() as f64);
        let w = 1. + (mas - menos).powi(2) / 40.;
        (0..3).for_each(|i| s[i] += w * p[i] as f64);
        s[3] += w;
    }
    let claro = (s[0].max(s[1]).max(s[2]) / s[3]).max(1.) / 200.;
    let c = |i: usize| ((s[i] / s[3] / claro).clamp(0., 255.) as u32) << (8 * i);
    d.tinta = Some(Tinta(0x4D000000 | c(0) | c(1) | c(2)));
    d.tapa = Some(f);
}

/// Se lo pide a quien lo está tocando. Seguir y pausar cambian la pastilla ya, sin esperar que el otro conteste. Da `false` si hay que ir a donde está:
/// el de siempre, cerrado, sigue solo cuando abre.
pub fn tocar(d: &Arc<Disco>, b: Boton) -> bool {
    let orden = match b {
        Boton::Ir => return false,
        Boton::Anterior => "anterior",
        Boton::Seguir => "seguir",
        Boton::Otro => "otro",
    };
    if !d.puede(b) {
        return true; // se fue mientras uno lo apretaba
    }
    if !d.atiende() {
        PEDIDO.store(ahora(), Ordering::Release);
        return false;
    }
    if b == Boton::Seguir {
        poner(&d.fuente(), Some(d.al_reves()));
    }
    match d.donde {
        Donde::Celu => al_celular(orden),
        Donde::Otra(n) => otras::mandar(n, if b == Boton::Seguir && d.suena { "pausar" } else { orden }, &d.app),
        Donde::Aca => pedir(d, move |s, sonaba| match b {
            Boton::Anterior => s.TrySkipPreviousAsync()?.join(),
            Boton::Otro => s.TrySkipNextAsync()?.join(),
            _ => {
                let c = s.GetPlaybackInfo()?.Controls()?;
                if sonaba && c.IsPauseEnabled()? {
                    s.TryPauseAsync()?.join()
                } else if !sonaba && c.IsPlayEnabled()? {
                    s.TryPlayAsync()?.join()
                } else {
                    s.TryTogglePlayPauseAsync()?.join()
                }
            }
        }),
    }
    true
}
/// Lo que pide un agente: qué suena en la PC, seguir, pausar o cambiar de tema. Contesta lo que quedó; vacío, no había a quién pedirle. Tarda.
pub fn mandar(orden: &str) -> String {
    static DE_A_UNO: Mutex<()> = Mutex::new(()); // un «pausar» antes de que arranque el «seguir» se perdía, y la música empezaba igual
    let _uno = (orden != "contar").then(|| DE_A_UNO.lock());
    let ya = hora();
    let este = SABE.lock().unwrap().hay.iter().filter(|d| d.donde == Donde::Aca && d.atiende()).max_by(|a, b| a.turno(ya).partial_cmp(&b.turno(ya)).unwrap()).cloned();
    let Some((d, s)) = este.and_then(|d| Some((d.clone(), d.sesion.clone()?))) else { return String::new() };
    let rato = || std::thread::sleep(std::time::Duration::from_millis(100));
    let va = || -> Result<Option<Arc<Disco>>> {
        match orden {
            "contar" => return Ok(Some(d.clone())),
            "seguir" | "pausar" => {
                // Se pide aunque ya esté así: con la PC cargada tarda en arrancar y puede venir uno en camino.
                let si = orden == "seguir";
                if !if si { s.TryPlayAsync()? } else { s.TryPauseAsync()? }.join()? {
                    return Ok(None);
                }
                if d.suena != si {
                    poner(&d.fuente(), Some(d.al_reves()));
                }
                // Se contesta lo que pasó, no lo que se pidió.
                for _ in 0..50 {
                    if (s.GetPlaybackInfo()?.PlaybackStatus()? == Estado::Playing) == si {
                        break;
                    }
                    rato();
                }
                leer(&s, Por::Novedad);
                return Ok(de(&d.fuente()).filter(|d| d.atiende()));
            }
            "otro" if !s.TrySkipNextAsync()?.join()? => return Ok(None),
            "anterior" if !s.TrySkipPreviousAsync()?.join()? => return Ok(None),
            _ => {}
        }
        // El nombre del que viene tarda un poco.
        for _ in 0..20 {
            rato();
            if let Some(x) = de(&d.fuente()).filter(|x| x.cual != d.cual) {
                return Ok(Some(x));
            }
        }
        Ok(Some(d.clone()))
    };
    va().ok().flatten().map_or(String::new(), |d| d.contado())
}
/// Le llega además si sonaba cuando se lo tocó. Si no quiso, la pastilla vuelve a decir lo que hay.
fn pedir(d: &Arc<Disco>, f: impl FnOnce(&Sesion, bool) -> Result<bool> + Send + 'static) {
    let Some(s) = d.sesion.clone() else { return };
    let sonaba = d.suena;
    aparte(move || match f(&s, sonaba) {
        Ok(true) => {}
        r => {
            if let Err(e) = r {
                anotar(format!("música: {e}"));
            }
            leer(&s, Por::Novedad);
        }
    });
}

#[cfg(test)]
mod pruebas {
    use super::*;
    fn disco(donde: Donde, app: &str, suena: bool, desde: f64, sono: f64) -> Arc<Disco> {
        Arc::new(Disco { donde, app: app.into(), tema: "Tema".into(), quien: "Alguien".into(), suena, desde, sono, puede: Puede { anterior: true, seguir: true, otro: true }, ..Default::default() })
    }
    fn dicen(v: &[Arc<Disco>]) -> Vec<&str> {
        v.iter().map(|d| d.app.as_str()).collect()
    }
    #[test]
    fn orden() {
        let (pc, celu, mac) = (|s, d, c| disco(Donde::Aca, "pc", s, d, c), |s, d, c| disco(Donde::Celu, "celu", s, d, c), |s, d, c| disco(Donde::Otra(0), "mac", s, d, c));
        let ya = 10_000.;
        let en = |v: &[Arc<Disco>]| dicen(&en_orden(v, ya)).join(" ");
        assert_eq!(en(&[mac(true, 9_990., 0.), pc(true, 5_000., 0.), celu(true, 9_000., 0.)]), "celu pc mac"); // lo suyo antes que lo del local, y lo último que arrancó primero
        assert_eq!(en(&[mac(true, 100., 0.), pc(false, 0., 9_800.)]), "pc mac"); // lo que pausó recién sigue a mano
        assert_eq!(en(&[mac(true, 100., 0.), pc(false, 0., 9_000.)]), "mac"); // a los diez minutos lo suelta
        assert_eq!(en(&[mac(false, 0., 9_800.), pc(false, 0., 9_700.)]), "pc mac");
        assert_eq!(en(&[celu(true, 9_000., 0.), pc(false, 9_500., 9_999.)]), "pc celu"); // entre un tema y otro no se corre
    }
    #[test]
    fn mirando_no_se_mueve_nada() {
        let (pc, celu, mac) = (disco(Donde::Aca, "pc", true, 1., 0.), disco(Donde::Celu, "celu", true, 2., 0.), disco(Donde::Otra(0), "mac", true, 3., 0.));
        let v = en_su_lugar(&[pc.clone(), celu.clone()], vec![mac.clone(), celu.clone()]);
        assert_eq!(dicen(&v), ["pc", "celu", "mac"]);
        assert!(!v[0].atiende() && !v[0].suena && v[1].atiende());
        assert!(![Boton::Ir, Boton::Anterior, Boton::Seguir, Boton::Otro].into_iter().any(|b| v[0].puede(b)));
    }
    #[test]
    fn cuales_son_musica() {
        let es = |app: &str, navegador, tema: &str, quien: &str, dura| es_musica(app, navegador, &Disco { tema: tema.into(), quien: quien.into(), dura, ..Default::default() });
        assert!(es("chrome", true, "Un tema", "Una banda", 200.) && es("chrome", true, "Radio en vivo", "Un canal", 0.) && es("chrome", true, "Scream", "will.i.am", 200.));
        assert!(!es("chrome", true, "Instagram", "www.instagram.com", 30.) && !es("chrome", true, "Un reel", "Alguien", 20.) && !es("msedge", true, "Una página", "", 300.) && !es("chrome", true, "Banco", "127.0.0.1:8799", 0.));
        assert!(es("spotify.exe", false, "Un tema", "Una banda", 40.) && es("vlc.exe", false, "recital.mkv", "", 3_000.));
        assert!(!es("vlc.exe", false, "aviso.wav", "", 3.) && !es("5319275a.whatsappdesktop_cv1g1gvanyjgm!app", false, "Mensaje de voz", "Alguien", 90.) && !es("algo", false, "", "Una banda", 200.));
    }
    #[test]
    fn el_que_todavia_no_dice_que_es() {
        let sin = |tema: &str, quien: &str| sin_nombre(&Disco { tema: tema.into(), quien: quien.into(), ..Default::default() });
        assert!(sin("", "") && sin("un.sitio.com", "") && sin("un.sitio.com", "un.sitio.com"));
        assert!(!sin("Un tema", "") && !sin("Un tema", "Una banda") && !sin("algo.fm", "Una banda"));
    }
    #[test]
    fn invitados() {
        let s = sin_invitados;
        assert_eq!(s("Tema (feat. Otra Persona)"), "Tema");
        assert_eq!(s("Tema [ft. Otra] (En vivo)"), "Tema (En vivo)");
        assert_eq!(s("Without You (Withered)"), "Without You (Withered)");
    }
}
