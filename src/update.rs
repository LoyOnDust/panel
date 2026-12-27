//! Actualizador: se fija en GitHub si salió una versión nueva de Panel y, en Windows, la baja y
//! reemplaza el programa solo (en Android abre la descarga del .apk para instalarlo encima).
use std::sync::OnceLock;
use std::time::Duration;

const API_LIST: &str = "https://api.github.com/repos/LoyOnDust/panel/releases";

/// La versión de este Panel ("v0.2.1"). Solo la tienen las versiones publicadas (las arma GitHub con la
/// etiqueta); las de prueba (Actions › Artifacts o compiladas a mano) quedan vacías y no se actualizan solas.
pub fn current() -> &'static str {
    match option_env!("PANEL_TAG") {
        Some(v) if v.starts_with('v') => v,
        _ => "",
    }
}

/// "Panel v0.4.2", para mostrar en Ajustes.
pub fn label() -> String {
    format!("Panel {}", if current().is_empty() { crate::i18n::tr("de prueba") } else { current() })
}

/// La última versión publicada.
#[derive(Clone, Debug, Default)]
pub struct Release {
    pub tag: String,
    /// Descarga directa del Panel.exe y del Panel.apk (si están en la versión).
    pub exe: String,
    pub apk: String,
    /// La página de la versión (para leer qué cambió).
    pub page: String,
}

fn agent() -> &'static ureq::Agent {
    // aparte del de siempre: bajar el programa entero puede tardar más de 30 segundos
    static A: OnceLock<ureq::Agent> = OnceLock::new();
    A.get_or_init(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
        ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(900))).user_agent("Panel").build().into()
    })
}

/// Pregunta a GitHub cuál es la última versión publicada que ya tiene el archivo para este sistema
/// (el .apk en Android, el .exe en Windows). Una versión recién publicada tarda unos minutos en tener
/// sus archivos: mientras tanto se ofrece la anterior que sí los tiene (antes no aparecía nada).
pub fn latest() -> Result<Release, String> {
    let txt = agent()
        .get(&format!("{API_LIST}?per_page=10"))
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| e.to_string())?
        .body_mut()
        .read_to_string()
        .map_err(|e| e.to_string())?;
    let v: serde_json::Value = serde_json::from_str(&txt).map_err(|e| e.to_string())?;
    pick(&v).ok_or_else(|| "GitHub no tiene ninguna versión con archivos todavía".into())
}

/// De la lista de versiones de GitHub, la más nueva que ya trae el archivo de este sistema.
fn pick(list: &serde_json::Value) -> Option<Release> {
    let mut all: Vec<Release> = list
        .as_array()?
        .iter()
        .filter(|v| !v["draft"].as_bool().unwrap_or(false) && !v["prerelease"].as_bool().unwrap_or(false))
        .map(|v| {
            let mut r = Release { tag: v["tag_name"].as_str().unwrap_or_default().to_string(), page: v["html_url"].as_str().unwrap_or_default().to_string(), ..Default::default() };
            for a in v["assets"].as_array().into_iter().flatten() {
                let name = a["name"].as_str().unwrap_or_default().to_lowercase();
                let url = a["browser_download_url"].as_str().unwrap_or_default().to_string();
                if name.ends_with(".exe") {
                    r.exe = url;
                } else if name.ends_with(".apk") {
                    r.apk = url;
                }
            }
            r
        })
        .filter(|r| !r.tag.is_empty() && if cfg!(target_os = "android") { !r.apk.is_empty() } else { !r.exe.is_empty() })
        .collect();
    all.sort_by(|a, b| numbers(&b.tag).cmp(&numbers(&a.tag)));
    all.into_iter().next()
}

/// Cada cuánto se vuelve a preguntar mientras Panel está abierto.
pub const RECHECK: Duration = Duration::from_secs(20 * 60);

fn numbers(tag: &str) -> Vec<u64> {
    tag.trim_start_matches(['v', 'V']).split(|c: char| !c.is_ascii_digit()).filter(|x| !x.is_empty()).map(|x| x.parse().unwrap_or(0)).collect()
}

/// ¿`remote` es más nueva que la que tenés? (las de prueba nunca se dan por viejas)
pub fn is_newer(remote: &str, local: &str) -> bool {
    !local.is_empty() && numbers(remote) > numbers(local)
}

/// Baja el Panel.exe nuevo al lado del que está andando. Devuelve dónde quedó.
#[cfg(not(target_os = "android"))]
pub fn download_exe(url: &str, progress: &std::sync::atomic::AtomicU32) -> Result<std::path::PathBuf, String> {
    use std::io::{Read, Write};
    use std::sync::atomic::Ordering;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let new = exe.with_file_name("Panel.nuevo.exe");
    let mut resp = agent().get(url).call().map_err(|e| e.to_string())?;
    let total = resp.body().content_length().unwrap_or(0).max(1);
    let mut rd = resp.body_mut().as_reader();
    let mut f = std::fs::File::create(&new).map_err(|e| format!("no pude escribir al lado de Panel ({e})"))?;
    let (mut buf, mut got) = (vec![0u8; 256 * 1024], 0u64);
    loop {
        let n = rd.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        f.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        got += n as u64;
        progress.store(((got * 1000) / total).min(1000) as u32, Ordering::Relaxed);
    }
    drop(f);
    // un .exe de verdad empieza con "MZ" y pesa unos cuantos MB
    let head = std::fs::read(&new).map(|b| b.len() > 1_000_000 && b.starts_with(b"MZ")).unwrap_or(false);
    if !head {
        let _ = std::fs::remove_file(&new);
        return Err("la descarga vino incompleta".into());
    }
    Ok(new)
}

/// Cambia el Panel que está andando por el nuevo y lo abre (este se cierra después).
/// Windows no deja pisar un programa abierto, pero sí cambiarle el nombre: el viejo queda como
/// Panel.viejo.exe y se borra la próxima vez que abre Panel.
#[cfg(not(target_os = "android"))]
pub fn swap_and_restart(new: &std::path::Path, before: impl Fn()) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let old = exe.with_file_name("Panel.viejo.exe");
    let _ = std::fs::remove_file(&old);
    std::fs::rename(&exe, &old).map_err(|e| format!("no pude reemplazar Panel ({e})"))?;
    if let Err(e) = std::fs::rename(new, &exe) {
        let _ = std::fs::rename(&old, &exe);
        return Err(format!("no pude reemplazar Panel ({e})"));
    }
    before();
    std::process::Command::new(&exe).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

/// Borra lo que quedó de una actualización anterior.
#[cfg(not(target_os = "android"))]
pub fn cleanup() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::remove_file(exe.with_file_name("Panel.viejo.exe"));
        let _ = std::fs::remove_file(exe.with_file_name("Panel.nuevo.exe"));
    }
}

#[cfg(test)]
mod tests {
    use super::{is_newer, pick};

    #[test]
    fn elige_la_que_tiene_archivos() {
        let v: serde_json::Value = serde_json::from_str(r#"[
            {"tag_name":"v0.2.7","html_url":"p7","assets":[]},
            {"tag_name":"v0.2.6","html_url":"p6","assets":[{"name":"Panel.apk","browser_download_url":"a6"},{"name":"Panel.exe","browser_download_url":"e6"}]},
            {"tag_name":"v0.2.5","html_url":"p5","assets":[{"name":"Panel.apk","browser_download_url":"a5"},{"name":"Panel.exe","browser_download_url":"e5"}]}
        ]"#).unwrap();
        let r = pick(&v).unwrap();
        assert_eq!(r.tag, "v0.2.6");
        assert!(is_newer(&r.tag, "v0.2.3"));
    }

    #[test]
    fn compara_versiones() {
        assert!(is_newer("v0.2.1", "v0.2.0"));
        assert!(is_newer("v0.10.0", "v0.9.9"));
        assert!(!is_newer("v0.2.0", "v0.2.0"));
        assert!(!is_newer("v0.1.9", "v0.2.0"));
        // una versión de prueba no se actualiza sola
        assert!(!is_newer("v9.0.0", ""));
    }
}
