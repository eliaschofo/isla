//! La barra: islitas sueltas abajo al medio. Cómo está la máquina, lo que suena, las apps, la hora y los mandos. La de las apps va siempre en el
//! medio de la pantalla; las otras la acompañan cuando crece. Sube al tocar el borde de abajo y se guarda al sacar el mouse.
use crate::ajustes::{Mando, Panel};
use crate::letras::*;
use crate::lienzo::*;
use crate::medidas::Medidas;
use crate::musica::{Boton, Disco, Donde};
use crate::placa::*;
use crate::util::*;
use crate::ventanas::{App, Una};
use crate::*;
use std::sync::atomic::{AtomicU32, Ordering};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::SystemInformation::GetLocalTime;

pub const ANCHO: f32 = 1680.;
/// Entra lo más alto que cuelga de la barra. Una ventana sin nada dibujado no cuesta.
pub const ALTO: f32 = 1080.;
/// El alto de las islitas, y lo que las separa entre sí y del borde.
pub const MUELLE: f32 = 62.;
pub const ENTRE: f32 = 8.;
/// Cuánto bajan para que no se vea ni la sombra.
const HUNDIDA: f32 = MUELLE + 30.;
/// Con la barra arriba, esta franja de abajo es toda de ella: se va de punta a punta sin que se guarde.
pub const FRANJA: f32 = 88.;
/// Con este ancho los dos costados de la barra miden lo mismo.
const DISCO: f32 = 217.;
const MAQUINA: f32 = 168.;
/// Las que suben de la pastilla llegan hasta la punta de la barra. Si por ahí está el calendario se achican, hasta acá.
const LARGA: f32 = DISCO + ENTRE + MAQUINA;
const ANGOSTA: f32 = 260.;
/// Lo que ocupa el dibujo del aparato, adelante del artista.
const APARATO: f32 = 16.;
const TAPA: f32 = MUELLE - 2.;
const YA_TOCO: u64 = u64::MAX;
/// Hasta dónde llega lo que se levanta arriba de la barra.
pub const PISO: f32 = ALTO - 2. * ENTRE - MUELLE;
/// Lo que mide cada app en la fila, y cuántas de las que no están fijas entran.
pub const CELDA: f32 = 46.;
const SUELTAS: usize = 12;

/// Lo que se puede hacer desde un menú.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Orden {
    BarraDeWindows,
    /// Que Che se abra diciendo «che», o que no oiga nada.
    OirChe(bool),
    Abrir(u64),
    Nueva(u64),
    Dejar(u64),
    Sacar(u64),
    Cerrar(u64),
    /// La ventana del programa de música: entera, y cerrarla.
    Grande,
    CerrarLaColgada,
}

/// Lo que hay levantado arriba de la barra: una cosa por vez.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Arriba {
    #[default]
    Nada,
    /// Las ventanas de una app.
    Ventanas(u64),
    /// Qué se puede hacer con una app; sin app, con la barra.
    Menu(Option<u64>),
    /// El nombre entero de lo que suena, y lo que hay en otros lados.
    Musica,
    Panel(Panel),
}
/// Arriba de qué se lo levantó.
#[derive(Clone, PartialEq, Debug)]
pub enum Sobre {
    Boton(Que),
    Islita(&'static str),
    /// Donde estaba el mouse: lo que se tocó ya no está.
    Punto(f32, f32),
}

#[derive(Default)]
pub struct Barra {
    /// Las ventanas de la isla, para no confundirlas con las demás.
    pub yo: Vec<isize>,
    pub abierta: bool,
    pub arriba: Arriba,
    pub sobre: Option<Sobre>,
    /// La ventana que está adelante, y la última que uno tuvo adelante sin contar el escritorio ni lo que abrió la isla.
    pub adelante: isize,
    suya: isize,
    /// Algo ocupa toda la pantalla: la barra no sube.
    pub llena: bool,
    /// La última vez que el mouse estuvo donde la barra se queda.
    pub estuvo: u64,
    /// Está la barra de Windows, a pedido: la última vez que se la usó.
    de_windows: Option<u64>,
    umbral: Umbral,
    pub latidos: u32,
    /// Las veces seguidas que se vio suelto el botón del mouse con algo todavía apretado.
    sueltos: u32,
    /// El mouse está en la música: desde cuándo, y la última vez que se lo vio ahí. `YA_TOCO` es que no suba nada hasta que salga.
    pub escucha: Option<(u64, u64)>,
    /// Si con las otras subió el nombre entero. Queda como estaba al subir: que aparezca después las correría de lugar.
    nombre_entero: Option<bool>,
    /// El último que estuvo en la pastilla: es lo que se ve mientras ella vuelve a la fila.
    ultimo: Option<Arc<Disco>>,
    /// Cuántas veces tomó el teclado.
    escrituras: u32,
    /// Cuándo se clavó en la memoria lo que ya había usado.
    clavada: u64,
}

/// Un renglón de un punto en el borde de abajo de la pantalla, donde hay algo que levantar. Tocarlo lo levanta: nadie tiene que andar mirando el mouse.
#[derive(Default)]
struct Umbral {
    h: isize,
    /// Los pedazos, de dónde a dónde, en puntos de la pantalla.
    donde: Vec<(i32, i32)>,
    pantalla: (i32, i32),
    visible: bool,
}

/// Sube con cada latido: es cómo se sabe que la barra contesta.
pub static PULSO: AtomicU32 = AtomicU32::new(0);

/// Pasó adelante una ventana que ocupa toda la pantalla, y una pide atención.
const A_LA_FUERZA: u32 = HSHELL_WINDOWACTIVATED | HSHELL_HIGHBIT;
const TITILA: u32 = HSHELL_REDRAW | HSHELL_HIGHBIT;

/// Un dato con coma, como se escribe acá.
pub fn con_coma(n: f64) -> String {
    format!("{n:.1}").replace('.', ",")
}

impl Isla {
    // --- cómo se ve ---

    pub fn dibujar_barra(&mut self, l: &mut Lienzo) {
        let y = ALTO - ENTRE - MUELLE + if self.b.abierta { 0. } else { HUNDIDA };
        let w = l.va("ancho", self.fila().largo(), if self.b.abierta { RESORTE } else { Forma::Ya }).round();
        let x = ((ANCHO - w) / 2.).round();
        self.islita(l, "medio", Marco::nuevo(x, y, w, MUELLE), 30., |l| self.apps(l));
        // La pastilla sale del ícono de su programa, y cuando no queda ninguna vuelve a él. La de uno que no está en la fila crece al lado.
        let t = l.va("pastilla", !self.discos.is_empty() as u8 as f32, if self.b.abierta { RESORTE } else { Forma::Ya });
        if let Some(d) = self.discos.first().or(self.b.ultimo.as_ref().filter(|_| t > 0.01)) {
            let (de, a) = (self.su_lugar(d).map_or(x - ENTRE - MUELLE, |c| x + c - (MUELLE - CELDA) / 2.), x - ENTRE - DISCO);
            let m = Marco::nuevo((de + (a - de) * t).round(), y, (MUELLE + (DISCO - MUELLE) * t).round(), MUELLE);
            let va = |l: &mut Lienzo| self.pastilla(l, d, DISCO);
            let c = self.islita(l, "disco", m, 26., |l| if m.w < DISCO { l.recortado(Marco::nuevo(1., 1., m.w - 2., TAPA), 19., va) } else { va(l) });
            (c.nace, c.se_va) = (Some(ASOMA), Some(ASOMA));
        }
        self.islita(l, "maquina", Marco::nuevo((x - t * (ENTRE + DISCO)).round() - ENTRE - MAQUINA, y, MAQUINA, MUELLE), 23., |l| self.maquina(l));
        self.islita(l, "reloj", Marco::nuevo(x + w + ENTRE, y, 108., MUELLE), 26., |l| self.reloj(l));
        let mandos = self.mandos();
        self.islita(l, "mandos", Marco::nuevo(x + w + 2. * ENTRE + 108., y, 14. + 44. * mandos.len() as f32, MUELLE), 23., |l| self.los_mandos(l, &mandos));

        if let Some((a, x, y)) = self.la_mano() {
            l.capa(("en la mano", a.id), Marco::nuevo(x, y, CELDA, CELDA), 0., |l| Self::cara(l, a, 31.));
        }

        let mut o = l.otro();
        if self.b.abierta && (self.d.encima || self.d.sale.is_some()) {
            let m = self.en_la_barra(self.la_red());
            o.capa("red", m, 0., |l| l.caja(Marco::nuevo(0., 0., m.w, m.h), 0., Tinta(0x01000000)));
        }
        // Lo que cuelga va atrás: el menú de su pastilla cae encima, y ahí se lo toca.
        self.dibujar_colgada(&mut o);
        self.dibujar_celu(&mut o);
        self.dibujar_procesos(&mut o, l.lugar_de("maquina").unwrap_or_default());
        if self.b.abierta {
            let sobre = match &self.b.sobre {
                Some(Sobre::Boton(q)) => l.lugar(q),
                Some(Sobre::Islita(c)) => l.lugar_de(*c),
                Some(Sobre::Punto(x, _)) => Some(Marco::nuevo(*x, 0., 0., 0.)),
                None => None,
            };
            let medio = sobre.map_or(ANCHO / 2., |m| m.x + m.w / 2.).round();
            let entero = self.discos.first().is_some_and(|d| !self.se_lee(l, d));
            self.b.nombre_entero = (self.b.arriba == Arriba::Musica).then(|| self.b.nombre_entero.filter(|_| self.discos.len() > 1).unwrap_or(entero));
            match self.b.arriba {
                Arriba::Nada => {}
                Arriba::Ventanas(id) => self.sus_ventanas(&mut o, id, medio),
                Arriba::Menu(de) => self.menu(&mut o, de, medio),
                Arriba::Musica => self.las_otras(&mut o, x - ENTRE),
                Arriba::Panel(p) => self.panel(&mut o, l, p, medio),
            }
        }
        l.debajo(o);
        self.d.vuela = None;
    }

    /// Todas suben juntas, la del medio un poco más rápido: se siente como una ola y no como un bloque.
    fn islita<'a>(&self, l: &'a mut Lienzo, clave: &'static str, m: Marco, fuerza: f32, f: impl FnOnce(&mut Lienzo)) -> &'a mut Capa {
        let c = l.tarjeta(clave, m, 20., f);
        c.mueve.1 = if self.b.abierta { Forma::Resorte(fuerza, 0.82) } else { Forma::Arranca(130.) };
        c
    }
    /// El fondo del botón que tiene el mouse encima. Es uno solo por islita: se desliza de uno a otro.
    fn resalte(l: &mut Lienzo, clave: &'static str, m: Option<Marco>) {
        if let Some(m) = m {
            let c = l.capa((clave, 1), m, 0., |l| l.caja(Marco::nuevo(0., 0., m.w, m.h), 13., PRENDIDA));
            (c.mueve.0, c.nace, c.se_va) = (VIVO, Some(ASOMA), Some(ASOMA));
        }
    }

    fn maquina(&self, l: &mut Lienzo) {
        let q = Que::Maquina;
        let Medidas { cpu, placa, ram, sin_nvidia } = self.medidas;
        l.vivo(Marco::nuevo(8., 8., 152., 46.), 13., q.clone(), if sin_nvidia { "Procesador, memoria y procesos" } else { "Procesador, placa de video, memoria y procesos" });
        let al = l.peso(&q);
        let mut dato = |x, w, nombre, valor: String, mucho| {
            l.texto_en(Marco::nuevo(x, 15., w, 15.), nombre, letra(11.), SUAVE.al(al), Al::Medio);
            l.texto_en(Marco::nuevo(x, 30., w, 17.), &valor, fuerte(13.), if mucho { ACENTO } else { TEXTO }.al(al), Al::Medio);
        };
        let (a, b) = if sin_nvidia { (28., 82.) } else { (15., 95.) };
        for (x, nombre, n) in [(a, "CPU", cpu), (55., "GPU", placa)].into_iter().take(if sin_nvidia { 1 } else { 2 }) {
            dato(x, 40., nombre, n.map_or(String::new(), |n| format!("{n}%")), n >= Some(90));
        }
        dato(b, 58., "RAM", format!("{} GB", con_coma(ram)), false);
    }

    /// Lo que suena en un lugar. La tapa llega a los bordes y el fondo se va llenando con el tema, desde donde ella termina.
    fn pastilla(&self, l: &mut Lienzo, d: &Disco, w: f32) {
        let (id, en) = (d.id(), d.en());
        // Cambió el tema: lo nuevo aparece de a poco.
        let v = l.va_desde((if w == DISCO { "tema" } else { "otro tema" }, d.firma()), 0., 1., Forma::Recta(220.));
        l.recortado(Marco::nuevo(1., 1., w - 2., TAPA), 19., |l| {
            l.caja(Marco::nuevo(1. + TAPA, 1., ((w - 2. - TAPA) * d.avance()).round(), TAPA), 0., d.tinta.unwrap_or(PRENDIDA));
            let m = Marco::nuevo(1., 1., TAPA, TAPA);
            match &d.tapa {
                Some(f) => l.cosa(Cosa::Foto(m, 0., f.clone(), v)),
                None => {
                    l.caja(m, 0., PRENDIDA);
                    match self.app_de(d).and_then(|a| a.icono.as_ref()) {
                        Some(i) => l.foto(m.con(-16.), 0., i),
                        None => l.dibujo(m, if d.aparato().is_empty() { "\u{E8D6}" } else { d.aparato() }, 20., SUAVE),
                    }
                }
            }
        });
        let botones = [(w - 75., 23., Boton::Anterior, "Tema anterior", "\u{E892}"), (w - 52., 26., Boton::Seguir, "Pausa", if d.suena { "\u{E769}" } else { "\u{E768}" }), (w - 26., 23., Boton::Otro, "Tema siguiente", "\u{E893}")];
        let hasta = botones.iter().find(|b| d.puede(b.2)).map_or(w - 8., |b| b.0);
        let q = Que::Musica(id, Boton::Ir);
        if d.puede(Boton::Ir) {
            l.toca(Marco::nuevo(1., 1., TAPA, TAPA), q.clone(), format!("Lo que suena{en}"), Papel::Boton);
            l.vivo(Marco::nuevo(64., 8., hasta - 64., 46.), 13., q.clone(), format!("Lo que suena{en}"));
        }
        let al = l.peso(&q) * v * if d.puede(Boton::Seguir) { 1. } else { 0.5 };
        let quien = if d.de_siempre() && self.c.abriendo() { "Abriendo…" } else { &d.quien };
        let (ancho, aparato) = (hasta - 75., if d.tapa.is_some() { d.aparato() } else { "" });
        if quien.is_empty() && aparato.is_empty() {
            l.texto_en(Marco::nuevo(71., 8., ancho, 45.), &d.tema, fuerte(13.), TEXTO.al(al), Al::Izq);
        } else {
            l.texto_en(Marco::nuevo(71., 14., ancho, 17.), &d.tema, fuerte(13.), TEXTO.al(al), Al::Izq);
            l.texto_en(Marco::nuevo(71., 31., ancho, 15.), aparato, dibujo(12.), SUAVE.al(al), Al::Izq); // suena allá
            let corre = if aparato.is_empty() { 0. } else { APARATO };
            l.texto_en(Marco::nuevo(71. + corre, 31., ancho - corre, 15.), quien, letra(11.5), SUAVE.al(al), Al::Izq);
        }
        for (x, w, b, nombre, cual) in botones.into_iter().filter(|b| d.puede(b.2)) {
            let (m, q) = (Marco::nuevo(x, 8., w, 46.), Que::Musica(id, b));
            l.vivo(m, 13., q.clone(), format!("{nombre}{en}"));
            let al = l.peso(&q);
            l.dibujo(m, cual, 14., TEXTO.al(al));
        }
    }
    /// Lo que sube de la pastilla: el nombre entero, si en ella no entraba, y una como ella por cada otro lado donde hay algo para escuchar.
    fn las_otras(&self, l: &mut Lienzo, hasta: f32) {
        let Some((d, otras)) = self.discos.split_first() else { return };
        let (mut y, largo) = (PISO, LARGA.min(self.hasta_el_rincon()).max(ANGOSTA));
        let brota = |c: &mut Capa| (c.mueve, c.nace, c.se_va) = ((RESORTE, RESORTE), Some(BROTA), Some(ASOMA));
        if self.b.nombre_entero == Some(true) {
            let quien = if d.quien.is_empty() { String::new() } else { format!("   {}", d.quien) };
            let al = if d.puede(Boton::Seguir) { 1. } else { 0.5 };
            let w = (l.mide(&d.tema, letra(13.)) + l.mide(&quien, letra(13.)) + 31.).min(largo).round();
            y -= 36.;
            brota(l.tarjeta(("música", 0), Marco::nuevo(hasta - w, y, w, 36.), 18., |l| l.texto_doble(Marco::nuevo(15., 1., w - 30., 34.), (&d.tema, TEXTO.al(al)), (&quien, SUAVE.al(al)), letra(13.))));
            y -= ENTRE;
        }
        for d in otras {
            y -= MUELLE;
            brota(l.tarjeta(("música", d.id()), Marco::nuevo(hasta - largo, y, largo, MUELLE), 20., |l| self.pastilla(l, d, largo)));
            y -= ENTRE;
        }
    }
    /// Lo que hay de la punta derecha de la pastilla al calendario, si está.
    fn hasta_el_rincon(&self) -> f32 {
        if self.h.asomada { self.donde("disco").der() - self.el_rincon().der() - ENTRE } else { f32::MAX }
    }
    /// Si el tema y el artista se leen enteros en la pastilla.
    fn se_lee(&self, l: &Lienzo, d: &Disco) -> bool {
        let libre = if d.puede(Boton::Anterior) { 67. } else if d.puede(Boton::Seguir) { 90. } else { 134. };
        l.mide(&d.tema, fuerte(13.)) <= libre && l.mide(&d.quien, letra(11.5)) <= libre - if d.tapa.is_none() || d.aparato().is_empty() { 0. } else { APARATO }
    }

    fn apps(&self, l: &mut Lienzo) {
        let en = |x: f32| Marco::nuevo(x, 8., CELDA, CELDA);
        let lugar = |i: usize| en(8. + (CELDA + 2.) * i as f32);
        let ((fijas, sueltas), fila, casa) = (self.a_la_vista(), self.fila(), de_la_casa());
        let encima = match &l.encima {
            Some(Que::App(id)) => fijas.iter().position(|a| a.id == *id).map(|i| en(fila.lugar(true, i))).or_else(|| sueltas.iter().position(|a| a.id == *id).map(|i| en(fila.lugar(false, i)))),
            Some(q) => casa.iter().position(|x| x == q).map(lugar),
            None => None,
        };
        Self::resalte(l, "medio, encima", encima);
        for (i, q) in casa.into_iter().enumerate() {
            let (nombre, prendido) = match q {
                Que::Escritorio => ("Escritorio", ventanas::en_escritorio(hw(self.b.adelante))),
                Que::Buscar => ("Buscar", false),
                Que::Che => ("Che", self.en_charla()),
                _ => ("Celular", self.p.viendo),
            };
            l.capa(("de la casa", i as u64), lugar(i), 0., |l| {
                let m = Marco::nuevo(0., 0., CELDA, CELDA);
                if !l.toca(m, q.clone(), nombre, Papel::Boton) && prendido {
                    l.caja(m, 13., PRENDIDA);
                }
                let t = TEXTO.al(l.peso(&q));
                match q {
                    Que::Escritorio => cuatro(l, 14.25, 14.25, 17.5, t),
                    Que::Buscar => lupa(l, 13., 13., t),
                    Que::Che => l.cosa(Cosa::Camino(habla::CUERDA, ((CELDA - 24.) / 2., (CELDA - 24.) / 2.), 1., t, 2.1)),
                    _ => telefonito(l, 13., 13., t),
                }
            });
        }
        for (i, a) in fijas.iter().enumerate() {
            self.celda(l, a, en(fila.lugar(true, i)));
        }
        if fila.raya {
            let c = l.capa("raya", Marco::nuevo(fila.de_la_raya(), 18., 1., 26.), 0., |l| l.caja(Marco::nuevo(0., 0., 1., 26.), 0., RAYA));
            (c.mueve.0, c.nace, c.se_va) = (RESORTE, Some(ASOMA), Some(ASOMA));
        }
        for (i, a) in sueltas.iter().enumerate() {
            self.celda(l, a, en(fila.lugar(false, i)));
        }
        // De lo que viene de otra ventana, en el lugar que se abrió se ve apagado cómo va a quedar.
        if let (None, Some(a), Some(x)) = (self.d.en_la_mano, &self.d.llevo, fila.del_hueco()) {
            let c = l.capa("asomo", en(x), 0., |l| Self::cara(l, a, 28.));
            (c.opacidad, c.nace, c.se_va) = (if self.d.en_hueco { 0.5 } else { 0. }, Some(ASOMA), Some(ASOMA));
        }
    }
    /// El dibujo de una app o, si no tiene, la primera letra de su nombre.
    fn cara(l: &mut Lienzo, a: &App, lado: f32) {
        let lado = l.va(("cara", a.id), lado, VIVO);
        match &a.icono {
            Some(i) => l.foto(Marco::nuevo((CELDA - lado) / 2., (CELDA - lado) / 2., lado, lado), 0., i),
            None if a.cargado => l.texto_en(Marco::nuevo(0., 0., CELDA, CELDA), &a.nombre.chars().next().map_or("?".into(), |c| c.to_uppercase().to_string()), fuerte(16.), TEXTO, Al::Medio),
            None => {}
        }
    }
    fn celda(&self, l: &mut Lienzo, a: &App, m: Marco) {
        let q = Que::App(a.id);
        let (activa, aprieta) = (a.ventanas.contains(&self.b.adelante), l.aprieta.as_ref() == Some(&q));
        let c = l.capa(("app", a.id), m, 0., |l| {
            let m = Marco::nuevo(0., 0., CELDA, CELDA);
            let si = l.toca(m, q.clone(), a.nombre.clone(), Papel::Boton);
            if activa && !si {
                l.caja(m, 13., PRENDIDA);
            }
            Self::cara(l, a, if aprieta { 26. } else if si { 31. } else { 28. });
            if !a.ventanas.is_empty() {
                let w = l.va_desde(("abierta", a.id), 0., if activa { 14. } else { 4. }, VIVO);
                l.caja(Marco::nuevo((CELDA - w) / 2., 42., w, 3.), 1.5, if a.titila { ACENTO } else if activa { TEXTO } else { SUAVE });
            }
        });
        // La que se acaba de soltar viene desde donde estaba el mouse; la que se agarra se va con él.
        let viene = self.d.vuela.filter(|v| v.0 == a.id).map_or(BROTA, |(_, (x, y))| Gesto { x, y, escala: 1., opacidad: 1. });
        (c.mueve.0, c.nace, c.se_va) = (RESORTE, Some(viene), (!aprieta).then_some(ASOMA));
    }

    fn reloj(&self, l: &mut Lienzo) {
        let q = Que::Reloj;
        l.vivo(Marco::nuevo(8., 8., 92., 46.), 13., q.clone(), "Fecha y hora");
        let al = l.peso(&q);
        let t = unsafe { GetLocalTime() };
        l.texto_en(Marco::nuevo(8., 14., 92., 16.), &format!("{:02}/{:02}/{}", t.wDay, t.wMonth, t.wYear), letra(12.), SUAVE.al(al), Al::Medio);
        let (hora, afuera, f) = (format!("{:02}:{:02}", t.wHour, t.wMinute), &self.afuera, fuerte(13.5));
        let a = l.mide(&hora, f);
        let b = if afuera.is_empty() { 0. } else { 7. + l.mide(afuera, f) };
        let x = 8. + ((92. - a - b) / 2.).round();
        l.texto_en(Marco::nuevo(x, 30., a, 18.), &hora, f, TEXTO.al(al), Al::Izq);
        l.texto_en(Marco::nuevo(x + a + 7., 30., (b - 7.).max(0.), 18.), afuera, f, SUAVE.al(al), Al::Izq);
    }

    /// Blanco, prendido; apagado, lo que está apagado. El Wi-Fi y el volumen dicen además cuánto hay.
    fn los_mandos(&self, l: &mut Lienzo, son: &[Mando]) {
        let lugar = |i: usize| Marco::nuevo(8. + 44. * i as f32, 8., 42., 46.);
        let encima = son.iter().position(|m| l.encima == Some(Que::Mando(*m)));
        Self::resalte(l, "mandos, encima", encima.map(lugar));
        l.capa("mandos, dibujos", Marco::nuevo(0., 0., 14. + 44. * son.len() as f32, MUELLE), 0., |l| {
            for (i, m) in son.iter().enumerate() {
                let q = Que::Mando(*m);
                l.toca(lugar(i), q.clone(), m.nombre(), Papel::Boton);
                let (cual, si) = m.como_esta(&self.equipo);
                let v = l.va(("mando", i as u64), if si { 1. } else { 0.4 }, Forma::Recta(120.));
                let t = TEXTO.al(v * l.peso(&q));
                l.dibujo(lugar(i), cual, 17., t);
            }
        });
    }
    /// Si la pantalla no se maneja desde Windows, el brillo no está.
    pub fn mandos(&self) -> Vec<Mando> {
        Mando::TODOS.into_iter().filter(|m| *m != Mando::Brillo || self.equipo.brillo.is_some()).collect()
    }

    /// Las fijas y las demás. La del programa que está en la pastilla no se repite acá, y la que está en la mano no está en la fila.
    pub fn a_la_vista(&self) -> (Vec<&App>, Vec<&App>) {
        let casa = self.discos.first().filter(|d| d.navegador.is_none()).and_then(|d| self.app_de(d)).map(|a| a.id);
        let (fijas, mut sueltas): (Vec<&App>, Vec<&App>) = self.ventanas.apps.iter().filter(|a| Some(a.id) != casa && !self.d.lleva(a.id) && !self.esta_en_la_musica(a)).partition(|a| a.fija);
        sueltas.truncate(SUELTAS);
        (fijas, sueltas)
    }
    /// El de siempre, abierto, está en la música aunque en la pastilla haya otro. Si tiene una ventana suelta va también con las demás, que si no se pierde.
    fn esta_en_la_musica(&self, a: &App) -> bool {
        a.clave == musica::siempre().to_lowercase() && self.discos.iter().any(|d| d.de_siempre()) && a.ventanas.iter().all(|h| self.c.puesta && *h == self.c.ventana)
    }
    /// Dónde está en la fila, o dónde iría, el ícono fijo de lo que suena.
    fn su_lugar(&self, d: &Disco) -> Option<f32> {
        let (a, fijas) = (self.app_de(d).filter(|a| a.fija && d.navegador.is_none())?, self.a_la_vista().0);
        let antes = self.ventanas.apps.iter().take_while(|x| x.id != a.id).filter(|x| fijas.iter().any(|f| f.id == x.id)).count();
        Some(self.fila().lugar(true, antes))
    }
    /// El medio de la pastilla en la pantalla, cuando la barra termina de acomodarse.
    pub fn percha(&self) -> f32 {
        (self.pantalla().0 - self.fila().largo() - DISCO) / 2. - ENTRE
    }
    /// La app de lo que suena acá: su programa, o el navegador donde está la página.
    pub fn icono_de_siempre(&self) -> Option<&Arc<Foto>> {
        let clave = musica::siempre().to_lowercase();
        self.ventanas.apps.iter().find(|a| a.clave == clave)?.icono.as_ref()
    }
    fn app_de(&self, d: &Disco) -> Option<&App> {
        let clave = d.app.to_lowercase();
        self.ventanas.apps.iter().filter(|_| d.donde == Donde::Aca).find(|a| a.clave == clave || d.navegador.is_some_and(|n| a.exe.ends_with(&format!("\\{n}"))))
    }

    /// Cuáles son, para ir a una o cerrarla.
    fn sus_ventanas(&mut self, l: &mut Lienzo, id: u64, medio: f32) {
        let son: Vec<isize> = self.ventanas.app(id).map_or(vec![], |a| a.ventanas.iter().take(10).copied().collect());
        if son.is_empty() {
            self.b.arriba = Arriba::Nada;
        }
        for (i, h) in son.iter().rev().enumerate() {
            let t = sistema::titulo(hw(*h));
            let w = l.mide(&t, letra(13.)).min(420.);
            let c = l.tarjeta(("ventana", *h as u64), Marco::nuevo((medio - (w + 61.) / 2.).round(), PISO - 36. - 44. * i as f32, w + 61., 36.), 18., |l| {
                let q = Que::Ventana(*h);
                l.vivo(Marco::nuevo(1., 1., w + 24., 34.), 17., q.clone(), t.clone());
                let al = l.peso(&q);
                l.texto_en(Marco::nuevo(15., 1., w, 34.), &t, letra(13.), TEXTO.al(al), Al::Izq);
                let q = Que::CerrarVentana(*h);
                l.vivo(Marco::nuevo(w + 25., 1., 35., 34.), 17., q.clone(), format!("Cerrar {t}"));
                let (x, t) = (w + 37.5, SUAVE.al(l.peso(&q)));
                l.cosa(Cosa::Trazo(vec![(x, 14.), (x + 8., 22.)], t, 1.4));
                l.cosa(Cosa::Trazo(vec![(x + 8., 14.), (x, 22.)], t, 1.4));
            });
            (c.mueve, c.nace, c.se_va) = ((RESORTE, RESORTE), Some(BROTA), Some(ASOMA));
        }
    }

    fn menu(&mut self, l: &mut Lienzo, de: Option<u64>, medio: f32) {
        let piso = if let Some(Sobre::Punto(_, y)) = self.b.sobre { y - 4. } else { PISO };
        let van: Vec<(String, Orden)> = match de {
            None if self.b.sobre == Some(Sobre::Boton(Que::Che)) => {
                let oye = nombre::prendido();
                vec![(if oye { "No oír «Che»" } else { "Oír «Che»" }.into(), Orden::OirChe(!oye))]
            }
            None => vec![("Barra de Windows".into(), Orden::BarraDeWindows)],
            Some(id) => {
                let Some(a) = self.ventanas.app(id) else {
                    self.b.arriba = Arriba::Nada;
                    return;
                };
                let (n, mut v) = (a.ventanas.len(), vec![]);
                let de_otra = piso != PISO; // la que se tocó se fue con las demás: hay que decir de quién es
                if colgada::hay() && a.clave == musica::siempre().to_lowercase() {
                    if self.c.puesta || !self.c.a_la_vista() {
                        v.push((if de_otra { format!("{} en grande", a.nombre) } else { "Ventana grande".into() }, Orden::Grande)); // la chica es la de tocar la pastilla
                    }
                    if self.c.ventana != 0 {
                        v.push((format!("Cerrar {}", a.nombre), Orden::CerrarLaColgada));
                    } else if a.fija && !self.esta_en_la_musica(a) {
                        v.push(("Sacar de la barra".into(), Orden::Sacar(id)));
                    }
                } else {
                    let se_abre = !a.abrir.is_empty(); // un sitio está mientras está su ventana
                    if n == 0 && se_abre {
                        v.push(("Abrir".into(), Orden::Abrir(id)));
                    } else if se_abre && a.varias() {
                        v.push(("Ventana nueva".into(), Orden::Nueva(id)));
                    }
                    if se_abre {
                        v.push(if a.fija { ("Sacar de la barra".into(), Orden::Sacar(id)) } else { ("Dejar en la barra".into(), Orden::Dejar(id)) });
                    }
                    if n > 0 {
                        v.push((if de_otra { format!("Cerrar {}", a.nombre) } else if n == 1 { "Cerrar".into() } else { format!("Cerrar las {n}") }, Orden::Cerrar(id)));
                    }
                }
                v
            }
        };
        opciones(l, ("menú", de.unwrap_or(0)), (14., FONDO), van.into_iter().map(|(t, o)| (t, Que::Orden(o))).collect(), |w, h| (medio - w / 2., piso - h));
    }

    // --- subir y bajar ---

    pub fn abrir(&mut self, si: bool) {
        self.b.estuvo = ahora();
        (self.b.arriba, self.b.escucha) = (Arriba::Nada, None);
        self.ver_procesos(false);
        self.ensuciar(BARRA);
        if si == self.b.abierta {
            return;
        }
        self.b.abierta = si;
        if !si {
            self.soltar_teclado(false);
        }
        self.asomar(si);
        medidas::mirar(si);
        self.mirar_cerca(si);
        self.latir_cada(if si { 500 } else { 1000 });
        self.ver_la_esquina();
        if si {
            avisos::mirar_ya();
            musica::elegir();
            otras::apurar();
            equipo::leer(false);
            catalogo::refrescar();
            self.vistas[BARRA].ver(true);
        } else {
            self.encima = None;
            self.dentro_de(160, |i| {
                if !i.b.abierta && !i.algo_cuelga() {
                    i.vistas[BARRA].ver(false);
                    // Recién usada tiene todo adentro. Cinco minutos después puede haber algo más.
                    if i.b.clavada == 0 || ahora() > i.b.clavada + 300_000 {
                        i.b.clavada = ahora();
                        aparte(sistema::clavar);
                    }
                }
            });
        }
    }
    /// Tocó el borde de abajo. Con algo a pantalla completa, o llevando otra cosa con el mouse, no era para la barra.
    pub fn toco_el_borde(&mut self) {
        if self.b.abierta {
            return self.asomar(true);
        }
        let aprieta = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].into_iter().any(sistema::apretada);
        if !aprieta && !self.l.visible && !self.q.visible && self.b.de_windows.is_none() {
            self.b.llena = ventanas::pantalla_llena(sistema::adelante(), &self.b.yo);
            if !self.b.llena {
                self.abrir(true);
            }
        }
    }

    /// De la primera islita a la última, con el aire del medio adentro: pasar de una a otra no la guarda.
    pub fn de_punta(&self) -> Marco {
        let (a, b) = (self.donde("maquina"), self.donde("mandos"));
        Marco::nuevo(a.x, b.y, b.der() - a.x, MUELLE)
    }
    /// El lugar de una capa de la barra en la pantalla, en nuestros puntos. Si no está, no mide nada.
    pub fn donde(&self, clave: impl Into<Clave>) -> Marco {
        let (v, k) = (&self.vistas[BARRA], self.vistas[BARRA].k);
        v.donde(clave).map_or(Marco::default(), |m| Marco::nuevo(m.x / k, m.y / k, m.w / k, m.h / k))
    }

    /// Con la barra arriba, cada tanto. Sacar el mouse la guarda enseguida.
    pub fn mirar_mouse(&mut self) {
        if !self.b.abierta {
            return;
        }
        let ((x, y), (_, alto), ya) = (self.raton(), self.pantalla(), ahora());
        // Siempre, aunque ahora no importe: contesta por lo que pasó desde la última vez, y el clic que abrió la lista fue adentro.
        let toco = [VK_LBUTTON, VK_RBUTTON].map(sistema::se_apreto).contains(&true);
        // Lo soltó y nunca llegó el aviso. Dos veces seguidas: la primera puede estar llegando.
        self.b.sueltos = if self.apretado.is_some() && !sistema::apretada(VK_LBUTTON) { self.b.sueltos + 1 } else { 0 };
        if self.b.sueltos > 1 {
            self.se_perdio();
        }
        if self.escribiendo().is_some() {
            self.b.estuvo = ya; // mover el mouse no le guarda nada
            self.asomar_musica(x, y);
            return;
        }
        if self.espera_lo_que_lleva(y) {
            self.b.estuvo = ya;
            return;
        }
        if !self.d.encima && matches!(self.b.arriba, Arriba::Nada | Arriba::Ventanas(_) | Arriba::Musica) {
            self.asomar_tiras();
        }
        self.asomar_musica(x, y);
        let barra = self.de_punta();
        if barra.tiene(x, y) || self.en_el_borde() {
            self.asomar(true); // en el escritorio la barra se queda y el rincón vuelve al pasar
        }
        let cerca = |m: &Marco| m.w > 0. && m.con(16.).tiene(x, y);
        let en_lo_levantado = self.vistas[BARRA].capas.iter().filter(|c| c.padre.is_none() && c.maciza).map(|c| c.clave).collect::<Vec<_>>().into_iter().any(|c| {
            let k = self.vistas[BARRA].k;
            self.vistas[BARRA].donde(c).is_some_and(|m| cerca(&Marco::nuevo(m.x / k, m.y / k, m.w / k, m.h / k)))
        });
        if self.apretado.is_some() || cerca(&barra) || en_lo_levantado || cerca(&self.la_pila()) || self.en_el_rincon(x, y) || self.h.asomada && y >= alto - FRANJA {
            self.b.estuvo = ya;
            return;
        }
        // La lista espera un segundo, por si se salió sin querer; un clic afuera la guarda ya. De camino al rincón, menos.
        let de_camino = self.h.asomada && x < barra.x && y >= alto - hora::ALTO + hora::HOJA.y - self.h.sube;
        if ya - self.b.estuvo < if self.t.viendo { if toco { 0 } else { 1000 } } else if de_camino { 450 } else { 60 } {
            return;
        }
        if ventanas::en_escritorio(sistema::adelante()) {
            // En el escritorio no tapa nada: se queda.
            self.asomar(false);
            self.ver_procesos(false);
            if self.b.arriba != Arriba::Nada {
                self.b.arriba = Arriba::Nada;
                self.ensuciar(BARRA);
            }
        } else {
            self.abrir(false);
        }
    }

    /// El mouse se quedó en la pastilla: suben el nombre entero y las otras. Al salir se guardan, y recién ahí se vuelven a ordenar.
    fn asomar_musica(&mut self, x: f32, y: f32) {
        let (ya, arriba) = (ahora(), self.b.arriba == Arriba::Musica);
        let son: Vec<Clave> = self.vistas[BARRA].capas.iter().map(|c| c.clave).filter(|c| arriba && c.0 == "música").collect();
        if self.donde("disco").tiene(x, y) || son.into_iter().any(|c| self.donde(c).con(ENTRE).tiene(x, y)) {
            self.b.escucha = Some((self.b.escucha.map_or(ya, |e| e.0), ya));
        }
        let Some((desde, vista)) = self.b.escucha else { return };
        let (salio, estorba) = (ya - vista > 200, self.d.algo() || self.d.sale.is_some() || self.t.viendo || self.algo_cuelga() || self.c.abriendo() || self.escribiendo().is_some());
        if estorba {
            self.b.escucha = Some((YA_TOCO, vista));
        }
        if arriba && (salio || estorba) {
            self.b.arriba = Arriba::Nada;
        }
        if salio {
            self.b.escucha = None;
            musica::elegir();
        } else if !arriba && !estorba && self.apretado.is_none() && ya == vista && ya.saturating_sub(desde) >= 160 && matches!(self.b.arriba, Arriba::Nada | Arriba::Ventanas(_) | Arriba::Panel(Panel::Tiras)) {
            self.b.arriba = Arriba::Musica;
        } else if !estorba {
            return;
        }
        self.ensuciar(BARRA);
    }

    /// Ir a una ventana de la isla no es irse a otro lado. A la lupa y a Che sí: es para otra cosa.
    pub fn en_la_isla(&self, h: HWND) -> bool {
        self.b.yo.contains(&(h.0 as isize)) && h != self.vistas[LUPA].h && h != self.vistas[CHE].h
    }
    /// Lo que ocupa el rincón en la pantalla: la hoja y lo que tiene apilado.
    fn el_rincon(&self) -> Marco {
        let (v, k) = (&self.vistas[RINCON], self.vistas[RINCON].k);
        let m = v.capas.iter().filter(|c| c.maciza).filter_map(|c| v.donde(c.clave)).fold(Marco::default(), |a, b| a.junto(&b));
        Marco::nuevo(m.x / k, m.y / k, m.w / k, m.h / k)
    }
    /// Si un renglón se achica o se va abajo del mouse, la barra no se va con él: hasta que uno sale cuenta hasta dónde había llegado.
    fn en_el_rincon(&mut self, x: f32, y: f32) -> bool {
        let m = self.el_rincon().junto(&self.h.ocupo);
        let si = self.h.asomada && !self.h.tapada && m.con(24.).tiene(x, y);
        self.h.ocupo = if si { m } else { Marco::default() };
        si
    }
    /// Lo que depende de cuánto mide la barra. Si llega hasta el rincón, él se para más arriba; la lista de procesos, mientras está, lo corre de la vista.
    pub fn rodear(&mut self) {
        self.mover_umbral();
        self.correr_la_esquina();
        let (barra, lista) = (self.donde("maquina"), self.donde("procesos"));
        let sube = if barra.w > 0. && barra.x - ENTRE < hora::HOJA.der() { 2. * ENTRE + MUELLE - 12. } else { 0. };
        let subio = self.vistas[BARRA].capas.iter().filter(|c| c.clave.0 == "música").map(|c| c.m.x).fold(f32::MAX, f32::min);
        let tapada = lista.w > 0. && lista.x - ENTRE < self.el_rincon().der() || subio < self.el_rincon().der();
        if (sube, tapada) != (self.h.sube, self.h.tapada) {
            (self.h.sube, self.h.tapada) = (sube, tapada);
            self.ensuciar(RINCON);
        }
    }

    // --- escribir ---

    /// La isla no agarra el teclado: lo tiene la ventana que uno está usando. Donde hay que escribir algo se lo pide un momento, y al terminar se lo
    /// devuelve.
    pub fn tomar_teclado(&mut self, v: usize) {
        self.b.escrituras += 1;
        let h = self.vistas[v].h.0 as isize;
        self.despues.push(Box::new(move || sistema::traer(hw(h))));
        self.ensuciar(v);
    }
    /// Cuál de las veces que tomó el teclado es ésta, si lo tiene.
    pub fn escribiendo(&self) -> Option<u32> {
        (self.h.escribe || self.a.clave.is_some()).then_some(self.b.escrituras)
    }
    pub fn soltar_teclado(&mut self, vuelve: bool) {
        if self.escribiendo().is_none() {
            return;
        }
        (self.h.escribe, self.a.clave, self.b.estuvo) = (false, None, ahora());
        self.ensuciar(BARRA);
        self.ensuciar(RINCON);
        if vuelve {
            self.volver();
        }
    }

    // --- lo que se toca ---

    pub fn tocar(&mut self, q: Que) {
        match q {
            Que::Carril(_) | Que::Clave | Que::PantallaDelCelu => {}
            Que::Buscar => self.abrir_lupa(""),
            Que::Che => self.abrir_che(),
            Que::Celular => self.ver_celu(),
            Que::L(q) => return self.tocar_lupa(q),
            Que::H(q) => return self.tocar_hora(q),
            Que::C(q) => return self.tocar_che(q),
            Que::A(q) => return self.tocar_aviso(q),
            Que::Maquina => self.ver_procesos(!self.t.viendo),
            Que::Tarea(_) | Que::HacerTarea(_) | Que::SiTerminar | Que::NoTerminar => self.tocar_tarea(q),
            Que::Musica(id, b) => {
                if let Some(d) = self.discos.iter().find(|d| d.id() == id).cloned()
                    && !musica::tocar(&d, b)
                {
                    self.ir_al_disco(&d);
                }
            }
            Que::Escritorio => self.ir_al_escritorio(),
            Que::App(id) => self.ir_a_la_app(id),
            Que::Reloj => self.levantar(Panel::Energia, Sobre::Boton(Que::Reloj)),
            Que::Mando(m) => self.tocar_mando(m),
            Que::Ventana(h) => {
                self.abrir(false);
                self.despues.push(Box::new(move || sistema::traer(hw(h))));
            }
            Que::CerrarVentana(h) => sistema::cerrar(hw(h)),
            Que::Orden(o) => self.obedecer(o),
            q => self.tocar_ajuste(q),
        }
        self.ensuciar(BARRA);
    }
    fn ir_a_la_app(&mut self, id: u64) {
        let Some(a) = self.ventanas.app(id) else { return };
        let (abre, suyas, f) = (a.abrir.clone(), a.ventanas.clone(), self.b.adelante);
        if a.carpeta {
            return self.abrir_lupa(&abre);
        }
        if colgada::hay() && suyas.is_empty() && a.clave == musica::siempre().to_lowercase() {
            return self.ver_colgada(false);
        }
        self.abrir(false);
        self.despues.push(Box::new(move || ventanas::tocar(abre, suyas, f)));
    }
    /// El programa de siempre, que cuelga de la pastilla; el que lo está tocando; la ventana de la página, o la pantalla del celular.
    fn ir_al_disco(&mut self, d: &Disco) {
        let app = self.app_de(d).map(|a| (a.id, a.ventanas.first().copied()));
        self.b.escucha = self.b.escucha.map(|e| (YA_TOCO, e.1));
        self.b.arriba = Arriba::Nada;
        if d.donde == Donde::Celu {
            self.ver_celu();
        } else if d.de_siempre() && colgada::hay() {
            self.ver_colgada(false);
        } else if d.navegador.is_some() {
            // Con la página en una pestaña tapada no se sabe cuál de sus ventanas es: va la última que se usó.
            let suya = Some(d.ventana).filter(|h| unsafe { IsWindow(Some(hw(*h))) }.as_bool()).or(app.and_then(|a| a.1));
            self.abrir(false);
            self.despues.extend(suya.map(|h| Box::new(move || sistema::traer(hw(h))) as Box<dyn FnOnce()>));
        } else if let Some((id, _)) = app {
            self.ir_a_la_app(id);
        } else {
            let que = format!("{}{}", ventanas::TIENDA, d.app);
            self.abrir(false);
            aparte(move || _ = sistema::abrir(&que, ""));
        }
    }
    /// Va al escritorio y la barra se queda; tocarlo de nuevo vuelve a lo que uno estaba mirando.
    fn ir_al_escritorio(&mut self) {
        let alla = ventanas::en_escritorio(sistema::adelante());
        self.despues.push(Box::new(ventanas::al_escritorio)); // la misma tecla deja todas las ventanas como estaban
        if alla {
            self.dentro_de(250, |i| {
                if sistema::adelante().0 as isize != i.b.suya {
                    i.volver();
                }
            });
        }
    }
    /// A lo último que uno tenía adelante.
    pub fn volver(&mut self) {
        let h = self.b.suya;
        self.despues.push(Box::new(move || {
            if unsafe { IsWindow(Some(hw(h))) }.as_bool() {
                sistema::traer(hw(h));
            }
        }));
    }

    fn obedecer(&mut self, o: Orden) {
        let de = |i: &Isla, id| i.ventanas.app(id).cloned().unwrap_or_default();
        match o {
            Orden::BarraDeWindows => {
                self.abrir(false);
                self.b.de_windows = Some(ahora() + 2000);
                self.ver_umbral();
                self.despues.push(Box::new(|| {
                    ventanas::mostrar_la_de_windows();
                    sistema::tecla_con_windows(VK_B);
                }));
            }
            Orden::OirChe(si) => {
                nombre::prender(si);
                self.b.arriba = Arriba::Nada;
                self.ensuciar(BARRA);
            }
            Orden::Abrir(id) | Orden::Nueva(id) => {
                let a = de(self, id);
                self.abrir(false);
                let con = if !a.ventanas.is_empty() && [r"\firefox.exe", r"\zen.exe"].iter().any(|x| a.exe.ends_with(x)) { "-new-window" } else { "" };
                aparte(move || _ = sistema::abrir(&a.abrir, con));
            }
            Orden::Dejar(id) | Orden::Sacar(id) => {
                self.ventanas.fijar(id, matches!(o, Orden::Dejar(_)));
                self.b.arriba = Arriba::Nada;
                self.pintar_inicio();
                ventanas::refrescar();
            }
            Orden::Grande => {
                self.abrir(false);
                self.ver_colgada(true);
            }
            Orden::CerrarLaColgada => {
                self.guardar_colgada();
                sistema::cerrar(hw(self.c.ventana));
                self.abrir(false);
            }
            Orden::Cerrar(id) => {
                de(self, id).ventanas.into_iter().for_each(|h| sistema::cerrar(hw(h)));
                self.abrir(false);
            }
        }
    }

    pub fn tocar_con_el_derecho(&mut self, v: usize, q: Option<Que>) {
        if v == LUPA {
            return self.derecho_en_la_lupa(q);
        }
        if v == RINCON {
            return self.derecho_en_la_hora(q);
        }
        if q == Some(Que::PantallaDelCelu) {
            return self.atras_en_el_celu();
        }
        if v != BARRA || !self.b.abierta {
            return;
        }
        if let Some(Que::Tarea(id)) = q {
            return self.gestionar(id, true);
        }
        self.c.buscar();
        let en = |i: &Isla, c: &'static str| i.donde(c).tiene(i.raton().0, i.raton().1);
        // En la música, el programa que la toca. El menú de un navegador es para otra cosa.
        let suena = match &q {
            Some(Que::Musica(id, _)) => self.discos.iter().find(|d| d.id() == *id),
            _ => self.discos.first().filter(|_| en(self, "disco")),
        };
        let casa = suena.filter(|d| d.navegador.is_none()).and_then(|d| self.app_de(d)).map(|a| a.id);
        let (de, sobre) = match q {
            Some(Que::App(id)) => (Some(id), Sobre::Boton(Que::App(id))),
            Some(Que::Che) if nombre::hay() => (None, Sobre::Boton(Que::Che)),
            Some(Que::Musica(id, _)) if casa.is_some() && self.discos[1..].iter().any(|d| d.id() == id) => {
                let (x, y) = self.desde_la_barra(self.raton());
                (casa, Sobre::Punto(x, y))
            }
            _ if casa.is_some() => (casa, Sobre::Islita("disco")),
            _ => match ["maquina", "disco", "medio", "reloj", "mandos"].into_iter().find(|c| en(self, c)) {
                Some(c) => (None, Sobre::Islita(c)),
                None => return,
            },
        };
        self.ver_procesos(false);
        (self.b.arriba, self.b.sobre) = (Arriba::Menu(de), Some(sobre));
        self.ensuciar(BARRA);
    }
    pub fn tocar_con_el_del_medio(&mut self, q: Que) {
        if q == Que::PantallaDelCelu {
            self.inicio_en_el_celu();
        } else if let Que::App(id) = q
            && let Some(h) = self.ventanas.app(id).and_then(|a| a.ventanas.first())
        {
            sistema::cerrar(hw(*h));
        }
    }

    /// El mouse entró a un botón. Arriba de una app con varias ventanas se ven cuáles son.
    pub fn entro(&mut self, q: Que) {
        match q {
            Que::App(_) if self.t.viendo => {}
            Que::App(id) => {
                let varias = self.ventanas.app(id).is_some_and(|a| a.ventanas.len() > 1);
                self.b.arriba = if varias { Arriba::Ventanas(id) } else { Arriba::Nada };
                self.b.sobre = Some(Sobre::Boton(Que::App(id)));
                self.ensuciar(BARRA);
            }
            Que::Mando(m) if m.con_tira() && matches!(self.b.arriba, Arriba::Menu(_) | Arriba::Panel(_)) && self.b.arriba != Arriba::Panel(Panel::Tiras) => {
                // De paso, con otra cosa abierta, no se la cambia.
                self.dentro_de(150, move |i| {
                    if i.b.abierta && i.encima == Some((BARRA, Que::Mando(m))) {
                        i.levantar(Panel::Tiras, Sobre::Boton(Que::Mando(m)));
                    }
                });
            }
            // Si se queda encima lo va a tocar: que se vaya despertando.
            Que::Celular => self.dentro_de(140, |i| {
                if i.encima == Some((BARRA, Que::Celular)) {
                    i.preparar_celu();
                }
            }),
            Que::Che => self.dentro_de(140, |i| {
                if i.encima == Some((BARRA, Que::Che)) {
                    i.preparar_che();
                }
            }),
            _ => {}
        }
    }

    // --- lo que se arrastra ---

    pub fn apreto(&mut self, a: &Apretado) {
        self.apreto_afuera_del_menu(Some(&a.que));
        match &a.que {
            Que::Carril(c) => {
                if let Some(r) = self.rollos.get_mut(c) {
                    r.agarrar(a.de.1 - a.m.y);
                }
            }
            Que::Tira(_) => self.arrastro(a, a.de),
            Que::PantallaDelCelu => self.dedo_en_el_celu(a.de, true),
            Que::L(lupa::Toca::Campo) => self.mouse_en_la_lupa(a.de.0 - a.m.x, false),
            Que::H(hora::Toca::Campo) => self.mouse_en_la_nota(a.de.0 - a.m.x, false),
            Que::C(habla::Toca::Campo) => self.mouse_en_che(a.de.0 - a.m.x, false),
            Que::C(habla::Toca::Grande) => self.mouse_en_la_foto(a.de, false),
            Que::Clave => self.mouse_en_la_clave(a.de.0 - a.m.x, false),
            _ => {}
        }
    }
    pub fn apreto_nada(&mut self, v: usize) {
        self.apreto_afuera_del_menu(None);
        if v == CHE {
            self.apreto_al_lado_de_che();
        }
    }
    pub fn arrastro(&mut self, a: &Apretado, p: (f32, f32)) {
        match &a.que {
            Que::Carril(c) => {
                if let Some(r) = self.rollos.get_mut(c) {
                    r.arrastrar(p.1 - a.m.y);
                }
            }
            Que::Tira(m) => self.correr_tira(*m, p.1),
            Que::PantallaDelCelu => return self.dedo_en_el_celu(p, false),
            Que::App(_) | Que::L(lupa::Toca::Punto(..) | lupa::Toca::Hallado(_)) => return self.llevar(a, p),
            Que::A(avisos::Toca::Atender(_) | avisos::Toca::DeApp(_)) | Que::C(habla::Toca::Volver | habla::Toca::Cortar) => return self.correr_aviso(a, p),
            Que::L(lupa::Toca::Campo) => self.mouse_en_la_lupa(p.0 - a.m.x, true),
            Que::H(hora::Toca::Campo) => self.mouse_en_la_nota(p.0 - a.m.x, true),
            Que::C(habla::Toca::Campo) => self.mouse_en_che(p.0 - a.m.x, true),
            Que::C(habla::Toca::Grande) => self.mouse_en_la_foto(p, true),
            Que::Clave => self.mouse_en_la_clave(p.0 - a.m.x, true),
            _ => return,
        }
        self.ensuciar(a.v);
    }
    pub fn solto(&mut self, a: &Apretado) {
        self.levantar_dedo();
        if let Que::Carril(c) = &a.que
            && let Some(r) = self.rollos.get_mut(c)
        {
            r.soltar();
        }
    }
    /// La rueda corre la lista que está abajo del mouse, o el volumen y el brillo.
    pub fn rodar(&mut self, v: usize, x: f32, y: f32, clics: f32) {
        if self.encima == Some((BARRA, Que::PantallaDelCelu)) {
            return self.rueda_en_el_celu(clics);
        }
        if self.rueda_en_la_foto(clics) || v == CHE && self.rueda_en_che(clics) {
            return;
        }
        let lista = self.vistas[v].capas_en(x, y).find_map(|c| (c.clave.1 == 1).then_some(c.clave.0).filter(|c| self.rollos.contains_key(c)));
        if let Some(r) = lista.and_then(|c| self.rollos.get_mut(c)) {
            r.correr(r.corrida - clics * 90.);
            self.soltar_tarea();
        } else if let Some((_, Que::Mando(m) | Que::Tira(m))) = self.encima {
            self.rodar_tira(m, clics);
        }
        self.ensuciar(v);
    }

    // --- lo que avisan los demás ---

    pub fn latir(&mut self) {
        PULSO.fetch_add(1, Ordering::Relaxed);
        if !self.placa.viva() {
            self.ensuciar(BARRA); // lo que se está viendo se perdió, y nadie más lo pide
        }
        if let Some(t) = self.b.de_windows {
            if ventanas::la_de_windows_en_uso() {
                self.b.de_windows = Some(ahora());
            } else if ahora() > t + 1500 {
                self.b.de_windows = None;
            }
        }
        if self.b.de_windows.is_none() {
            ventanas::esconder_la_de_windows(); // si el Explorador la volvió a mostrar
        }
        self.mirar_si_llena(sistema::adelante());
        self.latir_avisos();
        if self.b.abierta {
            self.ensuciar(BARRA); // el reloj y por dónde va el tema
            self.latir_ajustes();
            if self.b.latidos % 4 == 0 {
                musica::elegir(); // alguno puede haber callado hace rato
            }
        }
        if self.h.asomada {
            self.ensuciar(RINCON); // lo que ya terminó, y lo que tarda en subir
        }
        self.mirar_agenda();
        if self.b.latidos % 60 == 0 {
            otras::latir();
            musica::revisar();
        }
        // Otra de las que van siempre arriba pudo taparlas.
        self.b.latidos += 1;
        if self.b.latidos % 5 == 0 {
            self.vistas.iter().for_each(|v| v.arriba());
            self.letras.limpiar();
        }
    }

    pub fn cambio_la_de_adelante(&mut self) {
        let f = sistema::adelante();
        let h = f.0 as isize;
        if self.b.yo.contains(&h) {
            // Se cerró algo y Windows le dio el foco a la isla, que no lo usa. La lupa, Che y el celular sí, mientras se los mira, y donde se está escribiendo.
            let lo_usa = [(self.l.visible, LUPA), (self.q.visible, CHE), (self.p.viendo, BARRA)].iter().any(|(si, v)| *si && h == self.vistas[*v].h.0 as isize);
            if self.escribiendo().is_none() && !lo_usa {
                self.volver();
            }
            return;
        }
        if ventanas::es_de_agentes(f) && !self.e.en_curso_es(h) {
            // El foco no se queda en una ventana que no se ve.
            sistema::pedir_turno();
            let estaba = self.b.adelante;
            return if self.e.en_curso_es(estaba) { self.al_frente(estaba, 1) } else { self.volver() };
        }
        if h != 0 && !ventanas::en_escritorio(f) && !self.ventanas.propias.contains(&h) && !(self.c.puesta && h == self.c.ventana) && !self.e.en_curso_es(h) {
            self.b.suya = h;
        }
        if h != self.b.adelante {
            if agentes::hay() && agentes::de_uno(hw(self.b.adelante)) {
                agentes::primera();
            }
            self.b.adelante = h;
            self.mirar_si_llena(f);
            self.mirar_codigos();
            self.juntar_avisos();
            self.ensuciar(BARRA);
        }
    }
    fn mirar_si_llena(&mut self, f: HWND) {
        let era = std::mem::replace(&mut self.b.llena, ventanas::pantalla_llena(f, &self.b.yo));
        self.ver_umbral();
        if era != self.b.llena {
            self.ver_la_esquina();
        }
    }

    /// Windows cuenta qué pasa con cada ventana: nació, murió, pasó adelante o pide atención.
    pub fn paso_en_windows(&mut self, que: u32, h: isize) {
        match que {
            HSHELL_WINDOWCREATED => {
                agentes::mirar_terminal(hw(h));
                self.nacio_la_colgada(h);
                if sistema::clase(hw(h)) == "Chrome_WidgetWin_1" && (self.e.abriendo() || agentes::es(sistema::pid(hw(h)))) {
                    self.mirar_chrome(h, ahora() + 8000);
                }
            }
            HSHELL_WINDOWDESTROYED => {
                self.ventanas.titila(h, false);
                self.ventanas.propias.remove(&h);
                self.se_cerro(h);
            }
            HSHELL_WINDOWACTIVATED | A_LA_FUERZA => {
                self.ventanas.titila(h, false);
                agentes::mirar_terminal(hw(h));
            }
            TITILA => self.ventanas.titila(h, h != sistema::adelante().0 as isize),
            HSHELL_REDRAW => {
                if h == self.b.adelante {
                    self.juntar_avisos(); // el hilo que pregunta puede haber quedado a la vista
                }
                return self.ventanas.cambio(h);
            }
            _ => return,
        }
        ventanas::refrescar();
    }
    /// Un cartel que quedó esperando en una ventana escondida no deja tocar ninguna de ese Chrome. Si uno lo está usando se cierra enseguida, y si no
    /// a los veinte segundos, por si el agente lo contesta. Cerrarlo es «Cancelar»: su página queda como estaba.
    pub fn mirar_cartel(&mut self, h: isize, desde: u64) {
        if !agentes::cartel(hw(h)) {
            return;
        }
        let lo_usa = sistema::pid(sistema::adelante()) == sistema::pid(hw(h));
        let desde = if lo_usa || ahora() - desde > 20_000 {
            anotar("cerré un cartel de los agentes");
            sistema::cerrar(hw(h));
            ahora()
        } else {
            desde
        };
        self.dentro_de(500, move |i| i.mirar_cartel(h, desde));
    }
    /// Una ventana nueva de Chrome: la que pidió la isla se acomoda; la que abrió un agente se esconde; la que abrió una persona queda. Hasta que dice su
    /// título no se sabe.
    fn mirar_chrome(&mut self, h: isize, hasta: u64) {
        let (v, espera) = (hw(h), ahora() < hasta && unsafe { IsWindow(Some(hw(h))) }.as_bool());
        let t = sistema::titulo(v);
        let otra_vez = |i: &mut Isla| i.dentro_de(50, move |i| i.mirar_chrome(h, hasta));
        if t.is_empty() && espera {
            otra_vez(self);
        } else if !t.ends_with("Google Chrome") {
            self.nacio_la_pagina(h);
        } else if !agentes::hay() {
        } else if agentes::volvio(v) || t.starts_with("about:blank") || t.contains("Playwright") {
            agentes::esconder(v);
            agentes::primera();
        } else if t.starts_with("Nueva pestaña") || t.starts_with("New Tab") {
            if agentes::afuera(v) {
                agentes::a_pantalla(v); // Chrome la abre al lado de la escondida
            }
        } else if espera {
            otra_vez(self);
        }
    }

    pub fn ventanas_de_ahora(&mut self, v: Vec<Una>) {
        if self.d.algo() {
            return; // al soltarlo se miran de nuevo
        }
        self.ventanas.actualizar(v);
        self.ensuciar(BARRA);
    }
    pub fn suena(&mut self, mut son: Vec<Arc<Disco>>) {
        // Cerrado, el de siempre es un ícono más: al abrirlo salta a la pastilla, y al cerrarlo vuelve.
        let abierto = self.c.abierta() || self.ventanas.apps.iter().any(|a| a.clave == musica::siempre().to_lowercase() && !a.ventanas.is_empty());
        son.retain(|d| abierto || d.atiende() || !d.de_siempre());
        if self.c.puesta || self.c.abriendo() {
            son.sort_by_key(|d| !d.de_siempre()); // la pastilla es la de lo que cuelga de ella
        } else if self.b.escucha.is_some() {
            son = musica::en_su_lugar(&self.discos, son);
        }
        if son.is_empty() && let Some(d) = self.discos.first() {
            self.b.ultimo = Some(Arc::new(d.sin_tapa()));
        }
        self.discos = son;
        self.ensuciar(BARRA);
    }
    pub fn equipo_de_ahora(&mut self, l: equipo::Leido) {
        self.equipo.sumar(l);
        self.ordenar_opciones();
        self.ensuciar(BARRA);
    }
    pub fn midio(&mut self, m: Medidas, g: Option<Vec<procesos::Grupo>>) {
        self.medidas = m;
        if let Some(g) = g {
            self.grupos = g;
            self.llegaron_procesos();
        }
        self.ensuciar(BARRA);
    }

    // --- el borde de abajo ---

    pub fn poner_umbral(&mut self) -> windows::core::Result<()> {
        let clase = w!("Isla");
        let h = unsafe { CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE, clase, w!("Umbral"), WS_POPUP, 0, 0, 1, 1, None, None, None, None)? };
        self.b.umbral.h = h.0 as isize;
        self.b.yo.push(self.b.umbral.h);
        arrastre::recibir_en(self.b.umbral.h);
        self.ver_umbral();
        Ok(())
    }
    pub fn es_el_umbral(&self, h: isize) -> bool {
        h != 0 && h == self.b.umbral.h
    }
    /// A lo ancho de la barra, del calendario y de lo que espera en la otra esquina: si cambian, él también.
    pub fn mover_umbral(&mut self) {
        let (k, (w, h)) = (self.vistas[BARRA].k, pantalla());
        let donde: Vec<(i32, i32)> = [self.de_punta(), hora::HOJA, self.la_pila()].iter().filter(|m| m.w > 0.).map(|m| ((m.x * k) as i32, (m.der() * k) as i32)).collect();
        if (&donde, (w, h)) == (&self.b.umbral.donde, self.b.umbral.pantalla) || self.b.umbral.h == 0 {
            return;
        }
        unsafe {
            _ = SetWindowPos(hw(self.b.umbral.h), Some(HWND_TOPMOST), 0, h - 1, w, 1, SWP_NOACTIVATE | SWP_NOREDRAW);
            let todo = CreateRectRgn(0, 0, 0, 0);
            for (de, a) in &donde {
                let x = CreateRectRgn(*de, 0, *a, 1);
                CombineRgn(Some(todo), Some(todo), Some(x), RGN_OR);
                _ = DeleteObject(x.into());
            }
            SetWindowRgn(hw(self.b.umbral.h), Some(todo), false);
        }
        (self.b.umbral.donde, self.b.umbral.pantalla) = (donde, (w, h));
    }
    /// El mouse está en el borde de abajo, donde hay algo que levantar.
    fn en_el_borde(&self) -> bool {
        let (p, (_, h)) = (sistema::raton(), pantalla());
        p.y >= h - 1 && self.b.umbral.donde.iter().any(|(de, a)| p.x >= *de && p.x < *a)
    }
    /// Con algo a pantalla completa no está: ni la barra sube, ni se le mete en el medio a un juego.
    fn ver_umbral(&mut self) {
        let si = !self.b.llena && self.b.de_windows.is_none();
        if si != self.b.umbral.visible {
            self.b.umbral.visible = si;
            _ = unsafe { SetWindowPos(hw(self.b.umbral.h), Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | if si { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW }) };
        }
    }
}

/// Los botones que son de la barra y no de un programa, en orden.
pub fn de_la_casa() -> Vec<Que> {
    [(Que::Escritorio, true), (Que::Buscar, true), (Que::Che, habla::hay()), (Que::Celular, celu::hay())].into_iter().filter(|x| x.1).map(|x| x.0).collect()
}
/// Los cuatro cuadrados de Windows.
pub fn cuatro(l: &mut Lienzo, x: f32, y: f32, lado: f32, t: Tinta) {
    let (c, paso) = (lado * 8. / 17.5, lado * 9.5 / 17.5);
    for (i, j) in [(0., 0.), (1., 0.), (0., 1.), (1., 1.)] {
        l.caja(Marco::nuevo(x + paso * i, y + paso * j, c, c), 0., t);
    }
}
/// Una lupa de veinte puntos de lado.
pub fn lupa(l: &mut Lienzo, x: f32, y: f32, t: Tinta) {
    l.cosa(Cosa::Borde(Marco::nuevo(x + 1.05, y + 1.05, 14.9, 14.9), 7.45, t, 1.9));
    l.cosa(Cosa::Trazo(vec![(x + 13.2, y + 13.2), (x + 18., y + 18.)], t, 1.9));
}
/// Un teléfono de veinte puntos de alto.
pub fn telefonito(l: &mut Lienzo, x: f32, y: f32, t: Tinta) {
    l.cosa(Cosa::Borde(Marco::nuevo(x + 3.45, y + 0.05, 13.1, 19.9), 3.15, t, 1.9));
    l.cosa(Cosa::Trazo(vec![(x + 9.3, y + 15.7), (x + 10.7, y + 15.7)], t, 1.9));
}
/// Una tarjeta con renglones para elegir; uno sin nombre es una raya. Va así de redonda y de este color. `en` recibe lo que mide y dice dónde.
pub fn opciones(l: &mut Lienzo, clave: (&'static str, u64), (radio, fondo): (f32, Tinta), van: Vec<(String, Que)>, en: impl FnOnce(f32, f32) -> (f32, f32)) {
    let w = van.iter().map(|(t, _)| l.mide(t, letra(13.))).fold(0., f32::max) + 48.;
    let h = van.iter().map(|(t, _)| if t.is_empty() { 11. } else { 32. }).sum::<f32>() + 12.;
    let (x, y) = en(w, h);
    let c = l.tarjeta_en(clave, Marco::nuevo(x.round(), y.round(), w, h), radio, fondo, |l| {
        let mut y = 6.;
        for (t, q) in van {
            if t.is_empty() {
                l.caja(Marco::nuevo(13., y + 5., w - 26., 1.), 0., RAYA);
                y += 11.;
                continue;
            }
            let m = Marco::nuevo(6., y, w - 12., 32.);
            y += 32.;
            l.vivo(m, 9., q.clone(), t.clone());
            let al = l.peso(&q);
            l.texto_en(Marco::nuevo(18., m.y, w - 48., 31.), &t, letra(13.), TEXTO.al(al), Al::Izq);
        }
    });
    (c.mueve, c.nace, c.se_va) = ((RESORTE, RESORTE), Some(BROTA), Some(ASOMA));
}
