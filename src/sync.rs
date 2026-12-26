#![allow(dead_code)]
//! Sincronización entre Panel de la PC y Panel del celu (lo comparten las dos apps).
//!
//! Dos cosas separadas:
//! - **El estado** (Seguí leyendo, biblioteca, progreso, fuentes): un JSON chico que se guarda en un gist
//!   privado de tu cuenta de GitHub. Solo si usás Panel en más de un aparato; si no, nadie tiene que
//!   registrarse en nada.
//! - **Los archivos** (CBZ, CBR, PDF…): no pasan por internet. Por el mismo wifi, cada Panel abre un
//!   servidorcito y el otro baja lo que quiera, con un código de 4 números para que nadie más entre.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Client ID de la OAuth App de GitHub de Panel (con "Device Flow" activado). No es secreto.
pub const GH_CLIENT_ID: &str = match option_env!("PANEL_GH_CLIENT") {
    Some(s) => s,
    None => "Ov23liJksqWXlb0hOVLH",
};
const GIST_FILE: &str = "panel-sincronizacion.json";
const GIST_DESC: &str = "Panel · sincronización entre tus aparatos (no borrar)";
/// Puerto del wifi (TCP para los archivos, UDP para encontrarse).
pub const LAN_PORT: u16 = 47800;
/// Puerto del cable USB, del lado del celu: Panel de la PC lo conecta con el suyo a través del cable.
pub const CABLE_PORT: u16 = 47899;
/// Extensiones que se ofrecen para bajar.
pub const FILE_EXTS: [&str; 6] = ["cbz", "cbr", "zip", "rar", "pdf", "cb7"];

// ---------------------------------------------------------------- el estado

/// Una serie tal como viaja entre aparatos.
#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
pub struct SSeries {
    pub title: String,
    /// Dirección en su fuente; vacío si son archivos tuyos.
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub cover: String,
    #[serde(default)]
    pub chapter: usize,
    /// Nombre del capítulo donde quedaste (más confiable que la posición).
    #[serde(default)]
    pub chapter_name: String,
    #[serde(default)]
    pub page: usize,
    #[serde(default)]
    pub pages: usize,
    /// Capítulos leídos enteros (los primeros `done`).
    #[serde(default)]
    pub done: usize,
    #[serde(default)]
    pub last_read: u64,
    /// Cuándo se agregó a la biblioteca (para saber si un "lo borré" es más nuevo).
    #[serde(default)]
    pub added: u64,
    /// Dónde se leyó por última vez ("PC", "Android").
    #[serde(default)]
    pub device: String,
}

impl SSeries {
    pub fn is_local(&self) -> bool {
        self.url.is_empty()
    }
}

#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
pub struct Doc {
    #[serde(default)]
    pub v: u32,
    #[serde(default)]
    pub series: BTreeMap<String, SSeries>,
    /// Series que sacaste de la biblioteca (id → cuándo).
    #[serde(default)]
    pub removed: BTreeMap<String, u64>,
    #[serde(default)]
    pub repos: Vec<String>,
    /// Fuentes instaladas (ids); van junto con los repositorios.
    #[serde(default)]
    pub sources: Vec<String>,
    #[serde(default)]
    pub repos_t: u64,
    #[serde(default)]
    pub opts: BTreeMap<String, BTreeMap<String, usize>>,
    #[serde(default)]
    pub opts_t: u64,
}

/// Lo que cada app guarda de la sincronización.
#[derive(Serialize, Deserialize, Clone, Default, Debug)]
#[serde(default)]
pub struct State {
    /// Token de GitHub (solo permiso de gists) y tu usuario.
    pub token: String,
    pub user: String,
    pub gist: String,
    /// Última vez que se sincronizó bien.
    pub last: u64,
    pub removed: BTreeMap<String, u64>,
    pub repos_seen: Vec<String>,
    pub sources_seen: Vec<String>,
    pub repos_t: u64,
    /// Cuándo apareció cada serie acá (para que un "lo borré" viejo no la borre).
    pub added: BTreeMap<String, u64>,
    /// Código de 4 números para el wifi (el otro aparato lo guarda).
    pub code: String,
    pub opts_seen: String,
    pub opts_t: u64,
    /// Series de archivos que están en el otro aparato y acá no (para "traer").
    pub remote: BTreeMap<String, SSeries>,
    /// El otro aparato por wifi.
    pub peer: Option<Peer>,
    /// En la PC: no pasar nada solo al enchufar el celu.
    pub cable_off: bool,
    /// Lo que ya llegó por USB alguna vez: si después lo borrás del celu, no vuelve solo.
    pub cable_got: std::collections::BTreeSet<String>,
}

#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
pub struct Peer {
    pub name: String,
    /// ip:puerto
    pub addr: String,
    pub code: String,
}

/// Id de una serie: la dirección si es de una fuente; si son archivos tuyos, el nombre (igual en los
/// dos aparatos aunque las carpetas sean distintas).
pub fn local_id(title: &str) -> String {
    format!("local:{}", norm(title))
}

pub fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect()
}

/// Junta dos estados: por serie gana la que se leyó último; lo borrado se va si se borró después de
/// leerla o agregarla; fuentes y opciones, las que cambiaron último.
pub fn merge(a: &Doc, b: &Doc) -> Doc {
    let mut out = Doc { v: 1, ..Default::default() };
    for (k, t) in a.removed.iter().chain(b.removed.iter()) {
        let e = out.removed.entry(k.clone()).or_insert(0);
        *e = (*e).max(*t);
    }
    for (k, s) in a.series.iter().chain(b.series.iter()) {
        match out.series.get_mut(k) {
            None => {
                out.series.insert(k.clone(), s.clone());
            }
            Some(cur) => {
                let added = match (cur.added, s.added) {
                    (0, x) | (x, 0) => x,
                    (x, y) => x.min(y),
                };
                if (s.last_read, s.done, s.chapter, s.page) > (cur.last_read, cur.done, cur.chapter, cur.page) {
                    let keep = cur.clone();
                    *cur = s.clone();
                    if cur.cover.is_empty() {
                        cur.cover = keep.cover;
                    }
                } else if cur.cover.is_empty() {
                    cur.cover = s.cover.clone();
                }
                cur.added = added;
            }
        }
    }
    let gone: Vec<String> = out.series.iter().filter(|(k, s)| out.removed.get(*k).is_some_and(|t| *t >= s.last_read.max(s.added))).map(|(k, _)| k.clone()).collect();
    for k in gone {
        out.series.remove(&k);
    }
    // lo borrado viejo (más de 60 días) ya no hace falta recordarlo
    let old = now().saturating_sub(60 * 86400);
    out.removed.retain(|_, t| *t > old);
    let (r, rt) = if b.repos_t > a.repos_t { (b, b.repos_t) } else { (a, a.repos_t) };
    out.repos = r.repos.clone();
    out.sources = r.sources.clone();
    out.repos_t = rt;
    let (o, ot) = if b.opts_t > a.opts_t { (&b.opts, b.opts_t) } else { (&a.opts, a.opts_t) };
    out.opts = o.clone();
    out.opts_t = ot;
    out
}

pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

impl State {
    /// Anota cambios de fuentes y opciones (para saber cuál es la más nueva al juntar).
    pub fn note_settings(&mut self, repos: &[String], opts: &BTreeMap<String, BTreeMap<String, usize>>) {
        let mut ids: Vec<String> = crate::sources::installed().into_iter().map(|s| s.id).collect();
        ids.sort();
        if self.repos_seen != repos || self.sources_seen != ids {
            // la primera vez no cuenta como cambio (si no, un aparato nuevo pisaría las fuentes del otro)
            if !(self.repos_seen.is_empty() && self.sources_seen.is_empty() && self.last == 0) {
                self.repos_t = now();
            }
            self.repos_seen = repos.to_vec();
            self.sources_seen = ids;
        }
        let o = serde_json::to_string(opts).unwrap_or_default();
        if self.opts_seen != o {
            self.opts_seen = o;
            self.opts_t = now();
        }
    }

    pub fn connected(&self) -> bool {
        !self.token.is_empty()
    }

    /// El estado de acá para mandar: las series las arma cada app; esto suma lo general.
    pub fn doc(&mut self, series: BTreeMap<String, SSeries>) -> Doc {
        let t = now();
        let mut series = series;
        for (k, s) in series.iter_mut() {
            let a = *self.added.entry(k.clone()).or_insert(t);
            if s.added == 0 {
                s.added = a;
            }
        }
        Doc { v: 1, series, removed: self.removed.clone(), repos: self.repos_seen.clone(), sources: self.sources_seen.clone(), repos_t: self.repos_t, opts: serde_json::from_str(&self.opts_seen).unwrap_or_default(), opts_t: self.opts_t }
    }

    pub fn my_code(&mut self) -> String {
        if self.code.len() != 4 {
            self.code = new_code();
        }
        self.code.clone()
    }
}

/// Fuentes: si las del otro aparato son más nuevas, instala las que faltan y saca las que no están
/// (de fondo: lee los repositorios). Devuelve si cambió algo.
pub fn apply_sources(doc: &Doc, st_t: u64) -> bool {
    if doc.repos_t <= st_t {
        return false;
    }
    let have: Vec<String> = crate::sources::installed().into_iter().map(|s| s.id).collect();
    let mut changed = false;
    for id in doc.sources.iter().filter(|id| !have.contains(id)) {
        for loc in &doc.repos {
            if let Ok(repo) = crate::sources::fetch_repo(loc) {
                if let Some(e) = repo.sources.iter().find(|e| &e.id == id) {
                    if crate::sources::install(loc, e).is_ok() {
                        changed = true;
                        break;
                    }
                }
            }
        }
    }
    if !doc.sources.is_empty() {
        for id in have.iter().filter(|id| !doc.sources.contains(id)) {
            crate::sources::uninstall(id);
            changed = true;
        }
    }
    changed
}

// ---------------------------------------------------------------- GitHub

fn agent() -> &'static ureq::Agent {
    static A: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    A.get_or_init(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
        ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(30))).user_agent("Panel-lector").build().into()
    })
}

/// El código para escribir en github.com/login/device.
#[derive(Clone, Debug, Default)]
pub struct DeviceCode {
    pub device_code: String,
    pub user_code: String,
    pub uri: String,
    pub interval: u64,
    pub expires_in: u64,
}

pub fn gh_start() -> Result<DeviceCode, String> {
    if GH_CLIENT_ID.is_empty() {
        return Err(crate::i18n::tr("Esta versión de Panel no tiene GitHub configurado").to_string());
    }
    let mut r = agent()
        .post("https://github.com/login/device/code")
        .header("Accept", "application/json")
        .send_form([("client_id", GH_CLIENT_ID), ("scope", "gist")])
        .map_err(|e| e.to_string())?;
    let v: serde_json::Value = r.body_mut().read_json().map_err(|e| e.to_string())?;
    let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    if s("device_code").is_empty() {
        return Err(s("error_description"));
    }
    Ok(DeviceCode {
        device_code: s("device_code"),
        user_code: s("user_code"),
        uri: s("verification_uri"),
        interval: v.get("interval").and_then(|x| x.as_u64()).unwrap_or(5),
        expires_in: v.get("expires_in").and_then(|x| x.as_u64()).unwrap_or(900),
    })
}

/// Espera a que aceptes en GitHub y devuelve (token, usuario).
pub fn gh_wait(dc: &DeviceCode, cancel: &std::sync::atomic::AtomicBool) -> Result<(String, String), String> {
    let mut every = dc.interval.max(5);
    let until = now() + dc.expires_in;
    while now() < until {
        std::thread::sleep(Duration::from_secs(every));
        if cancel.load(Ordering::Relaxed) {
            return Err(String::new());
        }
        // mientras estás en el navegador, Android puede dejar a Panel sin red un rato ("failed to
        // lookup address"): no es un error, se vuelve a preguntar hasta que venza el código
        let asked = agent()
            .post("https://github.com/login/oauth/access_token")
            .header("Accept", "application/json")
            .send_form([("client_id", GH_CLIENT_ID), ("device_code", dc.device_code.as_str()), ("grant_type", "urn:ietf:params:oauth:grant-type:device_code")]);
        let v: serde_json::Value = match asked.map_err(|e| e.to_string()).and_then(|mut r| r.body_mut().read_json().map_err(|e| e.to_string())) {
            Ok(v) => v,
            Err(_) => continue,
        };
        if let Some(t) = v.get("access_token").and_then(|x| x.as_str()) {
            // el usuario también puede tardar en salir si la red recién vuelve
            let mut user = String::new();
            for _ in 0..10 {
                if let Ok(u) = gh_user(t) {
                    user = u;
                    break;
                }
                std::thread::sleep(Duration::from_secs(3));
            }
            return Ok((t.to_string(), user));
        }
        match v.get("error").and_then(|x| x.as_str()).unwrap_or("") {
            "authorization_pending" => {}
            "slow_down" => every += 5,
            "access_denied" => return Err(crate::i18n::tr("Cancelaste en GitHub").to_string()),
            "expired_token" => break,
            e => return Err(e.to_string()),
        }
    }
    Err(crate::i18n::tr("Se venció el código, probá de nuevo").to_string())
}

fn gh(rq: ureq::RequestBuilder<ureq::typestate::WithoutBody>, token: &str) -> ureq::RequestBuilder<ureq::typestate::WithoutBody> {
    rq.header("Authorization", &format!("Bearer {token}")).header("Accept", "application/vnd.github+json")
}

pub fn gh_user(token: &str) -> Result<String, String> {
    let mut r = gh(agent().get("https://api.github.com/user"), token).call().map_err(|e| e.to_string())?;
    let v: serde_json::Value = r.body_mut().read_json().map_err(|e| e.to_string())?;
    Ok(v.get("login").and_then(|x| x.as_str()).unwrap_or("").to_string())
}

fn gist_find(token: &str) -> Result<Option<String>, String> {
    let mut r = gh(agent().get("https://api.github.com/gists?per_page=100"), token).call().map_err(|e| e.to_string())?;
    let v: serde_json::Value = r.body_mut().read_json().map_err(|e| e.to_string())?;
    Ok(v.as_array().and_then(|a| a.iter().find(|g| g.get("files").and_then(|f| f.get(GIST_FILE)).is_some())).and_then(|g| g.get("id")).and_then(|x| x.as_str()).map(String::from))
}

fn gist_read(token: &str, id: &str) -> Result<Doc, String> {
    let mut r = gh(agent().get(&format!("https://api.github.com/gists/{id}")), token).call().map_err(|e| e.to_string())?;
    let v: serde_json::Value = r.body_mut().read_json().map_err(|e| e.to_string())?;
    let f = v.get("files").and_then(|f| f.get(GIST_FILE)).ok_or("gist sin archivo")?;
    let text = if f.get("truncated").and_then(|x| x.as_bool()).unwrap_or(false) {
        let raw = f.get("raw_url").and_then(|x| x.as_str()).unwrap_or("");
        gh(agent().get(raw), token).call().map_err(|e| e.to_string())?.body_mut().with_config().limit(32 << 20).read_to_string().map_err(|e| e.to_string())?
    } else {
        f.get("content").and_then(|x| x.as_str()).unwrap_or("").to_string()
    };
    Ok(serde_json::from_str(&text).unwrap_or_default())
}

fn gist_write(token: &str, id: &str, doc: &Doc) -> Result<String, String> {
    let body = serde_json::json!({
        "description": GIST_DESC,
        "public": false,
        "files": { GIST_FILE: { "content": serde_json::to_string(doc).map_err(|e| e.to_string())? } }
    });
    let auth = format!("Bearer {token}");
    let rq = if id.is_empty() { agent().post("https://api.github.com/gists") } else { agent().patch(&format!("https://api.github.com/gists/{id}")) };
    let mut r = rq.header("Authorization", &auth).header("Accept", "application/vnd.github+json").send_json(&body).map_err(|e| e.to_string())?;
    let v: serde_json::Value = r.body_mut().read_json().map_err(|e| e.to_string())?;
    Ok(v.get("id").and_then(|x| x.as_str()).unwrap_or(id).to_string())
}

/// Una vuelta: baja lo del gist, lo junta con lo de acá y sube el resultado si cambió.
/// Devuelve el estado juntado (para aplicarlo acá).
pub fn sync_once(token: &str, gist: &mut String, local: &Doc) -> Result<Doc, String> {
    if gist.is_empty() {
        if let Some(id) = gist_find(token)? {
            *gist = id;
        }
    }
    let remote = if gist.is_empty() { Doc::default() } else { gist_read(token, gist)? };
    let merged = merge(local, &remote);
    if merged != remote || gist.is_empty() {
        *gist = gist_write(token, gist, &merged)?;
    }
    Ok(merged)
}

// ---------------------------------------------------------------- wifi

/// Un archivo que se ofrece por wifi.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct FileEntry {
    /// Serie (carpeta) a la que pertenece; vacío si está suelto.
    pub series: String,
    pub name: String,
    pub size: u64,
    /// Para pedirlo: "carpeta/ruta/relativa".
    pub rel: String,
}

impl FileEntry {
    /// Para reconocer un archivo aunque cambie de carpeta.
    pub fn key(&self) -> String {
        format!("{}/{}|{}", self.series, self.name, self.size)
    }
}

/// Cómo va el pase por USB: lo cuenta el celu y lo muestra la PC.
#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
pub struct CableInfo {
    pub state: CableState,
    /// Archivos de esta tanda: cuántos son, cuántos llegaron y cuántos fallaron.
    pub total: usize,
    pub got: usize,
    pub lost: usize,
    pub bytes: u64,
    pub left: u64,
    pub bps: f64,
}

#[derive(Serialize, Deserialize, Clone, Copy, Default, Debug, PartialEq)]
pub enum CableState {
    /// Mirando qué falta.
    #[default]
    Looking,
    /// La primera vez: espera a que termines los Primeros pasos en el celu.
    Waiting,
    Copying,
    Done,
}

impl CableInfo {
    /// Cuánto va, de 0 a 1.
    pub fn frac(&self) -> f32 {
        if self.bytes == 0 { 0.0 } else { (1.0 - self.left as f64 / self.bytes as f64).clamp(0.0, 1.0) as f32 }
    }
    pub fn rate_text(&self) -> String {
        Rate { bps: self.bps, ..Default::default() }.text(self.left)
    }
}

/// Archivos para ofrecer: recorre las carpetas (hasta 4 niveles) buscando CBZ, CBR, PDF…
pub fn list_files(roots: &[PathBuf]) -> Vec<(FileEntry, PathBuf)> {
    fn walk(root: &Path, dir: &Path, depth: usize, ri: usize, out: &mut Vec<(FileEntry, PathBuf)>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        let mut items: Vec<_> = rd.flatten().collect();
        items.sort_by_key(|e| e.file_name());
        for e in items {
            let p = e.path();
            // ocultos afuera: ahí está lo que Panel baja solo para leer sin internet (.panel-offline)
            if e.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            if p.is_dir() {
                if depth < 4 {
                    walk(root, &p, depth + 1, ri, out);
                }
                continue;
            }
            let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("").to_lowercase();
            if !FILE_EXTS.contains(&ext.as_str()) {
                continue;
            }
            let Ok(rel) = p.strip_prefix(root) else { continue };
            let rel_s = rel.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect::<Vec<_>>().join("/");
            let series = rel.components().next().filter(|_| rel.components().count() > 1).map(|c| c.as_os_str().to_string_lossy().to_string()).unwrap_or_default();
            out.push((
                FileEntry { series, name: p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), size: e.metadata().map(|m| m.len()).unwrap_or(0), rel: format!("{ri}/{rel_s}") },
                p,
            ));
        }
    }
    let mut out = vec![];
    for (i, r) in roots.iter().enumerate() {
        walk(r, r, 0, i, &mut out);
    }
    out
}

/// La lista agrupada por serie (los sueltos al final), para mostrarla ordenada.
pub fn by_series(list: &[FileEntry]) -> Vec<(String, Vec<FileEntry>)> {
    let mut m: BTreeMap<String, Vec<FileEntry>> = BTreeMap::new();
    for e in list {
        m.entry(e.series.clone()).or_default().push(e.clone());
    }
    let loose = m.remove("");
    let mut v: Vec<(String, Vec<FileEntry>)> = m.into_iter().collect();
    if let Some(l) = loose {
        v.push((String::new(), l));
    }
    v
}

/// ¿Ya está acá? (mismo nombre y tamaño en alguna de estas carpetas, en la carpeta de la serie o suelto)
pub fn have_file(roots: &[PathBuf], e: &FileEntry) -> bool {
    roots.iter().any(|r| [r.join(&e.series).join(&e.name), r.join(&e.name)].iter().any(|p| [p.clone(), second_name(p)].iter().any(|p| std::fs::metadata(p).is_ok_and(|m| m.len() == e.size))))
}

/// Velocidad de lo que se está bajando (promediada, para que no salte).
#[derive(Default, Clone, Copy)]
pub struct Rate {
    t: f64,
    bytes: u64,
    pub bps: f64,
}

impl Rate {
    pub fn tick(&mut self, t: f64, bytes: u64) {
        if self.t == 0.0 || bytes < self.bytes {
            *self = Rate { t, bytes, bps: self.bps };
            return;
        }
        let dt = t - self.t;
        if dt >= 0.5 {
            let now = (bytes - self.bytes) as f64 / dt;
            self.bps = if self.bps == 0.0 { now } else { self.bps * 0.7 + now * 0.3 };
            self.t = t;
            self.bytes = bytes;
        }
    }

    pub fn reset(&mut self) {
        *self = Rate::default();
    }

    /// "12,3 MB/s · faltan 3 min"
    pub fn text(&self, left: u64) -> String {
        if self.bps < 1.0 {
            return crate::i18n::tr("midiendo…").to_string();
        }
        let speed = format!("{:.1} MB/s", self.bps / (1u64 << 20) as f64).replace('.', ",");
        let secs = (left as f64 / self.bps) as u64;
        let eta = if secs < 60 {
            crate::i18n::tf!("{} s", "{} s", secs.max(1))
        } else if secs < 3600 {
            crate::i18n::tf!("{} min", "{} min", (secs + 30) / 60)
        } else {
            crate::i18n::tf!("{} h {} min", "{} h {} min", secs / 3600, (secs % 3600) / 60)
        };
        crate::i18n::tf!("{} · faltan {}", "{} · {} left", speed, eta)
    }
}

pub fn size_txt(b: u64) -> String {
    if b >= 1 << 30 {
        format!("{:.1} GB", b as f64 / (1u64 << 30) as f64)
    } else if b >= 1 << 20 {
        format!("{:.0} MB", b as f64 / (1u64 << 20) as f64)
    } else {
        format!("{} KB", (b >> 10).max(1))
    }
}

/// Lo que el servidor necesita de la app.
pub struct Host {
    pub name: String,
    pub code: Mutex<String>,
    /// Carpetas a ofrecer (se leen en cada pedido, así siempre está al día).
    pub roots: Mutex<Vec<PathBuf>>,
    /// El otro aparato se presentó (para poder ver sus archivos desde acá).
    pub hello: Mutex<Option<Peer>>,
    fails: Mutex<(u32, u64)>,
    /// La última lista que se mandó (rel → archivo): pedir un archivo no recorre la biblioteca de nuevo.
    index: Mutex<std::collections::HashMap<String, PathBuf>>,
    /// Es el del cable USB: solo escucha en esta misma compu (el cable llega ahí), así que no pide código.
    cable: bool,
    /// Lo último que contó el celu por el cable, y cuándo.
    pub phone: Mutex<Option<(std::time::Instant, CableInfo)>>,
}

impl Host {
    pub fn new(name: &str, roots: Vec<PathBuf>) -> Arc<Host> {
        Arc::new(Self::build(name, roots, false))
    }
    fn build(name: &str, roots: Vec<PathBuf>, cable: bool) -> Host {
        Host { name: name.to_string(), code: Mutex::new(new_code()), roots: Mutex::new(roots), hello: Mutex::new(None), fails: Mutex::new((0, 0)), index: Mutex::new(Default::default()), cable, phone: Mutex::new(None) }
    }
    pub fn code(&self) -> String {
        self.code.lock().map(|c| c.clone()).unwrap_or_default()
    }
}

pub fn new_code() -> String {
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos() as u64 ^ d.as_secs().wrapping_mul(2654435761)).unwrap_or(4821);
    format!("{:04}", n % 10000)
}

fn listen(l: TcpListener, host: Arc<Host>) {
    std::thread::spawn(move || {
        for c in l.incoming().flatten() {
            let h = host.clone();
            std::thread::spawn(move || {
                let _ = handle(c, &h);
            });
        }
    });
}

/// El servidor del cable USB: solo se puede entrar desde esta misma compu.
pub fn serve_cable(name: &str, roots: Vec<PathBuf>) -> Result<(Arc<Host>, u16), String> {
    let l = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| e.to_string())?;
    let port = l.local_addr().map_err(|e| e.to_string())?.port();
    let host = Arc::new(Host::build(name, roots, true));
    listen(l, host.clone());
    Ok((host, port))
}

/// El celu pregunta si hay cable (y de paso cuenta cómo va). Devuelve el nombre de la PC.
pub fn cable_ping(p: &Peer, info: &CableInfo) -> Option<String> {
    // sin cable, este puerto del celu está cerrado y contesta al instante
    let addr: SocketAddr = p.addr.parse().ok()?;
    drop(TcpStream::connect_timeout(&addr, Duration::from_millis(400)).ok()?);
    static A: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    let a = A.get_or_init(|| ureq::Agent::config_builder().proxy(None).timeout_global(Some(Duration::from_secs(4))).build().into());
    let extra = format!("&s={}", pct_encode(&serde_json::to_string(info).ok()?));
    let v: serde_json::Value = a.get(&lan_url(p, "/cable", &extra)).call().ok()?.body_mut().read_json().ok()?;
    Some(v.get("name")?.as_str()?.to_string())
}

/// Prende el servidor del wifi (archivos por TCP, "¿quién es Panel?" por UDP). Devuelve el puerto.
pub fn serve(host: Arc<Host>) -> Result<u16, String> {
    let mut last = String::new();
    for port in LAN_PORT..LAN_PORT + 10 {
        match TcpListener::bind(("0.0.0.0", port)) {
            Ok(l) => {
                listen(l, host.clone());
                // el que busca manda "PANEL?" por difusión; contestamos quién somos y el puerto
                if let Ok(u) = UdpSocket::bind(("0.0.0.0", LAN_PORT)) {
                    let h = host.clone();
                    std::thread::spawn(move || {
                        let mut buf = [0u8; 64];
                        while let Ok((n, from)) = u.recv_from(&mut buf) {
                            if &buf[..n] == b"PANEL?" {
                                let msg = serde_json::json!({ "name": h.name, "port": port }).to_string();
                                let _ = u.send_to(msg.as_bytes(), from);
                            }
                        }
                    });
                }
                return Ok(port);
            }
            Err(e) => last = e.to_string(),
        }
    }
    Err(last)
}

fn query(q: &str, k: &str) -> String {
    q.split('&').find_map(|kv| kv.split_once('=').filter(|(a, _)| *a == k).map(|(_, v)| pct_decode(v))).unwrap_or_default()
}

pub fn pct_encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

fn pct_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn handle(mut c: TcpStream, h: &Host) -> std::io::Result<()> {
    c.set_read_timeout(Some(Duration::from_secs(10)))?;
    let from = c.peer_addr().ok();
    let mut rd = BufReader::new(c.try_clone()?);
    let mut line = String::new();
    rd.read_line(&mut line)?;
    // los encabezados no importan
    loop {
        let mut l = String::new();
        if rd.read_line(&mut l)? == 0 || l == "\r\n" || l == "\n" {
            break;
        }
    }
    let target = line.split_whitespace().nth(1).unwrap_or("/");
    let (path, q) = target.split_once('?').unwrap_or((target, ""));
    let reply = |c: &mut TcpStream, code: &str, ctype: &str, body: &[u8]| -> std::io::Result<()> {
        write!(c, "HTTP/1.1 {code}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len())?;
        c.write_all(body)
    };
    // código: con 8 errores seguidos se bloquea un minuto (que no lo adivinen probando)
    {
        let f = h.fails.lock().map(|f| *f).unwrap_or((0, 0));
        if f.0 >= 8 && now() < f.1 + 60 {
            return reply(&mut c, "429 Too Many Requests", "text/plain", b"espera");
        }
    }
    if !h.cable && query(q, "k") != h.code() {
        if let Ok(mut f) = h.fails.lock() {
            *f = (f.0 + 1, now());
        }
        return reply(&mut c, "403 Forbidden", "text/plain", b"codigo");
    }
    if let Ok(mut f) = h.fails.lock() {
        *f = (0, 0);
    }
    let roots = h.roots.lock().map(|r| r.clone()).unwrap_or_default();
    match path {
        "/panel" => reply(&mut c, "200 OK", "application/json", serde_json::json!({ "name": h.name, "v": 1 }).to_string().as_bytes()),
        "/cable" if h.cable => {
            if let Ok(info) = serde_json::from_str::<CableInfo>(&query(q, "s")) {
                if let Ok(mut p) = h.phone.lock() {
                    *p = Some((std::time::Instant::now(), info));
                }
            }
            reply(&mut c, "200 OK", "application/json", serde_json::json!({ "name": h.name }).to_string().as_bytes())
        }
        "/hola" => {
            // el otro se presenta con su puerto y su código, así desde acá se pueden ver sus archivos
            if let Some(ip) = from.map(|a| a.ip()) {
                let p = Peer { name: query(q, "name"), addr: format!("{ip}:{}", query(q, "port")), code: query(q, "code") };
                if let Ok(mut hh) = h.hello.lock() {
                    *hh = Some(p);
                }
            }
            reply(&mut c, "200 OK", "application/json", serde_json::json!({ "name": h.name }).to_string().as_bytes())
        }
        "/lista" => {
            let all = list_files(&roots);
            if let Ok(mut ix) = h.index.lock() {
                *ix = all.iter().map(|(e, p)| (e.rel.clone(), p.clone())).collect();
            }
            let list: Vec<FileEntry> = all.into_iter().map(|(e, _)| e).collect();
            reply(&mut c, "200 OK", "application/json", serde_json::to_string(&list).unwrap_or_default().as_bytes())
        }
        "/archivo" => {
            let want = query(q, "f");
            // solo lo que está en la lista: nada de rutas inventadas
            let known = h.index.lock().ok().and_then(|ix| ix.get(&want).cloned());
            let found = known.or_else(|| list_files(&roots).into_iter().find(|(e, _)| e.rel == want).map(|(_, p)| p));
            let Some(p) = found else {
                return reply(&mut c, "404 Not Found", "text/plain", b"no");
            };
            let mut f = std::fs::File::open(&p)?;
            let len = f.metadata()?.len();
            write!(c, "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n")?;
            // de a pedazos grandes (con 8 KB el wifi no llega a ir rápido)
            let mut buf = vec![0u8; 1 << 20];
            loop {
                let n = f.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                c.write_all(&buf[..n])?;
            }
            Ok(())
        }
        _ => reply(&mut c, "404 Not Found", "text/plain", b"no"),
    }
}

/// La IP de este aparato en el wifi.
pub fn local_ip() -> Option<String> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.168.0.1:9").or_else(|_| s.connect("8.8.8.8:80")).ok()?;
    let ip = s.local_addr().ok()?.ip();
    (!ip.is_loopback() && !ip.is_unspecified()).then(|| ip.to_string())
}

/// Busca otros Panel en el mismo wifi (tarda ~1,5 s).
pub fn discover() -> Vec<Peer> {
    let Ok(u) = UdpSocket::bind("0.0.0.0:0") else { return vec![] };
    let _ = u.set_broadcast(true);
    let _ = u.set_read_timeout(Some(Duration::from_millis(300)));
    let mut targets = vec![format!("255.255.255.255:{LAN_PORT}")];
    if let Some(ip) = local_ip() {
        if let Some((a, _)) = ip.rsplit_once('.') {
            targets.push(format!("{a}.255:{LAN_PORT}"));
        }
    }
    let mut out: Vec<Peer> = vec![];
    for round in 0..5 {
        if round < 3 {
            for t in &targets {
                let _ = u.send_to(b"PANEL?", t.as_str());
            }
        }
        let mut buf = [0u8; 512];
        while let Ok((n, from)) = u.recv_from(&mut buf) {
            let Ok(v) = serde_json::from_slice::<serde_json::Value>(&buf[..n]) else { continue };
            let port = v.get("port").and_then(|x| x.as_u64()).unwrap_or(LAN_PORT as u64);
            let addr = format!("{}:{port}", from.ip());
            if local_ip().is_some_and(|me| from.ip().to_string() == me) {
                continue;
            }
            if !out.iter().any(|p| p.addr == addr) {
                out.push(Peer { name: v.get("name").and_then(|x| x.as_str()).unwrap_or("Panel").to_string(), addr, code: String::new() });
            }
        }
    }
    out
}

fn lan_url(p: &Peer, path: &str, extra: &str) -> String {
    format!("http://{}{path}?k={}{extra}", p.addr, pct_encode(&p.code))
}

fn lan_agent() -> &'static ureq::Agent {
    static A: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    A.get_or_init(|| ureq::Agent::config_builder().proxy(None).timeout_connect(Some(Duration::from_secs(4))).build().into())
}

/// Prueba el código con el otro y le dice quién sos (tu puerto y tu código, para que te vea él también).
pub fn lan_hello(p: &Peer, me: &str, my_port: u16, my_code: &str) -> Result<String, String> {
    let extra = format!("&name={}&port={my_port}&code={}", pct_encode(me), pct_encode(my_code));
    let mut r = lan_agent().get(&lan_url(p, "/hola", &extra)).call().map_err(|e| match e {
        ureq::Error::StatusCode(403) => crate::i18n::tr("Código incorrecto").to_string(),
        ureq::Error::StatusCode(429) => crate::i18n::tr("Demasiados intentos, esperá un minuto").to_string(),
        e => e.to_string(),
    })?;
    let v: serde_json::Value = r.body_mut().read_json().map_err(|e| e.to_string())?;
    Ok(v.get("name").and_then(|x| x.as_str()).unwrap_or("Panel").to_string())
}

pub fn lan_list(p: &Peer) -> Result<Vec<FileEntry>, String> {
    let mut r = lan_agent().get(&lan_url(p, "/lista", "")).call().map_err(|e| e.to_string())?;
    r.body_mut().with_config().limit(64 << 20).read_json().map_err(|e| e.to_string())
}

/// Baja un archivo a `dest` (primero a un .parcial, así no queda uno cortado). `done` va contando bytes.
pub fn lan_get(p: &Peer, rel: &str, dest: &Path, done: &AtomicU64) -> Result<(), String> {
    let tmp = dest.with_extension("parcial");
    let r = lan_get_to(p, rel, &tmp, done).and_then(|_| {
        // en Android, si Panel se reinstaló, los archivos de antes siguen ahí pero ya no lo deja verlos ni
        // reemplazarlos: el nuevo va al lado, con " (2)"
        std::fs::rename(&tmp, dest).or_else(|_| std::fs::rename(&tmp, second_name(dest))).map_err(|e| e.to_string())
    });
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}

/// "Serie 01.cbz" → "Serie 01 (2).cbz"
fn second_name(p: &Path) -> PathBuf {
    let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    p.with_file_name(format!("{} (2){ext}", p.file_stem().unwrap_or_default().to_string_lossy()))
}

fn lan_get_to(p: &Peer, rel: &str, tmp: &Path, done: &AtomicU64) -> Result<(), String> {
    let r = lan_agent().get(&lan_url(p, "/archivo", &format!("&f={}", pct_encode(rel)))).call().map_err(|e| e.to_string())?;
    if let Some(d) = tmp.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let size = r.headers().get("content-length").and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok());
    let mut got = 0u64;
    let mut out = std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(tmp).map_err(|e| e.to_string())?);
    let mut rd = r.into_body().into_reader();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = rd.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        got += n as u64;
        done.fetch_add(n as u64, Ordering::Relaxed);
    }
    // se cortó por la mitad (se desenchufó el cable, se fue el wifi): no se da por bueno
    if size.is_some_and(|s| s != got) {
        return Err(crate::i18n::tr("se cortó la conexión").to_string());
    }
    out.flush().map_err(|e| e.to_string())
}

/// Dirección para el QR: abre Panel en el celu ya con la PC y el código.
pub fn pair_link(addr: &str, code: &str, name: &str) -> String {
    format!("panel://vincular?h={}&k={code}&n={}", pct_encode(addr), pct_encode(name))
}

pub fn parse_link(s: &str) -> Option<Peer> {
    let q = s.trim().strip_prefix("panel://vincular?")?;
    let addr = query(q, "h");
    (!addr.is_empty()).then(|| Peer { name: query(q, "n"), addr, code: query(q, "k") })
}

pub fn peer_addr_ok(a: &str) -> bool {
    a.parse::<SocketAddr>().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(last: u64, ch: usize) -> SSeries {
        SSeries { title: "X".into(), url: "u".into(), chapter: ch, last_read: last, added: 10, ..Default::default() }
    }

    #[test]
    fn gana_lo_ultimo_leido_y_se_respeta_lo_borrado() {
        let mut a = Doc::default();
        let mut b = Doc::default();
        a.series.insert("u".into(), s(100, 3));
        b.series.insert("u".into(), s(200, 7));
        b.series.insert("v".into(), s(50, 1));
        a.removed.insert("v".into(), 60);
        a.repos = vec!["r1".into()];
        a.repos_t = 5;
        b.repos = vec!["r2".into()];
        b.repos_t = 9;
        let m = merge(&a, &b);
        assert_eq!(m.series["u"].chapter, 7);
        assert!(!m.series.contains_key("v"));
        assert_eq!(m.repos, vec!["r2".to_string()]);
        // juntar dos veces da lo mismo
        assert_eq!(merge(&m, &b), merge(&b, &m));
        // si se volvió a leer después de borrarla, vuelve
        b.series.insert("v".into(), s(70, 2));
        assert!(merge(&a, &b).series.contains_key("v"));
    }

    #[test]
    fn por_el_cable_no_pide_codigo_y_cuenta_como_va() {
        let dir = std::env::temp_dir().join(format!("panel-cable-test-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Serie")).unwrap();
        std::fs::write(dir.join("Serie").join("1.cbr"), b"hola").unwrap();
        let (host, port) = serve_cable("PC", vec![dir.clone()]).unwrap();
        let peer = Peer { addr: format!("127.0.0.1:{port}"), ..Default::default() };
        let info = CableInfo { state: CableState::Copying, total: 3, got: 1, bytes: 100, left: 25, ..Default::default() };
        assert_eq!(cable_ping(&peer, &info).as_deref(), Some("PC"));
        assert_eq!(host.phone.lock().unwrap().as_ref().unwrap().1, info);
        assert!((info.frac() - 0.75).abs() < 0.001);
        assert_eq!(lan_list(&peer).unwrap()[0].key(), "Serie/1.cbr|4");
        // sin cable no contesta nadie
        assert!(cable_ping(&Peer { addr: "127.0.0.1:1".into(), ..Default::default() }, &info).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn un_archivo_cortado_no_se_da_por_bueno() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            let (mut c, _) = l.accept().unwrap();
            let _ = c.read(&mut [0u8; 1024]);
            let _ = c.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1000\r\nConnection: close\r\n\r\nmedio");
        });
        let dest = std::env::temp_dir().join(format!("panel-corte-{}.cbz", std::process::id()));
        assert!(lan_get(&Peer { addr, ..Default::default() }, "0/x", &dest, &AtomicU64::new(0)).is_err());
        assert!(!dest.exists());
    }

    #[test]
    fn link_y_archivos_por_wifi() {
        let p = parse_link(&pair_link("192.168.0.5:47800", "4821", "PC de Loy")).unwrap();
        assert_eq!(p, Peer { name: "PC de Loy".into(), addr: "192.168.0.5:47800".into(), code: "4821".into() });
        let dir = std::env::temp_dir().join(format!("panel-sync-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Ciudad de Papel")).unwrap();
        std::fs::write(dir.join("Ciudad de Papel").join("Tomo 1.cbz"), b"hola manga").unwrap();
        std::fs::write(dir.join("nota.txt"), b"no").unwrap();
        let host = Host::new("Prueba", vec![dir.clone()]);
        let port = serve(host.clone()).unwrap();
        let peer = Peer { name: String::new(), addr: format!("127.0.0.1:{port}"), code: host.code() };
        let bad = Peer { code: "nope".into(), ..peer.clone() };
        assert!(lan_hello(&bad, "yo", 1, "x").is_err());
        assert_eq!(lan_hello(&peer, "Celu", 47801, "1234").unwrap(), "Prueba");
        assert_eq!(host.hello.lock().unwrap().as_ref().unwrap().name, "Celu");
        let list = lan_list(&peer).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].series, "Ciudad de Papel");
        let done = AtomicU64::new(0);
        let dest = dir.join("bajado").join("Tomo 1.cbz");
        lan_get(&peer, &list[0].rel, &dest, &done).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"hola manga");
        // una ruta que no está en la lista no se sirve
        // el nombre está ocupado por algo que no se puede reemplazar: va al lado y se reconoce igual
        let busy = dir.join("celu");
        std::fs::create_dir_all(busy.join(&list[0].name).join("algo")).unwrap();
        lan_get(&peer, &list[0].rel, &busy.join(&list[0].name), &done).unwrap();
        assert!(have_file(&[busy.clone()], &list[0]));
        assert!(!busy.join(&list[0].name).with_extension("parcial").exists());
        assert!(lan_get(&peer, "0/../../etc/passwd", &dir.join("x"), &done).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
