//! El lector: solo la hoja. Se arrastra con el dedo (con inercia), se pellizca o se toca dos veces
//! para hacer zoom, y un toque muestra/oculta dos barras finitas. Al final, la tarjeta del combo.
use crate::i18n::{self, tf};
use super::*;
use crate::app::{App, Tex};
use crate::store;

const GAP: f32 = 4.0;
pub(super) const PULL: f32 = 200.0;

pub fn reader(app: &mut App, ui: &mut egui::Ui, r: Rect, t: f64) {
    let p = ui.painter_at(r);
    p.rect_filled(r, 0.0, Color32::from_gray(18));
    let Some((si, ch, rd_pages)) = app.reader.as_ref().map(|r| (r.series, r.chapter, r.pages.clone())) else {
        app.back();
        return;
    };
    let s = app.store.series[si].clone();
    let num = s.chapters.get(ch).map(|c| store::chapter_number(c, ch)).unwrap_or_default();

    let pages = match &rd_pages {
        None => {
            let dots = ".".repeat(((t * 3.0) as usize % 3) + 1);
            p.text(r.center(), Align2::CENTER_CENTER, tf!("trayendo las páginas{dots}", "getting the pages{dots}"), body(15.0), WHITE);
            p.text(r.center() + Vec2::new(0.0, 28.0), Align2::CENTER_CENTER, format!("{} · {} {num}", s.title, i18n::tr("CAP")), body(12.0), alpha(WHITE, 0.6));
            ui.ctx().request_repaint();
            bars(app, ui, r, 0, 0, false, t, true);
            sheets(app, ui, r, si, ch, 0);
            let chname = s.chapters.get(ch).map(|c| c.name.clone()).unwrap_or_default();
            title_card(app, ui, r, t, &num, &s.title, &chname);
            return;
        }
        Some(Err(e)) => {
            // en blanco: el fondo del lector es oscuro (antes no se leía)
            let g = p.layout(tf!("No se pudieron traer las páginas: {e}", "Couldn't get the pages: {e}"), body(14.0), WHITE, r.width() - 48.0);
            p.galley(Pos2::new(r.left() + 24.0, r.center().y - 30.0 - g.size().y.min(100.0)), g, WHITE);
            let b = Rect::from_center_size(r.center() + Vec2::new(0.0, 40.0), Vec2::new(170.0, 46.0));
            if skew_button(ui, b, i18n::tr("REINTENTAR"), ORANGE, INK, dela(14.0), Id::new("rd_retry")).clicked() {
                app.open_reader_again();
            }
            bars(app, ui, r, 0, 0, false, t, true);
            sheets(app, ui, r, si, ch, 0);
            return;
        }
        Some(Ok(v)) => v.clone(),
    };
    let n = pages.len();
    let w = r.width();
    let ppp = ui.ctx().pixels_per_point();
    let max_w = ((w * ppp * 1.4) as u32).clamp(600, 1600);
    if app.store.paged {
        super::paged::paged(app, ui, r, t, &pages, si, ch, &num, &s.title, max_w);
        return;
    }

    // ---------- alturas (en unidades sin zoom) ----------
    let heights: Vec<f32> = pages.iter().map(|pg| w * pg.ratio).collect();
    let mut tops = Vec::with_capacity(n);
    let mut y = 0.0;
    for h in &heights {
        tops.push(y);
        y += h + GAP;
    }
    let end_h = (r.height() * 0.86).max(520.0);
    let total = y + end_h;

    let dt = {
        let rd = app.reader.as_mut().unwrap();
        let dt = if rd.last_t > 0.0 { (t - rd.last_t).clamp(0.0, 0.1) as f32 } else { 0.016 };
        rd.last_t = t;
        // una página de arriba cambió de alto: se corrige para que lo que estás leyendo no se mueva
        if rd.ratios.len() == n {
            // (se mira dónde terminaba antes de cambiar: una tira larga al cargar crece muchísimo)
            let (mut fix, mut end) = (0.0, 0.0);
            for k in 0..n {
                end += rd.ratios[k] * w;
                if (rd.ratios[k] - pages[k].ratio).abs() > 0.001 && end <= rd.scroll + 1.0 {
                    fix += (pages[k].ratio - rd.ratios[k]) * w;
                }
                end += GAP;
            }
            rd.scroll += fix;
        }
        rd.ratios = pages.iter().map(|pg| pg.ratio).collect();
        if !rd.positioned {
            rd.scroll = if rd.at_end { (y - r.height()).max(0.0) } else { tops.get(rd.start_page).copied().unwrap_or(0.0) };
            rd.at_end = false;
            rd.positioned = true;
        }
        dt
    };

    // ---------- gestos ----------
    let resp = ui.interact(r, Id::new("rd_area"), egui::Sense::click_and_drag());
    let (zoom_delta, pinch_c, wheel, hover) = ui.input(|i| (i.zoom_delta(), i.multi_touch().map(|m| m.center_pos), i.smooth_scroll_delta, i.pointer.hover_pos()));
    // el dedo apoyó en la hoja (no en una barra ni en un botón)
    let mine = resp.is_pointer_button_down_on() || resp.hovered();
    let mut double_at: Option<Pos2> = None;
    {
        let rd = app.reader.as_mut().unwrap();
        let view_u = r.height() / rd.zoom;
        let max_scroll = (total - view_u).max(0.0);
        let end_scroll = (y - view_u + end_h.min(view_u)).max(0.0).min(max_scroll);
        // pellizco
        if (zoom_delta - 1.0).abs() > 0.0001 {
            let c = pinch_c.or(hover).unwrap_or(r.center());
            zoom_at(rd, r, c, (rd.zoom * zoom_delta).clamp(1.0, 4.0));
            rd.vel = 0.0;
            rd.zoom_to = None;
        }
        // doble toque: zoom ahí / volver a la hoja entera; un toque: barras (con zoom, un toque no hace nada)
        let tap = rd.taps.update(ui, mine);
        match tap {
            Tap::Double(c) => {
                let z = if rd.zoom > 1.05 { 1.0 } else { 2.2 };
                rd.zoom_to = Some((t, rd.zoom, z, c));
                rd.vel = 0.0;
                double_at = Some(c);
            }
            // un toque sobre la barra de abajo o sobre la lista de capítulos es de ellas, no de la hoja
            // (antes cerraba la lista apenas se abría)
            Tap::Single(c) if rd.zoom <= 1.05 && !super::reader::on_controls(rd, r, c) => {
                rd.bars = !rd.bars;
                rd.sheet = false;
            }
            _ => {}
        }
        // el zoom del doble toque crece de a poco alrededor del dedo
        if let Some((t0, z0, z1, c)) = rd.zoom_to {
            let k = ((t - t0) / 0.22) as f32;
            zoom_at(rd, r, c, z0 + (z1 - z0) * ease_out(k));
            if k >= 1.0 {
                rd.zoom_to = None;
            }
            ui.ctx().request_repaint();
        }
        // arrastre
        if resp.dragged() && zoom_delta == 1.0 {
            let d = resp.drag_delta();
            let du = -d.y / rd.zoom;
            rd.moved += d.length();
            if rd.scroll <= 0.5 && du < 0.0 && rd.zoom <= 1.05 && rd.over <= 0.0 {
                rd.under += -du * rd.zoom;
            } else if rd.under > 0.0 {
                rd.under = (rd.under - du * rd.zoom).max(0.0);
            } else if rd.scroll >= end_scroll - 0.5 && du > 0.0 && rd.finished && t - rd.finish_t > 0.8 {
                rd.over += du * rd.zoom;
            } else if rd.over > 0.0 {
                rd.over = (rd.over + du * rd.zoom).max(0.0);
            } else {
                rd.scroll += du;
            }
            rd.pan_x += d.x;
            rd.vel = if dt > 0.0 { rd.vel * 0.4 + 0.6 * du / dt.max(0.008) } else { rd.vel };
        } else if !resp.dragged() {
            if rd.vel.abs() > 1.0 {
                rd.scroll += rd.vel * dt;
                rd.vel *= (-3.2 * dt).exp();
                ui.ctx().request_repaint();
            } else {
                rd.vel = 0.0;
            }
            // el cartelito de "seguí tirando" se vacía de a poco al soltar
            if !resp.drag_stopped() {
                relax(rd, ui, dt);
            }
        }
        // rueda (vista previa en la compu)
        if wheel.y != 0.0 && zoom_delta == 1.0 {
            rd.scroll -= wheel.y / rd.zoom;
            rd.vel = 0.0;
        }
        let pan_min = (w - w * rd.zoom).min(0.0);
        rd.pan_x = rd.pan_x.clamp(pan_min, 0.0);
        rd.scroll = rd.scroll.clamp(0.0, end_scroll);
        if rd.scroll >= end_scroll - 0.5 {
            rd.vel = 0.0;
        }
    }
    // soltaste después de tirar más allá del final: al siguiente
    let over = app.reader.as_ref().map(|r| r.over).unwrap_or(0.0);
    let under = app.reader.as_ref().map(|r| r.under).unwrap_or(0.0);
    if resp.drag_stopped() {
        if over > PULL && ch + 1 < s.chapters.len() {
            app.open_reader(si, ch + 1);
            return;
        }
        if under > PULL && ch > 0 {
            app.open_reader_at_end(si, ch - 1);
            return;
        }
        ui.ctx().request_repaint();
    }

    // ---------- dibujar las páginas ----------
    let (scroll, zoom, pan_x) = {
        let rd = app.reader.as_ref().unwrap();
        (rd.scroll, rd.zoom, rd.pan_x)
    };
    let view_u = r.height() / zoom;
    let to_screen = |u: f32| r.top() + (u - scroll) * zoom;
    let mut cur = 0;
    for k in 0..n {
        if tops[k] <= scroll + view_u * 0.5 {
            cur = k;
        }
    }
    let p = ui.painter_at(r);
    for k in 0..n {
        let near = tops[k] + heights[k] >= scroll - view_u * 2.0 && tops[k] <= scroll + view_u * 3.0;
        let key = pages[k].key.clone();
        if !near {
            // lejos: fuera de la memoria
            // (las tiras largas pesan mucho: esas se sueltan apenas quedan lejos)
            if (k + 6 < cur || k > cur + 6 || app.strips.contains_key(&key)) && matches!(app.tex.get(&key), Some(Tex::Ready(_))) {
                app.drop_tex(&key);
            }
            continue;
        }
        let pr = Rect::from_min_size(Pos2::new(r.left() + pan_x, to_screen(tops[k])), Vec2::new(w * zoom, heights[k] * zoom));
        match app.texture(&key, &pages[k].url, max_w) {
            Some(tex) => {
                let f = app.fade(ui.ctx(), &key);
                if f < 1.0 {
                    p.rect_filled(pr, 0.0, Color32::from_gray(34));
                }
                let all = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
                p.image(tex.id(), pr, all, alpha(WHITE, f));
                // una tira larga: encima, los pedazos nítidos que ya están y se ven
                for (y0, y1, part) in app.strips.get(&key).into_iter().flatten() {
                    let sr = Rect::from_min_max(Pos2::new(pr.left(), pr.top() + pr.height() * y0), Pos2::new(pr.right(), pr.top() + pr.height() * y1));
                    if let Some(h) = part.as_ref().filter(|_| sr.intersects(r)) {
                        p.image(h.id(), sr, all, alpha(WHITE, f));
                    }
                }
            }
            None => {
                p.rect_filled(pr, 0.0, Color32::from_gray(34));
                let failed = matches!(app.tex.get(&key), Some(Tex::Failed));
                let c = Pos2::new(r.center().x, pr.center().y.clamp(r.top() + 40.0, r.bottom() - 40.0));
                p.text(c, Align2::CENTER_CENTER, format!("{}", k + 1), dela(40.0), alpha(WHITE, 0.25));
                p.text(c + Vec2::new(0.0, 34.0), Align2::CENTER_CENTER, if failed { i18n::tr("no cargó · tocá dos veces acá para reintentar") } else { i18n::tr("cargando…") }, body(12.0), alpha(WHITE, 0.5));
                if double_at.is_some_and(|c| failed && pr.contains(c)) {
                    app.drop_tex(&key);
                }
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
            }
        }
    }

    // ---------- progreso: página, estadísticas ----------
    {
        let rd = app.reader.as_mut().unwrap();
        if !rd.finished {
            if cur > rd.seen {
                let more = (cur - rd.seen) as u32;
                rd.seen = cur;
                app.store.day().pages += more;
            }
            let sr = &mut app.store.series[si];
            if sr.page != cur || sr.pages != n {
                sr.page = cur;
                sr.pages = n;
                app.dirty = true;
            }
        }
        app.store.day().secs += dt as f64;
    }

    // ---------- final del capítulo ----------
    let end_top = to_screen(y);
    if end_top < r.bottom() - 120.0 {
        app.finish_chapter(t);
    }
    if end_top < r.bottom() {
        end_card(app, ui, Rect::from_min_size(Pos2::new(r.left(), end_top), Vec2::new(w, end_h * zoom.min(1.0))), si, ch, &num, t);
        if app.reader.as_ref().is_none_or(|r| r.series != si || r.chapter != ch) {
            return;
        }
    }
    over_hint(&p, r, over, ch + 1 >= s.chapters.len());

    // ---------- barras ----------
    under_hint(app, &p, r, under, ch);
    let chname = s.chapters.get(ch).map(|c| c.name.clone()).unwrap_or_default();
    title_card(app, ui, r, t, &num, &s.title, &chname);
    let show = app.reader.as_ref().is_some_and(|r| r.bars);
    if let Some(pg) = bars(app, ui, r, cur, n, false, t, show) {
        if let Some(rd) = app.reader.as_mut() {
            rd.scroll = tops.get(pg).copied().unwrap_or(0.0);
            rd.vel = 0.0;
        }
    }
    sheets(app, ui, r, si, ch, cur);
}

/// La barra de abajo, que sube y baja (nunca aparece de golpe).
#[allow(clippy::too_many_arguments)]
pub(super) fn bars(app: &mut App, ui: &mut egui::Ui, r: Rect, cur: usize, n: usize, rtl: bool, t: f64, show: bool) -> Option<usize> {
    let k = slide(ui.ctx(), Id::new("rd_bars_k"), show);
    if k <= 0.0 {
        return None;
    }
    reader_bar(app, ui, r.translate(Vec2::new(0.0, 84.0 * (1.0 - k))), cur, n, rtl, t)
}

/// La lista de capítulos y las opciones: suben desde abajo y bajan al cerrarse.
pub(super) fn sheets(app: &mut App, ui: &mut egui::Ui, r: Rect, si: usize, ch: usize, cur: usize) {
    let Some((sheet, dir)) = app.reader.as_ref().map(|r| (r.sheet, r.dir_sheet)) else { return };
    let k = slide(ui.ctx(), Id::new("rd_sheet_k"), sheet);
    if k > 0.0 {
        chapters_sheet(app, ui, r, si, ch, k);
    } else {
        // la próxima vez se abre otra vez en el capítulo donde estás
        ui.ctx().data_mut(|d| d.remove::<bool>(Id::new("rd_sheet_pos")));
    }
    if app.reader.is_none() {
        return;
    }
    let k = slide(ui.ctx(), Id::new("rd_dir_k"), dir);
    if k > 0.0 {
        super::paged::direction_sheet(app, ui, r, cur, k);
    }
}

/// Lo que tiraste de más vuelve a cero de a poco.
pub(super) fn relax(rd: &mut crate::app::Reader, ui: &egui::Ui, dt: f32) {
    let k = (-dt * 13.0).exp();
    for v in [&mut rd.over, &mut rd.under] {
        if *v > 0.0 {
            *v = if *v < 2.0 { 0.0 } else { *v * k };
            ui.ctx().request_repaint();
        }
    }
}

fn zoom_at(rd: &mut crate::app::Reader, r: Rect, c: Pos2, z: f32) {
    let uy = rd.scroll + (c.y - r.top()) / rd.zoom;
    let ux = (c.x - r.left() - rd.pan_x) / rd.zoom;
    rd.zoom = z;
    rd.scroll = uy - (c.y - r.top()) / z;
    rd.pan_x = c.x - r.left() - ux * z;
}

/// La barra del lector (G2): flotando abajo, con volver, el avance del capítulo, la página y la
/// ruedita de opciones. Devuelve la página elegida si se tocó o arrastró la barrita.
pub(super) fn reader_bar(app: &mut App, ui: &mut egui::Ui, r: Rect, cur: usize, n: usize, rtl: bool, t: f64) -> Option<usize> {
    // sin fondo: los botones y la barrita flotan sobre la página (no tapan el manga)
    let bar = Rect::from_min_max(Pos2::new(r.left() + 12.0, r.bottom() - 62.0), Pos2::new(r.right() - 12.0, r.bottom() - 14.0));
    let p = ui.painter_at(r);
    // volver (el toque que abrió el capítulo no cuenta)
    let bb = Rect::from_min_size(Pos2::new(bar.left() + 8.0, bar.top() + 6.0), Vec2::new(40.0, 36.0));
    let opened = app.reader.as_ref().map(|r| r.opened).unwrap_or(0.0);
    if icon_button(ui, bb, "back", WHITE, Id::new("rd_back")).clicked() && t - opened > 0.4 {
        app.back();
        return None;
    }
    // ajustes y capítulos, cada uno con su botón
    let gb = Rect::from_min_size(Pos2::new(bar.right() - 48.0, bar.top() + 6.0), Vec2::new(40.0, 36.0));
    if icon_button(ui, gb, "gear", WHITE, Id::new("rd_opts")).clicked() {
        if let Some(rd) = app.reader.as_mut() {
            rd.dir_sheet = !rd.dir_sheet;
            rd.sheet = false;
        }
    }
    let cb = Rect::from_min_size(Pos2::new(gb.left() - 50.0, bar.top() + 6.0), Vec2::new(40.0, 36.0));
    if icon_button(ui, cb, "caps", WHITE, Id::new("rd_caps")).clicked() {
        if let Some(rd) = app.reader.as_mut() {
            rd.sheet = !rd.sheet;
            rd.dir_sheet = false;
        }
    }
    // el número con borde: se lee sobre páginas blancas y negras
    let lab = if n == 0 { "…".to_string() } else { format!("{}/{}", (cur + 1).min(n), n) };
    let lw = p.layout_no_wrap(lab.clone(), dela(13.0), WHITE).size().x;
    let lx = cb.left() - 12.0 - lw;
    outlined(&p, Pos2::new(lx, bar.center().y), Align2::LEFT_CENTER, &lab, dela(13.0), WHITE, INK, 2.0);
    let track = Rect::from_min_max(Pos2::new(bb.right() + 16.0, bar.center().y - 5.0), Pos2::new(lx - 14.0, bar.center().y + 5.0));
    if track.width() < 20.0 {
        return None;
    }
    skew_box(&p, track, 4.0, WHITE, Stroke::new(2.0, INK));
    let k = if n > 1 { cur.min(n - 1) as f32 / (n - 1) as f32 } else if n == 1 { 1.0 } else { 0.0 };
    if k > 0.0 {
        let fill = if rtl { Rect::from_min_max(Pos2::new(track.right() - track.width() * k, track.top()), track.max) } else { Rect::from_min_size(track.min, Vec2::new(track.width() * k, track.height())) };
        skew_box(&p, fill, 4.0, ORANGE, Stroke::new(2.0, INK));
    }
    if n == 0 {
        return None;
    }
    let resp = ui.interact(track.expand2(Vec2::new(8.0, 18.0)), Id::new("rd_slider"), egui::Sense::click_and_drag());
    if let (true, Some(pos)) = (resp.dragged() || resp.clicked(), resp.interact_pointer_pos()) {
        let mut f = ((pos.x - track.left()) / track.width()).clamp(0.0, 1.0);
        if rtl {
            f = 1.0 - f;
        }
        return Some((f * (n.max(1) - 1) as f32).round() as usize);
    }
    None
}

/// ¿El toque cayó sobre la barra de abajo o sobre una hoja abierta (capítulos, opciones)?
pub(super) fn on_controls(rd: &crate::app::Reader, r: Rect, c: Pos2) -> bool {
    (rd.bars && c.y > r.bottom() - 80.0) || (rd.sheet && c.y > r.top() + r.height() * 0.46 - 10.0) || rd.dir_sheet
}

/// Pasa de vertical a páginas o al revés, quedando en la misma hoja.
pub(super) fn switch_mode(app: &mut App, cur: usize) {
    let paged = app.store.paged;
    app.store.paged = !paged;
    app.dirty = true;
    let ask = !paged && !app.store.dir_asked;
    if let Some(rd) = app.reader.as_mut() {
        if paged {
            rd.start_page = rd.page;
            rd.positioned = false;
        } else {
            rd.page = cur;
            rd.half = 0;
            rd.flip = None;
        }
        rd.zoom = 1.0;
        rd.pan_x = 0.0;
        rd.pan_y = 0.0;
        rd.vel = 0.0;
        rd.dir_sheet = ask;
    }
}

/// El cartel al abrir un capítulo (como en la compu): una franja negra entra de un lado, una naranja
/// y una blanca del otro, y el número cae grande. Se va solo; tocar la pantalla lo saltea.
pub(super) fn title_card(app: &mut App, ui: &mut egui::Ui, r: Rect, t: f64, num: &str, series: &str, chname: &str) {
    let opened = app.reader.as_ref().map(|r| r.opened).unwrap_or(0.0);
    let ca = (t - opened) as f32;
    if !(0.0..2.2).contains(&ca) {
        return;
    }
    if ui.input(|i| i.pointer.any_pressed()) && ca > 0.25 {
        if let Some(rd) = app.reader.as_mut() {
            rd.opened -= 10.0;
        }
        return;
    }
    ui.ctx().request_repaint();
    let fade = if ca > 1.8 { 1.0 - (ca - 1.8) / 0.4 } else { 1.0 };
    let p = ui.painter_at(r);
    let k1 = ease_out(ca / 0.35);
    let k2 = ease_out((ca - 0.08) / 0.35);
    let y0 = r.top() + r.height() * 0.28;
    let w = r.width() + 240.0;
    let s = r.width() / 420.0;
    let b1 = Rect::from_min_size(Pos2::new(r.left() - 120.0 - (1.0 - k1) * w, y0), Vec2::new(w, 150.0 * s.max(0.8)));
    skew_box(&p, b1, 50.0, alpha(INK, fade), Stroke::NONE);
    let b2 = Rect::from_min_size(Pos2::new(r.left() - 120.0 + (1.0 - k2) * w, b1.bottom()), Vec2::new(w, 22.0));
    skew_box(&p, b2, 10.0, alpha(ORANGE, fade), Stroke::NONE);
    let b3 = Rect::from_min_size(Pos2::new(r.left() - 120.0 + (1.0 - k2) * w, b2.bottom()), Vec2::new(w, 70.0));
    skew_box(&p, b3, 30.0, alpha(WHITE, fade), Stroke::NONE);
    let sc = 1.0 + 1.4 * (1.0 - ease_out_back(((ca - 0.3) / 0.5).max(0.0)));
    let ta = ((ca - 0.3) / 0.12).clamp(0.0, 1.0) * fade;
    if ta > 0.0 {
        let x = r.left() + 40.0;
        clip_text(&p, Pos2::new(x, y0 + 16.0), Align2::LEFT_TOP, &series.to_uppercase(), body(13.0), alpha(ORANGE, ta), r.width() - 70.0);
        p.text(Pos2::new(x, y0 + 34.0), Align2::LEFT_TOP, format!("{} {num}", i18n::tr("CAP")), dela((66.0 * s.max(0.85)) * sc), alpha(WHITE, ta));
    }
    let ta2 = ((ca - 0.5) / 0.12).clamp(0.0, 1.0) * fade;
    if ta2 > 0.0 && !chname.trim().is_empty() && chname.trim() != num {
        clip_text(&p, Pos2::new(r.left() + 56.0, b3.center().y), Align2::LEFT_CENTER, &format!("「{}」", chname.trim()), dela(18.0), alpha(INK, ta2), r.width() - 90.0);
    }
}

/// Pasar al siguiente tirando más allá del final: el cartelito de abajo que se llena o se vacía
/// según para dónde vaya el dedo.
pub(super) fn over_hint(p: &egui::Painter, r: Rect, over: f32, last: bool) {
    if over <= 4.0 {
        return;
    }
    let k = (over / PULL).min(1.0);
    let br = Rect::from_min_size(Pos2::new(r.left() + 30.0, r.bottom() - 110.0), Vec2::new(r.width() - 60.0, 34.0));
    skew_box(p, br, 8.0, INK, Stroke::new(2.0, WHITE));
    skew_box(p, Rect::from_min_size(br.min, Vec2::new(br.width() * k, br.height())), 8.0, ORANGE, Stroke::NONE);
    let lab = if last { i18n::tr("es el último capítulo") } else if k >= 1.0 { i18n::tr("soltá: siguiente capítulo") } else { i18n::tr("seguí tirando…") };
    p.text(br.center(), Align2::CENTER_CENTER, lab, dela(13.0), WHITE);
}

/// Volver al capítulo anterior tirando hacia abajo desde la primera página (vertical) o hacia atrás
/// desde la primera hoja (páginas): el cartelito de arriba que se va llenando.
pub(super) fn under_hint(app: &App, p: &egui::Painter, r: Rect, under: f32, ch: usize) {
    if under <= 4.0 {
        return;
    }
    let k = (under / PULL).min(1.0);
    let br = Rect::from_min_size(Pos2::new(r.left() + 30.0, r.top() + 52.0), Vec2::new(r.width() - 60.0, 34.0));
    skew_box(p, br, 8.0, INK, Stroke::new(2.0, WHITE));
    skew_box(p, Rect::from_min_size(br.min, Vec2::new(br.width() * k, br.height())), 8.0, ORANGE, Stroke::NONE);
    let lab = if ch == 0 { i18n::tr("es el primer capítulo") } else if k >= 1.0 { i18n::tr("soltá: capítulo anterior") } else { i18n::tr("seguí tirando…") };
    p.text(br.center(), Align2::CENTER_CENTER, lab, dela(13.0), WHITE);
    let _ = app;
}

fn chapters_sheet(app: &mut App, ui: &mut egui::Ui, r: Rect, si: usize, ch: usize, k: f32) {
    // más baja y translúcida: atrás se sigue viendo el manga
    let sh = Rect::from_min_max(Pos2::new(r.left(), r.top() + r.height() * 0.46), Pos2::new(r.right(), r.bottom() - 70.0));
    let p = ui.painter_at(sh);
    let place = sh;
    let sh = sh.translate(Vec2::new(0.0, sh.height() * (1.0 - k)));
    p.rect_filled(sh, 0.0, alpha(INK, 0.72));
    p.line_segment([sh.left_top(), sh.right_top()], Stroke::new(4.0, ORANGE));
    section(&p, sh.min + Vec2::new(16.0, 14.0), i18n::tr("CAPÍTULOS"), false);
    let chapters = app.store.series[si].chapters.clone();
    let done = app.store.series[si].done;
    let list = Rect::from_min_max(sh.min + Vec2::new(0.0, 54.0), sh.max);
    let mut pick = None;
    ui.scope_builder(egui::UiBuilder::new().max_rect(list), |ui| {
        ui.set_clip_rect(place);
        let row_h = 48.0;
        let mut sa = egui::ScrollArea::vertical().id_salt("rd_sheet").auto_shrink([false, false]);
        if ui.ctx().data(|d| d.get_temp::<bool>(Id::new("rd_sheet_pos"))).is_none() {
            let row = chapters.len().saturating_sub(1 + ch);
            sa = sa.vertical_scroll_offset((row as f32 * row_h - 60.0).max(0.0));
            ui.ctx().data_mut(|d| d.insert_temp(Id::new("rd_sheet_pos"), true));
        }
        sa.show(ui, |ui| {
            let (area, _) = ui.allocate_exact_size(Vec2::new(list.width(), chapters.len() as f32 * row_h + 10.0), egui::Sense::hover());
            let clip = ui.clip_rect();
            let p = ui.painter();
            for (row, k) in (0..chapters.len()).rev().enumerate() {
                let rr = Rect::from_min_size(Pos2::new(area.left() + 16.0, area.top() + row as f32 * row_h), Vec2::new(area.width() - 32.0, row_h - 8.0));
                if !clip.intersects(rr) {
                    continue;
                }
                let on = k == ch;
                let resp = ui.interact(rr, Id::new(("rd_sh", k)), egui::Sense::click());
                let rr = rr.translate(Vec2::splat(2.5 * sink(ui, &resp)));
                skew_box(p, rr, 7.0, if on { ORANGE } else if k < done { Color32::from_gray(232) } else { WHITE }, Stroke::new(2.0, INK));
                let c = &chapters[k];
                p.text(Pos2::new(rr.left() + 16.0, rr.center().y), Align2::LEFT_CENTER, format!("{} {}", i18n::tr("CAP"), store::chapter_number(c, k)), dela(14.0), INK);
                let mut name = c.name.clone();
                if name.chars().count() > 28 {
                    name = name.chars().take(27).collect::<String>() + "…";
                }
                p.text(Pos2::new(rr.left() + 100.0, rr.center().y), Align2::LEFT_CENTER, name, body(12.0), INK);
                if resp.clicked() {
                    pick = Some(k);
                }
            }
        });
    });
    if let Some(k) = pick {
        if k != ch {
            app.open_reader(si, k);
        } else if let Some(rd) = app.reader.as_mut() {
            rd.sheet = false;
        }
    }
}

/// Tarjeta del final del capítulo: el combo, lo de hoy y el siguiente.
pub(super) fn end_card(app: &mut App, ui: &mut egui::Ui, r: Rect, si: usize, ch: usize, num: &str, t: f64) {
    let p = ui.painter_at(r);
    p.rect_filled(r, 0.0, BG);
    stripes(&p, r);
    let finish_t = app.reader.as_ref().map(|r| r.finish_t).unwrap_or(t);
    let age = if finish_t > 0.0 { (t - finish_t) as f32 } else { 0.0 };
    if age < 1.2 {
        ui.ctx().request_repaint();
    }
    // el combo entra estampado: el número cae grande, la tarjeta se sacude y salen líneas como un golpe
    // crítico. En 3, 5, 10 (y cada 10) pega más fuerte.
    let combo = app.store.combo.max(1);
    let big = matches!(combo, 3 | 5) || combo % 10 == 0;
    const HIT: f32 = 0.30;
    let ak = (age / HIT).clamp(0.0, 1.0);
    let since = age - HIT;
    let shake = if (0.0..0.3).contains(&since) {
        let amp = if big { 9.0 } else { 5.0 } * (1.0 - since / 0.3);
        Vec2::new((age * 95.0).sin() * amp, (age * 71.0).cos() * amp * 0.6)
    } else {
        Vec2::ZERO
    };
    let x0 = r.left() + 22.0 + shake.x;
    let mut y = r.top() + 30.0 + shake.y;
    // FIN DEL CAP
    let band = Rect::from_min_size(Pos2::new(r.left() - 10.0, y), Vec2::new(r.width() * 0.78, 54.0));
    skew_box(&p, band.translate(Vec2::new(0.0, 6.0)), 14.0, ORANGE, Stroke::NONE);
    skew_box(&p, band, 14.0, INK, Stroke::NONE);
    p.text(Pos2::new(x0 + 4.0, band.center().y), Align2::LEFT_CENTER, tf!("FIN DEL CAP {num}", "END OF CH {num}"), dela(22.0), WHITE);
    y = band.bottom() + 30.0;
    // ×N COMBO
    let slam = 1.0 + 1.5 * (1.0 - ak) * (1.0 - ak);
    let size = 76.0 * slam;
    let num_pos = Pos2::new(x0, y + 38.0 * (1.0 - slam));
    let cr = outlined(&p, num_pos, Align2::LEFT_TOP, &format!("×{combo}"), sfx(size), alpha(ORANGE, ak.sqrt()), alpha(INK, ak.sqrt()), 3.0);
    if (0.0..0.55).contains(&since) {
        let k = since / 0.55;
        let n = if big { 22 } else { 14 };
        let c = cr.center();
        let (r0, r1) = (cr.height() * (0.45 + 0.6 * k), cr.height() * (0.75 + 0.9 * k));
        for i in 0..n {
            let a = i as f32 * std::f32::consts::TAU / n as f32 + 0.2;
            let d = Vec2::new(a.cos(), a.sin());
            p.line_segment([c + d * r0, c + d * r1], Stroke::new(if big { 5.0 } else { 4.0 } * (1.0 - k), ORANGE));
        }
    }
    // lo de al lado se acomoda al tamaño final del número (no se corre mientras cae)
    let fs = p.layout_no_wrap(format!("×{combo}"), sfx(76.0), INK).size();
    let cr = Rect::from_min_size(Pos2::new(x0, y), fs);
    let lk = ((since + 0.05) / 0.25).clamp(0.0, 1.0);
    p.text(Pos2::new(cr.right() + 12.0, cr.center().y - 6.0), Align2::LEFT_CENTER, "COMBO", dela(22.0), alpha(INK, lk));
    let sub = if combo > 1 { i18n::tr("capítulos seguidos sin cortar") } else { i18n::tr("terminá otro en 20 minutos para sumar") };
    p.text(Pos2::new(cr.right() + 12.0, cr.center().y + 18.0), Align2::LEFT_CENTER, sub, body(11.0), alpha(INK, lk));
    y = cr.bottom() + 26.0;
    // hoy
    let day = app.store.stats.get(&store::today()).cloned().unwrap_or_default();
    let streak = app.store.streak();
    let cells = [(day.chapters.to_string(), i18n::tr("CAPS HOY")), (day.pages.to_string(), i18n::tr("PÁGINAS")), (format!("{}'", (day.secs / 60.0) as u32), i18n::tr("MINUTOS")), (streak.to_string(), i18n::tr("RACHA (DÍAS)"))];
    let cw = (r.width() - 44.0 - 3.0 * 8.0) / 4.0;
    for (k, (v, lab)) in cells.iter().enumerate() {
        let c = Rect::from_min_size(Pos2::new(x0 + k as f32 * (cw + 8.0), y), Vec2::new(cw, 70.0));
        skew_box(&p, c, 6.0, WHITE, Stroke::new(2.5, INK));
        p.text(Pos2::new(c.center().x, c.top() + 26.0), Align2::CENTER_CENTER, v, dela(22.0), INK);
        p.text(Pos2::new(c.center().x, c.bottom() - 14.0), Align2::CENTER_CENTER, *lab, body(10.0), INK);
    }
    y += 96.0;
    // siguiente
    let s = &app.store.series[si];
    let has_next = ch + 1 < s.chapters.len();
    let b = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(r.width() - 44.0, 58.0));
    if has_next {
        let next_num = store::chapter_number(&s.chapters[ch + 1], ch + 1);
        if skew_button(ui, b, &tf!("SIGUIENTE · CAP {next_num} ▶", "NEXT · CH {next_num} ▶"), ORANGE, INK, dela(17.0), Id::new("rd_next")).clicked() {
            app.open_reader(si, ch + 1);
            return;
        }
        let hint = if app.store.paged { i18n::tr("o seguí pasando la hoja") } else { i18n::tr("o seguí tirando para arriba") };
        p.text(Pos2::new(r.center().x, b.bottom() + 20.0), Align2::CENTER_TOP, hint, body(11.0), alpha(INK, 0.7));
    } else {
        skew_box(&p, b, 12.0, INK, Stroke::NONE);
        p.text(b.center(), Align2::CENTER_CENTER, i18n::tr("ESTÁS AL DÍA ✓"), dela(17.0), WHITE);
        let b2 = Rect::from_min_size(Pos2::new(x0, b.bottom() + 14.0), Vec2::new(r.width() - 44.0, 46.0));
        if skew_button(ui, b2, i18n::tr("VOLVER A LA BIBLIOTECA"), WHITE, INK, dela(13.0), Id::new("rd_home")).clicked() {
            app.go_tab(Screen::Home);
        }
    }
}
