#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#![allow(deprecated)]
//! Panel — lector de mangas. Etapa 1: biblioteca y lector de archivos locales.
use crate::i18n::tf;

mod i18n;
mod update;
mod usb;
mod library;
mod loader;
mod music;
mod music_local;
mod spotify;
mod offline;
mod net;
mod pdf;
mod physics;
mod single;
mod sources;
mod ui_guide;
mod store;
mod sync;
mod sync_pc;
mod theme;
mod ui_ficha;
mod ui_library;
mod ui_lock;
mod ui_music;
mod ui_band;
mod ui_reader;
mod ui_settings;
mod ui_sources;

use eframe::egui::{self, Color32, TextureHandle, ViewportCommand};
use library::Series;
use loader::{Done, Job, Loader};
use std::collections::HashMap;
use std::time::Instant;
use store::Store;


#[derive(PartialEq, Clone, Copy)]
pub enum Screen {
    Library,
    Reader,
    Sources,
}

pub struct Cover {
    pub tex: TextureHandle,
    pub color: Color32,
}

/// La prueba de una fuente que estás armando (F3 › Fuentes › PROBAR UNA FUENTE).
pub struct SrcTest {
    pub path: std::path::PathBuf,
    pub spec: Option<sources::Spec>,
    pub steps: std::sync::Arc<std::sync::Mutex<Vec<sources::TestStep>>>,
    pub done: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

/// El actualizador: lo que se sabe de la última versión y si se está bajando.
#[derive(Default)]
pub struct Upd {
    pub latest: Option<update::Release>,
    pub busy: bool,
    pub error: Option<String>,
    /// El Panel nuevo ya bajado (falta cambiarlo por este y reabrir).
    pub ready: Option<std::path::PathBuf>,
    pub told: bool,
}

pub struct App {
    pub upd: std::sync::Arc<std::sync::Mutex<Upd>>,
    pub upd_progress: std::sync::Arc<std::sync::atomic::AtomicU32>,
    /// Se cerró el aviso de versión nueva (vuelve a aparecer la próxima vez que abrís Panel).
    pub upd_hidden: bool,
    pub src_test: Option<SrcTest>,
    pub music: music::Music,
    pub offline: offline::Offline,
    pub win_w: f32,
    pub vinyl_ang: f32,
    pub offline_sent: f64,
    pub music_open: bool,
    /// Franja del lector P: tema actual (id, cuándo cambió) y carátula del anterior.
    pub band_track: (String, f64),
    pub band_old: String,
    pub carry_auto: bool,
    pub open_at_end: bool,
    music_saved: f64,
    pub ficha: Option<ui_ficha::Ficha>,
    pub details: HashMap<String, Option<Result<net::Details, String>>>,
    pub store: Store,
    pub series: Vec<Series>,
    pub covers: Vec<Option<Cover>>,
    /// Portadas en alta (para las franjas grandes de arriba), por serie.
    pub covers_hd: HashMap<String, Option<TextureHandle>>,
    /// Banners anchos de AniList (para la franja grande elegida).
    pub banners: HashMap<String, TextureHandle>,
    pub loader: Loader,
    pub screen: Screen,
    pub lib: ui_library::LibState,
    pub reader: Option<ui_reader::Reader>,
    pub token: u64,
    t0: Instant,
    last_esc: f64,
    dirty_at: Option<f64>,
    pub toast: Option<(String, f64)>,
    pub url_tex: HashMap<String, Option<TextureHandle>>,
    /// Cuándo se usó por última vez cada imagen de `url_tex` (para soltar las que no se ven hace rato).
    pub url_used: HashMap<String, f64>,
    pub url_trim_at: f64,
    /// Hora del cuadro actual.
    pub frame_t: f64,
    pub src: ui_sources::SourcesState,
    pub settings_open: bool,
    /// Primeros pasos (la primera vez y desde F3).
    pub guide_open: bool,
    pub guide_time: f64,
    /// Se fue de la guía a Ajustes: al cerrar Ajustes se vuelve a la guía.
    pub guide_back: bool,
    /// F3 › Música: qué sub-pestaña (YouTube, tu música, Spotify).
    pub music_set_tab: usize,
    pub settings_tab: usize,
    pub settings_time: f64,
    pub locked: bool,
    pub lock_time: f64,
    last_input: f64,
    pub trending: Vec<net::Trend>,
    /// Filas extra de WeebCentral: actualizados, nuevos y "para vos".
    pub wc_rows: Vec<(String, Vec<net::Trend>)>,
    wc_rows_asked: bool,
    para_vos_retry: bool,
    pub trending_from: String,
    pub ani_busy: bool,
    /// Ajustes › Bloqueo: la animación que recién tocaste (y cuándo), para verla en la vista previa.
    pub lock_show: Option<(u8, f64)>,
    pub lock_heap: Option<ui_lock::Heap>,
    pub lock_cast: ui_lock::Cast,
    /// Imágenes lisas (una hoja en blanco, un cartel vacío): el bloqueo no las usa.
    pub blank_tex: std::collections::HashSet<egui::TextureId>,
    ani_queue: Vec<(String, String)>,
    genres_asked: std::collections::HashSet<i64>,
    ani_last: f64,
    pub import_status: Option<(usize, usize, String)>,
    pub import_missing: Vec<String>,
    /// F3 › Fuentes: lo que trae cada repositorio, lo que se escribe y lo que se está instalando.
    pub repos: HashMap<String, Result<sources::Repo, String>>,
    pub repo_input: String,
    pub src_busy: Option<String>,
    pub sync: sync_pc::SyncUi,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::install_fonts(&cc.egui_ctx);
        cc.egui_ctx.set_theme(egui::Theme::Light);
        cc.egui_ctx.all_styles_mut(|style| {
            style.visuals.selection.bg_fill = theme::ORANGE;
            style.visuals.selection.stroke.color = theme::INK;
            style.visuals.text_cursor.stroke.color = theme::INK;
        });
        let mut store = Store::load();
        if store.auto_scale == 0 {
            // la velocidad automática pasó de 1-10 a 1-20 (más pasos lentos y medios): la más parecida
            const OLD: [f32; 11] = [0.0, 25.0, 45.0, 70.0, 100.0, 140.0, 190.0, 250.0, 330.0, 430.0, 560.0];
            let px = OLD[store.auto_speed.clamp(1, 10) as usize];
            store.auto_speed = (1..=ui_reader::AUTO_MAX).min_by(|a, b| (ui_reader::SPEEDS[*a as usize] - px).abs().total_cmp(&(ui_reader::SPEEDS[*b as usize] - px).abs())).unwrap_or(10);
            store.timer_secs = store.timer_secs.max(ui_reader::TIMER_STEPS[0]);
            store.auto_scale = 1;
        }
        i18n::set(&store.lang);
        // títulos que quedaron mal guardados ("cover" en vez del nombre): se arreglan solos
        for w in store.web_series.iter_mut() {
            let fixed = sources::clean_title(&w.title, &w.url);
            if fixed != w.title {
                w.title = fixed;
            }
        }
        // sin internet: carpetas de lo bajado (la de capítulos va escondida dentro de la biblioteca)
        if let Some(d) = store.library_dirs.first() {
            offline::set_root(d);
        }
        offline::set_music_dir(&store.music_dir);
        {
            let old = music::data_dir().join("musica");
            std::thread::spawn(move || offline::migrate_music(&old));
        }
        let mut music = music::Music::new(cc.egui_ctx.clone(), store.music_volume);
        // la cola de la otra vez, lista para seguir con ▶ desde el segundo donde quedó
        music.queue = store.music_queue.clone();
        music.idx = store.music_idx.filter(|&i| i < music.queue.len());
        music.shuffle = store.music_shuffle;
        music.repeat = store.music_repeat.min(2);
        if music.idx.is_some() {
            music.resume_at = Some(store.music_pos);
        }
        music.restore_next();
        // actualizador: borra lo que quedó de la vez anterior y se fija si hay una versión nueva
        update::cleanup();
        let upd = std::sync::Arc::new(std::sync::Mutex::new(Upd::default()));
        if !update::current().is_empty() {
            let (u, c) = (upd.clone(), cc.egui_ctx.clone());
            // al abrir y después cada 20 minutos (si publicás con Panel abierto, aparece igual)
            std::thread::spawn(move || loop {
                if let Ok(r) = update::latest() {
                    u.lock().unwrap_or_else(|e| e.into_inner()).latest = Some(r);
                    c.request_repaint();
                }
                std::thread::sleep(update::RECHECK);
            });
        }
        let mut app = App {
            upd,
            upd_progress: Default::default(),
            upd_hidden: false,
            src_test: None,
            offline: {
                // la caché de portadas del disco nunca pasa de 400 MB
                std::thread::spawn(|| net::trim_dir(&net::cache_dir(), 400 * 1024 * 1024));
                offline::Offline::new(cc.egui_ctx.clone())
            },
            win_w: 1440.0,
            vinyl_ang: 0.0,
            offline_sent: -100.0,
            music,
            music_open: false,
            band_track: (String::new(), 0.0),
            band_old: String::new(),
            carry_auto: false,
            open_at_end: false,
            music_saved: 0.0,
            store,
            series: vec![],
            covers: vec![],
            covers_hd: HashMap::new(),
            banners: HashMap::new(),
            loader: Loader::new(cc.egui_ctx.clone()),
            screen: Screen::Library,
            lib: ui_library::LibState::default(),
            reader: None,
            token: 0,
            t0: Instant::now(),
            last_esc: -10.0,
            dirty_at: None,
            toast: None,
            url_tex: HashMap::new(),
            url_used: HashMap::new(),
            url_trim_at: 0.0,
            frame_t: 0.0,
            src: ui_sources::SourcesState::default(),
            settings_open: false,
            guide_open: false,
            guide_time: 0.0,
            guide_back: false,
            music_set_tab: 0,
            settings_tab: 0,
            settings_time: 0.0,
            locked: false,
            lock_time: 0.0,
            last_input: 0.0,
            trending: vec![],
            wc_rows: vec![],
            wc_rows_asked: false,
            para_vos_retry: false,
            trending_from: String::new(),
            ani_busy: false,
            lock_show: None,
            lock_heap: None,
            lock_cast: Default::default(),
            blank_tex: Default::default(),
            ani_queue: vec![],
            ficha: None,
            details: HashMap::new(),
            genres_asked: Default::default(),
            ani_last: 0.0,
            import_status: None,
            import_missing: vec![],
            repos: HashMap::new(),
            repo_input: String::new(),
            src_busy: None,
            sync: Default::default(),
        };
        sources::set_main(&app.store.src_main);
        sources::set_options(&app.store.src_opts);
        app.guide_open = !app.store.guide_seen;
        app.music.sp.restore(&app.store.spotify_client_id, &app.store.spotify_refresh);
        if !app.store.music_local_dirs.is_empty() {
            let d = app.store.music_local_dirs.clone();
            app.music.scan_local(d);
        }
        app.rescan();
        app.loader.send(Job::Trending);
        if app.ani_logged() {
            app.loader.send(Job::AniSync { token: app.store.anilist_token.clone(), user: app.store.anilist_user_id });
        }
        let orphans = app.store.web_series.iter().filter(|w| sources::for_url(&w.url).is_none()).count();
        if orphans > 0 {
            app.toast(tf!("{orphans} series necesitan su fuente · instalala en F3 › Fuentes", "{orphans} series need their source · install it in F3 › Sources"));
        }
        // revisar capítulos nuevos de tus fuentes (cada 3 horas como mucho)
        let now = store::now();
        for w in &app.store.web_series {
            if now.saturating_sub(w.checked) > 3 * 3600 {
                app.loader.send(Job::WcChapters { url: w.url.clone() });
            }
        }
        app
    }

    pub fn open_settings_tab(&mut self, tab: usize) {
        self.settings_open = true;
        self.settings_tab = tab;
        self.settings_time = self.time();
    }

    /// Instala una de las fuentes sugeridas (suma el repositorio de Panel si hace falta).
    pub fn install_suggested(&mut self, id: &str) {
        let repo = sources::panel_repo();
        let Some(entry) = sources::suggested_entry(id) else { return };
        if repo.is_empty() {
            self.toast(i18n::tr("Todavía no hay repositorio de Panel: agregalo a mano en F3 › Fuentes"));
            return;
        }
        if !self.store.src_repos.contains(&repo) {
            self.store.src_repos.push(repo.clone());
            self.save_now();
        }
        if self.src_busy.is_none() {
            self.src_busy = Some(entry.id.clone());
            self.loader.send(Job::SrcInstall { loc: repo, entry });
        }
    }

    /// Cambió la lista de fuentes o la principal: se piden de nuevo Populares y las filas de Explorar.
    pub fn sources_changed(&mut self) {
        self.trending.clear();
        self.wc_rows.clear();
        self.wc_rows_asked = false;
        self.para_vos_retry = false;
        self.loader.send(Job::Trending);
        self.src = ui_sources::SourcesState::default();
        // las series que ya estaban y no tenían capítulos (la fuente faltaba) se revisan otra vez
        for w in &self.store.web_series {
            if w.chapters.is_empty() {
                self.loader.send(Job::WcChapters { url: w.url.clone() });
            }
        }
    }

    /// Trae a la biblioteca lo que tenés en AniList (leyendo, en pausa, releyendo, planeo leer).
    pub fn start_import_anilist(&mut self) {
        if !self.ani_logged() || self.import_status.is_some() {
            return;
        }
        let have: Vec<i64> = self.store.anilist_ids.values().copied().collect();
        self.import_status = Some((0, 0, i18n::tr("leyendo tu lista…").into()));
        self.import_missing.clear();
        self.loader.send(Job::ImportAniList { token: self.store.anilist_token.clone(), user: self.store.anilist_user_id, have });
    }

    /// Una página de WeebCentral guardada con Ctrl+S → suma las series que falten.
    pub fn start_import_saved(&mut self) {
        if self.import_status.is_some() {
            return;
        }
        let Some(path) = rfd::FileDialog::new().set_title(i18n::tr("Página guardada de una de tus fuentes")).add_filter(i18n::tr("Página web"), &["html", "htm", "mhtml"]).pick_file() else {
            return;
        };
        let html = match std::fs::read(&path) {
            Ok(b) => String::from_utf8_lossy(&b).to_string(),
            Err(e) => {
                self.toast(tf!("No pude leer el archivo: {e}", "Couldn't read the file: {e}"));
                return;
            }
        };
        let items = net::wc_series_from_saved_page(&html);
        if items.is_empty() {
            self.toast(i18n::tr("No encontré series de tus fuentes en esa página"));
            return;
        }
        let have: Vec<String> = self.store.web_series.iter().map(|w| w.url.clone()).collect();
        let nuevas = items.iter().filter(|i| !have.contains(&i.url)).count();
        self.toast(tf!("{} series en la página · {} nuevas", "{} series on the page · {} new", items.len(), nuevas));
        self.import_status = Some((0, nuevas, i18n::tr("empezando…").into()));
        self.import_missing.clear();
        self.loader.send(Job::ImportSaved { items, have });
    }

    pub fn ani_logged(&self) -> bool {
        !self.store.anilist_token.is_empty()
    }

    pub fn ani_id(&self, key: &str) -> Option<i64> {
        self.store.anilist_ids.get(key).copied()
    }

    pub fn ani_entry(&self, key: &str) -> Option<net::AniEntry> {
        self.ani_id(key).and_then(|id| self.store.anilist.get(&id).cloned())
    }

    /// Cambia estado/nota/progreso en AniList (y en la copia local para verlo al instante).
    pub fn ani_update(&mut self, key: &str, status: Option<&str>, progress: Option<i64>, score: Option<i64>) {
        if !self.ani_logged() {
            return;
        }
        let Some(id) = self.ani_id(key) else {
            self.toast(i18n::tr("Todavía no encontré este manga en AniList"));
            return;
        };
        let e = self.store.anilist.entry(id).or_default();
        if let Some(s) = status {
            e.status = s.to_string();
        }
        if let Some(p) = progress {
            e.progress = p;
        }
        if let Some(sc) = score {
            e.score = sc;
        }
        if e.status.is_empty() {
            e.status = "CURRENT".into();
        }
        let st = if status.is_some() || e.status == "CURRENT" { Some(e.status.clone()) } else { None };
        self.loader.send(Job::AniSave { token: self.store.anilist_token.clone(), media: id, status: st, progress, score });
        self.mark_dirty();
    }

    /// Favorito local y, si está conectado, también en AniList.
    pub fn toggle_fav(&mut self, key: &str) {
        self.store.toggle_fav(key);
        let now_fav = self.store.is_fav(key);
        if self.ani_logged() {
            if let Some(id) = self.ani_id(key) {
                let e = self.store.anilist.entry(id).or_default();
                if e.fav != now_fav {
                    e.fav = now_fav;
                    self.loader.send(Job::AniFav { token: self.store.anilist_token.clone(), media: id });
                }
            }
        }
        self.mark_dirty();
    }

    /// Textura de una imagen por dirección (se pide en segundo plano la primera vez).
    pub fn url_texture(&mut self, url: &str) -> Option<(egui::TextureId, egui::Vec2)> {
        if url.is_empty() {
            return None;
        }
        if let Some(u) = self.url_used.get_mut(url) {
            *u = self.frame_t;
        } else {
            self.url_used.insert(url.to_string(), self.frame_t);
        }
        match self.url_tex.get(url) {
            Some(Some(t)) => Some((t.id(), t.size_vec2())),
            Some(None) => None,
            None => {
                self.url_tex.insert(url.to_string(), None);
                self.loader.send(Job::Url { key: url.to_string(), url: url.to_string() });
                None
            }
        }
    }

    /// Suelta de la memoria las imágenes que no se ven hace rato (explorando se juntan cientos).
    /// Si vuelven a hacer falta salen de la caché del disco, sin bajar de nuevo.
    fn trim_url_textures(&mut self, t: f64) {
        if t - self.url_trim_at < 5.0 || self.url_tex.len() < 240 {
            return;
        }
        self.url_trim_at = t;
        let mut old: Vec<(String, f64)> = self.url_used.iter().filter(|(_, u)| t - **u > 3.0).map(|(k, u)| (k.clone(), *u)).collect();
        old.sort_by(|a, b| a.1.total_cmp(&b.1));
        let extra = self.url_tex.len().saturating_sub(160);
        for (k, _) in old.into_iter().take(extra) {
            // solo las ya cargadas: las que están en camino se dejan (si no, se piden dos veces)
            if matches!(self.url_tex.get(&k), Some(Some(_))) {
                self.url_tex.remove(&k);
                self.url_used.remove(&k);
            }
        }
    }

    /// Portada grande de una serie: la pide la primera vez y mientras tanto usa la chica.
    pub fn cover_hd(&mut self, i: usize) -> Option<(egui::TextureId, egui::Vec2)> {
        let key = self.series.get(i)?.key.clone();
        match self.covers_hd.get(&key) {
            Some(Some(t)) => return Some((t.id(), t.size_vec2())),
            Some(None) => {}
            None => {
                self.covers_hd.insert(key.clone(), None);
                let ani = self.ani_id(&key);
                let s = &self.series[i];
                let src = if let Some(w) = self.store.web_series.iter().find(|w| w.url == s.key) {
                    loader::HdSrc::Url(w.cover.clone())
                } else if let Some(c) = &s.cover {
                    loader::HdSrc::File(c.clone())
                } else if let Some(ch) = s.chapters.iter().find(|c| !matches!(c.kind, library::Kind::Pending(_))) {
                    loader::HdSrc::Chapter(ch.clone())
                } else {
                    return None;
                };
                let src = match ani {
                    Some(id) => loader::HdSrc::Ani(id, Box::new(src)),
                    None => src,
                };
                self.loader.send(Job::CoverHd { key, src });
            }
        }
        self.covers.get(i).and_then(|c| c.as_ref()).map(|c| (c.tex.id(), c.tex.size_vec2()))
    }

    /// Pide a WeebCentral: lo recién actualizado, lo nuevo, y recomendaciones con tus 2 géneros más leídos.
    pub fn ask_wc_rows(&mut self) {
        // las filas de todas tus fuentes, juntas por nombre y mezcladas adentro
        for name in sources::all_rows() {
            self.loader.send(Job::MixRow { name, genres: vec![] });
        }
        self.ask_para_vos();
    }

    /// "Para vos": lo más leído de WeebCentral con tus dos géneros favoritos.
    pub fn ask_para_vos(&mut self) {
        let mut count: HashMap<String, usize> = HashMap::new();
        for s in &self.series {
            if let Some(g) = self.store.anilist_ids.get(&s.key).and_then(|id| self.store.genres.get(id)) {
                for x in g {
                    *count.entry(x.clone()).or_default() += 1;
                }
            }
        }
        let mut top: Vec<(String, usize)> = count.into_iter().collect();
        top.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        // los nombres de AniList y de WeebCentral casi coinciden
        let tags: Vec<String> = top.into_iter().take(2).map(|(g, _)| if g == "Sci-Fi" { "Sci-fi".to_string() } else { g }).collect();
        // en cada fuente que tenga esos géneros, mezclado
        if !tags.is_empty() {
            self.loader.send(Job::MixRow { name: "PARA VOS".into(), genres: tags });
        }
    }

    pub fn time(&self) -> f64 {
        self.t0.elapsed().as_secs_f64()
    }

    pub fn rescan(&mut self) {
        // las portadas que ya estaban cargadas se conservan (por serie), así no parpadean
        let mut old: HashMap<String, Cover> = HashMap::new();
        for (s, c) in self.series.iter().zip(self.covers.drain(..)) {
            if let Some(c) = c {
                old.insert(s.key.clone(), c);
            }
        }
        self.series = library::scan(&self.store.library_dirs, &self.store.web_series);
        self.covers = self.series.iter().map(|s| old.remove(&s.key)).collect();
        self.token += 1;
        for (i, s) in self.series.iter().enumerate() {
            if self.covers[i].is_some() {
                continue;
            }
            let key = s.key.clone();
            if let Some(w) = self.store.web_series.iter().find(|w| w.url == s.key) {
                if !w.cover.is_empty() {
                    self.loader.send(Job::CoverUrl { series: key, url: w.cover.clone() });
                }
            } else if let Some(c) = &s.cover {
                self.loader.send(Job::CoverFile { series: key, path: c.clone() });
            } else if let Some(ch) = s.chapters.iter().find(|c| !matches!(c.kind, library::Kind::Pending(_))) {
                self.loader.send(Job::Cover { series: key, chapter: ch.clone() });
            }
        }
        self.ani_queue = self
            .series
            .iter()
            .filter(|s| !self.store.anilist_ids.contains_key(&s.key))
            .map(|s| (s.key.clone(), s.title.clone()))
            .collect();
        self.lib.sel = 0;
    }

    pub fn mark_dirty(&mut self) {
        if self.dirty_at.is_none() {
            self.dirty_at = Some(self.time());
        }
    }

    /// Copia la cola de música al guardado (para seguir donde quedó la próxima vez).
    fn sync_music(&mut self) {
        self.store.music_queue = self.music.queue.clone();
        self.store.music_idx = self.music.idx;
        self.store.music_shuffle = self.music.shuffle;
        self.store.music_repeat = self.music.repeat;
        let (pos, _) = self.music.position();
        if self.music.state() != 0 {
            self.store.music_pos = pos;
        }
    }

    pub fn save_now(&mut self) {
        self.sync_music();
        self.store.save();
        self.dirty_at = None;
    }

    /// Lee el archivo de la fuente y la prueba de fondo, paso a paso.
    pub fn start_src_test(&mut self, path: std::path::PathBuf, ctx: &egui::Context) {
        use sources::TestStep;
        let steps = std::sync::Arc::new(std::sync::Mutex::new(Vec::<TestStep>::new()));
        let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let spec = std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|t| sources::resolve_extends(&t, &path.to_string_lossy()))
            .and_then(|t| serde_json::from_str::<sources::Spec>(&t).map_err(|e| tf!("el JSON no se entiende: {e}", "the JSON doesn't parse: {e}")));
        match &spec {
            Err(e) => {
                steps.lock().unwrap_or_else(|e| e.into_inner()).push(TestStep { ok: false, title: i18n::tr("Formato").into(), detail: e.clone() });
                done.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            Ok(s) => {
                let (s, st, dn, c) = (s.clone(), steps.clone(), done.clone(), ctx.clone());
                std::thread::spawn(move || {
                    sources::test_source(&s, &|step| {
                        st.lock().unwrap_or_else(|e| e.into_inner()).push(step);
                        c.request_repaint();
                    });
                    dn.store(true, std::sync::atomic::Ordering::Relaxed);
                    c.request_repaint();
                });
            }
        }
        self.src_test = Some(SrcTest { path, spec: spec.ok(), steps, done });
    }

    /// La versión nueva, si hay una más nueva que esta.
    pub fn update_available(&self) -> Option<update::Release> {
        let u = self.upd.lock().unwrap_or_else(|e| e.into_inner());
        u.latest.clone().filter(|r| update::is_newer(&r.tag, update::current()) && !r.exe.is_empty())
    }

    /// Baja la versión nueva (de fondo); cuando termina, Panel se cambia y se vuelve a abrir.
    pub fn start_update(&mut self) {
        let Some(r) = self.update_available() else { return };
        {
            let mut u = self.upd.lock().unwrap_or_else(|e| e.into_inner());
            if u.busy {
                return;
            }
            u.busy = true;
            u.error = None;
        }
        let (u, prog, url) = (self.upd.clone(), self.upd_progress.clone(), r.exe.clone());
        std::thread::spawn(move || {
            let res = update::download_exe(&url, &prog);
            let mut u = u.lock().unwrap_or_else(|e| e.into_inner());
            u.busy = false;
            match res {
                Ok(p) => u.ready = Some(p),
                Err(e) => u.error = Some(e),
            }
        });
    }

    /// Aviso arriba cuando salió una versión nueva, con el botón para actualizar ahí mismo.
    fn update_banner(&mut self, ui: &mut egui::Ui) {
        let rel = self.update_available();
        // baja desde arriba y, con la ✕, vuelve a subir
        let k = theme::slide(ui.ctx(), egui::Id::new("upd_slide"), rel.is_some() && !self.upd_hidden && self.screen != Screen::Reader);
        let Some(r) = rel.filter(|_| k > 0.0) else { return };
        let busy = self.upd.lock().map(|u| u.busy).unwrap_or(false);
        let full = ui.max_rect();
        let bar = egui::Rect::from_center_size(egui::pos2(full.center().x, full.top() + 44.0 - 90.0 * (1.0 - k)), egui::vec2(560.0_f32.min(full.width() - 40.0), 50.0));
        let p = ui.painter().clone();
        theme::skew_box(&p, bar.translate(egui::vec2(5.0, 5.0)), 10.0, theme::INK, egui::Stroke::NONE);
        theme::skew_box(&p, bar, 10.0, theme::ORANGE, egui::Stroke::new(3.0, theme::INK));
        p.text(egui::pos2(bar.left() + 24.0, bar.center().y), egui::Align2::LEFT_CENTER, tf!("SALIÓ PANEL {}", "PANEL {} IS OUT", r.tag), theme::dela(16.0), theme::INK);
        let lab = if busy {
            let k = self.upd_progress.load(std::sync::atomic::Ordering::Relaxed) as f32 / 10.0;
            tf!("BAJANDO · {:.0}%", "DOWNLOADING · {:.0}%", k)
        } else {
            i18n::tr("↓ ACTUALIZAR").to_string()
        };
        let b = egui::Rect::from_min_size(egui::pos2(bar.right() - 250.0, bar.top() + 8.0), egui::vec2(190.0, 34.0));
        if theme::skew_button(ui, b, &lab, theme::INK, theme::WHITE, theme::body(14.0), egui::Id::new("upd_banner_go")).clicked() && !busy {
            self.start_update();
        }
        let x = egui::Rect::from_center_size(egui::pos2(bar.right() - 30.0, bar.center().y), egui::vec2(34.0, 34.0));
        p.text(x.center(), egui::Align2::CENTER_CENTER, "✕", theme::dela(16.0), theme::INK);
        if !busy && ui.interact(x, egui::Id::new("upd_banner_x"), egui::Sense::click()).clicked() {
            self.upd_hidden = true;
        }
    }

    fn poll_update(&mut self, ctx: &egui::Context) {
        let (ready, error, tell) = {
            let mut u = self.upd.lock().unwrap_or_else(|e| e.into_inner());
            let tell = if !u.told { u.latest.clone().filter(|r| update::is_newer(&r.tag, update::current()) && !r.exe.is_empty()) } else { None };
            if tell.is_some() {
                u.told = true;
            }
            (u.ready.take(), u.error.take(), tell)
        };
        if let Some(r) = tell {
            self.toast(tf!("Salió Panel {} · actualizalo en F3", "Panel {} is out · update it in F3", r.tag));
        }
        if let Some(e) = error {
            self.toast(tf!("No se pudo actualizar: {e}", "Couldn't update: {e}"));
        }
        if let Some(p) = ready {
            // primero se guarda todo; después se cambia el programa y se abre el nuevo
            self.save_now();
            match update::swap_and_restart(&p, single::release) {
                Ok(()) => std::process::exit(0),
                Err(e) => self.toast(tf!("No se pudo actualizar: {e} · bajalo a mano desde GitHub", "Couldn't update: {e} · download it from GitHub")),
            }
        }
        if self.upd.lock().map(|u| u.busy).unwrap_or(false) {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
    }

    pub fn toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), self.time()));
    }

    pub fn cover_color(&self, i: usize) -> Color32 {
        if let Some(Some(c)) = self.covers.get(i) {
            return c.color;
        }
        const PAL: [Color32; 8] = [
            Color32::from_rgb(0x3a, 0x5b, 0xff),
            Color32::from_rgb(0xff, 0x2e, 0x88),
            Color32::from_rgb(0xff, 0x8a, 0x00),
            Color32::from_rgb(0x8a, 0x4d, 0xff),
            Color32::from_rgb(0x00, 0xb8, 0x94),
            Color32::from_rgb(0x00, 0xa2, 0xff),
            Color32::from_rgb(0xe2, 0x3e, 0x57),
            Color32::from_rgb(0x6c, 0x5c, 0xe7),
        ];
        let h = self.series.get(i).map(|s| s.title.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32))).unwrap_or(0);
        PAL[(h % 8) as usize]
    }

    /// Abre un capítulo en el lector.
    pub fn open(&mut self, series: usize, chapter: usize, page: usize) {
        self.token += 1;
        let ch = self.series[series].chapters[chapter].clone();
        self.loader.send(Job::Pages { chapter: ch, token: self.token });
        let mut rd = ui_reader::Reader::new(series, chapter, page, self.token, self.time());
        if std::mem::take(&mut self.open_at_end) {
            rd.start_at_end = true;
        }
        if std::mem::take(&mut self.carry_auto) {
            rd.auto = true;
            rd.timer_next = self.time() + 2.5 + self.store.timer_secs as f64;
        }
        self.reader = Some(rd);
        self.screen = Screen::Reader;
        let key = self.series[series].key.clone();
        let p = self.store.progress.entry(key).or_default();
        p.chapter = chapter;
        p.page = page;
        p.last_read = store::now();
        self.save_now();
    }

    /// Sigue donde quedaste (o empieza desde el principio).
    pub fn continue_series(&mut self, series: usize) {
        if self.series[series].chapters.is_empty() {
            self.toast(i18n::tr("Todavía estoy buscando los capítulos…"));
            return;
        }
        let s = &self.series[series];
        let last = s.chapters.len().saturating_sub(1);
        let num = |k: usize| s.chapters[k].number(k).parse::<f64>().unwrap_or(k as f64 + 1.0);
        let (mut ch, mut pg) = match self.store.progress.get(&s.key) {
            Some(p) => {
                // primero por nombre (no se rompe si la lista de capítulos cambió), después por posición
                let by_name = if p.chapter_name.is_empty() { None } else { s.chapters.iter().position(|c| c.name == p.chapter_name) };
                (by_name.unwrap_or(p.chapter.min(last)), p.page)
            }
            None => (0, 0),
        };
        // AniList es la lista oficial: si ahí vas más adelante, seguimos desde el siguiente capítulo
        if let Some(e) = self.ani_entry(&s.key) {
            let ap = e.progress as f64;
            if e.progress > 0 && num(ch) <= ap {
                if let Some(k) = (0..s.chapters.len()).find(|&k| num(k) > ap) {
                    if k != ch {
                        ch = k;
                        pg = 0;
                    }
                } else {
                    ch = last;
                    pg = 0;
                }
            }
        }
        self.open(series, ch, pg);
    }

    fn poll_loader(&mut self, ctx: &egui::Context) {
        while let Ok(done) = self.loader.done.try_recv() {
            match done {
                Done::Cover { series, image, color } => {
                    if let Some(i) = self.series.iter().position(|s| s.key == series) {
                        let blank = ui_lock::is_blank(&image);
                        let tex = ctx.load_texture(format!("cover:{series}"), image, theme::SMOOTH);
                        if blank {
                            self.blank_tex.insert(tex.id());
                        }
                        theme::tex_arrived(ctx, tex.id());
                        self.covers[i] = Some(Cover { tex, color });
                    }
                }
                Done::CoverFailed { .. } => {}
                Done::CoverHd { key, image, banner } => {
                    if let Some(b) = banner {
                        let tex = ctx.load_texture(format!("banner:{key}"), b, theme::SMOOTH);
                        theme::tex_arrived(ctx, tex.id());
                        self.banners.insert(key.clone(), tex);
                    }
                    if let Ok(img) = image {
                        let blank = ui_lock::is_blank(&img);
                        let tex = ctx.load_texture(format!("hd:{key}"), img, theme::SMOOTH);
                        if blank {
                            self.blank_tex.insert(tex.id());
                        }
                        theme::tex_arrived(ctx, tex.id());
                        self.covers_hd.insert(key, Some(tex));
                    }
                }
                Done::Url { key, image } => {
                    if let Ok(img) = image {
                        let blank = ui_lock::is_blank(&img);
                        let tex = ctx.load_texture(key.clone(), img, theme::SMOOTH);
                        if blank {
                            self.blank_tex.insert(tex.id());
                        }
                        theme::tex_arrived(ctx, tex.id());
                        self.url_tex.insert(key, Some(tex));
                    }
                }
                Done::WcSearch { token, offset, result } => {
                    if token == self.src.token {
                        self.src.loading = false;
                        let now = self.time();
                        if offset == 0 {
                            self.src.page_times = vec![now];
                        } else {
                            self.src.page_times.push(now);
                        }
                        match (offset, result) {
                            (0, r) => {
                                let ps = self.src_spec().map(|s| s.browse.page_size).unwrap_or(32).max(1);
                                self.src.has_more = matches!(&r, Ok(v) if v.len() >= ps);
                                self.src.results = Some(r);
                            }
                            (_, Ok(mut more)) => {
                                self.src.has_more = more.len() >= self.src_spec().map(|s| s.browse.page_size).unwrap_or(32).max(1);
                                if let Some(Ok(v)) = self.src.results.as_mut() {
                                    more.retain(|m| !v.iter().any(|x| x.url == m.url));
                                    v.extend(more);
                                }
                            }
                            (_, Err(e)) => {
                                self.src.has_more = false;
                                self.toast(tf!("No pude cargar más: {e}", "Couldn't load more: {e}"));
                            }
                        }
                    }
                }
                Done::WcChapters { url, result } => match result {
                    Ok(chs) => {
                        let mut new_count = 0;
                        if let Some(w) = self.store.web_series.iter_mut().find(|w| w.url == url) {
                            new_count = chs.len().saturating_sub(w.chapters.len());
                            w.chapters = chs.clone();
                            w.checked = store::now();
                        }
                        let mut msg = None;
                        if let Some(s) = self.series.iter_mut().find(|s| s.key == url) {
                            let had = s.chapters.len();
                            s.chapters = chs.iter().map(|c| library::Chapter { name: c.name.clone(), path: c.url.clone().into(), kind: library::Kind::Web }).collect();
                            if had > 0 && new_count > 0 {
                                msg = Some(tf!("{} · {} capítulo(s) nuevo(s)", "{} · {} new chapter(s)", s.title, new_count));
                            }
                        }
                        if let Some(m) = msg {
                            self.toast(m);
                        }
                        self.mark_dirty();
                    }
                    // sin la fuente instalada no se avisa por cada serie (se avisa una vez al arrancar)
                    Err(e) if e.starts_with("ninguna fuente instalada") => {}
                    Err(e) => self.toast(format!("{}: {e}", sources::name_for(&url))),
                },
                Done::AniLogin(r) => {
                    self.ani_busy = false;
                    match r {
                        Ok((token, id, name)) => {
                            self.store.anilist_token = token.clone();
                            self.store.anilist_user_id = id;
                            self.store.anilist_user = name.clone();
                            self.save_now();
                            self.toast(tf!("AniList conectado · hola {name}", "AniList connected · hi {name}"));
                            self.loader.send(Job::AniSync { token, user: id });
                        }
                        Err(e) => self.toast(tf!("AniList: {e}", "AniList: {e}")),
                    }
                }
                Done::AniSync(r) => match r {
                    Ok(list) => {
                        self.store.anilist = list.into_iter().collect();
                        self.mark_dirty();
                    }
                    Err(e) => self.toast(tf!("AniList: {e}", "AniList: {e}")),
                },
                Done::AniFind { key, id } => {
                    if let Some(id) = id {
                        self.store.anilist_ids.insert(key, id);
                        self.mark_dirty();
                    }
                }
                Done::Details { key, result } => {
                    if let Ok(d) = &result {
                        // de paso guardamos géneros y el vínculo con AniList
                        if let Some(id) = d.ani_id {
                            if !d.genres.is_empty() && !self.store.genres.contains_key(&id) {
                                self.store.genres.insert(id, d.genres.clone());
                            }
                            if self.series.iter().any(|s| s.key == key) && !self.store.anilist_ids.contains_key(&key) {
                                self.store.anilist_ids.insert(key.clone(), id);
                            }
                            self.mark_dirty();
                        }
                    }
                    self.details.insert(key, Some(result));
                }
                Done::AniGenres(r) => {
                    if let Ok(v) = r {
                        for (id, g) in v {
                            self.store.genres.insert(id, g);
                        }
                        self.mark_dirty();
                        if self.wc_rows_asked && !self.wc_rows.iter().any(|(n, _)| *n == "PARA VOS") && !self.para_vos_retry {
                            self.para_vos_retry = true;
                            self.ask_para_vos();
                        }
                    }
                }
                Done::Msg(r) => match r {
                    Ok(m) => self.toast(m),
                    Err(e) => self.toast(tf!("AniList: {e}", "AniList: {e}")),
                },
                Done::ImportProgress { done, total, title } => {
                    self.import_status = Some((done, total, title.clone()));
                    self.toast(tf!("Importando {}/{} · {}", "Importing {}/{} · {}", done + 1, total, title));
                }
                Done::ImportFound { item, chapters, ani } => {
                    if !self.store.web_series.iter().any(|w| w.url == item.url) {
                        self.store.web_series.push(store::WebSeries { title: sources::clean_title(&item.title, &item.url), url: item.url.clone(), cover: item.cover.clone(), chapters: chapters.clone(), checked: store::now() });
                    }
                    if let Some((id, entry)) = ani {
                        self.store.anilist_ids.insert(item.url.clone(), id);
                        let entry = if entry.status.is_empty() { self.store.anilist.get(&id).cloned().unwrap_or_default() } else { entry };
                        if !entry.status.is_empty() {
                            self.store.anilist.insert(id, entry.clone());
                        }
                        if entry.progress > 0 && !self.store.progress.contains_key(&item.url) {
                            let nums: Vec<f64> = chapters
                                .iter()
                                .enumerate()
                                .map(|(k, c)| library::Chapter { name: c.name.clone(), path: Default::default(), kind: library::Kind::Web }.number(k).parse::<f64>().unwrap_or(k as f64 + 1.0))
                                .collect();
                            let p = entry.progress as f64;
                            let next = nums.iter().position(|n| *n > p).unwrap_or(nums.len().saturating_sub(1));
                            let finished: Vec<usize> = nums.iter().enumerate().filter(|(_, n)| **n <= p).map(|(k, _)| k).collect();
                            let recent = if entry.status == "CURRENT" || entry.status == "REPEATING" { store::now() } else { store::now().saturating_sub(86_400) };
                            self.store.progress.insert(item.url.clone(), store::Progress { chapter: next, page: 0, last_read: recent, finished, chapter_name: chapters.get(next).map(|c| c.name.clone()).unwrap_or_default() });
                        }
                    }
                    self.mark_dirty();
                }
                Done::ImportEnd { added, missing } => {
                    self.import_status = None;
                    self.save_now();
                    self.rescan();
                    let m = missing.len();
                    self.import_missing = missing;
                    self.toast(if m == 0 { tf!("Listo · {added} series importadas", "Done · {added} series imported") } else { tf!("Listo · {added} importadas · {m} no las encontré (F3 › Cuentas)", "Done · {added} imported · {m} not found (F3 › Accounts)") });
                }
                Done::WcRow { name, result } => {
                    if let Ok(v) = result {
                        let items: Vec<net::Trend> = v.into_iter().filter(|i| !self.in_library(&i.url)).map(|i| net::Trend { title: i.title, cover: i.cover, score: 0, url: i.url }).collect();
                        if !items.is_empty() {
                            self.wc_rows.retain(|(n, _)| *n != name);
                            self.wc_rows.push((name, items));
                            let order: Vec<String> = std::iter::once("PARA VOS".to_string()).chain(sources::all_rows()).collect();
                            self.wc_rows.sort_by_key(|(n, _)| order.iter().position(|o| o == n).unwrap_or(9));
                        }
                    }
                }
                Done::Trending(r) => {
                    if let Ok((v, from)) = r {
                        self.trending = v;
                        self.trending_from = from;
                    }
                }
                Done::Repo { loc, result } => {
                    if let Err(e) = &result {
                        self.toast(tf!("Repositorio: {e}", "Repository: {e}"));
                    }
                    self.repos.insert(loc, result);
                }
                Done::SrcInstalled(r) => {
                    self.src_busy = None;
                    match r {
                        Ok(spec) => {
                            self.toast(tf!("{} instalada ✓", "{} installed ✓", spec.name));
                            if self.store.src_main.is_empty() {
                                self.store.src_main = spec.id.clone();
                                sources::set_main(&spec.id);
                                self.mark_dirty();
                            }
                            self.sources_changed();
                        }
                        Err(e) => self.toast(tf!("No se pudo instalar: {e}", "Couldn't install: {e}")),
                    }
                }
                Done::Pages { token, result } => {
                    if let Some(r) = self.reader.as_mut() {
                        if r.token == token {
                            r.set_pages(result);
                        }
                    }
                }
                Done::Page { token, index, image } => {
                    if let Some(r) = self.reader.as_mut() {
                        if r.token == token {
                            match image {
                                Ok(img) => {
                                    r.splits.insert(index, ui_reader::page_parts(&img));
                                    // un escaneo de dos páginas en una: también sus mitades, para verlo como dos hojas
                                    let [w, h] = img.size();
                                    if ui_reader::is_double(h as f32 / w.max(1) as f32) {
                                        for (half, x, hw) in [(ui_reader::RIGHT, w / 2, w - w / 2), (ui_reader::LEFT, 0, w / 2)] {
                                            let part = img.region_by_pixels([x, 0], [hw, h]);
                                            r.splits.insert(half + index, ui_reader::page_parts(&part));
                                            let tex = ctx.load_texture(format!("p{token}-{index}-{half}"), part, theme::SMOOTH);
                                            theme::tex_arrived(ctx, tex.id());
                                            r.tex.insert(half + index, tex);
                                        }
                                    }
                                    let tex = ctx.load_texture(format!("p{token}-{index}"), img, theme::SMOOTH);
                                    theme::tex_arrived(ctx, tex.id());
                                    let sz = tex.size_vec2();
                                    r.aspects.insert(index, sz.y / sz.x.max(1.0));
                                    r.tex.insert(index, tex);
                                }
                                Err(e) => {
                                    r.failed.insert(index, e);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    fn global_keys(&mut self, ctx: &egui::Context) {
        let t = self.time();
        let (esc, ctrl_w, ctrl_r, f11, shift_drag, f3) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::Escape),
                i.modifiers.ctrl && i.key_pressed(egui::Key::W),
                i.modifiers.ctrl && i.key_pressed(egui::Key::R),
                i.key_pressed(egui::Key::F11),
                i.modifiers.shift && i.pointer.primary_pressed(),
                i.key_pressed(egui::Key::F3),
            )
        });
        if ctrl_w {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        if ctrl_r {
            // en la biblioteca: estira / achica los señaladores; en el lector: el menú de siempre
            if self.screen == Screen::Library {
                self.store.rail_open = !self.store.rail_open;
            } else {
                self.store.menu_open = !self.store.menu_open;
            }
            self.mark_dirty();
        }
        if f11 {
            let max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
            ctx.send_viewport_cmd(ViewportCommand::Maximized(!max));
        }
        if shift_drag {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        if f3 {
            if self.guide_open {
                self.close_guide();
                self.settings_open = true;
                self.settings_time = t;
            } else if self.settings_open && self.guide_back {
                self.guide_back = false;
                self.open_guide();
            } else {
                self.settings_open = !self.settings_open;
                self.settings_time = t;
            }
        }
        if esc {
            if self.guide_open {
                self.close_guide();
            } else if self.settings_open && self.guide_back {
                self.guide_back = false;
                self.open_guide();
            } else if self.settings_open {
                self.settings_open = false;
            } else if self.ficha.is_some() && self.screen != Screen::Reader {
                self.ficha = None;
            } else if self.music_open {
                self.music_open = false;
            } else if self.screen == Screen::Sources {
                self.screen = Screen::Library;
            } else if self.screen == Screen::Reader && self.reader.as_ref().is_some_and(|r| r.pop != 0) {
                if let Some(rd) = self.reader.as_mut() {
                    rd.pop = 0;
                }
            } else if self.screen == Screen::Reader {
                self.close_reader();
            } else if self.lib.explore {
                self.lib.explore = false;
            } else if t - self.last_esc < 0.6 {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            } else {
                self.toast(i18n::tr("Esc otra vez para cerrar"));
            }
            self.last_esc = t;
        }
    }

    pub fn pick_folder(&mut self) {
        if let Some(dir) = rfd::FileDialog::new().set_title(i18n::tr("Carpeta de mangas")).pick_folder() {
            self.store.library_dirs = vec![dir];
            self.save_now();
            self.rescan();
            self.toast(tf!("{} series encontradas", "{} series found", self.series.len()));
        }
    }

    pub fn close_reader(&mut self) {
        self.reader = None;
        self.screen = Screen::Library;
        self.save_now();
    }

    /// Esquina para agrandar la ventana (no tiene bordes de Windows).
    fn resize_corner(&self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let r = ui.max_rect();
        let corner = egui::Rect::from_min_size(r.right_bottom() - egui::vec2(16.0, 16.0), egui::vec2(16.0, 16.0));
        let resp = ui.interact(corner, egui::Id::new("resize"), egui::Sense::drag());
        if resp.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::ResizeNwSe);
        }
        if resp.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(egui::ResizeDirection::SouthEast));
        }
        let p = ui.painter();
        for k in 0..3 {
            let o = 4.0 + k as f32 * 4.0;
            p.line_segment([r.right_bottom() - egui::vec2(o, 3.0), r.right_bottom() - egui::vec2(3.0, o)], egui::Stroke::new(1.5, theme::alpha(theme::INK, 0.5)));
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = &ui.ctx().clone();
        self.frame_t = ctx.input(|i| i.time);
        self.poll_loader(ctx);
        self.poll_update(ctx);
        self.sync_tick(ctx);
        if ctx.input(|i| i.viewport().close_requested()) {
            single::closing();
        }
        self.trim_url_textures(self.frame_t);
        let br = self.store.yt_browser.clone();
        // Spotify mandó un permiso nuevo: se guarda (así no hay que volver a conectar)
        let fresh = self.music.sp.with(|s| s.new_refresh.clone());
        if let Some(r) = fresh {
            self.music.sp.st.lock().unwrap_or_else(|e| e.into_inner()).new_refresh = None;
            if self.store.spotify_refresh != r {
                self.store.spotify_refresh = r;
                self.mark_dirty();
            }
        }
        for m in self.music.poll(&br) {
            self.toast(m);
        }
        // mientras suena, guarda cada tanto por dónde va (por si se corta la luz)
        if self.music.state() == 1 && self.dirty_at.is_none() && self.time() - self.music_saved > 20.0 {
            self.music_saved = self.time();
            self.dirty_at = Some(self.time());
        }
        self.global_keys(ctx);
        self.offline_tick();
        if let Some(at) = self.dirty_at {
            if self.time() - at > 4.0 {
                self.save_now();
            }
        }
        // inactividad → bloqueo
        let t = self.time();
        let active = ctx.input(|i| i.pointer.delta() != egui::Vec2::ZERO || !i.events.is_empty() || i.pointer.any_down());
        if active {
            self.last_input = t;
            if self.locked && t - self.lock_time > 0.8 {
                self.locked = false;
            }
        }
        if self.store.lock_enabled && !self.locked && !self.settings_open && !self.guide_open && t - self.last_input > self.store.lock_minutes as f64 * 60.0 {
            self.locked = true;
            self.lock_time = t;
        }
        // filas extra de WeebCentral (una vez, cuando ya se conocen tus géneros)
        if !self.wc_rows_asked && t > 6.0 {
            self.wc_rows_asked = true;
            self.ask_wc_rows();
        }
        // buscar en AniList de a una serie por segundo (para no pasarse del límite)
        if self.ani_logged() && t - self.ani_last > 1.2 {
            if let Some((key, title)) = self.ani_queue.pop() {
                self.ani_last = t;
                self.loader.send(Job::AniFind { key, title });
            } else {
                // géneros que faltan, de a 50
                let ids: Vec<i64> = self.store.anilist_ids.values().copied().filter(|id| !self.store.genres.contains_key(id) && !self.genres_asked.contains(id)).take(50).collect();
                if !ids.is_empty() {
                    self.ani_last = t;
                    self.genres_asked.extend(ids.iter().copied());
                    self.loader.send(Job::AniGenres { ids });
                }
            }
        }
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
            if self.locked {
                self.lock_ui(ui);
                return;
            }
            match self.screen {
                Screen::Library => self.library_ui(ui),
                Screen::Reader => self.reader_ui(ui),
                Screen::Sources => self.sources_ui(ui),
            }
            // al pasar de una pantalla a otra, la nueva aparece de a poco (y no de golpe)
            let memo = egui::Id::new("screen_at");
            let (last, at): (u8, f64) = ctx.data(|d| d.get_temp(memo)).unwrap_or((self.screen as u8, -10.0));
            let at = if last == self.screen as u8 { at } else { t };
            ctx.data_mut(|d| d.insert_temp(memo, (self.screen as u8, at)));
            let k = ((t - at) / 0.25) as f32;
            if k < 1.0 {
                ui.painter().rect_filled(ui.max_rect(), 0.0, theme::alpha(theme::BG, 1.0 - theme::ease_out(k)));
            }
            // Ajustes y Primeros pasos entran y también se van deslizándose
            let k = theme::slide(ctx, egui::Id::new("cfg_slide"), self.settings_open);
            if k > 0.0 {
                let mut over = ui.new_child(egui::UiBuilder::new().max_rect(ui.max_rect()));
                over.multiply_opacity(k);
                self.settings_ui(&mut over, k);
            }
            let k = theme::slide(ctx, egui::Id::new("guide_slide"), self.guide_open);
            if k > 0.0 {
                let mut over = ui.new_child(egui::UiBuilder::new().max_rect(ui.max_rect()));
                over.multiply_opacity(k);
                self.guide_ui(&mut over);
            }
            if let Some((msg, at)) = self.toast.clone() {
                let age = (self.time() - at) as f32;
                if age < 2.5 {
                    // entra saltando desde abajo y se va hundiéndose
                    let up = theme::ease_out_back(age / 0.30);
                    let out = ((2.5 - age) / 0.25).clamp(0.0, 1.0);
                    let a = (age / 0.12).clamp(0.0, 1.0) * out;
                    let r = ui.max_rect();
                    let pos = egui::pos2(r.center().x, r.bottom() - 70.0 + 50.0 * (1.0 - up) + 14.0 * (1.0 - out));
                    let galley_rect = egui::Rect::from_center_size(pos, egui::vec2(msg.chars().count() as f32 * 10.0 + 60.0, 44.0));
                    theme::skew_box(ui.painter(), galley_rect, 12.0, theme::alpha(theme::INK, a), egui::Stroke::NONE);
                    ui.painter().text(pos, egui::Align2::CENTER_CENTER, &msg, theme::body(16.0), theme::alpha(theme::WHITE, a));
                } else {
                    self.toast = None;
                }
            }
            self.usb_bar(ui);
            self.update_banner(ui);
            self.resize_corner(ctx, ui);
        });
        ctx.request_repaint();
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.sync_music();
        self.store.save();
    }
}

fn main() -> eframe::Result<()> {
    if !single::claim() {
        return Ok(());
    }
    // el logo (la P en la rebanada) para la ventana y la barra de tareas
    let icon = image::load_from_memory(include_bytes!("../assets/logo/panel-256.png"))
        .map(|i| {
            let i = i.to_rgba8();
            egui::IconData { width: i.width(), height: i.height(), rgba: i.into_raw() }
        })
        .unwrap_or_default();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Panel")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([1000.0, 640.0])
            .with_decorations(false)
            .with_icon(icon),
        ..Default::default()
    };
    eframe::run_native("Panel", options, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}

impl App {
    /// Cada tanto le dice a la descarga de fondo qué tener bajado:
    /// de los mangas en "Leyendo", desde el capítulo donde vas hasta el final (sin los ya terminados),
    /// primero los más cercanos de cada manga; y los temas de la cola.
    pub fn offline_tick(&mut self) {
        // mientras abrís un capítulo de WeebCentral, la descarga espera
        let opening = self.reader.as_ref().is_some_and(|r| r.pages.is_none() && self.series.get(r.series).and_then(|s| s.chapters.get(r.chapter)).is_some_and(|c| matches!(c.kind, library::Kind::Web)));
        offline::HOLD.store(opening, std::sync::atomic::Ordering::Relaxed);
        let t = self.time();
        if t - self.offline_sent < 15.0 {
            return;
        }
        self.offline_sent = t;
        if let Some(d) = self.store.library_dirs.first() {
            offline::set_root(d);
        }
        offline::set_music_dir(&self.store.music_dir);
        let mut lists: Vec<(u64, Vec<(String, String)>)> = Vec::new();
        // optimizado: lo que te falta leer de lo que está en LEYENDO (lo leído se borra);
        // toda la biblioteca: todos los capítulos de todo, y no se borra nada
        let all = self.store.offline_all;
        for (i, s) in self.series.iter().enumerate() {
            let reading = self.list_status(i) == "CURRENT";
            if !s.chapters.iter().any(|c| matches!(c.kind, library::Kind::Web)) || (!all && !reading) {
                continue;
            }
            let pr = self.store.progress.get(&s.key);
            let start = pr.map(|p| p.chapter).unwrap_or(0).min(s.chapters.len());
            let done: Vec<usize> = pr.map(|p| p.finished.clone()).unwrap_or_default();
            let order: Vec<usize> = if all { (start..s.chapters.len()).chain(0..start).collect() } else { (start..s.chapters.len()).collect() };
            let v: Vec<(String, String)> = order
                .into_iter()
                .map(|k| (k, &s.chapters[k]))
                .filter(|(k, c)| matches!(c.kind, library::Kind::Web) && (all || !done.contains(k) || *k == start))
                .map(|(k, c)| (c.path.to_string_lossy().to_string(), format!("{} · EP.{}", s.title, c.number(k))))
                .collect();
            // primero lo que estás leyendo, después lo demás (por última lectura)
            let last = pr.map(|p| p.last_read).unwrap_or(0);
            lists.push((if reading { u64::MAX / 2 + last } else { last }, v));
        }
        lists.sort_by_key(|(t, _)| std::cmp::Reverse(*t));
        // de a uno por manga: el próximo de cada uno, después el siguiente de cada uno…
        let mut chapters = Vec::new();
        let mut k = 0;
        loop {
            let mut any = false;
            for (_, v) in &lists {
                if let Some(c) = v.get(k) {
                    chapters.push(c.clone());
                    any = true;
                }
            }
            if !any {
                break;
            }
            k += 1;
        }
        let open = self.reader.as_ref().and_then(|r| self.series.get(r.series).and_then(|s| s.chapters.get(r.chapter))).filter(|c| matches!(c.kind, library::Kind::Web)).map(|c| c.path.to_string_lossy().to_string());
        self.offline.send(offline::Plan {
            chapters,
            open,
            lists: self.store.offline_lists.clone(),
            playing: self.music.idx.into_iter().chain(self.music.peek_next()).filter_map(|i| self.music.queue.get(i)).map(|t| t.id.clone()).filter(|id| !id.contains(':')).collect(),
            browser: self.store.yt_browser.clone(),
            limit_gb: self.store.offline_gb,
            on: self.store.offline_on,
            ready: !self.series.is_empty() && t > 20.0,
        });
    }
}
