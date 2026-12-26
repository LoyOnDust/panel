//! Ajustes (fuentes, idioma, repositorios, AniList) y Primeros pasos.
use crate::i18n::{self, tf};
use super::*;
use crate::app::App;
use crate::jobs::Job;
use crate::sources;

const BURNT: Color32 = Color32::from_rgb(0xb3, 0x3a, 0x0a);

/// Cartel con título y borde, que crece hacia abajo; devuelve el alto usado.
fn card(p: &egui::Painter, r: Rect, n: Option<&str>, title: &str) {
    skew_box(p, r.translate(Vec2::splat(5.0)), 0.0, INK, Stroke::NONE);
    p.rect_filled(r, 0.0, WHITE);
    p.rect_stroke(r, 0.0, Stroke::new(3.0, INK), egui::StrokeKind::Inside);
    let mut x = r.left() + 16.0;
    if let Some(n) = n {
        filled_num(p, Pos2::new(x, r.top() + 8.0), Align2::LEFT_TOP, n, 34.0, 1.0, false);
        x += 44.0;
    }
    p.text(Pos2::new(x, r.top() + 16.0), Align2::LEFT_TOP, title, dela(16.0), INK);
}

fn chip_w(s: &str) -> f32 {
    s.chars().count() as f32 * 8.0 + 26.0
}

/// Cuántos renglones ocupan los chips en ese ancho.
fn chip_rows(items: &[String], x0: f32, right: f32) -> usize {
    let (mut x, mut rows) = (x0, 1);
    for s in items {
        let w = chip_w(s);
        if x + w > right && x > x0 {
            x = x0;
            rows += 1;
        }
        x += w + 8.0;
    }
    rows
}

/// Una fila de chips; devuelve el que se tocó.
fn chips(ui: &mut egui::Ui, x0: f32, y: &mut f32, right: f32, items: &[String], on: usize, id: &str) -> Option<usize> {
    let mut x = x0;
    let mut hit = None;
    for (k, s) in items.iter().enumerate() {
        let w = chip_w(s);
        if x + w > right && x > x0 {
            x = x0;
            *y += 40.0;
        }
        let sel = k == on;
        if skew_button(ui, Rect::from_min_size(Pos2::new(x, *y), Vec2::new(w, 32.0)), s, if sel { ORANGE } else { WHITE }, INK, body(12.0), Id::new((id, k))).clicked() && !sel {
            hit = Some(k);
        }
        x += w + 8.0;
    }
    *y += 40.0;
    hit
}

/// Las categorías de Ajustes (el número es `app.cfg_sec`).
const SEC_LECTURA: u8 = 1;
const SEC_OFFLINE: u8 = 2;
const SEC_ARCHIVOS: u8 = 3;
const SEC_FUENTES: u8 = 4;
const SEC_ANILIST: u8 = 5;
pub const SEC_DISPOSITIVO: u8 = 6;

/// "1 fuente" / "3 fuentes" (en el idioma elegido).
fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", i18n::tr(if n == 1 { one } else { many }))
}

/// Rótulo chiquito de un grupo de opciones.
fn label(p: &egui::Painter, x: f32, y: f32, txt: &str) {
    p.text(Pos2::new(x, y + 8.0), Align2::LEFT_CENTER, txt, dela(11.0), BURNT);
}

/// Una categoría del resumen: título, cómo está ahora y una flecha. Devuelve si se tocó.
fn cat_card(ui: &mut egui::Ui, p: &egui::Painter, r: Rect, ic: &str, title: &str, summary: &str, hot: bool, id: &str) -> bool {
    let resp = ui.interact(r, Id::new(("cfg_cat", id)), egui::Sense::click());
    let push = 3.5 * sink(ui, &resp);
    let rr = r.translate(Vec2::splat(push));
    skew_box(p, r.translate(Vec2::splat(5.0)), 6.0, INK, Stroke::NONE);
    skew_box(p, rr, 6.0, if hot { ORANGE } else { WHITE }, Stroke::new(3.0, INK));
    // ícono en un cuadrito negro
    let ib = Rect::from_center_size(Pos2::new(rr.left() + 36.0, rr.center().y), Vec2::splat(42.0));
    skew_box(p, ib, 5.0, INK, Stroke::NONE);
    icon_light(p, ib.center(), ic);
    let tx = rr.left() + 70.0;
    let tw = rr.right() - 44.0 - tx;
    clip_text(p, Pos2::new(tx, rr.top() + 14.0), Align2::LEFT_TOP, title, dela(15.0), INK, tw);
    let g = p.layout(summary.to_string(), body(12.0), alpha(INK, 0.8), tw);
    p.with_clip_rect(Rect::from_min_size(Pos2::new(tx, rr.top() + 38.0), Vec2::new(tw + 2.0, rr.height() - 44.0))).galley(Pos2::new(tx, rr.top() + 38.0), g, INK);
    p.text(Pos2::new(rr.right() - 22.0, rr.center().y), Align2::CENTER_CENTER, "›", dela(26.0), INK);
    resp.clicked()
}

/// Íconos en blanco sobre el cuadrito negro (los de `icon` son negros).
fn icon_light(p: &egui::Painter, c: Pos2, name: &str) {
    let st = Stroke::new(2.4, WHITE);
    let pt = |x: f32, y: f32| c + Vec2::new(x, y);
    match name {
        "read" => {
            // libro abierto
            p.line_segment([pt(0.0, -7.0), pt(0.0, 9.0)], st);
            p.add(Shape::line(vec![pt(0.0, -7.0), pt(-11.0, -9.0), pt(-11.0, 7.0), pt(0.0, 9.0), pt(11.0, 7.0), pt(11.0, -9.0), pt(0.0, -7.0)], st));
        }
        "down" => {
            p.line_segment([pt(0.0, -10.0), pt(0.0, 5.0)], st);
            p.add(Shape::line(vec![pt(-6.0, -1.0), pt(0.0, 5.0), pt(6.0, -1.0)], st));
            p.line_segment([pt(-10.0, 10.0), pt(10.0, 10.0)], st);
        }
        "folder" => {
            p.add(Shape::closed_line(vec![pt(-11.0, -7.0), pt(-3.0, -7.0), pt(0.0, -4.0), pt(11.0, -4.0), pt(11.0, 9.0), pt(-11.0, 9.0)], st));
        }
        "plug" => {
            // tres casitas apiladas (fuentes)
            for k in 0..3 {
                let y = -8.0 + k as f32 * 7.0;
                p.add(Shape::closed_line(vec![pt(-10.0, y), pt(10.0, y), pt(10.0, y + 4.5), pt(-10.0, y + 4.5)], st));
            }
        }
        "sync" => {
            // compu y teléfono
            p.add(Shape::closed_line(vec![pt(-12.0, -8.0), pt(5.0, -8.0), pt(5.0, 3.0), pt(-12.0, 3.0)], st));
            p.line_segment([pt(-8.0, 7.0), pt(1.0, 7.0)], st);
            p.add(Shape::closed_line(vec![pt(6.0, -2.0), pt(12.0, -2.0), pt(12.0, 10.0), pt(6.0, 10.0)], st));
        }
        "ani" => {
            // una A
            p.add(Shape::line(vec![pt(-9.0, 10.0), pt(0.0, -10.0), pt(9.0, 10.0)], st));
            p.line_segment([pt(-5.0, 3.0), pt(5.0, 3.0)], st);
        }
        _ => {
            p.text(c, Align2::CENTER_CENTER, "?", dela(18.0), WHITE);
        }
    }
}

/// Barra de título de una categoría, con la flecha para volver al resumen.
fn sec_header(app: &mut App, ui: &mut egui::Ui, p: &egui::Painter, area: Rect, title: &str) -> f32 {
    let w = area.width();
    let band = Rect::from_min_size(Pos2::new(area.left() - 10.0, area.top() + 34.0), Vec2::new(w * 0.86, 54.0));
    skew_box(p, band.translate(Vec2::new(0.0, 7.0)), 14.0, ORANGE, Stroke::NONE);
    skew_box(p, band, 14.0, INK, Stroke::NONE);
    clip_text(p, Pos2::new(area.left() + 76.0, band.center().y), Align2::LEFT_CENTER, title, dela(22.0), WHITE, band.right() - area.left() - 100.0);
    let bb = Rect::from_min_size(Pos2::new(area.left() + 14.0, band.top() + 6.0), Vec2::splat(42.0));
    if icon_button(ui, bb, "back", WHITE, Id::new("cfg_back")).clicked() {
        app.cfg_sec = 0;
    }
    band.bottom() + 30.0
}

pub fn settings(app: &mut App, ui: &mut egui::Ui, r: Rect, t: f64) {
    let w = r.width();
    let sec = app.cfg_sec;
    ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
        egui::ScrollArea::vertical().id_salt(("settings", sec)).auto_shrink([false, false]).show(ui, |ui| {
            // el alto se mide dibujando: así no importa cuántos repositorios o fuentes haya
            let hid = Id::new(("cfg_h", sec));
            let est = ui.ctx().data(|d| d.get_temp::<f32>(hid)).unwrap_or(r.height().max(900.0));
            let (area, _) = ui.allocate_exact_size(Vec2::new(w, est), egui::Sense::hover());
            let p = ui.painter().clone();
            let x0 = area.left() + 18.0;
            let cw = w - 36.0;
            let y = match sec {
                SEC_LECTURA => sec_lectura(app, ui, &p, area, x0, cw),
                SEC_OFFLINE => sec_offline(app, ui, &p, area, x0, cw, t),
                SEC_ARCHIVOS => sec_archivos(app, ui, &p, area, x0, cw),
                SEC_FUENTES => sec_fuentes(app, ui, &p, area, x0, cw, t),
                SEC_ANILIST => sec_anilist(app, ui, &p, area, x0, cw, t),
                SEC_DISPOSITIVO => sec_dispositivo(app, ui, &p, area, x0, cw, t),
                _ => sec_resumen(app, ui, &p, area, x0, cw, t),
            };
            let used = (y - area.top() + 40.0).max(r.height());
            if (used - est).abs() > 1.0 {
                ui.ctx().data_mut(|d| d.insert_temp(hid, used));
                ui.ctx().request_repaint();
            }
        });
    });
}

/// El resumen: cada categoría con cómo está ahora.
fn sec_resumen(app: &mut App, ui: &mut egui::Ui, p: &egui::Painter, area: Rect, x0: f32, cw: f32, t: f64) -> f32 {
    let w = area.width();
    let band = Rect::from_min_size(Pos2::new(area.left() - 10.0, area.top() + 34.0), Vec2::new(w * 0.7, 54.0));
    skew_box(p, band.translate(Vec2::new(0.0, 7.0)), 14.0, ORANGE, Stroke::NONE);
    skew_box(p, band, 14.0, INK, Stroke::NONE);
    p.text(Pos2::new(area.left() + 22.0, band.center().y), Align2::LEFT_CENTER, i18n::tr("AJUSTES"), dela(26.0), WHITE);
    let mut y = band.bottom() + 30.0;

    // versión nueva: se baja el .apk y se instala encima (no se pierde nada)
    if let Some(r) = app.update_available() {
        let card = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(cw, 118.0));
        skew_box(p, card.translate(Vec2::splat(4.0)), 8.0, INK, Stroke::NONE);
        skew_box(p, card, 8.0, ORANGE, Stroke::new(3.0, INK));
        p.text(Pos2::new(x0 + 18.0, y + 14.0), Align2::LEFT_TOP, tf!("SALIÓ PANEL {}", "PANEL {} IS OUT", r.tag), dela(15.0), INK);
        paragraph(p, Pos2::new(x0 + 18.0, y + 38.0), i18n::tr("Un toque: Panel la baja y abre el instalador. Se instala encima y no perdés nada."), 12.0, cw - 36.0, 40.0);
        let b = Rect::from_min_size(Pos2::new(x0 + 18.0, y + 70.0), Vec2::new(cw - 36.0, 36.0));
        match app.update_progress() {
            Some(f) => {
                let f = glide(ui.ctx(), Id::new("cfg_upd_fill"), f, 8.0);
                skew_box(p, b, 10.0, WHITE, Stroke::new(2.0, INK));
                let fill = Rect::from_min_size(b.min, Vec2::new(b.width() * f, b.height()));
                skew_box(&p.with_clip_rect(fill), b, 10.0, INK, Stroke::NONE);
                let lab = tf!("BAJANDO… {}%", "DOWNLOADING… {}%", (f * 100.0).round());
                p.text(b.center(), Align2::CENTER_CENTER, &lab, dela(13.0), if f > 0.5 { WHITE } else { INK });
            }
            None => {
                if skew_button(ui, b, i18n::tr("⤓ ACTUALIZAR"), INK, WHITE, dela(13.0), Id::new("cfg_upd")).clicked() {
                    app.update_start(t);
                }
            }
        }
        y += 140.0;
    }

    let installed = sources::installed();
    let lang = i18n::LANGS.iter().find(|l| l.0 == app.store.lang).map(|l| l.1).unwrap_or(i18n::LANGS[0].1);
    let mode = if app.store.paged { i18n::tr("PÁGINAS") } else { i18n::tr("VERTICAL") };
    let dir = if app.store.rtl { i18n::tr("← MANGA") } else { i18n::tr("CÓMIC →") };
    let anim = i18n::tr(crate::theme::ANIM_NAMES.get(app.store.page_anim as usize).copied().unwrap_or("HOJA"));
    let lect = format!("{lang} · {mode} · {dir} · {anim}");
    let st = app.offline.status();
    let off = if !app.store.offline_on {
        i18n::tr("Apagado: no baja nada solo").to_string()
    } else {
        let what = if app.store.offline_all { i18n::tr("TODA LA BIBLIOTECA") } else { i18n::tr("OPTIMIZADO") };
        let net = if app.store.offline_wifi { i18n::tr("SOLO WI-FI") } else { i18n::tr("WI-FI Y DATOS") };
        let cap = if app.store.offline_mb == u32::MAX { i18n::tr("SIN LÍMITE").to_string() } else { crate::offline::fmt_bytes(app.store.offline_mb as u64 * 1024 * 1024) };
        tf!("{} · {} · {}\n{} de {} capítulos bajados", "{} · {} · {}\n{} of {} chapters downloaded", what, net, cap, st.have, st.want)
    };
    let dirs = match app.store.local_dirs.len() {
        0 => i18n::tr("Ninguna carpeta todavía: sumá PDF, CBZ o imágenes del teléfono").to_string(),
        1 => i18n::tr("1 carpeta").to_string(),
        n => count(n, "carpeta", "carpetas"),
    };
    let names: Vec<String> = installed.iter().map(|s| s.name.clone()).collect();
    let src = if installed.is_empty() {
        i18n::tr("Ninguna instalada: tocá acá para elegir una").to_string()
    } else {
        format!("{} · {}\n{}", count(installed.len(), "instalada", "instaladas"), count(app.store.src_repos.len(), "repositorio", "repositorios"), names.join(", "))
    };
    let ani = if app.store.anilist_token.is_empty() { i18n::tr("Sin conectar (opcional)").to_string() } else { tf!("Conectado como {}", "Connected as {}", app.store.anilist_user) };

    section(p, Pos2::new(x0, y), i18n::tr("LEER"), false);
    y += 42.0;
    let cats: [(u8, &str, &str, String, bool); 3] = [
        (SEC_LECTURA, "read", i18n::tr("LECTURA"), lect, false),
        (SEC_OFFLINE, "down", i18n::tr("SIN INTERNET"), off, false),
        (SEC_ARCHIVOS, "folder", i18n::tr("TUS ARCHIVOS"), dirs, false),
    ];
    for (k, ic, title, sum, hot) in cats {
        if cat_card(ui, p, Rect::from_min_size(Pos2::new(x0, y), Vec2::new(cw, 84.0)), ic, title, &sum, hot, title) {
            app.cfg_sec = k;
        }
        y += 100.0;
    }
    y += 8.0;
    section(p, Pos2::new(x0, y), i18n::tr("CONECTAR"), true);
    y += 42.0;
    let other = match (&app.store.sync.connected(), &app.store.sync.peer) {
        (true, Some(p)) => tf!("Sincronizado como {} · archivos de {}", "Synced as {} · files from {}", app.store.sync.user, p.name),
        (true, None) => tf!("Sincronizado como {}", "Synced as {}", app.store.sync.user),
        (false, Some(p)) => tf!("Archivos de {} por wifi", "Files from {} over Wi-Fi", p.name),
        _ => i18n::tr("Solo si usás Panel también en la PC").to_string(),
    };
    let cats: [(u8, &str, &str, String, bool); 3] = [
        (SEC_FUENTES, "plug", i18n::tr("FUENTES"), src, installed.is_empty()),
        (SEC_ANILIST, "ani", i18n::tr("ANILIST"), ani, false),
        (SEC_DISPOSITIVO, "sync", i18n::tr("OTRO DISPOSITIVO"), other, false),
    ];
    let online = app.store.sync.connected() || app.store.sync.peer.is_some();
    for (k, ic, title, sum, hot) in cats {
        let cr = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(cw, 84.0));
        if cat_card(ui, p, cr, ic, title, &sum, hot, title) {
            app.cfg_sec = k;
        }
        // conectado con la PC: puntito verde en el ícono
        if k == SEC_DISPOSITIVO && online {
            online_dot(p, Pos2::new(cr.left() + 56.0, cr.center().y - 20.0), 6.0);
        }
        y += 100.0;
    }
    y += 8.0;
    let gb = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(cw, 46.0));
    if skew_button(ui, gb, i18n::tr("? PRIMEROS PASOS"), WHITE, INK, dela(14.0), Id::new("cfg_guide")).clicked() {
        app.push(Screen::Guide);
    }
    y += 62.0;
    // .apk viejos que quedaron en Descargas (de cuando se actualizaba con el navegador)
    let old = app.old_apks();
    if !old.is_empty() {
        let ob = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(cw, 44.0));
        let lab = if app.upd_dl.old_confirm { tf!("¿BORRAR {} .APK? TOCÁ DE NUEVO", "DELETE {} .APK? TAP AGAIN", old.len()) } else { tf!("BORRAR {} .APK VIEJOS DE DESCARGAS", "DELETE {} OLD .APK FROM DOWNLOADS", old.len()) };
        if skew_button(ui, ob, &lab, if app.upd_dl.old_confirm { ORANGE } else { WHITE }, INK, dela(11.0), Id::new("cfg_old_apk")).clicked() {
            if app.upd_dl.old_confirm {
                app.delete_old_apks(t);
            } else {
                app.upd_dl.old_confirm = true;
            }
        }
        y += 58.0;
    }
    y += 14.0;
    p.text(Pos2::new(area.center().x, y), Align2::CENTER_TOP, format!("Panel {} · Android · barra {:.0}", if crate::update::current().is_empty() { "de prueba" } else { crate::update::current() }, crate::platform::bottom_inset_px()), body(11.0), alpha(INK, 0.6));
    y + 30.0
}

fn sec_lectura(app: &mut App, ui: &mut egui::Ui, p: &egui::Painter, area: Rect, x0: f32, cw: f32) -> f32 {
    let mut y = sec_header(app, ui, p, area, i18n::tr("LECTURA"));
    let rows: [(&str, Vec<String>, usize); 4] = [
        ("IDIOMA · LANGUAGE", i18n::LANGS.iter().map(|l| l.1.to_string()).collect(), i18n::LANGS.iter().position(|l| l.0 == app.store.lang).unwrap_or(0)),
        (i18n::tr("MODO"), vec![i18n::tr("VERTICAL").into(), i18n::tr("PÁGINAS").into()], app.store.paged as usize),
        (i18n::tr("SENTIDO"), vec![i18n::tr("← MANGA").into(), i18n::tr("CÓMIC →").into()], if app.store.rtl { 0 } else { 1 }),
        (i18n::tr("PASAR HOJA"), crate::theme::ANIM_NAMES.iter().map(|s| crate::i18n::tr(s).to_string()).collect(), app.store.page_anim as usize),
    ];
    for (k, (lab, opts, on)) in rows.iter().enumerate() {
        label(p, x0 + 4.0, y, lab);
        let mut cy = y + 22.0;
        if let Some(pick) = chips(ui, x0 + 4.0, &mut cy, x0 + cw, opts, *on, &format!("lect_{k}")) {
            match k {
                0 => {
                    app.store.lang = i18n::LANGS[pick].0.to_string();
                    i18n::set(&app.store.lang);
                }
                1 => app.store.paged = pick == 1,
                2 => {
                    app.store.rtl = pick == 0;
                    app.store.dir_asked = true;
                }
                _ => app.store.page_anim = pick as u8,
            }
            app.dirty = true;
        }
        y = cy + 10.0;
    }
    let (h, _) = paragraph(p, Pos2::new(x0 + 4.0, y), i18n::tr("En modo páginas se pasa deslizando de costado. HOJA la da vuelta como un tomo de papel."), 12.0, cw - 8.0, 80.0);
    y + h + 20.0
}

fn sec_offline(app: &mut App, ui: &mut egui::Ui, p: &egui::Painter, area: Rect, x0: f32, cw: f32, t: f64) -> f32 {
    let mut y = sec_header(app, ui, p, area, i18n::tr("SIN INTERNET"));
    let what = if app.store.offline_all {
        i18n::tr("TODA LA BIBLIOTECA: mientras Panel está abierto, baja todos los capítulos de todos tus mangas (primero los que estás leyendo) y no borra nada. Ocupa mucho: elegí bien el espacio.")
    } else {
        i18n::tr("OPTIMIZADO: mientras Panel está abierto, baja solo lo que te falta leer de los mangas que estás leyendo, y borra lo que ya leíste.")
    };
    let (h, _) = paragraph(p, Pos2::new(x0 + 4.0, y), what, 12.0, cw - 8.0, 120.0);
    y += h + 14.0;
    const MBS: [u32; 7] = [500, 1024, 2048, 5120, 10240, 20480, u32::MAX];
    let rows: [(&str, Vec<String>, usize); 4] = [
        (i18n::tr("BAJAR SOLO"), vec![i18n::tr("SÍ").into(), i18n::tr("NO").into()], if app.store.offline_on { 0 } else { 1 }),
        (i18n::tr("QUÉ BAJAR"), vec![i18n::tr("OPTIMIZADO").into(), i18n::tr("TODA LA BIBLIOTECA").into()], app.store.offline_all as usize),
        (i18n::tr("CON"), vec![i18n::tr("SOLO WI-FI").into(), i18n::tr("WI-FI Y DATOS").into()], if app.store.offline_wifi { 0 } else { 1 }),
        (i18n::tr("ESPACIO"), ["500 MB", "1 GB", "2 GB", "5 GB", "10 GB", "20 GB", i18n::tr("SIN LÍMITE")].iter().map(|s| s.to_string()).collect(), MBS.iter().position(|m| *m == app.store.offline_mb).unwrap_or(2)),
    ];
    for (k, (lab, opts, on)) in rows.iter().enumerate() {
        label(p, x0 + 4.0, y, lab);
        let mut cy = y + 22.0;
        if let Some(pick) = chips(ui, x0 + 4.0, &mut cy, x0 + cw, opts, *on, &format!("off_{k}")) {
            match k {
                0 => app.store.offline_on = pick == 0,
                1 => app.store.offline_all = pick == 1,
                2 => app.store.offline_wifi = pick == 0,
                _ => app.store.offline_mb = MBS[pick],
            }
            app.dirty = true;
            app.offline_at = -10.0;
        }
        y = cy + 10.0;
    }
    // cómo va
    label(p, x0 + 4.0, y, i18n::tr("CÓMO VA"));
    y += 26.0;
    let st = app.offline.status();
    let limit = app.store.offline_mb as u64 * 1024 * 1024;
    let bar = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(cw, 18.0));
    skew_box(p, bar, 5.0, WHITE, Stroke::new(2.0, INK));
    let k = if app.store.offline_mb == u32::MAX { 0.0 } else { (st.bytes as f32 / limit.max(1) as f32).clamp(0.0, 1.0) };
    let k = glide(ui.ctx(), Id::new("off_fill"), k, 9.0);
    if k > 0.0 {
        skew_box(p, Rect::from_min_size(bar.min, Vec2::new(bar.width() * k, bar.height())), 5.0, ORANGE, Stroke::new(2.0, INK));
    }
    y += 28.0;
    let cap = if app.store.offline_mb == u32::MAX { i18n::tr("sin límite").to_string() } else { crate::offline::fmt_bytes(limit) };
    let mut lines = vec![tf!("{} de {} capítulos · {} de {}", "{} of {} chapters · {} of {}", st.have, st.want, crate::offline::fmt_bytes(st.bytes), cap)];
    if !st.busy.is_empty() {
        lines.push(if st.page.1 > 0 { tf!("bajando {} · pág {}/{}", "downloading {} · pg {}/{}", st.busy, st.page.0, st.page.1) } else { tf!("bajando {}", "downloading {}", st.busy) });
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
    } else if st.no_wifi {
        lines.push(i18n::tr("en pausa: esperando Wi-Fi").into());
    } else if st.paced {
        lines.push(i18n::tr("en pausa un rato: ya bajó 30 capítulos esta hora (así no cargamos a los sitios)").into());
    } else if st.full {
        lines.push(i18n::tr("lleno: subí el espacio o leé un poco").into());
    }
    if st.saved > 0 {
        lines.push(tf!("achicando las páginas se ahorraron {}", "shrinking the pages saved {}", crate::offline::fmt_bytes(st.saved)));
    }
    for l in lines {
        let (h, _) = paragraph(p, Pos2::new(x0 + 4.0, y), &l, 12.0, cw - 8.0, 40.0);
        y += h + 2.0;
    }
    y += 12.0;
    let cb = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(cw, 42.0));
    if skew_button(ui, cb, i18n::tr("BORRAR LO BAJADO"), WHITE, INK, dela(12.0), Id::new("off_clear")).clicked() {
        app.offline.clear_all();
        app.offline_at = -10.0;
        app.toast(i18n::tr("Listo: se borró lo bajado"), t);
    }
    y + 60.0
}

fn sec_archivos(app: &mut App, ui: &mut egui::Ui, p: &egui::Painter, area: Rect, x0: f32, cw: f32) -> f32 {
    let mut y = sec_header(app, ui, p, area, i18n::tr("TUS ARCHIVOS"));
    let (h, _) = paragraph(p, Pos2::new(x0 + 4.0, y), i18n::tr("Mangas que ya bajaste al teléfono: PDF, CBZ o carpetas de imágenes. Aparecen en tu biblioteca."), 12.0, cw - 8.0, 80.0);
    y += h + 14.0;
    let mut remove = None;
    for (k, d) in app.store.local_dirs.iter().enumerate() {
        let rr = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(cw, 46.0));
        skew_box(p, rr, 6.0, WHITE, Stroke::new(2.0, INK));
        icon(p, Pos2::new(rr.left() + 22.0, rr.center().y), "folder", 18.0);
        let name = d.replace("/storage/emulated/0", i18n::tr("Teléfono"));
        clip_text(p, Pos2::new(rr.left() + 40.0, rr.center().y), Align2::LEFT_CENTER, &name, body(12.0), INK, rr.width() - 40.0 - 100.0);
        if skew_button(ui, Rect::from_min_size(Pos2::new(rr.right() - 90.0, rr.top() + 7.0), Vec2::new(80.0, 32.0)), i18n::tr("QUITAR"), WHITE, INK, body(11.0), Id::new(("cfg_dir_rm", k))).clicked() {
            remove = Some(k);
        }
        y += 54.0;
    }
    if let Some(k) = remove {
        app.store.local_dirs.remove(k);
        app.dirty = true;
        app.scan_local();
    }
    let fb = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(cw, 46.0));
    if skew_button(ui, fb, i18n::tr("+ AGREGAR CARPETA"), if app.store.local_dirs.is_empty() { ORANGE } else { WHITE }, INK, dela(13.0), Id::new("cfg_dir_add")).clicked() {
        app.push(Screen::Folders);
    }
    y += 62.0;
    if app.local_busy {
        p.text(Pos2::new(x0 + 4.0, y), Align2::LEFT_TOP, i18n::tr("buscando tus mangas…"), body(12.0), INK);
        y += 24.0;
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(400));
    }
    y + 10.0
}

fn sec_fuentes(app: &mut App, ui: &mut egui::Ui, p: &egui::Painter, area: Rect, x0: f32, cw: f32, t: f64) -> f32 {
    let mut y = sec_header(app, ui, p, area, i18n::tr("FUENTES"));
    let installed = sources::installed();

    // ---------- instaladas ----------
    section(p, Pos2::new(x0, y), &tf!("INSTALADAS · {}", "INSTALLED · {}", installed.len()), true);
    y += 42.0;
    if installed.is_empty() {
        let (h, _) = paragraph(p, Pos2::new(x0 + 4.0, y), i18n::tr("Todavía no instalaste ninguna. Panel no trae sitios adentro: elegí una de las sugeridas de abajo."), 13.0, cw - 8.0, 80.0);
        y += h + 16.0;
    } else {
        let (h, _) = paragraph(p, Pos2::new(x0 + 4.0, y), i18n::tr("Todas se mezclan en el inicio, en Explorar, en el buscador y al traer tu lista de AniList."), 12.0, cw - 8.0, 60.0);
        y += h + 12.0;
    }
    for s in &installed {
        let top = y;
        let mut h = 64.0;
        for o in &s.options {
            let names: Vec<String> = o.choices.iter().map(|c| c.name.clone()).collect();
            h += 24.0 + chip_rows(&names, x0 + 16.0, x0 + cw - 12.0) as f32 * 40.0;
        }
        let cr = Rect::from_min_size(Pos2::new(x0, top), Vec2::new(cw, h + 6.0));
        card(p, cr, None, "");
        clip_text(p, Pos2::new(x0 + 16.0, top + 14.0), Align2::LEFT_TOP, &s.name.to_uppercase(), dela(16.0), INK, cw - 32.0 - 96.0);
        let lang = if s.lang.is_empty() { String::new() } else { format!(" · {}", s.lang) };
        p.text(Pos2::new(x0 + 16.0, top + 40.0), Align2::LEFT_TOP, format!("v{}{}", s.version, lang), body(11.0), alpha(INK, 0.75));
        let rb = Rect::from_min_size(Pos2::new(cr.right() - 96.0, top + 12.0), Vec2::new(82.0, 30.0));
        if skew_button(ui, rb, i18n::tr("QUITAR"), WHITE, INK, body(11.0), Id::new(("cfg_rm", &s.id))).clicked() {
            app.uninstall_source(&s.id);
            app.toast(tf!("{} quitada", "{} removed", s.name), t);
        }
        let mut yy = top + 64.0;
        for o in &s.options {
            label(p, x0 + 16.0, yy, &o.name.to_uppercase());
            let names: Vec<String> = o.choices.iter().map(|c| c.name.clone()).collect();
            let on = sources::choice_of(s, o);
            let mut cy = yy + 24.0;
            if let Some(k) = chips(ui, x0 + 16.0, &mut cy, cr.right() - 12.0, &names, on, &format!("opt_{}_{}", s.id, o.id)) {
                app.set_source_option(&s.id, &o.id, k);
            }
            yy = cy;
        }
        y = cr.bottom() + 20.0;
    }

    // ---------- sugeridas (solo las que faltan) ----------
    let missing: Vec<_> = sources::SUGGESTED.iter().filter(|(id, _, _)| !installed.iter().any(|s| s.id == *id)).collect();
    if !missing.is_empty() {
        y += 8.0;
        section(p, Pos2::new(x0, y), i18n::tr("SUGERIDAS · UN TOQUE"), false);
        y += 42.0;
        for (id, name, desc) in missing {
            let cr = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(cw, 76.0));
            card(p, cr, None, "");
            clip_text(p, Pos2::new(x0 + 16.0, y + 14.0), Align2::LEFT_TOP, &name.to_uppercase(), dela(15.0), INK, cw - 32.0 - 128.0);
            clip_text(p, Pos2::new(x0 + 16.0, y + 44.0), Align2::LEFT_TOP, i18n::tr(desc), body(11.0), INK, cw - 32.0 - 128.0);
            let br = Rect::from_min_size(Pos2::new(cr.right() - 128.0, y + 20.0), Vec2::new(114.0, 36.0));
            if app.busy.as_deref() == Some(*id) {
                skew_box(p, br, 8.0, Color32::from_gray(220), Stroke::new(2.0, INK));
                p.text(br.center(), Align2::CENTER_CENTER, "…", dela(14.0), INK);
                ui.ctx().request_repaint();
            } else if skew_button(ui, br, i18n::tr("+ INSTALAR"), ORANGE, INK, dela(12.0), Id::new(("cfg_sug", *id))).clicked() {
                app.install_suggested(id, t);
            }
            y += 92.0;
        }
    }

    // ---------- repositorios ----------
    y += 8.0;
    section(p, Pos2::new(x0, y), &tf!("REPOSITORIOS · {}", "REPOSITORIES · {}", app.store.src_repos.len()), true);
    y += 42.0;
    let (h, _) = paragraph(p, Pos2::new(x0 + 4.0, y), i18n::tr("Pegá la dirección de un repositorio de fuentes para Panel (de GitHub o donde sea)."), 12.0, cw - 8.0, 60.0);
    y += h + 10.0;
    let fr = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(cw - 104.0, 44.0));
    let resp = text_field(ui, fr, &mut app.repo_input, "github.com/usuario/repo", "cfg_repo");
    let go = Rect::from_min_size(Pos2::new(fr.right() + 10.0, y), Vec2::new(94.0, 44.0));
    let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    if (skew_button(ui, go, i18n::tr("VER"), ORANGE, INK, dela(14.0), Id::new("cfg_repo_go")).clicked() || enter) && !app.repo_input.trim().is_empty() {
        let loc = app.repo_input.trim().to_string();
        app.repos.insert(loc.clone(), Err(String::new()));
        app.jobs.send(Job::RepoFetch { loc: loc.clone() });
        app.cfg_open.insert(loc.clone());
        if !app.store.src_repos.contains(&loc) {
            app.store.src_repos.push(loc);
            app.dirty = true;
        }
        app.repo_input.clear();
    }
    y += 62.0;
    // los guardados se cargan solos (vacío = cargando)
    for loc in app.store.src_repos.clone() {
        if !app.repos.contains_key(&loc) {
            app.repos.insert(loc.clone(), Err(String::new()));
            app.jobs.send(Job::RepoFetch { loc });
        }
    }
    let total: usize = app.store.src_repos.iter().filter(|l| app.cfg_open.contains(*l)).filter_map(|l| app.repos.get(l)).filter_map(|r| r.as_ref().ok()).map(|r| r.sources.len()).sum();
    if total > 8 {
        let sr = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(cw, 42.0));
        text_field(ui, sr, &mut app.cfg_filter, i18n::tr("buscar entre las fuentes…"), "cfg_filter");
        y += 56.0;
    }
    let filter = app.cfg_filter.trim().to_lowercase();
    let mut drop_repo = None;
    for loc in app.store.src_repos.clone() {
        let res = app.repos.get(&loc).cloned().unwrap_or(Err(String::new()));
        let open = app.cfg_open.contains(&loc);
        // cabecera del repositorio: tocarla lo abre o lo cierra
        let hr = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(cw, 60.0));
        let xr = Rect::from_min_size(Pos2::new(hr.right() - 50.0, hr.top() + 13.0), Vec2::new(38.0, 34.0));
        let tap = ui.interact(Rect::from_min_max(hr.min, Pos2::new(xr.left() - 4.0, hr.bottom())), Id::new(("cfg_repo_h", &loc)), egui::Sense::click());
        skew_box(p, hr.translate(Vec2::splat(4.0)), 6.0, INK, Stroke::NONE);
        skew_box(p, hr, 6.0, if open { ORANGE } else { WHITE }, Stroke::new(3.0, INK));
        p.text(Pos2::new(hr.left() + 20.0, hr.center().y), Align2::CENTER_CENTER, if open { "▾" } else { "▸" }, dela(16.0), INK);
        let tw = xr.left() - 12.0 - (hr.left() + 38.0);
        let (title, sub) = match &res {
            Ok(r) => {
                let have = r.sources.iter().filter(|e| installed.iter().any(|s| s.id == e.id)).count();
                (r.name.to_uppercase(), format!("{} · {} · {loc}", count(r.sources.len(), "fuente", "fuentes"), count(have, "instalada", "instaladas")))
            }
            Err(e) if e.is_empty() => (loc.clone(), i18n::tr("cargando…").to_string()),
            Err(e) => (loc.clone(), tf!("no se pudo leer (tocá para reintentar): {}", "couldn't read it (tap to retry): {}", e)),
        };
        clip_text(p, Pos2::new(hr.left() + 38.0, hr.top() + 12.0), Align2::LEFT_TOP, &title, dela(13.0), INK, tw);
        clip_text(p, Pos2::new(hr.left() + 38.0, hr.top() + 36.0), Align2::LEFT_TOP, &sub, body(11.0), alpha(INK, 0.8), tw);
        if skew_button(ui, xr, "✕", WHITE, INK, dela(13.0), Id::new(("cfg_repo_x", &loc))).clicked() {
            drop_repo = Some(loc.clone());
        }
        if tap.clicked() {
            match &res {
                Err(e) if !e.is_empty() => {
                    app.repos.insert(loc.clone(), Err(String::new()));
                    app.jobs.send(Job::RepoFetch { loc: loc.clone() });
                }
                _ => {
                    if open {
                        app.cfg_open.remove(&loc);
                    } else {
                        app.cfg_open.insert(loc.clone());
                    }
                }
            }
        }
        if matches!(&res, Err(e) if e.is_empty()) {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
        }
        y += 72.0;
        let Ok(repo) = res else { continue };
        // se despliega y se pliega deslizándose (lo de abajo se corre con ella)
        let uk = slide(ui.ctx(), Id::new(("cfg_repo_k", &loc)), open);
        if uk <= 0.0 {
            continue;
        }
        let (y_top, clip0, hid) = (y, ui.clip_rect(), Id::new(("cfg_repo_hh", &loc)));
        let full_h = ui.data(|d| d.get_temp::<f32>(hid)).unwrap_or(0.0);
        if uk < 1.0 {
            ui.set_clip_rect(clip0.intersect(Rect::everything_above(y_top + full_h * uk)));
        }
        let own = ui.painter().clone();
        let p = &own;
        let list: Vec<_> = repo.sources.iter().filter(|e| filter.is_empty() || e.name.to_lowercase().contains(&filter) || e.lang.to_lowercase() == filter).collect();
        if list.is_empty() {
            p.text(Pos2::new(x0 + 16.0, y), Align2::LEFT_TOP, if filter.is_empty() { i18n::tr("este repositorio está vacío") } else { i18n::tr("ninguna coincide con la búsqueda") }, body(12.0), alpha(INK, 0.7));
            y += 30.0;
        }
        const MAX: usize = 40;
        for e in list.iter().take(MAX) {
            let have = installed.iter().any(|s| s.id == e.id);
            let rr = Rect::from_min_size(Pos2::new(x0 + 12.0, y), Vec2::new(cw - 12.0, 52.0));
            skew_box(p, rr, 6.0, WHITE, Stroke::new(2.0, INK));
            let tw = rr.width() - 14.0 - 104.0;
            clip_text(p, Pos2::new(rr.left() + 14.0, rr.top() + 9.0), Align2::LEFT_TOP, &e.name, body(13.0), INK, tw);
            let mut tags = if e.lang.is_empty() { String::new() } else { e.lang.to_uppercase() };
            if e.nsfw {
                tags.push_str(if tags.is_empty() { "+18" } else { " · +18" });
            }
            clip_text(p, Pos2::new(rr.left() + 14.0, rr.top() + 31.0), Align2::LEFT_TOP, &tags, body(10.0), alpha(INK, 0.7), tw);
            let br = Rect::from_min_size(Pos2::new(rr.right() - 96.0, rr.top() + 10.0), Vec2::new(84.0, 32.0));
            if have {
                skew_box(p, br, 8.0, INK, Stroke::NONE);
                p.text(br.center(), Align2::CENTER_CENTER, "✓", dela(14.0), WHITE);
            } else if app.busy.as_deref() == Some(e.id.as_str()) {
                skew_box(p, br, 8.0, Color32::from_gray(220), Stroke::new(2.0, INK));
                p.text(br.center(), Align2::CENTER_CENTER, "…", dela(14.0), INK);
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
            } else if skew_button(ui, br, "+", ORANGE, INK, dela(15.0), Id::new(("cfg_inst", &loc, &e.id))).clicked() && app.busy.is_none() {
                app.busy = Some(e.id.clone());
                app.jobs.send(Job::Install { loc: loc.clone(), entry: (*e).clone() });
            }
            y += 60.0;
        }
        if list.len() > MAX {
            let (h, _) = paragraph(p, Pos2::new(x0 + 16.0, y), &tf!("y {} más: usá el buscador de arriba", "and {} more: use the search above", list.len() - MAX), 12.0, cw - 24.0, 40.0);
            y += h + 10.0;
        }
        y += 10.0;
        ui.set_clip_rect(clip0);
        ui.data_mut(|d| d.insert_temp(hid, y - y_top));
        y = y_top + (y - y_top) * uk;
    }
    if let Some(loc) = drop_repo {
        app.store.src_repos.retain(|l| l != &loc);
        app.repos.remove(&loc);
        app.cfg_open.remove(&loc);
        app.dirty = true;
        app.toast(i18n::tr("Repositorio quitado (las fuentes que instalaste siguen)"), t);
    }
    if app.store.src_repos.is_empty() {
        let (h, _) = paragraph(p, Pos2::new(x0 + 4.0, y), i18n::tr("¿Querés armar tu propio repositorio? La plantilla y el tutorial están en github.com/LoyOnDust/panel-fuentes-plantilla."), 11.0, cw - 8.0, 60.0);
        y += h + 10.0;
    }
    y + 20.0
}

fn sec_anilist(app: &mut App, ui: &mut egui::Ui, p: &egui::Painter, area: Rect, x0: f32, cw: f32, t: f64) -> f32 {
    let mut y = sec_header(app, ui, p, area, i18n::tr("ANILIST"));
    let connected = !app.store.anilist_token.is_empty();
    if connected {
        let (h, _) = paragraph(p, Pos2::new(x0 + 4.0, y), &tf!("Conectado como {}. Cada capítulo que terminás se anota solo.", "Connected as {}. Every chapter you finish gets tracked by itself.", app.store.anilist_user), 13.0, cw - 8.0, 80.0);
        y += h + 12.0;
        let sb = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(cw, 48.0));
        match app.ani_import.clone() {
            Some((d, n, title)) => {
                skew_box(p, sb, 10.0, Color32::from_gray(220), Stroke::new(2.0, INK));
                let lab = if n > 0 { tf!("trayendo {}/{} · {}", "getting {}/{} · {}", d + 1, n, title) } else { i18n::tr("leyendo tu lista…").to_string() };
                clip_text(p, Pos2::new(sb.left() + 16.0, sb.center().y), Align2::LEFT_CENTER, &lab, body(12.0), INK, sb.width() - 32.0);
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
            }
            None => {
                if skew_button(ui, sb, i18n::tr("↻ SINCRONIZAR"), ORANGE, INK, dela(14.0), Id::new("cfg_ani_sync")).clicked() {
                    app.ani_sync();
                }
            }
        }
        y += 62.0;
        let (h, _) = paragraph(p, Pos2::new(x0 + 4.0, y), &tf!("Trae lo que estás leyendo en AniList y lo busca en {}. Se hace solo al abrir Panel.", "Brings what you're reading on AniList and looks for it on {}. It happens by itself when Panel opens.", sources::main_name()), 11.0, cw - 8.0, 60.0);
        y += h + 12.0;
        let ab = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(cw, 48.0));
        if skew_button(ui, ab, i18n::tr("DESCONECTAR"), WHITE, INK, dela(14.0), Id::new("cfg_ani_off")).clicked() {
            app.store.anilist_token.clear();
            app.store.anilist_user.clear();
            app.dirty = true;
        }
        y + 70.0
    } else {
        let (h, _) = paragraph(p, Pos2::new(x0 + 4.0, y), i18n::tr("Opcional: conectalo y cada capítulo que terminás se anota en tu lista de AniList."), 13.0, cw - 8.0, 80.0);
        y += h + 12.0;
        ani_connect(app, ui, p, x0, y, cw, t, "cfg") + 40.0
    }
}

/// OTRO DISPOSITIVO: sincronizar con la PC (GitHub) y traer archivos de la PC (wifi).
fn sec_dispositivo(app: &mut App, ui: &mut egui::Ui, p: &egui::Painter, area: Rect, x0: f32, cw: f32, t: f64) -> f32 {
    app.lan_start();
    let mut y = sec_header(app, ui, p, area, i18n::tr("OTRO DISPOSITIVO"));
    // ---- el estado (GitHub)
    let top = y;
    let ix = x0 + 16.0;
    let iw = cw - 32.0;
    let th = p.layout(i18n::tr("¿Usás Panel también en la PC?").to_string(), dela(15.0), INK, cw - 32.0).size().y;
    let mut yy = top + 28.0 + th;
    let slot = p.add(Shape::Noop);
    let login = app.sync.login.clone();
    let body_txt;
    if let Some(dc) = &login {
        body_txt = i18n::tr("En GitHub (se abrió en el navegador) escribí este código y aceptá:").to_string();
        let (h, _) = paragraph(p, Pos2::new(ix, yy), &body_txt, 12.0, iw, 60.0);
        yy += h + 6.0;
        let code_r = p.text(Pos2::new(ix, yy), Align2::LEFT_TOP, &dc.user_code, dela(28.0), ORANGE);
        let cb = Rect::from_min_size(Pos2::new((code_r.right() + 14.0).min(ix + iw - 100.0), yy + 2.0), Vec2::new(100.0, 36.0));
        if skew_button(ui, cb, i18n::tr("COPIAR"), WHITE, INK, dela(12.0), Id::new("sy_copy")).clicked() {
            if !crate::platform::set_clipboard(&dc.user_code) {
                ui.ctx().copy_text(dc.user_code.clone());
            }
            app.toast(i18n::tr("Código copiado"), t);
        }
        yy += 46.0;
        let b = Rect::from_min_size(Pos2::new(ix, yy), Vec2::new(iw * 0.55, 40.0));
        if skew_button(ui, b, i18n::tr("ABRIR GITHUB"), WHITE, INK, dela(12.0), Id::new("sy_open")).clicked() {
            let _ = crate::platform::open_url(&dc.uri);
        }
        let b2 = Rect::from_min_size(Pos2::new(ix + iw * 0.6, yy), Vec2::new(iw * 0.4, 40.0));
        if skew_button(ui, b2, i18n::tr("CANCELAR"), WHITE, INK, dela(12.0), Id::new("sy_cancel")).clicked() {
            app.sync_login_cancel();
        }
        yy += 54.0;
    } else if app.store.sync.connected() {
        let st = &app.store.sync;
        let when = if st.last == 0 { i18n::tr("todavía no").to_string() } else { ago(crate::sync::now().saturating_sub(st.last)) };
        let line = if app.sync.busy { i18n::tr("sincronizando…").to_string() } else { tf!("Conectado como {} · última vez {}", "Connected as {} · last time {}", st.user, when) };
        online_dot(p, Pos2::new(ix + 6.0, yy + 9.0), 5.0);
        let (h, _) = paragraph(p, Pos2::new(ix + 18.0, yy), &line, 13.0, iw - 18.0, 60.0);
        yy += h + 6.0;
        let (h, _) = paragraph(p, Pos2::new(ix, yy), i18n::tr("Seguí leyendo, biblioteca y fuentes quedan iguales en tus aparatos. Se guarda en un gist privado de tu cuenta."), 11.0, iw, 60.0);
        yy += h + 12.0;
        let b = Rect::from_min_size(Pos2::new(ix, yy), Vec2::new(iw, 42.0));
        if skew_button(ui, b, i18n::tr("↻ SINCRONIZAR AHORA"), ORANGE, INK, dela(13.0), Id::new("sy_now")).clicked() {
            app.sync_now();
        }
        yy += 52.0;
        let b2 = Rect::from_min_size(Pos2::new(ix, yy), Vec2::new(iw, 40.0));
        if skew_button(ui, b2, i18n::tr("DESCONECTAR"), WHITE, INK, dela(12.0), Id::new("sy_out")).clicked() {
            app.sync_logout();
        }
        yy += 52.0;
    } else {
        let (h, _) = paragraph(p, Pos2::new(ix, yy), i18n::tr("Conectalos y lo que leas en uno aparece en el otro: seguí leyendo, biblioteca y fuentes. Si solo usás Panel acá, no hace falta, no tenés que registrarte en nada."), 12.0, iw, 120.0);
        yy += h + 12.0;
        let b = Rect::from_min_size(Pos2::new(ix, yy), Vec2::new(iw, 44.0));
        let lab = if app.sync.login_busy { i18n::tr("conectando…").to_uppercase() } else { i18n::tr("CONECTAR CON GITHUB").to_string() };
        if skew_button(ui, b, &lab, ORANGE, INK, dela(13.0), Id::new("sy_in")).clicked() {
            app.sync_login();
        }
        yy += 56.0;
    }
    if !app.sync.err.is_empty() {
        let (h, _) = paragraph(p, Pos2::new(ix, yy), &app.sync.err, 11.0, iw, 50.0);
        yy += h + 8.0;
    }
    // el cartel se dibuja abajo de lo de adentro: se pinta primero y lo de adentro encima
    // (y crece o se achica de a poco cuando cambia lo que tiene adentro)
    let c1 = Rect::from_min_max(Pos2::new(x0, top), Pos2::new(x0 + cw, top + glide(ui.ctx(), Id::new("sy_c1"), yy + 6.0 - top, 16.0)));
    paint_under(p, slot, c1, i18n::tr("¿Usás Panel también en la PC?"));
    y = c1.bottom() + 26.0;

    // ---- archivos de la PC (wifi)
    let top = y;
    let th = p.layout(i18n::tr("Descargar archivos CBZ/CBR de la PC").to_string(), dela(15.0), INK, cw - 32.0).size().y;
    let mut yy = top + 28.0 + th;
    let slot = p.add(Shape::Noop);
    let (h, _) = paragraph(p, Pos2::new(ix, yy), i18n::tr("En Panel de la PC abrí Ajustes › Dispositivos. Escaneá el código con la cámara del celu, o tocá BUSCAR LA PC y poné el código de 4 números. Tienen que estar en el mismo wifi."), 12.0, iw, 120.0);
    yy += h + 8.0;
    let (h, _) = paragraph(p, Pos2::new(ix, yy), i18n::tr("O enchufá el celu a la PC por USB, con Panel abierto en la PC: lo que falta pasa solo y mucho más rápido."), 12.0, iw, 80.0);
    yy += h + 12.0;
    if let Some(pc) = app.sync.cable.clone() {
        online_dot(p, Pos2::new(ix + 6.0, yy + 9.0), 5.0);
        p.text(Pos2::new(ix + 18.0, yy), Align2::LEFT_TOP, tf!("{} · por USB", "{} · over USB", pc.name), dela(14.0), INK);
        yy += 30.0;
    }
    if let Some(peer) = app.store.sync.peer.clone() {
        online_dot(p, Pos2::new(ix + 6.0, yy + 9.0), 5.0);
        p.text(Pos2::new(ix + 18.0, yy), Align2::LEFT_TOP, tf!("{} · vinculada", "{} · linked", peer.name), dela(14.0), INK);
        yy += 30.0;
        let b = Rect::from_min_size(Pos2::new(ix, yy), Vec2::new(iw * 0.64, 42.0));
        let lab = if app.sync.files_busy { i18n::tr("BUSCANDO…") } else { i18n::tr("VER ARCHIVOS DE LA PC") };
        if skew_button(ui, b, lab, ORANGE, INK, dela(12.0), Id::new("sy_ls")).clicked() {
            app.lan_fetch_files();
        }
        let b2 = Rect::from_min_size(Pos2::new(ix + iw * 0.68, yy), Vec2::new(iw * 0.32, 42.0));
        if skew_button(ui, b2, i18n::tr("OLVIDAR"), WHITE, INK, dela(11.0), Id::new("sy_forget")).clicked() {
            app.lan_forget();
        }
        yy += 54.0;
    } else {
        match (app.sync.searching, app.sync.found.clone(), app.sync.pick.clone()) {
            (true, _, _) => {
                p.text(Pos2::new(ix, yy), Align2::LEFT_TOP, i18n::tr("buscando en el wifi…"), body(13.0), INK);
                yy += 30.0;
            }
            (false, _, Some(pc)) => {
                p.text(Pos2::new(ix, yy), Align2::LEFT_TOP, tf!("Código de {}:", "Code shown on {}:", pc.name), body(13.0), INK);
                yy += 24.0;
                let fr = Rect::from_min_size(Pos2::new(ix, yy), Vec2::new(iw * 0.45, 44.0));
                let resp = text_field(ui, fr, &mut app.sync.code_input, "4821", "sy_code");
                app.sync.code_input.retain(|c| c.is_ascii_digit());
                app.sync.code_input.truncate(4);
                let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let go = Rect::from_min_size(Pos2::new(ix + iw * 0.5, yy), Vec2::new(iw * 0.5, 44.0));
                let lab = if app.sync.pairing { i18n::tr("PROBANDO…") } else { i18n::tr("VINCULAR") };
                if (skew_button(ui, go, lab, ORANGE, INK, dela(13.0), Id::new("sy_pair")).clicked() || enter) && app.sync.code_input.len() == 4 {
                    crate::platform::keyboard(false);
                    app.lan_pair(crate::sync::Peer { code: app.sync.code_input.clone(), ..pc });
                }
                yy += 56.0;
            }
            (false, Some(found), None) if !found.is_empty() => {
                for (k, pc) in found.iter().enumerate() {
                    let b = Rect::from_min_size(Pos2::new(ix, yy), Vec2::new(iw, 42.0));
                    if skew_button(ui, b, &pc.name, WHITE, INK, dela(12.0), Id::new(("sy_pc", k))).clicked() {
                        app.sync.pick = Some(pc.clone());
                    }
                    yy += 50.0;
                }
            }
            (false, found, None) => {
                if found.is_some() {
                    let (h, _) = paragraph(p, Pos2::new(ix, yy), i18n::tr("No encontré a Panel en este wifi. ¿Está abierto en la PC, en Ajustes › Dispositivos?"), 12.0, iw, 60.0);
                    yy += h + 10.0;
                }
                let b = Rect::from_min_size(Pos2::new(ix, yy), Vec2::new(iw, 44.0));
                if skew_button(ui, b, i18n::tr("BUSCAR LA PC"), ORANGE, INK, dela(13.0), Id::new("sy_find")).clicked() {
                    app.lan_search();
                }
                yy += 56.0;
            }
        }
        if !app.sync.pair_err.is_empty() {
            let (h, _) = paragraph(p, Pos2::new(ix, yy), &app.sync.pair_err, 12.0, iw, 50.0);
            yy += h + 8.0;
        }
    }
    let c2 = Rect::from_min_max(Pos2::new(x0, top), Pos2::new(x0 + cw, top + glide(ui.ctx(), Id::new("sy_c2"), yy + 6.0 - top, 16.0)));
    paint_under(p, slot, c2, i18n::tr("Descargar archivos CBZ/CBR de la PC"));
    y = c2.bottom() + 22.0;

    // ---- lista de archivos de la PC (aparece de a poco)
    let mut own = p.clone();
    own.multiply_opacity(ui.ctx().animate_bool_with_time(Id::new("sy_files_k"), app.sync.files.is_some(), 0.3));
    let p = &own;
    match app.sync.files.clone() {
        Some(Err(e)) => {
            let (h, _) = paragraph(p, Pos2::new(x0 + 4.0, y), &tf!("No se pudo hablar con la PC: {e}. ¿Panel está abierto allá y en el mismo wifi?", "Couldn't reach the PC: {e}. Is Panel open there and on the same Wi-Fi?"), 12.0, cw - 8.0, 80.0);
            y += h + 10.0;
        }
        Some(Ok(list)) => {
            if list.is_empty() {
                let (h, _) = paragraph(p, Pos2::new(x0 + 4.0, y), i18n::tr("La PC no tiene archivos CBZ/CBR/PDF en su biblioteca."), 12.0, cw - 8.0, 60.0);
                y += h + 10.0;
            }
            let mut want_all = false;
            // agrupado por serie: una fila por manga, no un archivo por renglón (armado una vez al llegar)
            let groups = std::mem::take(&mut app.sync.groups);
            let missing: u64 = list.iter().filter(|e| !app.sync.have.contains(&e.rel)).map(|e| e.size).sum();
            let busy = app.sync.downloads.iter().any(|d| d.result.is_none()) || !app.sync.queue.is_empty();
            // lo que está bajando ahora (son 3 como mucho)
            let active: std::collections::HashMap<String, u64> = app.sync.downloads.iter().filter(|d| d.result.is_none()).map(|d| (d.entry.rel.clone(), d.done.load(std::sync::atomic::Ordering::Relaxed))).collect();
            if app.sync.checking {
                let b = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(cw, 48.0));
                skew_box(p, b, 10.0, Color32::from_gray(225), Stroke::new(2.0, INK));
                p.text(b.center(), Align2::CENTER_CENTER, i18n::tr("COMPARANDO CON LO QUE YA TENÉS…"), dela(12.0), INK);
                y += 62.0;
            } else if missing > 0 {
                let b = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(cw, 48.0));
                if busy {
                    let left = app.sync.queue.len() + active.len();
                    skew_box(p, b, 10.0, Color32::from_gray(225), Stroke::new(2.0, INK));
                    p.text(b.center() - Vec2::new(0.0, 9.0), Align2::CENTER_CENTER, tf!("TRAYENDO {} ARCHIVOS", "GETTING {} FILES", left), dela(12.0), INK);
                    p.text(b.center() + Vec2::new(0.0, 10.0), Align2::CENTER_CENTER, app.sync.rate.text(app.lan_left()), body(12.0), INK);
                } else if skew_button(ui, b, &tf!("⤓ TRAER TODO · {}", "⤓ GET EVERYTHING · {}", crate::sync::size_txt(missing)), ORANGE, INK, dela(13.0), Id::new("sy_all")).clicked() {
                    want_all = true;
                }
                y += 62.0;
                if busy {
                    let (h, _) = paragraph(p, Pos2::new(x0 + 4.0, y - 6.0), i18n::tr("La pantalla queda prendida mientras trae: si se apaga, Android le corta el wifi a Panel."), 11.0, cw - 8.0, 40.0);
                    y += h + 8.0;
                }
            }
            let mut want: Option<String> = None;
            // solo se dibujan las filas que se ven (con cientos de series no se traba)
            let (vis_top, vis_bot) = (ui.clip_rect().top() - 80.0, ui.clip_rect().bottom() + 80.0);
            for (k, (series, files)) in groups.iter().enumerate() {
                if y + 62.0 < vis_top || y > vis_bot {
                    y += 62.0;
                    continue;
                }
                let rr = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(cw, 58.0));
                p.line_segment([rr.left_bottom(), rr.right_bottom()], Stroke::new(1.0, alpha(INK, 0.2)));
                let bw = 92.0;
                let tw = cw - bw - 12.0;
                let name = if series.is_empty() { i18n::tr("Sueltos").to_string() } else { series.clone() };
                let size: u64 = files.iter().map(|e| e.size).sum();
                let have = files.iter().filter(|e| app.sync.have.contains(&e.rel)).count();
                clip_text(p, Pos2::new(x0 + 2.0, y + 8.0), Align2::LEFT_TOP, &name, dela(12.0), INK, tw);
                let sub = if have > 0 && have < files.len() { tf!("{} de {} archivos acá · {}", "{} of {} files here · {}", have, files.len(), crate::sync::size_txt(size)) } else { tf!("{} archivos · {}", "{} files · {}", files.len(), crate::sync::size_txt(size)) };
                clip_text(p, Pos2::new(x0 + 2.0, y + 30.0), Align2::LEFT_TOP, &sub, body(11.0), alpha(INK, 0.75), tw);
                let b = Rect::from_min_size(Pos2::new(rr.right() - bw, y + 10.0), Vec2::new(bw, 36.0));
                let pending = files.iter().any(|e| app.sync.queued.contains(&e.rel));
                if app.sync.checking {
                } else if have == files.len() {
                    p.text(b.center(), Align2::CENTER_CENTER, i18n::tr("ACÁ ✓"), dela(11.0), INK);
                } else if pending {
                    // cuánto va de esta serie
                    let tot: u64 = files.iter().filter(|e| !app.sync.have.contains(&e.rel)).map(|e| e.size).sum::<u64>().max(1);
                    let got: u64 = files.iter().filter_map(|e| active.get(&e.rel)).sum::<u64>();
                    let doneb: u64 = files.iter().filter(|e| !app.sync.have.contains(&e.rel) && !app.sync.queued.contains(&e.rel)).map(|e| e.size).sum();
                    let f = ((got + doneb) as f32 / tot as f32).clamp(0.0, 1.0);
                    let f = glide(ui.ctx(), Id::new(("sy_fill", k)), f, 7.0);
                    let bar = b.shrink2(Vec2::new(0.0, 12.0));
                    p.rect_filled(bar, 0.0, WHITE);
                    p.rect_filled(Rect::from_min_size(bar.min, Vec2::new(bar.width() * f, bar.height())), 0.0, ORANGE);
                    p.rect_stroke(bar, 0.0, Stroke::new(2.0, INK), egui::StrokeKind::Inside);
                } else if skew_button(ui, b, i18n::tr("TRAER"), ORANGE, INK, dela(11.0), Id::new(("sy_dl", k))).clicked() {
                    want = Some(series.clone());
                }
                y += 62.0;
            }
            app.sync.groups = groups;
            if want_all {
                app.lan_download_all(None);
            }
            if let Some(s) = want {
                app.lan_download_all(Some(&s));
            }
        }
        None => {}
    }
    y + 20.0
}

/// Cartel blanco con título, dibujado debajo de lo que ya se dibujó adentro.
fn paint_under(p: &egui::Painter, slot: egui::layers::ShapeIdx, r: Rect, title: &str) {
    p.set(slot, Shape::Vec(vec![
        Shape::rect_filled(r.translate(Vec2::splat(5.0)), 0.0, INK),
        Shape::rect_filled(r, 0.0, WHITE),
        Shape::rect_stroke(r, 0.0, Stroke::new(3.0, INK), egui::StrokeKind::Inside),
    ]));
    let g = p.layout(title.to_string(), dela(15.0), INK, r.width() - 32.0);
    p.galley(Pos2::new(r.left() + 16.0, r.top() + 16.0), g, INK);
}

fn ago(s: u64) -> String {
    if s < 60 {
        i18n::tr("recién").to_string()
    } else if s < 3600 {
        tf!("hace {} min", "{} min ago", s / 60)
    } else if s < 86400 {
        tf!("hace {} h", "{} h ago", s / 3600)
    } else {
        tf!("hace {} días", "{} days ago", s / 86400)
    }
}

pub fn guide(app: &mut App, ui: &mut egui::Ui, r: Rect, t: f64) {
    let w = r.width();
    let have_src = !sources::installed().is_empty();
    let have_series = !app.store.series.is_empty();
    let mut close = false;
    ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
        egui::ScrollArea::vertical().id_salt("guide").auto_shrink([false, false]).show(ui, |ui| {
            let (area, _) = ui.allocate_exact_size(Vec2::new(w, if app.store.anilist_token.is_empty() { 1520.0 + 66.0 * (sources::SUGGESTED.len() as f32 - 2.0) } else { 1290.0 + 66.0 * (sources::SUGGESTED.len() as f32 - 2.0) }), egui::Sense::hover());
            let p = ui.painter().clone();
            let band = Rect::from_min_size(Pos2::new(area.left() - 10.0, area.top() + 40.0), Vec2::new(w * 0.86, 58.0));
            skew_box(&p, band.translate(Vec2::new(0.0, 7.0)), 14.0, ORANGE, Stroke::NONE);
            skew_box(&p, band, 14.0, INK, Stroke::NONE);
            p.text(Pos2::new(area.left() + 22.0, band.center().y), Align2::LEFT_CENTER, i18n::tr("PRIMEROS PASOS"), dela(24.0), WHITE);
            let x0 = area.left() + 18.0;
            let cw = w - 36.0;
            let mut y = band.bottom() + 24.0;
            let (h, _) = paragraph(&p, Pos2::new(x0 + 2.0, y), i18n::tr("Dos cosas y ya estás leyendo (las otras dos son opcionales). Lo podés volver a ver desde Ajustes."), 14.0, cw, 60.0);
            y += h + 22.0;

            // idioma (se ve en los dos idiomas, para que cualquiera lo encuentre)
            p.text(Pos2::new(x0 + 2.0, y), Align2::LEFT_TOP, "IDIOMA · LANGUAGE", dela(13.0), INK);
            let half = (cw - 12.0) / 2.0;
            for (k, (code, name)) in i18n::LANGS.iter().enumerate() {
                let b = Rect::from_min_size(Pos2::new(x0 + k as f32 * (half + 12.0), y + 24.0), Vec2::new(half, 46.0));
                let on = app.store.lang == *code || (app.store.lang.is_empty() && k == 0);
                if skew_button(ui, b, name, if on { ORANGE } else { WHITE }, INK, dela(14.0), Id::new(("g_lang", k))).clicked() {
                    app.store.lang = code.to_string();
                    i18n::set(code);
                    app.dirty = true;
                }
            }
            y += 96.0;

            // 1. fuente
            let c1 = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(cw, 140.0 + 66.0 * sources::SUGGESTED.len() as f32));
            card(&p, c1, Some("1"), i18n::tr("INSTALÁ UNA FUENTE"));
            let (h, _) = paragraph(&p, Pos2::new(x0 + 16.0, y + 56.0), i18n::tr("Panel no trae sitios adentro: vos elegís de dónde leer. Con un toque:"), 13.0, cw - 32.0, 60.0);
            let mut by = y + 64.0 + h;
            for (id, name, desc) in sources::SUGGESTED {
                let have = sources::by_id(id).is_some();
                let br = Rect::from_min_size(Pos2::new(x0 + 16.0, by), Vec2::new(cw - 32.0, 44.0));
                if have {
                    skew_box(&p, br, 10.0, INK, Stroke::NONE);
                    p.text(br.center(), Align2::CENTER_CENTER, tf!("✓ {} LISTA", "✓ {} READY", name.to_uppercase()), dela(13.0), WHITE);
                } else if app.busy.as_deref() == Some(*id) {
                    skew_box(&p, br, 10.0, Color32::from_gray(220), Stroke::new(2.0, INK));
                    p.text(br.center(), Align2::CENTER_CENTER, i18n::tr("instalando…"), body(13.0), INK);
                    ui.ctx().request_repaint();
                } else if skew_button(ui, br, &format!("+ {}", name.to_uppercase()), ORANGE, INK, dela(13.0), Id::new(("g_sug", *id))).clicked() {
                    app.install_suggested(id, t);
                }
                clip_text(&p, Pos2::new(br.left() + 4.0, br.bottom() + 3.0), Align2::LEFT_TOP, i18n::tr(desc), body(10.0), INK, br.width() - 4.0);
                by += 66.0;
            }
            y = c1.bottom() + 26.0;

            // 2. mangas
            let c2 = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(cw, 168.0));
            card(&p, c2, Some("2"), i18n::tr("AGREGÁ MANGAS"));
            let (h, _) = paragraph(&p, Pos2::new(x0 + 16.0, y + 56.0), i18n::tr("En Explorar o Buscar tocá una portada y después + AGREGAR. Los que vas leyendo aparecen grandes en la Biblioteca."), 13.0, cw - 32.0, 80.0);
            let b2 = Rect::from_min_size(Pos2::new(x0 + 16.0, y + 66.0 + h), Vec2::new(170.0, 40.0));
            if have_series {
                p.text(b2.left_center(), Align2::LEFT_CENTER, i18n::tr("✓ ya tenés mangas"), dela(13.0), INK);
            } else if skew_button(ui, b2, i18n::tr("EXPLORAR →"), if have_src { ORANGE } else { WHITE }, INK, dela(13.0), Id::new("g_exp")).clicked() {
                app.store.guide_seen = true;
                app.dirty = true;
                app.go_tab(Screen::Explore);
            }
            y = c2.bottom() + 26.0;

            // 3. AniList: se conecta acá mismo
            let connected = !app.store.anilist_token.is_empty();
            let c3 = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(cw, if connected { 132.0 } else { 364.0 }));
            card(&p, c3, Some("3"), i18n::tr("ANILIST (OPCIONAL)"));
            if connected {
                let (h, _) = paragraph(&p, Pos2::new(x0 + 16.0, y + 56.0), i18n::tr("Cada capítulo que terminás se anota solo, y tu lista aparece en Explorar › Mi biblioteca."), 13.0, cw - 32.0, 80.0);
                p.text(Pos2::new(x0 + 16.0, y + 66.0 + h), Align2::LEFT_TOP, tf!("✓ conectado como {}", "✓ connected as {}", app.store.anilist_user), dela(13.0), INK);
            } else {
                let (h, _) = paragraph(&p, Pos2::new(x0 + 16.0, y + 56.0), i18n::tr("Si usás AniList, conectalo: trae tu lista (leyendo, planeados, en pausa) y cada capítulo que terminás se anota solo."), 13.0, cw - 32.0, 80.0);
                ani_connect(app, ui, &p, x0 + 16.0, y + 66.0 + h, cw - 32.0, t, "g");
            }
            y = c3.bottom() + 26.0;

            // 4. tus archivos
            let c4 = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(cw, 172.0));
            card(&p, c4, Some("4"), i18n::tr("TUS ARCHIVOS (OPCIONAL)"));
            let (h, _) = paragraph(&p, Pos2::new(x0 + 16.0, y + 56.0), i18n::tr("¿Tenés mangas bajados en el teléfono (PDF, CBZ)? Elegí la carpeta y aparecen en tu biblioteca."), 13.0, cw - 32.0, 80.0);
            let b4 = Rect::from_min_size(Pos2::new(x0 + 16.0, y + 66.0 + h), Vec2::new(200.0, 40.0));
            if app.store.local_dirs.is_empty() {
                if skew_button(ui, b4, i18n::tr("ELEGIR CARPETA"), WHITE, INK, dela(13.0), Id::new("g_dir")).clicked() {
                    app.push(Screen::Folders);
                }
            } else {
                p.text(b4.left_center(), Align2::LEFT_CENTER, tf!("✓ {} carpeta(s)", "✓ {} folder(s)", app.store.local_dirs.len()), dela(13.0), INK);
            }
            y = c4.bottom() + 30.0;

            let done = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(cw, 56.0));
            if skew_button(ui, done, i18n::tr("LISTO, A LEER ▶"), if have_src { ORANGE } else { WHITE }, INK, dela(17.0), Id::new("g_done")).clicked() {
                close = true;
            }
        });
    });
    if close {
        app.back();
    }
}

/// Los dos pasos para conectar AniList (abrir y pegar el código). Se usa en Ajustes y en Primeros pasos.
/// Devuelve dónde termina.
#[allow(clippy::too_many_arguments)]
fn ani_connect(app: &mut App, ui: &mut egui::Ui, p: &egui::Painter, x0: f32, mut y: f32, cw: f32, t: f64, tag: &str) -> f32 {
    // paso 1: abrir AniList
    let b1 = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(cw, 48.0));
    if skew_button(ui, b1, i18n::tr("1 · ABRIR ANILIST Y ACEPTAR"), if app.ani_opened { WHITE } else { ORANGE }, INK, dela(13.0), Id::new((tag, "ani"))).clicked() {
        match crate::platform::open_url(&crate::net::ani_auth_url(crate::store::ANILIST_CLIENT_ID)) {
            Ok(()) => app.ani_opened = true,
            Err(e) => app.toast(tf!("No se pudo abrir el navegador: {e}", "Couldn't open the browser: {e}"), t),
        }
    }
    y += 62.0;
    // paso 2: pegar el código
    let (h, _) = paragraph(&p, Pos2::new(x0 + 4.0, y), i18n::tr("2 · AniList te muestra un código largo: copialo entero, volvé y tocá PEGAR."), 13.0, cw - 8.0, 60.0);
    y += h + 10.0;
    let fr = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(cw - 110.0, 44.0));
    text_field(ui, fr, &mut app.ani_code, i18n::tr("el código de AniList"), &format!("{tag}_ani_code"));
    let pb = Rect::from_min_size(Pos2::new(fr.right() + 10.0, y), Vec2::new(100.0, 44.0));
    if skew_button(ui, pb, i18n::tr("PEGAR"), WHITE, INK, dela(13.0), Id::new((tag, "ani_paste"))).clicked() {
        match crate::platform::clipboard_text() {
            Some(txt) if !txt.trim().is_empty() => app.ani_code = txt.trim().to_string(),
            _ => app.toast(i18n::tr("No hay nada copiado (en la compu pegá con Ctrl+V)"), t),
        }
    }
    y += 58.0;
    let cb = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(cw, 48.0));
    if app.ani_busy {
        skew_box(&p, cb, 10.0, Color32::from_gray(220), Stroke::new(2.0, INK));
        p.text(cb.center(), Align2::CENTER_CENTER, i18n::tr("conectando…"), body(13.0), INK);
        ui.ctx().request_repaint();
    } else if skew_button(ui, cb, i18n::tr("CONECTAR"), if app.ani_code.trim().len() > 20 { ORANGE } else { WHITE }, INK, dela(14.0), Id::new((tag, "ani_go"))).clicked() {
        let code = app.ani_code.trim().to_string();
        if code.len() > 20 {
            app.ani_busy = true;
            app.jobs.send(Job::AniToken { token: code });
        } else {
            app.toast(i18n::tr("Primero pegá el código de AniList"), t);
        }
    }
    y + 48.0
}
