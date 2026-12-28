//! La placa de video. Cada pieza se dibuja una vez en su superficie y de ahí en más la mueve el compositor de Windows:
//! la animación corre en DWM, así que sigue pareja aunque el procesador esté lleno. Quieta no dibuja ni un cuadro.
use crate::lienzo::Foto;
use crate::util::paso;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::{Arc, Weak};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::UI::WindowsAndMessaging::GetCaretBlinkTime;
use windows::core::*;
use windows_numerics::{Matrix3x2, Vector2};

/// Un color como se escribe a mano: 0xAARRGGBB, sin multiplicar.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Tinta(pub u32);
impl Tinta {
    /// Más transparente: 1 la deja igual, 0 la borra.
    pub fn al(self, a: f32) -> Tinta {
        Tinta(self.0 & 0xFFFFFF | (((self.0 >> 24) as f32 * a.clamp(0., 1.)).round() as u32) << 24)
    }
    /// Lo que hay entre este color y el otro: con cero es éste, con uno es el otro.
    pub fn hacia(self, o: Tinta, t: f32) -> Tinta {
        let c = |n: u32| ((self.0 >> n & 255) as f32 + ((o.0 >> n & 255) as f32 - (self.0 >> n & 255) as f32) * t).round() as u32 & 255;
        Tinta(c(0) | c(8) << 8 | c(16) << 16 | c(24) << 24)
    }
    pub fn a_d2d(self) -> D2D1_COLOR_F {
        let c = |n: u32| (self.0 >> n & 255) as f32 / 255.;
        D2D1_COLOR_F { r: c(16), g: c(8), b: c(0), a: c(24) }
    }
}

/// Un rectángulo: dónde empieza y cuánto mide.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Marco {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
impl Marco {
    pub const fn nuevo(x: f32, y: f32, w: f32, h: f32) -> Marco {
        Marco { x, y, w, h }
    }
    pub fn tiene(&self, x: f32, y: f32) -> bool {
        self.w > 0. && x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    /// Con aire alrededor.
    pub fn con(&self, a: f32) -> Marco {
        Marco { x: self.x - a, y: self.y - a, w: self.w + 2. * a, h: self.h + 2. * a }
    }
    pub fn corrido(&self, x: f32, y: f32) -> Marco {
        Marco { x: self.x + x, y: self.y + y, ..*self }
    }
    /// Lo que tienen en común.
    pub fn cruce(&self, o: &Marco) -> Marco {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        Marco { x, y, w: (self.der().min(o.der()) - x).max(0.), h: (self.aba().min(o.aba()) - y).max(0.) }
    }
    /// El más chico que los tiene a los dos.
    pub fn junto(&self, o: &Marco) -> Marco {
        if self.w <= 0. || o.w <= 0. {
            return if self.w > 0. { *self } else { *o };
        }
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        Marco { x, y, w: self.der().max(o.der()) - x, h: self.aba().max(o.aba()) - y }
    }
    pub fn der(&self) -> f32 {
        self.x + self.w
    }
    pub fn aba(&self) -> f32 {
        self.y + self.h
    }
    pub fn a_d2d(&self) -> D2D_RECT_F {
        D2D_RECT_F { left: self.x, top: self.y, right: self.x + self.w, bottom: self.y + self.h }
    }
}

/// Cómo va algo de un lugar a otro.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Forma {
    /// Sin viaje.
    Ya,
    /// Parejo, en estos milisegundos. Es para lo que se funde.
    Recta(f32),
    /// Sale despacio y se va, en estos milisegundos.
    Arranca(f32),
    /// Como atado a un resorte: con qué fuerza tira y cuánto lo frenan (1 llega justo, menos se pasa un poco y vuelve).
    Resorte(f32, f32),
}
/// El de casi todo: rápido, y se pasa apenas.
pub const RESORTE: Forma = Forma::Resorte(26., 0.86);
/// Para lo chico y cercano, que tiene que sentirse pegado al mouse.
pub const VIVO: Forma = Forma::Resorte(42., 0.9);
/// Para lo que no se puede pasar: una lista que se corre, un ancho.
pub const JUSTO: Forma = Forma::Resorte(30., 1.);

unsafe extern "system" {
    fn QueryPerformanceCounter(n: *mut i64) -> i32;
    fn QueryPerformanceFrequency(n: *mut i64) -> i32;
}
/// El mismo reloj que usa el compositor.
fn reloj() -> i64 {
    let mut n = 0;
    unsafe { QueryPerformanceCounter(&mut n) };
    n
}
fn por_segundo() -> f32 {
    static F: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *F.get_or_init(|| {
        let mut n = 1;
        unsafe { QueryPerformanceFrequency(&mut n) };
        n as f32
    })
}

/// Lo que vale algo que se mueve. Se sabe dónde está y a qué velocidad va en cada momento, así se lo puede torcer a mitad de camino sin que salte.
#[derive(Clone, Copy, Debug)]
pub struct Valor {
    de: f32,
    pub a: f32,
    /// La velocidad con la que salió, por segundo.
    v: f32,
    forma: Forma,
    desde: i64,
    /// Los segundos que tarda en quedarse quieto.
    dura: f32,
}
impl Valor {
    pub fn quieto(a: f32) -> Valor {
        Valor { de: a, a, v: 0., forma: Forma::Ya, desde: 0, dura: 0. }
    }
    /// De donde está ahora hasta `a`. `fino`: lo que ya no se nota que falta.
    pub fn hacia(&self, a: f32, forma: Forma, fino: f32) -> Valor {
        if forma == Forma::Ya {
            return Valor::quieto(a);
        }
        let desde = reloj();
        let (de, v) = self.en(desde);
        let dura = match forma {
            Forma::Ya => 0.,
            Forma::Recta(ms) | Forma::Arranca(ms) => ms / 1000.,
            Forma::Resorte(w, z) => (((de - a).abs() + v.abs() / w) / fino).max(1.).ln() / (w * z.min(1.)) * if z >= 1. { 1.4 } else { 1. },
        };
        Valor { de, a, v, forma, desde, dura }
    }
    /// Dónde está y a qué velocidad va, a `t` segundos de haber salido.
    fn a_los(&self, t: f32) -> (f32, f32) {
        if t >= self.dura {
            return (self.a, 0.);
        }
        let t = t.max(0.);
        let d = self.a - self.de;
        match self.forma {
            Forma::Ya => (self.a, 0.),
            Forma::Recta(_) => (self.de + d * t / self.dura, d / self.dura),
            Forma::Arranca(_) => (self.de + d * (t / self.dura).powi(3), 3. * d * t * t / self.dura.powi(3)),
            Forma::Resorte(w, z) if z >= 1. => {
                let (x, e) = (-d, (-w * t).exp());
                let b = self.v + w * x;
                (self.a + e * (x + b * t), e * (b - w * (x + b * t)))
            }
            Forma::Resorte(w, z) => {
                let (x, e, wd) = (-d, (-z * w * t).exp(), w * (1. - z * z).sqrt());
                let b = (self.v + z * w * x) / wd;
                let (s, c) = (wd * t).sin_cos();
                (self.a + e * (x * c + b * s), e * ((b * wd - z * w * x) * c - (x * wd + z * w * b) * s))
            }
        }
    }
    fn en(&self, cuando: i64) -> (f32, f32) {
        self.a_los((cuando - self.desde) as f32 / por_segundo())
    }
    pub fn ahora(&self) -> f32 {
        if self.dura == 0. { self.a } else { self.en(reloj()).0 }
    }
    /// Los milisegundos que le quedan de viaje.
    pub fn falta(&self) -> f32 {
        if self.dura == 0. { 0. } else { (self.dura - (reloj() - self.desde) as f32 / por_segundo()).max(0.) * 1000. }
    }
}

pub fn sale<T>(f: impl FnOnce(*mut Option<T>) -> Result<()>) -> Result<T> {
    let mut x = None;
    f(&mut x)?;
    x.ok_or_else(Error::empty)
}

pub fn formato(destino: bool) -> D2D1_BITMAP_PROPERTIES1 {
    D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
        dpiX: 96.,
        dpiY: 96.,
        bitmapOptions: if destino { D2D1_BITMAP_OPTIONS_TARGET } else { D2D1_BITMAP_OPTIONS_NONE },
        ..Default::default()
    }
}

pub struct Placa {
    d3d: ID3D11Device,
    pub d2d: ID2D1Device,
    comp: IDCompositionDesktopDevice,
    /// Las placas que había cuando se tomó ésta.
    placas: IDXGIFactory1,
    /// Para lo que no va a una pieza: subir imágenes, medir, sacar fotos.
    pub suelto: ID2D1DeviceContext,
    pub pincel: ID2D1SolidColorBrush,
    /// Las líneas terminan redondas.
    pub punta: ID2D1StrokeStyle1,
    /// Con qué se hacen las formas.
    pub fabrica: ID2D1Factory1,
    sombras: RefCell<Vec<(u32, u32, ID2D1Bitmap1)>>,
    fotos: RefCell<HashMap<u64, (Weak<Foto>, ID2D1Bitmap1)>>,
    caminos: RefCell<HashMap<&'static str, ID2D1PathGeometry1>>,
    falta: Cell<bool>,
    /// Windows tiene apagadas las animaciones, o es una foto: todo va directo a su lugar.
    pub quieta: Cell<bool>,
}

impl Placa {
    fn como(&self, f: Forma) -> Forma {
        if self.quieta.get() { Forma::Ya } else { f }
    }

    pub fn nueva() -> Result<Placa> {
        unsafe {
            let d3d = dispositivo(D3D11_CREATE_DEVICE_FLAG(0))?;
            let dx: IDXGIDevice = d3d.cast()?;
            let fab: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let d2d = fab.CreateDevice(&dx)?;
            let suelto = d2d.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let pincel = suelto.CreateSolidColorBrush(&Tinta(0xFFFFFFFF).a_d2d(), None)?;
            let punta = fab.CreateStrokeStyle(&D2D1_STROKE_STYLE_PROPERTIES1 { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 1., ..Default::default() }, None)?;
            let comp: IDCompositionDesktopDevice = DCompositionCreateDevice3(&d2d)?;
            Ok(Placa { d3d, d2d, comp, placas: CreateDXGIFactory1()?, suelto, pincel, punta, fabrica: fab, sombras: RefCell::default(), fotos: RefCell::default(), caminos: RefCell::default(), falta: Cell::new(false), quieta: Cell::new(false) })
        }
    }

    /// Si la placa se cayó (otro programa la colgó, volvió de suspender) hay que armar todo de nuevo. Y si cambió el controlador también: mientras se
    /// instala dibuja el procesador, y hay que volver.
    pub fn viva(&self) -> bool {
        paso("ver la placa", || unsafe { self.placas.IsCurrent().as_bool() && self.d3d.GetDeviceRemovedReason().is_ok() && self.comp.cast::<IDCompositionDevice>().map_or(true, |d| d.CheckDeviceState().is_ok_and(|b| b.as_bool())) })
    }

    /// Lo que ya no está en ninguna ventana se va en el próximo envío: acá, aunque no haya más.
    pub fn soltar(&self) {
        _ = unsafe { self.comp.Commit() };
    }

    pub fn escena(&self, h: HWND) -> Result<Escena> {
        unsafe {
            let destino = self.comp.CreateTargetForHwnd(h, true)?;
            let raiz: IDCompositionVisual2 = self.comp.CreateVisual()?;
            destino.SetRoot(&raiz)?;
            Ok(Escena { _destino: destino, raiz })
        }
    }

    /// Lo que se tocó desde la última vez sale todo junto, en el mismo cuadro.
    pub fn mandar(&self) {
        if self.falta.replace(false) {
            _ = paso("mandar", || unsafe { self.comp.Commit() });
        }
    }

    pub fn pieza(&self) -> Result<Pieza> {
        unsafe {
            let v: IDCompositionVisual3 = self.comp.CreateVisual()?.cast()?;
            v.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR)?;
            Ok(Pieza { visual: v, superficie: None, px: (0, 0), escalas: None, x: Valor::quieto(0.), y: Valor::quieto(0.), opacidad: Valor::quieto(1.), escala: Valor::quieto(1.) })
        }
    }

    /// El mismo viaje, contado para el compositor: tramos de curva que empalman en lugar y en velocidad, con la hora de salida puesta.
    /// Los que siguen no dependen de este programa.
    fn animacion(&self, v: &Valor) -> Result<IDCompositionAnimation> {
        unsafe {
            let a = self.comp.CreateAnimation()?;
            a.SetAbsoluteBeginTime(v.desde)?;
            let n = match v.forma {
                Forma::Resorte(w, _) => (v.dura * w * 2.).ceil().clamp(4., 40.) as usize,
                _ => 1,
            };
            let h = v.dura / n as f32;
            for i in 0..n {
                let t = i as f32 * h;
                let ((p, vp), (q, vq)) = (v.a_los(t), v.a_los(t + h * 0.9999));
                let d = (q - p) / h;
                a.AddCubic(t as f64, p, vp, (3. * d - 2. * vp - vq) / h, (vp + vq - 2. * d) / (h * h))?;
            }
            a.End(v.dura as f64, v.a)?;
            Ok(a)
        }
    }

    /// La sombra de una caja redondeada, hecha una sola vez por tamaño de esquina. Se estira por el medio.
    pub fn sombra(&self, radio: f32, k: f32) -> Result<ID2D1Bitmap1> {
        let clave = (radio.to_bits(), k.to_bits());
        if let Some(x) = self.sombras.borrow().iter().find(|x| (x.0, x.1) == clave) {
            return Ok(x.2.clone());
        }
        let (lado, px) = sombreado(radio * k, DESENFOQUE * k, Tinta(0x66000000));
        let b = self.imagen(lado, lado, &px)?;
        self.sombras.borrow_mut().push((clave.0, clave.1, b.clone()));
        Ok(b)
    }
    /// Lo mismo, de un color entero y sin puntas. El color cambia con lo que haya en la pantalla: queda guardado el último.
    pub fn niebla(&self, t: Tinta, k: f32) -> Result<ID2D1Bitmap1> {
        let clave = (t.0 | 0xFF << 24, k.to_bits());
        if let Some(x) = self.sombras.borrow().iter().find(|x| (x.0, x.1) == clave) {
            return Ok(x.2.clone());
        }
        let (lado, px) = sombreado(0., NIEBLA * k, Tinta(clave.0));
        let b = self.imagen(lado, lado, &px)?;
        let mut hay = self.sombras.borrow_mut();
        hay.retain(|x| x.0 >> 24 != 0xFF);
        hay.push((clave.0, clave.1, b.clone()));
        Ok(b)
    }

    /// Una imagen de colores ya multiplicados por su transparencia, cuatro bytes por punto: azul, verde, rojo y alfa.
    pub fn imagen(&self, w: u32, h: u32, px: &[u8]) -> Result<ID2D1Bitmap1> {
        assert!(px.len() >= (w * h * 4) as usize);
        unsafe { self.suelto.CreateBitmap(D2D_SIZE_U { width: w, height: h }, Some(px.as_ptr() as *const _), w * 4, &formato(false)) }
    }

    /// La misma foto se le pasa a la placa una sola vez.
    pub fn subida(&self, f: &Arc<Foto>) -> Option<ID2D1Bitmap1> {
        if let Some(x) = self.fotos.borrow().get(&f.id) {
            return Some(x.1.clone());
        }
        let b = self.imagen(f.w, f.h, &f.px).ok()?;
        let mut hay = self.fotos.borrow_mut();
        if hay.len() % 64 == 63 {
            hay.retain(|_, x| x.0.strong_count() > 0);
        }
        hay.insert(f.id, (Arc::downgrade(f), b.clone()));
        Some(b)
    }

    /// Un dibujo hecho de líneas, listo para trazar.
    pub fn camino(&self, s: &'static str) -> Option<ID2D1PathGeometry1> {
        if let Some(g) = self.caminos.borrow().get(s) {
            return Some(g.clone());
        }
        let g = trazar(&self.fabrica, s).ok()?;
        self.caminos.borrow_mut().insert(s, g.clone());
        Some(g)
    }

    /// Un lienzo suelto, para las fotos: devuelve los puntos de lo que se dibuje.
    pub fn retratar(&self, w: u32, h: u32, f: impl FnOnce(&ID2D1DeviceContext)) -> Result<Vec<u8>> {
        unsafe {
            let t = self.suelto.CreateBitmap(D2D_SIZE_U { width: w, height: h }, None, 0, &formato(true))?;
            let mut p = formato(false);
            p.bitmapOptions = D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW;
            let copia = self.suelto.CreateBitmap(D2D_SIZE_U { width: w, height: h }, None, 0, &p)?;
            self.suelto.SetTarget(&t);
            self.suelto.BeginDraw();
            self.suelto.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            self.suelto.Clear(None);
            f(&self.suelto);
            self.suelto.SetTransform(&Matrix3x2::identity());
            let r = self.suelto.EndDraw(None, None);
            self.suelto.SetTarget(None);
            r?;
            copia.CopyFromBitmap(None, &t, None)?;
            let m = copia.Map(D2D1_MAP_OPTIONS_READ)?;
            let mut v = Vec::with_capacity((w * h * 4) as usize);
            for y in 0..h as usize {
                v.extend_from_slice(std::slice::from_raw_parts(m.bits.add(y * m.pitch as usize), w as usize * 4));
            }
            copia.Unmap()?;
            Ok(v)
        }
    }
}

/// Un dibujo escrito como en un SVG, con las órdenes en mayúscula: M L H V C A Z.
pub fn trazar(f: &ID2D1Factory1, s: &str) -> Result<ID2D1PathGeometry1> {
    let v = |x: f32, y: f32| Vector2 { x, y };
    unsafe {
        let g = f.CreatePathGeometry()?;
        let t = g.Open()?;
        let (mut en, mut abierta) = ((0., 0.), false);
        for orden in s.split_inclusive(|c: char| c.is_ascii_alphabetic()).zip(s.split(|c: char| c.is_ascii_alphabetic()).skip(1)) {
            let n: Vec<f32> = orden.1.split([' ', ',']).filter_map(|x| x.parse().ok()).collect();
            match orden.0.chars().last().unwrap_or_default() {
                'M' => {
                    if abierta {
                        t.EndFigure(D2D1_FIGURE_END_OPEN);
                    }
                    en = (n[0], n[1]);
                    t.BeginFigure(v(en.0, en.1), D2D1_FIGURE_BEGIN_HOLLOW);
                    abierta = true;
                }
                'L' => n.chunks_exact(2).for_each(|p| {
                    en = (p[0], p[1]);
                    t.AddLine(v(en.0, en.1));
                }),
                'H' => n.iter().for_each(|x| {
                    en.0 = *x;
                    t.AddLine(v(en.0, en.1));
                }),
                'V' => n.iter().for_each(|y| {
                    en.1 = *y;
                    t.AddLine(v(en.0, en.1));
                }),
                'C' => n.chunks_exact(6).for_each(|p| {
                    en = (p[4], p[5]);
                    t.AddBezier(&D2D1_BEZIER_SEGMENT { point1: v(p[0], p[1]), point2: v(p[2], p[3]), point3: v(p[4], p[5]) });
                }),
                'A' => n.chunks_exact(7).for_each(|p| {
                    en = (p[5], p[6]);
                    t.AddArc(&D2D1_ARC_SEGMENT {
                        point: v(p[5], p[6]),
                        size: D2D_SIZE_F { width: p[0], height: p[1] },
                        rotationAngle: p[2],
                        sweepDirection: if p[4] != 0. { D2D1_SWEEP_DIRECTION_CLOCKWISE } else { D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE },
                        arcSize: if p[3] != 0. { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
                    });
                }),
                'Z' if abierta => {
                    t.EndFigure(D2D1_FIGURE_END_CLOSED);
                    abierta = false;
                }
                _ => {}
            }
        }
        if abierta {
            t.EndFigure(D2D1_FIGURE_END_OPEN);
        }
        t.Close()?;
        Ok(g)
    }
}
/// Una línea suave que pasa cerca de todos esos puntos.
pub fn hilar(f: &ID2D1Factory1, p: &[(f32, f32)]) -> Result<ID2D1PathGeometry1> {
    let v = |p: (f32, f32)| Vector2 { x: p.0, y: p.1 };
    unsafe {
        let g = f.CreatePathGeometry()?;
        let t = g.Open()?;
        t.BeginFigure(v(p[0]), D2D1_FIGURE_BEGIN_HOLLOW);
        for x in p.windows(2) {
            t.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT { point1: v(x[0]), point2: v(((x[0].0 + x[1].0) / 2., (x[0].1 + x[1].1) / 2.)) });
        }
        t.AddLine(v(p[p.len() - 1]));
        t.EndFigure(D2D1_FIGURE_END_OPEN);
        t.Close()?;
        Ok(g)
    }
}

pub fn dispositivo(mas: D3D11_CREATE_DEVICE_FLAG) -> Result<ID3D11Device> {
    unsafe {
        // La que tiene enchufado el monitor: dibujar en la otra obliga a pasarle cada cuadro.
        let fab: IDXGIFactory1 = CreateDXGIFactory1()?;
        let con_monitor = (0..).map_while(|i| fab.EnumAdapters1(i).ok()).find(|a| a.EnumOutputs(0).is_ok()).and_then(|a| a.cast::<IDXGIAdapter>().ok());
        let crear = |a: Option<&IDXGIAdapter>, tipo| {
            sale(|x| {
                D3D11CreateDevice(a, tipo, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT | mas, None, D3D11_SDK_VERSION, Some(x), None, None)
            })
        };
        if let Some(a) = &con_monitor
            && let Ok(d) = crear(Some(a), D3D_DRIVER_TYPE_UNKNOWN)
        {
            return Ok(d);
        }
        crear(None, D3D_DRIVER_TYPE_HARDWARE).or_else(|_| crear(None, D3D_DRIVER_TYPE_WARP)) // sin placa la dibuja el procesador
    }
}

pub const DESENFOQUE: f32 = 18.;
pub const NIEBLA: f32 = 24.;

/// Los puntos de una sombra: el cuadrado más chico que tiene las cuatro esquinas y un punto para estirar en el medio.
fn sombreado(radio: f32, desenfoque: f32, t: Tinta) -> (u32, Vec<u8>) {
    let (borde, r) = (desenfoque.ceil(), radio);
    let lado = (2. * (borde + r.max(borde)) + 1.) as usize;
    let mitad = lado as f32 / 2. - borde;
    let mut a: Vec<f32> = (0..lado * lado)
        .map(|i| {
            let (x, y) = ((i % lado) as f32 + 0.5 - lado as f32 / 2., (i / lado) as f32 + 0.5 - lado as f32 / 2.);
            let (qx, qy) = (x.abs() - mitad + r, y.abs() - mitad + r);
            let d = qx.max(0.).hypot(qy.max(0.)) + qx.max(qy).min(0.) - r;
            (0.5 - d).clamp(0., 1.)
        })
        .collect();
    // Tres pasadas de promedio son casi una campana de Gauss.
    let paso = ((desenfoque / 3.) * 1.88 / 2.).round().max(1.) as isize;
    let mut b = a.clone();
    for _ in 0..3 {
        for (salto, otro) in [(1, lado), (lado, 1)] {
            for f in 0..lado {
                let en = |i: isize| if i < 0 || i >= lado as isize { None } else { Some(f * otro + i as usize * salto) };
                let mut s = 0.;
                for i in -paso..=paso {
                    s += en(i).map_or(0., |j| a[j]);
                }
                for i in 0..lado as isize {
                    b[en(i).unwrap()] = s / (2 * paso + 1) as f32;
                    s += en(i + paso + 1).map_or(0., |j| a[j]) - en(i - paso).map_or(0., |j| a[j]);
                }
            }
            std::mem::swap(&mut a, &mut b);
        }
    }
    let (c, alfa) = ([t.0 & 255, t.0 >> 8 & 255, t.0 >> 16 & 255].map(|x| x as f32), (t.0 >> 24) as f32);
    (lado as u32, a.iter().map(|v| v.clamp(0., 1.) * alfa).flat_map(|a| [c[0] * a / 255., c[1] * a / 255., c[2] * a / 255., a].map(|x| x.round() as u8)).collect())
}

/// Algo que se dibuja solo, como un video: la pieza muestra esta cadena, estirada a su tamaño. Con el mismo número es la misma.
#[derive(Clone)]
pub struct Pantalla {
    pub id: u64,
    pub cadena: IDXGISwapChain1,
    pub w: u32,
    pub h: u32,
}

/// Lo que se prende y se apaga sin parar. Lo repite el compositor solo.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pulso {
    /// Prendida y apagada, al paso que uno eligió en Windows. Si el número cambia, empieza de nuevo prendida.
    Cursor(u32),
    /// Va y viene, despacio: algo está por llegar.
    Espera,
    /// Se prende dos veces y queda como estaba: algo llegó.
    Dos,
}

/// Lo que hay adentro de una ventana.
pub struct Escena {
    _destino: IDCompositionTarget,
    raiz: IDCompositionVisual2,
}
impl Escena {
    pub fn vaciar(&self, p: &Placa) {
        _ = unsafe { self.raiz.RemoveAllVisuals() };
        p.falta.set(true);
    }
    /// La pone arriba de todas las demás.
    pub fn sumar(&self, p: &Placa, z: &Pieza) {
        _ = unsafe { self.raiz.AddVisual(&z.visual, false, None) };
        p.falta.set(true);
    }
}

/// Un dibujo suelto que el compositor puede mover, fundir y recortar sin volver a dibujarlo. Todo va en puntos de la pantalla.
pub struct Pieza {
    visual: IDCompositionVisual3,
    superficie: Option<IDCompositionSurface>,
    px: (u32, u32),
    escalas: Option<IDCompositionScaleTransform>,
    pub x: Valor,
    pub y: Valor,
    pub opacidad: Valor,
    pub escala: Valor,
}

impl Pieza {
    pub fn vaciar(&self, p: &Placa) {
        _ = unsafe { self.visual.RemoveAllVisuals() };
        p.falta.set(true);
    }
    /// Adentro de otra, para que se mueva con ella.
    pub fn colgar(&self, p: &Placa, de: &Pieza) {
        _ = unsafe { de.visual.AddVisual(&self.visual, false, None) };
        p.falta.set(true);
    }

    #[cfg(test)]
    pub fn dibujada(&self) -> bool {
        self.superficie.is_some()
    }
    pub fn borrar(&mut self, p: &Placa) {
        _ = unsafe { self.visual.SetContent(None) };
        self.superficie = None;
        p.falta.set(true);
    }
    /// `f` recibe el lienzo ya vacío, con el cero en la esquina de la pieza.
    pub fn dibujar(&mut self, p: &Placa, w: u32, h: u32, f: impl FnOnce(&ID2D1DeviceContext, &Matrix3x2)) -> Result<()> {
        unsafe {
            let (w, h) = (w.max(1), h.max(1));
            if self.superficie.is_none() || self.px != (w, h) {
                let s = paso("superficie", || p.comp.CreateSurface(w, h, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_ALPHA_MODE_PREMULTIPLIED))?;
                self.visual.SetContent(&s)?;
                self.superficie = Some(s);
                self.px = (w, h);
            }
            let s = self.superficie.as_ref().unwrap();
            let mut en = POINT::default();
            let dc: ID2D1DeviceContext = paso("empezar a dibujar", || s.BeginDraw(None, &mut en))?;
            dc.SetDpi(96., 96.);
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let base = Matrix3x2::translation(en.x as f32, en.y as f32);
            dc.SetTransform(&base);
            dc.Clear(None);
            f(&dc, &base);
            p.falta.set(true);
            paso("terminar de dibujar", || s.EndDraw())
        }
    }

    pub fn mover_x(&mut self, p: &Placa, a: f32, c: Forma) {
        self.x = self.x.hacia(a, p.como(c), 0.3);
        _ = unsafe { if self.x.dura > 0. { p.animacion(&self.x).and_then(|x| self.visual.SetOffsetX(&x)) } else { self.visual.SetOffsetX2(a) } };
        p.falta.set(true);
    }
    pub fn mover_y(&mut self, p: &Placa, a: f32, c: Forma) {
        self.y = self.y.hacia(a, p.como(c), 0.3);
        _ = unsafe { if self.y.dura > 0. { p.animacion(&self.y).and_then(|x| self.visual.SetOffsetY(&x)) } else { self.visual.SetOffsetY2(a) } };
        p.falta.set(true);
    }
    pub fn fundir(&mut self, p: &Placa, a: f32, c: Forma) {
        self.opacidad = self.opacidad.hacia(a, p.como(c), 0.004);
        _ = unsafe { if self.opacidad.dura > 0. { p.animacion(&self.opacidad).and_then(|x| self.visual.SetOpacity(&x)) } else { self.visual.SetOpacity2(a) } };
        p.falta.set(true);
    }
    pub fn latir(&self, p: &Placa, como: Option<Pulso>) {
        let ms = unsafe { GetCaretBlinkTime() };
        _ = (|| unsafe {
            let a = p.comp.CreateAnimation()?;
            if como == Some(Pulso::Espera) && !p.quieta.get() {
                a.AddSinusoidal(0., 0.65, 0.35, 1. / 1.4, 90.)?;
                return self.visual.SetOpacity(&a);
            }
            if como == Some(Pulso::Dos) && !p.quieta.get() {
                a.AddCubic(0., 0., 0., 0., 0.)?;
                a.AddSinusoidal(0.2, 0.5, 0.5, 1. / 0.84, -90.)?;
                a.End(0.2 + 2. * 0.84, self.opacidad.a)?;
                return self.visual.SetOpacity(&a);
            }
            if !matches!(como, Some(Pulso::Cursor(_))) || ms == 0 || ms == u32::MAX || p.quieta.get() {
                return self.visual.SetOpacity2(self.opacidad.a);
            }
            let (s, f) = (ms as f64 / 1000., 0.09);
            a.AddCubic(0., 1., 0., 0., 0.)?;
            a.AddCubic(s, 1., -1. / f as f32, 0., 0.)?;
            a.AddCubic(s + f, 0., 0., 0., 0.)?;
            a.AddCubic(2. * s, 0., 1. / f as f32, 0., 0.)?;
            a.AddRepeat(2. * s + f, 2. * s + f)?;
            self.visual.SetOpacity(&a)
        })();
        p.falta.set(true);
    }
    /// Agranda o achica alrededor de ese punto, contado desde su esquina.
    pub fn agrandar(&mut self, p: &Placa, a: f32, centro: (f32, f32), c: Forma) {
        self.escala = self.escala.hacia(a, p.como(c), 0.002);
        let r = (|| unsafe {
            if self.escalas.is_none() {
                let t = p.comp.CreateScaleTransform()?;
                self.visual.SetTransform(&t)?;
                self.escalas = Some(t);
            }
            let t = self.escalas.as_ref().unwrap();
            t.SetCenterX2(centro.0)?;
            t.SetCenterY2(centro.1)?;
            if self.escala.dura > 0. {
                let x = p.animacion(&self.escala)?;
                t.SetScaleX(&x)?;
                t.SetScaleY(&x)
            } else {
                t.SetScaleX2(a)?;
                t.SetScaleY2(a)
            }
        })();
        _ = r;
        p.falta.set(true);
    }
    /// Los milisegundos que le quedan a lo que más tarde.
    pub fn falta(&self) -> f32 {
        self.x.falta().max(self.y.falta()).max(self.opacidad.falta()).max(self.escala.falta())
    }
    /// Lo de afuera de este marco, medido desde su esquina, no se ve. Va con las puntas así de redondas.
    pub fn recortar(&self, p: &Placa, r: Option<(Marco, f32)>) {
        _ = (|| unsafe {
            let Some((r, radio)) = r else { return self.visual.SetClip(None) };
            if radio <= 0. {
                return self.visual.SetClip2(&r.a_d2d());
            }
            let c = p.comp.CreateRectangleClip()?;
            (c.SetLeft2(r.x)?, c.SetTop2(r.y)?, c.SetRight2(r.der())?, c.SetBottom2(r.aba())?);
            (c.SetTopLeftRadiusX2(radio)?, c.SetTopLeftRadiusY2(radio)?, c.SetTopRightRadiusX2(radio)?, c.SetTopRightRadiusY2(radio)?);
            (c.SetBottomLeftRadiusX2(radio)?, c.SetBottomLeftRadiusY2(radio)?, c.SetBottomRightRadiusX2(radio)?, c.SetBottomRightRadiusY2(radio)?);
            self.visual.SetBorderMode(DCOMPOSITION_BORDER_MODE_SOFT)?;
            self.visual.SetClip(&c)
        })();
        p.falta.set(true);
    }
    /// Lo que se ve acá lo dibuja otro, con este tamaño por cada punto suyo. No es para una pieza que además se dibuja o se agranda.
    pub fn mostrar(&mut self, p: &Placa, de: Option<(&IDXGISwapChain1, f32, f32)>) {
        let v: &IDCompositionVisual = &self.visual;
        _ = (|| unsafe {
            let Some((cadena, x, y)) = de else { return v.SetContent(None) };
            v.SetTransform2(&Matrix3x2::scale(x, y))?;
            v.SetContent(cadena)
        })();
        p.falta.set(true);
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    /// Los tramos que recibe el compositor dan lo mismo que la cuenta, y torcer a mitad de camino no salta.
    #[test]
    fn resortes() {
        for f in [RESORTE, VIVO, JUSTO, Forma::Resorte(12., 0.5)] {
            let v = Valor { de: 92., a: 0., v: 300., forma: f, desde: 0, dura: 0.6 };
            let (h, mut peor) = (0.0005, 0f32);
            for i in 1..1100 {
                let t = i as f32 * h;
                let ((a, _), (b, vb), (c, _)) = (v.a_los(t - h), v.a_los(t), v.a_los(t + h));
                peor = peor.max(((c - a) / (2. * h) - vb).abs());
                assert!((b - a).abs() < 5., "salta en {t}");
            }
            assert!(peor < 40., "la velocidad no es la que dice: {peor}");
            let s = Valor { dura: 5., ..v }.hacia(50., f, 0.3);
            assert!((s.a_los(0.).0 - s.de).abs() < 0.01 && (s.a_los(0.).1 - s.v).abs() < 0.5);
            assert!((s.a_los(s.dura * 0.999).0 - 50.).abs() < 2., "no llega: {:?}", s.a_los(s.dura * 0.999));
        }
    }
}
