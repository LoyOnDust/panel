//! F3 · Ajustes (con vista previa del bloqueo) y el bloqueo de pantalla.
use crate::i18n::{self, tf};
use crate::loader::Job;
use crate::theme::*;
use crate::App;
use eframe::egui::{self, Align2, Color32, Id, Pos2, Rect, Shape, Stroke, TextureId, Vec2};

const TABS: [&str; 8] = ["BLOQUEO", "LECTOR", "CUENTAS", "MÚSICA", "BIBLIOTECA", "FUENTES", "ATAJOS", "DISPOSITIVOS"];

impl App {
    /// Imágenes para el bloqueo: portadas de tu biblioteca + las de tu carpeta (si elegiste una).
    fn lock_pool(&mut self) -> Vec<(TextureId, Vec2, String)> {
        let mut v: Vec<(TextureId, Vec2, String)> = self
            .covers
            .iter()
            .enumerate()
            .filter_map(|(i, c)| c.as_ref().map(|c| (c.tex.id(), c.tex.size_vec2(), self.series[i].title.clone())))
            .collect();
        let files = self.lock_files.clone();
        for f in files {
            if let Some((id, size)) = self.url_texture(&format!("file:{f}")) {
                v.push((id, size, String::new()));
            }
        }
        v
    }

    pub fn scan_lock_dir(&mut self) {
        self.lock_files.clear();
        if let Some(d) = &self.store.lock_images_dir {
            if let Ok(rd) = std::fs::read_dir(d) {
                for e in rd.flatten() {
                    let n = e.file_name().to_string_lossy().to_string();
                    if crate::library::is_image_name(&n) {
                        self.lock_files.push(e.path().to_string_lossy().to_string());
                    }
                }
            }
        }
        self.lock_files.sort();
        self.lock_files.truncate(60);
    }

    /// Portadas que van apareciendo con la entrada del opening.
    fn draw_lock_covers(&mut self, p: &egui::Painter, r: Rect, t: f64, scale: f32) {
        let pool = self.lock_pool();
        if pool.is_empty() {
            text(p, r.center(), Align2::CENTER_CENTER, i18n::tr("todavía no hay portadas"), dela(26.0 * scale), alpha(INK, 0.5));
            return;
        }
        let every = self.store.lock_every.max(1.0) as f64;
        let n = pool.len();
        let slots = n.min(8);
        let period = every * slots as f64;
        let cycle = (t / period).floor() as usize;
        for k in 0..slots {
            let local = (t - k as f64 * every).rem_euclid(period);
            let life = (every * 4.0).min(period * 0.9);
            if local > life {
                continue;
            }
            let item = (cycle * slots + k) % n;
            let (id, size, title) = &pool[(item + k * 3) % n];
            let seed = ((cycle * 31 + k * 17) % 97) as f32 / 97.0;
            let seed2 = ((cycle * 13 + k * 29) % 89) as f32 / 89.0;
            let w = (180.0 + seed * 140.0) * scale;
            let h = w * 1.45;
            let x = r.left() + seed2 * (r.width() - w).max(1.0);
            let y = r.top() + ((seed * 7.3).fract()) * (r.height() - h * 0.8).max(1.0) - 20.0 * scale;
            let a = local as f32;
            let life = life as f32;
            let appear = ease_out_back((a / 0.5).min(1.0));
            let op = if a < 0.15 { a / 0.15 } else if a > life - 0.6 { ((life - a) / 0.6).max(0.0) } else { 1.0 };
            let s = 1.3 - 0.3 * appear + 0.04 * (a / life);
            let c = Pos2::new(x + w / 2.0, y + h / 2.0);
            let rr = Rect::from_center_size(c, Vec2::new(w * s, h * s));
            let pts = skew_points(rr, 28.0 * scale);
            p.add(Shape::convex_polygon(pts.iter().map(|q| *q + Vec2::splat(10.0 * scale)).collect(), alpha(INK, op), Stroke::NONE));
            image_quad(p, *id, *size, [pts[0], pts[1], pts[2], pts[3]], rr, alpha(WHITE, op));
            p.add(Shape::closed_line(pts, Stroke::new(4.0 * scale, alpha(INK, op))));
            if !title.is_empty() {
                let tr = Rect::from_min_max(Pos2::new(rr.left() - 6.0, rr.bottom() - 34.0 * scale), Pos2::new(rr.right() - 10.0, rr.bottom() - 8.0 * scale));
                p.rect_filled(tr, 0.0, alpha(INK, 0.75 * op));
                p.text(tr.left_center() + Vec2::new(8.0, 0.0), Align2::LEFT_CENTER, title, dela(16.0 * scale), alpha(WHITE, op));
            }
        }
    }

    pub fn lock_ui(&mut self, ui: &mut egui::Ui) {
        let t = self.time();
        let r = ui.max_rect();
        let p = ui.painter_at(r);
        p.rect_filled(r, 0.0, Color32::from_rgb(0xec, 0xec, 0xec));
        animated_bg(&p, r, t as f32, MENU);
        self.draw_lock_covers(&p, r, t, 1.0);
        p.rect_filled(r, 0.0, alpha(Color32::from_rgb(0xec, 0xec, 0xec), self.store.lock_dim));
        let now = chrono::Local::now();
        text(&p, r.right_bottom() - Vec2::new(44.0, 60.0), Align2::RIGHT_BOTTOM, &now.format("%H:%M").to_string(), dela(58.0), INK);
        text(&p, r.right_bottom() - Vec2::new(44.0, 34.0), Align2::RIGHT_BOTTOM, i18n::tr("mové el mouse para volver"), body(14.0), INK);
    }

    pub fn settings_ui(&mut self, ui: &mut egui::Ui, a: f32) {
        let t = self.time();
        let full = ui.max_rect();
        let p = ui.painter_at(full);
        p.rect_filled(full, 0.0, alpha(BG, a));
        let side_w = 470.0;
        let left = Rect::from_min_max(full.min, Pos2::new(full.right() - side_w, full.bottom()));
        let side = Rect::from_min_max(Pos2::new(left.right() + (1.0 - a) * side_w, full.top()), Pos2::new(full.right() + (1.0 - a) * side_w, full.bottom()));
        animated_bg(&ui.painter_at(left), left, t as f32, ORANGE);
        // título
        let tr = Rect::from_min_size(left.min + Vec2::new(40.0, 36.0), Vec2::new(330.0, 64.0));
        skew_box(&p, tr, 20.0, INK, Stroke::NONE);
        text(&p, tr.center(), Align2::CENTER_CENTER, i18n::tr("F3 · AJUSTES"), dela(38.0), WHITE);
        // primeros pasos (si viniste desde ahí, el botón te devuelve)
        let gl = if self.guide_back { i18n::tr("← VOLVER A PRIMEROS PASOS") } else { i18n::tr("? PRIMEROS PASOS") };
        let gb = Rect::from_min_size(Pos2::new(tr.right() + 24.0, tr.center().y - 20.0), Vec2::new(gl.chars().count() as f32 * 9.0 + 40.0, 40.0));
        if gb.right() < left.right() - 20.0 && skew_button(ui, gb, gl, if self.guide_back { ORANGE } else { WHITE }, INK, body(14.0), Id::new("to_guide")).clicked() {
            self.guide_back = false;
            self.open_guide();
            return;
        }
        // actualizar (solo si salió una versión más nueva)
        if let Some(r) = self.update_available() {
            let busy = self.upd.lock().map(|u| u.busy).unwrap_or(false);
            let lab = if busy {
                let k = self.upd_progress.load(std::sync::atomic::Ordering::Relaxed) as f32 / 10.0;
                tf!("BAJANDO {} · {:.0}%", "DOWNLOADING {} · {:.0}%", r.tag, k)
            } else {
                tf!("⤓ ACTUALIZAR A {}", "⤓ UPDATE TO {}", r.tag)
            };
            let x = if gb.right() < left.right() - 20.0 { gb.right() + 16.0 } else { tr.right() + 24.0 };
            let ub = Rect::from_min_size(Pos2::new(x, tr.center().y - 20.0), Vec2::new(lab.chars().count() as f32 * 9.0 + 40.0, 40.0));
            if ub.right() < left.right() - 20.0 && skew_button(ui, ub, &lab, ORANGE, INK, body(14.0), Id::new("upd_go")).clicked() && !busy {
                self.start_update();
            }
            if busy {
                ui.ctx().request_repaint();
            }
        }
        // vista previa del bloqueo
        let prev = Rect::from_min_max(left.min + Vec2::new(40.0, 124.0), left.max - Vec2::new(40.0, 40.0));
        p.rect_filled(prev.translate(Vec2::splat(12.0)), 0.0, INK);
        p.rect_filled(prev, 0.0, Color32::from_rgb(0xec, 0xec, 0xec));
        let pp = ui.painter_at(prev);
        animated_bg(&pp, prev, t as f32, MENU);
        self.draw_lock_covers(&pp, prev, t, 0.7);
        pp.rect_filled(prev, 0.0, alpha(Color32::from_rgb(0xec, 0xec, 0xec), self.store.lock_dim));
        pp.text(prev.right_bottom() - Vec2::new(24.0, 20.0), Align2::RIGHT_BOTTOM, chrono::Local::now().format("%H:%M").to_string(), dela(40.0), INK);
        let badge = Rect::from_min_size(prev.min + Vec2::new(18.0, 14.0), Vec2::new(340.0, 26.0));
        skew_box(&pp, badge, 10.0, ORANGE, Stroke::NONE);
        let bl = if self.store.lock_enabled { tf!("BLOQUEO · se activa a los {} min sin uso", "LOCK · turns on after {} min idle", self.store.lock_minutes) } else { i18n::tr("BLOQUEO · apagado").into() };
        pp.text(badge.center(), Align2::CENTER_CENTER, bl, body(12.0), INK);
        p.rect_stroke(prev, 0.0, Stroke::new(4.0, INK), egui::StrokeKind::Outside);

        // panel derecho (Ajustes 3 · franja): blanco, el nombre de la sección en una franja diagonal,
        // las secciones como íconos grandes y los ajustes debajo
        p.rect_filled(side, 0.0, WHITE);
        p.rect_filled(Rect::from_min_size(side.min, Vec2::new(5.0, side.height())), 0.0, INK);
        let sp = ui.painter_at(side);
        let ang: f32 = -6.0f32.to_radians();
        let (u, v) = (Vec2::new(ang.cos(), ang.sin()), Vec2::new(-ang.sin(), ang.cos()));
        let compact = side.height() < 820.0;
        let c0 = side.left_top() + Vec2::new(side.width() * 0.5, if compact { 48.0 } else { 78.0 });
        let band = |dy: f32| -> Vec<Pos2> {
            let (hw, hh) = (side.width() * 0.75, if compact { 32.0 } else { 46.0 });
            vec![c0 - u * hw - v * hh + Vec2::new(0.0, dy), c0 + u * hw - v * hh + Vec2::new(0.0, dy), c0 + u * hw + v * hh + Vec2::new(0.0, dy), c0 - u * hw + v * hh + Vec2::new(0.0, dy)]
        };
        sp.add(Shape::convex_polygon(band(8.0), ORANGE, Stroke::NONE));
        sp.add(Shape::convex_polygon(band(0.0), INK, Stroke::NONE));
        let title = i18n::tr(TABS[self.settings_tab]);
        let g = sp.layout_no_wrap(title.to_string(), dela(if compact { 26.0 } else { 34.0 }), WHITE);
        let tl = c0 - u * (side.width() * 0.5 - 34.0) - v * (g.size().y / 2.0);
        sp.add(egui::epaint::TextShape::new(tl, g, WHITE).with_angle(ang));
        let inner = Rect::from_min_max(side.min + Vec2::new(30.0, 28.0), side.max - Vec2::new(26.0, 20.0));
        let mut y = side.top() + if compact { 98.0 } else { 150.0 };
        let tsz: f32 = (if compact { 44.0f32 } else { 52.0 }).min((inner.width() - (TABS.len() as f32 - 1.0) * 10.0) / TABS.len() as f32);
        let icons = ["lock", "book", "user", "music", "shelf", "globe", "key", "phone"];
        for (k, name) in TABS.iter().map(|n| i18n::tr(n)).enumerate() {
            let r = Rect::from_min_size(Pos2::new(inner.left() + k as f32 * (tsz + 10.0), y), Vec2::splat(tsz));
            let on = self.settings_tab == k;
            let resp = ui.interact(r, Id::new(("stab", k)), egui::Sense::click());
            skew_box(&p, r.translate(Vec2::splat(3.0)), 8.0, INK, Stroke::NONE);
            let r = r.translate(Vec2::splat(3.0 * sink(ui, &resp)));
            let fill = glide_color(ui.ctx(), Id::new(("stab_c", k)), if on { ORANGE } else if resp.hovered() { BG } else { WHITE });
            skew_box(&p, r, 8.0, fill, Stroke::new(3.0, INK));
            crate::ui_reader::draw_icon(&p, r.center(), icons[k]);
            // DISPOSITIVOS: puntito verde si ya está conectado (GitHub o el celu por wifi)
            if k == 7 && (self.store.sync.connected() || self.store.sync.peer.is_some()) {
                online_dot(&p, r.right_top() + Vec2::new(-6.0, 6.0), 5.5);
            }
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                let tip = Rect::from_min_size(Pos2::new(r.left(), r.bottom() + 8.0), Vec2::new(name.chars().count() as f32 * 9.0 + 16.0, 20.0));
                p.rect_filled(tip, 0.0, INK);
                p.text(tip.center(), Align2::CENTER_CENTER, name, body(11.0), WHITE);
            }
            if resp.clicked() {
                self.settings_tab = k;
            }
        }
        y += tsz + if compact { 22.0 } else { 32.0 };
        let row = |y: f32| Rect::from_min_size(Pos2::new(inner.left(), y), Vec2::new(inner.width(), 36.0));
        // al cambiar de sección, lo de adentro entra subiendo un poco
        let memo = Id::new("stab_at");
        let (last, at): (usize, f64) = ui.data(|d| d.get_temp(memo)).unwrap_or((self.settings_tab, -10.0));
        let at = if last == self.settings_tab { at } else { t };
        ui.data_mut(|d| d.insert_temp(memo, (self.settings_tab, at)));
        let k = ease_out(((t - at) / 0.25) as f32);
        let mut p = p;
        if k < 1.0 {
            p.multiply_opacity(k);
            ui.multiply_opacity(k);
            y += 22.0 * (1.0 - k);
        }
        match self.settings_tab {
            0 => {
                if self.toggle_row(ui, &p, row(y), i18n::tr("Bloqueo activado"), self.store.lock_enabled, "lk_on") {
                    self.store.lock_enabled = !self.store.lock_enabled;
                    self.mark_dirty();
                }
                y += 50.0;
                p.text(row(y).left_center(), Align2::LEFT_CENTER, i18n::tr("Activar después de"), body(16.0), INK);
                let minus = Rect::from_min_size(Pos2::new(inner.right() - 170.0, y), Vec2::splat(34.0));
                let plus = Rect::from_min_size(Pos2::new(inner.right() - 34.0, y), Vec2::splat(34.0));
                if skew_button(ui, minus, "−", WHITE, INK, dela(18.0), Id::new("lk_m")).clicked() {
                    self.store.lock_minutes = self.store.lock_minutes.saturating_sub(1).max(1);
                    self.mark_dirty();
                }
                if skew_button(ui, plus, "+", WHITE, INK, dela(18.0), Id::new("lk_p")).clicked() {
                    self.store.lock_minutes = (self.store.lock_minutes + 1).min(120);
                    self.mark_dirty();
                }
                p.text(Pos2::new(inner.right() - 85.0, y + 17.0), Align2::CENTER_CENTER, format!("{} min", self.store.lock_minutes), dela(20.0), INK);
                y += 56.0;
                p.text(row(y).left_center(), Align2::LEFT_CENTER, tf!("Atenuado · {}%", "Dimmed · {}%", (self.store.lock_dim * 100.0).round()), body(16.0), INK);
                y += 26.0;
                let srect = Rect::from_min_size(Pos2::new(inner.left(), y), Vec2::new(inner.width(), 24.0));
                let dim = &mut self.store.lock_dim;
                let sl = ui
                    .scope_builder(egui::UiBuilder::new().max_rect(srect), |ui| {
                        ui.spacing_mut().slider_width = srect.width() - 10.0;
                        ui.add(egui::Slider::new(dim, 0.0..=0.8).show_value(false))
                    })
                    .inner;
                if sl.changed() {
                    self.mark_dirty();
                }
                y += 46.0;
                p.text(row(y).left_center(), Align2::LEFT_CENTER, i18n::tr("Cambiar cada"), body(16.0), INK);
                for (k, v) in [3.0f32, 6.0, 12.0].iter().enumerate() {
                    let r = Rect::from_min_size(Pos2::new(inner.right() - 210.0 + k as f32 * 72.0, y), Vec2::new(62.0, 32.0));
                    let on = (self.store.lock_every - v).abs() < 0.1;
                    if skew_button(ui, r, &format!("{v} s"), if on { ORANGE } else { WHITE }, INK, body(13.0), Id::new(("lk_e", k))).clicked() {
                        self.store.lock_every = *v;
                        self.mark_dirty();
                    }
                }
                y += 56.0;
                p.text(row(y).left_top(), Align2::LEFT_TOP, i18n::tr("Qué mostrar: portadas de tu biblioteca"), body(16.0), INK);
                y += 26.0;
                let dir = self.store.lock_images_dir.as_ref().map(|d| tf!("+ tus imágenes: {}", "+ your images: {}", d.display())).unwrap_or_else(|| i18n::tr("+ una carpeta con tus imágenes (opcional)").into());
                p.text(row(y).left_top(), Align2::LEFT_TOP, dir, body(13.0), INK);
                y += 30.0;
                let b = Rect::from_min_size(Pos2::new(inner.left(), y), Vec2::new(200.0, 38.0));
                if skew_button(ui, b, i18n::tr("ELEGIR CARPETA"), ORANGE, INK, body(14.0), Id::new("lk_dir")).clicked() {
                    if let Some(d) = rfd::FileDialog::new().set_title(i18n::tr("Imágenes para el bloqueo")).pick_folder() {
                        self.store.lock_images_dir = Some(d);
                        self.scan_lock_dir();
                        self.save_now();
                    }
                }
                if self.store.lock_images_dir.is_some() {
                    let b2 = Rect::from_min_size(Pos2::new(inner.left() + 216.0, y), Vec2::new(120.0, 38.0));
                    if skew_button(ui, b2, i18n::tr("QUITAR"), WHITE, INK, body(14.0), Id::new("lk_dir_x")).clicked() {
                        self.store.lock_images_dir = None;
                        self.scan_lock_dir();
                        self.save_now();
                    }
                }
                y += 60.0;
                let b3 = Rect::from_min_size(Pos2::new(inner.left(), y), Vec2::new(220.0, 38.0));
                if skew_button(ui, b3, i18n::tr("PROBAR BLOQUEO"), INK, WHITE, body(14.0), Id::new("lk_try")).clicked() {
                    self.settings_open = false;
                    self.locked = true;
                    self.lock_time = t;
                }
            }
            1 => {
                // idioma de toda la interfaz
                p.text(row(y).left_center(), Align2::LEFT_CENTER, "Idioma · Language", body(16.0), INK);
                for (k, (code, name)) in i18n::LANGS.iter().enumerate() {
                    let on = self.store.lang == *code || (self.store.lang.is_empty() && k == 0);
                    let br = Rect::from_min_size(Pos2::new(inner.right() - 2.0 * 130.0 - 10.0 + k as f32 * 140.0, row(y).top() + 4.0), Vec2::new(130.0, 32.0));
                    if skew_button(ui, br, name, if on { ORANGE } else { WHITE }, INK, body(13.0), Id::new(("lang", k))).clicked() && !on {
                        self.store.lang = code.to_string();
                        i18n::set(code);
                        self.mark_dirty();
                    }
                }
                y += 52.0;
                if self.toggle_row(ui, &p, row(y), i18n::tr("Doble página por defecto"), self.store.double_page, "rd_dbl") {
                    self.store.double_page = !self.store.double_page;
                    self.mark_dirty();
                }
                y += 48.0;
                if self.toggle_row(ui, &p, row(y), i18n::tr("Placa de título al abrir"), self.store.title_card, "rd_card") {
                    self.store.title_card = !self.store.title_card;
                    self.mark_dirty();
                }
                y += 48.0;
                if self.toggle_row(ui, &p, row(y), i18n::tr("Interfaz flotante (aparece al acercar el mouse)"), self.store.ui_float, "rd_float") {
                    self.store.ui_float = !self.store.ui_float;
                    self.mark_dirty();
                }
                y += 48.0;
                if self.toggle_row(ui, &p, row(y), i18n::tr("Esconderla sola al leer"), self.store.auto_hide, "rd_autohide") {
                    self.store.auto_hide = !self.store.auto_hide;
                    self.mark_dirty();
                }
                y += 48.0;
                // el texto arriba y los botones abajo, repartidos en todo el ancho (el panel puede ser angosto)
                p.text(row(y).left_center(), Align2::LEFT_CENTER, i18n::tr("Al pasar de página"), body(16.0), INK);
                y += 34.0;
                let nb = ANIM_NAMES.len() as f32;
                let bw = ((inner.width() - 10.0 * (nb - 1.0)) / nb).min(150.0);
                for (k, name) in ANIM_NAMES.iter().enumerate() {
                    let name = crate::i18n::tr(name);
                    let on = self.store.page_anim as usize == k;
                    let br = Rect::from_min_size(Pos2::new(inner.left() + k as f32 * (bw + 10.0), y), Vec2::new(bw, 34.0));
                    if skew_button(ui, br, name, if on { ORANGE } else { WHITE }, INK, body(13.0), Id::new(("rd_anim", k))).clicked() && !on {
                        self.store.page_anim = k as u8;
                        self.mark_dirty();
                    }
                }
                y += 52.0;
                p.text(row(y).left_center(), Align2::LEFT_CENTER, i18n::tr("Sentido: derecha → izquierda (manga)"), body(16.0), INK);
                y += 40.0;
                let g = p.layout(i18n::tr("F: esconder/mostrar toda la interfaz · A: lectura automática · Ctrl + rueda: zoom que sigue al mouse (doble clic vuelve) · Z: por partes · arrastrá la barrita de la izquierda para saltar").to_string(), body(13.0), INK, inner.width());
                p.galley(Pos2::new(inner.left(), y), g, INK);
            }
            2 => {
                let card = Rect::from_min_size(Pos2::new(inner.left(), y), Vec2::new(inner.width(), 196.0));
                p.rect_filled(card, 0.0, WHITE);
                p.rect_stroke(card, 0.0, Stroke::new(3.0, INK), egui::StrokeKind::Inside);
                p.text(card.left_top() + Vec2::new(16.0, 14.0), Align2::LEFT_TOP, "AniList", dela(22.0), INK);
                let logged = !self.store.anilist_token.is_empty();
                let st = if logged {
                    tf!("● conectado como {} · {} mangas en tu lista", "● connected as {} · {} manga on your list", self.store.anilist_user, self.store.anilist.len())
                } else if self.ani_busy {
                    i18n::tr("esperando que autorices en el navegador…").into()
                } else {
                    i18n::tr("sin conectar").into()
                };
                p.text(card.left_top() + Vec2::new(16.0, 52.0), Align2::LEFT_TOP, st, body(14.0), INK);
                p.text(card.left_top() + Vec2::new(16.0, 74.0), Align2::LEFT_TOP, i18n::tr("es la lista oficial: estado, nota, progreso y favoritos"), body(12.0), INK);
                let b = Rect::from_min_size(card.left_top() + Vec2::new(16.0, 100.0), Vec2::new(if logged { 160.0 } else { 220.0 }, 36.0));
                if logged {
                    if skew_button(ui, b, i18n::tr("DESCONECTAR"), WHITE, INK, body(14.0), Id::new("ani_out")).clicked() {
                        self.store.anilist_token.clear();
                        self.store.anilist_user.clear();
                        self.store.anilist.clear();
                        self.save_now();
                    }
                    let b2 = Rect::from_min_size(card.left_top() + Vec2::new(190.0, 100.0), Vec2::new(150.0, 36.0));
                    if skew_button(ui, b2, i18n::tr("SINCRONIZAR"), WHITE, INK, body(14.0), Id::new("ani_sync")).clicked() {
                        self.loader.send(Job::AniSync { token: self.store.anilist_token.clone(), user: self.store.anilist_user_id });
                    }
                    let b3 = Rect::from_min_size(card.left_top() + Vec2::new(16.0, 146.0), Vec2::new(card.width() - 40.0, 36.0));
                    let busy = self.import_status.is_some();
                    let label = if busy { i18n::tr("IMPORTANDO…") } else { i18n::tr("IMPORTAR MI LISTA A LA BIBLIOTECA") };
                    if skew_button(ui, b3, label, ORANGE, INK, body(14.0), Id::new("ani_import")).clicked() && !busy {
                        self.start_import_anilist();
                    }
                } else if !self.ani_busy && skew_button(ui, b, i18n::tr("CONECTAR CON ANILIST"), ORANGE, INK, body(14.0), Id::new("ani_in")).clicked() {
                    self.ani_busy = true;
                    self.loader.send(Job::AniLogin { client_id: self.store.anilist_client_id.clone() });
                }
                y += 214.0;
                let card2 = Rect::from_min_size(Pos2::new(inner.left(), y), Vec2::new(inner.width(), 150.0));
                p.rect_filled(card2, 0.0, WHITE);
                p.rect_stroke(card2, 0.0, Stroke::new(3.0, INK), egui::StrokeKind::Inside);
                p.text(card2.left_top() + Vec2::new(16.0, 14.0), Align2::LEFT_TOP, i18n::tr("Página guardada"), dela(22.0), INK);
                p.text(card2.left_top() + Vec2::new(16.0, 50.0), Align2::LEFT_TOP, tf!("{} series de tus fuentes en la biblioteca", "{} series from your sources in the library", self.store.web_series.len()), body(14.0), INK);
                p.text(card2.left_top() + Vec2::new(16.0, 72.0), Align2::LEFT_TOP, i18n::tr("Una sola vez: guardá tu lista del sitio con Ctrl+S"), body(12.0), INK);
                p.text(card2.left_top() + Vec2::new(16.0, 88.0), Align2::LEFT_TOP, i18n::tr("y elegí ese archivo para sumar lo que AniList no trajo."), body(12.0), INK);
                let b4 = Rect::from_min_size(card2.left_top() + Vec2::new(16.0, 106.0), Vec2::new(card2.width() - 40.0, 34.0));
                if skew_button(ui, b4, i18n::tr("IMPORTAR PÁGINA GUARDADA"), WHITE, INK, body(14.0), Id::new("wc_import")).clicked() && self.import_status.is_none() {
                    self.start_import_saved();
                }
                y += 166.0;
                if let Some((d, tot, title)) = &self.import_status {
                    let pr = Rect::from_min_size(Pos2::new(inner.left(), y), Vec2::new(inner.width(), 14.0));
                    p.rect_filled(pr, 0.0, WHITE);
                    let f = if *tot > 0 { *d as f32 / *tot as f32 } else { 0.0 };
                    p.rect_filled(Rect::from_min_size(pr.min, Vec2::new(pr.width() * f, pr.height())), 0.0, ORANGE);
                    p.rect_stroke(pr, 0.0, Stroke::new(2.0, INK), egui::StrokeKind::Inside);
                    p.text(Pos2::new(inner.left(), y + 22.0), Align2::LEFT_TOP, format!("{}/{} · {}", d, tot, title), body(13.0), INK);
                    p.text(Pos2::new(inner.left(), y + 42.0), Align2::LEFT_TOP, i18n::tr("va despacio a propósito (cada sitio pide su pausa entre pedidos)"), body(11.0), INK);
                } else if !self.import_missing.is_empty() {
                    p.text(Pos2::new(inner.left(), y), Align2::LEFT_TOP, tf!("No encontré en {} ({}):", "Not found in {} ({}):", crate::sources::main_name(), self.import_missing.len()), body(13.0), INK);
                    let list: String = self.import_missing.iter().take(6).cloned().collect::<Vec<_>>().join(" · ");
                    let more = if self.import_missing.len() > 6 { " …" } else { "" };
                    let g = p.layout(format!("{list}{more}"), body(12.0), INK, inner.width());
                    p.galley(Pos2::new(inner.left(), y + 20.0), g, INK);
                    p.text(Pos2::new(inner.left(), y + 70.0), Align2::LEFT_TOP, i18n::tr("Buscalos a mano en Explorar."), body(12.0), INK);
                }
            }
            3 => self.music_settings(ui, &p, inner, y),
            5 => self.sources_settings(ui, inner, y),
            4 => {
                for d in self.store.library_dirs.clone() {
                    let r = row(y);
                    p.rect_filled(r, 0.0, WHITE);
                    p.rect_stroke(r, 0.0, Stroke::new(2.0, INK), egui::StrokeKind::Inside);
                    p.text(r.left_center() + Vec2::new(12.0, 0.0), Align2::LEFT_CENTER, d.display().to_string(), body(14.0), INK);
                    y += 44.0;
                }
                let local = self.series.iter().filter(|s| !s.path.as_os_str().is_empty()).count();
                p.text(row(y).left_center(), Align2::LEFT_CENTER, tf!("{local} series locales · {} de tus fuentes", "{local} local series · {} from your sources", self.store.web_series.len()), body(14.0), INK);
                y += 44.0;
                let b = Rect::from_min_size(Pos2::new(inner.left(), y), Vec2::new(220.0, 38.0));
                if skew_button(ui, b, i18n::tr("CAMBIAR CARPETA"), ORANGE, INK, body(14.0), Id::new("lib_dir")).clicked() {
                    self.pick_folder();
                }
                let b2 = Rect::from_min_size(Pos2::new(inner.left() + 236.0, y), Vec2::new(200.0, 38.0));
                if skew_button(ui, b2, i18n::tr("VOLVER A LEER"), WHITE, INK, body(14.0), Id::new("lib_rescan")).clicked() {
                    self.rescan();
                    self.toast(tf!("{} series", "{} series", self.series.len()));
                }
                y += 56.0;
                p.text(row(y).left_center(), Align2::LEFT_CENTER, i18n::tr("Formatos: .cbz · .zip · .cbr · .pdf · carpetas de imágenes"), body(13.0), INK);
                y += 40.0;
                self.offline_settings(ui, &p, inner, y);
            }
            7 => {
                self.devices_tab(ui, &p, inner, y);
            }
            _ => {
                let keys = [
                    (i18n::tr("← / espacio"), i18n::tr("página siguiente")),
                    ("→", i18n::tr("página anterior")),
                    (i18n::tr("A · espacio"), i18n::tr("lectura automática")),
                    ("F", i18n::tr("esconder / mostrar todo")),
                    (i18n::tr("Ctrl + rueda"), i18n::tr("zoom: la hoja sigue al mouse · doble clic vuelve")),
                    ("Z", i18n::tr("leer la hoja por partes")),
                    ("F1", i18n::tr("música (en el lector)")),
                    ("M · N", i18n::tr("pausa · siguiente tema")),
                    ("V · H", i18n::tr("simple / doble · favorito")),
                    ("Ctrl+F", "buscar"),
                    ("Ctrl+R", i18n::tr("estirar los señaladores")),
                    ("F3", "ajustes"),
                    ("F11", "maximizar"),
                    ("Esc Esc · Ctrl+W", "cerrar"),
                ];
                for (k, d) in keys {
                    let kr = Rect::from_min_size(Pos2::new(inner.left(), y), Vec2::new(150.0, 28.0));
                    p.rect_filled(kr, 0.0, INK);
                    p.text(kr.center(), Align2::CENTER_CENTER, k, body(13.0), WHITE);
                    p.text(Pos2::new(kr.right() + 14.0, kr.center().y), Align2::LEFT_CENTER, d, body(14.0), INK);
                    y += 36.0;
                }
            }
        }
        p.text(Pos2::new(inner.left(), inner.bottom()), Align2::LEFT_BOTTOM, i18n::tr("Se guarda solo · F3 o Esc para volver"), body(12.0), INK);
    }

    fn music_settings(&mut self, ui: &mut egui::Ui, p: &egui::Painter, inner: Rect, mut y: f32) {
        // sub-pestañas: una por fuente de música
        let subs = ["YOUTUBE", i18n::tr("TU MÚSICA"), "SPOTIFY"];
        let sw = (inner.width() - 8.0 * (subs.len() as f32 - 1.0)) / subs.len() as f32;
        for (k, n) in subs.iter().enumerate() {
            let on = self.music_set_tab == k;
            let br = Rect::from_min_size(Pos2::new(inner.left() + k as f32 * (sw + 8.0), y), Vec2::new(sw, 32.0));
            if skew_button(ui, br, n, if on { INK } else { WHITE }, if on { WHITE } else { INK }, body(13.0), Id::new(("mset", k))).clicked() {
                self.music_set_tab = k;
            }
        }
        y += 48.0;
        if self.music_set_tab == 1 {
            return self.local_music_settings(ui, p, inner, y);
        }
        if self.music_set_tab == 2 {
            return self.spotify_settings(ui, p, inner, y);
        }
        if self.music.ytdlp_status.is_none() && !self.music.busy_dl {
            self.music.check_ytdlp();
            self.music.ytdlp_status = Some(Err(i18n::tr("revisando…").into()));
        }
        let card = Rect::from_min_size(Pos2::new(inner.left(), y), Vec2::new(inner.width(), 150.0));
        p.rect_filled(card, 0.0, WHITE);
        p.rect_stroke(card, 0.0, Stroke::new(3.0, INK), egui::StrokeKind::Inside);
        p.text(card.left_top() + Vec2::new(16.0, 14.0), Align2::LEFT_TOP, "YouTube Music", dela(22.0), INK);
        let (ok, st) = match &self.music.ytdlp_status {
            Some(Ok(v)) => (true, tf!("● listo · yt-dlp {v}", "● ready · yt-dlp {v}")),
            Some(Err(e)) if self.music.busy_dl => (false, tf!("descargando yt-dlp… {e}", "downloading yt-dlp… {e}")),
            Some(Err(e)) => (false, tf!("falta yt-dlp ({e})", "yt-dlp missing ({e})")),
            None => (false, "…".into()),
        };
        let st = if self.music.busy_dl { i18n::tr("descargando yt-dlp y Deno (≈ 60 MB)…").to_string() } else { st };
        p.text(card.left_top() + Vec2::new(16.0, 52.0), Align2::LEFT_TOP, st, body(14.0), INK);
        let g = p.layout(i18n::tr("Panel usa yt-dlp (programa libre) para buscar y bajar el audio.").to_string(), body(12.0), INK, card.width() - 32.0);
        p.galley(card.left_top() + Vec2::new(16.0, 74.0), g, INK);
        let b = Rect::from_min_size(card.left_top() + Vec2::new(16.0, 100.0), Vec2::new(260.0, 36.0));
        let label = if self.music.busy_dl { i18n::tr("DESCARGANDO…") } else if ok { i18n::tr("ACTUALIZAR yt-dlp") } else { i18n::tr("DESCARGAR yt-dlp") };
        if skew_button(ui, b, label, if ok { WHITE } else { ORANGE }, INK, body(14.0), Id::new("ytdlp_dl")).clicked() && !self.music.busy_dl {
            self.music.download_ytdlp();
        }
        y += 166.0;
        let card2 = Rect::from_min_size(Pos2::new(inner.left(), y), Vec2::new(inner.width(), 150.0));
        p.rect_filled(card2, 0.0, WHITE);
        p.rect_stroke(card2, 0.0, Stroke::new(3.0, INK), egui::StrokeKind::Inside);
        p.text(card2.left_top() + Vec2::new(16.0, 14.0), Align2::LEFT_TOP, i18n::tr("Tus playlists"), dela(20.0), INK);
        let g = p.layout(i18n::tr("Para ver TUS playlists (también las privadas) Panel toma una sola vez la sesión de YouTube del navegador donde ya entraste y la guarda.").to_string(), body(12.0), INK, card2.width() - 32.0);
        p.galley(card2.left_top() + Vec2::new(16.0, 44.0), g, INK);
        let opts = [(i18n::tr("Ninguno"), ""), ("Helium", "helium"), ("Firefox", "firefox"), ("Chrome", "chrome"), ("Edge", "edge"), ("Brave", "brave")];
        let mut x = card2.left() + 16.0;
        for (k, (n, v)) in opts.iter().enumerate() {
            let on = self.store.yt_browser == *v;
            let w = n.chars().count() as f32 * 7.0 + 16.0;
            if skew_button(ui, Rect::from_min_size(Pos2::new(x, card2.top() + 100.0), Vec2::new(w, 32.0)), n, if on { ORANGE } else { WHITE }, INK, body(12.0), Id::new(("ytb", k))).clicked() {
                self.store.yt_browser = v.to_string();
                self.music.my_lists.clear();
                let _ = std::fs::remove_file(crate::music::cookies_path());
                self.mark_dirty();
            }
            x += w + 6.0;
        }
        y += 166.0;
        let saved = crate::music::cookies_path().exists();
        let st = if saved {
            i18n::tr("● sesión de YouTube guardada en Panel")
        } else if self.store.yt_browser.is_empty() {
            i18n::tr("sin sesión: se puede buscar y escuchar igual, solo faltan tus playlists privadas")
        } else {
            i18n::tr("la primera vez cerrá el navegador un momento y tocá ↻ en Playlists")
        };
        let g = p.layout(st.to_string(), body(13.0), INK, inner.width() - if saved { 160.0 } else { 0.0 });
        let gh = g.size().y;
        p.galley(Pos2::new(inner.left(), y), g, INK);
        y += (gh - 16.0).max(0.0);
        if saved {
            let rb = Rect::from_min_size(Pos2::new(inner.right() - 150.0, y - 6.0), Vec2::new(150.0, 30.0));
            if skew_button(ui, rb, i18n::tr("OLVIDAR SESIÓN"), WHITE, INK, body(12.0), Id::new("yt_forget")).clicked() {
                let _ = std::fs::remove_file(crate::music::cookies_path());
                self.music.my_lists.clear();
            }
        }
        y += 34.0;
        self.vinyl_and_help(ui, p, inner, y);
    }

    /// Lo de abajo de F3 › Música (igual en todas las sub-pestañas).
    fn vinyl_and_help(&mut self, ui: &mut egui::Ui, p: &egui::Painter, inner: Rect, mut y: f32) {
        // vinilo de fondo de la biblioteca: qué tan visible
        p.text(Pos2::new(inner.left(), y + 14.0), Align2::LEFT_CENTER, i18n::tr("Vinilo de fondo"), body(16.0), INK);
        for (k, (lab, v)) in [("suave", 0.15f32), ("medio", 0.24), ("fuerte", 0.4), (i18n::tr("sólido"), 0.7)].iter().enumerate() {
            let r = Rect::from_min_size(Pos2::new(inner.right() - 4.0 * 70.0 + k as f32 * 70.0, y), Vec2::new(62.0, 30.0));
            let on = (self.store.vinyl_alpha - v).abs() < 0.01;
            if skew_button(ui, r, lab, if on { ORANGE } else { WHITE }, INK, body(12.0), Id::new(("vin_a", k))).clicked() {
                self.store.vinyl_alpha = *v;
                self.mark_dirty();
            }
        }
        y += 44.0;
        // ayuda: solo si entra (en ventanas chicas no pisa el pie)
        let g = p.layout(i18n::tr("La música se abre con el señalador ♪ de la derecha; el vinilo de abajo muestra lo que suena, con sus botones.").to_string(), body(13.0), INK, inner.width());
        if y + g.size().y < inner.bottom() - 30.0 {
            p.galley(Pos2::new(inner.left(), y), g, INK);
        }
    }

    /// F3 › Música › Tu música: carpetas, cuántos temas y los pasos.
    fn local_music_settings(&mut self, ui: &mut egui::Ui, p: &egui::Painter, inner: Rect, mut y: f32) {
        let n = self.music.local.len();
        let st = match self.music.local_scan {
            Some(k) => tf!("leyendo… {k} archivos", "reading… {k} files"),
            None if self.store.music_local_dirs.is_empty() => i18n::tr("sin carpetas todavía").to_string(),
            None => tf!("● {n} temas en {} carpeta(s)", "● {n} tracks in {} folder(s)", self.store.music_local_dirs.len()),
        };
        if self.music.local_scan.is_some() {
            ui.ctx().request_repaint();
        }
        p.text(Pos2::new(inner.left(), y), Align2::LEFT_TOP, i18n::tr("Tu música"), dela(22.0), INK);
        p.text(Pos2::new(inner.left(), y + 32.0), Align2::LEFT_TOP, st, body(14.0), INK);
        y += 60.0;
        for (k, l) in [
            i18n::tr("1. Tocá AGREGAR CARPETA y elegí dónde tenés tu música (mp3, flac, m4a, ogg o wav; también sirven subcarpetas)."),
            i18n::tr("2. Panel lee títulos, artistas, álbumes y tapas. La próxima vez arranca al toque."),
            i18n::tr("3. En el panel de música (señalador ♪) tocá TU MÚSICA: tus álbumes y carpetas están en ÁLBUMES."),
        ]
        .iter()
        .enumerate()
        {
            let g = p.layout(l.to_string(), body(12.5), INK, inner.width());
            let h = g.size().y;
            p.galley(Pos2::new(inner.left(), y), g, INK);
            y += h + if k == 2 { 12.0 } else { 4.0 };
        }
        let mut drop: Option<usize> = None;
        for (k, d) in self.store.music_local_dirs.iter().enumerate() {
            let r = Rect::from_min_size(Pos2::new(inner.left(), y), Vec2::new(inner.width(), 30.0));
            p.rect_filled(r, 0.0, INK);
            let full = d.display().to_string();
            let short: String = if full.chars().count() > 44 { format!("…{}", full.chars().rev().take(43).collect::<Vec<_>>().into_iter().rev().collect::<String>()) } else { full };
            p.text(r.left_center() + Vec2::new(10.0, 0.0), Align2::LEFT_CENTER, short, body(13.0), WHITE);
            let xr = Rect::from_center_size(Pos2::new(r.right() - 16.0, r.center().y), Vec2::splat(22.0));
            p.text(xr.center(), Align2::CENTER_CENTER, "✕", body(13.0), WHITE);
            let resp = ui.interact(xr, Id::new(("mdir_x", k)), egui::Sense::click());
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                drop = Some(k);
            }
            y += 36.0;
        }
        let b = Rect::from_min_size(Pos2::new(inner.left(), y + 4.0), Vec2::new(200.0, 36.0));
        if skew_button(ui, b, i18n::tr("AGREGAR CARPETA"), ORANGE, INK, body(14.0), Id::new("mdir_add")).clicked() {
            self.add_music_dir();
        }
        if !self.store.music_local_dirs.is_empty() {
            let b2 = Rect::from_min_size(Pos2::new(inner.left() + 214.0, y + 4.0), Vec2::new(130.0, 36.0));
            if skew_button(ui, b2, i18n::tr("↻ RELEER"), WHITE, INK, body(14.0), Id::new("mdir_scan")).clicked() {
                let d = self.store.music_local_dirs.clone();
                self.music.scan_local(d);
            }
        }
        y += 56.0;
        if let Some(k) = drop {
            self.store.music_local_dirs.remove(k);
            self.save_now();
            let d = self.store.music_local_dirs.clone();
            if d.is_empty() {
                self.music.local.clear();
            } else {
                self.music.scan_local(d);
            }
        }
        self.vinyl_and_help(ui, p, inner, y);
    }

    /// F3 › Música › Spotify: los pasos para crear tu app, pegar el Client ID y conectar.
    fn spotify_settings(&mut self, ui: &mut egui::Ui, p: &egui::Painter, inner: Rect, mut y: f32) {
        let st = self.music.sp.state();
        p.text(Pos2::new(inner.left(), y), Align2::LEFT_TOP, "Spotify", dela(22.0), INK);
        let status = if st.connecting {
            i18n::tr("esperando que autorices en el navegador…").to_string()
        } else if st.connected {
            tf!("● conectado{}", "● connected{}", if st.user.is_empty() { String::new() } else { tf!(" como {}", " as {}", st.user) })
        } else {
            i18n::tr("sin conectar · hace falta Spotify Premium").to_string()
        };
        p.text(Pos2::new(inner.left(), y + 32.0), Align2::LEFT_TOP, status, body(14.0), INK);
        y += 58.0;
        let g = p.layout(i18n::tr("Panel maneja tu app de Spotify (la de la compu o el celular): Spotify no deja que otro programa pase su sonido. Lo de abajo se hace una sola vez.").to_string(), body(12.0), INK, inner.width());
        let h = g.size().y;
        p.galley(Pos2::new(inner.left(), y), g, INK);
        y += h + 10.0;
        if !st.connected {
            for l in [
                i18n::tr("1. Entrá a developer.spotify.com/dashboard con tu cuenta y tocá Create app."),
                i18n::tr("2. Nombre: Panel. En Redirect URI pegá la dirección de abajo (botón COPIAR) y marcá Web API. Guardá."),
                i18n::tr("3. En Settings de esa app copiá el Client ID y pegalo acá. Tocá CONECTAR y aceptá en el navegador."),
            ] {
                let g = p.layout(l.to_string(), body(12.5), INK, inner.width());
                let h = g.size().y;
                p.galley(Pos2::new(inner.left(), y), g, INK);
                y += h + 5.0;
            }
            y += 4.0;
            // dirección de retorno, para copiar
            let rr = Rect::from_min_size(Pos2::new(inner.left(), y), Vec2::new(inner.width() - 110.0, 30.0));
            p.rect_filled(rr, 0.0, BG);
            p.text(rr.left_center() + Vec2::new(10.0, 0.0), Align2::LEFT_CENTER, crate::spotify::REDIRECT, body(13.0), INK);
            let cb = Rect::from_min_size(Pos2::new(inner.right() - 100.0, y), Vec2::new(100.0, 30.0));
            if skew_button(ui, cb, i18n::tr("COPIAR"), WHITE, INK, body(12.0), Id::new("sp_copy")).clicked() {
                ui.ctx().copy_text(crate::spotify::REDIRECT.to_string());
                self.toast(i18n::tr("Dirección copiada"));
            }
            y += 40.0;
            let ob = Rect::from_min_size(Pos2::new(inner.left(), y), Vec2::new(230.0, 32.0));
            if skew_button(ui, ob, i18n::tr("ABRIR EL DASHBOARD ↗"), WHITE, INK, body(12.0), Id::new("sp_dash")).clicked() {
                crate::net::open_browser("https://developer.spotify.com/dashboard");
            }
            y += 44.0;
            let fr = Rect::from_min_size(Pos2::new(inner.left(), y), Vec2::new(inner.width() - 130.0, 36.0));
            p.rect_filled(fr, 0.0, WHITE);
            p.rect_stroke(fr, 0.0, Stroke::new(2.0, INK), egui::StrokeKind::Inside);
            let te = egui::TextEdit::singleline(&mut self.store.spotify_client_id).hint_text("Client ID").frame(egui::Frame::NONE).font(body(14.0)).text_color(INK);
            if ui.put(fr.shrink2(Vec2::new(10.0, 8.0)), te).changed() {
                self.store.spotify_client_id = self.store.spotify_client_id.trim().to_string();
                self.mark_dirty();
            }
            let cb = Rect::from_min_size(Pos2::new(inner.right() - 120.0, y), Vec2::new(120.0, 36.0));
            let ok = self.store.spotify_client_id.len() >= 20 && !st.connecting;
            if skew_button(ui, cb, if st.connecting { "…" } else { i18n::tr("CONECTAR") }, if ok { ORANGE } else { WHITE }, INK, body(13.0), Id::new("sp_go")).clicked() {
                if ok {
                    self.save_now();
                    self.music.sp.login(&self.store.spotify_client_id);
                } else if !st.connecting {
                    self.toast(i18n::tr("Primero pegá el Client ID (paso 3)"));
                }
            }
            y += 48.0;
        } else {
            for l in [
                i18n::tr("En el panel de música tocá SPOTIFY: buscás, ves tus playlists y lo que sigue."),
                i18n::tr("La franja del lector y el vinilo muestran lo que suena y lo manejan (pausa, saltear, volumen)."),
                i18n::tr("Si Spotify está cerrado, abrilo en la compu o el celular y dale play desde Panel."),
            ] {
                let g = p.layout(format!("· {l}"), body(12.5), INK, inner.width());
                let h = g.size().y;
                p.galley(Pos2::new(inner.left(), y), g, INK);
                y += h + 5.0;
            }
            y += 8.0;
            let b = Rect::from_min_size(Pos2::new(inner.left(), y), Vec2::new(170.0, 34.0));
            if skew_button(ui, b, i18n::tr("DESCONECTAR"), WHITE, INK, body(13.0), Id::new("sp_out")).clicked() {
                self.music.sp.logout();
                self.music.remote = false;
                self.store.spotify_refresh.clear();
                self.save_now();
            }
            y += 48.0;
        }
        if !st.msg.is_empty() && !st.connected {
            let g = p.layout(st.msg.clone(), body(12.5), Color32::from_rgb(0xb3, 0x12, 0x2e), inner.width());
            let h = g.size().y;
            p.galley(Pos2::new(inner.left(), y), g, INK);
            y += h + 10.0;
        }
        self.vinyl_and_help(ui, p, inner, y);
    }

    /// F3 › Fuentes: cuál es la principal, las instaladas y los repositorios.
    fn sources_settings(&mut self, ui: &mut egui::Ui, inner: Rect, y: f32) {
        use crate::sources;
        let area = Rect::from_min_max(Pos2::new(inner.left(), y), Pos2::new(inner.right(), inner.bottom() - 26.0));
        let w = area.width() - 12.0;
        let installed = sources::installed();
        let mut remove: Option<String> = None;
        let mut drop_repo: Option<String> = None;
        let mut install: Option<(String, sources::RepoEntry)> = None;
        let mut add_repo = false;
        let mut sug_pick: Option<String> = None;
        let mut test_pick: Option<std::path::PathBuf> = None;
        let (mut test_install, mut test_close) = (false, false);
        let mut set_opt: Option<(String, String, usize)> = None;
        // pedir los repositorios que todavía no se leyeron
        for loc in self.store.src_repos.clone() {
            if !self.repos.contains_key(&loc) {
                self.repos.insert(loc.clone(), Err(i18n::tr("leyendo…").into()));
                self.loader.send(Job::RepoFetch { loc });
            }
        }
        ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
            egui::ScrollArea::vertical().id_salt("src_set").auto_shrink([false, false]).show(ui, |ui| {
                let line = |ui: &mut egui::Ui, h: f32| -> Rect { ui.allocate_exact_size(Vec2::new(w, h), egui::Sense::hover()).0 };
                let p = ui.painter().clone();
                let r = line(ui, 20.0);
                p.text(r.left_center(), Align2::LEFT_CENTER, i18n::tr("Todas tus fuentes se mezclan en Populares, en las filas, en el buscador y al traer tu lista de AniList."), body(12.0), INK);
                if installed.is_empty() {
                    let r = line(ui, 50.0);
                    let g = p.layout(i18n::tr("Todavía no tenés fuentes. Agregá un repositorio abajo y elegí qué instalar.").to_string(), body(14.0), INK, w);
                    p.galley(r.min + Vec2::new(0.0, 8.0), g, INK);
                }
                // sugeridas: un clic y listo
                let sug: Vec<_> = sources::SUGGESTED.iter().filter(|s| !installed.iter().any(|i| i.id == s.0)).collect();
                if !sug.is_empty() {
                    ui.add_space(14.0);
                    let r = line(ui, 24.0);
                    p.text(r.left_center(), Align2::LEFT_CENTER, i18n::tr("SUGERIDAS · UN CLIC"), dela(15.0), INK);
                    for (id, name, what) in sug {
                        let r = line(ui, 46.0);
                        let row = r.shrink2(Vec2::new(0.0, 3.0));
                        p.rect_filled(row, 0.0, BG);
                        p.text(row.left_top() + Vec2::new(12.0, 5.0), Align2::LEFT_TOP, *name, body(14.0), INK);
                        p.text(row.left_top() + Vec2::new(12.0, 23.0), Align2::LEFT_TOP, i18n::tr(what), body(11.5), alpha(INK, 0.75));
                        let busy = self.src_busy.as_deref() == Some(*id);
                        let b = Rect::from_min_size(Pos2::new(row.right() - 112.0, row.top() + 6.0), Vec2::new(104.0, row.height() - 12.0));
                        if skew_button(ui, b, if busy { "…" } else { i18n::tr("INSTALAR") }, ORANGE, INK, body(12.0), Id::new(("sug", *id))).clicked() && !busy {
                            sug_pick = Some(id.to_string());
                        }
                    }
                }
                ui.add_space(14.0);
                let r = line(ui, 24.0);
                p.text(r.left_center(), Align2::LEFT_CENTER, tf!("INSTALADAS · {}", "INSTALLED · {}", installed.len()), dela(15.0), INK);
                for s in &installed {
                    let r = line(ui, 38.0);
                    let row = r.shrink2(Vec2::new(0.0, 3.0));
                    p.rect_filled(row, 0.0, WHITE);
                    p.rect_stroke(row, 0.0, Stroke::new(2.0, INK), egui::StrokeKind::Inside);
                    let extra = format!("{}{} · v{}", if s.nsfw { "+18 · " } else { "" }, if s.lang.is_empty() { "—" } else { &s.lang }, s.version);
                    p.text(row.left_center() + Vec2::new(12.0, 0.0), Align2::LEFT_CENTER, &s.name, body(14.0), INK);
                    p.text(Pos2::new(row.right() - 110.0, row.center().y), Align2::RIGHT_CENTER, extra, body(12.0), alpha(INK, 0.7));
                    let b = Rect::from_min_size(Pos2::new(row.right() - 96.0, row.top() + 4.0), Vec2::new(88.0, row.height() - 8.0));
                    if skew_button(ui, b, i18n::tr("QUITAR"), WHITE, INK, body(12.0), Id::new(("src_rm", &s.id))).clicked() {
                        remove = Some(s.id.clone());
                    }
                    // opciones de la fuente (por ejemplo el idioma)
                    for o in &s.options {
                        let cur = sources::choice_of(s, o);
                        let r = line(ui, 22.0);
                        p.text(r.left_center() + Vec2::new(12.0, 0.0), Align2::LEFT_CENTER, format!("{}:", o.name), body(12.0), INK);
                        let mut x = 0.0;
                        let mut r = line(ui, 34.0);
                        for (k, c) in o.choices.iter().enumerate() {
                            let bw = c.name.chars().count() as f32 * 7.2 + 26.0;
                            if x + bw > w - 12.0 && x > 0.0 {
                                r = line(ui, 34.0);
                                x = 0.0;
                            }
                            let b = Rect::from_min_size(Pos2::new(r.left() + 12.0 + x, r.top() + 3.0), Vec2::new(bw, 26.0));
                            if skew_button(ui, b, &c.name, if k == cur { ORANGE } else { WHITE }, INK, body(11.5), Id::new(("src_opt", &s.id, &o.id, k))).clicked() && k != cur {
                                set_opt = Some((s.id.clone(), o.id.clone(), k));
                            }
                            x += bw + 8.0;
                        }
                        ui.add_space(4.0);
                    }
                }
                ui.add_space(14.0);
                let r = line(ui, 24.0);
                p.text(r.left_center(), Align2::LEFT_CENTER, i18n::tr("REPOSITORIOS"), dela(15.0), INK);
                let r = line(ui, 34.0);
                let g = p.layout(i18n::tr("Un repositorio es una lista de fuentes. Pegá su link (GitHub o directo al index.json) o una carpeta de tu compu.").to_string(), body(12.0), INK, w);
                p.galley(r.min, g, INK);
                for loc in self.store.src_repos.clone() {
                    let r = line(ui, 30.0);
                    let short: String = if loc.chars().count() > 46 { format!("…{}", loc.chars().rev().take(45).collect::<Vec<_>>().into_iter().rev().collect::<String>()) } else { loc.clone() };
                    let name = match self.repos.get(&loc) {
                        Some(Ok(repo)) => repo.name.clone(),
                        _ => short.clone(),
                    };
                    p.rect_filled(r, 0.0, INK);
                    p.text(r.left_center() + Vec2::new(10.0, 0.0), Align2::LEFT_CENTER, name, body(13.0), WHITE);
                    let xr = Rect::from_center_size(Pos2::new(r.right() - 16.0, r.center().y), Vec2::splat(22.0));
                    p.text(xr.center(), Align2::CENTER_CENTER, "✕", body(13.0), WHITE);
                    let xresp = ui.interact(xr, Id::new(("repo_x", &loc)), egui::Sense::click());
                    if xresp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if xresp.clicked() {
                        drop_repo = Some(loc.clone());
                    }
                    match self.repos.get(&loc) {
                        Some(Ok(repo)) => {
                            if repo.sources.is_empty() {
                                let r = line(ui, 26.0);
                                p.text(r.left_center() + Vec2::new(10.0, 0.0), Align2::LEFT_CENTER, i18n::tr("(no trae fuentes)"), body(12.0), INK);
                            }
                            for e in &repo.sources {
                                let r = line(ui, 36.0);
                                let row = r.shrink2(Vec2::new(0.0, 2.0));
                                p.rect_stroke(row, 0.0, Stroke::new(1.5, INK), egui::StrokeKind::Inside);
                                p.text(row.left_center() + Vec2::new(12.0, 0.0), Align2::LEFT_CENTER, &e.name, body(14.0), INK);
                                let extra = format!("{}{} · v{}", if e.nsfw { "+18 · " } else { "" }, if e.lang.is_empty() { "—" } else { &e.lang }, e.version);
                                p.text(Pos2::new(row.right() - 128.0, row.center().y), Align2::RIGHT_CENTER, extra, body(12.0), alpha(INK, 0.7));
                                let have = installed.iter().find(|s| s.id == e.id);
                                let busy = self.src_busy.as_deref() == Some(e.id.as_str());
                                let (label, fill, can) = match have {
                                    _ if busy => ("…", WHITE, false),
                                    Some(s) if s.version >= e.version => (i18n::tr("✓ LISTA"), WHITE, false),
                                    Some(_) => (i18n::tr("ACTUALIZAR"), ORANGE, true),
                                    None => (i18n::tr("INSTALAR"), ORANGE, true),
                                };
                                let b = Rect::from_min_size(Pos2::new(row.right() - 114.0, row.top() + 4.0), Vec2::new(106.0, row.height() - 8.0));
                                if skew_button(ui, b, label, fill, INK, body(12.0), Id::new(("src_in", &loc, &e.id))).clicked() && can && self.src_busy.is_none() {
                                    install = Some((loc.clone(), e.clone()));
                                }
                            }
                        }
                        Some(Err(e)) => {
                            let r = line(ui, 40.0);
                            let g = p.layout(e.clone(), body(12.0), INK, w - 20.0);
                            p.galley(r.min + Vec2::new(10.0, 4.0), g, INK);
                        }
                        None => {}
                    }
                    ui.add_space(8.0);
                }
                ui.add_space(4.0);
                let r = line(ui, 40.0);
                let fr = Rect::from_min_max(r.min + Vec2::new(0.0, 2.0), Pos2::new(r.right() - 122.0, r.bottom() - 2.0));
                p.rect_filled(fr, 0.0, WHITE);
                p.rect_stroke(fr, 0.0, Stroke::new(2.0, INK), egui::StrokeKind::Inside);
                let te = egui::TextEdit::singleline(&mut self.repo_input).hint_text(i18n::tr("Link del repositorio o carpeta…")).frame(egui::Frame::NONE).font(body(14.0)).text_color(INK);
                let resp = ui.put(fr.shrink2(Vec2::new(10.0, 8.0)), te);
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    add_repo = true;
                }
                let b = Rect::from_min_size(Pos2::new(r.right() - 112.0, r.top() + 2.0), Vec2::new(112.0, 36.0));
                if skew_button(ui, b, i18n::tr("AGREGAR"), ORANGE, INK, body(13.0), Id::new("repo_add")).clicked() {
                    add_repo = true;
                }
                let r = line(ui, 40.0);
                let b = Rect::from_min_size(r.min + Vec2::new(0.0, 4.0), Vec2::new(150.0, 32.0));
                if skew_button(ui, b, i18n::tr("ELEGIR CARPETA"), WHITE, INK, body(12.0), Id::new("repo_dir")).clicked() {
                    if let Some(d) = rfd::FileDialog::new().set_title(i18n::tr("Carpeta del repositorio (la que tiene index.json)")).pick_folder() {
                        self.repo_input = d.display().to_string();
                        add_repo = true;
                    }
                }
                let b2 = Rect::from_min_size(r.min + Vec2::new(164.0, 4.0), Vec2::new(150.0, 32.0));
                if skew_button(ui, b2, i18n::tr("ABRIR CARPETA"), WHITE, INK, body(12.0), Id::new("src_dir")).clicked() {
                    let _ = std::fs::create_dir_all(sources::dir());
                    crate::net::open_browser(&sources::dir().display().to_string());
                }
                // para quien arma fuentes: probar un .json de la compu antes de publicarlo
                let b3 = Rect::from_min_size(r.min + Vec2::new(328.0, 4.0), Vec2::new(200.0, 32.0));
                if skew_button(ui, b3, i18n::tr("PROBAR UNA FUENTE…"), INK, WHITE, body(12.0), Id::new("src_test")).clicked() {
                    if let Some(f) = rfd::FileDialog::new().set_title(i18n::tr("La fuente que estás armando (.json)")).add_filter("JSON", &["json"]).pick_file() {
                        test_pick = Some(f);
                    }
                }
                if let Some(t) = &self.src_test {
                    ui.add_space(8.0);
                    let r = line(ui, 28.0);
                    let name = t.spec.as_ref().map(|s| s.name.clone()).unwrap_or_else(|| t.path.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default());
                    p.text(r.left_center(), Align2::LEFT_CENTER, tf!("PRUEBA · {name}", "TEST · {name}"), dela(15.0), INK);
                    let steps = t.steps.lock().map(|v| v.clone()).unwrap_or_default();
                    let done = t.done.load(std::sync::atomic::Ordering::Relaxed);
                    for s in &steps {
                        let g = p.layout(s.detail.clone(), body(12.0), INK, w - 150.0);
                        let r = line(ui, g.size().y.max(18.0) + 12.0);
                        p.rect_filled(Rect::from_min_size(r.min, Vec2::new(6.0, r.height() - 4.0)), 0.0, if s.ok { Color32::from_rgb(0x2e, 0xa0, 0x4f) } else { ORANGE });
                        p.text(r.min + Vec2::new(16.0, 2.0), Align2::LEFT_TOP, format!("{} {}", if s.ok { "✓" } else { "✗" }, s.title), dela(13.0), INK);
                        p.galley(r.min + Vec2::new(140.0, 3.0), g, INK);
                    }
                    if !done {
                        let r = line(ui, 24.0);
                        p.text(r.left_center() + Vec2::new(16.0, 0.0), Align2::LEFT_CENTER, i18n::tr("probando… (cada sitio pide una pausa entre pedidos)"), body(12.0), alpha(INK, 0.7));
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
                    } else {
                        let r = line(ui, 42.0);
                        let again = Rect::from_min_size(r.min + Vec2::new(0.0, 6.0), Vec2::new(170.0, 32.0));
                        if skew_button(ui, again, i18n::tr("PROBAR DE NUEVO"), WHITE, INK, body(12.0), Id::new("src_test_again")).clicked() {
                            test_pick = Some(t.path.clone());
                        }
                        if t.spec.is_some() {
                            let inst = Rect::from_min_size(r.min + Vec2::new(184.0, 6.0), Vec2::new(190.0, 32.0));
                            if skew_button(ui, inst, i18n::tr("INSTALAR ESTA FUENTE"), ORANGE, INK, body(12.0), Id::new("src_test_inst")).clicked() {
                                test_install = true;
                            }
                        }
                        let close = Rect::from_min_size(r.min + Vec2::new(388.0, 6.0), Vec2::new(110.0, 32.0));
                        if skew_button(ui, close, i18n::tr("CERRAR"), WHITE, INK, body(12.0), Id::new("src_test_close")).clicked() {
                            test_close = true;
                        }
                    }
                }
                ui.add_space(10.0);
            });
        });
        if let Some(id) = sug_pick {
            self.install_suggested(&id);
        }
        if let Some(f) = test_pick {
            self.start_src_test(f, ui.ctx());
        }
        if test_close {
            self.src_test = None;
        }
        if test_install {
            if let Some(spec) = self.src_test.as_ref().and_then(|t| t.spec.clone()) {
                match sources::install_file(&spec) {
                    Ok(()) => {
                        self.toast(tf!("{} instalada ✓", "{} installed ✓", spec.name));
                        self.sources_changed();
                    }
                    Err(e) => self.toast(tf!("No se pudo instalar: {e}", "Couldn't install: {e}")),
                }
            }
        }
        if let Some((src, opt, k)) = set_opt {
            self.store.src_opts.entry(src.clone()).or_default().insert(opt, k);
            sources::set_options(&self.store.src_opts);
            self.save_now();
            // otro idioma = otros capítulos: se vuelven a pedir los de esa fuente
            for w in &self.store.web_series {
                if sources::for_url(&w.url).is_some_and(|x| x.id == src) {
                    self.loader.send(Job::WcChapters { url: w.url.clone() });
                }
            }
            self.sources_changed();
        }
        if add_repo {
            let loc = self.repo_input.trim().trim_matches('"').to_string();
            if !loc.is_empty() {
                if !self.store.src_repos.contains(&loc) {
                    self.store.src_repos.push(loc.clone());
                }
                self.repos.remove(&loc);
                self.repo_input.clear();
                self.save_now();
            }
        }
        if let Some(loc) = drop_repo {
            self.store.src_repos.retain(|l| *l != loc);
            self.repos.remove(&loc);
            self.save_now();
        }
        if let Some((loc, e)) = install {
            self.src_busy = Some(e.id.clone());
            self.loader.send(Job::SrcInstall { loc, entry: e });
        }
        if let Some(id) = remove {
            sources::uninstall(&id);
            if self.store.src_main == id {
                self.store.src_main = sources::installed().first().map(|s| s.id.clone()).unwrap_or_default();
                sources::set_main(&self.store.src_main);
            }
            self.save_now();
            self.sources_changed();
            self.toast(i18n::tr("Fuente quitada · tus series de ahí quedan en la biblioteca"));
        }
    }

    fn toggle_row(&self, ui: &mut egui::Ui, p: &egui::Painter, r: Rect, label: &str, on: bool, id: &str) -> bool {
        // el texto se corta en renglones para no pisar el botón
        let g = p.layout(label.to_string(), body(16.0), INK, (r.width() - 90.0).max(80.0));
        let gy = r.center().y - g.size().y / 2.0;
        p.galley(Pos2::new(r.left(), gy), g, INK);
        let b = Rect::from_min_size(Pos2::new(r.right() - 74.0, r.top()), Vec2::new(74.0, 32.0));
        skew_button(ui, b, if on { i18n::tr("SÍ") } else { i18n::tr("NO") }, if on { ORANGE } else { WHITE }, INK, dela(14.0), Id::new(id)).clicked()
    }
}

impl App {
    /// Ajustes › Biblioteca › Sin internet: prender/pausar, límite y cómo va.
    fn offline_settings(&mut self, ui: &mut egui::Ui, p: &egui::Painter, inner: Rect, mut y: f32) {
        use crate::offline::fmt_bytes;
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
        p.rect_filled(Rect::from_min_size(Pos2::new(inner.left(), y), Vec2::new(inner.width(), 3.0)), 0.0, INK);
        y += 14.0;
        text(p, Pos2::new(inner.left(), y), Align2::LEFT_TOP, i18n::tr("SIN INTERNET"), dela(18.0), INK);
        let on = self.store.offline_on;
        let tb = Rect::from_min_size(Pos2::new(inner.left() + 190.0, y - 4.0), Vec2::new(130.0, 32.0));
        if skew_button(ui, tb, if on { i18n::tr("● BAJANDO") } else { i18n::tr("❚❚ PAUSADO") }, if on { ORANGE } else { WHITE }, INK, body(13.0), Id::new("off_on")).clicked() {
            self.store.offline_on = !on;
            self.offline_sent = -100.0;
            self.mark_dirty();
        }
        y += 42.0;
        // qué bajar: lo justo o toda la biblioteca
        let all = self.store.offline_all;
        for (k, lab) in [i18n::tr("OPTIMIZADO"), i18n::tr("TODA LA BIBLIOTECA")].into_iter().enumerate() {
            let b = Rect::from_min_size(Pos2::new(inner.left() + k as f32 * 200.0, y), Vec2::new(190.0, 32.0));
            let on = all == (k == 1);
            if skew_button(ui, b, lab, if on { ORANGE } else { WHITE }, INK, body(13.0), Id::new(("off_all", k))).clicked() && !on {
                self.store.offline_all = k == 1;
                self.offline_sent = -100.0;
                self.mark_dirty();
            }
        }
        y += 44.0;
        let g = p.layout(
            if all { i18n::tr("Toda la biblioteca: baja todos los capítulos de todos tus mangas (primero los de LEYENDO) y no borra nada. Ocupa mucho: subí el límite.") } else { i18n::tr("Baja lo que te falta leer de los mangas en LEYENDO (comprimido, a una carpeta escondida dentro de tu biblioteca) y borra cada capítulo cuando lo terminás. La música: las playlists que marques con ⤓ en Música › PLAYLISTS, a G:\\Musica; lo nuevo que les agregues se baja solo.") }.to_string(),
            body(12.0),
            INK,
            inner.width(),
        );
        let gh = g.size().y;
        if inner.bottom() - y > 300.0 {
            p.galley(Pos2::new(inner.left(), y), g, INK);
            y += gh + 14.0;
        }
        // límite personalizable: − / + de a 5 GB, o atajos
        p.text(Pos2::new(inner.left(), y + 16.0), Align2::LEFT_CENTER, i18n::tr("Límite"), body(14.0), INK);
        let gb = self.store.offline_gb;
        let x0 = inner.left() + 80.0;
        let mut new = gb;
        if skew_button(ui, Rect::from_min_size(Pos2::new(x0, y), Vec2::new(36.0, 32.0)), "−", WHITE, INK, dela(16.0), Id::new("off_m")).clicked() {
            new = (gb - 5.0).max(5.0);
        }
        p.text(Pos2::new(x0 + 86.0, y + 16.0), Align2::CENTER_CENTER, format!("{gb:.0} GB"), dela(18.0), INK);
        if skew_button(ui, Rect::from_min_size(Pos2::new(x0 + 136.0, y), Vec2::new(36.0, 32.0)), "+", WHITE, INK, dela(16.0), Id::new("off_p")).clicked() {
            new = (gb + 5.0).min(2000.0);
        }
        for (k, v) in [20.0f32, 50.0, 100.0].iter().enumerate() {
            let b = Rect::from_min_size(Pos2::new(x0 + 186.0 + k as f32 * 54.0, y + 2.0), Vec2::new(48.0, 28.0));
            if skew_button(ui, b, &format!("{v:.0}"), if (gb - v).abs() < 0.1 { ORANGE } else { WHITE }, INK, body(12.0), Id::new(("off_q", k))).clicked() {
                new = *v;
            }
        }
        if (new - gb).abs() > 0.01 {
            self.store.offline_gb = new;
            self.offline_sent = -100.0;
            self.mark_dirty();
        }
        y += 46.0;
        let s = self.offline.status();
        let lines = [
            tf!("Mangas: {}/{} capítulos bajados · {} de {gb:.0} GB{}", "Manga: {}/{} chapters downloaded · {} of {gb:.0} GB{}",
                s.chapters_have,
                s.chapters_want,
                fmt_bytes(s.bytes),
                if s.saved_bytes > 0 { tf!(" · comprimiendo te ahorraste {}", " · compressing saved you {}", fmt_bytes(s.saved_bytes)) } else { String::new() }
            ),
            tf!("Música: {}/{} temas de {} playlist(s) · {} · {}", "Music: {}/{} tracks from {} playlist(s) · {} · {}", s.tracks_have, s.tracks_want, self.store.offline_lists.len(), fmt_bytes(s.music_bytes), self.store.music_dir.display()),
            if !on {
                i18n::tr("En pausa: no baja ni borra nada.").to_string()
            } else if s.paced {
                i18n::tr("En pausa un rato: ya bajó 30 capítulos esta hora (así no cargamos a los sitios).").to_string()
            } else if s.full {
                i18n::tr("Llegó al límite: subilo o leé un poco, que lo leído se borra solo.").to_string()
            } else if !s.busy.is_empty() {
                if s.page.1 > 0 { tf!("Bajando: {} (pág {}/{})", "Downloading: {} (pg {}/{})", s.busy, s.page.0, s.page.1) } else { tf!("Bajando: {}", "Downloading: {}", s.busy) }
            } else if s.chapters_have >= s.chapters_want && s.tracks_have >= s.tracks_want {
                i18n::tr("Al día ✓").to_string()
            } else {
                i18n::tr("Esperando…").to_string()
            },
        ];
        for (k, l) in lines.iter().enumerate() {
            p.text(Pos2::new(inner.left(), y), Align2::LEFT_TOP, l, body(if k == 2 { 14.0 } else { 13.0 }), if k == 2 && on { Color32::from_rgb(0xc8, 0x3c, 0x0a) } else { INK });
            y += 22.0;
        }
        if !s.last_error.is_empty() {
            p.text(Pos2::new(inner.left(), y), Align2::LEFT_TOP, tf!("último error: {}", "last error: {}", s.last_error), body(11.0), alpha(INK, 0.6));
        }
    }
}
