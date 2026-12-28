//! Un video que llega cuadro por cuadro, en H.264: lo abre la placa, lo pasa a colores la placa, y queda en una cadena que el compositor muestra como una
//! pieza más. Por el procesador no pasa ni un punto, y cada cuadro se ve apenas llega: no hay fila.
use crate::placa::{dispositivo, sale};
use std::mem::ManuallyDrop;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::*;
use windows::core::*;

pub struct Cine {
    pub cadena: IDXGISwapChain1,
    abre: IMFTransform,
    _gestor: IMFDXGIDeviceManager,
    video: ID3D11VideoDevice,
    dibuja: ID3D11VideoContext1,
    como: ID3D11VideoProcessorEnumerator,
    pasa: ID3D11VideoProcessor,
    cuadros: i64,
}

/// La placa, preparada para abrir video. Es otra que la de los dibujos: trabaja en su propio hilo.
pub fn placa() -> Result<ID3D11Device> {
    unsafe {
        static UNA: std::sync::Once = std::sync::Once::new();
        UNA.call_once(|| _ = MFStartup(MF_VERSION, MFSTARTUP_LITE));
        let d = dispositivo(D3D11_CREATE_DEVICE_VIDEO_SUPPORT)?;
        _ = d.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true); // lo pide el que abre el video
        Ok(d)
    }
}

impl Cine {
    pub fn nuevo(d: &ID3D11Device, w: u32, h: u32) -> Result<Cine> {
        unsafe {
            let (mut llave, mut gestor) = (0, None);
            MFCreateDXGIDeviceManager(&mut llave, &mut gestor)?;
            let gestor = gestor.ok_or_else(Error::empty)?;
            gestor.ResetDevice(d, llave)?;
            let abre: IMFTransform = CoCreateInstance(&CLSID_MSH264DecoderMFT, None, CLSCTX_INPROC_SERVER)?;
            abre.GetAttributes()?.SetUINT32(&CODECAPI_AVLowLatencyMode, 1)?;
            abre.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, gestor.as_raw() as usize)?;
            let t = MFCreateMediaType()?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
            t.SetUINT64(&MF_MT_FRAME_SIZE, (w as u64) << 32 | h as u64)?;
            abre.SetInputType(0, &t, 0)?;

            let fab: IDXGIFactory2 = d.cast::<IDXGIDevice>()?.GetAdapter()?.GetParent()?;
            let cadena = fab.CreateSwapChainForComposition(
                d,
                &DXGI_SWAP_CHAIN_DESC1 {
                    Width: w,
                    Height: h,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                    BufferCount: 3,
                    Scaling: DXGI_SCALING_STRETCH,
                    SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                    AlphaMode: DXGI_ALPHA_MODE_IGNORE,
                    ..Default::default()
                },
                None,
            )?;

            let (video, dibuja): (ID3D11VideoDevice, ID3D11VideoContext1) = (d.cast()?, d.GetImmediateContext()?.cast()?);
            let ritmo = DXGI_RATIONAL { Numerator: 60, Denominator: 1 };
            let como = video.CreateVideoProcessorEnumerator(&D3D11_VIDEO_PROCESSOR_CONTENT_DESC { InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE, InputFrameRate: ritmo, InputWidth: w, InputHeight: h, OutputFrameRate: ritmo, OutputWidth: w, OutputHeight: h, Usage: D3D11_VIDEO_USAGE_OPTIMAL_SPEED })?;
            let pasa = video.CreateVideoProcessor(&como, 0)?;
            dibuja.VideoProcessorSetStreamAutoProcessingMode(&pasa, 0, false); // sin retoques del controlador
            dibuja.VideoProcessorSetStreamSourceRect(&pasa, 0, true, Some(&RECT { left: 0, top: 0, right: w as i32, bottom: h as i32 }));
            dibuja.VideoProcessorSetOutputColorSpace1(&pasa, DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709);
            let c = Cine { cadena, abre, _gestor: gestor, video, dibuja, como, pasa, cuadros: 0 };
            c.acordar()?;
            Ok(c)
        }
    }

    /// Cómo entrega los cuadros, y con qué cuenta se pasan a colores: lo dice el propio video.
    fn acordar(&self) -> Result<()> {
        unsafe {
            for i in 0.. {
                let t = self.abre.GetOutputAvailableType(0, i)?;
                if t.GetGUID(&MF_MT_SUBTYPE)? == MFVideoFormat_NV12 {
                    self.abre.SetOutputType(0, &t, 0)?;
                    let (viejo, entero) = (t.GetUINT32(&MF_MT_YUV_MATRIX).is_ok_and(|m| m == 2), t.GetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE).is_ok_and(|r| r == 1));
                    let colores = match (viejo, entero) {
                        (true, true) => DXGI_COLOR_SPACE_YCBCR_FULL_G22_LEFT_P601,
                        (true, false) => DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P601,
                        (false, true) => DXGI_COLOR_SPACE_YCBCR_FULL_G22_LEFT_P709,
                        (false, false) => DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709,
                    };
                    self.dibuja.VideoProcessorSetStreamColorSpace1(&self.pasa, 0, colores);
                    return Ok(());
                }
            }
            Ok(())
        }
    }

    /// Le da un pedazo del video. Dice si con eso salió un cuadro nuevo.
    pub fn dar(&mut self, b: &[u8]) -> Result<bool> {
        unsafe {
            let m = MFCreateMemoryBuffer(b.len() as u32)?;
            let mut p = std::ptr::null_mut();
            m.Lock(&mut p, None, None)?;
            std::ptr::copy_nonoverlapping(b.as_ptr(), p, b.len());
            m.Unlock()?;
            m.SetCurrentLength(b.len() as u32)?;
            let s = MFCreateSample()?;
            s.AddBuffer(&m)?;
            self.cuadros += 1;
            s.SetSampleTime(self.cuadros * 166_667)?;
            self.abre.ProcessInput(0, &s, 0)?;
            let mut nuevo = None;
            loop {
                let (mut o, mut como) = ([MFT_OUTPUT_DATA_BUFFER::default()], 0);
                let r = self.abre.ProcessOutput(0, &mut o, &mut como);
                let [o] = o;
                drop(ManuallyDrop::into_inner(o.pEvents));
                let s = ManuallyDrop::into_inner(o.pSample);
                match r {
                    Ok(()) => nuevo = s.or(nuevo),
                    Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => break,
                    Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => self.acordar()?,
                    Err(e) => return Err(e),
                }
            }
            // Si salieron varios, se ve el último.
            nuevo.as_ref().map(|s| self.mostrar(s)).transpose().map(|x| x.is_some())
        }
    }

    unsafe fn mostrar(&self, s: &IMFSample) -> Result<()> {
        unsafe {
            let b: IMFDXGIBuffer = s.GetBufferByIndex(0)?.cast()?;
            let mut t: Option<ID3D11Texture2D> = None;
            b.GetResource(&ID3D11Texture2D::IID, &mut t as *mut _ as *mut _)?;
            let t = t.ok_or_else(Error::empty)?;
            let de = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC { ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D, Anonymous: D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0 { Texture2D: D3D11_TEX2D_VPIV { MipSlice: 0, ArraySlice: b.GetSubresourceIndex()? } }, ..Default::default() };
            let entra = sale(|x| self.video.CreateVideoProcessorInputView(&t, &self.como, &de, Some(x)))?;
            let fondo: ID3D11Texture2D = self.cadena.GetBuffer(0)?;
            let a = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC { ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D, ..Default::default() };
            let va = sale(|x| self.video.CreateVideoProcessorOutputView(&fondo, &self.como, &a, Some(x)))?;
            let mut paso = [D3D11_VIDEO_PROCESSOR_STREAM { Enable: true.into(), pInputSurface: ManuallyDrop::new(Some(entra)), ..Default::default() }];
            let r = self.dibuja.VideoProcessorBlt(&self.pasa, &va, 0, &paso);
            ManuallyDrop::drop(&mut paso[0].pInputSurface);
            r?;
            self.cadena.Present(0, DXGI_PRESENT(0)).ok()
        }
    }

    /// Uno de los últimos cuadros, para mirarlo en una prueba: después de mostrar, el fondo vuelve con uno de recién.
    #[cfg(test)]
    pub fn copia(&self) -> Result<(u32, u32, Vec<u8>)> {
        unsafe {
            let d = self.cadena.GetDevice::<ID3D11Device>()?;
            let c = d.GetImmediateContext()?;
            let t: ID3D11Texture2D = self.cadena.GetBuffer(0)?;
            let mut x = D3D11_TEXTURE2D_DESC::default();
            t.GetDesc(&mut x);
            (x.Usage, x.BindFlags, x.CPUAccessFlags, x.MiscFlags) = (D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0 as u32, 0);
            let q = sale(|s| d.CreateTexture2D(&x, None, Some(s)))?;
            c.CopyResource(&q, &t);
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            c.Map(&q, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
            let mut v = vec![];
            for y in 0..x.Height as usize {
                v.extend_from_slice(std::slice::from_raw_parts((m.pData as *const u8).add(y * m.RowPitch as usize), x.Width as usize * 4));
            }
            c.Unmap(&q, 0);
            v.chunks_exact_mut(4).for_each(|p| p[3] = 255);
            Ok((x.Width, x.Height, v))
        }
    }
}
