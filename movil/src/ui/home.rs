//! Inicio: la portada grande del que venías leyendo (deslizás para pasar entre los que leés),
//! y debajo CAPÍTULOS NUEVOS y POPULARES.
use super::*;
use crate::app::App;
use crate::sources::Item;
use crate::store;

const HERO_H: f32 = 352.0;
const TAN5: f32 = 0.0875;

pub fn home(app: &mut App, ui: &mut egui::Ui, r: Rect, t: f64) {
    const ROW: f32 = 196.0;
    // tu biblioteca: grilla de 3 al final
    let lib_cols = 3usize;
    let gap = 18.0;
    let cw = ((r.width() - 44.0 - gap * (lib_cols as f32 - 1.0)) / lib_cols as f32).floor();
    let ch = (cw * 1.38).floor();
    let lib_rows = app.store.series.len().div_ceil(lib_cols);
    let lib_h = if app.store.series.is_empty() { 0.0 } else { 52.0 + lib_rows as f32 * (ch + gap + 10.0) };
    let extra = app.home_rows.len() as f32 * ROW;
    let total_h = HERO_H + 24.0 + 2.0 * ROW + extra + lib_h + 30.0;
    ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
        egui::ScrollArea::vertical().id_salt("home").auto_shrink([false, false]).show(ui, |ui| {
            let (area, _) = ui.allocate_exact_size(Vec2::new(r.width(), total_h), egui::Sense::hover());
            hero(app, ui, Rect::from_min_size(area.min, Vec2::new(area.width(), HERO_H)), t);
            let mut y = area.top() + HERO_H + 24.0;
            new_row(app, ui, Rect::from_min_size(Pos2::new(area.left(), y), Vec2::new(area.width(), 190.0)));
            y += ROW;
            popular_row(app, ui, Rect::from_min_size(Pos2::new(area.left(), y), Vec2::new(area.width(), 190.0)));
            y += ROW;
            for k in 0..app.home_rows.len() {
                source_row(app, ui, Rect::from_min_size(Pos2::new(area.left(), y), Vec2::new(area.width(), 190.0)), k);
                y += ROW;
            }
            if !app.store.series.is_empty() {
                library_grid(app, ui, Rect::from_min_size(Pos2::new(area.left(), y), Vec2::new(area.width(), lib_h)), lib_cols, cw, ch, gap);
            }
        });
    });
}

/// Una fila de la fuente principal (RECIÉN SALIDOS, NUEVOS…).
fn source_row(app: &mut App, ui: &mut egui::Ui, r: Rect, k: usize) {
    let p = ui.painter_at(r);
    let name = app.home_rows[k].name.clone();
    section(&p, Pos2::new(r.left() + 16.0, r.top()), &name, k % 2 == 1);
    let items: Vec<(Item, Option<String>)> = match &app.home_rows[k].items {
        Some(Ok(v)) => v.iter().take(30).map(|it| (it.clone(), if app.store.find(&it.url).is_some() { None } else { Some("+".to_string()) })).collect(),
        Some(Err(e)) => {
            paragraph(&p, Pos2::new(r.left() + 22.0, r.top() + 46.0), &format!("No se pudo traer: {e}"), 12.0, r.width() - 44.0, 60.0);
            return;
        }
        None => {
            paragraph(&p, Pos2::new(r.left() + 22.0, r.top() + 46.0), "cargando…", 13.0, r.width() - 44.0, 60.0);
            return;
        }
    };
    if let Some(it) = cover_row(app, ui, Rect::from_min_max(Pos2::new(r.left(), r.top() + 32.0), r.max), &format!("row_src_{k}"), &items) {
        app.open_ficha(it);
    }
}

/// Todo lo que tenés guardado, del último leído al primero.
#[allow(clippy::too_many_arguments)]
fn library_grid(app: &mut App, ui: &mut egui::Ui, r: Rect, cols: usize, cw: f32, ch: f32, gap: f32) {
    let p = ui.painter_at(r);
    let lr = section(&p, Pos2::new(r.left() + 16.0, r.top()), "TU BIBLIOTECA", true);
    p.text(Pos2::new(lr.right() + 10.0, lr.center().y), Align2::LEFT_CENTER, format!("{}", app.store.series.len()), dela(14.0), INK);
    let mut order: Vec<usize> = (0..app.store.series.len()).collect();
    order.sort_by_key(|i| std::cmp::Reverse(app.store.series[*i].last_read));
    let clip = ui.clip_rect();
    let mut open = None;
    for (k, i) in order.into_iter().enumerate() {
        let (row, col) = (k / cols, k % cols);
        let cr = Rect::from_min_size(Pos2::new(r.left() + 22.0 + col as f32 * (cw + gap), r.top() + 52.0 + row as f32 * (ch + gap + 10.0)), Vec2::new(cw, ch));
        if !clip.expand(ch).intersects(cr) {
            continue;
        }
        let s = &app.store.series[i];
        let it = Item { title: s.title.clone(), url: s.url.clone(), cover: s.cover.clone() };
        let n = s.chapters.len();
        let (done, new) = (s.done, s.new_count);
        if cover(app, ui, cr, &it.cover, Some(&it.title), Id::new(("lib_grid", i))).clicked() {
            open = Some(it);
        }
        let p = ui.painter();
        // capítulos leídos / total, y lo nuevo
        if n > 0 {
            let lab = if done >= n { "✓ AL DÍA".to_string() } else { format!("{done}/{n}") };
            let g = p.layout_no_wrap(lab, body(10.0), INK);
            let br = Rect::from_min_size(Pos2::new(cr.left() + 4.0, cr.top() - 9.0), g.size() + Vec2::new(10.0, 4.0));
            skew_box(p, br, 5.0, WHITE, Stroke::new(2.0, INK));
            p.galley(br.min + Vec2::new(5.0, 2.0), g, INK);
        }
        if new > 0 {
            let g = p.layout_no_wrap(format!("+{new}"), body(10.0), INK);
            let br = Rect::from_min_size(Pos2::new(cr.right() - g.size().x - 8.0, cr.top() - 9.0), g.size() + Vec2::new(10.0, 4.0));
            skew_box(p, br, 5.0, ORANGE, Stroke::new(2.0, INK));
            p.galley(br.min + Vec2::new(5.0, 2.0), g, INK);
        }
    }
    if let Some(it) = open {
        app.open_ficha(it);
    }
}

fn hero(app: &mut App, ui: &mut egui::Ui, r: Rect, t: f64) {
    let reading = app.store.reading();
    let p = ui.painter_at(r.expand2(Vec2::new(0.0, 20.0)));
    let top = r.top() - 20.0;
    let w = r.width();
    let lift = w * TAN5;
    let pts = [Pos2::new(r.left(), top), Pos2::new(r.right(), top), Pos2::new(r.right(), r.bottom() - lift), Pos2::new(r.left(), r.bottom())];
    let bounds = Rect::from_min_max(Pos2::new(r.left(), top), Pos2::new(r.right(), r.bottom()));
    if reading.is_empty() {
        p.add(Shape::convex_polygon(pts.to_vec(), INK, Stroke::NONE));
        let has_src = !crate::sources::installed().is_empty();
        let (msg, btn, to) = if has_src { ("Elegí algo para leer", "EXPLORAR →", Screen::Explore) } else { ("Instalá una fuente para empezar", "IR A AJUSTES →", Screen::Settings) };
        let g = p.layout(msg.to_uppercase(), dela(30.0), WHITE, w - 90.0);
        let h = g.size().y;
        p.galley(Pos2::new(r.left() + 22.0, r.top() + 110.0), g, WHITE);
        p.text(Pos2::new(r.left() + 22.0, r.top() + 118.0 + h), Align2::LEFT_TOP, "lo que vayas leyendo aparece acá, bien grande", body(13.0), ORANGE);
        let b = Rect::from_min_size(Pos2::new(r.left() + 22.0, r.top() + 156.0 + h), Vec2::new(200.0, 46.0));
        if skew_button(ui, b, btn, ORANGE, INK, dela(15.0), Id::new("hero_empty")).clicked() {
            app.go_tab(to);
        }
        bottom_edge(&p, pts);
        return;
    }
    app.hero = app.hero.min(reading.len() - 1);
    let si = reading[app.hero];
    let s = app.store.series[si].clone();
    // la portada llenando la rebanada (y se corre con el dedo)
    let resp = ui.interact(r, Id::new("hero_swipe"), egui::Sense::click_and_drag());
    if resp.dragged() {
        app.hero_drag += resp.drag_delta().x;
    }
    if resp.drag_stopped() {
        if app.hero_drag < -60.0 && app.hero + 1 < reading.len() {
            app.hero += 1;
        } else if app.hero_drag > 60.0 && app.hero > 0 {
            app.hero -= 1;
        }
        app.hero_drag = 0.0;
    }
    let dx = app.hero_drag * 0.5;
    let shifted = pts.map(|q| q + Vec2::new(dx, 0.0));
    match app.cover(&s.cover) {
        Some(tex) => image_quad(&p, tex.id(), tex.size_vec2(), shifted, bounds.translate(Vec2::new(dx, 0.0)), WHITE),
        None => {
            p.add(Shape::convex_polygon(shifted.to_vec(), cover_color(&s.url), Stroke::NONE));
        }
    }
    bottom_edge(&p, pts);
    // etiqueta
    let lab = format!("SEGUÍ LEYENDO · {}/{}", app.hero + 1, reading.len());
    let g = p.layout_no_wrap(lab, dela(11.0), WHITE);
    let lr = Rect::from_min_size(Pos2::new(r.left() + 16.0, r.top() + 38.0), g.size() + Vec2::new(20.0, 8.0));
    skew_box(&p, lr, 8.0, INK, Stroke::NONE);
    p.galley(lr.min + Vec2::new(10.0, 4.0), g, WHITE);
    // número del episodio que se llena con el avance del capítulo
    let ch = s.chapter.min(s.chapters.len().saturating_sub(1));
    let num = s.chapters.get(ch).map(|c| store::chapter_number(c, ch)).unwrap_or_else(|| "1".into());
    let frac = if s.pages == 0 { 0.0 } else { ((s.page + 1) as f32 / s.pages as f32).min(1.0) };
    let shown = if num.len() == 1 { format!("0{num}") } else { num.clone() };
    filled_num(&p, Pos2::new(r.right() - 20.0, r.top() + 118.0), Align2::RIGHT_TOP, &shown, if shown.len() > 3 { 64.0 } else { 92.0 }, frac, true);
    // franja con el título
    let band_top = r.top() + 232.0;
    let g = p.layout(s.title.clone(), dela(22.0), WHITE, w * 0.56);
    let bw = g.size().x.max(150.0) + 36.0;
    let bh = g.size().y + 30.0;
    let bp = [Pos2::new(r.left(), band_top), Pos2::new(r.left() + bw, band_top - bw * TAN5), Pos2::new(r.left() + bw, band_top - bw * TAN5 + bh), Pos2::new(r.left(), band_top + bh)];
    p.add(Shape::convex_polygon(bp.to_vec(), INK, Stroke::NONE));
    let gy = band_top + 6.0 - bw * TAN5 * 0.3;
    let gh = g.size().y;
    p.galley(Pos2::new(r.left() + 18.0, gy), g, WHITE);
    let sub = if s.chapters.is_empty() { "trayendo capítulos…".to_string() } else { if s.pages > 0 { format!("EP.{num} · PÁG {} DE {} · quedan {}", s.page + 1, s.pages, s.pages.saturating_sub(s.page + 1)) } else { format!("EP.{num} · {} caps", s.chapters.len()) } };
    p.text(Pos2::new(r.left() + 18.0, gy + gh + 2.0), Align2::LEFT_TOP, sub, body(11.0), ORANGE);
    // seguir
    let b = Rect::from_min_size(Pos2::new(r.right() - 140.0, r.top() + 262.0), Vec2::new(122.0, 44.0));
    if skew_button(ui, b, "▶ SEGUIR", ORANGE, INK, dela(14.0), Id::new("hero_go")).clicked() && !s.chapters.is_empty() {
        app.open_reader(si, ch);
    } else if resp.clicked() {
        app.open_ficha(Item { title: s.title.clone(), url: s.url.clone(), cover: s.cover.clone() });
    }
    // puntitos
    let n = reading.len().min(8);
    if n < 2 {
        return;
    }
    let total: f32 = (0..n).map(|k| if k == app.hero { 24.0 } else { 12.0 }).sum::<f32>() + 6.0 * (n as f32 - 1.0);
    let mut x = r.center().x - total / 2.0;
    for k in 0..n {
        let dw = if k == app.hero { 24.0 } else { 12.0 };
        let dr = Rect::from_min_size(Pos2::new(x, r.bottom() + 6.0), Vec2::new(dw, 8.0));
        skew_box(&p, dr, 4.0, if k == app.hero { ORANGE } else { WHITE }, Stroke::new(2.0, INK));
        x += dw + 6.0;
    }
    let _ = t;
}

fn bottom_edge(p: &egui::Painter, pts: [Pos2; 4]) {
    p.line_segment([pts[3] + Vec2::new(0.0, 8.0), pts[2] + Vec2::new(0.0, 8.0)], Stroke::new(6.0, ORANGE));
    p.line_segment([pts[3], pts[2]], Stroke::new(5.0, INK));
}

/// Una fila de portadas que se desliza de costado.
fn cover_row(app: &mut App, ui: &mut egui::Ui, r: Rect, id: &str, items: &[(Item, Option<String>)]) -> Option<Item> {
    let mut hit = None;
    let (cw, ch, gap) = (84.0, 116.0, 18.0);
    ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
        egui::ScrollArea::horizontal().id_salt(id).auto_shrink([false, false]).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
            let (area, _) = ui.allocate_exact_size(Vec2::new(22.0 + items.len() as f32 * (cw + gap) + 10.0, r.height()), egui::Sense::hover());
            for (k, (it, badge)) in items.iter().enumerate() {
                let cr = Rect::from_min_size(Pos2::new(area.left() + 22.0 + k as f32 * (cw + gap), area.top() + 12.0), Vec2::new(cw, ch));
                if cover(app, ui, cr, &it.cover, Some(&it.title), Id::new((id, k))).clicked() {
                    hit = Some(it.clone());
                }
                if let Some(b) = badge {
                    let p = ui.painter();
                    let g = p.layout_no_wrap(b.clone(), body(11.0), INK);
                    let br = Rect::from_min_size(Pos2::new(cr.right() - g.size().x - 6.0, cr.top() - 10.0), g.size() + Vec2::new(12.0, 4.0));
                    skew_box(p, br, 6.0, if b == "+" { WHITE } else { ORANGE }, Stroke::new(2.0, INK));
                    p.galley(br.min + Vec2::new(6.0, 2.0), g, INK);
                }
            }
        });
    });
    hit
}

fn new_row(app: &mut App, ui: &mut egui::Ui, r: Rect) {
    let p = ui.painter_at(r);
    section(&p, Pos2::new(r.left() + 16.0, r.top()), "CAPÍTULOS NUEVOS", false);
    let mut list: Vec<&store::Series> = app.store.series.iter().filter(|s| s.new_count > 0).collect();
    list.sort_by_key(|s| std::cmp::Reverse(s.checked));
    let items: Vec<(Item, Option<String>)> = list.iter().map(|s| (Item { title: s.title.clone(), url: s.url.clone(), cover: s.cover.clone() }, Some(format!("+{}", s.new_count)))).collect();
    if items.is_empty() {
        let msg = if app.store.series.is_empty() { "Cuando agregues mangas, acá aparecen los capítulos nuevos." } else { "Nada nuevo por ahora." };
        paragraph(&p, Pos2::new(r.left() + 22.0, r.top() + 46.0), msg, 13.0, r.width() - 44.0, 60.0);
        return;
    }
    if let Some(it) = cover_row(app, ui, Rect::from_min_max(Pos2::new(r.left(), r.top() + 32.0), r.max), "row_new", &items) {
        app.open_ficha(it);
    }
}

fn popular_row(app: &mut App, ui: &mut egui::Ui, r: Rect) {
    let p = ui.painter_at(r);
    section(&p, Pos2::new(r.left() + 16.0, r.top()), "POPULARES", true);
    p.text(Pos2::new(r.right() - 18.0, r.top() + 14.0), Align2::RIGHT_CENTER, crate::sources::main_name(), body(11.0), INK);
    let items: Vec<(Item, Option<String>)> = match &app.popular {
        Some(Ok((v, _))) => v
            .iter()
            .take(30)
            .map(|tr| {
                let have = app.store.find(&tr.url).is_some();
                (Item { title: tr.title.clone(), url: tr.url.clone(), cover: tr.cover.clone() }, if have { None } else { Some("+".to_string()) })
            })
            .collect(),
        Some(Err(e)) => {
            paragraph(&p, Pos2::new(r.left() + 22.0, r.top() + 46.0), &format!("No se pudo traer: {e}"), 12.0, r.width() - 44.0, 60.0);
            return;
        }
        None => {
            let msg = if crate::sources::installed().is_empty() { "Instalá una fuente en Ajustes para ver lo más leído." } else { "trayendo lo más leído…" };
            paragraph(&p, Pos2::new(r.left() + 22.0, r.top() + 46.0), msg, 13.0, r.width() - 44.0, 60.0);
            return;
        }
    };
    if let Some(it) = cover_row(app, ui, Rect::from_min_max(Pos2::new(r.left(), r.top() + 32.0), r.max), "row_pop", &items) {
        if it.url.is_empty() {
            // vino de AniList (sin fuente): se busca por el nombre
            app.search.query = it.title.clone();
            app.go_tab(Screen::Search);
            app.search_go();
        } else {
            app.open_ficha(it);
        }
    }
}
