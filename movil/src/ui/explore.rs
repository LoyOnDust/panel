//! Explorar una fuente (pestañas por fuente, orden, buscador y grilla que sigue cargando)
//! y Buscar (en tu biblioteca y en tu fuente principal).
use crate::i18n::{self, tf};
use super::*;
use crate::app::App;
use crate::sources::{self, Item};

fn title_band(p: &egui::Painter, r: Rect, txt: &str) {
    let ang = -0.07f32;
    let h = 56.0;
    let top = r.top() + 26.0;
    let pts = |dy: f32| vec![Pos2::new(r.left() - 30.0, top + dy + 30.0), Pos2::new(r.left() + 330.0, top + dy + 30.0 + 360.0 * ang), Pos2::new(r.left() + 330.0, top + dy + 30.0 + 360.0 * ang + h), Pos2::new(r.left() - 30.0, top + dy + 30.0 + h)];
    p.add(Shape::convex_polygon(pts(8.0), ORANGE, Stroke::NONE));
    p.add(Shape::convex_polygon(pts(0.0), INK, Stroke::NONE));
    let g = p.layout_no_wrap(txt.to_string(), dela(26.0), WHITE);
    let y = top + 30.0 + h / 2.0 + 18.0 * ang * 10.0 - g.size().y / 2.0;
    p.add(egui::epaint::TextShape::new(Pos2::new(r.left() + 20.0, y), g, WHITE).with_angle(ang));
}

/// Mientras llega la primera página: la grilla con portadas vacías y un brillo que las recorre.
fn skeleton_grid(ui: &egui::Ui, r: Rect, t: f64) {
    let p = ui.painter_at(r);
    let cols = if r.width() > 560.0 { 3 } else { 2 };
    let gap = 26.0;
    let cw = ((r.width() - 48.0 - gap * (cols as f32 - 1.0)) / cols as f32).floor();
    let ch = (cw * 1.38).floor();
    let mut k = 0;
    let mut y = r.top() + 14.0;
    while y < r.bottom() {
        for col in 0..cols {
            let cr = Rect::from_min_size(Pos2::new(r.left() + 24.0 + col as f32 * (cw + gap), y), Vec2::new(cw, ch));
            let wave = ((t as f32 * 2.2 - k as f32 * 0.35).sin() * 0.5 + 0.5).powf(2.0);
            skew_box(&p, cr.translate(Vec2::splat(5.0)), cr.height() * 0.1, alpha(INK, 0.10), Stroke::NONE);
            skew_box(&p, cr, cr.height() * 0.1, alpha(INK, 0.07 + 0.08 * wave), Stroke::new(2.0, alpha(INK, 0.18)));
            p.rect_filled(Rect::from_min_size(Pos2::new(cr.left() + 12.0, cr.bottom() - 18.0), Vec2::new(cw * 0.55, 8.0)), 2.0, alpha(INK, 0.10 + 0.06 * wave));
            k += 1;
        }
        y += ch + gap;
    }
    ui.ctx().request_repaint();
}

/// Grilla de 2 columnas. Devuelve el que se tocó y si se llegó al final (para cargar más).
fn grid(app: &mut App, ui: &mut egui::Ui, r: Rect, items: &[Item], id: &str, scroll_top: bool) -> (Option<Item>, bool) {
    let mut hit = None;
    let mut near_end = false;
    let cols = if r.width() > 560.0 { 3 } else { 2 };
    let gap = 26.0;
    let cw = ((r.width() - 48.0 - gap * (cols as f32 - 1.0)) / cols as f32).floor();
    let ch = (cw * 1.38).floor();
    let rows = items.len().div_ceil(cols);
    ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
        let mut sa = egui::ScrollArea::vertical().id_salt(id).auto_shrink([false, false]);
        if scroll_top {
            sa = sa.vertical_scroll_offset(0.0);
        }
        let out = sa.show(ui, |ui| {
            let (area, _) = ui.allocate_exact_size(Vec2::new(r.width(), rows as f32 * (ch + gap) + 60.0), egui::Sense::hover());
            let clip = ui.clip_rect();
            // cuándo apareció cada portada (para que entren de a una, con un fundido corto)
            let now = ui.input(|i| i.time);
            let mem = Id::new(("ex_appear", id));
            let mut seen: std::collections::HashMap<String, f64> = ui.ctx().data(|d| d.get_temp(mem)).unwrap_or_default();
            if seen.len() > 3000 {
                seen.clear();
            }
            let mut fresh = 0;
            let mut animating = false;
            for (k, it) in items.iter().enumerate() {
                let (row, col) = (k / cols, k % cols);
                let cr = Rect::from_min_size(Pos2::new(area.left() + 24.0 + col as f32 * (cw + gap), area.top() + 14.0 + row as f32 * (ch + gap)), Vec2::new(cw, ch));
                if !clip.intersects(cr.expand(4.0)) {
                    // las que vienen abajo (hasta 3 filas) ya piden su portada, así llegan bajadas
                    if cr.top() > clip.bottom() && cr.top() < clip.bottom() + (ch + gap) * 3.0 {
                        let _ = app.cover(&it.cover);
                    }
                    continue;
                }
                let t0 = *seen.entry(it.url.clone()).or_insert_with(|| {
                    fresh += 1;
                    now + (fresh - 1) as f64 * 0.045
                });
                let a = (((now - t0) / 0.28) as f32).clamp(0.0, 1.0);
                let e = 1.0 - (1.0 - a).powi(3);
                if a < 1.0 {
                    animating = true;
                }
                let clicked = ui
                    .scope(|ui| {
                        ui.multiply_opacity(e);
                        cover_item(app, ui, cr.translate(Vec2::new(0.0, 18.0 * (1.0 - e))), it, Id::new((id, k))).clicked()
                    })
                    .inner;
                if clicked && a > 0.5 {
                    hit = Some(it.clone());
                }
                if app.store.find(&it.url).is_some() {
                    let p = ui.painter();
                    let br = Rect::from_min_size(Pos2::new(cr.left() + 8.0, cr.top() - 9.0), Vec2::new(86.0, 20.0));
                    skew_box(p, br, 6.0, ORANGE, Stroke::new(2.0, INK));
                    p.text(br.center(), Align2::CENTER_CENTER, i18n::tr("EN TU LISTA"), body(11.0), INK);
                }
            }
            ui.ctx().data_mut(|d| d.insert_temp(mem, seen));
            if animating {
                ui.ctx().request_repaint();
            }
            area
        });
        // la página siguiente se pide con 4 filas de anticipación (antes, al llegar casi al final)
        near_end = out.content_size.y - (out.state.offset().y + out.inner_rect.height()) < (ch + gap) * 4.0;
    });
    (hit, near_end)
}

pub fn explore(app: &mut App, ui: &mut egui::Ui, r: Rect, t: f64) {
    explore_body(app, ui, r, t);
    // los filtros suben desde abajo y bajan al cerrarse
    let k = slide(ui.ctx(), Id::new("flt_slide"), app.explore.filters_open);
    if k > 0.0 {
        filters_sheet(app, ui, r, k);
    }
}

fn explore_body(app: &mut App, ui: &mut egui::Ui, r: Rect, t: f64) {
    let p = ui.painter_at(r);
    title_band(&p, r, i18n::tr("EXPLORAR"));
    let installed = sources::installed();
    let lib = crate::app::LIB;
    // TODAS ya no existe (el buscador de arriba busca en todas): si quedó elegida, vuelve a MIS MANGAS
    let all = false;
    if app.explore.src != lib && sources::by_id(&app.explore.src).is_none() {
        app.explore.src = lib.to_string();
    }
    // el buscador de arriba busca en tus mangas y en todas tus fuentes a la vez (era la pestaña BUSCAR)
    let sr = Rect::from_min_size(Pos2::new(r.left() + 16.0, r.top() + 108.0), Vec2::new(r.width() - 32.0, 46.0));
    let resp = text_field(ui, sr, &mut app.search.query, i18n::tr("Buscar un manga en todas tus fuentes…"), "se_q");
    if resp.lost_focus() {
        app.search_go();
    }
    if !app.search.query.trim().is_empty() {
        let xb = Rect::from_min_size(Pos2::new(sr.right() - 44.0, sr.top() + 6.0), Vec2::new(36.0, 34.0));
        if skew_button(ui, xb, "✕", WHITE, INK, dela(13.0), Id::new("se_clear")).clicked() {
            app.search.query.clear();
            app.search.asked.clear();
            app.search.items.clear();
            app.search.loading = false;
        } else {
            search_results(app, ui, r, sr.bottom() + 14.0, t);
            return;
        }
    }
    // pestañas: MIS MANGAS, TODAS y una por fuente. Si no entran en la pantalla, la fila se desliza
    // de costado (antes las que no entraban directamente no aparecían).
    let ty = sr.bottom() + 14.0;
    let mut pick: Option<String> = None;
    let mut tabs: Vec<(String, String)> = vec![(lib.to_string(), i18n::tr("MIS MANGAS").to_string())];
    tabs.extend(installed.iter().map(|s| (s.id.clone(), s.name.to_uppercase())));
    let tab_w = |n: &str| n.chars().count() as f32 * 9.0 + 32.0;
    let total: f32 = tabs.iter().map(|(_, n)| tab_w(n) + 10.0).sum::<f32>() + 24.0;
    let strip = Rect::from_min_max(Pos2::new(r.left(), ty - 4.0), Pos2::new(r.right(), ty + 44.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(strip), |ui| {
        egui::ScrollArea::horizontal().id_salt("ex_tabs").scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
            let (area, _) = ui.allocate_exact_size(Vec2::new(total.max(strip.width()), strip.height()), egui::Sense::hover());
            let mut x = area.left() + 16.0;
            for (id, name) in &tabs {
                let on = *id == app.explore.src;
                let w = tab_w(name);
                if skew_button(ui, Rect::from_min_size(Pos2::new(x, area.top() + 4.0), Vec2::new(w, 36.0)), name, if on { ORANGE } else { WHITE }, INK, body(12.0), Id::new(("ex_src", id))).clicked() && !on {
                    pick = Some(id.clone());
                }
                x += w + 10.0;
            }
        });
    });
    if total > strip.width() {
        // aviso de que hay más para el costado
        let pp = ui.painter_at(strip);
        let fx = strip.right() - 28.0;
        let mut m = egui::Mesh::default();
        let c0 = Color32::from_rgba_unmultiplied(PAPER.r(), PAPER.g(), PAPER.b(), 0);
        m.colored_vertex(Pos2::new(fx, strip.top()), c0);
        m.colored_vertex(Pos2::new(strip.right(), strip.top()), PAPER);
        m.colored_vertex(Pos2::new(strip.right(), strip.bottom()), PAPER);
        m.colored_vertex(Pos2::new(fx, strip.bottom()), c0);
        m.add_triangle(0, 1, 2);
        m.add_triangle(0, 2, 3);
        pp.add(egui::Shape::mesh(m));
        pp.text(Pos2::new(strip.right() - 12.0, strip.center().y), egui::Align2::CENTER_CENTER, "›", dela(18.0), INK);
    }
    if let Some(id) = pick {
        app.explore.src = id;
        app.explore.sort = 0;
        app.explore.query.clear();
        app.explore.include.clear();
        app.explore.exclude.clear();
        app.explore.status.clear();
        app.explore.types.clear();
        if app.explore.src != lib {
            app.explore_search();
        }
    }
    if app.explore.src == lib {
        library(app, ui, r, ty + 50.0);
        return;
    }
    if app.explore.items.is_empty() && !app.explore.loading && app.explore.error.is_empty() {
        app.explore_search();
    }
    let sr = Rect::from_min_size(Pos2::new(r.left() + 16.0, ty + 38.0), Vec2::new(r.width() - 32.0, 0.0));
    let name = if all { i18n::tr("todas tus fuentes").to_string() } else { sources::by_id(&app.explore.src).map(|s| s.name).unwrap_or_default() };
    // orden (solo sin texto)
    let mut gy = sr.bottom() + 12.0;
    if app.explore.query.trim().is_empty() && all {
        // todas juntas: lo más leído de cada una, mezclado (los filtros son de cada sitio)
        let p = ui.painter_at(r);
        p.text(Pos2::new(r.left() + 18.0, gy + 6.0), Align2::LEFT_TOP, i18n::tr("lo más leído de todas, mezclado · para filtrar, elegí una fuente"), body(12.0), alpha(INK, 0.75));
        gy += 34.0;
    } else if app.explore.query.trim().is_empty() {
        let sorts = sources::by_id(&app.explore.src).map(|s| s.filters.sorts.clone()).unwrap_or_default();
        // FILTROS primero (se ve siempre), después los órdenes
        let nf = app.explore.include.len() + app.explore.exclude.len() + app.explore.status.len() + app.explore.types.len();
        let fl = if nf > 0 { tf!("FILTROS · {nf}", "FILTERS · {nf}") } else { i18n::tr("FILTROS").to_string() };
        let fw = fl.chars().count() as f32 * 8.6 + 28.0;
        if skew_button(ui, Rect::from_min_size(Pos2::new(r.left() + 16.0, gy), Vec2::new(fw, 32.0)), &fl, if nf > 0 { ORANGE } else { INK }, if nf > 0 { INK } else { WHITE }, body(12.0), Id::new("ex_filters")).clicked() {
            app.explore.filters_open = true;
        }
        let mut x = r.left() + 16.0 + fw + 10.0;
        let mut pick = None;
        for (k, s) in sorts.iter().enumerate() {
            let w = s[0].chars().count() as f32 * 8.2 + 26.0;
            if x + w > r.right() - 8.0 {
                break;
            }
            let on = k == app.explore.sort;
            if skew_button(ui, Rect::from_min_size(Pos2::new(x, gy), Vec2::new(w, 32.0)), &s[0], if on { INK } else { WHITE }, if on { WHITE } else { INK }, body(12.0), Id::new(("ex_sort", k))).clicked() && !on {
                pick = Some(k);
            }
            x += w + 8.0;
        }
        if let Some(k) = pick {
            app.explore.sort = k;
            app.explore_search();
        }
        gy += 44.0;
    } else {
        let b = Rect::from_min_size(Pos2::new(r.left() + 16.0, gy), Vec2::new(120.0, 32.0));
        if skew_button(ui, b, i18n::tr("✕ LIMPIAR"), WHITE, INK, body(12.0), Id::new("ex_clear")).clicked() {
            app.explore.query.clear();
            app.explore_search();
        }
        gy += 44.0;
    }
    let gr = Rect::from_min_max(Pos2::new(r.left(), gy), r.max);
    if !app.explore.error.is_empty() && app.explore.items.is_empty() {
        let p = ui.painter_at(gr);
        let (h, _) = paragraph(&p, gr.min + Vec2::new(22.0, 10.0), &tf!("{name} no respondió: {}", "{name} didn't respond: {}", app.explore.error), 13.0, gr.width() - 44.0, 120.0);
        let b = Rect::from_min_size(gr.min + Vec2::new(22.0, 24.0 + h), Vec2::new(160.0, 40.0));
        if skew_button(ui, b, i18n::tr("REINTENTAR"), ORANGE, INK, body(13.0), Id::new("ex_retry")).clicked() {
            app.explore_search();
        }
        return;
    }
    if app.explore.items.is_empty() && app.explore.loading {
        // portadas de mentira con un brillo que pasa, del mismo tamaño que la grilla real
        skeleton_grid(ui, gr, t);
        return;
    }
    let items = app.explore.items.clone();
    let top = std::mem::take(&mut app.explore.scroll_to_top);
    let (hit, end) = grid(app, ui, gr, &items, "ex_grid", top);
    if end {
        app.explore_more();
    }
    if let Some(it) = hit {
        app.open_ficha(it);
    }
}

/// Filtros de la fuente: tipo, estado y géneros (un toque incluye, otro excluye, otro saca).
fn filters_sheet(app: &mut App, ui: &mut egui::Ui, r: Rect, k: f32) {
    let Some(spec) = sources::by_id(&app.explore.src) else {
        app.explore.filters_open = false;
        return;
    };
    let p = ui.painter_at(r);
    p.rect_filled(r, 0.0, alpha(INK, 0.55 * k));
    let sh = Rect::from_min_max(Pos2::new(r.left(), r.top() + 70.0), r.max).translate(Vec2::new(0.0, (r.height() - 70.0) * (1.0 - k)));
    ui.interact(r, Id::new("flt_block"), egui::Sense::click_and_drag());
    p.rect_filled(sh, 0.0, BG);
    p.line_segment([sh.left_top(), sh.right_top()], Stroke::new(4.0, ORANGE));
    section(&p, sh.min + Vec2::new(16.0, 18.0), i18n::tr("FILTROS"), true);
    let types = sources::group_options(&spec, "types");
    let status = sources::group_options(&spec, "status");
    let tags: Vec<(String, String)> = sources::group_options(&spec, "tags").into_iter().map(|(n, v)| (sources::genero_es(&n).to_string(), v)).collect();
    let foot = 76.0;
    let body_r = Rect::from_min_max(sh.min + Vec2::new(0.0, 60.0), Pos2::new(sh.right(), sh.bottom() - foot));
    let w = r.width();
    ui.scope_builder(egui::UiBuilder::new().max_rect(body_r), |ui| {
        egui::ScrollArea::vertical().id_salt("flt_scroll").auto_shrink([false, false]).show(ui, |ui| {
            // alto: se calcula con los mismos renglones que se dibujan
            let rows_of = |v: &[(String, String)]| -> f32 {
                let (mut x, mut rows) = (16.0, 1.0);
                for (n, _) in v {
                    let bw = n.chars().count() as f32 * 7.6 + 26.0;
                    if x + bw > w - 16.0 {
                        x = 16.0;
                        rows += 1.0;
                    }
                    x += bw + 8.0;
                }
                if v.is_empty() {
                    0.0
                } else {
                    rows * 40.0 + 40.0
                }
            };
            let h = rows_of(&types) + rows_of(&status) + rows_of(&tags) + 60.0;
            let (area, _) = ui.allocate_exact_size(Vec2::new(w, h), egui::Sense::hover());
            let p = ui.painter().clone();
            let mut y = area.top() + 6.0;
            let e = &mut app.explore;
            for (title, opts, kind) in [(i18n::tr("TIPO"), &types, 0), (i18n::tr("ESTADO"), &status, 1), (i18n::tr("GÉNEROS"), &tags, 2)] {
                if opts.is_empty() {
                    continue;
                }
                let sub = if kind == 2 { i18n::tr("  · un toque incluye, otro excluye") } else { "" };
                p.text(Pos2::new(area.left() + 18.0, y + 8.0), Align2::LEFT_CENTER, format!("{title}{sub}"), dela(11.0), Color32::from_rgb(0xb3, 0x3a, 0x0a));
                y += 26.0;
                let mut x = area.left() + 16.0;
                for (k, (name, val)) in opts.iter().enumerate() {
                    let bw = name.chars().count() as f32 * 7.6 + 26.0;
                    if x + bw > area.right() - 16.0 {
                        x = area.left() + 16.0;
                        y += 40.0;
                    }
                    let (on, off) = match kind {
                        0 => (e.types.contains(val), false),
                        1 => (e.status.contains(val), false),
                        _ => (e.include.contains(val), e.exclude.contains(val)),
                    };
                    let lab = if off { format!("✕ {name}") } else { name.clone() };
                    let (fill, fg) = if on { (ORANGE, INK) } else if off { (INK, WHITE) } else { (WHITE, INK) };
                    if skew_button(ui, Rect::from_min_size(Pos2::new(x, y), Vec2::new(bw, 32.0)), &lab, fill, fg, body(12.0), Id::new(("flt", kind, k))).clicked() {
                        let toggle = |v: &mut Vec<String>| {
                            if let Some(i) = v.iter().position(|x| x == val) {
                                v.remove(i);
                            } else {
                                v.push(val.clone());
                            }
                        };
                        match kind {
                            0 => toggle(&mut e.types),
                            1 => toggle(&mut e.status),
                            _ => {
                                // nada → incluye → excluye → nada
                                if on {
                                    e.include.retain(|x| x != val);
                                    e.exclude.push(val.clone());
                                } else if off {
                                    e.exclude.retain(|x| x != val);
                                } else {
                                    e.include.push(val.clone());
                                }
                            }
                        }
                    }
                    x += bw + 8.0;
                }
                y += 52.0;
            }
            if types.is_empty() && status.is_empty() && tags.is_empty() {
                paragraph(&p, Pos2::new(area.left() + 18.0, y), i18n::tr("Esta fuente no tiene filtros (o todavía no los trajo: probá en un ratito)."), 13.0, area.width() - 36.0, 60.0);
            }
        });
    });
    // abajo: limpiar y aplicar
    let fy = sh.bottom() - foot + 14.0;
    let bw = (w - 48.0) / 2.0;
    if skew_button(ui, Rect::from_min_size(Pos2::new(sh.left() + 16.0, fy), Vec2::new(bw, 48.0)), i18n::tr("LIMPIAR"), WHITE, INK, dela(14.0), Id::new("flt_clear")).clicked() {
        let e = &mut app.explore;
        e.include.clear();
        e.exclude.clear();
        e.status.clear();
        e.types.clear();
    }
    if skew_button(ui, Rect::from_min_size(Pos2::new(sh.left() + 32.0 + bw, fy), Vec2::new(bw, 48.0)), i18n::tr("APLICAR"), ORANGE, INK, dela(14.0), Id::new("flt_go")).clicked() {
        app.explore.filters_open = false;
        app.explore_search();
    }
}

/// Lo que encontró el buscador de arriba: primero lo tuyo, después lo de todas tus fuentes.
fn search_results(app: &mut App, ui: &mut egui::Ui, r: Rect, y: f32, t: f64) {
    let p = ui.painter_at(r);
    let q = app.search.query.trim().to_lowercase();
    let mine: Vec<Item> = app.store.series.iter().filter(|s| s.title.to_lowercase().contains(&q)).map(|s| Item { title: s.title.clone(), url: s.url.clone(), cover: s.cover.clone() }).collect();
    let mut items = mine.clone();
    for it in &app.search.items {
        if !items.iter().any(|x| x.url == it.url) {
            items.push(it.clone());
        }
    }
    let lab = if app.search.asked.is_empty() {
        tf!("{} en tus mangas · tocá Enter para buscar en {}", "{} in your manga · press Enter to search {}", mine.len(), sources::main_name())
    } else if app.search.loading {
        let dots = ".".repeat(((t * 3.0) as usize % 3) + 1);
        ui.ctx().request_repaint();
        tf!("{} en tus mangas · buscando en {}{dots}", "{} in your manga · searching {}{dots}", mine.len(), sources::main_name())
    } else {
        tf!("{} en tus mangas · {} en {}", "{} in your manga · {} on {}", mine.len(), app.search.items.len(), sources::main_name())
    };
    p.text(Pos2::new(r.left() + 18.0, y), Align2::LEFT_TOP, lab, body(12.0), INK);
    let gr = Rect::from_min_max(Pos2::new(r.left(), y + 24.0), r.max);
    if items.is_empty() && app.search.loading {
        skeleton_grid(ui, gr, t);
        return;
    }
    let (hit, _) = grid(app, ui, gr, &items, "se_grid", false);
    if let Some(it) = hit {
        app.open_ficha(it);
    }
}

/// MIS MANGAS: todos tus mangas, filtrados por estado de AniList y por nombre.
fn library(app: &mut App, ui: &mut egui::Ui, r: Rect, y0: f32) {
    use crate::store::ESTADOS;
    let p = ui.painter_at(r);
    let sr = Rect::from_min_size(Pos2::new(r.left() + 16.0, y0 - 56.0), Vec2::new(r.width() - 32.0, 44.0));
    // estados: TODOS y los de AniList que tengan algo
    let count = |code: &str| (0..app.store.series.len()).filter(|i| app.store.ani_of(*i).is_some_and(|a| a.status == code)).count();
    let mut chips: Vec<(String, String, usize)> = vec![(String::new(), i18n::tr("TODOS").into(), app.store.series.len())];
    for (name, code, _) in ESTADOS {
        let name = crate::i18n::tr(name);
        let c = count(code);
        if c > 0 {
            chips.push((code.to_string(), name.to_string(), c));
        }
    }
    let mut x = r.left() + 16.0;
    let mut y = sr.bottom() + 12.0;
    for (code, name, c) in &chips {
        let lab = format!("{name} · {c}");
        let w = lab.chars().count() as f32 * 7.4 + 26.0;
        if x + w > r.right() - 12.0 {
            x = r.left() + 16.0;
            y += 40.0;
        }
        let on = app.lib_filter == *code;
        let col = ESTADOS.iter().find(|e| e.1 == code).map(|e| Color32::from_rgb(e.2[0], e.2[1], e.2[2])).unwrap_or(ORANGE);
        if skew_button(ui, Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, 32.0)), &lab, if on { col } else { WHITE }, INK, body(11.0), Id::new(("lib_st", code))).clicked() {
            app.lib_filter = code.clone();
        }
        x += w + 8.0;
    }
    y += 44.0;
    if app.store.series.is_empty() {
        paragraph(&p, Pos2::new(r.left() + 22.0, y), i18n::tr("Todavía no tenés mangas. Buscá en una fuente y tocá + AGREGAR, conectá AniList o elegí una carpeta del teléfono en Ajustes."), 14.0, r.width() - 44.0, 120.0);
        return;
    }
    let mut order: Vec<usize> = (0..app.store.series.len())
        .filter(|i| app.lib_filter.is_empty() || app.store.ani_of(*i).is_some_and(|a| a.status == app.lib_filter))
        .collect();
    order.sort_by_key(|i| std::cmp::Reverse(app.store.series[*i].last_read));
    if order.is_empty() {
        paragraph(&p, Pos2::new(r.left() + 22.0, y), i18n::tr("Nada con ese filtro."), 14.0, r.width() - 44.0, 60.0);
        return;
    }
    // grilla de 3 con capítulos leídos / nuevos
    let gr = Rect::from_min_max(Pos2::new(r.left(), y), r.max);
    let cols = 3usize;
    let gap = 18.0;
    let cw = ((r.width() - 44.0 - gap * (cols as f32 - 1.0)) / cols as f32).floor();
    let chh = (cw * 1.38).floor();
    let rows = order.len().div_ceil(cols);
    let mut open = None;
    ui.scope_builder(egui::UiBuilder::new().max_rect(gr), |ui| {
        egui::ScrollArea::vertical().id_salt("lib_grid").auto_shrink([false, false]).show(ui, |ui| {
            let (area, _) = ui.allocate_exact_size(Vec2::new(r.width(), rows as f32 * (chh + gap + 10.0) + 30.0), egui::Sense::hover());
            let clip = ui.clip_rect();
            // las que aparecen (al abrir, o al cambiar de filtro) entran de a una
            let now = ui.input(|i| i.time);
            let mem = Id::new("lib_appear");
            let (mut seen, nr): (std::collections::HashMap<String, f64>, String) = ui.ctx().data(|d| d.get_temp(mem)).unwrap_or_default();
            if nr != app.lib_filter {
                seen.clear();
            }
            let mut fresh = 0;
            for (k, i) in order.iter().copied().enumerate() {
                let (row, col) = (k / cols, k % cols);
                let cr = Rect::from_min_size(Pos2::new(area.left() + 22.0 + col as f32 * (cw + gap), area.top() + 14.0 + row as f32 * (chh + gap + 10.0)), Vec2::new(cw, chh));
                if !clip.expand(chh).intersects(cr) {
                    continue;
                }
                let s = &app.store.series[i];
                let it = Item { title: s.title.clone(), url: s.url.clone(), cover: s.cover.clone() };
                let (n, done, new) = (s.chapters.len(), s.done, s.unread());
                let st = app.store.ani_of(i).map(|a| a.status.clone()).unwrap_or_default();
                let t0 = *seen.entry(it.url.clone()).or_insert_with(|| {
                    fresh += 1;
                    now + (fresh - 1) as f64 * 0.03
                });
                let e = ease_out(((now - t0) / 0.26) as f32);
                if e < 1.0 {
                    ui.ctx().request_repaint();
                }
                if e <= 0.0 {
                    continue;
                }
                let cr = cr.translate(Vec2::new(0.0, 26.0 * (1.0 - e)));
                if cover_item(app, ui, cr, &it, Id::new(("lib_c", i))).clicked() {
                    open = Some(it);
                }
                let p = ui.painter();
                if n > 0 {
                    let lab = if done >= n { i18n::tr("✓ AL DÍA").to_string() } else { format!("{done}/{n}") };
                    let g = p.layout_no_wrap(lab, body(10.0), INK);
                    let br = Rect::from_min_size(Pos2::new(cr.left() + 4.0, cr.top() - 9.0), g.size() + Vec2::new(10.0, 4.0));
                    let fill = ESTADOS.iter().find(|e| e.1 == st).map(|e| Color32::from_rgb(e.2[0], e.2[1], e.2[2])).unwrap_or(WHITE);
                    skew_box(p, br, 5.0, fill, Stroke::new(2.0, INK));
                    p.galley(br.min + Vec2::new(5.0, 2.0), g, INK);
                }
                if new > 0 {
                    let g = p.layout_no_wrap(format!("+{new}"), body(10.0), INK);
                    let br = Rect::from_min_size(Pos2::new(cr.right() - g.size().x - 8.0, cr.top() - 9.0), g.size() + Vec2::new(10.0, 4.0));
                    skew_box(p, br, 5.0, ORANGE, Stroke::new(2.0, INK));
                    p.galley(br.min + Vec2::new(5.0, 2.0), g, INK);
                }
            }
            ui.ctx().data_mut(|d| d.insert_temp(mem, (seen, app.lib_filter.clone())));
        });
    });
    if let Some(it) = open {
        app.open_ficha(it);
    }
}
