//! Ficha de un manga: portada, título, datos, sinopsis, capítulos y AGREGAR / SEGUIR.
use crate::i18n::{self, tf};
use super::*;
use crate::app::App;
use crate::store;

pub fn ficha(app: &mut App, ui: &mut egui::Ui, r: Rect, url: &str, t: f64) {
    let item = app.web.get(url).cloned().unwrap_or(crate::sources::Item { title: String::new(), url: url.to_string(), cover: String::new() });
    let si = app.store.find(url);
    let title = si.map(|i| app.store.series[i].title.clone()).unwrap_or_else(|| crate::sources::clean_title(&item.title, url));
    let cover_url = si.map(|i| app.store.series[i].cover.clone()).filter(|c| !c.is_empty()).unwrap_or(item.cover.clone());
    let chapters: Option<Result<Vec<crate::sources::ChapterRef>, String>> = match si {
        Some(i) if !app.store.series[i].chapters.is_empty() => Some(Ok(app.store.series[i].chapters.clone())),
        _ => app.web_chapters.get(url).cloned().flatten(),
    };
    let det = app.details.get(url).cloned().flatten();
    let w = r.width();

    // cabecera fija: volver
    let mut open: Option<usize> = None;
    let mut toggle_add = false;
    let mut more = app.ficha_more;
    ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
        egui::ScrollArea::vertical().id_salt(("ficha", url)).auto_shrink([false, false]).show(ui, |ui| {
            let n_ch = chapters.as_ref().and_then(|c| c.as_ref().ok()).map(|v| v.len()).unwrap_or(0);
            // alto estimado: se ajusta abajo con lo que realmente ocupó
            let hid = Id::new(("ficha_h", url, more, n_ch));
            let est = ui.data(|d| d.get_temp::<f32>(hid)).unwrap_or(820.0 + if more { 600.0 } else { 120.0 } + n_ch as f32 * 58.0 + 60.0);
            let (area, _) = ui.allocate_exact_size(Vec2::new(w, est), egui::Sense::hover());
            let p = ui.painter().clone();
            // portada de fondo (rebanada) y la portada al frente
            let top_h = 300.0;
            let lift = w * 0.0875;
            let pts = [area.min, Pos2::new(area.right(), area.top()), Pos2::new(area.right(), area.top() + top_h - lift), Pos2::new(area.left(), area.top() + top_h)];
            p.add(Shape::convex_polygon(pts.to_vec(), INK, Stroke::NONE));
            if let Some(tex) = app.cover(&cover_url) {
                image_quad(&p, tex.id(), tex.size_vec2(), pts, Rect::from_min_size(area.min, Vec2::new(w, top_h)), alpha(WHITE, 0.35));
            }
            p.line_segment([pts[3], pts[2]], Stroke::new(5.0, INK));
            let cr = Rect::from_min_size(Pos2::new(area.left() + 28.0, area.top() + 92.0), Vec2::new(150.0, 212.0));
            // (mientras la portada que tocaste viene volando, acá no se dibuja otra)
            if app.ficha_from.is_none() {
                cover(app, ui, cr, &cover_url, None, Id::new("ficha_cover"));
            }
            // estado y capítulos al costado
            let p = ui.painter().clone();
            // los datos que llegan aparecen de a poco, y lo de abajo se corre suave (no salta)
            let det_k = ui.ctx().animate_bool_with_time(Id::new(("f_det", url)), det.is_some(), 0.28);
            let moved = Id::new(("f_y", url));
            let shown_to = area.top() + ui.data(|d| d.get_temp::<f32>(moved.with("last"))).unwrap_or(f32::MAX);
            let plain = p.clone();
            let mut p = p;
            p.multiply_opacity(det_k);
            let mut y = area.top() + 110.0;
            if let Some(Ok(d)) = &det {
                if !d.status.is_empty() {
                    let g = p.layout_no_wrap(d.status.to_uppercase(), dela(12.0), INK);
                    let sr = Rect::from_min_size(Pos2::new(cr.right() + 22.0, y), g.size() + Vec2::new(18.0, 10.0));
                    skew_box(&p, sr, 6.0, ORANGE, Stroke::new(2.0, INK));
                    p.galley(sr.min + Vec2::new(9.0, 5.0), g, INK);
                    y += 40.0;
                }
            }
            let p = plain;
            if n_ch > 0 {
                filled_num(&p, Pos2::new(cr.right() + 22.0, y), Align2::LEFT_TOP, &n_ch.to_string(), 46.0, si.map(|i| app.store.series[i].done as f32 / n_ch as f32).unwrap_or(0.0), true);
                p.text(Pos2::new(cr.right() + 24.0, y + 56.0), Align2::LEFT_TOP, i18n::tr("CAPÍTULOS"), body(11.0), WHITE);
            }
            // franja del título
            let mut y = cr.bottom() + 26.0;
            let g = p.layout(title.clone(), dela(24.0), WHITE, w - 56.0);
            let band = Rect::from_min_size(Pos2::new(area.left() - 10.0, y), Vec2::new(w + 20.0, g.size().y + 22.0));
            skew_box(&p, band.translate(Vec2::new(0.0, 6.0)), 0.0, ORANGE, Stroke::NONE);
            p.rect_filled(band, 0.0, INK);
            p.galley(Pos2::new(area.left() + 22.0, y + 11.0), g, WHITE);
            y = band.bottom() + 20.0;
            // datos
            let mut p = p.with_clip_rect(ui.clip_rect().intersect(Rect::everything_above(shown_to)));
            if det.is_some() {
                p.multiply_opacity(det_k);
            }
            if let Some(Ok(d)) = &det {
                let mut meta = vec![];
                if !d.kind.is_empty() {
                    meta.push(d.kind.clone());
                }
                if let Some(yr) = d.year {
                    meta.push(yr.to_string());
                }
                if let Some(sc) = d.score {
                    meta.push(format!("★ {sc}%"));
                }
                if !meta.is_empty() {
                    p.text(Pos2::new(area.left() + 22.0, y), Align2::LEFT_TOP, meta.join(" · "), body(13.0), INK);
                    y += 24.0;
                }
                // géneros
                let mut x = area.left() + 22.0;
                for gname in d.genres.iter().take(8) {
                    let g = p.layout_no_wrap(gname.clone(), body(11.0), INK);
                    let gw = g.size().x + 18.0;
                    if x + gw > area.right() - 16.0 {
                        x = area.left() + 22.0;
                        y += 30.0;
                    }
                    let gr = Rect::from_min_size(Pos2::new(x, y), Vec2::new(gw, 24.0));
                    skew_box(&p, gr, 5.0, WHITE, Stroke::new(2.0, INK));
                    p.galley(Pos2::new(x + 9.0, gr.center().y - g.size().y / 2.0), g, INK);
                    x += gw + 8.0;
                }
                if !d.genres.is_empty() {
                    y += 38.0;
                }
            }
            // sinopsis: arriba, debajo de la portada y el título
            match &det {
                Some(Ok(d)) if !d.synopsis.trim().is_empty() => {
                    section(&p, Pos2::new(area.left() + 16.0, y), i18n::tr("SINOPSIS"), true);
                    y += 40.0;
                    let (h, cut) = paragraph(&p, Pos2::new(area.left() + 22.0, y), d.synopsis.trim(), 14.0, w - 44.0, if more { 4000.0 } else { 110.0 });
                    y += h + 6.0;
                    if cut || more {
                        let mr = Rect::from_min_size(Pos2::new(area.left() + 22.0, y), Vec2::new(110.0, 30.0));
                        if ui.interact(mr, Id::new("f_more"), egui::Sense::click()).clicked() {
                            more = !more;
                        }
                        p.text(mr.left_center(), Align2::LEFT_CENTER, if more { i18n::tr("− menos") } else { i18n::tr("+ leer todo") }, dela(12.0), Color32::from_rgb(0xb3, 0x3a, 0x0a));
                        y += 36.0;
                    }
                }
                None => {
                    p.text(Pos2::new(area.left() + 22.0, y), Align2::LEFT_TOP, i18n::tr("trayendo la ficha…"), body(13.0), INK);
                    y += 30.0;
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
                }
                _ => {}
            }
            y += 6.0;
            y = area.top() + glide(ui.ctx(), moved, y - area.top(), 15.0);
            ui.data_mut(|d| d.insert_temp(moved.with("last"), y - area.top()));
            // botones
            let bw = (w - 44.0 - 12.0) / 2.0;
            let b1 = Rect::from_min_size(Pos2::new(area.left() + 22.0, y), Vec2::new(bw, 50.0));
            let b2 = Rect::from_min_size(Pos2::new(b1.right() + 12.0, y), Vec2::new(bw, 50.0));
            let (go_lab, go_ch) = match si {
                Some(i) => {
                    let s = &app.store.series[i];
                    let ch = s.chapter.min(s.chapters.len().saturating_sub(1));
                    let num = s.chapters.get(ch).map(|c| store::chapter_number(c, ch)).unwrap_or_default();
                    (if s.done == 0 && s.page == 0 { i18n::tr("▶ EMPEZAR").to_string() } else { tf!("▶ SEGUIR CAP {num}", "▶ CONTINUE CH {num}") }, ch)
                }
                None => (i18n::tr("▶ LEER").to_string(), 0),
            };
            if skew_button(ui, b1, &go_lab, ORANGE, INK, dela(14.0), Id::new("f_go")).clicked() && n_ch > 0 {
                open = Some(go_ch);
            }
            let (lab2, fill2) = if si.is_some() { (i18n::tr("✓ EN TU LISTA"), INK) } else { (i18n::tr("+ AGREGAR"), WHITE) };
            if skew_button(ui, b2, lab2, fill2, if si.is_some() { WHITE } else { INK }, dela(13.0), Id::new("f_add")).clicked() {
                toggle_add = true;
            }
            y = b1.bottom() + 24.0;
            // estado en AniList (como en la compu): estado, nota y progreso
            if let Some(i) = si {
                let p = ui.painter().clone();
                section(&p, Pos2::new(area.left() + 16.0, y), i18n::tr("ESTADO EN ANILIST"), false);
                y += 40.0;
                if app.store.anilist_token.is_empty() {
                    let (h, _) = paragraph(&p, Pos2::new(area.left() + 22.0, y), i18n::tr("Conectá AniList en Ajustes para marcar el estado, la nota y el progreso."), 13.0, w - 44.0, 60.0);
                    y += h + 18.0;
                } else {
                    let cur = app.store.ani_of(i).cloned().unwrap_or_default();
                    let bw = (w - 44.0 - 10.0) / 2.0;
                    let mut set: Option<(Option<String>, Option<i64>, Option<i64>)> = None;
                    for (k, (name, code, col)) in crate::store::ESTADOS.iter().enumerate() {
                        let name = crate::i18n::tr(name);
                        let on = cur.status == *code;
                        let br = Rect::from_min_size(Pos2::new(area.left() + 22.0 + (k % 2) as f32 * (bw + 10.0), y + (k / 2) as f32 * 42.0), Vec2::new(bw, 34.0));
                        let label = if on { format!("✓ {name}") } else { name.to_string() };
                        if skew_button(ui, br, &label, if on { Color32::from_rgb(col[0], col[1], col[2]) } else { WHITE }, INK, dela(12.0), Id::new(("f_st", k))).clicked() && !on {
                            set = Some((Some(code.to_string()), None, None));
                        }
                    }
                    y += 3.0 * 42.0 + 10.0;
                    // nota: 10 cuadraditos
                    let p = ui.painter().clone();
                    let lr = p.text(Pos2::new(area.left() + 22.0, y + 12.0), Align2::LEFT_CENTER, i18n::tr("TU NOTA"), dela(13.0), INK);
                    // los cuadraditos arrancan después del texto (en inglés es más largo)
                    let sx = (lr.right() + 12.0).max(area.left() + 112.0);
                    let sw = ((area.left() + w - 72.0 - sx) / 10.0).min(24.0);
                    for k in 0..10 {
                        let br = Rect::from_min_size(Pos2::new(sx + k as f32 * sw, y), Vec2::new(sw - 4.0, 24.0));
                        let resp = ui.interact(br.expand(2.0), Id::new(("f_sc", k)), egui::Sense::click());
                        let fill = glide_color(ui.ctx(), Id::new(("f_sc_c", k)), if (k as i64) < cur.score { Color32::from_rgb(0xff, 0xe6, 0x00) } else { WHITE });
                        skew_box(&p, br, 4.0, fill, Stroke::new(2.0, INK));
                        if resp.clicked() {
                            set = Some((None, None, Some(k as i64 + 1)));
                        }
                    }
                    p.text(Pos2::new(area.right() - 22.0, y + 12.0), Align2::RIGHT_CENTER, format!("{}/10", cur.score), dela(14.0), INK);
                    y += 40.0;
                    // progreso
                    p.text(Pos2::new(area.left() + 22.0, y + 20.0), Align2::LEFT_CENTER, i18n::tr("PROGRESO"), dela(13.0), INK);
                    let mb = Rect::from_min_size(Pos2::new(area.left() + 130.0, y), Vec2::splat(40.0));
                    let pb = Rect::from_min_size(Pos2::new(area.right() - 62.0, y), Vec2::splat(40.0));
                    if skew_button(ui, mb, "−", WHITE, INK, dela(18.0), Id::new("f_pm")).clicked() && cur.progress > 0 {
                        set = Some((None, Some(cur.progress - 1), None));
                    }
                    p.text(Pos2::new((mb.right() + pb.left()) / 2.0, y + 20.0), Align2::CENTER_CENTER, format!("{} / {}", cur.progress, n_ch), dela(17.0), INK);
                    if skew_button(ui, pb, "+", WHITE, INK, dela(18.0), Id::new("f_pp")).clicked() {
                        set = Some((None, Some(cur.progress + 1), None));
                    }
                    y += 58.0;
                    if let Some((st, pr, sc)) = set {
                        app.ani_set(i, st.as_deref(), pr, sc);
                    }
                }
            }
            // capítulos
            let p = ui.painter().clone();
            y += 10.0;
            section(&p, Pos2::new(area.left() + 16.0, y), i18n::tr("CAPÍTULOS"), false);
            y += 42.0;
            let mut y_end = y + 60.0;
            match &chapters {
                None => {
                    let dots = ".".repeat(((t * 3.0) as usize % 3) + 1);
                    p.text(Pos2::new(area.left() + 22.0, y), Align2::LEFT_TOP, tf!("trayendo capítulos{dots}", "getting chapters{dots}"), body(13.0), INK);
                    ui.ctx().request_repaint();
                }
                Some(Err(e)) => {
                    paragraph(&p, Pos2::new(area.left() + 22.0, y), &tf!("No se pudieron traer: {e}", "Couldn't get them: {e}"), 13.0, w - 44.0, 80.0);
                }
                Some(Ok(v)) => {
                    y_end = y + v.len() as f32 * 58.0;
                    let (done, cur) = si.map(|i| (app.store.series[i].done, app.store.series[i].chapter)).unwrap_or((0, usize::MAX));
                    let clip = ui.clip_rect();
                    // del más nuevo al más viejo
                    for (row, k) in (0..v.len()).rev().enumerate() {
                        let rr = Rect::from_min_size(Pos2::new(area.left() + 16.0, y + row as f32 * 58.0), Vec2::new(w - 32.0, 50.0));
                        if !clip.intersects(rr) {
                            continue;
                        }
                        let c = &v[k];
                        let resp = ui.interact(rr, Id::new(("f_ch", k)), egui::Sense::click());
                        let rr = rr.translate(Vec2::splat(2.5 * sink(ui, &resp)));
                        let read = k < done;
                        let is_cur = k == cur;
                        let fill = if is_cur { ORANGE } else if read { Color32::from_gray(232) } else { WHITE };
                        skew_box(&p, rr, 8.0, fill, Stroke::new(if is_cur { 3.0 } else { 2.0 }, INK));
                        let num = store::chapter_number(c, k);
                        p.text(Pos2::new(rr.left() + 18.0, rr.center().y), Align2::LEFT_CENTER, format!("{} {num}", i18n::tr("CAP")), dela(15.0), INK);
                        let mut sub = c.name.clone();
                        if sub.chars().count() > 26 {
                            sub = sub.chars().take(25).collect::<String>() + "…";
                        }
                        p.text(Pos2::new(rr.left() + 108.0, rr.center().y - 7.0), Align2::LEFT_CENTER, sub, body(12.0), INK);
                        let saved = crate::offline::is_saved(&c.url);
                        let sub2 = if is_cur { i18n::tr("acá quedaste") } else if read { i18n::tr("leído") } else if saved { i18n::tr("guardado · sin internet") } else { c.date.as_str() };
                        p.text(Pos2::new(rr.left() + 108.0, rr.center().y + 10.0), Align2::LEFT_CENTER, sub2, body(11.0), alpha(INK, 0.7));
                        if saved && !read {
                            p.text(Pos2::new(rr.right() - 22.0, rr.center().y), Align2::RIGHT_CENTER, "↓", dela(16.0), Color32::from_rgb(0xb3, 0x3a, 0x0a));
                        }
                        if read {
                            icon(&p, Pos2::new(rr.right() - 26.0, rr.center().y), "check", 18.0);
                        }
                        if resp.clicked() {
                            open = Some(k);
                        }
                    }
                }
            }
            // lo que de verdad ocupó (con margen abajo para la barra del sistema): si el estimado quedó
            // corto no se podía bajar hasta el último capítulo
            let real = y_end + 80.0 - area.top();
            if real > area.height() {
                ui.allocate_space(Vec2::new(w, real - area.height()));
            }
            ui.data_mut(|d| d.insert_temp(hid, real));
        });
    });
    app.ficha_more = more;
    // volver, siempre arriba
    let bb = Rect::from_min_size(r.min + Vec2::new(16.0, 30.0), Vec2::splat(44.0));
    if icon_button(ui, bb, "back", WHITE, Id::new("f_back")).clicked() {
        app.back();
        return;
    }
    if toggle_add {
        if si.is_some() {
            app.remove_series(url);
            app.toast(i18n::tr("Quitado de tu lista"), t);
        } else {
            app.add_series(url);
            app.toast(i18n::tr("Agregado a tu lista ✓"), t);
        }
    }
    if let Some(k) = open {
        let i = app.add_series(url);
        if !app.store.series[i].chapters.is_empty() {
            app.open_reader(i, k);
        }
    }
}
