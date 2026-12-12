//! Música de YouTube / YouTube Music con yt-dlp (buscar, playlists) y rodio (sonido).
//! El audio se baja a %APPDATA%\Panel\musica y se reproduce desde ahí; el siguiente tema se baja antes.
use crate::i18n::{self, tf};
use eframe::egui;
use rodio::{ChannelCount, Decoder, DeviceSinkBuilder, MixerDeviceSink, Player, Sample, SampleRate, Source};
use serde_json::Value;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Track {
    pub id: String,
    pub title: String,
    pub channel: String,
    pub secs: u32,
    pub thumb: String,
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct SavedList {
    pub name: String,
    pub url: String,
}

pub enum Ev {
    Results(Result<Vec<Track>, String>),
    MyLists(Result<Vec<SavedList>, String>),
    ListLoaded { name: String, tracks: Result<Vec<Track>, String> },
    Ready { id: String, path: Result<PathBuf, String> },
    YtDlp(Result<String, String>),
    /// Música de tu compu: Some(n) leyendo (n archivos), o la lista terminada.
    LocalProgress(usize),
    Local(Vec<crate::music_local::Song>),
}

enum Cmd {
    Play(PathBuf),
    Toggle,
    Stop,
    Volume(f32),
    Seek(f32),
    SeekSecs(f32),
}

/// Lo que comparte el hilo de sonido con la pantalla.
pub struct Shared {
    pub level: AtomicU32,
    pub pos_ms: AtomicU32,
    pub dur_ms: AtomicU32,
    /// 0 nada, 1 sonando, 2 en pausa, 3 terminó
    pub state: AtomicU32,
}

pub struct Music {
    tx: Sender<Cmd>,
    pub ev_tx: Sender<Ev>,
    pub ev: Receiver<Ev>,
    pub shared: Arc<Shared>,
    pub results: Vec<Track>,
    pub queue: Vec<Track>,
    pub idx: Option<usize>,
    pub searching: bool,
    pub loading: Option<String>,
    pub msg: String,
    pub my_lists: Vec<SavedList>,
    pub query: String,
    pub link: String,
    pub tab: usize,
    pub ytdlp_status: Option<Result<String, String>>,
    pub busy_dl: bool,
    /// Al reanudar la cola guardada: arrancar el tema en este segundo.
    pub resume_at: Option<f32>,
    /// Cuándo arrancó el tema actual y qué archivo es (para darse cuenta si "terminó" sin sonar).
    started: Option<(std::time::Instant, PathBuf)>,
    /// Temas seguidos que no sonaron: a los 3 se frena (antes saltaba de tema en tema sin parar).
    fails: u32,
    /// Aleatorio y repetir (0 no · 1 toda la cola · 2 este tema).
    pub shuffle: bool,
    pub repeat: u8,
    /// Con aleatorio: el que sigue, ya elegido (para mostrarlo y bajarlo antes).
    shuf_next: Option<usize>,
    ctx: egui::Context,
    /// Música de tu compu (lo último leído) y si se está leyendo.
    pub local: Vec<crate::music_local::Song>,
    pub local_scan: Option<usize>,
    /// Spotify (control remoto) y si lo que suena ahora es de Spotify.
    pub sp: crate::spotify::Spotify,
    pub remote: bool,
    /// Lo que suena en Spotify (copia de cada cuadro, para mostrarlo igual que lo propio).
    remote_track: Option<Track>,
    sp_msg_seen: String,
    /// Para que los avisos se vayan solos (antes un error quedaba para siempre).
    msg_prev: String,
    msg_since: std::time::Instant,
}

pub fn data_dir() -> PathBuf {
    std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| ".".into()).join("Panel")
}

/// Deno: YouTube ahora pide resolver un desafío en JavaScript para dar los formatos de audio.
pub fn deno_path() -> PathBuf {
    data_dir().join(if cfg!(windows) { "deno.exe" } else { "deno" })
}

pub fn ytdlp_path() -> PathBuf {
    let local = data_dir().join(if cfg!(windows) { "yt-dlp.exe" } else { "yt-dlp" });
    if local.exists() {
        local
    } else {
        PathBuf::from("yt-dlp")
    }
}

/// Archivo donde queda guardada la sesión de YouTube (así no hace falta leer el navegador cada vez).
pub fn cookies_path() -> PathBuf {
    data_dir().join("youtube-sesion.txt")
}

/// Lo que entiende yt-dlp para cada navegador. Helium (y otros Chromium) van por la ruta de su perfil.
pub fn browser_spec(b: &str) -> String {
    match b {
        "helium" => {
            let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
            format!("chromium:{local}\\imput\\Helium\\User Data\\Default")
        }
        other => other.to_string(),
    }
}

/// Corre yt-dlp. Si YouTube rechaza la sesión guardada (vence sola cada tanto: 401 / Unauthorized),
/// la tira y la vuelve a leer del navegador una vez.
fn ytdlp(args: &[&str], browser: &str) -> Result<String, String> {
    let had_file = cookies_path().exists();
    match ytdlp_once(args, browser, false) {
        Err(e) if had_file && !browser.is_empty() && session_expired(&e) => {
            // la sesión guardada no se borra hasta tener una nueva: si el navegador está abierto
            // y no se puede leer, seguimos con la que había (antes se perdía y quedaba el aviso)
            match ytdlp_once(args, browser, true) {
                Ok(o) => {
                    let _ = std::fs::rename(fresh_path(), cookies_path());
                    Ok(o)
                }
                Err(e2) => {
                    let _ = std::fs::remove_file(fresh_path());
                    Err(if session_expired(&e2) {
                        i18n::tr("Tu sesión de YouTube venció: abrí YouTube en el navegador, fijate que estés con tu cuenta, cerralo un momento y probá de nuevo.").to_string()
                    } else if e2.starts_with("No pude leer la sesión") {
                        e2
                    } else {
                        e
                    })
                }
            }
        }
        Err(e) if session_expired(&e) => Err(if browser.is_empty() {
            i18n::tr("YouTube pide tu sesión: elegí tu navegador en F3 › Música.").to_string()
        } else {
            i18n::tr("YouTube no aceptó la sesión del navegador: entrá a YouTube con tu cuenta en ese navegador, cerralo un momento y probá de nuevo.").to_string()
        }),
        r => r,
    }
}

/// Donde se lee la sesión nueva antes de reemplazar la guardada.
fn fresh_path() -> PathBuf {
    data_dir().join("youtube-sesion-nueva.txt")
}

fn session_expired(e: &str) -> bool {
    e.contains("401") || e.contains("Unauthorized") || e.contains("Sign in to confirm you") || e.contains("login required") || e.contains("cookies are no longer valid")
}

fn ytdlp_once(args: &[&str], browser: &str, fresh: bool) -> Result<String, String> {
    let mut c = Command::new(ytdlp_path());
    c.args(["--no-warnings", "--ignore-config"]);
    let deno = deno_path();
    if deno.exists() {
        c.arg("--js-runtimes").arg(format!("deno:{}", deno.display()));
    }
    let cookies = cookies_path();
    if fresh {
        c.args(["--cookies-from-browser", &browser_spec(browser)]).arg("--cookies").arg(fresh_path());
    } else if cookies.exists() {
        c.arg("--cookies").arg(&cookies);
    } else if !browser.is_empty() {
        // primera vez: lee la sesión del navegador y la guarda en el archivo
        c.args(["--cookies-from-browser", &browser_spec(browser)]).arg("--cookies").arg(&cookies);
    }
    c.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // sin ventana negra
    }
    let out = c.output().map_err(|e| if e.kind() == std::io::ErrorKind::NotFound { i18n::tr("falta yt-dlp: descargalo en F3 › Cuentas").to_string() } else { e.to_string() })?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let line = err.lines().rev().find(|l| l.contains("ERROR")).unwrap_or(err.lines().last().unwrap_or(i18n::tr("yt-dlp falló")));
        if line.contains("Sign in to confirm you") || line.contains("401") || line.contains("Unauthorized") {
            return Err(line.trim().chars().take(200).collect());
        }
        if line.contains("Requested format is not available") || line.contains("Sign in to confirm") {
            return Err(if deno_path().exists() {
                i18n::tr("YouTube no dio audio para este tema. Probá ACTUALIZAR en F3 › Música.").into()
            } else {
                i18n::tr("YouTube pide un componente extra: tocá ACTUALIZAR en F3 › Música (baja Deno) y probá de nuevo.").into()
            });
        }
        if line.contains("cookie") && (line.contains("copy") || line.contains("database") || line.contains("locked")) {
            return Err(i18n::tr("No pude leer la sesión: cerrá el navegador un momento y probá de nuevo (es una sola vez).").into());
        }
        return Err(line.trim().chars().take(160).collect());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn parse_entries(json: &str) -> Result<Vec<Track>, String> {
    let v: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let list = v["entries"].as_array().cloned().unwrap_or_default();
    let mut out = vec![];
    for e in list {
        // las búsquedas de YouTube Music vienen en secciones con entradas adentro
        let items = if e["entries"].is_array() { e["entries"].as_array().cloned().unwrap_or_default() } else { vec![e] };
        for e in items {
            let id = e["id"].as_str().unwrap_or("").to_string();
            if id.len() != 11 {
                continue; // no es un video/tema (artistas, álbumes, playlists)
            }
            let thumb = e["thumbnails"].as_array().and_then(|t| t.iter().rev().find_map(|x| x["url"].as_str())).map(String::from).unwrap_or_else(|| format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg"));
            out.push(Track {
                title: e["title"].as_str().unwrap_or("?").to_string(),
                channel: e["channel"].as_str().or(e["uploader"].as_str()).or(e["artist"].as_str()).unwrap_or("").to_string(),
                secs: e["duration"].as_f64().unwrap_or(0.0) as u32,
                thumb,
                id,
            });
        }
    }
    Ok(out)
}

pub fn parse_lists(json: &str) -> Result<Vec<SavedList>, String> {
    let v: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    Ok(v["entries"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter_map(|e| {
            let url = e["url"].as_str().map(String::from).or_else(|| e["id"].as_str().map(|id| format!("https://www.youtube.com/playlist?list={id}")))?;
            Some(SavedList { name: e["title"].as_str().unwrap_or("Playlist").to_string(), url })
        })
        .collect())
}

static IN_FLIGHT: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

fn find_audio(dir: &std::path::Path, id: &str) -> Option<PathBuf> {
    std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).find(|p| p.is_file() && p.file_stem().is_some_and(|s| s == id) && p.extension().is_some_and(|e| e != "part" && e != "ytdl"))
}

/// Baja el audio de un tema una sola vez aunque lo pidan dos veces a la vez (el actual y el que se adelanta).
/// Cada descarga usa su propia carpeta temporal y recién al final se mueve a `musica\<id>.<ext>`.
/// Ids de los temas de una playlist (para tenerla sin internet).
pub fn list_ids(url: &str, browser: &str) -> Result<Vec<String>, String> {
    ytdlp(&["--flat-playlist", "-J", url], browser).and_then(|j| parse_entries(&j)).map(|v| v.into_iter().map(|t| t.id).collect())
}

/// Para la descarga de fondo (sin internet).
pub fn download_audio_pub(id: &str, browser: &str) -> Result<PathBuf, String> {
    download_audio(id, browser)
}

fn download_audio(id: &str, browser: &str) -> Result<PathBuf, String> {
    let dir = crate::offline::music_dir();
    let _ = std::fs::create_dir_all(&dir);
    let started = std::time::Instant::now();
    loop {
        if let Some(p) = find_audio(&dir, id) {
            return Ok(p);
        }
        {
            let mut f = IN_FLIGHT.lock().unwrap_or_else(|e| e.into_inner());
            if !f.iter().any(|x| x == id) {
                f.push(id.to_string());
                break;
            }
        }
        if started.elapsed() > Duration::from_secs(180) {
            return Err(i18n::tr("la descarga tardó demasiado").into());
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    let tmp = dir.join(format!("tmp-{id}-{}", std::process::id() as u64 * 1000 + (started.elapsed().as_nanos() % 1000) as u64));
    let _ = std::fs::create_dir_all(&tmp);
    let tmpl = tmp.join("%(id)s.%(ext)s").to_string_lossy().to_string();
    let url = format!("https://music.youtube.com/watch?v={id}");
    let r = ytdlp(&["-f", "bestaudio[ext=m4a]/bestaudio[acodec^=mp4a]/bestaudio[ext=mp3]/18/best[ext=mp4][acodec^=mp4a]", "--no-playlist", "--no-part", "-o", &tmpl, &url], browser).and_then(|_| {
        let got = find_audio(&tmp, id).ok_or_else(|| i18n::tr("no se bajó el audio").to_string())?;
        let dest = dir.join(got.file_name().unwrap_or_default());
        std::fs::rename(&got, &dest).or_else(|_| std::fs::copy(&got, &dest).map(|_| ())).map_err(|e| e.to_string())?;
        Ok(dest)
    });
    let _ = std::fs::remove_dir_all(&tmp);
    IN_FLIGHT.lock().unwrap_or_else(|e| e.into_inner()).retain(|x| x != id);
    if r.is_ok() {
        crate::offline::music_mark(id);
    }
    r
}

fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            b' ' => "+".into(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Mide el volumen de lo que suena (para el ecualizador del reproductor).
struct Meter<S> {
    inner: S,
    shared: Arc<Shared>,
    acc: f32,
    n: u32,
}

impl<S: Source> Iterator for Meter<S> {
    type Item = Sample;
    fn next(&mut self) -> Option<Sample> {
        let s = self.inner.next()?;
        self.acc += (s as f32) * (s as f32);
        self.n += 1;
        if self.n >= 1024 {
            let rms = (self.acc / self.n as f32).sqrt();
            self.shared.level.store(rms.to_bits(), Ordering::Relaxed);
            self.acc = 0.0;
            self.n = 0;
        }
        Some(s)
    }
}

impl<S: Source> Source for Meter<S> {
    fn current_span_len(&self) -> Option<usize> {
        self.inner.current_span_len()
    }
    fn channels(&self) -> ChannelCount {
        self.inner.channels()
    }
    fn sample_rate(&self) -> SampleRate {
        self.inner.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }
    fn try_seek(&mut self, pos: Duration) -> Result<(), rodio::source::SeekError> {
        self.inner.try_seek(pos)
    }
}

fn audio_thread(rx: Receiver<Cmd>, shared: Arc<Shared>, ctx: egui::Context, volume: f32) {
    let sink: Option<MixerDeviceSink> = DeviceSinkBuilder::open_default_sink().ok().map(|mut s| {
        s.log_on_drop(false);
        s
    });
    let Some(sink) = sink else { return };
    let mut player: Option<Player> = None;
    let mut vol = volume;
    loop {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(Cmd::Play(path)) => {
                if let Some(p) = player.take() {
                    p.stop();
                }
                let Ok(file) = std::fs::File::open(&path) else {
                    shared.state.store(4, Ordering::Relaxed);
                    ctx.request_repaint();
                    continue;
                };
                let Ok(dec) = Decoder::try_from(file) else {
                    shared.state.store(4, Ordering::Relaxed);
                    ctx.request_repaint();
                    continue;
                };
                let dur = dec.total_duration().map(|d| d.as_millis() as u32).unwrap_or(0);
                let p = Player::connect_new(sink.mixer());
                p.set_volume(vol);
                p.append(Meter { inner: dec, shared: shared.clone(), acc: 0.0, n: 0 });
                shared.dur_ms.store(dur, Ordering::Relaxed);
                shared.state.store(1, Ordering::Relaxed);
                player = Some(p);
            }
            Ok(Cmd::Toggle) => {
                if let Some(p) = &player {
                    if p.is_paused() {
                        p.play();
                        shared.state.store(1, Ordering::Relaxed);
                    } else {
                        p.pause();
                        shared.state.store(2, Ordering::Relaxed);
                    }
                }
            }
            Ok(Cmd::Stop) => {
                if let Some(p) = player.take() {
                    p.stop();
                }
                shared.state.store(0, Ordering::Relaxed);
            }
            Ok(Cmd::Volume(v)) => {
                vol = v;
                if let Some(p) = &player {
                    p.set_volume(v);
                }
            }
            Ok(Cmd::SeekSecs(secs)) => {
                if let Some(p) = &player {
                    let _ = p.try_seek(Duration::from_secs_f32(secs.max(0.0)));
                }
            }
            Ok(Cmd::Seek(f)) => {
                if let Some(p) = &player {
                    let d = shared.dur_ms.load(Ordering::Relaxed) as f32;
                    let _ = p.try_seek(Duration::from_millis((d * f.clamp(0.0, 1.0)) as u64));
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => return,
        }
        if let Some(p) = &player {
            shared.pos_ms.store(p.get_pos().as_millis() as u32, Ordering::Relaxed);
            if p.empty() && shared.state.load(Ordering::Relaxed) == 1 {
                shared.state.store(3, Ordering::Relaxed);
                shared.level.store(0, Ordering::Relaxed);
                ctx.request_repaint();
            }
        }
    }
}

impl Music {
    pub fn new(ctx: egui::Context, volume: f32) -> Self {
        let (tx, rx) = channel();
        let (ev_tx, ev) = channel();
        let shared = Arc::new(Shared { level: AtomicU32::new(0), pos_ms: AtomicU32::new(0), dur_ms: AtomicU32::new(0), state: AtomicU32::new(0) });
        let (s2, c2) = (shared.clone(), ctx.clone());
        std::thread::spawn(move || audio_thread(rx, s2, c2, volume));
        Music {
            tx,
            ev_tx,
            ev,
            shared,
            results: vec![],
            queue: vec![],
            idx: None,
            searching: false,
            loading: None,
            msg: String::new(),
            msg_prev: String::new(),
            msg_since: std::time::Instant::now(),
            my_lists: vec![],
            query: String::new(),
            link: String::new(),
            tab: 0,
            ytdlp_status: None,
            busy_dl: false,
            resume_at: None,
            started: None,
            fails: 0,
            shuffle: false,
            repeat: 0,
            shuf_next: None,
            local: crate::music_local::load_cache(),
            local_scan: None,
            sp: crate::spotify::Spotify::new(ctx.clone()),
            remote: false,
            remote_track: None,
            sp_msg_seen: String::new(),
            ctx,
        }
    }

    fn spawn(&self, f: impl FnOnce() -> Ev + Send + 'static) {
        let tx = self.ev_tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(f());
            ctx.request_repaint();
        });
    }

    pub fn search(&mut self, q: &str, browser: &str) {
        let q = q.trim().to_string();
        if q.is_empty() {
            return;
        }
        self.searching = true;
        self.tab = 0;
        let b = browser.to_string();
        self.spawn(move || {
            // primero YouTube Music (solo temas); si no anda, YouTube común
            let music = ytdlp(&["--flat-playlist", "-J", &format!("https://music.youtube.com/search?q={}", enc(&q))], &b).and_then(|j| parse_entries(&j)).ok().filter(|v| !v.is_empty());
            Ev::Results(match music {
                Some(v) => Ok(v),
                None => ytdlp(&["--flat-playlist", "-J", &format!("ytsearch20:{q}")], &b).and_then(|j| parse_entries(&j)),
            })
        });
    }

    /// Buscar en tu música (al toque, no hace falta internet).
    pub fn search_local(&mut self, q: &str) {
        self.results = crate::music_local::search(&self.local, q);
        self.tab = 0;
        self.msg = if self.results.is_empty() { i18n::tr("Nada con eso en tu música").into() } else { String::new() };
    }

    /// Vuelve a leer las carpetas de música (en segundo plano).
    pub fn scan_local(&mut self, dirs: Vec<PathBuf>) {
        if self.local_scan.is_some() {
            return;
        }
        self.local_scan = Some(0);
        let tx = self.ev_tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let skip: std::collections::HashSet<String> = crate::offline::music_owned().into_iter().collect();
            let t2 = tx.clone();
            let c2 = ctx.clone();
            let songs = crate::music_local::scan(&dirs, &skip, move |n| {
                let _ = t2.send(Ev::LocalProgress(n));
                c2.request_repaint();
            });
            let _ = tx.send(Ev::Local(songs));
            ctx.request_repaint();
        });
    }

    pub fn load_list(&mut self, name: &str, url: &str, browser: &str) {
        if url.starts_with("local:") {
            let tracks = crate::music_local::list_tracks(&self.local, url);
            let _ = self.ev_tx.send(Ev::ListLoaded { name: name.to_string(), tracks: Ok(tracks) });
            return;
        }
        self.searching = true;
        let (n, u, b) = (name.to_string(), url.to_string(), browser.to_string());
        self.spawn(move || Ev::ListLoaded { name: n, tracks: ytdlp(&["--flat-playlist", "-J", &u], &b).and_then(|j| parse_entries(&j)) });
    }

    pub fn fetch_my_lists(&mut self, browser: &str) {
        if browser.is_empty() {
            self.msg = i18n::tr("Elegí en F3 › Cuentas desde qué navegador tomar tu sesión de YouTube").into();
            return;
        }
        self.searching = true;
        let b = browser.to_string();
        self.spawn(move || Ev::MyLists(ytdlp(&["--flat-playlist", "-J", "https://www.youtube.com/feed/playlists"], &b).and_then(|j| parse_lists(&j))));
    }

    /// Baja el audio (si no está ya) y avisa cuando está listo.
    pub fn fetch_audio(&self, t: &Track, browser: &str) {
        let id = t.id.clone();
        // un archivo de tu compu no se baja: está listo (si sigue existiendo)
        if let Some(p) = id.strip_prefix("file:") {
            let path = PathBuf::from(p);
            let r = if path.exists() { Ok(path) } else { Err(i18n::tr("el archivo ya no está en esa carpeta").to_string()) };
            let _ = self.ev_tx.send(Ev::Ready { id, path: r });
            self.ctx.request_repaint();
            return;
        }
        let b = browser.to_string();
        self.spawn(move || {
            let path = download_audio(&id, &b).or_else(|_| download_audio(&id, &b));
            Ev::Ready { id, path }
        });
    }

    pub fn play_index(&mut self, i: usize, browser: &str) {
        let Some(t) = self.queue.get(i).cloned() else { return };
        self.leave_remote();
        self.idx = Some(i);
        self.loading = Some(t.id.clone());
        self.shuf_next = self.pick_random(i);
        self.fetch_audio(&t, browser);
    }

    fn pick_random(&self, cur: usize) -> Option<usize> {
        let n = self.queue.len();
        if !self.shuffle || n < 2 {
            return None;
        }
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos() as usize ^ d.as_secs() as usize).unwrap_or(7);
        let k = (seed.wrapping_mul(2654435761) >> 7) % (n - 1);
        Some(if k >= cur { k + 1 } else { k })
    }

    /// Índice del tema que sigue (según aleatorio y repetir), sin moverse.
    /// Siempre da lo mismo mientras no cambie el tema: antes, con aleatorio y la cola de la otra vez,
    /// se sorteaba en cada cuadro y "SIGUE →" cambiaba sin parar (y se ponía a bajar temas al azar).
    pub fn peek_next(&self) -> Option<usize> {
        let i = self.idx?;
        if self.shuffle && self.queue.len() > 1 {
            return Some(self.shuf_next.unwrap_or_else(|| {
                let n = self.queue.len();
                let k = (i.wrapping_mul(2654435761) >> 3) % (n - 1);
                if k >= i { k + 1 } else { k }
            }));
        }
        if i + 1 < self.queue.len() {
            Some(i + 1)
        } else if self.repeat == 1 && !self.queue.is_empty() {
            Some(0)
        } else {
            None
        }
    }

    /// Al abrir Panel con la cola de la otra vez: deja elegido el que sigue.
    pub fn restore_next(&mut self) {
        self.shuf_next = self.idx.and_then(|i| self.pick_random(i));
    }

    pub fn set_shuffle(&mut self, on: bool) {
        if self.remote {
            self.sp.shuffle(on);
        }
        self.shuffle = on;
        self.shuf_next = self.idx.and_then(|i| self.pick_random(i));
    }

    pub fn play_from(&mut self, list: Vec<Track>, i: usize, browser: &str) {
        self.resume_at = None;
        self.queue = list;
        self.play_index(i, browser);
    }

    pub fn set_repeat(&mut self, r: u8) {
        self.repeat = r.min(2);
        if self.remote {
            self.sp.repeat(self.repeat);
        }
    }

    /// Pasa a Spotify: lo propio se calla y Spotify manda en la franja y el vinilo.
    pub fn use_remote(&mut self) {
        if !self.remote {
            let _ = self.tx.send(Cmd::Stop);
            self.shared.state.store(0, Ordering::Relaxed);
            self.loading = None;
        }
        self.remote = true;
        self.sp.set_active(true);
    }

    /// Vuelve a lo propio (YouTube o tu música): si Spotify sonaba, se pausa.
    fn leave_remote(&mut self) {
        if self.remote {
            self.remote = false;
            if self.sp.with(|s| s.playing) {
                self.sp.toggle();
            }
            self.sp.set_active(false);
        }
    }

    pub fn next(&mut self, browser: &str) {
        if self.remote {
            return self.sp.next();
        }
        self.resume_at = None;
        if self.idx.is_some() {
            match self.peek_next() {
                Some(k) => self.play_index(k, browser),
                None => self.stop(),
            }
        }
    }

    pub fn prev(&mut self, browser: &str) {
        if self.remote {
            return self.sp.prev();
        }
        self.resume_at = None;
        if let Some(i) = self.idx {
            if self.position().0 > 4.0 || i == 0 {
                self.seek(0.0);
            } else {
                self.play_index(i - 1, browser);
            }
        }
    }

    pub fn toggle(&mut self, browser: &str) {
        if self.remote {
            return self.sp.toggle();
        }
        if self.state() == 0 {
            // si es la cola guardada de la otra vez, sigue en el segundo donde quedó (resume_at ya viene puesto)
            if let Some(i) = self.idx.or(if self.queue.is_empty() { None } else { Some(0) }) {
                self.play_index(i, browser);
            }
        } else {
            let _ = self.tx.send(Cmd::Toggle);
        }
    }

    pub fn stop(&mut self) {
        let _ = self.tx.send(Cmd::Stop);
    }

    pub fn set_volume(&self, v: f32) {
        if self.remote {
            // Spotify va de 0 a 100%
            return self.sp.volume(v.min(1.0));
        }
        let _ = self.tx.send(Cmd::Volume(v));
    }

    pub fn seek(&self, f: f32) {
        if self.remote {
            return self.sp.seek_frac(f);
        }
        let _ = self.tx.send(Cmd::Seek(f));
    }

    pub fn state(&self) -> u32 {
        if self.remote {
            return self.sp.with(|s| if s.playing { 1 } else if s.track.is_some() { 2 } else { 0 });
        }
        self.shared.state.load(Ordering::Relaxed)
    }

    pub fn level(&self) -> f32 {
        if self.remote {
            // Spotify no manda el sonido: un vaivén suave para que el ecualizador viva
            if !self.sp.with(|s| s.playing) {
                return 0.0;
            }
            let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
            return (0.45 + 0.25 * (t * 7.3).sin() * (t * 2.1).cos() + 0.15 * (t * 13.7).sin()).clamp(0.05, 1.0) as f32;
        }
        f32::from_bits(self.shared.level.load(Ordering::Relaxed))
    }

    /// (segundos, duración)
    pub fn position(&self) -> (f32, f32) {
        if self.remote {
            return self.sp.position();
        }
        (self.shared.pos_ms.load(Ordering::Relaxed) as f32 / 1000.0, self.shared.dur_ms.load(Ordering::Relaxed) as f32 / 1000.0)
    }

    pub fn current(&self) -> Option<&Track> {
        if self.remote {
            return self.remote_track.as_ref();
        }
        self.idx.and_then(|i| self.queue.get(i))
    }

    /// Procesa avisos; devuelve mensajes para mostrar.
    pub fn poll(&mut self, browser: &str) -> Vec<String> {
        let mut toasts = vec![];
        // un aviso dura 12 s; si se repite el mismo error vuelve a aparecer
        if self.msg != self.msg_prev {
            self.msg_prev = self.msg.clone();
            self.msg_since = std::time::Instant::now();
        } else if !self.msg.is_empty() && self.msg_since.elapsed().as_secs() >= 12 {
            self.msg.clear();
            self.msg_prev.clear();
        }
        if self.remote {
            let (t, sh, rp) = self.sp.with(|s| (s.track.clone(), s.shuffle, s.repeat));
            self.remote_track = t;
            self.shuffle = sh;
            self.repeat = rp;
        }
        let spm = self.sp.with(|s| s.msg.clone());
        if spm != self.sp_msg_seen {
            if !spm.is_empty() {
                self.msg = spm.clone();
            }
            self.sp_msg_seen = spm;
        }
        while let Ok(e) = self.ev.try_recv() {
            match e {
                Ev::Results(r) => {
                    self.searching = false;
                    match r {
                        Ok(v) => {
                            self.msg = if v.is_empty() { i18n::tr("Nada encontrado").into() } else { String::new() };
                            self.results = v;
                        }
                        Err(e) => self.msg = e,
                    }
                }
                Ev::ListLoaded { name, tracks } => {
                    self.searching = false;
                    match tracks {
                        Ok(v) if !v.is_empty() => {
                            self.msg.clear();
                            toasts.push(tf!("♪ {name} · {} temas", "♪ {name} · {} tracks", v.len()));
                            self.play_from(v, 0, browser);
                            self.tab = 1;
                        }
                        Ok(_) => self.msg = i18n::tr("La playlist está vacía").into(),
                        Err(e) => self.msg = e,
                    }
                }
                Ev::MyLists(r) => {
                    self.searching = false;
                    match r {
                        Ok(v) => {
                            self.my_lists = v;
                            self.msg.clear();
                        }
                        Err(e) => self.msg = e,
                    }
                }
                Ev::Ready { id, path } => {
                    let cur = self.current().map(|t| t.id.clone());
                    if self.loading.as_deref() == Some(id.as_str()) {
                        self.loading = None;
                    }
                    match path {
                        Ok(p) if cur.as_deref() == Some(id.as_str()) => {
                            self.started = Some((std::time::Instant::now(), p.clone()));
                            let _ = self.tx.send(Cmd::Play(p));
                            if let Some(secs) = self.resume_at.take() {
                                if secs > 2.0 {
                                    let _ = self.tx.send(Cmd::SeekSecs(secs));
                                }
                            }
                            // el próximo, ya bajándose
                            if let Some(n) = self.peek_next().and_then(|i| self.queue.get(i)).cloned() {
                                self.fetch_audio(&n, browser);
                            }
                        }
                        Ok(_) => {}
                        Err(e) if cur.as_deref() == Some(id.as_str()) => {
                            self.started = None;
                            toasts.push(tf!("No pude reproducir: {e}", "Couldn't play: {e}"))
                        }
                        Err(_) => {}
                    }
                }
                Ev::LocalProgress(n) => self.local_scan = Some(n),
                Ev::Local(v) => {
                    self.local_scan = None;
                    toasts.push(tf!("♪ Tu música · {} temas", "♪ Your music · {} tracks", v.len()));
                    self.local = v;
                }
                Ev::YtDlp(r) => {
                    self.busy_dl = false;
                    self.ytdlp_status = Some(r);
                }
            }
        }
        // sonó un rato de verdad: se olvidan las fallas
        if self.fails > 0 && self.state() == 1 && self.position().0 > 5.0 {
            self.fails = 0;
        }
        // terminó el tema: sigue con el próximo. Si "terminó" sin llegar a sonar (archivo roto o vacío,
        // que pasa a veces cuando YouTube cambia algo al entrar con tu cuenta), el archivo se borra para
        // bajarlo de nuevo, y a la tercera falla seguida se frena en vez de saltar de tema en tema sin parar.
        let st = self.state();
        if !self.remote && (st == 3 || st == 4) && self.loading.is_none() {
            self.shared.state.store(0, Ordering::Relaxed);
            let quick = self.started.as_ref().is_some_and(|(t, _)| t.elapsed().as_secs_f32() < 3.0) && self.position().0 < 1.5;
            if st == 4 || quick {
                if let Some((_, p)) = self.started.take() {
                    if p.starts_with(crate::offline::music_dir()) {
                        let _ = std::fs::remove_file(&p);
                    }
                }
                self.fails += 1;
                if self.fails >= 3 {
                    self.fails = 0;
                    self.msg = i18n::tr("Varios temas seguidos no sonaron, así que paré la música. Probá de nuevo con ▶ (se vuelven a bajar) o tocá ACTUALIZAR en F3 › Música.").into();
                    toasts.push(self.msg.clone());
                    return toasts;
                }
            }
            self.started = None;
            match (self.repeat, self.idx) {
                (2, Some(i)) => self.play_index(i, browser),
                _ => self.next(browser),
            }
        }
        toasts
    }

    pub fn check_ytdlp(&mut self) {
        self.spawn(|| Ev::YtDlp(ytdlp(&["--version"], "").map(|v| with_deno(v.trim()))));
    }

    /// Baja yt-dlp.exe de su página oficial de GitHub (lo pide el usuario desde F3).
    pub fn download_ytdlp(&mut self) {
        self.busy_dl = true;
        self.spawn(|| {
            let url = if cfg!(windows) { "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe" } else { "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp" };
            let r = crate::net::get_bytes(url).and_then(|b| {
                if b.len() < 1_000_000 {
                    return Err(i18n::tr("la descarga vino incompleta").into());
                }
                let p = data_dir().join(if cfg!(windows) { "yt-dlp.exe" } else { "yt-dlp" });
                let _ = std::fs::create_dir_all(data_dir());
                std::fs::write(&p, &b).map_err(|e| e.to_string())?;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755));
                }
                // y Deno, que YouTube necesita para dar el audio
                if !deno_path().exists() {
                    let zurl = if cfg!(windows) { "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-pc-windows-msvc.zip" } else { "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-unknown-linux-gnu.zip" };
                    let zb = crate::net::get_bytes(zurl)?;
                    let mut z = zip::ZipArchive::new(std::io::Cursor::new(zb)).map_err(|e| e.to_string())?;
                    let name = if cfg!(windows) { "deno.exe" } else { "deno" };
                    let mut f = z.by_name(name).map_err(|e| e.to_string())?;
                    let mut out = std::fs::File::create(deno_path()).map_err(|e| e.to_string())?;
                    std::io::copy(&mut f, &mut out).map_err(|e| e.to_string())?;
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        let _ = std::fs::set_permissions(deno_path(), std::fs::Permissions::from_mode(0o755));
                    }
                }
                ytdlp(&["--version"], "").map(|v| with_deno(v.trim()))
            });
            Ev::YtDlp(r)
        });
    }
}

fn with_deno(v: &str) -> String {
    if deno_path().exists() {
        tf!("{v} · Deno ✓", "{v} · Deno ✓")
    } else {
        tf!("{v} · falta Deno: tocá ACTUALIZAR", "{v} · Deno missing: tap UPDATE")
    }
}

pub fn fmt_secs(s: f32) -> String {
    let s = s.max(0.0) as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

#[cfg(test)]
mod tests {
    #[test]
    fn entries() {
        let j = r#"{"entries":[{"id":"dQw4w9WgXcQ","title":"Tema","channel":"Canal","duration":212.0},{"id":"UCxyz","title":"artista"},
            {"title":"Songs","entries":[{"id":"abcdefghijk","title":"Otro","uploader":"Up","thumbnails":[{"url":"a"},{"url":"b"}]}]}]}"#;
        let v = super::parse_entries(j).unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].secs, 212);
        assert_eq!(v[1].thumb, "b");
        assert_eq!(v[1].channel, "Up");
    }
}
