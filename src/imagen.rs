//! Las imágenes de los archivos: leerlas, achicarlas y guardarlas. Lo hace WIC, el de Windows.
use crate::lienzo::Foto;
use crate::util::*;
use std::sync::Arc;
use windows::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::WindowsAndMessaging::HICON;
use windows::core::*;

fn taller() -> Result<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

fn puntos(f: &IWICImagingFactory, de: &IWICBitmapSource) -> Result<Arc<Foto>> {
    unsafe {
        let c = f.CreateFormatConverter()?;
        c.Initialize(de, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0., WICBitmapPaletteTypeCustom)?;
        let (mut w, mut h) = (0, 0);
        c.GetSize(&mut w, &mut h)?;
        if w as u64 * h as u64 > 32 << 20 {
            return Err(Error::empty()); // una así no es un ícono ni una tapa
        }
        let mut px = vec![0; (w * h * 4) as usize];
        c.CopyPixels(std::ptr::null(), w * 4, &mut px)?;
        Ok(Foto::nueva(w, h, px))
    }
}

/// PNG, JPEG, lo que sea que Windows entienda. Si es más grande que `lado`, se achica: el lado más corto queda de esa medida.
pub fn leer(b: &[u8], lado: u32) -> Option<Arc<Foto>> {
    let va = || -> Result<Arc<Foto>> {
        unsafe {
            let f = taller()?;
            let s = f.CreateStream()?;
            s.InitializeFromMemory(b)?;
            let cuadro = f.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
            let (mut w, mut h) = (0, 0);
            cuadro.GetSize(&mut w, &mut h)?;
            let corto = w.min(h);
            if lado == 0 || corto <= lado {
                return puntos(&f, &cuadro.cast()?);
            }
            let e = f.CreateBitmapScaler()?;
            e.Initialize(&cuadro, (w * lado / corto).max(1), (h * lado / corto).max(1), WICBitmapInterpolationModeFant)?;
            puntos(&f, &e.cast()?)
        }
    };
    va().ok()
}
pub fn de_archivo(ruta: impl AsRef<std::path::Path>, lado: u32) -> Option<Arc<Foto>> {
    leer(&std::fs::read(ruta).ok()?, lado)
}
/// Lo que mide, sin leerla entera.
pub fn mide(ruta: &str) -> Option<(u32, u32)> {
    let va = || -> Result<(u32, u32)> {
        unsafe {
            let r = wide(ruta);
            let cuadro = taller()?.CreateDecoderFromFilename(pcw(&r), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
            let (mut w, mut h) = (0, 0);
            cuadro.GetSize(&mut w, &mut h)?;
            Ok((w, h))
        }
    };
    va().ok().filter(|m| m.0 > 0 && m.1 > 0)
}
pub fn de_icono(i: HICON) -> Option<Arc<Foto>> {
    let va = || -> Result<Arc<Foto>> {
        let f = taller()?;
        let b = unsafe { f.CreateBitmapFromHICON(i)? };
        puntos(&f, &b.cast()?)
    };
    va().ok()
}

pub fn guardar_png(ruta: &str, w: u32, h: u32, px: &[u8]) -> Result<()> {
    unsafe {
        let f = taller()?;
        let s = f.CreateStream()?;
        let r = wide(ruta);
        s.InitializeFromFilename(pcw(&r), GENERIC_WRITE.0)?;
        let e = f.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        e.Initialize(&s, WICBitmapEncoderNoCache)?;
        let mut c = None;
        e.CreateNewFrame(&mut c, std::ptr::null_mut())?;
        let c = c.ok_or_else(Error::empty)?;
        c.Initialize(None)?;
        let b = f.CreateBitmapFromMemory(w, h, &GUID_WICPixelFormat32bppPBGRA, w * 4, px)?;
        let mut p = GUID_WICPixelFormat32bppBGRA;
        c.SetSize(w, h)?;
        c.SetPixelFormat(&mut p)?;
        c.WriteSource(&b, std::ptr::null())?;
        c.Commit()?;
        e.Commit()
    }
}
