//! Lo que cuelga de la pastilla de la música: la ventana de su programa sin el borde ni los botones, con el marco de la casa. Tocar la pastilla de nuevo,
//! o ir a otra ventana, la guarda, y sigue sonando. Guardada vuelve a ser una ventana entera: si se la abre por otro lado, sale como siempre.
//! Cómo es se dice en `musica.colgar`: lo que se ve (`ancho` y `alto`), el borde que no se ve (`costado`) y la tira de los botones (`arriba`).
use crate::barra::*;
use crate::config::config;
use crate::*;
use std::sync::atomic::{AtomicU32, Ordering};
use windows::Win32::Graphics::Gdi::*;

const REDONDA: f32 = 20.;
/// Con la PC cargada hay programas que tardan más de un minuto en abrir.
const ABRE: u32 = 180_000;

fn medida(cual: &str) -> f32 {
    config("musica.colgar").en(cual).num().unwrap_or(0.) as f32
}
pub fn hay() -> bool {
    medida("ancho") > 0. && !musica::siempre().is_empty()
}

#[derive(Default)]
pub struct Colgada {
    pub ventana: isize,
    pub puesta: bool,
    /// Lo que se ve de ella, en nuestros puntos de la pantalla.
    donde: Marco,
    /// El lugar de la pastilla al tocarla.
    percha: Marco,
    con_foco: bool,
    desde: u64,
    retoque: u64,
    /// Hasta cuándo se espera que abra, y si se la pidió entera.
    espera: u64,
    grande: bool,
}
impl Colgada {
    pub fn abriendo(&self) -> bool {
        ahora() < self.espera
    }
    pub fn a_la_vista(&self) -> bool {
        self.ventana != 0 && unsafe { IsWindowVisible(hw(self.ventana)) }.as_bool()
    }
    /// Su ventana, se vea o no.
    pub fn buscar(&mut self) -> bool {
        if hay() && (self.ventana == 0 || !unsafe { IsWindow(Some(hw(self.ventana))) }.as_bool()) {
            self.ventana = 0;
            sistema::cada_ventana(|h| {
                if es_suya(h) && !sistema::titulo(h).is_empty() {
                    self.ventana = h.0 as isize;
                }
                self.ventana == 0
            });
        }
        self.ventana != 0
    }
}
fn es_suya(h: HWND) -> bool {
    let suelta = unsafe { GetWindow(h, GW_OWNER) }.is_err();
    suelta && sistema::id_de_programa(sistema::pid(h)).eq_ignore_ascii_case(musica::siempre())
}

/// Lo que se le pide a esa ventana va de a uno y aparte. Vale el último pedido.
fn en_orden(f: impl FnOnce() + Send + 'static) {
    static ORDEN: AtomicU32 = AtomicU32::new(0);
    static FILA: Fila = Fila::nueva("colgada");
    let mia = ORDEN.fetch_add(1, Ordering::AcqRel) + 1;
    FILA.pedir(move || {
        if ORDEN.load(Ordering::Acquire) == mia {
            f()
        }
    });
}
/// Entera de nuevo, por si estaba agrandada o en la barra.
unsafe fn normal(h: HWND) {
    unsafe {
        if IsZoomed(h).as_bool() || IsIconic(h).as_bool() {
            _ = ShowWindowAsync(h, SW_RESTORE);
        }
    }
}
const PONER: SET_WINDOW_POS_FLAGS = SET_WINDOW_POS_FLAGS(SWP_ASYNCWINDOWPOS.0 | SWP_SHOWWINDOW.0 | SWP_NOACTIVATE.0 | SWP_NOZORDER.0);

impl Isla {
    /// Tocar la pastilla la muestra; tocarla de nuevo la guarda. Cerrado, abre el programa ahí mismo.
    pub fn ver_colgada(&mut self, grande: bool) {
        self.guardar_celu(false); // cuelga una cosa por vez
        (self.c.grande, self.c.percha) = (grande, self.donde("disco"));
        if !self.c.buscar() {
            self.c.espera = ahora() + ABRE as u64;
            aparte(|| _ = sistema::abrir(&format!("{}{}", ventanas::TIENDA, musica::siempre()), ""));
            self.dentro_de(ABRE + 500, |_| musica::elegir());
            musica::elegir();
        } else if grande {
            self.soltar_colgada();
        } else if self.c.puesta && sistema::adelante().0 as isize == self.c.ventana {
            self.guardar_colgada();
        } else {
            self.colgar();
        }
        self.ensuciar(BARRA);
    }
    /// Nació una ventana: puede ser la que se estaba esperando.
    pub fn nacio_la_colgada(&mut self, h: isize) {
        if self.c.abriendo() && es_suya(hw(h)) {
            (self.c.espera, self.c.ventana) = (0, h);
            if self.c.grande { self.soltar_colgada() } else { self.colgar() }
        }
    }

    fn colgar(&mut self) {
        let ((w, h), p) = (self.pantalla(), self.c.percha);
        let (an, al) = (medida("ancho"), medida("alto").min(h - 2. * ENTRE - MUELLE - 24.));
        let x = (p.x + (p.w - an) / 2.).min(w - an - 14.).max(14.).round();
        self.c.donde = Marco::nuevo(x, h - 2. * ENTRE - MUELLE - 3. - al, an, al);
        let ya = ahora();
        (self.c.puesta, self.c.con_foco, self.c.desde) = (true, false, ya);
        self.acomodar_colgada();
        self.vistas[BARRA].ver(true);
        musica::elegir();
        self.al_frente(self.c.ventana, 8);
        self.dentro_de(50, move |i| i.mirar_colgada(ya));
    }
    fn acomodar_colgada(&mut self) {
        let (h, d, k) = (self.c.ventana, self.c.donde, self.vistas[BARRA].k);
        let p = |v: f32| (v * k).round() as i32;
        let (costado, arriba, x, y, w, a, r) = (p(medida("costado")), p(medida("arriba")), p(d.x), p(d.y), p(d.w), p(d.h), p(2. * REDONDA));
        self.c.retoque = ahora();
        en_orden(move || unsafe {
            normal(hw(h));
            SetWindowRgn(hw(h), Some(CreateRoundRectRgn(costado, arriba, costado + w + 1, arriba + a + 1, r, r)), true);
            _ = SetWindowPos(hw(h), None, x - costado, y - arriba, w + 2 * costado, a + arriba + costado, PONER);
        });
    }
    pub fn guardar_colgada(&mut self) {
        if std::mem::take(&mut self.c.puesta) {
            let h = self.c.ventana;
            en_orden(move || unsafe {
                _ = ShowWindow(hw(h), SW_HIDE);
                SetWindowRgn(hw(h), None, false);
            });
            self.descolgar();
        }
    }
    /// Vuelve a ser una ventana más, en el medio de la pantalla.
    fn soltar_colgada(&mut self) {
        let (h, k, (w, a)) = (self.c.ventana, self.vistas[BARRA].k, pantalla());
        let (an, al) = (((1280. * k) as i32).min(w - 32), ((820. * k) as i32).min(a - 100));
        en_orden(move || unsafe {
            SetWindowRgn(hw(h), None, true);
            normal(hw(h));
            _ = SetWindowPos(hw(h), None, (w - an) / 2, ((a - (70. * k) as i32 - al) / 2).max(16), an, al, PONER);
        });
        self.c.puesta = false;
        self.descolgar();
        self.al_frente(h, 8);
    }
    /// Ya no hay nada colgado: si la barra está abajo, su ventana se va con ella.
    pub fn descolgar(&mut self) {
        musica::elegir();
        self.dentro_de(160, |i| {
            if !i.b.abierta && !i.algo_cuelga() {
                i.vistas[BARRA].ver(false);
            }
        });
    }
    pub fn algo_cuelga(&self) -> bool {
        self.c.puesta || self.p.viendo
    }

    /// Si se fue el foco a otra ventana se guarda; si el programa se movió solo al abrir, se lo corrige.
    fn mirar_colgada(&mut self, desde: u64) {
        if !self.c.puesta || self.c.desde != desde {
            return;
        }
        let (f, h, ya) = (sistema::adelante(), hw(self.c.ventana), ahora());
        let Some(r) = sistema::lugar(h) else {
            (self.c.puesta, self.c.ventana) = (false, 0);
            return self.descolgar(); // la cerraron
        };
        self.c.con_foco |= f == h;
        if (self.c.con_foco || ya - desde >= 3000) && ya - self.c.retoque >= 350 {
            let ajena = !f.is_invalid() && f != h && !self.en_la_isla(f) && sistema::pid(f) != sistema::pid(h);
            if ajena {
                return self.guardar_colgada();
            }
            let (k, d) = (self.vistas[BARRA].k, self.c.donde);
            let p = |v: f32| (v * k).round() as i32;
            let mut caja = RECT::default();
            let bien = unsafe { IsWindowVisible(h).as_bool() && !IsZoomed(h).as_bool() && !IsIconic(h).as_bool() && GetWindowRgnBox(h, &mut caja).0 > 1 }
                && (r.left, r.top, r.right - r.left) == (p(d.x) - p(medida("costado")), p(d.y) - p(medida("arriba")), p(d.w) + 2 * p(medida("costado")));
            if !bien && ya - desde < 6000 {
                self.acomodar_colgada();
            } else if !bien {
                // Más tarde es que la agrandó o la cerró uno, con el teclado: que siga su camino.
                let h = self.c.ventana;
                en_orden(move || _ = unsafe { SetWindowRgn(hw(h), None, true) });
                self.c.puesta = false;
                return self.descolgar();
            }
        }
        self.dentro_de(50, move |i| i.mirar_colgada(desde));
    }
    /// La trae adelante, insistiendo: mientras abre, otro programa puede tomar el teclado.
    pub fn al_frente(&mut self, h: isize, veces: u32) {
        if sistema::adelante().0 as isize == h || !unsafe { IsWindow(Some(hw(h))) }.as_bool() {
            return;
        }
        self.despues.push(Box::new(move || {
            sistema::pedir_turno();
            sistema::traer(hw(h));
        }));
        if veces > 1 {
            self.dentro_de(120, move |i| i.al_frente(h, veces - 1));
        }
    }

    /// Su marco: una tarjeta como las demás con el hueco donde va ella. Pisa un punto del recorte, que Windows hace a los escalones.
    pub fn dibujar_colgada(&self, l: &mut Lienzo) {
        if self.c.puesta {
            let m = self.en_la_barra(self.c.donde.con(3.));
            let c = l.tarjeta("colgada", m, REDONDA + 3., |l| l.cosa(Cosa::Hueco(Marco::nuevo(4., 4., m.w - 8., m.h - 8.), REDONDA - 1.)));
            c.hueco = Some((Marco::nuevo(6., 6., m.w - 12., m.h - 12.), REDONDA - 3.));
            (c.nace, c.se_va) = (Some(ASOMA), Some(ASOMA));
        }
    }
    /// Un lugar de la pantalla, contado desde la esquina de la ventana de la barra.
    pub fn en_la_barra(&self, m: Marco) -> Marco {
        let (w, h) = self.pantalla();
        m.corrido((ANCHO - w) / 2., ALTO - h)
    }
}
