//! Sincronización en el celu: el estado con GitHub (solo si usás Panel en la PC también) y los
//! archivos de la PC por wifi. La sección "OTRO DISPOSITIVO" de Ajustes.
use crate::app::App;
use crate::i18n::{self, tf};
use crate::jobs::Job;
use crate::store;
use crate::sync::{self, Doc, FileEntry, Peer, SSeries};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

type Slot<T> = Arc<Mutex<Option<T>>>;

pub struct Dl {
    pub entry: FileEntry,
    pub done: Arc<AtomicU64>,
    pub state: Slot<Result<PathBuf, String>>,
    pub result: Option<Result<(), String>>,
}

#[derive(Default)]
pub struct SyncUi {
    ctx: Option<eframe::egui::Context>,
    pub busy: bool,
    next_at: f64,
    finger: u64,
    finger_at: f64,
    result: Slot<Result<(Doc, String, bool), String>>,
    pub err: String,
    pub login: Option<sync::DeviceCode>,
    /// Pidiéndole el código a GitHub (de fondo).
    pub login_busy: bool,
    login_start: Slot<Result<sync::DeviceCode, String>>,
    login_res: Slot<Result<(String, String), String>>,
    login_cancel: Arc<AtomicBool>,
    pub host: Option<Arc<sync::Host>>,
    pub port: u16,
    pub host_err: String,
    /// BUSCAR LA PC: lo encontrado (None = todavía buscando).
    pub found: Option<Vec<Peer>>,
    found_slot: Slot<Vec<Peer>>,
    pub searching: bool,
    /// PC elegida para poner el código.
    pub pick: Option<Peer>,
    pub code_input: String,
    pub pair_err: String,
    pair_slot: Slot<Result<Peer, String>>,
    pub pairing: bool,
    pub files: Option<Result<Vec<FileEntry>, String>>,
    files_slot: Slot<Result<Vec<FileEntry>, String>>,
    pub files_busy: bool,
    pub downloads: Vec<Dl>,
    /// De esta tanda: cuántos llegaron bien y cuántos fallaron (se avisa al terminar).
    got: usize,
    lost: usize,
    /// Lo que falta bajar (de a uno, así no se traba el wifi).
    pub queue: std::collections::VecDeque<FileEntry>,
    /// Archivos de la lista que ya están en el teléfono.
    pub have: std::collections::HashSet<String>,
    /// En la cola o bajando (para no buscar en listas largas en cada cuadro).
    pub queued: std::collections::HashSet<String>,
    /// La lista agrupada por serie (se arma una vez cuando llega, no en cada cuadro).
    pub groups: Vec<(String, Vec<FileEntry>)>,
    /// Comparando con lo que ya hay en el teléfono (de fondo: con miles de archivos tarda).
    pub checking: bool,
    have_slot: Slot<std::collections::HashSet<String>>,
    /// "TRAER" desde la fila EN LA PC: esa serie se baja apenas llega la lista.
    pub want_series: Option<String>,
    pub rate: sync::Rate,
    /// Pantalla siempre prendida mientras trae archivos (si se apaga, Android corta el wifi de Panel).
    screen_on: bool,
    /// La PC enchufada por USB (mientras está): se trae de ahí, sin wifi ni código.
    pub cable: Option<Peer>,
    cable_slot: Slot<Option<Peer>>,
    pub cable_step: Cable,
    /// Cómo va, para contárselo a la PC.
    pub cable_info: Arc<Mutex<sync::CableInfo>>,
    /// Tamaño y cantidad de la tanda, y cuándo se volvió a mirar la biblioteca.
    batch: (usize, u64),
    scanned: (usize, f64),
    retry_at: f64,
    /// Se desenchufó en el medio: lo que se cortó no se avisa como error.
    cut: bool,
    /// Link del QR con el que se abrió Panel (se procesa una vez).
    pub link_done: bool,
}

/// Los pasos del pase por USB (va solo de uno al otro).
#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub enum Cable {
    #[default]
    Off,
    /// Recién enchufado: falta pedir la lista.
    Plugged,
    Listing,
    Copying,
    Done,
}

/// Se fija todo el tiempo si la PC está enchufada (en un hilo aparte) y le cuenta cómo va.
fn cable_watch(slot: Slot<Option<Peer>>, info: Arc<Mutex<sync::CableInfo>>, ctx: eframe::egui::Context) {
    std::thread::spawn(move || {
        let peer = Peer { name: String::new(), addr: format!("127.0.0.1:{}", sync::CABLE_PORT), code: String::new() };
        let (mut on, mut miss) = (false, 0);
        loop {
            let now = info.lock().map(|i| i.clone()).unwrap_or_default();
            let news = match sync::cable_ping(&peer, &now) {
                Some(name) => {
                    miss = 0;
                    (!on).then(|| Some(Peer { name, ..peer.clone() }))
                }
                None => {
                    miss += 1;
                    (on && miss >= 3).then_some(None)
                }
            };
            if let Some(n) = news {
                on = n.is_some();
                if let Ok(mut s) = slot.lock() {
                    *s = Some(n);
                }
                ctx.request_repaint();
            }
            std::thread::sleep(std::time::Duration::from_millis(if on { 700 } else { 2000 }));
        }
    });
}

fn take<T>(s: &Slot<T>) -> Option<T> {
    s.lock().ok().and_then(|mut g| g.take())
}

const ME: &str = "Celu";

impl App {
    fn sync_doc(&mut self) -> Doc {
        let mut m: BTreeMap<String, SSeries> = BTreeMap::new();
        for s in &self.store.series {
            let local = s.url.starts_with("local:");
            if local && s.last_read == 0 {
                continue;
            }
            let id = if local { sync::local_id(&s.title) } else { s.url.clone() };
            let dev = self.store.sync.remote.get(&format!("dev:{id}")).filter(|d| d.last_read == s.last_read && s.last_read > 0).map(|d| d.device.clone()).unwrap_or_else(|| "Android".into());
            m.insert(
                id,
                SSeries {
                    title: s.title.clone(),
                    url: if local { String::new() } else { s.url.clone() },
                    cover: if local { String::new() } else { s.cover.clone() },
                    chapter: s.chapter,
                    chapter_name: s.chapters.get(s.chapter).map(|c| c.name.clone()).unwrap_or_default(),
                    page: s.page,
                    pages: s.pages,
                    done: s.done,
                    last_read: s.last_read,
                    added: 0,
                    device: dev,
                },
            );
        }
        self.store.sync.note_settings(&self.store.src_repos, &self.store.src_opts);
        self.store.sync.doc(m)
    }

    fn sync_apply(&mut self, doc: Doc, sources_changed: bool) {
        for (id, s) in &doc.series {
            let idx = if s.is_local() {
                match self.store.series.iter().position(|x| x.url.starts_with("local:") && sync::local_id(&x.title) == *id) {
                    Some(i) => {
                        self.store.sync.remote.remove(id);
                        i
                    }
                    None => {
                        if s.last_read > 0 {
                            self.store.sync.remote.insert(id.clone(), s.clone());
                        }
                        continue;
                    }
                }
            } else {
                match self.store.find(&s.url) {
                    Some(i) => i,
                    None => {
                        self.store.series.push(store::Series { title: s.title.clone(), url: s.url.clone(), cover: s.cover.clone(), ..Default::default() });
                        self.jobs.send_low(Job::Chapters { url: s.url.clone() });
                        self.store.series.len() - 1
                    }
                }
            };
            let x = &mut self.store.series[idx];
            if s.last_read > x.last_read {
                // por nombre del capítulo si se puede (las listas pueden no estar en el mismo orden)
                let by_name = (!s.chapter_name.is_empty()).then(|| x.chapters.iter().position(|c| sync::norm(&c.name) == sync::norm(&s.chapter_name))).flatten();
                x.chapter = by_name.unwrap_or(s.chapter);
                x.page = s.page;
                if s.pages > 0 {
                    x.pages = s.pages;
                }
                x.done = x.done.max(s.done);
                x.last_read = s.last_read;
                self.store.sync.remote.insert(format!("dev:{id}"), SSeries { last_read: s.last_read, device: s.device.clone(), ..Default::default() });
            }
        }
        let removed = doc.removed.clone();
        let added = self.store.sync.added.clone();
        self.store.series.retain(|x| {
            if x.url.starts_with("local:") {
                return true;
            }
            match removed.get(&x.url) {
                Some(t) => *t < x.last_read.max(added.get(&x.url).copied().unwrap_or(0)),
                None => true,
            }
        });
        self.store.sync.remote.retain(|k, _| k.starts_with("dev:") || doc.series.contains_key(k));
        self.store.sync.removed = doc.removed.clone();
        if doc.repos_t > self.store.sync.repos_t {
            self.store.src_repos = doc.repos.clone();
            self.store.sync.repos_seen = doc.repos.clone();
            self.store.sync.sources_seen = doc.sources.clone();
            self.store.sync.repos_t = doc.repos_t;
            self.repos.clear();
        }
        if doc.opts_t > self.store.sync.opts_t {
            self.store.src_opts = doc.opts.clone();
            crate::sources::set_options(&self.store.src_opts);
            self.store.sync.opts_seen = serde_json::to_string(&doc.opts).unwrap_or_default();
            self.store.sync.opts_t = doc.opts_t;
        }
        if sources_changed {
            self.sources_changed();
        }
        self.store.sync.last = sync::now();
        self.dirty = true;
    }

    fn sync_fingerprint(&self) -> u64 {
        let mut f: u64 = self.store.series.iter().map(|s| s.last_read.wrapping_add(s.page as u64).wrapping_add(s.done as u64)).fold(0, |a, b| a.wrapping_add(b));
        f = f.wrapping_add(self.store.series.len() as u64 * 7919);
        f = f.wrapping_add(self.store.src_repos.len() as u64 * 104729);
        f = f.wrapping_add(crate::sources::installed_key().len() as u64 * 1299709);
        f.wrapping_add(serde_json::to_string(&self.store.src_opts).map(|s| s.len()).unwrap_or(0) as u64)
    }

    pub fn sync_now(&mut self) {
        if self.sync.busy || !self.store.sync.connected() {
            return;
        }
        self.sync.busy = true;
        let doc = self.sync_doc();
        let token = self.store.sync.token.clone();
        let mut gist = self.store.sync.gist.clone();
        let st_t = self.store.sync.repos_t;
        let (slot, ctx) = (self.sync.result.clone(), self.sync.ctx.clone());
        std::thread::spawn(move || {
            let r = sync::sync_once(&token, &mut gist, &doc).map(|m| {
                let ch = sync::apply_sources(&m, st_t);
                (m, gist, ch)
            });
            if let Ok(mut s) = slot.lock() {
                *s = Some(r);
            }
            if let Some(c) = ctx {
                c.request_repaint();
            }
        });
    }

    pub fn sync_login(&mut self) {
        if self.sync.login.is_some() || self.sync.login_busy {
            return;
        }
        self.sync.err.clear();
        self.sync.login_busy = true;
        let (slot, ctx) = (self.sync.login_start.clone(), self.sync.ctx.clone());
        std::thread::spawn(move || {
            let r = sync::gh_start();
            if let Ok(mut s) = slot.lock() {
                *s = Some(r);
            }
            if let Some(c) = ctx {
                c.request_repaint();
            }
        });
    }

    /// Llegó el código de GitHub: se muestra y se espera a que lo aceptes.
    fn sync_login_go(&mut self, r: Result<sync::DeviceCode, String>, t: f64) {
        self.sync.login_busy = false;
        match r {
            Ok(dc) => {
                let _ = crate::platform::open_url(&dc.uri);
                self.sync.login = Some(dc.clone());
                self.sync.login_cancel = Arc::new(AtomicBool::new(false));
                let (slot, cancel, ctx) = (self.sync.login_res.clone(), self.sync.login_cancel.clone(), self.sync.ctx.clone());
                std::thread::spawn(move || {
                    let r = sync::gh_wait(&dc, &cancel);
                    if let Ok(mut s) = slot.lock() {
                        *s = Some(r);
                    }
                    if let Some(c) = ctx {
                        c.request_repaint();
                    }
                });
            }
            Err(e) => {
                self.sync.err = e.clone();
                self.toast(e, t);
            }
        }
    }

    pub fn sync_login_cancel(&mut self) {
        self.sync.login_cancel.store(true, Ordering::Relaxed);
        self.sync.login = None;
    }

    pub fn sync_logout(&mut self) {
        let st = &mut self.store.sync;
        st.token.clear();
        st.user.clear();
        st.gist.clear();
        st.last = 0;
        self.sync.err.clear();
        self.dirty = true;
    }

    fn file_roots(&self) -> Vec<PathBuf> {
        self.store.local_dirs.iter().map(PathBuf::from).collect()
    }

    /// Prende el wifi (así la PC puede ver los archivos de acá).
    pub fn lan_start(&mut self) {
        if self.sync.host.is_some() || !self.sync.host_err.is_empty() {
            return;
        }
        let host = sync::Host::new(ME, self.file_roots());
        if let Ok(mut c) = host.code.lock() {
            *c = self.store.sync.my_code();
        }
        match sync::serve(host.clone()) {
            Ok(port) => {
                self.sync.port = port;
                self.sync.host = Some(host);
            }
            Err(e) => self.sync.host_err = e,
        }
    }

    pub fn lan_search(&mut self) {
        if self.sync.searching {
            return;
        }
        self.sync.searching = true;
        self.sync.found = None;
        self.sync.pick = None;
        let (slot, ctx) = (self.sync.found_slot.clone(), self.sync.ctx.clone());
        std::thread::spawn(move || {
            let v = sync::discover();
            if let Ok(mut s) = slot.lock() {
                *s = Some(v);
            }
            if let Some(c) = ctx {
                c.request_repaint();
            }
        });
    }

    /// Prueba el código con la PC; si anda, queda vinculada (y la PC ya puede ver los archivos de acá).
    pub fn lan_pair(&mut self, peer: Peer) {
        if self.sync.pairing {
            return;
        }
        self.lan_start();
        self.sync.pairing = true;
        self.sync.pair_err.clear();
        let (port, code) = (self.sync.port, self.store.sync.my_code());
        let (slot, ctx) = (self.sync.pair_slot.clone(), self.sync.ctx.clone());
        std::thread::spawn(move || {
            let r = sync::lan_hello(&peer, ME, port, &code).map(|name| Peer { name, ..peer });
            if let Ok(mut s) = slot.lock() {
                *s = Some(r);
            }
            if let Some(c) = ctx {
                c.request_repaint();
            }
        });
    }

    pub fn lan_forget(&mut self) {
        self.store.sync.peer = None;
        self.sync.files = None;
        self.dirty = true;
    }

    /// De dónde se trae: por el cable si está enchufado, si no por wifi.
    pub fn lan_peer(&self) -> Option<Peer> {
        self.sync.cable.clone().or_else(|| self.store.sync.peer.clone())
    }

    pub fn lan_fetch_files(&mut self) {
        let Some(peer) = self.lan_peer() else { return };
        if self.sync.files_busy {
            return;
        }
        self.sync.files_busy = true;
        let (slot, ctx) = (self.sync.files_slot.clone(), self.sync.ctx.clone());
        std::thread::spawn(move || {
            let r = sync::lan_list(&peer);
            if let Ok(mut s) = slot.lock() {
                *s = Some(r);
            }
            if let Some(c) = ctx {
                c.request_repaint();
            }
        });
    }

    /// Dónde quedan los archivos traídos de la PC (se suma a tus carpetas si hace falta).
    fn download_root(&mut self) -> PathBuf {
        if let Some(d) = self.store.local_dirs.first() {
            return PathBuf::from(d);
        }
        #[cfg(target_os = "android")]
        let d = PathBuf::from("/storage/emulated/0/Download/Panel");
        #[cfg(not(target_os = "android"))]
        let d = store::data_dir().join("Descargas");
        let _ = std::fs::create_dir_all(&d);
        self.store.local_dirs.push(d.to_string_lossy().to_string());
        self.dirty = true;
        d
    }

    /// A la cola (si no está ya acá, en la cola o bajando).
    pub fn lan_download(&mut self, e: FileEntry) {
        if self.sync.have.contains(&e.rel) || !self.sync.queued.insert(e.rel.clone()) {
            return;
        }
        self.sync.batch.0 += 1;
        self.sync.batch.1 += e.size;
        self.sync.queue.push_back(e);
    }

    /// Todo lo que falta (o lo de una serie).
    pub fn lan_download_all(&mut self, series: Option<&str>) {
        let list = match &self.sync.files {
            Some(Ok(v)) => v.clone(),
            _ => return,
        };
        for e in list.into_iter().filter(|e| series.is_none_or(|s| e.series == s)) {
            self.lan_download(e);
        }
    }

    fn lan_start_dl(&mut self, e: FileEntry) {
        let Some(peer) = self.lan_peer() else {
            self.sync.queued.remove(&e.rel);
            return;
        };
        let root = self.download_root();
        let dest = if e.series.is_empty() { root.join(&e.name) } else { root.join(&e.series).join(&e.name) };
        let d = Dl { entry: e.clone(), done: Arc::new(AtomicU64::new(0)), state: Arc::new(Mutex::new(None)), result: None };
        let (done, state, ctx) = (d.done.clone(), d.state.clone(), self.sync.ctx.clone());
        std::thread::spawn(move || {
            let r = sync::lan_get(&peer, &e.rel, &dest, &done).map(|_| dest);
            if let Ok(mut s) = state.lock() {
                *s = Some(r);
            }
            if let Some(c) = ctx {
                c.request_repaint();
            }
        });
        self.sync.downloads.push(d);
    }

    /// Bytes que faltan de lo que se está trayendo.
    pub fn lan_left(&self) -> u64 {
        self.sync.queue.iter().map(|e| e.size).sum::<u64>() + self.sync.downloads.iter().filter(|d| d.result.is_none()).map(|d| d.entry.size.saturating_sub(d.done.load(Ordering::Relaxed))).sum::<u64>()
    }

    /// Lo que dejaste a medias en la PC y acá no está (para la fila "EN LA PC").
    pub fn sync_remote_items(&self) -> Vec<SSeries> {
        let mut v: Vec<SSeries> = self.store.sync.remote.iter().filter(|(k, _)| !k.starts_with("dev:")).map(|(_, s)| s.clone()).collect();
        v.sort_by(|a, b| b.last_read.cmp(&a.last_read));
        v
    }

    /// Los archivos de la PC que son de esa serie.
    pub fn files_of(&self, title: &str) -> Vec<FileEntry> {
        let n = sync::norm(title);
        match &self.sync.files {
            Some(Ok(v)) => v.iter().filter(|e| sync::norm(&e.series) == n || (e.series.is_empty() && sync::norm(&e.name).starts_with(&n))).cloned().collect(),
            _ => vec![],
        }
    }

    /// Se enchufó o se desenchufó el cable, y qué toca hacer.
    fn cable_tick(&mut self, t: f64) {
        match take(&self.sync.cable_slot) {
            Some(Some(p)) => {
                // la primera vez no arranca encima de los Primeros pasos: espera a que los termines
                let first = !self.store.guide_seen;
                self.toast(if first {
                    i18n::tr("USB conectado: al terminar los Primeros pasos, tus cómics pasan solos").to_string()
                } else {
                    tf!("USB: conectado a {}", "USB: connected to {}", p.name)
                }, t);
                self.sync.cable = Some(p);
                self.sync.cable_step = Cable::Plugged;
                self.sync.retry_at = t;
                if let Ok(mut i) = self.sync.cable_info.lock() {
                    *i = sync::CableInfo { state: if first { sync::CableState::Waiting } else { Default::default() }, ..Default::default() };
                }
            }
            Some(None) => {
                self.sync.cable = None;
                if self.sync.cable_step == Cable::Copying {
                    self.sync.cut = true;
                    // lo que faltaba queda para cuando lo vuelvas a enchufar (sigue desde ahí)
                    for e in std::mem::take(&mut self.sync.queue) {
                        self.sync.queued.remove(&e.rel);
                    }
                    self.toast(i18n::tr("Se desenchufó el USB: al volver a enchufarlo sigue solo"), t);
                }
                self.sync.cable_step = Cable::Off;
            }
            None => {}
        }
        if self.sync.cable_step == Cable::Plugged && self.store.guide_seen && t >= self.sync.retry_at && !self.sync.files_busy && !self.sync.checking {
            self.sync.cable_step = Cable::Listing;
            if let Ok(mut i) = self.sync.cable_info.lock() {
                *i = Default::default();
            }
            self.lan_fetch_files();
        }
        // no pudo leer la lista: prueba de nuevo mientras siga enchufado
        if self.sync.cable_step == Cable::Listing && !self.sync.files_busy && matches!(self.sync.files, Some(Err(_))) {
            self.sync.cable_step = Cable::Plugged;
            self.sync.retry_at = t + 3.0;
        }
    }

    /// Anota cómo va, para que la PC lo muestre. `end`: terminó (cuántos llegaron y cuántos no).
    fn cable_tell(&mut self, end: Option<(usize, usize)>) {
        let left = self.lan_left();
        let (got, lost) = end.unwrap_or((self.sync.got, self.sync.lost));
        let info = sync::CableInfo {
            state: if end.is_some() { sync::CableState::Done } else { sync::CableState::Copying },
            total: self.sync.batch.0,
            got,
            lost,
            bytes: self.sync.batch.1,
            left: if end.is_some() { 0 } else { left },
            bps: self.sync.rate.bps,
        };
        if let Ok(mut i) = self.sync.cable_info.lock() {
            *i = info;
        }
    }

    pub fn sync_tick(&mut self, ctx: &eframe::egui::Context, t: f64) {
        if self.sync.ctx.is_none() {
            self.sync.ctx = Some(ctx.clone());
            self.sync.next_at = t + 3.0;
            cable_watch(self.sync.cable_slot.clone(), self.sync.cable_info.clone(), ctx.clone());
            if self.store.sync.peer.is_some() {
                self.lan_start();
            }
        }
        // se abrió Panel desde el QR de la PC
        if !self.sync.link_done {
            self.sync.link_done = true;
            if let Some(p) = crate::platform::launch_link().and_then(|l| sync::parse_link(&l)) {
                self.lan_pair(p);
            }
        }
        if let Some(r) = take(&self.sync.login_start) {
            self.sync_login_go(r, t);
        }
        if let Some(r) = take(&self.sync.login_res) {
            self.sync.login = None;
            match r {
                Ok((token, user)) => {
                    self.store.sync.token = token;
                    self.store.sync.user = user;
                    self.sync.err.clear();
                    self.dirty = true;
                    self.sync.next_at = t;
                }
                Err(e) => self.sync.err = e,
            }
        }
        if let Some(r) = take(&self.sync.result) {
            self.sync.busy = false;
            self.sync.next_at = t + 120.0;
            match r {
                Ok((doc, gist, ch)) => {
                    self.store.sync.gist = gist;
                    self.sync.err.clear();
                    self.sync_apply(doc, ch);
                    self.sync.finger = self.sync_fingerprint();
                }
                Err(e) => {
                    self.sync.err = e;
                    self.sync.next_at = t + 60.0;
                }
            }
        }
        if self.store.sync.connected() && !self.sync.busy {
            if t - self.sync.finger_at > 2.0 {
                self.sync.finger_at = t;
                let f = self.sync_fingerprint();
                if f != self.sync.finger {
                    self.sync.finger = f;
                    self.sync.next_at = self.sync.next_at.min(t + 15.0);
                }
            }
            if t >= self.sync.next_at {
                self.sync_now();
            }
        }
        if let Some(h) = &self.sync.host {
            if let Ok(mut r) = h.roots.lock() {
                let want: Vec<PathBuf> = self.store.local_dirs.iter().map(PathBuf::from).collect();
                if *r != want {
                    *r = want;
                }
            }
        }
        self.cable_tick(t);
        if let Some(v) = take(&self.sync.found_slot) {
            self.sync.searching = false;
            if v.len() == 1 {
                self.sync.pick = Some(v[0].clone());
            }
            self.sync.found = Some(v);
        }
        if let Some(r) = take(&self.sync.pair_slot) {
            self.sync.pairing = false;
            match r {
                Ok(p) => {
                    self.toast(tf!("Vinculado con {}", "Linked with {}", p.name), t);
                    self.store.sync.peer = Some(p);
                    self.sync.pick = None;
                    self.sync.found = None;
                    self.sync.code_input.clear();
                    self.dirty = true;
                    self.lan_fetch_files();
                }
                Err(e) => self.sync.pair_err = e,
            }
        }
        if let Some(r) = take(&self.sync.files_slot) {
            self.sync.files_busy = false;
            if let Ok(list) = &r {
                // fijarse qué ya está acá es leer el disco por cada archivo: de fondo, si no con miles de
                // archivos la pantalla se trababa ("Panel no responde")
                self.sync.groups = sync::by_series(list);
                self.sync.have.clear();
                self.sync.checking = true;
                let (roots, list, slot, ctx) = (self.file_roots(), list.clone(), self.sync.have_slot.clone(), self.sync.ctx.clone());
                std::thread::spawn(move || {
                    let have = list.iter().filter(|e| sync::have_file(&roots, e)).map(|e| e.rel.clone()).collect();
                    if let Ok(mut s) = slot.lock() {
                        *s = Some(have);
                    }
                    if let Some(c) = ctx {
                        c.request_repaint();
                    }
                });
            }
            self.sync.files = Some(r);
        }
        if let Some(have) = take(&self.sync.have_slot) {
            self.sync.checking = false;
            self.sync.have.extend(have);
            if self.sync.cable_step == Cable::Listing {
                // todo lo que falta, solo. Lo que ya había llegado y borraste, no.
                self.sync.cable_step = Cable::Copying;
                let list = match &self.sync.files {
                    Some(Ok(v)) => v.clone(),
                    _ => vec![],
                };
                for e in list {
                    if !self.store.sync.cable_got.contains(&e.key()) {
                        self.lan_download(e);
                    }
                }
            }
            if let Some(title) = self.sync.want_series.take() {
                let n = sync::norm(&title);
                let list = match &self.sync.files {
                    Some(Ok(v)) => v.clone(),
                    _ => vec![],
                };
                for e in list.into_iter().filter(|e| sync::norm(&e.series) == n) {
                    self.lan_download(e);
                }
            }
        }
        for d in self.sync.downloads.iter_mut().filter(|d| d.result.is_none()) {
            if let Some(r) = take(&d.state) {
                if r.is_ok() {
                    self.sync.got += 1;
                    if self.sync.cable_step != Cable::Off {
                        self.store.sync.cable_got.insert(d.entry.key());
                        self.dirty = true;
                    }
                    self.sync.have.insert(d.entry.rel.clone());
                } else {
                    self.sync.lost += 1;
                }
                self.sync.queued.remove(&d.entry.rel);
                d.result = Some(r.map(|_| ()));
            }
        }
        // de a 3 a la vez (con archivos chicos, uno solo no llena el wifi)
        while self.sync.downloads.iter().filter(|d| d.result.is_none()).count() < 3 {
            let Some(e) = self.sync.queue.pop_front() else { break };
            self.lan_start_dl(e);
        }
        if !self.sync.downloads.iter().any(|d| d.result.is_none()) && self.sync.queue.is_empty() {
            // (se cuenta la tanda entera: si justo fallaba el último, los demás no aparecían)
            let (got, lost) = (std::mem::take(&mut self.sync.got), std::mem::take(&mut self.sync.lost));
            let copied = self.sync.cable_step == Cable::Copying;
            if copied {
                self.sync.cable_step = Cable::Done;
                self.cable_tell(Some((got, lost)));
            }
            self.sync.batch = (0, 0);
            self.sync.scanned.0 = 0;
            self.sync.downloads.clear();
            if copied && got == 0 && lost == 0 {
                self.toast(i18n::tr("USB: ya tenés todo lo de la PC"), t);
            } else if lost > 0 && !std::mem::take(&mut self.sync.cut) {
                self.toast(tf!("{} archivos no llegaron: tocá TRAER de nuevo", "{} files didn't arrive: tap GET again", lost), t);
            } else if got > 0 {
                self.toast(i18n::tr("Listo: ya está en tu biblioteca"), t);
            }
            if got > 0 {
                self.scan_local();
            }
        }
        let active = self.sync.downloads.iter().any(|d| d.result.is_none()) || !self.sync.queue.is_empty();
        if active {
            // lo que va llegando aparece en la biblioteca sin esperar al final
            if self.sync.got > self.sync.scanned.0 && t - self.sync.scanned.1 > 25.0 && !self.local_busy {
                self.sync.scanned = (self.sync.got, t);
                self.scan_local();
            }
            if self.sync.cable_step == Cable::Copying {
                self.cable_tell(None);
            }
            let total: u64 = self.sync.downloads.iter().map(|d| d.done.load(Ordering::Relaxed)).sum();
            self.sync.rate.tick(t, total);
        } else {
            self.sync.rate.reset();
        }
        if active != self.sync.screen_on {
            self.sync.screen_on = active;
            crate::platform::keep_screen_on(active);
        }
        if self.sync.cable_step == Cable::Plugged {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
        if active || self.sync.searching || self.sync.pairing {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
    }
}
