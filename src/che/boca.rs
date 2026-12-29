//! Lo que se oye. Un solo caño de sonido abierto mientras dura la charla: la voz empieza apenas llega y se calla al toque.
use super::estira::Estira;
use super::*;
use crate::salida;
use std::collections::VecDeque;
use windows::Win32::Media::Audio::*;
use windows::core::*;

pub enum Paso {
    Empezo(u32),
    Termino(u32),
}

pub const HZ: u32 = 24000;
/// Lo que hay siempre listo para sonar.
const LISTO: u32 = HZ * 30 / 1000;

/// Una de las cosas que dice. Se guarda el lugar al empezar a escribirla: suenan en ese orden, aunque el sonido llegue al revés.
struct Suya {
    id: u32,
    estira: Estira,
    son: VecDeque<f32>,
    llego: usize,
    sono: usize,
    entera: bool,
    callada: bool,
}
#[derive(Default)]
struct Adentro {
    fila: VecDeque<Suya>,
    ritmo: f64,
    nivel: f32,
    basta: bool,
}
pub struct Boca(Arc<Mutex<Adentro>>);

impl Drop for Boca {
    fn drop(&mut self) {
        self.0.lock().unwrap().basta = true;
    }
}

impl Boca {
    pub fn abrir(avisa: Sender<Ev>) -> Boca {
        let d = Arc::new(Mutex::new(Adentro { ritmo: config("che.ritmo").num().unwrap_or(1.12), ..Default::default() }));
        let b = Boca(d.clone());
        hilo("boca", move || {
            let (mut caidas, mut probo) = (0, 0);
            while !d.lock().unwrap().basta {
                let t = ahora();
                if config("che.mudo").si() || caidas > 5 && ahora() - probo < 10_000 {
                    // Sin parlantes la charla sigue: pasa a su paso, y se lee.
                    dar(&d, &avisa, &mut [0.; HZ as usize / 50]);
                    std::thread::sleep(Duration::from_millis(20));
                } else if let Err(e) = unsafe { sonar(&d, &avisa) } {
                    // Al volver de dormir o al cambiar de auriculares tarda unos segundos en haber por dónde.
                    caidas = if ahora() - t > 5000 { 1 } else { (caidas + 1).min(6) };
                    probo = ahora();
                    if caidas < 6 {
                        anotar(format!("se cayó la voz de Che: {e}"));
                        std::thread::sleep(Duration::from_millis([60, 200, 600, 1200, 2500][caidas - 1]));
                    }
                }
            }
        });
        b
    }

    fn con<T>(&self, id: u32, f: impl FnOnce(&mut Suya) -> T) -> Option<T> {
        self.0.lock().unwrap().fila.iter_mut().find(|s| s.id == id && !s.callada).map(f)
    }
    /// Va a hablar: le guarda el lugar, que el sonido viene después.
    pub fn lugar(&self, id: u32) {
        let mut d = self.0.lock().unwrap();
        let estira = Estira::nuevo(d.ritmo);
        d.fila.push_back(Suya { id, estira, son: VecDeque::new(), llego: 0, sono: 0, entera: false, callada: false });
    }
    pub fn sumar(&self, id: u32, son: &[u8]) {
        self.con(id, |s| {
            let antes = s.son.len();
            s.estira.pasar(son.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.), false, &mut s.son);
            s.llego += s.son.len() - antes;
        });
    }
    /// No viene más de ése.
    pub fn entera(&self, id: u32) {
        self.con(id, |s| {
            let antes = s.son.len();
            s.estira.pasar(std::iter::empty(), true, &mut s.son);
            s.llego += s.son.len() - antes;
            s.entera = true;
        });
    }
    /// Cortado en seco hace «clic»: se va en cinco milésimas.
    pub fn callar(&self) {
        let mut d = self.0.lock().unwrap();
        d.fila.truncate(1);
        if let Some(s) = d.fila.front_mut() {
            (s.callada, s.entera) = (true, true);
            s.son.truncate(HZ as usize / 200);
            let n = s.son.len() as f32;
            s.son.iter_mut().enumerate().for_each(|(i, x)| *x *= 1. - i as f32 / n);
        }
    }
    pub fn sonando(&self) -> bool {
        self.0.lock().unwrap().fila.iter().any(|s| !s.callada && (s.sono > 0 || !s.son.is_empty()))
    }
    /// Segundos que se oyeron, de cuántos llegaron, y si ya están todos.
    pub fn cuanto(&self, id: u32) -> Option<(f32, f32, bool)> {
        self.con(id, |s| (s.sono.saturating_sub(LISTO as usize) as f32 / HZ as f32, s.llego as f32 / HZ as f32, s.entera))
    }
    pub fn nivel(&self) -> f32 {
        self.0.lock().unwrap().nivel
    }
}

/// Lo que toca sonar ahora. Lo que falta va en silencio.
fn dar(d: &Mutex<Adentro>, avisa: &Sender<Ev>, sale: &mut [f32]) {
    let mut d = d.lock().unwrap();
    let mut n = 0;
    while let Some(s) = d.fila.front_mut() {
        if s.sono == 0 && !s.son.is_empty() && !s.callada {
            _ = avisa.send(Ev::Boca(Paso::Empezo(s.id)));
        }
        while n < sale.len() && let Some(x) = s.son.pop_front() {
            sale[n] = x;
            n += 1;
            s.sono += 1;
        }
        if !s.entera || !s.son.is_empty() {
            break;
        }
        if !s.callada {
            _ = avisa.send(Ev::Boca(Paso::Termino(s.id)));
        }
        d.fila.pop_front();
    }
    sale[n..].fill(0.);
    d.nivel = if n == 0 { 0. } else { ((sale[..n].iter().map(|x| x * x).sum::<f32>() / n as f32).sqrt() * 5.).min(1.) };
}

unsafe fn sonar(d: &Mutex<Adentro>, avisa: &Sender<Ev>) -> Result<()> {
    unsafe {
        let cuales: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let otra = salida::Otra::desde_ahora(&cuales)?;
        let por = cuales.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let c: IAudioClient2 = por.Activate(CLSCTX_ALL, None)?;
        c.SetClientProperties(&AudioClientProperties { cbSize: size_of::<AudioClientProperties>() as u32, eCategory: AudioCategory_Communications, ..Default::default() })?;
        let f = WAVEFORMATEX { wFormatTag: 3, nChannels: 1, nSamplesPerSec: HZ, nAvgBytesPerSec: HZ * 4, nBlockAlign: 4, wBitsPerSample: 32, cbSize: 0 }; // 3: con coma
        c.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY | AUDCLNT_STREAMFLAGS_EVENTCALLBACK, 400_000, 0, &f, None)?;
        let avisado = Owned::new(CreateEventW(None, false, false, None)?);
        c.SetEventHandle(*avisado)?;
        let (sale, entran): (IAudioRenderClient, u32) = (c.GetService()?, c.GetBufferSize()?);
        c.Start()?;
        anotar(format!("la voz de Che sale por {}", salida::nombre(&por)));
        while !otra.hay() && !d.lock().unwrap().basta {
            WaitForSingleObject(*avisado, 100);
            let n = entran.min(LISTO).saturating_sub(c.GetCurrentPadding()?);
            if n > 0 {
                let p = sale.GetBuffer(n)?;
                dar(d, avisa, std::slice::from_raw_parts_mut(p as *mut f32, n as usize));
                sale.ReleaseBuffer(n, 0)?;
            }
        }
        c.Stop()
    }
}
