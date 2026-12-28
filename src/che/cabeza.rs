//! La cabeza: el Claude oficial, abierto y esperando, en el plan que uno ya tiene. Se le escribe un renglón y se le lee lo que va diciendo. Contesta de a una cosa por vez.
use super::*;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, Stdio};

const NO_SUELTA: u64 = 2500;
const SE_CAE: u64 = 30_000;
/// Sin dar señales tanto rato, está colgada. Buscando en internet se la espera más.
const CALLADA: u64 = 12_000;
const BUSCANDO: u64 = 45_000;

/// Lo que fue diciendo.
pub enum Dice {
    Trozo(String),
    /// Va a usar una herramienta: lo que siga es después.
    Usa,
    /// Hasta acá, frase entera.
    Hasta,
    /// Soltó lo que hacía. Si no salió, por qué.
    Fin(Option<String>),
}

struct Proceso {
    hijo: Child,
    escribe: Sender<String>,
}
impl Drop for Proceso {
    fn drop(&mut self) {
        _ = self.hijo.kill();
    }
}
struct Va {
    seña: u64,
    corto: Option<u64>,
    web: bool,
}

pub struct Cabeza {
    entra: Sender<Ev>,
    puerta: String,
    proceso: Option<Proceso>,
    vez: u32,
    va: Option<Va>,
    /// Con qué guión se abrió.
    guion: String,
    /// Ya se le contó lo que hay a mano.
    pub sabe: bool,
    /// Cuánto lleva leído.
    pub peso: u32,
    cayo: u64,
    caidas: u32,
}

impl Cabeza {
    pub fn nueva(entra: Sender<Ev>, puerta: String) -> Cabeza {
        Cabeza { entra, puerta, proceso: None, vez: 0, va: None, guion: String::new(), sabe: false, peso: 0, cayo: 0, caidas: 0 }
    }

    /// Que haya una abierta. Tarda un par de segundos en atender: conviene antes de que haga falta.
    pub fn preparar(&mut self, guion: &str) {
        if self.proceso.is_some() && (self.guion == guion || self.va.is_some()) || guion.is_empty() || self.caidas > 2 && ahora() - self.cayo < SE_CAE {
            return;
        }
        self.vez += 1;
        (self.sabe, self.peso, self.guion) = (false, 0, guion.into());
        match self.arrancar() {
            Ok(p) => self.proceso = Some(p),
            Err(e) => {
                self.cae();
                anotar(format!("la cabeza de Che no arranca: {e}"));
            }
        }
    }

    fn arrancar(&self) -> std::io::Result<Proceso> {
        let (casa, cuarto) = (datos("che/claude"), datos("che/cuarto")); // su cuenta, y una carpeta vacía: que no encuentre instrucciones de nadie
        std::fs::create_dir_all(&casa)?;
        std::fs::create_dir_all(&cuarto)?;
        let o = |k: &str, si_no: &str| match config(&format!("che.{k}")).texto() {
            "" => si_no.to_string(),
            x => x.into(),
        };
        let mcp = cosa! { "mcpServers" => cosa! { "che" => cosa! { "type" => "http", "url" => self.puerta.as_str() } } };
        let mut c = Command::new(o("cabeza", "claude"));
        c.args("-p --input-format stream-json --output-format stream-json --verbose --include-partial-messages --no-session-persistence --permission-mode dontAsk --strict-mcp-config".split(' '));
        c.args(["--model", &o("modelo", "claude-opus-5-6"), "--effort", &o("fuerza", "low"), "--setting-sources", "", "--system-prompt", &self.guion]);
        c.args(["--tools", "WebSearch", "--allowedTools", "WebSearch,mcp__che", "--mcp-config", &mcp.to_string()]);
        for (k, _) in std::env::vars_os() {
            if ["CLAUDE", "ANTHROPIC", "T3CODE"].iter().any(|x| k.to_string_lossy().to_ascii_uppercase().starts_with(x)) {
                c.env_remove(k);
            }
        }
        for (k, v) in [("MAX_THINKING_TOKENS", "0"), ("ENABLE_TOOL_SEARCH", "false"), ("DISABLE_AUTOUPDATER", "1"), ("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1"), ("MCP_TOOL_TIMEOUT", "75000"), ("CLAUDE_CODE_MAX_RETRIES", "2")] {
            c.env(k, v);
        }
        c.env("CLAUDE_CONFIG_DIR", casa).env("CLAUDE_CODE_OAUTH_TOKEN", llave("Che cabeza")).current_dir(cuarto);
        c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(0x0800_8000); // sin consola, y un poco antes que lo demás
        let mut hijo = c.spawn()?;
        let (mut mete, sale) = (hijo.stdin.take().unwrap(), BufReader::with_capacity(1 << 16, hijo.stdout.take().unwrap()));
        let (escribe, faltan) = channel::<String>();
        hilo("le escribe", move || {
            for r in faltan {
                if mete.write_all(r.as_bytes()).and_then(|_| mete.flush()).is_err() {
                    return;
                }
            }
        });
        let (vez, avisa) = (self.vez, self.entra.clone());
        hilo("la lee", move || {
            for r in sale.lines().map_while(Result::ok) {
                if let Some(m) = Json::leer(&r) {
                    _ = avisa.send(Ev::Cabeza(vez, Some(m)));
                }
            }
            _ = avisa.send(Ev::Cabeza(vez, None));
        });
        Ok(Proceso { hijo, escribe })
    }

    fn cae(&mut self) {
        let ya = ahora();
        self.caidas = if ya.saturating_sub(self.cayo) < SE_CAE { self.caidas + 1 } else { 1 };
        self.cayo = ya;
    }
    pub fn apagar(&mut self) {
        self.vez += 1;
        (self.proceso, self.va, self.sabe) = (None, None, false);
    }

    /// Dice si salió para allá.
    pub fn mandar(&mut self, texto: &str) -> bool {
        let m = cosa! { "type" => "user", "message" => cosa! { "role" => "user", "content" => texto } };
        self.va = Some(Va { seña: ahora(), corto: None, web: false });
        self.proceso.as_ref().is_some_and(|p| p.escribe.send(format!("{m}\n")).is_ok())
    }
    /// Que pare. Cuando suelta, llega el `Fin`.
    pub fn cortar(&mut self) {
        let (Some(v), Some(p)) = (&mut self.va, &self.proceso) else { return };
        if v.corto.is_none() {
            v.corto = Some(ahora());
            let m = cosa! { "type" => "control_request", "request_id" => format!("corte-{}", ahora()), "request" => cosa! { "subtype" => "interrupt" } };
            _ = p.escribe.send(format!("{m}\n"));
        }
    }

    /// ¿Se colgó, o no suelta? Se abre otra. `espera`: hay algo que pidió y todavía no terminó.
    pub fn latir(&mut self, espera: bool) -> Option<Dice> {
        let (ya, v) = (ahora(), self.va.as_ref()?);
        let por = match v.corto {
            Some(t) if ya.saturating_sub(t) > NO_SUELTA => "no soltaba lo que hacía",
            None if !espera && ya.saturating_sub(v.seña) > if v.web { BUSCANDO } else { CALLADA } => "no contesta",
            _ => return None,
        };
        anotar(format!("la cabeza de Che {por}: abro otra"));
        let mal = v.corto.is_none().then(|| por.to_string());
        self.apagar();
        Some(Dice::Fin(mal))
    }

    pub fn llego(&mut self, vez: u32, m: Option<Json>) -> Option<Dice> {
        if vez != self.vez {
            return None;
        }
        let Some(m) = m else {
            self.cae();
            anotar("la cabeza de Che se cerró sola");
            let iba = self.va.is_some();
            self.apagar();
            return iba.then(|| Dice::Fin(Some("se cerró".into())));
        };
        if let Some(v) = &mut self.va {
            v.seña = ahora();
        }
        match m.en("type").texto() {
            "stream_event" => {
                let (e, v) = (m.en("event"), self.va.as_mut()?);
                match e.en("type").texto() {
                    "message_start" => {
                        let u = e.en("message").en("usage");
                        self.peso = ["input_tokens", "cache_read_input_tokens", "cache_creation_input_tokens"].iter().filter_map(|k| u.en(k).num()).sum::<f64>() as u32;
                        v.web = false;
                        None
                    }
                    "content_block_delta" if e.en("delta").en("type").texto() == "text_delta" => Some(Dice::Trozo(e.en("delta").en("text").texto().into())),
                    "content_block_start" if e.en("content_block").en("type").texto().ends_with("tool_use") => {
                        let n = e.en("content_block").en("name").texto();
                        v.web = n.eq_ignore_ascii_case("websearch") || n == "web_search";
                        Some(Dice::Usa)
                    }
                    "content_block_stop" => Some(Dice::Hasta),
                    _ => None,
                }
            }
            "result" => {
                let v = self.va.take()?;
                let mal = m.en("is_error").si() && v.corto.is_none();
                Some(Dice::Fin(mal.then(|| if m.en("result").hay() { m.en("result").texto() } else { m.en("subtype").texto() }.to_string())))
            }
            _ => None,
        }
    }
}
