//! Todo lo que tarda (internet, imágenes) va en hilos aparte; la pantalla nunca espera.
use crate::i18n::{self, tf};
use crate::net;
use crate::sources::{self, ChapterRef, Item, Query};
use eframe::egui;
use std::sync::atomic::{AtomicU32, Ordering};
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
    /// Una fila del inicio por nombre ("RECIÉN SALIDOS"): se pide a cada fuente que la tenga y se mezcla.
    Row { token: u64, name: String },
    /// Recorre tus carpetas del teléfono.
    LocalScan { dirs: Vec<String> },
    /// Mira qué hay en una carpeta (de fondo: con miles de archivos tarda y trababa la pantalla).
    Folder { dir: std::path::PathBuf },
    /// Cambia estado, progreso o nota en AniList (si hace falta, primero averigua qué manga es).
    AniSet { token: String, url: String, title: String, ani: Option<i64>, status: Option<String>, progress: Option<i64>, score: Option<i64> },
    /// Géneros de AniList de tus mangas.
    AniGenres { ids: Vec<i64> },
    /// "Para vos": lo más leído de tu fuente con tus géneros favoritos.
    ParaVos { token: u64, genres: Vec<String> },
}

pub enum Done {
    /// Imagen lista. Si es una tira muy larga, `strips` son sus pedazos en buena calidad (de arriba abajo)
    /// e `img` la versión chica entera.
    Img { key: String, img: Result<egui::ColorImage, String>, strips: Vec<egui::ColorImage>, ratio: f32 },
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
    /// Lo que hay en una carpeta (para el explorador): subcarpetas y archivos para leer.
    Folder(std::path::PathBuf, Vec<std::path::PathBuf>, usize),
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
    low_tx: Sender<Job>,
    pub rx: Receiver<Done>,
}

/// El lado más largo que acepta la placa de video (lo avisa la pantalla en cada cuadro). Pasarle una
/// imagen más grande cierra la app: por eso todo lo que se decodifica se achica o se parte antes.
pub static MAX_SIDE: AtomicU32 = AtomicU32::new(2048);

/// Alto de cada pedazo de una tira larga.
const STRIP_H: u32 = 2048;
/// Lo más que ocupa una página ya lista (en puntos): unos 64 MB.
const PAGE_PIXELS: f64 = 16_000_000.0;
/// Desde este tamaño las imágenes se abren de a una (cada una ocupa mucha memoria mientras se achica).
const BIG_PIXELS: u64 = 6_000_000;
/// Más grande que esto no se abre: no entra en la memoria de un teléfono.
const HUGE_PIXELS: u64 = 120_000_000;
static ONE_BIG: Mutex<()> = Mutex::new(());

pub struct Decoded {
    pub img: egui::ColorImage,
    pub strips: Vec<egui::ColorImage>,
    pub ratio: f32,
}

fn color(rgba: &image::RgbaImage) -> egui::ColorImage {
    egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw())
}

/// Achica una imagen. Si es mucho más grande, primero un promedio rápido (no usa memoria de más) y
/// después el ajuste fino.
fn shrink_to(img: image::DynamicImage, w: u32, h: u32) -> image::DynamicImage {
    let (w, h) = (w.max(1), h.max(1));
    if (img.width(), img.height()) == (w, h) {
        return img;
    }
    let img = if img.width() > w * 2 && img.height() > h * 2 { img.thumbnail_exact(w * 2, h * 2) } else { img };
    img.resize_exact(w, h, image::imageops::FilterType::Triangle)
}

/// Abre una imagen y la deja del tamaño justo: `max_w` de ancho como mucho y nunca más larga que lo que
/// aguanta la placa. `page`: es una hoja del lector (las tiras largas se guardan en pedazos nítidos).
fn decode(bytes: &[u8], max_w: u32, page: bool) -> Result<Decoded, String> {
    let open = || image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().map_err(|e| e.to_string());
    let (w, h) = open()?.into_dimensions().map_err(|e| e.to_string())?;
    let px = w as u64 * h as u64;
    if px == 0 || px > HUGE_PIXELS {
        return Err(i18n::tr("imagen cortada").into());
    }
    let _turn = (px > BIG_PIXELS).then(|| ONE_BIG.lock().unwrap_or_else(|e| e.into_inner()));
    let img = open()?.decode().map_err(|e| e.to_string())?;
    let ratio = h as f32 / w as f32;
    let side = MAX_SIDE.load(Ordering::Relaxed).max(1024);
    let limit = side.min(4096);
    // el ancho que se pide, sin pasarse de lo que puede ocupar una página
    // una página doble se lee partida al medio: cada mitad necesita su nitidez
    let max_w = if page && crate::ui::is_double(ratio) { max_w * 2 } else { max_w };
    let k = (max_w as f64 / w as f64).min((PAGE_PIXELS / px as f64).sqrt()).min(side as f64 / w as f64).min(1.0);
    let (tw, th) = (((w as f64 * k).round() as u32).max(1), ((h as f64 * k).round() as u32).max(1));
    if th <= limit {
        return Ok(Decoded { img: color(&shrink_to(img, tw, th).into_rgba8()), strips: vec![], ratio });
    }
    // más larga que lo que entra en una textura
    let small = |img: &image::DynamicImage| {
        let k = limit as f64 / img.height() as f64;
        color(&img.thumbnail_exact(((img.width() as f64 * k).round() as u32).max(1), limit).into_rgba8())
    };
    if !page {
        return Ok(Decoded { img: small(&img), strips: vec![], ratio });
    }
    let full = shrink_to(img, tw, th);
    let img = small(&full);
    let strips = (0..th.div_ceil(STRIP_H)).map(|i| color(&full.crop_imm(0, i * STRIP_H, tw, STRIP_H.min(th - i * STRIP_H)).into_rgba8())).collect();
    Ok(Decoded { img, strips, ratio })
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
        // la portada de un PDF sí se guarda (achicada): si no, cada vez habría que leer el archivo entero
        let Some(file) = url.strip_prefix("pdf:").filter(|_| cache).and_then(|r| r.rsplit_once('!')).map(|(f, _)| f) else {
            return crate::local::read(url);
        };
        let meta = std::fs::metadata(file).ok();
        let when = meta.as_ref().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
        let p = cache_path(&format!("{url}|{}|{when}", meta.map(|m| m.len()).unwrap_or(0)));
        if let Ok(b) = std::fs::read(&p) {
            return Ok(b);
        }
        let raw = crate::local::read(url)?;
        let small = {
            let _turn = ONE_BIG.lock().unwrap_or_else(|e| e.into_inner());
            crate::offline::shrink(&raw).unwrap_or(raw)
        };
        let _ = std::fs::create_dir_all(crate::store::data_dir().join("cache"));
        let _ = std::fs::write(&p, &small);
        return Ok(small);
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
            match fetch_img(&url, cache).and_then(|b| decode(&b, max_w, !cache)) {
                Ok(d) => Done::Img { key, img: Ok(d.img), strips: d.strips, ratio: d.ratio },
                Err(e) => Done::Img { key, img: Err(e), strips: vec![], ratio: 1.42 },
            }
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
        Job::Folder { dir } => {
            let (d, n) = crate::local::list_dir(&dir);
            Done::Folder(dir, d, n)
        }
        Job::Details { url, title } => {
            let ani = sources::anilist_id(&url).ok().flatten();
            Done::Details { result: net::details_for(ani, Some(&url), &title), url }
        }
        Job::RepoFetch { loc } => Done::Repo { result: sources::fetch_repo(&loc), loc },
        Job::Install { loc, entry } => Done::Installed(sources::install(&loc, &entry)),
        Job::AniToken { token } => Done::AniLogin(net::ani_viewer(&token).map(|(_, name)| (token, name)).map_err(|_| i18n::tr("ese código no anduvo: copialo entero y probá de nuevo").to_string())),
        Job::Row { token, name } => Done::Row { token, result: sources::row_mixed(&name) },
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
        Job::ParaVos { token, genres } => Done::Row { token, result: sources::para_vos(&genres) },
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

/// Busca un manga de AniList en todas tus fuentes: primero por el enlace a AniList de la ficha,
/// si no, por un nombre idéntico.
fn find_in_source(it: &net::ImportItem) -> Option<Item> {
    for t in it.titles.iter().take(2) {
        let Ok(res) = sources::browse(&Query { src: sources::ALL.into(), text: t.clone(), ..Default::default() }, 0) else { continue };
        for r in res.iter().take(6) {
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

/// Lo que se avisa si un trabajo explota (un archivo dañado, por ejemplo): esa cosa queda como fallada y
/// el hilo sigue con lo demás, en vez de morirse y dejar la pantalla esperando para siempre.
fn failed(job: &Job) -> Option<Done> {
    let e = || i18n::tr("archivo dañado").to_string();
    Some(match job {
        Job::Img { key, .. } => Done::Img { key: key.clone(), img: Err(e()), strips: vec![], ratio: 1.42 },
        Job::Pages { token, .. } => Done::Pages { token: *token, result: Err(e()) },
        Job::LocalScan { .. } => Done::LocalScan(vec![], vec![]),
        Job::Chapters { url } => Done::Chapters { url: url.clone(), result: Err(e()) },
        Job::Details { url, .. } => Done::Details { url: url.clone(), result: Err(e()) },
        Job::Browse { token, offset, .. } => Done::Browse { token: *token, offset: *offset, result: Err(e()) },
        Job::Row { token, .. } | Job::ParaVos { token, .. } => Done::Row { token: *token, result: Err(e()) },
        Job::Install { .. } => Done::Installed(Err(e())),
        _ => return None,
    })
}

fn pool(n: usize, prio: u8, ctx: &egui::Context, done: Sender<Done>) -> Sender<Job> {
    let (tx, rx) = channel::<Job>();
    let rx = Arc::new(Mutex::new(rx));
    for _ in 0..n {
        let rx = rx.clone();
        let done = done.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || loop {
            net::set_prio(prio);
            let job = match rx.lock().unwrap_or_else(|e| e.into_inner()).recv() {
                Ok(j) => j,
                Err(_) => return,
            };
            if let Job::AniImport { token, have } = job {
                ani_import(&token, &have, &done, &ctx);
                continue;
            }
            let fail = failed(&job);
            if let Some(d) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(job))).ok().or(fail) {
                let _ = done.send(d);
            }
            ctx.request_repaint();
        });
    }
    tx
}

impl Jobs {
    pub fn new(ctx: &egui::Context) -> Self {
        let (dtx, rx) = channel();
        Jobs {
            img_tx: pool(4, net::NORMAL, ctx, dtx.clone()),
            page_tx: pool(3, net::NOW, ctx, dtx.clone()),
            net_tx: pool(3, net::NORMAL, ctx, dtx.clone()),
            low_tx: pool(2, net::LOW, ctx, dtx.clone()),
            now_tx: pool(4, net::NOW, ctx, dtx),
            rx,
        }
    }

    pub fn send(&self, j: Job) {
        let _ = match j {
            Job::Img { ref key, .. } if key.starts_with("pg:") => self.page_tx.send(j),
            Job::Img { .. } => self.img_tx.send(j),
            Job::Browse { .. } | Job::Chapters { .. } | Job::RepoFetch { .. } | Job::Install { .. } => self.now_tx.send(j),
            Job::Pages { .. } | Job::Folder { .. } | Job::Details { .. } | Job::AniToken { .. } | Job::AniSet { .. } => self.now_tx.send(j),
            _ => self.net_tx.send(j),
        };
    }

    /// De fondo (revisar si hay capítulos nuevos): no le saca el turno a lo que estás mirando.
    pub fn send_low(&self, j: Job) {
        let _ = self.low_tx.send(j);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut out = std::io::Cursor::new(vec![]);
        image::RgbImage::from_fn(w, h, |_, y| image::Rgb([(y * 255 / h) as u8, 40, 90])).write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn nada_pasa_del_maximo_de_la_placa() {
        MAX_SIDE.store(4096, Ordering::Relaxed);
        let b = png(400, 12_000);
        // de portada: una sola imagen, achicada
        let c = decode(&b, 480, false).unwrap();
        assert!(c.strips.is_empty() && c.img.size()[1] <= 4096);
        // de página: pedazos nítidos que suman la tira entera
        let d = decode(&b, 1500, true).unwrap();
        assert!(d.img.size()[1] <= 4096);
        assert!(d.strips.iter().all(|s| s.size()[1] <= STRIP_H as usize && s.size()[0] == 400));
        assert_eq!(d.strips.iter().map(|s| s.size()[1]).sum::<usize>(), 12_000);
        assert!((d.ratio - 30.0).abs() < 0.01);
        // una hoja común sigue igual
        let e = decode(&png(800, 1200), 480, true).unwrap();
        assert!(e.strips.is_empty());
        assert_eq!(e.img.size(), [480, 720]);
        // y algo que no es una imagen da error, no se cae
        assert!(decode(b"hola", 480, true).is_err());
    }
}