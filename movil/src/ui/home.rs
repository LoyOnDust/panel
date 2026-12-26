//! Inicio: la portada grande del que venías leyendo (deslizás para pasar entre los que leés),
//! y debajo CAPÍTULOS NUEVOS y POPULARES.
use crate::i18n::{self, tf};
use super::*;
use crate::app::App;
use crate::sources::Item;
use crate::store;

const HERO_H: f32 = 352.0;
const TAN5: f32 = 0.0875;

pub fn home(app: &mut App, ui: &mut egui::Ui, r: Rect, t: f64) {
    const ROW: f32 = 196.0;
    // como en la compu: lo que venís leyendo, CAPS NUEVOS, POPULARES, PARA VOS y las filas de tu fuente
    // (tu biblioteca entera está en Explorar › MI BIBLIOTECA)
    let remote = app.sync_remote_items();
    let mine = local_items(app);
    let extra = app.home_rows.len() as f32 * ROW + if mine.is_empty() { 0.0 } else { ROW } + if remote.is_empty() { 0.0 } else { 150.0 };
    let total_h = HERO_H + 24.0 + 2.0 * ROW + extra + 30.0;
    // un mismo gesto mueve una sola cosa: hacia los costados la fila, hacia arriba o abajo la pantalla
    let axis = gesture_axis(ui);
    let pull = pull_to_refresh(app, ui, r, axis, t);
    let r = Rect::from_min_max(Pos2::new(r.left(), r.top() + pull), r.max);
    let off = ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
        egui::ScrollArea::vertical().id_salt("home").auto_shrink([false, false]).scroll_source(egui::scroll_area::ScrollSource { drag: if axis == Axis::Side { egui::scroll_area::DragScroll::Never } else { egui::scroll_area::DragScroll::OnTouch }, ..Default::default() }).show(ui, |ui| {
            let (area, _) = ui.allocate_exact_size(Vec2::new(r.width(), total_h), egui::Sense::hover());
            hero(app, ui, Rect::from_min_size(area.min, Vec2::new(area.width(), HERO_H)), t);
            let mut y = area.top() + HERO_H + 24.0;
            if !remote.is_empty() {
                remote_row(app, ui, Rect::from_min_size(Pos2::new(area.left(), y), Vec2::new(area.width(), 140.0)), &remote);
                y += 150.0;
            }
            if !mine.is_empty() {
                local_row(app, ui, Rect::from_min_size(Pos2::new(area.left(), y), Vec2::new(area.width(), 190.0)), &mine);
                y += ROW;
            }
            new_row(app, ui, Rect::from_min_size(Pos2::new(area.left(), y), Vec2::new(area.width(), 190.0)));
            y += ROW;
            popular_row(app, ui, Rect::from_min_size(Pos2::new(area.left(), y), Vec2::new(area.width(), 190.0)));
            y += ROW;
            for k in 0..app.home_rows.len() {
                source_row(app, ui, Rect::from_min_size(Pos2::new(area.left(), y), Vec2::new(area.width(), 190.0)), k);
                y += ROW;
            }
        })
        .state
        .offset()
        .y
    });
    ui.ctx().data_mut(|d| d.insert_temp(Id::new("home_off"), off.inner));
    // al bajar, una franja detrás de la barra del sistema (la hora y los íconos no pisan los títulos)
    let k = ((off.inner - HERO_H * 0.6) / 60.0).clamp(0.0, 1.0);
    if k > 0.0 {
        let strip = Rect::from_min_size(r.min, Vec2::new(r.width(), STATUS_H));
        ui.painter().rect_filled(strip, 0.0, alpha(BG, k));
        ui.painter().line_segment([strip.left_bottom(), strip.right_bottom()], Stroke::new(3.0, alpha(ORANGE, k)));
    }
}

/// Bajar para actualizar: arriba de todo, tirar hacia abajo muestra un cartel; al soltar pasado el
/// tope busca capítulos nuevos y lo más leído. Devuelve cuánto se corrió la pantalla.
fn pull_to_refresh(app: &mut App, ui: &egui::Ui, r: Rect, axis: Axis, t: f64) -> f32 {
    const TOPE: f32 = 80.0;
    let id = Id::new("home_pull");
    let (mut pull, mut busy): (f32, f64) = ui.ctx().data(|d| d.get_temp(id)).unwrap_or((0.0, 0.0));
    let at_top = ui.ctx().data(|d| d.get_temp::<f32>(Id::new("home_off"))).unwrap_or(0.0) <= 0.5;
    let (down, origin, dy, dt) = ui.input(|i| (i.pointer.any_down(), i.pointer.press_origin(), i.pointer.delta().y, i.stable_dt.min(0.05)));
    let mine = origin.is_some_and(|o| r.contains(o));
    let ease = |from: f32, to: f32| from + (to - from) * (1.0 - (-dt * 14.0).exp());
    let label;
    if busy > 0.0 {
        let el = t - busy;
        let (target, lab) = if el < 1.3 { (64.0, i18n::tr("BUSCANDO…")) } else if el < 1.9 { (64.0, i18n::tr("¡LISTO!")) } else { (0.0, i18n::tr("¡LISTO!")) };
        pull = ease(pull, target);
        label = lab;
        if el >= 1.9 && pull < 0.5 {
            pull = 0.0;
            busy = 0.0;
        }
    } else if down && mine && axis == Axis::Down && at_top && (dy > 0.0 || pull > 0.0) {
        // con resistencia: cuanto más tirás, menos baja
        pull = (pull + dy * (0.6 - pull / 300.0).max(0.2)).clamp(0.0, 120.0);
        label = if pull >= TOPE { i18n::tr("SOLTÁ PARA BUSCAR") } else { i18n::tr("BAJÁ PARA ACTUALIZAR") };
    } else if !down && pull >= TOPE {
        busy = t;
        app.refresh_all();
        label = i18n::tr("BUSCANDO…");
    } else {
        pull = ease(pull, 0.0);
        if pull < 0.5 {
            pull = 0.0;
        }
        label = i18n::tr("BAJÁ PARA ACTUALIZAR");
    }
    ui.ctx().data_mut(|d| d.insert_temp(id, (pull, busy)));
    if pull > 0.0 || busy > 0.0 {
        ui.ctx().request_repaint();
        let p = ui.painter_at(Rect::from_min_size(r.min, Vec2::new(r.width(), pull)));
        let k = (pull / TOPE).clamp(0.0, 1.0);
        let hot = pull >= TOPE || (busy > 0.0 && t - busy >= 1.3);
        let g = p.layout_no_wrap(label.to_string(), dela(13.0), if hot { INK } else { alpha(WHITE, 0.4 + 0.6 * k) });
        let br = Rect::from_center_size(Pos2::new(r.center().x, r.top() + pull - 30.0), g.size() + Vec2::new(30.0, 14.0));
        skew_box(&p, br.translate(Vec2::splat(4.0)), 10.0, ORANGE, Stroke::NONE);
        skew_box(&p, br, 10.0, if hot { ORANGE } else { INK }, Stroke::new(2.0, INK));
        p.galley(br.center() - g.size() / 2.0, g, INK);
    }
    pull
}

/// Alto de la barra del sistema (hora, batería) que queda arriba de todo.
const STATUS_H: f32 = 38.0;

/// Una fila de la fuente principal (RECIÉN SALIDOS, NUEVOS…).
fn source_row(app: &mut App, ui: &mut egui::Ui, r: Rect, k: usize) {
    let p = ui.painter_at(r);
    let name = app.home_rows[k].name.clone();
    let (label, sub) = crate::sources::row_label(&name);
    section_sub(&p, Pos2::new(r.left() + 16.0, r.top()), crate::i18n::tr(label), crate::i18n::tr(sub), k % 2 == 1, r.right() - 18.0);
    let items: Vec<(Item, Option<String>)> = match &app.home_rows[k].items {
        Some(Ok(v)) => v.iter().take(30).map(|it| (it.clone(), if app.store.find(&it.url).is_some() { None } else { Some("+".to_string()) })).collect(),
        Some(Err(e)) => {
            paragraph(&p, Pos2::new(r.left() + 22.0, r.top() + 46.0), &tf!("No se pudo traer: {e}", "Couldn't load: {e}"), 12.0, r.width() - 44.0, 60.0);
            return;
        }
        None => {
            skeleton(ui, &p, Rect::from_min_max(Pos2::new(r.left(), r.top() + 32.0), r.max));
            return;
        }
    };
    if let Some(it) = cover_row(app, ui, Rect::from_min_max(Pos2::new(r.left(), r.top() + 32.0), r.max), &format!("row_src_{k}"), &items) {
        app.open_ficha(it);
    }
}

fn hero(app: &mut App, ui: &mut egui::Ui, r: Rect, t: f64) {
    let reading = app.store.recent();
    let p = ui.painter_at(r.expand2(Vec2::new(0.0, 20.0)));
    let top = r.top() - 20.0;
    let w = r.width();
    let lift = w * TAN5;
    let pts = [Pos2::new(r.left(), top), Pos2::new(r.right(), top), Pos2::new(r.right(), r.bottom() - lift), Pos2::new(r.left(), r.bottom())];
    if reading.is_empty() {
        p.add(Shape::convex_polygon(pts.to_vec(), INK, Stroke::NONE));
        let has_src = !crate::sources::installed().is_empty() || app.store.series.iter().any(|s| s.url.starts_with("local:"));
        let (msg, btn, to) = if has_src { (i18n::tr("Elegí algo para leer"), i18n::tr("EXPLORAR →"), Screen::Explore) } else { (i18n::tr("Instalá una fuente para empezar"), i18n::tr("IR A AJUSTES →"), Screen::Settings) };
        let g = p.layout(msg.to_uppercase(), dela(30.0), WHITE, w - 90.0);
        let h = g.size().y;
        p.galley(Pos2::new(r.left() + 22.0, r.top() + 110.0), g, WHITE);
        p.text(Pos2::new(r.left() + 22.0, r.top() + 118.0 + h), Align2::LEFT_TOP, i18n::tr("lo que vayas leyendo aparece acá, bien grande"), body(13.0), ORANGE);
        let b = Rect::from_min_size(Pos2::new(r.left() + 22.0, r.top() + 156.0 + h), Vec2::new(200.0, 46.0));
        if skew_button(ui, b, btn, ORANGE, INK, dela(15.0), Id::new("hero_empty")).clicked() {
            app.go_tab(to);
        }
        bottom_edge(&p, pts);
        return;
    }
    app.hero = app.hero.min(reading.len() - 1);
    // la portada llenando la rebanada: sigue al dedo y al soltar termina de pasar sola a la de al lado
    let resp = ui.interact(r, Id::new("hero_swipe"), egui::Sense::click_and_drag());
    let axis: Axis = ui.data(|d| d.get_temp(Id::new("home_axis"))).unwrap_or_default();
    let (dt, vx) = ui.input(|i| (i.stable_dt.min(0.05), i.pointer.velocity().x));
    if resp.dragged() && axis == Axis::Side {
        app.hero_drag += resp.drag_delta().x;
        app.hero_back = false;
    }
    if resp.drag_stopped() {
        let d = app.hero_drag;
        if (d < -60.0 || (d < -8.0 && vx < -450.0)) && app.hero + 1 < reading.len() {
            app.hero += 1;
            app.hero_drag += w;
        } else if (d > 60.0 || (d > 8.0 && vx > 450.0)) && app.hero > 0 {
            app.hero -= 1;
            app.hero_drag -= w;
        }
        app.hero_back = true;
    }
    if app.hero_back {
        app.hero_drag *= (-13.0 * dt).exp();
        if app.hero_drag.abs() < 0.6 {
            app.hero_drag = 0.0;
            app.hero_back = false;
        }
        ui.ctx().request_repaint();
    }
    // la de al lado, si se está asomando; en las puntas no hay otra: se estira y vuelve
    let next = if app.hero_drag < 0.0 { Some(app.hero + 1).filter(|k| *k < reading.len()) } else if app.hero_drag > 0.0 { app.hero.checked_sub(1) } else { None };
    let dx = if next.is_some() { app.hero_drag } else { app.hero_drag * 0.3 };
    if let Some(k) = next {
        hero_slide(app, ui, &p, r, top, reading[k], dx + if dx < 0.0 { w } else { -w });
    }
    let si = reading[app.hero];
    let s = app.store.series[si].clone();
    let ch = s.chapter.min(s.chapters.len().saturating_sub(1));
    hero_slide(app, ui, &p, r, top, si, dx);
    bottom_edge(&p, pts);
    // seguir
    let b = Rect::from_min_size(Pos2::new(r.right() - 140.0, r.top() + 262.0), Vec2::new(122.0, 44.0));
    if skew_button(ui, b, i18n::tr("▶ SEGUIR"), ORANGE, INK, dela(14.0), Id::new("hero_go")).clicked() && !s.chapters.is_empty() {
        app.open_reader(si, ch);
    } else if resp.clicked() {
        // la portada grande se achica hasta su lugar en la ficha
        app.tapped_cover = Some(Rect::from_min_max(Pos2::new(r.left(), top), r.max));
        app.open_ficha(Item { title: s.title.clone(), url: s.url.clone(), cover: s.cover.clone() });
    }
    // puntitos
    // con más de 8 se muestran los 8 de alrededor del actual, y los de las puntas más chicos
    // (avisan que hay más para ese lado)
    let len = reading.len();
    let n = len.min(8);
    if n < 2 {
        return;
    }
    let start = app.hero.saturating_sub(3).min(len - n);
    let size = |i: usize| -> f32 {
        if i == app.hero {
            24.0
        } else if (i == start && start > 0) || (i == start + n - 1 && start + n < len) {
            7.0
        } else {
            12.0
        }
    };
    // se estiran y se achican de a poco al pasar de uno a otro
    let sizes: Vec<f32> = (start..start + n).map(|i| glide(ui.ctx(), Id::new(("hero_dot", i)), size(i), 16.0)).collect();
    let total: f32 = sizes.iter().sum::<f32>() + 6.0 * (n as f32 - 1.0);
    let mut x = r.center().x - total / 2.0;
    for (i, dw) in (start..start + n).zip(sizes) {
        let dh = 6.0 + 2.0 * ((dw - 7.0) / 5.0).clamp(0.0, 1.0);
        let dr = Rect::from_min_size(Pos2::new(x, r.bottom() + 6.0 + (8.0 - dh) / 2.0), Vec2::new(dw, dh));
        let fill = glide_color(ui.ctx(), Id::new(("hero_dot_c", i)), if i == app.hero { ORANGE } else { WHITE });
        skew_box(&p, dr, 4.0, fill, Stroke::new(2.0, INK));
        x += dw + 6.0;
    }
    let _ = t;
}

/// Una de las portadas grandes (imagen, número del capítulo y franja con el título), corrida `dx`.
fn hero_slide(app: &mut App, ui: &egui::Ui, p: &egui::Painter, r: Rect, top: f32, si: usize, dx: f32) {
    let s = app.store.series[si].clone();
    let w = r.width();
    // el corte de abajo es siempre el mismo aunque la imagen se corra
    let low = |x: f32| r.bottom() - (x - r.left()) * TAN5;
    let r0 = r;
    let r = r.translate(Vec2::new(dx, 0.0));
    let pts = [Pos2::new(r.left(), top), Pos2::new(r.right(), top), Pos2::new(r.right(), low(r.right())), Pos2::new(r.left(), low(r.left()))];
    let bounds = Rect::from_min_max(Pos2::new(r.left(), top), Pos2::new(r.right(), r.bottom()));
    let p = &p.with_clip_rect(p.clip_rect().intersect(Rect::from_min_max(Pos2::new(r0.left(), top), Pos2::new(r0.right(), r0.bottom() + 20.0))));
    let k = app.fade(ui.ctx(), &s.cover);
    let tex = app.cover(&s.cover);
    if tex.is_none() || k < 1.0 {
        p.add(Shape::convex_polygon(pts.to_vec(), cover_color(&s.url), Stroke::NONE));
    }
    if let Some(tex) = tex {
        image_quad(p, tex.id(), tex.size_vec2(), pts, bounds, alpha(WHITE, k));
    }
    // arriba, una sombra suave: el reloj y la batería del teléfono se leen sobre cualquier portada
    let mut m = egui::Mesh::default();
    let (c0, c1) = (alpha(INK, 0.55), alpha(INK, 0.0));
    m.colored_vertex(Pos2::new(r.left(), top), c0);
    m.colored_vertex(Pos2::new(r.right(), top), c0);
    m.colored_vertex(Pos2::new(r.right(), top + 90.0), c1);
    m.colored_vertex(Pos2::new(r.left(), top + 90.0), c1);
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(Shape::mesh(m));    // número del episodio que se llena con el avance del capítulo
    let ch = s.chapter.min(s.chapters.len().saturating_sub(1));
    let num = s.chapters.get(ch).map(|c| store::chapter_number(c, ch)).unwrap_or_else(|| "1".into());
    let frac = if s.pages == 0 { 0.0 } else { ((s.page + 1) as f32 / s.pages as f32).min(1.0) };
    let shown = if num.len() == 1 { format!("0{num}") } else { num.clone() };
    // franja con el título
    let band_top = r.top() + 232.0;
    let g = p.layout(s.title.clone(), dela(22.0), WHITE, w * 0.56);
    let caught_up = !s.chapters.is_empty() && s.done >= s.chapters.len();
    let sub = if s.chapters.is_empty() {
        i18n::tr("trayendo capítulos…").to_string()
    } else if caught_up {
        tf!("LEÍDO · {} de {} caps", "READ · {} of {} chs", s.chapters.len(), s.chapters.len())
    } else { if s.pages > 0 { tf!("CAP {num} · PÁG {} DE {} · quedan {}", "CH {num} · PG {} OF {} · {} left", s.page + 1, s.pages, s.pages.saturating_sub(s.page + 1)) } else { tf!("CAP {num} · {} caps", "CH {num} · {} chs", s.chapters.len()) } };
    // el renglón de abajo también entra en la franja (antes se salía y quedaba sobre la imagen)
    let sg = p.layout(sub, body(11.0), ORANGE, w * 0.62);
    let bw = g.size().x.max(sg.size().x).max(150.0) + 36.0;
    let bh = g.size().y + sg.size().y + 16.0;
    let bp = [Pos2::new(r.left(), band_top), Pos2::new(r.left() + bw, band_top - bw * TAN5), Pos2::new(r.left() + bw, band_top - bw * TAN5 + bh), Pos2::new(r.left(), band_top + bh)];
    // el número grande del capítulo: si la franja del título llega abajo suyo, se achica y sube un poco
    // para no quedar tapado
    let mut size = if shown.len() > 3 { 64.0 } else { 92.0 };
    let num_w = |sz: f32| p.layout_no_wrap(shown.clone(), dela(sz), WHITE).size().x;
    let mut ny = r.top() + 118.0;
    let band_right = r.left() + bw;
    if band_right > r.right() - 20.0 - num_w(size) - 8.0 {
        size = (size * 0.78).max(56.0);
        let edge = (band_top - (r.right() - 20.0 - num_w(size) - r.left()).clamp(0.0, bw) * TAN5) - 10.0;
        ny = (edge - size * 1.05).clamp(r.top() + 74.0, ny);
    }
    filled_num(p, Pos2::new(r.right() - 20.0, ny), Align2::RIGHT_TOP, &shown, size, frac, true);
    p.add(Shape::convex_polygon(bp.to_vec(), INK, Stroke::NONE));
    let gy = band_top + 6.0 - bw * TAN5 * 0.3;
    let gh = g.size().y;
    p.galley(Pos2::new(r.left() + 18.0, gy), g, WHITE);
    p.galley(Pos2::new(r.left() + 18.0, gy + gh + 2.0), sg, ORANGE);
}

fn bottom_edge(p: &egui::Painter, pts: [Pos2; 4]) {
    p.line_segment([pts[3] + Vec2::new(0.0, 8.0), pts[2] + Vec2::new(0.0, 8.0)], Stroke::new(6.0, ORANGE));
    p.line_segment([pts[3], pts[2]], Stroke::new(5.0, INK));
}

/// Una fila de portadas que se desliza de costado.
#[derive(Clone, Copy, PartialEq, Default)]
enum Axis {
    #[default]
    None,
    Side,
    Down,
}

/// Hacia dónde va el dedo en este gesto: se decide en los primeros píxeles y no cambia hasta soltar.
fn gesture_axis(ui: &egui::Ui) -> Axis {
    let id = Id::new("home_axis");
    let (down, origin, pos) = ui.input(|i| (i.pointer.any_down(), i.pointer.press_origin(), i.pointer.interact_pos()));
    let mut axis: Axis = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    if !down {
        axis = Axis::None;
    } else if axis == Axis::None {
        if let (Some(o), Some(p)) = (origin, pos) {
            let d = p - o;
            if d.length() > 10.0 {
                axis = if d.x.abs() > d.y.abs() { Axis::Side } else { Axis::Down };
            }
        }
    }
    ui.data_mut(|d| d.insert_temp(id, axis));
    axis
}

/// Una fila de portadas que se corre de costado con el dedo (con envión al soltar).
fn cover_row(app: &mut App, ui: &mut egui::Ui, r: Rect, id: &str, items: &[(Item, Option<String>)]) -> Option<Item> {
    let mut hit = None;
    let (cw, ch, gap) = (84.0, 116.0, 18.0);
    let sid = Id::new((id, "off"));
    let (mut off, mut vel): (f32, f32) = ui.data(|d| d.get_temp(sid)).unwrap_or((0.0, 0.0));
    let content = 22.0 + items.len() as f32 * (cw + gap) + 10.0;
    let max = (content - r.width()).max(0.0);
    let (down, origin, delta, dt) = ui.input(|i| (i.pointer.any_down(), i.pointer.press_origin(), i.pointer.delta(), i.stable_dt.min(0.05)));
    let mine = origin.is_some_and(|o| r.contains(o));
    let axis: Axis = ui.data(|d| d.get_temp(Id::new("home_axis"))).unwrap_or_default();
    if down && mine && axis == Axis::Side {
        off -= delta.x;
        if dt > 0.0 {
            vel = -delta.x / dt;
        }
    } else if !down && vel.abs() > 5.0 {
        off += vel * dt;
        vel *= (-4.0 * dt).exp();
        ui.ctx().request_repaint();
    } else {
        vel = 0.0;
    }
    if down && !mine {
        vel = 0.0;
    }
    if off < 0.0 || off > max {
        off = off.clamp(0.0, max);
        vel = 0.0;
    }
    ui.data_mut(|d| d.insert_temp(sid, (off, vel)));
    let clip = ui.clip_rect().intersect(r);
    let p = ui.painter_at(clip);
    let first = (((off - 22.0) / (cw + gap)).floor().max(0.0)) as usize;
    for (k, (it, badge)) in items.iter().enumerate().skip(first) {
        let x = r.left() + 22.0 + k as f32 * (cw + gap) - off;
        if x > r.right() {
            break;
        }
        let cr = Rect::from_min_size(Pos2::new(x, r.top() + 12.0), Vec2::new(cw, ch));
        let resp = ui.scope_builder(egui::UiBuilder::new().max_rect(clip), |ui| {
            ui.set_clip_rect(clip);
            cover_item(app, ui, cr, it, Id::new((id, k)))
        });
        if resp.inner.clicked() && axis != Axis::Side {
            hit = Some(it.clone());
        }
        if let Some(b) = badge {
            let add = b == "+";
            let have = add && app.store.find(&it.url).is_some();
            let lab = if have { i18n::tr("✓ AGREGADO").to_string() } else if add { i18n::tr("+ AGREGAR").to_string() } else { b.clone() };
            let g = p.layout_no_wrap(lab, body(if add { 10.0 } else { 11.0 }), INK);
            let br = Rect::from_min_size(Pos2::new(cr.right() - g.size().x - 6.0, cr.top() - 10.0), g.size() + Vec2::new(12.0, 4.0));
            skew_box(&p, br, 6.0, if have { ORANGE } else if add { WHITE } else { ORANGE }, Stroke::new(2.0, INK));
            p.galley(br.min + Vec2::new(6.0, 2.0), g, INK);
            // un toque en "+ AGREGAR" lo suma a tu biblioteca sin abrir la ficha
            if add && !have && app.peek.is_none() && ui.interact(br.expand(6.0), Id::new((id, "add", k)), egui::Sense::click()).clicked() && axis != Axis::Side {
                app.web.insert(it.url.clone(), it.clone());
                app.add_series(&it.url);
                let now = ui.input(|i| i.time);
                app.toast(tf!("{} agregado a tu biblioteca", "{} added to your library", it.title), now);
                hit = None;
            }
        }
    }
    hit
}

/// Tus archivos (los que trajiste de la PC o de tus carpetas) que todavía no empezaste.
fn local_items(app: &App) -> Vec<(Item, Option<String>)> {
    app.store
        .series
        .iter()
        .filter(|s| s.last_read == 0 && s.url.starts_with("local:"))
        .map(|s| (Item { title: s.title.clone(), url: s.url.clone(), cover: s.cover.clone() }, Some(format!("{}", s.chapters.len()))))
        .collect()
}

fn local_row(app: &mut App, ui: &mut egui::Ui, r: Rect, items: &[(Item, Option<String>)]) {
    let p = ui.painter_at(r);
    section_sub(&p, Pos2::new(r.left() + 16.0, r.top()), i18n::tr("TUS CÓMICS"), i18n::tr("los archivos que ya tenés acá"), true, r.right() - 18.0);
    if let Some(it) = cover_row(app, ui, Rect::from_min_max(Pos2::new(r.left(), r.top() + 32.0), r.max), "row_local", items) {
        app.open_ficha(it);
    }
}

fn new_row(app: &mut App, ui: &mut egui::Ui, r: Rect) {
    let p = ui.painter_at(r);
    section_sub(&p, Pos2::new(r.left() + 16.0, r.top()), i18n::tr("SIN LEER"), i18n::tr("lo que te falta de tus mangas"), false, r.right() - 18.0);
    // como en la compu: de lo que ya empezaste, los capítulos que te faltan leer
    let mut list: Vec<(usize, usize)> = (0..app.store.series.len())
        .filter(|&i| !matches!(app.store.ani_of(i).map(|a| a.status.as_str()), Some("DROPPED" | "COMPLETED")))
        .map(|i| (i, app.store.series[i].unread()))
        .filter(|(_, n)| *n > 0)
        .collect();
    list.sort_by_key(|&(i, n)| (std::cmp::Reverse(n.min(1)), std::cmp::Reverse(app.store.series[i].last_read)));
    let items: Vec<(Item, Option<String>)> = list
        .iter()
        .map(|&(i, n)| {
            let s = &app.store.series[i];
            (Item { title: s.title.clone(), url: s.url.clone(), cover: s.cover.clone() }, Some(format!("+{n}")))
        })
        .collect();
    if items.is_empty() {
        let msg = if app.store.series.iter().all(|s| s.last_read == 0) { i18n::tr("Cuando empieces un manga, acá aparecen los capítulos que te faltan leer.") } else { i18n::tr("Estás al día con todo.") };
        paragraph(&p, Pos2::new(r.left() + 22.0, r.top() + 46.0), msg, 13.0, r.width() - 44.0, 60.0);
        return;
    }
    if let Some(it) = cover_row(app, ui, Rect::from_min_max(Pos2::new(r.left(), r.top() + 32.0), r.max), "row_new", &items) {
        app.open_ficha(it);
    }
}

fn popular_row(app: &mut App, ui: &mut egui::Ui, r: Rect) {
    let p = ui.painter_at(r);
    section_sub(&p, Pos2::new(r.left() + 16.0, r.top()), i18n::tr("POPULARES"), &if crate::sources::installed().len() > 1 { i18n::tr("lo más leído de tus fuentes").to_string() } else { tf!("lo más leído en {}", "most read on {}", crate::sources::main_name()) }, true, r.right() - 18.0);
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
            paragraph(&p, Pos2::new(r.left() + 22.0, r.top() + 46.0), &tf!("No se pudo traer: {e}", "Couldn't load: {e}"), 12.0, r.width() - 44.0, 60.0);
            return;
        }
        None => {
            if crate::sources::installed().is_empty() {
                paragraph(&p, Pos2::new(r.left() + 22.0, r.top() + 46.0), i18n::tr("Instalá una fuente en Ajustes para ver lo más leído."), 13.0, r.width() - 44.0, 60.0);
            } else {
                skeleton(ui, &p, Rect::from_min_max(Pos2::new(r.left(), r.top() + 32.0), r.max));
            }
            return;
        }
    };
    if let Some(it) = cover_row(app, ui, Rect::from_min_max(Pos2::new(r.left(), r.top() + 32.0), r.max), "row_pop", &items) {
        if it.url.is_empty() {
            // vino de AniList (sin fuente): se busca por el nombre
            app.search.query = it.title.clone();
            app.go_tab(Screen::Explore);
            app.search_go();
        } else {
            app.open_ficha(it);
        }
    }
}

/// Mientras llega una fila por primera vez: portadas vacías con un brillo que pasa (en vez de "cargando…").
fn skeleton(ui: &egui::Ui, p: &egui::Painter, r: Rect) {
    let (cw, ch, gap) = (84.0, 116.0, 18.0);
    let t = ui.input(|i| i.time) as f32;
    let mut x = r.left() + 22.0;
    let mut k = 0;
    while x < r.right() {
        let cr = Rect::from_min_size(Pos2::new(x, r.top() + 12.0), Vec2::new(cw, ch));
        // el brillo va de izquierda a derecha, una portada después de la otra
        let wave = ((t * 2.2 - k as f32 * 0.35).sin() * 0.5 + 0.5).powf(2.0);
        skew_box(p, cr.translate(Vec2::splat(4.0)), 8.0, alpha(INK, 0.10), Stroke::NONE);
        skew_box(p, cr, 8.0, alpha(INK, 0.07 + 0.08 * wave), Stroke::new(2.0, alpha(INK, 0.18)));
        let bar = Rect::from_min_size(Pos2::new(cr.left() + 10.0, cr.bottom() - 22.0), Vec2::new(cw * 0.6, 8.0));
        p.rect_filled(bar, 2.0, alpha(INK, 0.10 + 0.06 * wave));
        x += cw + gap;
        k += 1;
    }
    ui.ctx().request_repaint();
}

/// EN LA PC: tus archivos que dejaste a medias en la PC y acá no están (con la sincronización).
fn remote_row(app: &mut App, ui: &mut egui::Ui, r: Rect, items: &[crate::sync::SSeries]) {
    let p = ui.painter_at(r);
    section_sub(&p, Pos2::new(r.left() + 16.0, r.top()), i18n::tr("EN LA PC"), i18n::tr("lo que dejaste a medias allá"), true, r.right() - 18.0);
    let n = items.len().min(3);
    let gap = 12.0;
    let w = (r.width() - 32.0 - gap * 2.0) / 3.0;
    for (k, s) in items.iter().take(n).enumerate() {
        let c = Rect::from_min_size(Pos2::new(r.left() + 16.0 + k as f32 * (w + gap), r.top() + 40.0), Vec2::new(w, 92.0));
        let resp = ui.interact(c, Id::new(("remote", k)), egui::Sense::click());
        p.rect_filled(c.translate(Vec2::splat(4.0)), 0.0, INK);
        p.rect_filled(c, 0.0, Color32::from_gray(230));
        // borde punteado: todavía no está en el teléfono
        let pts = [c.left_top(), c.right_top(), c.right_bottom(), c.left_bottom(), c.left_top()];
        for seg in pts.windows(2) {
            p.extend(Shape::dashed_line(&[seg[0], seg[1]], Stroke::new(2.0, INK), 6.0, 4.0));
        }
        icon(&p, Pos2::new(c.left() + 18.0, c.top() + 18.0), "folder", 16.0);
        p.text(Pos2::new(c.right() - 8.0, c.top() + 10.0), Align2::RIGHT_TOP, tf!("CAP {}", "CH {}", s.chapter + 1), dela(10.0), INK);
        let g = p.layout(s.title.clone(), dela(11.0), INK, c.width() - 16.0);
        p.with_clip_rect(c.shrink(4.0)).galley(Pos2::new(c.left() + 8.0, c.top() + 34.0), g, INK);
        let b = Rect::from_min_size(Pos2::new(c.left(), c.bottom() - 24.0), Vec2::new(c.width(), 24.0));
        p.rect_filled(b, 0.0, ORANGE);
        p.text(b.center(), Align2::CENTER_CENTER, i18n::tr("TRAER"), dela(10.0), INK);
        if resp.clicked() {
            app.go_tab(Screen::Settings);
            app.cfg_sec = super::settings::SEC_DISPOSITIVO;
            if app.store.sync.peer.is_some() {
                // se baja sola apenas llega la lista de la PC
                app.sync.want_series = Some(s.title.clone());
                app.lan_fetch_files();
            }
        }
    }
}
