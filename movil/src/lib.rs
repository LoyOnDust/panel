#![allow(deprecated)]
//! Panel para Android: el lector de mangas en el teléfono.
//!
//! Reusa lo de la compu que no depende de Windows: la red y AniList (`net.rs`), las fuentes de manga
//! instalables (`sources.rs`) y el estilo (`theme.rs`). Las pantallas son propias, pensadas para el dedo:
//! inicio, explorar, buscar, ficha, el lector (solo la hoja) y ajustes. Sin música: en el teléfono ya
//! están las apps de música.

#[path = "../../src/i18n.rs"]
pub mod i18n;
#[path = "../../src/update.rs"]
pub mod update;
#[path = "../../src/net.rs"]
pub mod net;
#[path = "../../src/sources.rs"]
pub mod sources;
#[path = "../../src/theme.rs"]
pub mod theme;
#[path = "../../src/pdf.rs"]
pub mod pdf;
#[path = "../../src/sync.rs"]
pub mod sync;

pub mod local;
pub mod offline;

pub mod app;
pub mod jobs;
pub mod platform;
pub mod store;
pub mod sync_app;
pub mod upd_app;
pub mod ui;

/// Arranque en Android (lo llama el sistema).
#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    android_logger::init_once(android_logger::Config::default().with_max_level(log::LevelFilter::Info).with_tag("panel"));
    // todo lo de Panel vive en la carpeta privada de la app
    if let Some(p) = app.internal_data_path() {
        // SAFETY: todavía no hay otros hilos
        unsafe { std::env::set_var("APPDATA", &p) };
    }
    let _ = platform::ANDROID_APP.set(app.clone());
    let options = eframe::NativeOptions { android_app: Some(app), ..Default::default() };
    let _ = eframe::run_native("Panel", options, Box::new(|cc| Ok(Box::new(app::App::new(cc)))));
}

/// Vista previa en la compu: una ventana del tamaño de un teléfono.
#[cfg(not(target_os = "android"))]
pub fn run_preview() {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default().with_inner_size([390.0, 844.0]).with_title("Panel · vista de teléfono"),
        ..Default::default()
    };
    let _ = eframe::run_native("Panel móvil", options, Box::new(|cc| Ok(Box::new(app::App::new(cc)))));
}
