//! Tus archivos en el teléfono: carpetas con .cbz/.zip, .cbr/.rar, .pdf o imágenes sueltas.
//!
//! Direcciones que usa Panel para no mezclarlas con las de internet:
//! - serie: `local:/ruta/de/la/carpeta` (o del archivo suelto)
//! - capítulo: `local:/ruta/del/archivo.cbz` (o de la carpeta con imágenes)
//! - página: `zip:/ruta.cbz!entrada.jpg`, `rar:/ruta.cbr!entrada.jpg`, `pdf:/ruta.pdf!3`, `img:/ruta/imagen.jpg`
use crate::i18n::{self, tf};
use crate::sources::ChapterRef;
use std::cmp::Ordering;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

const IMG: [&str; 6] = ["jpg", "jpeg", "png", "webp", "gif", "bmp"];

/// Lo más que puede pesar una página (más que esto no es una página, es un archivo dañado).
const MAX_PAGE_BYTES: u64 = 200 << 20;

/// Una serie encontrada en tus carpetas.
pub struct Found {
    pub title: String,
    pub url: String,
    pub cover: String,
    pub chapters: Vec<ChapterRef>,
}

pub fn is_local(url: &str) -> bool {
    url.starts_with("local:") || url.starts_with("zip:") || url.starts_with("rar:") || url.starts_with("pdf:") || url.starts_with("img:")
}

/// Dónde arranca el explorador de carpetas.
pub fn start_dir() -> PathBuf {
    if cfg!(target_os = "android") {
        PathBuf::from("/storage/emulated/0")
    } else {
        std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
    }
}

fn ext(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

pub fn is_image_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    IMG.iter().any(|e| lower.ends_with(&format!(".{e}"))) && !lower.contains("__macosx") && !lower.rsplit(['/', '\\']).next().unwrap_or("").starts_with('.')
}

/// ¿Es un capítulo? (archivo que Panel lee o carpeta con imágenes)
fn is_chapter(p: &Path) -> bool {
    if p.is_dir() {
        return dir_has_images(p);
    }
    matches!(ext(p).as_str(), "cbz" | "zip" | "cbr" | "rar" | "pdf")
}

fn dir_has_images(p: &Path) -> bool {
    fs::read_dir(p).map(|rd| rd.flatten().any(|e| e.path().is_file() && is_image_name(&e.file_name().to_string_lossy()))).unwrap_or(false)
}

/// ¿Es un RAR de verdad? Muchos .cbr son en realidad un ZIP (y al revés): se mira cómo empieza el archivo.
fn is_rar(p: &Path) -> bool {
    let mut b = [0u8; 4];
    fs::File::open(p).and_then(|mut f| f.read_exact(&mut b)).is_ok() && &b == b"Rar!"
}

/// El lector de RAR no se puede usar desde dos hilos a la vez.
static RAR: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn rar_names(p: &Path) -> Result<Vec<String>, String> {
    let _turn = RAR.lock().unwrap_or_else(|e| e.into_inner());
    let mut v = vec![];
    for e in unrar::Archive::new(p).open_for_listing().map_err(|e| e.to_string())? {
        let e = e.map_err(|e| e.to_string())?;
        let n = e.filename.to_string_lossy().to_string();
        if e.is_file() && is_image_name(&n) {
            v.push(n);
        }
    }
    Ok(v)
}

fn rar_read(p: &Path, name: &str) -> Result<Vec<u8>, String> {
    let _turn = RAR.lock().unwrap_or_else(|e| e.into_inner());
    let mut arc = unrar::Archive::new(p).open_for_processing().map_err(|e| e.to_string())?;
    while let Some(h) = arc.read_header().map_err(|e| e.to_string())? {
        if h.entry().filename.to_string_lossy() == name {
            if h.entry().unpacked_size as u64 > MAX_PAGE_BYTES {
                return Err(i18n::tr("archivo dañado").into());
            }
            return h.read().map(|(data, _)| data).map_err(|e| e.to_string());
        }
        arc = h.skip().map_err(|e| e.to_string())?;
    }
    Err(i18n::tr("no encontré la página en el .cbr").into())
}

fn stem(p: &Path) -> String {
    p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()
}

/// Orden "natural": "Cap 2" va antes que "Cap 10".
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut ai, mut bi) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (ai.peek().copied(), bi.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let mut na = String::new();
                while let Some(c) = ai.peek().copied().filter(|c| c.is_ascii_digit()) {
                    na.push(c);
                    ai.next();
                }
                let mut nb = String::new();
                while let Some(c) = bi.peek().copied().filter(|c| c.is_ascii_digit()) {
                    nb.push(c);
                    bi.next();
                }
                let (ta, tb) = (na.trim_start_matches('0'), nb.trim_start_matches('0'));
                let o = ta.len().cmp(&tb.len()).then(ta.cmp(tb));
                if o != Ordering::Equal {
                    return o;
                }
            }
            (Some(x), Some(y)) => {
                let o = x.to_lowercase().cmp(y.to_lowercase());
                if o != Ordering::Equal {
                    return o;
                }
                ai.next();
                bi.next();
            }
        }
    }
}

fn chapter(p: &Path, name: String) -> ChapterRef {
    ChapterRef { name, url: format!("local:{}", p.to_string_lossy()), date: String::new() }
}

/// Recorre tus carpetas. Cada subcarpeta es una serie; adentro, cada .cbz/.zip/.pdf o subcarpeta con
/// imágenes es un capítulo (también "Tomo 1 › Cap 3"). Una carpeta con imágenes sueltas es una serie de
/// un capítulo, y un .cbz/.pdf suelto también.
pub fn scan(dirs: &[String]) -> (Vec<Found>, Vec<String>) {
    let mut out = Vec::new();
    // las carpetas que se pudieron leer (si falta el permiso, de las otras no se borra nada)
    let mut readable = vec![];
    for root_s in dirs {
        let root = Path::new(root_s);
        if fs::read_dir(root).is_ok() {
            readable.push(root_s.clone());
        }
        // la carpeta elegida puede ser directamente una serie
        let mut tops: Vec<PathBuf> = fs::read_dir(root).map(|rd| rd.flatten().map(|e| e.path()).collect()).unwrap_or_default();
        if dir_has_images(root) {
            tops = vec![root.to_path_buf()];
        }
        for p in tops {
            let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            if name.starts_with('.') {
                continue;
            }
            let mut chapters: Vec<ChapterRef> = vec![];
            if p.is_dir() {
                for c in fs::read_dir(&p).map(|rd| rd.flatten().map(|e| e.path()).collect::<Vec<_>>()).unwrap_or_default() {
                    if is_chapter(&c) {
                        chapters.push(chapter(&c, stem(&c)));
                    } else if c.is_dir() {
                        let tomo = c.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        for cc in fs::read_dir(&c).map(|rd| rd.flatten().map(|e| e.path()).collect::<Vec<_>>()).unwrap_or_default() {
                            if is_chapter(&cc) {
                                chapters.push(chapter(&cc, format!("{tomo} › {}", stem(&cc))));
                            }
                        }
                    }
                }
                if chapters.is_empty() && dir_has_images(&p) {
                    chapters.push(chapter(&p, name.clone()));
                }
            } else if is_chapter(&p) {
                chapters.push(chapter(&p, stem(&p)));
            }
            if chapters.is_empty() {
                continue;
            }
            chapters.sort_by(|a, b| natural_cmp(&a.name, &b.name));
            let title = if p.is_dir() { name } else { stem(&p) };
            // la portada: la primera página del primer capítulo
            let cover = first_page(&chapters[0].url);
            out.push(Found { title, url: format!("local:{}", p.to_string_lossy()), cover, chapters });
        }
    }
    out.sort_by(|a, b| natural_cmp(&a.title, &b.title));
    (out, readable)
}

/// La primera página de un capítulo (para la portada). De un PDF no hace falta abrirlo: siempre es la 0.
fn first_page(chapter_url: &str) -> String {
    let path = chapter_url.trim_start_matches("local:");
    if ext(Path::new(path)) == "pdf" {
        return format!("pdf:{path}!0");
    }
    pages(chapter_url).ok().and_then(|v| v.into_iter().next()).unwrap_or_default()
}

/// Las páginas de un capítulo, en orden.
pub fn pages(chapter_url: &str) -> Result<Vec<String>, String> {
    let path = PathBuf::from(chapter_url.trim_start_matches("local:"));
    let mut v: Vec<String> = if path.is_dir() {
        let mut names: Vec<String> = fs::read_dir(&path)
            .map_err(|e| e.to_string())?
            .flatten()
            .filter(|e| e.path().is_file())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| is_image_name(n))
            .collect();
        names.sort_by(|a, b| natural_cmp(a, b));
        names.into_iter().map(|n| format!("img:{}", path.join(n).to_string_lossy())).collect()
    } else {
        match ext(&path).as_str() {
            "cbz" | "zip" | "cbr" | "rar" if is_rar(&path) => {
                let mut names = rar_names(&path)?;
                names.sort_by(|a, b| natural_cmp(a, b));
                names.into_iter().map(|n| format!("rar:{}!{n}", path.to_string_lossy())).collect()
            }
            "cbz" | "zip" | "cbr" | "rar" => {
                let f = fs::File::open(&path).map_err(|e| e.to_string())?;
                let z = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
                let mut names: Vec<String> = z.file_names().filter_map(|r| r.ok()).filter(|n| is_image_name(n)).map(|s| s.to_string()).collect();
                names.sort_by(|a, b| natural_cmp(a, b));
                names.into_iter().map(|n| format!("zip:{}!{n}", path.to_string_lossy())).collect()
            }
            "pdf" => (0..crate::pdf::page_count(&path)?).map(|k| format!("pdf:{}!{k}", path.to_string_lossy())).collect(),
            other => return Err(tf!("los .{other} todavía no se leen en el teléfono", ".{other} files can't be read on the phone yet")),
        }
    };
    v.dedup();
    if v.is_empty() {
        return Err(i18n::tr("Este capítulo no tiene imágenes").into());
    }
    Ok(v)
}

/// Los bytes de una página.
pub fn read(id: &str) -> Result<Vec<u8>, String> {
    if let Some(p) = id.strip_prefix("img:") {
        return fs::read(p).map_err(|e| e.to_string());
    }
    if let Some(rest) = id.strip_prefix("zip:") {
        let (path, entry) = rest.rsplit_once('!').ok_or(i18n::tr("página rara"))?;
        let f = fs::File::open(path).map_err(|e| e.to_string())?;
        let mut z = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
        let mut e = z.by_name(entry).map_err(|e| e.to_string())?;
        // el tamaño anotado en el archivo puede ser cualquiera si está dañado: no se reserva a ciegas
        let mut buf = Vec::with_capacity((e.size() as usize).min(32 << 20));
        (&mut e).take(MAX_PAGE_BYTES).read_to_end(&mut buf).map_err(|e| e.to_string())?;
        return Ok(buf);
    }
    if let Some(rest) = id.strip_prefix("rar:") {
        let (path, entry) = rest.rsplit_once('!').ok_or(i18n::tr("página rara"))?;
        return rar_read(Path::new(path), entry);
    }
    if let Some(rest) = id.strip_prefix("pdf:") {
        let (path, k) = rest.rsplit_once('!').ok_or(i18n::tr("página rara"))?;
        return crate::pdf::page_image(Path::new(path), k.parse().map_err(|_| i18n::tr("página rara"))?);
    }
    Err(i18n::tr("no es un archivo de tu teléfono").into())
}

/// Las subcarpetas de una carpeta (para el explorador) y cuántos archivos para leer tiene.
pub fn list_dir(p: &Path) -> (Vec<PathBuf>, usize) {
    let mut dirs = vec![];
    let mut books = 0;
    for e in fs::read_dir(p).map(|rd| rd.flatten().collect::<Vec<_>>()).unwrap_or_default() {
        let path = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            dirs.push(path);
        } else if is_chapter(&path) || is_image_name(&name) {
            books += 1;
        }
    }
    dirs.sort_by(|a, b| natural_cmp(&a.to_string_lossy(), &b.to_string_lossy()));
    (dirs, books)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lee_un_cbz() {
        let dir = std::env::temp_dir().join("panel-local-test");
        let _ = fs::remove_dir_all(&dir);
        let serie = dir.join("Mi Manga");
        fs::create_dir_all(&serie).unwrap();
        let mut img = vec![];
        image::RgbImage::from_pixel(4, 6, image::Rgb([10, 20, 30])).write_to(&mut std::io::Cursor::new(&mut img), image::ImageFormat::Png).unwrap();
        for cap in ["Cap 10", "Cap 2"] {
            let f = fs::File::create(serie.join(format!("{cap}.cbz"))).unwrap();
            let mut z = zip::ZipWriter::new(f);
            for k in [2, 1] {
                z.start_file(format!("{k}.png"), zip::write::SimpleFileOptions::default()).unwrap();
                std::io::Write::write_all(&mut z, &img).unwrap();
            }
            z.finish().unwrap();
        }
        let (found, ok) = scan(&[dir.to_string_lossy().to_string()]);
        assert_eq!(ok.len(), 1);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].title, "Mi Manga");
        assert_eq!(found[0].chapters[0].name, "Cap 2");
        let p = pages(&found[0].chapters[0].url).unwrap();
        assert_eq!(p.len(), 2);
        assert!(p[0].ends_with("!1.png"));
        assert_eq!(read(&p[0]).unwrap(), img);
        assert!(!found[0].cover.is_empty());
    }
}
