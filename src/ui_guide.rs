//! Primeros pasos: aparece la primera vez que se abre Panel (y después desde F3).
//! Cada paso dice qué hacer en frases cortas, muestra si ya está hecho y lleva a donde se hace.
use crate::i18n;
use crate::theme::*;
use crate::App;
use eframe::egui::{self, Align2, Color32, Id, Pos2, Rect, Shape, Stroke, Vec2};

const GREEN: Color32 = Color32::from_rgb(0x1f, 0xb8, 0x5a);

struct Step {
    title: &'static str,
    need: bool,
    done: bool,
    lines: Vec<String>,
    /// (texto, pestaña de F3 a la que lleva)
    go: Option<(&'static str, usize)>,
}

impl App {
    pub fn open_guide(&mut self) {
        self.settings_open = false;
        self.guide_open = true;
        self.guide_time = self.time();
    }

    fn guide_steps(&self) -> Vec<Step> {
        let has_src = !crate::sources::installed().is_empty();
        let one_click = !crate::sources::panel_repo().is_empty();
        let src_lines = if one_click {
            vec![
                i18n::tr("Panel no trae sitios adentro: cada uno es una \"fuente\" que instalás con un clic.").to_string(),
                i18n::tr("MangaDex tiene mucho en español (elegís el idioma en Fuentes). WeebCentral es en inglés.").to_string(),
                i18n::tr("La primera que instales queda como principal. Si conseguís otro repositorio, pegalo en IR A FUENTES.").to_string(),
            ]
        } else {
            vec![
                i18n::tr("Panel no trae sitios adentro: cada uno es una \"fuente\" que instalás vos.").to_string(),
                i18n::tr("Tocá IR A FUENTES y pegá el link del repositorio (el de GitHub sirve tal cual) o elegí su carpeta.").to_string(),
                i18n::tr("Al lado de la fuente que quieras, tocá INSTALAR. La primera queda como principal.").to_string(),
            ]
        };
        vec![
            Step { title: i18n::tr("Instalá una fuente"), need: true, done: has_src, lines: src_lines, go: Some((i18n::tr("IR A FUENTES"), 5)) },
            Step {
                title: i18n::tr("Tus mangas bajados"),
                need: false,
                done: !self.store.library_dirs.is_empty(),
                lines: vec![
                    i18n::tr("Si ya tenés mangas en la compu (carpetas, .cbz, .zip o .pdf), sumá esa carpeta.").to_string(),
                    i18n::tr("Panel arma la biblioteca solo, con portadas y capítulos en orden.").to_string(),
                ],
                go: Some((i18n::tr("ELEGIR CARPETA"), 4)),
            },
            Step {
                title: "AniList",
                need: false,
                done: !self.store.anilist_token.is_empty(),
                lines: vec![
                    i18n::tr("Guarda por dónde vas, tus notas y favoritos (cuenta gratis en anilist.co).").to_string(),
                    i18n::tr("Tocá CONECTAR CON ANILIST: se abre el navegador, entrá y tocá Authorize.").to_string(),
                    i18n::tr("Volvé a Panel: queda conectado solo. Con IMPORTAR MI LISTA traés lo que ya seguís.").to_string(),
                ],
                go: Some((i18n::tr("IR A CUENTAS"), 2)),
            },
            Step {
                title: i18n::tr("Música"),
                need: false,
                done: crate::music::ytdlp_path().exists() || !self.store.music_local_dirs.is_empty() || !self.store.spotify_refresh.is_empty(),
                lines: vec![
                    i18n::tr("Suena de fondo mientras leés. Usá las fuentes que quieras; arriba del panel de música cambiás entre ellas.").to_string(),
                    i18n::tr("TU MÚSICA: en F3 › Música › TU MÚSICA tocá AGREGAR CARPETA y elegí dónde tenés tus mp3.").to_string(),
                    i18n::tr("YOUTUBE: tocá DESCARGAR yt-dlp (programa libre que busca y baja el audio). Para tus playlists, elegí el navegador donde entraste a YouTube.").to_string(),
                    i18n::tr("SPOTIFY (hace falta Premium): en F3 › Música › SPOTIFY seguí los 3 pasos; Panel maneja tu app de Spotify.").to_string(),
                ],
                go: Some((i18n::tr("IR A MÚSICA"), 3)),
            },
            Step {
                title: i18n::tr("Atajos que conviene saber"),
                need: false,
                done: true,
                lines: vec![
                    i18n::tr("F3 ajustes · Ctrl+F buscar · F11 pantalla completa · Esc volver.").to_string(),
                    i18n::tr("En el lector: rueda o flechas para pasar, Ctrl+rueda zoom, F1 música.").to_string(),
                ],
                go: None,
            },
        ]
    }

    pub fn guide_ui(&mut self, ui: &mut egui::Ui) {
        let t = self.time();
        let full = ui.max_rect();
        let a = ease_out(((t - self.guide_time) / 0.35) as f32);
        // tapa lo de abajo (y no deja hacer clic a través)
        let _ = ui.interact(full, Id::new("guide_bg"), egui::Sense::click_and_drag());
        let p = ui.painter_at(full);
        p.rect_filled(full, 0.0, alpha(BG, a));
        animated_bg(&p, full, t as f32, ORANGE);
        p.rect_filled(full, 0.0, alpha(Color32::from_rgb(0xf4, 0xf4, 0xf4), 0.55 * a));

        let col_w = (full.width() - 80.0).min(780.0);
        let col_x = full.center().x - col_w / 2.0 + (1.0 - a) * 60.0;
        // título en franja diagonal
        let ang: f32 = -4.0f32.to_radians();
        let (u, v) = (Vec2::new(ang.cos(), ang.sin()), Vec2::new(-ang.sin(), ang.cos()));
        let small = full.height() < 760.0;
        let c0 = Pos2::new(full.center().x, full.top() + if small { 58.0 } else { 78.0 });
        let band = |dy: f32| -> Vec<Pos2> {
            let (hw, hh) = (col_w / 2.0 + 140.0, if small { 32.0 } else { 40.0 });
            let o = Vec2::new(0.0, dy);
            vec![c0 - u * hw - v * hh + o, c0 + u * hw - v * hh + o, c0 + u * hw + v * hh + o, c0 - u * hw + v * hh + o]
        };
        p.add(Shape::convex_polygon(band(9.0), ORANGE, Stroke::NONE));
        p.add(Shape::convex_polygon(band(0.0), INK, Stroke::NONE));
        let g = p.layout_no_wrap(i18n::tr("PRIMEROS PASOS").to_string(), dela(if small { 30.0 } else { 40.0 }), WHITE);
        let along = (col_x + 10.0 - c0.x) / ang.cos();
        let tl = c0 + u * along - v * (g.size().y / 2.0 + 8.0);
        p.add(egui::epaint::TextShape::new(tl, g, WHITE).with_angle(ang));

        let steps = self.guide_steps();
        let need_left = steps.iter().filter(|s| s.need && !s.done).count();
        let sub = if need_left > 0 { i18n::tr("Para leer online te falta el paso 1. Lo demás es opcional y se puede hacer cuando quieras.") } else { i18n::tr("Ya podés leer. Lo demás es opcional: hacelo cuando quieras.") };
        let top = full.top() + if small { 128.0 } else { 168.0 };
        let gsub = p.layout(sub.to_string(), body(15.0), INK, col_w);
        p.galley(Pos2::new(col_x, top), gsub, INK);

        // tarjetas (con scroll si no entran)
        let foot_h = 70.0;
        let area = Rect::from_min_max(Pos2::new(col_x - 10.0, top + 34.0), Pos2::new(col_x + col_w + 40.0, full.bottom() - foot_h));
        let mut go_tab: Option<usize> = None;
        let mut install: Option<String> = None;
        let one_click = !crate::sources::panel_repo().is_empty();
        let installed: Vec<String> = crate::sources::installed().into_iter().map(|s| s.id).collect();
        let busy = self.src_busy.clone();
        let lang_now = self.store.lang.clone();
        let mut pick_lang: Option<&str> = None;
        ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
            egui::ScrollArea::vertical().id_salt("guide").auto_shrink([false, false]).show(ui, |ui| {
                ui.add_space(8.0);
                // idioma (en los dos idiomas, para que cualquiera lo encuentre)
                let (lr, _) = ui.allocate_exact_size(Vec2::new(col_w, 58.0), egui::Sense::hover());
                ui.painter().text(Pos2::new(lr.left() + 4.0, lr.center().y), Align2::LEFT_CENTER, "IDIOMA · LANGUAGE", dela(16.0), INK);
                for (k, (code, name)) in i18n::LANGS.iter().enumerate() {
                    let b = Rect::from_min_size(Pos2::new(lr.left() + 260.0 + k as f32 * 170.0, lr.top() + 8.0), Vec2::new(156.0, 40.0));
                    let on = lang_now == *code || (lang_now.is_empty() && k == 0);
                    if skew_button(ui, b, name, if on { ORANGE } else { WHITE }, INK, dela(14.0), Id::new(("guide_lang", k))).clicked() {
                        pick_lang = Some(code);
                    }
                }
                ui.add_space(10.0);
                for (k, s) in steps.iter().enumerate() {
                    let text_w = col_w - 96.0 - 24.0;
                    let lay: Vec<_> = s.lines.iter().enumerate().map(|(i, l)| ui.painter().layout(format!("{}  {}", ["·", "·", "·", "·"][i.min(3)], l), body(14.0), INK, text_w - 10.0)).collect();
                    let lines_h: f32 = lay.iter().map(|g| g.size().y + 6.0).sum();
                    let h = 58.0 + lines_h + if s.go.is_some() { 52.0 } else { 10.0 };
                    let (r, _) = ui.allocate_exact_size(Vec2::new(col_w, h + 18.0), egui::Sense::hover());
                    let card = Rect::from_min_size(r.min + Vec2::new(10.0, 0.0), Vec2::new(col_w, h));
                    let p = ui.painter();
                    p.rect_filled(card.translate(Vec2::splat(8.0)), 0.0, INK);
                    p.rect_filled(card, 0.0, WHITE);
                    p.rect_stroke(card, 0.0, Stroke::new(3.0, INK), egui::StrokeKind::Inside);
                    // número grande hueco, se llena si está hecho
                    let num = format!("{}", k + 1);
                    let nc = Pos2::new(card.left() + 48.0, card.top() + 44.0);
                    let ng = p.layout_no_wrap(num.clone(), dela(58.0), INK);
                    let npos = nc - ng.size() / 2.0;
                    if s.done {
                        p.galley(npos + Vec2::splat(4.0), p.layout_no_wrap(num.clone(), dela(58.0), INK), INK);
                        p.galley(npos, p.layout_no_wrap(num, dela(58.0), if s.need { ORANGE } else { GREEN }), INK);
                    } else {
                        for d in [Vec2::new(-1.5, 0.0), Vec2::new(1.5, 0.0), Vec2::new(0.0, -1.5), Vec2::new(0.0, 1.5)] {
                            p.galley(npos + d, p.layout_no_wrap(num.clone(), dela(58.0), INK), INK);
                        }
                        p.galley(npos, p.layout_no_wrap(num, dela(58.0), WHITE), INK);
                    }
                    let tx = card.left() + 96.0;
                    p.text(Pos2::new(tx, card.top() + 20.0), Align2::LEFT_TOP, s.title, dela(22.0), INK);
                    // estado
                    let (chip, fill, fg) = if s.done && s.go.is_some() {
                        (i18n::tr("✓ LISTO"), GREEN, WHITE)
                    } else if s.done {
                        ("", WHITE, INK)
                    } else if s.need {
                        (i18n::tr("FALTA"), ORANGE, INK)
                    } else {
                        (i18n::tr("OPCIONAL"), WHITE, INK)
                    };
                    if !chip.is_empty() {
                        let cw = chip.chars().count() as f32 * 8.5 + 26.0;
                        let cr = Rect::from_min_size(Pos2::new(card.right() - cw - 16.0, card.top() + 18.0), Vec2::new(cw, 26.0));
                        skew_box(p, cr, 8.0, fill, Stroke::new(2.0, INK));
                        p.text(cr.center(), Align2::CENTER_CENTER, chip, body(12.0), fg);
                    }
                    let mut y = card.top() + 58.0;
                    for g in lay {
                        let gh = g.size().y;
                        p.galley(Pos2::new(tx, y), g, INK);
                        y += gh + 6.0;
                    }
                    if let Some((label, tab)) = s.go {
                        let mut bx = tx;
                        if k == 0 && one_click {
                            for (id, name, _) in crate::sources::SUGGESTED {
                                let have = installed.iter().any(|i| i == id);
                                let lab = if busy.as_deref() == Some(*id) { format!("{} …", name.to_uppercase()) } else if have { format!("✓ {}", name.to_uppercase()) } else { format!("+ {}", name.to_uppercase()) };
                                let w = lab.chars().count() as f32 * 9.0 + 40.0;
                                let b = Rect::from_min_size(Pos2::new(bx, y + 8.0), Vec2::new(w, 36.0));
                                if skew_button(ui, b, &lab, if have { WHITE } else { ORANGE }, INK, body(14.0), Id::new(("guide_sug", *id))).clicked() && !have && busy.is_none() {
                                    install = Some(id.to_string());
                                }
                                bx += w + 14.0;
                            }
                        }
                        let w = label.chars().count() as f32 * 9.0 + 44.0;
                        let b = Rect::from_min_size(Pos2::new(bx, y + 8.0), Vec2::new(w, 36.0));
                        let strong = s.need && !s.done && !one_click;
                        if skew_button(ui, b, &format!("{label} →"), if strong { ORANGE } else { WHITE }, INK, body(14.0), Id::new(("guide_go", k))).clicked() {
                            go_tab = Some(tab);
                        }
                    }
                }
                ui.add_space(12.0);
            });
        });
        // pie
        let fy = full.bottom() - foot_h / 2.0;
        if let Some(code) = pick_lang {
            self.store.lang = code.to_string();
            i18n::set(code);
            self.mark_dirty();
        }
        let label = if need_left > 0 { i18n::tr("SEGUIR SIN ESTO") } else { i18n::tr("EMPEZAR") };
        let b = Rect::from_min_size(Pos2::new(col_x + 10.0, fy - 22.0), Vec2::new(label.chars().count() as f32 * 14.5 + 50.0, 44.0));
        if skew_button(ui, b, label, if need_left > 0 { WHITE } else { ORANGE }, INK, dela(17.0), Id::new("guide_done")).clicked() {
            self.close_guide();
        }
        p.text(Pos2::new(b.right() + 26.0, fy), Align2::LEFT_CENTER, i18n::tr("Volvé a verla cuando quieras en F3 › PRIMEROS PASOS"), body(13.0), INK);
        if let Some(id) = install {
            self.install_suggested(&id);
        }
        if let Some(tab) = go_tab {
            self.guide_open = false;
            self.guide_back = true;
            self.open_settings_tab(tab);
        }
    }

    pub fn close_guide(&mut self) {
        self.guide_open = false;
        self.guide_back = false;
        if !self.store.guide_seen {
            self.store.guide_seen = true;
            self.save_now();
        }
    }
}
