//! Ficha del manga en el menú de la derecha: sinopsis, datos y estado de AniList sin abrirlo.
use crate::i18n::{self, tf};
use crate::loader::Job;
use crate::net::WcItem;
use crate::theme::*;
use crate::ui_library::{genero_es, ESTADOS};
use crate::App;
use eframe::egui::{self, Align2, Color32, Id, Pos2, Rect, Shape, Stroke, Vec2};

pub struct Ficha {
    /// Clave de la serie en tu biblioteca, o la dirección de WeebCentral.
    pub key: String,
    /// Si todavía no está en tu biblioteca: el resultado de WeebCentral.
    pub web: Option<WcItem>,
    pub time: f64,
    pub more: bool,
}

impl App {
    /// En Explorar la ficha se abre adentro (una columna al lado del catálogo) y el menú queda a la vista.
    pub fn ficha_inline(&self) -> bool {
        self.lib.explore && self.screen == crate::Screen::Library && !self.music_open
    }

    pub fn aside_target(&self) -> f32 {
        if (self.ficha.is_some() && self.screen != crate::Screen::Reader) || self.music_open {
            420.0
        } else if self.rail_mode() && self.screen != crate::Screen::Reader {
            if self.rail_expanded() { 214.0 } else { 70.0 }
        } else if self.store.menu_open {
            300.0
        } else {
            48.0
        }
    }

    pub fn open_ficha(&mut self, key: String, web: Option<WcItem>) {
        if self.ficha.as_ref().is_some_and(|f| f.key == key) {
            return;
        }
        let t = self.time();
        if !self.details.contains_key(&key) {
            let title = self.series.iter().find(|s| s.key == key).map(|s| s.title.clone()).or_else(|| web.as_ref().map(|w| w.title.clone())).unwrap_or_default();
            let url = if key.starts_with("http") { Some(key.clone()) } else { None };
            self.details.insert(key.clone(), None);
            self.loader.send(Job::Details { key: key.clone(), ani: self.ani_id(&key), url, title });
        }
        self.ficha = Some(Ficha { key, web, time: t, more: false });
        self.music_open = false;
    }

    pub fn ficha_panel(&mut self, ui: &mut egui::Ui, p: &egui::Painter, r: Rect, t: f64) {
        let Some(f) = self.ficha.as_ref() else { return };
        let key = f.key.clone();
        let web = f.web.clone();
        let more = f.more;
        let a = ease_out(((t - f.time) / 0.35) as f32);
        let r = r.translate(Vec2::new((1.0 - a) * 60.0, 0.0));
        let si = self.series.iter().position(|s| s.key == key);
        let det = self.details.get(&key).cloned().flatten();
        let d = det.as_ref().and_then(|x| x.as_ref().ok()).cloned();

        // arriba: volver al menú / cerrar
        let back = Rect::from_min_size(r.min, Vec2::new(190.0, 30.0));
        p.text(back.left_center(), Align2::LEFT_CENTER, if self.ficha_inline() { i18n::tr("‹ volver a los géneros") } else { i18n::tr("‹ volver al menú") }, body(13.0), INK);
        let xb = Rect::from_min_size(Pos2::new(r.right() - 36.0, r.top() - 3.0), Vec2::splat(36.0));
        p.rect_filled(xb, 0.0, INK);
        p.text(xb.center(), Align2::CENTER_CENTER, "✕", body(15.0), WHITE);
        if ui.interact(back, Id::new("f_back"), egui::Sense::click()).clicked() || ui.interact(xb, Id::new("f_x"), egui::Sense::click()).clicked() {
            self.ficha = None;
            return;
        }

        // portada + título + datos
        let mut y = r.top() + 46.0;
        let cr = Rect::from_min_size(Pos2::new(r.left() + 8.0, y), Vec2::new(128.0, 182.0));
        let pts = skew_points(cr, 18.0);
        p.add(Shape::convex_polygon(pts.iter().map(|q| *q + Vec2::splat(5.0)).collect(), INK, Stroke::NONE));
        let cover_tex = match si {
            Some(i) => self.covers.get(i).and_then(|c| c.as_ref()).map(|c| (c.tex.id(), c.tex.size_vec2())),
            None => web.as_ref().and_then(|w| self.url_texture(&w.cover)),
        };
        match cover_tex {
            Some((id, size)) => image_quad_in(p, id, size, [pts[0], pts[1], pts[2], pts[3]], cr, WHITE, MENU2),
            None => {
                p.add(Shape::convex_polygon(pts.clone(), MENU2, Stroke::NONE));
            }
        }
        p.add(Shape::closed_line(pts, Stroke::new(3.0, INK)));
        let tx = cr.right() + 18.0;
        let tw = r.right() - tx;
        let title = si.map(|i| self.series[i].title.clone()).or_else(|| web.as_ref().map(|w| w.title.clone())).unwrap_or_default();
        let g = p.layout(title, dela(22.0), INK, tw);
        let th = g.size().y.min(84.0);
        p.galley(Pos2::new(tx, y), g, INK);
        let mut ty = y + th + 8.0;
        if let Some(d) = &d {
            let mut meta = vec![];
            if !d.kind.is_empty() {
                meta.push(d.kind.clone());
            }
            if let Some(yr) = d.year {
                meta.push(yr.to_string());
            }
            let caps = d.chapters.map(|c| c as usize).or(si.map(|i| self.series[i].chapters.len()));
            if let Some(c) = caps {
                meta.push(tf!("{c} caps", "{c} chs"));
            }
            if !d.status.is_empty() {
                meta.push(d.status.clone());
            }
            let mg = p.layout(meta.join(" · "), body(13.0), INK, tw);
            ty += mg.size().y + 6.0;
            p.galley(Pos2::new(tx, ty - mg.size().y - 6.0), mg, INK);
            // géneros como etiquetas
            let mut gx = tx;
            for gname in d.genres.iter().take(6) {
                let label = genero_es(gname).to_string();
                let w = label.chars().count() as f32 * 7.0 + 16.0;
                if gx + w > r.right() {
                    gx = tx;
                    ty += 24.0;
                }
                let gr = Rect::from_min_size(Pos2::new(gx, ty), Vec2::new(w, 20.0));
                skew_box(p, gr, 6.0, INK, Stroke::NONE);
                p.text(gr.center(), Align2::CENTER_CENTER, label, body(11.0), WHITE);
                gx += w + 6.0;
            }
            ty += 30.0;
            if let Some(sc) = d.score {
                p.text(Pos2::new(tx, ty), Align2::LEFT_TOP, tf!("★ media AniList {sc}%", "★ AniList average {sc}%"), body(12.0), INK);
            }
        }
        y = cr.bottom().max(ty + 20.0) + 18.0;

        // sinopsis: ocupa solo el lugar que deja lo de abajo (estado y botón), así no se pisan
        let main_top = r.bottom() - 56.0;
        let below = match si {
            None => 60.0,
            Some(_) if more => 0.0,
            Some(_) => if self.ani_logged() { 262.0 } else { 70.0 },
        };
        let room = (main_top - below - y - 34.0).max(44.0);
        let syn_max = if more { (main_top - y - 40.0).max(60.0) } else { room.min(150.0) };
        match &det {
            None => {
                p.text(Pos2::new(r.left(), y), Align2::LEFT_TOP, i18n::tr("buscando la sinopsis…"), body(14.0), INK);
                y += 30.0;
            }
            Some(Err(e)) => {
                let g = p.layout(tf!("Sin sinopsis: {e}", "No synopsis: {e}"), body(13.0), INK, r.width());
                y += g.size().y + 14.0;
                p.galley(Pos2::new(r.left(), y - g.size().y - 14.0), g, INK);
            }
            Some(Ok(d)) => {
                let txt = if d.synopsis.is_empty() { i18n::tr("Este manga no tiene sinopsis cargada.").to_string() } else { d.synopsis.clone() };
                let g = p.layout(txt, body(14.0), INK, r.width() - 6.0);
                let full = g.size().y;
                let shown = full.min(syn_max);
                let clip = Rect::from_min_size(Pos2::new(r.left(), y), Vec2::new(r.width(), shown));
                p.with_clip_rect(clip).galley(clip.min, g, INK);
                y += shown + 4.0;
                if full > syn_max || more {
                    let mr = Rect::from_min_size(Pos2::new(r.left(), y), Vec2::new(80.0, 20.0));
                    p.text(mr.left_center(), Align2::LEFT_CENTER, if more { i18n::tr("menos ▲") } else { i18n::tr("más… ▼") }, body(13.0), ORANGE);
                    if ui.interact(mr, Id::new("f_more"), egui::Sense::click()).clicked() {
                        if let Some(f) = self.ficha.as_mut() {
                            f.more = !f.more;
                        }
                    }
                    y += 22.0;
                }
            }
        }
        y += 10.0;

        // abajo: botón principal
        let main_b = Rect::from_min_max(Pos2::new(r.left(), r.bottom() - 56.0), Pos2::new(r.right() - 8.0, r.bottom() - 4.0));

        match si {
            None => {
                // todavía no está en tu biblioteca
                let msg = i18n::tr("Agregalo a tu biblioteca para leerlo y marcar su estado en AniList.");
                let g = p.layout(msg.to_string(), body(13.0), INK, r.width());
                p.galley(Pos2::new(r.left(), y), g, INK);
                if skew_button(ui, main_b, i18n::tr("+ AGREGAR A MI BIBLIOTECA"), ORANGE, INK, dela(17.0), Id::new("f_add")).clicked() {
                    if let Some(w) = web {
                        self.add_web(&w);
                        if let Some(f) = self.ficha.as_mut() {
                            f.web = None;
                        }
                    }
                }
            }
            Some(i) => {
                let entry = self.ani_entry(&key);
                let logged = self.ani_logged();
                if y + 260.0 > main_b.top() && !more {
                    y = y.min(main_b.top() - 260.0);
                }
                if !more {
                    text(p, Pos2::new(r.left(), y), Align2::LEFT_TOP, i18n::tr("ESTADO EN ANILIST"), dela(14.0), INK);
                    y += 26.0;
                    if !logged {
                        p.text(Pos2::new(r.left(), y), Align2::LEFT_TOP, i18n::tr("Conectá tu cuenta en F3 › Cuentas"), body(13.0), INK);
                    } else {
                        let cur = entry.as_ref().map(|e| e.status.clone()).unwrap_or_default();
                        let bw = (r.width() - 18.0) / 2.0;
                        for (k, (name, code, col)) in ESTADOS.iter().enumerate() {
                            let name = crate::i18n::tr(name);
                            let on = cur == *code;
                            let br = Rect::from_min_size(Pos2::new(r.left() + (k % 2) as f32 * (bw + 10.0), y + (k / 2) as f32 * 40.0), Vec2::new(bw, 32.0));
                            if on {
                                skew_box(p, br.translate(Vec2::splat(4.0)), 10.0, INK, Stroke::NONE);
                            }
                            let label = if on { format!("✓ {name}") } else { name.to_string() };
                            if skew_button(ui, br, &label, if on { *col } else { WHITE }, INK, dela(12.0), Id::new(("f_st", k))).clicked() && !on {
                                self.ani_update(&key, Some(code), None, None);
                            }
                        }
                        y += 3.0 * 40.0 + 6.0;
                        // nota
                        text(p, Pos2::new(r.left(), y), Align2::LEFT_TOP, i18n::tr("TU NOTA"), dela(14.0), INK);
                        let score = entry.as_ref().map(|e| e.score).unwrap_or(0);
                        for k in 0..10 {
                            let br = Rect::from_min_size(Pos2::new(r.left() + 100.0 + k as f32 * 20.0, y - 2.0), Vec2::new(16.0, 22.0));
                            let resp = ui.interact(br, Id::new(("f_sc", k)), egui::Sense::click());
                            let lit = (k as i64) < score || resp.hovered();
                            skew_box(p, br, 5.0, if lit { YELLOW } else { WHITE }, Stroke::new(2.0, INK));
                            if resp.clicked() {
                                self.ani_update(&key, None, None, Some(k as i64 + 1));
                            }
                        }
                        p.text(Pos2::new(r.right() - 6.0, y + 9.0), Align2::RIGHT_CENTER, format!("{score}/10"), dela(15.0), INK);
                        y += 36.0;
                        // progreso
                        text(p, Pos2::new(r.left(), y + 4.0), Align2::LEFT_TOP, i18n::tr("PROGRESO"), dela(14.0), INK);
                        let prog = entry.as_ref().map(|e| e.progress).unwrap_or(0);
                        let total = self.series[i].chapters.len();
                        let mb = Rect::from_min_size(Pos2::new(r.left() + 120.0, y), Vec2::splat(30.0));
                        let pb = Rect::from_min_size(Pos2::new(r.right() - 40.0, y), Vec2::splat(30.0));
                        if skew_button(ui, mb, "−", WHITE, INK, dela(14.0), Id::new("f_pm")).clicked() && prog > 0 {
                            self.ani_update(&key, None, Some(prog - 1), None);
                        }
                        p.text(Pos2::new((mb.right() + pb.left()) / 2.0, y + 15.0), Align2::CENTER_CENTER, format!("{prog} / {total}"), dela(18.0), INK);
                        if skew_button(ui, pb, "+", WHITE, INK, dela(14.0), Id::new("f_pp")).clicked() {
                            self.ani_update(&key, None, Some(prog + 1), None);
                        }
                    }
                }
                // seguir leyendo
                let s = &self.series[i];
                let label = match self.store.progress.get(&s.key) {
                    Some(pr) => {
                        let c = pr.chapter.min(s.chapters.len().saturating_sub(1));
                        tf!("▶ SEGUIR · EP.{}", "▶ CONTINUE · EP.{}", s.chapters[c].number(c))
                    }
                    None => i18n::tr("▶ EMPEZAR A LEER").to_string(),
                };
                skew_box(p, main_b.translate(Vec2::splat(6.0)), 16.0, INK, Stroke::NONE);
                if skew_button(ui, main_b, &label, ORANGE, INK, dela(19.0), Id::new("f_read")).clicked() {
                    self.ficha = None;
                    self.continue_series(i);
                }
            }
        }
        let _ = Color32::TRANSPARENT;
    }
}
