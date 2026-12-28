//! T3 Code, para quien trabaja con sus agentes: cómo se llama cada hilo, cómo se lo abre y qué está pidiendo. Se prende en `config.json`.
use crate::catalogo::Hallazgo;
use crate::config::config;
use crate::imagen;
use crate::lienzo::Foto;
use crate::sistema::consultar;
use crate::util::*;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

fn carpeta() -> Option<&'static PathBuf> {
    static C: OnceLock<Option<PathBuf>> = OnceLock::new();
    C.get_or_init(|| {
        let dice = config("t3");
        let c = if dice.si() { PathBuf::from(std::env::var_os("USERPROFILE")?).join(r".t3\userdata") } else { PathBuf::from(dice.texto()) };
        c.join(BASE).exists().then_some(c)
    })
    .as_ref()
}
const BASE: &str = "statev2.sqlite";

pub fn hay() -> bool {
    carpeta().is_some()
}
pub fn preguntar(sql: &str, con: &[&str]) -> Option<Vec<Vec<String>>> {
    consultar(&carpeta()?.join(BASE).to_string_lossy(), sql, con)
}

/// El nombre de un hilo y el de su proyecto.
pub fn nombre_de(hilo: &str) -> (String, String) {
    let sql = "select t.title, coalesce(p.title, '') from orchestration_v2_projection_threads t left join projection_projects p on p.project_id = t.project_id where t.thread_id = ?";
    preguntar(sql, &[hilo]).and_then(|f| f.into_iter().next()).map(|mut f| (f.remove(0), f.remove(0))).unwrap_or_default()
}

/// Lo que abre ese hilo.
pub fn enlace(hilo: &str) -> String {
    static E: OnceLock<String> = OnceLock::new();
    let e = E.get_or_init(|| carpeta().and_then(|c| std::fs::read_to_string(c.join("environment-id")).ok()).unwrap_or_default().trim().into());
    format!("{ABRE}{e}/{}", escapado(hilo))
}

const ABRE: &str = "t3code://threads/";
pub fn es_enlace(que: &str) -> bool {
    que.starts_with(ABRE)
}
/// Cuándo miró uno por última vez el hilo que abre ese enlace, en cualquiera de sus pantallas.
pub fn visto(enlace: &str) -> Option<i64> {
    let hilo = crate::codigos::desescapar(enlace.strip_prefix(ABRE)?.split_once('/')?.1);
    let sql = "select strftime('%s', json_extract(payload_json,'$.lastVisitedAt')) from orchestration_v2_projection_threads where thread_id = ?";
    preguntar(sql, &[&hilo])?.first()?.first()?.parse().ok().map(crate::fecha::de_unix)
}

/// El dibujo de un proyecto, por como se llama o por su id. Están todos en una tira al lado del programa: `iconos.png` y, renglón por renglón, de
/// quién es cada cuadrado en `iconos.txt`.
pub fn icono(cual: &str) -> Option<Arc<Foto>> {
    static TIRA: Mutex<Option<(SystemTime, HashMap<String, Arc<Foto>>)>> = Mutex::new(None);
    let ruta = raiz().join("iconos.png");
    let cuando = std::fs::metadata(&ruta).ok()?.modified().ok()?;
    let mut t = TIRA.lock().unwrap();
    if t.as_ref().is_none_or(|t| t.0 != cuando) {
        let (f, mut son) = (imagen::de_archivo(&ruta, 0)?, HashMap::new());
        for (i, l) in std::fs::read_to_string(raiz().join("iconos.txt")).ok()?.lines().enumerate().take((f.w / f.h) as usize) {
            let uno = f.pedazo(i as u32 * f.h, f.h);
            let (id, nombre) = l.split_once('\t').unwrap_or((l, ""));
            son.entry(nombre.to_string()).or_insert(uno.clone());
            son.insert(id.to_string(), uno);
        }
        *t = Some((cuando, son));
    }
    t.as_ref()?.1.get(cual).cloned()
}

/// Los de sus grupos, del que se miró hace menos al más viejo. La condición del grupo va escrita igual que en el índice de T3: así tarda 2 ms, y si
/// no recorre todo.
pub fn hilos() -> Option<Vec<Hallazgo>> {
    let sql = "select title, json_extract(payload_json,'$.group.name'), thread_id, project_id from orchestration_v2_projection_threads where deleted_at is null and archived_at is null \
        and CASE WHEN json_valid(payload_json) THEN json_extract(payload_json, '$.group.id') END is not null and json_extract(payload_json,'$.lineage.relationshipToParent') is not 'subagent' \
        order by json_extract(payload_json,'$.lastVisitedAt') desc";
    let uno = |f: Vec<String>| {
        let [que, donde, hilo, proyecto]: [String; 4] = f.try_into().ok()?;
        let imagen = format!("t3:{proyecto}");
        Some(Hallazgo { renglon: format!("{}\t{}\t{imagen}", enlace(&hilo), que.replace('\t', " ")), que, donde, imagen, ..Default::default() })
    };
    Some(preguntar(sql, &[])?.into_iter().filter_map(uno).collect())
}

/// Algo que un hilo le está pidiendo a uno.
pub struct Pedido {
    pub id: String,
    pub hilo: String,
    pub titulo: String,
    pub proyecto: String,
    pub texto: String,
}
pub fn pedidos() -> Option<Vec<Pedido>> {
    let sql = "select i.turn_item_id, i.thread_id, i.type, t.title, t.project_id, coalesce(json_extract(i.payload_json,'$.label'), \
        json_extract(i.payload_json,'$.questions[0].header'), json_extract(i.payload_json,'$.title'), '') \
        from orchestration_v2_projection_turn_items i join orchestration_v2_projection_threads t on t.thread_id = i.thread_id \
        where i.status in ('pending','running','waiting') and i.type in ('user_input_request','approval_request','secret_request','link_request') \
        and t.deleted_at is null and t.archived_at is null";
    let filas = preguntar(sql, &[])?;
    let uno = |f: Vec<String>| {
        let [id, hilo, tipo, titulo, proyecto, que]: [String; 6] = f.try_into().ok()?;
        let verbo = match tipo.as_str() {
            "secret_request" => "Cargá",
            "user_input_request" => "Contestá",
            "link_request" => "Conectá",
            _ => "Aprobá",
        };
        Some(Pedido { id, hilo, titulo, proyecto, texto: format!("{verbo}: {}", if que.is_empty() { "lo que pide" } else { &que }) })
    };
    Some(filas.into_iter().filter_map(uno).collect())
}
