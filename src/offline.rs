//! Sin internet: baja en segundo plano lo que te falta leer de los mangas en "Leyendo"
//! y la cola de música, y limpia lo que ya leíste o sacaste de la cola.
//!
//! - Capítulos: `<biblioteca>\.panel-offline\<hash>.cbz`, páginas recomprimidas
//!   (JPEG, achicadas al tamaño de lectura y en grises si la página es blanco y negro).
//!   Esa carpeta es solo de Panel: nunca se tocan otros archivos.
//! - Música: `G:\Musica\<id>.m4a`. Solo se borran los temas que bajó Panel (anotados en `.panel-musica.txt`).
use crate::i18n::{self, tf};
use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

static ROOT: Mutex<Option<PathBuf>> = Mutex::new(None);
/// Mientras abrís un capítulo de WeebCentral, la descarga de fondo espera (no compite con vos).
pub static HOLD: AtomicBool = AtomicBool::new(false);

/// Alto máximo de una página guardada y ancho máximo (lo que el lector realmente usa).
const MAX_W: u32 = 1400;
const MAX_H: u32 = 6000;
const JPEG_Q: u8 = 82;

pub fn set_root(lib_dir: &Path) {
    *ROOT.lock().unwrap_or_else(|e| e.into_inner()) = Some(lib_dir.join(".panel-offline"));
}

fn root() -> Option<PathBuf> {
    ROOT.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn hash(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

pub fn file_for(url: &str) -> Option<PathBuf> {
    root().map(|r| r.join(format!("{}.cbz", hash(url))))
}

/// El .cbz bajado de ese capítulo, si está.
pub fn local(url: &str) -> Option<PathBuf> {
    file_for(url).filter(|p| p.is_file())
}

/// Recomprime una página: la achica al tamaño de lectura y, si es blanco y negro, la guarda en grises.
pub fn shrink(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let (w, h) = (img.width(), img.height());
    let scale = (MAX_W as f32 / w as f32).min(MAX_H as f32 / h as f32).min(1.0);
    let img = if scale < 0.999 {
        img.resize((w as f32 * scale).round() as u32, (h as f32 * scale).round() as u32, image::imageops::FilterType::CatmullRom)
    } else {
        img
    };
    let rgb = img.to_rgb8();
    // ¿tiene color? miramos una muestra de píxeles
    let mut colored = 0u32;
    let mut seen = 0u32;
    for (i, p) in rgb.pixels().enumerate() {
        if i % 97 != 0 {
            continue;
        }
        seen += 1;
        let [r, g, b] = p.0;
        let d = (r as i32 - g as i32).abs().max((g as i32 - b as i32).abs()).max((r as i32 - b as i32).abs());
        if d > 24 {
            colored += 1;
        }
    }
    let gray = seen > 0 && (colored as f32 / seen as f32) < 0.01;
    let mut out = Vec::with_capacity(bytes.len() / 3);
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, JPEG_Q);
    if gray {
        let g = image::DynamicImage::ImageRgb8(rgb).to_luma8();
        enc.encode_image(&g).map_err(|e| e.to_string())?;
    } else {
        enc.encode_image(&rgb).map_err(|e| e.to_string())?;
    }
    // si por algún motivo quedó más grande que el original, guardamos el original
    if out.len() >= bytes.len() {
        return Ok(bytes.to_vec());
    }
    Ok(out)
}

/// Baja un capítulo entero de WeebCentral y lo guarda comprimido. Devuelve lo que ocupa.
fn download_chapter(url: &str, status: &Arc<Mutex<Status>>) -> Result<u64, String> {
    let dest = file_for(url).ok_or(i18n::tr("sin carpeta de biblioteca"))?;
    let dir = dest.parent().unwrap().to_path_buf();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    hide_dir(&dir);
    let pages = crate::net::wc_pages(url)?;
    let tmp = dest.with_extension("tmp");
    let f = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
    let mut z = zip::ZipWriter::new(f);
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let (mut before, mut after) = (0u64, 0u64);
    for (k, u) in pages.iter().enumerate() {
        {
            let mut s = status.lock().unwrap_or_else(|e| e.into_inner());
            s.page = (k + 1, pages.len());
        }
        let raw = crate::net::get_bytes(u).or_else(|_| {
            std::thread::sleep(Duration::from_secs(2));
            crate::net::get_bytes(u)
        });
        let raw = match raw {
            Ok(b) => b,
            Err(e) => {
                drop(z);
                let _ = std::fs::remove_file(&tmp);
                return Err(e);
            }
        };
        let small = shrink(&raw).unwrap_or_else(|_| raw.clone());
        before += raw.len() as u64;
        after += small.len() as u64;
        z.start_file(format!("{:04}.jpg", k + 1), opts).map_err(|e| e.to_string())?;
        z.write_all(&small).map_err(|e| e.to_string())?;
    }
    z.finish().map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &dest).map_err(|e| e.to_string())?;
    let mut s = status.lock().unwrap_or_else(|e| e.into_inner());
    s.saved_bytes += before.saturating_sub(after);
    Ok(after)
}

#[cfg(windows)]
fn hide_dir(p: &Path) {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("attrib").arg("+h").arg(p).creation_flags(0x08000000).status();
}
#[cfg(not(windows))]
fn hide_dir(_: &Path) {}

fn dir_size(dir: &Path, ext: Option<&str>) -> (u64, usize) {
    let mut total = 0;
    let mut n = 0;
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_file() && ext.is_none_or(|x| p.extension().is_some_and(|e| e == x)) {
                total += e.metadata().map(|m| m.len()).unwrap_or(0);
                n += 1;
            }
        }
    }
    (total, n)
}

// ---------------------------------------------------------------- música

pub fn music_dir() -> PathBuf {
    MUSIC.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_else(|| PathBuf::from(r"G:\Musica"))
}
static MUSIC: Mutex<Option<PathBuf>> = Mutex::new(None);
pub fn set_music_dir(p: &Path) {
    *MUSIC.lock().unwrap_or_else(|e| e.into_inner()) = Some(p.to_path_buf());
}

fn manifest() -> PathBuf {
    music_dir().join(".panel-musica.txt")
}

/// Ids de los temas que bajó Panel (los únicos que puede borrar).
pub fn music_owned() -> HashSet<String> {
    std::fs::read_to_string(manifest()).unwrap_or_default().lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect()
}

pub fn music_mark(id: &str) {
    let _ = std::fs::create_dir_all(music_dir());
    let mut set = music_owned();
    if set.insert(id.to_string()) {
        let mut v: Vec<_> = set.into_iter().collect();
        v.sort();
        let _ = std::fs::write(manifest(), v.join("\n"));
    }
}

fn music_unmark(ids: &[String]) {
    let mut set = music_owned();
    for i in ids {
        set.remove(i);
    }
    let mut v: Vec<_> = set.into_iter().collect();
    v.sort();
    let _ = std::fs::write(manifest(), v.join("\n"));
}

/// Pasa los temas que estaban en la carpeta vieja (%APPDATA%\Panel\musica) a la nueva.
pub fn migrate_music(old: &Path) {
    let Ok(rd) = std::fs::read_dir(old) else { return };
    let new = music_dir();
    if std::fs::create_dir_all(&new).is_err() {
        return;
    }
    for e in rd.flatten() {
        let p = e.path();
        if !p.is_file() {
            continue;
        }
        let Some(id) = p.file_stem().map(|s| s.to_string_lossy().to_string()) else { continue };
        let dest = new.join(p.file_name().unwrap());
        if dest.exists() || std::fs::rename(&p, &dest).is_ok() || std::fs::copy(&p, &dest).map(|_| ()).is_ok() {
            let _ = std::fs::remove_file(&p);
            music_mark(&id);
        }
    }
}

// ---------------------------------------------------------------- plan y trabajador

#[derive(Clone, Default)]
pub struct Plan {
    /// Capítulos a tener bajados, en orden de prioridad: (url, "Título · EP.n").
    pub chapters: Vec<(String, String)>,
    /// Capítulo abierto ahora (no se borra aunque ya lo hayas terminado).
    pub open: Option<String>,
    /// Playlists elegidas para tener sin internet (links). Lo nuevo que se les agregue se baja solo.
    pub lists: Vec<String>,
    /// Lo que está sonando y el que sigue (no se borran aunque no estén en las playlists).
    pub playing: Vec<String>,
    pub browser: String,
    pub limit_gb: f32,
    pub on: bool,
    /// La biblioteca ya cargó (si no, no se borra ningún capítulo).
    pub ready: bool,
}

#[derive(Clone, Default)]
pub struct Status {
    pub busy: String,
    pub page: (usize, usize),
    pub chapters_have: usize,
    pub chapters_want: usize,
    pub bytes: u64,
    pub tracks_have: usize,
    pub tracks_want: usize,
    pub music_bytes: u64,
    pub saved_bytes: u64,
    pub full: bool,
    /// En pausa un rato: ya bajó el tope de capítulos de esta hora (para no cargar a los sitios).
    pub paced: bool,
    pub last_error: String,
}

/// Como mucho tantos capítulos por hora en segundo plano: con TODA LA BIBLIOTECA podría bajar cientos
/// de corrido, y eso carga a los sitios (y les da motivos para bloquear).
pub const PER_HOUR: usize = 30;

fn over_pace(done: &mut std::collections::VecDeque<std::time::Instant>) -> bool {
    while done.front().is_some_and(|t| t.elapsed() > Duration::from_secs(3600)) {
        done.pop_front();
    }
    done.len() >= PER_HOUR
}

pub struct Offline {
    tx: Sender<Plan>,
    pub status: Arc<Mutex<Status>>,
}

impl Offline {
    pub fn new(ctx: eframe::egui::Context) -> Self {
        let (tx, rx) = channel::<Plan>();
        let status = Arc::new(Mutex::new(Status::default()));
        let st = status.clone();
        std::thread::spawn(move || {
            crate::net::set_prio(crate::net::LOW);
            worker(rx, st, ctx)
        });
        Offline { tx, status }
    }

    pub fn send(&self, plan: Plan) {
        let _ = self.tx.send(plan);
    }

    pub fn status(&self) -> Status {
        self.status.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

fn worker(rx: Receiver<Plan>, st: Arc<Mutex<Status>>, ctx: eframe::egui::Context) {
    let mut plan = Plan::default();
    let mut failed: HashSet<String> = HashSet::new();
    let mut did = false;
    let mut done_at = std::collections::VecDeque::new();
    loop {
        // siempre trabajamos con el plan más nuevo; si recién bajamos algo, seguimos sin esperar
        let wait = if did { Duration::from_millis(1500) } else { Duration::from_secs(20) };
        match rx.recv_timeout(wait) {
            Ok(p) => plan = p,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => return,
        }
        while let Ok(p) = rx.try_recv() {
            plan = p;
        }
        let snap = if plan.on { refresh_lists(&plan) } else { load_snap() };
        let want = wanted_tracks(&plan, &snap);
        cleanup(&plan, want.as_deref());
        refresh_status(&plan, want.as_deref(), &st);
        ctx.request_repaint();
        if !plan.on {
            continue;
        }
        // ---- un capítulo por vuelta (así el plan se actualiza seguido)
        let limit = (plan.limit_gb.max(1.0) as f64 * 1024.0 * 1024.0 * 1024.0) as u64;
        let used = st.lock().unwrap_or_else(|e| e.into_inner()).bytes;
        let next = plan.chapters.iter().find(|(u, _)| local(u).is_none() && !failed.contains(u)).cloned();
        did = false;
        let paced = next.is_some() && over_pace(&mut done_at);
        st.lock().unwrap_or_else(|e| e.into_inner()).paced = paced;
        if let Some((url, label)) = next.filter(|_| !paced) {
            if used >= limit {
                st.lock().unwrap_or_else(|e| e.into_inner()).full = true;
            } else {
                while HOLD.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(500));
                }
                {
                    let mut s = st.lock().unwrap_or_else(|e| e.into_inner());
                    s.busy = label.clone();
                    s.page = (0, 0);
                    s.full = false;
                }
                ctx.request_repaint();
                match download_chapter(&url, &st) {
                    Ok(_) => {
                        did = true;
                        done_at.push_back(std::time::Instant::now());
                    }
                    Err(e) => {
                        failed.insert(url.clone());
                        st.lock().unwrap_or_else(|e| e.into_inner()).last_error = format!("{label}: {e}");
                    }
                }
            }
        }
        // ---- un tema de la cola por vuelta
        let tracks = want.clone().unwrap_or_default();
        if let Some(id) = tracks.iter().find(|id| !has_track(id) && !failed.contains(*id)).cloned() {
            st.lock().unwrap_or_else(|e| e.into_inner()).busy = i18n::tr("música de tus playlists").into();
            ctx.request_repaint();
            match crate::music::download_audio_pub(&id, &plan.browser) {
                Ok(_) => {
                    music_mark(&id);
                    did = true;
                }
                Err(e) => {
                    failed.insert(id.clone());
                    st.lock().unwrap_or_else(|e| e.into_inner()).last_error = tf!("tema {id}: {e}", "track {id}: {e}");
                }
            }
        }
        {
            let mut s = st.lock().unwrap_or_else(|e| e.into_inner());
            s.busy.clear();
        }
        refresh_status(&plan, want.as_deref(), &st);
        ctx.request_repaint();
    }
}

/// Contenido de cada playlist elegida (ids), guardado en disco para saber qué tener aunque no haya internet.
#[derive(serde::Serialize, serde::Deserialize, Default, Clone)]
struct Snap {
    lists: std::collections::HashMap<String, (u64, Vec<String>)>,
}

fn snap_path() -> PathBuf {
    music_dir().join(".panel-listas.json")
}

fn load_snap() -> Snap {
    std::fs::read_to_string(snap_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

/// Vuelve a mirar cada playlist cada 2 horas (así lo que agregás se baja solo). Si no hay internet, queda lo último que vio.
fn refresh_lists(plan: &Plan) -> Snap {
    let mut snap = load_snap();
    let now = crate::store::now();
    let mut changed = false;
    for url in &plan.lists {
        let old = snap.lists.get(url).map(|(t, _)| *t).unwrap_or(0);
        if now.saturating_sub(old) < 2 * 3600 {
            continue;
        }
        if let Ok(ids) = crate::music::list_ids(url, &plan.browser) {
            snap.lists.insert(url.clone(), (now, ids));
            changed = true;
        }
    }
    let before = snap.lists.len();
    snap.lists.retain(|u, _| plan.lists.contains(u));
    if changed || before != snap.lists.len() {
        let _ = std::fs::create_dir_all(music_dir());
        let _ = std::fs::write(snap_path(), serde_json::to_string(&snap).unwrap_or_default());
    }
    snap
}

/// Temas a tener: los de las playlists elegidas, en orden, sin repetidos. None si alguna todavía no se pudo leer.
fn wanted_tracks(plan: &Plan, snap: &Snap) -> Option<Vec<String>> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for u in &plan.lists {
        let (_, ids) = snap.lists.get(u)?;
        for id in ids {
            if seen.insert(id.clone()) {
                out.push(id.clone());
            }
        }
    }
    Some(out)
}

fn has_track(id: &str) -> bool {
    std::fs::read_dir(music_dir()).ok().is_some_and(|rd| {
        rd.flatten().any(|e| {
            let p = e.path();
            p.file_stem().is_some_and(|s| s == id) && p.extension().is_some_and(|x| x != "part" && x != "ytdl" && x != "tmp")
        })
    })
}

/// Borra lo que ya no hace falta: capítulos que no están en el plan (ya leídos) y temas que salieron de la cola.
fn cleanup(plan: &Plan, want: Option<&[String]>) {
    if let Some(dir) = root().filter(|_| plan.ready) {
        let keep: HashSet<String> = plan.chapters.iter().map(|(u, _)| hash(u)).chain(plan.open.iter().map(|u| hash(u))).collect();
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for e in rd.flatten() {
                let p = e.path();
                let Some(stem) = p.file_stem().map(|s| s.to_string_lossy().to_string()) else { continue };
                let ext = p.extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_default();
                if (ext == "cbz" && !keep.contains(&stem)) || ext == "tmp" && !keep.contains(&stem) {
                    let _ = std::fs::remove_file(&p);
                }
            }
        }
    }
    // música: solo con la descarga prendida y sabiendo qué tienen las playlists (si no, no se toca nada)
    if let (true, Some(want)) = (plan.on, want) {
        let keep: HashSet<&String> = want.iter().chain(plan.playing.iter()).collect();
        let gone: Vec<String> = music_owned().into_iter().filter(|id| !keep.contains(id)).collect();
        if !gone.is_empty() {
            if let Ok(rd) = std::fs::read_dir(music_dir()) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.file_stem().is_some_and(|s| gone.iter().any(|g| s == g.as_str())) {
                        let _ = std::fs::remove_file(&p);
                    }
                }
            }
            music_unmark(&gone);
        }
    }
}

fn refresh_status(plan: &Plan, want: Option<&[String]>, st: &Arc<Mutex<Status>>) {
    let tracks = want.unwrap_or(&[]);
    let (bytes, _) = root().map(|r| dir_size(&r, Some("cbz"))).unwrap_or((0, 0));
    let have = plan.chapters.iter().filter(|(u, _)| local(u).is_some()).count();
    let owned = music_owned();
    let tracks_have = tracks.iter().filter(|id| has_track(id)).count();
    let music_bytes = std::fs::read_dir(music_dir())
        .map(|rd| rd.flatten().filter(|e| e.path().file_stem().is_some_and(|s| owned.contains(&s.to_string_lossy().to_string()))).map(|e| e.metadata().map(|m| m.len()).unwrap_or(0)).sum())
        .unwrap_or(0);
    let mut s = st.lock().unwrap_or_else(|e| e.into_inner());
    s.bytes = bytes;
    s.chapters_have = have;
    s.chapters_want = plan.chapters.len();
    s.tracks_have = tracks_have;
    s.tracks_want = tracks.len();
    s.music_bytes = music_bytes;
}

pub fn fmt_bytes(b: u64) -> String {
    let gb = b as f64 / 1024.0 / 1024.0 / 1024.0;
    if gb >= 1.0 {
        format!("{gb:.1} GB").replace('.', ",")
    } else {
        format!("{:.0} MB", b as f64 / 1024.0 / 1024.0)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn achica_una_pagina_gris() {
        // página blanca con líneas negras, 1800x2600 en PNG
        // página con trama (como un manga escaneado), 1800x2600 en PNG a color
        let mut seed: u32 = 7;
        let img = image::GrayImage::from_fn(1800, 2600, |x, y| {
            seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
            let dot = ((x / 6 + y / 6) % 2 == 0) as u8;
            image::Luma([if (seed >> 16) % 5 == 0 { 30 } else { 230 - dot * 60 }])
        });
        let mut png = Vec::new();
        image::DynamicImage::ImageLuma8(img).to_rgb8().write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let out = super::shrink(&png).unwrap();
        let back = image::load_from_memory(&out).unwrap();
        assert!(back.width() <= super::MAX_W);
        assert!(matches!(back, image::DynamicImage::ImageLuma8(_)));
        println!("png {} KB → {} KB", png.len() / 1024, out.len() / 1024);
    }
}

#[cfg(test)]
mod tests_local {
    use std::io::Write;
    #[test]
    fn lee_un_capitulo_bajado_sin_internet() {
        let dir = std::env::temp_dir().join("panel-off-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        super::set_root(&dir);
        let url = "https://weebcentral.com/chapters/PRUEBA";
        let dest = super::file_for(url).unwrap();
        std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
        let mut z = zip::ZipWriter::new(std::fs::File::create(&dest).unwrap());
        let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for k in 1..=3 {
            z.start_file(format!("{k:04}.jpg"), o).unwrap();
            z.write_all(format!("pagina {k}").as_bytes()).unwrap();
        }
        z.finish().unwrap();
        let ch = crate::library::Chapter { name: "Cap 1".into(), path: url.into(), kind: crate::library::Kind::Web };
        let pages = crate::library::list_pages(&ch).unwrap();
        assert_eq!(pages.len(), 3);
        assert_eq!(crate::library::read_page(&ch, &pages[1]).unwrap(), b"pagina 2");
        // limpieza: un plan sin ese capítulo lo borra
        super::cleanup(&super::Plan { ready: true, ..Default::default() }, None);
        assert!(!dest.exists());
    }
}
