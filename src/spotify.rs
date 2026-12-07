//! Spotify como control remoto: Panel no reproduce el audio de Spotify (Spotify no lo permite),
//! maneja tu app de Spotify (la de la compu o el celular) y muestra lo que suena.
//!
//! Cada persona crea su propia "app" gratis en developer.spotify.com (Spotify lo exige desde 2026:
//! la cuenta tiene que ser Premium) y pega el Client ID en F3 › Música › Spotify. El permiso se pide
//! con PKCE (sin secreto) y vuelve a http://127.0.0.1:8898/callback.
use crate::i18n::{self, tf};
use crate::music::{SavedList, Track};
use base64::Engine;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const REDIRECT: &str = "http://127.0.0.1:8898/callback";
const API: &str = "https://api.spotify.com/v1";
const SCOPES: &str = "user-read-playback-state user-modify-playback-state user-read-currently-playing playlist-read-private playlist-read-collaborative user-library-read";

#[derive(Default, Clone)]
pub struct SpState {
    /// Conectado (hay permiso guardado y funciona).
    pub connected: bool,
    pub connecting: bool,
    pub user: String,
    pub msg: String,
    pub playing: bool,
    pub track: Option<Track>,
    pub pos_ms: u64,
    pub dur_ms: u64,
    /// Cuándo se leyó la posición (para que avance suave entre lecturas).
    pub at: Option<Instant>,
    pub device: String,
    pub volume: u32,
    pub shuffle: bool,
    pub repeat: u8,
    pub playlists: Vec<SavedList>,
    pub results: Vec<Track>,
    pub queue: Vec<Track>,
    pub searching: bool,
    /// Permiso nuevo para guardar en datos.json (lo toma la pantalla).
    pub new_refresh: Option<String>,
}

enum Cmd {
    Login(String),
    Restore(String, String),
    Logout,
    Toggle,
    Next,
    Prev,
    Seek(u64),
    Volume(u32),
    Shuffle(bool),
    Repeat(u8),
    PlayUris(Vec<String>, usize),
    PlayContext(String),
    Search(String),
    Playlists,
    Queue,
    AddQueue(String),
    /// Si está en uso: lee cada 3 s; si no, cada 20.
    Active(bool),
}

pub struct Spotify {
    tx: Sender<Cmd>,
    pub st: Arc<Mutex<SpState>>,
}

struct Auth {
    client_id: String,
    refresh: String,
    access: String,
    until: Instant,
}

impl Spotify {
    pub fn new(ctx: eframe::egui::Context) -> Self {
        let (tx, rx) = channel();
        let st = Arc::new(Mutex::new(SpState::default()));
        let s2 = st.clone();
        std::thread::spawn(move || worker(rx, s2, ctx));
        Spotify { tx, st }
    }

    pub fn state(&self) -> SpState {
        self.st.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn send(&self, c: Cmd) {
        let _ = self.tx.send(c);
    }

    pub fn login(&self, client_id: &str) {
        self.send(Cmd::Login(client_id.trim().to_string()));
    }
    pub fn restore(&self, client_id: &str, refresh: &str) {
        if !client_id.is_empty() && !refresh.is_empty() {
            self.send(Cmd::Restore(client_id.to_string(), refresh.to_string()));
        }
    }
    pub fn logout(&self) {
        self.send(Cmd::Logout);
    }
    pub fn toggle(&self) {
        // al toque en pantalla, después confirma Spotify
        let mut s = self.st.lock().unwrap_or_else(|e| e.into_inner());
        s.playing = !s.playing;
        drop(s);
        self.send(Cmd::Toggle);
    }
    pub fn next(&self) {
        self.send(Cmd::Next);
    }
    pub fn prev(&self) {
        self.send(Cmd::Prev);
    }
    pub fn seek_frac(&self, f: f32) {
        let d = self.state().dur_ms;
        if d > 0 {
            self.send(Cmd::Seek((d as f32 * f.clamp(0.0, 1.0)) as u64));
        }
    }
    pub fn volume(&self, v: f32) {
        self.send(Cmd::Volume((v * 100.0).clamp(0.0, 100.0) as u32));
    }
    pub fn shuffle(&self, on: bool) {
        self.send(Cmd::Shuffle(on));
    }
    pub fn repeat(&self, r: u8) {
        self.send(Cmd::Repeat(r));
    }
    pub fn play_tracks(&self, ids: Vec<String>, from: usize) {
        self.send(Cmd::PlayUris(ids, from));
    }
    pub fn play_list(&self, uri: &str) {
        self.send(Cmd::PlayContext(uri.to_string()));
    }
    pub fn search(&self, q: &str) {
        self.st.lock().unwrap_or_else(|e| e.into_inner()).searching = true;
        self.send(Cmd::Search(q.to_string()));
    }
    pub fn load_playlists(&self) {
        self.send(Cmd::Playlists);
    }
    pub fn load_queue(&self) {
        self.send(Cmd::Queue);
    }
    pub fn add_to_queue(&self, id: &str) {
        self.send(Cmd::AddQueue(id.trim_start_matches("sp:").to_string()));
    }

    /// Mirar el estado sin copiarlo entero (se usa en cada cuadro).
    pub fn with<R>(&self, f: impl FnOnce(&SpState) -> R) -> R {
        f(&self.st.lock().unwrap_or_else(|e| e.into_inner()))
    }
    pub fn set_active(&self, on: bool) {
        self.send(Cmd::Active(on));
    }

    /// Posición estimada ahora (segundos, duración).
    pub fn position(&self) -> (f32, f32) {
        self.with(|s| {
        let extra = if s.playing { s.at.map(|a| a.elapsed().as_millis() as u64).unwrap_or(0) } else { 0 };
        (((s.pos_ms + extra).min(s.dur_ms)) as f32 / 1000.0, s.dur_ms as f32 / 1000.0)
        })
    }
}

// ============================== permiso (PKCE) ==============================

fn rand_str(n: usize) -> String {
    use std::hash::{BuildHasher, Hasher};
    const CH: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut out = String::new();
    while out.len() < n {
        // RandomState trae claves al azar del sistema en cada creación
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
        let mut x = h.finish();
        for _ in 0..8 {
            out.push(CH[(x % CH.len() as u64) as usize] as char);
            x /= CH.len() as u64;
        }
    }
    out.truncate(n);
    out
}

pub fn challenge(verifier: &str) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

pub fn auth_url(client_id: &str, challenge: &str, state: &str) -> String {
    format!(
        "https://accounts.spotify.com/authorize?response_type=code&client_id={}&scope={}&redirect_uri={}&code_challenge_method=S256&code_challenge={}&state={}",
        enc(client_id),
        enc(SCOPES),
        enc(REDIRECT),
        challenge,
        state
    )
}

/// Espera a que Spotify vuelva con el código (5 minutos como mucho).
fn wait_code(state: &str) -> Result<String, String> {
    let listener = TcpListener::bind("127.0.0.1:8898").map_err(|e| tf!("no pude abrir el puerto 8898: {e}", "couldn't open port 8898: {e}"))?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(300) {
        match listener.accept() {
            Ok((mut s, _)) => {
                let _ = s.set_nonblocking(false);
                let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
                let mut buf = [0u8; 8192];
                let n = s.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let path = req.split_whitespace().nth(1).unwrap_or("/").to_string();
                let q = |k: &str| path.split(['?', '&']).find_map(|kv| kv.strip_prefix(&format!("{k}="))).map(String::from);
                let page = |body: &str| format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nConnection: close\r\n\r\n<!doctype html><html><body style=\"font-family:sans-serif;background:#f4f4f4;color:#111;display:flex;align-items:center;justify-content:center;height:100vh;margin:0\">{body}</body></html>");
                if !path.starts_with("/callback") {
                    let _ = s.write_all(page(i18n::tr("<p>Esperando a Spotify…</p>")).as_bytes());
                    continue;
                }
                if let Some(e) = q("error") {
                    let _ = s.write_all(page(i18n::tr("<h1>Spotify no dio el permiso. Podés cerrar esta pestaña.</h1>")).as_bytes());
                    return Err(tf!("Spotify no dio el permiso ({e})", "Spotify didn't give permission ({e})"));
                }
                if q("state").as_deref() != Some(state) {
                    let _ = s.write_all(page(i18n::tr("<h1>Algo no coincide. Probá de nuevo desde Panel.</h1>")).as_bytes());
                    continue;
                }
                if let Some(code) = q("code") {
                    let _ = s.write_all(page(i18n::tr("<h1>Listo. Ya podés volver a Panel.</h1>")).as_bytes());
                    return Ok(code);
                }
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(150)),
            Err(e) => return Err(e.to_string()),
        }
    }
    Err(i18n::tr("pasaron 5 minutos sin autorizar").into())
}

fn token_req(form: &[(&str, &str)]) -> Result<Value, String> {
    let r = crate::net::agent().post("https://accounts.spotify.com/api/token").header("Content-Type", "application/x-www-form-urlencoded").send_form(form.iter().copied());
    match r {
        Ok(mut resp) => resp.body_mut().read_json::<Value>().map_err(|e| e.to_string()),
        Err(ureq::Error::StatusCode(400)) => Err(i18n::tr("Spotify rechazó el permiso: revisá el Client ID y que la dirección de retorno sea exactamente http://127.0.0.1:8898/callback").into()),
        Err(e) => Err(e.to_string()),
    }
}

fn apply_token(a: &mut Auth, v: &Value) -> Result<(), String> {
    a.access = v["access_token"].as_str().ok_or(i18n::tr("Spotify no mandó el permiso"))?.to_string();
    if let Some(r) = v["refresh_token"].as_str() {
        a.refresh = r.to_string();
    }
    a.until = Instant::now() + Duration::from_secs(v["expires_in"].as_u64().unwrap_or(3600).saturating_sub(60));
    Ok(())
}

// ============================== API ==============================

enum Fail {
    NoDevice,
    Auth,
    Other(String),
}

fn call(a: &mut Auth, method: &str, path: &str, body: Option<Value>) -> Result<Option<Value>, Fail> {
    if Instant::now() >= a.until {
        let v = token_req(&[("grant_type", "refresh_token"), ("refresh_token", &a.refresh), ("client_id", &a.client_id)]).map_err(|_| Fail::Auth)?;
        apply_token(a, &v).map_err(|_| Fail::Auth)?;
    }
    let url = if path.starts_with("http") { path.to_string() } else { format!("{API}{path}") };
    let ag = crate::net::agent();
    let auth = format!("Bearer {}", a.access);
    let r = match method {
        "GET" => ag.get(&url).header("Authorization", &auth).call(),
        "POST" => ag.post(&url).header("Authorization", &auth).send_json(body.unwrap_or(json!({}))),
        _ => match body {
            Some(b) => ag.put(&url).header("Authorization", &auth).send_json(b),
            None => ag.put(&url).header("Authorization", &auth).header("Content-Length", "0").send_empty(),
        },
    };
    match r {
        Ok(mut resp) => {
            if resp.status().as_u16() == 204 {
                return Ok(None);
            }
            let txt = resp.body_mut().read_to_string().unwrap_or_default();
            Ok(serde_json::from_str(&txt).ok())
        }
        Err(ureq::Error::StatusCode(401)) => Err(Fail::Auth),
        Err(ureq::Error::StatusCode(404)) => Err(Fail::NoDevice),
        Err(ureq::Error::StatusCode(403)) => Err(Fail::Other(i18n::tr("Spotify no lo permite (¿tu cuenta es Premium y está en la lista de usuarios de tu app?)").into())),
        Err(ureq::Error::StatusCode(429)) => Err(Fail::Other(i18n::tr("Spotify pidió esperar un poco").into())),
        Err(e) => Err(Fail::Other(e.to_string())),
    }
}

pub fn track_of(t: &Value) -> Option<Track> {
    let uri = t["uri"].as_str()?;
    let artists: Vec<&str> = t["artists"].as_array().map(|a| a.iter().filter_map(|x| x["name"].as_str()).collect()).unwrap_or_default();
    let images = t["album"]["images"].as_array().or_else(|| t["images"].as_array());
    // la imagen mediana (300 px) alcanza y baja rápido
    let thumb = images.and_then(|v| v.iter().find(|i| i["width"].as_u64().is_some_and(|w| (200..=400).contains(&w))).or_else(|| v.first())).and_then(|i| i["url"].as_str()).unwrap_or("").to_string();
    Some(Track {
        id: format!("sp:{uri}"),
        title: t["name"].as_str().unwrap_or("").to_string(),
        channel: artists.join(", "),
        secs: (t["duration_ms"].as_u64().unwrap_or(0) / 1000) as u32,
        thumb,
    })
}

pub fn parse_player(v: &Value, s: &mut SpState) {
    s.playing = v["is_playing"].as_bool().unwrap_or(false);
    s.pos_ms = v["progress_ms"].as_u64().unwrap_or(0);
    s.track = track_of(&v["item"]);
    s.dur_ms = v["item"]["duration_ms"].as_u64().unwrap_or(0);
    s.device = v["device"]["name"].as_str().unwrap_or("").to_string();
    s.volume = v["device"]["volume_percent"].as_u64().unwrap_or(s.volume as u64) as u32;
    s.shuffle = v["shuffle_state"].as_bool().unwrap_or(false);
    s.repeat = match v["repeat_state"].as_str() {
        Some("context") => 1,
        Some("track") => 2,
        _ => 0,
    };
    s.at = Some(Instant::now());
}

pub fn parse_playlists(v: &Value) -> Vec<SavedList> {
    v["items"]
        .as_array()
        .map(|a| a.iter().filter_map(|p| Some(SavedList { name: p["name"].as_str()?.to_string(), url: p["uri"].as_str()?.to_string() })).collect())
        .unwrap_or_default()
}

// ============================== hilo ==============================

fn worker(rx: Receiver<Cmd>, st: Arc<Mutex<SpState>>, ctx: eframe::egui::Context) {
    let mut auth: Option<Auth> = None;
    let mut active = false;
    let mut last_poll = Instant::now() - Duration::from_secs(60);
    let set = |f: &dyn Fn(&mut SpState)| {
        f(&mut st.lock().unwrap_or_else(|e| e.into_inner()));
        ctx.request_repaint();
    };
    loop {
        let wait = if active { 3 } else { 20 };
        let cmd = match rx.recv_timeout(Duration::from_millis(500)) {
            Ok(c) => Some(c),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let mut poll = cmd.is_none() && auth.is_some() && last_poll.elapsed() >= Duration::from_secs(wait);
        if let Some(c) = cmd {
            match c {
                Cmd::Login(cid) => {
                    set(&|s| {
                        s.connecting = true;
                        s.msg = i18n::tr("Autorizá Panel en el navegador que se abrió…").into();
                    });
                    let verifier = rand_str(64);
                    let state = rand_str(16);
                    crate::net::open_browser(&auth_url(&cid, &challenge(&verifier), &state));
                    let r = wait_code(&state).and_then(|code| token_req(&[("grant_type", "authorization_code"), ("code", &code), ("redirect_uri", REDIRECT), ("client_id", &cid), ("code_verifier", &verifier)]));
                    let mut a = Auth { client_id: cid, refresh: String::new(), access: String::new(), until: Instant::now() };
                    match r.and_then(|v| apply_token(&mut a, &v)) {
                        Ok(()) => {
                            let refresh = a.refresh.clone();
                            auth = Some(a);
                            set(&|s| {
                                s.connecting = false;
                                s.connected = true;
                                s.msg.clear();
                                s.new_refresh = Some(refresh.clone());
                            });
                            fetch_me(auth.as_mut().unwrap(), &st, &ctx);
                            poll = true;
                        }
                        Err(e) => set(&|s| {
                            s.connecting = false;
                            s.msg = e.clone();
                        }),
                    }
                }
                Cmd::Restore(cid, refresh) => {
                    let mut a = Auth { client_id: cid, refresh, access: String::new(), until: Instant::now() };
                    // pide un permiso nuevo con el guardado
                    match token_req(&[("grant_type", "refresh_token"), ("refresh_token", &a.refresh.clone()), ("client_id", &a.client_id.clone())]).and_then(|v| apply_token(&mut a, &v)) {
                        Ok(()) => {
                            let refresh = a.refresh.clone();
                            auth = Some(a);
                            set(&|s| {
                                s.connected = true;
                                s.new_refresh = Some(refresh.clone());
                            });
                            fetch_me(auth.as_mut().unwrap(), &st, &ctx);
                            poll = true;
                        }
                        Err(_) => set(&|s| {
                            s.connected = false;
                            s.msg = i18n::tr("El permiso de Spotify venció: tocá CONECTAR otra vez en F3 › Música › Spotify").into();
                        }),
                    }
                }
                Cmd::Logout => {
                    auth = None;
                    set(&|s| *s = SpState::default());
                }
                Cmd::Active(on) => {
                    active = on;
                    poll = on;
                }
                other => {
                    // sin conectar no se hace nada (la pantalla ya dice cómo conectar)
                    let Some(a) = auth.as_mut() else { continue };
                    let r = match other {
                        Cmd::Toggle => {
                            let playing = st.lock().unwrap_or_else(|e| e.into_inner()).playing;
                            // `playing` ya se dio vuelta en pantalla: si ahora dice "sonando", hay que dar play
                            if playing { play_with_device(a, None) } else { call(a, "PUT", "/me/player/pause", None).map(|_| ()) }
                        }
                        Cmd::Next => call(a, "POST", "/me/player/next", None).map(|_| ()),
                        Cmd::AddQueue(uri) => call(a, "POST", &format!("/me/player/queue?uri={}", enc(&uri)), None).map(|_| ()),
                        Cmd::Prev => call(a, "POST", "/me/player/previous", None).map(|_| ()),
                        Cmd::Seek(ms) => call(a, "PUT", &format!("/me/player/seek?position_ms={ms}"), None).map(|_| ()),
                        Cmd::Volume(p) => call(a, "PUT", &format!("/me/player/volume?volume_percent={p}"), None).map(|_| ()),
                        Cmd::Shuffle(on) => call(a, "PUT", &format!("/me/player/shuffle?state={on}"), None).map(|_| ()),
                        Cmd::Repeat(r) => call(a, "PUT", &format!("/me/player/repeat?state={}", ["off", "context", "track"][r.min(2) as usize]), None).map(|_| ()),
                        Cmd::PlayUris(ids, from) => {
                            let uris: Vec<String> = ids.iter().map(|i| i.trim_start_matches("sp:").to_string()).collect();
                            play_with_device(a, Some(json!({ "uris": uris, "offset": { "position": from } })))
                        }
                        Cmd::PlayContext(uri) => play_with_device(a, Some(json!({ "context_uri": uri }))),
                        Cmd::Search(q) => {
                            let r = call(a, "GET", &format!("/search?type=track&limit=10&q={}", enc(&q)), None);
                            match r {
                                Ok(v) => {
                                    let list: Vec<Track> = v.as_ref().and_then(|v| v["tracks"]["items"].as_array()).map(|a| a.iter().filter_map(track_of).collect()).unwrap_or_default();
                                    set(&|s| {
                                        s.searching = false;
                                        s.msg = if list.is_empty() { i18n::tr("Nada encontrado en Spotify").into() } else { String::new() };
                                        s.results = list.clone();
                                    });
                                    Ok(())
                                }
                                Err(e) => {
                                    set(&|s| s.searching = false);
                                    Err(e)
                                }
                            }
                        }
                        Cmd::Playlists => {
                            let mut all = vec![];
                            let mut url = format!("{API}/me/playlists?limit=50");
                            let mut res = Ok(());
                            for _ in 0..10 {
                                match call(a, "GET", &url, None) {
                                    Ok(Some(v)) => {
                                        all.extend(parse_playlists(&v));
                                        match v["next"].as_str() {
                                            Some(n) => url = n.to_string(),
                                            None => break,
                                        }
                                    }
                                    Ok(None) => break,
                                    Err(e) => {
                                        res = Err(e);
                                        break;
                                    }
                                }
                            }
                            set(&|s| s.playlists = all.clone());
                            res
                        }
                        Cmd::Queue => match call(a, "GET", "/me/player/queue", None) {
                            Ok(v) => {
                                let mut q: Vec<Track> = vec![];
                                if let Some(v) = v {
                                    q.extend(track_of(&v["currently_playing"]));
                                    q.extend(v["queue"].as_array().map(|a| a.iter().filter_map(track_of).collect::<Vec<_>>()).unwrap_or_default());
                                }
                                set(&|s| s.queue = q.clone());
                                Ok(())
                            }
                            Err(e) => Err(e),
                        },
                        _ => Ok(()),
                    };
                    match r {
                        Ok(()) => {
                            set(&|s| s.msg.clear());
                            // Spotify tarda un instante en aplicar el cambio
                            std::thread::sleep(Duration::from_millis(350));
                            poll = true;
                        }
                        Err(Fail::NoDevice) => set(&|s| s.msg = i18n::tr("No hay un Spotify abierto: abrilo en la compu o el celular y probá de nuevo").into()),
                        Err(Fail::Auth) => set(&|s| {
                            s.connected = false;
                            s.msg = i18n::tr("El permiso de Spotify venció: tocá CONECTAR otra vez en F3 › Música › Spotify").into();
                        }),
                        Err(Fail::Other(e)) => set(&|s| s.msg = tf!("Spotify: {e}", "Spotify: {e}")),
                    }
                }
            }
        }
        if poll {
            if let Some(a) = auth.as_mut() {
                last_poll = Instant::now();
                match call(a, "GET", "/me/player", None) {
                    Ok(Some(v)) => set(&|s| parse_player(&v, s)),
                    Ok(None) => set(&|s| {
                        s.playing = false;
                        s.device.clear();
                    }),
                    Err(Fail::Auth) => set(&|s| s.connected = false),
                    Err(_) => {}
                }
            }
        }
    }
}

fn fetch_me(a: &mut Auth, st: &Arc<Mutex<SpState>>, ctx: &eframe::egui::Context) {
    if let Ok(Some(v)) = call(a, "GET", "/me", None) {
        let name = v["display_name"].as_str().or(v["id"].as_str()).unwrap_or("").to_string();
        st.lock().unwrap_or_else(|e| e.into_inner()).user = name;
        ctx.request_repaint();
    }
}

/// Dar play; si no hay ningún Spotify activo, despierta el primero que encuentre (compu, celular…).
fn play_with_device(a: &mut Auth, body: Option<Value>) -> Result<(), Fail> {
    let b = body.clone().unwrap_or(json!({}));
    match call(a, "PUT", "/me/player/play", Some(b.clone())) {
        Err(Fail::NoDevice) => {
            let devs = call(a, "GET", "/me/player/devices", None)?.unwrap_or(json!({}));
            let list = devs["devices"].as_array().cloned().unwrap_or_default();
            let pick = list.iter().find(|d| d["type"].as_str() == Some("Computer")).or(list.first()).and_then(|d| d["id"].as_str()).map(String::from);
            match pick {
                Some(id) => call(a, "PUT", &format!("/me/player/play?device_id={}", enc(&id)), Some(b)).map(|_| ()),
                None => Err(Fail::NoDevice),
            }
        }
        r => r.map(|_| ()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_como_dice_el_estandar() {
        // ejemplo del RFC 7636
        assert_eq!(challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert_eq!(rand_str(64).len(), 64);
        assert_ne!(rand_str(16), rand_str(16));
        assert!(auth_url("abc", "xyz", "st").contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A8898%2Fcallback"));
    }

    #[test]
    fn lee_lo_que_suena_y_las_playlists() {
        let v: Value = serde_json::from_str(r#"{"is_playing":true,"progress_ms":61000,"shuffle_state":true,"repeat_state":"context",
            "device":{"name":"PC","volume_percent":70},
            "item":{"uri":"spotify:track:1","name":"Tema","duration_ms":200000,"artists":[{"name":"A"},{"name":"B"}],
            "album":{"images":[{"url":"https://i/640","width":640},{"url":"https://i/300","width":300},{"url":"https://i/64","width":64}]}}}"#).unwrap();
        let mut s = SpState::default();
        parse_player(&v, &mut s);
        assert!(s.playing && s.shuffle);
        assert_eq!(s.repeat, 1);
        let t = s.track.unwrap();
        assert_eq!((t.id.as_str(), t.channel.as_str(), t.thumb.as_str(), t.secs), ("sp:spotify:track:1", "A, B", "https://i/300", 200));
        let p: Value = serde_json::from_str(r#"{"items":[{"name":"Para leer","uri":"spotify:playlist:9"}],"next":null}"#).unwrap();
        assert_eq!(parse_playlists(&p)[0].url, "spotify:playlist:9");
    }
}
