//! Colores, fuentes y piezas de dibujo del estilo "opening de anime".
use eframe::egui::{
    self, epaint::TextShape, Align2, Color32, FontData, FontDefinitions, FontFamily, FontId, Mesh, Painter, Pos2, Rect,
    Shape, Stroke, TextureId, Vec2,
};
use std::sync::Arc;

pub const BG: Color32 = Color32::from_rgb(0xf4, 0xf4, 0xf4);
pub const INK: Color32 = Color32::from_rgb(0x11, 0x11, 0x11);
pub const ORANGE: Color32 = Color32::from_rgb(0xff, 0x5a, 0x1f);
pub const MENU: Color32 = Color32::from_rgb(0xcf, 0xd1, 0xd6);
pub const MENU2: Color32 = Color32::from_rgb(0xe4, 0xe5, 0xe8);
pub const WHITE: Color32 = Color32::WHITE;
pub const YELLOW: Color32 = Color32::from_rgb(0xff, 0xe6, 0x00);

pub fn install_fonts(ctx: &egui::Context) {
    let mut f = FontDefinitions::default();
    f.font_data.insert("mplus".into(), Arc::new(FontData::from_static(include_bytes!("../assets/MPLUS1p-Bold.ttf"))));
    f.font_data.insert("dela".into(), Arc::new(FontData::from_static(include_bytes!("../assets/DelaGothicOne-Regular.ttf"))));
    f.font_data.insert("sfx".into(), Arc::new(FontData::from_static(include_bytes!("../assets/RampartOne-Regular.ttf"))));
    f.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "mplus".into());
    let fallback = f.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mut dela = vec!["dela".to_string(), "mplus".to_string()];
    dela.extend(fallback.iter().cloned());
    f.families.insert(FontFamily::Name("dela".into()), dela);
    let mut sfx = vec!["sfx".to_string(), "dela".to_string()];
    sfx.extend(fallback.iter().cloned());
    f.families.insert(FontFamily::Name("sfx".into()), sfx);
    ctx.set_fonts(f);
}

pub fn body(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
pub fn dela(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("dela".into()))
}
pub fn sfx(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("sfx".into()))
}

pub fn alpha(c: Color32, a: f32) -> Color32 {
    let [r, g, b, _] = c.to_array();
    Color32::from_rgba_unmultiplied(r, g, b, (a.clamp(0.0, 1.0) * 255.0) as u8)
}

/// Curva de entrada con rebote corto, como los "slam" del diseño.
pub fn ease_out_back(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let c1 = 1.70158;
    let c3 = c1 + 1.0;
    1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
}

pub fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Paralelogramo inclinado (el "skewX" del diseño): la parte de arriba corrida a la derecha.
pub fn skew_points(r: Rect, skew: f32) -> Vec<Pos2> {
    let s = skew / 2.0;
    vec![
        Pos2::new(r.left() + s, r.top()),
        Pos2::new(r.right() + s, r.top()),
        Pos2::new(r.right() - s, r.bottom()),
        Pos2::new(r.left() - s, r.bottom()),
    ]
}

pub fn skew_box(p: &Painter, r: Rect, skew: f32, fill: Color32, stroke: Stroke) {
    p.add(Shape::convex_polygon(skew_points(r, skew), fill, stroke));
}

/// Sombra dura desplazada + caja, como `box-shadow: 5px 5px 0 #111`.
#[allow(dead_code)]
pub fn skew_box_shadow(p: &Painter, r: Rect, skew: f32, fill: Color32, shadow: Color32, off: f32) {
    skew_box(p, r.translate(Vec2::splat(off)), skew, shadow, Stroke::NONE);
    skew_box(p, r, skew, fill, Stroke::new(2.5, INK));
}

/// Imagen recortada para llenar `r` (como object-fit: cover) y deformada a paralelogramo.
pub fn image_quad(p: &Painter, tex: TextureId, tex_size: Vec2, pts: [Pos2; 4], r: Rect, tint: Color32) {
    let target = r.size();
    let (tw, th) = (tex_size.x.max(1.0), tex_size.y.max(1.0));
    let scale = (target.x / tw).max(target.y / th);
    let (vw, vh) = (target.x / scale / tw, target.y / scale / th);
    let (u0, v0) = ((1.0 - vw) / 2.0, (1.0 - vh) / 4.0);
    let uv = [
        Pos2::new(u0, v0),
        Pos2::new(u0 + vw, v0),
        Pos2::new(u0 + vw, v0 + vh),
        Pos2::new(u0, v0 + vh),
    ];
    let mut m = Mesh::with_texture(tex);
    for i in 0..4 {
        m.vertices.push(egui::epaint::Vertex { pos: pts[i], uv: uv[i], color: tint });
    }
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(Shape::mesh(m));
}

pub fn text(p: &Painter, pos: Pos2, anchor: Align2, s: &str, font: FontId, color: Color32) -> Rect {
    p.text(pos, anchor, s, font, color)
}

/// Texto con contorno (el -webkit-text-stroke del diseño).
pub fn outlined(p: &Painter, pos: Pos2, anchor: Align2, s: &str, font: FontId, fill: Color32, outline: Color32, w: f32) -> Rect {
    for (dx, dy) in [(-w, 0.0), (w, 0.0), (0.0, -w), (0.0, w), (-w, -w), (w, w), (-w, w), (w, -w)] {
        p.text(pos + Vec2::new(dx, dy), anchor, s, font.clone(), outline);
    }
    p.text(pos, anchor, s, font, fill)
}

/// Texto rotado 90° (títulos verticales de las franjas).
pub fn vertical_text(p: &Painter, pos: Pos2, s: &str, font: FontId, color: Color32) {
    let galley = p.layout_no_wrap(s.to_string(), font, color);
    let shape = TextShape::new(pos, galley, color).with_angle(std::f32::consts::FRAC_PI_2);
    p.add(shape);
}

/// Fondo animado: franjas diagonales que avanzan, líneas de velocidad que giran y un brillo.
pub fn animated_bg(p: &Painter, r: Rect, t: f32, glow: Color32) {
    p.rect_filled(r, 0.0, BG);
    // brillo suave (círculos concéntricos)
    let c = r.left_top() + Vec2::new(r.width() * 0.25, r.height() * 0.2);
    for i in 0..12 {
        let rad = 700.0 - i as f32 * 55.0;
        p.circle_filled(c, rad, alpha(glow, 0.018));
    }
    // líneas de velocidad girando
    let center = r.left_top() + Vec2::new(r.width() * 0.58, r.height() * 0.55);
    let rot = t * 0.1;
    let len = r.width().max(r.height()) * 1.6;
    let mut a = 0.0f32;
    while a < std::f32::consts::TAU {
        let a0 = a + rot;
        let a1 = a0 + 0.018;
        p.add(Shape::convex_polygon(
            vec![center, center + Vec2::angled(a0) * len, center + Vec2::angled(a1) * len],
            alpha(INK, 0.045),
            Stroke::NONE,
        ));
        a += 0.122;
    }
    // franjas diagonales (115°) que avanzan
    let period = 60.0;
    let band = 26.0;
    let off = (t * 57.0) % period;
    let dx = r.height() * 0.466; // inclinación de 115°
    let mut x = r.left() - dx - period + off;
    while x < r.right() + period {
        p.add(Shape::convex_polygon(
            vec![
                Pos2::new(x + dx, r.top()),
                Pos2::new(x + dx + band, r.top()),
                Pos2::new(x + band, r.bottom()),
                Pos2::new(x, r.bottom()),
            ],
            alpha(INK, 0.045),
            Stroke::NONE,
        ));
        x += period;
    }
}

/// Botón inclinado. Devuelve la respuesta del área.
pub fn skew_button(ui: &mut egui::Ui, r: Rect, label: &str, fill: Color32, fg: Color32, font: FontId, id: egui::Id) -> egui::Response {
    let resp = ui.interact(r, id, egui::Sense::click());
    let lift = if resp.hovered() { -3.0 } else { 0.0 };
    let rr = r.translate(Vec2::new(0.0, lift));
    let p = ui.painter();
    skew_box(p, rr.translate(Vec2::splat(4.0)), 12.0, INK, Stroke::NONE);
    skew_box(p, rr, 12.0, fill, Stroke::new(2.0, INK));
    p.text(rr.center(), Align2::CENTER_CENTER, label, font, fg);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Barras del ecualizador del reproductor C1 (derechas, como pediste).
/// Ecualizador que sigue el volumen real de lo que suena (0 = quieto).
pub fn eq_bars_level(p: &Painter, r: Rect, t: f32, level: f32) {
    let hs = [0.4, 0.7, 1.0, 0.6, 0.85, 0.45, 0.95, 0.55, 0.75, 0.35, 0.9, 0.65, 0.5, 0.8, 0.4, 0.7];
    let n = hs.len() as f32;
    let gap = 3.0;
    let w = (r.width() - gap * (n - 1.0)) / n;
    for (i, h) in hs.iter().enumerate() {
        let speed = 0.25 + (i % 5) as f32 * 0.07;
        let phase = ((t / speed + i as f32 * 0.37) * std::f32::consts::TAU).sin() * 0.5 + 0.5;
        let k = 0.12 + 0.88 * level * (0.35 + 0.65 * phase);
        let bh = r.height() * h * k;
        let x = r.left() + i as f32 * (w + gap);
        let br = Rect::from_min_max(Pos2::new(x, r.bottom() - bh), Pos2::new(x + w, r.bottom()));
        p.rect(br, 0.0, if i % 4 == 0 { ORANGE } else { WHITE }, Stroke::new(1.0, INK), egui::StrokeKind::Inside);
    }
}

#[allow(dead_code)]
pub fn eq_bars(p: &Painter, r: Rect, t: f32, playing: bool) {
    let hs = [0.4, 0.7, 1.0, 0.6, 0.85, 0.45, 0.95, 0.55, 0.75, 0.35, 0.9, 0.65, 0.5, 0.8, 0.4, 0.7];
    let n = hs.len() as f32;
    let gap = 3.0;
    let w = (r.width() - gap * (n - 1.0)) / n;
    for (i, h) in hs.iter().enumerate() {
        let speed = 0.55 + (i % 5) as f32 * 0.14;
        let phase = ((t / speed + i as f32 * 0.05) * std::f32::consts::TAU).sin() * 0.5 + 0.5;
        let k = if playing { 0.2 + 0.8 * phase } else { 0.2 };
        let bh = r.height() * h * k;
        let x = r.left() + i as f32 * (w + gap);
        let br = Rect::from_min_max(Pos2::new(x, r.bottom() - bh), Pos2::new(x + w, r.bottom()));
        p.rect(br, 0.0, if i % 4 == 0 { ORANGE } else { WHITE }, Stroke::new(1.0, INK), egui::StrokeKind::Inside);
    }
}

/// Texturas con mipmaps: al achicar una imagen grande (portadas, páginas) se ve nítida y no granulada.
pub const SMOOTH: egui::TextureOptions = egui::TextureOptions {
    mipmap_mode: Some(egui::TextureFilter::Linear),
    ..egui::TextureOptions::LINEAR
};
