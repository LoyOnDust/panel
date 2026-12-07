//! Explorar una fuente (pestañas por fuente, orden, buscador y grilla que sigue cargando)
//! y Buscar (en tu biblioteca y en tu fuente principal).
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
            for (k, it) in items.iter().enumerate() {
                let (row, col) = (k / cols, k % cols);
                let cr = Rect::from_min_size(Pos2::new(area.left() + 24.0 + col as f32 * (cw + gap), area.top() + 14.0 + row as f32 * (ch + gap)), Vec2::new(cw, ch));
                if !clip.expand(ch).intersects(cr) {
                    continue;
                }
                if cover(app, ui, cr, &it.cover, Some(&it.title), Id::new((id, k))).clicked() {
                    hit = Some(it.clone());
                }
                if app.store.find(&it.url).is_some() {
                    let p = ui.painter();
                    let br = Rect::from_min_size(Pos2::new(cr.left() + 8.0, cr.top() - 9.0), Vec2::new(86.0, 20.0));
                    skew_box(p, br, 6.0, ORANGE, Stroke::new(2.0, INK));
                    p.text(br.center(), Align2::CENTER_CENTER, "EN TU LISTA", body(11.0), INK);
                }
            }
            area
        });
        near_end = out.content_size.y - (out.state.offset().y + out.inner_rect.height()) < ch * 2.0;
    });
    (hit, near_end)
}

pub fn explore(app: &mut App, ui: &mut egui::Ui, r: Rect, t: f64) {
    let p = ui.painter_at(r);
    title_band(&p, r, "EXPLORAR");
    let installed = sources::installed();
    if installed.is_empty() {
        let (h, _) = paragraph(&p, Pos2::new(r.left() + 22.0, r.top() + 140.0), "Panel no trae sitios adentro. Instalá una fuente con un toque en Ajustes y acá vas a ver su catálogo.", 15.0, r.width() - 44.0, 120.0);
        let b = Rect::from_min_size(Pos2::new(r.left() + 22.0, r.top() + 156.0 + h), Vec2::new(210.0, 46.0));
        if skew_button(ui, b, "IR A AJUSTES →", ORANGE, INK, dela(15.0), Id::new("ex_cfg")).clicked() {
            app.go_tab(Screen::Settings);
        }
        return;
    }
    if app.explore.src.is_empty() || sources::by_id(&app.explore.src).is_none() {
        app.explore.src = sources::main().map(|s| s.id).unwrap_or_default();
    }
    if app.explore.items.is_empty() && !app.explore.loading && app.explore.error.is_empty() {
        app.explore_search();
    }
    // pestañas: una por fuente
    let mut x = r.left() + 16.0;
    let ty = r.top() + 112.0;
    let mut pick: Option<String> = None;
    for s in &installed {
        let on = s.id == app.explore.src;
        let w = s.name.chars().count() as f32 * 9.5 + 34.0;
        if x + w > r.right() - 8.0 {
            break;
        }
        if skew_button(ui, Rect::from_min_size(Pos2::new(x, ty), Vec2::new(w, 36.0)), &s.name.to_uppercase(), if on { ORANGE } else { WHITE }, INK, body(12.0), Id::new(("ex_src", &s.id))).clicked() && !on {
            pick = Some(s.id.clone());
        }
        x += w + 10.0;
    }
    if let Some(id) = pick {
        app.explore.src = id;
        app.explore.sort = 0;
        app.explore.include.clear();
        app.explore.exclude.clear();
        app.explore.status.clear();
        app.explore.types.clear();
        app.explore_search();
    }
    // buscador
    let sr = Rect::from_min_size(Pos2::new(r.left() + 16.0, ty + 50.0), Vec2::new(r.width() - 32.0, 44.0));
    let name = sources::by_id(&app.explore.src).map(|s| s.name).unwrap_or_default();
    let resp = text_field(ui, sr, &mut app.explore.query, &format!("Buscar en {name}…"), "ex_q");
    if resp.lost_focus() && (ui.input(|i| i.key_pressed(egui::Key::Enter)) || !app.explore.query.trim().is_empty()) {
        app.explore_search();
    }
    // orden (solo sin texto)
    let mut gy = sr.bottom() + 12.0;
    if app.explore.query.trim().is_empty() {
        let sorts = sources::by_id(&app.explore.src).map(|s| s.filters.sorts.clone()).unwrap_or_default();
        // FILTROS primero (se ve siempre), después los órdenes
        let nf = app.explore.include.len() + app.explore.exclude.len() + app.explore.status.len() + app.explore.types.len();
        let fl = if nf > 0 { format!("FILTROS · {nf}") } else { "FILTROS".to_string() };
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
        if skew_button(ui, b, "✕ LIMPIAR", WHITE, INK, body(12.0), Id::new("ex_clear")).clicked() {
            app.explore.query.clear();
            app.explore_search();
        }
        gy += 44.0;
    }
    let gr = Rect::from_min_max(Pos2::new(r.left(), gy), r.max);
    if !app.explore.error.is_empty() && app.explore.items.is_empty() {
        let p = ui.painter_at(gr);
        let (h, _) = paragraph(&p, gr.min + Vec2::new(22.0, 10.0), &format!("{name} no respondió: {}", app.explore.error), 13.0, gr.width() - 44.0, 120.0);
        let b = Rect::from_min_size(gr.min + Vec2::new(22.0, 24.0 + h), Vec2::new(160.0, 40.0));
        if skew_button(ui, b, "REINTENTAR", ORANGE, INK, body(13.0), Id::new("ex_retry")).clicked() {
            app.explore_search();
        }
        return;
    }
    if app.explore.items.is_empty() && app.explore.loading {
        let dots = ".".repeat(((t * 3.0) as usize % 3) + 1);
        ui.painter_at(gr).text(gr.min + Vec2::new(22.0, 14.0), Align2::LEFT_TOP, format!("cargando{dots}"), body(14.0), INK);
        ui.ctx().request_repaint();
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
    if app.explore.filters_open {
        filters_sheet(app, ui, r);
    }
}

/// Filtros de la fuente: tipo, estado y géneros (un toque incluye, otro excluye, otro saca).
fn filters_sheet(app: &mut App, ui: &mut egui::Ui, r: Rect) {
    let Some(spec) = sources::by_id(&app.explore.src) else {
        app.explore.filters_open = false;
        return;
    };
    let p = ui.painter_at(r);
    p.rect_filled(r, 0.0, alpha(INK, 0.55));
    let sh = Rect::from_min_max(Pos2::new(r.left(), r.top() + 70.0), r.max);
    ui.interact(r, Id::new("flt_block"), egui::Sense::click_and_drag());
    p.rect_filled(sh, 0.0, BG);
    p.line_segment([sh.left_top(), sh.right_top()], Stroke::new(4.0, ORANGE));
    section(&p, sh.min + Vec2::new(16.0, 18.0), "FILTROS", true);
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
            for (title, opts, kind) in [("TIPO", &types, 0), ("ESTADO", &status, 1), ("GÉNEROS", &tags, 2)] {
                if opts.is_empty() {
                    continue;
                }
                let sub = if kind == 2 { "  · un toque incluye, otro excluye" } else { "" };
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
                paragraph(&p, Pos2::new(area.left() + 18.0, y), "Esta fuente no tiene filtros (o todavía no los trajo: probá en un ratito).", 13.0, area.width() - 36.0, 60.0);
            }
        });
    });
    // abajo: limpiar y aplicar
    let fy = sh.bottom() - foot + 14.0;
    let bw = (w - 48.0) / 2.0;
    if skew_button(ui, Rect::from_min_size(Pos2::new(sh.left() + 16.0, fy), Vec2::new(bw, 48.0)), "LIMPIAR", WHITE, INK, dela(14.0), Id::new("flt_clear")).clicked() {
        let e = &mut app.explore;
        e.include.clear();
        e.exclude.clear();
        e.status.clear();
        e.types.clear();
    }
    if skew_button(ui, Rect::from_min_size(Pos2::new(sh.left() + 32.0 + bw, fy), Vec2::new(bw, 48.0)), "APLICAR", ORANGE, INK, dela(14.0), Id::new("flt_go")).clicked() {
        app.explore.filters_open = false;
        app.explore_search();
    }
}

pub fn search(app: &mut App, ui: &mut egui::Ui, r: Rect, t: f64) {
    let p = ui.painter_at(r);
    title_band(&p, r, "BUSCAR");
    let sr = Rect::from_min_size(Pos2::new(r.left() + 16.0, r.top() + 116.0), Vec2::new(r.width() - 32.0, 46.0));
    let resp = text_field(ui, sr, &mut app.search.query, "Un manga, de tu lista o de tu fuente…", "se_q");
    if resp.lost_focus() {
        app.search_go();
    }
    let q = app.search.query.trim().to_lowercase();
    let mine: Vec<Item> = if q.is_empty() {
        vec![]
    } else {
        app.store.series.iter().filter(|s| s.title.to_lowercase().contains(&q)).map(|s| Item { title: s.title.clone(), url: s.url.clone(), cover: s.cover.clone() }).collect()
    };
    let mut items = mine.clone();
    for it in &app.search.items {
        if !items.iter().any(|x| x.url == it.url) {
            items.push(it.clone());
        }
    }
    let y = sr.bottom() + 14.0;
    let lab = if q.is_empty() {
        "Escribí y tocá Enter (o salí del campo).".to_string()
    } else if app.search.loading {
        let dots = ".".repeat(((t * 3.0) as usize % 3) + 1);
        ui.ctx().request_repaint();
        format!("{} en tu lista · buscando en {}{dots}", mine.len(), sources::main_name())
    } else {
        format!("{} en tu lista · {} en {}", mine.len(), app.search.items.len(), sources::main_name())
    };
    p.text(Pos2::new(r.left() + 18.0, y), Align2::LEFT_TOP, lab, body(12.0), INK);
    let gr = Rect::from_min_max(Pos2::new(r.left(), y + 24.0), r.max);
    let (hit, _) = grid(app, ui, gr, &items, "se_grid", false);
    if let Some(it) = hit {
        app.open_ficha(it);
    }
}
