//! Lector en modo páginas: una hoja por pantalla. Se pasa deslizando de costado (como manga, de
//! derecha a izquierda, o como cómic), con la hoja dándose vuelta si la animación está en HOJA.
//! Pellizco y doble toque para el zoom; con zoom, el dedo mueve la hoja.
use crate::i18n;
use super::*;
use crate::app::{App, Flip, Page, Tex};

/// Rectángulo de una hoja entera centrada en `r`.
fn fit(r: Rect, ratio: f32) -> Rect {
    let h = r.height().min(r.width() * ratio);
    Rect::from_center_size(r.center(), Vec2::new(h / ratio, h))
}

/// Duración de la vuelta completa según la animación.
fn dur(anim: u8) -> f32 {
    if anim == 2 {
        0.62
    } else {
        0.32
    }
}

#[allow(clippy::too_many_arguments)]
pub fn paged(app: &mut App, ui: &mut egui::Ui, r: Rect, t: f64, pages: &[Page], si: usize, ch: usize, num: &str, title: &str, max_w: u32) {
    let n = pages.len();
    let (rtl, anim) = (app.store.rtl, app.store.page_anim);
    let p = ui.painter_at(r);
    p.rect_filled(r, 0.0, Color32::from_gray(18));

    // ---------- texturas: la de ahora y las vecinas ----------
    let cur_page = app.reader.as_ref().map(|r| r.page).unwrap_or(0).min(n);
    for k in cur_page.saturating_sub(2)..(cur_page + 3).min(n) {
        app.texture(&pages[k].key, &pages[k].url, max_w);
    }
    for (k, pg) in pages.iter().enumerate() {
        if (k + 5 < cur_page || k > cur_page + 5) && matches!(app.tex.get(&pg.key), Some(Tex::Ready(_))) {
            app.drop_tex(&pg.key);
        }
    }
    let tex_of = |app: &App, k: usize| -> Option<egui::TextureId> {
        match pages.get(k).and_then(|pg| app.tex.get(&pg.key)) {
            Some(Tex::Ready(h)) => Some(h.id()),
            _ => None,
        }
    };
    let ratio_of = |k: usize| pages.get(k).map(|pg| pg.ratio).unwrap_or(1.42);

    // ---------- gestos ----------
    let resp = ui.interact(r, Id::new("pg_area"), egui::Sense::click_and_drag());
    let (zoom_delta, pinch_c, hover, vel) = ui.input(|i| (i.zoom_delta(), i.multi_touch().map(|m| m.center_pos), i.pointer.hover_pos(), i.pointer.velocity()));
    // el dedo apoyó en la hoja (no en una barra ni en un botón)
    let mine = resp.is_pointer_button_down_on() || resp.hovered();
    let mut double = false;
    let mut go_next_chapter = false;
    let mut go_prev_chapter = false;
    let step = ui.input(|i| i.stable_dt.min(0.05));
    {
        let rd = app.reader.as_mut().unwrap();
        if rd.at_end {
            // volviste deslizando desde el siguiente: arranca en la última hoja
            rd.page = n.saturating_sub(1);
            rd.seen = rd.page;
            rd.at_end = false;
        }
        rd.page = rd.page.min(n);
        // pellizco y doble toque
        if (zoom_delta - 1.0).abs() > 0.0001 {
            let c = pinch_c.or(hover).unwrap_or(r.center());
            let z = (rd.zoom * zoom_delta).clamp(1.0, 4.0);
            zoom_page(rd, r, c, z);
            rd.zoom_to = None;
            rd.pan_v = Vec2::ZERO;
        }
        // doble toque: zoom ahí / volver a la hoja entera; un toque: barras (con zoom, un toque no hace nada)
        let tap = rd.taps.update(ui, mine);
        match tap {
            Tap::Double(c) if rd.flip.is_none() => {
                rd.zoom_to = Some((t, rd.zoom, if rd.zoom > 1.05 { 1.0 } else { 2.2 }, c));
                rd.pan_v = Vec2::ZERO;
                double = true;
            }
            Tap::Single(c) if rd.zoom <= 1.05 && rd.flip.is_none() && !super::reader::on_controls(rd, r, c) => {
                rd.bars = !rd.bars;
                rd.sheet = false;
            }
            _ => {}
        }
        // el zoom del doble toque crece de a poco alrededor del dedo
        if let Some((t0, z0, z1, c)) = rd.zoom_to {
            let k = ((t - t0) / 0.22) as f32;
            zoom_page(rd, r, c, z0 + (z1 - z0) * ease_out(k));
            if k >= 1.0 {
                rd.zoom_to = None;
            }
            ui.ctx().request_repaint();
        }
        let zoomed = rd.zoom > 1.02;
        // con zoom, la hoja sigue un poco con el envión al soltarla
        if resp.is_pointer_button_down_on() || !zoomed {
            rd.pan_v = Vec2::ZERO;
        } else if rd.pan_v.length() > 12.0 {
            rd.pan_x += rd.pan_v.x * step;
            rd.pan_y += rd.pan_v.y * step;
            rd.pan_v *= (-4.5 * step).exp();
            ui.ctx().request_repaint();
        }
        if !resp.dragged() && !resp.drag_stopped() {
            super::reader::relax(rd, ui, step);
        }
        if resp.drag_started() {
            rd.drag_dx = 0.0;
        }
        if resp.dragged() && zoom_delta == 1.0 {
            let d = resp.drag_delta();
            if zoomed {
                rd.pan_x += d.x;
                rd.pan_y += d.y;
            } else if rd.flip.as_ref().is_none_or(|f| f.settle.is_none()) {
                rd.drag_dx += d.x;
                // para qué lado: como manga, arrastrar hacia la derecha es avanzar
                let fwd = if rtl { rd.drag_dx > 0.0 } else { rd.drag_dx < 0.0 };
                let to = if fwd { Some(rd.page + 1) } else { rd.page.checked_sub(1) };
                match to {
                    Some(to) if rd.drag_dx.abs() > 6.0 && to <= n => {
                        if rd.page == n && to > n {
                            // no pasa
                        } else {
                            let a = (rd.drag_dx.abs() / (r.width() * 0.8)).clamp(0.0, 1.0);
                            let from = rd.page;
                            if rd.flip.as_ref().is_some_and(|f| f.to != to) {
                                rd.flip = None;
                            }
                            rd.flip = Some(Flip { from, to, a, settle: None });
                            rd.over = 0.0;
                            rd.under = 0.0;
                        }
                    }
                    _ => {
                        // la barrita sigue al dedo: para un lado se llena, para el otro se vacía
                        // en la tarjeta del final, seguir avanzando abre el capítulo siguiente
                        rd.over = if fwd && rd.page == n { (rd.drag_dx.abs() - 6.0).max(0.0) * 0.9 } else { 0.0 };
                        // en la primera hoja, seguir para atrás vuelve al capítulo anterior (desde el final)
                        rd.under = if !fwd && rd.page == 0 { (rd.drag_dx.abs() - 6.0).max(0.0) * 0.9 } else { 0.0 };
                        rd.flip = None;
                    }
                }
            }
        }
        if resp.drag_stopped() {
            if rd.over >= super::reader::PULL {
                go_next_chapter = true;
            }
            if rd.under >= super::reader::PULL {
                go_prev_chapter = true;
            }
            if zoomed {
                rd.pan_v = vel;
            }
            ui.ctx().request_repaint();
            if let Some(f) = rd.flip.as_mut() {
                let toward = if rtl { vel.x } else { -vel.x };
                let fwd = f.to > f.from;
                let fling = if fwd { toward > 600.0 } else { toward < -600.0 };
                let done = f.a > 0.28 || fling;
                if anim == 0 {
                    if done {
                        rd.page = f.to;
                    }
                    rd.flip = None;
                } else {
                    f.settle = Some((t, f.a, if done { 1.0 } else { 0.0 }));
                }
            }
            rd.drag_dx = 0.0;
        }
        // la hoja terminando sola
        let mut finished = None;
        if let Some(f) = rd.flip.as_mut() {
            if let Some((st, a0, a1)) = f.settle {
                let d = dur(anim) * (a1 - a0).abs().max(0.25);
                let k = (((t - st) as f32) / d).clamp(0.0, 1.0);
                let e = 1.0 - (1.0 - k).powi(3);
                f.a = a0 + (a1 - a0) * e;
                if k >= 1.0 {
                    finished = Some(if a1 > 0.5 { f.to } else { f.from });
                }
            }
            ui.ctx().request_repaint();
        }
        if let Some(pg) = finished {
            rd.page = pg;
            rd.flip = None;
        }
        // el zoom no deja que la hoja se vaya de la pantalla, pero arriba y abajo deja un margen
        // para correr el borde de la hoja hacia el centro y leer cómodo los globitos de las puntas
        let base = fit(r, ratio_of(rd.page));
        let mx = ((base.width() * rd.zoom - r.width()) / 2.0).max(0.0);
        let my = if rd.zoom > 1.01 { ((base.height() * rd.zoom - r.height()) / 2.0).max(0.0) + r.height() * 0.18 * ((rd.zoom - 1.0) / 0.4).min(1.0) } else { 0.0 };
        rd.pan_x = rd.pan_x.clamp(-mx, mx);
        rd.pan_y = rd.pan_y.clamp(-my, my);
        if !zoomed && rd.flip.is_none() {
            rd.pan_x = 0.0;
            rd.pan_y = 0.0;
        }
    }
    if go_prev_chapter && ch > 0 {
        app.open_reader_at_end(si, ch - 1);
        return;
    }
    if go_next_chapter && ch + 1 < app.store.series[si].chapters.len() {
        app.open_reader(si, ch + 1);
        if let Some(rd) = app.reader.as_mut() {
            rd.page = 0;
        }
        return;
    }

    // ---------- dibujar ----------
    let (page, zoom, pan, flip) = {
        let rd = app.reader.as_ref().unwrap();
        (rd.page, rd.zoom, Vec2::new(rd.pan_x, rd.pan_y), rd.flip.as_ref().map(|f| (f.from, f.to, f.a)))
    };
    // una hoja (o la tarjeta del final) en su lugar
    let draw_flat = |app: &mut App, ui: &mut egui::Ui, k: usize, off: Vec2, zoom: f32| -> Rect {
        if k >= n {
            end_card(app, ui, r.translate(off), si, ch, num, t);
            return r.translate(off);
        }
        let base = fit(r, ratio_of(k));
        let pr = Rect::from_center_size(base.center() + off, base.size() * zoom);
        let p = ui.painter_at(r);
        match tex_of(app, k) {
            Some(id) => {
                let f = app.fade(ui.ctx(), &pages[k].key);
                if f < 1.0 {
                    p.rect_filled(pr, 0.0, Color32::from_gray(34));
                }
                let all = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
                p.image(id, pr, all, alpha(WHITE, f));
                // una tira larga con zoom: los pedazos nítidos
                if zoom > 1.02 {
                    for (y0, y1, part) in app.strips.get(&pages[k].key).into_iter().flatten() {
                        if let Some(h) = part {
                            p.image(h.id(), Rect::from_min_max(Pos2::new(pr.left(), pr.top() + pr.height() * y0), Pos2::new(pr.right(), pr.top() + pr.height() * y1)), all, alpha(WHITE, f));
                        }
                    }
                }
            }
            None => {
                p.rect_filled(pr, 0.0, Color32::from_gray(34));
                let failed = matches!(app.tex.get(&pages[k].key), Some(Tex::Failed));
                p.text(pr.center(), Align2::CENTER_CENTER, format!("{}", k + 1), dela(40.0), alpha(WHITE, 0.25));
                p.text(pr.center() + Vec2::new(0.0, 34.0), Align2::CENTER_CENTER, if failed { i18n::tr("no cargó · tocá dos veces para reintentar") } else { i18n::tr("cargando…") }, body(12.0), alpha(WHITE, 0.5));
                if failed && double {
                    app.drop_tex(&pages[k].key);
                }
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
            }
        }
        pr
    };
    match flip {
        Some((from, to, a)) if a > 0.0 && anim == 2 => {
            let fwd = to > from;
            // abajo queda lo que se destapa; arriba, la hoja que se da vuelta
            // la hoja que gira es la página que dejás, con su dibujo de los dos lados; abajo, la nueva.
            // Pasado el lomo no desaparece: se sigue doblando y se mete por atrás de la nueva.
            let (under, leaf, la) = if fwd { (to, from, a) } else { (from, to, 1.0 - a) };
            let (behind, ang, back_k) = single_flip(la);
            // la cámara queda quieta: la hoja nueva no se mueve y la que gira se dobla sobre el lomo
            // (el borde de la pantalla); lo que pasa del lomo sale de cuadro, como en un libro de verdad
            let k = 0.0;
            let sc = 1.0;
            let base = fit(r, ratio_of(if leaf < n { leaf } else { under }));
            let lw = base.width() * sc;
            let spine0 = if rtl { base.right() } else { base.left() };
            let spine_t = if rtl { r.right() - lw - 8.0 } else { r.left() + lw + 8.0 };
            let spine = spine0 + (spine_t - spine0) * k;
            // el centro de una hoja apoyada con ese lomo
            let center_for = |w: f32, sp: f32| Pos2::new(if rtl { sp - w / 2.0 } else { sp + w / 2.0 }, r.center().y);
            // la de abajo queda en su lugar de siempre: si las hojas tienen otro tamaño, correrla para
            // alinearla al lomo la hacía saltar al terminar (se veía raro al volver)
            let _ = center_for;
            let uoff = Vec2::ZERO;
            // cuánto se corre la hoja hacia atrás de la nueva (hacia el lado de la página)
            let shift = back_k * lw * 0.95 * if rtl { -1.0 } else { 1.0 };
            let leaf_rect = base.translate(Vec2::new(shift, 0.0));
            let draw_leaf = |app: &mut App, ui: &mut egui::Ui| {
                if leaf < n {
                    page_leaf(&ui.painter_at(r), tex_of(app, leaf), tex_of(app, leaf), leaf_rect, spine + shift, ang);
                }
            };
            if behind {
                draw_leaf(app, ui);
                draw_flat(app, ui, under, uoff, if under < n { sc } else { 1.0 });
            } else {
                draw_flat(app, ui, under, uoff, if under < n { sc } else { 1.0 });
                draw_leaf(app, ui);
            }
        }
        Some((from, to, a)) if a > 0.0 && anim == 3 && from < n && to < n => {
            // TOMO: la hoja entera gira como una carta; del otro lado está a la que vas. Siguiente para un
            // lado, anterior para el otro. Sigue al dedo.
            let sign = if (to > from) == rtl { 1.0 } else { -1.0 };
            let ang = sign * std::f32::consts::PI * a;
            let (fr, br) = (fit(r, ratio_of(from)), fit(r, ratio_of(to)));
            tome_flip(&ui.painter_at(r), fr, br, &[(tex_of(app, from), 0.0, 1.0)], &[(tex_of(app, to), 0.0, 1.0)], ang);
        }
        Some((from, to, a)) if a > 0.0 && (anim == 1 || anim == 3) => {
            let fwd = to > from;
            // como manga, avanzar corre todo hacia la derecha
            let s = if rtl == fwd { 1.0 } else { -1.0 };
            let off = a * r.width() * s;
            draw_flat(app, ui, from, Vec2::new(off, 0.0), 1.0);
            draw_flat(app, ui, to, Vec2::new(off - s * r.width(), 0.0), 1.0);
        }
        _ => {
            draw_flat(app, ui, page, pan, zoom);
        }
    }

    // la tarjeta del final puede cerrar el lector ("volver a la biblioteca") o abrir el siguiente
    if app.reader.as_ref().is_none_or(|r| r.series != si || r.chapter != ch) {
        return;
    }

    // ---------- progreso ----------
    let cur = page.min(n.saturating_sub(1));
    if page >= n {
        app.finish_chapter(t);
    }
    {
        let rd = app.reader.as_mut().unwrap();
        if !rd.finished && cur > rd.seen {
            let more = (cur - rd.seen) as u32;
            rd.seen = cur;
            app.store.day().pages += more;
        }
        let dt = if rd.last_t > 0.0 { (t - rd.last_t).clamp(0.0, 0.1) } else { 0.016 };
        rd.last_t = t;
        app.store.day().secs += dt;
        let finished = app.reader.as_ref().is_some_and(|r| r.finished);
        let sr = &mut app.store.series[si];
        if !finished && (sr.page != cur || sr.pages != n) {
            sr.page = cur;
            sr.pages = n;
            app.dirty = true;
        }
    }

    // ---------- barras ----------
    let (under, over) = app.reader.as_ref().map(|r| (r.under, r.over)).unwrap_or_default();
    under_hint(app, &ui.painter_at(r), r, under, ch);
    over_hint(&ui.painter_at(r), r, over, ch + 1 >= app.store.series[si].chapters.len());
    let chname = app.store.series[si].chapters.get(ch).map(|c| c.name.clone()).unwrap_or_default();
    title_card(app, ui, r, t, num, title, &chname);
    let show = page >= n || app.reader.as_ref().is_some_and(|r| r.bars);
    if let Some(pg) = bars(app, ui, r, cur.min(n.saturating_sub(1)), n, app.store.rtl, t, show) {
        if let Some(rd) = app.reader.as_mut() {
            rd.page = pg;
            rd.flip = None;
        }
    }
    sheets(app, ui, r, si, ch, cur);
}

/// Zoom de la hoja hasta `z` sin que se mueva lo que está en `c`.
fn zoom_page(rd: &mut crate::app::Reader, r: Rect, c: Pos2, z: f32) {
    let k = z / rd.zoom;
    let d = c - r.center();
    rd.pan_x = (rd.pan_x - d.x) * k + d.x;
    rd.pan_y = (rd.pan_y - d.y) * k + d.y;
    rd.zoom = z;
}

pub fn direction_sheet(app: &mut App, ui: &mut egui::Ui, r: Rect, cur: usize, k: f32) {
    // las opciones del lector (la ruedita): una tarjeta abajo, se sigue viendo la hoja
    let paged = app.store.paged;
    let h = if paged { 334.0 } else { 168.0 };
    let shown = glide(ui.ctx(), Id::new("dir_h"), h, 16.0) * k;
    let sh = Rect::from_min_size(Pos2::new(r.left(), r.bottom() - shown), Vec2::new(r.width(), h.max(shown)));
    let p = ui.painter_at(r);
    p.rect_filled(r, 0.0, alpha(INK, 0.35 * k));
    // tocar afuera cierra (con lo que esté elegido)
    let outside = ui.interact(r, Id::new("dir_block"), egui::Sense::click_and_drag());
    p.rect_filled(sh, 0.0, BG);
    p.line_segment([sh.left_top(), sh.right_top()], Stroke::new(4.0, ORANGE));
    let inner = ui.interact(sh, Id::new("dir_inner"), egui::Sense::click_and_drag());
    let x0 = sh.left() + 18.0;
    let cw = sh.width() - 36.0;
    let half = (cw - 12.0) / 2.0;
    let mut changed = false;
    let mut y = sh.top() + 18.0;

    p.text(Pos2::new(x0, y), Align2::LEFT_TOP, i18n::tr("MODO"), dela(13.0), INK);
    p.text(Pos2::new(sh.right() - 18.0, y), Align2::RIGHT_TOP, i18n::tr("también en Ajustes"), body(11.0), alpha(INK, 0.55));
    for (k, (val, lab)) in [(false, crate::i18n::tr("VERTICAL")), (true, crate::i18n::tr("PÁGINAS"))].into_iter().enumerate() {
        let b = Rect::from_min_size(Pos2::new(x0 + k as f32 * (half + 12.0), y + 24.0), Vec2::new(half, 44.0));
        let on = paged == val;
        if skew_button(ui, b, lab, if on { ORANGE } else { WHITE }, INK, dela(14.0), Id::new(("opt_mode", k))).clicked() && !on {
            switch_mode(app, cur);
            changed = true;
        }
    }
    y += 84.0;
    if paged {
        p.text(Pos2::new(x0, y), Align2::LEFT_TOP, i18n::tr("SENTIDO"), dela(13.0), INK);
        for (k, (val, lab)) in [(true, crate::i18n::tr("← MANGA")), (false, crate::i18n::tr("CÓMIC →"))].into_iter().enumerate() {
            let b = Rect::from_min_size(Pos2::new(x0 + k as f32 * (half + 12.0), y + 24.0), Vec2::new(half, 44.0));
            let on = app.store.rtl == val;
            if skew_button(ui, b, lab, if on { ORANGE } else { WHITE }, INK, dela(14.0), Id::new(("dir_opt", k))).clicked() {
                app.store.rtl = val;
                changed = true;
            }
        }
        y += 84.0;
        p.text(Pos2::new(x0, y), Align2::LEFT_TOP, i18n::tr("AL PASAR DE HOJA"), dela(13.0), INK);
        let quarter = (cw - 24.0) / 4.0;
        // mismo orden que en Ajustes
        for (k, a) in [0usize, 1, 2, 3].into_iter().enumerate() {
            let b = Rect::from_min_size(Pos2::new(x0 + k as f32 * (quarter + 8.0), y + 24.0), Vec2::new(quarter, 42.0));
            let on = app.store.page_anim as usize == a;
            if skew_button(ui, b, crate::i18n::tr(crate::theme::ANIM_NAMES[a]), if on { ORANGE } else { WHITE }, INK, dela(10.0), Id::new(("dir_anim", k))).clicked() {
                app.store.page_anim = a as u8;
                changed = true;
            }
        }
        y += 82.0;
    }
    // los capítulos tienen su propio botón en la barra
    let done = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(cw, 44.0));
    let open_caps = false;
    let close = skew_button(ui, done, i18n::tr("LISTO"), INK, WHITE, dela(14.0), Id::new("dir_done")).clicked() || (outside.clicked() && !inner.hovered());
    if changed || close {
        app.store.dir_asked = true;
        app.dirty = true;
    }
    if close || open_caps {
        if let Some(rd) = app.reader.as_mut() {
            rd.dir_sheet = false;
            rd.sheet = open_caps;
        }
    }
}

/// Lo que se usa del lector vertical.
use super::reader::{bars, end_card, over_hint, sheets, switch_mode, title_card, under_hint};
