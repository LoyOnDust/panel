//! Explorar una fuente instalada (buscar, catálogo con filtros, agregar a la biblioteca).
use crate::i18n::{self, tf};
use crate::loader::Job;
use crate::net::{WcItem, WcQuery};
use crate::store::WebSeries;
use crate::theme::*;
use crate::App;
use eframe::egui::{self, Align2, Id, Pos2, Rect, Shape, Stroke, Vec2};

#[derive(Default)]
pub struct SourcesState {
    pub tab: usize,
    pub query: String,
    pub sort: usize,
    pub token: u64,
    pub loading: bool,
    pub results: Option<Result<Vec<WcItem>, String>>,
    pub enter_time: f64,
    pub q: WcQuery,
    pub has_more: bool,
    pub next_offset: usize,
    pub gen: u64,
    /// Momento del último cambio de filtro: se busca un rato después para no disparar mil pedidos.
    pub dirty_at: Option<f64>,
    /// Cuándo llegó cada tanda de 32 (para la animación de entrada).
    pub page_times: Vec<f64>,
}

fn names(v: &[[String; 2]]) -> Vec<(String, String)> {
    v.iter().map(|o| (o[0].clone(), o[1].clone())).collect()
}

impl App {
    /// Ya no hay pantalla de Fuentes: WeebCentral vive en Explorar (las carpetas, en F3).
    pub fn open_sources(&mut self, query: Option<String>) {
        let t = self.time();
        self.screen = crate::Screen::Library;
        self.open_explore(t);
        self.lib.wc = true;
        self.src.tab = 1;
        self.src.enter_time = t;
        if let Some(q) = query {
            self.src.query = q;
            self.wc_search();
        } else if self.src.results.is_none() {
            self.wc_search();
        }
    }

    /// La fuente que se está viendo en Explorar (o la principal).
    pub fn src_spec(&self) -> Option<crate::sources::Spec> {
        crate::sources::by_id(&self.src.q.src)
    }

    pub fn src_name(&self) -> String {
        self.src_spec().map(|s| s.name).unwrap_or_else(|| i18n::tr("tus fuentes").into())
    }

    pub fn wc_search(&mut self) {
        let Some(spec) = self.src_spec() else {
            self.src.results = Some(Err(i18n::tr("no hay fuentes instaladas").into()));
            self.src.loading = false;
            return;
        };
        self.token += 1;
        self.src.token = self.token;
        self.src.loading = true;
        self.src.dirty_at = None;
        self.src.gen += 1;
        self.src.next_offset = spec.browse.page_size;
        self.src.has_more = false;
        self.src.q.text = self.src.query.trim().to_string();
        let sorts = &spec.filters.sorts;
        self.src.q.sort = if self.src.q.text.is_empty() { sorts.get(self.src.sort).or(sorts.first()).map(|x| x[1].clone()).unwrap_or_default() } else { spec.filters.search_sort.clone() };
        self.loader.send(Job::WcSearch { token: self.token, query: self.src.q.clone(), offset: 0 });
    }

    fn wc_more(&mut self) {
        if self.src.loading || !self.src.has_more {
            return;
        }
        self.src.loading = true;
        let off = self.src.next_offset;
        self.src.next_offset += self.src_spec().map(|s| s.browse.page_size).unwrap_or(32);
        self.loader.send(Job::WcSearch { token: self.src.token, query: self.src.q.clone(), offset: off });
    }

    /// Filtros de WeebCentral en el menú de la derecha (mismo estilo que los géneros de tu biblioteca).
    pub fn wc_filter_panel(&mut self, ui: &mut egui::Ui, p: &egui::Painter, r: Rect, t: f64) {
        let mut changed = false;
        let spec = self.src_spec();
        let types = spec.as_ref().map(|s| crate::sources::group_options(s, "types")).unwrap_or_default();
        let tags: Vec<(String, String)> = spec.as_ref().map(|s| crate::sources::group_options(s, "tags")).unwrap_or_default().into_iter().map(|(n, v)| (crate::ui_library::genero_es(&n).to_string(), v)).collect();
        let can_exclude = spec.as_ref().and_then(|s| s.filters.tags.as_ref()).is_some_and(|g| !g.exclude_param.is_empty());
        if types.is_empty() && tags.is_empty() && spec.as_ref().is_some_and(|s| s.filters.tags.as_ref().is_some_and(|g| g.options_from.is_some())) {
            let g = p.layout(i18n::tr("Trayendo los géneros…").to_string(), body(14.0), INK, r.width());
            p.galley(r.left_top() + Vec2::new(4.0, 4.0), g, INK);
            return;
        }
        if types.is_empty() && tags.is_empty() {
            let g = p.layout(tf!("{} no tiene filtros: usá el buscador.", "{} has no filters: use search.", self.src_name()), body(14.0), INK, r.width());
            p.galley(r.left_top() + Vec2::new(4.0, 4.0), g, INK);
            return;
        }
        let gy = if types.is_empty() { r.top() } else { r.top() + 72.0 };
        if !types.is_empty() {
            p.text(Pos2::new(r.left() + 4.0, r.top()), Align2::LEFT_TOP, i18n::tr("TIPO"), dela(15.0), INK);
        }
        let mut x = r.left();
        for (k, (n, v)) in types.iter().enumerate() {
            let on = self.src.q.types.iter().any(|y| y == v);
            let w = n.chars().count() as f32 * 6.8 + 18.0;
            if x + w > r.right() {
                break;
            }
            if skew_button(ui, Rect::from_min_size(Pos2::new(x, r.top() + 26.0), Vec2::new(w, 28.0)), n, if on { INK } else { WHITE }, if on { WHITE } else { INK }, body(12.0), Id::new(("wty", k))).clicked() {
                toggle(&mut self.src.q.types, v);
                changed = true;
            }
            x += w + 6.0;
        }
        if tags.is_empty() {
            if changed {
                self.src.dirty_at = Some(t);
            }
            return;
        }
        p.text(Pos2::new(r.left() + 4.0, gy), Align2::LEFT_TOP, i18n::tr("GÉNEROS"), dela(15.0), INK);
        if self.filters_active() > 0 {
            let cr = Rect::from_min_size(Pos2::new(r.right() - 60.0, gy), Vec2::new(60.0, 20.0));
            p.text(cr.right_center(), Align2::RIGHT_CENTER, "limpiar", body(12.0), INK);
            if ui.interact(cr, Id::new("wg_clear"), egui::Sense::click()).clicked() {
                let q = &mut self.src.q;
                q.include.clear();
                q.exclude.clear();
                q.status.clear();
                q.types.clear();
                changed = true;
            }
        }
        let body_r = Rect::from_min_max(Pos2::new(r.left(), gy + 28.0), r.max);
        let mut hit: Option<usize> = None;
        ui.scope_builder(egui::UiBuilder::new().max_rect(body_r), |ui| {
            egui::ScrollArea::vertical().id_salt("wgenres").show(ui, |ui| {
                let (area, _) = ui.allocate_exact_size(Vec2::new(body_r.width() - 8.0, tags.len() as f32 * 31.0), egui::Sense::hover());
                let pp = ui.painter_at(ui.clip_rect());
                for (k, (n, v)) in tags.iter().enumerate() {
                    let lr = Rect::from_min_size(Pos2::new(area.left(), area.top() + k as f32 * 31.0), Vec2::new(area.width(), 29.0));
                    let st = if self.src.q.include.iter().any(|x| x == v) { 1 } else if self.src.q.exclude.iter().any(|x| x == v) { 2 } else { 0 };
                    let resp = ui.interact(lr, Id::new(("wgenre", k)), egui::Sense::click());
                    let (fill, fg) = match st {
                        1 => (ORANGE, INK),
                        2 => (INK, WHITE),
                        _ if resp.hovered() => (alpha(INK, 0.12), INK),
                        _ => (egui::Color32::TRANSPARENT, INK),
                    };
                    let (fill, fg) = (glide_color(ui.ctx(), Id::new(("wg_c", k)), fill), glide_color(ui.ctx(), Id::new(("wg_f", k)), fg));
                    pp.rect_filled(lr, 0.0, fill);
                    pp.text(lr.left_center() + Vec2::new(10.0, 0.0), Align2::LEFT_CENTER, format!("{}{n}", ["", "+ ", "− "][st]), body(14.0), fg);
                    if resp.clicked() {
                        hit = Some(k);
                    }
                }
            });
        });
        if let Some(k) = hit {
            let v = tags[k].1.clone();
            let q = &mut self.src.q;
            if q.include.contains(&v) {
                q.include.retain(|x| *x != v);
                if can_exclude {
                    q.exclude.push(v);
                }
            } else if q.exclude.contains(&v) {
                q.exclude.retain(|x| *x != v);
            } else {
                q.include.push(v);
            }
            changed = true;
        }
        if changed {
            self.src.dirty_at = Some(t);
        }
    }

    fn filters_active(&self) -> usize {
        let q = &self.src.q;
        q.include.len() + q.exclude.len() + q.status.len() + q.types.len()
    }

    pub fn in_library(&self, url: &str) -> bool {
        self.store.web_series.iter().any(|w| w.url == url)
    }

    pub fn add_web(&mut self, it: &WcItem) {
        if self.in_library(&it.url) {
            return;
        }
        self.store.web_series.push(WebSeries { title: crate::sources::clean_title(&it.title, &it.url), url: it.url.clone(), cover: it.cover.clone(), chapters: vec![], checked: 0 });
        self.loader.send_now(Job::WcChapters { url: it.url.clone() });
        self.loader.send(Job::WcAniId { url: it.url.clone() });
        self.save_now();
        self.rescan();
        self.toast(tf!("{} agregado · buscando capítulos…", "{} added · looking for chapters…", it.title));
    }

    pub fn remove_web(&mut self, url: &str) {
        self.store.web_series.retain(|w| w.url != url);
        // en tus otros aparatos también se saca
        self.store.sync.removed.insert(url.to_string(), crate::sync::now());
        self.save_now();
        self.rescan();
    }

    pub fn sources_ui(&mut self, ui: &mut egui::Ui) {
        let t = self.time();
        let full = ui.max_rect();
        let aside_w = ui.ctx().animate_value_with_time(Id::new("aside_w"), self.aside_target(), 0.4);
        let main = Rect::from_min_max(full.min, Pos2::new(full.right() - aside_w, full.bottom()));
        let p = ui.painter_at(main);
        animated_bg(&p, main, t as f32, ORANGE);
        // pestañas grandes
        let tabs = ["G:\\MANGAS", i18n::tr("FUENTES")];
        let mut x = main.left() + 36.0;
        for (k, name) in tabs.iter().enumerate() {
            let on = self.src.tab == k;
            let font = if on { dela(44.0) } else { dela(22.0) };
            let g = p.layout_no_wrap(name.to_string(), font.clone(), INK);
            let r = Rect::from_min_size(Pos2::new(x, main.top() + 30.0 + if on { 0.0 } else { 22.0 }), g.size());
            if on {
                p.text(r.min + Vec2::splat(5.0), Align2::LEFT_TOP, *name, font.clone(), ORANGE);
            }
            p.text(r.min, Align2::LEFT_TOP, *name, font, if on { INK } else { alpha(INK, 0.5) });
            if ui.interact(r, Id::new(("srctab", k)), egui::Sense::click()).clicked() {
                self.src.tab = k;
                if k == 1 && self.src.results.is_none() {
                    self.wc_search();
                }
            }
            x = r.right() + 30.0;
        }
        let top = main.top() + 100.0;
        if self.src.tab == 0 {
            let dirs: Vec<String> = self.store.library_dirs.iter().map(|d| d.display().to_string()).collect();
            let local = self.series.iter().filter(|s| !s.path.as_os_str().is_empty()).count();
            text(&p, Pos2::new(main.left() + 36.0, top + 20.0), Align2::LEFT_TOP, &tf!("{} · {} series", "{} · {} series", dirs.join(", "), local), dela(24.0), INK);
            text(&p, Pos2::new(main.left() + 36.0, top + 60.0), Align2::LEFT_TOP, i18n::tr("Formatos: .cbz · .zip · .cbr · .pdf · carpetas de imágenes"), body(15.0), INK);
            let b = Rect::from_min_size(Pos2::new(main.left() + 36.0, top + 100.0), Vec2::new(230.0, 46.0));
            if skew_button(ui, b, i18n::tr("CAMBIAR CARPETA"), ORANGE, INK, dela(16.0), Id::new("chg_dir")).clicked() {
                self.pick_folder();
            }
            let b2 = Rect::from_min_size(Pos2::new(main.left() + 286.0, top + 100.0), Vec2::new(200.0, 46.0));
            if skew_button(ui, b2, i18n::tr("VOLVER A LEER"), WHITE, INK, dela(16.0), Id::new("rescan")).clicked() {
                self.rescan();
                self.toast(tf!("{} series", "{} series", self.series.len()));
            }
        } else {
            self.wc_tab(ui, main, top, t);
        }
        let aside = Rect::from_min_max(Pos2::new(main.right(), full.top()), full.max);
        self.library_aside(ui, aside, t);
    }

    pub(crate) fn wc_card(&mut self, pp: &egui::Painter, cr: Rect, it: &WcItem, inl: bool) {
        let pts = skew_points(cr, 18.0);
        pp.add(Shape::convex_polygon(pts.iter().map(|q| *q + Vec2::splat(4.0)).collect(), INK, Stroke::NONE));
        match self.url_texture(&it.cover) {
            Some((id, size)) => image_quad_in(pp, id, size, [pts[0], pts[1], pts[2], pts[3]], cr, WHITE, MENU),
            None => {
                pp.add(Shape::convex_polygon(pts.clone(), MENU, Stroke::NONE));
            }
        }
        pp.add(Shape::closed_line(pts, Stroke::new(2.5, INK)));
        crate::ui_library::card_title(pp, cr, &it.title);
        if inl {
            let tag = Rect::from_min_size(Pos2::new(cr.left() + 34.0, cr.top() - 9.0), Vec2::new(92.0, 18.0));
            pp.rect_filled(tag, 0.0, INK);
            pp.text(tag.center(), Align2::CENTER_CENTER, i18n::tr("EN BIBLIOTECA"), body(10.0), WHITE);
        }
        if self.ficha.as_ref().is_some_and(|f| f.key == it.url) {
            pp.add(Shape::closed_line(skew_points(cr.expand(6.0), 18.0), Stroke::new(4.0, ORANGE)));
        }
    }

    /// Catálogo de WeebCentral con la misma cara que "Tu biblioteca": pestañas de estado arriba,
    /// orden abajo, grilla, y los géneros en el menú de la derecha.
    pub fn wc_tab(&mut self, ui: &mut egui::Ui, main: Rect, top: f32, t: f64) {
        if self.src.dirty_at.is_some_and(|d| t - d > 0.7) {
            self.wc_search();
        }
        if self.src.dirty_at.is_some() {
            ui.ctx().request_repaint();
        }
        if self.src.results.is_none() && !self.src.loading {
            self.wc_search();
        }
        let p = ui.painter_at(main);
        let r = main;
        // pestañas de estado de la serie
        let Some(spec) = self.src_spec() else {
            let p = ui.painter_at(main);
            text(&p, Pos2::new(main.left() + 30.0, top + 20.0), Align2::LEFT_TOP, i18n::tr("Todavía no tenés fuentes"), dela(30.0), INK);
            let g = p.layout(i18n::tr("Panel no trae sitios adentro: agregá un repositorio de fuentes en F3 › Fuentes e instalá las que quieras.").to_string(), body(15.0), INK, (main.width() - 60.0).min(620.0));
            p.galley(Pos2::new(main.left() + 30.0, top + 66.0), g, INK);
            let b = Rect::from_min_size(Pos2::new(main.left() + 30.0, top + 120.0), Vec2::new(230.0, 44.0));
            if skew_button(ui, b, i18n::tr("AGREGAR FUENTES"), ORANGE, INK, dela(16.0), Id::new("src_empty_add")).clicked() {
                self.open_settings_tab(5);
            }
            return;
        };
        let cur = self.src.q.status.first().cloned().unwrap_or_default();
        let st_cols = [ORANGE, egui::Color32::from_rgb(0x1f, 0xb8, 0x5a), YELLOW, egui::Color32::from_rgb(0x9a, 0xa0, 0xa8), egui::Color32::from_rgb(0x4d, 0x7c, 0xff)];
        let tabs: Vec<(String, String, egui::Color32)> = std::iter::once((i18n::tr("TODOS").to_string(), String::new(), WHITE))
            .chain(crate::sources::group_options(&spec, "status").into_iter().enumerate().map(|(k, (n, v))| (n.to_uppercase(), v, st_cols[k % st_cols.len()])))
            .collect();
        let tabs = if tabs.len() == 1 { vec![] } else { tabs };
        let mut fx = r.left() + 30.0;
        for (k, (name, v, col)) in tabs.iter().enumerate() {
            let on = cur == *v;
            let name = name.as_str();
            let w = name.chars().count() as f32 * if on { 13.0 } else { 9.6 } + 30.0;
            let w = glide(ui.ctx(), Id::new(("wst_w", k)), w, 18.0);
            let h = glide(ui.ctx(), Id::new(("wst_h", k)), if on { 52.0 } else { 40.0 }, 18.0);
            let fr = Rect::from_min_size(Pos2::new(fx, top + 52.0 - h), Vec2::new(w, h));
            if on {
                skew_box(&p, fr.translate(Vec2::splat(6.0)), 12.0, INK, Stroke::NONE);
            }
            if skew_button(ui, fr, name, *col, INK, dela(if on { 15.0 } else { 11.5 }), Id::new(("wst", k))).clicked() && !on {
                self.src.q.status = if v.is_empty() { vec![] } else { vec![v.clone()] };
                self.src.dirty_at = Some(t - 1.0);
            }
            fx += w + 10.0;
        }
        // estado de la conexión
        let failed = matches!(self.src.results, Some(Err(_)));
        let dot = if self.src.loading { ORANGE } else if failed { egui::Color32::from_rgb(0xe2, 0x3e, 0x57) } else { egui::Color32::from_rgb(0x1f, 0xb8, 0x5a) };
        p.circle_filled(Pos2::new(r.right() - 140.0, top + 30.0), 6.0, dot);
        p.text(Pos2::new(r.right() - 128.0, top + 30.0), Align2::LEFT_CENTER, if self.src.loading { i18n::tr("cargando…").to_string() } else if failed { i18n::tr("sin conexión").to_string() } else { spec.name.clone() }, body(13.0), INK);
        // orden + resumen
        let oy = top + 66.0;
        text(&p, Pos2::new(r.left() + 30.0, oy + 15.0), Align2::LEFT_CENTER, i18n::tr("Ordenar:"), body(14.0), INK);
        let mut ox = r.left() + 104.0;
        let text_on = !self.src.query.trim().is_empty();
        for (k, (name, _)) in names(&spec.filters.sorts).iter().enumerate() {
            let on = !text_on && self.src.sort == k;
            let w = name.chars().count() as f32 * 8.0 + 30.0;
            if ox + w > r.right() - 200.0 {
                break;
            }
            if skew_button(ui, Rect::from_min_size(Pos2::new(ox, oy), Vec2::new(w, 30.0)), name, if on { INK } else { WHITE }, if on { WHITE } else { INK }, body(13.0), Id::new(("wsort", k))).clicked() {
                self.src.sort = k;
                self.src.query.clear();
                self.src.dirty_at = Some(t - 1.0);
            }
            ox += w + 10.0;
        }
        let n = match &self.src.results {
            Some(Ok(v)) => v.len(),
            _ => 0,
        };
        let mut parts = vec![tf!("{n} mangas{}", "{n} manga{}", if self.src.has_more { "+" } else { "" })];
        if text_on {
            parts.push(format!("“{}”", self.src.query.trim()));
        }
        let tag_list: Vec<(String, String)> = crate::sources::group_options(&spec, "tags").into_iter().map(|(n, v)| (crate::ui_library::genero_es(&n).to_string(), v)).collect();
        let tagname = |v: &str| tag_list.iter().find(|(_, x)| x == v).map(|(n, _)| n.clone()).unwrap_or_else(|| v.to_string());
        parts.extend(self.src.q.include.iter().map(|g| tagname(g)));
        parts.extend(self.src.q.exclude.iter().map(|g| tf!("sin {}", "no {}", tagname(g))));
        parts.extend(self.src.q.types.iter().cloned());
        let summary = parts.join(" · ");
        let sr = text(&p, Pos2::new(r.right() - 30.0, oy + 15.0), Align2::RIGHT_CENTER, &summary, body(14.0), INK);
        if text_on {
            let xr = Rect::from_center_size(Pos2::new(sr.left() - 16.0, sr.center().y), Vec2::splat(22.0));
            p.circle(xr.center(), 10.0, WHITE, Stroke::new(2.0, INK));
            p.text(xr.center(), Align2::CENTER_CENTER, "✕", body(11.0), INK);
            if ui.interact(xr, Id::new("wq_clear"), egui::Sense::click()).clicked() {
                self.src.query.clear();
                self.wc_search();
            }
        }
        // grilla
        let grid = Rect::from_min_max(Pos2::new(r.left() + 30.0, top + 90.0), Pos2::new(r.right() - 20.0, r.bottom() - 10.0));
        let items = match &self.src.results {
            Some(Ok(v)) => v.clone(),
            Some(Err(e)) => {
                text(&p, grid.left_top() + Vec2::new(0.0, 20.0), Align2::LEFT_TOP, &tf!("{} no respondió · tocá una pestaña para reintentar", "{} didn't respond · tap a tab to retry", spec.name), dela(24.0), INK);
                text(&p, grid.left_top() + Vec2::new(0.0, 60.0), Align2::LEFT_TOP, e, body(14.0), INK);
                return;
            }
            None => return,
        };
        if items.is_empty() {
            let msg = if text_on { tf!("Nada con “{}” en {}.", "Nothing with “{}” in {}.", self.src.query.trim(), spec.name) } else { tf!("Nada con esos filtros en {}.", "Nothing with those filters in {}.", spec.name) };
            text(&p, grid.left_top() + Vec2::new(0.0, 20.0), Align2::LEFT_TOP, &msg, dela(24.0), INK);
            return;
        }
        let cols = ((grid.width() / 160.0).floor() as usize).clamp(4, 8);
        let cw = ((grid.width() - 20.0) / cols as f32) - 16.0;
        let chh = cw * 1.45;
        let below = 44.0;
        let rowh = chh + 22.0 + below;
        let mut want_more = false;
        let (has_more, loading) = (self.src.has_more, self.src.loading);
        let mut add: Option<WcItem> = None;
        let mut remove: Option<String> = None;
        let mut open: Option<String> = None;
        let mut ficha: Option<WcItem> = None;
        let page_times = self.src.page_times.clone();
        ui.scope_builder(egui::UiBuilder::new().max_rect(grid), |ui| {
            egui::ScrollArea::vertical().id_salt(("wc_scroll", self.src.gen)).show(ui, |ui| {
                let rows = items.len().div_ceil(cols);
                let tail = if has_more { 106.0 } else { 46.0 };
                let (rect, _) = ui.allocate_exact_size(Vec2::new(grid.width() - 14.0, rows as f32 * rowh + tail), egui::Sense::hover());
                let clip = ui.clip_rect();
                if has_more && rect.bottom() - clip.bottom() < 900.0 {
                    want_more = true;
                }
                let pp = ui.painter_at(clip);
                if has_more {
                    pp.text(Pos2::new(rect.center().x, rect.bottom() - 40.0), Align2::CENTER_CENTER, if loading { i18n::tr("cargando más mangas…") } else { "…" }, dela(16.0), INK);
                }
                let pointer = ui.input(|i| i.pointer.hover_pos()).filter(|q| clip.contains(*q));
                let mut grown: Vec<(f32, usize, Rect)> = vec![];
                for (k, it) in items.iter().enumerate() {
                    let (row, col) = (k / cols, k % cols);
                    let base = Rect::from_min_size(rect.min + Vec2::new(10.0 + col as f32 * (cw + 16.0), 40.0 + row as f32 * rowh), Vec2::new(cw, chh));
                    if !clip.intersects(base.expand2(Vec2::new(0.0, below + 40.0))) {
                        continue;
                    }
                    let t0 = page_times.get(k / 32).copied().unwrap_or(0.0);
                    let e = ease_out((((t - t0) as f32) - ((k % 32) as f32) * 0.03) / 0.4).clamp(0.0, 1.0);
                    if e < 1.0 {
                        ui.ctx().request_repaint();
                    }
                    if e <= 0.0 {
                        continue;
                    }
                    let cr = base.translate(Vec2::new(-(1.0 - e) * 30.0, (1.0 - e) * 50.0));
                    let over = pointer.is_some_and(|q| base.contains(q)) && e >= 1.0;
                    let h = ui.ctx().animate_bool_with_time(Id::new(("wgrow", k)), over, 0.16);
                    let inl = self.in_library(&it.url);
                    if h > 0.01 {
                        grown.push((h, k, cr));
                    } else {
                        self.wc_card(&pp, cr, it, inl);
                    }
                    let br = Rect::from_min_size(Pos2::new(cr.left(), cr.bottom() + 12.0), Vec2::new(cw - 6.0, 28.0));
                    let label = if inl { i18n::tr("✓ LEER") } else { i18n::tr("+ BIBLIOTECA") };
                    if skew_button(ui, br, label, if inl { INK } else { ORANGE }, if inl { WHITE } else { INK }, body(12.0), Id::new(("wcadd", k))).clicked() {
                        if inl {
                            open = Some(it.url.clone());
                        } else {
                            add = Some(it.clone());
                        }
                    }
                    let resp = ui.interact(cr, Id::new(("wccard", k)), egui::Sense::click());
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if resp.double_clicked() && inl {
                        open = Some(it.url.clone());
                    } else if resp.clicked() {
                        ficha = Some(it.clone());
                    }
                    if self.ficha.as_ref().is_some_and(|f| f.key == it.url) {
                        pp.add(Shape::closed_line(skew_points(cr.expand(6.0), 18.0), Stroke::new(4.0, ORANGE)));
                    }
                    if resp.secondary_clicked() && inl {
                        remove = Some(it.url.clone());
                    }
                }
                // las que crecen con el mouse, encima de las demás
                grown.sort_by(|a, b| a.0.total_cmp(&b.0));
                for (h, k, cr) in grown {
                    let sc = 1.0 + 0.16 * ease_out_back(h);
                    let big = Rect::from_center_size(cr.center() - Vec2::new(0.0, 10.0 * h), cr.size() * sc);
                    let it = &items[k];
                    let inl = self.in_library(&it.url);
                    self.wc_card(&pp, big, it, inl);
                }
            });
        });
        if want_more {
            self.wc_more();
        }
        if let Some(it) = ficha {
            if self.in_library(&it.url) {
                self.open_ficha(it.url.clone(), None);
            } else {
                self.open_ficha(it.url.clone(), Some(it));
            }
        }
        if let Some(it) = add {
            self.add_web(&it);
        }
        if let Some(u) = remove {
            self.remove_web(&u);
            self.toast(i18n::tr("Quitado de la biblioteca"));
        }
        if let Some(u) = open {
            if let Some(i) = self.series.iter().position(|s| s.key == u) {
                self.continue_series(i);
            }
        }
    }
}


fn toggle(v: &mut Vec<String>, x: &str) {
    if v.iter().any(|y| y == x) {
        v.retain(|y| y != x);
    } else {
        v.push(x.to_string());
    }
}
