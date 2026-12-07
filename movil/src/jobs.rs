//! Todo lo que tarda (internet, imágenes) va en hilos aparte; la pantalla nunca espera.
use crate::i18n::{self, tf};
use crate::net;
use crate::sources::{self, ChapterRef, Item, Query};
use eframe::egui;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

pub enum Job {
    /// Imagen (portada o página), achicada a `max_w` de ancho.
    Img { key: String, url: String, max_w: u32 },
    Browse { token: u64, q: Query, offset: usize },
    Popular,
    Chapters { url: String },
    Pages { token: u64, url: String },
    Details { url: String, title: String },
    RepoFetch { loc: String },
    Install { loc: String, entry: sources::RepoEntry },
    /// Conectar AniList con el código que AniList te muestra (se copia y se pega en Panel).
    AniToken { token: String },
    AniSave { token: String, title: String, ani: Option<i64>, url: String, progress: i64 },
    /// Trae tu lista de AniList (lo que estás leyendo) y la busca en tu fuente principal.
    AniImport { token: String, have: Vec<i64> },
    /// Las filas extra del inicio (RECIÉN SALIDOS, NUEVOS…).
    Row { token: u64, sort: String },
    /// Recorre tus carpetas del teléfono.
    LocalScan { dirs: Vec<String> },
    /// Cambia estado, progreso o nota en AniList (si hace falta, primero averigua qué manga es).
    AniSet { token: String, url: String, title: String, ani: Option<i64>, status: Option<String>, progress: Option<i64>, score: Option<i64> },
    /// Géneros de AniList de tus mangas.
    AniGenres { ids: Vec<i64> },
    /// "Para vos": lo más leído de tu fuente con tus géneros favoritos.
    ParaVos { token: u64, genres: Vec<String> },
}

pub enum Done {
    Img { key: String, img: Result<egui::ColorImage, String> },
    Browse { token: u64, offset: usize, result: Result<Vec<Item>, String> },
    Popular(Result<(Vec<net::Trend>, String), String>),
    Chapters { url: String, result: Result<Vec<ChapterRef>, String> },
    Pages { token: u64, result: Result<Vec<String>, String> },
    Details { url: String, result: Result<net::Details, String> },
    Repo { loc: String, result: Result<sources::Repo, String> },
    Installed(Result<sources::Spec, String>),
    AniLogin(Result<(String, String), String>),
    AniLinked { url: String, id: Option<i64> },
    /// Un manga de tu AniList encontrado en la fuente.
    AniFound { item: Item, chapters: Vec<ChapterRef>, ani: i64, progress: i64, current: bool },
    /// Terminó la importación: cuántos agregó, cuáles no encontró y tu lista entera.
    AniImportEnd { added: usize, missing: Vec<String>, list: Vec<(i64, crate::store::AniState)> },
    AniGenres(Vec<(i64, Vec<String>)>),
    AniImportStep { done: usize, total: usize, title: String },
    Row { token: u64, result: Result<Vec<Item>, String> },
    LocalScan(Vec<crate::local::Found>, Vec<String>),
    Msg(String),
}

pub struct Jobs {
    /// Colas aparte para que lo que se hace de fondo (revisar capítulos, traer la lista de AniList,
    /// las filas del inicio) nunca frene lo que estás esperando con el dedo: las hojas del lector,
    /// la ficha y los toques de AniList tienen su propio carril.
    img_tx: Sender<Job>,
    page_tx: Sender<Job>,
    net_tx: Sender<Job>,
    now_tx: Sender<Job>,
    pub rx: Receiver<Done>,
}

fn decode(bytes: &[u8], max_w: u32) -> Result<egui::ColorImage, String> {
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let img = if img.width() > max_w { img.resize(max_w, u32::MAX, image::imageops::FilterType::Triangle) } else { img };
    let rgba = img.to_rgba8();
    Ok(egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw()))
}

/// Caché de imágenes en disco (las portadas no se vuelven a bajar cada vez).
fn cache_path(url: &str) -> std::path::PathBuf {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in url.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    crate::store::data_dir().join("cache").join(format!("{h:016x}"))
}

fn fetch_img(url: &str, cache: bool) -> Result<Vec<u8>, String> {
    // tus archivos: se leen directo (no hace falta guardarlos de nuevo)
    if crate::local::is_local(url) {
        return crate::local::read(url);
    }
    let p = cache_path(url);
    if cache {
        if let Ok(b) = std::fs::read(&p) {
            return Ok(b);
        }
    }
    let b = net::get_bytes(url)?;
    if cache {
        let _ = std::fs::create_dir_all(p.parent().unwrap());
        let _ = std::fs::write(&p, &b);
    }
    Ok(b)
}

fn run(job: Job) -> Done {
    match job {
        Job::Img { key, url, max_w } => {
            // las portadas se guardan; las páginas no (ocupan mucho)
            let cache = !key.starts_with("pg:");
            Done::Img { img: fetch_img(&url, cache).and_then(|b| decode(&b, max_w)), key }
        }
        Job::Browse { token, q, offset } => Done::Browse { token, offset, result: sources::browse(&q, offset) },
        Job::Popular => Done::Popular(net::popular()),
        Job::Chapters { url } => Done::Chapters { result: sources::chapters(&url), url },
        Job::Pages { token, url } => {
            // bajado para leer sin internet: se lee del teléfono
            let result = match crate::offline::local(&url) {
                Some(p) => crate::local::pages(&format!("local:{}", p.to_string_lossy())),
                None if crate::local::is_local(&url) => crate::local::pages(&url),
                None => sources::pages(&url),
            };
            Done::Pages { token, result }
        }
        Job::LocalScan { dirs } => {
            let (f, ok) = crate::local::scan(&dirs);
            Done::LocalScan(f, ok)
        }
        Job::Details { url, title } => {
            let ani = sources::anilist_id(&url).ok().flatten();
            Done::Details { result: net::details_for(ani, Some(&url), &title), url }
        }
        Job::RepoFetch { loc } => Done::Repo { result: sources::fetch_repo(&loc), loc },
        Job::Install { loc, entry } => Done::Installed(sources::install(&loc, &entry)),
        Job::AniToken { token } => Done::AniLogin(net::ani_viewer(&token).map(|(_, name)| (token, name)).map_err(|_| i18n::tr("ese código no anduvo: copialo entero y probá de nuevo").to_string())),
        Job::Row { token, sort } => Done::Row { token, result: sources::browse(&Query { sort, ..Default::default() }, 0) },
        Job::AniImport { .. } => unreachable!("se maneja aparte"),
        Job::AniSet { token, url, title, ani, status, progress, score } => {
            let id = ani.or_else(|| sources::anilist_id(&url).ok().flatten()).or_else(|| net::ani_search(&title).ok().flatten());
            match id {
                Some(id) => match net::ani_save(&token, id, status.as_deref(), progress, score) {
                    Ok(()) => Done::AniLinked { url, id: Some(id) },
                    Err(e) => Done::Msg(tf!("AniList: {e}", "AniList: {e}")),
                },
                None => Done::Msg(tf!("AniList: no encontré «{title}»", "AniList: couldn't find «{title}»")),
            }
        }
        Job::AniGenres { ids } => Done::AniGenres(ids.chunks(50).filter_map(|c| net::ani_genres(c).ok()).flatten().collect()),
        Job::ParaVos { token, genres } => {
            // los géneros de AniList se buscan por nombre o por valor entre los de la fuente
            let spec = sources::main();
            let mut known = spec.as_ref().map(|s| sources::group_options(s, "tags")).unwrap_or_default();
            if known.is_empty() {
                // los géneros de algunas fuentes se piden al sitio la primera vez que se busca
                let _ = sources::browse(&Query::default(), 0);
                known = spec.as_ref().map(|s| sources::group_options(s, "tags")).unwrap_or_default();
            }
            let include: Vec<String> = genres.iter().filter_map(|t| known.iter().find(|(n, v)| n.eq_ignore_ascii_case(t) || v.eq_ignore_ascii_case(t) || (t == "Sci-Fi" && n.eq_ignore_ascii_case("sci-fi"))).map(|(_, v)| v.clone())).collect();
            if include.is_empty() {
                Done::Row { token, result: Err(i18n::tr("todavía no hay géneros para elegir").into()) }
            } else {
                Done::Row { token, result: sources::browse(&Query { include, ..Default::default() }, 0) }
            }
        }
        Job::AniSave { token, title, ani, url, progress } => {
            // primero averigua qué manga es en AniList (por el enlace de la fuente o por el título)
            let id = ani.or_else(|| sources::anilist_id(&url).ok().flatten()).or_else(|| net::ani_search(&title).ok().flatten());
            match id {
                Some(id) => match net::ani_save(&token, id, Some("CURRENT"), Some(progress), None) {
                    Ok(()) => Done::AniLinked { url, id: Some(id) },
                    Err(e) => Done::Msg(tf!("AniList: {e}", "AniList: {e}")),
                },
                None => Done::AniLinked { url, id: None },
            }
        }
    }
}

fn norm(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Busca un manga de AniList en la fuente principal: primero por el enlace a AniList de la ficha,
/// si no, por un nombre idéntico.
fn find_in_source(it: &net::ImportItem) -> Option<Item> {
    let sort = sources::main().map(|s| s.filters.search_sort).unwrap_or_default();
    for t in it.titles.iter().take(2) {
        let Ok(res) = sources::browse(&Query { text: t.clone(), sort: sort.clone(), ..Default::default() }, 0) else { continue };
        for r in res.iter().take(2) {
            if sources::anilist_id(&r.url).ok().flatten() == Some(it.id) {
                return Some(r.clone());
            }
        }
        if let Some(r) = res.iter().find(|r| it.titles.iter().any(|t| norm(t) == norm(&r.title))) {
            return Some(r.clone());
        }
    }
    None
}

/// Lo que estás leyendo en AniList, buscado en tu fuente (de a uno, avisando cómo va).
fn ani_import(token: &str, have: &[i64], done: &Sender<Done>, ctx: &egui::Context) {
    let send = |d: Done| {
        let _ = done.send(d);
        ctx.request_repaint();
    };
    let list = net::ani_viewer(token).and_then(|(uid, _)| net::ani_collection_titles(token, uid));
    let list = match list {
        Ok(l) => l,
        Err(e) => {
            send(Done::Msg(tf!("AniList: {e}", "AniList: {e}")));
            return;
        }
    };
    // el progreso de todo lo que ya tenés (para ponerte al día)
    let all: Vec<(i64, crate::store::AniState)> = list.iter().map(|i| (i.id, crate::store::AniState { status: i.entry.status.clone(), score: i.entry.score, progress: i.entry.progress })).collect();
    // como en la compu: lo que leés, releés, tenés en pausa o planeado (lo terminado o abandonado no)
    let todo: Vec<&net::ImportItem> = list.iter().filter(|i| matches!(i.entry.status.as_str(), "CURRENT" | "REPEATING" | "PAUSED" | "PLANNING") && !have.contains(&i.id)).collect();
    let total = todo.len();
    let (mut added, mut missing) = (0, vec![]);
    if sources::main().is_some() {
        for (k, it) in todo.iter().enumerate() {
            let title = it.titles.first().cloned().unwrap_or_default();
            send(Done::AniImportStep { done: k, total, title: title.clone() });
            match find_in_source(it).map(|r| (sources::chapters(&r.url), r)) {
                Some((Ok(ch), r)) => {
                    added += 1;
                    send(Done::AniFound { item: r, chapters: ch, ani: it.id, progress: it.entry.progress, current: matches!(it.entry.status.as_str(), "CURRENT" | "REPEATING") });
                }
                _ => missing.push(title),
            }
        }
    }
    send(Done::AniImportEnd { added, missing, list: all });
}

fn pool(n: usize, ctx: &egui::Context, done: Sender<Done>) -> Sender<Job> {
    let (tx, rx) = channel::<Job>();
    let rx = Arc::new(Mutex::new(rx));
    for _ in 0..n {
        let rx = rx.clone();
        let done = done.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || loop {
            let job = match rx.lock().unwrap_or_else(|e| e.into_inner()).recv() {
                Ok(j) => j,
                Err(_) => return,
            };
            if let Job::AniImport { token, have } = job {
                ani_import(&token, &have, &done, &ctx);
                continue;
            }
            let _ = done.send(run(job));
            ctx.request_repaint();
        });
    }
    tx
}

impl Jobs {
    pub fn new(ctx: &egui::Context) -> Self {
        let (dtx, rx) = channel();
        Jobs { img_tx: pool(4, ctx, dtx.clone()), page_tx: pool(3, ctx, dtx.clone()), net_tx: pool(3, ctx, dtx.clone()), now_tx: pool(2, ctx, dtx), rx }
    }

    pub fn send(&self, j: Job) {
        let _ = match j {
            Job::Img { ref key, .. } if key.starts_with("pg:") => self.page_tx.send(j),
            Job::Img { .. } => self.img_tx.send(j),
            Job::Pages { .. } | Job::Details { .. } | Job::AniToken { .. } | Job::AniSet { .. } => self.now_tx.send(j),
            _ => self.net_tx.send(j),
        };
    }
}
