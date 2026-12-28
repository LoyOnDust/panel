//! Lector: doble o simple página (derecha a izquierda), pase con flash,
//! placa de título al abrir y cierre "FIN DEL EP." al terminar.
use crate::i18n::{self, tf};
use crate::loader::Job;
use crate::store;
use crate::theme::*;
use crate::App;
use eframe::egui::{self, Align2, Color32, Id, Pos2, Rect, Stroke, TextureHandle, Vec2};
use std::collections::{HashMap, HashSet};

/// Por partes: cuánto tarda la cámara en alejarse a la hoja entera antes de darla vuelta.
const PARTS_OUT: f64 = 0.3;
/// Hoja simple, para atrás: hasta dónde llega la anterior mientras girás la rueda (de 2 = escondida atrás
/// a 1 = acostada del otro lado del lomo). Sale de atrás de a poco, no aparece entera de golpe.
const PEEK_TO: f32 = 1.15;
/// TOMO: cuánto se inclina (radianes) mientras girás la rueda, antes de soltarla.
const TOME_PRE: f32 = 0.5;

/// Por partes: dónde cortar una hoja. Busca el espacio entre viñetas (renglones parejos, blancos o
/// negros) más cerca de la mitad, o de los tercios si la hoja es muy alta; así no corta una viñeta.
/// Si no encuentra, corta en la mitad pero cada parte se pisa un poco con la otra (no se pierde un
/// renglón de un globo). Las hojas apaisadas (dobles) quedan enteras.
pub fn page_parts(img: &egui::ColorImage) -> Vec<(f32, f32)> {
    let [w, h] = img.size();
    let pixels = img.pixels();
    if w == 0 || h == 0 || w > h {
        return vec![(0.0, 1.0)];
    }
    let n = if h as f32 / w as f32 > 1.9 { 3 } else { 2 };
    // qué tan "vacío" es cada renglón (parejo y claro u oscuro)
    let step = (w / 160).max(1);
    let blank: Vec<bool> = (0..h)
        .map(|y| {
            let row = &pixels[y * w..(y + 1) * w];
            let (mut lo, mut hi, mut sum, mut c) = (255u8, 0u8, 0u32, 0u32);
            for px in row.iter().step_by(step) {
                let l = ((px.r() as u32 * 3 + px.g() as u32 * 6 + px.b() as u32) / 10) as u8;
                lo = lo.min(l);
                hi = hi.max(l);
                sum += l as u32;
                c += 1;
            }
            let avg = sum / c.max(1);
            hi.saturating_sub(lo) < 40 && !(70..=200).contains(&avg)
        })
        .collect();
    let min_run = (h as f32 * 0.004).max(3.0) as usize;
    let mut runs: Vec<f32> = vec![];
    let mut y = 0;
    while y < h {
        if blank[y] {
            let s = y;
            while y < h && blank[y] {
                y += 1;
            }
            if y - s >= min_run {
                runs.push((s + y) as f32 / 2.0 / h as f32);
            }
        } else {
            y += 1;
        }
    }
    let mut cuts = vec![];
    let mut smart = true;
    for k in 1..n {
        let target = k as f32 / n as f32;
        match runs.iter().copied().filter(|c| (c - target).abs() < 0.16).min_by(|a, b| (a - target).abs().total_cmp(&(b - target).abs())) {
            Some(c) => cuts.push(c),
            None => {
                cuts.push(target);
                smart = false;
            }
        }
    }
    let over = if smart { 0.0 } else { 0.06 };
    let mut out = vec![];
    let mut prev: f32 = 0.0;
    for c in cuts {
        out.push(((prev - over).max(0.0), (c + over).min(1.0)));
        prev = c;
    }
    out.push(((prev - over).max(0.0), 1.0));
    out
}

/// Lectura automática continua: píxeles por segundo de cada velocidad (1 a 20). La mayoría de los
/// pasos están entre lento y medio, que es como se lee; la más rápida no es una locura.
pub const AUTO_MAX: u8 = 20;
/// Cuánta ruedita hace falta para dar vuelta la hoja con la animación HOJA (la punta se va doblando).
const PEEL_THR: f32 = 170.0;
/// HOJA: lo que tarda en doblarse la punta antes de girar (si no la doblaste con la ruedita) y el giro.
const PEEL_SECS: f64 = 0.22;
const FLIP_SECS: f64 = 0.62;
pub const SPEEDS: [f32; 21] = [0.0, 10.0, 13.0, 16.0, 19.0, 22.0, 26.0, 30.0, 34.0, 39.0, 44.0, 49.0, 55.0, 61.0, 68.0, 76.0, 85.0, 96.0, 110.0, 128.0, 150.0];
/// Lectura automática con timer: los segundos que se pueden elegir (muchos en la zona media).
pub const TIMER_STEPS: [f32; 24] = [4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0, 16.0, 18.0, 20.0, 22.0, 25.0, 28.0, 32.0, 36.0, 40.0, 45.0, 50.0, 60.0];

pub fn speed_step(s: u8, faster: bool) -> u8 {
    if faster { (s + 1).min(AUTO_MAX) } else { s.saturating_sub(1).max(1) }
}

/// El paso de timer siguiente: más rápido = menos segundos.
pub fn timer_step(secs: f32, faster: bool) -> f32 {
    let i = TIMER_STEPS.iter().enumerate().min_by(|a, b| (a.1 - secs).abs().total_cmp(&(b.1 - secs).abs())).map(|(i, _)| i).unwrap_or(2);
    let j = if faster { i.saturating_sub(1) } else { (i + 1).min(TIMER_STEPS.len() - 1) };
    TIMER_STEPS[j]
}

/// Cómo se siente una velocidad, en palabras.
pub fn speed_word(s: u8) -> &'static str {
    match s {
        0..=4 => i18n::tr("muy lenta"),
        5..=9 => i18n::tr("lenta"),
        10..=15 => i18n::tr("media"),
        _ => i18n::tr("ágil"),
    }
}

/// Un escaneo de dos páginas en una imagen se lee como dos hojas (en doble, juntas; en simple con HOJA, una y
/// después la otra): sus mitades se guardan con el número de página más esto (la derecha se lee primero).
pub const RIGHT: usize = 1_000_000;
pub const LEFT: usize = 2_000_000;
/// En doble, la hoja en blanco al lado de una página que quedó sola (la de antes de un escaneo doble, la última).
const BLANK: usize = 3_000_000;

/// La página a la que pertenece una hoja (entera o mitad).
fn page_of(leaf: usize) -> usize {
    leaf % RIGHT
}

/// ¿Son dos páginas en una imagen? (alto / ancho: más ancha que alta)
pub fn is_double(ratio: f32) -> bool {
    ratio < 0.9
}

/// Cuánto tiene que estar quieta la rueda para que lo próximo cuente como un giro nuevo.
const WHEEL_QUIET: f64 = 0.18;

/// El punto muerto de la rueda: después de cambiar de hoja, de parte o de capítulo, lo que sobra del mismo giro
/// (y lo que gires mientras dura la animación) no cuenta. Vuelve a contar cuando la soltás un instante.
struct WheelRest {
    held: bool,
    until: f64,
    /// Cuánto lleva quieta la rueda. Se suma cuadro por cuadro: si Panel se traba un instante (al abrir un
    /// capítulo), ese hueco no pasa por una pausa tuya.
    still: f64,
    seen: f64,
}

impl WheelRest {
    /// Frena la rueda por lo menos `secs`.
    fn hold(&mut self, t: f64, secs: f64) {
        self.held = true;
        self.until = t + secs;
    }

    /// Una vez por cuadro: si la rueda cuenta ahora. `moved`: se giró en este cuadro; `tail`: todavía llega el
    /// final suave del giro anterior; `ready`: ya hay páginas.
    fn frame(&mut self, t: f64, moved: bool, tail: bool, ready: bool) -> bool {
        self.still += (t - self.seen).clamp(0.0, 0.034);
        self.seen = t;
        let quiet = self.still >= WHEEL_QUIET;
        if moved {
            self.still = 0.0;
        }
        if self.held && ready && quiet && (moved || !tail) && t >= self.until {
            self.held = false;
        }
        !self.held
    }
}

pub struct Reader {
    pub series: usize,
    pub chapter: usize,
    pub page: usize,
    pub token: u64,
    pub pages: Option<Result<Vec<String>, String>>,
    pub tex: HashMap<usize, TextureHandle>,
    pub requested: HashSet<usize>,
    pub failed: HashMap<usize, String>,
    turn_time: f64,
    turn_dir: f32,
    /// Primera página de lo que se veía antes de pasar (para la animación de la hoja).
    turn_from: usize,
    /// En simple con HOJA, los escaneos dobles van partidos: `half` es si estás en la segunda mitad.
    split: bool,
    half: bool,
    card_time: f64,
    ended: Option<f64>,
    wheel: f32,
    /// Última vez que se movió la ruedita (con HOJA, la punta vuelve a su lugar si la soltás).
    wheel_t: f64,
    /// Último cuadro dibujado en simple/doble (para que la punta vuelva suave).
    peel_frame: f64,
    /// Con cuánto de punta doblada arrancó la vuelta de hoja (1 si la llevaste con la ruedita).
    turn_peel: f32,
    peel_commit: f32,
    /// Modo vertical: posición como "página + fracción".
    pub vpos: f32,
    pub aspects: HashMap<usize, f32>,
    pub auto: bool,
    vanim: Option<(f64, f32, f32)>,
    pub timer_next: f64,
    last_t: f64,
    overscroll: f32,
    hud_time: f64,
    /// Desplazamiento de la página cuando hay zoom (simple/doble).
    pan: Vec2,
    pan_max: Vec2,
    zoom_time: f64,
    /// Cámara de simple/doble (zoom y corrimiento que se ven), que va suave hacia lo pedido.
    cam_z: f32,
    cam_pan: Vec2,
    /// Por partes (Z): en qué parte de la hoja (o del par) estás; usize::MAX = la última.
    part: usize,
    rest: WheelRest,
    /// Por partes: dónde cortar cada hoja (de arriba a abajo, en fracciones del alto).
    pub splits: HashMap<usize, Vec<(f32, f32)>>,
    /// Vertical: píxeles bajados dentro de la placa final (después de la última página).
    extra: f32,
    finished_mark: bool,
    end_wait: Option<f64>,
    pub mouse_time: f64,
    pub scroll_time: f64,
    /// Interfaz flotante: qué se ve ahora (cada cosa aparece al acercar el mouse a su borde).
    pub vis_meter: bool,
    pub vis_bar: bool,
    aside_open: bool,
    meter_drag: bool,
    pub auto_time: f64,
    /// Al venir del capítulo siguiente subiendo: arrancar desde abajo.
    pub start_at_end: bool,
    over_up: f32,
    /// Para las estadísticas: página más lejana vista y cuándo se terminó (animación del combo).
    max_page: usize,
    finish_t: f64,
    stat_t: f64,
    /// Lector P: dónde está la columna de páginas (x izq., x der.) y si se ve la placa final.
    pub col_x: (f32, f32),
    pub card_vis: bool,
    /// Menú P: mostrar la lista de episodios en vez de la música.
    pub menu_eps: bool,
    zacc: f32,
    wacc: f32,
    /// Lector P: globito abierto de los señaladores (0 nada · 1 zoom · 3 modo · 4 capítulos; la música usa music_open).
    pub pop: u8,
    /// Número gigante y botón AUTO (para la rueda y el relleno).
    pub num_rect: Rect,
    pub auto_rect: Rect,
    /// Globito abierto (para que la rueda ahí no mueva la página) y cuánto del capítulo llevás.
    pub pop_rect: Rect,
    pub pct: f32,
}

impl Reader {
    pub fn new(series: usize, chapter: usize, page: usize, token: u64, now: f64) -> Self {
        Reader {
            series,
            chapter,
            page,
            token,
            pages: None,
            tex: HashMap::new(),
            requested: HashSet::new(),
            failed: HashMap::new(),
            turn_time: now,
            turn_dir: 1.0,
            turn_from: usize::MAX,
            split: false,
            half: false,
            card_time: now,
            ended: None,
            wheel: 0.0,
            wheel_t: 0.0,
            peel_frame: 0.0,
            turn_peel: 0.0,
            peel_commit: 0.0,
            vpos: page as f32,
            aspects: HashMap::new(),
            auto: false,
            vanim: None,
            timer_next: 0.0,
            last_t: now,
            overscroll: 0.0,
            hud_time: now,
            pan: Vec2::new(0.0, 1e6),
            pan_max: Vec2::ZERO,
            zoom_time: -10.0,
            cam_z: 1.0,
            cam_pan: Vec2::ZERO,
            part: 0,
            rest: WheelRest { held: true, until: now + 0.3, still: 0.0, seen: now },
            splits: HashMap::new(),
            extra: 0.0,
            finished_mark: false,
            end_wait: None,
            mouse_time: now,
            scroll_time: -10.0,
            vis_meter: true,
            vis_bar: true,
            aside_open: false,
            meter_drag: false,
            auto_time: -10.0,
            start_at_end: false,
            over_up: 0.0,
            max_page: page,
            finish_t: -10.0,
            stat_t: now,
            col_x: (0.0, 0.0),
            card_vis: false,
            menu_eps: false,
            zacc: 0.0,
            wacc: 0.0,
            pop: 0,
            num_rect: Rect::NOTHING,
            auto_rect: Rect::NOTHING,
            pop_rect: Rect::NOTHING,
            pct: 0.0,
        }
    }

    pub fn set_pages(&mut self, r: Result<Vec<String>, String>) {
        if let Ok(p) = &r {
            if self.page >= p.len() {
                self.page = 0;
            }
        }
        self.pages = Some(r);
    }

    pub fn len(&self) -> usize {
        match &self.pages {
            Some(Ok(p)) => p.len(),
            _ => 0,
        }
    }

    fn first(&self, dbl: bool) -> usize {
        if !dbl {
            return self.leaf(self.page, self.half);
        }
        // de a pares, salteando los escaneos dobles (ocupan las dos hojas ellos solos)
        let mut f = 0;
        while f + self.span(f) <= self.page {
            f += self.span(f);
        }
        f
    }

    /// La hoja de la página `i` en simple: entera, o la mitad que toca si va partida.
    fn leaf(&self, i: usize, second: bool) -> usize {
        match (self.split && self.wide(i), second) {
            (false, _) => i,
            (true, false) => RIGHT + i,
            (true, true) => LEFT + i,
        }
    }

    /// En cuántas partes se lee una hoja (la que está en blanco no se lee).
    fn parts_of(&self, leaf: usize) -> usize {
        if leaf >= BLANK { 0 } else { self.splits.get(&leaf).map(|v| v.len()).unwrap_or(1) }
    }

    fn go(&mut self, leaf: usize) {
        self.page = page_of(leaf);
        self.half = leaf >= LEFT;
    }

    fn wide(&self, i: usize) -> bool {
        self.aspects.get(&i).is_some_and(|a| is_double(*a))
    }

    /// En modo doble, cuántas páginas se ven desde `f`.
    fn span(&self, f: usize) -> usize {
        if self.wide(f) || self.wide(f + 1) || f + 1 >= self.len() { 1 } else { 2 }
    }

    fn view(&self, dbl: bool) -> Vec<usize> {
        self.view_at(self.first(dbl), dbl)
    }

    /// Las hojas que se ven si la primera página es `f` (en orden de lectura).
    fn view_at(&self, f: usize, dbl: bool) -> Vec<usize> {
        if page_of(f) >= self.len() {
            vec![]
        } else if !dbl {
            vec![f]
        } else if self.wide(f) {
            vec![RIGHT + f, LEFT + f]
        } else {
            vec![f, if self.span(f) == 2 { f + 1 } else { BLANK + f }]
        }
    }

    /// Dónde empieza la vista de antes.
    fn before(&self, f: usize, dbl: bool) -> Option<usize> {
        if f >= LEFT {
            return Some(f - LEFT + RIGHT);
        }
        let last = page_of(f).checked_sub(1)?;
        if !dbl {
            return Some(self.leaf(last, true));
        }
        if !self.wide(last) && last > 0 {
            let mut k = 0;
            while k + self.span(k) < f {
                k += self.span(k);
            }
            return Some(k);
        }
        Some(last)
    }

    /// Dónde empieza la vista que sigue.
    fn after(&self, f: usize, dbl: bool) -> Option<usize> {
        if (RIGHT..LEFT).contains(&f) {
            return Some(f - RIGHT + LEFT);
        }
        let next = page_of(f) + if dbl { self.span(f) } else { 1 };
        (next < self.len()).then(|| if dbl { next } else { self.leaf(next, false) })
    }
}

enum Act {
    None,
    Next,
    Prev,
    Library,
    Open(usize, usize),
    ToggleDouble,
    Fav,
    Restart,
}

impl App {
    pub fn reader_ui(&mut self, ui: &mut egui::Ui) {
        let t = self.time();
        let vertical = self.store.vertical;
        // lector P (número, franja, señaladores): con la interfaz flotante, en todos los modos
        let pmode = self.store.ui_float;
        let dbl = self.store.double_page && !vertical;
        let Some(rd) = self.reader.as_ref() else {
            self.screen = crate::Screen::Library;
            return;
        };
        let (si, ci) = (rd.series, rd.chapter);
        // pedir páginas de la vista + las que siguen
        if let Some(rd) = self.reader.as_mut() {
            rd.split = self.store.page_anim == 2 && !dbl && !vertical;
            let n = rd.len();
            if n > 0 {
                let f = if vertical { (rd.vpos.floor().max(0.0) as usize).min(n - 1) } else { page_of(rd.first(dbl)) };
                let lo = f.saturating_sub(2);
                let hi = (f + if vertical { 7 } else { 8 }).min(n);
                let ch = self.series[si].chapters[ci].clone();
                let names = rd.pages.as_ref().and_then(|p| p.as_ref().ok()).cloned().unwrap_or_default();
                for idx in lo..hi {
                    if rd.requested.insert(idx) {
                        self.loader.send(Job::Page { chapter: ch.clone(), name: names[idx].clone(), index: idx, token: rd.token });
                    }
                }
                // liberar memoria de páginas lejanas
                let far: Vec<usize> = rd.tex.keys().copied().filter(|&k| page_of(k) + 12 < f || page_of(k) > f + 16).collect();
                for k in far {
                    rd.tex.remove(&k);
                    rd.requested.remove(&page_of(k));
                }
            }
        }

        let full = ui.max_rect();
        // mouse que se mueve: vuelve la interfaz
        let moved = ui.input(|i| i.pointer.delta() != Vec2::ZERO);
        let typing_now = ui.ctx().egui_wants_keyboard_input();
        let hk = !typing_now && ui.input(|i| i.key_pressed(egui::Key::F) && !i.modifiers.ctrl);
        // Z: leer la hoja por partes (simple/doble)
        if !typing_now && ui.input(|i| i.key_pressed(egui::Key::Z) && !i.modifiers.ctrl) {
            self.store.parts = !self.store.parts;
            self.store.zoom = 1.0;
            if let Some(rd) = self.reader.as_mut() {
                rd.part = 0;
            }
            self.toast(if self.store.parts { i18n::tr("Por partes: la rueda recorre la hoja de a pedazos (Z para salir)") } else { i18n::tr("Hoja entera") });
            self.mark_dirty();
        }
        if let Some(rd) = self.reader.as_mut() {
            if moved {
                rd.mouse_time = t;
            }
        }
        if hk {
            self.store.hide_ui = !self.store.hide_ui;
            if let Some(rd) = self.reader.as_mut() {
                rd.mouse_time = t - 10.0;
            }
            self.mark_dirty();
        }
        let mut chrome = self.chrome_visible(t);
        // Interfaz flotante: el manga ocupa toda la ventana y cada cosa aparece al acercar el mouse a su borde
        // (menú: borde derecho · barrita: borde izquierdo · lectura automática: abajo · título: arriba).
        let float = self.store.ui_float;
        let ptr = ui.input(|i| i.pointer.hover_pos());
        let down = ui.input(|i| i.pointer.primary_down());
        let panel_w = if pmode { 430.0 } else if self.music_open { 420.0 } else { 300.0 };
        let mut show_head = chrome;
        if float && !self.store.hide_ui {
            let rd = self.reader.as_mut().unwrap();
            let fresh = t - rd.mouse_time < 2.5;
            if let Some(q) = ptr {
                if q.x > full.right() - 26.0 {
                    rd.aside_open = true;
                } else if rd.aside_open && q.x < full.right() - panel_w - 30.0 && !down {
                    rd.aside_open = false;
                }
                if !down {
                    rd.meter_drag = false;
                }
                // vertical: la barrita va pegada al borde izquierdo de la página (no tapa el número)
                let near_left = if pmode {
                    (q.x - (rd.col_x.0.max(full.left() + 32.0) - 14.0)).abs() < 26.0
                } else {
                    q.x < full.left() + 150.0 && q.y > full.top() + 70.0
                };
                if near_left && down {
                    rd.meter_drag = true;
                }
                rd.vis_meter = near_left || rd.meter_drag;
                rd.vis_bar = q.y > full.bottom() - 140.0 && q.x < full.right() - panel_w || (rd.auto && t - rd.auto_time < 2.5);
                show_head = q.y < full.top() + 100.0 && fresh;
            } else {
                rd.vis_meter = rd.meter_drag;
                rd.vis_bar = rd.auto && t - rd.auto_time < 2.5;
                show_head = false;
            }
            if self.music_open {
                rd.aside_open = true;
            }
            // lector P: sin panel lateral ni barra de abajo (señaladores + controles bajo el número)
            if pmode {
                rd.aside_open = false;
                rd.vis_bar = false;
            }
            if !vertical {
                rd.card_vis = false;
            }
            chrome = true;
        } else if let Some(rd) = self.reader.as_mut() {
            rd.vis_meter = chrome;
            rd.vis_bar = chrome;
            rd.aside_open = chrome;
        }
        let aside_open = self.reader.as_ref().is_some_and(|r| r.aside_open);
        let aside_target = if float {
            if aside_open && !self.store.hide_ui { panel_w } else { 0.0 }
        } else if !chrome {
            0.0
        } else if self.music_open {
            420.0
        } else if self.store.menu_open {
            300.0
        } else {
            48.0
        };
        let aside_w = ui.ctx().animate_value_with_time(Id::new("aside_w"), aside_target, 0.3);
        if !chrome || (aside_w - aside_target).abs() > 1.0 || float {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        }
        let main = if float { full } else { Rect::from_min_max(full.min, Pos2::new(full.right() - aside_w, full.bottom())) };
        animated_bg(&ui.painter_at(main), main, t as f32, self.cover_color(si));
        // Lector P: número gigante + franja diagonal con el reproductor (solo en vertical)
        let band_on = pmode && !self.store.hide_ui && self.reader.as_ref().is_some_and(|r| r.ended.is_none() && !r.card_vis && r.pages.as_ref().is_some_and(|p| p.is_ok()));
        let band_over = band_on && self.band_hovered(ui, main, aside_w);
        let band_hov = ui.ctx().animate_bool_with_time(Id::new("band_hov"), band_over, 0.18);
        if band_on {
            self.band_back(ui, main, band_hov);
        }
        // F1 menú · M pausa música · N siguiente tema
        let typing = ui.ctx().egui_wants_keyboard_input();
        let (f1, mk, nk) = ui.input(|i| (i.key_pressed(egui::Key::F1), !typing && i.key_pressed(egui::Key::M) && !i.modifiers.ctrl, !typing && i.key_pressed(egui::Key::N) && !i.modifiers.ctrl));
        if !typing {
            let br = self.store.yt_browser.clone();
            if f1 {
                self.music_open = !self.music_open;
                self.ficha = None;
                if !self.music.queue.is_empty() && self.music.results.is_empty() {
                    self.music.tab = 1;
                }
            }
            if mk {
                self.music.toggle(&br);
            }
            if nk {
                self.music.next(&br);
            }
        }
        // minutos de lectura: cuentan mientras hay actividad (mouse, rueda o automático)
        if let Some(rd) = self.reader.as_mut() {
            let dt = (t - rd.stat_t).clamp(0.0, 1.0) as f32;
            rd.stat_t = t;
            let active = rd.auto || t - rd.mouse_time < 90.0 || t - rd.scroll_time < 90.0;
            if active {
                self.store.day().secs += dt;
            }
        }
        let mut act = Act::None;

        // teclado y ruedita
        let (next_k, prev_k, esc_handled, v, f, wheel) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::Space) || i.key_pressed(egui::Key::PageDown),
                i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::PageUp) || i.key_pressed(egui::Key::Backspace),
                false,
                i.key_pressed(egui::Key::V),
                i.key_pressed(egui::Key::H) && !i.modifiers.ctrl,
                i.smooth_scroll_delta.y,
            )
        });
        let _ = esc_handled;
        // Ctrl + rueda: zoom (todos los modos) · Ctrl+0 vuelve al tamaño normal · A: lectura automática
        let (zd, reset_zoom, auto_k) = ui.input(|i| (i.zoom_delta(), i.modifiers.ctrl && (i.key_pressed(egui::Key::Num0) || i.key_pressed(egui::Key::Escape) && false), i.key_pressed(egui::Key::A) && !i.modifiers.ctrl));
        let _ = zd;
        // Ctrl + rueda: un clic de la rueda = un paso de 10%. Se leen los eventos crudos de la rueda
        // (cada clic llega una sola vez); con touchpad se junta el desplazamiento hasta ~1 clic.
        let steps: i32 = ui.input(|i| {
            let mut s = 0;
            for e in &i.raw.events {
                if let egui::Event::MouseWheel { unit, delta, modifiers, .. } = e {
                    if !modifiers.ctrl && !modifiers.command {
                        continue;
                    }
                    match unit {
                        egui::MouseWheelUnit::Line | egui::MouseWheelUnit::Page => {
                            if delta.y > 0.0 {
                                s += 1;
                            } else if delta.y < 0.0 {
                                s -= 1;
                            }
                        }
                        egui::MouseWheelUnit::Point => s += (delta.y * 1000.0) as i32, // se junta abajo
                    }
                }
            }
            s
        });
        // por partes (Z) ya acerca cada parte: ahí no hay zoom aparte (mezclarlos hacía saltos raros)
        let parts_mode = self.store.parts && !vertical;
        if parts_mode && (self.store.zoom != 1.0 || ((steps != 0 || reset_zoom) && ui.rect_contains_pointer(main))) {
            if self.store.zoom != 1.0 || steps != 0 {
                self.toast(i18n::tr("Por partes no usa zoom: apretá Z para volver a la hoja entera"));
            }
            self.store.zoom = 1.0;
            if let Some(rd) = self.reader.as_mut() {
                rd.zacc = 0.0;
            }
            self.mark_dirty();
        } else if steps != 0 && ui.rect_contains_pointer(main) {
            if let Some(rd) = self.reader.as_mut() {
                let step = if steps.abs() >= 1000 {
                    // touchpad: juntamos puntos hasta ~50 px
                    rd.zacc += steps as f32 / 1000.0;
                    if rd.zacc.abs() >= 50.0 {
                        let s = rd.zacc.signum();
                        rd.zacc = 0.0;
                        s as i32
                    } else {
                        0
                    }
                } else {
                    steps.signum()
                };
                if step != 0 {
                    self.store.zoom = ((self.store.zoom * 10.0).round() + step as f32).clamp(5.0, 50.0) / 10.0;
                }
                rd.zoom_time = t;
            }
            self.mark_dirty();
        }
        if reset_zoom {
            self.store.zoom = 1.0;
            if let Some(rd) = self.reader.as_mut() {
                rd.zoom_time = t;
            }
            self.mark_dirty();
        }
        if auto_k {
            let secs = self.store.timer_secs.max(1.0) as f64;
            if let Some(rd) = self.reader.as_mut() {
                rd.auto = !rd.auto;
                rd.auto_time = t;
                rd.timer_next = t + secs;
            }
        }
        let zoom = self.store.zoom;
        let parts_on = self.store.parts && !vertical && self.store.zoom <= 1.01;
        if next_k && !vertical {
            if parts_on {
                if let Some(rd) = self.reader.as_mut() {
                    rd.wheel = -1000.0;
                }
            } else {
                act = Act::Next;
            }
        }
        if prev_k && !vertical {
            if parts_on {
                if let Some(rd) = self.reader.as_mut() {
                    rd.wheel = 1000.0;
                }
            } else {
                act = Act::Prev;
            }
        }
        if v {
            act = Act::ToggleDouble;
        }
        if f {
            act = Act::Fav;
        }
        let over_auto = band_on && self.reader.as_ref().is_some_and(|r| ui.rect_contains_pointer(r.auto_rect));
        let pop_open = band_on && (self.music_open || self.reader.as_ref().is_some_and(|r| r.pop != 0));
        let over_pop = pop_open && ptr.is_some_and(|q| self.reader.as_ref().is_some_and(|r| r.pop_rect.expand(8.0).contains(q)));
        if over_auto && wheel != 0.0 {
            if let Some(rd) = self.reader.as_mut() {
                rd.wacc += wheel;
                if rd.wacc.abs() > 40.0 {
                    let up = rd.wacc > 0.0;
                    rd.wacc = 0.0;
                    if self.store.auto_timer || !vertical {
                        self.store.timer_secs = timer_step(self.store.timer_secs, up);
                    } else {
                        self.store.auto_speed = speed_step(self.store.auto_speed, up);
                    }
                    self.mark_dirty();
                }
            }
        }
        let in_main = ui.rect_contains_pointer(main) && !band_over && !over_auto && !over_pop;
        if band_over && wheel != 0.0 {
            self.store.music_volume = (self.store.music_volume + wheel / 600.0).clamp(0.0, 2.0);
            self.music.set_volume(self.store.music_volume);
            self.mark_dirty();
        }
        // recién cambiaste de hoja, de parte o de capítulo: la página se queda quieta hasta un giro nuevo
        let turned = ui.input(|i| i.raw.events.iter().any(|e| matches!(e, egui::Event::MouseWheel { delta, .. } if delta.y != 0.0)));
        let counts = self.reader.as_mut().is_none_or(|rd| {
            let ready = rd.pages.is_some();
            rd.rest.frame(t, turned, wheel != 0.0, ready)
        });
        if !counts {
            ui.ctx().request_repaint();
        }
        let wheel = if counts { wheel } else { 0.0 };
        let mut v_finished = false;
        let mut v_go: Option<Act> = None;
        if vertical {
            (v_finished, v_go) = self.vertical_ui(ui, main, t, if in_main { wheel } else { 0.0 });
        }
        if let Some(rd) = self.reader.as_mut().filter(|_| !vertical) {
            if in_main && wheel != 0.0 {
                rd.scroll_time = t;
                rd.wheel_t = t;
            }
            if in_main && wheel != 0.0 {
                // con zoom la hoja la mueve el mouse (no la rueda): la rueda pasa de hoja como siempre
                rd.wheel += wheel;
            }
            // lectura automática en simple/doble: pasa de página cada X segundos
            if rd.auto && rd.ended.is_none() && t >= rd.timer_next && rd.pages.as_ref().is_some_and(|p| p.is_ok()) {
                rd.timer_next = t + self.store.timer_secs.max(1.0) as f64;
                act = Act::Next;
            }
            // con HOJA, la ruedita va doblando la punta de abajo de a poco; al llegar al tope da vuelta la
            // página. Si la soltás, la punta queda donde estaba hasta que sigas girando para un lado o el otro.
            // por partes: la rueda recorre las partes de la hoja (o del par) y recién después pasa
            if parts_on {
                let view = rd.view(dbl);
                let total: usize = view.iter().map(|i| rd.parts_of(*i)).sum::<usize>().max(1);
                let k = rd.part.min(total - 1);
                // un giro de rueda = una parte (lo que sobra del mismo giro lo descarta `rest`)
                // en la última parte, bajar dobla la punta como siempre (te avisa que vas a pasar de hoja)
                let last_fwd = k + 1 >= total && rd.wheel < 0.0 && rd.wheel > -1000.0;
                if last_fwd && self.store.page_anim >= 2 {
                    // lo maneja la punta de abajo
                } else if k == 0 && rd.wheel > 0.0 && rd.wheel < 1000.0 && (self.store.page_anim == 3 || self.store.page_anim == 2 && !(dbl && view.len() == 2)) && rd.before(rd.first(dbl), dbl).is_some() {
                    // lo maneja la hoja que se inclina
                } else if rd.wheel <= -50.0 {
                    rd.wheel = 0.0;
                    rd.rest.hold(t, 0.3);
                    if k + 1 < total {
                        rd.part = k + 1;
                    } else {
                        rd.part = 0;
                        act = Act::Next;
                    }
                } else if rd.wheel >= 50.0 {
                    rd.wheel = 0.0;
                    rd.rest.hold(t, 0.3);
                    if k > 0 {
                        rd.part = k - 1;
                    } else {
                        rd.part = usize::MAX;
                        act = Act::Prev;
                    }
                }
            }
            let at_last_part = parts_on && {
                let view = rd.view(dbl);
                let total: usize = view.iter().map(|i| rd.parts_of(*i)).sum::<usize>().max(1);
                rd.part >= total - 1
            };
            let at_first_single = parts_on && rd.part == 0 && rd.wheel > 0.0 && (self.store.page_anim == 3 || !(dbl && rd.view(dbl).len() == 2));
            let peel = self.store.page_anim >= 2 && (!parts_on || (at_last_part && rd.wheel < 0.0) || at_first_single);
            let thr = if peel { PEEL_THR } else { 70.0 };
            let dt = (t - rd.peel_frame).clamp(0.0, 0.1) as f32;
            rd.peel_frame = t;
            if peel {
                // no hay para dónde doblar: en la primera página para atrás, o con el capítulo terminado
                if (rd.wheel > 0.0 && rd.before(rd.first(dbl), dbl).is_none()) || (rd.wheel < 0.0 && rd.ended.is_some()) {
                    rd.wheel = 0.0;
                }
                // la punta se queda como la dejaste: girando para el otro lado se vuelve a bajar
                let _ = dt;
            }
            if rd.wheel <= -thr {
                rd.wheel = 0.0;
                rd.peel_commit = if peel { 1.0 } else { 0.0 };
                if parts_on {
                    rd.part = 0;
                }
                act = Act::Next;
            } else if rd.wheel >= thr {
                rd.wheel = 0.0;
                rd.peel_commit = if peel { 1.0 } else { 0.0 };
                if parts_on {
                    rd.part = usize::MAX;
                }
                act = Act::Prev;
            }
        }

        let rd = self.reader.as_ref().unwrap();
        let p = ui.painter_at(main);
        let series = &self.series[si];
        let chapter = &series.chapters[ci];
        let epn = chapter.number(ci);
        let n = rd.len();
        let view = rd.view(dbl);

        // la página no tiene zonas de clic (se pasa con la ruedita, las flechas o la barrita):
        // así un clic nunca hace algo distinto según dónde caiga. Con zoom se arrastra para moverla.
        // con zoom la hoja sigue al mouse (sin arrastrar); doble clic la deja entera y centrada
        let zsense = if vertical { egui::Sense::hover() } else { egui::Sense::click() };
        let rm = ui.interact(main, Id::new("zone_m"), zsense);
        if !vertical && rm.double_clicked() && zoom > 1.01 {
            self.store.zoom = 1.0;
            self.mark_dirty();
        }
        let zoom = self.store.zoom;
        let mouse = ui.input(|i| i.pointer.hover_pos()).filter(|q| main.contains(*q));
        let dt_cam = ui.input(|i| i.stable_dt).min(0.05);
        let rd = self.reader.as_ref().unwrap();

        // páginas
        let mut paged_pan: Option<(Vec2, Vec2)> = None;
        let mut cam_now: Option<(f32, Vec2)> = None;
        let mut paged_col: Option<(f32, f32)> = None;
        let hide_ui = !chrome;
        match &rd.pages {
            None => {
                text(&p, main.center(), Align2::CENTER_CENTER, i18n::tr("abriendo…"), dela(28.0), INK);
            }
            Some(Err(e)) => {
                let bar = Rect::from_center_size(main.center(), Vec2::new(main.width() + 80.0, 110.0));
                skew_box(&p, bar, 40.0, INK, Stroke::NONE);
                text(&p, bar.center() - Vec2::new(0.0, 14.0), Align2::CENTER_CENTER, i18n::tr("NO SE PUDO ABRIR"), dela(40.0), WHITE);
                text(&p, bar.center() + Vec2::new(0.0, 30.0), Align2::CENTER_CENTER, e, body(15.0), ORANGE);
            }
            Some(Ok(_)) if rd.ended.is_none() && !vertical => {
                let avail = main.shrink2(Vec2::new(60.0, 50.0));
                let sizes: Vec<Vec2> = view.iter().map(|i| rd.tex.get(if *i >= BLANK { &view[0] } else { i }).map(|t| t.size_vec2()).unwrap_or(Vec2::new(1000.0, 1450.0))).collect();
                let h_fit = avail.height();
                // entre dos hojas hay un hilito; las mitades de un mismo escaneo van pegadas
                let gap = if view.first().is_some_and(|i| *i >= RIGHT) { 0.0 } else { 4.0 };
                let total_w: f32 = sizes.iter().map(|s| s.x / s.y * h_fit).sum::<f32>() + gap * (sizes.len() as f32 - 1.0);
                let scale = if total_w > avail.width() { avail.width() / total_w } else { 1.0 };
                // ---- cámara: qué zoom y qué corrimiento se quieren
                let h0 = h_fit * scale;
                let w0: Vec<f32> = sizes.iter().map(|s| s.x / s.y * h0).collect();
                let tw0: f32 = w0.iter().sum::<f32>() + gap * (w0.len() as f32 - 1.0);
                let parts_on = self.store.parts && zoom <= 1.01;
                let pa = self.store.page_anim;
                let turn_len = if pa >= 2 && rd.turn_from != usize::MAX { PARTS_OUT + if pa == 3 { 0.0 } else { PEEL_SECS } * (1.0 - rd.turn_peel.clamp(0.0, 1.0)) as f64 + FLIP_SECS } else { 0.3 };
                let turning = parts_on && rd.turn_time > 0.0 && t - rd.turn_time < turn_len;
                let (want_z, want_pan) = if turning {
                    (1.0, Vec2::ZERO)
                } else if parts_on {
                    // por partes: la parte (de la hoja derecha y después la izquierda, como manga) llena la pantalla
                    let mut regions: Vec<Rect> = vec![];
                    // posición de cada hoja en el par (dibujadas de izquierda a derecha, al revés de la vista)
                    let mut xs_of: HashMap<usize, (f32, f32)> = HashMap::new();
                    let mut xx = 0.0;
                    for (idx, w) in view.iter().copied().zip(w0.iter().copied()).rev() {
                        xs_of.insert(idx, (xx, w));
                        xx += w + gap;
                    }
                    for idx in view.iter() {
                        let (x0, w) = xs_of.get(idx).copied().unwrap_or((0.0, tw0));
                        let sp = rd.splits.get(idx).cloned().unwrap_or_else(|| if *idx >= BLANK { vec![] } else { vec![(0.0, 1.0)] });
                        for (a, b) in sp {
                            regions.push(Rect::from_min_max(Pos2::new(x0, a * h0), Pos2::new(x0 + w, b * h0)));
                        }
                    }
                    let k = rd.part.min(regions.len().saturating_sub(1));
                    let reg = regions.get(k).copied().unwrap_or(Rect::from_min_size(Pos2::ZERO, Vec2::new(tw0, h0)));
                    let z = (main.width() * 0.96 / reg.width()).min(main.height() * 0.96 / reg.height()).max(1.0);
                    let c = reg.center();
                    (z, Vec2::new(tw0 * z / 2.0 - c.x * z, h0 * z / 2.0 - c.y * z))
                } else if zoom > 1.01 {
                    // zoom que sigue al mouse: según dónde está, se ve esa parte de la hoja (sin arrastrar)
                    let (tw, h) = (tw0 * zoom, h0 * zoom);
                    let pm = Vec2::new(((tw - main.width()) / 2.0 + 30.0).max(0.0), ((h - main.height()) / 2.0 + 30.0).max(0.0));
                    let f = mouse.map(|q| {
                        let inner = main.shrink2(main.size() * 0.12);
                        Vec2::new(((q.x - inner.center().x) / (inner.width() / 2.0)).clamp(-1.0, 1.0), ((q.y - inner.center().y) / (inner.height() / 2.0)).clamp(-1.0, 1.0))
                    });
                    let keep = if rd.pan_max.x > 0.0 || rd.pan_max.y > 0.0 { rd.cam_pan } else { Vec2::ZERO };
                    (zoom, f.map(|f| Vec2::new(-f.x * pm.x, -f.y * pm.y)).unwrap_or(keep))
                } else {
                    // al 100%: entera y centrada (antes quedaba corrida si la habías movido con zoom)
                    (1.0, Vec2::ZERO)
                };
                // suave: la cámara va hacia lo pedido
                let k = 1.0 - (-dt_cam * 14.0).exp();
                let (cz, cp) = (rd.cam_z + (want_z - rd.cam_z) * k, rd.cam_pan + (want_pan - rd.cam_pan) * k);
                let settled = (cz - want_z).abs() < 0.002 && (cp - want_pan).length() < 0.5;
                let (cz, cp) = if settled { (want_z, want_pan) } else { (cz, cp) };
                if !settled {
                    ui.ctx().request_repaint();
                }
                let ez = cz;
                let h = h0 * ez;
                let widths: Vec<f32> = sizes.iter().map(|s| s.x / s.y * h).collect();
                let tw: f32 = widths.iter().sum::<f32>() + gap * (widths.len() as f32 - 1.0);
                let pan_max = Vec2::new(((tw - main.width()) / 2.0 + 30.0).max(0.0), ((h - main.height()) / 2.0 + 30.0).max(0.0));
                let pan = cp;
                cam_now = Some((ez, cp));
                let anim = self.store.page_anim;
                let single = !(dbl && view.len() == 2);
                let card_back = anim == 2 && single && rd.turn_dir < 0.0;
                let ph1 = if anim == 2 && !card_back { PEEL_SECS * (1.0 - rd.turn_peel.clamp(0.0, 1.0)) as f64 } else { 0.0 };
                // por partes: primero la cámara se aleja a la hoja entera, recién ahí se da vuelta como un tomo
                // de papel, y después acerca a la parte que toca
                let turn_t = rd.turn_time + if parts_on && anim >= 2 { PARTS_OUT } else { 0.0 };
                let a = ((t - turn_t) / if anim >= 2 { ph1 + FLIP_SECS } else { 0.45 }) as f32;
                // mientras dura el cambio de página hay que seguir dibujando (si no, queda congelado en blanco
                // hasta que muevas el mouse)
                if a < 1.0 {
                    ui.ctx().request_repaint();
                }
                let (slide, op) = if anim == 1 { ((1.0 - ease_out(a)) * -80.0 * rd.turn_dir, ease_out(a * 1.6)) } else { (0.0, 1.0) };
                let flipping = anim >= 2 && a < 1.0 && rd.turn_from != usize::MAX && view.first() != rd.view_at(rd.turn_from, dbl).first();
                let mut x = main.center().x - tw / 2.0 + slide + pan.x;
                let xs = main.center().x - tw / 2.0 + pan.x;
                paged_col = Some(((xs - 4.0).max(main.left()), (xs + tw + 12.0).min(main.right())));
                let y = main.center().y - h / 2.0 + pan.y;
                // derecha a izquierda: la primera página va a la derecha
                let order: Vec<(usize, f32)> = view.iter().copied().zip(widths.iter().copied()).rev().collect();
                // hoja simple, rueda para arriba: la anterior asoma de atrás por la derecha (te avisa que volvés)
                let tilt = if anim == 2 && single && !flipping && rd.wheel > 0.0 && rd.ended.is_none() && rd.before(rd.first(dbl), dbl).is_some() && (!parts_on || rd.part == 0) {
                    Some(ease_out((rd.wheel / PEEL_THR).clamp(0.0, 1.0)))
                } else {
                    None
                };
                // TOMO: mientras girás la rueda, el tomo entero se inclina hacia el lado al que vas
                let tome_tilt = if anim == 3 && !flipping && rd.wheel != 0.0 && rd.ended.is_none() && !(rd.wheel > 0.0 && rd.before(rd.first(dbl), dbl).is_none()) && {
                    let total: usize = view.iter().map(|i| rd.parts_of(*i)).sum::<usize>().max(1);
                    !parts_on || (rd.wheel < 0.0 && rd.part >= total - 1) || (rd.wheel > 0.0 && rd.part == 0)
                } {
                    Some(-rd.wheel.signum() * ease_out((rd.wheel.abs() / PEEL_THR).clamp(0.0, 1.0)) * TOME_PRE)
                } else {
                    None
                };
                let aspect = |i: usize| rd.tex.get(&if i >= BLANK { page_of(i) } else { i }).map(|t| t.size_vec2()).map(|s| s.x / s.y.max(1.0)).unwrap_or(0.69);
                let tid0 = |i: usize| rd.tex.get(&i).map(|tx| tx.id());
                // dónde va una vista (una hoja o el par) con su propio ancho: si las hojas tienen otro
                // tamaño, cada una se dibuja con el suyo (antes la vieja se estiraba al de la nueva)
                let view_rect = |v: &[usize]| {
                    let wsum: f32 = v.iter().map(|&i| h * aspect(i)).sum::<f32>() + gap * v.len().saturating_sub(1) as f32;
                    Rect::from_center_size(Pos2::new(xs + tw / 2.0, y + h / 2.0), Vec2::new(wsum, h))
                };
                // las hojas de una vista, con su tramo del ancho (izquierda a derecha como se ven)
                let pieces = |v: &[usize]| -> Vec<(Option<egui::TextureId>, f32, f32)> {
                    if v.len() == 2 {
                        let (wl, wr) = (aspect(v[1]), aspect(v[0]));
                        let fl = wl / (wl + wr);
                        vec![(tid0(v[1]), 0.0, fl), (tid0(v[0]), fl, 1.0)]
                    } else {
                        v.first().map(|&i| vec![(tid0(i), 0.0, 1.0)]).unwrap_or_default()
                    }
                };
                let shadow = Rect::from_min_size(Pos2::new(x, y), Vec2::new(tw, h)).translate(Vec2::splat(12.0));
                // (la hoja que vuelve se apoya encima: la sombra de la página sigue igual)
                if tome_tilt.is_none() && !(flipping && anim == 3) {
                    p.rect_filled(shadow, 0.0, alpha(INK, op));
                }
                // una hoja (o su lugar mientras carga)
                let flat = |idx: usize, pr: Rect| match rd.tex.get(&idx) {
                    Some(tx) => {
                        // las mitades de un mismo escaneo se tocan en el medio, sin el hilito
                        let mut pr = pr;
                        if idx >= LEFT {
                            pr.max.x += gap / 2.0;
                        } else if idx >= RIGHT {
                            pr.min.x -= gap / 2.0;
                        }
                        page_in(&p, tx.id(), pr, 1.0);
                    }
                    None => {
                        p.rect_filled(pr, 0.0, PAPER);
                    }
                };
                let tid = |idx: usize| rd.tex.get(&idx).map(|tx| tx.id());
                if flipping {
                    // la hoja se da vuelta como en un tomo de papel (derecha a izquierda): primero se dobla
                    // la punta de abajo y después gira
                    let el = t - turn_t;
                    let e = ease_out((((el - ph1) / FLIP_SECS) as f32).clamp(0.0, 1.0));
                    let old = rd.view_at(rd.turn_from, dbl);
                    let fwd = rd.turn_dir > 0.0;
                    if anim == 3 {
                        // TOMO: gira entero; del otro lado, a donde vas (siguiente hacia un lado, anterior al otro)
                        let block = Rect::from_min_size(Pos2::new(xs, y), Vec2::new(tw, h));
                        let sign = if fwd { 1.0 } else { -1.0 };
                        let a0 = sign * TOME_PRE * rd.turn_peel.clamp(0.0, 1.0);
                        let ang = if el < 0.0 { a0 } else { a0 + (sign * std::f32::consts::PI - a0) * e };
                        tome_flip(&p, view_rect(&old), block, &pieces(&old), &pieces(&view), ang);
                    } else if card_back && el >= 0.0 {
                        // hoja simple para atrás: como en un tomo, la anterior vuelve desde atrás del lomo, se
                        // levanta y cae encima de la actual (el avance, al revés). Sin doblar la punta.
                        let pr = Rect::from_min_size(Pos2::new(xs, y), Vec2::new(tw, h));
                        let l0 = 2.0 - (2.0 - PEEK_TO) * rd.turn_peel.clamp(0.0, 1.0);
                        leaf_back(&p, view_rect(&old[..1]), pr, tid(old[0]), tid(view[0]), l0 * (1.0 - e));
                    } else if el < 0.0 {
                        // por partes: la cámara todavía se está alejando, la hoja vieja quieta
                        if dbl && view.len() == 2 && old.len() == 2 {
                            let left = Rect::from_min_size(Pos2::new(xs, y), Vec2::new(widths[1], h));
                            let right = Rect::from_min_size(Pos2::new(left.right() + gap, y), Vec2::new(widths[0], h));
                            flat(old[1], left);
                            flat(old[0], right);
                        } else {
                            flat(old[0], view_rect(&old[..1]));
                        }
                    } else if el < ph1 {
                        let k = rd.turn_peel + (1.0 - rd.turn_peel) * ease_out((el / ph1) as f32);
                        if dbl && view.len() == 2 && old.len() == 2 {
                            let left = Rect::from_min_size(Pos2::new(xs, y), Vec2::new(widths[1], h));
                            let right = Rect::from_min_size(Pos2::new(left.right() + gap, y), Vec2::new(widths[0], h));
                            let (nl, nr, ol, or) = (view[1], view[0], old[1], old[0]);
                            flat(ol, left);
                            flat(or, right);
                            if fwd {
                                dog_ear(&p, left, tid(ol), tid(nl), tid(nr), true, k);
                            } else {
                                dog_ear(&p, right, tid(or), tid(nr), tid(nl), false, k);
                            }
                        } else {
                            let pr = view_rect(&old[..1]);
                            flat(old[0], pr);
                            dog_ear(&p, pr, tid(old[0]), tid(view[0]), None, fwd, k);
                        }
                    } else if dbl && view.len() == 2 && old.len() == 2 {
                        // doble: la hoja de la izquierda gira sobre el lomo y cae del lado derecho
                        let left = Rect::from_min_size(Pos2::new(xs, y), Vec2::new(widths[1], h));
                        let right = Rect::from_min_size(Pos2::new(left.right() + gap, y), Vec2::new(widths[0], h));
                        let spine = left.right() + gap / 2.0;
                        let (nl, nr, ol, or) = (view[1], view[0], old[1], old[0]);
                        if fwd {
                            flat(nl, left);
                            flat(or, right);
                            page_leaf(&p, tid(ol), tid(nr), left, spine, e);
                        } else {
                            flat(ol, left);
                            flat(nr, right);
                            page_leaf(&p, tid(nl), tid(or), left, spine, 1.0 - e);
                        }
                    } else {
                        // simple: la hoja gira sobre el lomo (a la derecha) curvándose desde la punta de abajo
                        let pr = Rect::from_min_size(Pos2::new(xs, y), Vec2::new(tw, h));
                        // la hoja que gira es la página que dejás (de los dos lados); abajo aparece la nueva.
                        // Para atrás es lo mismo al revés: la anterior sale de atrás y se apoya encima.
                        let (under, leaf, la) = if fwd { (view[0], old[0], e) } else { (old[0], view[0], 1.0 - e) };
                        let (behind, ang, k) = single_flip(la);
                        // pasado el lomo, la hoja se corre hacia atrás de la página de abajo
                        // cada hoja con su tamaño (no se estira la vieja al de la nueva)
                        let _ = pr;
                        let (ur, lfr) = (view_rect(&[under]), view_rect(&[leaf]));
                        let lr = lfr.translate(Vec2::new(-k * lfr.width() * 0.95, 0.0));
                        if behind {
                            page_leaf(&p, tid(leaf), tid(leaf), lr, lr.right(), ang);
                            flat(under, ur);
                        } else {
                            flat(under, ur);
                            page_leaf(&p, tid(leaf), tid(leaf), lfr, lfr.right(), ang);
                        }
                    }
                }
                if let Some(ang) = tome_tilt {
                    let block = Rect::from_min_size(Pos2::new(xs, y), Vec2::new(tw, h));
                    tome_flip(&p, block, block, &pieces(&view), &[], ang);
                }
                if let (Some(out), Some(&cur)) = (tilt, view.first()) {
                    let pr = Rect::from_min_size(Pos2::new(xs, y), Vec2::new(tw, h));
                    let back = rd.before(rd.first(dbl), dbl).and_then(|b| rd.view_at(b, dbl).last().copied());
                    let prev = back.and_then(|i| tid(i));
                    // sale de atrás del lomo de a poco: primero el canto, después se va abriendo
                    let prev_r = back.map(|i| view_rect(&[i])).unwrap_or(pr);
                    leaf_back(&p, pr, prev_r, tid(cur), prev, 2.0 - (2.0 - PEEK_TO) * out);
                }
                for (idx, w) in order.into_iter().filter(|_| !flipping && tilt.is_none() && tome_tilt.is_none()) {
                    let pr = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h));
                    match rd.tex.get(&idx) {
                        Some(tx) => {
                            page_in(&p, tx.id(), pr, op);
                        }
                        None => {
                            p.rect_filled(pr, 0.0, alpha(if idx >= BLANK { PAPER } else { Color32::from_rgb(0xff, 0xfe, 0xfb) }, op));
                            if idx >= BLANK {
                                x += w + gap;
                                continue;
                            }
                            let msg = rd.failed.get(&idx).map(|e| tf!("no se pudo leer: {e}", "couldn't read: {e}")).unwrap_or_else(|| i18n::tr("cargando…").into());
                            text(&p, pr.center(), Align2::CENTER_CENTER, &msg, body(15.0), INK);
                        }
                    }
                    x += w + gap;
                }
                // HOJA: la punta doblada mientras girás la ruedita (te avisa que estás por pasar)
                // (por partes no: ahí la rueda solo recorre la hoja)
                // (para atrás en hoja simple no hay punta: se inclina la hoja entera, arriba)
                if anim == 2 && (rd.wheel < 0.0 || (!single && !parts_on)) && !flipping && rd.wheel != 0.0 && rd.ended.is_none() {
                    let k = ease_out((rd.wheel.abs() / PEEL_THR).clamp(0.0, 1.0));
                    let fwd = rd.wheel < 0.0;
                    let f = rd.first(dbl);
                    let next = rd.after(f, dbl).map(|b| rd.view_at(b, dbl)).unwrap_or_default();
                    let prev = rd.before(f, dbl).map(|b| rd.view_at(b, dbl)).unwrap_or_default();
                    let at = |i: Option<&usize>| i.and_then(|i| tid(*i));
                    if dbl && view.len() == 2 {
                        let left = Rect::from_min_size(Pos2::new(xs, y), Vec2::new(widths[1], h));
                        let right = Rect::from_min_size(Pos2::new(left.right() + gap, y), Vec2::new(widths[0], h));
                        if fwd {
                            dog_ear(&p, left, tid(view[1]), at(next.get(1)), at(next.first()), true, k);
                        } else {
                            dog_ear(&p, right, tid(view[0]), at(prev.first()), at(prev.get(1)), false, k);
                        }
                    } else if let Some(&cur) = view.first() {
                        let pr = Rect::from_min_size(Pos2::new(xs, y), Vec2::new(tw, h));
                        let under = if fwd { at(next.first()) } else { at(prev.last()) };
                        // la punta que se levanta muestra la hoja a la que vas (como el dorso en doble),
                        // no un papel gris vacío
                        dog_ear(&p, pr, tid(cur), under, under, fwd, k);
                    }
                }
                if anim == 1 && a < 0.55 {
                    p.rect_filled(main, 0.0, alpha(WHITE, 0.85 * (1.0 - a / 0.55)));
                }
                paged_pan = Some((pan, pan_max));
            }
            _ => {}
        }

        if let Some((pan, pan_max)) = paged_pan {
            if let Some(r) = self.reader.as_mut() {
                r.pan = pan;
                r.pan_max = pan_max;
            }
        }
        if let (Some((z, c)), Some(r)) = (cam_now, self.reader.as_mut()) {
            r.cam_z = z;
            r.cam_pan = c;
        }
        if let (Some(c), Some(r)) = (paged_col, self.reader.as_mut()) {
            r.col_x = c;
            let last = *view.last().unwrap_or(&0);
            r.pct = ((last + 1) as f32 / r.len().max(1) as f32).clamp(0.0, 1.0);
        }
        let rd = self.reader.as_ref().unwrap();
        // simple/doble: barrita con porcentaje (clic o arrastre para saltar) y lectura automática
        let (vis_meter, vis_bar) = (rd.vis_meter, rd.vis_bar);
        if !vertical && rd.ended.is_none() && rd.pages.as_ref().is_some_and(|p| p.is_ok()) && n > 0 && !hide_ui && (vis_meter || vis_bar) {
            let last = *view.last().unwrap_or(&0);
            let colx = rd.col_x.0;
            let slim = pmode;
            let meter = if slim { meter_rect_v(main, colx.max(main.left() + 32.0)) } else { meter_rect(main) };
            let mresp = ui.interact(meter.expand2(Vec2::new(18.0, 6.0)), Id::new("p_meter"), if vis_meter { egui::Sense::click_and_drag() } else { egui::Sense::hover() });
            if mresp.hovered() || mresp.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
            }
            let dragging = mresp.dragged() || mresp.is_pointer_button_down_on();
            let mut shown = last;
            if let Some(q) = mresp.interact_pointer_pos().filter(|_| dragging || mresp.clicked()) {
                let f = ((q.y - meter.top()) / meter.height()).clamp(0.0, 1.0);
                let target = ((f * n as f32).ceil() as usize).clamp(1, n) - 1;
                shown = target;
                if let Some(r) = self.reader.as_mut() {
                    if r.page != target {
                        r.page = target;
                        r.half = false;
                        r.pan = Vec2::new(0.0, 1e6);
                    }
                }
                if mresp.drag_stopped() || mresp.clicked() {
                    self.save_progress();
                }
            }
            if vis_meter {
                if slim {
                    draw_meter_v(&p, meter, (shown + 1) as f32 / n as f32, shown, n, dragging);
                } else {
                    draw_meter(&p, main, (shown + 1) as f32 / n as f32, shown, n, dragging);
                }
            }
            if vis_bar {
                self.auto_bar(ui, &p, main, t, true);
            }
        }
        if band_on {
            self.band_front(ui, main, t, band_hov, aside_w);
            if let Some(a) = self.p_number_ctl(ui, main, t) {
                v_go = Some(a);
            }
            if let Some(a) = self.p_tabs(ui, main, t, band_over) {
                v_go = Some(a);
            }
        }
        // por partes: en qué parte estás (las rayitas de la derecha)
        if self.store.parts && !vertical && zoom <= 1.01 {
            if let Some(rd) = self.reader.as_ref().filter(|r| r.ended.is_none()) {
                let view = rd.view(dbl);
                let total: usize = view.iter().map(|i| rd.parts_of(*i)).sum::<usize>().max(1);
                if total > 1 {
                    let k = rd.part.min(total - 1);
                    let x = main.right() - 18.0;
                    let y0 = main.center().y - total as f32 * 15.0;
                    for j in 0..total {
                        let rr = Rect::from_min_size(Pos2::new(x, y0 + j as f32 * 30.0), Vec2::new(8.0, 24.0));
                        p.rect(rr, 0.0, if j == k { ORANGE } else { alpha(INK, 0.6) }, Stroke::new(2.0, WHITE), egui::StrokeKind::Middle);
                    }
                }
            }
        }
        if zoom != 1.0 {
            let zt = self.reader.as_ref().map(|r| r.zoom_time).unwrap_or(-10.0);
            let za = (1.0 - ((t - zt) as f32 - 1.0).max(0.0)).clamp(0.0, 1.0);
            if za > 0.0 {
                let zr = Rect::from_center_size(main.center_top() + Vec2::new(0.0, 90.0), Vec2::new(150.0, 36.0));
                skew_box(&p, zr, 10.0, alpha(INK, za), Stroke::NONE);
                p.text(zr.center(), Align2::CENTER_CENTER, format!("zoom {}%", (zoom * 100.0).round()), body(15.0), alpha(WHITE, za));
                ui.ctx().request_repaint();
            }
        }
        let rd = self.reader.as_ref().unwrap();
        let series = &self.series[si];
        let chapter = &series.chapters[ci];

        // encabezado
        let mut show_ui = false;
        let tag = Rect::from_min_size(main.min + Vec2::new(30.0, 24.0), Vec2::new(90.0, 30.0));
        // siempre, aunque esté todo escondido: una línea finita de progreso a la izquierda y una pestañita del menú
        if float && !self.store.hide_ui {
            let rd = self.reader.as_ref().unwrap();
            let n = rd.len().max(1);
            let f = if vertical { (rd.vpos / n as f32).clamp(0.0, 1.0) } else { ((rd.page + 1) as f32 / n as f32).clamp(0.0, 1.0) };
            let line = Rect::from_min_size(Pos2::new(main.left(), main.top()), Vec2::new(5.0, main.height()));
            if !pmode {
                p.rect_filled(line, 0.0, alpha(INK, 0.25));
                p.rect_filled(Rect::from_min_size(line.min, Vec2::new(5.0, line.height() * f)), 0.0, ORANGE);
            }
            let auto_idle = rd.auto && t - rd.mouse_time > 2.5;
            if aside_w < 5.0 && !auto_idle && !pmode {
                let tab = Rect::from_min_size(Pos2::new(main.right() - 14.0, main.center().y - 40.0), Vec2::new(14.0, 80.0));
                p.rect_filled(tab, 0.0, alpha(INK, 0.55));
                p.text(tab.center(), Align2::CENTER_CENTER, "‹", body(14.0), WHITE);
            }
        }
        if show_head {
        if vertical {
            let tw = p.layout_no_wrap(series.title.clone(), dela(22.0), INK).size().x;
            let back = Rect::from_min_max(tag.min - Vec2::new(14.0, 8.0), Pos2::new(tag.right() + 30.0 + tw, tag.bottom() + 8.0));
            skew_box(&p, back, 12.0, BG, Stroke::new(2.0, INK));
        }
        skew_box(&p, tag, 10.0, INK, Stroke::NONE);
        text(&p, tag.center(), Align2::CENTER_CENTER, &format!("EP.{epn}"), body(14.0), WHITE);
        let tr = text(&p, Pos2::new(tag.right() + 14.0, tag.center().y), Align2::LEFT_CENTER, &series.title, dela(22.0), INK);
        {
            let d = self.store.stats.get(&crate::store::today()).cloned().unwrap_or_default();
            let st = tf!("{} min hoy · {} págs · racha {}", "{} min today · {} pgs · streak {}", (d.secs / 60.0).round(), d.pages, self.store.streak());
            let sr = Rect::from_min_size(Pos2::new(tr.right() + 30.0, tag.top() + 2.0), Vec2::new(st.chars().count() as f32 * 7.6 + 24.0, 26.0));
            skew_box(&p, sr, 8.0, INK, Stroke::NONE);
            p.text(sr.center(), Align2::CENTER_CENTER, st, body(12.0), WHITE);
        }
        if !vertical {
            text(&p, Pos2::new(main.right() - 26.0, main.bottom() - 26.0), Align2::RIGHT_BOTTOM, i18n::tr("← sig · ant → · rueda · V modo · A auto · H ocultar"), body(12.0), INK);
        }
        } else if self.store.hide_ui && self.reader.as_ref().is_some_and(|r| t - r.mouse_time < 1.5) {
            // interfaz escondida con H: al mover el mouse aparece cómo volver
            let pr = Rect::from_min_size(Pos2::new(main.right() - 230.0, main.top() + 18.0), Vec2::new(210.0, 34.0));
            if skew_button(ui, pr, i18n::tr("MOSTRAR INTERFAZ (F)"), INK, WHITE, body(13.0), Id::new("show_ui")).clicked() {
                show_ui = true;
            }
        }
        if matches!(chapter.kind, crate::library::Kind::Web) && rd.pages.is_none() {
            text(&p, main.center() + Vec2::new(0.0, 40.0), Align2::CENTER_CENTER, i18n::tr("trayendo las páginas…"), body(15.0), INK);
        }

        // placa de título al abrir el capítulo
        let mut skip_card = false;
        let ca = (t - rd.card_time) as f32;
        if self.store.title_card && ca < 2.5 && rd.ended.is_none() {
            let fade = if ca > 2.1 { 1.0 - (ca - 2.1) / 0.4 } else { 1.0 };
            let skip = ui.interact(main, Id::new("card_skip"), egui::Sense::click());
            self.title_card(&p, main, ca, fade, &epn, &series.title, &chapter.name);
            if skip.clicked() {
                skip_card = true;
                act = Act::None;
            }
        }

        // cierre al terminar
        if let Some(et) = rd.ended {
            let has_next = ci + 1 < series.chapters.len();
            let next_n = if has_next { series.chapters[ci + 1].number(ci + 1) } else { String::new() };
            let e = (t - et) as f32;
            self.eyecatch(&p, main, e, &epn);
            // en automático pasa solo al siguiente a los 3 s
            if rd.auto && has_next {
                let left = (3.0 - e).max(0.0);
                let hb = Rect::from_min_size(Pos2::new(main.left() + 90.0, main.bottom() - 150.0), Vec2::new(360.0, 28.0));
                p.rect_filled(hb, 0.0, alpha(INK, 0.85));
                p.text(Pos2::new(hb.left() + 12.0, hb.center().y), Align2::LEFT_CENTER, tf!("sigue solo en {:.0} s · A para quedarte", "continues by itself in {:.0} s · A to stay", left.ceil()), body(13.0), WHITE);
                ui.ctx().request_repaint();
                if e >= 3.0 {
                    act = Act::Open(si, ci + 1);
                }
            }
            if e > 1.1 {
                let base = Pos2::new(main.left() + 90.0, main.bottom() - 110.0);
                if has_next {
                    let b = Rect::from_min_size(base, Vec2::new(300.0, 58.0));
                    if skew_button(ui, b, &tf!("SIGUIENTE → EP.{next_n}", "NEXT → EP.{next_n}"), ORANGE, INK, dela(20.0), Id::new("next_ep")).clicked() {
                        act = Act::Open(si, ci + 1);
                    }
                }
                let b2 = Rect::from_min_size(base + Vec2::new(if has_next { 320.0 } else { 0.0 }, 0.0), Vec2::new(200.0, 58.0));
                if skew_button(ui, b2, i18n::tr("BIBLIOTECA"), WHITE, INK, dela(18.0), Id::new("to_lib")).clicked() {
                    act = Act::Library;
                }
                let b3 = Rect::from_min_size(base + Vec2::new(if has_next { 540.0 } else { 220.0 }, 0.0), Vec2::new(200.0, 58.0));
                if skew_button(ui, b3, i18n::tr("volver a la pág 1"), INK, WHITE, body(15.0), Id::new("restart")).clicked() {
                    act = Act::Restart;
                }
            }
        }

        if show_ui {
            self.store.hide_ui = false;
            self.mark_dirty();
        }
        let aside = Rect::from_min_max(Pos2::new(full.right() - aside_w, full.top()), full.max);
        if aside.width() > 4.0 {
            if float {
                ui.painter().rect_filled(aside.translate(Vec2::new(-8.0, 0.0)), 0.0, alpha(INK, 0.25));
            }
            if let Some(a2) = self.reader_aside(ui, aside, t, si, ci) {
                act = a2;
            }
        }
        if skip_card {
            if let Some(r) = self.reader.as_mut() {
                r.card_time -= 10.0;
            }
        }
        if v_finished {
            self.finish_chapter();
        }
        if let Some(g) = v_go {
            act = g;
        }
        if let Act::Open(_, c) = act {
            // la lectura automática sigue en el capítulo siguiente
            self.carry_auto = self.reader.as_ref().is_some_and(|r| r.auto);
            // volver al anterior subiendo: arranca desde abajo
            self.open_at_end = vertical && c < ci;
        }
        self.apply(act, t);
    }

    /// Modo vertical: scroll continuo, bajada automática con velocidad y timer.
    /// Después de la última página hay una placa "FIN · CONTINUAR": bajando más se pasa al siguiente.
    /// Devuelve (capítulo terminado recién, acción).
    fn vertical_ui(&mut self, ui: &mut egui::Ui, main: Rect, t: f64, wheel: f32) -> (bool, Option<Act>) {
        let (space, down, up, faster, slower, timer_k) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::Space),
                i.key_pressed(egui::Key::ArrowDown) || i.key_pressed(egui::Key::PageDown) || i.key_pressed(egui::Key::ArrowLeft),
                i.key_pressed(egui::Key::ArrowUp) || i.key_pressed(egui::Key::PageUp) || i.key_pressed(egui::Key::ArrowRight),
                i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals),
                i.key_pressed(egui::Key::Minus),
                i.key_pressed(egui::Key::T),
            )
        });
        let speed = self.store.auto_speed.clamp(1, AUTO_MAX);
        let (timer, secs) = (self.store.auto_timer, self.store.timer_secs.max(1.0));
        let Some(rd) = self.reader.as_mut() else { return (false, None) };
        let n = rd.len();
        if n == 0 || rd.ended.is_some() {
            if rd.ended.is_some() && (up || wheel > 30.0) {
                rd.ended = None;
                rd.overscroll = 0.0;
                rd.turn_time = t;
                rd.turn_from = usize::MAX;
            }
            rd.last_t = t;
            return (false, None);
        }
        let gutter = if self.store.ui_float { 40.0 } else { 150.0 };
        // hasta 500%: si la página queda más ancha que la ventana, se mueve de costado
        // (arrastrando la página)
        let colw = (main.width() - gutter - 60.0).clamp(300.0, 820.0) * self.store.zoom;
        let over = (colw - (main.width() - 40.0)).max(0.0);
        let avg = if rd.aspects.is_empty() { 1.45 } else { rd.aspects.values().sum::<f32>() / rd.aspects.len() as f32 };
        let heights: Vec<f32> = (0..n).map(|i| colw * rd.aspects.get(&i).copied().unwrap_or(avg)).collect();
        let total: f32 = heights.iter().sum::<f32>() + 4.0 * (n as f32 - 1.0);
        let vh = main.height() - 40.0;
        let px_of = |v: f32| -> f32 {
            let v = v.clamp(0.0, n as f32);
            let i = (v.floor() as usize).min(n - 1);
            heights[..i].iter().sum::<f32>() + 4.0 * i as f32 + (v - i as f32) * heights[i]
        };
        let vpos_of = |px: f32| -> f32 {
            let mut acc = 0.0;
            for (i, h) in heights.iter().enumerate() {
                if px < acc + h + 4.0 {
                    return i as f32 + ((px - acc) / h).clamp(0.0, 1.0);
                }
                acc += h + 4.0;
            }
            n as f32
        };
        let dt = (t - rd.last_t).clamp(0.0, 0.1) as f32;
        rd.last_t = t;
        let endh = vh;
        let max_px = (total + 40.0 + endh - vh).max(0.0);
        if rd.start_at_end && rd.aspects.len() >= n.min(3) {
            // llegaste subiendo desde el capítulo siguiente: empezás por la última página, abajo de todo
            rd.start_at_end = false;
            let bottom = (total + 20.0 - vh).max(0.0);
            rd.vpos = vpos_of(bottom);
            rd.extra = 0.0;
        }
        let mut px = px_of(rd.vpos) + if rd.vpos >= n as f32 - 0.0001 { rd.extra } else { 0.0 };
        if space {
            rd.auto_time = t;
            rd.auto = !rd.auto;
            rd.timer_next = t + secs as f64;
            rd.hud_time = t;
        }
        let mut changed_settings = None;
        if faster {
            changed_settings = Some((speed_step(speed, true), timer));
        }
        if slower {
            changed_settings = Some((speed_step(speed, false), timer));
        }
        if timer_k {
            changed_settings = Some((speed, !timer));
        }
        let screen = vh * 0.85;
        if down {
            rd.vanim = Some((t, px, (px + screen).min(max_px + 1.0)));
        }
        if up {
            rd.vanim = Some((t, px, (px - screen).max(0.0)));
        }
        if rd.auto && timer && t >= rd.timer_next && rd.vanim.is_none() {
            rd.vanim = Some((t, px, (px + screen).min(max_px + 1.0)));
            rd.timer_next = t + secs as f64;
        }
        let mut delta = -wheel;
        if rd.auto && !timer {
            delta += SPEEDS[speed as usize] * dt;
        }
        if let Some((t0, a, b)) = rd.vanim {
            let k = ease_out(((t - t0) / 0.4) as f32);
            px = a + (b - a) * k;
            if k >= 1.0 {
                rd.vanim = None;
            }
        }
        px += delta;
        let mut end = false;
        if px >= max_px - 0.5 {
            rd.overscroll += (px - max_px).max(0.0);
            px = max_px;
            // abajo de todo: seguir bajando pasa al siguiente; en automático, espera 3 s
            if rd.overscroll > 260.0 {
                end = true;
            }
            if rd.auto && rd.end_wait.is_none() {
                rd.end_wait = Some(t);
            }
            if rd.end_wait.is_some_and(|w| t - w > 3.0) && rd.auto {
                end = true;
            }
        } else {
            rd.end_wait = None;
            if delta < 0.0 {
                rd.overscroll = 0.0;
            }
        }
        if wheel != 0.0 {
            rd.scroll_time = t;
        }
        // arriba de todo: seguir subiendo vuelve al capítulo anterior (y arranca desde abajo)
        let mut go_prev = false;
        if px < 0.0 {
            rd.over_up += -px;
            px = 0.0;
            if rd.over_up > 260.0 && rd.chapter > 0 {
                go_prev = true;
                rd.over_up = 0.0;
            }
        } else if delta > 0.0 || px > 4.0 {
            rd.over_up = (rd.over_up - 600.0 * dt).max(0.0);
        }
        px = px.max(0.0);
        // barra de progreso: clic o arrastre para ir rápido a cualquier parte del capítulo
        let pm = self.store.ui_float;
        let meter = if pm { meter_rect_v(main, rd.col_x.0.max(main.left() + 32.0)) } else { meter_rect(main) };
        let vis_meter = rd.vis_meter;
        let mresp = ui.interact(meter.expand2(Vec2::new(14.0, 6.0)), Id::new("v_meter"), if vis_meter { egui::Sense::click_and_drag() } else { egui::Sense::hover() });
        if mresp.hovered() || mresp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
        }
        if let Some(q) = mresp.interact_pointer_pos().filter(|_| mresp.dragged() || mresp.clicked() || mresp.is_pointer_button_down_on()) {
            let f = ((q.y - meter.top()) / meter.height()).clamp(0.0, 1.0);
            // la barrita es el recorrido: arriba de todo = 0 %, abajo de todo = 100 %
            px = (f * max_px).clamp(0.0, max_px);
            rd.vanim = None;
            rd.overscroll = 0.0;
            end = false;
        }
        let dragging = mresp.dragged() || mresp.is_pointer_button_down_on();
        if px > total {
            rd.extra = px - total;
            rd.vpos = n as f32;
        } else {
            rd.extra = 0.0;
            rd.vpos = vpos_of(px);
        }
        // la placa final ya se ve: el capítulo cuenta como leído
        let card_top = main.top() + 20.0 - px + total + 40.0;
        let mut just_finished = false;
        if card_top < main.bottom() - vh * 0.5 && !rd.finished_mark {
            rd.finished_mark = true;
            just_finished = true;
        }
        let page_now = (rd.vpos.floor() as usize).min(n - 1);
        let page_changed = page_now != rd.page;
        rd.page = page_now;
        let new_pages = page_now.saturating_sub(rd.max_page);
        if page_now > rd.max_page {
            rd.max_page = page_now;
        }

        // dibujo
        let p = ui.painter_at(main);
        if over > 0.0 {
            let drag = ui.interact(main.shrink2(Vec2::new(40.0, 0.0)), Id::new("v_hpan"), egui::Sense::drag());
            if drag.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            }
            rd.pan.x = (rd.pan.x + drag.drag_delta().x).clamp(-over / 2.0, over / 2.0);
        } else {
            rd.pan.x = 0.0;
        }
        let x0 = if over > 0.0 { main.center().x - colw / 2.0 + rd.pan.x } else { main.left() + gutter + (main.width() - gutter - colw) / 2.0 };
        rd.col_x = (x0 - 4.0, x0 + colw + 12.0);
        rd.card_vis = card_top < main.bottom() + 40.0;
        let mut y = main.top() + 20.0 - px;
        let mut first = true;
        for i in 0..n {
            let h = heights[i];
            if y + h >= main.top() && y <= main.bottom() {
                let r = Rect::from_min_size(Pos2::new(x0, y), Vec2::new(colw, h));
                if first {
                    // bordes de la columna, solo donde hay páginas (no sobre la placa final)
                    let col_top = (main.top() + 20.0 - px).max(main.top());
                    let col_bot = (main.top() + 20.0 - px + total).min(main.bottom());
                    p.rect_filled(Rect::from_min_max(Pos2::new(r.right(), col_top), Pos2::new(r.right() + 12.0, col_bot)), 0.0, INK);
                    p.rect_filled(Rect::from_min_max(Pos2::new(r.left() - 4.0, col_top), Pos2::new(r.left(), col_bot)), 0.0, INK);
                    first = false;
                }
                match rd.tex.get(&i) {
                    Some(tx) => {
                        page_in(&p, tx.id(), r, 1.0);
                    }
                    None => {
                        p.rect_filled(r, 0.0, Color32::from_rgb(0xff, 0xfe, 0xfb));
                        let msg = rd.failed.get(&i).map(|e| tf!("no se pudo leer: {e}", "couldn't read: {e}")).unwrap_or_else(|| tf!("cargando página {}…", "loading page {}…", i + 1));
                        p.text(Pos2::new(r.center().x, r.top().max(main.top()) + 60.0), Align2::CENTER_CENTER, msg, body(15.0), INK);
                    }
                }
            }
            y += h + 4.0;
        }
        // placa final: FIN DEL EP. / CONTINUAR
        let mut go: Option<Act> = None;
        // arriba: tirón para volver al anterior
        let over_up = rd.over_up;
        if go_prev {
            go = Some(Act::Open(rd.series, rd.chapter - 1));
        }
        if over_up > 1.0 || (px < 2.0 && rd.chapter > 0 && wheel > 0.0) {
            let (si, ci) = (rd.series, rd.chapter);
            let f = (over_up / 260.0).min(1.0);
            let drop = ease_out(f.max(0.15)) * 150.0;
            let band = Rect::from_min_size(Pos2::new(main.left() - 30.0, main.top() - 150.0 + drop), Vec2::new(main.width() + 60.0, 120.0));
            skew_box(&p, band.translate(Vec2::splat(7.0)), 36.0, ORANGE, Stroke::NONE);
            skew_box(&p, band, 36.0, INK, Stroke::NONE);
            let label = if ci > 0 {
                let chs = &self.series[si].chapters;
                tf!("↑ VOLVER AL EP.{}", "↑ BACK TO EP.{}", chs[ci - 1].number(ci - 1))
            } else {
                i18n::tr("ES EL PRIMER CAPÍTULO").to_string()
            };
            text(&p, band.center() - Vec2::new(0.0, 12.0), Align2::CENTER_CENTER, &label, dela(40.0), WHITE);
            if ci > 0 {
                let pr = Rect::from_center_size(band.center() + Vec2::new(0.0, 34.0), Vec2::new(300.0, 8.0));
                p.rect_filled(pr, 0.0, WHITE);
                p.rect_filled(Rect::from_min_size(pr.min, Vec2::new(pr.width() * f, pr.height())), 0.0, ORANGE);
                p.text(pr.center_bottom() + Vec2::new(0.0, 12.0), Align2::CENTER_CENTER, i18n::tr("seguí subiendo"), body(12.0), WHITE);
            }
            ui.ctx().request_repaint();
        }
        if card_top < main.bottom() {
            let (si, ci) = (rd.series, rd.chapter);
            let chs = &self.series[si].chapters;
            let epn = chs[ci].number(ci);
            let next = (ci + 1 < chs.len()).then(|| chs[ci + 1].number(ci + 1));
            let cr = Rect::from_min_size(Pos2::new(main.left() + gutter - 30.0, card_top), Vec2::new(main.width() - gutter, vh - 30.0));
            let band = Rect::from_center_size(cr.center() - Vec2::new(0.0, 80.0), Vec2::new(cr.width() + 60.0, 130.0));
            skew_box(&p, band.translate(Vec2::splat(8.0)), 40.0, ORANGE, Stroke::NONE);
            skew_box(&p, band, 40.0, INK, Stroke::NONE);
            text(&p, band.center(), Align2::CENTER_CENTER, &tf!("FIN DEL EP.{epn}", "END OF EP.{epn}"), dela(64.0), WHITE);
            outlined(&p, Pos2::new(band.right() - 120.0, band.bottom() + 34.0), Align2::RIGHT_CENTER, "つづく…", sfx(34.0), ORANGE, INK, 2.0);
            // COMBO: aparece de golpe con rebote cuando terminás el capítulo
            let combo = self.store.combo_now();
            if combo >= 1 && rd.finish_t > 0.0 {
                let a = ((t - rd.finish_t) / 0.6) as f32;
                let sc = ease_out_back(a.clamp(0.0, 1.0));
                if a < 1.2 {
                    ui.ctx().request_repaint();
                }
                let c = Pos2::new(band.left() + 190.0, band.top() - 40.0);
                let size = 70.0 * sc.max(0.05);
                outlined(&p, c, Align2::CENTER_CENTER, &format!("×{combo}"), sfx(size), ORANGE, INK, 3.0);
                if sc > 0.5 {
                    text(&p, c + Vec2::new(size * 0.9 + 10.0, -6.0), Align2::LEFT_CENTER, "COMBO", dela(26.0 * sc), INK);
                    let d = self.store.stats.get(&crate::store::today()).cloned().unwrap_or_default();
                    let line = tf!("{} min · {} páginas · {} caps hoy · racha {} días", "{} min · {} pages · {} chs today · {} day streak", (d.secs / 60.0).round(), d.pages, d.chapters, self.store.streak());
                    text(&p, c + Vec2::new(size * 0.9 + 10.0, 20.0), Align2::LEFT_CENTER, &line, body(13.0), INK);
                }
            }
            let br = Rect::from_center_size(cr.center() + Vec2::new(0.0, 70.0), Vec2::new(420.0, 66.0));
            skew_box(&p, br.translate(Vec2::splat(7.0)), 18.0, INK, Stroke::NONE);
            match &next {
                Some(nn) => {
                    if skew_button(ui, br, &tf!("CONTINUAR → EP.{nn}", "CONTINUE → EP.{nn}"), ORANGE, INK, dela(22.0), Id::new("v_next")).clicked() {
                        go = Some(Act::Open(si, ci + 1));
                    }
                }
                None => {
                    if skew_button(ui, br, i18n::tr("ÚLTIMO CAPÍTULO · BIBLIOTECA"), WHITE, INK, dela(18.0), Id::new("v_lib")).clicked() {
                        go = Some(Act::Library);
                    }
                }
            }
            let hint = match (rd.auto, rd.end_wait, &next) {
                (true, Some(w), Some(_)) => tf!("sigue solo en {:.0} s · subí para volver", "continues by itself in {:.0} s · scroll up to go back", (3.0 - (t - w)).max(0.0).ceil()),
                (_, _, Some(_)) => i18n::tr("seguí bajando para pasar al siguiente · subí con la rueda para volver").to_string(),
                _ => i18n::tr("no hay más capítulos por ahora · subí con la rueda para volver").to_string(),
            };
            p.text(br.center_bottom() + Vec2::new(0.0, 34.0), Align2::CENTER_CENTER, hint, body(14.0), INK);
            // barrita de "seguí bajando"
            if next.is_some() && rd.overscroll > 0.0 {
                let f = (rd.overscroll / 260.0).min(1.0);
                let pr = Rect::from_center_size(br.center_bottom() + Vec2::new(0.0, 62.0), Vec2::new(300.0, 8.0));
                p.rect_filled(pr, 0.0, WHITE);
                p.rect_filled(Rect::from_min_size(pr.min, Vec2::new(pr.width() * f, pr.height())), 0.0, ORANGE);
                p.rect_stroke(pr, 0.0, Stroke::new(2.0, INK), egui::StrokeKind::Outside);
            }
            if end {
                go = Some(match next {
                    Some(_) => Act::Open(si, ci + 1),
                    None => Act::None,
                });
            }
        }
        // cuánto bajaste del capítulo: 0 % arriba de todo, 100 % al final
        let pct = if max_px <= 1.0 { 1.0 } else { (px / max_px).clamp(0.0, 1.0) };
        if let Some(r) = self.reader.as_mut() {
            r.pct = pct;
        }
        let (show_meter, show_bar) = self.reader.as_ref().map(|r| (r.vis_meter, r.vis_bar)).unwrap_or((true, true));
        let colx = self.reader.as_ref().map(|r| r.col_x.0).unwrap_or(0.0).max(main.left() + 32.0);
        if show_meter {
            if self.store.ui_float {
                draw_meter_v(&p, meter_rect_v(main, colx), pct, page_now, n, dragging);
            } else {
                draw_meter(&p, main, pct, page_now, n, dragging);
            }
        }
        if let Some((sp, tm)) = changed_settings {
            self.store.auto_speed = sp;
            self.store.auto_timer = tm;
            if let Some(rd) = self.reader.as_mut() {
                rd.timer_next = t + self.store.timer_secs as f64;
            }
            self.mark_dirty();
        }
        if show_bar {
            self.auto_bar(ui, &p, main, t, false);
        }
        if new_pages > 0 {
            self.store.day().pages += new_pages as u32;
        }
        if page_changed {
            self.save_progress();
        }
        (just_finished, go)
    }

    /// Barra de la lectura automática (la misma en todos los modos).
    /// En vertical: continuo o timer. En simple/doble: pasa de página cada X segundos.
    fn auto_bar(&mut self, ui: &mut egui::Ui, p: &egui::Painter, main: Rect, t: f64, paged: bool) {
        let Some(rd) = self.reader.as_ref() else { return };
        let auto = rd.auto;
        let next_in = (rd.timer_next - t).max(0.0);
        let speed = self.store.auto_speed.clamp(1, AUTO_MAX);
        let secs = self.store.timer_secs.max(1.0);
        let timer = self.store.auto_timer || paged;
        let w = if paged { 400.0 } else { 560.0 };
        let bar = Rect::from_center_size(Pos2::new(main.center().x, main.bottom() - 42.0), Vec2::new(w, 52.0));
        skew_box(p, bar.translate(Vec2::splat(6.0)), 18.0, INK, Stroke::NONE);
        skew_box(p, bar, 18.0, WHITE, Stroke::new(3.0, INK));
        let mut cx = bar.left() + 18.0;
        let mut toggle_auto = false;
        let b1 = Rect::from_min_size(Pos2::new(cx, bar.top() + 9.0), Vec2::new(118.0, 34.0));
        if skew_button(ui, b1, if auto { i18n::tr("⏸ PAUSA") } else { "▶ AUTO" }, if auto { INK } else { ORANGE }, if auto { WHITE } else { INK }, body(14.0), Id::new("v_auto")).clicked() {
            toggle_auto = true;
        }
        cx += 132.0;
        let mut changed = false;
        let bm = Rect::from_min_size(Pos2::new(cx, bar.top() + 9.0), Vec2::new(34.0, 34.0));
        if skew_button(ui, bm, "−", WHITE, INK, dela(16.0), Id::new("v_slow")).clicked() {
            if timer {
                self.store.timer_secs = timer_step(secs, false);
            } else {
                self.store.auto_speed = speed_step(speed, false);
            }
            changed = true;
        }
        let label = if timer { tf!("cada {secs:.0} s", "every {secs:.0} s") } else { format!("{speed}/{AUTO_MAX} · {}", speed_word(speed)) };
        p.text(Pos2::new(cx + 96.0, bar.center().y), Align2::CENTER_CENTER, label, body(14.0), INK);
        let bp = Rect::from_min_size(Pos2::new(cx + 158.0, bar.top() + 9.0), Vec2::new(34.0, 34.0));
        if skew_button(ui, bp, "+", WHITE, INK, dela(16.0), Id::new("v_fast")).clicked() {
            if timer {
                self.store.timer_secs = timer_step(secs, true);
            } else {
                self.store.auto_speed = speed_step(speed, true);
            }
            changed = true;
        }
        if !paged {
            cx += 210.0;
            let bt = Rect::from_min_size(Pos2::new(cx, bar.top() + 9.0), Vec2::new(150.0, 34.0));
            if skew_button(ui, bt, if timer { "TIMER ⏱" } else { i18n::tr("CONTINUO ↓") }, MENU2, INK, body(13.0), Id::new("v_mode")).clicked() {
                self.store.auto_timer = !self.store.auto_timer;
                changed = true;
            }
        }
        let hint = if auto && timer {
            tf!("{} en {next_in:.0} s", "{} in {next_in:.0} s", if paged { i18n::tr("próxima página") } else { i18n::tr("próxima pantalla") })
        } else if paged {
            i18n::tr("A auto · +/− segundos · Ctrl+rueda zoom").to_string()
        } else {
            i18n::tr("Espacio auto · ↑↓ pantalla · T timer · +/− · Ctrl+rueda zoom").to_string()
        };
        let hb = Rect::from_center_size(Pos2::new(bar.center().x, bar.top() - 16.0), Vec2::new(hint.chars().count() as f32 * 7.4 + 24.0, 22.0));
        p.rect_filled(hb, 0.0, alpha(INK, 0.85));
        p.text(hb.center(), Align2::CENTER_CENTER, &hint, body(12.0), WHITE);
        if toggle_auto {
            if let Some(rd) = self.reader.as_mut() {
                rd.auto = !rd.auto;
                rd.timer_next = t + self.store.timer_secs.max(1.0) as f64;
            }
        }
        if changed {
            if let Some(rd) = self.reader.as_mut() {
                rd.timer_next = t + self.store.timer_secs.max(1.0) as f64;
            }
            self.mark_dirty();
        }
    }

    fn title_card(&self, p: &egui::Painter, main: Rect, ca: f32, fade: f32, epn: &str, series: &str, chname: &str) {
        let k1 = ease_out(ca / 0.4);
        let k2 = ease_out((ca - 0.1) / 0.4);
        let y0 = main.top() + main.height() * 0.24;
        let w = main.width() + 400.0;
        let b1 = Rect::from_min_size(Pos2::new(main.left() - 200.0 - (1.0 - k1) * w, y0), Vec2::new(w, 220.0));
        skew_box(p, b1, 80.0, alpha(INK, fade), Stroke::NONE);
        let b2 = Rect::from_min_size(Pos2::new(main.left() - 200.0 + (1.0 - k2) * w, y0 + 220.0), Vec2::new(w, 36.0));
        skew_box(p, b2, 14.0, alpha(ORANGE, fade), Stroke::NONE);
        let b3 = Rect::from_min_size(Pos2::new(main.left() - 200.0 + (1.0 - k2) * w, y0 + 256.0), Vec2::new(w, 150.0));
        skew_box(p, b3, 56.0, alpha(WHITE, fade), Stroke::NONE);
        let s = 1.0 + 1.4 * (1.0 - ease_out_back(((ca - 0.35) / 0.6).max(0.0)));
        let ta = ((ca - 0.35) / 0.15).clamp(0.0, 1.0) * fade;
        if ta > 0.0 {
            text(p, Pos2::new(main.left() + 110.0, y0 + 26.0), Align2::LEFT_TOP, &series.to_uppercase(), body(16.0), alpha(ORANGE, ta));
            text(p, Pos2::new(main.left() + 106.0, y0 + 46.0), Align2::LEFT_TOP, &format!("EP.{epn}"), dela(130.0 * s), alpha(WHITE, ta));
        }
        let ta2 = ((ca - 0.6) / 0.15).clamp(0.0, 1.0) * fade;
        if ta2 > 0.0 {
            text(p, Pos2::new(main.left() + 140.0, y0 + 330.0), Align2::LEFT_CENTER, &format!("「{chname}」"), dela(44.0), alpha(INK, ta2));
        }
        let ta3 = ((ca - 0.8) / 0.15).clamp(0.0, 1.0) * fade;
        if ta3 > 0.0 {
            let sc = 1.0 + 0.6 * (1.0 - ease_out_back(((ca - 0.8) / 0.5).max(0.0)));
            outlined(p, Pos2::new(main.right() - 80.0, y0 + 20.0), Align2::RIGHT_TOP, "ゴゴゴ", sfx(100.0 * sc), alpha(ORANGE, ta3), alpha(INK, ta3), 3.0);
        }
    }

    fn eyecatch(&self, p: &egui::Painter, main: Rect, e: f32, epn: &str) {
        let k1 = ease_out(e / 0.45);
        let k2 = ease_out((e - 0.08) / 0.45);
        let w = main.width() * 0.95;
        let o = Rect::from_min_size(Pos2::new(main.left() - 250.0 - (1.0 - k1) * (w + 300.0), main.top() - 120.0), Vec2::new(w + 250.0, main.height() * 0.75));
        skew_box(p, o, 260.0, ORANGE, Stroke::NONE);
        let b = Rect::from_min_size(Pos2::new(main.right() - w + 300.0 + (1.0 - k2) * (w + 300.0), main.top() + main.height() * 0.45), Vec2::new(w + 300.0, main.height() * 0.7));
        skew_box(p, b, 260.0, INK, Stroke::NONE);
        let ta = ((e - 0.3) / 0.15).clamp(0.0, 1.0);
        let s = 1.0 + 1.4 * (1.0 - ease_out_back(((e - 0.3) / 0.6).max(0.0)));
        if ta > 0.0 {
            text(p, Pos2::new(main.left() + 92.0, main.top() + 150.0), Align2::LEFT_TOP, i18n::tr("FIN DEL"), body(18.0), alpha(INK, ta));
            text(p, Pos2::new(main.left() + 98.0, main.top() + 182.0), Align2::LEFT_TOP, &format!("EP.{epn}"), dela(120.0 * s), alpha(INK, ta));
            text(p, Pos2::new(main.left() + 90.0, main.top() + 176.0), Align2::LEFT_TOP, &format!("EP.{epn}"), dela(120.0 * s), alpha(WHITE, ta));
        }
        let sa = ((e - 0.8) / 0.2).clamp(0.0, 1.0);
        if sa > 0.0 {
            let sc = 1.0 + 1.5 * (1.0 - ease_out_back((e - 0.8) / 0.45));
            let c = Pos2::new(main.right() - 220.0, main.top() + 210.0);
            p.circle(c, 100.0 * sc, alpha(WHITE, sa), Stroke::new(8.0, alpha(INK, sa)));
            text(p, c - Vec2::new(0.0, 34.0), Align2::CENTER_CENTER, i18n::tr("PROGRESO"), body(16.0), alpha(INK, sa));
            text(p, c + Vec2::new(0.0, 6.0), Align2::CENTER_CENTER, epn, dela(52.0), alpha(INK, sa));
            text(p, c + Vec2::new(0.0, 46.0), Align2::CENTER_CENTER, i18n::tr("✓ guardado"), body(14.0), alpha(INK, sa));
        }
        let ua = ((e - 1.1) / 0.4).clamp(0.0, 1.0);
        if ua > 0.0 {
            outlined(p, Pos2::new(main.left() + 90.0, main.bottom() - 130.0 - (1.0 - ua) * 30.0), Align2::LEFT_BOTTOM, "つづく…", sfx(46.0), alpha(WHITE, ua), alpha(INK, ua), 2.5);
        }
    }

    fn reader_aside(&mut self, ui: &mut egui::Ui, r: Rect, t: f64, si: usize, ci: usize) -> Option<Act> {
        let p = ui.painter_at(r);
        p.rect_filled(r, 0.0, MENU);
        p.rect_filled(Rect::from_min_size(r.min, Vec2::new(6.0, r.height())), 0.0, INK);
        let mut out = None;
        let rd = self.reader.as_ref()?;
        let label = {
            let v = if self.store.vertical { vec![(rd.vpos.floor().max(0.0) as usize).min(rd.len().saturating_sub(1))] } else { rd.view(self.store.double_page) };
            if v.len() == 2 && page_of(v[0]) != page_of(v[1]) { format!("{}–{}", v[0] + 1, v[1] + 1) } else { v.first().map(|x| (page_of(*x) + 1).to_string()).unwrap_or_default() }
        };
        let n = rd.len();
        let series = &self.series[si].clone();
        if r.width() < 200.0 {
            let resp = ui.interact(r, Id::new("aside_open_r"), egui::Sense::click());
            text(&p, Pos2::new(r.center().x + 3.0, r.top() + 34.0), Align2::CENTER_CENTER, "«", dela(20.0), INK);
            vertical_text(&p, Pos2::new(r.center().x + 10.0, r.top() + 64.0), &format!("{} {} · {}/{} · CTRL+R", i18n::tr("CAP"), series.chapters[ci].number(ci), label, n), dela(14.0), INK);
            if resp.clicked() {
                self.store.menu_open = true;
            }
            return None;
        }
        let inner = Rect::from_min_max(r.min + Vec2::new(24.0, 20.0), r.max - Vec2::new(18.0, 16.0));
        if self.store.vertical {
            return self.menu_p(ui, &p, inner, t, si, ci);
        }
        if self.music_open {
            self.music_panel(ui, &p, inner, t);
            return None;
        }
        let back = Rect::from_min_size(inner.min, Vec2::new(inner.width() - 50.0, 40.0));
        if skew_button(ui, back, i18n::tr("‹ Biblioteca"), MENU2, INK, body(15.0), Id::new("back")).clicked() {
            out = Some(Act::Library);
        }
        let hb = Rect::from_min_size(Pos2::new(inner.right() - 40.0, inner.top()), Vec2::splat(40.0));
        let hresp = ui.interact(hb, Id::new("aside_close_r"), egui::Sense::click());
        p.rect_filled(hb, 0.0, INK);
        p.text(hb.center(), Align2::CENTER_CENTER, "»", dela(20.0), WHITE);
        if hresp.clicked() {
            self.store.menu_open = false;
        }
        let mut y = inner.top() + 60.0;
        let title_rect = text(&p, Pos2::new(inner.left(), y), Align2::LEFT_TOP, &series.title, dela(22.0), INK);
        let fav = self.store.is_fav(&series.key);
        let hc = Pos2::new(inner.right() - 18.0, y + 14.0);
        let fr = ui.interact(Rect::from_center_size(hc, Vec2::splat(34.0)), Id::new("fav_r"), egui::Sense::click());
        p.circle(hc, 17.0, if fav { ORANGE } else { WHITE }, Stroke::new(2.0, INK));
        p.text(hc, Align2::CENTER_CENTER, if fav { "♥" } else { "♡" }, body(18.0), INK);
        if fr.clicked() {
            out = Some(Act::Fav);
        }
        y = title_rect.bottom().max(y + 30.0) + 6.0;
        let ani = if !self.ani_logged() {
            i18n::tr("AniList: conectá tu cuenta en F3").to_string()
        } else {
            match self.ani_entry(&series.key) {
                Some(e) => tf!("AniList: progreso {} · nota {}", "AniList: progress {} · score {}", e.progress, if e.score > 0 { e.score.to_string() } else { "—".into() }),
                None if self.ani_id(&series.key).is_some() => i18n::tr("AniList: se agrega al terminar el capítulo").into(),
                None => i18n::tr("AniList: buscando este manga…").into(),
            }
        };
        text(&p, Pos2::new(inner.left(), y), Align2::LEFT_TOP, &ani, body(12.0), INK);
        y += 28.0;
        // modos
        let bw = (inner.width() - 20.0) / 3.0;
        let cur_mode = if self.store.vertical { 2 } else if self.store.double_page { 1 } else { 0 };
        for (k, name) in [i18n::tr("SIMPLE"), i18n::tr("DOBLE"), "VERTICAL"].iter().enumerate() {
            let on = k == cur_mode;
            let br = Rect::from_min_size(Pos2::new(inner.left() + k as f32 * (bw + 10.0), y), Vec2::new(bw, 32.0));
            if skew_button(ui, br, name, if on { INK } else { WHITE }, if on { WHITE } else { INK }, body(12.0), Id::new(("mode", k))).clicked() && !on {
                self.store.vertical = k == 2;
                if k < 2 {
                    self.store.double_page = k == 1;
                }
                if let Some(rd) = self.reader.as_mut() {
                    rd.vpos = rd.page as f32;
                }
                self.mark_dirty();
            }
        }
        y += 44.0;
        let hb = Rect::from_min_size(Pos2::new(inner.left(), y), Vec2::new(inner.width(), 30.0));
        if skew_button(ui, hb, i18n::tr("◐ OCULTAR INTERFAZ (F)"), MENU2, INK, body(12.0), Id::new("hide_ui")).clicked() {
            self.store.hide_ui = true;
            if let Some(rd) = self.reader.as_mut() {
                rd.mouse_time = t - 10.0;
            }
            self.mark_dirty();
        }
        y += 44.0;
        text(&p, Pos2::new(inner.left(), y), Align2::LEFT_TOP, i18n::tr("EPISODIOS"), dela(15.0), INK);
        y += 26.0;
        let list_rect = Rect::from_min_max(Pos2::new(inner.left(), y), Pos2::new(inner.right(), inner.bottom() - 166.0));
        let finished: Vec<usize> = self.store.progress.get(&series.key).map(|p| p.finished.clone()).unwrap_or_default();
        let chapters = series.chapters.clone();
        ui.scope_builder(egui::UiBuilder::new().max_rect(list_rect), |ui| {
            egui::ScrollArea::vertical().id_salt("eps").show(ui, |ui| {
                ui.set_width(list_rect.width() - 10.0);
                for (k, ch) in chapters.iter().enumerate() {
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(list_rect.width() - 10.0, 34.0), egui::Sense::click());
                    let pp = ui.painter();
                    let cur = k == ci;
                    let done = finished.contains(&k);
                    let fill = if cur { ORANGE } else if resp.hovered() { INK } else { Color32::TRANSPARENT };
                    pp.rect_filled(rect, 0.0, fill);
                    let fg = if resp.hovered() && !cur { WHITE } else if done && !cur { alpha(INK, 0.5) } else { INK };
                    let name = format!("{} {}{}", i18n::tr("CAP"), ch.number(k), if cur { i18n::tr("  ◀ acá") } else { "" });
                    pp.text(rect.left_center() + Vec2::new(10.0, 0.0), Align2::LEFT_CENTER, name, dela(15.0), fg);
                    let meta = match ch.kind {
                        crate::library::Kind::Pending(f) => tf!("{f} pronto", "{f} soon"),
                        _ if cur => format!("{label}/{n}"),
                        _ if done => i18n::tr("visto ✓").into(),
                        _ => String::new(),
                    };
                    pp.text(rect.right_center() - Vec2::new(8.0, 0.0), Align2::RIGHT_CENTER, meta, body(11.0), fg);
                    if resp.clicked() && !cur {
                        out = Some(Act::Open(si, k));
                    }
                    if cur && ui.ctx().animate_bool(Id::new(("scrolled", si, ci)), true) < 0.5 {
                        resp.scroll_to_me(Some(egui::Align::Center));
                    }
                }
            });
        });
        self.player_box(ui, &p, Rect::from_min_max(Pos2::new(inner.left(), inner.bottom() - 150.0), inner.max), t);
        out
    }

    /// Menú del lector P (Ronda 19): blanco, entra desde la derecha.
    /// Arriba lo del lector (automático, zoom, capítulos, modo) y abajo la música (o la lista de episodios).
    fn menu_p(&mut self, ui: &mut egui::Ui, p: &egui::Painter, r: Rect, t: f64, si: usize, ci: usize) -> Option<Act> {
        let full = p.clip_rect();
        p.rect_filled(full, 0.0, WHITE);
        p.rect_filled(Rect::from_min_size(full.min, Vec2::new(5.0, full.height())), 0.0, INK);
        let mut out = None;
        let series = self.series[si].clone();
        let epn = series.chapters[ci].number(ci);
        // encabezado
        text(p, r.left_top(), Align2::LEFT_TOP, i18n::tr("MENÚ"), dela(30.0), INK);
        let xb = Rect::from_min_size(Pos2::new(r.right() - 70.0, r.top() + 4.0), Vec2::new(70.0, 30.0));
        let xr = ui.interact(xb, Id::new("p_close"), egui::Sense::click());
        p.text(xb.right_center(), Align2::RIGHT_CENTER, "ESC ✕", body(13.0), if xr.hovered() { ORANGE } else { INK });
        if xr.clicked() {
            self.music_open = false;
            if let Some(rd) = self.reader.as_mut() {
                rd.aside_open = false;
                rd.mouse_time = t - 10.0;
            }
        }
        let mut y = r.top() + 50.0;
        let back = Rect::from_min_size(Pos2::new(r.left(), y), Vec2::new(150.0, 30.0));
        if skew_button(ui, back, i18n::tr("‹ Biblioteca"), MENU2, INK, body(13.0), Id::new("p_back")).clicked() {
            out = Some(Act::Library);
        }
        let fav = self.store.is_fav(&series.key);
        let fb = Rect::from_min_size(Pos2::new(r.left() + 164.0, y), Vec2::new(44.0, 30.0));
        if skew_button(ui, fb, if fav { "♥" } else { "♡" }, if fav { ORANGE } else { WHITE }, INK, body(15.0), Id::new("p_fav")).clicked() {
            out = Some(Act::Fav);
        }
        y += 44.0;
        // LECTOR · EP.x
        let lab = tf!("LECTOR · EP.{epn}", "READER · EP.{epn}");
        let lw = p.layout_no_wrap(lab.clone(), dela(15.0), WHITE).size().x + 28.0;
        let lr = Rect::from_min_size(Pos2::new(r.left(), y), Vec2::new(lw.min(r.width()), 28.0));
        skew_box(p, lr, 10.0, INK, Stroke::NONE);
        p.text(lr.center(), Align2::CENTER_CENTER, lab, dela(15.0), WHITE);
        y += 40.0;
        let row_lab = |y: f32, s: &str| {
            p.text(Pos2::new(r.left(), y + 15.0), Align2::LEFT_CENTER, s, body(13.0), INK);
        };
        let x0 = r.left() + 96.0;
        let chip = |ui: &mut egui::Ui, x: f32, y: f32, w: f32, s: &str, on: bool, id: (&str, usize)| -> bool {
            skew_button(ui, Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, 30.0)), s, if on { ORANGE } else { WHITE }, INK, body(12.0), Id::new(id)).clicked()
        };
        // automático
        let auto = self.reader.as_ref().is_some_and(|r| r.auto);
        let timer = self.store.auto_timer;
        row_lab(y, i18n::tr("Automático"));
        let mut reset = false;
        if chip(ui, x0, y, 58.0, if auto { "ON" } else { "OFF" }, auto, ("p_auto", 0)) {
            if let Some(rd) = self.reader.as_mut() {
                rd.auto = !rd.auto;
                rd.auto_time = t;
            }
            reset = true;
        }
        if chip(ui, x0 + 68.0, y, 100.0, i18n::tr("CONTINUO"), !timer, ("p_auto", 1)) && timer {
            self.store.auto_timer = false;
            reset = true;
        }
        if chip(ui, x0 + 178.0, y, 80.0, "TIMER", timer, ("p_auto", 2)) && !timer {
            self.store.auto_timer = true;
            reset = true;
        }
        y += 40.0;
        row_lab(y, if timer { i18n::tr("Cada") } else { i18n::tr("Velocidad") });
        if chip(ui, x0, y, 34.0, "−", false, ("p_sp", 0)) {
            if timer {
                self.store.timer_secs = timer_step(self.store.timer_secs, false);
            } else {
                self.store.auto_speed = speed_step(self.store.auto_speed, false);
            }
            reset = true;
        }
        let v = if timer { format!("{:.0} s", self.store.timer_secs) } else { format!("{} / {AUTO_MAX}", self.store.auto_speed) };
        p.text(Pos2::new(x0 + 76.0, y + 15.0), Align2::CENTER_CENTER, v, dela(15.0), INK);
        if chip(ui, x0 + 118.0, y, 34.0, "+", false, ("p_sp", 1)) {
            if timer {
                self.store.timer_secs = timer_step(self.store.timer_secs, true);
            } else {
                self.store.auto_speed = speed_step(self.store.auto_speed, true);
            }
            reset = true;
        }
        p.text(Pos2::new(x0 + 164.0, y + 15.0), Align2::LEFT_CENTER, i18n::tr("Espacio · + / −"), body(11.0), alpha(INK, 0.55));
        if reset {
            if let Some(rd) = self.reader.as_mut() {
                rd.timer_next = t + self.store.timer_secs.max(1.0) as f64;
            }
            self.mark_dirty();
        }
        y += 40.0;
        // zoom
        row_lab(y, "Zoom");
        let z = self.store.zoom;
        if chip(ui, x0, y, 34.0, "−", false, ("p_z", 0)) {
            self.store.zoom = ((z - 0.1) * 10.0).round().clamp(5.0, 50.0) / 10.0;
            self.mark_dirty();
        }
        p.text(Pos2::new(x0 + 76.0, y + 15.0), Align2::CENTER_CENTER, format!("{}%", (z * 100.0).round()), dela(15.0), INK);
        if chip(ui, x0 + 118.0, y, 34.0, "+", false, ("p_z", 1)) {
            self.store.zoom = ((z + 0.1) * 10.0).round().clamp(5.0, 50.0) / 10.0;
            self.mark_dirty();
        }
        p.text(Pos2::new(x0 + 164.0, y + 15.0), Align2::LEFT_CENTER, i18n::tr("Ctrl + rueda"), body(11.0), alpha(INK, 0.55));
        y += 40.0;
        // capítulos
        row_lab(y, i18n::tr("Capítulos"));
        let chs = &series.chapters;
        if ci > 0 && chip(ui, x0, y, 70.0, &format!("◀ {}", chs[ci - 1].number(ci - 1)), false, ("p_ch", 0)) {
            out = Some(Act::Open(si, ci - 1));
        }
        p.text(Pos2::new(x0 + 104.0, y + 15.0), Align2::CENTER_CENTER, &epn, dela(20.0), ORANGE);
        if ci + 1 < chs.len() && chip(ui, x0 + 138.0, y, 70.0, &format!("{} ▶", chs[ci + 1].number(ci + 1)), false, ("p_ch", 1)) {
            out = Some(Act::Open(si, ci + 1));
        }
        let eps = self.reader.as_ref().is_some_and(|r| r.menu_eps);
        if chip(ui, x0 + 218.0, y, 74.0, i18n::tr("LISTA"), eps, ("p_ch", 2)) {
            if let Some(rd) = self.reader.as_mut() {
                rd.menu_eps = !rd.menu_eps;
            }
        }
        y += 40.0;
        // modo + ocultar
        row_lab(y, i18n::tr("Modo"));
        for (k, name) in [i18n::tr("SIMPLE"), i18n::tr("DOBLE")].iter().enumerate() {
            if chip(ui, x0 + k as f32 * 82.0, y, 74.0, name, false, ("p_mode", k)) {
                self.store.vertical = false;
                self.store.double_page = k == 1;
                if let Some(rd) = self.reader.as_mut() {
                    rd.page = (rd.vpos.floor().max(0.0) as usize).min(rd.len().saturating_sub(1));
                }
                self.mark_dirty();
            }
        }
        if chip(ui, x0 + 164.0, y, 128.0, i18n::tr("◐ OCULTAR (F)"), false, ("p_mode", 9)) {
            self.store.hide_ui = true;
            self.music_open = false;
            if let Some(rd) = self.reader.as_mut() {
                rd.mouse_time = t - 10.0;
            }
            self.mark_dirty();
        }
        y += 44.0;
        p.rect_filled(Rect::from_min_size(Pos2::new(r.left(), y), Vec2::new(r.width(), 3.0)), 0.0, INK);
        y += 14.0;
        // abajo: música o lista de episodios; al pie, los atajos
        let foot = r.bottom() - 44.0;
        let low = Rect::from_min_max(Pos2::new(r.left(), y), Pos2::new(r.right(), foot - 10.0));
        if eps {
            text(p, low.left_top(), Align2::LEFT_TOP, i18n::tr("EPISODIOS"), dela(15.0), INK);
            let list_rect = Rect::from_min_max(low.min + Vec2::new(0.0, 28.0), low.max);
            let finished: Vec<usize> = self.store.progress.get(&series.key).map(|p| p.finished.clone()).unwrap_or_default();
            ui.scope_builder(egui::UiBuilder::new().max_rect(list_rect), |ui| {
                egui::ScrollArea::vertical().id_salt("p_eps").show(ui, |ui| {
                    ui.set_width(list_rect.width() - 10.0);
                    for (k, ch) in chs.iter().enumerate() {
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(list_rect.width() - 10.0, 32.0), egui::Sense::click());
                        let pp = ui.painter();
                        let cur = k == ci;
                        let done = finished.contains(&k);
                        pp.rect_filled(rect, 0.0, if cur { ORANGE } else if resp.hovered() { INK } else { Color32::TRANSPARENT });
                        let fg = if resp.hovered() && !cur { WHITE } else if done && !cur { alpha(INK, 0.5) } else { INK };
                        pp.text(rect.left_center() + Vec2::new(10.0, 0.0), Align2::LEFT_CENTER, format!("{} {}{}", i18n::tr("CAP"), ch.number(k), if cur { i18n::tr("  ◀ acá") } else { "" }), dela(14.0), fg);
                        if done && !cur {
                            pp.text(rect.right_center() - Vec2::new(8.0, 0.0), Align2::RIGHT_CENTER, i18n::tr("visto ✓"), body(11.0), fg);
                        }
                        if resp.clicked() && !cur {
                            out = Some(Act::Open(si, k));
                        }
                        if cur && ui.ctx().animate_bool(Id::new(("p_scrolled", si, ci)), true) < 0.5 {
                            resp.scroll_to_me(Some(egui::Align::Center));
                        }
                    }
                });
            });
        } else {
            self.music_panel(ui, p, low, t);
        }
        p.rect_filled(Rect::from_min_size(Pos2::new(r.left(), foot), Vec2::new(r.width(), 3.0)), 0.0, INK);
        let mut x = r.left();
        let mut fy = foot + 10.0;
        for (k, d) in [("F1", i18n::tr("menú")), ("ESPACIO", "auto"), ("M", i18n::tr("pausa música")), ("N", i18n::tr("siguiente tema")), ("H", "ocultar"), ("F3", "ajustes")] {
            let kw = p.layout_no_wrap(k.to_string(), body(10.5), WHITE).size().x + 10.0;
            let dw = p.layout_no_wrap(d.to_string(), body(10.5), INK).size().x;
            if x + kw + dw + 6.0 > r.right() {
                x = r.left();
                fy += 18.0;
            }
            let kr = Rect::from_min_size(Pos2::new(x, fy), Vec2::new(kw, 15.0));
            p.rect_filled(kr, 0.0, INK);
            p.text(kr.center(), Align2::CENTER_CENTER, k, body(10.5), WHITE);
            p.text(Pos2::new(kr.right() + 4.0, kr.center().y), Align2::LEFT_CENTER, d, body(10.5), INK);
            x = kr.right() + 4.0 + dw + 12.0;
        }
        out
    }

    /// Lector P (Repartido 4): debajo del número gigante, ◀ anterior · AUTO · siguiente ▶.
    /// La rueda sobre AUTO cambia la velocidad; clic derecho alterna continuo / timer.
    fn p_number_ctl(&mut self, ui: &mut egui::Ui, main: Rect, t: f64) -> Option<Act> {
        let rd = self.reader.as_ref()?;
        let (si, ci, auto, nr) = (rd.series, rd.chapter, rd.auto, rd.num_rect);
        let fresh = t - rd.mouse_time < 2.5;
        let near = ui.input(|i| i.pointer.hover_pos()).is_some_and(|q| q.x < rd.col_x.0 && q.y > nr.top() - 20.0 && q.y < nr.bottom() + 90.0);
        if nr == Rect::NOTHING {
            return None;
        }
        let chs = self.series[si].chapters.clone();
        let y = nr.bottom() + 10.0;
        fn rd_colx(a: &App) -> f32 {
            a.reader.as_ref().map(|r| r.col_x.0).unwrap_or(0.0)
        }
        let mut out = None;
        // sin automático, los botones aparecen solo con el mouse cerca; con automático queda AUTO a la vista
        let _ = fresh;
        let show_all = near;
        if !near && !auto {
            if let Some(rd) = self.reader.as_mut() {
                rd.auto_rect = Rect::NOTHING;
            }
            let nresp = ui.interact(nr, Id::new("p_num"), egui::Sense::click());
            if nresp.clicked() {
                if let Some(rd) = self.reader.as_mut() {
                    rd.pop = if rd.pop == 4 { 0 } else { 4 };
                }
                self.music_open = false;
            }
            return None;
        }
        // el hueco entre el borde de la ventana y la página (menos el carril de la barrita)
        let lane_r = if rd_colx(self) > main.left() { rd_colx(self) - 34.0 } else { main.right() };
        let avail = lane_r - (main.left() + 12.0);
        let timer = self.store.auto_timer || !self.store.vertical;
        let full = if timer { tf!("AUTO · {:.0} s", "AUTO · {:.0} s", self.store.timer_secs) } else { tf!("AUTO · vel {}", "AUTO · speed {}", self.store.auto_speed) };
        let aw_full = p_text_w(ui, &full, dela(15.0)) + 34.0;
        let row_w = 86.0 + 12.0 + aw_full + 12.0 + 86.0;
        // (x, y, ancho) de anterior · auto · siguiente, y la letra
        let (pb, ab, nb, font, lab) = if avail >= row_w {
            let x = (main.left() + 46.0).min(lane_r - row_w);
            (
                Rect::from_min_size(Pos2::new(x, y), Vec2::new(86.0, 36.0)),
                Rect::from_min_size(Pos2::new(x + 98.0, y), Vec2::new(aw_full, 36.0)),
                Rect::from_min_size(Pos2::new(x + 110.0 + aw_full, y), Vec2::new(86.0, 36.0)),
                dela(15.0),
                full.clone(),
            )
        } else if avail >= 110.0 {
            // apilados: AUTO arriba, anterior / siguiente abajo
            let w = avail.min(220.0);
            let x = main.left() + 12.0;
            let short = if p_text_w(ui, &full, dela(13.0)) + 30.0 <= w { full.clone() } else if timer { format!("AUTO {:.0}s", self.store.timer_secs) } else { format!("AUTO {}", self.store.auto_speed) };
            (
                Rect::from_min_size(Pos2::new(x, y + 40.0), Vec2::new((w - 8.0) / 2.0, 32.0)),
                Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, 32.0)),
                Rect::from_min_size(Pos2::new(x + (w + 8.0) / 2.0, y + 40.0), Vec2::new((w - 8.0) / 2.0, 32.0)),
                dela(13.0),
                short,
            )
        } else {
            // no entra: sin botones (Espacio = automático, clic en el número = capítulos)
            if let Some(rd) = self.reader.as_mut() {
                rd.auto_rect = Rect::NOTHING;
            }
            return self.p_number_click(ui, nr, out);
        };
        if show_all && ci > 0 {
            if skew_button(ui, pb, &format!("◀ {}", chs[ci - 1].number(ci - 1)), WHITE, INK, font.clone(), Id::new("p_prev")).clicked() {
                out = Some(Act::Open(si, ci - 1));
            }
        }
        let resp = skew_button(ui, ab, &lab, if auto { ORANGE } else { WHITE }, INK, font.clone(), Id::new("p_auto"));
        if resp.clicked() {
            if let Some(rd) = self.reader.as_mut() {
                rd.auto = !rd.auto;
                rd.auto_time = t;
                rd.timer_next = t + self.store.timer_secs.max(1.0) as f64;
            }
        }
        if resp.secondary_clicked() {
            self.store.auto_timer = !self.store.auto_timer;
            self.toast(if self.store.auto_timer { i18n::tr("Automático: timer (pasa de pantalla cada tanto)") } else { i18n::tr("Automático: continuo") });
            self.mark_dirty();
        }
        if resp.hovered() && avail >= row_w {
            let p = ui.painter_at(Rect::from_min_max(main.min, Pos2::new(lane_r, main.bottom())));
            p.text(ab.center_bottom() + Vec2::new(0.0, 14.0), Align2::CENTER_CENTER, i18n::tr("rueda = velocidad · clic der. = timer"), body(11.0), INK);
        }
        if let Some(rd) = self.reader.as_mut() {
            rd.auto_rect = ab;
        }
        if show_all && ci + 1 < chs.len() {
            if skew_button(ui, nb, &format!("{} ▶", chs[ci + 1].number(ci + 1)), WHITE, INK, font, Id::new("p_next")).clicked() {
                out = Some(Act::Open(si, ci + 1));
            }
        }
        self.p_number_click(ui, nr, out)
    }

    /// Clic en el número gigante: lista de capítulos.
    fn p_number_click(&mut self, ui: &mut egui::Ui, nr: Rect, out: Option<Act>) -> Option<Act> {
        // clic en el número: lista de capítulos
        let nresp = ui.interact(nr, Id::new("p_num"), egui::Sense::click());
        if nresp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if nresp.clicked() {
            if let Some(rd) = self.reader.as_mut() {
                rd.pop = if rd.pop == 4 { 0 } else { 4 };
            }
            self.music_open = false;
        }
        out
    }

    /// Lector P: señaladores blancos al costado de la página (zoom · música · modo · ocultar);
    /// el que está abierto se pinta naranja y abre su globito al lado.
    fn p_tabs(&mut self, ui: &mut egui::Ui, main: Rect, t: f64, band_over: bool) -> Option<Act> {
        let rd = self.reader.as_ref()?;
        let (si, ci, colr, pop, nr) = (rd.series, rd.chapter, rd.col_x.1, rd.pop, rd.num_rect);
        let fresh = t - rd.mouse_time < 2.5;
        let ptr = ui.input(|i| i.pointer.hover_pos());
        let open = pop != 0 || self.music_open;
        let near = ptr.is_some_and(|q| q.x > colr - 20.0 && q.x < colr + 120.0 && q.y < main.top() + 450.0);
        let show = open || near || (fresh && !rd.auto);
        let k_show = ui.ctx().animate_bool_with_time(Id::new("p_tabs"), show, 0.2);
        let p = ui.painter_at(main);
        let mut out = None;
        let x = colr.min(main.right() - 70.0);
        let y0 = main.top() + 150.0;
        let mut pop_anchor = None;
        if k_show > 0.01 {
            let icons = ["caps", "music", "mode", "hide", "gear"];
            for (k, name) in icons.iter().enumerate() {
                let active = (k == 0 && pop == 4) || (k == 1 && self.music_open) || (k == 2 && pop == 3);
                let r = Rect::from_min_size(Pos2::new(x - (1.0 - k_show) * 50.0, y0 + k as f32 * 50.0), Vec2::new(if active { 60.0 } else { 46.0 }, 40.0));
                let resp = ui.interact(r, Id::new(("p_tab", k)), egui::Sense::click());
                let w = glide(ui.ctx(), Id::new(("p_tab_w", k)), if resp.hovered() && !active { 54.0 } else { r.width() }, 20.0);
                let rr = Rect::from_min_size(r.min, Vec2::new(w, 40.0));
                p.rect_filled(rr.translate(Vec2::splat(4.0)), 0.0, INK);
                p.rect_filled(rr, 0.0, glide_color(ui.ctx(), Id::new(("p_tab_c", k)), if active { ORANGE } else { WHITE }));
                p.rect_stroke(rr, 0.0, Stroke::new(3.0, INK), egui::StrokeKind::Inside);
                draw_icon(&p, Pos2::new(rr.right() - 19.0, rr.center().y), name);
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if active {
                    pop_anchor = Some(rr.right_top());
                }
                if resp.clicked() {
                    let rd = self.reader.as_mut().unwrap();
                    match k {
                        0 => {
                            rd.pop = if pop == 4 { 0 } else { 4 };
                            self.music_open = false;
                        }
                        1 => {
                            rd.pop = 0;
                            self.music_open = !self.music_open;
                            if !self.music.queue.is_empty() && self.music.results.is_empty() {
                                self.music.tab = 1;
                            }
                        }
                        2 => {
                            rd.pop = if pop == 3 { 0 } else { 3 };
                            self.music_open = false;
                        }
                        4 => {
                            // ajustes (F3)
                            rd.pop = 0;
                            self.music_open = false;
                            self.settings_open = true;
                            self.settings_time = t;
                        }
                        _ => {
                            rd.pop = 0;
                            self.music_open = false;
                            self.store.hide_ui = true;
                            rd.mouse_time = t - 10.0;
                            self.mark_dirty();
                        }
                    }
                }
            }
        }
        // globito
        let pop = self.reader.as_ref().map(|r| r.pop).unwrap_or(0);
        // entra deslizándose desde su señalador; al cerrarlo se dibuja un ratito más mientras se va
        let (memo, open) = (Id::new("p_pop_last"), pop != 0 || self.music_open);
        let k_pop = slide(ui.ctx(), Id::new("p_pop_k"), open);
        let (pop, music) = if open { (pop, self.music_open) } else { ui.data(|d| d.get_temp(memo)).filter(|_| k_pop > 0.0).unwrap_or((pop, false)) };
        ui.data_mut(|d| d.insert_temp(memo, (pop, music)));
        let (w, h) = match (pop, music) {
            (_, true) => (380.0, (main.height() - 120.0).min(560.0)),
            (1, _) => (220.0, 110.0),
            (3, _) => (220.0, 150.0),
            (4, _) => (240.0, (self.series[si].chapters.len() as f32 * 28.0 + 62.0).min((main.height() - 200.0).clamp(220.0, 420.0))),
            _ => (0.0, 0.0),
        };
        if w <= 0.0 || !open {
            if let Some(rd) = self.reader.as_mut() {
                rd.pop_rect = Rect::NOTHING;
            }
        }
        if w > 0.0 {
            let a = { pop_anchor.map(|q| q + Vec2::new(14.0, 0.0)).unwrap_or(Pos2::new(x + 74.0, y0)) };
            let mut r = Rect::from_min_size(a, Vec2::new(w, h));
            if r.right() > main.right() - 10.0 {
                // no entra a la derecha: se abre a la izquierda de los señaladores
                let left = x - 12.0 - w;
                r = r.translate(Vec2::new(left - r.left(), 0.0));
            }
            if r.bottom() > main.bottom() - 10.0 {
                r = r.translate(Vec2::new(0.0, main.bottom() - 10.0 - r.bottom()));
            }
            // tapa los clics de lo que haya debajo (y la rueda ahí no mueve la página)
            let _ = ui.interact(r, Id::new("p_pop_bg"), egui::Sense::click());
            if let Some(rd) = self.reader.as_mut().filter(|_| open) {
                rd.pop_rect = r;
            }
            let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(ui.max_rect()));
            ui.multiply_opacity(k_pop);
            if !open {
                ui.disable();
            }
            let place = r;
            let r = r.translate(Vec2::new(-18.0 * (1.0 - k_pop), 0.0));
            let pp = ui.painter_at(r.expand(8.0));
            pp.rect_filled(r.translate(Vec2::splat(6.0)), 0.0, ORANGE);
            pp.rect_filled(r, 0.0, WHITE);
            pp.rect_stroke(r, 0.0, Stroke::new(3.0, INK), egui::StrokeKind::Inside);
            let inner = r.shrink(16.0);
            let pp = ui.painter_at(r);
            if music {
                self.music_panel(ui, &pp, inner, t);
            } else {
                match pop {
                    1 => {
                        text(&pp, inner.left_top(), Align2::LEFT_TOP, "ZOOM", dela(14.0), INK);
                        let y = inner.top() + 34.0;
                        let z = self.store.zoom;
                        if skew_button(ui, Rect::from_min_size(Pos2::new(inner.left(), y), Vec2::new(40.0, 34.0)), "−", WHITE, INK, dela(16.0), Id::new("pz_m")).clicked() {
                            self.store.zoom = ((z - 0.1) * 10.0).round().clamp(5.0, 50.0) / 10.0;
                            self.mark_dirty();
                        }
                        pp.text(Pos2::new(inner.center().x, y + 17.0), Align2::CENTER_CENTER, format!("{}%", (z * 100.0).round()), dela(24.0), INK);
                        if skew_button(ui, Rect::from_min_size(Pos2::new(inner.right() - 40.0, y), Vec2::new(40.0, 34.0)), "+", WHITE, INK, dela(16.0), Id::new("pz_p")).clicked() {
                            self.store.zoom = ((z + 0.1) * 10.0).round().clamp(5.0, 50.0) / 10.0;
                            self.mark_dirty();
                        }
                    }
                    3 => {
                        text(&pp, inner.left_top(), Align2::LEFT_TOP, i18n::tr("MODO"), dela(14.0), INK);
                        let cur = if self.store.vertical { 0 } else if self.store.double_page { 2 } else { 1 };
                        for (k, name) in [i18n::tr("VERTICAL"), i18n::tr("SIMPLE"), i18n::tr("DOBLE")].iter().enumerate() {
                            let b = Rect::from_min_size(Pos2::new(inner.left(), inner.top() + 28.0 + k as f32 * 34.0), Vec2::new(inner.width(), 28.0));
                            if skew_button(ui, b, name, if k == cur { ORANGE } else { WHITE }, INK, body(12.0), Id::new(("pm", k))).clicked() && k != cur {
                                let was_v = self.store.vertical;
                                self.store.vertical = k == 0;
                                if k > 0 {
                                    self.store.double_page = k == 2;
                                }
                                if let Some(rd) = self.reader.as_mut() {
                                    if k == 0 && !was_v {
                                        rd.vpos = rd.page as f32;
                                    }
                                }
                                if let Some(rd) = self.reader.as_mut() {
                                    rd.page = (rd.vpos.floor().max(0.0) as usize).min(rd.len().saturating_sub(1));
                                    rd.pop = 0;
                                }
                                self.mark_dirty();
                            }
                        }
                    }
                    4 => {
                        text(&pp, inner.left_top(), Align2::LEFT_TOP, i18n::tr("CAPÍTULOS"), dela(14.0), INK);
                        let lr = Rect::from_min_max(inner.min + Vec2::new(0.0, 26.0), inner.max);
                        let chs = self.series[si].chapters.clone();
                        let key = self.series[si].key.clone();
                        let finished: Vec<usize> = self.store.progress.get(&key).map(|p| p.finished.clone()).unwrap_or_default();
                        ui.scope_builder(egui::UiBuilder::new().max_rect(lr), |ui| {
                            egui::ScrollArea::vertical().id_salt("p_caps").show(ui, |ui| {
                                ui.set_width(lr.width() - 8.0);
                                for (k, ch) in chs.iter().enumerate() {
                                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(lr.width() - 8.0, 28.0), egui::Sense::click());
                                    let cur = k == ci;
                                    let q = ui.painter();
                                    q.rect_filled(rect, 0.0, if cur { ORANGE } else if resp.hovered() { INK } else { Color32::TRANSPARENT });
                                    let fg = if resp.hovered() && !cur { WHITE } else { INK };
                                    q.text(rect.left_center() + Vec2::new(8.0, 0.0), Align2::LEFT_CENTER, format!("EP.{}", ch.number(k)), body(13.0), fg);
                                    let meta = if cur { i18n::tr("acá") } else if finished.contains(&k) { "✓" } else { "" };
                                    q.text(rect.right_center() - Vec2::new(8.0, 0.0), Align2::RIGHT_CENTER, meta, body(11.0), fg);
                                    if resp.clicked() && !cur {
                                        out = Some(Act::Open(si, k));
                                    }
                                    if cur && ui.ctx().animate_bool(Id::new(("p_caps_s", si, ci)), true) < 0.5 {
                                        resp.scroll_to_me(Some(egui::Align::Center));
                                    }
                                }
                            });
                        });
                    }
                    _ => {}
                }
            }
            // clic afuera: se cierra (la franja abre la música, así que no cuenta)
            let clicked_out = ui.input(|i| i.pointer.primary_clicked() && i.pointer.interact_pos().is_some_and(|q| !place.contains(q) && !(q.x > x - 4.0 && q.x < x + 70.0 && q.y > y0 && q.y < y0 + 250.0) && !nr.contains(q)));
            if open && clicked_out && !band_over {
                self.music_open = false;
                if let Some(rd) = self.reader.as_mut() {
                    rd.pop = 0;
                }
            }
        }
        out
    }

    fn apply(&mut self, act: Act, t: f64) {
        let dbl = self.store.double_page && !self.store.vertical;
        let (anim, by_parts) = (self.store.page_anim, self.store.parts && self.store.zoom <= 1.01);
        match act {
            Act::None => {}
            Act::Library => self.close_reader(),
            Act::Open(s, c) => self.open(s, c, 0),
            Act::Fav => {
                if let Some(rd) = &self.reader {
                    let key = self.series[rd.series].key.clone();
                    self.toggle_fav(&key);
                }
            }
            Act::ToggleDouble => {
                // simple → doble → vertical → simple
                if self.store.vertical {
                    self.store.vertical = false;
                    self.store.double_page = false;
                } else if self.store.double_page {
                    self.store.vertical = true;
                } else {
                    self.store.double_page = true;
                }
                if let Some(rd) = self.reader.as_mut() {
                    rd.vpos = rd.page as f32;
                }
                if let Some(rd) = self.reader.as_mut() {
                    rd.turn_time = t;
                    rd.turn_from = usize::MAX;
                }
                self.mark_dirty();
            }
            Act::Restart => {
                if let Some(rd) = self.reader.as_mut() {
                    rd.ended = None;
                    rd.page = 0;
                    rd.half = false;
                    rd.vpos = 0.0;
                    rd.overscroll = 0.0;
                    rd.turn_time = t;
                    rd.turn_from = usize::MAX;
                }
                self.save_progress();
            }
            Act::Next | Act::Prev => {
                let Some(rd) = self.reader.as_mut() else { return };
                let peel = std::mem::take(&mut rd.peel_commit);
                if rd.card_time + 2.5 > t {
                    rd.card_time = t - 10.0;
                }
                let n = rd.len();
                rd.wheel = 0.0;
                if n == 0 {
                    return;
                }
                // la rueda no cuenta mientras dura el cambio (y, por partes, mientras la cámara se aleja y vuelve)
                let turn = if anim >= 2 { FLIP_SECS + if anim == 2 { PEEL_SECS * (1.0 - peel.clamp(0.0, 1.0)) as f64 } else { 0.0 } } else { 0.45 };
                rd.rest.hold(t, turn + if by_parts { PARTS_OUT + 0.3 } else { 0.0 });
                let f = rd.first(dbl);
                let (next, back) = (rd.after(f, dbl), rd.before(f, dbl));
                if matches!(act, Act::Next) {
                    if rd.ended.is_some() {
                        return;
                    }
                    let Some(next) = next else {
                        rd.ended = Some(t);
                        self.finish_chapter();
                        return;
                    };
                    rd.turn_from = f;
                    rd.go(next);
                    rd.turn_dir = 1.0;
                    rd.pan = Vec2::new(0.0, 1e6);
                } else {
                    if rd.ended.is_some() {
                        rd.ended = None;
                        rd.overscroll = 0.0;
                        rd.turn_time = t;
                        rd.turn_from = usize::MAX;
                        return;
                    }
                    let Some(back) = back else { return };
                    rd.turn_from = f;
                    rd.go(back);
                    rd.turn_dir = -1.0;
                    rd.pan = Vec2::new(0.0, -1e6);
                }
                rd.turn_time = t;
                rd.turn_peel = peel;
                self.save_progress();
            }
        }
    }

    /// Marca el capítulo como leído (y sube el progreso a AniList).
    fn finish_chapter(&mut self) {
        let t = self.time();
        let Some(rd) = self.reader.as_mut() else { return };
        rd.finish_t = t;
        let (s, c) = (rd.series, rd.chapter);
        let now = crate::store::now();
        self.store.combo = if now.saturating_sub(self.store.combo_last) < 20 * 60 { self.store.combo + 1 } else { 1 };
        self.store.combo_last = now;
        self.store.day().chapters += 1;
        let key = self.series[s].key.clone();
        let pr = self.store.progress.entry(key.clone()).or_default();
        if !pr.finished.contains(&c) {
            pr.finished.push(c);
        }
        self.save_now();
        let num = self.series[s].chapters[c].number(c).split('.').next().and_then(|x| x.parse::<i64>().ok()).unwrap_or(c as i64 + 1);
        let prev = self.ani_entry(&key).map(|e| e.progress).unwrap_or(0);
        if num > prev {
            self.ani_update(&key, None, Some(num), None);
        }
    }

    /// ¿Se muestra la interfaz? Se esconde con H, y sola cuando leés en automático o scrolleás sin mover el mouse.
    pub fn chrome_visible(&self, t: f64) -> bool {
        if self.store.hide_ui {
            return false;
        }
        let Some(rd) = self.reader.as_ref() else { return true };
        let idle = t - rd.mouse_time > 1.8;
        let busy = rd.auto || t - rd.scroll_time < 1.5;
        !(idle && busy && self.store.auto_hide)
    }

    fn save_progress(&mut self) {
        if let Some(rd) = &self.reader {
            let key = self.series[rd.series].key.clone();
            let name = self.series[rd.series].chapters.get(rd.chapter).map(|c| c.name.clone()).unwrap_or_default();
            let pr = self.store.progress.entry(key).or_default();
            pr.chapter = rd.chapter;
            pr.chapter_name = name;
            pr.page = rd.page;
            pr.last_read = store::now();
            self.mark_dirty();
        }
    }
}

/// Barrita de completado con porcentaje (la misma en todos los modos).
fn draw_meter(p: &egui::Painter, main: Rect, pct: f32, page_now: usize, n: usize, dragging: bool) {
    let meter = meter_rect(main);
    let meter = if dragging { meter.expand2(Vec2::new(4.0, 0.0)) } else { meter };
    p.rect_filled(meter, 0.0, WHITE);
    p.rect_filled(Rect::from_min_max(meter.min, Pos2::new(meter.right(), meter.top() + meter.height() * pct)), 0.0, ORANGE);
    p.rect_stroke(meter, 0.0, Stroke::new(3.0, INK), egui::StrokeKind::Outside);
    let hy = meter.top() + meter.height() * pct;
    let handle = Rect::from_center_size(Pos2::new(meter.center().x, hy), Vec2::new(meter.width() + 16.0, 12.0));
    p.rect_filled(handle, 0.0, INK);
    if dragging {
        let tip = Rect::from_min_size(Pos2::new(meter.right() + 14.0, hy - 14.0), Vec2::new(86.0, 28.0));
        skew_box(p, tip, 8.0, INK, Stroke::NONE);
        p.text(tip.center(), Align2::CENTER_CENTER, tf!("pág {}", "pg {}", page_now + 1), body(13.0), WHITE);
    }
    let pr = outlined(p, Pos2::new(main.left() + 26.0, main.bottom() - 40.0), Align2::LEFT_BOTTOM, &format!("{}", (pct * 100.0).round()), dela(48.0), ORANGE, INK, 3.0);
    text(p, Pos2::new(pr.right() + 2.0, main.bottom() - 48.0), Align2::LEFT_BOTTOM, "%", dela(18.0), INK);
    text(p, Pos2::new(main.left() + 28.0, main.bottom() - 18.0), Align2::LEFT_BOTTOM, &tf!("pág {}/{n}", "pg {}/{n}", page_now + 1), body(14.0), INK);
}

/// Vertical (lector P): barrita finita pegada al borde izquierdo de la página, de arriba a abajo.
fn meter_rect_v(main: Rect, colx: f32) -> Rect {
    // arranca debajo del encabezado (EP · título) para no chocar con él
    Rect::from_min_max(Pos2::new(colx - 18.0, main.top() + 76.0), Pos2::new(colx - 10.0, main.bottom() - 24.0))
}

fn draw_meter_v(p: &egui::Painter, m: Rect, pct: f32, page_now: usize, n: usize, dragging: bool) {
    let m = if dragging { m.expand2(Vec2::new(2.0, 0.0)) } else { m };
    p.rect_filled(m, 0.0, WHITE);
    p.rect_filled(Rect::from_min_max(m.min, Pos2::new(m.right(), m.top() + m.height() * pct)), 0.0, ORANGE);
    p.rect_stroke(m, 0.0, Stroke::new(2.0, INK), egui::StrokeKind::Outside);
    let hy = m.top() + m.height() * pct;
    let k = Rect::from_center_size(Pos2::new(m.center().x, hy), Vec2::splat(14.0));
    p.add(egui::Shape::convex_polygon(vec![k.center_top(), k.right_center(), k.center_bottom(), k.left_center()], ORANGE, Stroke::new(2.5, INK)));
    // cartelito a la izquierda de la barrita: página y porcentaje
    let lab = tf!("pág {}/{n} · {}%", "pg {}/{n} · {}%", page_now + 1, (pct * 100.0).round());
    let w = lab.chars().count() as f32 * 7.4 + 22.0;
    // si a la izquierda no entra (ventana angosta), va a la derecha, sobre la página
    let left_x = m.left() - 14.0 - w;
    let x = if left_x >= p.clip_rect().left() + 4.0 { left_x } else { m.right() + 14.0 };
    let tip = Rect::from_min_size(Pos2::new(x, hy - 13.0), Vec2::new(w, 26.0));
    skew_box(p, tip, 8.0, if dragging { ORANGE } else { INK }, Stroke::NONE);
    p.text(tip.center(), Align2::CENTER_CENTER, lab, body(12.0), if dragging { INK } else { WHITE });
}

fn meter_rect(main: Rect) -> Rect {
    Rect::from_min_max(Pos2::new(main.left() + 34.0, main.top() + 90.0), Pos2::new(main.left() + 56.0, main.bottom() - 130.0))
}

/// Una página; si recién terminó de cargar aparece de a poco sobre el papel.
fn page_in(p: &egui::Painter, tex: egui::TextureId, r: Rect, op: f32) {
    let k = tex_fade(p.ctx(), tex);
    if k < 1.0 {
        p.rect_filled(r, 0.0, alpha(PAPER, op));
    }
    p.image(tex, r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), alpha(WHITE, op * k));
}

fn p_text_w(ui: &egui::Ui, s: &str, font: egui::FontId) -> f32 {
    ui.painter().layout_no_wrap(s.to_string(), font, INK).size().x
}

/// Íconos de los señaladores (dibujados, no dependen de la fuente).
pub(crate) fn draw_icon(p: &egui::Painter, c: Pos2, name: &str) {
    let st = Stroke::new(2.6, INK);
    match name {
        "lock" => {
            // candado
            p.rect_filled(Rect::from_center_size(c + Vec2::new(0.0, 3.0), Vec2::new(16.0, 12.0)), 2.0, INK);
            let pts: Vec<Pos2> = (0..=12).map(|i| {
                let a = std::f32::consts::PI + i as f32 / 12.0 * std::f32::consts::PI;
                c + Vec2::new(a.cos() * 5.5, -3.0 + a.sin() * 6.0)
            }).collect();
            p.add(egui::Shape::line(pts, Stroke::new(2.6, INK)));
        }
        "book" => {
            // libro abierto
            p.line_segment([c + Vec2::new(0.0, -7.0), c + Vec2::new(0.0, 8.0)], Stroke::new(2.4, INK));
            p.add(egui::Shape::closed_line(vec![c + Vec2::new(0.0, -7.0), c + Vec2::new(-10.0, -9.0), c + Vec2::new(-10.0, 6.0), c + Vec2::new(0.0, 8.0), c + Vec2::new(10.0, 6.0), c + Vec2::new(10.0, -9.0)], Stroke::new(2.4, INK)));
        }
        "user" => {
            p.circle_stroke(c + Vec2::new(0.0, -4.0), 4.5, Stroke::new(2.6, INK));
            let pts: Vec<Pos2> = (0..=12).map(|i| {
                let a = std::f32::consts::PI + i as f32 / 12.0 * std::f32::consts::PI;
                c + Vec2::new(a.cos() * 8.5, 10.0 + a.sin() * 7.0)
            }).collect();
            p.add(egui::Shape::line(pts, Stroke::new(2.6, INK)));
        }
        "globe" => {
            // fuentes: un mundo
            p.circle_stroke(c, 9.5, st);
            p.add(egui::Shape::closed_line((0..=16).map(|i| {
                let a = i as f32 / 16.0 * std::f32::consts::TAU;
                c + Vec2::new(a.cos() * 4.2, a.sin() * 9.5)
            }).collect(), Stroke::new(2.0, INK)));
            p.line_segment([c - Vec2::new(9.5, 0.0), c + Vec2::new(9.5, 0.0)], Stroke::new(2.0, INK));
        }
        "shelf" => {
            for (k, h) in [(-7.0, 16.0), (-1.0, 13.0), (5.0, 16.0)] {
                p.rect_stroke(Rect::from_min_size(c + Vec2::new(k - 2.0, 8.0 - h), Vec2::new(4.5, h)), 0.0, Stroke::new(2.2, INK), egui::StrokeKind::Inside);
            }
            p.line_segment([c + Vec2::new(-11.0, 9.0), c + Vec2::new(11.0, 9.0)], Stroke::new(2.4, INK));
        }
        "key" => {
            // tecla
            p.rect_stroke(Rect::from_center_size(c, Vec2::new(20.0, 16.0)), 3.0, Stroke::new(2.4, INK), egui::StrokeKind::Inside);
            p.line_segment([c + Vec2::new(-5.0, 3.0), c + Vec2::new(5.0, 3.0)], Stroke::new(2.4, INK));
        }
        "caps" => {
            for (k, w) in [(-6.0, 16.0), (0.0, 16.0), (6.0, 10.0)] {
                p.line_segment([c + Vec2::new(-8.0, k), c + Vec2::new(-8.0 + w, k)], Stroke::new(2.8, INK));
            }
        }
        "gear" => {
            // engranaje: círculo con 8 dientes
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::TAU / 8.0;
                let d = Vec2::new(a.cos(), a.sin());
                p.line_segment([c + d * 6.0, c + d * 10.0], Stroke::new(3.2, INK));
            }
            p.circle_stroke(c, 6.5, Stroke::new(2.6, INK));
            p.circle_filled(c, 2.2, INK);
        }
        "zoom" => {
            p.circle_stroke(c - Vec2::new(2.5, 2.5), 6.5, st);
            p.line_segment([c + Vec2::new(2.5, 2.5), c + Vec2::new(8.0, 8.0)], Stroke::new(3.0, INK));
        }
        "music" => {
            p.line_segment([c + Vec2::new(-3.0, 6.0), c + Vec2::new(-3.0, -8.0)], st);
            p.line_segment([c + Vec2::new(-3.0, -8.0), c + Vec2::new(7.0, -10.0)], st);
            p.line_segment([c + Vec2::new(7.0, -10.0), c + Vec2::new(7.0, 4.0)], st);
            p.circle_filled(c + Vec2::new(-6.0, 6.5), 3.5, INK);
            p.circle_filled(c + Vec2::new(4.0, 4.5), 3.5, INK);
        }
        "phone" => {
            p.rect_stroke(Rect::from_center_size(c, Vec2::new(13.0, 21.0)), 3.0, Stroke::new(2.4, INK), egui::StrokeKind::Inside);
            p.circle_filled(c + Vec2::new(0.0, 6.5), 1.6, INK);
        }
        "mode" => {
            p.rect_stroke(Rect::from_min_size(c + Vec2::new(-9.0, -9.0), Vec2::new(7.0, 18.0)), 0.0, Stroke::new(2.4, INK), egui::StrokeKind::Inside);
            p.rect_stroke(Rect::from_min_size(c + Vec2::new(2.0, -9.0), Vec2::new(7.0, 18.0)), 0.0, Stroke::new(2.4, INK), egui::StrokeKind::Inside);
        }
        _ => {
            // ocultar: ojo tachado
            let pts: Vec<Pos2> = (0..=24).map(|i| {
                let a = i as f32 / 24.0 * std::f32::consts::TAU;
                c + Vec2::new(a.cos() * 10.0, a.sin() * 5.5)
            }).collect();
            p.add(egui::Shape::closed_line(pts, Stroke::new(2.2, INK)));
            p.circle_filled(c, 2.8, INK);
            p.line_segment([c + Vec2::new(-9.0, 8.0), c + Vec2::new(9.0, -8.0)], Stroke::new(2.4, INK));
        }
    }
}

#[cfg(test)]
mod partes_tests {
    use super::page_parts;
    use eframe::egui::{Color32, ColorImage};

    #[test]
    fn la_rueda_descansa_despues_de_pasar() {
        // un giro largo que sigue 1 s después de pasar de hoja, con cuadros de 10 ms
        let mut r = super::WheelRest { held: false, until: 0.0, still: 9.0, seen: 0.0 };
        // `n` cuadros de 10 ms con la rueda quieta
        let calm = |r: &mut super::WheelRest, t: f64, n: usize| (1..=n).any(|i| r.frame(t + i as f64 / 100.0, false, false, true));
        assert!(r.frame(0.0, true, true, true));
        r.hold(0.0, 0.6);
        assert!((1..100).all(|i| !r.frame(i as f64 / 100.0, true, true, true)));
        // la soltás: a los 0,18 s vuelve a contar
        assert!(!calm(&mut r, 0.99, 17));
        assert!(!r.frame(1.18, false, true, true), "el final suave del mismo giro no mueve la hoja");
        assert!(r.frame(1.19, false, false, true));
        // la soltás enseguida: igual espera a que termine la animación, y el primer giro nuevo cuenta entero
        r.hold(2.0, 0.6);
        assert!(!calm(&mut r, 2.0, 59));
        assert!(r.frame(2.61, true, true, true));
        // Panel se traba medio segundo en pleno giro: no es una pausa
        r.hold(2.62, 0.0);
        assert!(!r.frame(3.12, true, true, true));
        // sin páginas todavía no cuenta
        r.hold(4.0, 0.0);
        assert!((0..100).all(|i| !r.frame(4.0 + i as f64 / 100.0, false, false, false)));
    }

    #[test]
    fn corta_en_el_espacio_entre_vinetas() {
        // hoja 100x150: viñetas grises con una franja blanca en 0.40
        let (w, h) = (100usize, 150usize);
        let mut px = vec![Color32::WHITE; w * h];
        for y in 0..h {
            let blank = (57..63).contains(&y) || y < 3 || y > 146;
            for x in 0..w {
                if !blank && x > 4 && x < 95 {
                    px[y * w + x] = if (x + y) % 7 == 0 { Color32::BLACK } else { Color32::from_gray(140) };
                }
            }
        }
        let img = ColorImage::new([w, h], px);
        let p = page_parts(&img);
        assert_eq!(p.len(), 2);
        assert!((p[0].1 - 0.4).abs() < 0.03, "{p:?}");
        // apaisada: entera
        let img = ColorImage::new([200, 100], vec![Color32::WHITE; 20000]);
        assert_eq!(page_parts(&img), vec![(0.0, 1.0)]);
    }

    #[test]
    fn el_escaneo_doble_ocupa_las_dos_hojas() {
        use super::{Reader, LEFT, RIGHT};
        let mut r = Reader::new(0, 0, 0, 1, 0.0);
        r.set_pages(Ok((0..8).map(|i| i.to_string()).collect()));
        // la 3 es un escaneo doble
        for i in 0..8 {
            r.aspects.insert(i, if i == 3 { 0.7 } else { 1.45 });
        }
        let mut seen = vec![];
        let mut f = 0;
        while f < 8 {
            r.page = f;
            assert_eq!(r.first(true), f);
            seen.push(r.view(true));
            f += r.span(f);
        }
        assert_eq!(seen, vec![vec![0, 1], vec![2, super::BLANK + 2], vec![RIGHT + 3, LEFT + 3], vec![4, 5], vec![6, 7]]);
        // para atrás, las mismas vistas
        assert_eq!([6, 4, 3, 2, 0].map(|f| r.before(f, true)), [Some(4), Some(3), Some(2), Some(0), None]);
        // en simple, de a una y entera
        r.page = 3;
        assert_eq!((r.view(false), r.before(3, false)), (vec![3], Some(2)));
        // en simple con HOJA, partida: derecha, izquierda, y lo mismo al volver
        r.split = true;
        r.page = 2;
        let mut seen = vec![r.first(false)];
        while let Some(k) = r.after(r.first(false), false) {
            r.go(k);
            seen.push(k);
        }
        assert_eq!(seen, vec![2, RIGHT + 3, LEFT + 3, 4, 5, 6, 7]);
        let mut back = vec![r.first(false)];
        while let Some(k) = r.before(r.first(false), false) {
            r.go(k);
            back.push(k);
        }
        assert_eq!(back, vec![7, 6, 5, 4, LEFT + 3, RIGHT + 3, 2, 1, 0]);
    }
}