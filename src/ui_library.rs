//! Biblioteca: franjas de "presentación de personajes", filas con la ruedita,
//! pantalla Explorar con búsqueda y el menú de la derecha que se oculta.
use crate::i18n::{self, tf};
use crate::theme::*;
use crate::App;
use eframe::egui::{self, Align2, Color32, Id, Pos2, Rect, Shape, Stroke, Vec2};

#[derive(Default)]
pub struct LibState {
    pub sel: usize,
    pub sel_time: f64,
    pub explore: bool,
    pub explore_time: f64,
    pub filter: usize,
    pub search: String,
    pub row_off: [f32; 8],
    /// Explorar: false = tu biblioteca, true = todo WeebCentral.
    pub wc: bool,
    pub sort: usize,
    pub grid_sig: String,
    pub slice_wheel: f32,
    pub grid_time: f64,
    /// Géneros incluidos / excluidos (nombres de AniList).
    pub inc: Vec<String>,
    pub exc: Vec<String>,
    /// Menú de señaladores: buscador abierto.
    pub search_open: bool,
    /// Cuándo se movió cada fila con la rueda (mientras se mueve, las portadas no crecen).
    pub row_scroll_t: [f64; 8],
    /// Buscador: cuándo cambió el texto y qué se buscó en WeebCentral (busca solo, un ratito después de escribir).
    pub search_t: f64,
    pub wc_q: String,
}

/// Pestañas de Explorar: 0 todos, 1 favoritos, 2.. estados de AniList.
pub const ESTADOS: [(&str, &str, Color32); 6] = [
    ("LEYENDO", "CURRENT", ORANGE),
    ("RELEYENDO", "REPEATING", Color32::from_rgb(0xb0, 0x5c, 0xff)),
    ("PLANEADO", "PLANNING", Color32::from_rgb(0x4d, 0x7c, 0xff)),
    ("EN PAUSA", "PAUSED", YELLOW),
    ("COMPLETADO", "COMPLETED", Color32::from_rgb(0x1f, 0xb8, 0x5a)),
    ("ABANDONADO", "DROPPED", Color32::from_rgb(0x9a, 0xa0, 0xa8)),
];
const ORDEN: [&str; 4] = ["Última lectura", "Nota", "A → Z", "Capítulos nuevos"];

/// Nombre en castellano de un género de AniList.
pub fn genero_es(g: &str) -> &str {
    crate::sources::genero_es(g)
}

impl App {
    /// Abre Explorar; si ya estaba abierto no repite la animación.
    pub fn open_explore(&mut self, t: f64) {
        if !self.lib.explore {
            self.lib.explore = true;
            self.lib.explore_time = t;
        }
    }

    /// Series ordenadas por última lectura (las que nunca leíste van al final).
    fn recents(&self) -> Vec<usize> {
        let mut idx: Vec<usize> = (0..self.series.len()).collect();
        idx.sort_by_key(|&i| std::cmp::Reverse(self.store.progress.get(&self.series[i].key).map(|p| p.last_read).unwrap_or(0)));
        idx
    }

    fn status_of(&self, i: usize) -> u8 {
        // 0 sin empezar, 1 leyendo, 2 terminado
        let s = &self.series[i];
        match self.store.progress.get(&s.key) {
            None => 0,
            Some(p) if p.finished.len() >= s.chapters.len() => 2,
            Some(_) => 1,
        }
    }

    /// Estado de la lista: el de AniList, o uno deducido de tu progreso.
    pub fn list_status(&self, i: usize) -> &'static str {
        if let Some(e) = self.ani_entry(&self.series[i].key) {
            if let Some((_, code, _)) = ESTADOS.iter().find(|(_, c, _)| *c == e.status) {
                return code;
            }
        }
        match self.status_of(i) {
            1 => "CURRENT",
            2 => "COMPLETED",
            _ => "",
        }
    }

    pub fn series_genres(&self, i: usize) -> Vec<String> {
        self.ani_id(&self.series[i].key).and_then(|id| self.store.genres.get(&id).cloned()).unwrap_or_default()
    }

    fn meta_line(&self, i: usize) -> String {
        let s = &self.series[i];
        match self.store.progress.get(&s.key) {
            Some(p) => {
                let ch = p.chapter.min(s.chapters.len().saturating_sub(1));
                tf!("CAP {} · PÁG {} · {} CAPÍTULOS", "CH {} · PG {} · {} CHAPTERS", s.chapters[ch].number(ch), p.page + 1, s.chapters.len())
            }
            None => tf!("SIN EMPEZAR · {} CAPÍTULOS", "NOT STARTED · {} CHAPTERS", s.chapters.len()),
        }
    }

    /// Dibuja una portada en un paralelogramo (o un color si todavía no cargó).
    fn draw_cover(&self, p: &egui::Painter, i: usize, pts: [Pos2; 4], bounds: Rect, tint: Color32) {
        match self.covers.get(i).and_then(|c| c.as_ref()) {
            Some(c) => image_quad_in(p, c.tex.id(), c.tex.size_vec2(), pts, bounds, tint, c.color),
            None => {
                p.add(Shape::convex_polygon(pts.to_vec(), self.cover_color(i), Stroke::NONE));
            }
        }
    }

    pub fn library_ui(&mut self, ui: &mut egui::Ui) {
        let t = self.time();
        let full = ui.max_rect();
        self.win_w = full.width();
        let aside_w = ui.ctx().animate_value_with_time(Id::new("aside_w"), self.aside_target(), 0.4);
        let main = Rect::from_min_max(full.min, Pos2::new(full.right() - aside_w, full.bottom()));
        let glow = if self.series.is_empty() { ORANGE } else { self.cover_color(self.reading_list().get(self.lib.sel).copied().unwrap_or(0)) };
        animated_bg(&ui.painter_at(full), full, t as f32, glow);
        // la música: un vinilo transparente abajo a la derecha, detrás de las portadas
        if !self.music.queue.is_empty() && !self.music_open && (self.ficha.is_none()) {
            self.vinyl_bg(ui, full, t);
        }

        if self.series.is_empty() {
            self.empty_state(ui, main, t);
        } else {
            self.slices(ui, main, t);
            self.rows(ui, main, t);
            let br = Rect::from_center_size(Pos2::new(main.center().x, main.bottom() - 34.0), Vec2::new(440.0, 42.0));
            if skew_button(ui, br, i18n::tr("VER MÁS · TODOS LOS MANGAS ▼"), INK, WHITE, dela(16.0), Id::new("vermas")).clicked() {
                self.open_explore(t);
            }
            // Explorar sube desde abajo y, al volver, baja
            let k = ease_out(ui.ctx().animate_bool_with_time(Id::new("explore_k"), self.lib.explore, 0.4));
            if k > 0.0 {
                self.explore(ui, main, t, k);
            }
        }
        let aside = Rect::from_min_max(Pos2::new(main.right(), full.top()), full.max);
        self.library_aside(ui, aside, t);
    }

    fn empty_state(&mut self, ui: &mut egui::Ui, main: Rect, _t: f64) {
        let p = ui.painter_at(main);
        let c = main.center();
        let bar = Rect::from_center_size(c - Vec2::new(0.0, 60.0), Vec2::new(main.width() + 80.0, 120.0));
        skew_box(&p, bar, 40.0, INK, Stroke::NONE);
        text(&p, bar.center(), Align2::CENTER_CENTER, i18n::tr("NO ENCONTRÉ MANGAS"), dela(52.0), WHITE);
        let dirs: Vec<String> = self.store.library_dirs.iter().map(|d| d.display().to_string()).collect();
        text(&p, c + Vec2::new(0.0, 30.0), Align2::CENTER_CENTER, &tf!("Busqué en {}", "Looked in {}", dirs.join(", ")), body(18.0), INK);
        text(&p, c + Vec2::new(0.0, 58.0), Align2::CENTER_CENTER, i18n::tr("Cada carpeta adentro es una serie · .cbz, .zip o carpetas de imágenes"), body(14.0), INK);
        let br = Rect::from_center_size(c + Vec2::new(0.0, 120.0), Vec2::new(280.0, 50.0));
        if skew_button(ui, br, i18n::tr("ELEGIR CARPETA (F3)"), ORANGE, INK, dela(18.0), Id::new("pick")).clicked() {
            self.pick_folder();
        }
    }

    /// Lo que estás leyendo (con progreso), de lo último a lo más viejo; si no hay nada, todo.
    fn reading_list(&self) -> Vec<usize> {
        let rec = self.recents();
        let reading: Vec<usize> = rec.iter().copied().filter(|&i| self.store.progress.contains_key(&self.series[i].key)).collect();
        if reading.is_empty() { rec } else { reading }
    }

    fn slices(&mut self, ui: &mut egui::Ui, main: Rect, t: f64) {
        let all = self.reading_list();
        let total_n = all.len();
        if self.lib.sel >= total_n {
            self.lib.sel = 0;
        }
        let area = Rect::from_min_size(main.min + Vec2::new(24.0, 24.0), Vec2::new(main.width() - 24.0 + 30.0, slice_height(main)));
        // ruedita: pasa al siguiente / anterior (la ventana de 5 se corre sola)
        if !self.lib.explore && ui.rect_contains_pointer(area) {
            // un clic de la rueda = un manga (se leen los eventos crudos: la rueda suave los repartía raro)
            let step: i32 = ui.input(|i| {
                let mut s = 0.0f32;
                for e in &i.raw.events {
                    if let egui::Event::MouseWheel { unit, delta, modifiers, .. } = e {
                        if modifiers.ctrl {
                            continue;
                        }
                        let v = -(delta.y + delta.x);
                        match unit {
                            egui::MouseWheelUnit::Point => s += v / 50.0,
                            _ => s += v.signum(),
                        }
                    }
                }
                s.round() as i32
            });
            if step != 0 {
                let ns = (self.lib.sel as i32 + step).clamp(0, total_n as i32 - 1) as usize;
                if ns != self.lib.sel {
                    self.lib.sel = ns;
                    self.lib.sel_time = t;
                }
            }
        }
        // cuántas franjas entran: más en pantallas anchas (cada franja angosta ~130 px)
        let m = ((1.0 + area.width() * 0.45 / 130.0).floor() as usize).clamp(5, 10);
        let start = self.lib.sel.saturating_sub(m / 2).min(total_n.saturating_sub(m));
        let rec: Vec<usize> = all[start..(start + m).min(total_n)].to_vec();
        let n = rec.len();
        let lsel = self.lib.sel - start;
        let p = ui.painter_at(Rect::from_min_max(main.min, Pos2::new(main.right(), area.bottom() + 10.0)));
        let weights: Vec<f32> = (0..n)
            .map(|k| ui.ctx().animate_value_with_time(Id::new(("slice", rec[k])), if k == lsel { (m as f32 - 1.0) * 1.25 } else { 1.0 }, 0.55))
            .collect();
        let total: f32 = weights.iter().sum();
        let span = area.width() + 30.0 * (n as f32 - 1.0);
        let mut x = area.left() - 30.0;
        let mut geo = vec![];
        for k in 0..n {
            let w = span * weights[k] / total;
            geo.push((x, w));
            x += w - 30.0;
        }
        let order: Vec<usize> = (0..n).filter(|&k| k != lsel).chain(std::iter::once(lsel)).collect();
        for &k in &order {
            let (x, w) = geo[k];
            let i = rec[k];
            let (top, bot) = (area.top(), area.bottom());
            let pts = [Pos2::new(x + 60.0, top), Pos2::new(x + w, top), Pos2::new(x + w - 60.0, bot), Pos2::new(x, bot)];
            let bounds = Rect::from_min_max(Pos2::new(x, top), Pos2::new(x + w, bot));
            let on = k == lsel;
            // la elegida usa el banner ancho de AniList si existe (se ve nítido de punta a punta)
            let banner = if on && w > 700.0 { self.banners.get(&self.series[i].key).map(|b| (b.id(), b.size_vec2())) } else { None };
            match banner.or_else(|| self.cover_hd(i)) {
                Some((id, size)) => {
                    // la portada grande aparece sobre la chica (y no de golpe)
                    let k = tex_fade(ui.ctx(), id);
                    if k < 1.0 {
                        self.draw_cover(&p, i, pts, bounds, WHITE);
                    }
                    let lit = glide(ui.ctx(), Id::new(("slice_lit", i)), if on { 255.0 } else { 205.0 }, 12.0);
                    image_quad(&p, id, size, pts, bounds, Color32::from_gray(lit as u8).gamma_multiply(k));
                }
                None => self.draw_cover(&p, i, pts, bounds, WHITE),
            }
            p.add(Shape::closed_line(pts.to_vec(), Stroke::new(3.0, INK)));
            let nsize = (w * 0.32).clamp(26.0, 50.0);
            outlined(&p, Pos2::new(x + 66.0, top + 20.0), Align2::LEFT_TOP, &format!("{:02}", start + k + 1), dela(nsize), WHITE, INK, 2.0);
            let fav = self.store.is_fav(&self.series[i].key);
            if !on {
                let title = format!("{}{}", if fav { "♥ " } else { "" }, self.series[i].title);
                let cx = x + w / 2.0 + 14.0;
                vertical_text(&p, Pos2::new(cx + 3.0, top + 103.0), &title, dela(24.0), INK);
                vertical_text(&p, Pos2::new(cx, top + 100.0), &title, dela(24.0), WHITE);
            }
            // clic para elegir
            let hit = Rect::from_min_max(Pos2::new(x + 30.0, top), Pos2::new(x + w - 30.0, bot));
            let resp = ui.interact(hit, Id::new(("slice_hit", k)), egui::Sense::click());
            if resp.hovered() && !on {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() && !on {
                self.lib.sel = start + k;
                self.lib.sel_time = t;
            }
            if resp.double_clicked() {
                self.continue_series(i);
                return;
            }
        }
        // posición y pista de la ruedita
        if total_n > 1 {
            let mp = ui.painter_at(main);
            let pr = Rect::from_min_size(Pos2::new(area.right() - 210.0, area.bottom() + 6.0), Vec2::new(150.0, 22.0));
            mp.text(pr.right_center(), Align2::RIGHT_CENTER, tf!("{} / {total_n} · rueda ↕ para pasar", "{} / {total_n} · wheel ↕ to scroll", self.lib.sel + 1), body(13.0), INK);
        }
        // franja elegida: flash, barra negra, título que entra de golpe y botones
        let k = lsel;
        if k >= n {
            return;
        }
        let (x, w) = geo[k];
        let i = rec[k];
        let a = (t - self.lib.sel_time) as f32;
        let bot = area.bottom();
        if a < 0.3 {
            let pts = vec![Pos2::new(x + 60.0, area.top()), Pos2::new(x + w, area.top()), Pos2::new(x + w - 60.0, bot), Pos2::new(x, bot)];
            p.add(Shape::convex_polygon(pts, alpha(WHITE, 0.8 * (1.0 - a / 0.3)), Stroke::NONE));
        }
        let slide = (1.0 - ease_out(a / 0.4)) * -(w + 80.0);
        let bar = Rect::from_min_max(Pos2::new(x - 20.0 + slide, bot - 212.0), Pos2::new(x + w + 20.0 + slide, bot - 120.0));
        skew_box(&p, bar, 24.0, INK, Stroke::NONE);
        let s = 1.0 + 1.2 * (1.0 - ease_out_back(((a - 0.2) / 0.5).max(0.0)));
        let ta = ((a - 0.2) / 0.15).clamp(0.0, 1.0);
        if ta > 0.0 {
            text(&p, Pos2::new(x + 70.0, bot - 166.0), Align2::LEFT_CENTER, &self.series[i].title, dela(46.0 * s), alpha(WHITE, ta));
            text(&p, Pos2::new(x + 72.0, bot - 132.0), Align2::LEFT_CENTER, &self.meta_line(i), body(14.0), alpha(ORANGE, ta));
        }
        let fav = self.store.is_fav(&self.series[i].key);
        let started = self.store.progress.contains_key(&self.series[i].key);
        let b1 = Rect::from_min_size(Pos2::new(x + 70.0, bot - 92.0), Vec2::new(170.0, 44.0));
        if skew_button(ui, b1, if started { i18n::tr("▶ CONTINUAR") } else { i18n::tr("▶ EMPEZAR") }, ORANGE, INK, dela(17.0), Id::new("cont")).clicked() {
            self.continue_series(i);
            return;
        }
        let b2 = Rect::from_min_size(Pos2::new(x + 256.0, bot - 92.0), Vec2::new(120.0, 44.0));
        if skew_button(ui, b2, if fav { "♥ FAV" } else { "♡ FAV" }, if fav { INK } else { WHITE }, if fav { ORANGE } else { INK }, dela(17.0), Id::new("fav_sel")).clicked() {
            let key = self.series[i].key.clone();
            self.toggle_fav(&key);
        }
        self.ani_controls(ui, &p, Pos2::new(x + 150.0, area.top() + 26.0), i);
    }

    /// Estado y nota de AniList sobre la franja elegida.
    fn ani_controls(&mut self, ui: &mut egui::Ui, p: &egui::Painter, at: Pos2, i: usize) {
        let key = self.series[i].key.clone();
        let tag = Rect::from_min_size(at, Vec2::new(74.0, 26.0));
        p.rect_filled(tag, 0.0, INK);
        p.text(tag.center(), Align2::CENTER_CENTER, "AniList", body(12.0), WHITE);
        if !self.ani_logged() {
            p.text(Pos2::new(tag.right() + 10.0, tag.center().y), Align2::LEFT_CENTER, i18n::tr("conectá tu cuenta en F3"), body(13.0), WHITE);
            return;
        }
        let Some(e) = self.ani_entry(&key).or_else(|| self.ani_id(&key).map(|_| crate::net::AniEntry::default())) else {
            p.text(Pos2::new(tag.right() + 10.0, tag.center().y), Align2::LEFT_CENTER, i18n::tr("buscando este manga…"), body(13.0), WHITE);
            return;
        };
        const ST: [(&str, &str); 6] = [("CURRENT", "LEYENDO"), ("COMPLETED", "COMPLETADO"), ("PAUSED", "EN PAUSA"), ("DROPPED", "ABANDONADO"), ("PLANNING", "PLANEO LEER"), ("REPEATING", "RELEYENDO")];
        let cur = ST.iter().position(|(k, _)| *k == e.status);
        let label = i18n::tr(cur.map(|c| ST[c].1).unwrap_or("SIN LISTA"));
        let sb = Rect::from_min_size(Pos2::new(tag.right() + 10.0, tag.top() - 2.0), Vec2::new(150.0, 30.0));
        if skew_button(ui, sb, &format!("{label} ▸"), WHITE, INK, body(13.0), Id::new(("ani_st", i))).clicked() {
            self.open_ficha(key.clone(), None);
        }
        for k in 0..10 {
            let br = Rect::from_min_size(Pos2::new(at.x + k as f32 * 19.0, at.y + 38.0), Vec2::new(15.0, 22.0));
            let resp = ui.interact(br, Id::new(("ani_sc", i, k)), egui::Sense::click());
            let on = (k as i64) < e.score;
            skew_box(p, br, 6.0, if on { YELLOW } else if resp.hovered() { WHITE } else { alpha(WHITE, 0.55) }, Stroke::new(2.0, INK));
            if resp.clicked() {
                self.ani_update(&key, None, None, Some(k as i64 + 1));
            }
        }
        let sl = if e.score > 0 { format!("{}/10", e.score) } else { i18n::tr("sin nota").into() };
        outlined(p, Pos2::new(at.x + 196.0, at.y + 49.0), Align2::LEFT_CENTER, &sl, dela(20.0), WHITE, INK, 2.0);
    }

    /// Capítulos de WeebCentral que todavía no leíste.
    pub fn new_chapters(&self, i: usize) -> usize {
        let s = &self.series[i];
        if !s.path.as_os_str().is_empty() {
            return 0;
        }
        match self.store.progress.get(&s.key) {
            Some(p) => s.chapters.len().saturating_sub(p.chapter + 1),
            None => 0,
        }
    }

    fn mini_card(&mut self, ui: &mut egui::Ui, p: &egui::Painter, r: Rect, i: usize, idsalt: (usize, usize)) {
        let pts = skew_points(r, 18.0);
        p.add(Shape::convex_polygon(pts.iter().map(|q| *q + Vec2::splat(4.0)).collect(), INK, Stroke::NONE));
        self.draw_cover(p, i, [pts[0], pts[1], pts[2], pts[3]], r, WHITE);
        p.add(Shape::closed_line(pts.clone(), Stroke::new(2.5, INK)));
        card_title(p, r, &self.series[i].title);
        let fav = self.store.is_fav(&self.series[i].key);
        let hc = r.left_top() + Vec2::new(18.0, 14.0);
        let hresp = ui.interact(Rect::from_center_size(hc, Vec2::splat(22.0)), Id::new(("heart", idsalt)), egui::Sense::click());
        p.circle(hc, 11.0, if fav { ORANGE } else { WHITE }, Stroke::new(2.0, INK));
        p.text(hc, Align2::CENTER_CENTER, if fav { "♥" } else { "♡" }, body(13.0), INK);
        let nn = self.new_chapters(i);
        if nn > 0 {
            let br = Rect::from_min_size(Pos2::new(r.right() - 34.0, r.top() - 10.0), Vec2::new(44.0, 18.0));
            let blink = 0.65 + 0.35 * ((self.time() * 4.0).sin() as f32);
            p.rect_filled(br, 0.0, alpha(ORANGE, blink));
            p.rect_stroke(br, 0.0, Stroke::new(2.0, INK), egui::StrokeKind::Inside);
            p.text(br.center(), Align2::CENTER_CENTER, format!("+{nn}"), body(11.0), INK);
        }
        if hresp.clicked() {
            let key = self.series[i].key.clone();
            self.toggle_fav(&key);
            return;
        }
        let resp = ui.interact(r, Id::new(("card", idsalt)), egui::Sense::click());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.double_clicked() {
            self.continue_series(i);
        } else if resp.clicked() {
            let key = self.series[i].key.clone();
            self.open_ficha(key, None);
        }
    }

    fn rows(&mut self, ui: &mut egui::Ui, main: Rect, t: f64) {
        let all = self.recents();
        let mut nuevos: Vec<usize> = all.iter().copied().filter(|&i| self.new_chapters(i) > 0).collect();
        nuevos.sort_by_key(|&i| std::cmp::Reverse(self.new_chapters(i)));
        let hay_nuevos = !nuevos.is_empty();
        let row0: Vec<usize> = if hay_nuevos { nuevos } else { all.iter().copied().filter(|&i| self.store.progress.contains_key(&self.series[i].key)).collect() };
        let favs: Vec<usize> = all.iter().copied().filter(|&i| self.store.is_fav(&self.series[i].key)).collect();
        let planned: Vec<usize> = all.iter().copied().filter(|&i| self.list_status(i) == "PLANNING").collect();
        let paused: Vec<usize> = all.iter().copied().filter(|&i| self.list_status(i) == "PAUSED").collect();
        let wc_rows = self.wc_rows.clone();
        // filas: las dos de siempre y, si la pantalla es alta, más
        let mut rows: Vec<(&str, Color32, Color32, Option<Vec<usize>>, Option<Vec<crate::net::Trend>>)> = vec![(if hay_nuevos { i18n::tr("SIN LEER") } else { i18n::tr("SEGUÍ LEYENDO") }, ORANGE, INK, Some(row0), None)];
        if !self.trending.is_empty() {
            rows.push((i18n::tr("POPULARES"), INK, WHITE, None, Some(self.trending.clone())));
        } else {
            rows.push((i18n::tr("♥ FAVORITOS"), INK, WHITE, Some(favs.clone()), None));
        }
        // de WeebCentral: recomendaciones con tus géneros, lo recién actualizado y lo nuevo
        let wc_cols = [Color32::from_rgb(0x8a, 0x2b, 0xe2), Color32::from_rgb(0x1f, 0xb8, 0x5a), Color32::from_rgb(0x00, 0x8c, 0xb4)];
        for (k, (name, items)) in wc_rows.iter().enumerate() {
            let items: Vec<crate::net::Trend> = items.iter().filter(|it| !self.in_library(&it.url)).cloned().collect();
            if !items.is_empty() {
                rows.push((crate::i18n::tr(crate::sources::row_label(name.as_str()).0), wc_cols[k % 3], WHITE, None, Some(items)));
            }
        }
        if !self.trending.is_empty() && !favs.is_empty() {
            rows.push((i18n::tr("♥ FAVORITOS"), Color32::from_rgb(0xe2, 0x3e, 0x57), WHITE, Some(favs.clone()), None));
        }
        if !planned.is_empty() {
            rows.push((i18n::tr("PARA LEER"), Color32::from_rgb(0x4d, 0x7c, 0xff), WHITE, Some(planned), None));
        }
        if !paused.is_empty() {
            rows.push((i18n::tr("EN PAUSA"), YELLOW, INK, Some(paused), None));
        }
        let sr = row_scale(main);
        let top = main.top() + 24.0 + slice_height(main) + 26.0;
        let room = (main.bottom() - 70.0 - top) / (140.0 * sr);
        rows.truncate((room.floor() as usize).clamp(1, 6));
        let (cw, ch, gap) = (80.0 * sr, 108.0 * sr, 16.0 * sr);
        for (ri, (name, bg, fg, list, web)) in rows.into_iter().enumerate() {
            let y = top + ri as f32 * 140.0 * sr;
            let use_trend = list.is_none();
            let list = list.unwrap_or_default();
            let web = web.unwrap_or_default();
            let ranked = name == crate::i18n::tr("POPULARES");
            let sub = i18n::tr("rueda para ver más →");
            let lab = Rect::from_min_size(Pos2::new(main.left() + 24.0, y + 30.0 * sr), Vec2::new(200.0, 56.0));
            let p = ui.painter_at(main);
            skew_box(&p, lab, 14.0, bg, Stroke::NONE);
            p.text(lab.left_center() + Vec2::new(14.0, -8.0), Align2::LEFT_CENTER, name, dela(16.0), fg);
            p.text(lab.left_center() + Vec2::new(14.0, 14.0), Align2::LEFT_CENTER, sub, body(11.0), fg);
            // sincronizado: lo que dejaste a medias en el celu y acá no está (archivos tuyos)
            if ri == 0 {
                let remote = self.sync_remote_items();
                if let Some(first) = remote.first() {
                    let b = Rect::from_min_size(Pos2::new(lab.left() + 6.0, lab.bottom() + 8.0), Vec2::new(188.0, 30.0));
                    let label = if remote.len() == 1 { tf!("EN EL CELU · {}", "ON YOUR PHONE · {}", short_t(&first.title, 10)) } else { tf!("{} EN EL CELU · TRAER", "{} ON YOUR PHONE · GET", remote.len()) };
                    if skew_button(ui, b, &label, WHITE, INK, body(11.0), Id::new("lib_remote")).clicked() {
                        let s = first.clone();
                        self.sync_bring(&s);
                    }
                }
            }
            let strip = Rect::from_min_max(Pos2::new(lab.right() + 20.0, y + 8.0), Pos2::new(main.right() - 10.0, y + 8.0 + ch + 16.0));
            let sp = ui.painter_at(strip);
            let count = if use_trend { web.len() } else { list.len() };
            if count == 0 {
                sp.text(strip.left_center(), Align2::LEFT_CENTER, i18n::tr("Tocá ♡ en cualquier portada para guardarla acá"), body(15.0), INK);
                continue;
            }
            let content = count as f32 * (cw + gap);
            if ui.rect_contains_pointer(strip) {
                let d = ui.input(|i| i.smooth_scroll_delta);
                if d.y != 0.0 || d.x != 0.0 {
                    self.lib.row_scroll_t[ri.min(7)] = t;
                }
                self.lib.row_off[ri] = (self.lib.row_off[ri] - d.y - d.x).clamp(0.0, (content - strip.width() + 40.0).max(0.0));
            }
            // mientras la fila se mueve con la rueda, ninguna portada crece (si no, saltan una tras otra)
            let still = t - self.lib.row_scroll_t[ri.min(7)] > 0.35;
            let off = self.lib.row_off[ri];
            let pointer = ui.input(|i| i.pointer.hover_pos());
            // portadas que crecen al pasar el mouse (las agrandadas se dibujan encima)
            let mut grown: Vec<(f32, usize, Rect)> = vec![];
            for k in 0..count {
                // en píxeles enteros: si no, al mover la fila el texto "tiembla" contra la portada
                let ppp = ui.ctx().pixels_per_point();
                let x = ((strip.left() + 10.0 + k as f32 * (cw + gap) - off) * ppp).round() / ppp;
                if x > strip.right() || x + cw < strip.left() {
                    continue;
                }
                let r = Rect::from_min_size(Pos2::new(x, (strip.top() + 6.0).round()), Vec2::new(cw.round(), ch.round()));
                // solo crece si está entera adentro de la fila (las cortadas en el borde no)
                let inside = r.left() >= strip.left() - 1.0 && r.right() <= strip.right() + 1.0;
                let over = still && inside && pointer.is_some_and(|q| r.contains(q) && strip.contains(q));
                let h = ui.ctx().animate_bool_with_time(Id::new(("grow", name, k)), over, 0.16);
                if h > 0.01 {
                    grown.push((h, k, r));
                    continue;
                }
                if use_trend {
                    self.trend_card(ui, &sp, r, &web[k], k, ranked, ri);
                } else {
                    self.mini_card(ui, &sp, r, list[k], (ri, k));
                }
            }
            grown.sort_by(|a, b| a.0.total_cmp(&b.0));
            let bigp = ui.painter_at(Rect::from_min_max(Pos2::new(strip.left() - 30.0, main.top()), Pos2::new(strip.right(), main.bottom())));
            for (h, k, r) in grown {
                let e = ease_out_back(h);
                let sc = 1.0 + 0.38 * e;
                let size = r.size() * sc;
                let big = Rect::from_min_size(Pos2::new(r.center().x - size.x / 2.0, r.bottom() - size.y + 4.0 * e), size);
                WRAP_TITLES.store(h > 0.97, std::sync::atomic::Ordering::Relaxed);
                if use_trend {
                    self.trend_card(ui, &bigp, big, &web[k], k, ranked, ri);
                } else {
                    self.mini_card(ui, &bigp, big, list[k], (ri, k));
                }
            WRAP_TITLES.store(false, std::sync::atomic::Ordering::Relaxed);
            }
        }
    }

    /// Tarjeta de "Populares". Si viene de WeebCentral la agrega o la abre; si viene de AniList la busca.
    fn trend_card(&mut self, ui: &mut egui::Ui, p: &egui::Painter, r: Rect, it: &crate::net::Trend, k: usize, ranked: bool, row: usize) {
        let it = it.clone();
        let pts = skew_points(r, 18.0);
        p.add(Shape::convex_polygon(pts.iter().map(|q| *q + Vec2::splat(4.0)).collect(), INK, Stroke::NONE));
        match self.url_texture(&it.cover) {
            Some((id, size)) => image_quad_in(p, id, size, [pts[0], pts[1], pts[2], pts[3]], r, WHITE, MENU),
            None => {
                p.add(Shape::convex_polygon(pts.clone(), MENU, Stroke::NONE));
            }
        }
        p.add(Shape::closed_line(pts, Stroke::new(2.5, INK)));
        card_title(p, r, &it.title);
        let tag = Rect::from_min_size(Pos2::new(r.right() - 30.0, r.top() - 10.0), Vec2::new(36.0, 18.0));
        let inl = !it.url.is_empty() && self.in_library(&it.url);
        if inl || ranked {
            p.rect_filled(tag, 0.0, if inl { INK } else if k < 3 { YELLOW } else { WHITE });
            p.rect_stroke(tag, 0.0, Stroke::new(2.0, INK), egui::StrokeKind::Inside);
            p.text(tag.center(), Align2::CENTER_CENTER, if inl { "✓".to_string() } else { format!("#{}", k + 1) }, body(11.0), if inl { WHITE } else { INK });
        }
        let resp = ui.interact(r, Id::new(("trend", row, k)), egui::Sense::click());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            if it.url.is_empty() {
                self.open_sources(Some(it.title.clone()));
            } else if inl {
                self.open_ficha(it.url.clone(), None);
            } else {
                self.open_ficha(it.url.clone(), Some(crate::net::WcItem { title: it.title.clone(), url: it.url.clone(), cover: it.cover.clone() }));
            }
        }
    }

    fn explore(&mut self, ui: &mut egui::Ui, main: Rect, t: f64, a: f32) {
        let r = main.translate(Vec2::new(0.0, (1.0 - a) * main.height()));
        let p = ui.painter_at(main);
        animated_bg(&p, r, t as f32, ORANGE);
        let head = Rect::from_min_size(r.min, Vec2::new(r.width(), 96.0));
        p.rect_filled(head, 0.0, INK);
        let q = self.lib.search.trim().to_lowercase();
        let tr = text(&p, head.left_center() + Vec2::new(30.0, 0.0), Align2::LEFT_CENTER, if q.is_empty() { i18n::tr("EXPLORAR") } else { i18n::tr("BUSCAR") }, dela(40.0), WHITE);
        let base: Vec<usize> = (0..self.series.len())
            .filter(|&i| q.is_empty() || self.series[i].title.to_lowercase().contains(&q))
            .filter(|&i| {
                let g = self.series_genres(i);
                self.lib.inc.iter().all(|x| g.contains(x)) && !self.lib.exc.iter().any(|x| g.contains(x))
            })
            .collect();
        let statuses: Vec<&str> = (0..self.series.len()).map(|i| self.list_status(i)).collect();
        let tab_ok = |f: usize, i: usize| match f {
            0 => true,
            1 => self.store.is_fav(&self.series[i].key),
            k => statuses[i] == ESTADOS[k - 2].1,
        };
        let counts: Vec<usize> = (0..8).map(|f| base.iter().filter(|&&i| tab_ok(f, i)).count()).collect();
        let mut list: Vec<usize> = base.iter().copied().filter(|&i| tab_ok(self.lib.filter, i)).collect();
        match self.lib.sort {
            1 => list.sort_by_key(|&i| std::cmp::Reverse(self.ani_entry(&self.series[i].key).map(|e| e.score).unwrap_or(0))),
            2 => list.sort_by(|&a, &b| crate::library::natural_cmp(&self.series[a].title, &self.series[b].title)),
            3 => list.sort_by_key(|&i| std::cmp::Reverse(self.new_chapters(i))),
            _ => list.sort_by_key(|&i| std::cmp::Reverse(self.store.progress.get(&self.series[i].key).map(|p| p.last_read).unwrap_or(0))),
        }
        // pestañas: tu biblioteca y una por cada fuente instalada (las que no entran, en "+N")
        let mut tx = tr.right() + 30.0;
        let room_right = head.right() - 170.0;
        let narrow_head = room_right - tx < 460.0;
        let srcs = crate::sources::installed();
        let cur_src = crate::sources::by_id(&self.src.q.src).map(|s| s.id).unwrap_or_default();
        let mut tabs: Vec<(String, Option<String>)> = vec![(if narrow_head { tf!("MÍOS · {}", "MINE · {}", self.series.len()) } else { tf!("TU BIBLIOTECA · {}", "YOUR LIBRARY · {}", self.series.len()) }, None)];
        for s in &srcs {
            tabs.push((s.name.to_uppercase(), Some(s.id.clone())));
        }
        let tab_w = |n: &str| n.chars().count() as f32 * 10.0 + 40.0;
        let all_w: f32 = tabs.iter().map(|(n, _)| tab_w(n) + 12.0).sum();
        let mut pick: Option<Option<String>> = None;
        if all_w <= room_right - tx || srcs.len() <= 1 {
            // entran todas: una pestaña por fuente
            for (k, (name, id)) in tabs.iter().enumerate() {
                let on = match id {
                    None => !self.lib.wc,
                    Some(i) => self.lib.wc && *i == cur_src,
                };
                let w = tab_w(name);
                let br = Rect::from_min_size(Pos2::new(tx, head.center().y - 19.0), Vec2::new(w, 38.0));
                if skew_button(ui, br, name, if on { ORANGE } else { INK }, if on { INK } else { WHITE }, body(14.0), Id::new(("exptab", k))).clicked() {
                    pick = Some(id.clone());
                }
                tx += w + 12.0;
            }
        } else {
            // no entran: tu biblioteca + una sola pestaña con la fuente de ahora (tocarla otra vez pasa a la siguiente)
            let (lib_name, _) = &tabs[0];
            let w = tab_w(lib_name);
            let br = Rect::from_min_size(Pos2::new(tx, head.center().y - 19.0), Vec2::new(w, 38.0));
            if skew_button(ui, br, lib_name, if !self.lib.wc { ORANGE } else { INK }, if !self.lib.wc { INK } else { WHITE }, body(14.0), Id::new(("exptab", 0))).clicked() {
                pick = Some(None);
            }
            tx += w + 12.0;
            let pos = srcs.iter().position(|s| s.id == cur_src).unwrap_or(0);
            let room = (room_right - tx).max(80.0);
            let max_chars = ((room - 40.0) / 10.0).max(4.0) as usize;
            let mut name = srcs[pos].name.to_uppercase();
            if name.chars().count() + 2 > max_chars {
                name = name.chars().take(max_chars.saturating_sub(3)).collect::<String>() + "…";
            }
            let label = format!("{name} ▸");
            let w = tab_w(&label).min(room);
            let br = Rect::from_min_size(Pos2::new(tx, head.center().y - 19.0), Vec2::new(w, 38.0));
            let on = self.lib.wc;
            if skew_button(ui, br, &label, if on { ORANGE } else { INK }, if on { INK } else { WHITE }, body(14.0), Id::new("exptab_src")).clicked() {
                pick = Some(Some(if on { srcs[(pos + 1) % srcs.len()].id.clone() } else { srcs[pos].id.clone() }));
            }
        }
        if srcs.is_empty() && !narrow_head {
            let br = Rect::from_min_size(Pos2::new(tx, head.center().y - 19.0), Vec2::new(190.0, 38.0));
            if skew_button(ui, br, i18n::tr("+ AGREGAR FUENTES"), WHITE, INK, body(14.0), Id::new("exptab_add")).clicked() {
                self.open_settings_tab(5);
            }
        }
        match pick {
            Some(None) => self.lib.wc = false,
            Some(Some(id)) => {
                self.lib.wc = true;
                if id != cur_src {
                    self.src = crate::ui_sources::SourcesState { q: crate::net::WcQuery { src: id, ..Default::default() }, ..Default::default() };
                }
            }
            None => {}
        }
        let vb = Rect::from_min_size(Pos2::new(head.right() - 160.0, head.center().y - 20.0), Vec2::new(130.0, 40.0));
        if skew_button(ui, vb, i18n::tr("▲ VOLVER"), ORANGE, INK, body(15.0), Id::new("volver")).clicked() {
            self.lib.explore = false;
            self.lib.search.clear();
            self.ficha = None;
        }
        if self.lib.wc {
            let body_r = Rect::from_min_max(Pos2::new(r.left(), head.bottom()), r.max);
            self.wc_tab(ui, body_r, head.bottom() + 24.0, t);
            return;
        }
        let count = if q.is_empty() { tf!("{} series", "{} series", list.len()) } else { tf!("{} resultados para “{}”", "{} results for “{}”", list.len(), self.lib.search.trim()) };
        // pestañas de estado (como en AniList)
        let mut fx = r.left() + 30.0;
        let tabs: Vec<(String, Color32)> = std::iter::once((i18n::tr("TODOS").to_string(), WHITE)).chain(std::iter::once(("♥".to_string(), WHITE))).chain(ESTADOS.iter().map(|(n, _, c)| (crate::i18n::tr(n).to_string(), *c))).collect();
        // si no entran todas, las que no están elegidas muestran solo el número (con su color)
        let full_w: f32 = tabs.iter().enumerate().map(|(k, (n, _))| format!("{n} {}", counts[k]).chars().count() as f32 * if self.lib.filter == k { 11.5 } else { 8.6 } + 38.0).sum();
        let compact = full_w > r.width() - 60.0;
        for (k, (name, col)) in tabs.iter().enumerate() {
            let on = self.lib.filter == k;
            let label = if compact && !on && k > 1 { format!("{}", counts[k]) } else { format!("{name} {}", counts[k]) };
            let w = label.chars().count() as f32 * if on { 11.5 } else { 8.6 } + 28.0;
            // la elegida crece y las demás se corren, sin saltos
            let w = glide(ui.ctx(), Id::new(("flt_w", k)), w, 18.0);
            let h = glide(ui.ctx(), Id::new(("flt_h", k)), if on { 52.0 } else { 40.0 }, 18.0);
            let fr = Rect::from_min_size(Pos2::new(fx, head.bottom() + 18.0 + 52.0 - h), Vec2::new(w, h));
            if on {
                skew_box(&p, fr.translate(Vec2::splat(6.0)), 12.0, INK, Stroke::NONE);
            }
            if skew_button(ui, fr, &label, *col, INK, dela(if on { 15.0 } else { 11.5 }), Id::new(("flt", k))).clicked() {
                self.lib.filter = k;
            }
            fx += w + 10.0;
        }
        // orden + resumen
        let oy = head.bottom() + 84.0;
        text(&p, Pos2::new(r.left() + 30.0, oy + 15.0), Align2::LEFT_CENTER, i18n::tr("Ordenar:"), body(14.0), INK);
        let mut ox = r.left() + 104.0;
        for (k, name) in ORDEN.iter().map(|n| i18n::tr(n)).enumerate() {
            let on = self.lib.sort == k;
            let w = name.chars().count() as f32 * 8.0 + 30.0;
            if skew_button(ui, Rect::from_min_size(Pos2::new(ox, oy), Vec2::new(w, 30.0)), name, if on { INK } else { WHITE }, if on { WHITE } else { INK }, body(13.0), Id::new(("ord", k))).clicked() {
                self.lib.sort = k;
            }
            ox += w + 10.0;
        }
        let gsum: Vec<String> = self.lib.inc.iter().map(|g| genero_es(g).to_string()).chain(self.lib.exc.iter().map(|g| tf!("sin {}", "no {}", genero_es(g)))).collect();
        let summary = if gsum.is_empty() { count.clone() } else { format!("{} · {}", list.len(), gsum.join(" + ")) };
        text(&p, Pos2::new(r.right() - 30.0, oy + 15.0), Align2::RIGHT_CENTER, &summary, body(14.0), INK);
        if !q.is_empty() {
            let label = tf!("Buscar “{}” en {} →", "Search “{}” in {} →", self.lib.search.trim(), self.src_name());
            let w = label.chars().count() as f32 * 8.0 + 40.0;
            let br = Rect::from_min_size(Pos2::new(r.right() - w - 30.0, head.bottom() + 20.0), Vec2::new(w, 34.0));
            if skew_button(ui, br, &label, ORANGE, INK, body(14.0), Id::new("to_wc")).clicked() {
                self.src.query = self.lib.search.trim().to_string();
                self.lib.wc = true;
                self.wc_search();
            }
        }
        // al buscar, también busca en WeebCentral (un ratito después de dejar de escribir)
        let qs = self.lib.search.trim().to_string();
        if qs.chars().count() >= 2 && qs != self.lib.wc_q && t - self.lib.search_t > 0.7 {
            self.lib.wc_q = qs.clone();
            self.src.query = qs.clone();
            self.wc_search();
        }
        if qs.is_empty() {
            self.lib.wc_q.clear();
        }
        let wc_items: Vec<crate::net::WcItem> = if !qs.is_empty() && self.lib.wc_q == qs {
            match &self.src.results {
                Some(Ok(v)) => v.iter().filter(|it| !self.in_library(&it.url)).take(24).cloned().collect(),
                _ => vec![],
            }
        } else {
            vec![]
        };
        let wc_loading = !qs.is_empty() && self.src.loading;
        // grilla con scroll
        let grid = Rect::from_min_max(Pos2::new(r.left() + 30.0, head.bottom() + 108.0), Pos2::new(r.right() - 20.0, r.bottom() - 10.0));
        let cols = ((grid.width() / 160.0).floor() as usize).clamp(4, 8);
        let cw = ((grid.width() - 20.0) / cols as f32) - 16.0;
        let chh = cw * 1.45;
        let below = 44.0;
        let sig = format!("{}|{}|{:?}|{:?}|{}|{}", self.lib.filter, self.lib.sort, self.lib.inc, self.lib.exc, q, self.lib.explore_time);
        if sig != self.lib.grid_sig {
            self.lib.grid_sig = sig;
            self.lib.grid_time = t + 0.15;
        }
        let grid_time = self.lib.grid_time;
        ui.scope_builder(egui::UiBuilder::new().max_rect(grid), |ui| {
            egui::ScrollArea::vertical().id_salt(("explore_scroll", self.lib.grid_sig.clone())).show(ui, |ui| {
                ui.set_width(grid.width() - 14.0);
                let rows = list.len().div_ceil(cols);
                let wc_rows = wc_items.len().div_ceil(cols);
                let wc_h = if wc_items.is_empty() && !wc_loading { 0.0 } else { 70.0 + wc_rows as f32 * (chh + 30.0) };
                let (rect, _) = ui.allocate_exact_size(Vec2::new(grid.width() - 14.0, rows as f32 * (chh + 22.0 + below) + 46.0 + wc_h), egui::Sense::hover());
                let p = ui.painter_at(ui.clip_rect());
                let pointer = ui.input(|i| i.pointer.hover_pos()).filter(|q| ui.clip_rect().contains(*q));
                let mut grown: Vec<(f32, usize, usize, Rect)> = vec![];
                for (k, &i) in list.iter().enumerate() {
                    let (row, col) = (k / cols, k % cols);
                    let base = Rect::from_min_size(rect.min + Vec2::new(10.0 + col as f32 * (cw + 16.0), 40.0 + row as f32 * (chh + 22.0 + below)), Vec2::new(cw, chh));
                    if !ui.clip_rect().intersects(base.expand2(Vec2::new(0.0, below + 40.0))) {
                        continue;
                    }
                    // entrada escalonada: suben y aparecen una tras otra
                    let e = ease_out((((t - grid_time) as f32) - (k.min(40) as f32) * 0.03) / 0.4).clamp(0.0, 1.0);
                    if e < 1.0 {
                        ui.ctx().request_repaint();
                    }
                    if e <= 0.0 {
                        continue;
                    }
                    let cr = base.translate(Vec2::new(-(1.0 - e) * 30.0, (1.0 - e) * 50.0));
                    // debajo: capítulo, nota y progreso
                    let s = &self.series[i];
                    let total = s.chapters.len();
                    let ani = self.ani_entry(&s.key);
                    let cur = self.store.progress.get(&s.key).map(|p| p.chapter.min(total.saturating_sub(1))).map(|c| s.chapters[c].number(c)).or_else(|| ani.as_ref().filter(|e| e.progress > 0).map(|e| e.progress.to_string()));
                    let line = match cur {
                        Some(c) => tf!("cap {c} de {total}", "ch {c} of {total}"),
                        None => tf!("{total} capítulo{}", "{total} chapter{}", if total == 1 { "" } else { "s" }),
                    };
                    let ty = cr.bottom() + 12.0;
                    p.text(Pos2::new(cr.left(), ty), Align2::LEFT_TOP, line, body(12.0), alpha(INK, e));
                    let score = ani.map(|e| e.score).unwrap_or(0);
                    if score > 0 {
                        p.text(Pos2::new(cr.right(), ty), Align2::RIGHT_TOP, format!("★ {score}"), body(12.0), alpha(INK, e));
                    }
                    let done = self.store.progress.get(&s.key).map(|p| p.finished.len()).unwrap_or(0) as f32;
                    let bar = Rect::from_min_size(Pos2::new(cr.left(), ty + 20.0), Vec2::new(cw - 6.0, 7.0));
                    p.rect_filled(bar, 0.0, WHITE);
                    p.rect_filled(Rect::from_min_size(bar.min, Vec2::new(bar.width() * (done / total.max(1) as f32).min(1.0), bar.height())), 0.0, ORANGE);
                    p.rect_stroke(bar, 0.0, Stroke::new(1.5, INK), egui::StrokeKind::Outside);
                    // al pasar el mouse crece y se dibuja encima
                    let over = pointer.is_some_and(|q| base.contains(q)) && e >= 1.0;
                    let h = ui.ctx().animate_bool_with_time(Id::new(("egrow", k)), over, 0.16);
                    if h > 0.01 {
                        grown.push((h, k, i, cr));
                    } else {
                        self.explore_card(ui, &p, cr, i, k, statuses[i]);
                    }
                }
                grown.sort_by(|a, b| a.0.total_cmp(&b.0));
                for (h, k, i, cr) in grown {
                    let sc = 1.0 + 0.16 * ease_out_back(h);
                    let big = Rect::from_center_size(cr.center() - Vec2::new(0.0, 10.0 * h), cr.size() * sc);
                    self.explore_card(ui, &p, big, i, k, statuses[i]);
                }
                // resultados de WeebCentral, abajo de los tuyos
                if !wc_items.is_empty() || wc_loading {
                    let y0 = rect.top() + rows as f32 * (chh + 22.0 + below) + 46.0;
                    let hr = Rect::from_min_size(Pos2::new(rect.left() + 10.0, y0), Vec2::new(300.0, 34.0));
                    skew_box(&p, hr, 10.0, INK, Stroke::NONE);
                    let lab = if wc_loading && wc_items.is_empty() { tf!("EN {} · buscando…", "IN {} · searching…", self.src_name().to_uppercase()) } else { tf!("EN {} · {}", "IN {} · {}", self.src_name().to_uppercase(), wc_items.len()) };
                    p.text(hr.center(), Align2::CENTER_CENTER, lab, dela(14.0), WHITE);
                    for (k, it) in wc_items.iter().enumerate() {
                        let (row, col) = (k / cols, k % cols);
                        let cr = Rect::from_min_size(Pos2::new(rect.left() + 10.0 + col as f32 * (cw + 16.0), y0 + 56.0 + row as f32 * (chh + 30.0)), Vec2::new(cw, chh));
                        if !ui.clip_rect().intersects(cr) {
                            continue;
                        }
                        self.wc_card(&p, cr, it, false);
                        let resp = ui.interact(cr, Id::new(("ex_wc", k)), egui::Sense::click());
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            p.add(Shape::closed_line(skew_points(cr.expand(5.0), 18.0), Stroke::new(3.0, ORANGE)));
                        }
                        if resp.clicked() {
                            self.open_ficha(it.url.clone(), Some(it.clone()));
                        }
                    }
                }
            });
        });
        if list.is_empty() && qs.is_empty() {
            text(&p, grid.left_top() + Vec2::new(0.0, 40.0), Align2::LEFT_TOP, i18n::tr("Nada en tu biblioteca… probá en una fuente de arriba"), dela(26.0), INK);
        }
    }

    fn explore_card(&mut self, ui: &mut egui::Ui, p: &egui::Painter, cr: Rect, i: usize, k: usize, st: &str) {
        self.mini_card(ui, p, cr, i, (9, k));
        if self.ficha.as_ref().is_some_and(|f| f.key == self.series[i].key) {
            p.add(Shape::closed_line(skew_points(cr.expand(6.0), 18.0), Stroke::new(4.0, ORANGE)));
        }
        if let Some((n, _, c)) = ESTADOS.iter().find(|(_, code, _)| *code == st) {
            let n = &crate::i18n::tr(n);
            let tag = Rect::from_min_size(Pos2::new(cr.left() + 34.0, cr.top() - 9.0), Vec2::new(n.chars().count() as f32 * 7.0 + 12.0, 18.0));
            p.rect_filled(tag, 0.0, *c);
            p.rect_stroke(tag, 0.0, Stroke::new(2.0, INK), egui::StrokeKind::Inside);
            p.text(tag.center(), Align2::CENTER_CENTER, *n, body(10.0), INK);
        }
    }

    pub fn library_aside(&mut self, ui: &mut egui::Ui, r: Rect, t: f64) {
        if self.rail_mode() {
            return self.library_rail(ui, r, t);
        }
        let p = ui.painter_at(r);
        p.rect_filled(r, 0.0, WHITE);
        p.rect_filled(Rect::from_min_size(r.min, Vec2::new(6.0, r.height())), 0.0, INK);
        if r.width() < 200.0 {
            let resp = ui.interact(r, Id::new("aside_open"), egui::Sense::click());
            text(&p, Pos2::new(r.center().x + 3.0, r.top() + 34.0), Align2::CENTER_CENTER, "«", dela(20.0), INK);
            vertical_text(&p, Pos2::new(r.center().x + 10.0, r.top() + 64.0), i18n::tr("MENÚ · CTRL+R"), dela(14.0), INK);
            if resp.clicked() {
                self.store.menu_open = true;
                self.mark_dirty();
            }
            return;
        }
        let inner = Rect::from_min_max(r.min + Vec2::new(26.0, 22.0), r.max - Vec2::new(20.0, 18.0));
        if self.ficha.is_some() && !self.ficha_inline() {
            self.ficha_panel(ui, &p, inner, t);
            return;
        }
        if self.music_open {
            self.music_panel(ui, &p, inner, t);
            return;
        }
        // buscador
        let sb = Rect::from_min_size(inner.min, Vec2::new(inner.width(), 40.0));
        skew_box(&p, sb, 8.0, MENU2, Stroke::new(2.0, INK));
        p.text(sb.left_center() + Vec2::new(14.0, 0.0), Align2::LEFT_CENTER, "⌕", body(18.0), INK);
        let te = egui::TextEdit::singleline(&mut self.lib.search)
            .hint_text(i18n::tr("Buscar… Ctrl+F"))
            .frame(egui::Frame::NONE)
            .font(body(15.0))
            .text_color(INK)
            .id(Id::new("search"));
        let out = ui.put(sb.shrink2(Vec2::new(16.0, 8.0)).translate(Vec2::new(16.0, 0.0)), te);
        if ui.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::F)) {
            out.request_focus();
        }
        // Enter en el buscador: si estás viendo WeebCentral, busca ahí
        if out.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && ((self.lib.explore && self.lib.wc) || self.screen == crate::Screen::Sources) && !self.lib.search.trim().is_empty() {
            self.src.query = self.lib.search.trim().to_string();
            self.wc_search();
        }
        if out.changed() && !self.lib.search.trim().is_empty() && (!self.lib.explore || self.screen != crate::Screen::Library) {
            self.screen = crate::Screen::Library;
            self.open_explore(t);
            self.lib.filter = 0;
        }

        // navegación
        let mut y = inner.top() + 58.0;
        let nav = [(i18n::tr("Biblioteca"), format!("{}", self.series.len()), !self.lib.explore), (i18n::tr("Explorar"), "todo".to_string(), self.lib.explore)];
        for (k, (name, meta, on)) in nav.iter().enumerate() {
            let nr = Rect::from_min_size(Pos2::new(inner.left(), y), Vec2::new(inner.width(), 38.0));
            let resp = ui.interact(nr, Id::new(("nav", k)), egui::Sense::click());
            let fill = if *on { ORANGE } else if resp.hovered() { INK } else { Color32::TRANSPARENT };
            let fg = if resp.hovered() && !*on { WHITE } else { INK };
            let (fill, fg) = (glide_color(ui.ctx(), Id::new(("nav_c", k)), fill), glide_color(ui.ctx(), Id::new(("nav_f", k)), fg));
            p.rect_filled(nr, 0.0, fill);
            p.text(nr.left_center() + Vec2::new(12.0, 0.0), Align2::LEFT_CENTER, *name, dela(17.0), fg);
            p.text(nr.right_center() - Vec2::new(12.0, 0.0), Align2::RIGHT_CENTER, meta, body(12.0), fg);
            if resp.clicked() {
                match k {
                    0 => {
                        self.screen = crate::Screen::Library;
                        self.lib.explore = false;
                    }
                    1 => {
                        self.screen = crate::Screen::Library;
                        self.open_explore(t);
                    }
                    _ => {}
                }
            }
            y += 40.0;
        }
        // en Explorar la ficha entra acá abajo: los géneros (o filtros) quedan en una línea y debajo la sinopsis
        if self.ficha.is_some() && self.ficha_inline() {
            let hr = Rect::from_min_size(Pos2::new(inner.left(), y + 10.0), Vec2::new(inner.width(), 30.0));
            let resp = ui.interact(hr, Id::new("genres_fold"), egui::Sense::click());
            p.rect_filled(hr, 0.0, if resp.hovered() { INK } else { MENU2 });
            let fg = if resp.hovered() { WHITE } else { INK };
            let what = if self.lib.wc { i18n::tr("FILTROS") } else { i18n::tr("GÉNEROS") };
            let n = if self.lib.wc { self.src.q.include.len() + self.src.q.exclude.len() + self.src.q.types.len() } else { self.lib.inc.len() + self.lib.exc.len() };
            p.text(hr.left_center() + Vec2::new(10.0, 0.0), Align2::LEFT_CENTER, format!("▸ {what}{}", if n > 0 { format!(" · {n}") } else { String::new() }), dela(13.0), fg);
            p.text(hr.right_center() - Vec2::new(10.0, 0.0), Align2::RIGHT_CENTER, "abrir", body(12.0), fg);
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                self.ficha = None;
                return;
            }
            let fr = Rect::from_min_max(Pos2::new(inner.left(), hr.bottom() + 16.0), inner.max);
            p.rect_filled(Rect::from_min_size(Pos2::new(inner.left(), hr.bottom() + 7.0), Vec2::new(inner.width(), 3.0)), 0.0, INK);
            self.ficha_panel(ui, &p, fr, t);
            return;
        }
        let panel = Rect::from_min_max(Pos2::new(inner.left(), y + 14.0), Pos2::new(inner.right(), inner.bottom() - 166.0));
        let in_src_wc = self.screen == crate::Screen::Sources && self.src.tab == 1;
        if (self.lib.explore && self.lib.wc && self.screen == crate::Screen::Library) || in_src_wc {
            self.wc_filter_panel(ui, &p, panel, t);
        } else if self.lib.explore && self.screen == crate::Screen::Library {
            self.genre_panel(ui, &p, panel);
        } else {
            // estados de AniList: atajos a Explorar con esa pestaña
            p.text(Pos2::new(panel.left() + 4.0, panel.top()), Align2::LEFT_TOP, i18n::tr("MI LISTA"), dela(15.0), INK);
            let mut yy = panel.top() + 28.0;
            for (k, (name, code, col)) in ESTADOS.iter().enumerate() {
                let name = crate::i18n::tr(name);
                let n = (0..self.series.len()).filter(|&i| self.list_status(i) == *code).count();
                let lr = Rect::from_min_size(Pos2::new(panel.left(), yy), Vec2::new(panel.width(), 30.0));
                let resp = ui.interact(lr, Id::new(("estado", k)), egui::Sense::click());
                p.rect_filled(lr, 0.0, glide_color(ui.ctx(), Id::new(("est_c", k)), if resp.hovered() { INK } else { Color32::TRANSPARENT }));
                let fg = glide_color(ui.ctx(), Id::new(("est_f", k)), if resp.hovered() { WHITE } else { INK });
                p.rect_filled(Rect::from_min_size(lr.min, Vec2::new(6.0, lr.height())), 0.0, *col);
                p.text(lr.left_center() + Vec2::new(16.0, 0.0), Align2::LEFT_CENTER, name, body(14.0), fg);
                p.text(lr.right_center() - Vec2::new(10.0, 0.0), Align2::RIGHT_CENTER, n.to_string(), body(14.0), fg);
                if resp.clicked() {
                    self.screen = crate::Screen::Library;
                    self.lib.wc = false;
                    self.open_explore(t);
                    self.lib.filter = k + 2;
                }
                yy += 32.0;
            }
        }
        let _ = t;
    }
}

impl App {
    /// Lista de géneros (en el menú de la derecha, dentro de Explorar). 1 toque incluye, 2 excluye, 3 saca.
    fn genre_panel(&mut self, ui: &mut egui::Ui, p: &egui::Painter, r: Rect) {
        let mut counts: Vec<(String, usize)> = vec![];
        for i in 0..self.series.len() {
            for g in self.series_genres(i) {
                match counts.iter_mut().find(|(n, _)| *n == g) {
                    Some(c) => c.1 += 1,
                    None => counts.push((g, 1)),
                }
            }
        }
        counts.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        p.text(Pos2::new(r.left() + 4.0, r.top()), Align2::LEFT_TOP, i18n::tr("GÉNEROS"), dela(15.0), INK);
        if !self.lib.inc.is_empty() || !self.lib.exc.is_empty() {
            let cr = Rect::from_min_size(Pos2::new(r.right() - 60.0, r.top()), Vec2::new(60.0, 20.0));
            p.text(cr.right_center(), Align2::RIGHT_CENTER, "limpiar", body(12.0), INK);
            if ui.interact(cr, Id::new("g_clear"), egui::Sense::click()).clicked() {
                self.lib.inc.clear();
                self.lib.exc.clear();
            }
        }
        let body_r = Rect::from_min_max(Pos2::new(r.left(), r.top() + 28.0), r.max);
        if counts.is_empty() {
            p.text(body_r.left_top() + Vec2::new(4.0, 4.0), Align2::LEFT_TOP, if self.ani_logged() { i18n::tr("Buscando géneros en AniList…") } else { i18n::tr("Conectá AniList (F3) para\nver los géneros") }, body(13.0), INK);
            return;
        }
        let mut hit: Option<String> = None;
        ui.scope_builder(egui::UiBuilder::new().max_rect(body_r), |ui| {
            egui::ScrollArea::vertical().id_salt("genres").show(ui, |ui| {
                let (area, _) = ui.allocate_exact_size(Vec2::new(body_r.width() - 8.0, counts.len() as f32 * 31.0), egui::Sense::hover());
                let pp = ui.painter_at(ui.clip_rect());
                for (k, (g, n)) in counts.iter().enumerate() {
                    let lr = Rect::from_min_size(Pos2::new(area.left(), area.top() + k as f32 * 31.0), Vec2::new(area.width(), 29.0));
                    let st = if self.lib.inc.contains(g) { 1 } else if self.lib.exc.contains(g) { 2 } else { 0 };
                    let resp = ui.interact(lr, Id::new(("genre", k)), egui::Sense::click());
                    let (fill, fg) = match st {
                        1 => (ORANGE, INK),
                        2 => (INK, WHITE),
                        _ if resp.hovered() => (alpha(INK, 0.12), INK),
                        _ => (Color32::TRANSPARENT, INK),
                    };
                    let (fill, fg) = (glide_color(ui.ctx(), Id::new(("genre_c", k)), fill), glide_color(ui.ctx(), Id::new(("genre_f", k)), fg));
                    pp.rect_filled(lr, 0.0, fill);
                    let mark = ["", "+ ", "− "][st];
                    pp.text(lr.left_center() + Vec2::new(10.0, 0.0), Align2::LEFT_CENTER, format!("{mark}{}", genero_es(g)), body(14.0), fg);
                    pp.text(lr.right_center() - Vec2::new(10.0, 0.0), Align2::RIGHT_CENTER, n.to_string(), body(14.0), fg);
                    if resp.clicked() {
                        hit = Some(g.clone());
                    }
                }
            });
        });
        if let Some(g) = hit {
            if self.lib.inc.contains(&g) {
                self.lib.inc.retain(|x| *x != g);
                self.lib.exc.push(g);
            } else if self.lib.exc.contains(&g) {
                self.lib.exc.retain(|x| *x != g);
            } else {
                self.lib.inc.push(g);
            }
        }
    }
}

/// Alto de las franjas de arriba: crece con la ventana (pantalla completa) para no dejar aire vacío.
pub fn slice_height(main: Rect) -> f32 {
    if main.height() >= 860.0 {
        (main.height() * 0.40).clamp(455.0, 700.0)
    } else {
        // ventana chica: el carrusel de arriba se achica para que entren las filas
        (main.height() * 0.42).clamp(260.0, 455.0)
    }
}

/// Tamaño de las portadas de las filas según la altura de la ventana.
pub fn row_scale(main: Rect) -> f32 {
    (main.height() / 900.0).clamp(1.0, 1.25)
}

/// Título sobre la portada: si la portada es chica se corta; si es grande (o está agrandada) se ve entero.
/// Si el título puede ir en varios renglones: solo en la portada agrandada y ya quieta
/// (mientras crece, cambiar de 1 a 3 renglones hacía parpadear el texto).
pub static WRAP_TITLES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn card_title(p: &egui::Painter, r: Rect, title: &str) {
    // letra fija mientras crece (si no, cambia de tamaño cuadro a cuadro)
    let fs = if WRAP_TITLES.load(std::sync::atomic::Ordering::Relaxed) { 12.0 } else { (r.width() / 9.0).clamp(10.0, 13.0).round() };
    let w = r.width() - 12.0;
    let g = p.layout(title.to_string(), body(fs), WHITE, w);
    let lines = g.rows.len();
    // las portadas grandes (Explorar) siempre pueden; las de las filas, solo agrandadas y quietas
    let wrap_ok = WRAP_TITLES.load(std::sync::atomic::Ordering::Relaxed) || r.width() > 140.0;
    let (galley, h) = if wrap_ok && lines <= 3 {
        let h = g.size().y + 8.0;
        (g, h)
    } else {
        let max = (r.width() / (fs * 0.55)) as usize;
        let short: String = if title.chars().count() > max { title.chars().take(max.saturating_sub(1)).collect::<String>() + "…" } else { title.to_string() };
        (p.layout_no_wrap(short, body(fs), WHITE), fs + 8.0)
    };
    let tr = Rect::from_min_max(Pos2::new(r.left() - 4.0, r.bottom() - 4.0 - h), Pos2::new(r.right() - 4.0, r.bottom() - 4.0));
    p.rect_filled(tr, 0.0, alpha(INK, 0.8));
    p.galley(tr.min + Vec2::new(5.0, 4.0), galley, WHITE);
}


impl App {
    /// Menú de señaladores (Ronda 26 · 3): solo íconos al costado; se estiran con su nombre al pasar el mouse,
    /// y quedan estirados con la ventana grande (pantalla completa) o con Ctrl+R.
    pub fn rail_mode(&self) -> bool {
        !((self.ficha.is_some() && self.screen != crate::Screen::Reader) || self.music_open || (self.lib.explore && self.screen == crate::Screen::Library) || self.screen == crate::Screen::Sources)
    }

    pub fn rail_expanded(&self) -> bool {
        // siempre colapsados (se estiran al pasar el mouse); Ctrl+R los deja estirados
        self.store.rail_open
    }

    fn library_rail(&mut self, ui: &mut egui::Ui, r: Rect, t: f64) {
        let p = ui.painter_at(ui.max_rect());
        let expanded = self.rail_expanded();
        let ptr = ui.input(|i| i.pointer.hover_pos());
        let mut y = r.top() + 24.0;
        // navegación
        let playing = self.music.state() == 1;
        let nav: [(&str, &str, String, bool); 5] = [
            ("shelf", i18n::tr("BIBLIOTECA"), format!("{}", self.series.len()), self.screen == crate::Screen::Library && !self.lib.explore),
            ("caps", i18n::tr("EXPLORAR"), "todo".into(), false),
            ("zoom", i18n::tr("BUSCAR"), "Ctrl+F".into(), self.lib.search_open),
            ("music", i18n::tr("MÚSICA"), if playing { "♪".into() } else { String::new() }, self.music_open),
            ("gear", i18n::tr("AJUSTES"), "F3".into(), false),
        ];
        let mut search_tab = Rect::NOTHING;
        for (k, (icon, name, meta, on)) in nav.iter().enumerate() {
            let probe = Rect::from_min_max(Pos2::new(r.right() - 66.0, y), Pos2::new(r.right(), y + 46.0));
            let hov = ptr.is_some_and(|q| q.y >= y && q.y <= y + 46.0 && q.x >= r.right() - if expanded { 220.0 } else { 70.0 });
            let target = if expanded || hov { 210.0 } else if *on { 66.0 } else { 56.0 };
            let w = ui.ctx().animate_value_with_time(Id::new(("rail_w", k)), target, 0.15);
            let tr = Rect::from_min_max(Pos2::new(r.right() - w, y), Pos2::new(r.right() + 4.0, y + 46.0));
            let resp = ui.interact(tr.union(probe), Id::new(("rail", k)), egui::Sense::click());
            p.rect_filled(tr.translate(Vec2::new(-5.0, 5.0)), 0.0, INK);
            p.rect_filled(tr, 0.0, glide_color(ui.ctx(), Id::new(("rail_c", k)), if *on { ORANGE } else { WHITE }));
            p.rect_stroke(tr, 0.0, Stroke::new(3.0, INK), egui::StrokeKind::Inside);
            let ip = Pos2::new(tr.left() + 26.0, tr.center().y);
            if k == 3 && playing {
                // música sonando: el ícono es un ecualizador que salta
                let lvl = (self.music.level() * 5.0).clamp(0.2, 1.0);
                for b in 0..4 {
                    let h = 4.0 + 14.0 * lvl * ((t as f32 * (5.0 + b as f32)).sin() * 0.5 + 0.5);
                    p.rect_filled(Rect::from_min_max(Pos2::new(ip.x - 9.0 + b as f32 * 5.0, ip.y + 9.0 - h), Pos2::new(ip.x - 6.0 + b as f32 * 5.0, ip.y + 9.0)), 0.0, if *on { INK } else { ORANGE });
                }
                ui.ctx().request_repaint();
            } else {
                crate::ui_reader::draw_icon(&p, ip, icon);
            }
            if w > 120.0 {
                let a = ((w - 120.0) / 80.0).clamp(0.0, 1.0);
                let pc = ui.painter_at(tr);
                pc.text(Pos2::new(tr.left() + 50.0, tr.center().y), Align2::LEFT_CENTER, *name, dela(14.0), alpha(INK, a));
                pc.text(Pos2::new(tr.right() - 14.0, tr.center().y), Align2::RIGHT_CENTER, meta.as_str(), body(11.0), alpha(INK, 0.6 * a));
            }
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if k == 2 {
                search_tab = tr;
            }
            if resp.clicked() {
                match k {
                    0 => {
                        self.screen = crate::Screen::Library;
                        self.lib.explore = false;
                        self.lib.search_open = false;
                    }
                    2 => self.lib.search_open = !self.lib.search_open,
                    1 => {
                        self.screen = crate::Screen::Library;
                        self.open_explore(t);
                    }
                    3 => {
                        self.music_open = !self.music_open;
                        self.ficha = None;
                    }
                    _ => {
                        self.settings_open = true;
                        self.settings_time = t;
                    }
                }
            }
            y += 56.0;
        }
        // buscador (Ctrl+F lo abre)
        if ui.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::F)) {
            self.lib.search_open = true;
        }
        let k = slide(ui.ctx(), Id::new("search_k"), self.lib.search_open);
        if k > 0.0 {
            // sale desde el señalador y se guarda ahí
            let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(ui.max_rect()));
            ui.multiply_opacity(k);
            let mut p = p.clone();
            p.multiply_opacity(k);
            let sb = Rect::from_min_size(Pos2::new(search_tab.left() - 330.0 + 60.0 * (1.0 - k), search_tab.top() + 3.0), Vec2::new(320.0, 40.0));
            p.rect_filled(sb.translate(Vec2::splat(5.0)), 0.0, ORANGE);
            p.rect_filled(sb, 0.0, WHITE);
            p.rect_stroke(sb, 0.0, Stroke::new(3.0, INK), egui::StrokeKind::Inside);
            p.text(sb.left_center() + Vec2::new(14.0, 0.0), Align2::LEFT_CENTER, "⌕", body(18.0), INK);
            let te = egui::TextEdit::singleline(&mut self.lib.search).hint_text(tf!("Buscar en tu biblioteca y {}…", "Search your library and {}…", crate::sources::main_name())).frame(egui::Frame::NONE).font(body(15.0)).text_color(INK).id(Id::new("search"));
            let out = ui.put(sb.shrink2(Vec2::new(16.0, 8.0)).translate(Vec2::new(16.0, 0.0)), te);
            if self.lib.search_open && !out.has_focus() && ui.memory(|m| m.focused().is_none()) {
                out.request_focus();
            }
            if out.changed() {
                self.lib.search_t = t;
            }
            if out.changed() && !self.lib.search.trim().is_empty() {
                self.screen = crate::Screen::Library;
                self.open_explore(t);
                self.lib.filter = 0;
            }
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.lib.search_open = false;
            }
        }
        // MI LISTA: el número de su color; al pasar el mouse (o estirado) se ve el nombre
        y += 10.0;
        if expanded {
            p.text(Pos2::new(r.right() - 16.0, y), Align2::RIGHT_TOP, i18n::tr("MI LISTA"), body(11.0), INK);
        }
        y += 22.0;
        for (k, (name, code, col)) in ESTADOS.iter().enumerate() {
            let name = crate::i18n::tr(name);
            let n = (0..self.series.len()).filter(|&i| self.list_status(i) == *code).count();
            let hov = ptr.is_some_and(|q| q.y >= y && q.y <= y + 36.0 && q.x >= r.right() - if expanded { 220.0 } else { 70.0 });
            let target = if expanded || hov { 200.0 } else { 56.0 };
            let w = ui.ctx().animate_value_with_time(Id::new(("rail_e", k)), target, 0.15);
            let tr = Rect::from_min_max(Pos2::new(r.right() - w, y), Pos2::new(r.right() + 4.0, y + 36.0));
            let resp = ui.interact(tr.union(Rect::from_min_max(Pos2::new(r.right() - 60.0, y), Pos2::new(r.right(), y + 36.0))), Id::new(("rail_est", k)), egui::Sense::click());
            p.rect_filled(tr, 0.0, *col);
            p.rect_stroke(tr, 0.0, Stroke::new(3.0, INK), egui::StrokeKind::Inside);
            let pc = ui.painter_at(tr);
            pc.text(Pos2::new(tr.left() + 28.0, tr.center().y), Align2::CENTER_CENTER, n.to_string(), dela(16.0), INK);
            if w > 110.0 {
                let a = ((w - 110.0) / 80.0).clamp(0.0, 1.0);
                pc.text(Pos2::new(tr.left() + 52.0, tr.center().y), Align2::LEFT_CENTER, name, body(12.0), alpha(INK, a));
            }
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                self.screen = crate::Screen::Library;
                self.lib.wc = false;
                self.open_explore(t);
                self.lib.filter = k + 2;
            }
            y += 42.0;
        }
        // el vinilo de fondo: nombre del tema en un cartelito y, con el mouse encima, los botones
        if !self.music.queue.is_empty() {
            self.vinyl_tag(ui, r, t);
        }
    }
}


impl App {
    fn vinyl_geom(full: Rect) -> (Pos2, f32) {
        let r = (full.height() * 0.24).clamp(150.0, 300.0);
        (Pos2::new(full.right() - r * 0.52, full.bottom() - r * 0.42), r)
    }

    /// Vinilo grande y transparente en la esquina de abajo a la derecha, cortado por los bordes.
    /// La etiqueta del centro es la portada del tema, y gira mientras suena.
    fn vinyl_bg(&mut self, ui: &egui::Ui, full: Rect, _t: f64) {
        let a = self.store.vinyl_alpha.clamp(0.05, 1.0);
        let p = ui.painter_at(full);
        let (c, r) = Self::vinyl_geom(full);
        let playing = self.music.state() == 1;
        // el ángulo avanza solo mientras suena (y queda quieto en pausa)
        let dt = ui.input(|i| i.stable_dt).min(0.1);
        if playing {
            self.vinyl_ang += dt * 0.7;
            ui.ctx().request_repaint();
        }
        let ang = self.vinyl_ang;
        p.circle_filled(c, r, alpha(INK, a));
        // surcos
        let mut k = 0;
        let mut rr = r - 4.0;
        while rr > r * 0.36 {
            p.circle_stroke(c, rr, Stroke::new(1.2, alpha(if k % 2 == 0 { Color32::from_gray(70) } else { Color32::from_gray(10) }, a)));
            rr -= 3.0;
            k += 1;
        }
        // un brillo que gira con el disco (así se nota que da vueltas)
        for s in [0.0f32, std::f32::consts::PI] {
            let pts: Vec<Pos2> = (0..=16).map(|i| {
                let aa = ang + s + i as f32 * 0.04;
                c + Vec2::new(aa.cos(), aa.sin()) * (r * 0.62)
            }).collect();
            p.add(Shape::line(pts, Stroke::new(r * 0.5, alpha(WHITE, a * 0.25))));
        }
        // etiqueta: la portada del tema, en círculo, girando
        let lr = r * 0.34;
        let thumb = self.music.current().map(|t| t.thumb.clone()).unwrap_or_default();
        match self.url_texture(&thumb) {
            Some((tid, tsz)) => {
                // recorte cuadrado del centro de la miniatura (saca las franjas negras de YouTube)
                let side = tsz.x.min(tsz.y) * if (tsz.x - tsz.y).abs() < 2.0 { 1.0 } else { 0.75 };
                let (hu, hv) = (side / tsz.x / 2.0, side / tsz.y / 2.0);
                let mut m = egui::Mesh::with_texture(tid);
                let tint = alpha(WHITE, (a * 2.6).min(1.0));
                m.colored_vertex(c, tint);
                m.vertices.last_mut().unwrap().uv = Pos2::new(0.5, 0.5);
                let n = 48;
                for i in 0..=n {
                    let th = i as f32 / n as f32 * std::f32::consts::TAU;
                    let pos = c + Vec2::new((th + ang).cos(), (th + ang).sin()) * lr;
                    let idx = m.vertices.len() as u32;
                    m.vertices.push(egui::epaint::Vertex { pos, uv: Pos2::new(0.5 + th.cos() * hu, 0.5 + th.sin() * hv), color: tint });
                    if i > 0 {
                        m.add_triangle(0, idx - 1, idx);
                    }
                }
                p.add(Shape::mesh(m));
            }
            None => {
                p.circle_filled(c, lr, alpha(ORANGE, a * 2.0));
            }
        }
        p.circle_stroke(c, lr, Stroke::new(3.0, alpha(ORANGE, (a * 2.6).min(1.0))));
        p.circle_filled(c, 6.0, alpha(BG, 0.9));
        let cur = self.music.current().cloned();
        if let Some(tr) = &cur {
            let txt_a = (a * 2.4).clamp(0.35, 0.9);
            // en los surcos: tema · artista, repetido alrededor y girando con el disco
            let once = format!("{} · {} · ", tr.title.to_uppercase(), tr.channel.to_uppercase());
            let font = dela((r * 0.055).clamp(11.0, 16.0));
            let full_len = curved_len(&p, &once, font.clone(), r * 0.78);
            // tantas veces como entre en la vuelta, y el sobrante se reparte entre las letras (sin hueco)
            let mut reps = ((std::f32::consts::TAU / full_len.max(0.01)).floor() as usize).max(1);
            let mut ring = once.repeat(reps);
            let mut font = font;
            if full_len > std::f32::consts::TAU {
                // el nombre es más largo que la vuelta: achicamos la letra hasta que entre
                font = egui::FontId::new(font.size * std::f32::consts::TAU / full_len * 0.98, font.family.clone());
                reps = 1;
                ring = once.clone();
            }
            let mut used = curved_len(&p, &ring, font.clone(), r * 0.78);
            // si queda mucho hueco, primero agrandamos un poco la letra (hasta 1,4×) y después repartimos el resto
            if used < std::f32::consts::TAU * 0.85 {
                let k = (std::f32::consts::TAU * 0.92 / used).min(1.4);
                font = egui::FontId::new(font.size * k, font.family.clone());
                used = curved_len(&p, &ring, font.clone(), r * 0.78);
            }
            let extra = ((std::f32::consts::TAU - used) / ring.chars().count().max(1) as f32).max(0.0);
            let _ = reps;
            curved_text_sp(&p, c, r * 0.78, &ring, ang * 0.5 - 2.6, font, alpha(INK, txt_a), extra);
            // en la etiqueta: el tema arriba, el artista y "LADO A" abajo
            let lf = body((lr * 0.16).clamp(8.0, 12.0));
            let title: String = tr.title.to_uppercase();
            let mut tl = curved_len(&p, &title, lf.clone(), lr * 0.78);
            let max_arc = 3.7;
            let lf = if tl > max_arc {
                let f = egui::FontId::new((lf.size * max_arc / tl).max(6.0), lf.family.clone());
                tl = curved_len(&p, &title, f.clone(), lr * 0.78);
                f
            } else {
                lf
            };
            for (dx, col) in [(1.0f32, alpha(INK, 0.8)), (0.0, WHITE)] {
                let pc = c + Vec2::splat(dx);
                curved_text(&p, pc, lr * 0.78, &title, ang - std::f32::consts::FRAC_PI_2 - tl / 2.0, lf.clone(), col);
                let bottom = tf!("{} · LADO A", "{} · SIDE A", tr.channel.to_uppercase().chars().take(30).collect::<String>());
                curved_text_bottom(&p, pc, lr * 0.8, &bottom, ang + std::f32::consts::FRAC_PI_2, lf.clone(), if dx > 0.0 { alpha(INK, 0.8) } else { Color32::from_rgb(0xff, 0xd2, 0x7a) });
            }
        }
        // un surco fino se pinta de naranja con el tiempo del tema
        let (pos, dur) = self.music.position();
        if dur > 0.0 {
            let f = (pos / dur).clamp(0.0, 1.0);
            let n = (120.0 * f).max(2.0) as usize;
            let pts: Vec<Pos2> = (0..=n).map(|i| {
                let th = -std::f32::consts::FRAC_PI_2 + f * std::f32::consts::TAU * i as f32 / n as f32;
                c + Vec2::new(th.cos(), th.sin()) * (r - 10.0)
            }).collect();
            p.add(Shape::line(pts, Stroke::new(3.0, alpha(ORANGE, (a * 3.0).min(0.9)))));
        }
        p.text(c + Vec2::new(-r * 0.62, -r * 0.62), Align2::CENTER_CENTER, "33⅓", body(10.0), alpha(INK, (a * 2.0).min(0.6)));
    }

    /// Tres botones chiquitos abajo a la derecha (el nombre ya va escrito en el disco).
    fn vinyl_tag(&mut self, ui: &mut egui::Ui, rail: Rect, _t: f64) {
        let full = ui.max_rect();
        let b = self.browser();
        let playing = self.music.state() == 1;
        // a la izquierda de la etiqueta, para no taparla
        let (vc, vr) = Self::vinyl_geom(full);
        let right = (vc.x - vr * 0.34 - 18.0).min(rail.left() - 14.0);
        let y = full.bottom() - 46.0;
        let sizes = [30.0f32, 36.0, 30.0];
        let mut x = right - sizes.iter().sum::<f32>() - 2.0 * 8.0;
        for (j, s) in sizes.iter().enumerate() {
            let br = Rect::from_min_size(Pos2::new(x, y + (36.0 - s) / 2.0), Vec2::splat(*s));
            let lab = match j {
                0 => "◀◀",
                1 => if playing { "||" } else { "▶" },
                _ => "▶▶",
            };
            if skew_button(ui, br, lab, if j == 1 { ORANGE } else { WHITE }, INK, body(if j == 1 { 13.0 } else { 11.0 }), Id::new(("vin_b", j))).clicked() {
                match j {
                    0 => self.music.prev(&b),
                    1 => self.music.toggle(&b),
                    _ => self.music.next(&b),
                }
            }
            x += s + 8.0;
        }
    }
}

/// Largo (en radianes) que ocupa un texto escrito en curva a ese radio.
fn curved_len(p: &egui::Painter, s: &str, font: egui::FontId, r: f32) -> f32 {
    s.chars().map(|ch| if ch == ' ' { font.size * 0.35 } else { p.layout_no_wrap(ch.to_string(), font.clone(), INK).size().x }).sum::<f32>() / r.max(1.0)
}

/// Igual que `curved_text` pero para la parte de abajo del círculo: se lee derecho (de izquierda a derecha).
fn curved_text_bottom(p: &egui::Painter, c: Pos2, r: f32, s: &str, center: f32, font: egui::FontId, col: Color32) {
    let total = curved_len(p, s, font.clone(), r);
    let mut th = center + total / 2.0;
    for ch in s.chars() {
        let g = p.layout_no_wrap(ch.to_string(), font.clone(), col);
        let (w, h) = (if ch == ' ' { font.size * 0.35 } else { g.size().x }, g.size().y);
        let mid = th - (w / 2.0) / r;
        let rot = mid - std::f32::consts::FRAC_PI_2;
        let base = c + Vec2::new(mid.cos(), mid.sin()) * r;
        let (u, v) = (Vec2::new(rot.cos(), rot.sin()), Vec2::new(-rot.sin(), rot.cos()));
        let top_left = base - u * (w / 2.0) - v * (h * 0.85);
        p.add(egui::epaint::TextShape::new(top_left, g, col).with_angle(rot));
        th -= w / r;
    }
}

/// Escribe un texto letra por letra sobre un círculo (en sentido horario, desde `start`).
fn curved_text(p: &egui::Painter, c: Pos2, r: f32, s: &str, start: f32, font: egui::FontId, col: Color32) {
    curved_text_sp(p, c, r, s, start, font, col, 0.0);
}

/// `curved_text` con aire extra entre letras (en radianes), para repartir un texto justo en la vuelta.
fn curved_text_sp(p: &egui::Painter, c: Pos2, r: f32, s: &str, start: f32, font: egui::FontId, col: Color32, extra: f32) {
    let mut th = start;
    for ch in s.chars() {
        let g = p.layout_no_wrap(ch.to_string(), font.clone(), col);
        let (w, h) = (if ch == ' ' { font.size * 0.35 } else { g.size().x }, g.size().y);
        let mid = th + (w / 2.0) / r;
        let rot = mid + std::f32::consts::FRAC_PI_2;
        // la base de la letra sobre el círculo, centrada en su ancho
        let base = c + Vec2::new(mid.cos(), mid.sin()) * r;
        let (u, v) = (Vec2::new(rot.cos(), rot.sin()), Vec2::new(-rot.sin(), rot.cos()));
        let top_left = base - u * (w / 2.0) - v * (h * 0.8);
        p.add(egui::epaint::TextShape::new(top_left, g, col).with_angle(rot));
        th += w / r + extra;
    }
}

fn short_t(s: &str, n: usize) -> String {
    if s.chars().count() > n { s.chars().take(n.saturating_sub(1)).collect::<String>() + "…" } else { s.to_string() }
}
