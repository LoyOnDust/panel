//! El celu por cable USB: se enchufa y los cómics pasan solos.
//!
//! La PC usa `adb` (la herramienta de Android) para tres cosas: ver si hay un celu enchufado, abrir Panel en
//! el celu y tenderle un "puente" por el cable hasta el servidor de Panel de la PC. Los archivos los pide
//! Panel del celu por ese puente, igual que por wifi pero sin wifi, sin código y mucho más rápido.
//! En el celu hace falta una sola vez activar "Depuración por USB" y aceptar esta PC.
use crate::sync::{self, CableInfo, Host};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const APP: &str = "ar.panel.lector";
const TOOLS: &str = "https://dl.google.com/android/repository/platform-tools-latest-windows.zip";

#[derive(Clone, Default, Debug, PartialEq)]
pub enum Status {
    /// Falta `adb`: se baja con un botón.
    NoAdb,
    #[default]
    NoPhone,
    /// El celu está preguntando si confía en esta PC.
    Ask,
    /// El celu (modelo) no tiene Panel.
    NoApp(String),
    /// Enchufado; Panel se está abriendo en el celu.
    Opening(String),
    /// Enchufado hace rato y Panel del celu no contesta (cerrado, o una versión vieja).
    Silent(String),
    On(String),
}

pub struct Usb {
    pub on: Arc<AtomicBool>,
    status: Arc<Mutex<Status>>,
    pub host: Arc<Host>,
    /// Bajando adb: 0 a 1000 (y u32::MAX si no se está bajando).
    pub fetching: Arc<AtomicU32>,
    pub fetch_err: Arc<Mutex<String>>,
}

impl Usb {
    pub fn start(name: &str, roots: Vec<PathBuf>, on: bool) -> Option<Usb> {
        let (host, port) = sync::serve_cable(name, roots).ok()?;
        let u = Usb { on: Arc::new(AtomicBool::new(on)), status: Default::default(), host: host.clone(), fetching: Arc::new(AtomicU32::new(u32::MAX)), fetch_err: Default::default() };
        let (on, st) = (u.on.clone(), u.status.clone());
        std::thread::spawn(move || watch(&on, &st, &host, port));
        Some(u)
    }

    pub fn status(&self) -> Status {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// Lo último que contó el celu (si sigue enchufado y contestando).
    pub fn phone(&self) -> Option<CableInfo> {
        self.host.phone.lock().ok()?.as_ref().filter(|(at, _)| at.elapsed() < Duration::from_secs(6)).map(|(_, i)| i.clone())
    }

    /// Baja adb de Google (unos 7 MB) a la carpeta de Panel.
    pub fn fetch_tools(&self) {
        if self.fetching.compare_exchange(u32::MAX, 0, Ordering::Relaxed, Ordering::Relaxed).is_err() {
            return;
        }
        let (k, err) = (self.fetching.clone(), self.fetch_err.clone());
        std::thread::spawn(move || {
            let r = fetch_tools(&k);
            if let Ok(mut e) = err.lock() {
                *e = r.err().unwrap_or_default();
            }
            k.store(u32::MAX, Ordering::Relaxed);
        });
    }
}

fn tools_dir() -> PathBuf {
    crate::store::Store::path().with_file_name("usb")
}

fn fetch_tools(k: &AtomicU32) -> Result<(), String> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(600))).user_agent("Panel-lector").build().into();
    let r = agent.get(TOOLS).call().map_err(|e| e.to_string())?;
    let total = r.headers().get("content-length").and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<usize>().ok()).unwrap_or(8 << 20).max(1);
    let mut rd = r.into_body().into_reader();
    let (mut all, mut buf) = (vec![], vec![0u8; 1 << 16]);
    loop {
        let n = rd.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        all.extend_from_slice(&buf[..n]);
        k.store((all.len() * 1000 / total).min(1000) as u32, Ordering::Relaxed);
    }
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(all)).map_err(|e| e.to_string())?;
    let dir = tools_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    // adb.exe va último: mientras no esté, nadie lo intenta usar a medias
    for f in ["AdbWinApi.dll", "AdbWinUsbApi.dll", "NOTICE.txt", "adb.exe"] {
        let mut e = z.by_name(&format!("platform-tools/{f}")).map_err(|e| e.to_string())?;
        let mut b = vec![];
        e.read_to_end(&mut b).map_err(|e| e.to_string())?;
        std::fs::write(dir.join(f), b).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn find_adb() -> Option<PathBuf> {
    let exe = if cfg!(windows) { "adb.exe" } else { "adb" };
    let mut v = vec![tools_dir().join(exe)];
    if let Some(d) = std::env::var_os("LOCALAPPDATA") {
        v.push(Path::new(&d).join("Android/Sdk/platform-tools").join(exe));
    }
    for k in ["ANDROID_HOME", "ANDROID_SDK_ROOT"] {
        if let Some(d) = std::env::var_os(k) {
            v.push(Path::new(&d).join("platform-tools").join(exe));
        }
    }
    if let Some(p) = std::env::var_os("PATH") {
        v.extend(std::env::split_paths(&p).map(|d| d.join(exe)));
    }
    v.into_iter().find(|p| p.is_file())
}

fn adb(exe: &Path, args: &[&str]) -> Option<String> {
    let mut c = std::process::Command::new(exe);
    c.args(args).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // sin ventana negra
    }
    let o = c.output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).trim().to_string())
}

/// Los celus enchufados (número de serie y estado). Se le pregunta directo al servicio de adb: es
/// instantáneo y no abre un programa cada vez. None = el servicio no está prendido.
fn devices() -> Option<Vec<(String, String)>> {
    let mut c = std::net::TcpStream::connect_timeout(&([127, 0, 0, 1], 5037).into(), Duration::from_millis(500)).ok()?;
    let _ = c.set_read_timeout(Some(Duration::from_secs(3)));
    c.write_all(b"000chost:devices").ok()?;
    let mut head = [0u8; 8];
    c.read_exact(&mut head).ok()?;
    if &head[..4] != b"OKAY" {
        return None;
    }
    let n = usize::from_str_radix(std::str::from_utf8(&head[4..]).ok()?, 16).ok()?;
    let mut b = vec![0u8; n];
    c.read_exact(&mut b).ok()?;
    Some(parse_devices(&String::from_utf8_lossy(&b)))
}

fn parse_devices(s: &str) -> Vec<(String, String)> {
    s.lines().filter_map(|l| l.split_once('\t')).map(|(a, b)| (a.trim().to_string(), b.trim().to_string())).collect()
}

struct Phone {
    model: String,
    app: bool,
    at: Instant,
    bridge_at: Instant,
}

fn watch(on: &AtomicBool, st: &Mutex<Status>, host: &Host, port: u16) {
    let app = std::env::var("PANEL_USB_APP").unwrap_or_else(|_| APP.into());
    let mut phones: HashMap<String, Phone> = HashMap::new();
    let mut service_at: Option<Instant> = None;
    let bridge = |exe: &Path, serial: &str| adb(exe, &["-s", serial, "reverse", &format!("tcp:{}", sync::CABLE_PORT), &format!("tcp:{port}")]).is_some();
    loop {
        std::thread::sleep(Duration::from_millis(1500));
        let set = |s: Status| {
            if let Ok(mut g) = st.lock() {
                *g = s;
            }
        };
        if !on.load(Ordering::Relaxed) {
            // apagado: se saca el puente
            if let Some(exe) = find_adb().filter(|_| !phones.is_empty()) {
                for serial in phones.keys() {
                    adb(&exe, &["-s", serial, "reverse", "--remove", &format!("tcp:{}", sync::CABLE_PORT)]);
                }
            }
            phones.clear();
            set(Status::NoPhone);
            continue;
        }
        let Some(exe) = find_adb() else {
            set(Status::NoAdb);
            continue;
        };
        let Some(list) = devices() else {
            // el servicio de adb está apagado: se prende (y si no arranca, no se insiste a cada rato)
            if service_at.is_none_or(|t| t.elapsed() > Duration::from_secs(30)) {
                service_at = Some(Instant::now());
                adb(&exe, &["start-server"]);
            }
            continue;
        };
        phones.retain(|k, _| list.iter().any(|(s, state)| s == k && state == "device"));
        let mut now = if list.iter().any(|(_, s)| s == "unauthorized") { Status::Ask } else { Status::NoPhone };
        for (serial, _) in list.iter().filter(|(_, s)| s == "device") {
            let answering = host.phone.lock().ok().and_then(|p| p.as_ref().map(|(at, _)| at.elapsed() < Duration::from_secs(6))).unwrap_or(false);
            if let Some(p) = phones.get_mut(serial) {
                if p.app && !answering && p.bridge_at.elapsed() > Duration::from_secs(10) {
                    // el puente se pudo haber caído
                    p.bridge_at = Instant::now();
                    bridge(&exe, serial);
                }
            } else {
                // recién enchufado
                let Some(model) = adb(&exe, &["-s", serial, "shell", "getprop", "ro.product.model"]) else { continue };
                let has = adb(&exe, &["-s", serial, "shell", "pm", "path", &app]).is_some_and(|s| s.starts_with("package:"));
                if has {
                    set(Status::Opening(model.clone()));
                    bridge(&exe, serial);
                    adb(&exe, &["-s", serial, "shell", "am", "start", "-n", &format!("{app}/android.app.NativeActivity")]);
                }
                phones.insert(serial.clone(), Phone { model, app: has, at: Instant::now(), bridge_at: Instant::now() });
            }
            let p = &phones[serial];
            let s = match (p.app, answering) {
                (false, _) => Status::NoApp(p.model.clone()),
                (true, true) => Status::On(p.model.clone()),
                (true, false) if p.at.elapsed() > Duration::from_secs(20) => Status::Silent(p.model.clone()),
                _ => Status::Opening(p.model.clone()),
            };
            // si hay más de uno, se muestra el que está pasando archivos
            if !matches!(now, Status::On(_)) {
                now = s;
            }
        }
        set(now);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn entiende_la_lista_de_adb() {
        let v = super::parse_devices("abc123\tdevice\nxyz\tunauthorized\n");
        assert_eq!(v, vec![("abc123".to_string(), "device".to_string()), ("xyz".to_string(), "unauthorized".to_string())]);
        assert!(super::parse_devices("").is_empty());
    }
}