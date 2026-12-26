//! Datos que Panel guarda entre sesiones (progreso, favoritos, listas, ajustes).
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Progress {
    pub chapter: usize,
    pub page: usize,
    pub last_read: u64,
    /// Capítulos terminados (índices).
    #[serde(default)]
    pub finished: Vec<usize>,
    /// Nombre del capítulo donde quedaste (más confiable que la posición).
    #[serde(default)]
    pub chapter_name: String,
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct UserList {
    pub name: String,
    pub items: Vec<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Store {
    pub library_dirs: Vec<PathBuf>,
    pub progress: HashMap<String, Progress>,
    pub favorites: HashSet<String>,
    pub lists: Vec<UserList>,
    pub menu_open: bool,
    pub double_page: bool,
    /// Lectura vertical con scroll continuo (como en el navegador).
    pub vertical: bool,
    /// Animación al pasar de página (simple/doble): 0 ninguna, 1 deslizar, 2 hoja (como un tomo de papel),
    /// 3 tomo (el tomo entero gira como una carta).
    #[serde(default = "two_u8")]
    pub page_anim: u8,
    /// Zoom del lector (Ctrl + rueda), 1 = ajustado a la pantalla.
    #[serde(default = "one")]
    pub zoom: f32,
    /// Interfaz escondida del todo (F).
    #[serde(default)]
    pub hide_ui: bool,
    /// Leer la hoja por partes (Z): la rueda recorre arriba/abajo de cada hoja antes de pasar.
    #[serde(default)]
    pub parts: bool,
    /// Esconder la interfaz sola en automático o al scrollear.
    #[serde(default = "yes")]
    pub auto_hide: bool,
    /// Interfaz flotante en el lector: nada ocupa lugar, todo aparece al acercar el mouse a los bordes.
    #[serde(default = "yes")]
    pub ui_float: bool,
    /// Navegador del que yt-dlp toma la sesión de YouTube ("" = ninguno).
    #[serde(default)]
    pub yt_browser: String,
    #[serde(default = "vol_default")]
    pub music_volume: f32,
    #[serde(default)]
    pub saved_lists: Vec<crate::music::SavedList>,
    /// Cola de música, tema actual y segundo donde quedó (para seguir al otro día).
    #[serde(default)]
    pub music_queue: Vec<crate::music::Track>,
    #[serde(default)]
    pub music_idx: Option<usize>,
    #[serde(default)]
    pub music_pos: f32,
    #[serde(default)]
    pub music_shuffle: bool,
    #[serde(default)]
    pub music_repeat: u8,
    /// Sin internet: bajar en segundo plano lo que falta leer de "Leyendo" y la cola de música.
    #[serde(default = "yes")]
    pub offline_on: bool,
    #[serde(default = "fifty")]
    pub offline_gb: f32,
    /// Bajar toda la biblioteca (todos los capítulos, y no se borra lo leído) en vez de solo lo que falta leer.
    #[serde(default)]
    pub offline_all: bool,
    #[serde(default = "musica")]
    pub music_dir: PathBuf,
    /// Playlists elegidas para tener sin internet (links).
    #[serde(default)]
    pub offline_lists: Vec<String>,
    /// Menú de señaladores estirado (Ctrl+R) aunque la ventana no sea grande.
    #[serde(default)]
    pub rail_open: bool,
    /// Qué tan visible es el vinilo de fondo de la biblioteca.
    #[serde(default = "vinyl_a")]
    pub vinyl_alpha: f32,
    /// Repositorios de fuentes agregados (direcciones o carpetas).
    #[serde(default)]
    pub src_repos: Vec<String>,
    /// Fuente principal: Populares, filas de Explorar y búsquedas.
    #[serde(default)]
    pub src_main: String,
    /// Opciones elegidas en cada fuente (por ejemplo el idioma): fuente → opción → elección.
    #[serde(default)]
    pub src_opts: std::collections::BTreeMap<String, std::collections::BTreeMap<String, usize>>,
    /// Carpetas con tu música (mp3, flac…).
    #[serde(default)]
    pub music_local_dirs: Vec<PathBuf>,
    /// De dónde busca el panel de música: "youtube", "local" o "spotify".
    #[serde(default)]
    pub music_src: String,
    /// Spotify: el Client ID de tu app de developer.spotify.com y el permiso (se renueva solo).
    #[serde(default)]
    pub spotify_client_id: String,
    #[serde(default)]
    pub spotify_refresh: String,
    /// Ya vio (o salteó) los primeros pasos.
    #[serde(default)]
    pub guide_seen: bool,
    /// Idioma de la interfaz ("es" o "en"; vacío = todavía no se eligió, queda en español).
    #[serde(default)]
    pub lang: String,
    /// Estadísticas de lectura por día ("2026-12-06" → minutos, páginas, capítulos).
    #[serde(default)]
    pub stats: HashMap<String, DayStats>,
    /// Combo: capítulos terminados seguidos (se corta si pasan 20 min sin terminar otro).
    #[serde(default)]
    pub combo: u32,
    #[serde(default)]
    pub combo_last: u64,
    /// Velocidad de la bajada automática (1 a 20; ver ui_reader::SPEEDS).
    pub auto_speed: u8,
    /// 0: `auto_speed` todavía está en la escala vieja de 1 a 10.
    #[serde(default)]
    pub auto_scale: u8,
    /// true: avanza una pantalla cada `timer_secs`; false: baja de forma continua.
    pub auto_timer: bool,
    pub timer_secs: f32,
    pub title_card: bool,
    pub anilist_client_id: String,
    pub anilist_token: String,
    pub anilist_user: String,
    pub anilist_user_id: i64,
    /// serie (clave) → id de AniList
    pub anilist_ids: HashMap<String, i64>,
    /// id de AniList → estado, nota, progreso, favorito
    pub anilist: HashMap<i64, crate::net::AniEntry>,
    /// Géneros por obra de AniList.
    #[serde(default)]
    pub genres: HashMap<i64, Vec<String>>,
    pub web_series: Vec<WebSeries>,
    pub lock_enabled: bool,
    pub lock_minutes: u32,
    /// Qué animaciones del bloqueo van rotando (posiciones de `ui_lock::LOCK_ANIMS`).
    pub lock_anims: Vec<u8>,
    /// Cada cuánto cae o aparece una portada en el bloqueo: 0 lenta, 1 normal, 2 rápida.
    pub lock_speed: u8,
    /// Sincronización con el celu (GitHub para el estado, wifi para los archivos).
    #[serde(default)]
    pub sync: crate::sync::State,
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct WebSeries {
    pub title: String,
    pub url: String,
    pub cover: String,
    pub chapters: Vec<crate::net::WcChapter>,
    pub checked: u64,
}

impl Default for Store {
    fn default() -> Self {
        Store {
            library_dirs: vec![PathBuf::from(r"G:\Mangas")],
            progress: HashMap::new(),
            favorites: HashSet::new(),
            lists: vec![
                UserList { name: "Para el finde".into(), items: vec![] },
                UserList { name: "Releer".into(), items: vec![] },
            ],
            menu_open: true,
            double_page: true,
            vertical: true,
            page_anim: 2,
            zoom: 1.0,
            hide_ui: false,
            parts: false,
            auto_hide: true,
            ui_float: true,
            yt_browser: String::new(),
            music_volume: 0.6,
            saved_lists: vec![],
            music_queue: vec![],
            music_idx: None,
            music_shuffle: false,
            music_repeat: 0,
            offline_on: true,
            offline_gb: 50.0,
            offline_all: false,
            music_dir: musica(),
            offline_lists: vec![],
            rail_open: false,
            vinyl_alpha: 0.24,
            src_repos: vec![],
            src_main: String::new(),
            guide_seen: false,
            lang: String::new(),
            spotify_client_id: String::new(),
            spotify_refresh: String::new(),
            music_local_dirs: vec![],
            music_src: String::new(),
            src_opts: Default::default(),
            music_pos: 0.0,
            stats: HashMap::new(),
            combo: 0,
            combo_last: 0,
            auto_speed: 10,
            auto_scale: 1,
            auto_timer: false,
            timer_secs: 6.0,
            title_card: true,
            anilist_client_id: "59069".into(),
            anilist_token: String::new(),
            anilist_user: String::new(),
            anilist_user_id: 0,
            anilist_ids: HashMap::new(),
            anilist: HashMap::new(),
            genres: HashMap::new(),
            web_series: vec![],
            lock_enabled: true,
            lock_minutes: 5,
            lock_anims: vec![0, 1, 2, 3, 4],
            lock_speed: 1,
            sync: Default::default(),
        }
    }
}

impl Store {
    pub fn path() -> PathBuf {
        let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
        base.join("Panel").join("datos.json")
    }

    pub fn load() -> Self {
        std::fs::read(Self::path())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    /// Guarda en un archivo temporal y lo reemplaza, así nunca queda a medias.
    pub fn save(&self) {
        let p = Self::path();
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Ok(b) = serde_json::to_vec_pretty(self) {
            let tmp = p.with_extension("tmp");
            if std::fs::write(&tmp, &b).is_ok() {
                let _ = std::fs::rename(&tmp, &p);
            }
        }
    }

    pub fn is_fav(&self, key: &str) -> bool {
        self.favorites.contains(key)
    }

    pub fn toggle_fav(&mut self, key: &str) {
        if !self.favorites.remove(key) {
            self.favorites.insert(key.to_string());
        }
    }
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn vol_default() -> f32 {
    0.6
}

fn two_u8() -> u8 {
    2
}

fn one() -> f32 {
    1.0
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct DayStats {
    pub secs: f32,
    pub pages: u32,
    pub chapters: u32,
}

pub fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

impl Store {
    pub fn day(&mut self) -> &mut DayStats {
        self.stats.entry(today()).or_default()
    }

    /// Días seguidos leyendo (hasta hoy, o hasta ayer si hoy todavía no leíste).
    pub fn streak(&self) -> u32 {
        let mut d = chrono::Local::now().date_naive();
        let read = |d: chrono::NaiveDate| self.stats.get(&d.format("%Y-%m-%d").to_string()).is_some_and(|s| s.chapters > 0 || s.secs > 120.0);
        if !read(d) {
            d = d.pred_opt().unwrap_or(d);
        }
        let mut n = 0;
        while read(d) {
            n += 1;
            d = match d.pred_opt() {
                Some(x) => x,
                None => break,
            };
        }
        n
    }

    /// El combo vigente (0 si ya se cortó).
    pub fn combo_now(&self) -> u32 {
        if crate::store::now().saturating_sub(self.combo_last) < 20 * 60 { self.combo } else { 0 }
    }
}

fn fifty() -> f32 {
    50.0
}
fn musica() -> PathBuf {
    PathBuf::from(r"G:\Musica")
}
fn vinyl_a() -> f32 {
    0.24
}
