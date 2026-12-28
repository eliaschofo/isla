//! Tocar la islita de la máquina: qué programas hay abiertos, juntos por programa, del que más memoria tiene al que menos. Tocar uno muestra sus
//! partes; tocar una parte, o el clic derecho, qué se puede hacer. Terminar pregunta al pie, y dice qué se corta con eso.
use crate::barra::*;
use crate::letras::*;
use crate::lienzo::*;
use crate::placa::*;
use crate::procesos::*;
use crate::util::*;
use crate::*;
use std::collections::HashMap;

/// Lo que se puede hacer con uno.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Hacer {
    Ventana,
    Hilo,
    Carpeta,
    Cerrar,
    Terminar,
}

/// Un renglón. Si es un programa con varias partes, tocarlo las muestra abajo.
struct Linea {
    id: u64,
    g: Grupo,
    vive: bool,
    /// Cuándo se lo terminó desde acá: su renglón se va.
    terminada: Option<u64>,
    abierta: bool,
    partes: Vec<Linea>,
}
impl Linea {
    fn oculta(&self) -> bool {
        !self.vive && self.terminada.is_some()
    }
}

struct Menu {
    de: u64,
    en: (f32, f32),
    van: Vec<(String, Que)>,
}

#[derive(Default)]
pub struct Tareas {
    pub viendo: bool,
    lineas: Vec<Linea>,
    /// Cuándo se guardó la lista: si fue recién, vuelve como estaba.
    guardada: u64,
    menu: Option<Menu>,
    /// De cuál era el último menú y cuándo se fue: tocarlo de nuevo lo cierra.
    soltada: (u64, u64),
    duda: Option<u64>,
    iconos: HashMap<String, Option<Arc<Foto>>>,
}

const ANCHO_LISTA: f32 = 380.;
const ALTO_LISTA: f32 = 410.;
const FILA: f32 = 30.;
const AIRE_LISTA: (f32, f32) = (12., 20.);
const PREGUNTA: f32 = 60.;

impl Tareas {
    fn linea(&mut self, id: u64) -> Option<&mut Linea> {
        self.lineas.iter_mut().find_map(|l| if l.id == id { Some(l) } else { l.partes.iter_mut().find(|p| p.id == id) })
    }
    fn soltar(&mut self) {
        if let Some(m) = self.menu.take() {
            self.soltada = (m.de, ahora());
        }
    }
}

/// Con la lista abierta cambian los números y nada se mueve de lugar: el que se cerró se apaga y el que llega va al final.
/// Se ordena cuando no se la está mirando y al desplegar.
fn poner(van: &mut Vec<Linea>, son: &[Grupo], ordenar: bool, de: u64) {
    let son: Vec<&Grupo> = son.iter().filter(|g| g.asentado()).collect();
    for l in van.iter_mut().filter(|l| son.iter().all(|g| g.clave != l.g.clave)) {
        l.vive = false;
    }
    for g in &son {
        let i = van.iter().position(|l| l.g.clave == g.clave).unwrap_or_else(|| {
            van.push(Linea { id: firma_de(&(de, &g.clave)), g: Grupo::default(), vive: true, terminada: None, abierta: false, partes: vec![] });
            van.len() - 1
        });
        let l = &mut van[i];
        if !l.vive && l.terminada.is_none_or(|t| ahora() - t > 1500) {
            (l.vive, l.terminada) = (true, None); // sigue vivo
        }
        l.g = (*g).clone();
        if l.abierta {
            poner(&mut l.partes, &g.partes, ordenar, l.id);
        }
    }
    if ordenar {
        let lugar = |l: &Linea| son.iter().position(|g| g.clave == l.g.clave);
        van.retain(|l| lugar(l).is_some());
        van.sort_by_key(lugar);
    }
}

impl Isla {
    /// La lista, arriba de la islita de la máquina. Si se cerró recién, vuelve como estaba.
    pub fn ver_procesos(&mut self, si: bool) {
        if self.t.viendo == si {
            return;
        }
        self.t.viendo = si;
        self.ensuciar(BARRA);
        if !si {
            self.t.guardada = ahora();
            self.t.soltar();
            self.t.duda = None;
            return;
        }
        if ahora() - self.t.guardada > 60_000 {
            self.t.lineas.iter_mut().for_each(|l| l.abierta = false);
            self.rollos.remove("procesos");
        }
        self.b.arriba = Arriba::Nada;
        poner(&mut self.t.lineas, &self.grupos, true, 0);
    }
    pub fn llegaron_procesos(&mut self) {
        if self.t.viendo {
            poner(&mut self.t.lineas, &self.grupos, false, 0);
            if self.t.menu.as_ref().map(|m| m.de).is_some_and(|id| self.t.linea(id).is_none_or(|l| !l.vive)) {
                self.t.soltar();
            }
        }
        if self.t.iconos.len() > self.grupos.len() + 100 {
            let hay: std::collections::HashSet<_> = self.grupos.iter().map(|g| &g.imagen).collect();
            self.t.iconos.retain(|k, _| hay.contains(k)); // lo que ya no corre
        }
        for g in &self.grupos {
            if !g.imagen.is_empty() && !self.t.iconos.contains_key(&g.imagen) {
                self.t.iconos.insert(g.imagen.clone(), None);
                let cual = g.imagen.clone();
                aparte(move || {
                    let f = retrato(&cual);
                    avisar(move |i| {
                        i.t.iconos.insert(cual, f);
                        i.ensuciar(BARRA);
                    });
                });
            }
        }
    }

    // --- cómo se ve ---

    pub fn dibujar_procesos(&mut self, l: &mut Lienzo, maquina: Marco) {
        if !self.t.viendo {
            return;
        }
        let mut r = self.rollos.remove("procesos").unwrap_or_default();
        let x = (maquina.x + maquina.w / 2. - ANCHO_LISTA / 2.).round();
        let largo = self.t.lineas.iter().map(|t| alto(l, t)).sum();
        let c = l.tarjeta("procesos", Marco::nuevo(x, PISO - ALTO_LISTA - 2., ANCHO_LISTA, ALTO_LISTA + 2.), 20., |l| {
            l.rollo("procesos", &mut r, Marco::nuevo(1., 1., ANCHO_LISTA - 2., ALTO_LISTA), AIRE_LISTA, (19., 19.), largo, |l| {
                let mut y = 0.;
                for t in &self.t.lineas {
                    y = self.renglon(l, t, y, false);
                }
            });
            if let Some(g) = self.t.duda.and_then(|id| self.t.lineas.iter().find_map(|l| if l.id == id { Some(&l.g) } else { l.partes.iter().find(|p| p.id == id).map(|p| &p.g) })) {
                self.pregunta(l, g);
            }
        });
        (c.nace, c.se_va) = (Some(BROTA), Some(ASOMA));
        self.rollos.insert("procesos", r);
        if let Some(m) = &self.t.menu {
            let en = m.en;
            opciones(l, ("qué hacer", m.de), (14., FONDO), m.van.clone(), |_, h| {
                let tope = PISO - PREGUNTA; // más abajo va la pregunta: el segundo toque no cae en su «Terminar»
                (en.0 + 2., if en.1 + 2. + h > tope { (en.1 - 2.).min(tope) - h } else { en.1 + 2. })
            });
        }
    }

    /// Devuelve dónde termina, con sus partes.
    fn renglon(&self, l: &mut Lienzo, t: &Linea, y: f32, parte: bool) -> f32 {
        let (w, q) = (ANCHO_LISTA - 22., Que::Tarea(t.id));
        let g = &t.g;
        let c = l.capa(("tarea", t.id), Marco::nuevo(10., y, w, FILA), 0., |l| {
            let m = Marco::nuevo(0., 0., w, FILA);
            if self.t.duda == Some(t.id) || self.t.menu.as_ref().is_some_and(|m| m.de == t.id) {
                l.toca(m, q.clone(), g.nombre.clone(), Papel::Boton);
                l.caja(m, 9., PRENDIDA);
            } else if t.vive && !g.de_windows() {
                l.vivo(m, 9., q.clone(), g.nombre.clone());
            } else if t.vive {
                l.toca(m, q.clone(), g.nombre.clone(), Papel::Boton); // lo de Windows se ve y se despliega, no se maneja
            }
            let al = l.peso(&q);
            if g.partes.len() > 1 {
                let (s, c) = (l.va_desde(("giro", t.id), 0., if t.abierta { 90. } else { 0. }, JUSTO)).to_radians().sin_cos();
                l.cosa(Cosa::Trazo([(-2., -4.), (2., 0.), (-2., 4.)].map(|(x, y): (f32, f32)| (9.5 + x * c - y * s, 15. + x * s + y * c)).to_vec(), SUAVE.al(al), 1.4));
            }
            if !parte {
                let m = Marco::nuevo(21., 0., 18., 29.);
                match self.t.iconos.get(&g.imagen) {
                    Some(Some(f)) => l.foto(Marco::nuevo(21., 5.5, 18., 18.), 0., f),
                    Some(None) => {}
                    None if g.nombre == "Windows" => cuatro(l, 23., 8., 14., TEXTO.al(al)),
                    None => l.texto_en(m, if g.nombre == "Antivirus" { "\u{EA18}" } else { "\u{E756}" }, dibujo(if g.nombre == "Antivirus" { 16. } else { 15. }), TEXTO.al(al), Al::Izq),
                }
            }
            let cifra = if parte { letra(13.).pareja() } else { fuerte(13.).pareja() };
            if t.vive {
                let uso = g.cpu.map(|c| c.round() as i32);
                l.texto_en(Marco::nuevo(w - 113., 0., 44., 29.), &uso.map_or(String::new(), |n| format!("{n} %")), cifra, if uso == Some(0) { SUAVE } else { TEXTO }.al(al), Al::Der);
                l.texto_en(Marco::nuevo(w - 69., 0., 62., 29.), &if g.mb < 1000. { format!("{:.0} MB", g.mb) } else { format!("{} GB", con_coma(g.mb / 1024.)) }, cifra, TEXTO.al(al), Al::Der);
            }
            let cuantos = if g.son.len() == 1 { String::new() } else { format!(" ({})", g.son.len()) };
            let de = if g.de.is_empty() { cuantos } else { format!("{cuantos}   {}", g.de) };
            l.texto_doble(Marco::nuevo(50., 0., w - 50. - 113., 29.), (&g.nombre, TEXTO.al(al)), (&de, SUAVE.al(al)), letra(13.));
        });
        c.opacidad = if t.oculta() { 0. } else if t.vive { 1. } else { 0.35 };
        let y = y + alto_propio(l, t);
        let h = alto_de_partes(l, t);
        if h > 0.5 {
            l.capa(("partes", t.id), Marco::nuevo(0., y, ANCHO_LISTA - 2., h), 0., |l| {
                let mut y = 0.;
                for p in &t.partes {
                    y = self.renglon(l, p, y, true);
                }
            })
            .recorta = true;
        }
        y + h
    }

    /// Al pie de la lista: qué se termina y qué se corta con eso.
    fn pregunta(&self, l: &mut Lienzo, g: &Grupo) {
        let (w, alto) = (ANCHO_LISTA - 2., PREGUNTA + 24.);
        let c = l.capa("pregunta", Marco::nuevo(1., 1. + ALTO_LISTA - alto, w, alto), 0., |l| {
            l.recortado(Marco::nuevo(0., -19., w, alto + 19.), 19., |l| {
                l.velo(Marco::nuevo(0., 0., w, 24.), FONDO.al(0.), FONDO);
                l.caja(Marco::nuevo(0., 24., w, PREGUNTA), 0., FONDO);
            });
            let si = l.mide("Terminar", fuerte(13.)) + 28.;
            let m = Marco::nuevo(w - 12. - si, 38., si, 32.);
            l.boton(m, 10., Que::SiTerminar, format!("Terminar {} ahora", g.nombre), CLARO, BLANCO);
            l.texto_en(Marco { h: 31., ..m }, "Terminar", fuerte(13.), OSCURO, Al::Medio);
            let no = l.mide("No", letra(13.)) + 24.;
            let m = Marco::nuevo(m.x - 4. - no, 37., no, 34.);
            l.vivo(m, 10., Que::NoTerminar, "No");
            let al = l.peso(&Que::NoTerminar);
            l.texto_en(Marco { h: 33., ..m }, "No", letra(13.), TEXTO.al(al), Al::Medio);
            l.texto_en(Marco::nuevo(18., 38., m.x - 18., 15.), &corta(g, &self.grupos), letra(11.), SUAVE, Al::Izq);
            l.texto_en(Marco::nuevo(18., 53., m.x - 18., 17.), &format!("¿Terminar {}?", g.nombre), fuerte(13.), TEXTO, Al::Izq);
        });
        (c.maciza, c.nace, c.se_va) = (true, Some(ASOMA), Some(ASOMA));
    }

    // --- lo que se toca ---

    pub fn tocar_tarea(&mut self, q: Que) {
        match q {
            Que::Tarea(id) => {
                let Some(t) = self.t.linea(id) else { return };
                if t.abierta || t.g.partes.len() > 1 { self.desplegar(id) } else { self.gestionar(id, false) }
            }
            Que::HacerTarea(h) => {
                let Some(id) = self.t.menu.as_ref().map(|m| m.de) else { return };
                self.t.soltar();
                let Some(g) = self.t.linea(id).map(|t| t.g.clone()) else { return };
                self.hacer(h, id, g);
            }
            Que::SiTerminar => {
                let Some(t) = self.t.duda.take().and_then(|id| self.t.linea(id)) else { return };
                (t.vive, t.terminada, t.abierta) = (false, Some(ahora()), false);
                let g = t.g.clone();
                aparte(move || {
                    terminar(&g);
                    medidas::ya(); // si alguno sigue vivo, la próxima lectura lo devuelve a la lista
                });
            }
            _ => self.t.duda = None,
        }
    }
    /// Muestra o guarda sus partes, y si no entraban corre la lista hasta que se vean.
    fn desplegar(&mut self, id: u64) {
        self.t.duda = None;
        let Some(t) = self.t.lineas.iter_mut().find(|t| t.id == id) else { return };
        t.abierta = !t.abierta;
        if t.abierta {
            poner(&mut t.partes, &t.g.partes, true, t.id);
        }
        let mide = |t: &Linea| if t.oculta() { 0. } else { FILA } + if t.abierta { t.partes.iter().filter(|p| !p.oculta()).count() as f32 * FILA } else { 0. };
        let y: f32 = self.t.lineas.iter().take_while(|t| t.id != id).map(mide).sum();
        let h = self.t.lineas.iter().find(|t| t.id == id).map_or(0., mide);
        self.rollos.entry("procesos").or_default().que_se_vea(y, y + h);
    }

    /// El menú, al lado del mouse. Terminar va aparte y todavía no termina nada: pregunta.
    pub fn gestionar(&mut self, id: u64, derecho: bool) {
        if !derecho && self.t.soltada.0 == id && ahora() - self.t.soltada.1 < 400 {
            return; // tocarlo de nuevo lo cierra
        }
        self.t.soltar();
        self.t.duda = None;
        let Some(g) = self.t.linea(id).map(|t| t.g.clone()).filter(|g| !g.de_windows()) else { return };
        let mut van = vec![];
        let mut poner = |t: &str, h: Hacer| van.push((t.to_string(), Que::HacerTarea(h)));
        let hay = g.ventanas.iter().any(|h| unsafe { IsWindow(Some(hw(*h))) }.as_bool());
        if hay {
            poner("Ir a la ventana", Hacer::Ventana);
        }
        if !g.hilo.is_empty() {
            poner("Ir al hilo", Hacer::Hilo);
        }
        poner("Abrir su carpeta", Hacer::Carpeta);
        if hay {
            poner(&if g.ventanas.len() == 1 { "Cerrar".into() } else { format!("Cerrar las {}", g.ventanas.len()) }, Hacer::Cerrar);
        }
        if se_puede(&g) {
            van.push((String::new(), Que::NoTerminar));
            van.push(("Terminar".into(), Que::HacerTarea(Hacer::Terminar)));
        }
        let ((x, y), (w, h)) = (self.raton(), self.pantalla());
        self.t.menu = Some(Menu { de: id, en: (x - (w - ANCHO) / 2., y - (h - ALTO)), van });
        self.ensuciar(BARRA);
    }
    fn hacer(&mut self, h: Hacer, id: u64, g: Grupo) {
        match h {
            Hacer::Terminar => return self.t.duda = Some(id),
            Hacer::Carpeta => {
                return aparte(move || {
                    let a = donde(&g);
                    if !a.is_empty() {
                        avisar(|i| i.abrir(false));
                        sistema::abrir("explorer.exe", &a);
                    }
                });
            }
            Hacer::Ventana => {
                if let Some(v) = g.ventanas.iter().copied().find(|h| unsafe { IsWindow(Some(hw(*h))) }.as_bool()) {
                    self.despues.push(Box::new(move || sistema::traer(hw(v))));
                }
            }
            Hacer::Hilo => aparte(move || _ = sistema::abrir(&t3::enlace(&g.hilo), "")),
            Hacer::Cerrar => g.ventanas.iter().for_each(|h| sistema::cerrar(hw(*h))),
        }
        self.abrir(false);
    }
    /// Para las fotos: despliega uno con varias partes y abre el menú de la primera, o pregunta si se la termina.
    pub fn ensayar_procesos(&mut self, pregunta: bool) {
        let Some(id) = self.t.lineas.iter().find(|t| t.g.partes.len() > 2 && !t.g.de_windows()).map(|t| t.id) else { return };
        self.desplegar(id);
        let Some(p) = self.t.linea(id).and_then(|t| t.partes.first()).map(|p| p.id) else { return };
        if pregunta {
            return self.t.duda = Some(p);
        }
        self.gestionar(p, true);
        if let Some(m) = &mut self.t.menu {
            m.en = (500., 200.);
        }
    }
    /// Apretar en cualquier otro lado cierra el menú.
    pub fn apreto_afuera_del_menu(&mut self, q: Option<&Que>) {
        if self.t.menu.is_some() && !matches!(q, Some(Que::HacerTarea(_))) {
            self.t.soltar();
            self.ensuciar(BARRA);
        }
    }
    pub fn soltar_tarea(&mut self) {
        self.t.soltar();
    }
}

fn alto_propio(l: &mut Lienzo, t: &Linea) -> f32 {
    l.va(("alto", t.id), if t.oculta() { 0. } else { FILA }, JUSTO)
}
fn alto_de_partes(l: &mut Lienzo, t: &Linea) -> f32 {
    let van = if t.abierta { t.partes.iter().filter(|p| !p.oculta()).count() as f32 * FILA } else { 0. };
    l.va(("alto de partes", t.id), van, JUSTO)
}
fn alto(l: &mut Lienzo, t: &Linea) -> f32 {
    alto_propio(l, t) + alto_de_partes(l, t)
}

/// Lo que se pierde. El programa de los hilos tiene adentro a todos los agentes.
fn corta(g: &Grupo, todos: &[Grupo]) -> String {
    let de_todos = g.nombre == "T3 Code";
    let n = if de_todos { hilos(todos) } else { hilos(std::slice::from_ref(g)) };
    if de_todos || g.son.first().is_some_and(|u| u.exe == "claude.exe") {
        return if n == 1 { "Corta el hilo".into() } else { format!("Corta {n} hilos") };
    }
    match (n, g.ventanas.len(), g.son.len()) {
        (1, ..) => format!("Lo usa el hilo {}", g.de),
        (2.., ..) => format!("Lo usan {n} hilos"),
        (0, 1.., _) => "Se pierde lo que no guardaste".into(),
        (0, 0, 1) => "Es 1 proceso".into(),
        (.., n) => format!("Son {n} procesos"),
    }
}
