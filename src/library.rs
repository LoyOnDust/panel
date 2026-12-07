//! Escaneo de la carpeta de mangas y lectura de páginas (.cbz/.zip y carpetas de imágenes).
use crate::i18n::{self, tf};
use std::cmp::Ordering;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Zip,
    Folder,
    Rar,
    /// Capítulo de WeebCentral (la ruta es la dirección web).
    Web,
    /// PDF: cada página se saca como imagen.
    Pdf,
    /// Formato reconocido pero que todavía no se puede abrir.
    Pending(&'static str),
}

#[derive(Clone, Debug)]
pub struct Chapter {
    pub name: String,
    pub path: PathBuf,
    pub kind: Kind,
}

impl Chapter {
    /// Número para mostrar como "EP.n": el primer número del nombre, o la posición.
    pub fn number(&self, idx: usize) -> String {
        // "Tomo 2 › Cap 14" → se numera por el capítulo, no por el tomo
        let base = self.name.rsplit('›').next().unwrap_or(&self.name);
        let digits: String = base
            .chars()
            .skip_while(|c| !c.is_ascii_digit())
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        let d = digits.trim_end_matches('.');
        if d.is_empty() {
            return (idx + 1).to_string();
        }
        let t = d.trim_start_matches('0');
        if t.is_empty() || t.starts_with('.') {
            format!("0{t}")
        } else {
            t.to_string()
        }
    }
}

#[derive(Clone, Debug)]
pub struct Series {
    pub key: String,
    pub title: String,
    pub path: PathBuf,
    pub chapters: Vec<Chapter>,
    /// Imagen de portada propia (cover.jpg, portada.png, folder.jpg…) si la carpeta la tiene.
    pub cover: Option<PathBuf>,
}

/// Busca una imagen de portada puesta a mano en la carpeta de la serie.
fn cover_file(dir: &Path) -> Option<PathBuf> {
    let rd = fs::read_dir(dir).ok()?;
    let mut best: Option<PathBuf> = None;
    for e in rd.flatten() {
        let p = e.path();
        let n = stem(&p).to_lowercase();
        if p.is_file() && is_image_name(&e.file_name().to_string_lossy()) && ["cover", "portada", "folder", "poster", "tapa"].contains(&n.as_str()) {
            best = Some(p);
            break;
        }
    }
    best
}

const IMG: [&str; 7] = ["jpg", "jpeg", "png", "webp", "gif", "bmp", "jfif"];

fn ext(p: &Path) -> String {
    p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase()
}

pub fn is_image_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    IMG.iter().any(|e| lower.ends_with(&format!(".{e}")))
        && !lower.contains("__macosx")
        && !lower.rsplit(['/', '\\']).next().unwrap_or("").starts_with('.')
}

fn chapter_kind(p: &Path) -> Option<Kind> {
    if p.is_dir() {
        return if dir_has_images(p) { Some(Kind::Folder) } else { None };
    }
    match ext(p).as_str() {
        "cbz" | "zip" => Some(Kind::Zip),
        "cbr" | "rar" => Some(Kind::Rar),
        "pdf" => Some(Kind::Pdf),
        _ => None,
    }
}

fn dir_has_images(p: &Path) -> bool {
    fs::read_dir(p)
        .map(|rd| rd.flatten().any(|e| e.path().is_file() && is_image_name(&e.file_name().to_string_lossy())))
        .unwrap_or(false)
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

/// Recorre las carpetas de la biblioteca. Cada subcarpeta es una serie; adentro,
/// cada .cbz/.zip/.cbr/.pdf o subcarpeta con imágenes es un capítulo. Una carpeta
/// que tiene imágenes sueltas es una serie de un solo capítulo, y un .cbz suelto
/// en la raíz también.
pub fn scan(dirs: &[PathBuf], web: &[crate::store::WebSeries]) -> Vec<Series> {
    let mut out = Vec::new();
    for w in web {
        out.push(Series {
            key: w.url.clone(),
            title: w.title.clone(),
            path: PathBuf::new(),
            chapters: w.chapters.iter().map(|c| Chapter { name: c.name.clone(), path: PathBuf::from(&c.url), kind: Kind::Web }).collect(),
            cover: None,
        });
    }
    for root in dirs {
        let Ok(rd) = fs::read_dir(root) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            if p.is_dir() {
                let cover = cover_file(&p);
                let mut chapters: Vec<Chapter> = Vec::new();
                for c in fs::read_dir(&p).map(|rd| rd.flatten().collect::<Vec<_>>()).unwrap_or_default() {
                    let cp = c.path();
                    if let Some(kind) = chapter_kind(&cp) {
                        chapters.push(Chapter { name: stem(&cp), path: cp, kind });
                    } else if cp.is_dir() {
                        // carpeta de tomo/libro con capítulos adentro: "Tomo 1 › Cap 3"
                        let tomo = c.file_name().to_string_lossy().to_string();
                        for cc in fs::read_dir(&cp).map(|rd| rd.flatten().collect::<Vec<_>>()).unwrap_or_default() {
                            let ccp = cc.path();
                            if let Some(kind) = chapter_kind(&ccp) {
                                chapters.push(Chapter { name: format!("{tomo} › {}", stem(&ccp)), path: ccp, kind });
                            }
                        }
                    }
                }
                if chapters.is_empty() && dir_has_images(&p) {
                    chapters.push(Chapter { name: name.clone(), path: p.clone(), kind: Kind::Folder });
                }
                if chapters.is_empty() {
                    continue;
                }
                chapters.sort_by(|a, b| natural_cmp(&a.name, &b.name));
                out.push(Series { key: p.to_string_lossy().to_string(), title: name, path: p, chapters, cover });
            } else if let Some(kind) = chapter_kind(&p) {
                let title = stem(&p);
                out.push(Series {
                    key: p.to_string_lossy().to_string(),
                    title: title.clone(),
                    path: p.clone(),
                    chapters: vec![Chapter { name: title, path: p, kind }],
                    cover: None,
                });
            }
        }
    }
    out.sort_by(|a, b| natural_cmp(&a.title, &b.title));
    out
}

/// Lista las páginas de un capítulo, en orden natural.
pub fn list_pages(ch: &Chapter) -> Result<Vec<String>, String> {
    let mut names = match ch.kind {
        Kind::Zip => {
            let f = fs::File::open(&ch.path).map_err(|e| e.to_string())?;
            let z = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
            z.file_names().filter_map(|r| r.ok()).filter(|n| is_image_name(n)).map(|s| s.to_string()).collect::<Vec<_>>()
        }
        Kind::Folder => fs::read_dir(&ch.path)
            .map_err(|e| e.to_string())?
            .flatten()
            .filter(|e| e.path().is_file())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| is_image_name(n))
            .collect(),
        Kind::Rar => {
            let mut v = vec![];
            for e in unrar::Archive::new(&ch.path).open_for_listing().map_err(|e| e.to_string())? {
                let e = e.map_err(|e| e.to_string())?;
                let n = e.filename.to_string_lossy().to_string();
                if e.is_file() && is_image_name(&n) {
                    v.push(n);
                }
            }
            v
        }
        Kind::Web => {
            // si está bajado, se lee del disco (sirve sin internet)
            let url = ch.path.to_string_lossy();
            if let Some(local) = crate::offline::local(&url) {
                let f = fs::File::open(&local).map_err(|e| e.to_string())?;
                let z = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
                let mut v: Vec<String> = z.file_names().filter_map(|r| r.ok()).map(|s| format!("offline:{s}")).collect();
                v.sort();
                return Ok(v);
            }
            return crate::net::wc_pages(&url);
        }
        Kind::Pdf => (1..=crate::pdf::page_count(&ch.path)?).map(|k| format!("pagina-{k:04}")).collect(),
        Kind::Pending(fmt) => return Err(tf!("Los {fmt} llegan en la próxima versión", "{fmt} files are coming in the next version")),
    };
    names.sort_by(|a, b| natural_cmp(a, b));
    if names.is_empty() {
        return Err(i18n::tr("Este capítulo no tiene imágenes").into());
    }
    Ok(names)
}

pub fn read_page(ch: &Chapter, name: &str) -> Result<Vec<u8>, String> {
    match ch.kind {
        Kind::Zip => {
            let f = fs::File::open(&ch.path).map_err(|e| e.to_string())?;
            let mut z = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
            let mut entry = z.by_name(name).map_err(|e| e.to_string())?;
            let mut buf = Vec::with_capacity(entry.size() as usize);
            entry.read_to_end(&mut buf).map_err(|e| e.to_string())?;
            Ok(buf)
        }
        Kind::Folder => fs::read(ch.path.join(name)).map_err(|e| e.to_string()),
        Kind::Rar => {
            let mut arc = unrar::Archive::new(&ch.path).open_for_processing().map_err(|e| e.to_string())?;
            while let Some(h) = arc.read_header().map_err(|e| e.to_string())? {
                if h.entry().filename.to_string_lossy() == name {
                    let (data, _) = h.read().map_err(|e| e.to_string())?;
                    return Ok(data);
                }
                arc = h.skip().map_err(|e| e.to_string())?;
            }
            Err(i18n::tr("no encontré la página en el .cbr").into())
        }
        Kind::Web => match name.strip_prefix("offline:") {
            Some(entry) => {
                let local = crate::offline::local(&ch.path.to_string_lossy()).ok_or(i18n::tr("el capítulo bajado ya no está"))?;
                let f = fs::File::open(&local).map_err(|e| e.to_string())?;
                let mut z = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
                let mut e = z.by_name(entry).map_err(|e| e.to_string())?;
                let mut buf = Vec::with_capacity(e.size() as usize);
                e.read_to_end(&mut buf).map_err(|e| e.to_string())?;
                Ok(buf)
            }
            None => crate::net::get_bytes(name),
        },
        Kind::Pdf => {
            let k: usize = name.trim_start_matches("pagina-").parse().map_err(|_| i18n::tr("página rara"))?;
            crate::pdf::page_image(&ch.path, k.saturating_sub(1))
        }
        Kind::Pending(fmt) => Err(tf!("{fmt} todavía no", "{fmt} not yet")),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn tomos() {
        let s = super::scan(&[std::path::PathBuf::from("/tmp/libt")], &[]);
        assert_eq!(s.len(), 1);
        let names: Vec<_> = s[0].chapters.iter().map(|c| c.name.clone()).collect();
        assert_eq!(names, ["Libro 1 › Capitulo 1", "Libro 1 › Capitulo 2", "Libro 2 › Capitulo 1", "Libro 2 › Capitulo 2"]);
        assert!(s[0].cover.is_some());
        assert_eq!(s[0].chapters[3].number(3), "2");
    }
}
