//! Agarrar y soltar. Los íconos de la barra se ordenan arrastrándolos: los de antes de la raya quedan fijos. Lo que se trae de la lupa, de una carpeta
//! o del navegador queda fijo donde se lo suelta. Llevar un archivo hasta el borde de abajo levanta la barra: quieto arriba de una app trae su ventana,
//! para soltarlo adentro; soltarlo en el ícono lo abre con ella, y en una carpeta lo guarda ahí.
use crate::barra::{ALTO, ANCHO, Arriba, CELDA, ENTRE, MUELLE, de_la_casa};
use crate::placa::*;
use crate::util::*;
use crate::ventanas::{self, App, numero};
use crate::*;
use std::collections::HashSet;
use std::path::Path;
use windows::Win32::Graphics::Gdi::DeleteObject;
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::{MK_CONTROL, MODIFIERKEYS_FLAGS};
use windows::Win32::UI::Shell::*;

/// Un lugar entre los íconos: de qué lado de la raya, con `true` el de las fijas, y antes de cuál.
type Lugar = (bool, usize);
/// Lo que va de un ícono al otro, y la raya con su aire.
const PASO: f32 = CELDA + 2.;
const TRAMO: f32 = 15.;
/// Lo que hay que correr el mouse apretado para que deje de ser un toque.
pub const AGARRA: f32 = 7.;

#[derive(Default)]
pub struct Arrastre {
    /// Lo que quedaría fijo si se lo suelta entre los íconos.
    pub llevo: Option<App>,
    /// Es un ícono de la isla, que sólo puede ir a la barra: de qué punto suyo se lo agarró, y por dónde va el mouse.
    pub en_la_mano: Option<(f32, f32)>,
    raton: (f32, f32),
    /// De dónde salió, si estaba en la barra.
    estaba: Option<Lugar>,
    raya: bool,
    /// El lugar que se abrió, y si el mouse sigue ahí.
    hueco: Option<Lugar>,
    pub en_hueco: bool,
    /// Está arriba de la barra.
    pub encima: bool,
    archivos: Vec<String>,
    /// Los programas que saben abrir ese tipo de archivo.
    abren: HashSet<String>,
    /// Un archivo que salió de la lupa y puede ir a cualquier ventana: cuándo.
    pub sale: Option<u64>,
    /// Arriba de qué se quedó, y cuál de las veces.
    posado: Option<Que>,
    posada: u64,
    vino: u64,
    cual: u64,
    apretado: u64,
    /// Lo que se acaba de soltar, y desde cuánto más allá viene a su lugar.
    pub vuela: Option<(u64, (f32, f32))>,
}
impl Arrastre {
    /// Con algo en la mano los lugares son los que uno está viendo: nada se rehace.
    pub fn algo(&self) -> bool {
        self.en_la_mano.is_some() || self.encima
    }
    pub fn lleva(&self, id: u64) -> bool {
        self.en_la_mano.is_some() && self.llevo.as_ref().is_some_and(|a| a.id == id)
    }
}

/// La fila de las apps como se la ve: los botones de la casa, las fijas, la raya y las sueltas, con el lugar que se haya abierto.
#[derive(Clone, Copy, Debug)]
pub struct Fila {
    pub casa: usize,
    pub fijas: usize,
    pub sueltas: usize,
    pub hueco: Option<Lugar>,
    pub raya: bool,
}
/// Lo que hay abajo de algo que se trae de otro lado.
#[derive(PartialEq, Debug)]
enum Abajo {
    Nada,
    /// Lo que se suelta acá queda fijo antes de esa.
    Hueco(usize),
    Fija(usize),
    Suelta(usize),
}
impl Fila {
    pub fn largo(&self) -> f32 {
        14. + PASO * (self.casa + self.fijas + self.sueltas + self.hueco.is_some() as usize) as f32 + if self.raya { TRAMO } else { 0. }
    }
    /// Dónde empieza en la ventana: siempre en el medio.
    pub fn empieza(&self) -> f32 {
        ((ANCHO - self.largo()) / 2.).round()
    }
    fn en(&self, fija: bool, i: usize) -> f32 {
        8. + PASO * (self.casa + i + if fija { 0 } else { self.fijas }) as f32 + if fija { 0. } else { TRAMO }
    }
    /// Dónde va cada una, contando desde la esquina de la islita. Las que están después del lugar abierto se corren.
    pub fn lugar(&self, fija: bool, i: usize) -> f32 {
        let corre = self.hueco.is_some_and(|h| if h.0 == fija { i >= h.1 } else { h.0 });
        self.en(fija, i) + if corre { PASO } else { 0. }
    }
    pub fn del_hueco(&self) -> Option<f32> {
        self.hueco.map(|h| self.en(h.0, h.1))
    }
    pub fn de_la_raya(&self) -> f32 {
        self.lugar(false, 0) - if self.hueco == Some((false, 0)) { PASO } else { 0. } - 9.
    }

    /// Lo de afuera tiene que apuntar entre dos íconos para quedar fijo, porque el medio es de la app. El lugar no se cierra mientras siga en la barra:
    /// así nada se corre abajo del mouse.
    fn abajo(&self, x: f32, se_fija: bool) -> Abajo {
        let mut x = x - self.en(true, 0) + 1.;
        if x < 0. {
            return Abajo::Nada;
        }
        if let Some((_, h)) = self.hueco {
            let de = PASO * h as f32;
            if x >= de - 10. && x < de + PASO + 10. {
                return Abajo::Hueco(h);
            }
            if x >= de + PASO {
                x -= PASO;
            }
        }
        let fijas = PASO * self.fijas as f32;
        if x < fijas {
            let k = (x / PASO) as usize;
            return match x - PASO * k as f32 {
                r if se_fija && r < 10. => Abajo::Hueco(k),
                r if se_fija && r > PASO - 10. => Abajo::Hueco(k + 1),
                _ => Abajo::Fija(k),
            };
        }
        x -= fijas + TRAMO;
        match x {
            x if x >= 0. && x < PASO * self.sueltas as f32 => Abajo::Suelta((x / PASO) as usize),
            x if x < 0. && se_fija => Abajo::Hueco(self.fijas),
            _ => Abajo::Nada,
        }
    }
    /// Un ícono de la isla va al lugar más cercano a su medio. Uno cerrado no tiene lugar del otro lado de la raya.
    fn mas_cerca(&self, medio: f32, suelta: bool) -> Lugar {
        let x = medio - self.en(true, 0) + 1.;
        let fijas = PASO * self.fijas as f32;
        let entre = |x: f32, tope: usize| ((x / PASO).max(0.) as usize).min(tope);
        if !suelta || x < fijas + (PASO + TRAMO) / 2. { (true, entre(x, self.fijas)) } else { (false, entre(x - fijas - TRAMO, self.sueltas)) }
    }
}

impl Isla {
    pub fn fila(&self) -> Fila {
        let (fijas, sueltas) = self.a_la_vista();
        Fila { casa: de_la_casa().len(), fijas: fijas.len(), sueltas: sueltas.len(), hueco: self.d.hueco, raya: !sueltas.is_empty() || self.d.raya }
    }
    /// La que va a quedar después de lo que se suelte ahí.
    fn la_de_despues(&self, (fija, i): Lugar) -> Option<u64> {
        let (fijas, sueltas) = self.a_la_vista();
        if fija { fijas } else { sueltas }.get(i).map(|a| a.id)
    }
    /// De punta a punta de la barra y hasta el borde de abajo: lo que se suelta entre dos islitas no le cae a la ventana de atrás.
    pub fn la_red(&self) -> Marco {
        let (d, alto) = (self.de_punta(), ENTRE + MUELLE + 16.);
        Marco::nuevo(d.x, self.pantalla().1 - alto, d.w, alto)
    }
    /// Un punto de la pantalla, contando desde la esquina de la ventana de la barra.
    pub fn desde_la_barra(&self, (x, y): (f32, f32)) -> (f32, f32) {
        let m = self.en_la_barra(Marco::nuevo(x, y, 0., 0.));
        (m.x, m.y)
    }

    // --- los íconos de la isla ---

    /// Apretar y correr el mouse lo agarra. Sin correrlo sigue siendo un toque. Las apps de la lupa se acomodan ahí mismo mientras no se las baje a la barra.
    pub fn llevar(&mut self, a: &Apretado, p: (f32, f32)) {
        let toque = self.l.agarre().is_none() && (p.0 - a.de.0).hypot(p.1 - a.de.1) < AGARRA;
        if self.d.en_la_mano.is_none() && (toque || self.acomodar_app(a, p) || !self.agarrar(a)) {
            return;
        }
        self.d.raton = p;
        let Some(agarre) = self.d.en_la_mano else { return };
        self.d.encima = self.la_red().tiene(p.0, p.1);
        self.d.hueco = if self.d.encima {
            let f = Fila { hueco: self.d.hueco.or(Some((true, 0))), ..self.fila() };
            let abierta = self.d.llevo.as_ref().is_some_and(|a| !a.ventanas.is_empty());
            Some(f.mas_cerca(self.desde_la_barra(p).0 - f.empieza() - agarre.0 + CELDA / 2., f.raya && abierta))
        } else {
            self.d.estaba // afuera de la barra lo espera su lugar de antes
        };
        self.ensuciar(BARRA);
    }
    /// De la barra se va con el mouse y su lugar queda abierto. De la lupa, un archivo o una carpeta sale como del Explorador; una app, un hilo o un sitio
    /// sólo puede ir a la barra. Devuelve si hay un ícono en la mano.
    fn agarrar(&mut self, a: &Apretado) -> bool {
        if self.d.sale.is_some() {
            return false;
        }
        sistema::se_apreto(VK_ESCAPE); // el de antes no cuenta
        match &a.que {
            Que::App(id) => {
                let (fijas, sueltas) = self.a_la_vista();
                let en = |v: &[&App]| v.iter().position(|b| b.id == *id);
                let estaba = en(&fijas).map(|i| (true, i)).or_else(|| en(&sueltas).map(|i| (false, i)));
                let raya = !sueltas.is_empty();
                self.d = Arrastre { llevo: self.ventanas.app(*id).cloned(), en_la_mano: Some((a.de.0 - a.m.x, a.de.1 - a.m.y)), estaba, hueco: estaba, raya, ..Default::default() };
                self.ver_procesos(false);
                self.b.arriba = Arriba::Nada;
                self.poner_encima(None);
                true
            }
            Que::L(q) => {
                let Some((r, nombre, icono)) = self.l.agarrado(q) else { return false };
                let agarre = self.l.se_va().unwrap_or((CELDA / 2., CELDA / 2.));
                self.cerrar_lupa(false);
                self.abrir(true);
                self.d = Arrastre { cual: numero(), ..Default::default() };
                let barra = self.vistas[BARRA].h;
                if r.as_bytes().get(1) == Some(&b':') {
                    self.d.sale = Some(ahora());
                    let h = barra.0 as isize;
                    self.despues.push(Box::new(move || sacar(h, &r, icono)));
                    return false;
                }
                self.d.en_la_mano = Some(agarre);
                self.d.llevo = Some(App { id: numero(), nombre, icono, renglon: r.clone(), ..Default::default() });
                self.averiguar(r);
                // La lupa se cierra: el mouse sigue en la barra.
                self.apretado = Some(Apretado { v: BARRA, que: a.que.clone(), m: a.m, de: a.de });
                unsafe { SetCapture(barra) };
                true
            }
            _ => false,
        }
    }
    /// Qué es exactamente y cómo se dibuja sale del disco: llega un momento después.
    fn averiguar(&self, renglon: String) {
        let cual = self.d.cual;
        aparte(move || {
            let a = App::de(&renglon);
            let icono = ventanas::dibujo_de(&a, 0);
            avisar(move |i| {
                if i.d.cual == cual {
                    let era = i.d.llevo.take();
                    i.d.llevo = Some(App { id: era.as_ref().map_or(a.id, |e| e.id), icono: icono.or(era.and_then(|e| e.icono)), cargado: true, ..a });
                    i.ensuciar(BARRA);
                }
            });
        });
    }
    /// Lo que llevaba queda donde se lo soltó o, afuera de la barra, vuelve a donde estaba. Devuelve si llevaba algo: entonces no fue un toque.
    pub fn soltar_lo_que_lleva(&mut self) -> bool {
        let Some(agarre) = self.d.en_la_mano else { return false };
        let (lugar, antes) = (self.d.hueco, self.d.hueco.and_then(|h| self.la_de_despues(h)));
        let p = self.desde_la_barra(self.d.raton);
        let d = std::mem::take(&mut self.d);
        if let Some(mut a) = d.llevo {
            let id = a.id;
            if let Some((fija, _)) = lugar.filter(|_| d.encima && lugar != d.estaba) {
                if a.clave.is_empty() {
                    a = App { id, icono: a.icono, ..App::de(&a.renglon) }; // se lo soltó antes de saber qué era
                }
                self.ventanas.poner(a, fija, antes);
            }
            let f = self.fila();
            let (fijas, sueltas) = self.a_la_vista();
            let en = |v: &[&App]| v.iter().position(|b| b.id == id);
            let x = en(&fijas).map(|i| f.lugar(true, i)).or_else(|| en(&sueltas).map(|i| f.lugar(false, i)));
            self.d.vuela = x.map(|x| (id, (p.0 - agarre.0 - f.empieza() - x, p.1 - agarre.1 - (ALTO - ENTRE - MUELLE + 8.))));
        }
        self.termino_el_arrastre();
        true
    }
    /// Con Escape, o si otro programa se quedó con el mouse, todo vuelve a como estaba.
    pub fn arrepentirse(&mut self) {
        self.d.encima = false;
        if self.soltar_app(false) || self.soltar_lo_que_lleva() {
            self.apretado = None;
            _ = unsafe { ReleaseCapture() };
        }
    }
    fn termino_el_arrastre(&mut self) {
        self.b.estuvo = ahora();
        self.ensuciar(BARRA);
        ventanas::refrescar(); // lo que cambió mientras tanto
    }
    /// Dónde se dibuja el que está en la mano, contando desde la esquina de la ventana.
    pub fn la_mano(&self) -> Option<(&App, f32, f32)> {
        let (a, agarre, p) = (self.d.llevo.as_ref()?, self.d.en_la_mano?, self.desde_la_barra(self.d.raton));
        Some((a, p.0 - agarre.0, p.1 - agarre.1))
    }

    // --- lo que llega de otro lado ---

    /// Lo que se trae son archivos o un enlace, ya escrito como se lo guarda.
    fn entra(&mut self, archivos: Vec<String>, enlace: String, p: (f32, f32), permite: DROPEFFECT) -> DROPEFFECT {
        if self.l.visible || self.q.visible {
            return DROPEFFECT_NONE;
        }
        if !self.d.encima {
            let que = if archivos.len() == 1 { archivos[0].clone() } else { enlace };
            let tipos: HashSet<String> = archivos.iter().map(|a| Path::new(a).extension().map_or(String::new(), |e| format!(".{}", e.to_string_lossy()))).collect();
            let cual = numero();
            self.d = Arrastre { encima: true, archivos, sale: self.d.sale, cual, apretado: ahora(), ..Default::default() };
            if !que.is_empty() {
                self.averiguar(que);
            }
            if let (1, Some(t)) = (tipos.len(), tipos.into_iter().next().filter(|t| !t.is_empty())) {
                aparte(move || {
                    let abren = abren(&t);
                    avisar(move |i| {
                        if i.d.cual == cual {
                            i.d.abren = abren;
                        }
                    });
                });
            }
            if !self.b.abierta {
                self.abrir(true);
            }
        }
        self.pasa(p, permite)
    }
    fn pasa(&mut self, p: (f32, f32), permite: DROPEFFECT) -> DROPEFFECT {
        self.d.vino = numero();
        if !self.d.encima {
            return DROPEFFECT_NONE;
        }
        self.apuntar(p);
        self.ensuciar(BARRA);
        // Nunca «mover»: el que lo trae entendería que tiene que borrar el suyo.
        let puede = |quiero: DROPEFFECT| if permite.0 & quiero.0 != 0 { quiero } else { DROPEFFECT(permite.0 & (DROPEFFECT_COPY.0 | DROPEFFECT_LINK.0)) };
        let recibe = |a: &App| a.carpeta || self.d.abren.contains(&a.exe);
        if self.d.en_hueco {
            puede(DROPEFFECT_LINK)
        } else if !self.d.archivos.is_empty() && self.la_de_abajo().is_some_and(recibe) {
            puede(DROPEFFECT_COPY)
        } else {
            DROPEFFECT_NONE
        }
    }
    /// La app que tiene abajo lo que se trae.
    fn la_de_abajo(&self) -> Option<&App> {
        match &self.encima {
            Some((BARRA, Que::App(id))) => self.ventanas.app(*id),
            _ => None,
        }
    }
    /// Salió de una de las ventanas de la isla. Puede ser que esté pasando a la otra.
    fn sale_de_aca(&mut self) {
        let v = numero();
        self.d.vino = v;
        self.dentro_de(50, move |i| {
            if i.d.vino == v && i.d.encima {
                i.afuera();
            }
        });
    }
    fn afuera(&mut self) {
        self.d = Arrastre { sale: self.d.sale, ..Default::default() };
        if matches!(self.b.arriba, Arriba::Ventanas(_)) {
            self.b.arriba = Arriba::Nada;
        }
        self.poner_encima(None);
        self.termino_el_arrastre();
    }
    fn cae(&mut self, p: (f32, f32), copiar: bool, permite: DROPEFFECT) -> DROPEFFECT {
        let e = self.pasa(p, permite);
        let (son, fijo) = (std::mem::take(&mut self.d.archivos), self.d.en_hueco);
        if fijo && let (Some(a), Some(h)) = (self.d.llevo.take(), self.d.hueco) {
            let antes = self.la_de_despues(h);
            self.ventanas.poner(a, true, antes);
        } else if e != DROPEFFECT_NONE && let Some(a) = self.la_de_abajo().cloned() {
            if a.carpeta {
                guardar(son, a.abrir, copiar);
            } else {
                self.abrir(false);
                sistema::pedir_turno();
                let con = son.iter().map(|s| format!("\"{s}\"")).collect::<Vec<_>>().join(" ");
                aparte(move || _ = sistema::abrir(&a.exe, &con));
            }
        }
        self.afuera();
        if fijo { e } else { DROPEFFECT_NONE } // el que lo trajo no tiene nada más que hacer
    }

    /// Un lugar entre dos íconos, un ícono, una de las ventanas que levantó o el escritorio.
    fn apuntar(&mut self, p: (f32, f32)) {
        self.d.en_hueco = false;
        let (x, y) = self.desde_la_barra(p);
        if let Arriba::Ventanas(id) = self.b.arriba {
            let v = &self.vistas[BARRA];
            let en = |h: &&isize| v.donde(("ventana", **h as u64)).is_some_and(|m| Marco::nuevo(m.x / v.k, m.y / v.k, m.w / v.k, m.h / v.k).con(4.).tiene(p.0, p.1));
            if let Some(h) = self.ventanas.app(id).and_then(|a| a.ventanas.iter().find(en)).copied() {
                return self.apunta(Some(Que::Ventana(h)));
            }
        }
        let f = self.fila();
        let m = Marco::nuevo(f.empieza(), ALTO - ENTRE - MUELLE, f.largo(), MUELLE);
        let mut que = None;
        if m.con(16.).tiene(x, y) {
            let x = x - m.x;
            let (fijas, sueltas) = self.a_la_vista();
            match f.abajo(x, self.d.llevo.is_some()) {
                Abajo::Hueco(i) => (self.d.en_hueco, self.d.hueco) = (true, Some((true, i))),
                Abajo::Fija(i) => que = Some(Que::App(fijas[i].id)),
                Abajo::Suelta(i) => que = Some(Que::App(sueltas[i].id)),
                Abajo::Nada => que = de_la_casa().into_iter().nth(((x - 7.) / PASO).max(0.) as usize).filter(|q| *q == Que::Escritorio && x >= 7.),
            }
        }
        if que.is_none() && matches!(self.b.arriba, Arriba::Ventanas(_)) {
            self.b.arriba = Arriba::Nada;
        }
        self.apunta(que);
    }
    /// Medio segundo quieto arriba de lo mismo es querer entrar.
    fn apunta(&mut self, que: Option<Que>) {
        if que != self.d.posado {
            let t = numero();
            (self.d.posado, self.d.posada) = (que.clone(), t);
            self.dentro_de(550, move |i| {
                if i.d.posada == t && i.d.encima {
                    i.entrar_ahi();
                }
            });
        }
        self.poner_encima(que.map(|q| (BARRA, q)));
    }
    /// Trae la ventana y la barra se va: lo que se lleva sigue en la mano, ahora arriba de ella. De una app con varias hay que elegir cuál.
    fn entrar_ahi(&mut self) {
        let h = match &self.d.posado {
            Some(Que::Ventana(h)) => *h,
            Some(Que::App(id)) => match self.ventanas.app(*id).map(|a| &a.ventanas[..]) {
                Some([h]) => *h,
                _ => return,
            },
            Some(Que::Escritorio) => {
                if !ventanas::en_escritorio(sistema::adelante()) {
                    self.despues.push(Box::new(ventanas::al_escritorio));
                }
                return;
            }
            _ => return,
        };
        self.abrir(false);
        self.afuera();
        self.despues.push(Box::new(move || {
            sistema::pedir_turno();
            sistema::traer(hw(h));
        }));
    }

    /// Con la barra arriba, cada tanto. Devuelve si tiene que esperar a lo que se lleva.
    pub fn espera_lo_que_lleva(&mut self, y: f32) -> bool {
        let (ya, alto) = (ahora(), self.pantalla().1);
        if self.d.en_la_mano.is_some() {
            // El teclado es de la ventana de adelante: el Escape se lo mira acá.
            if sistema::se_apreto(VK_ESCAPE) {
                self.arrepentirse();
            }
            return true;
        }
        if let Some(t) = self.d.sale {
            self.seguir_dibujando(); // mientras Windows lo lleva, la vuelta de siempre no corre
            return ya - t < 1500 || y >= alto - lupa::ALTO; // puede ir a otra ventana: cuando se va para arriba le deja el lugar
        }
        if self.d.encima {
            if [VK_LBUTTON, VK_RBUTTON].into_iter().any(sistema::apretada) {
                self.d.apretado = ya;
            } else if ya - self.d.apretado > 500 {
                self.afuera(); // el que lo traía se cerró sin avisar
            }
        }
        false
    }

    /// Para las fotos: un ícono en la mano, o un archivo que llega de otro lado.
    pub fn ensayar_arrastre(&mut self, trae: bool) {
        self.b.abierta = true;
        let Some(a) = self.a_la_vista().0.get(1).map(|a| (*a).clone()) else { return };
        let f = Fila { hueco: Some((true, 1)), ..self.fila() };
        let (w, h) = self.pantalla();
        let (x, y) = ((w - ANCHO) / 2. + f.empieza() + f.lugar(true, 2), h - ENTRE - MUELLE);
        if trae {
            self.d = Arrastre { llevo: Some(App { id: numero(), ..a }), hueco: Some((true, 1)), en_hueco: true, encima: true, apretado: ahora(), ..Default::default() };
        } else {
            self.d = Arrastre { llevo: Some(a), en_la_mano: Some((20., 20.)), raton: (x, y - 6.), estaba: Some((true, 1)), hueco: Some((true, 2)), raya: true, encima: true, ..Default::default() };
        }
    }
}

// --- lo que habla con Windows ---

/// Lo que se arrastra desde otro programa y pasa por una ventana de la isla.
#[implement(IDropTarget)]
struct Blanco {
    h: isize,
    dibujo: Dibujo,
}
/// Lo que se ve colgado del mouse lo dibuja Windows. Si la ventana no se lo pide, desaparece al pasarle por arriba.
struct Dibujo(Option<IDropTargetHelper>);
// Windows llama a cada ventana en su hilo: de ahí no sale.
unsafe impl Send for Dibujo {}
unsafe impl Sync for Dibujo {}
impl Dibujo {
    fn que(&self, f: impl FnOnce(&IDropTargetHelper) -> Result<()>) -> Result<()> {
        self.0.as_ref().map_or(Ok(()), f)
    }
}
/// Le pregunta a la isla qué se puede hacer con eso ahí, y se lo contesta a Windows.
fn contestar(p: &POINTL, efecto: *mut DROPEFFECT, f: impl FnOnce(&mut Isla, (f32, f32), DROPEFFECT) -> DROPEFFECT) -> (POINT, DROPEFFECT) {
    let permite = unsafe { *efecto };
    let e = con(|i| {
        let k = i.vistas[BARRA].k;
        f(i, (p.x as f32 / k, p.y as f32 / k), permite)
    });
    let e = e.unwrap_or(DROPEFFECT_NONE);
    unsafe { *efecto = e };
    vaciar();
    (POINT { x: p.x, y: p.y }, e)
}
impl IDropTarget_Impl for Blanco_Impl {
    fn DragEnter(&self, d: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, p: &POINTL, efecto: *mut DROPEFFECT) -> Result<()> {
        let d = d.ok()?;
        let (archivos, enlace) = lo_que_trae(d);
        let (p, e) = contestar(p, efecto, |i, p, permite| i.entra(archivos, enlace, p, permite));
        self.dibujo.que(|x| unsafe { x.DragEnter(hw(self.h), d, &p, e) })
    }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, p: &POINTL, efecto: *mut DROPEFFECT) -> Result<()> {
        let (p, e) = contestar(p, efecto, |i, p, permite| i.pasa(p, permite));
        self.dibujo.que(|x| unsafe { x.DragOver(&p, e) })
    }
    fn DragLeave(&self) -> Result<()> {
        con(|i| i.sale_de_aca());
        self.dibujo.que(|x| unsafe { x.DragLeave() })
    }
    fn Drop(&self, d: Ref<IDataObject>, teclas: MODIFIERKEYS_FLAGS, p: &POINTL, efecto: *mut DROPEFFECT) -> Result<()> {
        let (p, e) = contestar(p, efecto, |i, p, permite| i.cae(p, teclas.0 & MK_CONTROL.0 != 0, permite));
        self.dibujo.que(|x| unsafe { x.Drop(d.ok()?, &p, e) })
    }
}
/// Lo que se arrastre hasta esa ventana es para la isla.
pub fn recibir_en(h: isize) {
    let dibujo = unsafe { CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER) }.ok();
    let b: IDropTarget = Blanco { h, dibujo: Dibujo(dibujo) }.into();
    if let Err(e) = unsafe { RegisterDragDrop(hw(h), &b) } {
        anotar(format!("no se va a poder soltar nada acá: {e}"));
    }
}

fn pedazo(d: &IDataObject, formato: u16) -> Option<STGMEDIUM> {
    let f = FORMATETC { cfFormat: formato, dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32, ..Default::default() };
    unsafe { d.GetData(&f) }.ok()
}
/// Los archivos o, si no hay ninguno, el enlace.
fn lo_que_trae(d: &IDataObject) -> (Vec<String>, String) {
    unsafe {
        if let Some(mut m) = pedazo(d, CF_HDROP.0) {
            let h = HDROP(m.u.hGlobal.0);
            let v = (0..DragQueryFileW(h, u32::MAX, None)).map(|i| {
                let mut b = vec![0; DragQueryFileW(h, i, None) as usize + 1];
                let n = DragQueryFileW(h, i, Some(&mut b)) as usize;
                String::from_utf16_lossy(&b[..n])
            });
            let v = v.collect();
            ReleaseStgMedium(&mut m);
            return (v, String::new());
        }
        for f in [w!("text/x-moz-url"), w!("UniformResourceLocatorW")] {
            let Some(mut m) = pedazo(d, RegisterClipboardFormatW(f) as u16) else { continue };
            let h = m.u.hGlobal;
            let p = GlobalLock(h) as *const u16;
            let t = if p.is_null() { String::new() } else { String::from_utf16_lossy(std::slice::from_raw_parts(p, GlobalSize(h) / 2)) };
            _ = GlobalUnlock(h);
            ReleaseStgMedium(&mut m);
            if let Some(e) = enlace(&t) {
                return (vec![], e);
            }
        }
        (vec![], String::new())
    }
}
/// Un enlace del navegador, que trae la dirección y en otro renglón su nombre, como se lo guarda en la barra.
fn enlace(t: &str) -> Option<String> {
    let mut l = t.split('\0').next()?.lines();
    let d = l.next()?.trim();
    let sigue = d.strip_prefix("https://").or_else(|| d.strip_prefix("http://"))?;
    if sigue.is_empty() || d.contains(|c: char| c.is_whitespace() || c == '"') {
        return None;
    }
    let nombre = l.next().map(|n| n.trim().replace('\t', " ")).filter(|n| !n.is_empty());
    Some(format!("{d}\t{}", nombre.unwrap_or_else(|| sigue.split(['/', '?', '#', ':']).next().unwrap_or(sigue).into())))
}

/// Los programas que saben abrir ese tipo de archivo.
fn abren(tipo: &str) -> HashSet<String> {
    let (t, mut v) = (wide(tipo), HashSet::new());
    unsafe {
        let Ok(e) = SHAssocEnumHandlers(pcw(&t), ASSOC_FILTER_NONE) else { return v };
        loop {
            let mut uno = [None];
            _ = e.Next(&mut uno, None);
            let Some(a) = uno[0].take() else { return v };
            if let Ok(s) = a.GetName() {
                v.insert(s.to_string().unwrap_or_default().to_lowercase());
                CoTaskMemFree(Some(s.0 as _));
            }
        }
    }
}

/// Lleva los archivos a esa carpeta con las reglas del Explorador: en el mismo disco los mueve, en otro los copia, y Ctrl+Z lo deshace.
fn guardar(son: Vec<String>, carpeta: String, copiar: bool) {
    hilo("guardar", move || {
        let disco = |r: &str| r.chars().take_while(|c| *c != ':').collect::<String>().to_lowercase();
        let otro = son.iter().any(|s| disco(s) != disco(&carpeta));
        let lista = |v: &[String]| v.iter().flat_map(|s| wide(s)).chain([0]).collect::<Vec<u16>>();
        let (de, a) = (lista(&son), lista(std::slice::from_ref(&carpeta)));
        let mut o = SHFILEOPSTRUCTW { wFunc: if copiar || otro { FO_COPY } else { FO_MOVE }, pFrom: pcw(&de), pTo: pcw(&a), fFlags: FOF_ALLOWUNDO.0 as u16, ..Default::default() };
        unsafe { SHFileOperationW(&mut o) };
    });
}

/// Saca un archivo de la isla como lo haría el Explorador. A donde vaya llega una copia: el original no se mueve. No vuelve hasta que lo sueltan.
fn sacar(h: isize, ruta: &str, icono: Option<Arc<Foto>>) {
    let va = || -> Result<()> {
        unsafe {
            let c = sistema::cosa(ruta).ok_or_else(Error::empty)?;
            let d: IDataObject = c.BindToHandler(None, &BHID_DataObject)?;
            // Su ícono, un poco arriba de la punta para no tapar dónde cae. Si no se le da nada, Windows cuelga un cuadrado blanco.
            if let Some((f, mapa)) = icono.as_ref().and_then(|f| Some((f, sistema::a_mapa(f)?))) {
                let (w, h) = (f.w as i32, f.h as i32);
                let cuelga = SHDRAGIMAGE { sizeDragImage: SIZE { cx: w, cy: h }, ptOffset: POINT { x: w / 2, y: h - 8 }, hbmpDragImage: mapa, crColorKey: COLORREF(u32::MAX) };
                let ayuda: Result<IDragSourceHelper> = CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER);
                if ayuda.and_then(|a| a.InitializeFromBitmap(&cuelga, &d)).is_err() {
                    _ = DeleteObject(mapa.into());
                }
            }
            SHDoDragDrop(Some(hw(h)), &d, None::<&IDropSource>, DROPEFFECT(DROPEFFECT_COPY.0 | DROPEFFECT_LINK.0))?;
            Ok(())
        }
    };
    if let Err(e) = va() {
        anotar(format!("no pude llevar eso: {e}"));
    }
    con(|i| {
        (i.d, i.apretado) = (Arrastre::default(), None);
        i.termino_el_arrastre();
    });
    _ = unsafe { ReleaseCapture() };
}

#[cfg(test)]
mod pruebas {
    use super::*;
    const F: Fila = Fila { casa: 4, fijas: 3, sueltas: 2, hueco: None, raya: true };
    /// Desde la esquina de la islita hasta ese punto de esa celda.
    fn x(celda: usize, adentro: f32) -> f32 {
        7. + PASO * celda as f32 + adentro
    }
    #[test]
    fn los_lugares() {
        assert_eq!(F.largo(), 14. + 9. * 48. + 15.);
        assert_eq!((F.lugar(true, 0), F.lugar(false, 0), F.de_la_raya()), (8. + 4. * 48., 8. + 7. * 48. + 15., 8. + 7. * 48. + 6.));
        // El lugar que se abre corre a las que siguen, y la raya si es de este lado.
        let a = Fila { hueco: Some((true, 1)), ..F };
        assert_eq!([a.lugar(true, 0), a.lugar(true, 1), a.lugar(false, 0), a.de_la_raya()].map(|x| x - 8.), [4. * 48., 6. * 48., 8. * 48. + 15., 8. * 48. + 6.]);
        assert_eq!((a.del_hueco(), a.largo()), (Some(8. + 5. * 48.), F.largo() + 48.));
        let b = Fila { hueco: Some((false, 0)), ..F };
        assert_eq!((b.lugar(true, 2), b.lugar(false, 0), b.de_la_raya()), (F.lugar(true, 2), F.lugar(false, 0) + 48., F.de_la_raya()));
    }
    #[test]
    fn lo_que_llega() {
        assert_eq!([x(3, 20.), x(4, 24.), x(6, 24.)].map(|x| F.abajo(x, true)), [Abajo::Nada, Abajo::Fija(0), Abajo::Fija(2)]);
        // Entre dos íconos, si puede quedar fijo; si no, todo es de la app.
        assert_eq!((F.abajo(x(5, 5.), true), F.abajo(x(5, 43.), true), F.abajo(x(5, 5.), false)), (Abajo::Hueco(1), Abajo::Hueco(2), Abajo::Fija(1)));
        // La raya es el final de las fijas. Después de la última suelta no hay nada.
        assert_eq!((F.abajo(x(7, 5.), true), F.abajo(x(7, 15. + 20.), true), F.abajo(x(9, 16.), true)), (Abajo::Hueco(3), Abajo::Suelta(0), Abajo::Nada));
        // Abierto se queda donde está, con aire a los costados, y los de más allá se cuentan corridos.
        let a = Fila { hueco: Some((true, 1)), ..F };
        assert_eq!((a.abajo(x(5, 24.), true), a.abajo(x(6, 8.), true), a.abajo(x(6, 24.), true), a.abajo(x(8, 15. + 20.), true)), (Abajo::Hueco(1), Abajo::Hueco(1), Abajo::Fija(1), Abajo::Suelta(0)));
    }
    #[test]
    fn el_mas_cercano() {
        // Con uno en la mano son dos fijas, y su lugar está abierto.
        let a = Fila { fijas: 2, hueco: Some((true, 2)), ..F };
        assert_eq!([x(0, 0.), x(4, 24.), x(5, 24.), x(6, 10.)].map(|m| a.mas_cerca(m, true)), [(true, 0), (true, 0), (true, 1), (true, 2)]);
        assert_eq!((a.mas_cerca(x(7, 15. + 24.), true), a.mas_cerca(x(20, 0.), true)), ((false, 1), (false, 2)));
        assert_eq!(a.mas_cerca(x(20, 0.), false), (true, 2)); // cerrada no puede quedar suelta
    }
    /// Con la isla entera y un archivo de verdad, llamándola como la llama Windows. No usa el mouse.
    /// `ISLA_RAIZ=… cargo test arrastre_de_verdad -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn arrastre_de_verdad() {
        let fijas = || std::fs::read_to_string(datos("fijas.txt")).unwrap().lines().map(|l| l.split('\t').next().unwrap().rsplit(['\\', '/']).next().unwrap().to_string()).collect::<Vec<_>>();
        let archivo = raiz().join("Prueba de arrastre.txt");
        std::fs::write(&archivo, "hola").unwrap();
        unsafe { _ = OleInitialize(None) };
        let i = Isla::nueva().unwrap();
        let barra = i.vistas[BARRA].h;
        atiende(barra);
        YO.with(|y| *y.borrow_mut() = Some(Box::new(i)));
        con(|i| i.juntar());
        fotos::esperar(4000);
        recibir_en(barra.0 as isize);
        let b: IDropTarget = Blanco { h: barra.0 as isize, dibujo: Dibujo(None) }.into();
        let d: IDataObject = unsafe { sistema::cosa(&archivo.to_string_lossy()).unwrap().BindToHandler(None, &BHID_DataObject).unwrap() };
        // El punto de la pantalla que queda ahí, contando desde donde empiezan las fijas.
        let en = |x: f32| con(|i| {
            let (f, (w, h)) = (i.fila(), i.pantalla());
            ((w - ANCHO) / 2. + f.empieza() + f.en(true, 0) - 1. + x, h - ENTRE - MUELLE / 2.)
        }).unwrap();
        let punto = |x: f32| {
            let ((x, y), k) = (en(x), escala());
            POINTL { x: (x * k) as i32, y: (y * k) as i32 }
        };
        let teclas = MODIFIERKEYS_FLAGS(1);
        let pasa = |x: f32| unsafe {
            let mut e = DROPEFFECT(7);
            b.DragOver(teclas, punto(x), &mut e).unwrap();
            fotos::esperar(60);
            e
        };
        let (eran, mut e) = (fijas(), DROPEFFECT(7));
        println!("eran {eran:?}");

        // Entra, y arriba de una app no queda fijo. Levanta la barra.
        unsafe { b.DragEnter(&d, teclas, punto(24.), &mut e).unwrap() };
        assert_eq!((con(|i| (i.b.abierta, i.d.encima)), e), (Some((true, true)), DROPEFFECT_NONE));
        fotos::esperar(1500);
        assert_eq!(con(|i| (i.d.llevo.as_ref().map(|a| a.nombre.clone()), i.d.abren.is_empty())), Some((Some("Prueba de arrastre".into()), false)));
        // Entre la primera y la segunda, sí; y ahí se queda.
        assert_eq!((pasa(48. + 3.), con(|i| i.d.hueco)), (DROPEFFECT_LINK, Some(Some((true, 1)))));
        e = DROPEFFECT(7);
        unsafe { b.Drop(&d, teclas, punto(48. + 24.), &mut e).unwrap() };
        fotos::esperar(300);
        let ya = fijas();
        println!("quedaron {ya:?}");
        assert_eq!((ya.len(), ya[1].as_str(), con(|i| i.d.algo()), e), (eran.len() + 1, "Prueba de arrastre.txt", Some(false), DROPEFFECT_LINK));

        // Se va sin soltar nada: todo como estaba.
        e = DROPEFFECT(7);
        unsafe { b.DragEnter(&d, teclas, punto(24.), &mut e).unwrap() };
        fotos::esperar(300);
        pasa(96. + 3.);
        unsafe { b.DragLeave().unwrap() };
        fotos::esperar(200);
        assert_eq!((con(|i| (i.d.encima, i.d.hueco)), fijas()), (Some((false, None)), ya.clone()));

        // El ícono nuevo, agarrado y llevado adelante de todo; afuera de la barra no cambia nada; y con Escape tampoco.
        let id = con(|i| i.a_la_vista().0[1].id).unwrap();
        let de = en(48. + 24.);
        let a = Apretado { v: BARRA, que: Que::App(id), m: Marco::nuevo(de.0 - 23., de.1 - 23., CELDA, CELDA), de };
        con(|i| i.llevar(&a, (de.0 + 3., de.1)));
        assert_eq!(con(|i| i.d.en_la_mano.is_some()), Some(false));
        con(|i| i.llevar(&a, (de.0 - 20., de.1)));
        assert_eq!(con(|i| (i.d.lleva(id), i.d.hueco)), Some((true, Some((true, 1)))));
        let a_la_punta = en(10.);
        con(|i| i.llevar(&a, a_la_punta));
        assert_eq!(con(|i| i.soltar_lo_que_lleva()), Some(true));
        fotos::esperar(300);
        assert_eq!(fijas()[0], "Prueba de arrastre.txt");
        let ya = fijas();
        let de = en(24.);
        let a = Apretado { m: Marco::nuevo(de.0 - 23., de.1 - 23., CELDA, CELDA), de, ..a };
        con(|i| i.llevar(&a, (de.0, de.1 - 300.)));
        assert_eq!(con(|i| i.soltar_lo_que_lleva()), Some(true));
        con(|i| i.llevar(&a, en_de(de, 96.)));
        con(|i| i.arrepentirse());
        fotos::esperar(300);
        assert_eq!((fijas(), con(|i| i.d.algo())), (ya, Some(false)));

        // Y se la saca.
        con(|i| i.ventanas.fijar(id, false));
        fotos::esperar(300);
        assert_eq!(fijas(), eran);
        con(|i| i.abrir(false));
        fotos::esperar(300);
        _ = std::fs::remove_file(&archivo);
        despedir();
    }
    fn en_de((x, y): (f32, f32), corre: f32) -> (f32, f32) {
        (x + corre, y)
    }
    #[test]
    fn enlaces() {
        assert_eq!(enlace("https://ejemplo.com/a?b=1\nUna página\0basura").as_deref(), Some("https://ejemplo.com/a?b=1\tUna página"));
        assert_eq!(enlace("http://ejemplo.com:80/a\0").as_deref(), Some("http://ejemplo.com:80/a\tejemplo.com"));
        assert_eq!([enlace("file:///c:/a"), enlace("https://"), enlace("https://a b"), enlace("")], [None, None, None, None]);
    }
}
