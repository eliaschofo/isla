//! Pedirle algo a una dirección. Lo hace WinHTTP, con los certificados y el proxy de Windows. Tarda: siempre aparte.
use crate::util::*;
use windows::Win32::Networking::WinHttp::*;
use windows::core::*;

struct Mango(*mut std::ffi::c_void);
impl Drop for Mango {
    fn drop(&mut self) {
        if !self.0.is_null() {
            _ = unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}
fn ok(p: *mut std::ffi::c_void) -> Result<Mango> {
    if p.is_null() { Err(Error::from_thread()) } else { Ok(Mango(p)) }
}

/// Devuelve cómo le fue (200, 404…) y lo que contestó. `cabeceras` van cada una en su renglón.
pub fn pedir(metodo: &str, url: &str, cabeceras: &str, cuerpo: &str, ms: i32) -> Result<(u32, Vec<u8>)> {
    unsafe {
        let u = wide(url);
        let (mut casa, mut camino, mut resto) = ([0u16; 256], vec![0u16; 8192], vec![0u16; 8192]);
        let mut p = URL_COMPONENTS { dwStructSize: size_of::<URL_COMPONENTS>() as u32, lpszHostName: PWSTR(casa.as_mut_ptr()), dwHostNameLength: 256, lpszUrlPath: PWSTR(camino.as_mut_ptr()), dwUrlPathLength: 8192, lpszExtraInfo: PWSTR(resto.as_mut_ptr()), dwExtraInfoLength: 8192, ..Default::default() };
        WinHttpCrackUrl(&u[..u.len() - 1], 0, &mut p)?;
        let seguro = p.nScheme == WINHTTP_INTERNET_SCHEME_HTTPS;
        let ruta = wide(&(de_wide(&camino) + &de_wide(&resto)));
        let s = ok(WinHttpOpen(w!("Isla"), if seguro { WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY } else { WINHTTP_ACCESS_TYPE_NO_PROXY }, None, None, 0))?;
        WinHttpSetTimeouts(s.0, ms, ms, ms, ms)?;
        let c = ok(WinHttpConnect(s.0, pcw(&casa), p.nPort, 0))?;
        let m = wide(metodo);
        let r = ok(WinHttpOpenRequest(c.0, pcw(&m), pcw(&ruta), None, None, std::ptr::null(), if seguro { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) }))?;
        let h: Vec<u16> = cabeceras.encode_utf16().collect();
        let b = cuerpo.as_bytes();
        WinHttpSendRequest(r.0, (!h.is_empty()).then_some(&h[..]), (!b.is_empty()).then_some(b.as_ptr() as _), b.len() as u32, b.len() as u32, 0)?;
        WinHttpReceiveResponse(r.0, std::ptr::null_mut())?;
        let (mut estado, mut n) = (0u32, 4u32);
        WinHttpQueryHeaders(r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, None, Some(&mut estado as *mut _ as _), &mut n, std::ptr::null_mut())?;
        let mut todo = vec![];
        let mut t = vec![0u8; 16384];
        loop {
            let mut n = 0;
            WinHttpReadData(r.0, t.as_mut_ptr() as _, t.len() as u32, &mut n)?;
            if n == 0 {
                return Ok((estado, todo));
            }
            todo.extend_from_slice(&t[..n as usize]);
            if todo.len() > 16 << 20 {
                return Err(Error::empty());
            }
        }
    }
}
/// Lo mismo cuando contesta un JSON y salió bien.
pub fn pedir_json(metodo: &str, url: &str, cabeceras: &str, cuerpo: &str, ms: i32) -> Option<crate::json::Json> {
    let (e, b) = pedir(metodo, url, cabeceras, cuerpo, ms).ok()?;
    if e != 200 { None } else { crate::json::Json::leer(&String::from_utf8_lossy(&b)) }
}
