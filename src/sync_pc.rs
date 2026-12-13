//! Sincronización en la PC: el estado con GitHub (solo si usás Panel en otro aparato) y los archivos
//! del celu por wifi. La pestaña "DISPOSITIVOS" de Ajustes.
use crate::i18n::{self, tf};
use crate::loader::Job;
use crate::sync::{self, Doc, FileEntry, Peer, SSeries};
use crate::theme::*;
use crate::App;
use eframe::egui::{self, Align2, Id, Pos2, Rect, Stroke, Vec2};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

type Slot<T> = Arc<Mutex<Option<T>>>;

/// Una descarga del celu.
pub struct Dl {
    pub entry: FileEntry,
    pub done: Arc<AtomicU64>,
    pub state: Slot<Result<std::path::PathBuf, String>>,
    pub finished: bool,
}

#[derive(Default)]
pub struct SyncUi {
    ctx: Option<egui::Context>,
    busy: bool,
    next_at: f64,
    finger: u64,
    finger_at: f64,
    result: Slot<Result<(Doc, String, bool), String>>,
    pub err: String,
    pub login: Option<sync::DeviceCode>,
    login_res: Slot<Result<(String, String), String>>,
    login_cancel: Arc<AtomicBool>,
    pub host: Option<Arc<sync::Host>>,
    pub port: u16,
    pub host_err: String,
    pub files: Option<Result<Vec<FileEntry>, String>>,
    files_slot: Slot<Result<Vec<FileEntry>, String>>,
    pub files_busy: bool,
    pub downloads: Vec<Dl>,
    qr: Option<(String, usize, Vec<bool>)>,
}

fn take<T>(s: &Slot<T>) -> Option<T> {
    s.lock().ok().and_then(|mut g| g.take())
}

fn device_name() -> String {
    let who = std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_default();
    if who.is_empty() { "PC".into() } else { format!("PC de {who}") }
}

impl App {
    fn is_web_key(&self, key: &str) -> bool {
        self.store.web_series.iter().any(|w| w.url == key)
    }

    /// Lo de acá, en el formato que viaja.
    fn sync_doc(&mut self) -> Doc {
        let mut m: BTreeMap<String, SSeries> = BTreeMap::new();
        let dev = |st: &sync::State, id: &str, last: u64| st.remote.get(&format!("dev:{id}")).filter(|s| s.last_read == last && last > 0).map(|s| s.device.clone()).unwrap_or_else(|| "PC".into());
        for w in &self.store.web_series {
            let p = self.store.progress.get(&w.url).cloned().unwrap_or_default();
            m.insert(
                w.url.clone(),
                SSeries {
                    title: w.title.clone(),
                    url: w.url.clone(),
                    cover: w.cover.clone(),
                    chapter: p.chapter,
                    chapter_name: p.chapter_name.clone(),
                    page: p.page,
                    pages: 0,
                    done: p.finished.iter().max().map(|x| x + 1).unwrap_or(0),
                    last_read: p.last_read,
                    added: 0,
                    device: dev(&self.store.sync, &w.url, p.last_read),
                },
            );
        }
        // tus archivos: solo los que empezaste (si no, cada carpeta de la PC aparecería en el celu)
        for s in self.series.iter().filter(|s| !self.store.web_series.iter().any(|w| w.url == s.key)) {
            let Some(p) = self.store.progress.get(&s.key).filter(|p| p.last_read > 0) else { continue };
            let id = sync::local_id(&s.title);
            m.insert(
                id.clone(),
                SSeries {
                    title: s.title.clone(),
                    url: String::new(),
                    cover: String::new(),
                    chapter: p.chapter,
                    chapter_name: p.chapter_name.clone(),
                    page: p.page,
                    pages: 0,
                    done: p.finished.iter().max().map(|x| x + 1).unwrap_or(0),
                    last_read: p.last_read,
                    added: 0,
                    device: dev(&self.store.sync, &id, p.last_read),
                },
            );
        }
        self.store.sync.note_settings(&self.store.src_repos, &self.store.src_opts);
        self.store.sync.doc(m)
    }

    /// Aplica lo que llegó (ya juntado con lo de acá).
    fn sync_apply(&mut self, doc: Doc, sources_changed: bool) {
        let mut rescan = false;
        let mut new_web = vec![];
        for (id, s) in &doc.series {
            let key = if s.is_local() {
                match self.series.iter().find(|x| !self.is_web_key(&x.key) && sync::local_id(&x.title) == *id) {
                    Some(x) => {
                        self.store.sync.remote.remove(id);
                        x.key.clone()
                    }
                    None => {
                        // está en el otro aparato y acá no: queda para traerlo
                        if s.last_read > 0 {
                            self.store.sync.remote.insert(id.clone(), s.clone());
                        }
                        continue;
                    }
                }
            } else {
                if !self.is_web_key(&s.url) {
                    self.store.web_series.push(crate::store::WebSeries { title: s.title.clone(), url: s.url.clone(), cover: s.cover.clone(), chapters: vec![], checked: 0 });
                    new_web.push(s.url.clone());
                    rescan = true;
                }
                s.url.clone()
            };
            let p = self.store.progress.entry(key).or_default();
            if s.last_read > p.last_read {
                p.chapter = s.chapter;
                p.page = s.page;
                p.chapter_name = s.chapter_name.clone();
                p.last_read = s.last_read;
                for i in 0..s.done {
                    if !p.finished.contains(&i) {
                        p.finished.push(i);
                    }
                }
                self.store.sync.remote.insert(format!("dev:{id}"), SSeries { last_read: s.last_read, device: s.device.clone(), ..Default::default() });
            }
        }
        // lo que sacaste en el otro aparato, después de leerlo acá
        let before = self.store.web_series.len();
        let removed = doc.removed.clone();
        let progress = &self.store.progress;
        let added = &self.store.sync.added;
        self.store.web_series.retain(|w| match removed.get(&w.url) {
            Some(t) => *t < progress.get(&w.url).map(|p| p.last_read).unwrap_or(0).max(added.get(&w.url).copied().unwrap_or(0)),
            None => true,
        });
        rescan |= self.store.web_series.len() != before;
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
        for url in new_web {
            self.loader.send(Job::WcChapters { url });
        }
        self.store.sync.last = sync::now();
        self.save_now();
        if rescan {
            self.rescan();
        }
    }

    fn sync_fingerprint(&self) -> u64 {
        let mut f: u64 = self.store.progress.values().map(|p| p.last_read.wrapping_add(p.page as u64)).fold(0, |a, b| a.wrapping_add(b));
        f = f.wrapping_add(self.store.web_series.len() as u64 * 7919);
        f = f.wrapping_add(self.store.src_repos.len() as u64 * 104729);
        f = f.wrapping_add(crate::sources::installed_key().len() as u64 * 1299709);
        f.wrapping_add(serde_json::to_string(&self.store.src_opts).map(|s| s.len()).unwrap_or(0) as u64)
    }

    /// Ahora mismo (si no está sincronizando).
    pub fn sync_now(&mut self) {
        if self.sync.busy || !self.store.sync.connected() {
            return;
        }
        self.sync.busy = true;
        let doc = self.sync_doc();
        let token = self.store.sync.token.clone();
        let mut gist = self.store.sync.gist.clone();
        let st_t = self.store.sync.repos_t;
        let slot = self.sync.result.clone();
        let ctx = self.sync.ctx.clone();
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
        if self.sync.login.is_some() {
            return;
        }
        match sync::gh_start() {
            Ok(dc) => {
                net_open(&dc.uri);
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
            Err(e) => self.sync.err = e,
        }
    }

    pub fn sync_logout(&mut self) {
        let st = &mut self.store.sync;
        st.token.clear();
        st.user.clear();
        st.gist.clear();
        st.last = 0;
        self.sync.err.clear();
        self.save_now();
    }

    /// Prende el wifi (la primera vez Windows pregunta si dejarlo pasar por el firewall).
    pub fn lan_start(&mut self) {
        if self.sync.host.is_some() || !self.sync.host_err.is_empty() {
            return;
        }
        let host = sync::Host::new(&device_name(), self.store.library_dirs.clone());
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

    fn lan_link(&mut self) -> Option<String> {
        let ip = sync::local_ip()?;
        let code = self.store.sync.my_code();
        Some(sync::pair_link(&format!("{ip}:{}", self.sync.port), &code, &device_name()))
    }

    pub fn lan_fetch_files(&mut self) {
        let Some(peer) = self.store.sync.peer.clone() else { return };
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

    pub fn lan_download(&mut self, e: FileEntry) {
        let Some(peer) = self.store.sync.peer.clone() else { return };
        if self.sync.downloads.iter().any(|d| d.entry.rel == e.rel && !d.finished) {
            return;
        }
        let Some(root) = self.store.library_dirs.first().cloned() else {
            self.toast(i18n::tr("Elegí primero una carpeta de biblioteca"));
            return;
        };
        let dest = if e.series.is_empty() { root.join(&e.name) } else { root.join(&e.series).join(&e.name) };
        let d = Dl { entry: e.clone(), done: Arc::new(AtomicU64::new(0)), state: Arc::new(Mutex::new(None)), finished: false };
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

    /// Cada cuadro: resultados de los hilos y cuándo toca sincronizar.
    pub fn sync_tick(&mut self, ctx: &egui::Context) {
        if self.sync.ctx.is_none() {
            self.sync.ctx = Some(ctx.clone());
            self.sync.next_at = 3.0;
            if self.store.sync.peer.is_some() {
                self.lan_start();
            }
        }
        let t = self.time();
        if let Some(r) = take(&self.sync.login_res) {
            self.sync.login = None;
            match r {
                Ok((token, user)) => {
                    self.store.sync.token = token;
                    self.store.sync.user = user;
                    self.sync.err.clear();
                    self.save_now();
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
            // cambió algo (leíste, agregaste, fuentes): se sube a los 15 s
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
        // el celu se presentó: desde acá se pueden ver sus archivos
        if let Some(h) = &self.sync.host {
            let hello = h.hello.lock().ok().and_then(|mut g| g.take());
            if let Some(p) = hello {
                if self.store.sync.peer.as_ref() != Some(&p) {
                    self.toast(tf!("Se vinculó {}", "{} is linked", p.name));
                    self.store.sync.peer = Some(p);
                    self.sync.files = None;
                    self.save_now();
                }
            }
        }
        if let Some(r) = take(&self.sync.files_slot) {
            self.sync.files_busy = false;
            self.sync.files = Some(r);
        }
        let mut got = false;
        for d in self.sync.downloads.iter_mut().filter(|d| !d.finished) {
            if let Some(r) = take(&d.state) {
                d.finished = true;
                match r {
                    Ok(_) => got = true,
                    Err(e) => *d.state.lock().unwrap_or_else(|e| e.into_inner()) = Some(Err(e)),
                }
            }
        }
        if got {
            self.toast(i18n::tr("Listo: ya está en tu biblioteca"));
            self.rescan();
        }
        if self.sync.downloads.iter().any(|d| !d.finished) {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
    }

    /// Ajustes › DISPOSITIVOS.
    pub fn devices_tab(&mut self, ui: &mut egui::Ui, p: &egui::Painter, inner: Rect, mut y: f32) {
        self.lan_start();
        let card = |p: &egui::Painter, r: Rect| {
            p.rect_filled(r, 0.0, WHITE);
            p.rect_stroke(r, 0.0, Stroke::new(3.0, INK), egui::StrokeKind::Inside);
        };
        let w = inner.width();
        // ---- otro dispositivo (GitHub)
        let c1 = Rect::from_min_size(Pos2::new(inner.left(), y), Vec2::new(w, 176.0));
        card(p, c1);
        let x0 = c1.left() + 16.0;
        p.text(Pos2::new(x0, c1.top() + 14.0), Align2::LEFT_TOP, i18n::tr("¿Usás Panel también en el celu?"), dela(20.0), INK);
        let st = &self.store.sync;
        if let Some(dc) = self.sync.login.clone() {
            p.text(Pos2::new(x0, c1.top() + 50.0), Align2::LEFT_TOP, i18n::tr("En GitHub (se abrió en el navegador) escribí este código:"), body(13.0), INK);
            p.text(Pos2::new(x0, c1.top() + 72.0), Align2::LEFT_TOP, &dc.user_code, dela(30.0), ORANGE);
            let b = Rect::from_min_size(Pos2::new(x0, c1.top() + 124.0), Vec2::new(170.0, 34.0));
            if skew_button(ui, b, i18n::tr("ABRIR GITHUB"), WHITE, INK, body(13.0), Id::new("gh_open")).clicked() {
                net_open(&dc.uri);
            }
            let b2 = Rect::from_min_size(Pos2::new(x0 + 186.0, c1.top() + 124.0), Vec2::new(130.0, 34.0));
            if skew_button(ui, b2, i18n::tr("CANCELAR"), WHITE, INK, body(13.0), Id::new("gh_cancel")).clicked() {
                self.sync.login_cancel.store(true, Ordering::Relaxed);
                self.sync.login = None;
            }
        } else if st.connected() {
            let ago = if st.last == 0 { i18n::tr("todavía no").to_string() } else { ago(sync::now().saturating_sub(st.last)) };
            let line = if self.sync.busy { i18n::tr("sincronizando…").to_string() } else { tf!("● conectado como {} · última vez {}", "● connected as {} · last time {}", st.user, ago) };
            p.text(Pos2::new(x0, c1.top() + 50.0), Align2::LEFT_TOP, line, body(14.0), INK);
            let g = p.layout(i18n::tr("Seguí leyendo, biblioteca y fuentes quedan iguales en tus aparatos. Se guarda en un gist privado de tu cuenta.").to_string(), body(12.0), INK, w - 32.0);
            p.galley(Pos2::new(x0, c1.top() + 74.0), g, INK);
            let b = Rect::from_min_size(Pos2::new(x0, c1.top() + 124.0), Vec2::new(210.0, 34.0));
            if skew_button(ui, b, i18n::tr("SINCRONIZAR AHORA"), ORANGE, INK, body(13.0), Id::new("gh_now")).clicked() {
                self.sync_now();
            }
            let b2 = Rect::from_min_size(Pos2::new(x0 + 226.0, c1.top() + 124.0), Vec2::new(150.0, 34.0));
            if skew_button(ui, b2, i18n::tr("DESCONECTAR"), WHITE, INK, body(13.0), Id::new("gh_out")).clicked() {
                self.sync_logout();
            }
        } else {
            let g = p.layout(
                i18n::tr("Conectalos y lo que leas en uno aparece en el otro: seguí leyendo, biblioteca y fuentes. Si solo usás Panel acá, no hace falta, no tenés que registrarte en nada.").to_string(),
                body(13.0),
                INK,
                w - 32.0,
            );
            p.galley(Pos2::new(x0, c1.top() + 48.0), g, INK);
            let b = Rect::from_min_size(Pos2::new(x0, c1.top() + 124.0), Vec2::new(250.0, 36.0));
            if skew_button(ui, b, i18n::tr("CONECTAR CON GITHUB"), ORANGE, INK, body(14.0), Id::new("gh_in")).clicked() {
                self.sync.err.clear();
                self.sync_login();
            }
        }
        if !self.sync.err.is_empty() {
            p.text(Pos2::new(c1.right() - 16.0, c1.top() + 18.0), Align2::RIGHT_TOP, short(&self.sync.err, 40), body(12.0), egui::Color32::from_rgb(0xc0, 0x20, 0x20));
        }
        y = c1.bottom() + 18.0;

        // ---- archivos del celular (wifi)
        let top = y;
        let slot = p.add(egui::Shape::Noop);
        let qs = 124.0;
        let qr_r = Rect::from_min_size(Pos2::new(inner.left() + 16.0, top + 16.0), Vec2::splat(qs));
        let link = self.lan_link();
        match &link {
            Some(l) if self.sync.host.is_some() => self.draw_qr(p, qr_r, l),
            _ => {
                p.rect_stroke(qr_r, 0.0, Stroke::new(2.0, INK), egui::StrokeKind::Inside);
                p.text(qr_r.center(), Align2::CENTER_CENTER, i18n::tr("sin wifi"), body(13.0), INK);
            }
        }
        let tx = qr_r.right() + 16.0;
        let g = p.layout(i18n::tr("Descargar archivos CBZ/CBR del celular").to_string(), dela(17.0), INK, inner.right() - 16.0 - tx);
        let title_b = top + 16.0 + g.size().y;
        p.galley(Pos2::new(tx, top + 16.0), g, INK);
        let code = self.store.sync.my_code();
        p.text(Pos2::new(tx, title_b + 10.0), Align2::LEFT_TOP, tf!("código {}", "code {}", code), dela(20.0), ORANGE);
        let mut yy = qr_r.bottom().max(title_b + 40.0) + 12.0;
        let msg = tf!(
            "Escaneá el código con la cámara del celu, o en Panel del celu tocá BUSCAR LA PC y poné el código {}. Tienen que estar en el mismo wifi.",
            "Scan the code with your phone's camera, or in Panel on your phone tap FIND MY PC and enter the code {}. Both need to be on the same Wi-Fi.",
            code
        );
        let g = p.layout(msg, body(12.0), INK, w - 32.0);
        yy += {
            let h = g.size().y;
            p.galley(Pos2::new(inner.left() + 16.0, yy), g, INK);
            h
        } + 10.0;
        if !self.sync.host_err.is_empty() {
            let g = p.layout(tf!("No se pudo abrir el wifi: {}", "Couldn't open Wi-Fi: {}", self.sync.host_err), body(11.0), INK, w - 32.0);
            let h = g.size().y;
            p.galley(Pos2::new(inner.left() + 16.0, yy), g, INK);
            yy += h + 8.0;
        }
        if let Some(peer) = self.store.sync.peer.clone() {
            p.text(Pos2::new(inner.left() + 16.0, yy), Align2::LEFT_TOP, format!("● {}", peer.name), dela(14.0), INK);
            yy += 28.0;
            let b = Rect::from_min_size(Pos2::new(inner.left() + 16.0, yy), Vec2::new(250.0, 34.0));
            let lab = if self.sync.files_busy { i18n::tr("BUSCANDO…") } else { i18n::tr("VER ARCHIVOS DEL CELU") };
            if skew_button(ui, b, lab, ORANGE, INK, body(13.0), Id::new("lan_ls")).clicked() {
                self.lan_fetch_files();
            }
            yy += 46.0;
        }
        let c2 = Rect::from_min_max(Pos2::new(inner.left(), top), Pos2::new(inner.right(), yy + 4.0));
        p.set(slot, egui::Shape::Vec(vec![egui::Shape::rect_filled(c2, 0.0, WHITE), egui::Shape::rect_stroke(c2, 0.0, Stroke::new(3.0, INK), egui::StrokeKind::Inside)]));
        y = c2.bottom() + 16.0;

        // ---- lista de archivos del celu
        let area = Rect::from_min_max(Pos2::new(inner.left(), y), Pos2::new(inner.right(), inner.bottom()));
        if area.height() < 40.0 {
            return;
        }
        match &self.sync.files {
            Some(Err(e)) => {
                p.text(area.left_top(), Align2::LEFT_TOP, tf!("No se pudo hablar con el celu: {}", "Couldn't reach the phone: {}", short(e, 60)), body(12.0), INK);
                p.text(area.left_top() + Vec2::new(0.0, 18.0), Align2::LEFT_TOP, i18n::tr("¿Panel está abierto en el celu y en el mismo wifi?"), body(12.0), INK);
            }
            Some(Ok(list)) => {
                let list = list.clone();
                let mut want: Option<FileEntry> = None;
                ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
                    egui::ScrollArea::vertical().id_salt("lan_files").auto_shrink([false, false]).show(ui, |ui| {
                        if list.is_empty() {
                            ui.label(i18n::tr("El celu no tiene archivos CBZ/CBR/PDF en sus carpetas de Panel."));
                        }
                        for e in &list {
                            let (r, _) = ui.allocate_exact_size(Vec2::new(area.width() - 12.0, 48.0), egui::Sense::hover());
                            let pp = ui.painter();
                            pp.line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0, egui::Color32::from_gray(210)));
                            let room = ((r.width() - 150.0) / 7.0) as usize;
                            let name = if e.series.is_empty() { e.name.clone() } else { format!("{} › {}", e.series, e.name) };
                            pp.text(r.left_top() + Vec2::new(0.0, 7.0), Align2::LEFT_TOP, short(&name, room), body(13.0), INK);
                            pp.text(r.left_top() + Vec2::new(0.0, 26.0), Align2::LEFT_TOP, mb(e.size), body(11.0), egui::Color32::from_gray(90));
                            let dl = self.sync.downloads.iter().rev().find(|d| d.entry.rel == e.rel);
                            let b = Rect::from_min_size(Pos2::new(r.right() - 136.0, r.top() + 9.0), Vec2::new(130.0, 30.0));
                            match dl {
                                Some(d) if !d.finished => {
                                    let f = if e.size > 0 { d.done.load(Ordering::Relaxed) as f32 / e.size as f32 } else { 0.0 };
                                    let bar = b.shrink2(Vec2::new(0.0, 9.0));
                                    pp.rect_filled(bar, 0.0, WHITE);
                                    pp.rect_filled(Rect::from_min_size(bar.min, Vec2::new(bar.width() * f.clamp(0.0, 1.0), bar.height())), 0.0, ORANGE);
                                    pp.rect_stroke(bar, 0.0, Stroke::new(2.0, INK), egui::StrokeKind::Inside);
                                }
                                Some(d) if d.state.lock().map(|s| matches!(*s, Some(Err(_)))).unwrap_or(false) => {
                                    if skew_button(ui, b, i18n::tr("REINTENTAR"), WHITE, INK, body(12.0), Id::new(("lan_dl", &e.rel))).clicked() {
                                        want = Some(e.clone());
                                    }
                                }
                                Some(_) => {
                                    pp.text(b.center(), Align2::CENTER_CENTER, i18n::tr("EN TU BIBLIOTECA"), body(11.0), INK);
                                }
                                None => {
                                    if skew_button(ui, b, i18n::tr("DESCARGAR"), ORANGE, INK, body(12.0), Id::new(("lan_dl", &e.rel))).clicked() {
                                        want = Some(e.clone());
                                    }
                                }
                            }
                        }
                    });
                });
                if let Some(e) = want {
                    self.lan_download(e);
                }
            }
            None => {}
        }
    }

    fn draw_qr(&mut self, p: &egui::Painter, r: Rect, link: &str) {
        if self.sync.qr.as_ref().is_none_or(|(l, _, _)| l != link) {
            if let Ok(code) = qrcode::QrCode::new(link.as_bytes()) {
                let n = code.width();
                let dark = code.to_colors().into_iter().map(|c| c == qrcode::Color::Dark).collect();
                self.sync.qr = Some((link.to_string(), n, dark));
            }
        }
        p.rect_filled(r, 0.0, WHITE);
        let Some((_, n, dark)) = &self.sync.qr else { return };
        let m = r.width() / (*n as f32 + 4.0);
        let o = r.min + Vec2::splat(m * 2.0);
        for y in 0..*n {
            for x in 0..*n {
                if dark[y * n + x] {
                    p.rect_filled(Rect::from_min_size(o + Vec2::new(x as f32 * m, y as f32 * m), Vec2::splat(m + 0.5)), 0.0, INK);
                }
            }
        }
    }

    /// Para "Seguí leyendo": lo que dejaste a medias en el otro aparato y acá no está.
    pub fn sync_remote_items(&self) -> Vec<SSeries> {
        let mut v: Vec<SSeries> = self.store.sync.remote.iter().filter(|(k, _)| !k.starts_with("dev:")).map(|(_, s)| s.clone()).collect();
        v.sort_by(|a, b| b.last_read.cmp(&a.last_read));
        v
    }

    /// Lo que pide un "traer de" en Seguí leyendo: abre Ajustes › Dispositivos con la lista del celu.
    pub fn sync_bring(&mut self, _s: &SSeries) {
        self.open_settings_tab(7);
        if self.store.sync.peer.is_some() {
            self.lan_fetch_files();
        }
    }

    pub fn sync_peer(&self) -> Option<&Peer> {
        self.store.sync.peer.as_ref()
    }
}

fn net_open(url: &str) {
    crate::net::open_browser(url);
}

fn mb(b: u64) -> String {
    if b >= 1 << 30 {
        format!("{:.1} GB", b as f64 / (1u64 << 30) as f64)
    } else if b >= 1 << 20 {
        format!("{:.0} MB", b as f64 / (1u64 << 20) as f64)
    } else {
        format!("{} KB", (b >> 10).max(1))
    }
}

fn ago(s: u64) -> String {
    if s < 60 {
        i18n::tr("recién").to_string()
    } else if s < 3600 {
        tf!("hace {} min", "{} min ago", s / 60)
    } else if s < 86400 {
        tf!("hace {} h", "{} h ago", s / 3600)
    } else {
        tf!("hace {} días", "{} days ago", s / 86400)
    }
}

fn short(s: &str, n: usize) -> String {
    if s.chars().count() > n { s.chars().take(n.saturating_sub(1)).collect::<String>() + "…" } else { s.to_string() }
}
