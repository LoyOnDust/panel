//! Red: HTTP con pausa entre pedidos a WeebCentral, lectura de WeebCentral y AniList.
use crate::i18n::{self, tf};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36";

pub(crate) fn agent() -> &'static ureq::Agent {
    static A: OnceLock<ureq::Agent> = OnceLock::new();
    A.get_or_init(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
        ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(30)))
            .user_agent(UA)
            .build()
            .into()
    })
}

/// Quién pasa primero cuando un sitio hace esperar: lo de fondo (revisar capítulos nuevos, bajar para después),
/// lo común, y lo que estás mirando ahora (buscar, abrir una ficha o un capítulo).
pub const LOW: u8 = 0;
pub const NORMAL: u8 = 1;
pub const NOW: u8 = 2;

thread_local! {
    static PRIO: std::cell::Cell<u8> = const { std::cell::Cell::new(NORMAL) };
}

/// La prioridad de los pedidos de este hilo.
pub fn set_prio(p: u8) {
    PRIO.with(|c| c.set(p.min(NOW)));
}

pub fn prio() -> u8 {
    PRIO.with(|c| c.get())
}

/// Lo que se sabe de un sitio: cuándo fue el último pedido y cuántos esperan de cada prioridad.
#[derive(Default)]
struct Site {
    last: Option<Instant>,
    waiting: [u32; 3],
}

/// Cada fuente dice cuánto esperar entre pedidos (por sitio). El turno no se reserva de antes: cada vez que se
/// libera pasa el de más prioridad, así lo que buscás no queda detrás de una fila de revisiones.
fn throttle(url: &str, ms: u64) {
    if ms == 0 {
        return;
    }
    static SITES: OnceLock<Mutex<std::collections::HashMap<String, Site>>> = OnceLock::new();
    let host = url.split("://").nth(1).unwrap_or(url).split('/').next().unwrap_or("").to_string();
    let sites = || SITES.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    let (me, gap) = (prio() as usize, Duration::from_millis(ms));
    sites().entry(host.clone()).or_default().waiting[me] += 1;
    loop {
        let wait = {
            let mut m = sites();
            let site = m.entry(host.clone()).or_default();
            let left = site.last.map(|l| gap.saturating_sub(l.elapsed())).unwrap_or_default();
            if left.is_zero() && site.waiting[me + 1..].iter().all(|n| *n == 0) {
                site.waiting[me] -= 1;
                site.last = Some(Instant::now());
                return;
            }
            left.max(Duration::from_millis(30))
        };
        std::thread::sleep(wait);
    }
}

/// Texto de una dirección cualquiera (con los encabezados de su fuente si es de alguna).
pub fn get_text(url: &str) -> Result<String, String> {
    let spec = crate::sources::for_url(url);
    let h: Vec<(String, String)> = spec.as_ref().map(|s| s.headers.clone().into_iter().collect()).unwrap_or_default();
    get_text_with(url, &h, spec.map(|s| s.delay_ms).unwrap_or(0))
}

pub fn get_text_with(url: &str, headers: &[(String, String)], delay_ms: u64) -> Result<String, String> {
    throttle(url, delay_ms);
    let mut rq = agent().get(url);
    for (k, v) in headers {
        rq = rq.header(k.as_str(), v.as_str());
    }
    rq.call().map_err(|e| e.to_string())?.body_mut().read_to_string().map_err(|e| e.to_string())
}

/// POST sin cuerpo (lo que piden algunos sitios WordPress para dar la lista de capítulos).
pub fn post_text_with(url: &str, headers: &[(String, String)], delay_ms: u64) -> Result<String, String> {
    throttle(url, delay_ms);
    let mut rq = agent().post(url);
    for (k, v) in headers {
        rq = rq.header(k.as_str(), v.as_str());
    }
    rq.header("X-Requested-With", "XMLHttpRequest").send_empty().map_err(|e| e.to_string())?.body_mut().read_to_string().map_err(|e| e.to_string())
}

pub fn get_bytes(url: &str) -> Result<Vec<u8>, String> {
    if let Some(path) = url.strip_prefix("file:") {
        return std::fs::read(path).map_err(|e| e.to_string());
    }
    let mut rq = agent().get(url);
    for (k, v) in crate::sources::headers_for(url) {
        rq = rq.header(k.as_str(), v.as_str());
    }
    rq.call()
        .map_err(|e| e.to_string())?
        .body_mut()
        .with_config()
        .limit(200 * 1024 * 1024)
        .read_to_vec()
        .map_err(|e| e.to_string())
}

/// Como get_bytes pero guarda una copia en disco (portadas): la próxima vez sale al instante.
pub fn get_bytes_cached(url: &str) -> Result<Vec<u8>, String> {
    if url.starts_with("file:") {
        return get_bytes(url);
    }
    let mut h: u64 = 0xcbf29ce484222325;
    for b in url.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    let dir = cache_dir();
    let path = dir.join(format!("{h:016x}.img"));
    if let Ok(b) = std::fs::read(&path) {
        return Ok(b);
    }
    let b = get_bytes(url)?;
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(&path, &b);
    Ok(b)
}

/// Achica una carpeta de caché: si pasa de `max` bytes, borra lo más viejo hasta quedar en el 80%.
/// Se llama al abrir (en un hilo aparte), así la caché de portadas nunca crece para siempre.
pub fn trim_dir(dir: &std::path::Path, max: u64) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut files: Vec<(std::time::SystemTime, u64, std::path::PathBuf)> = rd
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            m.is_file().then(|| (m.modified().unwrap_or(std::time::UNIX_EPOCH), m.len(), e.path()))
        })
        .collect();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    if total <= max {
        return;
    }
    files.sort_by_key(|f| f.0);
    for (_, len, p) in files {
        if total <= max / 10 * 8 {
            break;
        }
        if std::fs::remove_file(&p).is_ok() {
            total = total.saturating_sub(len);
        }
    }
}

/// La carpeta de la caché de imágenes de la compu.
pub fn cache_dir() -> std::path::PathBuf {
    std::env::var_os("APPDATA").map(std::path::PathBuf::from).unwrap_or_else(|| ".".into()).join("Panel").join("cache")
}

// ============================ fuentes ============================
// Lo de cada sitio vive en sources.rs (fuentes instalables); estos nombres quedan por comodidad.

pub type WcItem = crate::sources::Item;
pub type WcChapter = crate::sources::ChapterRef;
pub type WcQuery = crate::sources::Query;

pub fn wc_search(text: &str, sort: &str) -> Result<Vec<WcItem>, String> {
    crate::sources::browse(&WcQuery { text: text.into(), sort: sort.into(), ..Default::default() }, 0)
}

pub fn wc_browse(q: &WcQuery, offset: usize) -> Result<Vec<WcItem>, String> {
    crate::sources::browse(q, offset)
}

pub fn wc_chapters(series_url: &str) -> Result<Vec<WcChapter>, String> {
    crate::sources::chapters(series_url)
}

pub fn wc_pages(chapter_url: &str) -> Result<Vec<String>, String> {
    crate::sources::pages(chapter_url)
}

// ============================== AniList ==============================

const API: &str = "https://graphql.anilist.co";

pub fn gql(token: Option<&str>, query: &str, vars: Value) -> Result<Value, String> {
    let mut req = agent().post(API).header("Accept", "application/json");
    if let Some(t) = token {
        req = req.header("Authorization", &format!("Bearer {t}"));
    }
    let mut resp = req.send_json(json!({ "query": query, "variables": vars })).map_err(|e| e.to_string())?;
    let v: Value = resp.body_mut().read_json().map_err(|e| e.to_string())?;
    if let Some(errs) = v.get("errors").and_then(|e| e.as_array()) {
        if !errs.is_empty() {
            return Err(errs.iter().filter_map(|e| e.get("message").and_then(|m| m.as_str())).collect::<Vec<_>>().join("; "));
        }
    }
    Ok(v["data"].clone())
}

pub fn ani_auth_url(client_id: &str) -> String {
    format!("https://anilist.co/api/v2/oauth/authorize?client_id={client_id}&response_type=token")
}

pub fn open_browser(url: &str) {
    #[cfg(windows)]
    let _ = std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", url]).spawn();
    #[cfg(not(windows))]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
}

/// Espera a que AniList vuelva a http://localhost:8765/callback con el token
/// (viene después del #, así que una página chiquita lo reenvía).
pub fn ani_wait_token() -> Result<String, String> {
    let listener = TcpListener::bind("127.0.0.1:8765").map_err(|e| tf!("no pude abrir el puerto 8765: {e}", "couldn't open port 8765: {e}"))?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(300) {
        match listener.accept() {
            Ok((mut s, _)) => {
                let _ = s.set_nonblocking(false);
                let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
                let mut buf = [0u8; 8192];
                let n = s.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let path = req.split_whitespace().nth(1).unwrap_or("/").to_string();
                let page = |body: &str| format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nConnection: close\r\n\r\n<!doctype html><html><body style=\"font-family:sans-serif;background:#f4f4f4;color:#111;display:flex;align-items:center;justify-content:center;height:100vh;margin:0\">{body}</body></html>");
                if path.starts_with("/token") {
                    let token = path
                        .split(['?', '&'])
                        .find_map(|kv| kv.strip_prefix("access_token="))
                        .map(|t| t.to_string());
                    match token {
                        Some(t) if !t.is_empty() => {
                            let _ = s.write_all(page(i18n::tr("<h1>Listo. Ya podés volver al Panel.</h1>")).as_bytes());
                            return Ok(t);
                        }
                        _ => {
                            let _ = s.write_all(page(i18n::tr("<h1>AniList no devolvió el permiso. Probá de nuevo.</h1>")).as_bytes());
                        }
                    }
                } else {
                    let _ = s.write_all(page(i18n::tr("<p>Conectando…</p><script>location.replace('/token?'+location.hash.substring(1));</script>")).as_bytes());
                }
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(150)),
            Err(e) => return Err(e.to_string()),
        }
    }
    Err(i18n::tr("pasaron 5 minutos sin autorizar").into())
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct AniEntry {
    pub status: String,
    pub score: i64,
    pub progress: i64,
    pub fav: bool,
}

pub fn ani_viewer(token: &str) -> Result<(i64, String), String> {
    let d = gql(Some(token), "query { Viewer { id name } }", json!({}))?;
    Ok((d["Viewer"]["id"].as_i64().unwrap_or(0), d["Viewer"]["name"].as_str().unwrap_or("").to_string()))
}

/// Tu lista de manga de AniList: id → (estado, nota de 0 a 10, progreso, favorito).
pub fn ani_collection(token: &str, user: i64) -> Result<Vec<(i64, AniEntry)>, String> {
    let q = "query($u:Int){ MediaListCollection(userId:$u, type:MANGA){ lists{ entries{ mediaId status score(format:POINT_10) progress media{ isFavourite } } } } }";
    let d = gql(Some(token), q, json!({ "u": user }))?;
    let mut out = vec![];
    for l in d["MediaListCollection"]["lists"].as_array().cloned().unwrap_or_default() {
        for e in l["entries"].as_array().cloned().unwrap_or_default() {
            out.push((
                e["mediaId"].as_i64().unwrap_or(0),
                AniEntry {
                    status: e["status"].as_str().unwrap_or("").to_string(),
                    score: e["score"].as_f64().unwrap_or(0.0).round() as i64,
                    progress: e["progress"].as_i64().unwrap_or(0),
                    fav: e["media"]["isFavourite"].as_bool().unwrap_or(false),
                },
            ));
        }
    }
    Ok(out)
}

/// Ficha de un manga (sinopsis y datos) para el panel lateral.
#[derive(Clone, Debug, Default)]
pub struct Details {
    pub title: String,
    pub synopsis: String,
    pub genres: Vec<String>,
    pub chapters: Option<i64>,
    pub status: String,
    pub year: Option<i64>,
    pub score: Option<i64>,
    pub kind: String,
    /// Si vino de AniList, el id (sirve para vincular).
    pub ani_id: Option<i64>,
}

fn strip_html(s: &str) -> String {
    let s = s.replace("<br>", "\n").replace("<br/>", "\n").replace("<br />", "\n");
    let mut out = String::new();
    let mut tag = false;
    for c in s.chars() {
        match c {
            '<' => tag = true,
            '>' => tag = false,
            _ if !tag => out.push(c),
            _ => {}
        }
    }
    let out = out.replace("&quot;", "\"").replace("&amp;", "&").replace("&#039;", "'").replace("&lt;", "<").replace("&gt;", ">");
    let mut lines: Vec<&str> = out.lines().map(|l| l.trim()).collect();
    lines.dedup_by(|a, b| a.is_empty() && b.is_empty());
    lines.join("\n").trim().to_string()
}

pub fn estado_es(s: &str) -> String {
    match s {
        "RELEASING" | "Ongoing" => i18n::tr("en emisión"),
        "FINISHED" | "Complete" => "terminado",
        "HIATUS" | "Hiatus" => i18n::tr("en pausa"),
        "CANCELLED" | "Canceled" => "cancelado",
        "NOT_YET_RELEASED" => i18n::tr("por salir"),
        _ => "",
    }
    .to_string()
}

pub fn ani_details(id: i64) -> Result<Details, String> {
    let q = "query($id:Int){ Media(id:$id, type:MANGA){ id title{ romaji english } description(asHtml:false) genres chapters status averageScore startDate{ year } countryOfOrigin } }";
    let d = gql(None, q, json!({ "id": id }))?;
    let m = &d["Media"];
    let kind = match m["countryOfOrigin"].as_str().unwrap_or("") {
        "KR" => "Manhwa",
        "CN" | "TW" => "Manhua",
        _ => "Manga",
    };
    Ok(Details {
        title: m["title"]["english"].as_str().or(m["title"]["romaji"].as_str()).unwrap_or("").to_string(),
        synopsis: strip_html(m["description"].as_str().unwrap_or("")),
        genres: m["genres"].as_array().cloned().unwrap_or_default().iter().filter_map(|g| g.as_str().map(String::from)).collect(),
        chapters: m["chapters"].as_i64(),
        status: estado_es(m["status"].as_str().unwrap_or("")),
        year: m["startDate"]["year"].as_i64(),
        score: m["averageScore"].as_i64(),
        kind: kind.into(),
        ani_id: Some(id),
    })
}

pub fn wc_details(series_url: &str) -> Result<Details, String> {
    crate::sources::details(series_url)
}

/// Busca la mejor fuente de ficha: AniList si hay id, si no WeebCentral, si no AniList por título.
pub fn details_for(ani: Option<i64>, url: Option<&str>, title: &str) -> Result<Details, String> {
    if let Some(id) = ani {
        if let Ok(d) = ani_details(id) {
            return Ok(d);
        }
    }
    if let Some(u) = url {
        if let Ok(d) = wc_details(u) {
            if d.synopsis.is_empty() {
                if let Some(id) = d.ani_id {
                    if let Ok(a) = ani_details(id) {
                        return Ok(a);
                    }
                }
            }
            return Ok(d);
        }
    }
    match ani_search(title)? {
        Some(id) => ani_details(id),
        None => Err(i18n::tr("no encontré la ficha de este manga").into()),
    }
}

/// Portada grande y banner de una obra en AniList (mucho mejor calidad que la miniatura de WeebCentral).
pub fn ani_art(id: i64) -> Result<(Option<String>, Option<String>), String> {
    let d = gql(None, "query($id:Int){ Media(id:$id){ coverImage{ extraLarge } bannerImage } }", json!({ "id": id }))?;
    let m = &d["Media"];
    Ok((m["coverImage"]["extraLarge"].as_str().map(String::from), m["bannerImage"].as_str().map(String::from)))
}

/// Géneros de varias obras de AniList de una sola vez (hasta 50 por pedido).
pub fn ani_genres(ids: &[i64]) -> Result<Vec<(i64, Vec<String>)>, String> {
    let d = gql(None, "query($ids:[Int]){ Page(perPage:50){ media(id_in:$ids, type:MANGA){ id genres } } }", json!({ "ids": ids }))?;
    Ok(d["Page"]["media"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|m| (m["id"].as_i64().unwrap_or(0), m["genres"].as_array().cloned().unwrap_or_default().iter().filter_map(|g| g.as_str().map(String::from)).collect()))
        .collect())
}

/// El manga de AniList con ese mismo nombre (en cualquiera de sus títulos). Si no hay uno igual, nada:
/// antes se tomaba el primer resultado parecido y una obra que no está en AniList (MANGA Plus Creators,
/// WEBTOON CANVAS…) podía marcar progreso en otro manga.
pub fn ani_search(title: &str) -> Result<Option<i64>, String> {
    let d = gql(None, "query($q:String){ Page(perPage:8){ media(search:$q, type:MANGA){ id title{ romaji english native } synonyms } } }", json!({ "q": title }))?;
    let n = |s: &str| s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let want = n(title);
    if want.is_empty() {
        return Ok(None);
    }
    Ok(d["Page"]["media"].as_array().and_then(|v| {
        v.iter()
            .find(|m| {
                let t = &m["title"];
                ["romaji", "english", "native"].iter().filter_map(|k| t[*k].as_str()).chain(m["synonyms"].as_array().into_iter().flatten().filter_map(|x| x.as_str())).any(|x| n(x) == want)
            })
            .and_then(|m| m["id"].as_i64())
    }))
}

pub fn ani_save(token: &str, media: i64, status: Option<&str>, progress: Option<i64>, score10: Option<i64>) -> Result<(), String> {
    let q = "mutation($m:Int,$s:MediaListStatus,$p:Int,$r:Int){ SaveMediaListEntry(mediaId:$m, status:$s, progress:$p, scoreRaw:$r){ id } }";
    let mut v = json!({ "m": media });
    if let Some(s) = status {
        v["s"] = json!(s);
    }
    if let Some(p) = progress {
        v["p"] = json!(p);
    }
    if let Some(sc) = score10 {
        v["r"] = json!(sc * 10);
    }
    gql(Some(token), q, v).map(|_| ())
}

pub fn ani_toggle_fav(token: &str, media: i64) -> Result<(), String> {
    gql(Some(token), "mutation($m:Int){ ToggleFavourite(mangaId:$m){ manga{ pageInfo{ total } } } }", json!({ "m": media })).map(|_| ())
}

#[derive(Clone, Debug)]
pub struct Trend {
    pub title: String,
    pub cover: String,
    pub score: i64,
    /// Dirección en WeebCentral (vacía si vino de AniList).
    pub url: String,
}

/// Populares: lo más leído de tu fuente principal (se puede leer directo); si no hay o no responde, AniList.
pub fn popular() -> Result<(Vec<Trend>, String), String> {
    // lo más leído de todas tus fuentes, mezclado
    let specs = crate::sources::installed();
    if !specs.is_empty() {
        if let Ok(v) = crate::sources::from_all(|s| Some(crate::sources::browse_with(s, &WcQuery::default(), 0))) {
            let from = if specs.len() == 1 { tf!("{} · los más leídos", "{} · most read", specs[0].name) } else { i18n::tr("tus fuentes · los más leídos").to_string() };
            return Ok((v.into_iter().map(|i| Trend { title: i.title, cover: i.cover, score: 0, url: i.url }).collect(), from));
        }
    }
    ani_trending().map(|v| (v, i18n::tr("AniList · esta semana").to_string()))
}

pub fn ani_trending() -> Result<Vec<Trend>, String> {
    let q = "query{ Page(perPage:20){ media(type:MANGA, sort:TRENDING_DESC){ title{ romaji english } coverImage{ large } averageScore } } }";
    let d = gql(None, q, json!({}))?;
    Ok(d["Page"]["media"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|m| Trend {
            title: m["title"]["english"].as_str().or(m["title"]["romaji"].as_str()).unwrap_or("").to_string(),
            cover: m["coverImage"]["large"].as_str().unwrap_or("").to_string(),
            score: m["averageScore"].as_i64().unwrap_or(0),
            url: String::new(),
        })
        .collect())
}

// ======================= Importar / unir con AniList =======================

pub fn wc_anilist_id(series_url: &str) -> Result<Option<i64>, String> {
    crate::sources::anilist_id(series_url)
}

#[derive(Clone, Debug)]
pub struct ImportItem {
    pub id: i64,
    pub titles: Vec<String>,
    pub entry: AniEntry,
}

/// Tu lista de AniList con los nombres de cada manga (para buscarlos en WeebCentral).
pub fn ani_collection_titles(token: &str, user: i64) -> Result<Vec<ImportItem>, String> {
    let q = "query($u:Int){ MediaListCollection(userId:$u, type:MANGA){ lists{ entries{ mediaId status score(format:POINT_10) progress media{ isFavourite title{ english romaji } synonyms } } } } }";
    let d = gql(Some(token), q, json!({ "u": user }))?;
    let mut out = vec![];
    for l in d["MediaListCollection"]["lists"].as_array().cloned().unwrap_or_default() {
        for e in l["entries"].as_array().cloned().unwrap_or_default() {
            let m = &e["media"];
            let mut titles: Vec<String> = [m["title"]["english"].as_str(), m["title"]["romaji"].as_str()].into_iter().flatten().map(|s| s.to_string()).collect();
            for syn in m["synonyms"].as_array().cloned().unwrap_or_default().iter().take(2) {
                if let Some(s) = syn.as_str() {
                    if s.is_ascii() {
                        titles.push(s.to_string());
                    }
                }
            }
            titles.dedup();
            out.push(ImportItem {
                id: e["mediaId"].as_i64().unwrap_or(0),
                titles,
                entry: AniEntry {
                    status: e["status"].as_str().unwrap_or("").to_string(),
                    score: e["score"].as_f64().unwrap_or(0.0).round() as i64,
                    progress: e["progress"].as_i64().unwrap_or(0),
                    fav: m["isFavourite"].as_bool().unwrap_or(false),
                },
            });
        }
    }
    Ok(out)
}

fn norm(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Busca un manga de AniList en WeebCentral. Primero confirma con el enlace de AniList
/// de la página; si no lo tiene, acepta un nombre idéntico.
pub fn wc_find_for(item: &ImportItem) -> Option<WcItem> {
    for t in item.titles.iter().take(2) {
        let Ok(res) = wc_search(t, "Best Match") else { continue };
        for r in res.iter().take(2) {
            if let Ok(Some(id)) = wc_anilist_id(&r.url) {
                if id == item.id {
                    return Some(r.clone());
                }
            }
        }
        if let Some(r) = res.iter().find(|r| item.titles.iter().any(|t| norm(t) == norm(&r.title))) {
            return Some(r.clone());
        }
    }
    None
}

/// Saca las series de una página guardada con Ctrl+S (tu lista, tus suscripciones…) de cualquier fuente.
pub fn wc_series_from_saved_page(html: &str) -> Vec<WcItem> {
    crate::sources::series_from_saved_page(html)
}

#[cfg(test)]
mod tests {
    #[test]
    fn strip() {
        assert_eq!(super::strip_html("Hola<br><br>mundo &amp; <i>todo</i>"), "Hola\n\nmundo & todo");
    }
}

#[cfg(test)]
mod prio_tests {
    use super::*;

    #[test]
    fn lo_que_buscas_no_espera_detras_de_las_revisiones() {
        // 12 revisiones de fondo en un sitio que pide 150 ms entre pedidos (casi 2 s de fila)
        let url = "https://sitio-de-prueba/serie";
        let ask = |p: u8| {
            std::thread::spawn(move || {
                set_prio(p);
                throttle(url, 150);
                Instant::now()
            })
        };
        let low: Vec<_> = (0..12).map(|_| ask(LOW)).collect();
        std::thread::sleep(Duration::from_millis(200));
        let t = Instant::now();
        let mine = ask(NOW).join().unwrap();
        assert!(mine - t < Duration::from_millis(400), "esperó {:?}", mine - t);
        // las demás salen igual, y el sitio nunca recibe dos pedidos pegados
        let mut all: Vec<Instant> = low.into_iter().map(|h| h.join().unwrap()).chain([mine]).collect();
        all.sort();
        assert!(*all.last().unwrap() > mine);
        assert!(all.windows(2).all(|w| w[1] - w[0] >= Duration::from_millis(100)));
    }
}