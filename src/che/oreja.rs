//! El micrófono, abierto sólo mientras uno le habla. Se abre como lo abre el dictado de Windows, que le saca lo que suena por los parlantes, así Che no se oye a sí mismo. Como lo abre una
//! llamada no siempre: en la notebook donde se hizo, los arreglos del fabricante no sacaban el eco y además daban cinco segundos de silencio al empezar.
use super::*;
use crate::salida;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use windows::Win32::Media::Audio::*;
use windows::core::*;

pub const HZ: u32 = 16000;
/// Veinte milésimas.
pub const PASO: usize = HZ as usize / 50;

pub struct Oreja {
    pub vez: u32,
    pub(super) basta: Arc<AtomicBool>,
}
impl Drop for Oreja {
    fn drop(&mut self) {
        self.basta.store(true, Relaxed);
    }
}

impl Oreja {
    pub fn abrir(vez: u32, avisa: Sender<Ev>) -> Oreja {
        let basta = Arc::new(AtomicBool::new(false));
        let o = Oreja { vez, basta: basta.clone() };
        hilo("oreja", move || {
            let prueba = config("che.oreja").texto(); // para probar sin nadie hablando: oye un archivo, a su paso, y después silencio
            if !prueba.is_empty() {
                return de_archivo(prueba, vez, &basta, &avisa);
            }
            let mut caidas = 0;
            while !basta.load(Relaxed) {
                let t = ahora();
                if let Err(e) = unsafe { oir(vez, &basta, &avisa) } {
                    caidas = if ahora() - t > 5000 { 1 } else { caidas + 1 };
                    if caidas > 5 {
                        _ = avisa.send(Ev::Sordo(vez, e.to_string()));
                        return;
                    }
                    std::thread::sleep(Duration::from_millis([60, 200, 600, 1200, 2500][caidas - 1]));
                }
            }
        });
        o
    }
}

fn de_archivo(cual: &str, vez: u32, basta: &AtomicBool, avisa: &Sender<Ev>) {
    let b = std::fs::read(cual).unwrap_or_default();
    let mut va = b.chunks_exact(PASO * 2);
    let t = std::time::Instant::now();
    for k in 1.. {
        let c = va.next().map_or_else(|| (0..PASO).map(|i| (i * 7 % 11) as i16).collect(), |c| c.chunks_exact(2).map(|x| i16::from_le_bytes([x[0], x[1]])).collect());
        if basta.load(Relaxed) || avisa.send(Ev::Cuadro(vez, ahora(), c)).is_err() {
            return;
        }
        std::thread::sleep((t + Duration::from_millis(20 * k)).saturating_duration_since(std::time::Instant::now()));
    }
}

unsafe fn oir(vez: u32, basta: &AtomicBool, avisa: &Sender<Ev>) -> Result<()> {
    unsafe {
        let cuales: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let otra = salida::Otra::desde_ahora(&cuales)?; // lo que saca es lo que sale por donde sonaba la compu al abrirlo
        let c: IAudioClient2 = cuales.GetDefaultAudioEndpoint(eCapture, eCommunications)?.Activate(CLSCTX_ALL, None)?;
        let como = |cual| c.SetClientProperties(&AudioClientProperties { cbSize: size_of::<AudioClientProperties>() as u32, eCategory: cual, ..Default::default() });
        como(AudioCategory_VoiceTyping).or_else(|_| como(AudioCategory_Communications))?;
        let f = WAVEFORMATEX { wFormatTag: 1, nChannels: 1, nSamplesPerSec: HZ, nAvgBytesPerSec: HZ * 2, nBlockAlign: 2, wBitsPerSample: 16, cbSize: 0 };
        c.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY | AUDCLNT_STREAMFLAGS_EVENTCALLBACK, 1_000_000, 0, &f, None)?;
        let avisado = Owned::new(CreateEventW(None, false, false, None)?);
        c.SetEventHandle(*avisado)?;
        let entra: IAudioCaptureClient = c.GetService()?;
        c.Start()?;
        let mut junta: Vec<i16> = Vec::with_capacity(PASO);
        while !otra.hay() && !basta.load(Relaxed) {
            WaitForSingleObject(*avisado, 200);
            while entra.GetNextPacketSize()? > 0 {
                let (mut p, mut n, mut como) = (std::ptr::null_mut(), 0, 0);
                entra.GetBuffer(&mut p, &mut n, &mut como, None, None)?;
                let mudo = como & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
                for i in 0..n as usize {
                    junta.push(if mudo { 0 } else { *(p as *const i16).add(i) });
                    if junta.len() == PASO {
                        _ = avisa.send(Ev::Cuadro(vez, ahora(), std::mem::replace(&mut junta, Vec::with_capacity(PASO))));
                    }
                }
                entra.ReleaseBuffer(n)?;
            }
        }
        c.Stop()
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    /// Con el micrófono de verdad, sin guardar ni mandar nada: `cargo test da_sonido -- --ignored --nocapture`
    #[test]
    #[ignore = "abre el micrófono"]
    fn da_sonido_enseguida() {
        let (avisa, llega) = std::sync::mpsc::channel();
        let t = std::time::Instant::now();
        let _oreja = Oreja::abrir(1, avisa);
        while let Ok(Ev::Cuadro(_, _, c)) = llega.recv_timeout(Duration::from_secs(6)) {
            if c.iter().any(|x| x.unsigned_abs() > 2) {
                break;
            }
        }
        eprintln!("dio sonido a los {} ms", t.elapsed().as_millis());
        assert!(t.elapsed() < Duration::from_secs(1));
    }
}
