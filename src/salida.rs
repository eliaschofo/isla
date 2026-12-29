//! Por dónde suena la compu: avisa cuando pasa a ser otra cosa, y cuando un aparato Bluetooth queda listo para sonar.
use crate::util::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use windows::Win32::Devices::Properties::*;
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::core::*;

pub enum Paso {
    /// Ahora sale por otro lado.
    Otra,
    /// Éste, por su clave, quedó listo para usarse.
    Listo(String),
}

#[implement(IMMNotificationClient)]
struct Oye(Box<dyn Fn(Paso) + Send + Sync>);
impl IMMNotificationClient_Impl for Oye_Impl {
    fn OnDeviceStateChanged(&self, cual: &PCWSTR, como: DEVICE_STATE) -> Result<()> {
        if como == DEVICE_STATE_ACTIVE {
            (self.0)(Paso::Listo(unsafe { cual.to_string()? }));
        }
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, va: EDataFlow, para: ERole, _: &PCWSTR) -> Result<()> {
        if va == eRender && para == eConsole {
            (self.0)(Paso::Otra);
        }
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

/// Avisa mientras viva. Windows llama desde un hilo suyo, que no hay que demorar.
struct Vigia(IMMDeviceEnumerator, IMMNotificationClient);
impl Vigia {
    fn nuevo(cuales: &IMMDeviceEnumerator, f: impl Fn(Paso) + Send + Sync + 'static) -> Result<Vigia> {
        let oye: IMMNotificationClient = Oye(Box::new(f)).into();
        unsafe { cuales.RegisterEndpointNotificationCallback(&oye)? };
        Ok(Vigia(cuales.clone(), oye))
    }
}
impl Drop for Vigia {
    fn drop(&mut self) {
        _ = unsafe { self.0.UnregisterEndpointNotificationCallback(&self.1) };
    }
}

/// Lo abierto sigue saliendo por donde se lo abrió, aunque uno se ponga los auriculares: con esto se sabe que hay que abrirlo de nuevo. Se la pide antes de
/// preguntar cuál es la de ahora, así no se escapa un cambio en el medio.
pub struct Otra {
    si: Arc<AtomicBool>,
    _vigia: Vigia,
}
impl Otra {
    pub fn desde_ahora(cuales: &IMMDeviceEnumerator) -> Result<Otra> {
        let si = Arc::new(AtomicBool::new(false));
        let s = si.clone();
        let _vigia = Vigia::nuevo(cuales, move |p| {
            if let Paso::Otra = p {
                s.store(true, Relaxed);
            }
        })?;
        Ok(Otra { si, _vigia })
    }
    pub fn hay(&self) -> bool {
        self.si.load(Relaxed)
    }
}

fn dato(d: &IMMDevice, k: PROPERTYKEY) -> Result<String> {
    Ok(unsafe { d.OpenPropertyStore(STGM_READ)?.GetValue(&k)? }.to_string())
}
pub fn sin_cable(d: &IMMDevice) -> bool {
    dato(d, PROPERTYKEY { fmtid: DEVPKEY_Device_EnumeratorName.fmtid, pid: DEVPKEY_Device_EnumeratorName.pid }).is_ok_and(|v| v.starts_with("BTH"))
}
/// El nombre del aparato, sin el «Auriculares (…)» que Windows le pone alrededor.
pub fn nombre(d: &IMMDevice) -> String {
    dato(d, PROPERTYKEY { fmtid: DEVPKEY_DeviceInterface_FriendlyName.fmtid, pid: DEVPKEY_DeviceInterface_FriendlyName.pid }).unwrap_or_default()
}

/// Desde que se prende la barra: apenas unos auriculares o un parlante Bluetooth quedan listos para sonar, lo dice.
pub fn empezar() {
    aparte(|| {
        let va = || -> Result<()> {
            let cuales: IMMDeviceEnumerator = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
            std::mem::forget(Vigia::nuevo(&cuales, |p| {
                if let Paso::Listo(cual) = p {
                    aparte(move || {
                        if let Ok(Some((n, varios))) = quien(&cual) {
                            avisar(move |i| i.se_conecto(n, varios));
                        }
                    });
                }
            })?);
            Ok(())
        };
        if let Err(e) = va() {
            anotar(format!("no me voy a enterar de los auriculares: {e}"));
        }
    });
}
/// Cómo se llama, y si son auriculares. Nada, si no es una salida o va con cable.
fn quien(cual: &str) -> Result<Option<(String, bool)>> {
    unsafe {
        let cuales: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let d = cuales.GetDevice(pcw(&wide(cual)))?;
        if d.cast::<IMMEndpoint>()?.GetDataFlow()? != eRender || !sin_cable(&d) {
            return Ok(None);
        }
        let forma = dato(&d, PKEY_AudioEndpoint_FormFactor)?.parse().unwrap_or(0);
        Ok(Some((nombre(&d), [Headphones.0, Headset.0].contains(&forma))))
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    /// Con lo que haya enchufado de verdad: qué diría de cada salida, y que se puede empezar y dejar de mirar.
    #[test]
    #[ignore = "depende de lo que haya conectado"]
    fn que_hay() {
        unsafe {
            _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let cuales: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
            let l = cuales.EnumAudioEndpoints(eAll, DEVICE_STATE_ACTIVE).unwrap();
            for i in 0..l.GetCount().unwrap() {
                let d = l.Item(i).unwrap();
                eprintln!("«{}», sin cable {}, diría {:?}", nombre(&d), sin_cable(&d), quien(&prestado(d.GetId().unwrap())).unwrap());
            }
            let o = Otra::desde_ahora(&cuales).unwrap();
            assert!(!o.hay());
        }
    }
}
