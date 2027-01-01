//! Sin internet, automático (como en la compu): en segundo plano baja lo que te falta leer de los
//! mangas que estás leyendo y borra lo que ya leíste. Ocupa como mucho lo que elijas en Ajustes.
//!
//! Para que entre lo más posible:
//! - cada página se achica al ancho que usa el teléfono y se guarda en JPEG;
//! - las páginas en blanco y negro (casi todo el manga) se guardan en grises, que pesan mucho menos;
//! - se baja de a un capítulo por manga, repartido entre todos los que leés (el siguiente de cada uno
//!   primero), así nunca se llena con un solo manga;
//! - con "solo con Wi-Fi" no gasta datos del celular.
//!
//! Los capítulos quedan en la carpeta privada de Panel (`offline/<hash>.cbz`): ninguna otra app los ve
//! y no hace falta permiso de archivos.
use std::collections::HashSet;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Como mucho tantos capítulos por hora en segundo plano: con TODA LA BIBLIOTECA podría bajar cientos
/// de corrido, y eso carga a los sitios (y les da motivos para bloquear).
pub const PER_HOUR: usize = 30;

/// ¿Ya se bajó el tope de esta hora? Saca de la lista lo que tiene más de una hora.
pub fn over_pace(done: &mut std::collections::VecDeque<std::time::Instant>) -> bool {
    while done.front().is_some_and(|t| t.elapsed() > Duration::from_secs(3600)) {
        done.pop_front();
    }
    done.len() >= PER_HOUR
}

/// Mientras abrís un capítulo, la descarga de fondo espera (no compite con vos).
pub static HOLD: AtomicBool = AtomicBool::new(false);

/// Ancho máximo guardado: alcanza para la pantalla de un teléfono (y para el zoom de a dos dedos).
const MAX_W: u32 = 1200;
const MAX_H: u32 = 5000;
/// Calidad JPEG: en grises se nota menos, así que ahí se aprieta más.
const Q_COLOR: u8 = 80;
const Q_GRAY: u8 = 74;
/// Como mucho tantos capítulos por adelantado de cada manga.
pub const AHEAD: usize = 12;

fn root() -> PathBuf {
    crate::store::data_dir().join("offline")
}

fn hash(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

fn file_for(url: &str) -> PathBuf {
    root().join(format!("{}.cbz", hash(url)))
}

/// El capítulo bajado, si está.
pub fn local(url: &str) -> Option<PathBuf> {
    Some(file_for(url)).filter(|p| p.is_file())
}

/// Lo bajado, en memoria (para dibujar la marca "guardado" sin preguntarle al disco en cada cuadro).
static SAVED: Mutex<Option<HashSet<String>>> = Mutex::new(None);

fn refresh_saved() {
    let set: HashSet<String> = std::fs::read_dir(root())
        .map(|rd| rd.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "cbz")).filter_map(|e| e.path().file_stem().map(|s| s.to_string_lossy().to_string())).collect())
        .unwrap_or_default();
    *SAVED.lock().unwrap_or_else(|e| e.into_inner()) = Some(set);
}

/// ¿Ese capítulo está bajado? (rápido: no toca el disco)
pub fn is_saved(url: &str) -> bool {
    let mut g = SAVED.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_none() {
        drop(g);
        refresh_saved();
        g = SAVED.lock().unwrap_or_else(|e| e.into_inner());
    }
    g.as_ref().is_some_and(|s| s.contains(&hash(url)))
}

/// Recomprime una página: la achica al ancho de lectura y, si es blanco y negro, la guarda en grises.
pub fn shrink(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let (w, h) = (img.width(), img.height());
    let scale = (MAX_W as f32 / w as f32).min(MAX_H as f32 / h as f32).min(1.0);
    let img = if scale < 0.999 { img.resize((w as f32 * scale).round() as u32, (h as f32 * scale).round() as u32, image::imageops::FilterType::Triangle) } else { img };
    let rgb = img.to_rgb8();
    // ¿tiene color? se mira una muestra de píxeles
    let (mut colored, mut seen) = (0u32, 0u32);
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
    if gray {
        let g = image::DynamicImage::ImageRgb8(rgb).to_luma8();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, Q_GRAY).encode_image(&g).map_err(|e| e.to_string())?;
    } else {
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, Q_COLOR).encode_image(&rgb).map_err(|e| e.to_string())?;
    }
    // si quedó más grande que el original, se guarda el original
    if out.len() >= bytes.len() {
        return Ok(bytes.to_vec());
    }
    Ok(out)
}

/// Baja un capítulo entero y lo guarda achicado. Devuelve lo que ocupa.
fn download(url: &str, st: &Arc<Mutex<Status>>) -> Result<u64, String> {
    let dest = file_for(url);
    std::fs::create_dir_all(root()).map_err(|e| e.to_string())?;
    let pages = crate::sources::pages(url)?;
    let tmp = dest.with_extension("tmp");
    let f = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
    let mut z = zip::ZipWriter::new(f);
    // ya son JPEG: comprimir el zip no ahorra nada y gasta batería
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let (mut before, mut after) = (0u64, 0u64);
    let fail = |z: zip::ZipWriter<std::fs::File>, e: String| {
        drop(z);
        let _ = std::fs::remove_file(&tmp);
        Err(e)
    };
    for (k, u) in pages.iter().enumerate() {
        st.lock().unwrap_or_else(|e| e.into_inner()).page = (k + 1, pages.len());
        let raw = crate::net::get_bytes(u).or_else(|_| {
            std::thread::sleep(Duration::from_secs(2));
            crate::net::get_bytes(u)
        });
        let raw = match raw {
            Ok(b) => b,
            Err(e) => return fail(z, e),
        };
        let small = shrink(&raw).unwrap_or_else(|_| raw.clone());
        before += raw.len() as u64;
        after += small.len() as u64;
        if let Err(e) = z.start_file(format!("{:04}.jpg", k + 1), opts).map_err(|e| e.to_string()).and_then(|_| z.write_all(&small).map_err(|e| e.to_string())) {
            return fail(z, e);
        }
    }
    z.finish().map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &dest).map_err(|e| e.to_string())?;
    st.lock().unwrap_or_else(|e| e.into_inner()).saved += before.saturating_sub(after);
    Ok(after)
}

#[derive(Clone, Default, PartialEq)]
pub struct Plan {
    /// Capítulos a tener bajados, en orden: (dirección, "Título · EP.n").
    pub chapters: Vec<(String, String)>,
    /// El capítulo abierto (no se borra aunque lo termines).
    pub open: Option<String>,
    pub limit_mb: u32,
    pub on: bool,
    pub wifi_only: bool,
}

#[derive(Clone, Default)]
pub struct Status {
    /// Lo que se está bajando ahora.
    pub busy: String,
    pub page: (usize, usize),
    pub have: usize,
    pub want: usize,
    pub bytes: u64,
    /// Lo que se ahorró achicando las páginas.
    pub saved: u64,
    pub full: bool,
    /// En pausa por no haber Wi-Fi (con "solo con Wi-Fi").
    pub no_wifi: bool,
    /// En pausa un rato: ya bajó el tope de capítulos de esta hora (para no cargar a los sitios).
    pub paced: bool,
    pub last_error: String,
}

pub struct Offline {
    tx: Sender<Plan>,
    status: Arc<Mutex<Status>>,
    last: Plan,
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
        Offline { tx, status, last: Plan { limit_mb: u32::MAX, ..Default::default() } }
    }

    /// Manda el plan nuevo (solo si cambió).
    pub fn send(&mut self, plan: Plan) {
        if plan != self.last {
            self.last = plan.clone();
            let _ = self.tx.send(plan);
        }
    }

    pub fn status(&self) -> Status {
        self.status.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Borra todo lo bajado.
    pub fn clear_all(&mut self) {
        let _ = std::fs::remove_dir_all(root());
        refresh_saved();
        self.last = Plan { limit_mb: u32::MAX, ..Default::default() };
    }
}

fn dir_size() -> u64 {
    std::fs::read_dir(root()).map(|rd| rd.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "cbz")).map(|e| e.metadata().map(|m| m.len()).unwrap_or(0)).sum()).unwrap_or(0)
}

/// Borra lo que ya no hace falta: lo leído (lo que salió del plan) y lo que quedó a medias.
fn cleanup(plan: &Plan) {
    let keep: HashSet<String> = plan.chapters.iter().map(|(u, _)| hash(u)).chain(plan.open.iter().map(|u| hash(u))).collect();
    for e in std::fs::read_dir(root()).map(|rd| rd.flatten().collect::<Vec<_>>()).unwrap_or_default() {
        let p = e.path();
        let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let ext = p.extension().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
        if (ext == "cbz" || ext == "tmp") && !keep.contains(&stem) {
            let _ = std::fs::remove_file(&p);
        }
    }
}

/// Si ya no entra, se borran los del final del plan (los que vas a leer más tarde) hasta que entre.
fn trim(plan: &Plan, limit: u64) -> u64 {
    let mut used = dir_size();
    for (u, _) in plan.chapters.iter().rev() {
        if used <= limit {
            break;
        }
        if Some(u) == plan.open.as_ref() {
            continue;
        }
        if let Some(p) = local(u) {
            used = used.saturating_sub(p.metadata().map(|m| m.len()).unwrap_or(0));
            let _ = std::fs::remove_file(p);
        }
    }
    used
}

fn worker(rx: Receiver<Plan>, st: Arc<Mutex<Status>>, ctx: eframe::egui::Context) {
    let mut plan = Plan::default();
    let mut failed: HashSet<String> = HashSet::new();
    let mut did = false;
    let mut done_at = std::collections::VecDeque::new();
    loop {
        let wait = if did { Duration::from_millis(1200) } else { Duration::from_secs(15) };
        match rx.recv_timeout(wait) {
            Ok(p) => plan = p,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => return,
        }
        while let Ok(p) = rx.try_recv() {
            plan = p;
        }
        did = false;
        if !plan.chapters.is_empty() || plan.open.is_some() {
            cleanup(&plan);
        }
        let limit = plan.limit_mb as u64 * 1024 * 1024;
        let used = trim(&plan, limit);
        refresh_saved();
        let wifi_ok = !plan.wifi_only || !crate::platform::metered();
        {
            let mut s = st.lock().unwrap_or_else(|e| e.into_inner());
            s.bytes = used;
            s.have = plan.chapters.iter().filter(|(u, _)| local(u).is_some()).count();
            s.want = plan.chapters.len();
            s.no_wifi = plan.on && !wifi_ok;
        }
        ctx.request_repaint();
        if !plan.on || !wifi_ok {
            continue;
        }
        let Some((url, label)) = plan.chapters.iter().find(|(u, _)| local(u).is_none() && !failed.contains(u)).cloned() else { continue };
        let paced = over_pace(&mut done_at);
        st.lock().unwrap_or_else(|e| e.into_inner()).paced = paced;
        if paced {
            continue;
        }
        // ¿entra? (se calcula con lo que pesa un capítulo promedio de los que ya hay)
        let have = st.lock().unwrap_or_else(|e| e.into_inner()).have.max(1) as u64;
        let avg = if used > 0 { used / have } else { 6 * 1024 * 1024 };
        if used + avg > limit {
            st.lock().unwrap_or_else(|e| e.into_inner()).full = true;
            continue;
        }
        while HOLD.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(400));
        }
        {
            let mut s = st.lock().unwrap_or_else(|e| e.into_inner());
            s.busy = label.clone();
            s.page = (0, 0);
            s.full = false;
        }
        ctx.request_repaint();
        match download(&url, &st) {
            Ok(_) => {
                did = true;
                done_at.push_back(std::time::Instant::now());
            }
            Err(e) => {
                failed.insert(url.clone());
                st.lock().unwrap_or_else(|e| e.into_inner()).last_error = format!("{label}: {e}");
            }
        }
        st.lock().unwrap_or_else(|e| e.into_inner()).busy.clear();
        refresh_saved();
        ctx.request_repaint();
    }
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
    fn achica_y_pasa_a_grises() {
        // como un escaneo: grises con grano (así se parece a una página de verdad)
        let img = image::RgbImage::from_fn(2400, 3400, |x, y| {
            let n = ((x.wrapping_mul(2654435761) ^ y.wrapping_mul(40503)) >> 7) % 60;
            let v = (((x / 30 + y / 45) % 2) * 160 + n) as u8;
            image::Rgb([v, v, v])
        });
        let mut png = vec![];
        img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let small = super::shrink(&png).unwrap();
        let back = image::load_from_memory(&small).unwrap();
        assert_eq!(back.width(), 1200);
        assert!(matches!(back, image::DynamicImage::ImageLuma8(_)));
        assert!(small.len() < png.len());
    }
}
