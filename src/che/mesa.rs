//! Una charla, del lado que piensa: qué es cada cosa que uno dice, a dónde va, y cómo vuelve hecha frases. Todo pasa en un solo hilo; lo que tarda, tarda en el suyo.
use super::boca::Boca;
use super::cabeza::{Cabeza, Dice};
use super::cable::{Cable, Llega};
use super::charla::Oido;
use super::palabras::*;
use super::puerta::{Puerta, texto};
use super::sabe::{Sabe, cuando, es, reloj};
use super::saludo::Saludo;
use super::*;
use crate::util::hora;
use std::collections::VecDeque;

/// Qué hace la cabeza con lo que uno va diciendo: nada; es una orden suelta; lo está pensando; ya tiene qué decir, o qué hacer; le parece que quedó por la mitad.
#[derive(Clone, Copy, PartialEq)]
pub enum Como {
    Ociosa,
    Facil,
    Piensa,
    Pronta,
    AMitad,
}

/// Algo que se le preguntó, y lo que va contestando.
struct Respuesta {
    n: u32,
    pidio: String,
    /// Lo pidió uno, y no es algo que llegó.
    suyo: bool,
    /// Lo dijo hablando: se le contesta hablando.
    voz: bool,
    /// Lo que se adelantó a pensar no dice ni toca nada hasta saber que uno quería decir eso.
    firme: bool,
    cortada: bool,
    /// Uno ya cortó: que termine igual, y se le avisa cómo salió.
    dejada: bool,
    /// Sólo para que esté al tanto. Lo que diga no se oye.
    callada: bool,
    como: Como,
    junta: String,
    todo: String,
    /// Hasta dónde de lo que dijo ya quedó en el renglón: lo que mostró va en el medio.
    quedo: usize,
    /// Lo que hay que mostrar apenas empiece a contarlo; con la charla cerrada, lo que se le muestra después.
    fotos: Vec<Json>,
    dicho: Option<u32>,
    /// Qué hizo y cómo salió: si se cae en el medio, la que sigue lo tiene que saber.
    hechos: Vec<(String, String)>,
    corriendo: u32,
    /// Lo que corría cuando se la cortó: termina igual, y de cómo salió la cabeza no se entera.
    volaba: Vec<usize>,
    frenada: bool,
    reintento: bool,
    relleno: bool,
    /// Cuándo se calló uno. Desde ahí se cuenta lo que tarda, que es lo que uno espera.
    desde: u64,
    primera: u64,
}

pub struct Dicho {
    pub id: u32,
    pub texto: String,
    pub voz: bool,
    pub pregunta: bool,
    pub callado: bool,
    /// Lo que contesta cuando lo llaman y nada más: con cualquier cosa que uno diga, no va.
    pub saluda: bool,
    cerrado: bool,
}

pub struct Che {
    entra: Sender<Ev>,
    pub(super) avisa: Box<dyn Fn(Json) + Send>,
    pub vive: bool,
    saliendo: Option<u64>,
    llamada: u32,
    cable: Cable,
    hay_cable: bool,
    sabe: Sabe,
    cabeza: Cabeza,
    puerta: Option<Puerta>,
    n: u32,
    va: Option<Respuesta>,
    /// La que espera que la cabeza suelte lo que hacía.
    sigue: Option<Respuesta>,
    /// Desde cuándo la de ahora espera los datos: recién prendido, Che todavía no sabe quién es.
    sin_salir: u64,
    /// Contestó antes de saber si era eso.
    pronta: Option<Respuesta>,
    /// Lo que pidió y quedó por la mitad, porque la frenó o siguió hablando: se le cuenta con lo próximo que diga.
    cortadas: Vec<Respuesta>,
    /// Herramientas que pidió algo que todavía no es firme.
    esperan: Vec<(String, Json, Sender<Json>)>,
    /// Lo que contestaron los hilos, con las fotos que mandaron: se cuenta cuando hay silencio.
    llegaron: VecDeque<(String, Vec<Json>)>,
    pub(super) dichos: Vec<Dicho>,
    // la charla
    pub(super) abierta: bool,
    grande: bool,
    empezo: f64,
    /// Cuándo terminó la última de acá.
    cerro: f64,
    renglones: Vec<(bool, String)>,
    pasada: String,
    arranco: bool,
    contado_voz: Option<bool>,
    corte: String,
    /// El que está listo, y el que le salió: la cabeza se entera con lo próximo que uno diga.
    saludo: Saludo,
    saludo_con: String,
    falta: String,
    permiso: (String, u64),
    pregunto: bool,
    pub(super) ultimo: u64,
    /// Ya terminaron, y ella pidió cortar: desde cuándo. Se corta apenas se oyó lo último.
    pub(super) corta: Option<u64>,
    /// Lo que uno dijo como para irse cuando ella todavía estaba con algo.
    quedaba: String,
    /// Cuándo se le pasó lo último que uno dijo.
    pedido: u64,
    /// Cuándo fue lo último que se dijeron, y cuántas veces ya se fijó si habían terminado.
    hablaron: u64,
    miro: usize,
    // la oreja y la boca
    vez: u32,
    pub(super) oido: Option<Oido>,
    pub(super) boca: Option<Boca>,
    /// Cuándo se calló, porque terminó o porque lo callaron.
    pub(super) callo: u64,
    pub(super) estado: u8,
    pub(super) conto: u64,
}

/// Cuánto vale un sí, cuánto se queda en silencio antes de irse, y cuánto espera otro llamado sin apagarse.
const SI_VALE: u64 = 120_000;
const SILENCIO: u64 = 30 * 60_000;
const OTRO: u64 = 5 * 60_000;
/// En segundos: hasta cuándo un «sí» contesta lo que le había preguntado antes de cerrar.
const EN_PIE: f64 = 600.;
/// Cuánto de lo que ya hablaron se le cuenta a una cabeza nueva.
const DE_ANTES: usize = 3000;
const RELLENO: u64 = 2200;
const SIN_DATOS: u64 = 12_000;
/// Con el micrófono prendido, a cuánto de lo último que se dijeron se fija si ya habían terminado.
const CALLADOS: [u64; 4] = [25_000, 2 * 60_000, 6 * 60_000, 15 * 60_000];
const SE_CALLARON: &str = "(Hace un rato que no se dicen nada, y el micrófono sigue prendido. Si ya habían terminado, `cortar`. Si te pidió que te quedes en línea o le toca a él contestarte, no. En los dos casos, sin decir nada: «·».)";
// Antes de cortar: un respiro después de lo último, a ver qué es si uno está diciendo algo, y lo que se espera a una voz que no llega.
const UN_RATO: u64 = 120;
/// Lo llamaron, saludó y nadie siguió: capaz que no era para él. Es lo que espera en el teléfono.
const NADIE: u64 = 12_000;
const UNA_PALABRA: u64 = 900;
const NO_LLEGA: u64 = 6000;
const SIN_SABER: &str = "sin saber cómo salió";
const VA: [&str; 4] = ["A ver…", "Pará que miro.", "Bancá un segundo.", "Mmm, a ver…"];
const SE_FUE: &str = "\n\n(Cortó al decirlo. Lo que contestes le aparece en un aviso: si no hay nada para avisarle, sólo «·».)";

impl Che {
    pub fn nuevo(entra: Sender<Ev>, avisa: Box<dyn Fn(Json) + Send>) -> Che {
        let puerta = Puerta::abrir(entra.clone()).map_err(|e| anotar(format!("Che no puede abrir su puerta: {e}"))).ok();
        Che {
            cable: Cable::tender(entra.clone()),
            cabeza: Cabeza::nueva(entra.clone(), puerta.as_ref().map_or(String::new(), |p| p.donde.clone())),
            puerta,
            entra,
            avisa,
            vive: true,
            saliendo: None,
            llamada: 0,
            hay_cable: false,
            sabe: Sabe::default(),
            n: 0,
            va: None,
            sigue: None,
            sin_salir: 0,
            pronta: None,
            cortadas: vec![],
            esperan: vec![],
            llegaron: VecDeque::new(),
            dichos: vec![],
            abierta: false,
            grande: true,
            empezo: 0.,
            cerro: 0.,
            renglones: vec![],
            pasada: String::new(),
            arranco: false,
            contado_voz: None,
            corte: String::new(),
            saludo: Saludo::leer(),
            saludo_con: String::new(),
            falta: String::new(),
            permiso: (String::new(), 0),
            pregunto: false,
            ultimo: ahora(),
            corta: None,
            quedaba: String::new(),
            pedido: 0,
            hablaron: ahora(),
            miro: 0,
            vez: 0,
            oido: None,
            boca: None,
            callo: 0,
            estado: 0,
            conto: 0,
        }
    }

    pub fn cada(&self) -> u64 {
        if self.oido.is_some() || self.boca.is_some() { 25 } else if self.abierta || self.va.is_some() { 100 } else { 1000 }
    }

    pub fn atender(&mut self, x: Ev) {
        match x {
            Ev::Orden(o) => self.orden(o),
            Ev::Cable(l) => self.del_cable(l),
            Ev::Cabeza(vez, m) => {
                if let Some(d) = self.cabeza.llego(vez, m) {
                    self.va_diciendo(d);
                }
            }
            Ev::Pide(cual, d, dice) => self.pide_hacer(cual, d, dice),
            Ev::Hecho(n, i, como, falta) => {
                if let Some(f) = falta {
                    self.falta = f;
                }
                if let Some(r) = self.va.iter_mut().chain(&mut self.cortadas).find(|r| r.n == n) {
                    r.hechos[i].1 = como;
                    r.corriendo -= 1;
                }
            }
            Ev::Fotos(n, f) => {
                // Si siguió hablando, igual la pidió. Si ya cortó, la ve cuando vuelve.
                match self.va.iter_mut().chain(&mut self.cortadas).find(|r| r.n == n && !r.frenada) {
                    Some(r) if !self.abierta || r.dejada => r.fotos.extend(f),
                    Some(_) => {
                        if let Some(mut r) = self.va.take_if(|r| r.n == n) {
                            self.asentar(&mut r);
                            self.va = Some(r);
                        }
                        self.muestra(f);
                    }
                    None => {}
                }
            }
            Ev::Cuadro(vez, ya, s) => self.cuadro(vez, ya, s),
            Ev::Sordo(vez, por) => self.sordo(vez, por),
            Ev::Escribe(via, l) => self.escribieron(via, l),
            Ev::Boca(p) => self.de_la_boca(p),
        }
    }

    fn orden(&mut self, o: Orden) {
        self.ultimo = ahora();
        match o {
            Orden::Preparar => {}
            Orden::Llamar { oye, n, che } => {
                self.llamada = n;
                self.abrir();
                self.oir(oye, che);
            }
            Orden::Son(s, ya) => self.prestado(&s, ya),
            Orden::Texto(t) => {
                self.abrir();
                (self.avisa)(cosa! { "que" => "suyo", "t" => t.trim(), "fin" => true });
                self.pedir(t.trim().into(), false, ahora());
            }
            Orden::Oye(si) => {
                if self.abierta {
                    self.oir(si, 0);
                }
            }
            Orden::Grande(si) => {
                self.grande = si;
                if self.abierta {
                    self.contar_que_hay_charla();
                }
            }
            Orden::Calla => self.callar(),
            Orden::Cortar => self.cerrar(),
            Orden::Salir => {
                self.cerrar();
                self.saliendo = Some(ahora() + 20_000);
            }
        }
    }

    // --- el cable ---

    fn del_cable(&mut self, l: Llega) {
        match l {
            Llega::Esta(si) => {
                let estaba = std::mem::replace(&mut self.hay_cable, si);
                if si && self.abierta {
                    self.contar_que_hay_charla();
                }
                if !si && estaba {
                    self.saludo.llega = 0;
                    // Lo que faltaba sonar no va a llegar: se lee.
                    self.dichos.iter_mut().for_each(|d| d.voz = false);
                    if let Some(b) = &self.boca {
                        b.callar();
                    }
                }
            }
            Llega::Sonido(id, son) if id == self.saludo.llega => self.saludo.sumar(&son),
            Llega::Sonido(id, son) => {
                let vale = self.dichos.iter().any(|d| d.id == id && !d.callado);
                if let Some(b) = self.boca.as_ref().filter(|_| vale) {
                    if son.is_empty() { b.entera(id) } else { b.sumar(id, &son) }
                }
            }
            Llega::Cosa(d) => match d.en("que").texto() {
                "datos" => {
                    self.sabe.llego(&d);
                    if d.en("charlas").hay() {
                        self.lo_de_antes(d.en("charlas").lista());
                        (self.avisa)(cosa! { "que" => "antes", "charlas" => d.en("charlas").clone() });
                    }
                    if let Some(p) = &self.puerta {
                        *p.tiene.lock().unwrap() = self.sabe.herramientas.clone();
                    }
                    self.cabeza.preparar(&self.sabe.guion);
                    if std::mem::take(&mut self.sin_salir) > 0 {
                        match self.va.take() {
                            Some(r) if !r.cortada => self.largar(r),
                            r => {
                                self.va = r;
                                self.termino(None);
                            }
                        }
                    }
                    self.al_tanto();
                }
                "contesto" => {
                    self.cable.mandar(&cosa! { "que" => "recibi", "n" => d.en("n").clone() });
                    let (quien, t, fotos) = (d.en("quien").texto(), corto(d.en("texto").texto(), 2500), d.en("fotos").lista().to_vec());
                    if !self.abierta {
                        let t = if t.is_empty() && fotos.is_empty() { "No le llegó: T3 no lo tomó.".to_string() } else { t };
                        (self.avisa)(cosa! { "que" => "despues", "quien" => quien, "t" => t, "hilo" => d.en("hilo").clone(), "fotos" => fotos });
                    } else if t.is_empty() && fotos.is_empty() {
                        self.llegaron.push_back((format!("(Lo de {quien} no salió: T3 no lo tomó. Decíselo.)"), vec![]));
                    } else {
                        let pies: Vec<&str> = fotos.iter().map(|f| f.en("pie").texto()).filter(|p| !p.is_empty()).collect();
                        let ve = match fotos.len() {
                            0 => String::new(),
                            1 => " Mandó una foto, que él ya está viendo".to_string(),
                            n => format!(" Mandó {n} fotos, que él ya está viendo"),
                        };
                        let ve = if pies.is_empty() { ve } else { format!("{ve}: {}", pies.join("; ")) };
                        self.llegaron.push_back((format!("(Contestó {quien}: «{t}».{ve}{} Contáselo en una frase, con su nombre adelante.)", if ve.is_empty() { "" } else { "." }), fotos));
                    }
                }
                "sinvoz" => {
                    let id = d.en("id").num().unwrap_or(0.) as u32;
                    if id == self.saludo.llega {
                        self.saludo.llega = 0;
                    }
                    if let Some(x) = self.dichos.iter_mut().find(|x| x.id == id) {
                        x.voz = false;
                    }
                    if let Some(b) = &self.boca {
                        b.entera(id);
                    }
                    self.mostrar(id);
                }
                _ => {}
            },
        }
    }

    // --- abrir y cerrar ---

    fn abrir(&mut self) {
        if self.abierta {
            return;
        }
        (self.abierta, self.arranco, self.contado_voz) = (true, false, None);
        (self.corta, self.hablaron, self.miro) = (None, ahora(), 0);
        self.quedaba.clear();
        self.saludo.probo = false;
        self.saludo_con.clear();
        if hora() - self.cerro > EN_PIE {
            self.pregunto = false;
            self.falta.clear();
        }
        if self.renglones.is_empty() {
            self.empezo = hora();
        }
        self.dichos.clear();
        // Volvió antes de que terminara de contestarle: lo ve ahí mismo.
        for r in [&mut self.va, &mut self.sigue].into_iter().flatten() {
            r.dejada = false;
        }
        if let Some(t) = self.va.as_ref().map(|r| r.todo.clone()).filter(|t| !t.is_empty()) {
            let d = self.abrir_dicho(false);
            self.decir_en(d, &t);
            self.va.as_mut().unwrap().dicho = Some(d);
        }
        if let Some(mut r) = self.va.take_if(|r| !r.fotos.is_empty()) {
            self.asentar(&mut r);
            let f = std::mem::take(&mut r.fotos);
            self.va = Some(r);
            self.muestra(f);
        }
        self.grande = true;
        self.contar_que_hay_charla();
        self.cabeza.preparar(&self.sabe.guion);
        self.al_tanto();
    }

    /// Quien muestra las cartas le deja el lugar mientras está adelante.
    fn contar_que_hay_charla(&mut self) {
        self.cable.mandar(&cosa! { "que" => "charla", "si" => true, "grande" => self.grande });
    }

    /// Lo que hablaron acá: si la cabeza es otra, o se reinició la PC, tiene que seguir de ahí.
    fn lo_de_antes(&mut self, charlas: &[Json]) {
        let t = |c: &Json| c.en("t").num().unwrap_or(0.);
        let son: Vec<&Json> = charlas.iter().filter(|c| !c.en("cuerpo").texto().is_empty()).collect();
        let Some(u) = son.last() else { return };
        self.cerro = self.cerro.max(t(u));
        let todo = son.iter().map(|c| c.en("texto").texto()).collect::<Vec<_>>().join("\n");
        let desde = todo.char_indices().rev().nth(DE_ANTES).map_or(0, |(i, _)| todo[i..].find('\n').map_or(i, |k| i + k + 1));
        self.pasada = format!("[lo último que hablaron acá · {}]\n{}", cuando(t(u)), &todo[desde..]);
    }

    /// Que lo sepa antes de que uno diga nada: de paso la línea queda abierta, y lo primero sale rápido.
    fn al_tanto(&mut self) {
        if self.abierta && !self.arranco && self.va.is_none() && self.sigue.is_none() && !self.sabe.guion.is_empty() {
            let mut r = self.nueva("(Todavía no dijo nada. Contestá sólo «·».)".into(), false, false);
            (r.callada, r.firme) = (true, true);
            self.largar(r);
        }
    }

    /// `llamo`: a qué hora terminó de decir «che», si lo llamó así.
    fn oir(&mut self, si: bool, llamo: u64) {
        if si == self.oido.is_some() {
            return;
        }
        if si {
            (self.hablaron, self.miro) = (ahora(), 0);
            self.vez += 1;
            self.boca.get_or_insert_with(|| Boca::abrir(self.entra.clone()));
            self.oido = Some(Oido::abrir(self.vez, &self.sabe.nombres, self.entra.clone(), llamo));
        } else if let Some(o) = self.oido.take()
            && !o.dice.is_empty()
            && !self.sonando()
        {
            self.pedir(o.dice.clone(), true, o.pieza.ultima_voz);
        }
        (self.avisa)(cosa! { "que" => "oye", "si" => self.oido.is_some() });
    }

    pub(super) fn cerrar(&mut self) {
        if !self.abierta {
            return;
        }
        // Lo que ya dijo y no llegó a salir, sale: deja el encargo y se va.
        let queda = self.oido.take().filter(|_| !self.sonando()).map_or(String::new(), |o| o.dice.clone());
        self.arrepentir();
        self.no_saludar();
        if self.solo_saludo() {
            self.pregunto = false; // el saludo no le deja nada por contestar
        }
        self.callar_voz();
        (self.abierta, self.boca, self.estado, self.ultimo, self.cerro) = (false, None, 0, ahora(), hora());
        self.llegaron.clear();
        if !queda.is_empty() && !llama(&queda) && !chau(&queda) && !frena(&queda) && (self.le_toca() || !acusa(&queda)) {
            self.dio_su_si(&queda);
            self.renglones.push((true, queda.clone()));
            let mut r = self.nueva(queda + SE_FUE, true, false);
            (r.firme, r.dejada) = (true, true);
            self.preguntar(r);
        }
        for r in [&mut self.va, &mut self.sigue].into_iter().flatten() {
            r.dejada = r.firme && r.suyo;
        }
        self.cable.mandar(&cosa! { "que" => "charla", "si" => false });
        (self.avisa)(cosa! { "que" => "cerro", "n" => self.llamada });
        self.ya_esta();
    }

    /// Cuando no queda nada pendiente, la charla va a su hilo de T3: ahí están todas.
    fn ya_esta(&mut self) {
        if self.abierta || self.va.as_ref().is_some_and(|r| r.dejada) || self.sigue.is_some() || self.renglones.is_empty() {
            return;
        }
        let son = std::mem::take(&mut self.renglones);
        if son.iter().any(|(suyo, t)| *suyo && !llama(t)) {
            let t = son.into_iter().map(|(suyo, t)| if suyo { format!("—{t}") } else { format!("**Che:** {t}") }).collect::<Vec<_>>().join("\n");
            self.cable.encargar("dejar", cosa! { "hilo" => self.sabe.hilo.as_str(), "texto" => format!("📞 {}\n\n{t}\n\n(Lo que hablaron recién por la compu. Ya está contestado: respondé sólo «·».)", reloj(self.empezo)) });
            self.pasada = format!("[lo último que hablaron acá · {}]\n{t}", reloj(self.empezo));
        }
    }

    pub fn latir(&mut self) {
        let ya = ahora();
        if let Some(d) = self.cabeza.latir(self.va.as_ref().is_some_and(|r| r.corriendo > 0)) {
            self.va_diciendo(d);
        }
        if self.sin_salir > 0 && ya > self.sin_salir + SIN_DATOS {
            self.sin_salir = 0;
            self.termino(Some("no llegaron sus datos".into()));
        }
        if self.abierta {
            self.latir_charla();
        }
        if let Some(r) = &mut self.va
            && (r.firme && r.suyo && r.voz && !r.cortada && !r.relleno && r.todo.is_empty() && !llama(&r.pidio) && ya > r.desde + RELLENO && ya > self.pedido + 300)
        {
            r.relleno = true;
            let d = self.abrir_dicho(true);
            self.decir_en(d, VA[ya as usize % VA.len()]);
            self.cerrar_dicho(Some(d));
        }
        let habla = self.oido.as_ref().is_some_and(|o| !o.dice.is_empty() || o.pieza.hay_voz || o.llamo > 0);
        if self.abierta && self.va.is_none() && self.sigue.is_none() && self.pronta.is_none() && !habla && !self.sonando() && ya > self.ultimo + 800 && let Some((t, fotos)) = self.llegaron.pop_front() {
            let voz = self.boca.is_some() && self.contado_voz == Some(true);
            let mut r = self.nueva(t, false, voz);
            (r.firme, r.fotos) = (true, fotos);
            self.preguntar(r);
        }
        if !self.abierta && self.hay_cable && self.saliendo.is_none() && self.va.is_none() && self.sigue.is_none() && !self.sabe.guion.is_empty() && !self.saludo.hay() && self.saludo.llega == 0 && !std::mem::replace(&mut self.saludo.probo, true) {
            let mut r = self.nueva(self.saludo.pide(), false, false);
            (r.callada, r.firme, self.saludo.piensa) = (true, true, r.n);
            self.preguntar(r);
        }
        if self.va.is_some() || self.sonando() || habla {
            self.ultimo = ya;
        }
        self.ver_si_corta();
        if self.abierta && ya.saturating_sub(self.ultimo) > SILENCIO {
            self.cerrar();
        }
        let pendiente = self.va.is_some() || self.sigue.is_some();
        if !self.abierta && (ya.saturating_sub(self.ultimo) > OTRO && !pendiente || self.saliendo.is_some_and(|t| !pendiente || ya > t)) {
            self.vive = false;
            self.cabeza.apagar();
            std::thread::sleep(Duration::from_millis(120)); // que salga lo último que se le mandó
            self.cable.soltar();
            (self.avisa)(cosa! { "que" => "salio" });
        }
    }

    // --- cortar ella ---

    /// Con esto en su guión, si terminaron o no lo decide ella.
    pub(super) fn puede_cortar(&self) -> bool {
        self.hay_cable && self.sabe.herramientas.iter().any(|h| h.en("name").texto() == "cortar")
    }
    pub(super) fn espera_que_conteste(&self) -> bool {
        self.sabe.espera_que_conteste()
    }
    pub(super) fn trabaja(&self) -> bool {
        [&self.va, &self.sigue].into_iter().flatten().any(|r| r.firme && r.suyo && !r.cortada)
    }
    /// Ella cortaba, y uno siguió hablando o la tiene abierta para escribirle.
    pub(super) fn no_corta(&mut self) {
        if self.corta.take().is_some() {
            self.corte = "No se cortó: siguió.".into();
        }
    }
    fn ver_si_corta(&mut self) {
        let Some(o) = self.oido.as_ref().filter(|_| self.abierta) else { return self.no_corta() };
        let (ya, hay_voz, dice) = (ahora(), o.pieza.hay_voz, o.dice.clone());
        if self.sonando() || !dice.is_empty() || self.va.as_ref().is_some_and(|r| !r.callada) {
            (self.hablaron, self.miro) = (ya, 0);
        }
        let quieta = self.va.is_none() && self.sigue.is_none() && self.pronta.is_none();
        let Some(desde) = self.corta else {
            if quieta && self.solo_saludo() && ya > self.hablaron + NADIE {
                anotar("Che cortó: lo llamaron y nadie siguió");
                return self.cerrar();
            }
            if quieta && self.llegaron.is_empty() && CALLADOS.get(self.miro).is_some_and(|n| ya > self.hablaron + n) {
                self.miro += 1;
                if self.puede_cortar() {
                    let mut r = self.nueva(SE_CALLARON.into(), false, false);
                    (r.callada, r.firme) = (true, true);
                    self.preguntar(r);
                }
            }
            return;
        };
        if !dice.is_empty() && !despide(&dice) {
            return self.no_corta();
        }
        let viene = ya < desde + NO_LLEGA && self.dichos.iter().any(|d| d.voz && !d.callado);
        if quieta && !self.sonando() && !viene && ya > self.hablaron.max(desde) + if hay_voz { UNA_PALABRA } else { UN_RATO } {
            anotar("Che cortó: ya habían terminado");
            self.cerrar();
        }
    }

    /// Uno le pidió algo y todavía no dijo nada.
    pub(super) fn pensando(&self) -> bool {
        [&self.va, &self.sigue].into_iter().flatten().any(|r| r.suyo && !r.cortada && !r.dejada && (r.firme || r.como == Como::Piensa))
    }

    // --- lo que dice uno ---

    /// Lo dijo o lo escribió, y ya terminó. `desde`: cuándo se calló.
    pub(super) fn pedir(&mut self, t: String, voz: bool, desde: u64) {
        if t.is_empty() {
            return;
        }
        let preguntaba = self.le_toca();
        self.pregunto = false;
        self.dio_su_si(&t);
        self.pedido = ahora();
        let (decide, trabaja) = (voz && self.puede_cortar() && despide(&t), self.trabaja());
        self.quedaba.clear();
        if decide && self.corta.is_some() {
            return self.renglones.push((true, t)); // se están despidiendo los dos
        }
        if chau(&t) && (!decide || trabaja) {
            self.renglones.push((true, t));
            return self.cerrar(); // si estaba con algo, lo termina y le avisa
        }
        if frena(&t) {
            self.arrepentir();
            return self.callar();
        }
        if decide && trabaja && !preguntaba {
            self.quedaba = t; // lo sabe apenas termine
            return self.arrepentir();
        }
        if !decide && !preguntaba && (acusa(&t) && !llama(&t) || murmura(&t) && trabaja) {
            return self.arrepentir(); // un «dale» suelto no pide nada, y un «capaz» o un «disculpá» no le cortan lo que está haciendo
        }
        self.renglones.push((true, t.clone()));
        if let Some(mut r) = self.pronta.take_if(|r| igual(&r.pidio, &t)) {
            (r.firme, r.desde) = (true, desde);
            return self.contesto(r, None);
        }
        if let Some(r) = self.va.as_mut().filter(|r| !r.firme && !r.cortada && igual(&r.pidio, &t)) {
            (r.firme, r.desde) = (true, desde);
            for (cual, d, dice) in std::mem::take(&mut self.esperan) {
                self.hacer(cual, d, dice);
            }
            return self.soltar(false);
        }
        self.arrepentir();
        if llama(&t) && !preguntaba && !trabaja && self.renglones.len() == 1 && let Some((t, son)) = self.saludo.usar() {
            return self.saludar(t, &son, voz, desde);
        }
        let mut r = self.nueva(t, true, voz);
        (r.firme, r.desde) = (true, desde);
        self.preguntar(r);
    }
    /// Le preguntó algo, o algo espera su sí: hasta una palabra suelta contesta.
    pub(super) fn le_toca(&self) -> bool {
        self.pregunto || !self.falta.is_empty() || self.sabe.espera_que_conteste()
    }
    /// Todavía no se dijeron nada.
    pub(super) fn recien(&self) -> bool {
        self.renglones.is_empty()
    }
    pub(super) fn hay_saludo(&self) -> bool {
        self.saludo.hay() && self.recien()
    }
    /// Lo llamaron, saludó, y ahí quedó.
    fn solo_saludo(&self) -> bool {
        self.dichos.last().is_some_and(|d| d.saluda) && self.renglones.iter().all(|(suyo, t)| !suyo || llama(t))
    }
    /// Lo llamó y nada más: sale lo que tenía guardado.
    fn saludar(&mut self, t: String, son: &[u8], voz: bool, desde: u64) {
        anotar(format!("Che contestó con lo que tenía listo, a {} ms", ahora().saturating_sub(desde)));
        let id = self.otro_dicho(voz); // el sonido ya está acá: no hace falta el cable
        if let Some(d) = self.dichos.last_mut() {
            (d.texto, d.saluda, d.cerrado, d.pregunta) = (t.clone(), true, true, t.ends_with('?'));
            self.pregunto = d.pregunta;
            if d.voz && let Some(b) = &self.boca {
                b.sumar(id, son);
                b.entera(id);
            }
        }
        self.mostrar(id);
        self.renglones.push((false, t.clone()));
        self.saludo_con = t;
    }

    /// Si algo esperaba su sí y lo dio, vale para eso, una vez y por un rato.
    fn dio_su_si(&mut self, t: &str) {
        let f = std::mem::take(&mut self.falta);
        if !f.is_empty() && afirma(t) {
            self.permiso = (f, ahora() + SI_VALE);
        }
    }

    /// Se calló un instante: si era eso, ya va pensando.
    pub(super) fn adelantar(&mut self, t: String) {
        if !matches!(self.como(&t), Como::Ociosa) || self.va.as_ref().is_some_and(|r| r.firme && !r.callada && !r.cortada) {
            return; // ya está en eso, o es una orden suelta, o está con otra cosa: eso no se corta por las dudas
        }
        if !self.le_toca() && acusa(&t) && !llama(&t) && !(self.puede_cortar() && despide(&t)) {
            return;
        }
        self.arrepentir();
        let r = self.nueva(t, true, true);
        self.preguntar(r);
    }

    /// Qué hace la cabeza con eso que va diciendo.
    pub(super) fn como(&self, t: &str) -> Como {
        if frena(t) || chau(t) && !self.puede_cortar() {
            return Como::Facil;
        }
        [&self.pronta, &self.sigue, &self.va].into_iter().flatten().find(|r| !r.firme && !r.cortada && igual(&r.pidio, t)).map_or(Como::Ociosa, |r| r.como)
    }

    /// Seguía hablando: lo que se adelantó a pensar no va.
    pub(super) fn arrepentir(&mut self) {
        if let Some(r) = self.pronta.take()
            && r.como != Como::AMitad
        {
            self.corte = "Eso último que contestaste no se oyó: siguió hablando.".into();
        }
        self.sigue.take_if(|r| !r.firme);
        if self.va.as_ref().is_some_and(|r| !r.firme) {
            self.cortar(false);
        }
        for (_, _, dice) in self.esperan.drain(..) {
            _ = dice.send(texto("Siguió hablando y esto no se hizo: esperá lo que te diga.", true));
        }
    }

    /// Que se calle y que pare.
    fn callar(&mut self) {
        self.callar_voz();
        if let Some(mut r) = self.sigue.take() {
            r.frenada = true;
            self.a_medias(r);
        }
        if let Some(r) = self.va.as_mut().filter(|r| !r.cortada && !r.dejada) {
            let t = std::mem::take(&mut r.todo).split_off(std::mem::take(&mut r.quedo));
            if !t.is_empty() {
                self.renglones.push((false, format!("{} (lo cortó)", t.trim())));
            }
            if !r.suyo {
                self.corte = "Te dijo que pares.".into();
            }
            self.cortar(true);
        }
    }

    fn cortar(&mut self, frenada: bool) {
        let Some(r) = self.va.as_mut().filter(|r| !r.cortada) else { return };
        (r.cortada, r.frenada) = (true, frenada);
        r.volaba = (0..r.hechos.len()).filter(|&i| r.hechos[i].1 == SIN_SABER).collect();
        self.cabeza.cortar();
    }
    fn a_medias(&mut self, r: Respuesta) {
        if r.firme && r.suyo && !r.callada && !llama(&r.pidio) {
            self.cortadas.push(r);
        }
    }

    pub(super) fn callar_voz(&mut self) {
        if self.sonando() {
            self.callo = ahora();
        }
        if let Some(b) = &self.boca {
            b.callar();
        }
        for d in self.dichos.iter_mut().filter(|d| d.voz && !d.callado) {
            d.callado = true;
            if !d.cerrado {
                self.cable.mandar(&cosa! { "que" => "calla", "id" => d.id });
            }
        }
    }

    /// Lo estaba por saludar y dijo qué quiere: el saludo no va.
    pub(super) fn no_saludar(&mut self) {
        let saluda = |r: &Respuesta| r.firme && r.suyo && !r.cortada && llama(&r.pidio);
        self.sigue.take_if(|r| saluda(r));
        if self.va.as_ref().is_some_and(saluda) {
            self.cortar(false);
        }
        if self.dichos.iter().any(|d| d.saluda && d.voz && !d.callado) {
            self.callar_voz();
        }
    }

    /// Le habló encima. `oyo`: cuánto de lo que decía llegó a oírse.
    pub(super) fn interrumpieron(&mut self, id: u32, oyo: &str) {
        self.callar_voz();
        if let Some(r) = self.sigue.take() {
            self.a_medias(r);
        }
        self.cortar(false);
        let (t, saluda) = self.dichos.iter().find(|d| d.id == id).map_or(("", false), |d| (&d.texto, d.saluda));
        if saluda || oyo.len() + 12 >= t.len() {
            return; // le faltaba nada, o era el saludo
        }
        let ultimas: Vec<&str> = oyo.split(' ').rev().take(6).collect();
        self.corte = if oyo.is_empty() { "Te cortó antes de que se oyera tu respuesta.".into() } else { format!("Te cortó cuando ibas por «…{}».", ultimas.into_iter().rev().collect::<Vec<_>>().join(" ")) };
        let nota = format!("{oyo}… (lo cortó)");
        match self.renglones.last_mut() {
            Some((false, u)) if !u.starts_with("![") => *u = nota,
            _ => self.renglones.push((false, nota)),
        }
    }

    // --- preguntarle a la cabeza ---

    fn nueva(&mut self, pidio: String, suyo: bool, voz: bool) -> Respuesta {
        self.n += 1;
        Respuesta { n: self.n, pidio, suyo, voz, firme: false, cortada: false, dejada: false, callada: false, como: Como::Piensa, junta: String::new(), todo: String::new(), quedo: 0, fotos: vec![], dicho: None, hechos: vec![], corriendo: 0, volaba: vec![], frenada: false, reintento: false, relleno: false, desde: ahora(), primera: 0 }
    }

    /// De a una: si estaba con otra cosa, ésa se corta, salvo que sea algo que uno dejó encargado.
    fn preguntar(&mut self, mut r: Respuesta) {
        let Some(v) = &self.va else { return self.largar(r) };
        if !v.dejada && !(v.callada && !v.junta.is_empty()) {
            self.cortar(false);
        }
        if let Some(antes) = self.sigue.take()
            && antes.firme
            && antes.suyo
        {
            r.pidio = format!("{}\n{}", antes.pidio, r.pidio); // esperaba turno y dijo algo más: van juntas
        }
        self.sigue = Some(r);
    }

    fn largar(&mut self, r: Respuesta) {
        if self.sabe.guion.is_empty() && !r.reintento {
            (self.va, self.sin_salir) = (Some(r), ahora());
            return;
        }
        self.cabeza.preparar(&self.sabe.guion);
        let mut t = String::new();
        if !std::mem::replace(&mut self.cabeza.sabe, true) {
            let mano = [self.sabe.todo(), std::mem::take(&mut self.pasada), self.hablado()].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join("\n\n");
            if !mano.is_empty() {
                t = format!("(Esto es lo que tenés a mano.\n\n{mano})\n\n");
            }
        }
        let n = self.notas(&r);
        t += &if r.callada { format!("({n} {}", &r.pidio[1..]) } else if n.is_empty() { r.pidio.clone() } else { format!("{}\n\n({n})", r.pidio) };
        self.va = Some(r);
        if !self.cabeza.mandar(&t) {
            self.termino(Some("no está".into()));
        }
    }

    /// Si la cabeza es otra en medio de la charla, de qué venían hablando.
    fn hablado(&self) -> String {
        let r: Vec<String> = self.renglones.iter().rev().skip(1).take(12).rev().map(|(suyo, t)| format!("{} {t}", if *suyo { "—" } else { "Vos:" })).collect();
        if r.is_empty() { String::new() } else { format!("[lo que venían hablando]\n{}", r.join("\n")) }
    }

    /// Lo que pasó o cambió sin ella.
    fn notas(&mut self, de: &Respuesta) -> String {
        let mut n = vec![];
        if !std::mem::replace(&mut self.arranco, true) {
            let como = if self.cerro > 0. { format!("Volvió a abrir la charla: ahí ve lo último que se dijeron, de {}, y sigue desde eso.", cuando(self.cerro)) } else { "Arranca una charla.".into() };
            n.push(format!("{como} {} Te llama desde la compu, no desde el teléfono: acá no tenés `celu`, `pantalla` ni `pasar`, y lo que haya que hacer en el teléfono va como `recado` a «Che».", es()));
        }
        // En todas, y no sólo cuando cambia: lo que oyó el dictado puede tener palabras de otra cosa, y lo que escribió a mano no.
        if de.suyo && !de.callada {
            n.push(if de.voz { "Te lo dijo hablando: lo escribió el dictado." } else { "Te lo escribió a mano." }.into());
            self.contado_voz = Some(de.voz);
        }
        if !de.callada && !self.saludo_con.is_empty() {
            n.push(format!("Te llamó, y le salió lo que tenías guardado: «{}».", std::mem::take(&mut self.saludo_con)));
        }
        if !self.corte.is_empty() {
            n.push(std::mem::take(&mut self.corte));
        }
        for r in self.cortadas.drain(if de.callada { 0..0 } else { 0..self.cortadas.len() }) {
            let mut t = if r.frenada { format!("Te frenó cuando estabas con «{}».", r.pidio) } else { format!("Siguió hablando cuando todavía estabas con «{}», y se cortó ahí. Si era para hacer y no lo cambió, hacelo también; si ya se lo habías contestado, dejalo.", r.pidio) };
            if !r.volaba.is_empty() {
                t += " Esto ya había salido: no lo repitas, ni aunque falte el resultado, y averiguá cómo quedó.";
                r.volaba.iter().map(|&i| &r.hechos[i]).for_each(|(q, c)| t += &format!("\n{} → {}", corto(q, 300), corto(c, 300)));
            }
            n.push(t);
        }
        let c = self.sabe.cambios();
        if !c.is_empty() {
            n.push(format!("Datos nuevos:\n{c}"));
        }
        n.join("\n\n")
    }

    // --- lo que contesta ---

    fn va_diciendo(&mut self, d: Dice) {
        let Some(r) = &mut self.va else { return };
        match d {
            Dice::Trozo(x) => {
                if r.primera == 0 {
                    r.primera = ahora();
                }
                r.junta += &x;
                if r.como == Como::Piensa && frase(&r.junta, 5).is_some_and(|i| se_dice(&r.junta[..i])) {
                    r.como = Como::Pronta;
                }
                self.soltar(false);
            }
            Dice::Usa => {
                r.como = Como::Pronta;
                self.soltar(true);
                // Lo de después es otra cosa que dice.
                let d = self.va.as_mut().filter(|r| r.firme).and_then(|r| r.dicho.take());
                self.cerrar_dicho(d);
            }
            Dice::Hasta => {
                if !r.junta.is_empty() || r.dicho.is_some() {
                    r.junta.push('\n');
                    self.soltar(false);
                }
            }
            Dice::Fin(mal) => self.termino(mal),
        }
    }

    /// Se corta en frases, y cada una va a la voz apenas está entera.
    fn soltar(&mut self, entero: bool) {
        let Some(mut r) = self.va.take() else { return };
        self.soltar_de(&mut r, entero);
        self.va = Some(r);
    }
    fn soltar_de(&mut self, r: &mut Respuesta, entero: bool) {
        if !r.firme || r.cortada || r.callada {
            return;
        }
        while let Some(i) = frase(&r.junta, if r.dicho.is_some() { 45 } else { 5 }) {
            let resto = r.junta[i..].trim_start_matches(' ').to_string();
            let f = std::mem::replace(&mut r.junta, resto);
            self.sumar(r, &f[..i]);
        }
        if entero {
            let f = std::mem::take(&mut r.junta);
            self.sumar(r, &f);
        }
    }
    fn sumar(&mut self, r: &mut Respuesta, f: &str) {
        if !se_dice(f) {
            return; // «·»: nada para decir. «…»: uno no terminó de hablar
        }
        if r.todo.is_empty() && r.suyo {
            anotar(format!("Che contestó a {} ms, y la primera palabra a {}", ahora().saturating_sub(r.desde), r.primera.saturating_sub(r.desde)));
        }
        r.todo += f.trim();
        r.todo.push(' ');
        if !self.abierta || r.dejada {
            return;
        }
        let d = *r.dicho.get_or_insert_with(|| self.abrir_dicho(r.voz));
        if let Some(d) = self.dichos.iter_mut().find(|x| x.id == d) {
            d.saluda = r.suyo && llama(&r.pidio);
        }
        self.decir_en(d, f);
        if !r.fotos.is_empty() {
            self.muestra(std::mem::take(&mut r.fotos));
        }
    }
    /// Lo que ya dijo pasa a los renglones: lo que viene ahora va después de eso.
    fn asentar(&mut self, r: &mut Respuesta) {
        let t = r.todo[r.quedo..].trim();
        if !t.is_empty() {
            self.renglones.push((false, t.into()));
            r.quedo = r.todo.len();
        }
    }
    /// Lo que se ve, y no se dice. En los renglones queda como lo entiende cualquiera que los lea: «![qué es](su archivo)».
    fn muestra(&mut self, fotos: Vec<Json>) {
        if fotos.is_empty() {
            return;
        }
        self.anotar_fotos(&fotos);
        self.n += 1;
        (self.avisa)(cosa! { "que" => "muestra", "id" => self.n, "fotos" => fotos });
    }
    fn anotar_fotos(&mut self, fotos: &[Json]) {
        let pie = |f: &Json| f.en("pie").texto().replace('[', "(").replace(']', ")").split_whitespace().collect::<Vec<_>>().join(" ");
        self.renglones.push((false, fotos.iter().map(|f| format!("![{}]({})", pie(f), f.en("ruta").texto())).collect::<Vec<_>>().join(" ")));
    }

    fn abrir_dicho(&mut self, voz: bool) -> u32 {
        self.otro_dicho(voz && self.hay_cable)
    }
    fn otro_dicho(&mut self, voz: bool) -> u32 {
        self.n += 1;
        let voz = voz && self.boca.is_some();
        if let Some(b) = self.boca.as_ref().filter(|_| voz) {
            b.lugar(self.n);
        }
        self.dichos.push(Dicho { id: self.n, texto: String::new(), voz, pregunta: false, callado: false, saluda: false, cerrado: false });
        self.n
    }
    fn decir_en(&mut self, id: u32, f: &str) {
        let Some(d) = self.dichos.iter_mut().find(|d| d.id == id) else { return };
        let va = limpio(f);
        if !d.texto.is_empty() {
            d.texto.push(' ');
        }
        d.texto += &va;
        if d.voz {
            self.cable.mandar(&cosa! { "que" => "di", "id" => id, "voz" => "", "texto" => va + " " });
        }
        self.mostrar(id);
    }
    fn cerrar_dicho(&mut self, id: Option<u32>) {
        if let Some(d) = self.dichos.iter_mut().find(|d| Some(d.id) == id) {
            d.cerrado = true;
            if d.voz {
                self.cable.mandar(&cosa! { "que" => "dicho", "id" => d.id });
            }
        }
    }
    /// Algo que ya está escrito.
    pub(super) fn decir(&mut self, t: &str, voz: bool) {
        self.renglones.push((false, t.into()));
        let d = self.abrir_dicho(voz);
        self.decir_en(d, t);
        self.cerrar_dicho(Some(d));
    }
    /// Lo que dice, y hasta dónde se oyó.
    pub(super) fn mostrar(&self, id: u32) {
        if let Some(d) = self.dichos.iter().find(|d| d.id == id && !d.callado) {
            let largo = d.texto.chars().count();
            let van = if d.voz { self.boca.as_ref().and_then(|b| b.cuanto(id)).map_or(0, |c| oidas(largo, c)) } else { largo };
            (self.avisa)(cosa! { "que" => "che", "id" => id, "t" => d.texto.as_str(), "van" => van });
        }
    }

    /// Soltó lo que hacía.
    fn termino(&mut self, mal: Option<String>) {
        if let Some(r) = self.va.take() {
            if r.callada || r.cortada {
                if let Some(por) = mal {
                    anotar(format!("la cabeza de Che falló: {}", corto(&por, 160)));
                } else if r.n == self.saludo.piensa && !r.cortada {
                    self.n += 1;
                    if let Some(t) = self.saludo.penso(&r.junta, self.n) {
                        self.cable.mandar(&cosa! { "que" => "di", "id" => self.n, "voz" => "", "texto" => t });
                        self.cable.mandar(&cosa! { "que" => "dicho", "id" => self.n });
                    }
                }
                self.a_medias(r);
            } else if r.firme {
                self.contesto(r, mal);
            } else if mal.is_none() {
                let mut r = r;
                r.como = if r.todo.is_empty() && !se_dice(&r.junta) && r.junta.contains('…') { Como::AMitad } else { Como::Pronta };
                self.pronta = Some(r);
            }
        }
        if self.va.is_none() && let Some(r) = self.sigue.take() {
            self.largar(r);
        }
        self.ya_esta();
    }

    fn contesto(&mut self, mut r: Respuesta, mal: Option<String>) {
        self.soltar_de(&mut r, true);
        self.cerrar_dicho(r.dicho);
        if self.abierta && !r.dejada {
            self.muestra(std::mem::take(&mut r.fotos)); // no dijo nada, y había algo para mostrarle
        }
        let (dijo, resto) = (r.todo.trim().to_string(), r.todo[r.quedo..].trim().to_string());
        if let Some(por) = mal {
            anotar(format!("la cabeza de Che falló: {}", corto(&por, 160)));
            if r.suyo && r.voz && self.abierta && !r.dejada && despide(&r.pidio) {
                self.corta = Some(ahora()); // se estaba yendo, y no hay a quién preguntarle
                return;
            }
            if r.suyo && !r.reintento {
                // Se cayó sola: una vez más, sabiendo lo que ya hizo y lo que ya dijo.
                let hizo: Vec<String> = r.hechos.iter().map(|(q, c)| format!("{q} → {c}")).collect();
                let mut t = r.pidio.clone();
                if !hizo.is_empty() {
                    t += &format!("\n\n(Ya se intentó lo siguiente. No lo repitas, ni siquiera si falta el resultado: averiguá cómo quedó.\n{})", hizo.join("\n"));
                }
                if !dijo.is_empty() {
                    t += &format!("\n\n(Se te cortó cuando ya le habías dicho: «{dijo}». Seguí desde ahí, sin repetirlo.)");
                    if !resto.is_empty() {
                        self.renglones.push((false, resto));
                    }
                }
                let mut otra = self.nueva(t, true, r.voz);
                (otra.firme, otra.reintento, otra.dejada) = (true, true, r.dejada);
                return self.preguntar(otra);
            }
            let t = "Se me cortó la cabeza. Probá de nuevo en un toque.";
            return if self.abierta { self.decir(t, r.voz) } else { self.despues(t, vec![]) };
        }
        if r.dejada && (!dijo.is_empty() || !r.fotos.is_empty()) {
            let fotos = std::mem::take(&mut r.fotos);
            self.despues(&limpio(&dijo), fotos.clone());
            if !fotos.is_empty() {
                self.anotar_fotos(&fotos);
            }
        }
        if !resto.is_empty() {
            self.renglones.push((false, resto));
        }
        if let Some(d) = self.dichos.last_mut() {
            d.pregunta = d.texto.ends_with('?');
            self.pregunto = d.pregunta;
        }
        let queda = std::mem::take(&mut self.quedaba);
        if !self.abierta || r.dejada || self.corta.is_some() || self.pregunto {
            return;
        }
        if r.suyo && r.voz && chau(&r.pidio) {
            self.corta = Some(ahora()); // dijo «chau», y ella ni cortó ni le preguntó nada
        } else if !queda.is_empty() {
            self.renglones.push((true, queda.clone()));
            let mut r = self.nueva(queda, true, true);
            (r.firme, r.desde) = (true, ahora());
            self.preguntar(r);
        }
    }
    /// Uno ya había cortado: le queda en un aviso.
    fn despues(&self, t: &str, fotos: Vec<Json>) {
        (self.avisa)(cosa! { "que" => "despues", "quien" => "Che", "t" => t, "hilo" => self.sabe.hilo.as_str(), "fotos" => fotos });
    }

    // --- lo que pide que se haga ---

    fn pide_hacer(&mut self, cual: String, d: Json, dice: Sender<Json>) {
        match &self.va {
            Some(r) if r.cortada => _ = dice.send(texto("Siguió hablando y esto no se hizo: esperá lo que te diga.", true)),
            Some(r) if !r.firme => self.esperan.push((cual, d, dice)),
            Some(_) => self.hacer(cual, d, dice),
            None => _ = dice.send(texto("no salió: ya se cerró", true)),
        }
    }

    fn hacer(&mut self, cual: String, d: Json, dice: Sender<Json>) {
        let Some(r) = &mut self.va else { return };
        let (n, i, escrito) = (r.n, r.hechos.len(), r.suyo && !r.voz);
        r.hechos.push((format!("{cual} {d}"), SIN_SABER.into()));
        r.corriendo += 1;
        let entra = self.entra.clone();
        let listo = move |s: Result<String, String>, falta: Option<String>| {
            let (t, mal) = match s {
                Ok(t) => (t, false),
                Err(e) => (format!("no salió: {e}"), true),
            };
            _ = entra.send(Ev::Hecho(n, i, t.clone(), falta));
            _ = dice.send(texto(&t, mal));
        };
        let salio = |r: Json| if r.en("ok").si() { Ok(if r.en("texto").hay() { r.en("texto").texto().to_string() } else { "listo".into() }) } else { Err(r.en("texto").texto().to_string()) };
        let c = self.cable.clone();
        match &*cual {
            "recado" => {
                let que = d.en("texto").texto().trim();
                let dijo = self.renglones.iter().rev().find(|r| r.0).map_or(String::new(), |r| corto(&r.1, 400));
                listo(
                    if que.is_empty() { Err("falta `texto`".into()) } else {
                        cual_hilo(d.en("para").texto(), &self.sabe.hilos).map(|(hilo, nombre)| {
                            let (_, fue) = c.encargar("recado", cosa! { "hilo" => hilo, "nombre" => nombre.as_str(), "texto" => que, "dijo" => dijo, "escrito" => escrito });
                            if fue { format!("Va para {nombre}. Cuando conteste te llega.") } else { format!("Queda en la cola: sale para {nombre} apenas vuelva tu servicio.") }
                        })
                    },
                    None,
                );
            }
            "recordar" => {
                let q = d.en("renglon").texto().split_whitespace().collect::<Vec<_>>().join(" ");
                listo(
                    if (6..=400).contains(&q.chars().count()) {
                        c.encargar("recordar", cosa! { "renglon" => q });
                        Ok("anotado".into())
                    } else { Err("falta `renglon`, uno y corto".into()) },
                    None,
                );
            }
            "calendario" if ["anotar", "cambiar", "borrar"].contains(&d.en("args").lista().first().map_or("", Json::texto)) => hilo("hace", move || {
                let (oye, _) = c.encargar("calendario", d);
                listo(oye.recv_timeout(Duration::from_secs(15)).map_or(Ok("Está en la cola: todavía no está hecho, sale apenas conteste tu servicio.".into()), salio), None);
            }),
            "consola" => {
                let que = d.en("comando").texto().trim().to_string();
                let mut d = d;
                if self.permiso.0 == que && ahora() < std::mem::take(&mut self.permiso.1)
                    && let Json::Cosa(v) = &mut d
                {
                    v.push(("si".into(), true.into()));
                }
                hilo("hace", move || match c.preguntar("consola", d, 70_000) {
                    Ok(r) if r.en("falta").si() => listo(Err("eso cambia algo y espera su sí. Decile en una frase qué hace, y cuando te diga que sí, repetí el mismo comando".into()), Some(que)),
                    r => listo(r.and_then(salio), None),
                })
            }
            "cortar" => {
                self.corta = Some(ahora());
                listo(Ok("Se corta apenas se oiga lo último que dijiste. Terminá con «·».".into()), None);
            }
            "mostrar" => {
                let ve = self.entra.clone();
                hilo("hace", move || {
                    let r = c.preguntar("mostrar", d, 60_000);
                    if let Ok(x) = r.as_ref()
                        && x.en("ok").si()
                    {
                        _ = ve.send(Ev::Fotos(n, x.en("fotos").lista().to_vec())); // antes de que siga hablando
                    }
                    listo(r.and_then(salio), None)
                })
            }
            _ => hilo("hace", move || listo(c.preguntar(&cual, d, 60_000).and_then(salio), None)),
        }
    }
}

/// Cuántas letras de tantas se oyeron. Mientras no llegó todo, se estima lo que dura: unas dieciocho por segundo.
pub fn oidas(largo: usize, (sono, llego, entera): (f32, f32, bool)) -> usize {
    let total = if entera { llego } else { llego.max(largo as f32 / 18.) };
    if total <= 0. { 0 } else { ((largo as f32 * (sono + 0.12) / total).round() as usize).min(largo) }
}
