//! Lo que Panel guarda en el teléfono (en la carpeta privada de la app): tu biblioteca, por dónde vas,
//! las fuentes elegidas, el combo y las estadísticas del día.
use crate::sources::ChapterRef;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| ".".into());
    base.join("Panel")
}

pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Series {
    pub title: String,
    pub url: String,
    pub cover: String,
    #[serde(default)]
    pub chapters: Vec<ChapterRef>,
    /// Capítulo y página donde quedaste.
    #[serde(default)]
    pub chapter: usize,
    #[serde(default)]
    pub page: usize,
    /// Cuántas páginas tiene el capítulo donde quedaste (para el número que se llena).
    #[serde(default)]
    pub pages: usize,
    /// Hasta qué capítulo (sin incluir) ya leíste entero.
    #[serde(default)]
    pub done: usize,
    /// Cuándo leíste por última vez (0 = todavía no).
    #[serde(default)]
    pub last_read: u64,
    /// Cuándo se revisaron los capítulos y cuántos nuevos aparecieron.
    #[serde(default)]
    pub checked: u64,
    #[serde(default)]
    pub new_count: usize,
    #[serde(default)]
    pub ani_id: Option<i64>,
}

impl Series {
    /// Capítulos que te faltan leer, solo de lo que ya empezaste (los archivos tuyos no cuentan).
    pub fn unread(&self) -> usize {
        if self.url.starts_with("local:") || (self.done == 0 && self.last_read == 0) {
            return 0;
        }
        self.chapters.len().saturating_sub(self.done.max(self.chapter))
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Day {
    pub secs: f64,
    pub pages: u32,
    pub chapters: u32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Store {
    #[serde(default)]
    pub series: Vec<Series>,
    #[serde(default)]
    pub src_repos: Vec<String>,
    #[serde(default)]
    pub src_main: String,
    #[serde(default)]
    pub src_opts: BTreeMap<String, BTreeMap<String, usize>>,
    #[serde(default)]
    pub guide_seen: bool,
    /// Idioma de la interfaz ("es" o "en"; vacío = todavía no se eligió, queda en español).
    #[serde(default)]
    pub lang: String,
    /// Capítulos terminados seguidos (se corta si pasan 20 min).
    #[serde(default)]
    pub combo: u32,
    #[serde(default)]
    pub combo_last: u64,
    #[serde(default)]
    pub stats: BTreeMap<String, Day>,
    #[serde(default)]
    pub anilist_token: String,
    #[serde(default)]
    pub anilist_user: String,
    /// Lector: una hoja por pantalla (si no, vertical continuo).
    #[serde(default)]
    pub paged: bool,
    /// En modo páginas: como manga, de derecha a izquierda (si no, como cómic).
    #[serde(default = "yes")]
    pub rtl: bool,
    /// Ya se eligió el sentido (la primera vez que se pasa a páginas se pregunta).
    #[serde(default)]
    pub dir_asked: bool,
    /// Carpetas del teléfono con tus mangas descargados (PDF, CBZ, imágenes).
    #[serde(default)]
    pub local_dirs: Vec<String>,
    /// Tu lista de AniList: id → estado, nota y progreso.
    #[serde(default)]
    pub ani: BTreeMap<i64, AniState>,
    /// Géneros de AniList de tus mangas (para "Para vos").
    #[serde(default)]
    pub genres: BTreeMap<i64, Vec<String>>,
    /// Sin internet: bajar solo lo que te falta leer.
    #[serde(default = "yes")]
    pub offline_on: bool,
    /// Espacio máximo para lo bajado, en MB.
    #[serde(default = "two_gb")]
    pub offline_mb: u32,
    /// Bajar solo con Wi-Fi (no gasta datos).
    #[serde(default = "yes")]
    pub offline_wifi: bool,
    /// Bajar toda la biblioteca (todos los capítulos, y no se borra lo leído) en vez de solo lo que falta leer.
    #[serde(default)]
    pub offline_all: bool,
    /// Animación al pasar de página: 0 ninguna, 1 deslizar, 2 hoja.
    #[serde(default = "two")]
    pub page_anim: u8,
    /// Sincronización con la PC (GitHub para el estado, wifi para los archivos).
    #[serde(default)]
    pub sync: crate::sync::State,
}

/// Cómo está un manga en tu lista de AniList.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct AniState {
    /// CURRENT, REPEATING, PLANNING, PAUSED, COMPLETED, DROPPED
    pub status: String,
    /// De 0 a 10.
    pub score: i64,
    pub progress: i64,
}

/// Los estados de AniList, con su nombre y color.
pub const ESTADOS: [(&str, &str, [u8; 3]); 6] = [
    ("LEYENDO", "CURRENT", [0xff, 0x5a, 0x1f]),
    ("RELEYENDO", "REPEATING", [0xb0, 0x5c, 0xff]),
    ("PLANEADO", "PLANNING", [0x4d, 0x7c, 0xff]),
    ("EN PAUSA", "PAUSED", [0xff, 0xe6, 0x00]),
    ("COMPLETADO", "COMPLETED", [0x1f, 0xb8, 0x5a]),
    ("ABANDONADO", "DROPPED", [0x9a, 0xa0, 0xa8]),
];

impl Store {
    /// El estado de AniList de una serie (si está vinculada).
    pub fn ani_of(&self, i: usize) -> Option<&AniState> {
        self.series.get(i).and_then(|s| s.ani_id).and_then(|id| self.ani.get(&id))
    }
}

fn yes() -> bool {
    true
}
fn two_gb() -> u32 {
    2048
}
fn two() -> u8 {
    2
}

/// App de AniList para el teléfono: su dirección de vuelta es la página que muestra el código
/// (https://anilist.co/api/v2/oauth/pin), porque en Android no se puede esperar en segundo plano.
pub const ANILIST_CLIENT_ID: &str = "59243";

impl Store {
    pub fn path() -> PathBuf {
        data_dir().join("datos.json")
    }

    pub fn load() -> Store {
        // sin datos guardados se arma desde "{}" para que valgan los valores de fábrica de cada campo
        // (animación HOJA, sentido manga…), que Default no conoce
        std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .or_else(|| serde_json::from_str("{}").ok())
            .unwrap_or_default()
    }

    /// Guarda de fondo: escribir en el teléfono puede tardar y, si se hace en la pantalla, se nota como un
    /// tironcito al pasar de hoja. Un solo hilo escribe, en orden, y si se juntan varios va el último.
    pub fn save(&self) {
        use std::sync::mpsc::{channel, Sender};
        static SAVER: std::sync::OnceLock<Sender<String>> = std::sync::OnceLock::new();
        let Ok(j) = serde_json::to_string(self) else { return };
        let tx = SAVER.get_or_init(|| {
            let (tx, rx) = channel::<String>();
            std::thread::spawn(move || {
                while let Ok(mut j) = rx.recv() {
                    while let Ok(newer) = rx.try_recv() {
                        j = newer;
                    }
                    let _ = std::fs::create_dir_all(data_dir());
                    let tmp = Self::path().with_extension("tmp");
                    if std::fs::write(&tmp, j).is_ok() {
                        let _ = std::fs::rename(&tmp, Self::path());
                    }
                }
            });
            tx
        });
        let _ = tx.send(j);
    }

    pub fn find(&self, url: &str) -> Option<usize> {
        self.series.iter().position(|s| s.url == url)
    }

    /// Lo que estás leyendo, lo más reciente primero.
    pub fn reading(&self) -> Vec<usize> {
        let mut v: Vec<usize> = (0..self.series.len()).filter(|&i| self.series[i].last_read > 0 && self.series[i].done < self.series[i].chapters.len().max(1)).collect();
        v.sort_by_key(|&i| std::cmp::Reverse(self.series[i].last_read));
        v
    }

    /// Para la tarjeta grande de SEGUÍ LEYENDO: todo lo que leíste, lo último primero (como en la compu).
    /// También lo que ya tenés al día (por ejemplo una obra de un solo capítulo): ahí espera el próximo.
    pub fn recent(&self) -> Vec<usize> {
        let mut v: Vec<usize> = (0..self.series.len()).filter(|&i| self.series[i].last_read > 0).collect();
        v.sort_by_key(|&i| std::cmp::Reverse(self.series[i].last_read));
        v
    }

    pub fn combo_now(&self) -> u32 {
        if now().saturating_sub(self.combo_last) < 20 * 60 {
            self.combo
        } else {
            0
        }
    }

    /// Días seguidos leyendo (hasta hoy o ayer).
    pub fn streak(&self) -> u32 {
        let mut d = chrono::Local::now().date_naive();
        if !self.stats.contains_key(&d.format("%Y-%m-%d").to_string()) {
            d = d.pred_opt().unwrap_or(d);
        }
        let mut n = 0;
        while self.stats.get(&d.format("%Y-%m-%d").to_string()).is_some_and(|x| x.pages > 0) {
            n += 1;
            d = match d.pred_opt() {
                Some(x) => x,
                None => break,
            };
        }
        n
    }

    pub fn day(&mut self) -> &mut Day {
        self.stats.entry(today()).or_default()
    }
}

/// El número que se muestra de un capítulo ("Cap. 12 · Título" → "12").
pub fn chapter_number(c: &ChapterRef, idx: usize) -> String {
    let digits: String = c
        .name
        .split(|ch: char| !(ch.is_ascii_digit() || ch == '.'))
        .find(|p| !p.is_empty() && p.chars().any(|c| c.is_ascii_digit()))
        .unwrap_or("")
        .trim_matches('.')
        .to_string();
    if digits.is_empty() {
        (idx + 1).to_string()
    } else {
        digits
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn de_fabrica_hoja_y_manga() {
        let s: Store = serde_json::from_str("{}").unwrap();
        assert_eq!(s.page_anim, 2);
        assert!(s.rtl);
        assert!(s.offline_on && s.offline_wifi);
        assert_eq!(s.offline_mb, 2048);
    }

    #[test]
    fn numero_de_capitulo() {
        let c = |n: &str| ChapterRef { name: n.into(), url: String::new(), date: String::new() };
        assert_eq!(chapter_number(&c("Chapter 12"), 0), "12");
        assert_eq!(chapter_number(&c("Cap. 4.5 · Inicio"), 0), "4.5");
        assert_eq!(chapter_number(&c("Único"), 6), "7");
    }
}
