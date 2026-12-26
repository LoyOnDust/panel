//! Física chiquita para la montaña de portadas del bloqueo: tarjetas rígidas que caen, chocan, giran, resbalan
//! y quedan apoyadas unas en otras. Todo en un mundo de 900 de alto (la pantalla se escala al dibujar).
use eframe::egui::Vec2;
use std::collections::HashMap;

pub const HEIGHT: f32 = 900.0;
const STEP: f32 = 1.0 / 120.0;
const GRAVITY: f32 = 2300.0;
const ROUNDS: usize = 12;
const FRICTION: f32 = 0.5;

fn dot(a: Vec2, b: Vec2) -> f32 {
    a.x * b.x + a.y * b.y
}
fn cross(a: Vec2, b: Vec2) -> f32 {
    a.x * b.y - a.y * b.x
}
/// La velocidad que da un giro `w` en el punto `r`.
fn spin(w: f32, r: Vec2) -> Vec2 {
    Vec2::new(-w * r.y, w * r.x)
}

#[derive(Clone)]
pub struct Body {
    pub at: Vec2,
    pub ang: f32,
    pub half: Vec2,
    vel: Vec2,
    w: f32,
    /// Uno sobre la masa y uno sobre la inercia (0 = no se mueve: piso y paredes).
    im: f32,
    ii: f32,
}

impl Body {
    fn wall(at: Vec2, half: Vec2) -> Self {
        Body { at, ang: 0.0, half, vel: Vec2::ZERO, w: 0.0, im: 0.0, ii: 0.0 }
    }

    fn corners(&self) -> [Vec2; 4] {
        let (s, c) = self.ang.sin_cos();
        let (x, y) = (Vec2::new(c, s) * self.half.x, Vec2::new(-s, c) * self.half.y);
        // en ronda: la normal de cada lado mira para afuera
        [self.at - x - y, self.at + x - y, self.at + x + y, self.at - x + y]
    }

    fn mass(&self) -> (f32, f32) {
        (self.im, self.ii)
    }

    fn speed(&self) -> f32 {
        self.vel.length() + self.w.abs() * 60.0
    }
}

/// Un punto de apoyo entre dos tarjetas.
struct Touch {
    a: usize,
    b: usize,
    n: Vec2,
    at: Vec2,
    depth: f32,
    bounce: f32,
    pn: f32,
    pt: f32,
}

fn normal(v: &[Vec2; 4], i: usize) -> Vec2 {
    let e = v[(i + 1) % 4] - v[i];
    Vec2::new(e.y, -e.x) / e.length().max(1e-6)
}

/// El lado de `v` que menos se mete en `o`: (cuánto separa, qué lado).
fn best_side(v: &[Vec2; 4], o: &[Vec2; 4]) -> (f32, usize) {
    (0..4)
        .map(|i| {
            let n = normal(v, i);
            (o.iter().map(|q| dot(*q - v[i], n)).fold(f32::MAX, f32::min), i)
        })
        .fold((f32::MIN, 0), |a, b| if b.0 > a.0 { b } else { a })
}

/// Dónde se tocan dos tarjetas: la dirección (de `a` a `b`) y hasta dos puntos con cuánto se pisan.
fn hit(a: &Body, b: &Body) -> Option<(Vec2, Vec<(Vec2, f32)>)> {
    let (va, vb) = (a.corners(), b.corners());
    let (sa, ia) = best_side(&va, &vb);
    if sa > 0.0 {
        return None;
    }
    let (sb, ib) = best_side(&vb, &va);
    if sb > 0.0 {
        return None;
    }
    let flip = sb > sa + 0.3;
    let (r, i, o) = if flip { (&vb, ib, &va) } else { (&va, ia, &vb) };
    let n = normal(r, i);
    // el lado de la otra que mira para acá, recortado al ancho de este lado
    let j = (0..4).min_by(|x, y| dot(normal(o, *x), n).total_cmp(&dot(normal(o, *y), n))).unwrap_or(0);
    let (mut p, mut q) = (o[j], o[(j + 1) % 4]);
    let t = (r[(i + 1) % 4] - r[i]).normalized();
    for (dir, from) in [(t, r[i]), (-t, r[(i + 1) % 4])] {
        let (dp, dq) = (dot(p - from, dir), dot(q - from, dir));
        if dp < 0.0 && dq < 0.0 {
            return None;
        }
        if dp < 0.0 {
            p += (q - p) * (dp / (dp - dq));
        } else if dq < 0.0 {
            q += (p - q) * (dq / (dq - dp));
        }
    }
    let pts: Vec<(Vec2, f32)> = [p, q].into_iter().map(|k| (k, -dot(k - r[i], n))).filter(|k| k.1 >= 0.0).collect();
    if pts.is_empty() { None } else { Some((if flip { -n } else { n }, pts)) }
}

/// La montaña: piso, dos paredes y las tarjetas que se van tirando.
pub struct Pile {
    pub bodies: Vec<Body>,
    /// Empujes del paso anterior: con eso la pila arranca ya apoyada y no se hunde.
    memory: HashMap<(usize, usize), Vec<(Vec2, f32, f32)>>,
    left: f32,
}

/// Los primeros cuerpos son el piso y las paredes.
pub const WALLS: usize = 3;

impl Pile {
    pub fn new(width: f32) -> Self {
        let far = 4000.0;
        Pile {
            bodies: vec![
                Body::wall(Vec2::new(width / 2.0, HEIGHT + 200.0), Vec2::new(width + far, 200.0)),
                Body::wall(Vec2::new(-200.0, -1000.0), Vec2::new(200.0, far)),
                Body::wall(Vec2::new(width + 200.0, -1000.0), Vec2::new(200.0, far)),
            ],
            memory: HashMap::new(),
            left: 0.0,
        }
    }

    pub fn drop_card(&mut self, at: Vec2, size: Vec2, ang: f32, vel: Vec2, w: f32) {
        let m = size.x * size.y / 10_000.0;
        let inertia = m * size.length_sq() / 12.0;
        self.bodies.push(Body { at, ang, half: size / 2.0, vel, w, im: 1.0 / m, ii: 1.0 / inertia });
    }

    /// Saca el piso: se cae todo.
    pub fn open_floor(&mut self) {
        self.bodies[0].at.y = HEIGHT + 20_000.0;
    }

    /// Qué tan arriba llegan las que ya están quietas (0 = el techo).
    pub fn top(&self) -> f32 {
        self.bodies[WALLS..].iter().filter(|b| b.speed() < 40.0 && b.at.y > 0.0).map(|b| b.at.y - b.half.min_elem()).fold(HEIGHT, f32::min)
    }

    pub fn advance(&mut self, dt: f32) {
        self.left = (self.left + dt).min(STEP * 12.0);
        while self.left >= STEP {
            self.left -= STEP;
            self.step();
        }
    }

    fn step(&mut self) {
        for b in self.bodies.iter_mut().filter(|b| b.im > 0.0) {
            b.vel.y += GRAVITY * STEP;
            b.w *= 1.0 - 0.8 * STEP;
        }
        // quién toca a quién
        let mut v: Vec<Touch> = vec![];
        for j in WALLS..self.bodies.len() {
            for i in 0..j {
                let (a, b) = (&self.bodies[i], &self.bodies[j]);
                if i >= WALLS && (a.at - b.at).length() > a.half.length() + b.half.length() {
                    continue;
                }
                let Some((n, pts)) = hit(a, b) else { continue };
                let old = self.memory.get(&(i, j));
                for (at, depth) in pts {
                    let (ra, rb) = (at - a.at, at - b.at);
                    let vn = dot(b.vel + spin(b.w, rb) - a.vel - spin(a.w, ra), n);
                    let (pn, pt) = old.and_then(|o| o.iter().find(|o| (o.0 - at).length() < 8.0)).map(|o| (o.1, o.2)).unwrap_or((0.0, 0.0));
                    v.push(Touch { a: i, b: j, n, at, depth, bounce: if vn < -260.0 { -vn * 0.22 } else { 0.0 }, pn, pt });
                }
            }
        }
        let push = |bs: &mut [Body], k: &Touch, p: Vec2| {
            let (ma, mb) = (bs[k.a].mass(), bs[k.b].mass());
            let (ra, rb) = (k.at - bs[k.a].at, k.at - bs[k.b].at);
            bs[k.a].vel -= p * ma.0;
            bs[k.a].w -= cross(ra, p) * ma.1;
            bs[k.b].vel += p * mb.0;
            bs[k.b].w += cross(rb, p) * mb.1;
        };
        for k in &v {
            push(&mut self.bodies, k, k.n * k.pn + Vec2::new(-k.n.y, k.n.x) * k.pt);
        }
        for _ in 0..ROUNDS {
            for k in v.iter_mut() {
                let t = Vec2::new(-k.n.y, k.n.x);
                for along in [t, k.n] {
                    let (a, b) = (&self.bodies[k.a], &self.bodies[k.b]);
                    let (ma, mb) = (a.mass(), b.mass());
                    let (ra, rb) = (k.at - a.at, k.at - b.at);
                    let rel = dot(b.vel + spin(b.w, rb) - a.vel - spin(a.w, ra), along);
                    let inv = ma.0 + mb.0 + ma.1 * cross(ra, along).powi(2) + mb.1 * cross(rb, along).powi(2);
                    if inv <= 0.0 {
                        continue;
                    }
                    let p = if along == t {
                        // las paredes no agarran: así ninguna queda colgada
                        let max = if k.a == 1 || k.a == 2 { 0.0 } else { FRICTION * k.pn };
                        let new = (k.pt - rel / inv).clamp(-max, max);
                        let d = new - k.pt;
                        k.pt = new;
                        d
                    } else {
                        let fix = (0.2 / STEP * (k.depth - 0.5).max(0.0)).min(180.0);
                        let new = (k.pn + (fix.max(k.bounce) - rel) / inv).max(0.0);
                        let d = new - k.pn;
                        k.pn = new;
                        d
                    };
                    push(&mut self.bodies, k, along * p);
                }
            }
        }
        self.memory.clear();
        for k in &v {
            self.memory.entry((k.a, k.b)).or_default().push((k.at, k.pn, k.pt));
        }
        for b in self.bodies.iter_mut().filter(|b| b.im > 0.0) {
            b.at += b.vel * STEP;
            b.ang += b.w * STEP;
            // casi quieta: se termina de frenar (si no, tiembla)
            if b.speed() < 24.0 {
                b.vel *= 0.94;
                b.w *= 0.94;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn se_arma_una_montana_y_queda_quieta() {
        let width = 1600.0;
        let mut p = Pile::new(width);
        let size = Vec2::new(116.0, 168.0);
        for k in 0..45 {
            let r = |j: u32| ((k * 7919 + j * 104_729) % 1000) as f32 / 1000.0 - 0.5;
            p.drop_card(Vec2::new(width / 2.0 + r(1) * 380.0, -200.0), size, r(2) * 1.6, Vec2::new(r(3) * 200.0, 300.0), r(4) * 5.0);
            for _ in 0..50 {
                p.step();
            }
        }
        for _ in 0..600 {
            p.step();
        }
        let cards = &p.bodies[WALLS..];
        // ninguna se escapó, ni se hundió en el piso
        for b in cards {
            assert!(b.at.x.is_finite() && b.at.x > 0.0 && b.at.x < width && b.at.y < HEIGHT, "afuera: {:?}", b.at);
        }
        // casi no se pisan entre ellas
        let mut worst = 0.0f32;
        for j in 0..cards.len() {
            for i in 0..j {
                if let Some((_, v)) = hit(&cards[i], &cards[j]) {
                    worst = v.iter().map(|x| x.1).fold(worst, f32::max);
                }
            }
        }
        assert!(worst < 8.0, "se pisan {worst}");
        // quedaron quietas
        let moving = cards.iter().filter(|b| b.speed() > 30.0).count();
        assert!(moving <= 2, "siguen moviéndose {moving}");
        // es una montaña: más alta en el medio que en las puntas
        let high = |a: f32, b: f32| cards.iter().filter(|c| c.at.x >= a && c.at.x < b).map(|c| c.at.y).fold(HEIGHT, f32::min);
        let (mid, l, r) = (high(600.0, 1000.0), high(0.0, 350.0), high(1250.0, 1600.0));
        assert!(mid < 560.0 && mid + 120.0 < l.min(r), "medio {mid}, puntas {l} {r}");
        // y no se apoyó una sobre otra bien derechita
        assert!(cards.iter().filter(|c| c.ang.sin().abs() > 0.1 && c.ang.cos().abs() > 0.1).count() > 5);
    }
}
