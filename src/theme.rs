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

/// Un valor que va suave hacia `target` (arranca rápido y frena llegando). Si lo que lo usa no se dibujó
/// en el cuadro anterior, aparece directamente en su lugar: solo se anima lo que ya estabas viendo.
/// `rate`: qué tan rápido (14 ≈ un cuarto de segundo). Se llama una vez por cuadro con cada `id`.
pub fn glide(ctx: &egui::Context, id: egui::Id, target: f32, rate: f32) -> f32 {
    let nr = ctx.cumulative_frame_nr();
    let dt = ctx.input(|i| i.stable_dt).min(0.05);
    let (mut v, last): (f32, u64) = ctx.data(|d| d.get_temp(id)).unwrap_or((target, nr));
    if nr > last + 1 || !v.is_finite() {
        v = target;
    } else {
        v += (target - v) * (1.0 - (-dt * rate).exp());
    }
    if (target - v).abs() < 0.002_f32.max(target.abs() * 0.0008) {
        v = target;
    } else {
        ctx.request_repaint();
    }
    ctx.data_mut(|d| d.insert_temp(id, (v, nr)));
    v
}

/// Lo mismo con un color (un botón que se prende o se apaga no cambia de golpe).
pub fn glide_color(ctx: &egui::Context, id: egui::Id, target: Color32) -> Color32 {
    let nr = ctx.cumulative_frame_nr();
    let dt = ctx.input(|i| i.stable_dt).min(0.05);
    let to = target.to_array().map(|c| c as f32);
    let (mut v, last): ([f32; 4], u64) = ctx.data(|d| d.get_temp(id)).unwrap_or((to, nr));
    if nr > last + 1 {
        v = to;
    } else {
        let k = 1.0 - (-dt * 20.0).exp();
        for i in 0..4 {
            v[i] += (to[i] - v[i]) * k;
        }
    }
    if (0..4).all(|i| (to[i] - v[i]).abs() < 1.5) {
        v = to;
    } else {
        ctx.request_repaint();
    }
    ctx.data_mut(|d| d.insert_temp(id, (v, nr)));
    let [r, g, b, a] = v.map(|c| c.round().clamp(0.0, 255.0) as u8);
    Color32::from_rgba_premultiplied(r, g, b, a)
}

/// Anota que una imagen acaba de llegar, para que aparezca con un fundido corto.
#[allow(dead_code)]
pub fn tex_arrived(ctx: &egui::Context, tex: TextureId) {
    let t = ctx.input(|i| i.time);
    ctx.data_mut(|d| d.insert_temp(egui::Id::new(("tex_at", tex)), t));
}

/// Cuánto se ve de una imagen recién llegada (de 0 a 1; 1 si ya estaba).
#[allow(dead_code)]
pub fn tex_fade(ctx: &egui::Context, tex: TextureId) -> f32 {
    let id = egui::Id::new(("tex_at", tex));
    let Some(at) = ctx.data(|d| d.get_temp::<f64>(id)) else { return 1.0 };
    let k = ((ctx.input(|i| i.time) - at) / 0.25) as f32;
    if k >= 1.0 {
        ctx.data_mut(|d| d.remove::<f64>(id));
        return 1.0;
    }
    ctx.request_repaint();
    ease_out(k.max(0.0))
}

/// Como `image_quad`, pero si la imagen recién llega aparece de a poco sobre el color `base`.
#[allow(dead_code)]
pub fn image_quad_in(p: &Painter, tex: TextureId, tex_size: Vec2, pts: [Pos2; 4], r: Rect, tint: Color32, base: Color32) {
    let k = tex_fade(p.ctx(), tex);
    if k < 1.0 {
        p.add(Shape::convex_polygon(pts.to_vec(), base, Stroke::NONE));
    }
    image_quad(p, tex, tex_size, pts, r, tint.gamma_multiply(k));
}

/// Cuánto se hunde algo que se está apretando (0 a 1, suave).
pub fn sink(ui: &egui::Ui, resp: &egui::Response) -> f32 {
    ui.ctx().animate_bool_with_time(resp.id.with("sink"), resp.is_pointer_button_down_on(), 0.09)
}

/// Un cartel que entra y sale deslizándose: 0 = afuera, 1 = en su lugar. Hay que preguntarlo también
/// cuando está cerrado.
pub fn slide(ctx: &egui::Context, id: egui::Id, open: bool) -> f32 {
    ease_out(ctx.animate_bool_with_time(id, open, 0.24))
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
    // al apretarlo se hunde contra su sombra y al soltar vuelve (suave, en ~0,1 s)
    let k = ui.ctx().animate_bool_with_time(id.with("press"), resp.is_pointer_button_down_on(), 0.09);
    let lift = -3.0 * ui.ctx().animate_bool_with_time(id.with("lift"), resp.hovered(), 0.10) * (1.0 - k);
    let (fill, fg) = (glide_color(ui.ctx(), id.with("fill"), fill), glide_color(ui.ctx(), id.with("fg"), fg));
    let rr = r.translate(Vec2::new(3.5 * k, lift + 3.5 * k));
    let p = ui.painter();
    skew_box(p, r.translate(Vec2::splat(4.0)), 12.0, INK, Stroke::NONE);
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
pub const ANIM_NAMES: [&str; 4] = ["NINGUNA", "DESLIZAR", "HOJA", "TOMO"];

/// Papel del dorso de las hojas.
pub const PAPER: Color32 = Color32::from_rgb(0xf6, 0xf3, 0xec);

/// Una hoja dándose vuelta sobre el lomo, como en un tomo de papel.
///
/// - `page`: dónde está la hoja apoyada (de un lado del lomo).
/// - `spine_x`: la línea del lomo (un borde de `page`).
/// - `a`: 0 = apoyada, 1 = ya dada vuelta del otro lado; de 1 a 2 sigue girando y se va por detrás
///   del plano de la página (para que la hoja se meta atrás de la nueva doblándose).
/// - `front` / `back`: lo impreso de cada cara (`None` = papel liso; en el dorso se trasluce el frente).
///
/// La hoja se curva (el borde de afuera va adelantado), se achica por la perspectiva, se sombrea
/// según el ángulo y tira sombra sobre lo que tiene abajo.
pub fn page_leaf(p: &Painter, front: Option<TextureId>, back: Option<TextureId>, page: Rect, spine_x: f32, a: f32) {
    leaf(p, front, back, page, spine_x, a, None);
}

/// Lo impreso en una hoja más grande que el dibujo: dónde va (con la hoja apoyada), qué tramo del ancho de la
/// imagen es (0 a 1, para media página doble) y el color del margen.
#[derive(Clone, Copy)]
pub struct Print {
    pub at: Rect,
    pub u: (f32, f32),
    pub paper: Color32,
}

/// Como `page_leaf`, con el dibujo de los dos lados puesto adentro de una hoja `page` que puede ser más grande:
/// así dos páginas de distinto tamaño dan vuelta sobre una hoja igual.
#[allow(dead_code)] // la usa el celu
pub fn page_leaf_in(p: &Painter, tex: Option<TextureId>, page: Rect, print: Print, spine_x: f32, a: f32) {
    leaf(p, tex, tex, page, spine_x, a, Some(print));
}

fn leaf(p: &Painter, front: Option<TextureId>, back: Option<TextureId>, page: Rect, spine_x: f32, a: f32, print: Option<Print>) {
    use std::f32::consts::PI;
    let a = a.clamp(0.0, 2.0);
    if a <= 0.0005 {
        if let Some(pr) = print {
            p.rect_filled(page, 0.0, pr.paper);
            if let Some(t) = front {
                p.image(t, pr.at, Rect::from_min_max(Pos2::new(pr.u.0, 0.0), Pos2::new(pr.u.1, 1.0)), WHITE);
            }
        } else if let Some(t) = front {
            p.image(t, page, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), WHITE);
        }
        return;
    }
    let w = page.width();
    // de qué lado del lomo está la hoja: +1 a la derecha, -1 a la izquierda
    let out = if page.center().x >= spine_x { 1.0 } else { -1.0 };
    // N tiras a lo ancho (del lomo hacia afuera) y M renglones a lo alto
    const N: usize = 48;
    const M: usize = 24;
    // la curva vuelve a aparecer en la segunda vuelta (cuando se mete atrás)
    let lift = (a * PI).sin().abs();
    let base = a * PI;
    let cy = page.center().y;
    let (top, bot) = (page.top() - cy, page.bottom() - cy);
    let focal = w * 3.2;
    // grilla de puntos: (x en pantalla, y en pantalla, ángulo)
    let mut g = vec![[(0.0f32, 0.0f32, 0.0f32); N + 1]; M + 1];
    for (r, row) in g.iter_mut().enumerate() {
        let v = r as f32 / M as f32;
        let yv = top + (bot - top) * v;
        // el borde de afuera se adelanta, y la punta de abajo más todavía: la hoja se curva en diagonal
        let bend = 0.45 + 0.75 * v * v;
        let (mut x, mut z) = (0.0f32, 0.0f32);
        for (i, cell) in row.iter_mut().enumerate() {
            let d = i as f32 / N as f32;
            let th = (base + bend * d * d * lift).clamp(0.0, 2.0 * PI);
            if i > 0 {
                let step = w / N as f32;
                x += th.cos() * step;
                z += th.sin() * step;
            }
            let f = focal / (focal - z * 0.35);
            *cell = (spine_x + out * x * f, cy + yv * f, th);
        }
    }
    let flat_uv = egui::epaint::WHITE_UV;
    let vtx = |pt: (f32, f32, f32), uv: Pos2, c: Color32| egui::epaint::Vertex { pos: Pos2::new(pt.0, pt.1), uv, color: c };
    // sombra sobre lo de abajo (la silueta de la hoja, corrida)
    let mut sh = Mesh::default();
    // la sombra sobre la página de abajo solo en la primera vuelta
    let sa = if a <= 1.0 { 0.32 * lift } else { 0.0 };
    let off = Vec2::new(-out * 10.0 * lift, 8.0 * lift);
    for i in 0..=N {
        let c = alpha(INK, sa * (1.0 - i as f32 / N as f32 * 0.6));
        let (t, b) = (g[0][i], g[M][i]);
        sh.vertices.push(egui::epaint::Vertex { pos: Pos2::new(t.0, t.1) + off, uv: flat_uv, color: c });
        sh.vertices.push(egui::epaint::Vertex { pos: Pos2::new(b.0, b.1) + off, uv: flat_uv, color: c });
        if i > 0 {
            let k = (i as u32) * 2;
            sh.add_triangle(k - 2, k - 1, k);
            sh.add_triangle(k - 1, k, k + 1);
        }
    }
    p.add(Shape::mesh(sh));
    // luz: de frente es más clara; de canto, más oscura (pareja de un punto a otro, sin escalones)
    let lit = |col: Color32, th: f32| {
        let l = 0.62 + 0.38 * th.cos().abs();
        Color32::from_rgb((col.r() as f32 * l) as u8, (col.g() as f32 * l) as u8, (col.b() as f32 * l) as u8)
    };
    // el borde del papel de una cara (también alisa los dientes de arriba y de abajo)
    let rim = |facing: bool| {
        let st = Stroke::new(1.0, alpha(INK, 0.3 * lift));
        let q = |c: (f32, f32, f32)| Pos2::new(c.0, c.1);
        let side = |c: (f32, f32, f32)| (c.2.cos() > 0.0) == facing;
        for r in [0, M] {
            let v: Vec<Pos2> = g[r].iter().filter(|c| side(**c)).map(|c| q(*c)).collect();
            if v.len() > 1 {
                p.add(Shape::line(v, st));
            }
        }
        let v: Vec<Pos2> = g.iter().filter(|row| side(row[N])).map(|row| q(row[N])).collect();
        if v.len() > 1 {
            p.add(Shape::line(v, st));
        }
    };
    // la parte que se dobla para acá tira una sombrita sobre el resto de la hoja
    let curl_shadow = || {
        let k = (1.0 - a * 2.0).clamp(0.0, 1.0) * lift;
        if k <= 0.0 {
            return;
        }
        for s in 1..=4 {
            let (off, c) = (Vec2::new(out * -3.0 * s as f32 * k, 2.0 * s as f32 * k), alpha(INK, 0.09 * k));
            let mut m = Mesh::default();
            for r in 0..M {
                for i in 0..N {
                    let q = [g[r][i], g[r][i + 1], g[r + 1][i], g[r + 1][i + 1]];
                    if (q.iter().map(|c| c.2).sum::<f32>() / 4.0).cos() > 0.0 {
                        continue;
                    }
                    let b = m.vertices.len() as u32;
                    for pt in q {
                        m.vertices.push(egui::epaint::Vertex { pos: Pos2::new(pt.0, pt.1) + off, uv: flat_uv, color: c });
                    }
                    m.add_triangle(b, b + 1, b + 2);
                    m.add_triangle(b + 1, b + 2, b + 3);
                }
            }
            p.add(Shape::mesh(m));
        }
    };
    if let Some(pr) = print {
        // un punto cualquiera de la hoja (d: del lomo hacia afuera; v: de arriba a abajo)
        let at = |d: f32, v: f32| {
            let (x, y) = (d.clamp(0.0, 1.0) * N as f32, v.clamp(0.0, 1.0) * M as f32);
            let (i, r) = ((x as usize).min(N - 1), (y as usize).min(M - 1));
            let (fx, fy) = (x - i as f32, y - r as f32);
            let mix = |a: (f32, f32, f32), b: (f32, f32, f32), k: f32| (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k, a.2 + (b.2 - a.2) * k);
            mix(mix(g[r][i], g[r][i + 1], fx), mix(g[r + 1][i], g[r + 1][i + 1], fx), fy)
        };
        let d_of = |x: f32| if out > 0.0 { (x - page.left()) / w } else { (page.right() - x) / w };
        let (dl, dr) = (d_of(pr.at.left()), d_of(pr.at.right()));
        let (vt, vb) = ((pr.at.top() - page.top()) / page.height(), (pr.at.bottom() - page.top()) / page.height());
        // primero la cara de frente; la parte que se dobla queda más cerca tuyo y la tapa
        for facing in [true, false] {
            if !facing {
                curl_shadow();
            }
            let paint = |m: &mut Mesh, (d0, d1): (f32, f32), (v0, v1): (f32, f32), tint: Color32, printed: bool| {
                for r in 0..M {
                    for i in 0..N {
                        let (q0, q1) = (i as f32 / N as f32, (i + 1) as f32 / N as f32);
                        let (s0, s1) = (r as f32 / M as f32, (r + 1) as f32 / M as f32);
                        let (da, db, va, vb) = (d0 + (d1 - d0) * q0, d0 + (d1 - d0) * q1, v0 + (v1 - v0) * s0, v0 + (v1 - v0) * s1);
                        let c = [at(da, va), at(db, va), at(da, vb), at(db, vb)];
                        let th = (c[0].2 + c[1].2 + c[2].2 + c[3].2) / 4.0;
                        if (th.cos() > 0.0) != facing {
                            continue;
                        }
                        // en el dorso se lee derecho igual
                        let u = |q: f32| pr.u.0 + (pr.u.1 - pr.u.0) * if facing { q } else { 1.0 - q };
                        let uv = |q: f32, s: f32| if printed { Pos2::new(u(q), s) } else { flat_uv };
                        let k = m.vertices.len() as u32;
                        for (pt, uv) in c.into_iter().zip([uv(q0, s0), uv(q1, s0), uv(q0, s1), uv(q1, s1)]) {
                            m.vertices.push(vtx(pt, uv, lit(tint, pt.2)));
                        }
                        m.add_triangle(k, k + 1, k + 2);
                        m.add_triangle(k + 1, k + 2, k + 3);
                    }
                }
            };
            let mut m = Mesh::default();
            paint(&mut m, (0.0, 1.0), (0.0, 1.0), pr.paper, false);
            p.add(Shape::mesh(m));
            let mut m = front.map(Mesh::with_texture).unwrap_or_default();
            paint(&mut m, (dl, dr), (vt, vb), if front.is_some() { WHITE } else { Color32::from_gray(34) }, front.is_some());
            p.add(Shape::mesh(m));
            rim(facing);
        }
        return;
    }
    // la hoja, celda por celda: de frente o de dorso según para dónde mire
    let mut fm = front.map(Mesh::with_texture).unwrap_or_default();
    let mut bm = back.map(Mesh::with_texture).unwrap_or_default();
    let mut ghost = front.filter(|_| back.is_none()).map(Mesh::with_texture);
    let mut plain = Mesh::default();
    let mut plain_f = Mesh::default();
    // coordenada de la imagen: en el frente, el lomo es el borde del lado del lomo
    let uf = |d: f32| if out > 0.0 { d } else { 1.0 - d };
    for r in 0..M {
        let (v0, v1) = (r as f32 / M as f32, (r + 1) as f32 / M as f32);
        for i in 1..=N {
            let (d0, d1) = ((i - 1) as f32 / N as f32, i as f32 / N as f32);
            let c = [g[r][i - 1], g[r][i], g[r + 1][i - 1], g[r + 1][i]];
            let th = (c[0].2 + c[1].2 + c[2].2 + c[3].2) / 4.0;
            // se ve el frente si mira hacia vos (después de media vuelta se ve el dorso)
            let facing_front = th.cos() > 0.0;
            let (m, us, tint): (&mut Mesh, Option<(f32, f32)>, Color32) = if facing_front {
                if front.is_some() {
                    (&mut fm, Some((uf(d0), uf(d1))), WHITE)
                } else {
                    (&mut plain_f, None, PAPER)
                }
            } else if back.is_some() {
                // el dorso se ve espejado (la hoja quedó del otro lado del lomo)
                (&mut bm, Some((1.0 - uf(d0), 1.0 - uf(d1))), WHITE)
            } else {
                (&mut plain, None, PAPER)
            };
            let uv = |u: f32, v: f32| if us.is_some() { Pos2::new(u, v) } else { flat_uv };
            let (u0, u1) = us.unwrap_or((0.0, 0.0));
            let k = m.vertices.len() as u32;
            m.vertices.push(vtx(c[0], uv(u0, v0), lit(tint, c[0].2)));
            m.vertices.push(vtx(c[1], uv(u1, v0), lit(tint, c[1].2)));
            m.vertices.push(vtx(c[2], uv(u0, v1), lit(tint, c[2].2)));
            m.vertices.push(vtx(c[3], uv(u1, v1), lit(tint, c[3].2)));
            m.add_triangle(k, k + 1, k + 2);
            m.add_triangle(k + 1, k + 2, k + 3);
            // en el dorso liso se trasluce un poquito lo impreso del frente
            if !facing_front {
                if let Some(gm) = ghost.as_mut() {
                    let gc = alpha(INK, 0.07);
                    let k = gm.vertices.len() as u32;
                    gm.vertices.push(vtx(c[0], Pos2::new(uf(d0), v0), gc));
                    gm.vertices.push(vtx(c[1], Pos2::new(uf(d1), v0), gc));
                    gm.vertices.push(vtx(c[2], Pos2::new(uf(d0), v1), gc));
                    gm.vertices.push(vtx(c[3], Pos2::new(uf(d1), v1), gc));
                    gm.add_triangle(k, k + 1, k + 2);
                    gm.add_triangle(k + 1, k + 2, k + 3);
                }
            }
        }
    }
    // primero la cara de frente; la parte que se dobla queda más cerca tuyo y la tapa
    let put = |m: Mesh| {
        if !m.vertices.is_empty() {
            p.add(Shape::mesh(m));
        }
    };
    put(plain_f);
    put(fm);
    rim(true);
    curl_shadow();
    put(plain);
    put(bm);
    if let Some(m) = ghost {
        put(m);
    }
    rim(false);
}

/// Página simple: cómo va la hoja según el avance `a` (0..1). Primero gira sobre el lomo y cae del otro
/// lado; después sigue girando, se vuelve a doblar y da la vuelta por detrás de la página nueva.
/// Devuelve (va por atrás de la nueva, ángulo para `page_leaf` de 0 a 2, corrimiento: siempre 0).
/// Hoja simple para atrás, como en un tomo de papel: la hoja anterior (que quedó del otro lado del lomo)
/// vuelve. `l` va de 2 (del otro lado, escondida atrás) a 1 (parada en el lomo) y a 0 (apoyada encima,
/// la vista nueva). Es la misma hoja curvada del avance, al revés.
pub fn leaf_back(p: &Painter, cur_r: Rect, prev_r: Rect, cur: Option<TextureId>, prev: Option<TextureId>, l: f32) {
    let l = l.clamp(0.0, 2.0);
    let full = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    let flat = |t: Option<TextureId>| match t {
        Some(t) => p.image(t, cur_r, full, WHITE),
        None => p.rect_filled(cur_r, 0.0, PAPER),
    };
    if l > 1.0 {
        page_leaf(p, prev, prev, prev_r, prev_r.right(), l);
        flat(cur);
    } else {
        flat(cur);
        page_leaf(p, prev, prev, prev_r, prev_r.right(), l);
    }
}

/// TOMO: el tomo entero (una hoja o las dos) gira sobre su centro como una carta y del otro lado está a
/// donde vas. `ang` de 0 a ±PI: positivo gira hacia un lado (siguiente), negativo hacia el otro (anterior).
/// `front`/`back`: las hojas de cada lado, con su tramo del ancho (de 0 a 1, de izquierda a derecha tal como
/// se ven de frente).
/// `front_r`/`back_r`: dónde va cada lado (pueden tener otro tamaño; se cambia cuando el tomo está de canto).
pub fn tome_flip(p: &Painter, front_r: Rect, back_r: Rect, front: &[(Option<TextureId>, f32, f32)], back: &[(Option<TextureId>, f32, f32)], ang: f32) {
    let whole = |v: &[(Option<TextureId>, f32, f32)]| v.iter().map(|&(t, a, b)| (t, a, b, (0.0, 1.0))).collect::<Vec<_>>();
    tome_flip_uv(p, front_r, back_r, &whole(front), &whole(back), ang);
}

/// Una parte de una cara del tomo: imagen, su tramo del ancho de la hoja y qué tramo de la imagen muestra.
pub type TomePart = (Option<TextureId>, f32, f32, (f32, f32));

/// Como `tome_flip`, eligiendo qué tramo de cada imagen se ve (media página doble).
pub fn tome_flip_uv(p: &Painter, front_r: Rect, back_r: Rect, front: &[TomePart], back: &[TomePart], ang: f32) {
    let (cos, sin) = (ang.cos(), ang.sin());
    let showing_back = cos < 0.0;
    let block = if showing_back { back_r } else { front_r };
    let (w, h) = (block.width(), block.height());
    let f = w.max(h) * 2.4;
    let c = block.center();
    let dark = 1.0 - 0.32 * sin.abs();
    // sombra en la mesa: se angosta con el giro
    let sw = (w * cos.abs()).max(4.0);
    p.rect_filled(Rect::from_center_size(c + Vec2::new(10.0, 12.0), Vec2::new(sw, h)), 0.0, alpha(INK, 0.35 * cos.abs()));
    let at = |u: f32| {
        let lx = (u - 0.5) * w;
        let s = f / (f + lx * sin);
        (c.x + lx * cos * s, s)
    };
    // de atrás, lo que se ve en b (0..1 de izquierda a derecha ya dado vuelta) está en u = 1 - b
    let pieces: Vec<(Option<TextureId>, f32, f32, f32, f32)> = if showing_back {
        back.iter().map(|&(t, b0, b1, u)| (t, 1.0 - b0, 1.0 - b1, u.0, u.1)).collect()
    } else {
        front.iter().map(|&(t, a0, a1, u)| (t, a0, a1, u.0, u.1)).collect()
    };
    for (tex, ua, ub, ta, tb) in pieces {
        let base = if tex.is_some() { WHITE } else { PAPER };
        let col = Color32::from_rgb((base.r() as f32 * dark) as u8, (base.g() as f32 * dark) as u8, (base.b() as f32 * dark) as u8);
        let mut m = tex.map(Mesh::with_texture).unwrap_or_default();
        let n = 24;
        for i in 0..=n {
            let q = i as f32 / n as f32;
            let u = ua + (ub - ua) * q;
            let tu = ta + (tb - ta) * q;
            let (x, s) = at(u);
            let uv = |v: f32| if tex.is_some() { Pos2::new(tu, v) } else { egui::epaint::WHITE_UV };
            m.vertices.push(egui::epaint::Vertex { pos: Pos2::new(x, c.y - h / 2.0 * s), uv: uv(0.0), color: col });
            m.vertices.push(egui::epaint::Vertex { pos: Pos2::new(x, c.y + h / 2.0 * s), uv: uv(1.0), color: col });
            if i > 0 {
                let b = (i as u32) * 2;
                m.add_triangle(b - 2, b - 1, b);
                m.add_triangle(b - 1, b, b + 1);
            }
        }
        p.add(Shape::mesh(m));
    }
}

/// Verde de "conectado".
pub const ONLINE: Color32 = Color32::from_rgb(0x1d, 0xb9, 0x54);

/// Puntito verde de "conectado" (con borde negro, se ve sobre cualquier fondo).
pub fn online_dot(p: &Painter, c: Pos2, r: f32) {
    p.circle_filled(c, r + 2.0, INK);
    p.circle_filled(c, r, ONLINE);
}

pub fn single_flip(a: f32) -> (bool, f32, f32) {
    const TURN: f32 = 0.62;
    let l = if a < TURN { a / TURN } else { 1.0 + (a - TURN) / (1.0 - TURN) };
    (l > 1.0, l.min(2.0), 0.0)
}

/// La punta de abajo de una hoja, doblada hacia adentro (como cuando la agarrás para dar vuelta la página).
/// `k` va de 0 (plana) a 1 (bien doblada). Debajo de la punta se ve `under` (la página que viene); el
/// dorso doblado muestra `back` espejado o, si no hay, papel con lo impreso apenas traslúcido.
/// `left`: la punta de abajo a la izquierda (si no, la de la derecha).
pub fn dog_ear(p: &Painter, page: Rect, front: Option<TextureId>, under: Option<TextureId>, back: Option<TextureId>, left: bool, k: f32) {
    let k = k.clamp(0.0, 1.0);
    if k < 0.005 {
        return;
    }
    let (w, h) = (page.width(), page.height());
    let s = k * w.min(h) * 0.46;
    let dx = if left { 1.0 } else { -1.0 };
    let c = Pos2::new(if left { page.left() } else { page.right() }, page.bottom());
    // la línea del doblez va en diagonal (un poco más alta que ancha, como cuando se agarra con el pulgar)
    let a = c + Vec2::new(dx * s, 0.0);
    let b = c + Vec2::new(0.0, -s * 1.2);
    // la punta, reflejada sobre el doblez
    let ab = (b - a).normalized();
    let ac = c - a;
    let proj = a + ab * ac.dot(ab);
    let c2 = proj + (proj - c);
    let uv = |q: Pos2| Pos2::new((q.x - page.left()) / w, (q.y - page.top()) / h);
    let flat_uv = egui::epaint::WHITE_UV;
    let tri = |tex: Option<TextureId>, pts: [Pos2; 3], uvs: [Pos2; 3], cols: [Color32; 3]| {
        let mut m = tex.map(Mesh::with_texture).unwrap_or_default();
        for i in 0..3 {
            m.vertices.push(egui::epaint::Vertex { pos: pts[i], uv: if tex.is_some() { uvs[i] } else { flat_uv }, color: cols[i] });
        }
        m.add_triangle(0, 1, 2);
        p.add(Shape::mesh(m));
    };
    // 1) lo que queda al descubierto: la página que viene (o papel)
    let uc = if under.is_some() { WHITE } else { PAPER };
    tri(under, [a, b, c], [uv(a), uv(b), uv(c)], [uc; 3]);
    // sombra de la punta levantada sobre lo de abajo, pegada al doblez
    let inner = 0.28;
    let a_in = a + (c - a) * inner;
    let b_in = b + (c - b) * inner;
    let dark = alpha(INK, 0.38 * k.sqrt());
    let mut sm = Mesh::default();
    for (q, col) in [(a, dark), (b, dark), (b_in, Color32::TRANSPARENT), (a_in, Color32::TRANSPARENT)] {
        sm.vertices.push(egui::epaint::Vertex { pos: q, uv: flat_uv, color: col });
    }
    sm.add_triangle(0, 1, 2);
    sm.add_triangle(0, 2, 3);
    p.add(Shape::mesh(sm));
    // 2) sombra que la punta doblada tira sobre la hoja
    let off = Vec2::new(dx * 5.0, -4.0) * k.sqrt();
    p.add(Shape::convex_polygon(vec![a + off * 0.3, c2 + off, b + off * 0.3], alpha(INK, 0.22 * k.sqrt()), Stroke::NONE));
    // 3) el dorso de la punta: más oscuro contra el doblez, más claro en la punta
    let shade = |col: Color32, l: f32| Color32::from_rgb((col.r() as f32 * l) as u8, (col.g() as f32 * l) as u8, (col.b() as f32 * l) as u8);
    let (near, far) = (0.78, 1.0);
    let mirror = |q: Pos2| {
        let u = uv(q);
        Pos2::new(1.0 - u.x, u.y)
    };
    if back.is_some() {
        tri(back, [a, b, c2], [mirror(a), mirror(b), mirror(c)], [shade(WHITE, near), shade(WHITE, near), shade(WHITE, far)]);
    } else {
        tri(None, [a, b, c2], [uv(a); 3], [shade(PAPER, near), shade(PAPER, near), shade(PAPER, far)]);
        // lo impreso del frente se trasluce un poquito (espejado, como al trasluz)
        if front.is_some() {
            let g = alpha(INK, 0.08);
            tri(front, [a, b, c2], [uv(a), uv(b), uv(c)], [g; 3]);
        }
    }
    p.add(Shape::line(vec![a, c2, b], Stroke::new(1.0, alpha(INK, 0.35))));
}
