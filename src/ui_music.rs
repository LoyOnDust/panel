//! Reproductor C1 del menú (vivo) y panel de música en el menú de la derecha.
use crate::i18n::{self, tf};
use crate::music::{fmt_secs, Track};
use crate::theme::*;
use crate::App;
use eframe::egui::{self, Align2, Color32, Id, Pos2, Rect, Stroke, Vec2};

impl App {
    pub(crate) fn browser(&self) -> String {
        self.store.yt_browser.clone()
    }

    /// Reproductor chiquito (C1): portada del tema, ecualizador real, título corriendo y botones.
    pub fn player_box(&mut self, ui: &mut egui::Ui, p: &egui::Painter, r: Rect, t: f64) {
        let b = self.browser();
        let cur = self.music.current().cloned();
        let state = self.music.state();
        let playing = state == 1;
        p.rect_filled(r.translate(Vec2::splat(5.0)), 0.0, INK);
        let art = cur.as_ref().and_then(|c| self.url_texture(&c.thumb));
        match art {
            Some((id, size)) => image_quad(p, id, size, [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()], r, Color32::from_gray(225)),
            None => {
                p.rect_filled(r, 0.0, Color32::from_rgb(0x3a, 0x26, 0x6e));
                p.circle_filled(r.left_top() + Vec2::new(r.width() * 0.7, r.height() * 0.3), r.height() * 0.22, Color32::from_rgb(0xff, 0xd2, 0x7a));
            }
        }
        p.rect_filled(Rect::from_min_max(Pos2::new(r.left(), r.bottom() - 78.0), r.max), 0.0, alpha(INK, 0.7));
        let lvl = if playing { (self.music.level() * 5.0).clamp(0.15, 1.0) } else { 0.0 };
        eq_bars_level(p, Rect::from_min_max(Pos2::new(r.left() + 10.0, r.bottom() - 116.0), Pos2::new(r.right() - 10.0, r.bottom() - 76.0)), t as f32, lvl);
        if playing {
            ui.ctx().request_repaint();
        }
        // título corriendo (como el LED de Enso)
        let clip = p.with_clip_rect(Rect::from_min_max(Pos2::new(r.left() + 10.0, r.bottom() - 70.0), Pos2::new(r.right() - 10.0, r.bottom() - 46.0)));
        let msg = match (&cur, &self.music.loading) {
            (Some(c), Some(_)) => tf!("cargando · {}  ✦  ", "loading · {}  ✦  ", c.title),
            (Some(c), None) => format!("{} — {}  ✦  ", c.title, c.channel),
            (None, _) => i18n::tr("tocá acá para elegir música de YouTube ♪  ✦  ").into(),
        };
        let g = p.layout_no_wrap(msg.clone(), dela(14.0), WHITE);
        let w = g.size().x.max(1.0);
        let off = ((t as f32) * 40.0) % w;
        for k in 0..3 {
            clip.text(Pos2::new(r.left() + 10.0 - off + k as f32 * w, r.bottom() - 58.0), Align2::LEFT_CENTER, &msg, dela(14.0), WHITE);
        }
        // progreso del tema
        let (pos, dur) = self.music.position();
        if dur > 0.0 {
            let pr = Rect::from_min_max(Pos2::new(r.left() + 10.0, r.bottom() - 44.0), Pos2::new(r.right() - 10.0, r.bottom() - 41.0));
            p.rect_filled(pr, 0.0, alpha(WHITE, 0.3));
            p.rect_filled(Rect::from_min_size(pr.min, Vec2::new(pr.width() * (pos / dur).min(1.0), pr.height())), 0.0, ORANGE);
        }
        // fondo clickeable: abre el panel de música; la rueda cambia el volumen
        let resp = ui.interact(Rect::from_min_max(r.min, Pos2::new(r.right(), r.bottom() - 42.0)), Id::new("pbox"), egui::Sense::click());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            let d = ui.input(|i| i.smooth_scroll_delta.y);
            if d != 0.0 {
                self.store.music_volume = (self.store.music_volume + d / 600.0).clamp(0.0, 2.0);
                self.music.set_volume(self.store.music_volume);
                self.mark_dirty();
            }
            let vr = Rect::from_min_size(r.left_top() + Vec2::new(8.0, 8.0), Vec2::new(64.0, 18.0));
            p.rect_filled(vr, 0.0, INK);
            p.text(vr.center(), Align2::CENTER_CENTER, format!("vol {}%", (self.store.music_volume * 100.0).round()), body(11.0), WHITE);
        }
        if resp.clicked() {
            self.music_open = !self.music_open;
            self.ficha = None;
        }
        // botones como en el mockup: blancos con borde negro y sombra, el del medio naranja; íconos dibujados
        let bh = 30.0;
        let by = r.bottom() - bh - 6.0;
        let bw = (r.width() - 20.0 - 16.0) / 3.5;
        let mut x = r.left() + 10.0;
        for k in 0..3 {
            let w = if k == 1 { bw * 1.5 } else { bw };
            let br = Rect::from_min_size(Pos2::new(x, by), Vec2::new(w, bh));
            let resp = ui.interact(br, Id::new(("pbtn", k)), egui::Sense::click());
            let up = ui.ctx().animate_bool_with_time(Id::new(("pbtn_h", k)), resp.hovered(), 0.10);
            let down = sink(ui, &resp);
            let lift = 2.0 * down - up * (1.0 - down);
            let br2 = br.translate(Vec2::new(0.0, lift));
            skew_box(p, br.translate(Vec2::splat(4.0)), 9.0, INK, Stroke::NONE);
            skew_box(p, br2, 9.0, if k == 1 { ORANGE } else { WHITE }, Stroke::new(2.5, INK));
            let c = br2.center();
            match k {
                0 => {
                    p.rect_filled(Rect::from_center_size(c - Vec2::new(8.0, 0.0), Vec2::new(3.0, 12.0)), 0.0, INK);
                    tri(p, c + Vec2::new(-1.0, 0.0), -1.0, 7.0);
                    tri(p, c + Vec2::new(7.0, 0.0), -1.0, 7.0);
                }
                1 => {
                    if playing {
                        p.rect_filled(Rect::from_center_size(c - Vec2::new(4.0, 0.0), Vec2::new(4.0, 13.0)), 0.0, INK);
                        p.rect_filled(Rect::from_center_size(c + Vec2::new(4.0, 0.0), Vec2::new(4.0, 13.0)), 0.0, INK);
                    } else {
                        tri(p, c + Vec2::new(2.0, 0.0), 1.0, 9.0);
                    }
                }
                _ => {
                    tri(p, c + Vec2::new(-7.0, 0.0), 1.0, 7.0);
                    tri(p, c + Vec2::new(1.0, 0.0), 1.0, 7.0);
                    p.rect_filled(Rect::from_center_size(c + Vec2::new(8.0, 0.0), Vec2::new(3.0, 12.0)), 0.0, INK);
                }
            }
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                match k {
                    0 => self.music.prev(&b),
                    1 => {
                        if cur.is_none() && self.music.queue.is_empty() {
                            self.music_open = true;
                        } else {
                            self.music.toggle(&b);
                        }
                    }
                    _ => self.music.next(&b),
                }
            }
            x += w + 8.0;
        }
        p.text(r.right_top() + Vec2::new(-8.0, 6.0), Align2::RIGHT_TOP, "ラララ♪", sfx(20.0), ORANGE);
        p.rect_stroke(r, 0.0, Stroke::new(3.0, INK), egui::StrokeKind::Inside);
    }

    /// Panel de música en el menú de la derecha: buscar, cola y playlists.
    pub fn music_panel(&mut self, ui: &mut egui::Ui, p: &egui::Painter, r: Rect, t: f64) {
        let b = self.browser();
        text(p, r.left_top(), Align2::LEFT_TOP, i18n::tr("MÚSICA"), dela(24.0), INK);
        let xb = Rect::from_min_size(Pos2::new(r.right() - 36.0, r.top() - 3.0), Vec2::splat(36.0));
        p.rect_filled(xb, 0.0, INK);
        p.text(xb.center(), Align2::CENTER_CENTER, "✕", body(15.0), WHITE);
        if ui.interact(xb, Id::new("m_x"), egui::Sense::click()).clicked() {
            self.music_open = false;
            return;
        }
        // de dónde: YouTube o tu música (lo que suena puede venir de cualquiera)
        let src = self.music_src();
        let srcs = [("youtube", "YOUTUBE"), ("local", i18n::tr("TU MÚSICA")), ("spotify", "SPOTIFY")];
        let sw = (r.width() - 8.0) / srcs.len() as f32;
        for (k, (id, name)) in srcs.iter().enumerate() {
            let on = src == *id;
            let br = Rect::from_min_size(Pos2::new(r.left() + k as f32 * (sw + 8.0), r.top() + 40.0), Vec2::new(sw, 28.0));
            if skew_button(ui, br, name, if on { ORANGE } else { WHITE }, INK, body(12.0), Id::new(("m_src", k))).clicked() && !on {
                self.store.music_src = id.to_string();
                self.music.results.clear();
                self.music.msg.clear();
                self.mark_dirty();
            }
        }
        let r = Rect::from_min_max(Pos2::new(r.left(), r.top() + 36.0), r.max);
        // buscador
        let sb = Rect::from_min_size(Pos2::new(r.left(), r.top() + 42.0), Vec2::new(r.width(), 40.0));
        skew_box(p, sb, 8.0, WHITE, Stroke::new(2.0, INK));
        p.text(sb.left_center() + Vec2::new(14.0, 0.0), Align2::LEFT_CENTER, "⌕", body(18.0), INK);
        let hint = match src {
            "local" => i18n::tr("Buscar en tu música… (Enter)"),
            "spotify" => i18n::tr("Buscar en Spotify… (Enter)"),
            _ => i18n::tr("Buscar en YouTube Music… (Enter)"),
        };
        let te = egui::TextEdit::singleline(&mut self.music.query).hint_text(hint).frame(egui::Frame::NONE).font(body(15.0)).text_color(INK).id(Id::new("m_q"));
        let out = ui.put(sb.shrink2(Vec2::new(16.0, 8.0)).translate(Vec2::new(16.0, 0.0)), te);
        if out.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            let q = self.music.query.clone();
            if src == "local" {
                self.music.search_local(&q);
            } else if src == "spotify" {
                if !self.music.sp.with(|s| s.connected) {
                    self.music.msg = i18n::tr("Conectá Spotify en F3 › Música › SPOTIFY").into();
                } else if !q.trim().is_empty() {
                    self.music.sp.search(q.trim());
                    self.music.tab = 0;
                }
            } else {
                self.music.search(&q, &b);
            }
        }
        // pestañas: RESULTADOS solo aparece cuando buscaste algo
        let (sp_res, sp_queue, sp_searching) = self.music.sp.with(|s| (s.results.clone(), s.queue.clone(), s.searching));
        let (res_list, queue_list) = if src == "spotify" { (sp_res, sp_queue) } else { (self.music.results.clone(), self.music.queue.clone()) };
        let show_res = if src == "spotify" { sp_searching || !res_list.is_empty() } else { self.music.searching || !self.music.results.is_empty() };
        if !show_res && self.music.tab == 0 {
            self.music.tab = 1;
        }
        let tabs: Vec<(usize, String)> = [
            (0, tf!("RESULTADOS {}", "RESULTS {}", res_list.len())),
            (1, if src == "spotify" { i18n::tr("SIGUE").to_string() } else { tf!("COLA {}", "QUEUE {}", queue_list.len()) }),
            (2, if src == "local" { i18n::tr("ÁLBUMES").to_string() } else { "PLAYLISTS".to_string() }),
        ]
        .into_iter()
        .filter(|(k, _)| *k != 0 || show_res)
        .collect();
        let n = tabs.len() as f32;
        let tw = (r.width() - 8.0 * (n - 1.0)) / n;
        for (j, (k, name)) in tabs.iter().enumerate() {
            let k = *k;
            let on = self.music.tab == k;
            let tr = Rect::from_min_size(Pos2::new(r.left() + j as f32 * (tw + 8.0), r.top() + 96.0), Vec2::new(tw, 30.0));
            if skew_button(ui, tr, name, if on { INK } else { WHITE }, if on { WHITE } else { INK }, body(11.5), Id::new(("m_tab", k))).clicked() {
                self.music.tab = k;
                if src == "spotify" {
                    if k == 1 {
                        self.music.sp.load_queue();
                    }
                    if k == 2 {
                        self.music.sp.load_playlists();
                    }
                }
                if k == 2 && src == "youtube" && self.music.my_lists.is_empty() && !b.is_empty() && !self.music.searching {
                    self.music.fetch_my_lists(&b);
                }
            }
        }
        let mut y = r.top() + 140.0;
        if self.music.searching || (src == "spotify" && sp_searching) {
            let dots = ".".repeat(((t * 3.0) as usize % 3) + 1);
            p.text(Pos2::new(r.left(), y), Align2::LEFT_TOP, format!("buscando{dots}"), body(13.0), INK);
            ui.ctx().request_repaint();
            y += 22.0;
        } else if !self.music.msg.is_empty() {
            let g = p.layout(self.music.msg.clone(), body(12.0), Color32::from_rgb(0xb3, 0x12, 0x2e), r.width());
            let h = g.size().y;
            p.galley(Pos2::new(r.left(), y), g, INK);
            y += h + 8.0;
        }
        // cola: botón para vaciarla entera
        if self.music.tab == 1 && !self.music.queue.is_empty() && src != "spotify" {
            let cb = Rect::from_min_size(Pos2::new(r.right() - 150.0, y), Vec2::new(150.0, 28.0));
            p.text(Pos2::new(r.left(), y + 14.0), Align2::LEFT_CENTER, if self.music.queue.len() == 1 { i18n::tr("1 tema").to_string() } else { tf!("{} temas", "{} tracks", self.music.queue.len()) }, body(13.0), INK);
            if skew_button(ui, cb, i18n::tr("✕ VACIAR COLA"), INK, WHITE, body(12.0), Id::new("m_clear")).clicked() {
                self.music.stop();
                self.music.queue.clear();
                self.music.idx = None;
                self.music.loading = None;
                self.toast(i18n::tr("Cola vacía"));
            }
            y += 38.0;
        }
        let list_r = Rect::from_min_max(Pos2::new(r.left(), y), Pos2::new(r.right(), r.bottom() - 40.0));
        match self.music.tab {
            0 | 1 => {
                let items: Vec<Track> = if self.music.tab == 0 { res_list.clone() } else { queue_list.clone() };
                if items.is_empty() {
                    let sp_on = self.music.sp.with(|s| s.connected);
                    let hint = if src == "spotify" && !sp_on {
                        i18n::tr("Spotify no está conectado: F3 › Música › SPOTIFY.")
                    } else if self.music.tab == 1 && src == "spotify" {
                        i18n::tr("Lo que sigue en tu Spotify aparece acá.")
                    } else if self.music.tab == 1 {
                        i18n::tr("La cola está vacía.")
                    } else if src == "local" {
                        i18n::tr("Buscá por tema, artista o álbum.")
                    } else {
                        i18n::tr("Buscá un tema, un artista o \"lofi para leer\".")
                    };
                    p.text(list_r.left_top(), Align2::LEFT_TOP, hint, body(13.0), INK);
                }
                let cur_id = self.music.current().map(|c| c.id.clone());
                let mut play: Option<usize> = None;
                let mut add: Option<Track> = None;
                let mut remove: Option<usize> = None;
                let tab = self.music.tab;
                ui.scope_builder(egui::UiBuilder::new().max_rect(list_r), |ui| {
                    egui::ScrollArea::vertical().id_salt(("m_list", tab)).show(ui, |ui| {
                        let (area, _) = ui.allocate_exact_size(Vec2::new(list_r.width() - 8.0, items.len() as f32 * 50.0), egui::Sense::hover());
                        let pp = ui.painter_at(ui.clip_rect());
                        for (k, it) in items.iter().enumerate() {
                            let rr = Rect::from_min_size(Pos2::new(area.left(), area.top() + k as f32 * 50.0), Vec2::new(area.width(), 46.0));
                            if !ui.clip_rect().intersects(rr) {
                                continue;
                            }
                            let resp = ui.interact(rr, Id::new(("m_row", tab, k)), egui::Sense::click());
                            let now = cur_id.as_deref() == Some(it.id.as_str());
                            let fill = if now { ORANGE } else if resp.hovered() { alpha(INK, 0.12) } else { Color32::TRANSPARENT };
                            pp.rect_filled(rr, 0.0, fill);
                            let th = Rect::from_min_size(rr.min + Vec2::new(4.0, 4.0), Vec2::new(54.0, 38.0));
                            match self.url_texture(&it.thumb) {
                                Some((id, size)) => image_quad(&pp, id, size, [th.left_top(), th.right_top(), th.right_bottom(), th.left_bottom()], th, WHITE),
                                None => {
                                    pp.rect_filled(th, 0.0, MENU2);
                                }
                            }
                            pp.rect_stroke(th, 0.0, Stroke::new(1.5, INK), egui::StrokeKind::Inside);
                            let tx = th.right() + 10.0;
                            let tw2 = rr.right() - tx - 44.0;
                            let short = |s: &str, n: usize| if s.chars().count() > n { s.chars().take(n - 1).collect::<String>() + "…" } else { s.to_string() };
                            let n = (tw2 / 7.4) as usize;
                            pp.text(Pos2::new(tx, rr.top() + 14.0), Align2::LEFT_CENTER, short(&it.title, n.max(8)), body(13.0), INK);
                            pp.text(Pos2::new(tx, rr.top() + 32.0), Align2::LEFT_CENTER, short(&it.channel, n.max(8)), body(11.0), alpha(INK, 0.7));
                            if it.secs > 0 {
                                pp.text(Pos2::new(rr.right() - 6.0, rr.top() + 14.0), Align2::RIGHT_CENTER, fmt_secs(it.secs as f32), body(11.0), INK);
                            }
                            // botón chico: + a la cola / ✕ sacar
                            let sb = Rect::from_min_size(Pos2::new(rr.right() - 30.0, rr.top() + 24.0), Vec2::new(24.0, 18.0));
                            let sresp = ui.interact(sb, Id::new(("m_side", tab, k)), egui::Sense::click());
                            if resp.hovered() || sresp.hovered() {
                                pp.rect_filled(sb, 0.0, INK);
                                pp.text(sb.center(), Align2::CENTER_CENTER, if tab == 0 { "+" } else { "✕" }, body(12.0), WHITE);
                            }
                            if sresp.clicked() {
                                if tab == 0 {
                                    add = Some(it.clone());
                                } else {
                                    remove = Some(k);
                                }
                            } else if resp.clicked() {
                                play = Some(k);
                            }
                        }
                    });
                });
                if let Some(it) = add {
                    self.toast(tf!("+ cola: {}", "+ queue: {}", it.title));
                    if src == "spotify" {
                        self.music.sp.add_to_queue(&it.id);
                    } else {
                        self.music.queue.push(it);
                    }
                }
                let remove = if src == "spotify" { None } else { remove };
                if let (Some(k), "spotify") = (play, src) {
                    // Spotify: suena desde ahí con los demás de la lista detrás
                    self.music.use_remote();
                    self.music.sp.play_tracks(items.iter().map(|t| t.id.clone()).collect(), k);
                    if tab == 0 {
                        self.music.tab = 1;
                    }
                    self.music.sp.load_queue();
                }
                let play = if src == "spotify" { None } else { play };
                if let Some(k) = remove {
                    self.music.queue.remove(k);
                    match self.music.idx {
                        Some(i) if i == k => {
                            self.music.stop();
                            self.music.idx = None;
                        }
                        Some(i) if i > k => self.music.idx = Some(i - 1),
                        _ => {}
                    }
                }
                if let Some(k) = play {
                    if tab == 0 {
                        let list = self.music.results.clone();
                        self.music.play_from(list, k, &b);
                    } else {
                        self.music.resume_at = None;
                        self.music.play_index(k, &b);
                    }
                }
            }
            _ if src == "local" => self.local_lists_tab(ui, p, list_r, &b),
            _ if src == "spotify" => self.spotify_lists_tab(ui, p, list_r),
            _ => self.playlists_tab(ui, p, list_r, &b),
        }
        // volumen
        let vy = r.bottom() - 24.0;
        text(p, Pos2::new(r.left(), vy), Align2::LEFT_CENTER, "VOL", dela(13.0), INK);
        let vol = self.store.music_volume;
        for k in 0..10 {
            let br = Rect::from_min_size(Pos2::new(r.left() + 46.0 + k as f32 * 20.0, vy - 10.0), Vec2::new(16.0, 20.0));
            let resp = ui.interact(br, Id::new(("m_vol", k)), egui::Sense::click());
            // 10 escalones de 20%: hasta 200% (más de 100% sube el volumen por encima del original)
            let lit = (k as f32) < (vol * 5.0).round();
            skew_box(p, br, 5.0, if lit { ORANGE } else if resp.hovered() { WHITE } else { alpha(WHITE, 0.6) }, Stroke::new(2.0, INK));
            if resp.clicked() {
                self.store.music_volume = (k + 1) as f32 / 5.0;
                self.music.set_volume(self.store.music_volume);
                self.mark_dirty();
            }
        }
        let (pos, dur) = self.music.position();
        if dur > 0.0 {
            p.text(Pos2::new(r.right(), vy), Align2::RIGHT_CENTER, format!("{} / {}", fmt_secs(pos), fmt_secs(dur)), body(12.0), INK);
        }
    }

    /// "youtube", "local" o "spotify" (lo que eligió arriba del panel de música).
    pub fn music_src(&self) -> &'static str {
        match self.store.music_src.as_str() {
            "local" => "local",
            "spotify" => "spotify",
            _ => "youtube",
        }
    }

    /// Tus playlists de Spotify (suenan en tu app de Spotify; Panel las maneja).
    fn spotify_lists_tab(&mut self, ui: &mut egui::Ui, p: &egui::Painter, r: Rect) {
        let (on, lists, device) = self.music.sp.with(|s| (s.connected, s.playlists.clone(), s.device.clone()));
        let mut y = r.top();
        if !on {
            let g = p.layout(i18n::tr("Spotify no está conectado. Se configura una sola vez en F3 › Música › SPOTIFY (hace falta Premium).").to_string(), body(13.0), INK, r.width());
            let h = g.size().y;
            p.galley(Pos2::new(r.left(), y), g, INK);
            y += h + 12.0;
            let bb = Rect::from_min_size(Pos2::new(r.left(), y), Vec2::new(r.width().min(220.0), 34.0));
            if skew_button(ui, bb, i18n::tr("CONFIGURAR SPOTIFY"), ORANGE, INK, body(13.0), Id::new("m_sp_cfg")).clicked() {
                self.music_set_tab = 2;
                self.open_settings_tab(3);
            }
            return;
        }
        let dev = if device.is_empty() { i18n::tr("Abrí Spotify en la compu o el celular: Panel lo maneja desde acá.").to_string() } else { tf!("Suena en: {device}", "Playing on: {device}") };
        p.text(Pos2::new(r.left(), y), Align2::LEFT_TOP, dev, body(12.0), INK);
        y += 22.0;
        let rb = Rect::from_min_size(Pos2::new(r.left(), y), Vec2::new(r.width(), 30.0));
        if skew_button(ui, rb, i18n::tr("↻ TRAER MIS PLAYLISTS DE SPOTIFY"), WHITE, INK, body(12.0), Id::new("m_sp_mine")).clicked() {
            self.music.sp.load_playlists();
        }
        y += 42.0;
        let mut play: Option<String> = None;
        let lr = Rect::from_min_max(Pos2::new(r.left(), y), r.max);
        ui.scope_builder(egui::UiBuilder::new().max_rect(lr), |ui| {
            egui::ScrollArea::vertical().id_salt("m_sp").show(ui, |ui| {
                let (area, _) = ui.allocate_exact_size(Vec2::new(lr.width() - 8.0, lists.len() as f32 * 36.0), egui::Sense::hover());
                let pp = ui.painter_at(ui.clip_rect());
                for (k, l) in lists.iter().enumerate() {
                    let rr = Rect::from_min_size(Pos2::new(area.left(), area.top() + k as f32 * 36.0), Vec2::new(area.width(), 32.0));
                    let resp = ui.interact(rr, Id::new(("m_spl", k)), egui::Sense::click());
                    pp.rect_filled(rr, 0.0, if resp.hovered() { INK } else { Color32::TRANSPARENT });
                    pp.rect_filled(Rect::from_min_size(rr.min, Vec2::new(5.0, rr.height())), 0.0, Color32::from_rgb(0x1e, 0xd7, 0x60));
                    let fg = if resp.hovered() { WHITE } else { INK };
                    let name: String = if l.name.chars().count() > 40 { format!("{}…", l.name.chars().take(39).collect::<String>()) } else { l.name.clone() };
                    pp.text(rr.left_center() + Vec2::new(14.0, 0.0), Align2::LEFT_CENTER, format!("▶ {name}"), body(13.0), fg);
                    if resp.clicked() {
                        play = Some(l.url.clone());
                    }
                }
            });
        });
        if let Some(uri) = play {
            self.music.use_remote();
            self.music.sp.play_list(&uri);
            self.music.tab = 1;
            self.music.sp.load_queue();
        }
    }

    /// Tus álbumes y carpetas de música.
    fn local_lists_tab(&mut self, ui: &mut egui::Ui, p: &egui::Painter, r: Rect, b: &str) {
        let mut y = r.top();
        if let Some(n) = self.music.local_scan {
            p.text(Pos2::new(r.left(), y), Align2::LEFT_TOP, tf!("leyendo tu música… {n}", "reading your music… {n}"), body(12.0), INK);
            ui.ctx().request_repaint();
            y += 22.0;
        }
        if self.store.music_local_dirs.is_empty() {
            let g = p.layout(i18n::tr("Todavía no elegiste carpetas de música.\nTocá ELEGIR CARPETA y elegí dónde tenés tus mp3 (sirven también flac, m4a, ogg y wav).").to_string(), body(13.0), INK, r.width());
            let h = g.size().y;
            p.galley(Pos2::new(r.left(), y), g, INK);
            y += h + 12.0;
            let bb = Rect::from_min_size(Pos2::new(r.left(), y), Vec2::new(r.width().min(220.0), 34.0));
            if skew_button(ui, bb, i18n::tr("ELEGIR CARPETA"), ORANGE, INK, body(13.0), Id::new("m_loc_add")).clicked() {
                self.add_music_dir();
            }
            return;
        }
        let rows = crate::music_local::lists(&self.music.local);
        if rows.is_empty() && self.music.local_scan.is_none() {
            p.text(Pos2::new(r.left(), y), Align2::LEFT_TOP, i18n::tr("No encontré música en tus carpetas (F3 › Música)."), body(13.0), INK);
            return;
        }
        let mut play: Option<(String, String)> = None;
        let lr = Rect::from_min_max(Pos2::new(r.left(), y), r.max);
        ui.scope_builder(egui::UiBuilder::new().max_rect(lr), |ui| {
            egui::ScrollArea::vertical().id_salt("m_loc").show(ui, |ui| {
                let (area, _) = ui.allocate_exact_size(Vec2::new(lr.width() - 8.0, rows.len() as f32 * 36.0), egui::Sense::hover());
                let pp = ui.painter_at(ui.clip_rect());
                for (k, l) in rows.iter().enumerate() {
                    let rr = Rect::from_min_size(Pos2::new(area.left(), area.top() + k as f32 * 36.0), Vec2::new(area.width(), 32.0));
                    let resp = ui.interact(rr, Id::new(("m_loc", k)), egui::Sense::click());
                    pp.rect_filled(rr, 0.0, if resp.hovered() { INK } else { Color32::TRANSPARENT });
                    pp.rect_filled(Rect::from_min_size(rr.min, Vec2::new(5.0, rr.height())), 0.0, if k == 0 { ORANGE } else if l.url.starts_with("local:dir:") { YELLOW } else { INK });
                    let fg = if resp.hovered() { WHITE } else { INK };
                    let g = pp.layout_no_wrap(format!("▶ {}", l.name), body(13.0), fg);
                    let name = if g.size().x > rr.width() - 20.0 { format!("▶ {}…", l.name.chars().take(((rr.width() - 30.0) / 7.2) as usize).collect::<String>()) } else { format!("▶ {}", l.name) };
                    pp.text(rr.left_center() + Vec2::new(14.0, 0.0), Align2::LEFT_CENTER, name, body(13.0), fg);
                    if resp.clicked() {
                        play = Some((l.name.clone(), l.url.clone()));
                    }
                }
            });
        });
        if let Some((n, u)) = play {
            self.music.load_list(&n, &u, b);
        }
    }

    pub fn add_music_dir(&mut self) {
        if let Some(d) = rfd::FileDialog::new().set_title(i18n::tr("Carpeta con tu música")).pick_folder() {
            if !self.store.music_local_dirs.contains(&d) {
                self.store.music_local_dirs.push(d);
                self.save_now();
            }
            let dirs = self.store.music_local_dirs.clone();
            self.music.scan_local(dirs);
        }
    }

    fn playlists_tab(&mut self, ui: &mut egui::Ui, p: &egui::Painter, r: Rect, b: &str) {
        let mut y = r.top();
        // pegar link
        let lb = Rect::from_min_size(Pos2::new(r.left(), y), Vec2::new(r.width() - 104.0, 34.0));
        skew_box(p, lb, 6.0, WHITE, Stroke::new(2.0, INK));
        let te = egui::TextEdit::singleline(&mut self.music.link).hint_text(i18n::tr("pegá el link de una playlist")).frame(egui::Frame::NONE).font(body(13.0)).text_color(INK).id(Id::new("m_link"));
        ui.put(lb.shrink2(Vec2::new(12.0, 7.0)), te);
        let gb = Rect::from_min_size(Pos2::new(r.right() - 96.0, y), Vec2::new(96.0, 34.0));
        if skew_button(ui, gb, i18n::tr("GUARDAR"), ORANGE, INK, body(12.0), Id::new("m_save")).clicked() {
            let url = self.music.link.trim().to_string();
            if url.contains("list=") || url.contains("playlist") || url.contains("browse/") {
                let n = self.store.saved_lists.len() + 1;
                self.store.saved_lists.push(crate::music::SavedList { name: format!("Playlist {n}"), url });
                self.music.link.clear();
                self.mark_dirty();
            } else {
                self.music.msg = i18n::tr("Ese link no parece una playlist (tiene que tener “list=”)").into();
            }
        }
        y += 48.0;
        let mut rows: Vec<(String, String, bool)> = self.store.saved_lists.iter().map(|l| (l.name.clone(), l.url.clone(), true)).collect();
        rows.extend(self.music.my_lists.iter().filter(|l| !self.store.saved_lists.iter().any(|s| s.url == l.url)).map(|l| (l.name.clone(), l.url.clone(), false)));
        if b.is_empty() {
            let g = p.layout(i18n::tr("Para ver TUS playlists de YouTube, elegí en F3 › Música desde qué navegador tomar la sesión.").to_string(), body(12.0), INK, r.width());
            let h = g.size().y;
            p.galley(Pos2::new(r.left(), y), g, INK);
            y += h + 10.0;
        } else {
            let rb = Rect::from_min_size(Pos2::new(r.left(), y), Vec2::new(r.width(), 30.0));
            if skew_button(ui, rb, i18n::tr("↻ TRAER MIS PLAYLISTS DE YOUTUBE"), WHITE, INK, body(12.0), Id::new("m_mine")).clicked() {
                self.music.fetch_my_lists(b);
            }
            y += 42.0;
        }
        let mut play: Option<(String, String)> = None;
        let mut del: Option<String> = None;
        let mut keep: Option<(String, String)> = None;
        let mut off_toggle: Option<String> = None;
        let lr = Rect::from_min_max(Pos2::new(r.left(), y), r.max);
        ui.scope_builder(egui::UiBuilder::new().max_rect(lr), |ui| {
            egui::ScrollArea::vertical().id_salt("m_lists").show(ui, |ui| {
                let (area, _) = ui.allocate_exact_size(Vec2::new(lr.width() - 8.0, rows.len() as f32 * 36.0), egui::Sense::hover());
                let pp = ui.painter_at(ui.clip_rect());
                for (k, (name, url, saved)) in rows.iter().enumerate() {
                    let rr = Rect::from_min_size(Pos2::new(area.left(), area.top() + k as f32 * 36.0), Vec2::new(area.width(), 32.0));
                    let resp = ui.interact(rr, Id::new(("m_pl", k)), egui::Sense::click());
                    pp.rect_filled(rr, 0.0, if resp.hovered() { INK } else { Color32::TRANSPARENT });
                    pp.rect_filled(Rect::from_min_size(rr.min, Vec2::new(5.0, rr.height())), 0.0, if *saved { ORANGE } else { YELLOW });
                    let fg = if resp.hovered() { WHITE } else { INK };
                    pp.text(rr.left_center() + Vec2::new(14.0, 0.0), Align2::LEFT_CENTER, format!("▶ {name}"), body(13.0), fg);
                    // ↓ tener esta playlist sin internet (lo nuevo que le agregues se baja solo)
                    let on = self.store.offline_lists.contains(url);
                    let ob = Rect::from_min_size(Pos2::new(rr.right() - 62.0, rr.top() + 5.0), Vec2::new(26.0, 22.0));
                    let oresp = ui.interact(ob, Id::new(("m_pl_off", k)), egui::Sense::click());
                    pp.rect_filled(ob, 0.0, if on { ORANGE } else if oresp.hovered() { WHITE } else { Color32::TRANSPARENT });
                    pp.rect_stroke(ob, 0.0, Stroke::new(2.0, if on || oresp.hovered() { INK } else { fg }), egui::StrokeKind::Inside);
                    let ac = if on || oresp.hovered() { INK } else { fg };
                    pp.line_segment([ob.center() - Vec2::new(0.0, 6.0), ob.center() + Vec2::new(0.0, 3.0)], Stroke::new(2.2, ac));
                    pp.add(egui::Shape::convex_polygon(vec![ob.center() + Vec2::new(-5.0, 1.0), ob.center() + Vec2::new(5.0, 1.0), ob.center() + Vec2::new(0.0, 6.0)], ac, Stroke::NONE));
                    if oresp.hovered() {
                        pp.text(ob.left_center() - Vec2::new(6.0, 0.0), Align2::RIGHT_CENTER, if on { i18n::tr("se baja · clic para dejar") } else { i18n::tr("tener sin internet") }, body(11.0), fg);
                    }
                    if oresp.clicked() {
                        off_toggle = Some(url.clone());
                    }
                    let sb = Rect::from_min_size(Pos2::new(rr.right() - 28.0, rr.top() + 6.0), Vec2::new(22.0, 20.0));
                    let sresp = ui.interact(sb, Id::new(("m_pl_x", k)), egui::Sense::click());
                    pp.text(sb.center(), Align2::CENTER_CENTER, if *saved { "✕" } else { "☆" }, body(12.0), fg);
                    if sresp.clicked() {
                        if *saved {
                            del = Some(url.clone());
                        } else {
                            keep = Some((name.clone(), url.clone()));
                        }
                    } else if resp.clicked() && !oresp.clicked() {
                        play = Some((name.clone(), url.clone()));
                    }
                }
            });
        });
        if let Some(u) = off_toggle {
            if let Some(i) = self.store.offline_lists.iter().position(|x| *x == u) {
                self.store.offline_lists.remove(i);
                self.toast(i18n::tr("Playlist: ya no se guarda sin internet"));
            } else {
                self.store.offline_lists.push(u.clone());
                // la guardamos también en tus playlists, así no se pierde
                if !self.store.saved_lists.iter().any(|l| l.url == u) {
                    if let Some(l) = self.music.my_lists.iter().find(|l| l.url == u) {
                        self.store.saved_lists.push(l.clone());
                    }
                }
                self.toast(i18n::tr("Playlist: se va a bajar a G:\\Musica"));
            }
            self.offline_sent = -100.0;
            self.mark_dirty();
        }
        if let Some(u) = del {
            self.store.offline_lists.retain(|l| *l != u);
            self.store.saved_lists.retain(|l| l.url != u);
            self.mark_dirty();
        }
        if let Some((n, u)) = keep {
            self.store.saved_lists.push(crate::music::SavedList { name: n, url: u });
            self.mark_dirty();
        }
        if let Some((n, u)) = play {
            self.music.load_list(&n, &u, b);
        }
    }
}

/// Triángulo de los íconos del reproductor (dir 1 = a la derecha, -1 = a la izquierda).
fn tri(p: &egui::Painter, c: Pos2, dir: f32, s: f32) {
    let pts = vec![Pos2::new(c.x - dir * s * 0.6, c.y - s), Pos2::new(c.x + dir * s * 0.7, c.y), Pos2::new(c.x - dir * s * 0.6, c.y + s)];
    p.add(egui::Shape::convex_polygon(pts, INK, Stroke::NONE));
}
