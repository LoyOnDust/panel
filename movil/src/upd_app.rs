//! Actualizar desde la app: un toque baja la versión nueva acá adentro (con barra) y abre el instalador
//! de Android. El .apk queda siempre en el mismo archivo (Descargas/Panel) y se borra solo después.
//! También ofrece borrar los .apk viejos que quedaron en Descargas de cuando se bajaban con el navegador.
use crate::app::App;
use crate::i18n::{self, tf};
use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub struct UpdDl {
    pub tag: String,
    pub done: Arc<AtomicU64>,
    pub total: Arc<AtomicU64>,
    slot: Arc<Mutex<Option<Result<Vec<u8>, String>>>>,
    pub busy: bool,
    pub err: String,
    /// Ya se limpió el .apk de la actualización anterior (una vez por arranque).
    cleaned: bool,
    /// .apk viejos de Panel en Descargas (se buscan una vez) y si ya se tocó "borrar" una vez.
    pub old: Option<Vec<PathBuf>>,
    pub old_confirm: bool,
}

impl App {
    /// Un toque: baja el .apk y abre el instalador.
    pub fn update_start(&mut self, t: f64) {
        let Some(r) = self.update_available() else { return };
        if self.upd_dl.busy {
            return;
        }
        let ud = &mut self.upd_dl;
        ud.busy = true;
        ud.err.clear();
        ud.tag = r.tag.clone();
        ud.done.store(0, Ordering::Relaxed);
        ud.total.store(0, Ordering::Relaxed);
        let (done, total, slot, url) = (ud.done.clone(), ud.total.clone(), ud.slot.clone(), r.apk.clone());
        std::thread::spawn(move || {
            let res = (|| -> Result<Vec<u8>, String> {
                let resp = crate::net::agent().get(&url).call().map_err(|e| e.to_string())?;
                let len = resp.headers().get("content-length").and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
                total.store(len, Ordering::Relaxed);
                let mut rd = resp.into_body().into_reader();
                let mut out = Vec::with_capacity(len as usize);
                let mut buf = vec![0u8; 256 * 1024];
                loop {
                    let n = rd.read(&mut buf).map_err(|e| e.to_string())?;
                    if n == 0 {
                        break;
                    }
                    out.extend_from_slice(&buf[..n]);
                    done.fetch_add(n as u64, Ordering::Relaxed);
                }
                if len > 0 && (out.len() as u64) < len {
                    return Err(i18n::tr("La descarga se cortó, probá de nuevo").to_string());
                }
                Ok(out)
            })();
            if let Ok(mut s) = slot.lock() {
                *s = Some(res);
            }
        });
        let _ = t;
    }

    /// Cuánto va (0..1), mientras baja.
    pub fn update_progress(&self) -> Option<f32> {
        if !self.upd_dl.busy {
            return None;
        }
        let tot = self.upd_dl.total.load(Ordering::Relaxed);
        Some(if tot > 0 { (self.upd_dl.done.load(Ordering::Relaxed) as f32 / tot as f32).clamp(0.0, 1.0) } else { 0.0 })
    }

    pub fn update_tick(&mut self, ctx: &eframe::egui::Context, t: f64) {
        if !self.upd_dl.cleaned {
            self.upd_dl.cleaned = true;
            // si arrancó, la actualización ya está instalada: el .apk no hace falta
            crate::platform::clean_update();
        }
        if self.upd_dl.busy {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
        let got = self.upd_dl.slot.lock().ok().and_then(|mut s| s.take());
        let Some(res) = got else { return };
        self.upd_dl.busy = false;
        match res.and_then(|bytes| crate::platform::install_apk(&bytes)) {
            Ok(true) => {}
            Ok(false) => {
                // Android viejo: como antes, por el navegador
                if let Some(r) = self.update_available() {
                    let _ = crate::platform::open_url(&r.apk);
                }
            }
            Err(e) => {
                self.upd_dl.err = e.clone();
                self.toast(tf!("No se pudo actualizar: {e}", "Couldn't update: {e}"), t);
            }
        }
    }

    /// .apk de Panel que quedaron en Descargas (bajados con el navegador). Se buscan una vez.
    pub fn old_apks(&mut self) -> Vec<PathBuf> {
        if self.upd_dl.old.is_none() {
            let mut v = vec![];
            if crate::platform::can_read_files() {
                #[cfg(target_os = "android")]
                let dirs = [PathBuf::from("/storage/emulated/0/Download"), PathBuf::from("/storage/emulated/0/Download/Panel")];
                #[cfg(not(target_os = "android"))]
                let dirs = [crate::store::data_dir().join("Download"), crate::store::data_dir().join("Download").join("Panel")];
                for d in dirs {
                    let Ok(rd) = std::fs::read_dir(&d) else { continue };
                    for e in rd.flatten() {
                        let name = e.file_name().to_string_lossy().to_lowercase();
                        // Panel.apk, Panel (1).apk, Panel-0.3.0.apk… (no el de la actualización en curso)
                        if name.starts_with("panel") && name.ends_with(".apk") && name != "panel-actualizacion.apk" && e.path().is_file() {
                            v.push(e.path());
                        }
                    }
                }
            }
            self.upd_dl.old = Some(v);
        }
        self.upd_dl.old.clone().unwrap_or_default()
    }

    pub fn delete_old_apks(&mut self, t: f64) {
        let list = self.old_apks();
        let mut n = 0;
        for p in &list {
            if std::fs::remove_file(p).is_ok() {
                n += 1;
            }
        }
        self.upd_dl.old = None;
        self.upd_dl.old_confirm = false;
        self.toast(tf!("Listo: borré {} .apk viejos", "Done: deleted {} old .apk files", n), t);
    }
}
