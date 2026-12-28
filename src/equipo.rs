//! Lo que se maneja desde la barra: red, Bluetooth, luz nocturna, volumen, brillo y apagar. Windows a veces tarda en contestar,
//! así que todo se lee y se pide aparte: los botones muestran lo último que se supo y se corrigen cuando llega.
use crate::t3;
use crate::util::*;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::Duration;
use windows::Devices::Bluetooth::*;
use windows::Devices::Enumeration::*;
use windows::Devices::Radios::*;
use windows::Networking::Connectivity::NetworkInformation;
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::KernelStreaming::*;
use windows::Win32::NetworkManagement::WiFi::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::core::*;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Equipo {
    pub wifi: bool,
    pub bluetooth: bool,
    pub noche: bool,
    pub mudo: bool,
    /// La red puesta; vacío, ninguna.
    pub red: String,
    /// Cuánta señal tiene, de cero a cinco.
    pub rayas: u8,
    pub volumen: i32,
    /// Hay pantallas que no se manejan desde Windows.
    pub brillo: Option<i32>,
    pub redes: Vec<Red>,
    pub aparatos: Vec<Aparato>,
}

/// Lo que se averiguó. Lo que uno cambió mientras se averiguaba no viene: vale lo que pidió.
pub struct Leido {
    volumen: Option<(i32, bool)>,
    noche: bool,
    brillo: Option<Option<i32>>,
    radios: Option<(bool, bool)>,
    red: String,
    rayas: u8,
    redes: Option<Vec<Red>>,
    aparatos: Option<Vec<Aparato>>,
}
impl Equipo {
    pub fn sumar(&mut self, l: Leido) {
        if let Some((v, m)) = l.volumen {
            (self.volumen, self.mudo) = (v, m);
        }
        if let Some(b) = l.brillo {
            self.brillo = b;
        }
        if let Some((w, b)) = l.radios {
            (self.wifi, self.bluetooth) = (w, b);
        }
        (self.noche, self.red, self.rayas) = (l.noche, l.red, l.rayas);
        self.redes = l.redes.unwrap_or_else(|| std::mem::take(&mut self.redes));
        self.aparatos = l.aparatos.unwrap_or_else(|| std::mem::take(&mut self.aparatos));
    }
}

/// `listas`: también las redes y los aparatos, que tardan más.
pub fn leer(listas: bool) {
    static DESDE: AtomicU64 = AtomicU64::new(0);
    static FALTAN: AtomicBool = AtomicBool::new(false);
    if listas {
        FALTAN.store(true, Ordering::Release);
    }
    let antes = DESDE.load(Ordering::Acquire);
    if antes != 0 && ahora() - antes < 20_000 {
        return; // ya se está leyendo
    }
    DESDE.store(ahora(), Ordering::Release);
    hilo("equipo", || {
        let (movido, tocada) = (MOVIDO.load(Ordering::Acquire), TOCADA.load(Ordering::Acquire));
        let volumen = con_volumen(|v| unsafe { Ok(((v.GetMasterVolumeLevelScalar()? * 100.).round() as i32, v.GetMute()?.as_bool())) }).ok();
        let brillo = brillo();
        let radios = radios().ok();
        let (red, rayas) = red_puesta().unwrap_or_default();
        let faltan = FALTAN.swap(false, Ordering::AcqRel);
        let (redes, aparatos) = if faltan { (radios.is_some_and(|r| r.0).then(cerca), radios.is_some_and(|r| r.1).then(|| aparatos().unwrap_or_default())) } else { (None, None) };
        let igual = movido == MOVIDO.load(Ordering::Acquire);
        let quieta = tocada == TOCADA.load(Ordering::Acquire) && ahora() - tocada > 3000; // prender una radio tarda: hasta entonces vale lo que se pidió
        let l = Leido { volumen: volumen.filter(|_| igual), noche: noche(), brillo: igual.then_some(brillo), radios: radios.filter(|_| quieta), red, rayas, redes, aparatos };
        DESDE.store(0, Ordering::Release);
        avisar(|i| i.equipo_de_ahora(l));
    });
}

/// Al arrastrar llegan muchos pedidos: se cumple siempre el último y los del medio se saltean.
struct Ultimo<T: 'static> {
    falta: Mutex<(Option<T>, bool)>,
    hacer: fn(T),
}
impl<T: Send + 'static> Ultimo<T> {
    const fn nuevo(hacer: fn(T)) -> Ultimo<T> {
        Ultimo { falta: Mutex::new((None, false)), hacer }
    }
    fn pedir(&'static self, v: T) {
        let mut f = self.falta.lock().unwrap();
        f.0 = Some(v);
        if !std::mem::replace(&mut f.1, true) {
            aparte(|| {
                loop {
                    let v = {
                        let mut f = self.falta.lock().unwrap();
                        f.1 = f.0.is_some();
                        f.0.take()
                    };
                    let Some(v) = v else { return };
                    (self.hacer)(v);
                }
            });
        }
    }
}

/// Cuántas veces se tocó el volumen o el brillo.
static MOVIDO: AtomicU32 = AtomicU32::new(0);

// --- volumen de la salida que está sonando ---

fn con_volumen<T>(f: impl FnOnce(&IAudioEndpointVolume) -> Result<T>) -> Result<T> {
    unsafe {
        let todas: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        f(&todas.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)?)
    }
}
pub fn poner_volumen(n: i32) {
    static U: Ultimo<i32> = Ultimo::nuevo(|n| {
        let r = con_volumen(|v| unsafe {
            if n > 0 && v.GetMute()?.as_bool() {
                v.SetMute(false, std::ptr::null())?;
            }
            v.SetMasterVolumeLevelScalar(n as f32 / 100., std::ptr::null())
        });
        MOVIDO.fetch_add(1, Ordering::AcqRel);
        quejarse("volumen", r);
    });
    MOVIDO.fetch_add(1, Ordering::AcqRel);
    U.pedir(n);
}
pub fn poner_mudo(si: bool) {
    static U: Ultimo<bool> = Ultimo::nuevo(|si| {
        let r = con_volumen(|v| unsafe { v.SetMute(si, std::ptr::null()) });
        MOVIDO.fetch_add(1, Ordering::AcqRel);
        quejarse("volumen", r);
    });
    MOVIDO.fetch_add(1, Ordering::AcqRel);
    U.pedir(si);
}
fn quejarse(que: &str, r: Result<()>) {
    if let Err(e) = r {
        anotar(format!("{que}: {e}"));
    }
}

// --- brillo: se le habla directo al panel, que es quien lo maneja ---

fn al_panel(orden: u32, manda: &[u8], recibe: &mut [u8]) -> Result<usize> {
    unsafe {
        let h = CreateFileW(w!(r"\\.\LCD"), (GENERIC_READ | GENERIC_WRITE).0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, None)?;
        let mut n = 0;
        let r = DeviceIoControl(h, orden, (!manda.is_empty()).then_some(manda.as_ptr() as _), manda.len() as u32, (!recibe.is_empty()).then_some(recibe.as_mut_ptr() as _), recibe.len() as u32, Some(&mut n), None);
        _ = CloseHandle(h);
        r.map(|_| n as usize)
    }
}
const NIVELES: u32 = 0x230494;
const CUANTO: u32 = 0x230498;
const PONER: u32 = 0x23049C;
/// Enchufada a la pared y con la batería son dos valores distintos; se ponen los dos.
const LOS_DOS: u8 = 3;

fn brillo() -> Option<i32> {
    let mut b = [0; 3];
    al_panel(CUANTO, &[], &mut b).ok().filter(|n| *n == 3).map(|_| b[if b[0] == 2 { 2 } else { 1 }] as i32)
}
pub fn poner_brillo(n: i32) {
    static U: Ultimo<i32> = Ultimo::nuevo(|n| {
        let mut b = [0; 256];
        let r = al_panel(NIVELES, &[], &mut b).and_then(|c| {
            let v = b[..c].iter().copied().min_by_key(|x| (*x as i32 - n).abs()).unwrap_or(n as u8);
            al_panel(PONER, &[LOS_DOS, v, v], &mut [])
        });
        MOVIDO.fetch_add(1, Ordering::AcqRel);
        quejarse("brillo", r.map(|_| ()));
    });
    MOVIDO.fetch_add(1, Ordering::AcqRel);
    U.pedir(n);
}

// --- luz nocturna: Windows no da cómo pedirla; se cambia donde él la guarda y la toma en el momento ---

const NOCHE: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\CloudStore\Store\DefaultAccount\Current\default$windows.data.bluelightreduction.bluelightreductionstate\windows.data.bluelightreduction.bluelightreductionstate");
fn dato_de_noche() -> Option<Vec<u8>> {
    let (mut b, mut n) = (vec![0u8; 256], 256u32);
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, NOCHE, w!("Data"), RRF_RT_REG_BINARY, None, Some(b.as_mut_ptr() as _), Some(&mut n)) };
    b.truncate(n as usize);
    (r.is_ok() && n > 18).then_some(b)
}
fn noche() -> bool {
    dato_de_noche().is_some_and(|d| d[18] == 0x15)
}
pub fn poner_noche(si: bool) {
    aparte(move || {
        let Some(d) = dato_de_noche().filter(|d| d.len() == if d[18] == 0x15 { 43 } else { 41 }) else { return anotar("luz nocturna: Windows la guarda distinto") };
        if (d[18] == 0x15) == si {
            return;
        }
        let mut n = d[..23].to_vec();
        if si {
            n.extend([0x10, 0]);
        }
        n.extend(&d[if si { 23 } else { 25 }..]);
        n[18] = if si { 0x15 } else { 0x13 };
        if let Some(x) = n[10..15].iter_mut().find(|x| **x != 0xFF) {
            *x += 1; // la marca de «cambió»
        }
        let r = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, NOCHE, w!("Data"), REG_BINARY.0, Some(n.as_ptr() as _), n.len() as u32) };
        quejarse("luz nocturna", r.ok());
    });
}

// --- radios ---

static TOCADA: AtomicU64 = AtomicU64::new(0);
fn radios() -> Result<(bool, bool)> {
    let (mut w, mut b) = (false, false);
    for r in Radio::GetRadiosAsync()?.join()? {
        let si = r.State()? == RadioState::On;
        match r.Kind()? {
            RadioKind::WiFi => w |= si,
            RadioKind::Bluetooth => b |= si,
            _ => {}
        }
    }
    Ok((w, b))
}
fn red_puesta() -> Result<(String, u8)> {
    let p = NetworkInformation::GetInternetConnectionProfile()?;
    Ok((p.ProfileName()?.to_string_lossy(), p.GetSignalBars().and_then(|b| b.Value()).unwrap_or(5)))
}
pub fn poner_radio(wifi: bool, si: bool) {
    TOCADA.store(ahora(), Ordering::Release);
    aparte(move || {
        let r = (|| {
            Radio::RequestAccessAsync()?.join()?;
            for r in Radio::GetRadiosAsync()?.join()? {
                if r.Kind()? == if wifi { RadioKind::WiFi } else { RadioKind::Bluetooth } {
                    r.SetStateAsync(if si { RadioState::On } else { RadioState::Off })?.join()?;
                }
            }
            Result::Ok(())
        })();
        quejarse("radio", r);
    });
}

// --- las redes que hay cerca ---

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Red {
    pub nombre: String,
    /// Con el que Windows ya la conoce; vacío, es nueva.
    pub perfil: String,
    pub fuerza: u32,
    llave: i32,
    cifra: i32,
    pub candado: bool,
    pub puesta: bool,
}
impl Red {
    /// Cómo le dice Windows a su manera de pedir clave. Las que piden usuario, además, no se manejan desde acá.
    fn llaves(&self) -> Option<&'static str> {
        match self.llave {
            _ if !self.candado => Some("open"),
            9 => Some("WPA3SAE"),
            7 => Some("WPA2PSK"),
            4 => Some("WPAPSK"),
            _ => None,
        }
    }
}

struct Antena(HANDLE, GUID);
impl Drop for Antena {
    fn drop(&mut self) {
        unsafe { WlanCloseHandle(self.0, None) };
    }
}
fn antena() -> Option<Antena> {
    unsafe {
        let (mut v, mut a) = (0, Antena(HANDLE::default(), GUID::zeroed()));
        if WlanOpenHandle(2, None, &mut v, &mut a.0) != 0 {
            std::mem::forget(a);
            return None;
        }
        let mut l = std::ptr::null_mut();
        if WlanEnumInterfaces(a.0, None, &mut l) != 0 {
            return None;
        }
        let hay = (*l).dwNumberOfItems > 0;
        if hay {
            a.1 = (*l).InterfaceInfo[0].InterfaceGuid;
        }
        WlanFreeMemory(l as _);
        hay.then_some(a)
    }
}

/// Le pide a Windows que mire de nuevo. Lo que encuentra aparece a los dos o tres segundos.
pub fn buscar_redes() {
    aparte(|| {
        if let Some(a) = antena() {
            unsafe { WlanScan(a.0, &a.1, None, None, None) };
        }
    });
}

/// La que está puesta, las que ya conoce y las demás por fuerza.
fn cerca() -> Vec<Red> {
    antena().map(|a| cerca_de(&a)).unwrap_or_default()
}
fn cerca_de(a: &Antena) -> Vec<Red> {
    unsafe {
        let mut l = std::ptr::null_mut();
        let e = WlanGetAvailableNetworkList(a.0, &a.1, 0, None, &mut l);
        if e != 0 {
            anotar(format!("redes: Windows contestó {e}"));
            return vec![];
        }
        let mut v: Vec<Red> = vec![];
        for x in std::slice::from_raw_parts((*l).Network.as_ptr(), (*l).dwNumberOfItems as usize) {
            let n = x.dot11Ssid.uSSIDLength.min(32) as usize;
            let r = Red {
                nombre: String::from_utf8_lossy(&x.dot11Ssid.ucSSID[..n]).trim_matches(['\0', ' ']).into(),
                perfil: if x.dwFlags & 2 != 0 { de_wide(&x.strProfileName) } else { String::new() },
                fuerza: x.wlanSignalQuality,
                candado: x.bSecurityEnabled.as_bool(),
                llave: x.dot11DefaultAuthAlgorithm.0,
                cifra: x.dot11DefaultCipherAlgorithm.0,
                puesta: x.dwFlags & 1 != 0,
            };
            if r.nombre.is_empty() || r.perfil.is_empty() && r.llaves().is_none() {
                continue;
            }
            match v.iter_mut().find(|y| y.nombre == r.nombre) {
                Some(y) if r.puesta || y.perfil.is_empty() && !r.perfil.is_empty() => *y = r,
                Some(_) => {}
                None => v.push(r),
            }
        }
        WlanFreeMemory(l as _);
        v.sort_by_key(|r| (!r.puesta, r.perfil.is_empty(), std::cmp::Reverse(r.fuerza)));
        v
    }
}

/// Entra y espera a estar adentro. Si no pudo, vuelve a la que estaba; y si era nueva, Windows no se queda con esa clave.
pub fn entrar(r: &Red, clave: &str) -> bool {
    let Some(a) = antena() else { return false };
    let puesta = || cerca_de(&a).into_iter().find(|r| r.puesta);
    unsafe {
        let nueva = r.perfil.is_empty();
        let perfil = wide(if nueva { &r.nombre } else { &r.perfil });
        if nueva {
            let (x, mut motivo) = (wide(&escrita(r, clave)), 0);
            let e = WlanSetProfile(a.0, &a.1, 0, pcw(&x), None, true, None, &mut motivo);
            if e != 0 {
                anotar(format!("redes: no guardó la nueva, {e}, motivo {motivo}"));
                return false;
            }
        }
        let ir = |perfil: &[u16]| WlanConnect(a.0, &a.1, &WLAN_CONNECTION_PARAMETERS { wlanConnectionMode: wlan_connection_mode_profile, strProfile: pcw(perfil), dot11BssType: dot11_BSS_type_infrastructure, ..Default::default() }, None);
        let era = puesta();
        let e = ir(&perfil);
        if e != 0 {
            anotar(format!("redes: no pudo entrar, {e}"));
        }
        for i in 0..if e == 0 { 30 } else { 0 } {
            std::thread::sleep(Duration::from_millis(500));
            match puesta() {
                Some(x) if x.nombre == r.nombre => return true,
                Some(_) if i > 3 => break, // Windows ya volvió a la otra: no era esa clave
                _ => {}
            }
        }
        if nueva {
            WlanDeleteProfile(a.0, &a.1, pcw(&perfil), None);
        }
        if let Some(era) = era
            && puesta().is_none()
        {
            ir(&wide(&era.perfil));
        }
        false
    }
}

/// Una red nueva, como la quiere Windows. A una abierta no vuelve sola.
fn escrita(r: &Red, clave: &str) -> String {
    let x = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;");
    let (n, como, llaves) = (x(&r.nombre), if r.candado { "auto" } else { "manual" }, r.llaves().unwrap_or("open"));
    let cifra = if !r.candado { "none" } else if r.cifra == 2 { "TKIP" } else { "AES" };
    let secreto = if r.candado { format!("<sharedKey><keyType>passPhrase</keyType><protected>false</protected><keyMaterial>{}</keyMaterial></sharedKey>", x(clave)) } else { String::new() };
    format!(
        "<?xml version=\"1.0\"?><WLANProfile xmlns=\"http://www.microsoft.com/networking/WLAN/profile/v1\"><name>{n}</name><SSIDConfig><SSID><name>{n}</name></SSID></SSIDConfig>\
        <connectionType>ESS</connectionType><connectionMode>{como}</connectionMode><MSM><security><authEncryption><authentication>{llaves}</authentication><encryption>{cifra}</encryption>\
        <useOneX>false</useOneX></authEncryption>{secreto}</security></MSM></WLANProfile>"
    )
}

// --- los aparatos Bluetooth vinculados que suenan ---

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Aparato {
    pub nombre: String,
    /// Su dirección.
    clave: String,
    /// Suena: se lo puede poner y soltar desde acá.
    pub suena: bool,
    pub puesto: bool,
}

/// De cada entrada o salida de sonido por Bluetooth, la dirección de su aparato y con qué se la maneja.
fn de_sonido() -> Result<Vec<(String, IKsControl)>> {
    unsafe {
        let todas: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let l = todas.EnumAudioEndpoints(eAll, DEVICE_STATE(DEVICE_STATE_ACTIVE.0 | DEVICE_STATE_UNPLUGGED.0))?; // las prendidas y las que están sueltas
        let uno = |i| {
            let t: IDeviceTopology = l.Item(i)?.Activate(CLSCTX_ALL, None)?;
            let id = prestado(t.GetConnector(0)?.GetDeviceIdConnectedTo()?);
            let chico = id.to_lowercase();
            if !chico.contains("#bth") && !chico.contains(r"\bth") {
                return Err(Error::empty());
            }
            Ok((chico, todas.GetDevice(pcw(&wide(&id)))?.Activate(CLSCTX_ALL, None)?))
        };
        Ok((0..l.GetCount()?).filter_map(|i| uno(i).ok()).collect())
    }
}
/// Los que se pueden poner o soltar desde acá, y cualquier otro que esté conectado.
fn aparatos() -> Result<Vec<Aparato>> {
    let buscar = |f: HSTRING| -> Result<Vec<DeviceInformation>> { Ok(DeviceInformation::FindAllAsyncAqsFilter(&f)?.join()?.into_iter().collect()) };
    let con = BluetoothConnectionStatus::Connected;
    let mut puestos = vec![];
    for d in buscar(BluetoothDevice::GetDeviceSelectorFromConnectionStatus(con)?)?.into_iter().chain(buscar(BluetoothLEDevice::GetDeviceSelectorFromConnectionStatus(con)?)?) {
        puestos.push(d.Id()?);
    }
    let suenan = de_sonido()?;
    let mut v: Vec<Aparato> = vec![];
    for d in buscar(BluetoothDevice::GetDeviceSelectorFromPairingState(true)?)?.into_iter().chain(buscar(BluetoothLEDevice::GetDeviceSelectorFromPairingState(true)?)?) {
        let id = d.Id()?;
        let clave = id.to_string_lossy().rsplit('-').next().unwrap_or("").replace(':', "").to_lowercase();
        let a = Aparato { nombre: d.Name()?.to_string_lossy(), suena: suenan.iter().any(|s| s.0.contains(&clave)), puesto: puestos.contains(&id), clave };
        if a.nombre.is_empty() || !a.suena && !a.puesto {
            continue;
        }
        match v.iter_mut().find(|x| x.nombre == a.nombre) {
            Some(x) if (a.puesto, a.suena) > (x.puesto, x.suena) => *x = a,
            Some(_) => {}
            None => v.push(a),
        }
    }
    v.sort_by_key(|a| !a.puesto);
    Ok(v)
}
/// Se lo pide y espera. Si el aparato está guardado o lejos no contesta: se sabe mirando si aparece puesto.
pub fn poner_aparato(a: &Aparato, si: bool) -> bool {
    for (_, k) in de_sonido().unwrap_or_default().iter().filter(|x| x.0.contains(&a.clave)) {
        let que = if si { KSPROPERTY_ONESHOT_RECONNECT } else { KSPROPERTY_ONESHOT_DISCONNECT };
        let p = KSIDENTIFIER { Anonymous: KSIDENTIFIER_0 { Anonymous: KSIDENTIFIER_0_0 { Set: KSPROPSETID_BtAudio, Id: que.0 as u32, Flags: KSPROPERTY_TYPE_GET } } };
        let mut n = 0;
        quejarse("bluetooth", unsafe { k.KsProperty(&p, size_of::<KSIDENTIFIER>() as u32, std::ptr::null_mut(), 0, &mut n) });
    }
    (0..24).any(|_| {
        std::thread::sleep(Duration::from_millis(500));
        aparatos().is_ok_and(|v| v.iter().any(|x| x.clave == a.clave && x.puesto == si))
    })
}

// --- apagar ---

pub fn bloquear() {
    _ = unsafe { LockWorkStation() };
}
pub fn suspender() {
    aparte(|| _ = unsafe { SetSuspendState(0, 0, 0) });
}
/// Sin forzar: si algo quedó sin guardar, Windows lo avisa y espera.
pub fn apagar(volver: bool) {
    use std::os::windows::process::CommandExt;
    let r = std::process::Command::new("shutdown.exe").args([if volver { "/g" } else { "/s" }, "/t", "0"]).creation_flags(0x0800_0000).spawn();
    if let Err(e) = r {
        anotar(format!("apagar: {e}"));
    }
}
/// Cuántos hilos de T3 están trabajando: apagar los corta.
pub fn trabajando() -> u32 {
    let sql = "select count(distinct r.thread_id) from orchestration_v2_projection_runs r join orchestration_v2_projection_threads t on t.thread_id = r.thread_id \
        where r.status in ('preparing','starting','running','waiting','queued') and t.deleted_at is null";
    t3::preguntar(sql, &[]).and_then(|f| f.first()?.first()?.parse().ok()).unwrap_or(0)
}
