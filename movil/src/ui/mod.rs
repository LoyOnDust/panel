//! Pantallas del teléfono y las piezas que comparten (barra de abajo, números que se llenan, portadas).
use crate::i18n;
use crate::app::{App, Screen};
use crate::theme::*;
use eframe::egui::{self, Align2, Color32, Id, Pos2, Rect, Shape, Stroke, Vec2};

mod explore;
mod ficha;
mod folders;
mod home;
mod paged;
mod reader;
mod settings;

pub const NAV_H: f32 = 74.0;

pub fn draw(app: &mut App, ui: &mut egui::Ui, t: f64) {
    let screen = ui.max_rect();
    app.now = t;
    app.tapped_cover = None;
    // con los botones de Android abajo (◁ ○ □), la app termina arriba de ellos; con gestos la
    // rayita de abajo es finita y la app llega hasta el borde
    let inset = crate::platform::bottom_inset_px() / ui.ctx().pixels_per_point();
    let inset = if inset > 30.0 { inset } else { 0.0 };
    let full = Rect::from_min_max(screen.min, Pos2::new(screen.right(), screen.bottom() - inset));
    if inset > 0.0 {
        ui.painter().rect_filled(Rect::from_min_max(Pos2::new(screen.left(), full.bottom()), screen.max), 0.0, INK);
    }
    // franjas diagonales de fondo, quietas (en el teléfono el movimiento constante gasta batería)
    let p = ui.painter_at(full);
    p.rect_filled(full, 0.0, BG);
    stripes(&p, full);
    // la pantalla nueva entra deslizándose un poco: desde la derecha si abriste algo, desde la
    // izquierda si volviste
    let place = app.screen();
    let nav = nav_step(app, ui, &place, t);
    let off = Vec2::new(nav.map(|(k, dir)| dir * 52.0 * (1.0 - ease_out(k))).unwrap_or(0.0), 0.0);
    match place {
        Screen::Reader => reader::reader(app, ui, full, t),
        Screen::Ficha(url) => {
            ficha::ficha(app, ui, full.translate(off), &url, t);
            nav_veil(ui, full, nav);
            ficha_entry(app, ui, full, &url, t);
        }
        Screen::Guide => {
            settings::guide(app, ui, full.translate(off), t);
            nav_veil(ui, full, nav);
        }
        Screen::Folders => {
            folders::folders(app, ui, full.translate(off), t);
            nav_veil(ui, full, nav);
        }
        tab => {
            let body = Rect::from_min_max(full.min, Pos2::new(full.right(), full.bottom() - NAV_H));
            let moved = body.translate(off);
            match tab {
                Screen::Home => home::home(app, ui, moved, t),
                Screen::Explore => explore::explore(app, ui, moved, t),
                Screen::Search => explore::explore(app, ui, moved, t),
                _ => settings::settings(app, ui, moved, t),
            }
            nav_veil(ui, body, nav);
            tab_sweep(app, ui, body, t);
            nav_bar(app, ui, Rect::from_min_max(Pos2::new(full.left(), full.bottom() - NAV_H), full.max));
            cable_bar(app, ui, full.with_max_y(full.bottom() - NAV_H));
            update_banner(app, ui, full, t);
        }
    }
    // en las pantallas sin barra de abajo (menos leyendo, para no tapar la página)
    if matches!(app.screen(), Screen::Ficha(_) | Screen::Guide | Screen::Folders) {
        cable_bar(app, ui, full.with_max_y(full.bottom() - 16.0));
    }
    peek_overlay(app, ui, full, t);
    // avisos
    if let Some((msg, at)) = app.toast.clone() {
        let age = (t - at) as f32;
        if age < 2.8 {
            // entra saltando desde abajo y se va hundiéndose
            let up = ease_out_back(age / 0.30);
            let out = ((2.8 - age) / 0.25).clamp(0.0, 1.0);
            let a = (age / 0.12).clamp(0.0, 1.0) * out;
            // los avisos largos se parten en renglones (no se cortan)
            let g = ui.painter().layout(msg.clone(), body(13.0), alpha(WHITE, a), full.width() - 64.0);
            let size = g.size() + Vec2::new(40.0, 18.0);
            let r = Rect::from_center_size(Pos2::new(full.center().x, full.bottom() - NAV_H - 24.0 - size.y / 2.0 + 46.0 * (1.0 - up) + 14.0 * (1.0 - out)), size);
            skew_box(ui.painter(), r, 12.0, alpha(INK, a), Stroke::NONE);
            ui.painter().galley(r.center() - g.size() / 2.0, g, alpha(WHITE, a));
            ui.ctx().request_repaint();
        } else {
            app.toast = None;
        }
    }
}

/// ¿Cambiaste de pantalla? Devuelve cuánto va de la entrada (0 a 1) y de qué lado viene.
fn nav_step(app: &mut App, ui: &egui::Ui, screen: &Screen, t: f64) -> Option<(f32, f32)> {
    let sec = if app.stack.is_empty() && *screen == Screen::Settings { app.cfg_sec } else { 0 };
    let depth = app.stack.len() + (sec != 0) as usize;
    let here = (depth, screen.clone(), sec);
    if let Some(last) = app.nav_last.replace(here.clone()).filter(|l| *l != here) {
        // el cambio de pestaña, la portada que vuela a la ficha y el cartel del capítulo ya tienen lo suyo
        let own = app.tab_anim.is_some_and(|at| t - at < 0.1) || app.ficha_from.is_some() || *screen == Screen::Reader;
        app.nav_anim = (!own && (last.0 > 0 || depth > 0)).then_some((t, if depth < last.0 { -1.0 } else { 1.0 }));
    }
    let (t0, dir) = app.nav_anim?;
    let k = ((t - t0) / 0.26) as f32;
    if k >= 1.0 {
        app.nav_anim = None;
        return None;
    }
    ui.ctx().request_repaint();
    Some((k.max(0.0), dir))
}

/// Lo que entra aparece de a poco (se dibuja encima, no frena los toques).
fn nav_veil(ui: &egui::Ui, r: Rect, nav: Option<(f32, f32)>) {
    if let Some((k, _)) = nav {
        ui.painter_at(r).rect_filled(r, 0.0, alpha(BG, 1.0 - k * 1.7));
    }
}

pub fn stripes(p: &egui::Painter, r: Rect) {
    let c = alpha(INK, 0.04);
    let mut x = r.left() - r.height();
    while x < r.right() + r.height() {
        let pts = vec![Pos2::new(x, r.bottom()), Pos2::new(x + 26.0, r.bottom()), Pos2::new(x + 26.0 + r.height() * 0.47, r.top()), Pos2::new(x + r.height() * 0.47, r.top())];
        p.add(Shape::convex_polygon(pts, c, Stroke::NONE));
        x += 60.0;
    }
}

/// La barra de abajo: biblioteca, explorar, buscar y ajustes.
fn nav_bar(app: &mut App, ui: &mut egui::Ui, r: Rect) {
    let p = ui.painter_at(r);
    p.rect_filled(r, 0.0, WHITE);
    p.rect_filled(Rect::from_min_size(r.min, Vec2::new(r.width(), 4.0)), 0.0, INK);
    // BUSCAR vive ahora arriba de EXPLORAR (busca en tus mangas y en todas tus fuentes)
    let items = [(Screen::Home, "home", i18n::tr("INICIO")), (Screen::Explore, "exp", i18n::tr("EXPLORAR")), (Screen::Settings, "gear", i18n::tr("AJUSTES"))];
    let w = r.width() / items.len() as f32;
    // la marca naranja se desliza hasta la pestaña que tocaste
    let at = items.iter().position(|(s, ..)| app.tab == *s || (*s == Screen::Explore && app.tab == Screen::Search)).unwrap_or(0);
    let x = glide(ui.ctx(), Id::new("nav_mark"), at as f32, 16.0);
    let mark = Rect::from_center_size(Pos2::new(r.left() + (x + 0.5) * w, r.center().y + 2.0), Vec2::new((w - 12.0).min(110.0), 54.0));
    skew_box(&p, mark.translate(Vec2::splat(3.0)), 10.0, INK, Stroke::NONE);
    skew_box(&p, mark, 10.0, ORANGE, Stroke::new(3.0, INK));
    for (k, (s, ic, lab)) in items.iter().enumerate() {
        let cell = Rect::from_min_size(Pos2::new(r.left() + k as f32 * w, r.top() + 4.0), Vec2::new(w, r.height() - 4.0));
        let b = Rect::from_center_size(cell.center(), Vec2::new((w - 12.0).min(110.0), 54.0));
        let resp = ui.interact(cell, Id::new(("nav", k)), egui::Sense::click());
        let b = b.translate(Vec2::new(0.0, 2.5 * sink(ui, &resp)));
        icon(&p, b.center() - Vec2::new(0.0, 8.0), ic, 20.0);
        p.text(b.center() + Vec2::new(0.0, 15.0), Align2::CENTER_CENTER, *lab, body(11.0), INK);
        if resp.clicked() {
            app.go_tab(s.clone());
        }
    }
}

/// Íconos dibujados (la fuente no los tiene).
pub fn icon(p: &egui::Painter, c: Pos2, name: &str, s: f32) {
    let k = s / 24.0;
    let st = Stroke::new(2.4 * k.max(0.8), INK);
    let pt = |x: f32, y: f32| c + Vec2::new((x - 12.0) * k, (y - 12.0) * k);
    match name {
        "home" => {
            p.add(Shape::line(vec![pt(3.0, 12.0), pt(12.0, 4.0), pt(21.0, 12.0)], st));
            p.add(Shape::line(vec![pt(6.0, 10.0), pt(6.0, 20.0), pt(18.0, 20.0), pt(18.0, 10.0)], st));
            p.rect_stroke(Rect::from_min_max(pt(10.0, 14.0), pt(14.0, 20.0)), 0.0, st, egui::StrokeKind::Middle);
        }
        "lib" => {
            p.rect_stroke(Rect::from_min_max(pt(4.0, 5.0), pt(8.0, 19.0)), 0.0, st, egui::StrokeKind::Middle);
            p.rect_stroke(Rect::from_min_max(pt(10.0, 5.0), pt(14.0, 19.0)), 0.0, st, egui::StrokeKind::Middle);
            p.add(Shape::closed_line(vec![pt(16.0, 6.0), pt(20.0, 7.0), pt(17.0, 19.0), pt(13.5, 18.0)], st));
        }
        "exp" => {
            for (y, w) in [(6.0, 16.0), (12.0, 10.0), (18.0, 16.0)] {
                p.line_segment([pt(4.0, y), pt(4.0 + w, y)], st);
            }
        }
        "search" => {
            p.circle_stroke(pt(10.0, 10.0), 6.0 * k, st);
            p.line_segment([pt(15.0, 15.0), pt(20.0, 20.0)], st);
        }
        "gear" => {
            p.circle_stroke(c, 3.6 * k, st);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                let d = Vec2::new(a.cos(), a.sin());
                p.line_segment([c + d * 6.5 * k, c + d * 9.5 * k], st);
            }
        }
        "back" => {
            p.add(Shape::line(vec![pt(15.0, 5.0), pt(8.0, 12.0), pt(15.0, 19.0)], st));
        }
        "caps" => {
            for (y, w) in [(5.0, 14.0), (10.0, 14.0), (15.0, 9.0), (20.0, 6.0)] {
                p.line_segment([pt(5.0, y), pt(5.0 + w, y)], st);
            }
        }
        "plus" => {
            p.line_segment([pt(12.0, 5.0), pt(12.0, 19.0)], st);
            p.line_segment([pt(5.0, 12.0), pt(19.0, 12.0)], st);
        }
        "check" => {
            p.add(Shape::line(vec![pt(5.0, 12.0), pt(10.0, 17.0), pt(19.0, 7.0)], st));
        }
        "vert" => {
            // hojas una abajo de la otra
            p.rect_stroke(Rect::from_min_max(pt(7.0, 3.0), pt(17.0, 10.0)), 0.0, st, egui::StrokeKind::Middle);
            p.rect_stroke(Rect::from_min_max(pt(7.0, 13.0), pt(17.0, 21.0)), 0.0, st, egui::StrokeKind::Middle);
        }
        "pages" => {
            // un tomo abierto
            p.add(Shape::line(vec![pt(12.0, 6.0), pt(3.0, 4.0), pt(3.0, 19.0), pt(12.0, 21.0), pt(21.0, 19.0), pt(21.0, 4.0), pt(12.0, 6.0), pt(12.0, 21.0)], st));
        }
        "folder" => {
            p.add(Shape::closed_line(vec![pt(3.0, 6.0), pt(9.0, 6.0), pt(11.0, 8.0), pt(21.0, 8.0), pt(21.0, 19.0), pt(3.0, 19.0)], st));
        }
        "play" => {
            p.add(Shape::convex_polygon(vec![pt(7.0, 5.0), pt(19.0, 12.0), pt(7.0, 19.0)], INK, Stroke::NONE));
        }
        _ => {}
    }
}

/// Número hueco que se llena de naranja desde abajo según el avance (0..1).
pub fn filled_num(p: &egui::Painter, pos: Pos2, anchor: Align2, txt: &str, size: f32, frac: f32, light_outline: bool) -> Rect {
    let font = dela(size);
    let outline = if light_outline { WHITE } else { INK };
    let r = outlined(p, pos, anchor, txt, font.clone(), Color32::TRANSPARENT, outline, (size / 30.0).clamp(1.2, 3.0));
    // hueco: el interior del color de fondo, y la parte avanzada en naranja
    let inner = if light_outline { Color32::TRANSPARENT } else { BG };
    p.text(pos, anchor, txt, font.clone(), inner);
    if frac > 0.0 {
        let cut = Rect::from_min_max(Pos2::new(r.left() - 4.0, r.bottom() - r.height() * frac.clamp(0.0, 1.0)), Pos2::new(r.right() + 4.0, r.bottom() + 4.0));
        p.with_clip_rect(cut.intersect(p.clip_rect())).text(pos, anchor, txt, font, ORANGE);
    }
    r
}

/// Portada en paralelogramo con sombra y borde (como las de la compu).
pub fn cover(app: &mut App, ui: &mut egui::Ui, r: Rect, url: &str, title: Option<&str>, id: Id) -> egui::Response {
    // con una portada ampliada abierta, las de abajo no se tocan (si no, al soltar el dedo se abría la ficha)
    let resp = ui.interact(r, id, if app.peek.is_some() { egui::Sense::hover() } else { egui::Sense::click() });
    let skew = r.height() * 0.1;
    p_shadow(ui, r, skew);
    // al apretarla se hunde contra su sombra
    let r = r.translate(Vec2::splat(3.0 * sink(ui, &resp)));
    let p = ui.painter();
    let pts = skew_points(r, skew);
    // la imagen aparece sobre el color de relleno (la portada nunca se ve transparente)
    let k = app.fade(ui.ctx(), url);
    let tex = app.cover(url);
    if tex.is_none() || k < 1.0 {
        p.add(Shape::convex_polygon(pts.clone(), cover_color(url), Stroke::NONE));
    }
    if let Some(tex) = tex {
        image_quad(p, tex.id(), tex.size_vec2(), [pts[0], pts[1], pts[2], pts[3]], r, alpha(WHITE, k));
    }
    p.add(Shape::closed_line(pts, Stroke::new(3.0, INK)));
    if let Some(t) = title {
        let band = Rect::from_min_max(Pos2::new(r.left() - skew / 2.0 + 2.0, r.bottom() - 24.0), Pos2::new(r.right() - skew / 2.0 + 2.0, r.bottom() - 2.0));
        p.rect_filled(band, 0.0, alpha(INK, 0.82));
        let clip = band.shrink2(Vec2::new(5.0, 0.0));
        clip_text(p, Pos2::new(clip.left(), band.center().y), Align2::LEFT_CENTER, t, body(11.0), WHITE, clip.width());
    }
    resp
}

fn p_shadow(ui: &egui::Ui, r: Rect, skew: f32) {
    ui.painter().add(Shape::convex_polygon(skew_points(r, skew).iter().map(|q| *q + Vec2::splat(5.0)).collect(), INK, Stroke::NONE));
}

/// Cambio de pestaña: una franja naranja en diagonal barre la pantalla y la pestaña nueva queda
/// descubierta detrás. Solo dibuja encima (no frena nada ni toma toques).
fn tab_sweep(app: &mut App, ui: &mut egui::Ui, r: Rect, t: f64) {
    let Some(t0) = app.tab_anim else { return };
    let k = (((t - t0) / 0.42) as f32).clamp(0.0, 1.0);
    if k >= 1.0 {
        app.tab_anim = None;
        return;
    }
    ui.ctx().request_repaint();
    // suave al arrancar y al frenar
    let e = k * k * (3.0 - 2.0 * k);
    let p = ui.painter_at(r);
    let slant = r.height() * 0.32;
    let bw = r.width() * 0.5;
    let x = r.left() - bw - slant + (r.width() + bw + slant * 2.0) * e;
    // lo que todavía no pasó la franja queda tapado con el fondo (así la nueva aparece detrás)
    let cover = vec![Pos2::new(x + bw + slant, r.top()), Pos2::new(r.right() + slant, r.top()), Pos2::new(r.right() + slant, r.bottom()), Pos2::new(x + bw, r.bottom())];
    p.add(Shape::convex_polygon(cover, BG, Stroke::NONE));
    let band = vec![Pos2::new(x + slant, r.top()), Pos2::new(x + bw + slant, r.top()), Pos2::new(x + bw, r.bottom()), Pos2::new(x, r.bottom())];
    p.add(Shape::convex_polygon(band.clone(), ORANGE, Stroke::NONE));
    p.line_segment([band[0], band[3]], Stroke::new(5.0, INK));
    p.line_segment([band[1], band[2]], Stroke::new(5.0, INK));
}

/// Entrada a la ficha: la portada que tocaste vuela y crece hasta su lugar, y la ficha aparece detrás.
fn ficha_entry(app: &mut App, ui: &mut egui::Ui, full: Rect, url: &str, t: f64) {
    let Some((from, t0)) = app.ficha_from else { return };
    let k = (((t - t0) / 0.38) as f32).clamp(0.0, 1.0);
    if k >= 1.0 {
        app.ficha_from = None;
        return;
    }
    ui.ctx().request_repaint();
    let e = ease_out_back(k).min(1.04);
    let p = ui.painter_at(full);
    // la ficha aparece de a poco
    p.rect_filled(full, 0.0, alpha(BG, (1.0 - k * 1.6).clamp(0.0, 1.0)));
    let to = Rect::from_min_size(Pos2::new(full.left() + 28.0, full.top() + 92.0), Vec2::new(150.0, 212.0));
    let cr = Rect::from_min_max(from.min.lerp(to.min, e), from.max.lerp(to.max, e));
    let cover_url = app.store.find(url).map(|i| app.store.series[i].cover.clone()).filter(|c| !c.is_empty()).or_else(|| app.web.get(url).map(|w| w.cover.clone())).unwrap_or_default();
    let pts = skew_points(cr, cr.height() * 0.1);
    p.add(Shape::convex_polygon(pts.iter().map(|q| *q + Vec2::splat(5.0)).collect(), INK, Stroke::NONE));
    match app.cover(&cover_url) {
        Some(tex) => image_quad(&p, tex.id(), tex.size_vec2(), [pts[0], pts[1], pts[2], pts[3]], cr, WHITE),
        None => {
            p.add(Shape::convex_polygon(pts.clone(), cover_color(&cover_url), Stroke::NONE));
        }
    }
    p.add(Shape::closed_line(pts, Stroke::new(3.0, INK)));
}

/// ¿Es una página doble? (alto / ancho: más ancha que alta)
pub fn is_double(ratio: f32) -> bool {
    ratio < 0.9
}

/// Un renglón de texto que se corta con "…" si no entra en `max_w` (en vez de cortarse a mitad de letra).
pub fn clip_text(p: &egui::Painter, pos: Pos2, align: Align2, txt: &str, font: egui::FontId, color: Color32, max_w: f32) {
    let fits = |s: &str| p.layout_no_wrap(s.to_string(), font.clone(), color).size().x <= max_w;
    if fits(txt) {
        p.text(pos, align, txt, font, color);
        return;
    }
    let chars: Vec<char> = txt.chars().collect();
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        if fits(&(chars[..mid].iter().collect::<String>() + "…")) {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let s: String = chars[..lo].iter().collect::<String>().trim_end().to_string() + "…";
    p.text(pos, align, s, font, color);
}

/// Una portada de un manga que, además de abrirse con un toque, se amplía al mantenerla apretada.
pub fn cover_item(app: &mut App, ui: &mut egui::Ui, r: Rect, it: &crate::sources::Item, id: Id) -> egui::Response {
    let resp = cover(app, ui, r, &it.cover, Some(&it.title), id);
    if resp.clicked() {
        app.tapped_cover = Some(r);
    }
    if app.peek.is_none() && resp.is_pointer_button_down_on() {
        let (now, start, moved) = ui.input(|i| (i.time, i.pointer.press_start_time(), i.pointer.is_decidedly_dragging()));
        if let Some(s) = start {
            if !moved && now - s > 0.45 {
                app.peek = Some((it.clone(), r, now, None));
                // trae la ficha (géneros, estado) para mostrarla mientras está ampliada
                if !app.details.contains_key(&it.url) && !it.url.starts_with("local:") {
                    app.details.insert(it.url.clone(), None);
                    app.jobs.send(crate::jobs::Job::Details { url: it.url.clone(), title: it.title.clone() });
                }
            } else if !moved {
                ui.ctx().request_repaint();
            }
        }
    }
    resp
}

/// La portada ampliada: crece desde donde estaba, oscurece lo de atrás y muestra qué es,
/// con AGREGAR y VER FICHA. Un toque afuera (o "atrás") la cierra.
pub fn peek_overlay(app: &mut App, ui: &mut egui::Ui, full: Rect, t: f64) {
    use crate::i18n::tf;
    let Some((it, from, opened, closing)) = app.peek.clone() else { return };
    let open_k = (((t - opened) / 0.32) as f32).clamp(0.0, 1.0);
    let k = match closing {
        Some(c) => {
            let ck = (((t - c) / 0.22) as f32).clamp(0.0, 1.0);
            if ck >= 1.0 {
                app.peek = None;
                return;
            }
            open_k.min(1.0 - ck)
        }
        None => open_k,
    };
    // con un rebote chiquito al abrir
    let e = if closing.is_some() { k * k } else { 1.0 - (1.0 - k).powi(3) + (k * std::f32::consts::PI).sin() * 0.06 };
    if k < 1.0 || closing.is_some() {
        ui.ctx().request_repaint();
    }
    let p = ui.painter_at(full);
    // lo de atrás: oscuro y sin tocarse; un toque afuera cierra
    let back = ui.interact(full, Id::new("peek_bg"), egui::Sense::click_and_drag());
    p.rect_filled(full, 0.0, alpha(INK, 0.82 * k));
    let w = (full.width() * 0.62).min(340.0);
    let to = Rect::from_center_size(Pos2::new(full.center().x, full.top() + 70.0 + w * 0.71), Vec2::new(w, w * 1.42));
    let cr = Rect::from_min_max(from.min.lerp(to.min, e), from.max.lerp(to.max, e));
    let skew = cr.height() * 0.1;
    let pts = skew_points(cr, skew);
    p.add(Shape::convex_polygon(pts.iter().map(|q| *q + Vec2::splat(8.0 * k)).collect(), ORANGE, Stroke::NONE));
    match app.cover(&it.cover) {
        Some(tex) => image_quad(&p, tex.id(), tex.size_vec2(), [pts[0], pts[1], pts[2], pts[3]], cr, WHITE),
        None => {
            p.add(Shape::convex_polygon(pts.clone(), cover_color(&it.cover), Stroke::NONE));
        }
    }
    p.add(Shape::closed_line(pts, Stroke::new(3.0, INK)));
    // qué es (entra desde abajo cuando la portada ya creció)
    let ik = ((k - 0.35) / 0.65).clamp(0.0, 1.0);
    let mut y = to.bottom() + 26.0 + 30.0 * (1.0 - ik);
    let x0 = full.left() + 26.0;
    let tw = full.width() - 52.0;
    let title = crate::sources::clean_title(&it.title, &it.url);
    let g = p.layout(title.to_uppercase(), dela(20.0), alpha(WHITE, ik), tw);
    let gh = g.size().y.min(56.0);
    p.with_clip_rect(Rect::from_min_size(Pos2::new(x0, y), Vec2::new(tw, gh + 2.0))).galley(Pos2::new(x0, y), g, WHITE);
    y += gh + 6.0;
    let mut sub = crate::sources::name_for(&it.url);
    if let Some(Some(Ok(d))) = app.details.get(&it.url) {
        let gen: Vec<String> = d.genres.iter().take(3).map(|g| crate::sources::genero_es(g).to_lowercase()).collect();
        if !gen.is_empty() {
            sub = format!("{sub} · {}", gen.join(" · "));
        }
        if !d.status.is_empty() {
            sub = format!("{sub} · {}", d.status.to_lowercase());
        }
    }
    let g = p.layout(sub, body(12.0), alpha(ORANGE, ik), tw);
    let gh = g.size().y.min(34.0);
    p.with_clip_rect(Rect::from_min_size(Pos2::new(x0, y), Vec2::new(tw, gh + 2.0))).galley(Pos2::new(x0, y), g, ORANGE);
    y += gh + 18.0;
    let mut used = false;
    if ik > 0.6 && closing.is_none() {
        let have = app.store.find(&it.url).is_some();
        let bw = (tw - 12.0) / 2.0;
        let ab = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(bw, 46.0));
        let fb = Rect::from_min_size(Pos2::new(x0 + bw + 12.0, y), Vec2::new(bw, 46.0));
        if have {
            skew_box(&p, ab, 10.0, alpha(WHITE, 0.2), Stroke::new(2.0, WHITE));
            p.text(ab.center(), Align2::CENTER_CENTER, i18n::tr("✓ EN TU LISTA"), dela(13.0), WHITE);
        } else if skew_button(ui, ab, i18n::tr("+ AGREGAR"), ORANGE, INK, dela(14.0), Id::new("peek_add")).clicked() {
            app.web.insert(it.url.clone(), it.clone());
            app.add_series(&it.url);
            app.toast(tf!("{} agregado a tu biblioteca", "{} added to your library", title), t);
            used = true;
        }
        if skew_button(ui, fb, i18n::tr("VER FICHA"), WHITE, INK, dela(14.0), Id::new("peek_ficha")).clicked() {
            app.peek = None;
            app.open_ficha(it);
            return;
        }
    }
    // al soltar el dedo que la abrió no se cierra: solo un toque nuevo afuera
    if used || (back.clicked() && closing.is_none() && k >= 1.0) {
        if let Some(pk) = app.peek.as_mut() {
            pk.3 = Some(t);
        }
    }
}

/// Color de relleno mientras la portada carga (siempre el mismo para la misma serie).
pub fn cover_color(url: &str) -> Color32 {
    let cols = [(0x4d, 0x6b, 0xff), (0x00, 0xa6, 0xff), (0xff, 0x4f, 0x9a), (0x9b, 0x5c, 0xff), (0xff, 0x9a, 0x1f), (0x00, 0xc4, 0x9a), (0xe0, 0x45, 0x5a)];
    let h = url.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    let (r, g, b) = cols[(h as usize) % cols.len()];
    Color32::from_rgb(r, g, b)
}

/// Etiqueta de sección inclinada ("CAPÍTULOS NUEVOS").
pub fn section(p: &egui::Painter, pos: Pos2, label: &str, dark: bool) -> Rect {
    let g = p.layout_no_wrap(label.to_string(), dela(14.0), if dark { WHITE } else { INK });
    let r = Rect::from_min_size(pos, Vec2::new(g.size().x + 26.0, 28.0));
    skew_box(p, r, 8.0, if dark { INK } else { ORANGE }, Stroke::new(3.0, INK));
    p.galley(Pos2::new(r.left() + 13.0, r.center().y - g.size().y / 2.0), g, INK);
    r
}

/// Título de una fila con una línea chiquita a la derecha que explica qué hay (si entra).
pub fn section_sub(p: &egui::Painter, pos: Pos2, label: &str, sub: &str, dark: bool, right: f32) -> Rect {
    let r = section(p, pos, label, dark);
    if !sub.is_empty() {
        let g = p.layout_no_wrap(sub.to_string(), body(11.0), alpha(INK, 0.75));
        if r.right() + 14.0 + g.size().x < right {
            p.galley(Pos2::new(right - g.size().x, r.center().y - g.size().y / 2.0), g, INK);
        }
    }
    r
}

/// Botón cuadrado con ícono (volver, buscar…).
pub fn icon_button(ui: &mut egui::Ui, r: Rect, ic: &str, fill: Color32, id: Id) -> egui::Response {
    let resp = ui.interact(r, id, egui::Sense::click());
    let k = sink(ui, &resp);
    let p = ui.painter();
    skew_box(p, r.translate(Vec2::splat(3.0)), 10.0, ORANGE, Stroke::NONE);
    let r = r.translate(Vec2::splat(3.0 * k));
    skew_box(p, r, 10.0, fill, Stroke::new(3.0, INK));
    icon(p, r.center(), ic, 20.0);
    resp
}

/// Texto partido en renglones dentro de un ancho, recortado a `max_h` (devuelve el alto usado y si se cortó).
pub fn paragraph(p: &egui::Painter, pos: Pos2, txt: &str, size: f32, w: f32, max_h: f32) -> (f32, bool) {
    let g = p.layout(txt.to_string(), body(size), INK, w);
    let h = g.size().y;
    let shown = h.min(max_h);
    p.with_clip_rect(Rect::from_min_size(pos, Vec2::new(w + 4.0, shown))).galley(pos, g, INK);
    (shown, h > max_h + 1.0)
}

/// Campo de texto con el estilo (caja inclinada).
pub fn text_field(ui: &mut egui::Ui, r: Rect, value: &mut String, hint: &str, id: &str) -> egui::Response {
    let p = ui.painter();
    skew_box(p, r, 10.0, WHITE, Stroke::new(3.0, INK));
    icon(p, Pos2::new(r.left() + 22.0, r.center().y), "search", 18.0);
    let te = egui::TextEdit::singleline(value).hint_text(hint).frame(egui::Frame::NONE).font(body(15.0)).text_color(INK).id(Id::new(id));
    ui.put(Rect::from_min_max(Pos2::new(r.left() + 40.0, r.top() + 6.0), Pos2::new(r.right() - 12.0, r.bottom() - 6.0)), te)
}

/// Toque simple o doble sobre la hoja, pensado para el dedo: perdona que se corra un poco,
/// da tiempo para el segundo toque y no cuenta lo que queda de un pellizco.
#[derive(Clone, Debug, Default)]
pub struct Taps {
    down_t: f64,
    down_pos: Option<Pos2>,
    far: bool,
    pinch: bool,
    pending: bool,
    last_t: f64,
    last_pos: Pos2,
}

pub enum Tap {
    None,
    /// Un toque (dónde fue).
    Single(Pos2),
    Double(Pos2),
}

const TAP_MOVE: f32 = 18.0;
const TAP_LONG: f64 = 0.45;
const TAP_GAP: f64 = 0.38;
const TAP_NEAR: f32 = 80.0;

impl Taps {
    /// `mine`: el dedo apoyó sobre la hoja (no sobre un botón).
    pub fn update(&mut self, ui: &egui::Ui, mine: bool) -> Tap {
        let (pressed, released, down, pos, t, multi) = ui.input(|i| (i.pointer.any_pressed(), i.pointer.any_released(), i.pointer.any_down(), i.pointer.interact_pos(), i.time, i.multi_touch().is_some()));
        if multi {
            // un pellizco: nada de lo que pase hasta soltar todo cuenta como toque
            self.pinch = true;
            self.pending = false;
        }
        if pressed && !mine {
            // apretaste un botón (capítulos, ajustes…): el toque simple que esperaba ya no vale
            self.pending = false;
        }
        if pressed && mine && !self.pinch {
            self.down_t = t;
            self.down_pos = pos;
            self.far = false;
        }
        if let (Some(o), Some(p)) = (self.down_pos, pos) {
            if (p - o).length() > TAP_MOVE {
                self.far = true;
            }
        }
        let mut out = Tap::None;
        if released {
            if let Some(o) = self.down_pos.take() {
                let p = pos.unwrap_or(o);
                if self.far || self.pinch {
                    // fue un arrastre o un pellizco: el toque que esperaba ya no vale
                    self.pending = false;
                } else if t - self.down_t < TAP_LONG {
                    if self.pending && t - self.last_t < TAP_GAP && (p - self.last_pos).length() < TAP_NEAR {
                        self.pending = false;
                        out = Tap::Double(p);
                    } else {
                        self.pending = true;
                        self.last_t = t;
                        self.last_pos = p;
                    }
                }
            }
        }
        if !down && !multi {
            self.pinch = false;
        }
        // un dedo que ya bajó para el segundo toque frena el simple
        if self.pending && self.down_pos.is_none() && t - self.last_t >= TAP_GAP {
            self.pending = false;
            out = Tap::Single(self.last_pos);
        }
        if self.pending {
            ui.ctx().request_repaint();
        }
        out
    }

    /// Olvida un toque a medias (por ejemplo, al pasar de hoja).
    pub fn cancel(&mut self) {
        self.pending = false;
        self.down_pos = None;
    }
}

/// Mientras llegan archivos por USB: cuántos van, a qué velocidad y cuánto falta (arriba de la barra).
fn cable_bar(app: &mut App, ui: &mut egui::Ui, full: Rect) {
    use crate::i18n::tf;
    let on = app.sync.cable_step == crate::sync_app::Cable::Copying;
    let k = slide(ui.ctx(), Id::new("cable_slide"), on);
    if k <= 0.0 {
        return;
    }
    let i = app.sync.cable_info.lock().map(|i| i.clone()).unwrap_or_default();
    let bar = Rect::from_min_size(Pos2::new(full.left() + 12.0, full.bottom() - 58.0 + 90.0 * (1.0 - k)), Vec2::new(full.width() - 24.0, 46.0));
    let p = ui.painter_at(full);
    skew_box(&p, bar.translate(Vec2::splat(3.0)), 8.0, INK, Stroke::NONE);
    skew_box(&p, bar, 8.0, WHITE, Stroke::new(3.0, INK));
    let f = glide(ui.ctx(), Id::new("cable_fill"), i.frac(), 6.0);
    let fill = Rect::from_min_size(bar.min, Vec2::new(bar.width() * f, bar.height()));
    skew_box(&p.with_clip_rect(fill.intersect(p.clip_rect())), bar.shrink(1.5), 8.0, ORANGE, Stroke::NONE);
    p.text(Pos2::new(bar.left() + 18.0, bar.center().y - 9.0), Align2::LEFT_CENTER, tf!("POR USB · {} DE {}", "OVER USB · {} OF {}", i.got, i.total), dela(12.0), INK);
    p.text(Pos2::new(bar.left() + 18.0, bar.center().y + 10.0), Align2::LEFT_CENTER, i.rate_text(), body(11.0), INK);
}

/// Aviso arriba cuando salió una versión nueva: tocarlo baja el .apk; la ✕ lo esconde hasta la próxima vez.
fn update_banner(app: &mut App, ui: &mut egui::Ui, full: Rect, t: f64) {
    use crate::i18n::tf;
    let rel = app.update_available();
    // baja desde arriba y, con la ✕, vuelve a subir
    let k = slide(ui.ctx(), Id::new("upd_slide"), rel.is_some() && !app.upd_hidden);
    let Some(r) = rel.filter(|_| k > 0.0) else { return };
    let bar = Rect::from_min_size(Pos2::new(full.left() + 10.0, full.top() + 40.0 - 100.0 * (1.0 - k)), Vec2::new(full.width() - 20.0, 46.0));
    let p = ui.painter();
    skew_box(p, bar.translate(Vec2::splat(4.0)), 8.0, INK, Stroke::NONE);
    skew_box(p, bar, 8.0, ORANGE, Stroke::new(3.0, INK));
    let label = match app.update_progress() {
        Some(f) => {
            // la barra se llena mientras baja
            let f = glide(ui.ctx(), Id::new("upd_fill"), f, 8.0);
            let fill = Rect::from_min_size(bar.min, Vec2::new(bar.width() * f, bar.height()));
            p.with_clip_rect(fill).rect_filled(bar, 0.0, alpha(WHITE, 0.45));
            tf!("BAJANDO PANEL {} · {}%", "DOWNLOADING PANEL {} · {}%", r.tag, (f * 100.0).round())
        }
        None => tf!("↓ SALIÓ PANEL {} · TOCÁ PARA ACTUALIZAR", "↓ PANEL {} IS OUT · TAP TO UPDATE", r.tag),
    };
    p.text(Pos2::new(bar.left() + 20.0, bar.center().y), Align2::LEFT_CENTER, label, dela(12.0), INK);
    let close = Rect::from_center_size(Pos2::new(bar.right() - 24.0, bar.center().y), Vec2::splat(36.0));
    p.text(close.center(), Align2::CENTER_CENTER, "✕", dela(14.0), INK);
    if ui.interact(close, Id::new("upd_close"), egui::Sense::click()).clicked() {
        app.upd_hidden = true;
    } else if ui.interact(Rect::from_min_max(bar.min, Pos2::new(close.left(), bar.bottom())), Id::new("upd_go"), egui::Sense::click()).clicked() {
        app.update_start(t);
    }
}
