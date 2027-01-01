//! Carga de imágenes en segundo plano para que la ventana nunca se trabe.
use crate::i18n;
use crate::library::{self, Chapter};
use crate::net;
use eframe::egui::{self, Color32, ColorImage};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

/// De dónde sacar una portada en alta.
pub enum HdSrc {
    /// Obra vinculada a AniList: portada extra grande y banner; si falla, la otra fuente.
    Ani(i64, Box<HdSrc>),
    Url(String),
    File(std::path::PathBuf),
    Chapter(Chapter),
}

pub enum Job {
    CoverHd { key: String, src: HdSrc },
    Cover { series: String, chapter: Chapter },
    CoverUrl { series: String, url: String },
    /// Imagen suelta por dirección (portadas de WeebCentral/AniList o imágenes del bloqueo).
    Url { key: String, url: String },
    CoverFile { series: String, path: std::path::PathBuf },
    WcSearch { token: u64, query: net::WcQuery, offset: usize },
    WcChapters { url: String },
    AniLogin { client_id: String },
    AniSync { token: String, user: i64 },
    AniFind { key: String, title: String },
    AniSave { token: String, media: i64, status: Option<String>, progress: Option<i64>, score: Option<i64> },
    AniFav { token: String, media: i64 },
    Trending,
    /// Fila extra de la biblioteca sacada de WeebCentral.
    WcRow { name: String, query: net::WcQuery },
    /// Una fila del inicio de todas tus fuentes mezcladas (o "PARA VOS" con tus géneros).
    MixRow { name: String, genres: Vec<String> },
    Details { key: String, ani: Option<i64>, url: Option<String>, title: String },
    AniGenres { ids: Vec<i64> },
    /// Une una serie de WeebCentral con AniList por el enlace de su página.
    WcAniId { url: String },
    /// Importa tu lista de AniList (busca cada manga en WeebCentral).
    ImportAniList { token: String, user: i64, have: Vec<i64> },
    /// Importa las series de una página de WeebCentral guardada.
    ImportSaved { items: Vec<net::WcItem>, have: Vec<String> },
    /// Lee el index.json de un repositorio de fuentes.
    RepoFetch { loc: String },
    /// Baja e instala una fuente de un repositorio.
    SrcInstall { loc: String, entry: crate::sources::RepoEntry },
    Pages { chapter: Chapter, token: u64 },
    Page { chapter: Chapter, name: String, index: usize, token: u64 },
}

pub enum Done {
    CoverHd { key: String, image: Result<ColorImage, String>, banner: Option<ColorImage> },
    Cover { series: String, image: ColorImage, color: Color32 },
    Url { key: String, image: Result<ColorImage, String> },
    WcSearch { token: u64, offset: usize, result: Result<Vec<net::WcItem>, String> },
    WcChapters { url: String, result: Result<Vec<net::WcChapter>, String> },
    AniLogin(Result<(String, i64, String), String>),
    AniSync(Result<Vec<(i64, net::AniEntry)>, String>),
    AniFind { key: String, id: Option<i64> },
    Msg(Result<String, String>),
    AniGenres(Result<Vec<(i64, Vec<String>)>, String>),
    Details { key: String, result: Result<net::Details, String> },
    WcRow { name: String, result: Result<Vec<net::WcItem>, String> },
    Trending(Result<(Vec<net::Trend>, String), String>),
    ImportProgress { done: usize, total: usize, title: String },
    ImportFound { item: net::WcItem, chapters: Vec<net::WcChapter>, ani: Option<(i64, net::AniEntry)> },
    ImportEnd { added: usize, missing: Vec<String> },
    CoverFailed { series: String },
    Repo { loc: String, result: Result<crate::sources::Repo, String> },
    SrcInstalled(Result<crate::sources::Spec, String>),
    Pages { token: u64, result: Result<Vec<String>, String> },
    Page { token: u64, index: usize, image: Result<ColorImage, String> },
}

pub struct Loader {
    jobs: Sender<Job>,
    images: Sender<Job>,
    /// Lo que estás leyendo ahora (lista de páginas y páginas): fila propia, nunca espera detrás de portadas o WeebCentral.
    reader: Sender<Job>,
    /// Lo que pediste recién (buscar, abrir una ficha, instalar una fuente).
    now: Sender<Job>,
    /// De fondo: revisar si hay capítulos nuevos. Con muchas series tarda minutos y no puede tapar a nadie.
    checks: Sender<Job>,
    pub done: Receiver<Done>,
}

impl Loader {
    pub fn new(ctx: egui::Context) -> Self {
        let (jtx, jrx) = channel::<Job>();
        let (dtx, drx) = channel::<Done>();
        let jrx = Arc::new(Mutex::new(jrx));
        // imágenes (portadas, páginas) en su propia fila: no esperan a WeebCentral, que va despacio a propósito
        let (itx, irx) = channel::<Job>();
        let irx = Arc::new(Mutex::new(irx));
        let (rtx, rrx) = channel::<Job>();
        let rrx = Arc::new(Mutex::new(rrx));
        let (ntx, nrx) = channel::<Job>();
        let (ktx, crx) = channel::<Job>();
        let (nrx, crx) = (Arc::new(Mutex::new(nrx)), Arc::new(Mutex::new(crx)));
        let threads = thread::available_parallelism().map(|n| n.get()).unwrap_or(2).clamp(2, 4);
        let mut rows = vec![(rrx, 3, net::NOW), (nrx, 3, net::NOW), (crx, 2, net::LOW)];
        rows.extend([(jrx, threads, net::NORMAL), (irx, threads, net::NORMAL)]);
        for (rx, prio) in rows.iter().flat_map(|(rx, n, p)| (0..*n).map(move |_| (rx.clone(), *p))) {
            let dtx = dtx.clone();
            let ctx = ctx.clone();
            thread::spawn(move || loop {
                net::set_prio(prio);
                let job = match rx.lock() {
                    Ok(r) => match r.recv() {
                        Ok(j) => j,
                        Err(_) => return,
                    },
                    Err(_) => return,
                };
                let out = match job {
                    Job::ImportAniList { token, user, have } => {
                        import_anilist(&token, user, &have, &dtx, &ctx);
                        continue;
                    }
                    Job::ImportSaved { items, have } => {
                        import_saved(items, &have, &dtx, &ctx);
                        continue;
                    }
                    other => {
                        // un archivo dañado no puede matar al hilo: esa cosa queda como fallada y se sigue
                        let fail = failed(&other);
                        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(other))).ok().or(fail) {
                            Some(d) => d,
                            None => continue,
                        }
                    }
                };
                if dtx.send(out).is_err() {
                    return;
                }
                ctx.request_repaint();
            });
        }
        Loader { jobs: jtx, images: itx, reader: rtx, now: ntx, checks: ktx, done: drx }
    }

    pub fn send(&self, job: Job) {
        let row = match job {
            Job::Pages { .. } | Job::Page { .. } => &self.reader,
            Job::CoverHd { .. } | Job::Cover { .. } | Job::CoverUrl { .. } | Job::CoverFile { .. } | Job::Url { .. } => &self.images,
            Job::WcSearch { .. } | Job::Details { .. } | Job::RepoFetch { .. } | Job::SrcInstall { .. } => &self.now,
            Job::WcChapters { .. } => &self.checks,
            _ => &self.jobs,
        };
        let _ = row.send(job);
    }

    /// Para algo que normalmente va de fondo pero que esta vez estás esperando.
    pub fn send_now(&self, job: Job) {
        let _ = self.now.send(job);
    }
}

/// Lo que se avisa si un trabajo explota.
fn failed(job: &Job) -> Option<Done> {
    let e = || i18n::tr("archivo dañado").to_string();
    Some(match job {
        Job::Pages { token, .. } => Done::Pages { token: *token, result: Err(e()) },
        Job::Page { token, index, .. } => Done::Page { token: *token, index: *index, image: Err(e()) },
        Job::Url { key, .. } => Done::Url { key: key.clone(), image: Err(e()) },
        Job::WcSearch { token, offset, .. } => Done::WcSearch { token: *token, offset: *offset, result: Err(e()) },
        Job::Details { key, .. } => Done::Details { key: key.clone(), result: Err(e()) },
        Job::SrcInstall { .. } => Done::SrcInstalled(Err(e())),
        Job::RepoFetch { loc } => Done::Repo { loc: loc.clone(), result: Err(e()) },
        _ => return None,
    })
}

fn run(job: Job) -> Done {
    match job {
        Job::CoverFile { series, path } => match std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| thumb(&b)) {
            Ok((image, color)) => Done::Cover { series, image, color },
            Err(_) => Done::CoverFailed { series },
        },
        Job::CoverHd { key, src } => {
            fn bytes_of(src: HdSrc) -> Result<Vec<u8>, String> {
                match src {
                    HdSrc::Ani(_, fb) => bytes_of(*fb),
                    HdSrc::Url(u) => net::get_bytes_cached(&u),
                    HdSrc::File(p) => std::fs::read(&p).map_err(|e| e.to_string()),
                    HdSrc::Chapter(ch) => library::list_pages(&ch).and_then(|pg| library::read_page(&ch, &pg[0])),
                }
            }
            let mut banner = None;
            let image = match src {
                HdSrc::Ani(id, fb) => {
                    let art = net::ani_art(id).ok();
                    banner = art.as_ref().and_then(|a| a.1.as_ref()).and_then(|u| net::get_bytes_cached(u).ok()).and_then(|b| decode(&b, 1200).ok());
                    match art.and_then(|a| a.0).map(|u| net::get_bytes_cached(&u)) {
                        Some(Ok(b)) => decode(&b, 1500),
                        _ => bytes_of(*fb).and_then(|b| decode(&b, 1500)),
                    }
                }
                other => bytes_of(other).and_then(|b| decode(&b, 1500)),
            };
            Done::CoverHd { key, image, banner }
        }
        Job::Cover { series, chapter } => match cover(&chapter) {
            Ok((image, color)) => Done::Cover { series, image, color },
            Err(_) => Done::CoverFailed { series },
        },
        Job::CoverUrl { series, url } => match net::get_bytes_cached(&url).and_then(|b| thumb(&b)) {
            Ok((image, color)) => Done::Cover { series, image, color },
            Err(_) => Done::CoverFailed { series },
        },
        Job::Url { key, url } => Done::Url { key, image: net::get_bytes_cached(&url).and_then(|b| thumb(&b).map(|t| t.0)) },
        Job::WcSearch { token, query, offset } => Done::WcSearch { token, offset, result: net::wc_browse(&query, offset) },
        Job::WcChapters { url } => Done::WcChapters { result: net::wc_chapters(&url), url },
        Job::AniLogin { client_id } => {
            net::open_browser(&net::ani_auth_url(&client_id));
            Done::AniLogin(net::ani_wait_token().and_then(|t| net::ani_viewer(&t).map(|(id, name)| (t, id, name))))
        }
        Job::AniSync { token, user } => Done::AniSync(net::ani_collection(&token, user)),
        Job::AniFind { key, title } => Done::AniFind { key, id: net::ani_search(&title).ok().flatten() },
        Job::AniSave { token, media, status, progress, score } => Done::Msg(
            net::ani_save(&token, media, status.as_deref(), progress, score).map(|_| i18n::tr("AniList actualizado ✓").to_string()),
        ),
        Job::AniFav { token, media } => Done::Msg(net::ani_toggle_fav(&token, media).map(|_| i18n::tr("Favorito en AniList ✓").to_string())),
        Job::AniGenres { ids } => Done::AniGenres(net::ani_genres(&ids)),
        Job::Details { key, ani, url, title } => Done::Details { result: net::details_for(ani, url.as_deref(), &title), key },
        Job::WcRow { name, query } => Done::WcRow { name, result: net::wc_browse(&query, 0) },
        Job::MixRow { name, genres } => {
            let result = if genres.is_empty() { crate::sources::row_mixed(&name) } else { crate::sources::para_vos(&genres) };
            Done::WcRow { name, result }
        }
        Job::Trending => Done::Trending(net::popular()),
        Job::WcAniId { url } => Done::AniFind { id: net::wc_anilist_id(&url).ok().flatten(), key: url },
        Job::ImportAniList { .. } | Job::ImportSaved { .. } => Done::Msg(Err(i18n::tr("importación").into())),
        Job::RepoFetch { loc } => Done::Repo { result: crate::sources::fetch_repo(&loc), loc },
        Job::SrcInstall { loc, entry } => Done::SrcInstalled(crate::sources::install(&loc, &entry)),
        Job::Pages { chapter, token } => Done::Pages { token, result: library::list_pages(&chapter) },
        Job::Page { chapter, name, index, token } => Done::Page {
            token,
            index,
            image: library::read_page(&chapter, &name).and_then(|b| decode(&b, 2400)),
        },
    }
}

fn cover(ch: &Chapter) -> Result<(ColorImage, Color32), String> {
    let pages = library::list_pages(ch)?;
    let bytes = library::read_page(ch, &pages[0])?;
    thumb(&bytes)
}

fn thumb(bytes: &[u8]) -> Result<(ColorImage, Color32), String> {
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let thumb = img.thumbnail(420, 600).to_rgba8();
    let (mut r, mut g, mut b, mut n) = (0u64, 0u64, 0u64, 0u64);
    for px in thumb.pixels().step_by(7) {
        r += px[0] as u64;
        g += px[1] as u64;
        b += px[2] as u64;
        n += 1;
    }
    let n = n.max(1);
    let color = Color32::from_rgb((r / n) as u8, (g / n) as u8, (b / n) as u8);
    let size = [thumb.width() as usize, thumb.height() as usize];
    Ok((ColorImage::from_rgba_unmultiplied(size, thumb.as_raw()), color))
}

/// Decodifica una página; si es enorme la achica para no gastar memoria de video.
fn decode(bytes: &[u8], max_h: u32) -> Result<ColorImage, String> {
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let img = if img.height() > max_h {
        let w = (img.width() as f32 * max_h as f32 / img.height() as f32) as u32;
        img.resize(w.max(1), max_h, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    // ninguna placa acepta imágenes más anchas que esto (pasarse cierra la app)
    let img = if img.width() > 8192 { img.resize(8192, u32::MAX, image::imageops::FilterType::Triangle) } else { img };
    let rgba = img.into_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Ok(ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}

fn send(dtx: &Sender<Done>, ctx: &egui::Context, d: Done) {
    let _ = dtx.send(d);
    ctx.request_repaint();
}

/// Lo que estás leyendo (o pensás leer) en AniList → biblioteca del Panel, con su progreso.
fn import_anilist(token: &str, user: i64, have: &[i64], dtx: &Sender<Done>, ctx: &egui::Context) {
    let list = match net::ani_collection_titles(token, user) {
        Ok(l) => l,
        Err(e) => {
            send(dtx, ctx, Done::Msg(Err(e)));
            send(dtx, ctx, Done::ImportEnd { added: 0, missing: vec![] });
            return;
        }
    };
    let todo: Vec<_> = list
        .into_iter()
        .filter(|i| matches!(i.entry.status.as_str(), "CURRENT" | "REPEATING" | "PAUSED" | "PLANNING"))
        .filter(|i| !have.contains(&i.id))
        .collect();
    let total = todo.len();
    let (mut added, mut missing) = (0, vec![]);
    for (k, it) in todo.into_iter().enumerate() {
        let name = it.titles.first().cloned().unwrap_or_default();
        send(dtx, ctx, Done::ImportProgress { done: k, total, title: name.clone() });
        match net::wc_find_for(&it) {
            Some(found) => match net::wc_chapters(&found.url) {
                Ok(chapters) => {
                    added += 1;
                    send(dtx, ctx, Done::ImportFound { item: found, chapters, ani: Some((it.id, it.entry.clone())) });
                }
                Err(_) => missing.push(name),
            },
            None => missing.push(name),
        }
    }
    send(dtx, ctx, Done::ImportEnd { added, missing });
}

/// Series de una página guardada de WeebCentral que todavía no están en el Panel.
fn import_saved(items: Vec<net::WcItem>, have: &[String], dtx: &Sender<Done>, ctx: &egui::Context) {
    let todo: Vec<_> = items.into_iter().filter(|i| !have.contains(&i.url)).collect();
    let total = todo.len();
    let (mut added, mut missing) = (0, vec![]);
    for (k, it) in todo.into_iter().enumerate() {
        send(dtx, ctx, Done::ImportProgress { done: k, total, title: it.title.clone() });
        match net::wc_chapters(&it.url) {
            Ok(chapters) => {
                added += 1;
                let ani = net::wc_anilist_id(&it.url).ok().flatten().map(|id| (id, net::AniEntry::default()));
                send(dtx, ctx, Done::ImportFound { item: it, chapters, ani });
            }
            Err(_) => missing.push(it.title),
        }
    }
    send(dtx, ctx, Done::ImportEnd { added, missing });
}
