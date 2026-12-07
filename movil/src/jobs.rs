//! Todo lo que tarda (internet, imágenes) va en hilos aparte; la pantalla nunca espera.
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
    Msg(String),
}

pub struct Jobs {
    /// Dos colas: las imágenes (muchas, chiquitas) no frenan a lo demás.
    img_tx: Sender<Job>,
    net_tx: Sender<Job>,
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
        Job::Pages { token, url } => Done::Pages { token, result: sources::pages(&url) },
        Job::Details { url, title } => {
            let ani = sources::anilist_id(&url).ok().flatten();
            Done::Details { result: net::details_for(ani, Some(&url), &title), url }
        }
        Job::RepoFetch { loc } => Done::Repo { result: sources::fetch_repo(&loc), loc },
        Job::Install { loc, entry } => Done::Installed(sources::install(&loc, &entry)),
        Job::AniToken { token } => Done::AniLogin(net::ani_viewer(&token).map(|(_, name)| (token, name)).map_err(|_| "ese código no anduvo: copialo entero y probá de nuevo".to_string())),
        Job::AniSave { token, title, ani, url, progress } => {
            // primero averigua qué manga es en AniList (por el enlace de la fuente o por el título)
            let id = ani.or_else(|| sources::anilist_id(&url).ok().flatten()).or_else(|| net::ani_search(&title).ok().flatten());
            match id {
                Some(id) => match net::ani_save(&token, id, Some("CURRENT"), Some(progress), None) {
                    Ok(()) => Done::AniLinked { url, id: Some(id) },
                    Err(e) => Done::Msg(format!("AniList: {e}")),
                },
                None => Done::AniLinked { url, id: None },
            }
        }
    }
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
            let _ = done.send(run(job));
            ctx.request_repaint();
        });
    }
    tx
}

impl Jobs {
    pub fn new(ctx: &egui::Context) -> Self {
        let (dtx, rx) = channel();
        Jobs { img_tx: pool(4, ctx, dtx.clone()), net_tx: pool(3, ctx, dtx), rx }
    }

    pub fn send(&self, j: Job) {
        let _ = match j {
            Job::Img { .. } => self.img_tx.send(j),
            _ => self.net_tx.send(j),
        };
    }
}
