//! Estado de la app, navegación (inicio · explorar · buscar · ajustes, y encima ficha y lector)
//! y todo lo que llega de los hilos.
use crate::i18n::{self, tf};
use crate::jobs::{Done, Job, Jobs};
use crate::net;
use crate::sources::{self, Item, Query};
use crate::store::{self, Store};
use crate::theme;
use eframe::egui::{self, TextureHandle};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub enum Screen {
    Home,
    Explore,
    Search,
    Settings,
    Guide,
    /// Explorador para elegir una carpeta del teléfono.
    Folders,
    /// Ficha de un manga (por su dirección); `Item` si todavía no está en tu biblioteca.
    Ficha(String),
    Reader,
}

pub enum Tex {
    Loading,
    Ready(TextureHandle),
    Failed,
}

/// La pestaña MI BIBLIOTECA de Explorar (no es una fuente).
pub const LIB: &str = "@lib";

#[derive(Default)]
pub struct ExploreState {
    pub src: String,
    pub sort: usize,
    pub query: String,
    pub items: Vec<Item>,
    pub token: u64,
    pub loading: bool,
    pub more: bool,
    pub next: usize,
    pub error: String,
    pub scroll_to_top: bool,
    /// Filtros (valores de la fuente): géneros incluidos/excluidos, estado y tipo.
    pub include: Vec<String>,
    pub exclude: Vec<String>,
    pub status: Vec<String>,
    pub types: Vec<String>,
    pub filters_open: bool,
}

#[derive(Default)]
pub struct SearchState {
    pub query: String,
    pub token: u64,
    pub items: Vec<Item>,
    pub loading: bool,
    pub asked: String,
}

#[derive(Clone)]
pub struct Page {
    pub url: String,
    pub key: String,
    /// alto / ancho (hasta que carga se supone una hoja común)
    pub ratio: f32,
    pub asked: bool,
}

pub struct Reader {
    pub series: usize,
    pub chapter: usize,
    pub token: u64,
    pub pages: Option<Result<Vec<Page>, String>>,
    /// Desplazamiento (px de pantalla), zoom y corrimiento de costado.
    pub scroll: f32,
    pub zoom: f32,
    /// Zoom del doble toque, creciendo de a poco: (cuándo empezó, desde, hasta, alrededor de qué punto).
    pub zoom_to: Option<(f64, f32, f32, egui::Pos2)>,
    /// Envión de la hoja con zoom al soltarla (modo páginas).
    pub pan_v: egui::Vec2,
    pub pan_x: f32,
    pub vel: f32,
    pub bars: bool,
    pub sheet: bool,
    pub start_page: usize,
    pub positioned: bool,
    /// Toques en la hoja (uno muestra/oculta las barras, dos hacen zoom).
    pub taps: crate::ui::Taps,
    pub seen: usize,
    pub finished: bool,
    pub finish_t: f64,
    pub dragging_slider: bool,
    pub moved: f32,
    /// Proporciones del cuadro anterior (si una página de arriba cambia de alto, la lectura no salta).
    pub ratios: Vec<f32>,
    /// Cuánto se tiró más allá del final (para pasar al siguiente).
    pub over: f32,
    pub last_t: f64,
    /// Modo páginas: la hoja que se ve (la última + 1 es la tarjeta del final).
    pub page: usize,
    /// De una página doble partida, la mitad que se ve (0 la primera que se lee, 1 la segunda).
    pub half: usize,
    /// Una hoja pasándose (con el dedo o sola).
    pub flip: Option<Flip>,
    /// Cuánto se corrió el dedo de costado en este arrastre.
    pub drag_dx: f32,
    /// Modo páginas con zoom: corrimiento vertical.
    pub pan_y: f32,
    /// Se está preguntando para qué lado se lee.
    pub dir_sheet: bool,
    /// Cuándo se abrió (para el cartel del capítulo y para no tomar el toque que lo abrió).
    pub opened: f64,
    /// Arrancar desde el final (al volver deslizando desde el capítulo siguiente).
    pub at_end: bool,
    /// Cuánto se tiró más allá del principio (para volver al capítulo anterior).
    pub under: f32,
}

/// Una hoja pasándose: de `from` a `to`, con `a` de 0 (apoyada) a 1 (pasada).
pub struct Flip {
    /// Lugares en el capítulo: página × 2, más 1 si es la segunda mitad de una doble.
    pub from: usize,
    pub to: usize,
    pub a: f32,
    /// Terminando sola: (cuándo empezó, desde, hasta).
    pub settle: Option<(f64, f32, f32)>,
    /// Cuánto tarda en terminar sola (según la velocidad con que la soltaste).
    pub secs: f32,
}

/// Una fila extra del inicio, de la fuente principal (RECIÉN SALIDOS, NUEVOS…).
/// Lo último que mostró el inicio (populares y filas), guardado en el teléfono: al abrir Panel se ve
/// al toque y por detrás se pide lo nuevo.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct HomeCache {
    /// De qué fuente es (si cambiás la principal, no se mezcla).
    pub src: String,
    pub popular: Vec<(String, String, i64, String)>,
    pub popular_from: String,
    pub rows: HashMap<String, Vec<(String, String, String)>>,
}

impl HomeCache {
    fn path() -> std::path::PathBuf {
        store::data_dir().join("inicio.json")
    }
    pub fn load() -> HomeCache {
        std::fs::read(Self::path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    pub fn save(&self) {
        if let Ok(b) = serde_json::to_vec(self) {
            let _ = std::fs::write(Self::path(), b);
        }
    }
    fn row(&self, src: &str, name: &str) -> Option<Result<Vec<Item>, String>> {
        if self.src != src {
            return None;
        }
        self.rows.get(name).map(|v| Ok(v.iter().map(|(title, url, cover)| Item { title: title.clone(), url: url.clone(), cover: cover.clone() }).collect()))
    }
    fn popular(&self, src: &str) -> Option<Result<(Vec<net::Trend>, String), String>> {
        if self.src != src || self.popular.is_empty() {
            return None;
        }
        Some(Ok((self.popular.iter().map(|(title, cover, score, url)| net::Trend { title: title.clone(), cover: cover.clone(), score: *score, url: url.clone() }).collect(), self.popular_from.clone())))
    }
}

pub struct HomeRow {
    pub name: String,
    pub token: u64,
    pub items: Option<Result<Vec<Item>, String>>,
}

pub struct App {
    pub store: Store,
    pub jobs: Jobs,
    pub stack: Vec<Screen>,
    pub tab: Screen,
    pub tex: HashMap<String, Tex>,
    /// Tiras muy largas (webtoon): los pedazos en buena calidad de cada página (desde y hasta dónde van,
    /// de 0 a 1, y la imagen cuando ya se subió a la placa).
    pub strips: HashMap<String, Vec<(f32, f32, Option<TextureHandle>)>>,
    /// Pedazos que esperan para subirse (de a poco, para no trabar la pantalla).
    strip_up: std::collections::VecDeque<(String, usize, egui::ColorImage)>,
    /// Cuándo llegó cada imagen (para que aparezca con un fundido corto).
    pub tex_at: HashMap<String, f64>,
    /// Pantalla nueva: cuándo empezó a entrar y de qué lado (1 = abriste algo, -1 = volviste).
    pub nav_anim: Option<(f64, f32)>,
    /// Dónde estabas en el cuadro anterior: (qué tan adentro, pantalla, categoría de Ajustes).
    pub nav_last: Option<(usize, Screen, u8)>,
    /// Cuándo se usó por última vez cada portada (para soltar las que no se ven hace rato).
    pub tex_used: HashMap<String, f64>,
    pub tex_trim_at: f64,
    pub details: HashMap<String, Option<Result<net::Details, String>>>,
    /// Lo que se vio de una serie que todavía no está en la biblioteca (para la ficha).
    pub web: HashMap<String, Item>,
    pub web_chapters: HashMap<String, Option<Result<Vec<sources::ChapterRef>, String>>>,
    pub popular: Option<Result<(Vec<net::Trend>, String), String>>,
    pub home_cache: HomeCache,
    pub explore: ExploreState,
    pub search: SearchState,
    pub reader: Option<Reader>,
    pub repos: HashMap<String, Result<sources::Repo, String>>,
    pub repo_input: String,
    /// Ajustes: 0 el resumen; si no, la categoría abierta (ver ui::settings::Sec).
    pub cfg_sec: u8,
    /// Repositorios desplegados en Ajustes › Fuentes.
    pub cfg_open: std::collections::HashSet<String>,
    /// Buscador de fuentes dentro de los repositorios.
    pub cfg_filter: String,
    /// Portada ampliada al mantener apretado: (manga, de dónde sale la portada, cuándo se abrió,
    /// cuándo se empezó a cerrar).
    pub peek: Option<(Item, egui::Rect, f64, Option<f64>)>,
    /// La hora de este cuadro (para las animaciones que arrancan desde código sin `t` a mano).
    pub now: f64,
    /// Cambio de pestaña: cuándo empezó la franja naranja que barre la pantalla.
    pub tab_anim: Option<f64>,
    /// La portada que se tocó en este cuadro (de ahí sale volando a la ficha).
    pub tapped_cover: Option<egui::Rect>,
    /// Entrada a la ficha: desde dónde viene la portada y cuándo empezó.
    pub ficha_from: Option<(egui::Rect, f64)>,
    /// Cuándo se abrió la última pantalla (un "atrás" pegado a eso no la cierra).
    pub pushed_at: f64,
    pub busy: Option<String>,
    pub ani_busy: bool,
    /// El código de AniList que se pegó.
    pub ani_code: String,
    /// Ya se abrió AniList en el navegador (se muestra el paso 2).
    pub ani_opened: bool,
    pub toast: Option<(String, f64)>,
    /// La última versión publicada (la trae un hilo al abrir) y si ya se avisó.
    pub upd: std::sync::Arc<std::sync::Mutex<Option<crate::update::Release>>>,
    pub upd_told: bool,
    /// Se tocó la ✕ del aviso de versión nueva (vuelve a aparecer la próxima vez que abrís Panel).
    pub upd_hidden: bool,
    pub hero: usize,
    pub hero_drag: f32,
    /// La portada grande está volviendo sola a su lugar.
    pub hero_back: bool,
    pub dirty: bool,
    pub save_at: f64,
    pub kb_open: bool,
    pub ficha_more: bool,
    pub token: u64,
    pub last_frame: f64,
    pub home_rows: Vec<HomeRow>,
    /// Explorador de carpetas: dónde está parado.
    pub folder: std::path::PathBuf,
    /// Lo que hay en esa carpeta (se lee una vez, no en cada cuadro): (carpeta, subcarpetas, archivos para leer, cuándo).
    pub folder_list: Option<(std::path::PathBuf, Vec<std::path::PathBuf>, usize, f64)>,
    /// Se está mirando una carpeta (de fondo) y cuándo apareció la lista (para que entre deslizando).
    pub folder_busy: bool,
    pub folder_at: f64,
    /// Última vez que se preguntó si hay permiso de archivos (y la respuesta).
    pub files_ok: (f64, bool),
    pub local_busy: bool,
    /// Sin internet: lo que se baja en segundo plano.
    pub offline: crate::offline::Offline,
    pub offline_at: f64,
    /// Importando de AniList: (van, total, título).
    pub ani_import: Option<(usize, usize, String)>,
    /// Cambios de AniList de mangas que todavía no se sabe qué id tienen (dirección → estado).
    pub ani_pending: HashMap<String, store::AniState>,
    /// Explorar: filtro de estado de MI BIBLIOTECA ("" = todos).
    pub lib_filter: String,
    /// Sincronización con la PC (GitHub y wifi).
    pub sync: crate::sync_app::SyncUi,
    /// Actualizar desde la app (bajando el .apk acá adentro).
    pub upd_dl: crate::upd_app::UpdDl,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::install_fonts(&cc.egui_ctx);
        cc.egui_ctx.set_theme(egui::Theme::Light);
        cc.egui_ctx.all_styles_mut(|s| {
            s.visuals.selection.bg_fill = theme::alpha(theme::ORANGE, 0.45);
            s.visuals.text_cursor.stroke.color = theme::INK;
            // en el teléfono todo se toca: los arrastres de scroll no cuentan como clic
            s.interaction.tooltip_delay = 10.0;
        });
        let store = Store::load();
        crate::i18n::set(&store.lang);
        sources::set_main(&store.src_main);
        sources::set_options(&store.src_opts);
        let jobs = Jobs::new(&cc.egui_ctx);
        let mut app = App {
            tab: Screen::Home,
            stack: vec![],
            jobs,
            tex: HashMap::new(),
            strips: HashMap::new(),
            strip_up: Default::default(),
            tex_at: HashMap::new(),
            nav_anim: None,
            nav_last: None,
            tex_used: HashMap::new(),
            tex_trim_at: 0.0,
            details: HashMap::new(),
            web: HashMap::new(),
            web_chapters: HashMap::new(),
            popular: None,
            home_cache: HomeCache::load(),
            explore: ExploreState { src: LIB.to_string(), ..Default::default() },
            search: SearchState::default(),
            reader: None,
            repos: HashMap::new(),
            repo_input: String::new(),
            cfg_sec: 0,
            cfg_open: Default::default(),
            cfg_filter: String::new(),
            peek: None,
            now: 0.0,
            tab_anim: None,
            tapped_cover: None,
            ficha_from: None,
            pushed_at: 0.0,
            busy: None,
            ani_busy: false,
            ani_code: String::new(),
            ani_opened: false,
            toast: None,
            upd: {
                let u = std::sync::Arc::new(std::sync::Mutex::new(None));
                if !crate::update::current().is_empty() {
                    let (u2, c) = (u.clone(), cc.egui_ctx.clone());
                    // al abrir y después cada 20 minutos (si publicás con Panel abierto, aparece igual)
                    std::thread::spawn(move || loop {
                        if let Ok(r) = crate::update::latest() {
                            *u2.lock().unwrap_or_else(|e| e.into_inner()) = Some(r);
                            c.request_repaint();
                        }
                        std::thread::sleep(crate::update::RECHECK);
                    });
                }
                u
            },
            upd_told: false,
            upd_hidden: false,
            hero: 0,
            hero_drag: 0.0,
            hero_back: false,
            dirty: false,
            save_at: 0.0,
            kb_open: false,
            ficha_more: false,
            token: 1,
            last_frame: 0.0,
            home_rows: vec![],
            folder: crate::local::start_dir(),
            folder_list: None,
            folder_busy: false,
            folder_at: -10.0,
            files_ok: (-10.0, false),
            local_busy: false,
            offline: crate::offline::Offline::new(cc.egui_ctx.clone()),
            offline_at: -10.0,
            ani_import: None,
            ani_pending: HashMap::new(),
            lib_filter: String::new(),
            sync: Default::default(),
            upd_dl: Default::default(),
            store,
        };
        if !app.store.guide_seen {
            app.stack.push(Screen::Guide);
        }
        app.refresh_all();
        app.scan_local();
        std::thread::spawn(|| net::trim_dir(&store::data_dir().join("cache"), 150 * 1024 * 1024));
        // al abrir, se trae lo nuevo de tu AniList
        if !app.store.anilist_token.is_empty() {
            app.ani_sync();
        }
        app.ask_genres();
        app
    }

    /// Trae tu lista de AniList: lo que leés y no está en Panel se agrega, y el progreso se pone al día.
    pub fn ani_sync(&mut self) {
        if self.store.anilist_token.is_empty() || self.ani_import.is_some() {
            return;
        }
        let have: Vec<i64> = self.store.series.iter().filter_map(|s| s.ani_id).collect();
        self.ani_import = Some((0, 0, String::new()));
        self.jobs.send(Job::AniImport { token: self.store.anilist_token.clone(), have });
    }

    /// Suelta de la memoria las portadas que no se ven hace rato: explorando se juntan cientos y en
    /// el teléfono la memoria es poca. Si vuelven a hacer falta salen de la caché del disco.
    fn trim_textures(&mut self, t: f64) {
        let covers = self.tex.keys().filter(|k| !k.starts_with("pg:")).count();
        if t - self.tex_trim_at < 4.0 || covers < 90 {
            return;
        }
        self.tex_trim_at = t;
        let mut old: Vec<(String, f64)> = self.tex_used.iter().filter(|(_, u)| t - **u > 2.0).map(|(k, u)| (k.clone(), *u)).collect();
        old.sort_by(|a, b| a.1.total_cmp(&b.1));
        for (k, _) in old.into_iter().take(covers.saturating_sub(60)) {
            if matches!(self.tex.get(&k), Some(Tex::Ready(_))) {
                self.drop_tex(&k);
                self.tex_used.remove(&k);
            }
        }
    }

    /// Suelta una imagen de la memoria.
    pub fn drop_tex(&mut self, key: &str) {
        self.tex.remove(key);
        self.strips.remove(key);
        self.tex_at.remove(key);
    }

    /// Cuánto se ve de una imagen recién llegada (de 0 a 1 en un ratito; 1 si ya estaba).
    pub fn fade(&mut self, ctx: &egui::Context, key: &str) -> f32 {
        let Some(at) = self.tex_at.get(key) else { return 1.0 };
        let k = ((self.now - at) / 0.22) as f32;
        if k >= 1.0 {
            self.tex_at.remove(key);
            return 1.0;
        }
        ctx.request_repaint();
        theme::ease_out(k.max(0.0))
    }

    /// Sube a la placa los pedazos de tiras largas que esperan: `room` puntos por cuadro como mucho.
    fn upload_strips(&mut self, ctx: &egui::Context, mut room: usize) {
        while room > 0 {
            let Some((key, i, img)) = self.strip_up.pop_front() else { return };
            let Some(s) = self.strips.get_mut(&key).and_then(|v| v.get_mut(i)) else { continue };
            room = room.saturating_sub(img.size()[0] * img.size()[1]);
            s.2 = Some(ctx.load_texture(format!("{key}/{i}"), img, theme::SMOOTH));
        }
        if !self.strip_up.is_empty() {
            ctx.request_repaint();
        }
    }

    /// Vuelve a recorrer tus carpetas del teléfono.
    pub fn scan_local(&mut self) {
        // los mangas de carpetas que ya no están en la lista se van de la biblioteca
        let dirs = self.store.local_dirs.clone();
        self.store.series.retain(|s| !s.url.starts_with("local:") || dirs.iter().any(|d| s.url.trim_start_matches("local:").starts_with(d.as_str())));
        if dirs.is_empty() {
            return;
        }
        self.local_busy = true;
        self.jobs.send(Job::LocalScan { dirs: self.store.local_dirs.clone() });
    }

    /// Qué tener bajado: de los mangas que estás leyendo, desde el capítulo donde vas, repartido
    /// (el siguiente de cada uno primero, después el que sigue…).
    pub fn offline_plan(&mut self, t: f64) {
        if t - self.offline_at < 3.0 {
            return;
        }
        self.offline_at = t;
        let mut lists: Vec<Vec<(String, String)>> = vec![];
        let reading = self.store.reading();
        // optimizado: lo que te falta leer de lo que estás leyendo (y lo leído se borra);
        // toda la biblioteca: todos los capítulos de todo (primero lo que estás leyendo)
        let all = self.store.offline_all;
        let order: Vec<usize> = if all { reading.iter().copied().chain((0..self.store.series.len()).filter(|i| !reading.contains(i))).collect() } else { reading };
        for i in order {
            let s = &self.store.series[i];
            if s.url.starts_with("local:") {
                continue;
            }
            let label = |k: usize| format!("{} · EP.{}", s.title, store::chapter_number(&s.chapters[k], k));
            let start = s.chapter.min(s.chapters.len());
            let v: Vec<(String, String)> = if all {
                (start..s.chapters.len()).chain(0..start).map(|k| (s.chapters[k].url.clone(), label(k))).collect()
            } else {
                (start..s.chapters.len()).take(crate::offline::AHEAD).map(|k| (s.chapters[k].url.clone(), label(k))).collect()
            };
            lists.push(v);
        }
        // de a uno por manga: el próximo de cada uno, después el siguiente de cada uno…
        let mut chapters = vec![];
        let longest = lists.iter().map(|v| v.len()).max().unwrap_or(0);
        for k in 0..longest {
            for v in &lists {
                if let Some(c) = v.get(k) {
                    chapters.push(c.clone());
                }
            }
        }
        let open = self.reader.as_ref().and_then(|r| self.store.series.get(r.series).and_then(|s| s.chapters.get(r.chapter))).map(|c| c.url.clone());
        // mientras abrís un capítulo, la descarga de fondo espera
        crate::offline::HOLD.store(self.reader.as_ref().is_some_and(|r| r.pages.is_none()), std::sync::atomic::Ordering::Relaxed);
        self.offline.send(crate::offline::Plan { chapters, open, limit_mb: self.store.offline_mb, on: self.store.offline_on, wifi_only: self.store.offline_wifi });
    }

    /// ¿Hay permiso para leer archivos? (se pregunta cada tanto, no en cada cuadro)
    pub fn files_allowed(&mut self, t: f64) -> bool {
        if t - self.files_ok.0 > 1.0 {
            self.files_ok = (t, crate::platform::can_read_files());
        }
        self.files_ok.1
    }

    /// La versión nueva, si salió una más nueva que esta.
    pub fn update_available(&self) -> Option<crate::update::Release> {
        let u = self.upd.lock().unwrap_or_else(|e| e.into_inner());
        u.clone().filter(|r| crate::update::is_newer(&r.tag, crate::update::current()) && !r.apk.is_empty())
    }

    /// "Para vos": lo más leído de tu fuente con tus dos géneros favoritos (sacados de tus mangas).
    pub fn ask_para_vos(&mut self) {
        let mut count: HashMap<String, usize> = HashMap::new();
        for s in &self.store.series {
            if let Some(g) = s.ani_id.and_then(|id| self.store.genres.get(&id)) {
                for x in g {
                    *count.entry(x.clone()).or_default() += 1;
                }
            }
        }
        let mut top: Vec<(String, usize)> = count.into_iter().collect();
        top.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let genres: Vec<String> = top.into_iter().take(2).map(|(g, _)| g).collect();
        if genres.is_empty() || sources::main().is_none() {
            return;
        }
        self.home_rows.retain(|r| r.name != "PARA VOS");
        let token = self.next_token();
        let cached = self.home_cache.row(&sources::installed_key(), "PARA VOS");
        self.home_rows.insert(0, HomeRow { name: "PARA VOS".into(), token, items: cached });
        self.jobs.send(Job::ParaVos { token, genres });
    }

    /// Pide los géneros de AniList de los mangas que todavía no los tienen.
    pub fn ask_genres(&mut self) {
        let ids: Vec<i64> = self.store.series.iter().filter_map(|s| s.ani_id).filter(|id| !self.store.genres.contains_key(id)).take(100).collect();
        if !ids.is_empty() {
            self.jobs.send(Job::AniGenres { ids });
        }
    }

    /// Cambia estado, progreso o nota de un manga en AniList (y acá, al toque).
    pub fn ani_set(&mut self, si: usize, status: Option<&str>, progress: Option<i64>, score: Option<i64>) {
        if self.store.anilist_token.is_empty() {
            return;
        }
        let Some(s) = self.store.series.get(si) else { return };
        let (url, title, ani) = (s.url.clone(), s.title.clone(), s.ani_id);
        let mut st = self.store.ani_of(si).cloned().or_else(|| self.ani_pending.get(&url).cloned()).unwrap_or_default();
        if let Some(x) = status {
            st.status = x.to_string();
        }
        if let Some(x) = progress {
            st.progress = x.max(0);
        }
        if let Some(x) = score {
            st.score = x.clamp(0, 10);
        }
        if st.status.is_empty() {
            st.status = "CURRENT".into();
        }
        match ani {
            Some(id) => {
                self.store.ani.insert(id, st.clone());
            }
            None => {
                self.ani_pending.insert(url.clone(), st.clone());
            }
        }
        self.dirty = true;
        self.jobs.send(Job::AniSet { token: self.store.anilist_token.clone(), url, title, ani, status: Some(st.status), progress, score });
    }

    /// Pone el capítulo donde vas según el progreso de AniList (si AniList va más adelante).
    fn apply_ani_progress(&mut self, i: usize, progress: i64) {
        let s = &mut self.store.series[i];
        if progress <= 0 || s.chapters.is_empty() {
            return;
        }
        let nums: Vec<f64> = s.chapters.iter().enumerate().map(|(k, c)| store::chapter_number(c, k).parse::<f64>().unwrap_or(k as f64 + 1.0)).collect();
        let p = progress as f64;
        let done = nums.iter().filter(|n| **n <= p).count();
        if done > s.done {
            s.done = done;
            let next = nums.iter().position(|n| *n > p).unwrap_or(nums.len() - 1);
            if next > s.chapter {
                s.chapter = next;
                s.page = 0;
            }
            self.dirty = true;
        }
    }

    pub fn time(&self, ctx: &egui::Context) -> f64 {
        ctx.input(|i| i.time)
    }

    pub fn screen(&self) -> Screen {
        self.stack.last().cloned().unwrap_or_else(|| self.tab.clone())
    }

    pub fn push(&mut self, s: Screen) {
        if s == Screen::Reader && self.stack.last() == Some(&Screen::Reader) {
            return;
        }
        self.stack.push(s);
        self.ficha_more = false;
    }

    pub fn back(&mut self) {
        if let Some(Screen::Reader) = self.stack.last() {
            self.close_reader();
        }
        if self.stack.last() == Some(&Screen::Guide) {
            self.store.guide_seen = true;
            self.dirty = true;
        }
        self.stack.pop();
    }

    pub fn go_tab(&mut self, s: Screen) {
        let changed = s != self.tab || !self.stack.is_empty();
        if self.stack.contains(&Screen::Reader) {
            self.close_reader();
        }
        self.stack.clear();
        if s == Screen::Settings && self.tab == Screen::Settings {
            // tocar AJUSTES estando adentro vuelve al resumen
            self.cfg_sec = 0;
        }
        if changed {
            self.tab_anim = Some(self.now);
        }
        if s == Screen::Explore && self.explore.items.is_empty() && !self.explore.loading && self.explore.src != LIB {
            self.explore_search();
        }
        self.tab = s;
    }

    pub fn toast(&mut self, s: impl Into<String>, t: f64) {
        self.toast = Some((s.into(), t));
    }

    pub fn next_token(&mut self) -> u64 {
        self.token += 1;
        self.token
    }

    /// Imagen de una dirección (portada o página): la pide la primera vez.
    pub fn texture(&mut self, key: &str, url: &str, max_w: u32) -> Option<TextureHandle> {
        if url.is_empty() {
            return None;
        }
        if !key.starts_with("pg:") {
            let now = self.last_frame;
            match self.tex_used.get_mut(key) {
                Some(u) => *u = now,
                None => {
                    self.tex_used.insert(key.to_string(), now);
                }
            }
        }
        match self.tex.get(key) {
            Some(Tex::Ready(t)) => Some(t.clone()),
            Some(_) => None,
            None => {
                self.tex.insert(key.to_string(), Tex::Loading);
                self.jobs.send(Job::Img { key: key.to_string(), url: url.to_string(), max_w });
                None
            }
        }
    }

    pub fn cover(&mut self, url: &str) -> Option<TextureHandle> {
        self.texture(url, url, 480)
    }

    /// Pide de nuevo populares y los capítulos de tu biblioteca (cada 3 horas como mucho por serie).
    pub fn refresh_all(&mut self) {
        if sources::main().is_some() {
            // lo de la última vez se ve ya; lo nuevo lo reemplaza cuando llega
            let src = sources::installed_key();
            self.popular = self.home_cache.popular(&src);
            self.jobs.send(Job::Popular);
            self.home_rows.clear();
            // las filas de todas tus fuentes, juntas por nombre (las mismas de siempre, mezcladas adentro)
            for name in sources::all_rows() {
                let token = self.next_token();
                let cached = self.home_cache.row(&src, &name);
                self.home_rows.push(HomeRow { name: name.clone(), token, items: cached });
                self.jobs.send(Job::Row { token, name });
            }
            self.ask_para_vos();
        }
        let now = store::now();
        for s in self.store.series.iter().filter(|s| !s.url.starts_with("local:")) {
            if now.saturating_sub(s.checked) > 3 * 3600 || s.chapters.is_empty() {
                self.jobs.send_low(Job::Chapters { url: s.url.clone() });
            }
        }
    }

    /// Instala una de las fuentes sugeridas (del repositorio de Panel) con un toque.
    pub fn install_suggested(&mut self, id: &str, t: f64) {
        let repo = sources::panel_repo();
        let Some(entry) = sources::suggested_entry(id) else { return };
        if repo.is_empty() {
            self.toast(i18n::tr("Todavía no hay repositorio de Panel: agregalo a mano abajo"), t);
            return;
        }
        if !self.store.src_repos.contains(&repo) {
            self.store.src_repos.push(repo.clone());
            self.dirty = true;
        }
        if self.busy.is_none() {
            self.busy = Some(entry.id.clone());
            self.jobs.send(Job::Install { loc: repo, entry });
        }
    }

    pub fn set_source_option(&mut self, src: &str, opt: &str, k: usize) {
        self.store.src_opts.entry(src.to_string()).or_default().insert(opt.to_string(), k);
        sources::set_options(&self.store.src_opts);
        self.dirty = true;
        self.sources_changed();
    }

    pub fn uninstall_source(&mut self, id: &str) {
        sources::uninstall(id);
        if self.store.src_main == id {
            let next = sources::installed().first().map(|s| s.id.clone()).unwrap_or_default();
            self.store.src_main = next.clone();
            sources::set_main(&next);
        }
        self.dirty = true;
        self.sources_changed();
    }

    pub fn sources_changed(&mut self) {
        self.explore = ExploreState { src: LIB.to_string(), ..Default::default() };
        self.search = SearchState::default();
        self.refresh_all();
    }

    pub fn explore_search(&mut self) {
        let t = self.next_token();
        let e = &mut self.explore;
        if e.src == sources::ALL {
            e.token = t;
            e.items.clear();
            e.loading = true;
            e.more = true;
            e.next = sources::main().map(|s| s.browse.page_size).unwrap_or(20);
            e.error.clear();
            e.scroll_to_top = true;
            self.jobs.send(Job::Browse { token: t, q: Query { src: sources::ALL.into(), text: e.query.trim().to_string(), ..Default::default() }, offset: 0 });
            return;
        }
        let Some(spec) = sources::by_id(&e.src) else {
            e.error = i18n::tr("Todavía no tenés fuentes: instalá una en Ajustes.").into();
            return;
        };
        e.src = spec.id.clone();
        let sorts = &spec.filters.sorts;
        let sort = if e.query.trim().is_empty() { sorts.get(e.sort).or(sorts.first()).map(|x| x[1].clone()).unwrap_or_default() } else { spec.filters.search_sort.clone() };
        e.token = t;
        e.items.clear();
        e.loading = true;
        e.more = true;
        e.next = spec.browse.page_size;
        e.error.clear();
        e.scroll_to_top = true;
        self.jobs.send(Job::Browse { token: t, q: Query { src: spec.id.clone(), text: e.query.trim().to_string(), sort, include: e.include.clone(), exclude: e.exclude.clone(), status: e.status.clone(), types: e.types.clone(), ..Default::default() }, offset: 0 });
    }

    pub fn explore_more(&mut self) {
        let e = &mut self.explore;
        if e.loading || !e.more {
            return;
        }
        if e.src == sources::ALL {
            e.loading = true;
            let off = e.next;
            e.next += sources::main().map(|s| s.browse.page_size).unwrap_or(20);
            self.jobs.send(Job::Browse { token: e.token, q: Query { src: sources::ALL.into(), text: e.query.trim().to_string(), ..Default::default() }, offset: off });
            return;
        }
        let Some(spec) = sources::by_id(&e.src) else { return };
        let sorts = &spec.filters.sorts;
        let sort = if e.query.trim().is_empty() { sorts.get(e.sort).or(sorts.first()).map(|x| x[1].clone()).unwrap_or_default() } else { spec.filters.search_sort.clone() };
        e.loading = true;
        let off = e.next;
        e.next += spec.browse.page_size;
        self.jobs.send(Job::Browse { token: e.token, q: Query { src: spec.id.clone(), text: e.query.trim().to_string(), sort, include: e.include.clone(), exclude: e.exclude.clone(), status: e.status.clone(), types: e.types.clone(), ..Default::default() }, offset: off });
    }

    pub fn search_go(&mut self) {
        let q = self.search.query.trim().to_string();
        if q.chars().count() < 2 || q == self.search.asked {
            return;
        }
        let t = self.next_token();
        self.search.asked = q.clone();
        self.search.token = t;
        self.search.items.clear();
        if sources::main().is_some() {
            self.search.loading = true;
            self.jobs.send(Job::Browse { token: t, q: Query { src: sources::ALL.into(), text: q, ..Default::default() }, offset: 0 });
        }
    }

    /// Abre la ficha de un manga (y pide lo que falte).
    pub fn open_ficha(&mut self, item: Item) {
        let url = item.url.clone();
        if !self.details.contains_key(&url) {
            self.details.insert(url.clone(), None);
            self.jobs.send(Job::Details { url: url.clone(), title: item.title.clone() });
        }
        if self.store.find(&url).is_none() && !self.web_chapters.contains_key(&url) && !url.starts_with("local:") {
            self.web_chapters.insert(url.clone(), None);
            self.jobs.send(Job::Chapters { url: url.clone() });
        }
        self.web.insert(url.clone(), item);
        // si se abrió tocando una portada, esa portada vuela hasta su lugar en la ficha
        self.ficha_from = self.tapped_cover.take().map(|r| (r, self.now));
        self.push(Screen::Ficha(url));
    }

    pub fn add_series(&mut self, url: &str) -> usize {
        if let Some(i) = self.store.find(url) {
            return i;
        }
        let it = self.web.get(url).cloned().unwrap_or(Item { title: url.to_string(), url: url.to_string(), cover: String::new() });
        let chapters = self.web_chapters.get(url).cloned().flatten().and_then(|r| r.ok()).unwrap_or_default();
        self.store.series.push(store::Series {
            title: crate::sources::clean_title(&it.title, &it.url),
            url: it.url.clone(),
            cover: it.cover.clone(),
            checked: if chapters.is_empty() { 0 } else { store::now() },
            chapters,
            ..Default::default()
        });
        if self.store.series.last().is_some_and(|s| s.chapters.is_empty()) {
            self.jobs.send(Job::Chapters { url: url.to_string() });
        }
        self.dirty = true;
        self.store.series.len() - 1
    }

    pub fn remove_series(&mut self, url: &str) {
        self.store.series.retain(|s| s.url != url);
        // en tus otros aparatos también se saca
        if !url.starts_with("local:") {
            self.store.sync.removed.insert(url.to_string(), crate::sync::now());
        }
        self.dirty = true;
    }

    /// Abre el lector en un capítulo (en la página donde quedaste si es el mismo).
    /// Abre el capítulo anterior desde su última página (al deslizar hacia atrás en la primera).
    pub fn open_reader_at_end(&mut self, si: usize, ch: usize) {
        self.open_reader(si, ch);
        if let Some(rd) = self.reader.as_mut() {
            rd.at_end = true;
            rd.positioned = false;
            rd.start_page = 0;
            rd.page = 0;
            rd.seen = 0;
        }
    }

    pub fn open_reader(&mut self, si: usize, ch: usize) {
        let Some(c) = self.store.series.get(si).and_then(|s| s.chapters.get(ch)).cloned() else { return };
        let token = self.next_token();
        let s = &self.store.series[si];
        let start_page = if s.chapter == ch { s.page } else { 0 };
        self.jobs.send(Job::Pages { token, url: c.url.clone() });
        let s = &mut self.store.series[si];
        s.chapter = ch;
        s.last_read = store::now();
        if ch == 0 || s.new_count > 0 {
            s.new_count = 0;
        }
        self.dirty = true;
        // páginas del capítulo anterior: fuera de la memoria
        if let Some(old) = self.reader.take() {
            self.forget_pages(&old);
        }
        self.reader = Some(Reader {
            series: si,
            chapter: ch,
            token,
            pages: None,
            scroll: 0.0,
            zoom: 1.0,
            zoom_to: None,
            pan_v: egui::Vec2::ZERO,
            pan_x: 0.0,
            vel: 0.0,
            bars: false,
            sheet: false,
            start_page,
            positioned: start_page == 0,
            taps: Default::default(),
            seen: start_page,
            finished: false,
            finish_t: 0.0,
            dragging_slider: false,
            moved: 0.0,
            ratios: vec![],
            over: 0.0,
            last_t: 0.0,
            page: start_page,
            half: 0,
            flip: None,
            drag_dx: 0.0,
            pan_y: 0.0,
            dir_sheet: false,
            opened: self.now,
            at_end: false,
            under: 0.0,
        });
        self.push(Screen::Reader);
        self.pushed_at = self.now;
    }

    /// Vuelve a pedir el capítulo abierto (si falló).
    pub fn open_reader_again(&mut self) {
        let Some(r) = self.reader.as_ref() else { return };
        let (si, ch) = (r.series, r.chapter);
        self.stack.retain(|s| *s != Screen::Reader);
        self.open_reader(si, ch);
    }

    fn forget_pages(&mut self, r: &Reader) {
        if let Some(Ok(pages)) = &r.pages {
            for p in pages {
                self.drop_tex(&p.key);
            }
        }
    }

    pub fn close_reader(&mut self) {
        if let Some(r) = self.reader.take() {
            self.forget_pages(&r);
        }
        self.dirty = true;
    }

    /// Terminaste el capítulo: combo, estadísticas y AniList.
    pub fn finish_chapter(&mut self, t: f64) {
        let Some(r) = self.reader.as_mut() else { return };
        if r.finished {
            return;
        }
        r.finished = true;
        r.finish_t = t;
        let (si, ch) = (r.series, r.chapter);
        let now = store::now();
        self.store.combo = if now.saturating_sub(self.store.combo_last) < 20 * 60 { self.store.combo + 1 } else { 1 };
        self.store.combo_last = now;
        self.store.day().chapters += 1;
        let s = &mut self.store.series[si];
        s.done = s.done.max(ch + 1);
        s.last_read = now;
        if ch + 1 < s.chapters.len() {
            s.chapter = ch + 1;
            s.page = 0;
        }
        self.dirty = true;
        if !self.store.anilist_token.is_empty() {
            let s = &self.store.series[si];
            let progress = store::chapter_number(&s.chapters[ch], ch).split('.').next().and_then(|n| n.parse::<i64>().ok()).unwrap_or(ch as i64 + 1);
            self.jobs.send(Job::AniSave { token: self.store.anilist_token.clone(), title: s.title.clone(), ani: s.ani_id, url: s.url.clone(), progress });
            if let Some(id) = s.ani_id {
                let e = self.store.ani.entry(id).or_default();
                e.progress = e.progress.max(progress);
                if e.status.is_empty() || e.status == "PLANNING" || e.status == "PAUSED" {
                    e.status = "CURRENT".into();
                }
            }
        }
    }

    fn handle(&mut self, d: Done, t: f64, ctx: &egui::Context) {
        match d {
            Done::Folder(dir, dirs, books) => {
                // si ya entraste a otra carpeta, esta no va
                if dir == self.folder {
                    let same = self.folder_list.as_ref().is_some_and(|(p, ..)| *p == dir);
                    self.folder_list = Some((dir, dirs, books, t));
                    if !same {
                        self.folder_at = t;
                    }
                }
                self.folder_busy = false;
            }
            Done::Img { key, img, strips, ratio } => {
                // una página de un capítulo que ya se cerró no se guarda
                if key.starts_with("pg:") && !self.tex.contains_key(&key) {
                    return;
                }
                match img {
                    Ok(ci) => {
                        let h = ctx.load_texture(&key, ci, theme::SMOOTH);
                        self.tex_at.insert(key.clone(), t);
                        if !strips.is_empty() {
                            let total: usize = strips.iter().map(|s| s.size()[1]).sum::<usize>().max(1);
                            let mut y = 0;
                            let mut v = vec![];
                            for (i, s) in strips.into_iter().enumerate() {
                                let y1 = y + s.size()[1];
                                v.push((y as f32 / total as f32, y1 as f32 / total as f32, None));
                                self.strip_up.push_back((key.clone(), i, s));
                                y = y1;
                            }
                            self.strips.insert(key.clone(), v);
                        }
                        if let Some(r) = self.reader.as_mut() {
                            if let Some(Ok(pages)) = r.pages.as_mut() {
                                if let Some(p) = pages.iter_mut().find(|p| p.key == key) {
                                    p.ratio = ratio;
                                }
                            }
                        }
                        self.tex.insert(key, Tex::Ready(h));
                    }
                    Err(_) => {
                        self.tex.insert(key, Tex::Failed);
                    }
                }
            }
            Done::Browse { token, offset, result } => {
                if token == self.explore.token {
                    let e = &mut self.explore;
                    e.loading = false;
                    match result {
                        Ok(v) => {
                            let ps = sources::by_id(&e.src).map(|s| s.browse.page_size).unwrap_or(32);
                            e.more = v.len() >= ps;
                            if offset == 0 {
                                e.items = v;
                            } else {
                                for it in v {
                                    if !e.items.iter().any(|x| x.url == it.url) {
                                        e.items.push(it);
                                    }
                                }
                            }
                        }
                        Err(err) => {
                            e.more = false;
                            e.error = err;
                        }
                    }
                } else if token == self.search.token {
                    self.search.loading = false;
                    if let Ok(v) = result {
                        self.search.items = v;
                    }
                }
            }
            Done::Popular(r) => {
                match &r {
                    Ok((list, from)) => {
                        let src = sources::installed_key();
                        if self.home_cache.src != src {
                            self.home_cache = HomeCache { src, ..Default::default() };
                        }
                        self.home_cache.popular = list.iter().take(30).map(|t| (t.title.clone(), t.cover.clone(), t.score, t.url.clone())).collect();
                        self.home_cache.popular_from = from.clone();
                        self.home_cache.save();
                        self.popular = Some(r);
                    }
                    // sin internet: queda lo de la última vez (si había)
                    Err(_) if matches!(self.popular, Some(Ok(_))) => {}
                    Err(_) => self.popular = Some(r),
                }
            }
            Done::Chapters { url, result } => {
                if let Some(i) = self.store.find(&url) {
                    let s = &mut self.store.series[i];
                    if let Ok(v) = &result {
                        let before = s.chapters.len();
                        if before > 0 && v.len() > before {
                            s.new_count += v.len() - before;
                        }
                        // dónde ibas se guarda por posición: si la lista nueva cambió (capítulos que se
                        // agregan en el medio, otro orden), se vuelve a ubicar por la dirección del capítulo
                        let at = s.chapters.get(s.chapter).map(|c| c.url.clone());
                        let read_to = s.done.checked_sub(1).and_then(|k| s.chapters.get(k)).map(|c| c.url.clone());
                        s.chapters = v.clone();
                        if let Some(k) = at.and_then(|u| s.chapters.iter().position(|c| c.url == u)) {
                            s.chapter = k;
                        }
                        if let Some(k) = read_to.and_then(|u| s.chapters.iter().position(|c| c.url == u)) {
                            s.done = k + 1;
                        }
                        s.chapter = s.chapter.min(s.chapters.len().saturating_sub(1));
                        s.done = s.done.min(s.chapters.len());
                        s.checked = store::now();
                        self.dirty = true;
                        // si vino de AniList sin capítulos todavía, recién ahora se puede poner al día
                        // (antes quedaba en el capítulo 1 aunque en AniList fueras por el 300)
                        let progress = s.ani_id.and_then(|id| self.store.ani.get(&id)).map(|a| a.progress).unwrap_or(0);
                        self.apply_ani_progress(i, progress);
                    }
                }
                self.web_chapters.insert(url, Some(result));
            }
            Done::Pages { token, result } => {
                if let Some(r) = self.reader.as_mut() {
                    if r.token == token {
                        r.pages = Some(result.map(|v| {
                            v.into_iter().enumerate().map(|(k, url)| Page { key: format!("pg:{token}:{k}"), url, ratio: 1.42, asked: false }).collect()
                        }));
                    }
                }
            }
            Done::Details { url, result } => {
                if let (Ok(d), Some(i)) = (&result, self.store.find(&url)) {
                    if d.ani_id.is_some() && self.store.series[i].ani_id.is_none() {
                        self.store.series[i].ani_id = d.ani_id;
                        self.dirty = true;
                    }
                }
                self.details.insert(url, Some(result));
            }
            Done::Repo { loc, result } => {
                self.repos.insert(loc, result);
            }
            Done::Installed(r) => {
                self.busy = None;
                match r {
                    Ok(spec) => {
                        self.toast(tf!("{} instalada ✓", "{} installed ✓", spec.name), t);
                        if self.store.src_main.is_empty() || sources::by_id(&self.store.src_main).is_none() {
                            self.store.src_main = spec.id.clone();
                            sources::set_main(&spec.id);
                        }
                        self.dirty = true;
                        self.sources_changed();
                    }
                    Err(e) => self.toast(tf!("No se pudo instalar: {e}", "Couldn't install: {e}"), t),
                }
            }
            Done::AniLogin(r) => {
                self.ani_busy = false;
                match r {
                    Ok((token, name)) => {
                        self.ani_code.clear();
                        self.ani_opened = false;
                        self.store.anilist_token = token;
                        self.store.anilist_user = name.clone();
                        self.dirty = true;
                        self.toast(tf!("AniList conectado · {name} · trayendo tu lista…", "AniList connected · {name} · getting your list…"), t);
                        self.ani_sync();
                    }
                    Err(e) => self.toast(tf!("AniList: {e}", "AniList: {e}"), t),
                }
            }
            Done::AniLinked { url, id } => {
                if let (Some(i), Some(id)) = (self.store.find(&url), id) {
                    self.store.series[i].ani_id = Some(id);
                    if let Some(st) = self.ani_pending.remove(&url) {
                        self.store.ani.insert(id, st);
                    }
                    self.dirty = true;
                }
            }
            Done::AniGenres(v) => {
                let had = self.store.genres.len();
                for (id, g) in v {
                    self.store.genres.insert(id, g);
                }
                if self.store.genres.len() > had {
                    self.dirty = true;
                    if !self.home_rows.iter().any(|r| r.name == "PARA VOS") {
                        self.ask_para_vos();
                    }
                }
            }
            Done::Msg(m) => {
                if m.starts_with("AniList") {
                    self.ani_import = None;
                }
                self.toast(m, t)
            }
            Done::LocalScan(found, readable) => {
                self.local_busy = false;
                let urls: Vec<String> = found.iter().map(|f| f.url.clone()).collect();
                // lo que ya no está en tus carpetas se va (solo de las que se pudieron leer)
                let under = |u: &str| readable.iter().any(|d| u.trim_start_matches("local:").starts_with(d.as_str()));
                self.store.series.retain(|s| !s.url.starts_with("local:") || urls.contains(&s.url) || !under(&s.url));
                let mut nuevos = 0;
                for f in found {
                    match self.store.find(&f.url) {
                        Some(i) => {
                            let s = &mut self.store.series[i];
                            if f.chapters.len() > s.chapters.len() && !s.chapters.is_empty() {
                                s.new_count += f.chapters.len() - s.chapters.len();
                            }
                            s.chapters = f.chapters;
                            s.cover = f.cover;
                        }
                        None => {
                            nuevos += 1;
                            self.store.series.push(store::Series { title: f.title, url: f.url, cover: f.cover, chapters: f.chapters, checked: store::now(), ..Default::default() });
                        }
                    }
                }
                if nuevos > 0 {
                    self.toast(tf!("{nuevos} mangas de tus carpetas ✓", "{nuevos} manga from your folders ✓"), t);
                }
                self.dirty = true;
            }
            Done::Row { token, result } => {
                if let Some(r) = self.home_rows.iter_mut().find(|r| r.token == token) {
                    match &result {
                        Ok(list) => {
                            let src = sources::installed_key();
                            if self.home_cache.src != src {
                                self.home_cache = HomeCache { src, ..Default::default() };
                            }
                            self.home_cache.rows.insert(r.name.clone(), list.iter().take(30).map(|it| (it.title.clone(), it.url.clone(), it.cover.clone())).collect());
                            self.home_cache.save();
                            r.items = Some(result);
                        }
                        Err(_) if matches!(r.items, Some(Ok(_))) => {}
                        Err(_) => r.items = Some(result),
                    }
                }
            }
            Done::AniImportStep { done, total, title } => {
                self.ani_import = Some((done, total, title));
            }
            Done::AniFound { item, chapters, ani, progress, current } => {
                let i = match self.store.find(&item.url) {
                    Some(i) => i,
                    None => {
                        self.store.series.push(store::Series {
                            title: sources::clean_title(&item.title, &item.url),
                            url: item.url.clone(),
                            cover: item.cover.clone(),
                            checked: store::now(),
                            chapters,
                            last_read: if current { store::now() } else { 0 },
                            ..Default::default()
                        });
                        self.store.series.len() - 1
                    }
                };
                self.store.series[i].ani_id = Some(ani);
                if self.store.series[i].chapters.is_empty() {
                    // sin capítulos no se sabe dónde ibas: se piden y, al llegar, se pone al día con AniList
                    self.jobs.send(Job::Chapters { url: item.url.clone() });
                }
                self.store.ani.entry(ani).or_default().progress = progress.max(self.store.ani.get(&ani).map(|a| a.progress).unwrap_or(0));
                self.apply_ani_progress(i, progress);
                self.dirty = true;
            }
            Done::AniImportEnd { added, missing, list } => {
                self.ani_import = None;
                // tu lista entera (estados, notas y progreso) y, si en AniList vas más adelante, se pone al día
                self.store.ani = list.iter().cloned().collect();
                for (id, st) in list {
                    if let Some(i) = self.store.series.iter().position(|s| s.ani_id == Some(id)) {
                        self.apply_ani_progress(i, st.progress);
                    }
                }
                self.dirty = true;
                self.ask_genres();
                let msg = match (added, missing.len()) {
                    (0, 0) => i18n::tr("AniList al día ✓").to_string(),
                    (a, 0) => tf!("AniList: {a} mangas agregados ✓", "AniList: {a} manga added ✓"),
                    (a, m) => tf!("AniList: {a} agregados · {m} no están en {}", "AniList: {a} added · {m} aren't on {}", sources::main_name()),
                };
                self.toast(msg, t);
            }
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let t = self.time(&ctx);
        self.now = t;
        // lo más grande que aguanta la placa: nada de lo que se decodifica puede pasarse (cierra la app)
        crate::jobs::MAX_SIDE.store(ctx.input(|i| i.max_texture_side) as u32, std::sync::atomic::Ordering::Relaxed);
        // subir imágenes a la placa tarda: unas pocas por cuadro, así lo que se mueve no pega tirones
        let mut up = 0usize;
        while let Ok(d) = self.jobs.rx.try_recv() {
            if let Done::Img { img: Ok(i), .. } = &d {
                up += i.size()[0] * i.size()[1];
            }
            self.handle(d, t, &ctx);
            if up > 2_500_000 {
                ctx.request_repaint();
                break;
            }
        }
        self.upload_strips(&ctx, 2_500_000usize.saturating_sub(up).max(1));
        // botón "atrás" del teléfono
        if ctx.input(|i| i.key_pressed(egui::Key::BrowserBack) || i.key_pressed(egui::Key::Escape)) {
            if let Some(pk) = self.peek.as_mut() {
                // "atrás" cierra la portada ampliada
                pk.3.get_or_insert(ctx.input(|i| i.time));
            } else if self.stack.is_empty() && self.tab == Screen::Settings && self.cfg_sec != 0 {
                // dentro de una categoría de Ajustes, "atrás" vuelve al resumen
                self.cfg_sec = 0;
            } else if !self.stack.is_empty() && t - self.pushed_at > 0.5 {
                self.back();
            }
        }
        self.offline_plan(t);
        self.sync_tick(&ctx, t);
        self.update_tick(&ctx, t);
        if !self.upd_told {
            if let Some(r) = self.update_available() {
                self.upd_told = true;
                let _ = (r, t);
            }
        }
        self.trim_textures(t);
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(theme::BG)).show(ui, |ui| {
            crate::ui::draw(self, ui, t);
        });
        // teclado en pantalla: aparece cuando hay un campo de texto activo
        let wants = ctx.egui_wants_keyboard_input();
        if wants != self.kb_open {
            self.kb_open = wants;
            crate::platform::keyboard(wants);
        }
        if self.dirty && t - self.save_at > 1.0 {
            self.store.save();
            self.dirty = false;
            self.save_at = t;
        }
        self.last_frame = t;
    }
}
