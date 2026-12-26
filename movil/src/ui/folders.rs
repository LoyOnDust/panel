//! Elegir una carpeta del teléfono con tus mangas (PDF, CBZ, imágenes). Si falta el permiso de
//! archivos, primero se pide.
use crate::i18n::{self, tf};
use super::*;
use crate::app::App;

pub fn folders(app: &mut App, ui: &mut egui::Ui, r: Rect, t: f64) {
    let p = ui.painter_at(r);
    let w = r.width();
    // título
    let band = Rect::from_min_size(Pos2::new(r.left() - 10.0, r.top() + 34.0), Vec2::new(w * 0.86, 54.0));
    skew_box(&p, band.translate(Vec2::new(0.0, 7.0)), 14.0, ORANGE, Stroke::NONE);
    skew_box(&p, band, 14.0, INK, Stroke::NONE);
    p.text(Pos2::new(r.left() + 76.0, band.center().y), Align2::LEFT_CENTER, i18n::tr("TUS ARCHIVOS"), dela(22.0), WHITE);
    let bb = Rect::from_min_size(Pos2::new(r.left() + 14.0, band.top() + 6.0), Vec2::splat(42.0));
    if icon_button(ui, bb, "back", WHITE, Id::new("fd_back")).clicked() {
        app.back();
        return;
    }
    let x0 = r.left() + 18.0;
    let cw = w - 36.0;
    let mut y = band.bottom() + 26.0;

    // sin permiso: se explica y se pide
    if !app.files_allowed(t) {
        let (h, _) = paragraph(&p, Pos2::new(x0, y), i18n::tr("Para leer los mangas que bajaste (PDF, CBZ o carpetas de imágenes), Android pide darle a Panel el permiso «acceso a todos los archivos». Se da una sola vez: tocá el botón, activá Panel y volvé."), 14.0, cw, 160.0);
        y += h + 20.0;
        let b = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(cw, 52.0));
        if skew_button(ui, b, i18n::tr("DAR PERMISO"), ORANGE, INK, dela(16.0), Id::new("fd_perm")).clicked() {
            if let Err(e) = crate::platform::ask_files_permission() {
                app.toast(tf!("No se pudo abrir Ajustes: {e}", "Couldn't open Settings: {e}"), t);
            }
            app.files_ok.0 = -10.0;
        }
        p.text(Pos2::new(x0, b.bottom() + 14.0), Align2::LEFT_TOP, i18n::tr("Panel solo lee: no borra ni cambia nada."), body(12.0), INK);
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(800));
        return;
    }

    // dónde estamos
    let here = app.folder.clone();
    let shown = here.to_string_lossy().replace("/storage/emulated/0", i18n::tr("Teléfono"));
    let (h, _) = paragraph(&p, Pos2::new(x0, y), &shown, 13.0, cw, 40.0);
    y += h + 8.0;
    // se lee la carpeta una vez (y de nuevo cada tanto por si bajaste algo), no en cada cuadro
    let stale = app.folder_list.as_ref().is_none_or(|(p, _, _, at)| *p != here || t - at > 3.0);
    if stale && !app.folder_busy {
        app.folder_busy = true;
        app.jobs.send(crate::jobs::Job::Folder { dir: here.clone() });
    }
    // (la lista llega de fondo: mientras tanto no se muestra la de la carpeta anterior)
    let ready = app.folder_list.as_ref().is_some_and(|(p, ..)| *p == here);
    let (dirs, books) = app.folder_list.as_ref().filter(|_| ready).map(|(_, d, b, _)| (d.clone(), *b)).unwrap_or_default();
    let e = if ready { ease_out(((t - app.folder_at) / 0.26) as f32) } else { 0.0 };
    if ready && e < 1.0 {
        ui.ctx().request_repaint();
    }
    let info = if !ready { "…".to_string() } else if books > 0 { tf!("{books} archivos para leer acá", "{books} files to read here") } else { i18n::tr("Elegí la carpeta que tiene una carpeta por manga (o los archivos sueltos).").to_string() };
    let (h, _) = paragraph(&p, Pos2::new(x0, y), &info, 12.0, cw, 40.0);
    y += h + 12.0;
    // usar esta
    let already = app.store.local_dirs.iter().any(|d| std::path::Path::new(d) == here);
    let ub = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(cw, 50.0));
    if already {
        skew_box(&p, ub, 10.0, INK, Stroke::NONE);
        p.text(ub.center(), Align2::CENTER_CENTER, i18n::tr("✓ YA ESTÁ EN TU BIBLIOTECA"), dela(13.0), WHITE);
    } else if skew_button(ui, ub, i18n::tr("USAR ESTA CARPETA"), ORANGE, INK, dela(15.0), Id::new("fd_use")).clicked() {
        app.store.local_dirs.push(here.to_string_lossy().to_string());
        app.dirty = true;
        app.scan_local();
        app.toast(i18n::tr("Buscando tus mangas…"), t);
        app.back();
        return;
    }
    y = ub.bottom() + 16.0;

    // la lista: arriba + subcarpetas
    let list = Rect::from_min_max(Pos2::new(r.left(), y), r.max);
    let mut go: Option<std::path::PathBuf> = None;
    let up = here.parent().map(|p| p.to_path_buf()).filter(|_| here != std::path::Path::new("/storage/emulated/0") || !cfg!(target_os = "android"));
    ui.scope_builder(egui::UiBuilder::new().max_rect(list), |ui| {
        egui::ScrollArea::vertical().id_salt(("fd_list", shown.clone())).auto_shrink([false, false]).show(ui, |ui| {
            let n = dirs.len() + up.is_some() as usize;
            let (area, _) = ui.allocate_exact_size(Vec2::new(w, n as f32 * 54.0 + 20.0), egui::Sense::hover());
            ui.multiply_opacity(e);
            let area = area.translate(Vec2::new(36.0 * (1.0 - e), 0.0));
            let p = ui.painter().clone();
            let clip = ui.clip_rect();
            let mut k = 0;
            let mut row = |ui: &mut egui::Ui, label: String, target: std::path::PathBuf, upward: bool| {
                let rr = Rect::from_min_size(Pos2::new(area.left() + 16.0, area.top() + k as f32 * 54.0), Vec2::new(w - 32.0, 46.0));
                k += 1;
                if !clip.intersects(rr) {
                    return;
                }
                let resp = ui.interact(rr, Id::new(("fd_row", &label, upward)), egui::Sense::click());
                let rr = rr.translate(Vec2::splat(2.5 * sink(ui, &resp)));
                skew_box(&p, rr, 7.0, if upward { MENU2 } else { WHITE }, Stroke::new(2.0, INK));
                icon(&p, Pos2::new(rr.left() + 26.0, rr.center().y), if upward { "back" } else { "folder" }, 20.0);
                let g = p.layout_no_wrap(label, body(14.0), INK);
                p.with_clip_rect(rr.shrink(4.0)).galley(Pos2::new(rr.left() + 50.0, rr.center().y - g.size().y / 2.0), g, INK);
                if resp.clicked() {
                    go = Some(target);
                }
            };
            if let Some(u) = &up {
                row(ui, i18n::tr("Subir").to_string(), u.clone(), true);
            }
            for d in &dirs {
                let name = d.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                row(ui, name, d.clone(), false);
            }
            if dirs.is_empty() && ready {
                p.text(Pos2::new(area.left() + 20.0, area.top() + k as f32 * 54.0 + 8.0), Align2::LEFT_TOP, i18n::tr("No hay más carpetas adentro."), body(13.0), INK);
            }
        });
    });
    if let Some(g) = go {
        app.folder = g;
    }
}
