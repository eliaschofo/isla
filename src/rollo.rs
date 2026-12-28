//! Una lista que se corre con la rueda o arrastrando la barrita de la derecha. En las puntas se desvanece: lo que sigue se adivina.
//! Correrla no la dibuja de nuevo: la mueve el compositor.
use crate::lienzo::*;
use crate::placa::*;
use crate::*;

#[derive(Clone, Copy, Default)]
pub struct Rollo {
    /// Cuánto se la corrió.
    pub corrida: f32,
    /// Lo que mide todo, con el aire de las puntas, y lo que se ve.
    largo: f32,
    alto: f32,
    /// El de arriba y el de abajo.
    aire: (f32, f32),
    /// Lo que pidieron que se vea, para cuando se sepa cuánto mide todo.
    pide: Option<(f32, f32)>,
    /// Con la barrita en la mano: dónde se la agarró, contando desde la punta de la lista, y cuánto estaba corrida.
    agarre: Option<(f32, f32)>,
}

/// El ancho donde se la agarra.
const CARRIL: f32 = 14.;

impl Rollo {
    fn sobra(&self) -> f32 {
        (self.largo - self.alto).max(0.)
    }
    /// Dónde está la barrita y cuánto mide.
    fn tirador(&self) -> (f32, f32) {
        let camino = self.alto - 2. * self.aire.0;
        let alto = (camino * self.alto / self.largo.max(self.alto)).max(36.);
        (self.aire.0 + if self.sobra() > 0. { self.corrida / self.sobra() * (camino - alto) } else { 0. }, alto)
    }
    pub fn correr(&mut self, a: f32) {
        self.corrida = a.clamp(0., self.sobra());
    }
    /// Que se vea lo que hay entre estos dos lugares de los renglones; si no entra, desde donde empieza.
    pub fn que_se_vea(&mut self, de: f32, a: f32) {
        self.pide = Some((de, a));
    }
    /// Se está mirando el final, o casi.
    pub fn al_final(&self) -> bool {
        self.corrida >= self.sobra() - 30.
    }
    fn acomodar(&mut self) {
        if let Some((de, a)) = self.pide.take() {
            self.corrida = self.corrida.max(a + self.aire.0 + self.aire.1 - self.alto).min(de);
        }
        self.correr(self.corrida);
    }
    /// Cuánto se corre la lista por cada punto de la barrita.
    fn paso(&self) -> f32 {
        self.sobra() / (self.alto - 2. * self.aire.0 - self.tirador().1).max(1.)
    }
    /// Afuera de la barrita, la trae ahí. `y` va desde la punta de la lista.
    pub fn agarrar(&mut self, y: f32) {
        let (de, alto) = self.tirador();
        if y < de || y > de + alto {
            self.correr((y - self.aire.0 - alto / 2.) * self.paso());
        }
        self.agarre = Some((y, self.corrida));
    }
    pub fn arrastrar(&mut self, y: f32) {
        if let Some((de, corrida)) = self.agarre {
            self.correr(corrida + (y - de) * self.paso());
        }
    }
    pub fn soltar(&mut self) {
        self.agarre = None;
    }
}

impl Lienzo {
    /// `m`: por dónde se la mira. `aire`: el de arriba y el de abajo. `puntas`: lo redondas que son las esquinas de la tarjeta de ese lado, si llega
    /// hasta ellas. `largo`: lo que miden los renglones. En `f` el cero es la esquina del primero.
    pub fn rollo(&mut self, clave: &'static str, r: &mut Rollo, m: Marco, aire: (f32, f32), puntas: (f32, f32), largo: f32, f: impl FnOnce(&mut Self)) {
        (r.largo, r.alto, r.aire) = (aire.0 + largo + aire.1, m.h, aire);
        r.acomodar();
        let forma = if r.agarre.is_some() { Forma::Ya } else { JUSTO };
        self.capa((clave, 1), m, 0., |l| {
            l.capa((clave, 2), Marco::nuevo(0., aire.0 - r.corrida, m.w, largo), 0., f).mueve.1 = forma;
            // El velo de cada punta, sólo si para ese lado hay más. Sigue lo redondo de la tarjeta.
            let mut velo = |k, y, alto, de, a, corte: f32, punta: f32, si: bool| {
                let c = l.capa((clave, k), Marco::nuevo(0., y, m.w, alto), 0., |l| l.recortado(Marco::nuevo(0., corte, m.w, alto + 2. * punta), punta, |l| l.velo(Marco::nuevo(0., 0., m.w, alto), de, a)));
                c.opacidad = si as u8 as f32;
            };
            velo(3, 0., aire.0, FONDO, FONDO.al(0.), 0., puntas.0, r.corrida > 0.);
            velo(8, m.h - aire.1, aire.1, FONDO.al(0.), FONDO, -2. * puntas.1, puntas.1, r.corrida < r.sobra());
            if r.sobra() > 0. {
                let (y, alto) = r.tirador();
                l.capa((clave, 4), Marco::nuevo(m.w - 8., y, 4., alto), 0., |l| l.caja(Marco::nuevo(0., 0., 4., alto), 2., VACIA)).mueve.1 = forma;
                l.capa((clave, 5), Marco::nuevo(m.w - CARRIL, 0., CARRIL, m.h), 0., |l| _ = l.toca(Marco::nuevo(0., 0., CARRIL, m.h), Que::Carril(clave), "", Papel::Boton));
            }
        })
        .recorta = true;
    }
}
