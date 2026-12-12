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
    match app.screen() {
        Screen::Reader => reader::reader(app, ui, full, t),
        Screen::Ficha(url) => ficha::ficha(app, ui, full, &url, t),
        Screen::Guide => settings::guide(app, ui, full, t),
        Screen::Folders => folders::folders(app, ui, full, t),
        tab => {
            let body = Rect::from_min_max(full.min, Pos2::new(full.right(), full.bottom() - NAV_H));
            match tab {
                Screen::Home => home::home(app, ui, body, t),
                Screen::Explore => explore::explore(app, ui, body, t),
                Screen::Search => explore::search(app, ui, body, t),
                _ => settings::settings(app, ui, body, t),
            }
            nav_bar(app, ui, Rect::from_min_max(Pos2::new(full.left(), full.bottom() - NAV_H), full.max));
            update_banner(app, ui, full, t);
        }
    }
    // avisos
    if let Some((msg, at)) = app.toast.clone() {
        let age = (t - at) as f32;
        if age < 2.8 {
            let a = (2.8 - age).min(1.0);
            // los avisos largos se parten en renglones (no se cortan)
            let g = ui.painter().layout(msg.clone(), body(13.0), alpha(WHITE, a), full.width() - 64.0);
            let size = g.size() + Vec2::new(40.0, 18.0);
            let r = Rect::from_center_size(Pos2::new(full.center().x, full.bottom() - NAV_H - 24.0 - size.y / 2.0), size);
            skew_box(ui.painter(), r, 12.0, alpha(INK, a), Stroke::NONE);
            ui.painter().galley(r.center() - g.size() / 2.0, g, alpha(WHITE, a));
            ui.ctx().request_repaint();
        } else {
            app.toast = None;
        }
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
    let items = [(Screen::Home, "lib", i18n::tr("BIBLIOTECA")), (Screen::Explore, "exp", i18n::tr("EXPLORAR")), (Screen::Search, "search", i18n::tr("BUSCAR")), (Screen::Settings, "gear", i18n::tr("AJUSTES"))];
    let w = r.width() / items.len() as f32;
    for (k, (s, ic, lab)) in items.iter().enumerate() {
        let cell = Rect::from_min_size(Pos2::new(r.left() + k as f32 * w, r.top() + 4.0), Vec2::new(w, r.height() - 4.0));
        let b = Rect::from_center_size(cell.center(), Vec2::new((w - 12.0).min(88.0), 54.0));
        let on = app.tab == *s && app.stack.is_empty();
        let resp = ui.interact(cell, Id::new(("nav", k)), egui::Sense::click());
        if on {
            skew_box(&p, b.translate(Vec2::splat(3.0)), 10.0, INK, Stroke::NONE);
            skew_box(&p, b, 10.0, ORANGE, Stroke::new(3.0, INK));
        }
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
    let resp = ui.interact(r, id, egui::Sense::click());
    let p = ui.painter();
    let skew = r.height() * 0.1;
    let pts = skew_points(r, skew);
    p.add(Shape::convex_polygon(pts.iter().map(|q| *q + Vec2::splat(5.0)).collect(), INK, Stroke::NONE));
    match app.cover(url) {
        Some(tex) => image_quad(p, tex.id(), tex.size_vec2(), [pts[0], pts[1], pts[2], pts[3]], r, WHITE),
        None => {
            p.add(Shape::convex_polygon(pts.clone(), cover_color(url), Stroke::NONE));
        }
    }
    p.add(Shape::closed_line(pts, Stroke::new(3.0, INK)));
    if let Some(t) = title {
        let band = Rect::from_min_max(Pos2::new(r.left() - skew / 2.0 + 2.0, r.bottom() - 24.0), Pos2::new(r.right() - skew / 2.0 + 2.0, r.bottom() - 2.0));
        p.rect_filled(band, 0.0, alpha(INK, 0.82));
        let g = p.layout_no_wrap(t.to_string(), body(11.0), WHITE);
        let clip = band.shrink2(Vec2::new(5.0, 0.0));
        p.with_clip_rect(clip).galley(Pos2::new(clip.left(), band.center().y - g.size().y / 2.0), g, WHITE);
    }
    resp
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
    let p = ui.painter();
    skew_box(p, r.translate(Vec2::splat(3.0)), 10.0, ORANGE, Stroke::NONE);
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
    Single,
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
            out = Tap::Single;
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

/// Aviso arriba cuando salió una versión nueva: tocarlo baja el .apk; la ✕ lo esconde hasta la próxima vez.
fn update_banner(app: &mut App, ui: &mut egui::Ui, full: Rect, t: f64) {
    use crate::i18n::tf;
    if app.upd_hidden {
        return;
    }
    let Some(r) = app.update_available() else { return };
    let bar = Rect::from_min_size(Pos2::new(full.left() + 10.0, full.top() + 40.0), Vec2::new(full.width() - 20.0, 46.0));
    let p = ui.painter();
    skew_box(p, bar.translate(Vec2::splat(4.0)), 8.0, INK, Stroke::NONE);
    skew_box(p, bar, 8.0, ORANGE, Stroke::new(3.0, INK));
    p.text(Pos2::new(bar.left() + 20.0, bar.center().y), Align2::LEFT_CENTER, tf!("⤓ SALIÓ PANEL {} · TOCÁ PARA BAJARLO", "⤓ PANEL {} IS OUT · TAP TO GET IT", r.tag), dela(12.0), INK);
    let close = Rect::from_center_size(Pos2::new(bar.right() - 24.0, bar.center().y), Vec2::splat(36.0));
    p.text(close.center(), Align2::CENTER_CENTER, "✕", dela(14.0), INK);
    if ui.interact(close, Id::new("upd_close"), egui::Sense::click()).clicked() {
        app.upd_hidden = true;
    } else if ui.interact(Rect::from_min_max(bar.min, Pos2::new(close.left(), bar.bottom())), Id::new("upd_go"), egui::Sense::click()).clicked() {
        if let Err(e) = crate::platform::open_url(&r.apk) {
            app.toast = Some((tf!("No se pudo abrir el navegador: {e}", "Couldn't open the browser: {e}"), t));
        }
    }
}
