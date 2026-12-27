//! El bloqueo de pantalla: tus portadas en movimiento. Todo sale solo de tu biblioteca; en Ajustes se elige
//! nada más cuándo se activa y qué animaciones van rotando.
use crate::i18n::{self, tf};
use crate::physics::{Pile, HEIGHT, WALLS};
use crate::theme::*;
use crate::App;
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Shape, Stroke, TextureId, Vec2};
use std::collections::HashMap;

pub const LOCK_ANIMS: [&str; 5] = ["COLLAGE", "PILA", "PELEA", "MAZO", "ESTANTERÍA"];
pub const LOCK_SPEEDS: [&str; 3] = ["LENTA", "NORMAL", "RÁPIDA"];
/// Cuánto dura cada animación antes de pasar a la que sigue.
const SCENE: f64 = 45.0;
const RATIO: f32 = 1.45;

/// Una portada del bloqueo.
#[derive(Clone)]
struct Card {
    tex: Option<(TextureId, Vec2)>,
    color: Color32,
    title: String,
    series: Option<usize>,
    /// Capítulos que ya leíste.
    read: usize,
    /// En qué capítulo te quedaste.
    cap: Option<String>,
}

/// Las portadas que participan. Cada una guarda su lugar y cada turno su portada: si llegan imágenes nuevas en el
/// medio, las que ya están en pantalla no cambian.
#[derive(Default)]
pub struct Cast {
    session: u64,
    keys: Vec<String>,
    cards: Vec<Card>,
    turns: HashMap<(u64, usize), usize>,
}

impl Cast {
    /// `ready`: las que ahora tienen imagen; `order`: en qué orden se suman las nuevas.
    fn fill(&mut self, order: Vec<String>, ready: HashMap<String, Card>) {
        for k in order {
            if !self.keys.contains(&k) {
                self.keys.push(k);
            }
        }
        // si a una se le soltó la imagen, en su lugar va otra
        let spare: Vec<&Card> = self.keys.iter().filter_map(|k| ready.get(k)).collect();
        self.cards = if spare.is_empty() { vec![] } else { self.keys.iter().enumerate().map(|(i, k)| ready.get(k).unwrap_or(spare[i % spare.len()]).clone()).collect() };
    }

    /// La portada del turno `k`: se decide una sola vez, con `choose`.
    fn turn_with(&mut self, seed: u64, k: usize, choose: impl FnOnce(&[Card]) -> usize) -> usize {
        let cards = &self.cards;
        *self.turns.entry((seed, k)).or_insert_with(|| choose(cards))
    }

    fn turn(&mut self, seed: u64, k: usize) -> usize {
        self.turn_with(seed, k, |c| pick(k, c.len(), seed))
    }
}

/// Si una imagen es lisa (casi todo del mismo color): como portada parecería vacía.
pub fn is_blank(img: &egui::ColorImage) -> bool {
    let step = (img.pixels().len() / 4000).max(1);
    let mut px: Vec<Color32> = img.pixels().iter().step_by(step).copied().collect();
    if px.is_empty() {
        return true;
    }
    px.sort_by_key(|c| c.r() as u32 + c.g() as u32 + c.b() as u32);
    let mid = px[px.len() / 2];
    let near = |a: u8, b: u8| a.abs_diff(b) <= 14;
    let same = px.iter().filter(|c| near(c.r(), mid.r()) && near(c.g(), mid.g()) && near(c.b(), mid.b())).count();
    same as f32 > px.len() as f32 * 0.96
}

/// Un número "al azar" de 0 a 1 que para el mismo `k` siempre da lo mismo.
fn rnd(k: u64) -> f32 {
    let mut x = k.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((x ^ (x >> 31)) >> 40) as f32 / (1u64 << 24) as f32
}

/// Qué portada toca en el turno `k`: pasan todas antes de repetir, salteadas.
fn pick(k: usize, n: usize, seed: u64) -> usize {
    fn gcd(a: usize, b: usize) -> usize {
        if b == 0 { a } else { gcd(b, a % b) }
    }
    let mut step = ((n as f32 * 0.618) as usize).max(1);
    while gcd(step, n) != 1 {
        step += 1;
    }
    (seed as usize % n + k * step) % n
}

/// COLLAGE: dónde cae la portada `k` (0 a 1 en cada eje). Va llenando la pantalla pareja, sin amontonarse.
fn spot(k: usize, seed: u64) -> (f32, f32) {
    let (a, b) = (rnd(seed) as f64, rnd(seed + 1) as f64);
    let jit = |j: u64| (rnd(seed + 7 * k as u64 + j) - 0.5) * 0.12;
    let x = ((a + k as f64 * 0.754_877_666) % 1.0) as f32 + jit(2);
    let y = ((b + k as f64 * 0.569_840_291) % 1.0) as f32 + jit(3);
    (x.clamp(0.0, 1.0), y.clamp(0.0, 1.0))
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn mix(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

/// Una portada parada en `c`, girada `ang`, de ancho `w` y alto `h`.
fn card(p: &egui::Painter, c: &Card, big: Option<(TextureId, Vec2)>, at: Pos2, size: Vec2, ang: f32, op: f32, s: f32) {
    let (sn, cs) = ang.sin_cos();
    let pt = |x: f32, y: f32| at + Vec2::new(x * size.x * cs - y * size.y * sn, x * size.x * sn + y * size.y * cs);
    let pts = [pt(-0.5, -0.5), pt(0.5, -0.5), pt(0.5, 0.5), pt(-0.5, 0.5)];
    p.add(Shape::convex_polygon(pts.iter().map(|q| *q + Vec2::splat(8.0 * s)).collect(), alpha(INK, 0.85 * op), Stroke::NONE));
    p.add(Shape::convex_polygon(pts.to_vec(), alpha(c.color, op), Stroke::NONE));
    // la grande aparece de a poco arriba de la chica, nunca sobre el color solo
    for (id, sz) in c.tex.into_iter().chain(big) {
        let k = tex_fade(p.ctx(), id);
        image_quad(p, id, sz, pts, Rect::from_center_size(at, size), alpha(WHITE, op * k));
    }
    p.add(Shape::closed_line(pts.to_vec(), Stroke::new((3.5 * s).max(1.0), alpha(INK, op))));
}

fn short(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        s.chars().take(n - 1).collect::<String>().trim_end().to_string() + "…"
    }
}

/// Un cartel con letras grandes, centrado en `c`.
fn sign(p: &egui::Painter, c: Pos2, s: &str, size: f32, fill: Color32, fg: Color32) {
    let g = p.layout_no_wrap(s.to_string(), dela(size), fg);
    let r = Rect::from_center_size(c, g.size() + Vec2::new(size * 1.6, size * 0.7));
    skew_box(p, r.translate(Vec2::splat(size * 0.16)), size * 0.5, INK, Stroke::NONE);
    skew_box(p, r, size * 0.5, fill, Stroke::new((size * 0.1).max(1.0), INK));
    p.galley(r.center() - g.size() / 2.0, g, fg);
}

impl App {
    /// La imagen de una portada, solo si ya se ve entera y no es una hoja lisa.
    fn lock_ready(&self, ctx: &egui::Context, tex: Option<(TextureId, Vec2)>) -> Option<(TextureId, Vec2)> {
        tex.filter(|(id, sz)| sz.x > 1.0 && sz.y > 1.0 && !self.blank_tex.contains(id) && tex_fade(ctx, *id) >= 1.0)
    }

    fn lock_cover(&self, ctx: &egui::Context, i: usize) -> Option<(TextureId, Vec2)> {
        self.lock_ready(ctx, self.covers.get(i).and_then(|c| c.as_ref()).map(|c| (c.tex.id(), c.tex.size_vec2())))
    }

    /// La portada grande si ya llegó; si no, nada (se sigue viendo la chica).
    fn lock_big(&mut self, series: Option<usize>) -> Option<(TextureId, Vec2)> {
        self.cover_hd(series?).filter(|(id, _)| !self.blank_tex.contains(id))
    }

    /// Pone al día las portadas del bloqueo: tu biblioteca (primero lo último que leíste) y, si son pocas, las
    /// populares. Entran solo las que ya tienen su imagen; las que van cargando se suman después, al final.
    fn lock_fill(&mut self, ctx: &egui::Context, cast: &mut Cast, session: u64) {
        if cast.session != session {
            *cast = Cast { session, ..Default::default() };
        }
        let mut own: Vec<(u64, usize)> = (0..self.series.len())
            .filter(|&i| self.lock_cover(ctx, i).is_some())
            .map(|i| (self.store.progress.get(&self.series[i].key).map(|p| p.last_read).unwrap_or(0), i))
            .collect();
        own.sort_by_key(|(at, i)| (std::cmp::Reverse(*at), *i));
        own.truncate(60);
        let mut ready: HashMap<String, Card> = HashMap::new();
        let mut order: Vec<String> = vec![];
        for (at, i) in own {
            let s = &self.series[i];
            let pr = self.store.progress.get(&s.key);
            let card = Card {
                tex: self.lock_cover(ctx, i),
                color: self.cover_color(i),
                title: s.title.clone(),
                series: Some(i),
                read: pr.map(|p| p.finished.len()).unwrap_or(0),
                cap: pr.filter(|_| at > 0).and_then(|p| s.chapters.get(p.chapter).map(|c| c.number(p.chapter))),
            };
            order.push(s.key.clone());
            ready.insert(s.key.clone(), card);
        }
        if order.len() < 24 {
            // se piden de más por si alguna no llega
            let more: Vec<(String, String)> = self.trending.iter().filter(|x| !x.cover.is_empty()).take(40).map(|x| (x.title.clone(), x.cover.clone())).collect();
            for (title, url) in more {
                if order.len() >= 24 {
                    break;
                }
                let tex = self.url_texture(&url);
                if let Some(tex) = self.lock_ready(ctx, tex) {
                    if !ready.contains_key(&url) {
                        order.push(url.clone());
                        ready.insert(url, Card { tex: Some(tex), color: Color32::from_gray(0xcf), title, series: None, read: 0, cap: None });
                    }
                }
            }
        }
        cast.fill(order, ready);
    }
    /// Las animaciones elegidas (si no quedó ninguna válida, todas).
    fn lock_set(&self) -> Vec<u8> {
        let v: Vec<u8> = (0..LOCK_ANIMS.len() as u8).filter(|a| self.store.lock_anims.contains(a)).collect();
        if v.is_empty() { (0..LOCK_ANIMS.len() as u8).collect() } else { v }
    }

    /// La velocidad elegida: por cuánto se estira la espera entre una portada y la otra (caer, caen siempre igual).
    fn lock_wait(&self) -> f64 {
        [2.4, 1.0, 0.4][self.store.lock_speed.min(2) as usize]
    }

    /// El bloqueo entero adentro de `r`, a los `t` segundos de haber empezado.
    fn lock_scene(&mut self, p: &egui::Painter, r: Rect, t: f64, seed: u64, only: Option<u8>) {
        p.rect_filled(r, 0.0, Color32::from_rgb(0xec, 0xec, 0xec));
        animated_bg(p, r, t as f32, MENU);
        let s = (r.height() / 900.0).clamp(0.3, 2.5);
        let mut cast = std::mem::take(&mut self.lock_cast);
        self.lock_fill(p.ctx(), &mut cast, seed);
        if cast.cards.is_empty() {
            text(p, r.center(), Align2::CENTER_CENTER, i18n::tr("todavía no hay portadas"), dela(26.0 * s.max(0.6)), alpha(INK, 0.5));
        } else {
            let set = only.map(|a| vec![a]).unwrap_or_else(|| self.lock_set());
            let turn = if set.len() > 1 { (t / SCENE) as u64 } else { 0 };
            let local = t - turn as f64 * SCENE;
            let seed = seed.wrapping_add(turn * 101);
            match set[((seed / 101 + turn) % set.len() as u64) as usize] {
                1 => self.lock_pile(p, r, local, s, seed, &mut cast),
                2 if cast.cards.len() > 1 => self.lock_fight(p, r, local, s, seed, &mut cast),
                3 => self.lock_deck(p, r, local, s, seed, &mut cast),
                4 => lock_shelf(p, r, local, s, seed, &mut cast),
                _ => lock_collage(p, r, local, s, seed, &mut cast, 0.75 * self.lock_wait()),
            }
            // entre una y otra pasa una franja que tapa la pantalla
            if set.len() > 1 {
                let k = if local > SCENE - 0.45 { (local - SCENE + 0.45) / 0.45 - 1.0 } else if turn > 0 && local < 0.45 { local / 0.45 } else { -1.0 } as f32;
                if k > -1.0 {
                    let w = r.width() * 1.3;
                    let b = Rect::from_center_size(r.center() + Vec2::new(k * w, 0.0), Vec2::new(w, r.height()));
                    skew_box(p, b.translate(Vec2::new(-26.0 * s * k.signum(), 0.0)), 160.0 * s, ORANGE, Stroke::NONE);
                    skew_box(p, b, 160.0 * s, INK, Stroke::NONE);
                }
            }
        }
        self.lock_cast = cast;
        // la hora, siempre legible arriba de las portadas
        let g = p.layout_no_wrap(chrono::Local::now().format("%H:%M").to_string(), dela(54.0 * s), WHITE);
        let b = Rect::from_min_max(r.right_bottom() - g.size() - Vec2::new(96.0, 64.0) * s, r.right_bottom() - Vec2::new(40.0, 44.0) * s);
        skew_box(p, b.translate(Vec2::splat(7.0 * s)), 18.0 * s, ORANGE, Stroke::NONE);
        skew_box(p, b, 18.0 * s, INK, Stroke::NONE);
        p.galley(b.center() - g.size() / 2.0, g, WHITE);
        p.ctx().request_repaint();
    }

    pub fn lock_ui(&mut self, ui: &mut egui::Ui) {
        let t = self.time();
        let r = ui.max_rect();
        let p = ui.painter_at(r);
        let seed = (self.lock_time * 1000.0) as u64;
        self.lock_scene(&p, r, (t - self.lock_time).max(0.0), seed, None);
        outlined(&p, r.right_bottom() - Vec2::new(40.0, 10.0), Align2::RIGHT_BOTTOM, i18n::tr("mové el mouse para volver"), body(14.0), WHITE, INK, 2.0);
    }

    /// La vista previa de Ajustes: la animación que recién tocaste o, si no, como va a quedar.
    pub fn lock_preview(&mut self, p: &egui::Painter, r: Rect, t: f64) {
        match self.lock_show {
            Some((a, at)) if t - at < 20.0 => self.lock_scene(p, r, t - at, (at * 1000.0) as u64, Some(a)),
            _ => self.lock_scene(p, r, (t - self.settings_time).max(0.0), 7, None),
        }
    }

    /// PELEA: dos portadas se chocan y gana la que más leíste.
    fn lock_fight(&mut self, p: &egui::Painter, r: Rect, t: f64, s: f32, seed: u64, cast: &mut Cast) {
        const ROUND: f64 = 7.0;
        let round = (t / ROUND) as usize;
        let u = (t - round as f64 * ROUND) as f32;
        // de un lado siempre hay una tuya
        let a = cast.turn_with(seed, round, |c| {
            let mine: Vec<usize> = (0..c.len()).filter(|&i| c[i].series.is_some()).collect();
            if mine.is_empty() { pick(round, c.len(), seed) } else { mine[pick(round, mine.len(), seed)] }
        });
        let b = cast.turn_with(seed + 3, round, |c| Some(pick(round, c.len(), seed + 3)).filter(|b| *b != a).unwrap_or((a + 1) % c.len()));
        let cards = &cast.cards;
        let luck = rnd(seed + round as u64) < 0.5;
        let a_wins = if cards[a].read == cards[b].read { luck } else { cards[a].read > cards[b].read };
        let hits = [1.5f32, 2.3, 3.1];
        let ko = hits[2];
        let c = r.center() - Vec2::new(0.0, 30.0 * s);
        // el fondo partido en dos, en diagonal
        let half = Rect::from_min_max(Pos2::new(r.center().x, r.top()), Pos2::new(r.right() + 200.0 * s, r.bottom()));
        skew_box(p, half, 220.0 * s, INK, Stroke::NONE);
        skew_box(p, Rect::from_center_size(Pos2::new(half.left(), r.center().y), Vec2::new(14.0 * s, r.height())), 220.0 * s, ORANGE, Stroke::NONE);
        let far = 330.0 * s;
        // cada golpe: se tiran para atrás, embisten y rebotan
        let lunge = hits.iter().map(|h| {
            let d = u - h;
            if (-0.45..-0.16).contains(&d) {
                -0.25 * smooth((d + 0.45) / 0.29)
            } else if (-0.16..0.0).contains(&d) {
                mix(-0.25, 1.0, ((d + 0.16) / 0.16).powi(2))
            } else if (0.0..0.4).contains(&d) {
                1.0 - ease_out(d / 0.4)
            } else {
                0.0
            }
        }).sum::<f32>();
        let since = hits.iter().map(|h| u - h).filter(|d| *d >= 0.0).fold(9.0f32, f32::min);
        let shake = (-since * 12.0).exp() * 16.0 * s;
        let jolt = Vec2::new((t as f32 * 91.0).sin(), (t as f32 * 77.0).cos()) * shake;
        let enter = ease_out_back(u / 0.6);
        let after = ((u - ko) / 0.7).clamp(0.0, 1.0);
        let leave = ((u - (ROUND as f32 - 0.4)) / 0.4).clamp(0.0, 1.0);
        // primero el que pierde: el que gana queda adelante
        for (k, side) in if a_wins { [(b, 1.0f32), (a, -1.0f32)] } else { [(a, -1.0), (b, 1.0)] } {
            let wins = (k == a && side < 0.0) == a_wins;
            let x = side * mix(r.width() * 0.8, far * (1.0 - 0.56 * lunge), enter.min(1.05));
            let bob = Vec2::new(0.0, (t as f32 * 5.0 + side).sin() * 7.0 * s);
            let (mut at, mut ang, mut w) = (c + Vec2::new(x, 0.0) + bob + jolt, side * (0.06 - 0.16 * lunge), 300.0 * s);
            if wins {
                let e = ease_out_back(after);
                at.x = mix(at.x, r.center().x, e);
                ang = mix(ang, 0.0, e);
                w = mix(w, 370.0 * s, e) * (1.0 - leave);
            } else if u > ko {
                let d = u - ko;
                at += Vec2::new(side * 1300.0 * d, -700.0 * d + 1500.0 * d * d) * s;
                ang += side * 7.0 * d;
            }
            if w > 1.0 && r.expand(w * 2.0).contains(at) {
                let big = self.lock_big(cards[k].series);
                card(p, &cards[k], big, at, Vec2::new(w, w * RATIO), ang, 1.0, s);
                if u < ko && u > 0.5 {
                    sign(p, Pos2::new(r.center().x + side * far, c.y + 285.0 * s), &short(&cards[k].title, 20), 20.0 * s, WHITE, INK);
                }
            }
        }
        if u < ko && u > 0.4 {
            sign(p, r.center_top() + Vec2::new(0.0, 80.0 * s), "VS", 54.0 * s * ease_out_back((u - 0.4) / 0.3), ORANGE, INK);
        }
        // el golpe: una explosión de puntas con su ruido
        if since < 0.42 {
            let (k, op) = (ease_out_back(since / 0.16), 1.0 - smooth((since - 0.22) / 0.2));
            for (rad, col) in [(210.0, INK), (190.0, ORANGE), (130.0, YELLOW)] {
                let pts: Vec<Pos2> = (0..24).map(|i| {
                    let an = i as f32 / 24.0 * std::f32::consts::TAU + round as f32;
                    let q = rad * s * k * if i % 2 == 0 { 1.0 } else { 0.62 };
                    c + Vec2::new(an.cos(), an.sin()) * q
                }).collect();
                // de a triángulos desde el centro (una estrella no es convexa)
                for i in 0..24 {
                    p.add(Shape::convex_polygon(vec![c, pts[i], pts[(i + 1) % 24]], alpha(col, op), Stroke::NONE));
                }
            }
            let word = ["¡PUM!", "¡CRASH!", "¡KO!"][hits.iter().filter(|h| u >= **h).count().clamp(1, 3) - 1];
            outlined(p, c, Align2::CENTER_CENTER, word, dela(64.0 * s * k.max(0.1)), alpha(WHITE, op), alpha(INK, op), 4.0 * s);
        }
        if after >= 1.0 && leave <= 0.0 {
            let w = &cards[if a_wins { a } else { b }];
            let k = ease_out_back((u - ko - 0.7) / 0.3);
            sign(p, Pos2::new(r.center().x, c.y + 310.0 * s), &short(&w.title, 26), 28.0 * s * k, ORANGE, INK);
            if w.read > 0 {
                sign(p, Pos2::new(r.center().x, c.y + 366.0 * s), &tf!("{} CAPÍTULOS LEÍDOS", "{} CHAPTERS READ", w.read), 16.0 * s * k, WHITE, INK);
            }
        }
    }

    /// MAZO: las portadas se barajan y sale una grande, con el capítulo donde te quedaste.
    fn lock_deck(&mut self, p: &egui::Painter, r: Rect, t: f64, s: f32, seed: u64, cast: &mut Cast) {
        const HAND: f64 = 6.5;
        let hand = (t / HAND) as usize;
        let u = (t - hand as f64 * HAND) as f32;
        // salen primero las que estás leyendo; si no hay, cualquiera
        let k = cast.turn_with(seed, hand, |c| {
            let mine: Vec<usize> = (0..c.len()).filter(|&i| c[i].cap.is_some()).take(12).collect();
            if mine.is_empty() || (mine.len() < 3 && hand % 2 == 1) { pick(hand, c.len(), seed) } else { mine[pick(hand, mine.len(), seed)] }
        });
        let deck = Pos2::new(r.center().x, r.center().y + 40.0 * s);
        let size = Vec2::new(210.0, 210.0 * RATIO) * s;
        // el mazo se corre a un costado cuando sale la carta
        let out = ease_out((u - 1.9) / 0.6) * (1.0 - smooth((u - 5.9) / 0.6));
        let base = deck - Vec2::new(out * r.width() * 0.3, 0.0);
        const N: usize = 9;
        let shuffle = |i: usize| -> (Vec2, f32) {
            // tres pasadas: medio mazo para cada lado y vuelven intercaladas
            let q = (u / 1.8).clamp(0.0, 1.0) * 3.0;
            let w = (q.fract() * std::f32::consts::PI).sin() * if q >= 3.0 { 0.0 } else { 1.0 };
            let side = if (i + q as usize) % 2 == 0 { 1.0 } else { -1.0 };
            (Vec2::new(side * w * 190.0 * s, -w * 26.0 * s * (i as f32 / N as f32)), side * w * 0.22)
        };
        // abierto en abanico mientras la carta está afuera
        for i in 0..N {
            let (d, a) = shuffle(i);
            let f = (i as f32 - (N as f32 - 1.0) / 2.0) * out;
            let j = cast.turn(seed + 5, hand * 3 + i);
            let c = &cast.cards[j];
            let at = base + d + Vec2::new(f * 26.0 * s, f * f * 3.0 * s - i as f32 * 2.0 * s);
            card(p, c, None, at, size, a + f * 0.07, 1.0, s * 0.7);
        }
        if u > 1.8 {
            let c = &cast.cards[k];
            let big = self.lock_big(c.series);
            let at = deck + Vec2::new(out * r.width() * 0.04, -out * 60.0 * s);
            let w = mix(210.0, 390.0, out) * s;
            // se da vuelta mientras sale
            let turn = (ease_out((u - 1.8) / 0.55) * std::f32::consts::PI).cos().abs().max(0.03);
            card(p, c, big, at, Vec2::new(w * turn, w * RATIO), mix(0.12, -0.04, out), 1.0, s);
            let k = ease_out((u - 2.4) / 0.35) * (1.0 - smooth((u - 5.7) / 0.3));
            if k > 0.01 {
                let x = r.center().x + r.width() * 0.19 + (1.0 - k) * 60.0 * s;
                let mut q = p.clone();
                q.multiply_opacity(k);
                let room = (r.right() - x - 40.0 * s).max(60.0);
                let g = q.layout(c.title.clone(), dela(40.0 * s), INK, room);
                let y = r.center().y - 60.0 * s - g.size().y;
                q.galley(Pos2::new(x, y), g, INK);
                let (small, large) = match &c.cap {
                    Some(n) => (i18n::tr("TE QUEDASTE EN EL"), tf!("CAP {}", "CH {}", n)),
                    None => (i18n::tr("TODAVÍA NO LO EMPEZASTE"), i18n::tr("¿Y SI ARRANCÁS?").to_string()),
                };
                q.text(Pos2::new(x, r.center().y - 34.0 * s), Align2::LEFT_TOP, small, dela(17.0 * s), INK);
                let g = q.layout_no_wrap(large, dela(if c.cap.is_some() { 64.0 } else { 30.0 } * s), WHITE);
                let b = Rect::from_min_size(Pos2::new(x, r.center().y), g.size() + Vec2::new(44.0, 16.0) * s);
                skew_box(&q, b.translate(Vec2::splat(7.0 * s)), 18.0 * s, INK, Stroke::NONE);
                skew_box(&q, b, 18.0 * s, ORANGE, Stroke::NONE);
                q.galley(b.center() - g.size() / 2.0, g, WHITE);
            }
        }
    }
}

/// COLLAGE: aparecen por toda la pantalla, una encima de otra.
fn lock_collage(p: &egui::Painter, r: Rect, t: f64, s: f32, seed: u64, cast: &mut Cast, every: f64) {
    const LIVE: usize = 34;
    // las primeras entran rápido, después de a una
    let born = |k: usize| if k < 16 { k as f64 * 0.16 } else { 2.56 + (k - 16) as f64 * every };
    let last = if t < 2.56 { (t / 0.16) as usize } else { 16 + ((t - 2.56) / every) as usize };
    for k in last.saturating_sub(LIVE)..=last {
        let age = (t - born(k)) as f32;
        let (fx, fy) = spot(k, seed);
        let rn = |j: u64| rnd(seed + 1000 + k as u64 * 5 + j);
        let w = mix(170.0, 300.0, rn(0)) * s;
        let gone = smooth((t - born(k + LIVE)) as f32 / 0.6 + 1.0);
        let op = (age / 0.12).min(1.0) * (1.0 - gone);
        if age < 0.0 || op <= 0.0 {
            continue;
        }
        let z = 1.5 - 0.5 * ease_out_back(age / 0.45) + 0.0025 * age.min(20.0);
        let at = Pos2::new(mix(r.left() + w * 0.2, r.right() - w * 0.2, fx), mix(r.top() + w * 0.35, r.bottom() - w * 0.35, fy));
        let j = cast.turn(seed, k);
        card(p, &cast.cards[j], None, at, Vec2::new(w, w * RATIO) * z, (rn(1) - 0.5) * 0.36, op, s);
    }
}

/// La montaña de PILA mientras se arma.
pub struct Heap {
    seed: u64,
    width: f32,
    at: f64,
    sim: Pile,
    dropped: usize,
    next: f64,
    /// Cuándo se llenó, y si ya se abrió el piso.
    full: Option<f64>,
    open: bool,
    round: u64,
}

const HEAP_W: f32 = 124.0;

impl App {
    /// PILA: se van tirando portadas de arriba y caen con peso de verdad: chocan, giran, resbalan y se amontonan
    /// en una montaña. Cuando llega arriba se abre el piso y arranca otra.
    fn lock_pile(&mut self, p: &egui::Painter, r: Rect, t: f64, s: f32, seed: u64, cast: &mut Cast) {
        let width = (r.width() / s).round();
        let old = self.lock_heap.take().filter(|h| h.seed == seed && h.width == width && t >= h.at);
        let mut h = old.unwrap_or_else(|| Heap { seed, width, at: t, sim: Pile::new(width), dropped: 0, next: t, full: None, open: false, round: 0 });
        let size = Vec2::new(HEAP_W, HEAP_W * RATIO);
        if h.full.is_none() && t >= h.next {
            let k = h.dropped as u64;
            let rn = |j: u64| rnd(seed + h.round * 7001 + k * 6 + j) - 0.5;
            // la mano que las tira se pasea por el medio
            let x = width / 2.0 + ((k as f32 * 0.55).sin() * 0.13 + rn(0) * 0.12) * width;
            h.sim.drop_card(Vec2::new(x, -size.y), size, rn(1) * 1.5, Vec2::new(rn(2) * 260.0, 320.0), rn(3) * 6.0);
            h.dropped += 1;
            h.next = t + 0.45 * self.lock_wait();
        }
        h.sim.advance((t - h.at) as f32);
        h.at = t;
        let most = (width * HEIGHT * 0.62 / (size.x * size.y)) as usize;
        if h.full.is_none() && (h.dropped >= most || (h.dropped > 12 && h.sim.top() < HEIGHT * 0.2)) {
            h.full = Some(t);
        }
        if let Some(at) = h.full {
            if !h.open && t - at > 4.0 {
                h.sim.open_floor();
                h.open = true;
            } else if t - at > 5.6 {
                (h.sim, h.dropped, h.full, h.open, h.round) = (Pile::new(width), 0, None, false, h.round + 1);
                h.next = t;
            }
        }
        for (k, b) in h.sim.bodies[WALLS..].iter().enumerate() {
            if b.at.y < HEIGHT + size.y * 2.0 {
                let at = r.min + b.at * s;
                let j = cast.turn(seed + h.round, k);
                card(p, &cast.cards[j], None, at, b.half * 2.0 * s, b.ang, 1.0, s * 0.6);
            }
        }
        self.lock_heap = Some(h);
    }
}
/// ESTANTERÍA: tus tomos se acomodan solos; los que leíste quedan de frente y los demás se asoman por turnos.
fn lock_shelf(p: &egui::Painter, r: Rect, t: f64, s: f32, seed: u64, cast: &mut Cast) {
    const ROWS: usize = 3;
    let row_h = r.height() / ROWS as f32;
    let h = row_h * 0.8;
    let (front, spine) = (h / RATIO, h / RATIO * 0.24);
    for row in 0..ROWS {
        let floor = r.top() + row_h * (row as f32 + 1.0) - row_h * 0.08;
        let mut x = r.left() + 14.0 * s;
        let mut i = 0usize;
        while x < r.right() {
            let id = (row * 1000 + i) as u64;
            let rn = |j: u64| rnd(seed + id * 3 + j);
            let j = cast.turn_with(seed, row * 1000 + i, |c| pick(row * 17 + i, c.len(), seed));
            let c = &cast.cards[j];
            // de canto o de frente: cambia de a poco, y los vecinos se corren para hacerle lugar
            let turn = ((t + rn(0) as f64 * 18.0) % 18.0) as f32;
            let peek = smooth(turn / 0.7) * (1.0 - smooth((turn - 5.0) / 0.7));
            let open = if c.read > 0 && rn(1) < 0.7 { 1.0 } else { peek };
            let w = mix(spine, front, open);
            let age = t as f32 - (i as f32 * 0.07 + row as f32 * 0.25);
            if age < 0.0 {
                break;
            }
            // entra cayendo y se inclina apenas al apoyarse
            let q = ease_out_back(age / 0.45);
            let bk = h * mix(0.9, 1.0, rn(2));
            let at = Pos2::new(x + w / 2.0, floor - bk / 2.0 - (1.0 - q) * row_h * 0.7);
            card(p, c, None, at, Vec2::new(w - 4.0 * s, bk), (1.0 - q.min(1.0)) * 0.3, (age / 0.15).min(1.0), s * 0.45);
            if open < 1.0 {
                // el lomo, más oscuro que la tapa
                p.rect_filled(Rect::from_center_size(at, Vec2::new(w - 4.0 * s, bk)), 0.0, alpha(INK, 0.32 * (1.0 - open) * (age / 0.4).min(1.0)));
            }
            x += w;
            i += 1;
        }
        let board = Rect::from_min_max(Pos2::new(r.left(), floor), Pos2::new(r.right(), floor + 15.0 * s));
        p.rect_filled(board, 0.0, INK);
        p.rect_filled(Rect::from_min_max(board.left_bottom(), board.right_bottom() + Vec2::new(0.0, 5.0 * s)), 0.0, ORANGE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_collage_ocupa_toda_la_pantalla() {
        // con cualquier arranque, las primeras 16 caen en los nueve sectores de la pantalla (o en casi todos)
        for seed in 0..200u64 {
            let hit: std::collections::HashSet<(u32, u32)> = (0..16).map(|k| spot(k, seed * 31)).map(|(x, y)| ((x * 2.99) as u32, (y * 2.99) as u32)).collect();
            assert!(hit.len() >= 7, "arranque {seed}: {} sectores", hit.len());
        }
    }

    #[test]
    fn nunca_sale_una_portada_vacia() {
        let one = |k: &str, id: u64| (k.to_string(), Card { tex: Some((TextureId::User(id), Vec2::splat(9.0))), color: WHITE, title: k.into(), series: None, read: 0, cap: None });
        let mut c = Cast::default();
        c.fill(vec!["a".into(), "b".into()], [one("a", 1), one("b", 2)].into());
        let first: Vec<usize> = (0..6).map(|k| c.turn(7, k)).collect();
        // llegan más en el medio: los turnos que ya salieron no cambian
        c.fill(vec!["z".into(), "a".into(), "b".into()], [one("z", 3), one("a", 1), one("b", 2)].into());
        assert_eq!(first, (0..6).map(|k| c.turn(7, k)).collect::<Vec<_>>());
        assert_eq!(c.cards[0].title, "a");
        // a dos se les va la imagen: su lugar lo ocupa otra que sí la tiene
        c.fill(vec!["b".into()], [one("b", 2)].into());
        assert!(c.cards.len() == 3 && c.cards.iter().all(|c| c.tex.is_some()));
    }

    #[test]
    fn una_hoja_lisa_no_es_portada() {
        let mut img = egui::ColorImage::filled([200, 300], Color32::from_gray(250));
        assert!(is_blank(&img));
        for (i, p) in img.pixels_mut().iter_mut().enumerate() {
            if i % 200 < 60 {
                *p = INK;
            }
        }
        assert!(!is_blank(&img));
    }

    #[test]
    fn pasan_todas_antes_de_repetir() {
        for n in 1..40 {
            let seen: std::collections::HashSet<usize> = (0..n).map(|k| pick(k, n, 12345)).collect();
            assert_eq!(seen.len(), n);
        }
    }
}
