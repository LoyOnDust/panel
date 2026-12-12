//! Lector P: número gigante del episodio y la franja diagonal con el reproductor (Ronda 19).
//! La franja va por detrás de la columna de páginas; lo que lleva escrito va por delante.
//! Reposo: carátula, ecualizador, tema, tiempo y volumen a la izquierda; "sigue" y EP/página a la derecha.
//! Mouse encima: engorda, aparecen los controles y la línea del tema se vuelve barra para saltar.
//! Automático: en la punta derecha un círculo que se llena hasta pasar de página.
use crate::i18n::{self, tf};
use crate::music::fmt_secs;
use crate::theme::*;
use crate::App;
use eframe::egui::{self, epaint::TextShape, Align2, Color32, FontId, Id, Painter, Pos2, Rect, Shape, Stroke, Vec2};

const ANG: f32 = -14.0 * std::f32::consts::PI / 180.0;

pub struct Band {
    c: Pos2,
    u: Vec2,
    v: Vec2,
    pub hh: f32,
}

impl Band {
    pub fn new(main: Rect, hov: f32) -> Self {
        let c = Pos2::new(main.left() + main.width() * 0.53, main.top() + main.height() * 0.69);
        Band { c, u: Vec2::new(ANG.cos(), ANG.sin()), v: Vec2::new(-ANG.sin(), ANG.cos()), hh: 60.0 + 10.0 * hov }
    }
    fn pt(&self, s: f32, n: f32) -> Pos2 {
        self.c + self.u * s + self.v * n
    }
    pub fn local(&self, q: Pos2) -> (f32, f32) {
        let d = q - self.c;
        (d.dot(self.u), d.dot(self.v))
    }
    /// Posición sobre la franja que cae en la x de pantalla dada (sobre el eje).
    fn s_at(&self, x: f32) -> f32 {
        (x - self.c.x) / self.u.x
    }
    fn quad(&self, s0: f32, n0: f32, s1: f32, n1: f32) -> Vec<Pos2> {
        vec![self.pt(s0, n0), self.pt(s1, n0), self.pt(s1, n1), self.pt(s0, n1)]
    }
    /// Caja inclinada (como skew_box) dentro de la franja.
    fn skew(&self, s0: f32, n0: f32, s1: f32, n1: f32, k: f32) -> Vec<Pos2> {
        vec![self.pt(s0 + k, n0), self.pt(s1 + k, n0), self.pt(s1, n1), self.pt(s0, n1)]
    }
    fn fill(&self, p: &Painter, pts: Vec<Pos2>, c: Color32, st: Stroke) {
        p.add(Shape::convex_polygon(pts, c, st));
    }
    /// Cuadrado centrado en (s,n) y girado un poco más (carátula).
    fn square(&self, s: f32, n: f32, half: f32, extra: f32) -> [Pos2; 4] {
        let (cs, sn) = (extra.cos(), extra.sin());
        let r = |x: f32, y: f32| self.pt(s + x * cs - y * sn, n + x * sn + y * cs);
        [r(-half, -half), r(half, -half), r(half, half), r(-half, half)]
    }
    fn text(&self, p: &Painter, s: f32, n: f32, ax: f32, txt: &str, font: FontId, col: Color32) -> f32 {
        let g = p.layout_no_wrap(txt.to_string(), font, col);
        let sz = g.size();
        p.add(TextShape::new(self.pt(s - sz.x * ax, n - sz.y / 2.0), g, col).with_angle(ANG));
        sz.x
    }
    fn hit(&self, q: Option<Pos2>, s0: f32, n0: f32, s1: f32, n1: f32) -> bool {
        q.is_some_and(|q| {
            let (s, n) = self.local(q);
            s >= s0 && s <= s1 && n >= n0 && n <= n1
        })
    }
}

/// La línea del tema ocupa el tramo visible de la franja a la izquierda de las páginas.
fn left_ok_pre(lcut: f32, main: Rect) -> bool {
    lcut - main.left() > 90.0
}

fn prog_span(b: &Band, main: Rect, col_x: (f32, f32)) -> (f32, f32) {
    let a = b.s_at(main.left() + 12.0);
    let z = b.s_at(col_x.0.max(main.left() + 200.0) - 16.0) - (b.hh - 8.0) * 0.25;
    (a, z.max(a + 60.0))
}

fn short(s: &str, n: usize) -> String {
    if s.chars().count() > n { s.chars().take(n.saturating_sub(1)).collect::<String>() + "…" } else { s.to_string() }
}

impl App {
    /// ¿El mouse está sobre la franja (fuera de la columna de páginas y del menú)?
    pub fn band_hovered(&self, ui: &egui::Ui, main: Rect, menu_w: f32) -> bool {
        let Some(rd) = self.reader.as_ref() else { return false };
        let Some(q) = ui.input(|i| i.pointer.hover_pos()) else { return false };
        if q.x > main.right() - menu_w || (q.x > rd.col_x.0 && q.x < rd.col_x.1) {
            return false;
        }
        let b = Band::new(main, 0.0);
        let (_, n) = b.local(q);
        n.abs() < b.hh + 12.0
    }

    /// Fondo: número gigante hueco del episodio, la franja negra con su sombra naranja y la línea del tema.
    pub fn band_back(&mut self, ui: &egui::Ui, main: Rect, hov: f32) {
        let Some(rd) = self.reader.as_ref() else { return };
        let p = ui.painter_at(main);
        let epn = self.series[rd.series].chapters[rd.chapter].number(rd.chapter);
        let mut size = (main.height() / 900.0 * 300.0).clamp(160.0, 340.0) * if epn.chars().count() > 3 { 0.7 } else { 1.0 };
        // que no choque con la página: lo achicamos hasta que entre en el hueco (dejando el carril de la barrita)
        let lane_r = if rd.col_x.1 > rd.col_x.0 { rd.col_x.0 - 46.0 } else { main.right() };
        let w = p.layout_no_wrap(epn.clone(), dela(size), INK).size().x;
        let full_room = lane_r - (main.left() - size * 0.08);
        let mut bleed = size * 0.08;
        if w > full_room {
            // achicado: sin cortarse contra el borde de la ventana
            bleed = 0.0;
            let room = lane_r - (main.left() + 10.0);
            size *= (room / w).max(0.0);
        }
        if size < 40.0 {
            if let Some(rd) = self.reader.as_mut() {
                rd.num_rect = Rect::NOTHING;
            }
            return self.band_strip(ui, main, hov);
        }
        let pos0 = Pos2::new(if bleed > 0.0 { main.left() - bleed } else { main.left() + 10.0 }, main.top() + size * 0.02);
        let nr = outlined(&p, pos0, Align2::LEFT_TOP, &epn, dela(size), BG, INK, 3.0);
        // con el automático, el número se llena de naranja desde abajo:
        // timer = hasta la próxima pantalla · continuo = cuánto del capítulo llevás
        // el número se llena de naranja desde abajo con lo que llevás leído del capítulo (siempre)
        let f = rd.pct.clamp(0.0, 1.0);
        let f = ui.ctx().animate_value_with_time(Id::new("num_fill"), f, 0.25);
        if f > 0.01 {
            // la caja del texto incluye aire arriba y abajo: el relleno va sobre la parte con tinta
            let (top, bot) = (nr.top() + nr.height() * 0.18, nr.bottom() - nr.height() * 0.12);
            let cy = bot - (bot - top) * f;
            let pc = ui.painter_at(Rect::from_min_max(Pos2::new(nr.left() - 10.0, cy), Pos2::new(nr.right() + 10.0, nr.bottom() + 10.0)).intersect(main));
            pc.text(pos0, Align2::LEFT_TOP, &epn, dela(size), ORANGE);
            ui.ctx().request_repaint();
        }
        let num_rect = Rect::from_min_max(Pos2::new(nr.left().max(main.left()), nr.top() + nr.height() * 0.15), Pos2::new(nr.right(), nr.bottom() - nr.height() * 0.1));
        self.band_strip(ui, main, hov);
        if let Some(rd) = self.reader.as_mut() {
            rd.num_rect = num_rect;
        }
    }

    /// La franja negra con su sombra y la línea del tema.
    fn band_strip(&mut self, ui: &egui::Ui, main: Rect, hov: f32) {
        let Some(rd) = self.reader.as_ref() else { return };
        let p = ui.painter_at(main);
        let b = Band::new(main, hov);
        let (s0, s1) = (b.s_at(main.left()) - 200.0, b.s_at(main.right()) + 200.0);
        let shadow: Vec<Pos2> = b.quad(s0, -b.hh, s1, b.hh).into_iter().map(|q| q + Vec2::new(0.0, 10.0)).collect();
        b.fill(&p, shadow, ORANGE, Stroke::NONE);
        b.fill(&p, b.quad(s0, -b.hh, s1, b.hh), INK, Stroke::NONE);
        // línea del tema en el borde de abajo (al pasar el mouse se vuelve barra)
        let (pos, dur) = self.music.position();
        let (a, z) = prog_span(&b, main, rd.col_x);
        let th = 3.0 + 4.0 * hov;
        let ny = b.hh - 8.0;
        b.fill(&p, b.quad(a, ny - th, z, ny), alpha(WHITE, 0.18), Stroke::NONE);
        if dur > 0.0 {
            let f = (pos / dur).clamp(0.0, 1.0);
            let x = a + (z - a) * f;
            b.fill(&p, b.quad(a, ny - th, x, ny), WHITE, Stroke::NONE);
            b.fill(&p, b.square(x, ny - th / 2.0, 6.0, std::f32::consts::FRAC_PI_4).to_vec(), ORANGE, Stroke::new(2.0, WHITE));
        }
    }

    /// Lo escrito sobre la franja y sus controles.
    pub fn band_front(&mut self, ui: &egui::Ui, main: Rect, t: f64, hov: f32, menu_w: f32) {
        let Some(rd) = self.reader.as_ref() else { return };
        let (si, ci, auto, timer_next, col_x) = (rd.series, rd.chapter, rd.auto, rd.timer_next, rd.col_x);
        let n_pages = rd.len().max(1);
        let page_now = if self.store.vertical { (rd.vpos.floor().max(0.0) as usize).min(n_pages - 1) + 1 } else { rd.page.min(n_pages - 1) + 1 };
        let br = self.store.yt_browser.clone();
        let b = Band::new(main, hov);
        let ptr = ui.input(|i| i.pointer.hover_pos()).filter(|q| q.x < main.right() - menu_w);
        // lo de la izquierda no pisa la columna de páginas; lo de la derecha tampoco
        // sin hueco a un costado, ese costado no muestra nada (nunca encima de la página)
        let lcut = if col_x.1 > col_x.0 { col_x.0.max(main.left()) } else { main.left() + 200.0 };
        let rcut = if col_x.1 > col_x.0 { col_x.1.min(main.right()) } else { main.right() - 200.0 };
        let p = if left_ok_pre(lcut, main) { ui.painter_at(Rect::from_min_max(main.min, Pos2::new(lcut.max(main.left()), main.bottom()))) } else { ui.painter_at(Rect::NOTHING) };
        let pr = ui.painter_at(Rect::from_min_max(Pos2::new(rcut.min(main.right()), main.top()), main.max));
        let left_ok = lcut - main.left() > 90.0;
        let right_ok = main.right() - menu_w - rcut > 90.0;
        let clicked = ui.input(|i| i.pointer.primary_clicked());
        let mut hand = false;
        let cur = self.music.current().cloned();
        let playing = self.music.state() == 1;
        let (pos, dur) = self.music.position();
        // cambio de tema: la carátula nueva entra girando y empuja a la vieja
        let id = cur.as_ref().map(|c| c.id.clone()).unwrap_or_default();
        if id != self.band_track.0 {
            let old = self.music.queue.iter().find(|q| q.id == self.band_track.0).map(|q| q.thumb.clone()).unwrap_or_default();
            self.band_old = old;
            self.band_track = (id.clone(), if self.band_track.0.is_empty() && self.band_track.1 == 0.0 { -10.0 } else { t });
        }
        let ch_t = (t - self.band_track.1) as f32;
        if ch_t < 3.0 {
            ui.ctx().request_repaint();
        }
        if playing || hov > 0.0 && hov < 1.0 {
            ui.ctx().request_repaint();
        }

        // ---------- izquierda: carátula · ecualizador · tema · volumen
        let col_l = b.s_at(lcut) - 30.0;
        let mut s = b.s_at(main.left() + 70.0);
        let half = 35.0 + 7.0 * hov;
        let k = ease_out_back((ch_t / 0.55).clamp(0.0, 1.0));
        if ch_t < 0.6 && !self.band_old.is_empty() {
            if let Some((tid, tsz)) = self.url_texture(&self.band_old.clone()) {
                let o = (ch_t / 0.6).clamp(0.0, 1.0);
                let q = b.square(s + half - o * 60.0, 0.0, half * 0.9, -0.17);
                image_quad(&p, tid, tsz, q, Rect::from_min_size(Pos2::ZERO, Vec2::splat(half * 2.0)), alpha(WHITE, 0.35 * (1.0 - o)));
            }
        }
        let extra = (1.0 - k) * 0.9 + if ch_t < 3.0 { 0.1 * (1.0 - (ch_t / 3.0)) } else { 0.0 };
        let q = b.square(s + half, 0.0, half * k.max(0.2), extra);
        let art = cur.as_ref().and_then(|c| self.url_texture(&c.thumb));
        match art {
            Some((tid, tsz)) => image_quad(&p, tid, tsz, q, Rect::from_min_size(Pos2::ZERO, Vec2::splat(half * 2.0)), WHITE),
            None => {
                p.add(Shape::convex_polygon(q.to_vec(), Color32::from_rgb(0x6a, 0x3c, 0xc8), Stroke::NONE));
                p.text(b.pt(s + half, 0.0), Align2::CENTER_CENTER, "♪", dela(28.0), WHITE);
            }
        }
        p.add(Shape::closed_line(q.to_vec(), Stroke::new(3.0, WHITE)));
        let cover_hit = b.hit(ptr, s, -half, s + half * 2.0, half);
        let left_room = col_l - (s + half * 2.0 + 18.0);
        let cs = s;
        s += half * 2.0 + 18.0;
        // ecualizador real (sube y baja con el volumen del tema); si hay poco lugar, va sobre la carátula
        let narrow = col_l - s < 330.0;
        let lvl = if playing { (self.music.level() * 5.0).clamp(0.15, 1.0) } else { 0.08 };
        let (ex, ebase, eh, ew, eg) = if narrow { (cs + 8.0, half - 6.0, 22.0, 3.0, 5.0) } else { (s, 20.0, 40.0, 5.0, 8.0) };
        for i in 0..8 {
            let w = 0.5 + i as f32 * 0.11;
            let h = eh * (0.3 + 0.7 * ((t as f32 * 6.0 / w + i as f32 * 1.7).sin() * 0.5 + 0.5)) * lvl;
            b.fill(&p, b.quad(ex + i as f32 * eg, ebase - h.max(2.0), ex + i as f32 * eg + ew, ebase), ORANGE, Stroke::NONE);
        }
        if !narrow {
            s += 64.0 + 16.0;
        }
        let room = ((col_l - s) / 13.0).max(6.0) as usize;
        let (title, sub) = match (&cur, &self.music.loading) {
            (Some(c), Some(_)) => (short(&c.title, room), i18n::tr("cargando…").to_string()),
            (Some(c), None) => {
                let i = self.music.idx.unwrap_or(0) + 1;
                (short(&c.title, room), tf!("tema {i} de {} · {}", "track {i} of {} · {}", self.music.queue.len(), fmt_secs(pos)))
            }
            (None, _) => (i18n::tr("Música").to_string(), i18n::tr("clic acá o F1 para elegir").to_string()),
        };
        if ch_t < 3.0 && cur.is_some() && col_l - s > 120.0 {
            let a = (1.0 - ((ch_t - 2.5) / 0.5).clamp(0.0, 1.0)).min(1.0);
            let w = p.layout_no_wrap(i18n::tr("♪ NUEVO TEMA").into(), body(11.0), INK).size().x + 16.0;
            b.fill(&p, b.skew(s, -50.0, s + w, -36.0, 4.0), alpha(ORANGE, a), Stroke::NONE);
            b.text(&p, s + 8.0, -43.0, 0.0, i18n::tr("♪ NUEVO TEMA"), body(11.0), alpha(INK, a));
        }
        let show_text = left_room > 90.0;
        let tw = if !show_text { 0.0 } else { b.text(&p, s, -14.0, 0.0, &title, dela(24.0), alpha(WHITE, if playing || cur.is_none() { 1.0 } else { 0.6 })) };
        let sw = if show_text { b.text(&p, s, 14.0, 0.0, &sub, body(13.0), ORANGE) } else { 0.0 };
        if show_text && dur > 0.0 && self.music.loading.is_none() {
            b.text(&p, s + sw + 4.0, 14.0, 0.0, &format!("/ {}", fmt_secs(dur)), body(13.0), alpha(WHITE, 0.45));
        }
        if show_text && !playing && cur.is_some() && self.music.loading.is_none() {
            b.text(&p, s, 34.0, 0.0, i18n::tr("en pausa"), body(11.0), alpha(WHITE, 0.5));
        }
        // volumen en escalones (si entra)
        let vs = s + tw.max(sw + 50.0) + 14.0;
        let vol = self.store.music_volume;
        for i in 0..if vs + 64.0 < col_l + 30.0 { 9 } else { 0 } {
            let lit = (i as f32) < (vol / 2.0 * 9.0).round();
            b.fill(&p, b.quad(vs + i as f32 * 7.0, 20.0 - (4.0 + i as f32 * 2.0), vs + i as f32 * 7.0 + 4.0, 20.0), if lit { WHITE } else { alpha(WHITE, 0.2) }, Stroke::NONE);
        }
        let left_hit = b.hit(ptr, b.s_at(main.left()), -b.hh, vs + 64.0, b.hh - 18.0);
        if (left_hit || cover_hit) && hov > 0.5 && left_ok {
            hand = true;
            if clicked {
                // abre el menú con la música
                self.music_open = !self.music_open;
                self.music.tab = 1;
                self.ficha = None;
            }
        }

        // ---------- derecha: "sigue" + EP/página · o el automático · o los controles
        let rs = b.s_at(rcut + 30.0);
        let re = b.s_at(main.right() - menu_w - 20.0);
        let wide = right_ok && re - rs > 230.0;
        let pr = if wide { pr } else { p.clone() };
        if hov > 0.5 && (wide || left_ok) {
            // controles: anterior · pausa · siguiente · volumen
            let (cs, cn) = if wide { (rs, -26.0) } else { (b.s_at(main.left() + 70.0), -b.hh - 52.0) };
            let mut x = cs;
            // si la punta es angosta, los botones se achican un poco para que entren los cinco
            let sc = if wide {
                ((re - rs - 8.0) / 256.0).clamp(0.78, 1.0)
            } else {
                // a la izquierda, arriba de la franja: que entren antes del carril de la barrita
                let room = (lcut - 44.0) - (main.left() + 70.0);
                (room / 256.0).clamp(0.0, 1.0)
            };
            let show_ctl = wide || sc >= 0.55;
            let shuf = self.music.shuffle;
            let rep = self.music.repeat;
            for kk in (0..5).filter(|_| show_ctl) {
                let w = sc * match kk { 2 => 52.0, 0 | 4 => 38.0, _ => 44.0 };
                let on = (kk == 0 && shuf) || (kk == 4 && rep > 0);
                let over = b.hit(ptr, x, cn, x + w, cn + 36.0);
                let lift = if over { -2.0 } else { 0.0 };
                let sh: Vec<Pos2> = b.skew(x, cn, x + w, cn + 36.0, 8.0).into_iter().map(|q| q + Vec2::splat(3.0)).collect();
                b.fill(&pr, sh, ORANGE, Stroke::NONE);
                let fill = if kk == 2 || on { ORANGE } else { WHITE };
                b.fill(&pr, b.skew(x, cn + lift, x + w, cn + 36.0 + lift, 8.0), fill, Stroke::new(3.0, INK));
                // íconos dibujados (no dependen de la fuente)
                let (ic, icn) = (x + w / 2.0 + 4.0, cn + 18.0 + lift);
                let st = Stroke::new(2.5, INK);
                let tri = |s0: f32, dir: f32, sz: f32| b.fill(&pr, vec![b.pt(s0 - dir * sz * 0.6, icn - sz), b.pt(s0 + dir * sz * 0.7, icn), b.pt(s0 - dir * sz * 0.6, icn + sz)], INK, Stroke::NONE);
                let bar = |s0: f32, wd: f32, ht: f32| b.fill(&pr, b.quad(s0 - wd / 2.0, icn - ht, s0 + wd / 2.0, icn + ht), INK, Stroke::NONE);
                match kk {
                    0 => {
                        // aleatorio: dos flechas cruzadas
                        pr.add(Shape::line(vec![b.pt(ic - 9.0, icn - 6.0), b.pt(ic - 2.0, icn - 6.0), b.pt(ic + 4.0, icn + 6.0), b.pt(ic + 8.0, icn + 6.0)], st));
                        pr.add(Shape::line(vec![b.pt(ic - 9.0, icn + 6.0), b.pt(ic - 2.0, icn + 6.0), b.pt(ic + 4.0, icn - 6.0), b.pt(ic + 8.0, icn - 6.0)], st));
                        for y in [-6.0, 6.0] {
                            b.fill(&pr, vec![b.pt(ic + 7.0, icn + y - 4.0), b.pt(ic + 12.0, icn + y), b.pt(ic + 7.0, icn + y + 4.0)], INK, Stroke::NONE);
                        }
                    }
                    1 => {
                        bar(ic - 8.0, 3.0, 6.0);
                        tri(ic - 1.0, -1.0, 6.0);
                        tri(ic + 6.0, -1.0, 6.0);
                    }
                    2 => {
                        if playing {
                            bar(ic - 4.0, 4.5, 7.0);
                            bar(ic + 4.0, 4.5, 7.0);
                        } else {
                            tri(ic + 1.0, 1.0, 8.0);
                        }
                    }
                    3 => {
                        tri(ic - 6.0, 1.0, 6.0);
                        tri(ic + 1.0, 1.0, 6.0);
                        bar(ic + 8.0, 3.0, 6.0);
                    }
                    _ => {
                        // repetir: rulo con flecha; "1" si repite este tema
                        pr.add(Shape::line(vec![b.pt(ic + 7.0, icn - 6.0), b.pt(ic - 8.0, icn - 6.0), b.pt(ic - 8.0, icn + 6.0), b.pt(ic + 8.0, icn + 6.0), b.pt(ic + 8.0, icn - 2.0)], st));
                        b.fill(&pr, vec![b.pt(ic + 4.0, icn - 10.0), b.pt(ic + 9.0, icn - 6.0), b.pt(ic + 4.0, icn - 2.0)], INK, Stroke::NONE);
                        if rep == 2 {
                            b.text(&pr, ic, icn, 0.5, "1", body(10.0), INK);
                        }
                    }
                }
                if over {
                    hand = true;
                    if clicked {
                        match kk {
                            0 => {
                                self.music.set_shuffle(!shuf);
                                self.toast(if shuf { i18n::tr("Aleatorio: no") } else { i18n::tr("Aleatorio: sí") });
                            }
                            1 => self.music.prev(&br),
                            2 => {
                                if cur.is_none() && self.music.queue.is_empty() {
                                    self.music_open = true;
                                    self.music.tab = 0;
                                } else {
                                    self.music.toggle(&br);
                                }
                            }
                            3 => self.music.next(&br),
                            _ => {
                                self.music.set_repeat((rep + 1) % 3);
                                self.toast(match self.music.repeat { 1 => i18n::tr("Repetir: toda la cola"), 2 => i18n::tr("Repetir: este tema"), _ => i18n::tr("Repetir: no") });
                            }
                        }
                        self.mark_dirty();
                    }
                }
                x += w + 10.0 * sc;
            }
            // volumen: barra inclinada (clic para fijar), si entra; si no, la rueda sobre la franja
            let vx = x + 10.0;
            if show_ctl && wide && re - vx > 140.0 {
            b.text(&pr, vx, cn + 18.0, 0.0, "VOL", body(11.0), WHITE);
            let (v0, v1) = (vx + 32.0, vx + 132.0);
            b.fill(&pr, b.skew(v0, cn + 13.0, v1, cn + 23.0, 3.0), alpha(WHITE, 0.2), Stroke::NONE);
            b.fill(&pr, b.skew(v0, cn + 13.0, v0 + 50.0 * vol, cn + 23.0, 3.0), ORANGE, Stroke::NONE);
            if b.hit(ptr, v0 - 4.0, cn + 4.0, v1 + 4.0, cn + 32.0) {
                hand = true;
                if ui.input(|i| i.pointer.primary_down()) {
                    let (sp, _) = b.local(ptr.unwrap());
                    self.store.music_volume = ((sp - v0) / 50.0).clamp(0.0, 2.0);
                    self.music.set_volume(self.store.music_volume);
                    self.mark_dirty();
                }
            }
            }
        } else if auto {
            // automático: círculo que se llena hasta la próxima pantalla
            let c = b.pt(rs + 26.0, -4.0);
            let timer = self.store.auto_timer || !self.store.vertical;
            let secs = self.store.timer_secs.max(1.0);
            let f = if timer { (1.0 - (timer_next - t) as f32 / secs).clamp(0.0, 1.0) } else { 0.25 };
            let start = if timer { -std::f32::consts::FRAC_PI_2 } else { t as f32 * 3.0 };
            pr.circle_stroke(c, 23.0, Stroke::new(7.0, alpha(WHITE, 0.18)));
            let pts: Vec<Pos2> = (0..=40).map(|i| {
                let a = start + f * std::f32::consts::TAU * i as f32 / 40.0;
                c + Vec2::new(a.cos(), a.sin()) * 23.0
            }).collect();
            pr.add(Shape::line(pts, Stroke::new(7.0, ORANGE)));
            let inner = if timer { format!("{:.0}s", (timer_next - t).max(0.0).ceil()) } else { "↓".to_string() };
            pr.text(c, Align2::CENTER_CENTER, inner, body(12.0), WHITE);
            let lab = if timer { tf!("AUTO · cada {secs:.0} s", "AUTO · every {secs:.0} s") } else { tf!("AUTO · vel {}", "AUTO · speed {}", self.store.auto_speed) };
            b.text(&pr, rs + 62.0, -12.0, 0.0, &lab, dela(18.0), WHITE);
            b.text(&pr, rs + 62.0, 12.0, 0.0, i18n::tr("ESPACIO = pausa"), body(11.0), alpha(WHITE, 0.55));
            ui.ctx().request_repaint();
        } else if wide {
            let room = ((re - rs) / 11.0).max(8.0) as usize;
            if let Some(nx) = self.music.peek_next().and_then(|i| self.music.queue.get(i)) {
                b.text(&pr, rs, -34.0, 0.0, if self.music.shuffle { i18n::tr("SIGUE → (aleatorio)") } else { i18n::tr("SIGUE →") }, body(11.0), alpha(WHITE, 0.5));
                b.text(&pr, rs, -12.0, 0.0, &short(&nx.title, room), dela(17.0), alpha(WHITE, 0.75));
            }
            let epn = self.series[si].chapters[ci].number(ci);
            let tag = format!("{} {epn}", i18n::tr("CAP"));
            let w = pr.layout_no_wrap(tag.clone(), body(11.0), INK).size().x + 16.0;
            b.fill(&pr, b.skew(rs, 16.0, rs + w, 32.0, 4.0), ORANGE, Stroke::NONE);
            b.text(&pr, rs + 8.0, 24.0, 0.0, &tag, body(11.0), INK);
            b.text(&pr, rs + w + 10.0, 24.0, 0.0, &tf!("PÁG {page_now} / {n_pages}", "PAGE {page_now} / {n_pages}"), body(12.0), WHITE);
        }

        // ---------- la línea del tema como barra para saltar (con el mouse encima)
        if hov > 0.5 && dur > 0.0 {
            let (a, z) = prog_span(&b, main, col_x);
            if b.hit(ptr, a, b.hh - 22.0, z, b.hh + 6.0) {
                let (sp, _) = b.local(ptr.unwrap());
                let f = ((sp - a) / (z - a)).clamp(0.0, 1.0);
                hand = true;
                let lab = tf!("{} → saltar a {}", "{} → jump to {}", fmt_secs(pos), fmt_secs(f * dur));
                let pt = ui.painter_at(main);
                let g = pt.layout_no_wrap(lab.clone(), body(12.0), INK);
                let r = Rect::from_min_size(ptr.unwrap() + Vec2::new(12.0, 18.0), g.size() + Vec2::new(18.0, 8.0));
                pt.rect_filled(r.translate(Vec2::splat(4.0)), 0.0, ORANGE);
                pt.rect_filled(r, 0.0, WHITE);
                pt.rect_stroke(r, 0.0, Stroke::new(2.5, INK), egui::StrokeKind::Inside);
                pt.text(r.center(), Align2::CENTER_CENTER, lab, body(12.0), INK);
                if clicked {
                    self.music.seek(f);
                }
            }
        }
        if hand {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    }
}
