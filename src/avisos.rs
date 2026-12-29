//! Lo que lo espera a uno, una cosa arriba de la otra contra la esquina: lo que pide un agente (un archivo en `avisos/`), los hilos de T3 que esperan algo, lo
//! que hay para decidir y los códigos que llegan. Cada una sigue ahí hasta que se la toca, o se la saca deslizándola para la derecha. Lo que contestó un hilo se
//! va solo cuando uno ya lo vio. Lo que llegó primero queda abajo, así nada se corre cuando llega otra. Con la barra arriba, encima va lo último que las apps
//! dejaron en Windows. Arriba de todo, y sólo por un momento, que se conectaron los auriculares.
use crate::barra::*;
use crate::config::{config, correr};
use crate::json::Json;
use crate::letras::*;
use crate::sistema::*;
use crate::*;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use windows::Data::Xml::Dom::XmlDocument;
use windows::Win32::Storage::FileSystem::*;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Toca {
    Atender(String),
    /// Lo que se abrió, si quedó tapado por otra cosa.
    Ver,
    Listo,
    DeApp(String),
}

/// Qué pasa al tocarlo.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Tipo {
    #[default]
    Abrir,
    Tocar,
    Hilo,
    Cartas,
    /// Una página en su ventanita, y la pestaña de un agente. Las dos siguen acá hasta que uno dice «Listo» o las cierra.
    Pagina,
    Pestana,
    Codigo,
}

#[derive(Clone, Default)]
pub struct Aviso {
    pub id: String,
    pub texto: String,
    pub quien: String,
    pub tipo: Tipo,
    pub destino: String,
    pub icono: Option<Arc<Foto>>,
    pub desde: i64,
    /// Un código que ya se copió.
    pub hecho: bool,
    ventana: isize,
}

/// Un aviso que una app dejó en Windows.
#[derive(Clone)]
struct DeApp {
    id: String,
    app: String,
    titulo: String,
    texto: String,
    cuando: i64,
    destino: String,
    icono: Option<Arc<Foto>>,
}

#[derive(Default)]
struct Leido {
    hay: Vec<Aviso>,
    cartas: String,
    de_apps: Vec<DeApp>,
}

const CASILLA: &str = "avisos";
const TOCADOS: &str = "tocados.txt";
const DIA_DE_CARTAS: &str = "cartas.txt";
/// El renglón entero, con su línea; hasta dónde llega el texto, y cuántos entran.
const ALTO_FILA: f32 = 40.;
const LARGO: f32 = 440.;
const ENTRAN: usize = 14;
const DE_APPS: usize = 6;
const ABRE: u64 = 90_000;
/// Lo que dura lo que se va solo.
const PASA: u32 = 2600;
/// Lo que hay que correrlo para que se vaya, y con qué envión (puntos por milisegundo) alcanza con mucho menos.
const SE_VA: f32 = 90.;
const ENVION: f32 = 0.35;

/// Algo que se cuenta y se va solo: no hay nada para tocar.
struct Pasa {
    dibujo: &'static str,
    texto: String,
    dice: &'static str,
    cual: u64,
}

struct Corrido {
    que: Que,
    x: f32,
    desde: u64,
    /// Con cuánto se va: contra el borde de la pantalla al mouse le queda menos lugar.
    alcanza: f32,
}

#[derive(Default)]
pub struct Esquina {
    leido: Leido,
    tocados: HashSet<String>,
    dia: String,
    en_curso: Option<Aviso>,
    /// Hasta cuándo se espera la ventana de lo que se acaba de abrir.
    espera: u64,
    van: Vec<Aviso>,
    pasa: Option<Pasa>,
    /// El que se está llevando el mouse, y el último que se soltó, que vuelve a su lugar.
    corre: Option<Corrido>,
    vuelve: Option<Que>,
    /// Se corre para arriba si la barra llega hasta acá: sabe lo que miden de ancho los dos de más abajo.
    sube: bool,
    abajo: f32,
}

// --- de dónde salen ---

static APURO: OnceLock<isize> = OnceLock::new();
/// Que se fije ahora, sin esperar la vuelta que viene.
pub fn mirar_ya() {
    if let Some(e) = APURO.get() {
        _ = unsafe { SetEvent(HANDLE(*e as _)) };
    }
}

pub fn empezar() {
    let Ok(e) = (unsafe { CreateEventW(None, false, false, None) }) else { return };
    if APURO.set(e.0 as isize).is_ok() {
        hilo("avisos", vueltas);
    }
    hilo("íconos", || {
        correr("iconos"); // los de los proyectos, por si cambió alguno
        mirar_ya();
    });
}

fn vueltas() {
    let casilla = raiz().join(CASILLA);
    _ = std::fs::create_dir_all(&casilla);
    let c = wide(&casilla.to_string_lossy());
    let cambio = unsafe { FindFirstChangeNotificationW(pcw(&c), false, FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE) }.unwrap_or_default();
    let apuro = HANDLE(APURO.get().copied().unwrap_or_default() as _);
    let (mut cartas, mut deja, mut desde, mut iconos) = (String::new(), String::new(), HashMap::<String, i64>::new(), HashMap::new());
    let (mut de_t3, mut fallas, mut de_apps, mut leyo_t3, mut leyo_cartas) = (vec![], 0, vec![], 0, 0);
    let (con_t3, con_cartas) = (t3::hay(), !direccion_de_cartas().is_empty());
    loop {
        // La casilla y el apuro avisan solos. Lo demás hay que ir a mirarlo: los hilos cada seis segundos; las cartas cada medio minuto, y cada segundo mientras se
        // las ve, así el aviso se va apenas uno decidió.
        let a_la_vista = A_LA_VISTA.load(Relaxed);
        let son = if cambio.is_invalid() { vec![apuro] } else { vec![apuro, cambio] };
        let que = unsafe { WaitForMultipleObjects(&son, false, if deja.is_empty() { 0 } else if a_la_vista { 1000 } else if con_t3 || con_cartas { 6000 } else { INFINITE }) };
        let dejaron = que.0 == WAIT_OBJECT_0.0 + 1;
        if dejaron {
            _ = unsafe { FindNextChangeNotification(cambio) };
            std::thread::sleep(std::time::Duration::from_millis(30)); // si lo están escribiendo, que terminen
        }
        let apurado = que == WAIT_OBJECT_0 || deja.is_empty();
        let mut hay = leer_casilla(&casilla);
        let toca = apurado || ahora() - leyo_t3 >= 5900;
        if toca || dejaron {
            for id in ya_vistos(&hay, t3::visto) {
                hay.retain(|a| a.id != id);
                _ = std::fs::remove_file(casilla.join(format!("{id}.json")));
            }
        }
        if con_t3 && toca {
            leyo_t3 = ahora();
            match t3::pedidos() {
                Some(v) => (de_t3, fallas) = (v, 0),
                None => {
                    // no se pudo: queda lo último que se sabía
                    fallas += 1;
                    if fallas == 20 {
                        anotar("hace dos minutos que no puedo leer los pedidos de T3: ¿cambió su base?");
                    }
                }
            }
        }
        if con_cartas && (apurado || ahora() - leyo_cartas > if a_la_vista { 900 } else { 29_000 }) {
            leyo_cartas = ahora();
            if let Some(j) = red::pedir_json("GET", &format!("{}api/aviso", direccion_de_cartas()), "", "", 4000) {
                cartas = j.en("texto").texto().trim().to_string(); // si no contesta, queda lo último que dijo
            }
        }
        if apurado {
            de_apps = lo_de_las_apps(&mut iconos);
        }
        for p in &de_t3 {
            let cuando = *desde.entry(p.id.clone()).or_insert_with(fecha::ya);
            hay.push(Aviso { id: p.id.clone(), texto: p.texto.clone(), quien: p.titulo.clone(), tipo: Tipo::Hilo, destino: t3::enlace(&p.hilo), icono: t3::icono(&p.proyecto), desde: cuando, ..Default::default() });
        }
        desde.retain(|k, _| de_t3.iter().any(|p| p.id == *k));
        hay.sort_by_key(|a| a.desde);
        // Se avisa sólo si es otra cosa.
        let uno = |id: &str, t: &str, i: &Option<Arc<Foto>>| format!("{id}\u{1}{t}\u{1}{}\u{2}", i.as_ref().map_or(0, |f| f.id));
        let ahora_dice = hay.iter().map(|a| uno(&a.id, &a.texto, &a.icono)).chain([format!("{cartas}\u{2}")]).chain(de_apps.iter().map(|a: &DeApp| uno(&a.id, &a.titulo, &a.icono))).collect::<String>();
        if ahora_dice != deja {
            deja = ahora_dice;
            let l = Leido { hay, cartas: cartas.clone(), de_apps: de_apps.clone() };
            avisar(|i| {
                i.e.leido = l;
                i.juntar_avisos();
            });
        }
    }
}

/// Lo que dejaron los agentes. Uno a medio escribir entra en la vuelta que viene.
fn leer_casilla(c: &std::path::Path) -> Vec<Aviso> {
    let uno = |f: std::fs::DirEntry| {
        let r = f.path();
        if r.extension()? != "json" {
            return None;
        }
        let j = Json::leer(&std::fs::read_to_string(&r).ok()?)?;
        let t = |k: &str| j.en(k).texto().to_string();
        let tipo = match j.en("tipo").texto() {
            "pagina" => Tipo::Pagina,
            "pestana" => Tipo::Pestana,
            "abrir" => Tipo::Abrir,
            _ => Tipo::Tocar,
        };
        if tipo == Tipo::Pagina && !es_web(j.en("destino").texto()) {
            return None;
        }
        let desde = fecha::leer(j.en("creado").texto()).unwrap_or_else(|| fecha::de_archivo(f.metadata().and_then(|m| m.created())));
        Some(Aviso { id: r.file_stem()?.to_string_lossy().into(), texto: t("texto"), quien: t("quien"), tipo, destino: t("destino"), icono: t3::icono(j.en("proyecto").texto()), desde, ..Default::default() })
    };
    std::fs::read_dir(c).map_or(vec![], |d| d.flatten().filter_map(uno).collect())
}

/// Lo que contestó un hilo: tocarlo lo abre.
fn de_un_hilo(a: &Aviso) -> bool {
    a.tipo == Tipo::Abrir && t3::es_enlace(&a.destino)
}
/// De cada hilo queda lo último que contestó, y sólo mientras uno no lo haya mirado allá.
fn ya_vistos(hay: &[Aviso], visto: impl Fn(&str) -> Option<i64>) -> Vec<String> {
    let son = || hay.iter().filter(|a| de_un_hilo(a));
    let sobra = |a: &&Aviso| son().any(|b| b.destino == a.destino && (b.desde, &b.id) > (a.desde, &a.id)) || visto(&a.destino).is_some_and(|t| t > a.desde);
    son().filter(sobra).map(|a| a.id.clone()).collect()
}

/// Lo que hay para decidir en otra pantalla. Qué decir, y hasta cuándo, lo sabe ella: `api/aviso` contesta `{"texto": "2 cosas para decidir"}`, o vacío.
fn direccion_de_cartas() -> &'static str {
    config("cartas.direccion").texto()
}
/// Si ese aviso se está viendo.
static A_LA_VISTA: AtomicBool = AtomicBool::new(false);

/// Lo último que las apps dejaron en el centro de Windows, lo más nuevo primero.
fn lo_de_las_apps(iconos: &mut HashMap<String, Option<Arc<Foto>>>) -> Vec<DeApp> {
    let base = std::env::var("LOCALAPPDATA").unwrap_or_default() + r"\Microsoft\Windows\Notifications\wpndatabase.db";
    let sql = "select h.PrimaryId, n.ArrivalTime, n.Payload from Notification n join NotificationHandler h on h.RecordId = n.HandlerId where n.Type = 'toast' order by n.ArrivalTime desc limit 8";
    let filas = consultar(&base, sql, &[]).unwrap_or_default();
    filas.into_iter().filter_map(|f| {
        let [app, cuando, dice]: [String; 3] = f.try_into().ok()?;
        let app = app.split_once("Toast-").map(|x| x.1.to_string()).unwrap_or(app); // Firefox y los que salen de él avisan con otro nombre, que termina en el suyo
        let (titulo, texto, destino) = que_dice(&dice)?; // uno mal escrito no se muestra
        let icono = iconos.entry(app.clone()).or_insert_with(|| icono(&format!(r"shell:AppsFolder\{app}"), 64, false)).clone();
        Some(DeApp { id: format!("windows-{cuando}"), app, titulo, texto, cuando: fecha::de_windows(cuando.parse().ok()?), destino, icono })
    })
    .collect()
}
/// De un aviso escrito como los de Windows: su título, lo demás en un renglón y la dirección que abre, si trae una.
fn que_dice(xml: &str) -> Option<(String, String, String)> {
    let va = || -> Result<Option<(String, String, String)>> {
        let x = XmlDocument::new()?;
        x.LoadXml(&HSTRING::from(xml.trim_start_matches('\u{feff}')))?;
        let (textos, mut son) = (x.GetElementsByTagName(h!("text"))?, vec![]);
        for i in 0..textos.Length()? {
            let n = textos.Item(i)?;
            // Los que llevan lugar son la letra chica: de dónde viene, no qué dice.
            if n.Attributes()?.GetNamedItem(h!("placement")).is_err() {
                let t = n.InnerText()?.to_string_lossy().replace(['\n', '\r'], " ").trim().to_string();
                if !t.is_empty() {
                    son.push(t);
                }
            }
        }
        if son.is_empty() {
            return Ok(None);
        }
        let raiz = x.DocumentElement()?;
        let lleva = raiz.GetAttribute(h!("launch"))?.to_string_lossy();
        let destino = if raiz.GetAttribute(h!("activationType"))? == "protocol" && lleva.contains(':') { lleva } else { String::new() };
        Ok(Some((son.remove(0), son.join(" "), destino)))
    };
    va().ok().flatten()
}

impl Esquina {
    /// Lo que ya se tocó no vuelve a saltar. Lo que quedó a medio hacer cuando la isla se cerró, sí.
    fn recordar(&mut self) {
        let t = std::fs::read_to_string(datos(TOCADOS)).unwrap_or_default();
        self.tocados = t.lines().rev().take(200).filter(|l| !raiz().join(CASILLA).join(format!("{l}.json")).exists()).map(String::from).collect();
        self.dia = std::fs::read_to_string(datos(DIA_DE_CARTAS)).unwrap_or_default().trim().into();
    }
    fn tocar(&mut self, a: &Aviso) {
        match a.tipo {
            Tipo::Codigo => return,
            Tipo::Cartas => {
                self.dia = fecha::escribir(fecha::ya(), false);
                return guardar(DIA_DE_CARTAS, self.dia.clone());
            }
            _ => {}
        }
        if self.tocados.insert(a.id.clone()) {
            agregar(TOCADOS, &a.id);
        }
        if matches!(a.tipo, Tipo::Pagina | Tipo::Pestana) {
            terminar(a, TOCADO);
        }
    }
    /// Sacarlo de la vista es hasta mañana.
    fn hay_que_decidir(&self) -> bool {
        !self.leido.cartas.is_empty() && self.dia != fecha::escribir(fecha::ya(), false)
    }
    fn sigue_en_pie(&self, a: &Aviso) -> bool {
        self.leido.hay.iter().any(|x| x.id == a.id)
    }
    pub fn en_curso_es(&self, h: isize) -> bool {
        h != 0 && self.en_curso.as_ref().is_some_and(|a| a.ventana == h)
    }
    pub fn abriendo(&self) -> bool {
        self.espera > ahora()
    }
}
/// Lo que lee el agente que está esperando: que se lo tocó, que ya está o que se lo sacó sin hacerlo. Con las dos últimas su pedido se va.
const TOCADO: &str = "tocado";
const LISTO: &str = "listo";
const SACADO: &str = "sacado";
fn terminar(a: &Aviso, como: &'static str) {
    if !matches!(a.tipo, Tipo::Pagina | Tipo::Pestana | Tipo::Abrir | Tipo::Tocar) {
        return;
    }
    let id = a.id.clone();
    aparte(move || {
        let r = raiz().join(CASILLA);
        if let Err(e) = std::fs::write(r.join(format!("{id}.fin")), como) {
            anotar(format!("no pude avisarle al que espera: {e}"));
        }
        if como != TOCADO {
            _ = std::fs::remove_file(r.join(format!("{id}.json")));
        }
    });
}

/// Ya tiene ese hilo abierto adelante: la pregunta, o lo que contestó, está a la vista.
fn lo_esta_viendo(a: &Aviso, titulo: &str) -> bool {
    (a.tipo == Tipo::Hilo || de_un_hilo(a)) && titulo.strip_suffix(a.quien.as_str()).is_some_and(|t| t.ends_with(" / "))
}

impl Isla {
    pub fn empezar_avisos(&mut self) {
        self.e.recordar();
        empezar();
    }

    /// Qué va a la vista. Se llama cuando algo cambió: lo que espera, los códigos o lo que uno tiene adelante.
    pub fn juntar_avisos(&mut self) {
        if self.e.en_curso.as_ref().is_some_and(|a| !self.e.sigue_en_pie(a)) {
            self.termino(true); // el que lo pidió ya no lo necesita
        }
        let e = &self.e;
        // Con la hora que ya tenía: si cambiara, saltaría de lugar.
        let desde = |id: &str| e.van.iter().find(|a| a.id == id).map_or_else(fecha::ya, |a| a.desde);
        let t = hw(self.b.adelante);
        let t = if e.leido.hay.iter().any(|a| a.tipo == Tipo::Hilo || de_un_hilo(a)) && ruta(pid(t)).contains("T3 Code") { titulo(t) } else { String::new() };
        let en_curso = e.en_curso.as_ref().map(|a| a.id.as_str());
        let mut van: Vec<Aviso> = e.leido.hay.iter().filter(|a| !e.tocados.contains(&a.id) && Some(a.id.as_str()) != en_curso && !lo_esta_viendo(a, &t)).cloned().collect();
        let decidir = e.hay_que_decidir();
        if !A_LA_VISTA.swap(decidir, Relaxed) && decidir {
            mirar_ya(); // que no termine de esperar lo que esperaba
        }
        if decidir {
            let (texto, dice) = (e.leido.cartas.clone(), |k: &str| config("cartas").en(k).texto());
            van.push(Aviso { id: "cartas".into(), texto, quien: dice("nombre").into(), tipo: Tipo::Cartas, destino: direccion_de_cartas().into(), icono: t3::icono(dice("icono")), desde: desde("cartas"), ..Default::default() });
        }
        van.extend(codigos::vivos().into_iter().map(|c| Aviso { desde: desde(&c.id), id: c.id, texto: c.texto, tipo: Tipo::Codigo, icono: c.icono, hecho: c.copiado, ..Default::default() }));
        van.truncate(ENTRAN);
        van.extend(e.en_curso.clone());
        van.sort_by_key(|a| a.desde);
        self.e.van = van;
        self.ver_la_esquina();
    }
    /// Unos auriculares o un parlante Bluetooth quedaron listos para sonar: se dice un momento y se va solo.
    pub fn se_conecto(&mut self, texto: String, varios: bool) {
        let (cual, dibujo) = (ventanas::numero(), if varios { "\u{E7F6}" } else { "\u{E7F5}" });
        self.e.pasa = Some(Pasa { dibujo, texto, dice: if varios { "conectados" } else { "conectado" }, cual });
        self.ver_la_esquina();
        self.dentro_de(PASA, move |i| {
            if i.e.pasa.as_ref().is_some_and(|p| p.cual == cual) {
                i.e.pasa = None;
                i.ver_la_esquina();
            }
        });
    }
    /// La ventana está sólo mientras hay algo. Arriba de algo a pantalla completa, nada más que una charla abierta, porque el micrófono está prendido y se tiene que ver, y lo que se va solo.
    pub fn ver_la_esquina(&mut self) {
        let hay = |i: &Isla| i.q.esquina || i.e.pasa.is_some() || !i.b.llena && (!i.e.van.is_empty() || i.b.abierta && i.recientes().next().is_some());
        self.ensuciar(ESQUINA);
        if hay(self) {
            return self.vistas[ESQUINA].ver(true);
        }
        if self.b.llena {
            return self.vistas[ESQUINA].ver(false);
        }
        self.dentro_de(200, move |i| {
            if !hay(i) {
                i.vistas[ESQUINA].ver(false);
            }
        });
    }
    fn recientes(&self) -> impl Iterator<Item = &DeApp> {
        self.e.leido.de_apps.iter().filter(|a| !self.e.tocados.contains(&a.id)).take(DE_APPS)
    }

    // --- cómo se ve ---

    pub fn dibujar_esquina(&mut self, l: &mut Lienzo) {
        let der = habla::ESQUINERA.0 - 14.;
        let mut y = habla::ESQUINERA.1 - if self.e.sube { ENTRE + MUELLE + ENTRE } else { 12. };
        let mut anchos = vec![];
        if let Some(w) = self.pastilla_de_che(l, der, y) {
            anchos.push(w);
            y -= ALTO_FILA + ENTRE;
        }
        let e = &self.e;
        for a in e.van.iter().filter(|_| !self.b.llena) {
            if y < ALTO_FILA {
                break;
            }
            let en_curso = e.en_curso.as_ref().filter(|x| x.id == a.id).map(|x| x.ventana != 0);
            anchos.push(fila(l, a, e, en_curso, der, y - ALTO_FILA));
            y -= ALTO_FILA + ENTRE;
        }
        if self.b.abierta {
            for a in self.recientes() {
                if y < ALTO_FILA {
                    break;
                }
                anchos.push(de_app(l, a, &self.e, der, y - ALTO_FILA));
                y -= ALTO_FILA + ENTRE;
            }
        }
        if let Some(p) = &self.e.pasa {
            anchos.push(pasa(l, p, der, y - ALTO_FILA));
        }
        self.e.abajo = anchos.into_iter().take(2).fold(0., f32::max);
        self.correr_la_esquina();
    }
    /// Con la barra arriba, la esquina se corre si los de abajo no entran al lado.
    pub fn correr_la_esquina(&mut self) {
        let sube = self.b.abierta && self.e.abajo > 0. && self.donde("mandos").der() + ENTRE > self.pantalla().0 - 14. - self.e.abajo;
        if sube != self.e.sube {
            self.e.sube = sube;
            self.ensuciar(ESQUINA);
        }
    }
    /// Lo que ocupa en la pantalla lo que está apilado.
    pub fn la_pila(&self) -> Marco {
        let (v, k) = (&self.vistas[ESQUINA], self.vistas[ESQUINA].k);
        if !v.visible {
            return Marco::default();
        }
        let m = v.capas.iter().filter(|c| c.maciza).filter_map(|c| v.donde(c.clave)).fold(Marco::default(), |a, b| a.junto(&b));
        Marco::nuevo(m.x / k, m.y / k, m.w / k, m.h / k)
    }

    // --- tocarlos ---

    pub fn tocar_aviso(&mut self, t: Toca) {
        match t {
            Toca::Listo => self.termino(true),
            Toca::Ver => self.al_aviso(),
            Toca::Atender(id) => {
                if let Some(a) = self.e.van.iter().find(|a| a.id == id).cloned() {
                    self.atender(a);
                }
            }
            Toca::DeApp(id) => {
                let Some(a) = self.e.leido.de_apps.iter().find(|a| a.id == id).cloned() else { return };
                agregar(TOCADOS, &id);
                self.e.tocados.insert(id);
                self.abrir(false);
                self.ver_la_esquina();
                self.despues.push(Box::new(move || {
                    if a.destino.is_empty() {
                        abrir("explorer.exe", &format!(r"shell:AppsFolder\{}", a.app));
                    } else {
                        abrir(&a.destino, "");
                    }
                }));
            }
        }
    }
    /// Se lo lleva el mouse para la derecha. Para el otro lado casi no cede.
    pub fn correr_aviso(&mut self, a: &Apretado, p: (f32, f32)) {
        let x = p.0 - a.de.0;
        if self.e.corre.is_none() && x.abs() < arrastre::AGARRA {
            return;
        }
        let que = if matches!(a.que, Que::C(_)) { Que::C(habla::Toca::Volver) } else { a.que.clone() };
        let desde = self.e.corre.as_ref().map_or_else(ahora, |c| c.desde);
        let alcanza = SE_VA.min((self.pantalla().0 - a.de.0) * 0.6);
        self.e.corre = Some(Corrido { que, x: if x > 0. { x } else { x / 8. }, desde, alcanza });
        self.ensuciar(ESQUINA);
    }
    /// Lejos o de un envión, se va; si no, vuelve a su lugar. Devuelve si se lo estaba corriendo: no fue un toque.
    pub fn soltar_aviso(&mut self) -> bool {
        let Some(Corrido { que, x, desde, alcanza }) = self.e.corre.take() else { return false };
        self.ensuciar(ESQUINA);
        if x > alcanza || x > alcanza / 4. && x / (ahora() - desde).max(1) as f32 > ENVION {
            self.sacar_aviso(que);
        } else {
            self.e.vuelve = Some(que);
        }
        true
    }
    pub fn dejar_el_aviso(&mut self) {
        if let Some(c) = self.e.corre.take() {
            self.e.vuelve = Some(c.que);
            self.ensuciar(ESQUINA);
        }
    }
    fn sacar_aviso(&mut self, que: Que) {
        match que {
            Que::C(_) => self.cerrar_che(false),
            Que::A(Toca::DeApp(id)) => {
                agregar(TOCADOS, &id);
                self.e.tocados.insert(id);
                self.ver_la_esquina();
            }
            Que::A(Toca::Atender(id)) => {
                let Some(a) = self.e.van.iter().find(|a| a.id == id).cloned() else { return };
                if a.tipo == Tipo::Codigo {
                    codigos::descartar(&id);
                } else {
                    self.e.tocar(&a);
                    terminar(&a, SACADO);
                }
                self.juntar_avisos();
            }
            _ => {}
        }
    }
    /// Lo que Che había dejado hasta ese momento ya está en la charla, y uno la abrió.
    pub fn sobra_lo_de_che(&mut self, hasta: i64) {
        let van: Vec<Aviso> = self.e.leido.hay.iter().filter(|a| es_de_che(a) && a.desde <= hasta && !self.e.tocados.contains(&a.id)).cloned().collect();
        for a in &van {
            self.e.tocar(a);
            terminar(a, LISTO);
        }
        if !van.is_empty() {
            self.juntar_avisos();
        }
    }
    fn atender(&mut self, mut a: Aviso) {
        if es_de_che(&a) {
            return self.abrir_che(); // ahí está entero
        }
        if a.tipo == Tipo::Codigo {
            // Queda para pegar, sin pasar por el historial del portapapeles ni por la nube. Si otro programa lo tiene agarrado, sigue como estaba.
            if codigos::copiar(&a.id).is_some_and(|v| !copiar(self.vistas[BARRA].h, &v, true)) {
                codigos::no_copio(&a.id);
            }
            return self.juntar_avisos();
        }
        if a.tipo == Tipo::Cartas {
            // Tocarlo no lo da por hecho: sigue acá hasta que allá digan que no queda nada.
            let con: Vec<&str> = config("cartas.abre").lista().iter().map(Json::texto).collect();
            let (que, lleva) = con.split_first().map_or((a.destino, String::new()), |(q, l)| (q.to_string(), l.iter().map(|x| format!("\"{x}\"")).collect::<Vec<_>>().join(" ")));
            return self.despues.push(Box::new(move || _ = abrir(&que, &lleva)));
        }
        self.e.tocar(&a);
        match a.tipo {
            Tipo::Hilo | Tipo::Abrir => {
                let que = a.destino.clone();
                self.despues.push(Box::new(move || _ = abrir(&que, "")));
                terminar(&a, LISTO);
            }
            Tipo::Tocar => terminar(&a, LISTO),
            Tipo::Pagina => {
                self.termino(true);
                let con: Vec<&str> = config("paginas").lista().iter().map(Json::texto).collect();
                if let Some((navegador, lleva)) = con.split_first() {
                    self.e.espera = ahora() + ABRE;
                    let lleva = lleva.iter().map(|x| format!("\"{x}\"")).chain([format!("\"--app={}\"", a.destino.replace('"', "%22"))]).collect::<Vec<_>>().join(" ");
                    let navegador = navegador.to_string();
                    self.despues.push(Box::new(move || {
                        if !abrir(&navegador, &lleva) {
                            avisar(|i| {
                                i.e.en_curso = None;
                                i.juntar_avisos();
                            });
                        }
                    }));
                } else {
                    // En el navegador de siempre no se sabe qué ventana es: queda el botón para decir que ya está.
                    a.ventana = -1;
                    let que = a.destino.clone();
                    self.despues.push(Box::new(move || _ = abrir(&que, "")));
                }
                self.e.en_curso = Some(a);
            }
            Tipo::Pestana => {
                self.termino(true);
                let (cual, id) = (a.destino.clone(), a.id.clone());
                self.e.en_curso = Some(a);
                aparte(move || {
                    let h = agentes::con_pestana(&cual);
                    avisar(move |i| {
                        let Some(a) = i.e.en_curso.as_mut().filter(|a| a.id == id) else { return };
                        a.ventana = h;
                        if h == 0 {
                            return i.termino(false); // ya la cerraron
                        }
                        i.al_aviso();
                        i.juntar_avisos();
                    });
                });
            }
            Tipo::Codigo | Tipo::Cartas => unreachable!(),
        }
        self.juntar_avisos();
    }
    fn al_aviso(&mut self) {
        let Some(a) = &self.e.en_curso else { return };
        let (h, de_agente, que) = (a.ventana, a.tipo == Tipo::Pestana, a.destino.clone());
        if h == -1 {
            return self.despues.push(Box::new(move || _ = abrir(&que, "")));
        }
        if de_agente {
            self.despues.push(Box::new(move || agentes::mostrar(hw(h))));
        }
        self.al_frente(h, 8);
    }
    /// Se va lo que se abrió y el que esperaba sigue.
    fn termino(&mut self, cerrar: bool) {
        let Some(a) = self.e.en_curso.take() else { return };
        self.e.espera = 0;
        if cerrar && a.ventana > 0 && unsafe { IsWindow(Some(hw(a.ventana))) }.as_bool() {
            if adelante().0 as isize == a.ventana {
                self.volver();
            }
            let (h, de_agente) = (a.ventana, a.tipo == Tipo::Pestana);
            self.despues.push(Box::new(move || if de_agente { agentes::esconder(hw(h)) } else { sistema::cerrar(hw(h)) }));
        }
        terminar(&a, LISTO);
        mirar_ya();
        self.juntar_avisos();
    }

    pub fn cambiaron_los_codigos(&mut self) {
        self.juntar_avisos();
    }
    /// A los códigos les importa qué hay adelante: si es una página para entrar a algún lado, y si uno está mirando. Dice si ahora se ven otros.
    pub fn mirar_codigos(&self) -> bool {
        codigos::mira(hw(self.b.adelante), self.b.llena, self.e.en_curso.is_some())
    }

    // --- lo que cuenta Windows ---

    /// Nació la ventanita de lo que se tocó: va al medio y adelante.
    pub fn nacio_la_pagina(&mut self, h: isize) {
        if !self.e.abriendo() {
            return;
        }
        // Otros programas hacen ventanas iguales: es la que se pidió sólo si es del navegador con que se la pidió. Al terminar se la cierra.
        let nombre = |r: &str| r.rsplit(['/', '\\']).next().unwrap_or("").to_lowercase();
        let suyo = config("paginas").lista().first().map(|x| nombre(x.texto()));
        if suyo.is_none_or(|s| s != nombre(&ruta(pid(hw(h))))) {
            return;
        }
        let Some(a) = self.e.en_curso.as_mut().filter(|a| a.ventana == 0) else { return };
        a.ventana = h;
        let ((an, al), (w, alto), k) = ((1080., 820.), pantalla(), self.vistas[BARRA].k);
        let p = move |v: f32| (v * k).round() as i32;
        let (x, y) = ((w - p(an)) / 2, ((alto - p(70. + al)) / 2).max(16));
        self.e.espera = 0;
        self.ventanas.propias.insert(h);
        self.despues.push(Box::new(move || _ = unsafe { SetWindowPos(hw(h), None, x, y, p(an), p(al), SWP_NOZORDER | SWP_SHOWWINDOW | SWP_ASYNCWINDOWPOS) }));
        self.al_frente(h, 8);
        self.juntar_avisos();
    }
    pub fn se_cerro(&mut self, h: isize) {
        if self.e.en_curso_es(h) && self.e.en_curso.as_ref().is_some_and(|a| a.tipo != Tipo::Pestana) {
            self.termino(false);
        }
    }
    /// Cada tanto: la pestaña que mostraba ya no está, o es otro día y hay cartas.
    pub fn latir_avisos(&mut self) {
        let (abriendo, mut otra) = (self.e.abriendo(), self.e.hay_que_decidir() && !self.e.van.iter().any(|a| a.tipo == Tipo::Cartas));
        if let Some(a) = &mut self.e.en_curso {
            if a.ventana > 0 && !unsafe { IsWindow(Some(hw(a.ventana))) }.as_bool() {
                return self.termino(false);
            }
            if a.ventana == 0 && a.tipo != Tipo::Pestana && !abriendo {
                (a.ventana, otra) = (-1, true); // no se supo cuál era: queda el botón
            }
        }
        if self.mirar_codigos() || otra {
            self.juntar_avisos();
        }
        if self.b.abierta && self.b.latidos % 12 == 0 {
            mirar_ya();
        }
    }
}

/// Lo que Che terminó de decir con la charla cerrada.
fn es_de_che(a: &Aviso) -> bool {
    a.quien == "Che" && de_un_hilo(a) && a.id.starts_with("che-")
}
/// Mientras se lo lleva el mouse va con él, aclarándose, y al soltarlo lejos sigue para ese lado. Si se lo suelta cerca, vuelve.
pub fn llevado(c: &mut Capa, e: &Esquina, q: &Que) {
    match &e.corre {
        Some(Corrido { que, x, .. }) if que == q => {
            c.m.x += x;
            c.opacidad = 1. - (x / 400.).clamp(0., 0.6);
            c.se_va = Some(Gesto { x: 160., ..ASOMA });
        }
        _ if e.vuelve.as_ref() == Some(q) => c.mueve.0 = RESORTE,
        _ => {}
    }
}

/// Lo que hay que hacer y quién lo pide, en un renglón. Tocarlo lo abre. Lo que está en curso dice si ya abrió, y ahí lleva su botón. Devuelve su ancho.
fn fila(l: &mut Lienzo, a: &Aviso, e: &Esquina, en_curso: Option<bool>, der: f32, y: f32) -> f32 {
    let codigo = a.tipo == Tipo::Codigo;
    let con_cara = codigo || a.icono.is_some();
    let cara = if codigo { 30. } else if con_cara { 29. } else { 0. };
    let (de, chica) = (if codigo { fuerte(16.) } else { fuerte(13.5) }, letra(13.));
    let texto = l.mide(&a.texto, de).ceil().min(LARGO);
    let quien = if a.quien.is_empty() || a.quien == a.texto { 0. } else { 9. + l.mide(&a.quien, chica).ceil() };
    let (abre, listo) = (l.mide("Abriendo…", chica).ceil(), l.mide("Listo", fuerte(13.)).ceil() + 28.);
    let dice = 12. + cara + texto + quien;
    let w = 2. + dice + match en_curso {
        None => 16.,
        Some(false) => 14. + abre + 16.,
        Some(true) => 10. + 4. + listo + 6.,
    };
    let clave = firma_de(&a.id);
    let c = l.tarjeta(("aviso", clave), Marco::nuevo((der - w).round(), y, w, ALTO_FILA), 20., |l| {
        let nombre = if codigo { if a.hecho { "Código copiado".into() } else { "Copiar el código".into() } } else if a.quien.is_empty() { a.texto.clone() } else { format!("{}, {}", a.texto, a.quien) };
        let alto = ALTO_FILA - 2.;
        let mut al = 1.;
        match en_curso {
            None => {
                let q = Que::A(Toca::Atender(a.id.clone()));
                l.vivo(Marco::nuevo(1., 1., w - 2., alto), 19., q.clone(), nombre);
                al = l.peso(&q);
            }
            Some(true) => {
                l.vivo(Marco::nuevo(1., 1., dice + 10., alto), 19., Que::A(Toca::Ver), format!("Ver {}", a.texto));
                al = l.peso(&Que::A(Toca::Ver));
            }
            Some(false) => {}
        }
        let mut x = 13.;
        if con_cara {
            let m = Marco::nuevo(x, 10., 20., 20.);
            if a.hecho {
                l.dibujo(m, "\u{E73E}", 15., TEXTO.al(al));
            } else if let Some(f) = &a.icono {
                l.cosa(Cosa::Foto(m, if codigo { 4.5 } else { 0. }, f.clone(), al));
            }
            x += cara;
        }
        l.texto_en(Marco::nuevo(x, 1., texto, alto), &a.texto, de, TEXTO.al(al), Al::Izq);
        x += texto;
        if quien > 0. {
            l.texto_en(Marco::nuevo(x + 9., 1., quien - 9., alto), &a.quien, chica, SUAVE.al(al), Al::Izq);
            x += quien;
        }
        match en_curso {
            Some(false) => l.texto_en(Marco::nuevo(x + 14., 1., abre, alto), "Abriendo…", chica, SUAVE, Al::Izq),
            Some(true) => {
                let m = Marco::nuevo(w - 7. - listo, 6., listo, 28.);
                l.boton(m, 14., Que::A(Toca::Listo), "Listo", CLARO, BLANCO);
                l.texto_en(Marco { h: 27., ..m }, "Listo", fuerte(13.), OSCURO, Al::Medio);
            }
            None => {}
        }
        // Recién llegada, el borde se le enciende dos veces. Después queda quieta.
        let m = Marco::nuevo(0., 0., w, ALTO_FILA);
        let c = l.capa(("aviso, borde", clave), m, 0., |l| l.borde(m, 20., ACENTO));
        (c.titila, c.opacidad) = (Some(Pulso::Dos), 0.);
    });
    c.mueve.1 = RESORTE;
    (c.nace, c.se_va) = (Some(Gesto { x: 36., ..ASOMA }), Some(ASOMA));
    llevado(c, e, &Que::A(Toca::Atender(a.id.clone())));
    w
}

fn de_app(l: &mut Lienzo, a: &DeApp, e: &Esquina, der: f32, y: f32) -> f32 {
    let (titulo, texto) = (l.mide(&a.titulo, fuerte(13.5)).ceil().min(240.), l.mide(&a.texto, letra(13.)).ceil().min(260.));
    let cuando = if a.cuando.div_euclid(86400) == fecha::hoy() { fecha::hora(a.cuando) } else { fecha::con_mes(a.cuando.div_euclid(86400)) };
    let (texto, hora, cara) = (if texto > 0. { texto + 9. } else { 0. }, l.mide(&cuando, letra(12.)).ceil(), if a.icono.is_some() { 29. } else { 0. });
    let w = 2. + 12. + cara + titulo + texto + 11. + hora + 16.;
    let c = l.tarjeta(("de app", firma_de(&a.id)), Marco::nuevo((der - w).round(), y, w, ALTO_FILA), 20., |l| {
        let (q, alto) = (Que::A(Toca::DeApp(a.id.clone())), ALTO_FILA - 2.);
        l.vivo(Marco::nuevo(1., 1., w - 2., alto), 19., q.clone(), a.titulo.clone());
        let (al, mut x) = (l.peso(&q), 13.);
        if let Some(f) = &a.icono {
            l.cosa(Cosa::Foto(Marco::nuevo(x, 10., 20., 20.), 0., f.clone(), al));
            x += cara;
        }
        l.texto_en(Marco::nuevo(x, 1., titulo, alto), &a.titulo, fuerte(13.5), TEXTO.al(al), Al::Izq);
        x += titulo;
        if texto > 0. {
            l.texto_en(Marco::nuevo(x + 9., 1., texto - 9., alto), &a.texto, letra(13.), TEXTO.al(al), Al::Izq);
            x += texto;
        }
        l.texto_en(Marco::nuevo(x + 11., 1., hora, alto), &cuando, letra(12.), SUAVE.al(al), Al::Izq);
    });
    c.mueve.1 = RESORTE;
    (c.nace, c.se_va) = (Some(ASOMA), Some(ASOMA));
    llevado(c, e, &Que::A(Toca::DeApp(a.id.clone())));
    w
}

fn pasa(l: &mut Lienzo, p: &Pasa, der: f32, y: f32) -> f32 {
    let (texto, dice) = (l.mide(&p.texto, fuerte(13.5)).ceil().min(LARGO), l.mide(p.dice, letra(13.)).ceil());
    let w = 2. + 12. + 29. + texto + 9. + dice + 16.;
    let c = l.tarjeta("se conectó", Marco::nuevo((der - w).round(), y, w, ALTO_FILA), 20., |l| {
        l.dibujo(Marco::nuevo(13., 10., 20., 20.), p.dibujo, 17., TEXTO);
        l.texto_en(Marco::nuevo(42., 1., texto, ALTO_FILA - 2.), &p.texto, fuerte(13.5), TEXTO, Al::Izq);
        l.texto_en(Marco::nuevo(42. + texto + 9., 1., dice, ALTO_FILA - 2.), p.dice, letra(13.), SUAVE, Al::Izq);
    });
    c.mueve.1 = RESORTE;
    (c.nace, c.se_va) = (Some(Gesto { x: 36., ..ASOMA }), Some(ASOMA));
    w
}

impl Isla {
    /// Para las fotos: avisos inventados.
    pub fn ensayar_avisos(&mut self, caso: &str) {
        let a = |id: &str, texto: &str, quien: &str, proyecto: &str, tipo| Aviso { id: id.into(), texto: texto.into(), quien: quien.into(), icono: t3::icono(proyecto), tipo, desde: id.parse().unwrap_or(9), ..Default::default() };
        let clave = a("1", "Cargá la clave del correo", "Casa", "Casa", Tipo::Hilo);
        let login = a("2", "Entrá a tu cuenta", "Casa", "Casa", Tipo::Pagina);
        let otro = a("3", "Elegí la foto de tapa", "Revista", "Revista", Tipo::Hilo);
        let codigo = |n: i64, sitio: &str, por: &str, t: &str, hecho| Aviso { id: format!("codigo {t}"), texto: t.into(), tipo: Tipo::Codigo, icono: sitios::icono(sitio, por, None), hecho, desde: n, ..Default::default() };
        let app = |id: &str, app: &str, titulo: &str, texto: &str| DeApp { id: id.into(), app: app.into(), titulo: titulo.into(), texto: texto.into(), cuando: fecha::hoy() * 86400 + 34_260, destino: String::new(), icono: icono(&format!(r"shell:AppsFolder\{app}"), 64, false) };
        self.e = Default::default();
        self.e.van = match caso {
            "avisos" => vec![clave, otro],
            "auriculares" => {
                self.e.pasa = Some(Pasa { dibujo: "\u{E7F6}", texto: "Auriculares de Ana".into(), dice: "conectados", cual: 0 });
                vec![clave]
            }
            "se-lo-lleva" => {
                self.e.corre = Some(Corrido { que: Que::A(Toca::Atender("3".into())), x: 60., desde: 0, alcanza: SE_VA });
                vec![clave, otro]
            }
            "codigos" => {
                let sms = "com.google.android.apps.messaging";
                vec![login, codigo(3, "github.com", "gmail", "482 913", false), codigo(4, "rappi.com.ar", sms, "4829", false), codigo(5, "", sms, "7K9QF", false), codigo(6, "instagram.com", "gmail", "120 934", true)]
            }
            "en-curso" => {
                self.e.en_curso = Some(Aviso { ventana: 1, ..login.clone() });
                vec![login, otro]
            }
            "abriendo" => {
                self.e.en_curso = Some(login.clone());
                vec![login, otro]
            }
            _ => {
                self.e.leido.de_apps = vec![app("7", "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App", "Terminó la copia", "Los 214 archivos ya están en el otro disco"), app("8", "Microsoft.Windows.Explorer", "Se conectó un disco", "")];
                vec![login]
            }
        };
        self.vistas[ESQUINA].ver(true);
        self.ensuciar(ESQUINA);
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn que_dicen_los_de_windows() {
        unsafe { _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        let x = "\u{feff}<toast launch=\"app:abrir?id=3&amp;x=1\" activationType=\"protocol\"><visual><binding template=\"ToastGeneric\"><text>Hola</text><text> Dos\nrenglones </text><text placement=\"attribution\">por correo</text><text></text></binding></visual></toast>";
        assert_eq!(que_dice(x), Some(("Hola".into(), "Dos renglones".into(), "app:abrir?id=3&x=1".into())));
        assert_eq!(que_dice("<toast launch=\"nada\"><visual><binding><text>Sola</text></binding></visual></toast>"), Some(("Sola".into(), String::new(), String::new())));
        assert_eq!((que_dice("<toast><visual/></toast>"), que_dice("cualquier cosa")), (None, None));
    }

    #[test]
    fn el_que_tiene_adelante_no_salta() {
        let a = Aviso { tipo: Tipo::Hilo, quien: "PC".into(), ..Default::default() };
        assert!(lo_esta_viendo(&a, "Casa / PC"));
        assert!(!lo_esta_viendo(&a, "Casa / otro PC") && !lo_esta_viendo(&a, "PC") && !lo_esta_viendo(&a, ""));
        assert!(!lo_esta_viendo(&Aviso { tipo: Tipo::Tocar, ..a }, "Casa / PC"));
    }

    /// De un hilo queda lo último que contestó, y se va cuando uno ya lo miró allá. Lo que pide un agente, aunque sea abrir algo, no se va solo.
    #[test]
    fn lo_que_ya_se_vio_se_va() {
        let hilo = |id: &str, cual: &str, desde| Aviso { id: id.into(), tipo: Tipo::Abrir, destino: t3::enlace(cual), desde, ..Default::default() };
        let hay = [hilo("1", "uno", 100), hilo("2", "uno", 160), hilo("3", "otro", 100), Aviso { id: "4".into(), tipo: Tipo::Abrir, destino: "C:/algo.exe".into(), desde: 1, ..Default::default() }];
        assert_eq!(ya_vistos(&hay, |_| None), ["1"]);
        assert_eq!(ya_vistos(&hay, |d| (d == t3::enlace("otro")).then_some(130)), ["1", "3"]);
        assert_eq!(ya_vistos(&hay, |_| Some(90)), ["1"], "lo miró antes de que contestara");
    }

    #[test]
    fn se_lee_la_casilla() {
        let c = std::env::temp_dir().join(format!("isla-casilla-{}", std::process::id()));
        std::fs::create_dir_all(&c).unwrap();
        std::fs::write(c.join("a.json"), r#"{"texto":"Logueate","quien":"PC","tipo":"pagina","destino":"https://x.test/","creado":"2026-12-28T05:00:00"}"#).unwrap();
        std::fs::write(c.join("b.json"), r#"{"texto":"a medio "#).unwrap();
        std::fs::write(c.join("a.fin"), "listo").unwrap();
        let v = leer_casilla(&c);
        std::fs::remove_dir_all(&c).unwrap();
        assert_eq!(v.len(), 1);
        assert_eq!((v[0].id.as_str(), v[0].texto.as_str(), v[0].tipo, v[0].destino.as_str(), v[0].desde), ("a", "Logueate", Tipo::Pagina, "https://x.test/", fecha::leer("2026-12-28T05:00:00").unwrap()));
    }
}
