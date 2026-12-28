//! El rincón de la izquierda: el mes y, apilado arriba, lo que viene. Tocar un día muestra lo suyo; ahí mismo se anota y se corrige, en el renglón
//! donde se lo lee. Sube con la barra y se va con ella.
use crate::agenda::{self, Cita, Cuaderno, Reserva};
use crate::barra::ENTRE;
use crate::campo::*;
use crate::fecha::{self, DIA};
use crate::letras::*;
use crate::lienzo::*;
use crate::nota::{self, Nota};
use crate::placa::*;
use crate::util::*;
use crate::*;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Toca {
    /// El mes de antes o el que sigue.
    Mes(i8),
    Hoy,
    Dia(i64),
    // un renglón, por la firma de su cita
    Cita(u64),
    Pagina(u64),
    No,
    Borrar(u64),
    Cortar(u64),
    // donde se anota
    Anotar,
    Campo,
    /// En qué calendario va. Los del renglón que se está escribiendo lo cambian; los del vacío empiezan a escribir en ese.
    En(bool, usize),
}

/// Lo que se está escribiendo. Si se lo deja a medias y se vuelve al mismo renglón, sigue ahí.
struct Borrador {
    /// La que se corrige, si no es una nueva.
    de: Option<u64>,
    dia: i64,
    campo: Campo,
    en: usize,
    estaba: String,
}

#[derive(Default)]
pub struct Hora {
    pub citas: Vec<Cita>,
    pub cuadernos: Vec<Cuaderno>,
    /// Algo de lo anotado todavía no llegó a su calendario.
    pub debe: bool,
    /// Cuándo se buscó lo nuevo por última vez.
    pub pedida: u64,
    /// Está a la vista.
    pub asomada: bool,
    /// Cuánto se para más arriba para no quedar abajo de la barra, y si algo que se levantó de ella lo corre de la vista.
    pub sube: f32,
    pub tapada: bool,
    /// Hasta dónde llegó desde que el mouse entró.
    pub ocupo: Marco,
    /// A cuántos meses del de hoy está la hoja, y para qué lado fue la última vez.
    mes: i64,
    hacia: f32,
    visto: Option<i64>,
    /// De cuál se pregunta si se borra, y desde cuándo.
    duda: Option<(u64, u64)>,
    nota: Option<Borrador>,
    pub escribe: bool,
}

pub const ANCHO: f32 = 860.;
pub const ALTO: f32 = 680.;
/// Lo que mide cada día, y dónde van la hoja del mes y sus días.
const LADO: f32 = 36.;
pub const HOJA: Marco = Marco::nuevo(14., ALTO - 12. - 300., 280., 300.);
const DIAS: Marco = Marco::nuevo(15., 73., 7. * LADO, 6. * LADO);
/// Hasta cuántos días para adelante es «lo que viene», y cuántos renglones entran.
const PROXIMOS: i64 = 14;
const RENGLONES: usize = 6;
/// Lo más ancho que se pone un renglón mientras se escribe.
const TOPE: f32 = ANCHO - 14. - 48.;
const DE_RENGLON: Letra = fuerte(13.5);
const DE_CUADERNO: Letra = fuerte(12.5);
const EJEMPLO: &str = "19:30 danza";
/// El calendario elegido se nota también con el mouse encima del renglón.
const MARCADA: Tinta = Tinta(0x26FFFFFF);

/// «Jueves 5»
fn dia(d: i64) -> String {
    fecha::mayuscula(&fecha::con_dia(d))
}
fn suyo(c: &Cita) -> i64 {
    c.desde.div_euclid(DIA)
}
/// La persona de Lucide (TERCEROS.md).
const PERSONA: &str = "M19,21 V19 A4,4 0 0 0 15,15 H9 A4,4 0 0 0 5,19 V21 M16,7 A4,4 0 1 1 8,7 A4,4 0 1 1 16,7 Z";
/// Las reservas de un día, una al lado de la otra: cuántos son en cada una y, si hace falta, a qué hora. Devuelve dónde terminan.
fn gente<'a>(l: &mut Lienzo, mut x: f32, (y, h): (f32, f32), son: impl IntoIterator<Item = &'a Reserva>, con_hora: bool, al: f32) -> f32 {
    for (i, r) in son.into_iter().enumerate() {
        if i > 0 {
            x += if con_hora { 18. } else { 13. };
        }
        if con_hora {
            let (s, como) = (fecha::hora(r.cuando), letra(13.));
            let w = l.mide(&s, como);
            l.texto_en(Marco::nuevo(x, y, w, h), &s, como, SUAVE.al(al), Al::Izq);
            x += w + 7.;
        }
        l.cosa(Cosa::Camino(PERSONA, (x, y + (h - 14.) / 2.), 14. / 24., SUAVE.al(al), 2.2));
        let s = r.personas.to_string();
        let w = l.mide(&s, DE_RENGLON);
        l.texto_en(Marco::nuevo(x + 19., y, w, h), &s, DE_RENGLON, TEXTO.al(al), Al::Izq);
        x += 19. + w;
    }
    x
}
/// Un pedazo de renglón. Devuelve dónde termina.
fn dice(l: &mut Lienzo, x: f32, s: &str, t: Tinta) -> f32 {
    let w = l.mide(s, DE_RENGLON).min(280.);
    l.texto_en(Marco::nuevo(x, 1., w, 38.), s, DE_RENGLON, t, Al::Izq);
    x + w
}

impl Hora {
    // --- qué hay ---

    fn cita(&self, firma: u64) -> Option<&Cita> {
        self.citas.iter().find(|c| c.firma() == firma)
    }
    /// Lo de ese día, primero lo que dura todo el día.
    fn del_dia(&self, d: i64) -> Vec<&Cita> {
        let mut v: Vec<&Cita> = self.citas.iter().filter(|c| c.toca(d)).collect();
        v.sort_by_key(|c| !c.entero);
        v
    }
    /// Lo del día que se mira o, si no se mira ninguno, lo que viene.
    fn van(&self) -> Vec<&Cita> {
        let (ya, tope) = (fecha::ya(), (fecha::hoy() + PROXIMOS + 1) * DIA);
        let mut v = match self.visto {
            Some(d) => self.del_dia(d),
            None => self.citas.iter().filter(|c| (c.hasta > ya || c.desde > ya) && c.desde < tope).collect(),
        };
        v.truncate(RENGLONES);
        v
    }
    /// El mes de la hoja, y el domingo con el que empieza.
    fn este(&self) -> (i64, i64) {
        let p = fecha::primero(fecha::hoy(), self.mes);
        (p, p - fecha::de_la_semana(p) as i64)
    }
    /// El lugar de un día en la hoja, si se lo ve.
    fn celda(&self, d: i64) -> Option<Marco> {
        let i = d - self.este().1;
        (0..42).contains(&i).then(|| Marco::nuevo(LADO * (i % 7) as f32, LADO * (i / 7) as f32, LADO, LADO))
    }

    // --- cómo se ve ---

    pub fn dibujar(&mut self, l: &mut Lienzo) {
        let mut nota = self.nota.take(); // se dibuja ella misma mientras se mira lo demás
        let y = if self.asomada { 0. } else { 14. } - self.sube;
        let c = l.capa("rincón", Marco::nuevo(0., y, ANCHO, ALTO), 0., |l| {
            self.pila(l, nota.as_mut());
            self.hoja(l);
            self.detalle(l);
        });
        c.mueve.1 = if self.asomada { RESORTE } else { Forma::Arranca(110.) };
        c.opacidad = (self.asomada && !self.tapada) as u8 as f32;
        self.nota = nota;
    }

    /// Los renglones, de abajo para arriba. El vacío, donde se anota, siempre pegado a la hoja.
    fn pila(&self, l: &mut Lienzo, mut nota: Option<&mut Borrador>) {
        let mut piso = HOJA.y - ENTRE;
        if let Some(d) = self.visto.filter(|_| !self.cuadernos.is_empty()) {
            self.vacio(l, &mut piso, d, nota.as_deref_mut().filter(|n| self.escribe && n.de.is_none()));
        }
        for c in self.van().into_iter().rev() {
            self.renglon(l, &mut piso, c, nota.as_deref_mut().filter(|n| self.escribe && n.de == Some(c.firma())));
        }
    }
    /// Una tarjeta arriba de la anterior. Si cambia lo que dice, crece o se achica de a poco. `f` recibe el ancho de ahora.
    fn apilar(&self, l: &mut Lienzo, piso: &mut f32, clave: (&'static str, u64), mide: (f32, f32), f: impl FnOnce(&mut Lienzo, f32)) {
        let (aw, ah) = (mide.0.ceil(), mide.1.ceil());
        let ay = *piso - ah;
        *piso = ay - ENTRE;
        let forma = if self.asomada { RESORTE } else { Forma::Ya };
        let [w, h, y] = [("renglón, ancho", aw), ("renglón, alto", ah), ("renglón, lugar", ay)].map(|(n, a)| l.va((n, clave.1), a, forma).round());
        let c = l.tarjeta(clave, Marco::nuevo(HOJA.x, y, w, h), 20., |l| {
            if (w, h) == (aw, ah) { f(l, w) } else { l.recortado(Marco::nuevo(1., 1., w - 2., h - 2.), 19., |l| f(l, w)) }
        });
        (c.nace, c.se_va) = (Some(BROTA), Some(ASOMA));
    }

    /// Tocarla lleva a su día, con todo lo que se sabe; ahí, tocarla de nuevo la corrige en el mismo renglón. El clic derecho pregunta si se borra y, de
    /// una que se repite, cuáles.
    fn renglon(&self, l: &mut Lienzo, piso: &mut f32, c: &Cita, nota: Option<&mut Borrador>) {
        let (f, suya, uno) = (c.firma(), !c.id.is_empty(), self.visto.is_some());
        let q = Que::H(Toca::Cita(f));
        let limpio = l.va(("en limpio", f), !c.en_limpio as u8 as f32, Forma::Recta(220.)); // gris hasta que queda en limpio
        let al = l.peso(&q);
        let t = SUAVE.hacia(TEXTO, limpio).al(al);
        let pregunta = self.duda.is_some_and(|d| d.0 == f);
        let (mut w, mut h) = (0., 40.);
        let ya = fecha::ya();
        let son: Vec<_> = c.son.iter().filter(|r| uno || r.cuando > ya).collect(); // en lo que viene, la que ya fue no se cuenta
        let dicho = l.suelto(|l| {
            let hora = if c.entero || son.len() > 1 { String::new() } else { format!(", {}", fecha::hora(son.first().map_or(c.desde, |r| r.cuando))) };
            let en = self.visto.unwrap_or(suyo(c).max(fecha::hoy())); // lo que empezó antes y sigue, hoy
            let mut x = dice(l, 15., &(dia(en) + &hora), t);
            if pregunta {
                w = Self::preguntar(l, c, x);
                return;
            }
            let (que, donde) = if son.is_empty() { (c.que.as_str(), c.donde.as_str()) } else { ("", "") };
            if !son.is_empty() {
                x = gente(l, x + 16., (1., 38.), son.iter().copied(), uno && son.len() > 1, al);
            }
            for (s, t) in [(que, t), (donde, t), (if c.sin_subir() && !c.en_limpio { "sin subir" } else { "" }, SUAVE.al(al))] {
                if !s.is_empty() {
                    x = dice(l, x + 16., s, t);
                }
            }
            w = x + 17.;
            if uno && suya && !c.abrir.is_empty() {
                let (q, m) = (Que::H(Toca::Pagina(f)), Marco::nuevo(x + 8., 6., 28., 28.));
                l.vivo(m, 14., q.clone(), format!("Abrir la página de {}", c.que));
                let t = TEXTO.al(l.peso(&q));
                l.dibujo(m, "\u{E8A7}", 13., t);
                w = m.der() + 9.;
            }
        });
        let abajo = l.suelto(|l| {
            let notas = c.notas();
            if uno && !notas.is_empty() {
                let (nw, nh) = l.parrafo(15., 37., 400., &notas, letra(13.), TEXTO, 5);
                (w, h) = (w.max(nw + 32.), nh + 49.);
            }
        });
        if let Some(n) = &nota {
            w = w.max(self.ancho_escrito(l, n));
        }
        self.apilar(l, piso, ("cita", f), (w, h), |l, w| {
            match nota {
                Some(n) => self.escribiendose(l, n, w, f),
                None => {
                    // Con todo dicho y sin a dónde ir, no se toca.
                    if !pregunta && (!uno || suya || !c.abrir.is_empty()) {
                        let m = Marco::nuevo(1., 1., w - 2., h - 2.);
                        let papel = if uno && suya { Papel::Renglon } else { Papel::Boton };
                        let si = l.toca(m, q.clone(), c.que.clone(), papel) || l.encima == Some(Que::H(Toca::Pagina(f)));
                        l.prender(m, 19., &q, si);
                    }
                    l.pegar(dicho);
                }
            }
            l.pegar(abajo);
        });
    }
    /// «¿Borrar danza?» y sus botones. Devuelve lo que mide el renglón.
    fn preguntar(l: &mut Lienzo, c: &Cita, x: f32) -> f32 {
        let x = dice(l, x + 16., "¿Borrar", TEXTO);
        let x = dice(l, x + 4., &c.que, TEXTO);
        let m = Marco::nuevo(dice(l, x, "?", TEXTO) + 10., 6., l.mide("No", letra(13.)) + 24., 28.);
        l.vivo(m, 14., Que::H(Toca::No), "No");
        l.texto_en(Marco { h: 27., ..m }, "No", letra(13.), TEXTO, Al::Medio);
        let (f, mut x) = (c.firma(), m.der());
        let si = |s: &str, q: Toca| (s.to_string(), q);
        let van = if c.serie.is_empty() { vec![si("Borrar", Toca::Borrar(f))] } else { vec![si(&format!("Sólo el {}", fecha::partes(suyo(c)).2), Toca::Borrar(f)), si("De acá en más", Toca::Cortar(f))] };
        for (s, q) in van {
            let m = Marco::nuevo(x + 4., 6., l.mide(&s, fuerte(13.)) + 28., 28.);
            l.boton(m, 14., Que::H(q), format!("{s} {}", c.que), CLARO, BLANCO);
            l.texto_en(Marco { h: 27., ..m }, &s, fuerte(13.), OSCURO, Al::Medio);
            x = m.der();
        }
        x + 7.
    }

    fn vacio(&self, l: &mut Lienzo, piso: &mut f32, d: i64, nota: Option<&mut Borrador>) {
        let mut w = 15. + l.mide(&dia(d), DE_RENGLON) + 14. + l.mide("Anotar", DE_RENGLON) + 5. + self.ancho_cuales(l);
        w = w.max(HOJA.w);
        if let Some(n) = &nota {
            w = w.max(self.ancho_escrito(l, n));
        }
        self.apilar(l, piso, ("anotar", 0), (w, 40.), |l, w| {
            let Some(n) = nota else {
                let (q, m, nombre) = (Que::H(Toca::Anotar), Marco::nuevo(1., 1., w - 2., 38.), format!("Anotar el {}", fecha::con_dia(d)));
                let si = l.toca(m, q.clone(), nombre.clone(), Papel::Renglon) || matches!(l.encima, Some(Que::H(Toca::En(false, _))));
                l.prender(m, 19., &q, si);
                let al = l.peso(&q);
                let x = dice(l, 15., &dia(d), TEXTO.al(al));
                dice(l, x + 14., "Anotar", SUAVE.al(al));
                self.cuales(l, w, 0, (0, false), &format!("{nombre} en "));
                return;
            };
            self.escribiendose(l, n, w, 0);
        });
    }
    fn ancho_cuales(&self, l: &Lienzo) -> f32 {
        self.cuadernos.iter().map(|c| l.mide(&c.dice, DE_CUADERNO) + 18.).sum::<f32>() + 6.
    }
    fn ancho_escrito(&self, l: &Lienzo, n: &Borrador) -> f32 {
        let t = n.campo.texto();
        (15. + l.mide(&dia(n.dia), DE_RENGLON) + 14. + l.mide(if t.is_empty() { EJEMPLO } else { &t }, DE_RENGLON) + 7. + self.ancho_cuales(l)).min(TOPE)
    }
    /// Lo escrito, con la hora y cada cuánto que se entendió del color de su calendario.
    fn escribiendose(&self, l: &mut Lienzo, n: &mut Borrador, w: f32, id: u64) {
        let x = dice(l, 15., &dia(n.dia), TEXTO) + 14.;
        let fin = self.cuales(l, w, id, (n.en, true), "En ");
        let tinta = self.cuadernos.get(n.en).map_or(TEXTO, |c| c.tinta);
        let marcas: Vec<_> = Nota::leer(&n.campo.texto(), n.dia).marcas.iter().map(|m| (m.0, m.1, tinta)).collect();
        let nombre = format!("Anotar el {}", fecha::entera(n.dia));
        l.campo("anotar", Marco::nuevo(x, 1., (fin - 5. - x).max(0.), 38.), &mut n.campo, Que::H(Toca::Campo), Escrito { nombre: &nombre, como: DE_RENGLON, pista: (EJEMPLO, DE_RENGLON), activo: true, marcas: &marcas });
    }
    /// En qué calendario va, cada uno de su color y prendido el elegido, contra la derecha. Devuelve dónde empiezan.
    fn cuales(&self, l: &mut Lienzo, w: f32, id: u64, (elegido, escribe): (usize, bool), nombre: &str) -> f32 {
        let mut x = 0.;
        let en: Vec<Marco> = self.cuadernos.iter().map(|c| {
            let m = Marco::nuevo(x, 0., l.mide(&c.dice, DE_CUADERNO) + 18., 28.);
            x = m.der();
            m
        })
        .collect();
        let m = Marco::nuevo(w - 6. - x, 6., x, 28.);
        l.capa(("cuáles", id), m, 0., |l| {
            if let Some(m) = en.get(elegido) {
                l.capa(("en cuál", id), *m, 0., |l| l.caja(Marco { x: 0., ..*m }, 14., MARCADA)).mueve.0 = VIVO;
            }
            l.capa(("cuáles, nombres", id), Marco { x: 0., y: 0., ..m }, 0., |l| {
                for (i, (c, m)) in self.cuadernos.iter().zip(&en).enumerate() {
                    let (q, nombre) = (Que::H(Toca::En(escribe, i)), format!("{nombre}{}", c.dice));
                    if i == elegido {
                        l.toca(*m, q, nombre, Papel::Boton);
                    } else {
                        l.vivo(*m, 14., q, nombre);
                    }
                    l.texto_en(Marco { h: 27., ..*m }, &c.dice, DE_CUADERNO, c.tinta, Al::Medio);
                }
            });
        });
        m.x
    }

    /// El mes, de domingo a sábado y siempre de seis semanas: nada se corre al pasar de uno a otro.
    fn hoja(&self, l: &mut Lienzo) {
        let este = self.este().0;
        l.tarjeta("hoja", HOJA, 20., |l| {
            let (q, t) = (Que::H(Toca::Hoy), fecha::mes(este));
            let m = Marco::nuevo(15., 13., l.mide(&t, fuerte(14.)) + 18., 32.);
            l.vivo(m, 10., q.clone(), "Ir a hoy");
            let al = l.peso(&q);
            l.texto_en(Marco { h: 31., ..m }, &t, fuerte(14.), TEXTO.al(al), Al::Medio);
            for (x, paso, nombre) in [(203., -1, "Mes anterior"), (235., 1, "Mes siguiente")] {
                let q = Que::H(Toca::Mes(paso));
                l.vivo(Marco::nuevo(x, 13., 32., 32.), 10., q.clone(), nombre);
                let (t, medio, punta) = (SUAVE.al(l.peso(&q)), x + 15.5, 2.5 * paso as f32);
                l.cosa(Cosa::Trazo(vec![(medio - punta, 23.5), (medio + punta, 28.5), (medio - punta, 33.5)], t, 1.6));
            }
            for (i, c) in "DLMMJVS".chars().enumerate() {
                l.texto_en(Marco::nuevo(DIAS.x + LADO * i as f32, 51., LADO, 22.), &c.to_string(), letra(11.5), SUAVE, Al::Medio);
            }
            l.capa("hoja, días", DIAS, 0., |l| {
                let encima = match l.encima {
                    Some(Que::H(Toca::Dia(d))) if Some(d) != self.visto && d != fecha::hoy() => Some(d),
                    _ => None,
                };
                // Los fondos se deslizan de un día a otro, abajo de los números.
                for (clave, d, t) in [("día elegido", self.visto, ELEGIDA), ("día encima", encima, PRENDIDA)] {
                    if let Some(m) = d.and_then(|d| self.celda(d)).map(|m| m.con(-2.)) {
                        let c = l.capa(clave, m, 0., |l| l.caja(Marco::nuevo(0., 0., m.w, m.h), 10., t));
                        (c.mueve, c.nace, c.se_va) = ((VIVO, VIVO), Some(ASOMA), Some(ASOMA));
                    }
                }
                // Un mes entra por el lado al que se fue. El que se va sale por el otro: se sabe al apretar, un momento antes.
                let va = if let Some(Que::H(Toca::Mes(p))) = l.aprieta { p as f32 } else { 0. };
                let c = l.capa(("mes", este as u64), Marco::nuevo(0., 0., DIAS.w, DIAS.h), 0., |l| self.dias(l));
                (c.nace, c.se_va) = (Some(Gesto { x: 40. * self.hacia, ..ASOMA }), Some(Gesto { x: -40. * va, ..ASOMA }));
            })
            .recorta = true;
        });
    }
    fn dias(&self, l: &mut Lienzo) {
        let (hoy, (este, desde)) = (fecha::hoy(), self.este());
        for d in desde..desde + 42 {
            let Some(m) = self.celda(d) else { continue };
            let si = l.toca(m, Que::H(Toca::Dia(d)), fecha::entera(d), Papel::Boton);
            let (m, (_, mes, n)) = (m.con(-2.), fecha::partes(d));
            let afuera = mes != fecha::partes(este).1;
            let al = if afuera { 0.45 } else { 1. };
            if d == hoy {
                l.caja(m, 10., if si { BLANCO } else { CLARO });
            }
            let (como, t) = if d == hoy { (fuerte(13.), OSCURO) } else { (letra(13.), if afuera { SUAVE } else { TEXTO }) };
            l.texto_en(Marco { h: m.h - 1., ..m }, &n.to_string(), como, t.al(al), Al::Medio);
            let mut puntos: Vec<Tinta> = vec![];
            for c in self.del_dia(d) {
                if puntos.len() < 3 && !puntos.contains(&c.tinta) {
                    puntos.push(c.tinta);
                }
            }
            let x = m.x + m.w / 2. - 3. * puntos.len() as f32 + 1.;
            for (i, t) in puntos.iter().enumerate() {
                l.caja(Marco::nuevo(x + 6. * i as f32, m.y + 25., 4., 4.), 2., t.al(al));
            }
        }
    }
    /// La fecha entera y todo lo que tiene el día que está abajo del mouse. No tapa: el mouse la atraviesa.
    fn detalle(&self, l: &mut Lienzo) {
        let Some(Que::H(Toca::Dia(d))) = l.encima else { return };
        let (son, Some(celda)) = (self.del_dia(d), self.celda(d)) else { return };
        if son.is_empty() || self.visto == Some(d) {
            return;
        }
        let (mut w, mut y) = (0f32, 30.);
        let dicho = l.suelto(|l| {
            w = l.texto(15., 10., &fecha::mayuscula(&fecha::entera(d)), letra(12.5), TEXTO);
            for c in son {
                y += 4.;
                let (mut x, varias) = (32., c.son.len() > 1);
                if !c.entero && !varias {
                    let t = fecha::hora(c.desde) + &if c.hasta > c.desde { format!(" a {}", fecha::hora(c.hasta)) } else { String::new() };
                    let tw = l.mide(&t, letra(13.));
                    l.texto_en(Marco::nuevo(x, y, tw, 18.), &t, letra(13.), TEXTO, Al::Izq);
                    x += tw + 9.;
                }
                if !c.son.is_empty() {
                    l.caja(Marco::nuevo(15., y + 5., 8., 8.), 4., c.tinta);
                    (w, y) = (w.max(gente(l, x, (y, 18.), &c.son, varias, 1.)), y + 18.);
                    continue;
                }
                let (qw, qh) = l.parrafo(x, y, 300., &c.que, DE_RENGLON, TEXTO, 4);
                l.caja(Marco::nuevo(15., y + (qh / 2.).round() - 4., 8., 8.), 4., c.tinta);
                x += qw;
                if !c.donde.is_empty() {
                    let dw = l.mide(&c.donde, letra(13.)).min(200.);
                    l.texto_en(Marco::nuevo(x + 9., y, dw, 18.), &c.donde, letra(13.), TEXTO, Al::Izq);
                    x += 9. + dw;
                }
                (w, y) = (w.max(x), y + qh);
                let notas = c.notas();
                if !notas.is_empty() {
                    let (nw, nh) = l.parrafo(32., y + 1., 400., &notas, letra(13.), TEXTO, 5);
                    (w, y) = (w.max(32. + nw), y + 1. + nh);
                }
            }
        });
        let (w, h) = (w + 17., y + 12.);
        let en = celda.corrido(HOJA.x + DIAS.x + 2., HOJA.y + DIAS.y + 2.);
        let c = l.tarjeta_en("detalle", Marco::nuevo(en.x.min(ANCHO - w - 8.).max(8.), (en.y - h - 6.).max(0.), w, h), 14., ELEGIDA, |l| l.pegar(dicho));
        (c.maciza, c.mueve, c.nace, c.se_va) = (false, (VIVO, VIVO), Some(ASOMA), Some(ASOMA));
    }

    // --- qué se hace ---

    fn a_hoy(&mut self) {
        (self.hacia, self.mes, self.visto, self.duda) = (-(self.mes.signum() as f32), 0, None, None);
    }
    /// Tocar un día pone arriba lo suyo; tocarlo de nuevo, lo que viene. El mes no se mueve si el día ya está a la vista.
    fn ver(&mut self, d: i64) {
        self.duda = None;
        self.visto = (self.visto != Some(d)).then_some(d);
        if self.visto.is_some() && self.celda(d).is_none() {
            let cual = |d| {
                let (a, m, _) = fecha::partes(d);
                a * 12 + m
            };
            let va = cual(d) - cual(fecha::hoy());
            (self.hacia, self.mes) = ((va - self.mes).signum() as f32, va);
        }
    }
    /// Lo escrito, convertido en lo que hay que hacer. Sin cambios, nada.
    fn mandar(&mut self) -> Option<(&'static str, Cita, String, Option<Cita>, Option<String>)> {
        let n = self.nota.take()?;
        let (t, en) = (n.campo.texto().trim().to_string(), self.cuadernos.get(n.en)?.nombre.clone());
        let era = n.de.and_then(|f| self.cita(f)).cloned();
        if era.as_ref().is_some_and(|c| t == n.estaba && en == c.de) {
            return None;
        }
        let x = Nota::leer(&t, n.dia);
        // Pasa a otro calendario, o de acá en más se repite: es una nueva en lugar de ésa.
        let otra = era.as_ref().is_some_and(|c| en != c.de || !x.repite.is_empty());
        let nueva = || format!("isla{:032x}", GUID::new().map_or(0, |g| g.to_u128()));
        let mut c = Cita { id: era.as_ref().filter(|_| !otra).map_or_else(nueva, |c| c.id.clone()), de: en, que: x.que, desde: x.desde, hasta: x.hasta, entero: x.entero, ..Default::default() };
        if let Some(e) = &era {
            c.donde = e.donde.clone();
            if e.entero && c.entero && x.repite.is_empty() {
                c.hasta = e.hasta; // cambió el nombre de algo de varios días: sigue siendo de varios días
            }
        }
        let limpiar = (t != n.estaba).then(|| {
            let [id, dia, dijo, estaba] = [&c.id, &fecha::escribir(n.dia * DIA, false), &t, &n.estaba].map(|s| json::escapar(s));
            format!("{{\"id\":{id},\"dia\":{dia},\"dijo\":{dijo},\"estaba\":{estaba}}}")
        });
        let hacer = if era.is_none() { "anotar" } else if otra { "mover" } else { "cambiar" };
        Some((hacer, c, x.repite, era.filter(|_| otra), limpiar))
    }

    /// Para las fotos: citas inventadas, en el estado que se pida.
    pub fn ensayar(&mut self, caso: &str) -> Option<Que> {
        let d = fecha::hoy() + 2;
        let cita = |que: &str, de: f32, a: f32| Cita { que: que.into(), desde: d * DIA + (de * 3600.) as i64, hasta: d * DIA + (a * 3600.) as i64, de: "a".into(), tinta: Tinta(0xFF7DA7FF), ..Default::default() };
        let serie = if caso.starts_with("serie") { "s" } else { "" };
        self.citas = vec![
            Cita { entero: true, tinta: Tinta(0xFF8FD694), ..cita("Feria del libro", 0., 24.) },
            Cita { id: "a".into(), serie: serie.into(), donde: "Estudio Sur".into(), lugar: "Estudio Sur, Calle 123, Ciudad".into(), detalle: "Llevar otra remera\nTraer la llave".into(), abrir: "https://ejemplo.com".into(), ..cita("Danza", 19., 20.5) },
            Cita { id: "c".into(), en_limpio: true, ..cita("Cena con Ana", 21., 22.) },
        ];
        for (dia, son) in [(1, &[(19., 6), (20.5, 3), (20.5, 4), (21., 12)][..]), (2, &[(20.5, 5)])] {
            let (de, a) = (son[0].0, son[son.len() - 1].0);
            let mut c = Cita { tinta: Tinta(0xFFFFB26B), abrir: "https://ejemplo.com".into(), ..cita(&format!("{} reservas", son.len()), de + 24. * dia as f32, a + 24. * dia as f32) };
            c.son = son.iter().map(|&(h, personas)| Reserva { cuando: (d + dia) * DIA + (h * 3600.) as i64, personas }).collect();
            self.citas.push(c);
        }
        self.cuadernos = [("a", "Mío", 0xFF7DA7FF), ("b", "Trabajo", 0xFFFFB26B)].map(|(n, s, t)| Cuaderno { nombre: n.into(), dice: s.into(), tinta: Tinta(t) }).into();
        self.asomada = true;
        let f = self.citas[1].firma();
        let borrador = |de, en, t: &str| {
            let mut campo = Campo::nuevo(90, false);
            campo.poner(t);
            Some(Borrador { de, dia: d, campo, en, estaba: String::new() })
        };
        match caso {
            "" => {}
            "encima" => return Some(Que::H(Toca::Dia(d))),
            "reservas-encima" => return Some(Que::H(Toca::Dia(d + 1))),
            "reservas" => self.visto = Some(d + 1),
            "nada" => self.visto = Some(d + 3),
            _ => self.visto = Some(d),
        }
        match caso {
            "anotando" => (self.escribe, self.nota) = (true, borrador(None, 1, "danza los martes y jueves 19:30 a 21")),
            "corrigiendo" => (self.escribe, self.nota) = (true, borrador(Some(f), 0, "19:00 a 20:30 Danza")),
            "borrando" | "serie-borrando" => self.duda = Some((f, 0)),
            _ => {}
        }
        None
    }
}

impl Isla {
    /// Sube con la barra y se va con ella. Al irse vuelve a hoy, así está listo para la próxima.
    pub fn asomar(&mut self, si: bool) {
        if si == self.h.asomada {
            return;
        }
        (self.h.asomada, self.h.ocupo) = (si, Marco::default());
        self.ensuciar(RINCON);
        if si {
            self.vistas[RINCON].ver(true);
            self.mirar_agenda();
        } else {
            self.dentro_de(160, |i| {
                if !i.h.asomada {
                    i.vistas[RINCON].ver(false);
                    i.h.a_hoy();
                    i.ensuciar(RINCON);
                }
            });
        }
        aparte(agenda::leer);
    }
    pub fn llego_la_agenda(&mut self, citas: Vec<Cita>, cuadernos: Vec<Cuaderno>, debe: bool) {
        (self.h.citas, self.h.cuadernos, self.h.debe) = (citas, cuadernos, debe);
        self.ensuciar(RINCON);
    }

    pub fn tocar_hora(&mut self, q: Toca) {
        self.ensuciar(RINCON);
        let h = &mut self.h;
        match q {
            Toca::Campo => {}
            Toca::Mes(p) => (h.mes, h.hacia) = (h.mes + p as i64, p as f32),
            Toca::Hoy => h.a_hoy(),
            Toca::Dia(d) => h.ver(d),
            Toca::No => h.duda = None,
            Toca::Anotar => self.escribir_en(None, None),
            Toca::En(false, i) => self.escribir_en(None, Some(i)),
            Toca::En(true, i) => {
                if let Some(n) = &mut h.nota {
                    n.en = i;
                }
            }
            Toca::Cita(f) | Toca::Pagina(f) | Toca::Borrar(f) | Toca::Cortar(f) => {
                let Some(c) = h.cita(f).cloned() else { return };
                match q {
                    Toca::Borrar(_) | Toca::Cortar(_) => {
                        // El segundo toque de un doble clic no dice que sí.
                        if h.duda.take_if(|d| ahora() - d.1 > 500).is_some() {
                            self.subir(if q == Toca::Cortar(f) { "cortar" } else { "borrar" }, &c, "", None, None);
                        }
                    }
                    Toca::Cita(_) if h.visto.is_none() => h.ver(suyo(&c).max(fecha::hoy())),
                    Toca::Cita(_) if !c.id.is_empty() => self.escribir_en(Some(f), None),
                    _ => {
                        self.abrir(false);
                        aparte(move || _ = sistema::abrir(&c.abrir, ""));
                    }
                }
            }
        }
    }
    /// El clic derecho en una propia: preguntar si se borra, o dejar de preguntar.
    pub fn derecho_en_la_hora(&mut self, q: Option<Que>) {
        self.soltar_teclado(true);
        let h = &mut self.h;
        if let Some(Que::H(Toca::Cita(f))) = q
            && h.cita(f).is_some_and(|c| !c.id.is_empty())
        {
            h.duda = if h.duda.is_some_and(|d| d.0 == f) { None } else { Some((f, ahora())) };
            self.ensuciar(RINCON);
        }
    }

    // --- anotar ---

    /// En el renglón vacío, o encima de lo que ya estaba. `en`: el calendario que se tocó, si se tocó uno.
    fn escribir_en(&mut self, de: Option<u64>, en: Option<usize>) {
        let h = &mut self.h;
        let c = de.and_then(|f| h.cita(f)).cloned();
        let Some(dia) = c.as_ref().map(suyo).or(h.visto) else { return };
        if !h.nota.as_ref().is_some_and(|n| n.de == de && n.dia == dia) {
            let estaba = c.as_ref().map_or(String::new(), |c| nota::decir(&c.que, c.desde, c.hasta, c.entero));
            let mut campo = Campo::nuevo(90, false);
            campo.poner(&estaba);
            let suyo = c.and_then(|c| h.cuadernos.iter().position(|x| x.nombre == c.de)).unwrap_or(0);
            h.nota = Some(Borrador { de, dia, campo, en: suyo, estaba });
        }
        if let (Some(n), Some(en)) = (&mut h.nota, en) {
            n.en = en;
        }
        (h.escribe, h.duda) = (true, None);
        config::largar("agenda.limpiar"); // tarda en arrancar: que vaya yendo
        self.tomar_teclado(RINCON);
    }
    pub fn mouse_en_la_nota(&mut self, x: f32, arrastra: bool) {
        if let Some(n) = &mut self.h.nota {
            if arrastra { n.campo.arrastrar(&self.letras, DE_RENGLON, x) } else { n.campo.apretar(&self.letras, DE_RENGLON, x) }
        }
    }
    pub fn tecla_en_la_nota(&mut self, t: VIRTUAL_KEY) {
        let (yo, cuantos) = (self.vistas[RINCON].h, self.h.cuadernos.len());
        let Some(n) = self.h.nota.as_mut().filter(|_| self.h.escribe) else { return };
        match t {
            VK_ESCAPE => {
                self.h.nota = None;
                self.soltar_teclado(true);
            }
            VK_TAB => n.en = (n.en + 1) % cuantos.max(1),
            VK_RETURN if n.campo.texto().trim().is_empty() => {}
            VK_RETURN => {
                self.soltar_teclado(true);
                if let Some((hacer, c, repite, era, limpiar)) = self.h.mandar() {
                    self.subir(hacer, &c, &repite, era.as_ref(), limpiar);
                }
            }
            _ => _ = n.campo.tecla(t, yo),
        }
        self.ensuciar(RINCON);
    }
    pub fn letra_en_la_nota(&mut self, c: u16) {
        if let Some(n) = self.h.nota.as_mut().filter(|_| self.h.escribe)
            && n.campo.letra(c)
        {
            self.ensuciar(RINCON);
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    /// Lo que se escribe en un renglón, convertido en qué hay que hacer.
    fn mando(de: Option<usize>, en: usize, t: &str) -> Option<(String, Cita, String, bool, bool)> {
        let mut h = Hora::default();
        h.ensayar("tocado");
        let c = de.map(|i| h.citas[i].clone());
        let estaba = c.as_ref().map_or(String::new(), |c| nota::decir(&c.que, c.desde, c.hasta, c.entero));
        let mut campo = Campo::nuevo(90, false);
        campo.poner(if t == "=" { &estaba } else { t });
        h.nota = Some(Borrador { de: c.as_ref().map(Cita::firma), dia: h.visto.unwrap(), campo, en, estaba });
        h.mandar().map(|(hacer, c, r, era, limpiar)| (hacer.into(), c, r, era.is_some(), limpiar.is_some()))
    }
    #[test]
    fn lo_que_se_manda() {
        let (hacer, c, repite, era, limpiar) = mando(None, 1, "19:30 danza").unwrap();
        assert_eq!((hacer.as_str(), c.que.as_str(), c.de.as_str(), repite.as_str(), era, limpiar), ("anotar", "danza", "b", "", false, true));
        assert!(c.id.len() == 36 && c.id.starts_with("isla"));
        assert!(mando(Some(1), 0, "=").is_none()); // no la tocó
        let (hacer, c, ..) = mando(Some(1), 0, "20:00 otra cosa").unwrap();
        assert_eq!((hacer.as_str(), c.id.as_str(), c.donde.as_str()), ("cambiar", "a", "Estudio Sur"));
        // Otro calendario es otra cita, y no hay nada que pasar en limpio.
        let (hacer, c, _, era, limpiar) = mando(Some(1), 1, "=").unwrap();
        assert_eq!((hacer.as_str(), c.id == "a", era, limpiar), ("mover", false, true, false));
        let (hacer, _, repite, ..) = mando(Some(1), 0, "danza los martes 19:30").unwrap();
        assert_eq!((hacer.as_str(), repite.as_str()), ("mover", "FREQ=WEEKLY;BYDAY=TU"));
    }
    #[test]
    fn la_hoja_sigue_al_dia() {
        let mut h = Hora::default();
        let hoy = fecha::hoy();
        h.ver(hoy);
        assert_eq!((h.visto, h.mes), (Some(hoy), 0));
        h.ver(hoy);
        assert_eq!(h.visto, None);
        for lejos in [-400, 400] {
            h.ver(hoy + lejos);
            assert!(h.celda(hoy + lejos).is_some());
            assert_eq!(fecha::partes(h.este().0).1, fecha::partes(hoy + lejos).1);
        }
        h.a_hoy();
        assert!(h.celda(hoy).is_some() && h.visto.is_none());
    }
}
