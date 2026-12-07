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

// ============================== pasar la hoja ==============================

/// Cómo se pasa de página en modo páginas: 0 = de golpe, 1 = deslizando, 2 = la hoja se da vuelta (como un tomo de verdad).
pub const ANIM_NAMES: [&str; 3] = ["NINGUNA", "DESLIZAR", "HOJA"];

/// Papel del dorso de las hojas.
pub const PAPER: Color32 = Color32::from_rgb(0xf6, 0xf3, 0xec);

/// Una hoja dándose vuelta sobre el lomo, como en un tomo de papel.
///
/// - `page`: dónde está la hoja apoyada (de un lado del lomo).
/// - `spine_x`: la línea del lomo (un borde de `page`).
/// - `a`: 0 = apoyada, 1 = ya dada vuelta del otro lado.
/// - `front` / `back`: lo impreso de cada cara (`None` = papel liso; en el dorso se trasluce el frente).
///
/// La hoja se curva (el borde de afuera va adelantado), se achica por la perspectiva, se sombrea
/// según el ángulo y tira sombra sobre lo que tiene abajo.
pub fn page_leaf(p: &Painter, front: Option<TextureId>, back: Option<TextureId>, page: Rect, spine_x: f32, a: f32) {
    let a = a.clamp(0.0, 1.0);
    if a <= 0.0005 {
        if let Some(t) = front {
            p.image(t, page, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), WHITE);
        }
        return;
    }
    let w = page.width();
    // de qué lado del lomo está la hoja: +1 a la derecha, -1 a la izquierda
    let out = if page.center().x >= spine_x { 1.0 } else { -1.0 };
    const N: usize = 28;
    let lift = (a * std::f32::consts::PI).sin();
    let base = a * std::f32::consts::PI;
    let cy = page.center().y;
    let focal = w * 3.2;
    // puntos a lo largo de la hoja, del lomo hacia afuera: (x en pantalla, escala de perspectiva, ángulo)
    let mut pts: Vec<(f32, f32, f32)> = Vec::with_capacity(N + 1);
    let (mut x, mut z) = (0.0f32, 0.0f32);
    for i in 0..=N {
        let d = i as f32 / N as f32;
        // el borde de afuera se adelanta: la hoja se curva como el papel de verdad
        let th = (base + 0.55 * d * d * lift).clamp(0.0, std::f32::consts::PI);
        if i > 0 {
            let step = w / N as f32;
            x += th.cos() * step;
            z += th.sin() * step;
        }
        let f = focal / (focal - z * 0.35);
        pts.push((spine_x + out * x * f, f, th));
    }
    let (top, bot) = (page.top() - cy, page.bottom() - cy);
    let vert = |px: f32, f: f32, yv: f32, u: f32, v: f32, c: Color32| egui::epaint::Vertex { pos: Pos2::new(px, cy + yv * f), uv: Pos2::new(u, v), color: c };
    // sombra sobre lo de abajo
    let mut sh = Mesh::default();
    let sa = (0.32 * lift).min(0.32);
    let off = Vec2::new(-out * 10.0 * lift, 8.0 * lift);
    for (i, &(px, f, _)) in pts.iter().enumerate() {
        let c = alpha(INK, sa * (1.0 - i as f32 / N as f32 * 0.6));
        sh.vertices.push(egui::epaint::Vertex { pos: Pos2::new(px, cy + top * f) + off, uv: egui::epaint::WHITE_UV, color: c });
        sh.vertices.push(egui::epaint::Vertex { pos: Pos2::new(px, cy + bot * f) + off, uv: egui::epaint::WHITE_UV, color: c });
        if i > 0 {
            let k = (i as u32) * 2;
            sh.add_triangle(k - 2, k - 1, k);
            sh.add_triangle(k - 1, k, k + 1);
        }
    }
    p.add(Shape::mesh(sh));
    // la hoja, tira por tira: de frente o de dorso según para dónde mire
    let mut fm = front.map(Mesh::with_texture).unwrap_or_default();
    let mut bm = back.map(Mesh::with_texture).unwrap_or_default();
    let mut ghost = front.filter(|_| back.is_none()).map(Mesh::with_texture);
    let mut plain = Mesh::default();
    for i in 1..=N {
        let (x0, f0, t0) = pts[i - 1];
        let (x1, f1, t1) = pts[i];
        let th = (t0 + t1) / 2.0;
        let facing_front = th < std::f32::consts::FRAC_PI_2;
        // luz: de frente es más clara; de canto, más oscura
        let light = 0.62 + 0.38 * th.cos().abs();
        let shade = |c: Color32| Color32::from_rgb((c.r() as f32 * light) as u8, (c.g() as f32 * light) as u8, (c.b() as f32 * light) as u8);
        let (d0, d1) = ((i - 1) as f32 / N as f32, i as f32 / N as f32);
        // coordenada de la imagen: en el frente, el lomo es el borde del lado del lomo
        let uf = |d: f32| if out > 0.0 { d } else { 1.0 - d };
        let (m, u0, u1, tint) = if facing_front {
            match fm.texture_id == TextureId::default() {
                true => (&mut plain, 0.0, 0.0, shade(PAPER)),
                false => (&mut fm, uf(d0), uf(d1), shade(WHITE)),
            }
        } else if back.is_some() {
            // el dorso se ve espejado (la hoja quedó del otro lado del lomo)
            (&mut bm, 1.0 - uf(d0), 1.0 - uf(d1), shade(WHITE))
        } else {
            (&mut plain, 0.0, 0.0, shade(PAPER))
        };
        let k = m.vertices.len() as u32;
        let flat = m.texture_id == TextureId::default();
        let (va, vb) = if flat { (egui::epaint::WHITE_UV.y, egui::epaint::WHITE_UV.y) } else { (0.0, 1.0) };
        let (u0, u1) = if flat { (egui::epaint::WHITE_UV.x, egui::epaint::WHITE_UV.x) } else { (u0, u1) };
        m.vertices.push(vert(x0, f0, top, u0, va, tint));
        m.vertices.push(vert(x0, f0, bot, u0, vb, tint));
        m.vertices.push(vert(x1, f1, top, u1, va, tint));
        m.vertices.push(vert(x1, f1, bot, u1, vb, tint));
        m.add_triangle(k, k + 1, k + 2);
        m.add_triangle(k + 1, k + 2, k + 3);
        // en el dorso liso se trasluce un poquito lo impreso del frente
        if !facing_front {
            if let Some(g) = ghost.as_mut() {
                let gc = alpha(INK, 0.07);
                let k = g.vertices.len() as u32;
                g.vertices.push(vert(x0, f0, top, uf(d0), 0.0, gc));
                g.vertices.push(vert(x0, f0, bot, uf(d0), 1.0, gc));
                g.vertices.push(vert(x1, f1, top, uf(d1), 0.0, gc));
                g.vertices.push(vert(x1, f1, bot, uf(d1), 1.0, gc));
                g.add_triangle(k, k + 1, k + 2);
                g.add_triangle(k + 1, k + 2, k + 3);
            }
        }
    }
    // primero lo que mira para atrás (queda detrás), después lo de frente
    for m in [plain, bm, fm].into_iter().chain(ghost) {
        if !m.vertices.is_empty() {
            p.add(Shape::mesh(m));
        }
    }
    // el borde del papel
    let edge = pts.last().copied().unwrap_or((spine_x, 1.0, 0.0));
    p.line_segment([Pos2::new(edge.0, cy + top * edge.1), Pos2::new(edge.0, cy + bot * edge.1)], Stroke::new(1.0, alpha(INK, 0.25 * lift)));
}

/// Una hoja sola que se despega desde el borde de afuera y se dobla hacia el lomo (como cuando
/// agarrás la punta de la página de un tomo). Lo que destapa lo dibuja quien llama, antes.
///
/// - `page`: la hoja; `spine_x`: el borde del lomo (uno de los dos bordes de `page`).
/// - `a`: 0 = apoyada, 1 = ya pasada del todo.
pub fn page_curl(p: &Painter, front: Option<TextureId>, page: Rect, spine_x: f32, a: f32) {
    let a = a.clamp(0.0, 1.0);
    let w = page.width();
    // sgn: hacia dónde queda el lomo visto desde el borde de afuera
    let sgn = if spine_x > page.center().x { 1.0 } else { -1.0 };
    let outer = if sgn > 0.0 { page.left() } else { page.right() };
    let x_of = |s: f32| outer + sgn * s;
    let u_of = |s: f32| if sgn > 0.0 { s / w } else { 1.0 - s / w };
    let quad = |m: &mut Mesh, s0: f32, s1: f32, u0: f32, u1: f32, c0: Color32, c1: Color32| {
        let (xa, xb) = (x_of(s0), x_of(s1));
        let k = m.vertices.len() as u32;
        // sin imagen: el pixel blanco de la textura de letras (si no, queda transparente)
        let flat = m.texture_id == TextureId::default();
        let w_uv = egui::epaint::WHITE_UV;
        let uv = |u: f32, v: f32| if flat { w_uv } else { Pos2::new(u, v) };
        m.vertices.push(egui::epaint::Vertex { pos: Pos2::new(xa, page.top()), uv: uv(u0, 0.0), color: c0 });
        m.vertices.push(egui::epaint::Vertex { pos: Pos2::new(xa, page.bottom()), uv: uv(u0, 1.0), color: c0 });
        m.vertices.push(egui::epaint::Vertex { pos: Pos2::new(xb, page.top()), uv: uv(u1, 0.0), color: c1 });
        m.vertices.push(egui::epaint::Vertex { pos: Pos2::new(xb, page.bottom()), uv: uv(u1, 1.0), color: c1 });
        m.add_triangle(k, k + 1, k + 2);
        m.add_triangle(k + 1, k + 2, k + 3);
    };
    if a <= 0.0005 {
        if let Some(t) = front {
            p.image(t, page, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), WHITE);
        }
        return;
    }
    // la línea del doblez avanza del borde de afuera al lomo
    let f = a * w;
    let lift = (a * std::f32::consts::PI).sin();
    let clip = p.with_clip_rect(page.expand2(Vec2::new(0.0, 2.0)).intersect(p.clip_rect()));
    // sombra del doblez sobre lo que se destapa
    let mut sh = Mesh::default();
    let sw = (34.0 * lift + 6.0).min(f);
    quad(&mut sh, f - sw, f, 0.0, 0.0, alpha(INK, 0.0), alpha(INK, 0.45 * lift + 0.1));
    clip.add(Shape::mesh(sh));
    // lo que todavía queda apoyado, de frente
    if f < w {
        match front {
            Some(t) => {
                let mut m = Mesh::with_texture(t);
                quad(&mut m, f, w, u_of(f), u_of(w), WHITE, WHITE);
                clip.add(Shape::mesh(m));
            }
            None => {
                let mut m = Mesh::default();
                quad(&mut m, f, w, 0.0, 0.0, PAPER, PAPER);
                clip.add(Shape::mesh(m));
            }
        }
    }
    // la parte despegada, dada vuelta encima: se ve el dorso (papel, con lo impreso apenas traslucido)
    let flap_end = (2.0 * f).min(w);
    // sombra que tira la solapa sobre lo apoyado
    if flap_end < w {
        let mut m = Mesh::default();
        let ew = (26.0 * lift + 4.0).min(w - flap_end);
        quad(&mut m, flap_end, flap_end + ew, 0.0, 0.0, alpha(INK, 0.35 * lift), alpha(INK, 0.0));
        clip.add(Shape::mesh(m));
    }
    const N: usize = 24;
    let radius = (f * 0.35).min(46.0).max(1.0);
    let mut paper = Mesh::default();
    let mut ghost = front.map(Mesh::with_texture);
    for i in 0..N {
        // δ: distancia al doblez, del lado despegado
        let (d0, d1) = (f * i as f32 / N as f32, f * (i + 1) as f32 / N as f32);
        // junto al doblez el papel se redondea
        let pos = |d: f32| if d < radius { f + radius * (d / radius * std::f32::consts::FRAC_PI_2).sin() } else { f + d };
        let (s0, s1) = (pos(d0).min(w), pos(d1).min(w));
        if s0 >= w {
            break;
        }
        let light = |d: f32| {
            let k = (d / radius).min(1.0);
            0.80 + 0.17 * k
        };
        let shade = |c: Color32, l: f32| Color32::from_rgb((c.r() as f32 * l) as u8, (c.g() as f32 * l) as u8, (c.b() as f32 * l) as u8);
        quad(&mut paper, s0, s1, 0.0, 0.0, shade(PAPER, light(d0)), shade(PAPER, light(d1)));
        if let Some(g) = ghost.as_mut() {
            // el dorso muestra lo impreso al revés (espejado)
            let (uo0, uo1) = (u_of(f - d0), u_of(f - d1));
            quad(g, s0, s1, uo0, uo1, alpha(INK, 0.06), alpha(INK, 0.06));
        }
    }
    clip.add(Shape::mesh(paper));
    if let Some(g) = ghost {
        clip.add(Shape::mesh(g));
    }
    // el borde de la solapa
    if flap_end < w {
        clip.line_segment([Pos2::new(x_of(flap_end), page.top()), Pos2::new(x_of(flap_end), page.bottom())], Stroke::new(1.0, alpha(INK, 0.3)));
    }
}
