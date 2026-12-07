//! Música de tu compu: lee carpetas (mp3, flac, m4a, ogg, wav), sus etiquetas y tapas,
//! y la ordena en álbumes y carpetas. Lo leído se guarda en %APPDATA%\Panel\musica-local.json
//! para que la próxima vez arranque al toque (solo se vuelven a leer los archivos que cambiaron).
use crate::i18n::tf;
use crate::music::{SavedList, Track};
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::tag::Accessor;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

pub const EXTS: [&str; 7] = ["mp3", "flac", "m4a", "aac", "ogg", "wav", "oga"];

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Song {
    pub path: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub track: u32,
    pub secs: u32,
    /// Tapa guardada (o la imagen de la carpeta); vacío si no tiene.
    pub cover: String,
    pub mtime: u64,
}

impl Song {
    pub fn track(&self) -> Track {
        Track {
            id: format!("file:{}", self.path),
            title: self.title.clone(),
            channel: self.artist.clone(),
            secs: self.secs,
            thumb: if self.cover.is_empty() { String::new() } else { format!("file:{}", self.cover) },
        }
    }

    fn folder(&self) -> String {
        Path::new(&self.path).parent().map(|p| p.display().to_string()).unwrap_or_default()
    }
}

fn cache_path() -> PathBuf {
    crate::music::data_dir().join("musica-local.json")
}

fn covers_dir() -> PathBuf {
    crate::music::data_dir().join("tapas-musica")
}

pub fn load_cache() -> Vec<Song> {
    std::fs::read_to_string(cache_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn mtime(p: &Path) -> u64 {
    std::fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0)
}

fn fnv(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

fn is_audio(p: &Path) -> bool {
    p.extension().map(|e| e.to_string_lossy().to_lowercase()).is_some_and(|e| EXTS.contains(&e.as_str()))
}

/// Imagen de tapa suelta en la carpeta (cover.jpg, folder.png…).
fn folder_cover(dir: &Path) -> Option<PathBuf> {
    let rd = std::fs::read_dir(dir).ok()?;
    let mut imgs: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| crate::library::is_image_name(&p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default())).collect();
    imgs.sort();
    let pref = ["cover", "folder", "front", "album", "portada", "tapa"];
    imgs.iter().find(|p| p.file_stem().is_some_and(|s| pref.iter().any(|k| s.to_string_lossy().to_lowercase().starts_with(k)))).cloned().or_else(|| imgs.first().cloned())
}

/// Lee un archivo: etiquetas, duración y tapa (si trae una adentro, se guarda una vez por álbum).
fn read_song(p: &Path) -> Song {
    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let folder = p.parent().and_then(|d| d.file_name()).map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let mut s = Song { path: p.display().to_string(), title: stem.clone(), album: folder, mtime: mtime(p), ..Default::default() };
    if let Ok(f) = lofty::read_from_path(p) {
        s.secs = f.properties().duration().as_secs() as u32;
        if let Some(tag) = f.primary_tag().or_else(|| f.first_tag()) {
            if let Some(t) = tag.title().filter(|t| !t.trim().is_empty()) {
                s.title = t.trim().to_string();
            }
            if let Some(a) = tag.artist().filter(|t| !t.trim().is_empty()) {
                s.artist = a.trim().to_string();
            }
            if let Some(a) = tag.album().filter(|t| !t.trim().is_empty()) {
                s.album = a.trim().to_string();
            }
            s.track = tag.track().unwrap_or(0);
            if let Some(pic) = tag.pictures().first() {
                let out = covers_dir().join(format!("{}.img", fnv(&format!("{}|{}", s.artist.to_lowercase(), s.album.to_lowercase()))));
                if !out.exists() {
                    let _ = std::fs::create_dir_all(covers_dir());
                    let _ = std::fs::write(&out, pic.data());
                }
                s.cover = out.display().to_string();
            }
        }
    }
    // "Artista - Tema" en el nombre del archivo, si no tenía etiquetas
    if s.artist.is_empty() {
        if let Some((a, t)) = stem.split_once(" - ") {
            s.artist = a.trim().to_string();
            if s.title == stem {
                s.title = t.trim().to_string();
            }
        }
    }
    if s.cover.is_empty() {
        if let Some(c) = p.parent().and_then(folder_cover) {
            s.cover = c.display().to_string();
        }
    }
    s
}

/// Recorre las carpetas y devuelve todos los temas (reusa lo ya leído si el archivo no cambió).
/// `skip` son nombres (sin extensión) que no van: los temas que Panel bajó de YouTube.
pub fn scan(dirs: &[PathBuf], skip: &HashSet<String>, progress: impl Fn(usize)) -> Vec<Song> {
    let old: HashMap<String, Song> = load_cache().into_iter().map(|s| (s.path.clone(), s)).collect();
    let mut files = vec![];
    for d in dirs {
        walk(d, 0, &mut files);
    }
    let mut out = vec![];
    for (k, f) in files.iter().enumerate() {
        if f.file_stem().is_some_and(|s| skip.contains(&s.to_string_lossy().to_string())) {
            continue;
        }
        let key = f.display().to_string();
        let mt = mtime(f);
        let song = match old.get(&key) {
            Some(s) if s.mtime == mt => s.clone(),
            _ => read_song(f),
        };
        out.push(song);
        if k % 25 == 0 {
            progress(k);
        }
    }
    out.sort_by(|a, b| (a.artist.to_lowercase(), a.album.to_lowercase(), a.track, a.title.to_lowercase()).cmp(&(b.artist.to_lowercase(), b.album.to_lowercase(), b.track, b.title.to_lowercase())));
    if let Ok(j) = serde_json::to_string(&out) {
        let _ = std::fs::write(cache_path(), j);
    }
    out
}

fn walk(d: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > 8 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(d) else { return };
    let mut v: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    v.sort();
    for p in v {
        if p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')) {
            continue;
        }
        if p.is_dir() {
            walk(&p, depth + 1, out);
        } else if is_audio(&p) {
            out.push(p);
        }
    }
}

/// Las "playlists" de lo local: todo, cada álbum y cada carpeta. url = "local:…".
pub fn lists(songs: &[Song]) -> Vec<SavedList> {
    if songs.is_empty() {
        return vec![];
    }
    let mut v = vec![SavedList { name: tf!("Todos tus temas · {}", "All your tracks · {}", songs.len()), url: "local:all".into() }];
    let mut albums: BTreeMap<String, usize> = BTreeMap::new();
    for s in songs {
        *albums.entry(album_key(s)).or_default() += 1;
    }
    for (k, n) in albums {
        v.push(SavedList { name: format!("{} · {n}", k.replace('\u{1}', " — ")), url: format!("local:album:{k}") });
    }
    // carpetas: solo las que no son ya un álbum entero (mezclas, sueltos, temas sin etiquetas)
    let mut folders: BTreeMap<String, Vec<&Song>> = BTreeMap::new();
    for s in songs {
        folders.entry(s.folder()).or_default().push(s);
    }
    let album_size: HashMap<String, usize> = songs.iter().fold(HashMap::new(), |mut m, s| {
        *m.entry(album_key(s)).or_default() += 1;
        m
    });
    if folders.len() > 1 {
        for (f, list) in folders {
            let k0 = album_key(list[0]);
            let same_album = list.iter().all(|s| album_key(s) == k0) && album_size.get(&k0) == Some(&list.len());
            if same_album {
                continue;
            }
            let short = Path::new(&f).file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or(f.clone());
            v.push(SavedList { name: tf!("carpeta {short} · {}", "folder {short} · {}", list.len()), url: format!("local:dir:{f}") });
        }
    }
    v
}

fn album_key(s: &Song) -> String {
    if s.artist.is_empty() {
        s.album.clone()
    } else {
        format!("{}\u{1}{}", s.artist, s.album)
    }
}

/// Los temas de una de esas listas, en orden.
pub fn list_tracks(songs: &[Song], url: &str) -> Vec<Track> {
    let sel: Vec<&Song> = if url == "local:all" {
        songs.iter().collect()
    } else if let Some(k) = url.strip_prefix("local:album:") {
        songs.iter().filter(|s| album_key(s) == k).collect()
    } else if let Some(d) = url.strip_prefix("local:dir:") {
        songs.iter().filter(|s| s.folder() == d).collect()
    } else {
        vec![]
    };
    sel.into_iter().map(|s| s.track()).collect()
}

/// Buscar en lo local (título, artista o álbum).
pub fn search(songs: &[Song], q: &str) -> Vec<Track> {
    let words: Vec<String> = q.to_lowercase().split_whitespace().map(String::from).collect();
    if words.is_empty() {
        return vec![];
    }
    songs
        .iter()
        .filter(|s| {
            let hay = format!("{} {} {}", s.title, s.artist, s.album).to_lowercase();
            words.iter().all(|w| hay.contains(w))
        })
        .take(200)
        .map(|s| s.track())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arma_listas_y_busca() {
        let mk = |p: &str, t: &str, a: &str, al: &str| Song { path: p.into(), title: t.into(), artist: a.into(), album: al.into(), ..Default::default() };
        let songs = vec![mk("/m/a/1.mp3", "Uno", "Banda", "Disco"), mk("/m/a/2.mp3", "Dos", "Banda", "Disco"), mk("/m/b/3.flac", "Tres", "", "b")];
        let l = lists(&songs);
        assert_eq!(l[0].url, "local:all");
        assert!(l.iter().any(|x| x.name == "Banda — Disco · 2"));
        let t = list_tracks(&songs, &l.iter().find(|x| x.name.starts_with("Banda")).unwrap().url);
        assert_eq!(t.len(), 2);
        assert_eq!(t[0].id, "file:/m/a/1.mp3");
        assert_eq!(search(&songs, "banda dos").len(), 1);
        // /m/b es un álbum entero ("b"): no se repite como carpeta
        assert!(!l.iter().any(|x| x.url == "local:dir:/m/b"));
        let mixed = vec![mk("/m/c/1.mp3", "X", "A", "Uno"), mk("/m/c/2.mp3", "Y", "B", "Dos"), mk("/m/d/3.mp3", "Z", "C", "Tres")];
        assert!(lists(&mixed).iter().any(|x| x.url == "local:dir:/m/c"));
    }
}
