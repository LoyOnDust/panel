//! Lo que en Android se hace distinto: abrir un link en el navegador y mostrar el teclado.

/// Abre una dirección en el navegador del teléfono.
pub fn open_url(url: &str) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        android::open_url(url).map_err(|e| {
            log::warn!("no pude abrir {url}: {e}");
            e
        })
    }
    #[cfg(not(target_os = "android"))]
    {
        crate::net::open_browser(url);
        Ok(())
    }
}

/// ¿La conexión es de datos (se cobra por lo que bajás)? En la compu, nunca.
pub fn metered() -> bool {
    #[cfg(target_os = "android")]
    {
        android::metered().unwrap_or(true)
    }
    #[cfg(not(target_os = "android"))]
    false
}

/// Lo que tapa la barra del sistema de abajo (los botones ◁ ○ □ de Android), en píxeles.
/// Con gestos es poquito; en la compu, nada. Se pregunta cada tanto, no en cada cuadro.
pub fn bottom_inset_px() -> f32 {
    #[cfg(target_os = "android")]
    {
        use std::sync::Mutex;
        static CACHE: Mutex<Option<(std::time::Instant, f32)>> = Mutex::new(None);
        let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, v)) = *c {
            if at.elapsed().as_millis() < 1000 {
                return v;
            }
        }
        let v = android::bottom_inset().unwrap_or(0).max(android::bottom_inset_by_mode().unwrap_or(0)) as f32;
        *c = Some((std::time::Instant::now(), v));
        v
    }
    #[cfg(not(target_os = "android"))]
    0.0
}

/// ¿Panel puede leer tus archivos? (Android 11+: "acceso a todos los archivos"; en la compu siempre)
pub fn can_read_files() -> bool {
    #[cfg(target_os = "android")]
    {
        android::can_read_files().unwrap_or(false)
    }
    #[cfg(not(target_os = "android"))]
    true
}

/// Abre la pantalla de Android donde se da el permiso de archivos a Panel.
pub fn ask_files_permission() -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        android::ask_files_permission()
    }
    #[cfg(not(target_os = "android"))]
    Ok(())
}

/// El texto copiado en el portapapeles del teléfono (en la compu: nada, ahí se pega con Ctrl+V).
pub fn clipboard_text() -> Option<String> {
    #[cfg(target_os = "android")]
    {
        android::clipboard_text().map_err(|e| log::warn!("portapapeles: {e}")).ok().flatten()
    }
    #[cfg(not(target_os = "android"))]
    None
}

/// El link con el que se abrió Panel (el QR de la PC: panel://vincular?…). En la compu, PANEL_LINK.
pub fn launch_link() -> Option<String> {
    #[cfg(target_os = "android")]
    {
        android::launch_link().map_err(|e| log::warn!("link: {e}")).ok().flatten()
    }
    #[cfg(not(target_os = "android"))]
    std::env::var("PANEL_LINK").ok()
}

/// Instala la versión nueva: guarda el .apk en Descargas/Panel (siempre el mismo archivo, pisando el
/// anterior) y abre el instalador de Android. Ok(false) si este Android es muy viejo para hacerlo así.
pub fn install_apk(bytes: &[u8]) -> Result<bool, String> {
    #[cfg(target_os = "android")]
    {
        android::clean_update();
        android::install_apk(bytes)
    }
    #[cfg(not(target_os = "android"))]
    {
        let p = crate::store::data_dir().join("Panel-actualizacion.apk");
        std::fs::write(&p, bytes).map_err(|e| e.to_string())?;
        Ok(true)
    }
}

/// Borra el .apk de la última actualización (ya está instalada: no hace falta guardarlo).
pub fn clean_update() {
    #[cfg(target_os = "android")]
    android::clean_update();
}

/// Copia texto al portapapeles del teléfono (en la compu: nada, ahí copia egui).
pub fn set_clipboard(text: &str) -> bool {
    #[cfg(target_os = "android")]
    {
        android::set_clipboard(text).map_err(|e| log::warn!("copiar: {e}")).is_ok()
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = text;
        false
    }
}

/// La app de Android (para cosas que tienen que pasar en el hilo de la pantalla).
#[cfg(target_os = "android")]
pub static ANDROID_APP: std::sync::OnceLock<winit::platform::android::activity::AndroidApp> = std::sync::OnceLock::new();

/// Que la pantalla no se apague (mientras trae archivos de la PC). En la compu no hace nada.
///
/// Ojo: con android-activity 0.6.1 esto trababa Panel para siempre ("Panel no responde") justo al empezar a
/// traer archivos: pedía el candado de la app para escribir mientras el dibujo ya lo tenía para leer. La 0.6.2
/// lo arregla; por eso Cargo.toml la pide como mínimo.
pub fn keep_screen_on(on: bool) {
    #[cfg(target_os = "android")]
    {
        use winit::platform::android::activity::WindowManagerFlags as F;
        if let Some(app) = ANDROID_APP.get() {
            if on {
                app.set_window_flags(F::KEEP_SCREEN_ON, F::empty());
            } else {
                app.set_window_flags(F::empty(), F::KEEP_SCREEN_ON);
            }
        }
    }
    #[cfg(not(target_os = "android"))]
    let _ = on;
}

/// Muestra o esconde el teclado en pantalla (en la compu no hace nada).
pub fn keyboard(show: bool) {
    #[cfg(target_os = "android")]
    {
        if let Err(e) = android::keyboard(show) {
            log::warn!("teclado: {e}");
        }
    }
    #[cfg(not(target_os = "android"))]
    let _ = show;
}

#[cfg(target_os = "android")]
mod android {
    use jni::objects::{JObject, JValue};
    use jni::JavaVM;

    fn with_env<R>(f: impl FnOnce(&mut jni::JNIEnv, &JObject) -> jni::errors::Result<R>) -> Result<R, String> {
        let ctx = ndk_context::android_context();
        // SAFETY: el puntero lo da el sistema y vive mientras viva la app
        let vm = unsafe { JavaVM::from_raw(ctx.vm().cast()) }.map_err(|e| e.to_string())?;
        let mut env = vm.attach_current_thread().map_err(|e| e.to_string())?;
        // La actividad (la ventana): desde android-activity 0.6.1 el contexto de arriba es la aplicación, que no
        // tiene ventana ni link de arranque (por eso no andaba abrir Panel con el QR).
        let raw = super::ANDROID_APP.get().map(|a| a.activity_as_ptr()).filter(|p| !p.is_null()).unwrap_or(ctx.context());
        // SAFETY: es la actividad de la app
        let activity = unsafe { JObject::from_raw(raw.cast()) };
        let r = f(&mut env, &activity).map_err(|e| e.to_string());
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
        }
        r
    }

    pub fn open_url(url: &str) -> Result<(), String> {
        with_env(|env, activity| {
            let jurl = env.new_string(url)?;
            let uri = env.call_static_method("android/net/Uri", "parse", "(Ljava/lang/String;)Landroid/net/Uri;", &[JValue::Object(&jurl)])?.l()?;
            let action = env.new_string("android.intent.action.VIEW")?;
            let intent = env.new_object("android/content/Intent", "(Ljava/lang/String;Landroid/net/Uri;)V", &[JValue::Object(&action), JValue::Object(&uri)])?;
            // FLAG_ACTIVITY_NEW_TASK: el navegador abre como app aparte
            env.call_method(&intent, "addFlags", "(I)Landroid/content/Intent;", &[JValue::Int(0x1000_0000)])?;
            env.call_method(activity, "startActivity", "(Landroid/content/Intent;)V", &[JValue::Object(&intent)])?;
            Ok(())
        })
    }

    pub fn keyboard(show: bool) -> Result<(), String> {
        with_env(|env, activity| {
            let name = env.new_string("input_method")?;
            let imm = env.call_method(activity, "getSystemService", "(Ljava/lang/String;)Ljava/lang/Object;", &[JValue::Object(&name)])?.l()?;
            let window = env.call_method(activity, "getWindow", "()Landroid/view/Window;", &[])?.l()?;
            let view = env.call_method(&window, "getDecorView", "()Landroid/view/View;", &[])?.l()?;
            if show {
                // NativeActivity no tiene un campo de texto propio: se pide el teclado "a la fuerza" (SHOW_FORCED = 2)
                env.call_method(&imm, "toggleSoftInput", "(II)V", &[JValue::Int(2), JValue::Int(0)])?;
            } else {
                let token = env.call_method(&view, "getWindowToken", "()Landroid/os/IBinder;", &[])?.l()?;
                env.call_method(&imm, "hideSoftInputFromWindow", "(Landroid/os/IBinder;I)Z", &[JValue::Object(&token), JValue::Int(0)])?;
            }
            Ok(())
        })
    }

    pub fn set_clipboard(text: &str) -> Result<(), String> {
        with_env(|env, activity| {
            let name = env.new_string("clipboard")?;
            let cm = env.call_method(activity, "getSystemService", "(Ljava/lang/String;)Ljava/lang/Object;", &[JValue::Object(&name)])?.l()?;
            let label = env.new_string("Panel")?;
            let txt = env.new_string(text)?;
            let clip = env.call_static_method("android/content/ClipData", "newPlainText", "(Ljava/lang/CharSequence;Ljava/lang/CharSequence;)Landroid/content/ClipData;", &[JValue::Object(&label), JValue::Object(&txt)])?.l()?;
            env.call_method(&cm, "setPrimaryClip", "(Landroid/content/ClipData;)V", &[JValue::Object(&clip)])?;
            Ok(())
        })
    }

    pub fn clipboard_text() -> Result<Option<String>, String> {
        with_env(|env, activity| {
            let name = env.new_string("clipboard")?;
            let cm = env.call_method(activity, "getSystemService", "(Ljava/lang/String;)Ljava/lang/Object;", &[JValue::Object(&name)])?.l()?;
            let clip = env.call_method(&cm, "getPrimaryClip", "()Landroid/content/ClipData;", &[])?.l()?;
            if clip.is_null() {
                return Ok(None);
            }
            let n = env.call_method(&clip, "getItemCount", "()I", &[])?.i()?;
            if n < 1 {
                return Ok(None);
            }
            let item = env.call_method(&clip, "getItemAt", "(I)Landroid/content/ClipData$Item;", &[JValue::Int(0)])?.l()?;
            let cs = env.call_method(&item, "coerceToText", "(Landroid/content/Context;)Ljava/lang/CharSequence;", &[JValue::Object(activity)])?.l()?;
            if cs.is_null() {
                return Ok(None);
            }
            let st = env.call_method(&cs, "toString", "()Ljava/lang/String;", &[])?.l()?;
            let st = jni::objects::JString::from(st);
            let text: String = env.get_string(&st)?.into();
            Ok(Some(text))
        })
    }

    pub fn launch_link() -> Result<Option<String>, String> {
        with_env(|env, activity| {
            let intent = env.call_method(activity, "getIntent", "()Landroid/content/Intent;", &[])?.l()?;
            if intent.is_null() {
                return Ok(None);
            }
            let s = env.call_method(&intent, "getDataString", "()Ljava/lang/String;", &[])?.l()?;
            if s.is_null() {
                return Ok(None);
            }
            let s = jni::objects::JString::from(s);
            let text: String = env.get_string(&s)?.into();
            Ok(Some(text))
        })
    }

    const APK_NAME: &str = "Panel-actualizacion.apk";
    const APK_MIME: &str = "application/vnd.android.package-archive";

    pub fn clean_update() {
        let r = with_env(|env, activity| {
            let sdk = env.get_static_field("android/os/Build$VERSION", "SDK_INT", "I")?.i()?;
            if sdk < 29 {
                return Ok(());
            }
            let resolver = env.call_method(activity, "getContentResolver", "()Landroid/content/ContentResolver;", &[])?.l()?;
            let coll = env.get_static_field("android/provider/MediaStore$Downloads", "EXTERNAL_CONTENT_URI", "Landroid/net/Uri;")?.l()?;
            let sel = env.new_string("_display_name=?")?;
            let name = env.new_string(APK_NAME)?;
            let args = env.new_object_array(1, "java/lang/String", &name)?;
            env.call_method(&resolver, "delete", "(Landroid/net/Uri;Ljava/lang/String;[Ljava/lang/String;)I", &[JValue::Object(&coll), JValue::Object(&sel), JValue::Object(&args)])?;
            Ok(())
        });
        if let Err(e) = r {
            log::warn!("limpiar actualización: {e}");
        }
    }

    pub fn install_apk(bytes: &[u8]) -> Result<bool, String> {
        with_env(|env, activity| {
            let sdk = env.get_static_field("android/os/Build$VERSION", "SDK_INT", "I")?.i()?;
            if sdk < 29 {
                return Ok(false);
            }
            let resolver = env.call_method(activity, "getContentResolver", "()Landroid/content/ContentResolver;", &[])?.l()?;
            let coll = env.get_static_field("android/provider/MediaStore$Downloads", "EXTERNAL_CONTENT_URI", "Landroid/net/Uri;")?.l()?;
            let cv = env.new_object("android/content/ContentValues", "()V", &[])?;
            for (k, v) in [("_display_name", APK_NAME), ("mime_type", APK_MIME), ("relative_path", "Download/Panel")] {
                let (k, v) = (env.new_string(k)?, env.new_string(v)?);
                env.call_method(&cv, "put", "(Ljava/lang/String;Ljava/lang/String;)V", &[JValue::Object(&k), JValue::Object(&v)])?;
            }
            let uri = env.call_method(&resolver, "insert", "(Landroid/net/Uri;Landroid/content/ContentValues;)Landroid/net/Uri;", &[JValue::Object(&coll), JValue::Object(&cv)])?.l()?;
            if uri.is_null() {
                return Ok(false);
            }
            let os = env.call_method(&resolver, "openOutputStream", "(Landroid/net/Uri;)Ljava/io/OutputStream;", &[JValue::Object(&uri)])?.l()?;
            for chunk in bytes.chunks(1 << 20) {
                let arr = env.byte_array_from_slice(chunk)?;
                env.call_method(&os, "write", "([B)V", &[JValue::Object(&arr)])?;
                env.delete_local_ref(arr)?;
            }
            env.call_method(&os, "close", "()V", &[])?;
            let action = env.new_string("android.intent.action.VIEW")?;
            let intent = env.new_object("android/content/Intent", "(Ljava/lang/String;)V", &[JValue::Object(&action)])?;
            let mime = env.new_string(APK_MIME)?;
            env.call_method(&intent, "setDataAndType", "(Landroid/net/Uri;Ljava/lang/String;)Landroid/content/Intent;", &[JValue::Object(&uri), JValue::Object(&mime)])?;
            // NEW_TASK | GRANT_READ_URI_PERMISSION: el instalador puede leer el archivo
            env.call_method(&intent, "addFlags", "(I)Landroid/content/Intent;", &[JValue::Int(0x1000_0000 | 0x1)])?;
            env.call_method(activity, "startActivity", "(Landroid/content/Intent;)V", &[JValue::Object(&intent)])?;
            Ok(true)
        })
    }

    pub fn can_read_files() -> Result<bool, String> {
        with_env(|env, _| {
            let sdk = env.get_static_field("android/os/Build$VERSION", "SDK_INT", "I")?.i()?;
            if sdk < 30 {
                // antes de Android 11 alcanza con el permiso común (lo pide el sistema al instalar en los viejos)
                return Ok(true);
            }
            env.call_static_method("android/os/Environment", "isExternalStorageManager", "()Z", &[])?.z()
        })
    }

    pub fn ask_files_permission() -> Result<(), String> {
        with_env(|env, activity| {
            let pkg = env.call_method(activity, "getPackageName", "()Ljava/lang/String;", &[])?.l()?;
            let pkg = jni::objects::JString::from(pkg);
            let pkg: String = env.get_string(&pkg)?.into();
            let uri_s = env.new_string(format!("package:{pkg}"))?;
            let uri = env.call_static_method("android/net/Uri", "parse", "(Ljava/lang/String;)Landroid/net/Uri;", &[JValue::Object(&uri_s)])?.l()?;
            let action = env.new_string("android.settings.MANAGE_APP_ALL_FILES_ACCESS_PERMISSION")?;
            let intent = env.new_object("android/content/Intent", "(Ljava/lang/String;Landroid/net/Uri;)V", &[JValue::Object(&action), JValue::Object(&uri)])?;
            env.call_method(&intent, "addFlags", "(I)Landroid/content/Intent;", &[JValue::Int(0x1000_0000)])?;
            env.call_method(activity, "startActivity", "(Landroid/content/Intent;)V", &[JValue::Object(&intent)])?;
            Ok(())
        })
    }

    pub fn bottom_inset() -> Result<i32, String> {
        with_env(|env, activity| {
            let window = env.call_method(activity, "getWindow", "()Landroid/view/Window;", &[])?.l()?;
            let decor = env.call_method(&window, "getDecorView", "()Landroid/view/View;", &[])?.l()?;
            // lo que se ve de verdad (sin las barras del sistema) contra el alto de la ventana:
            // anda aunque la app dibuje por debajo de las barras (ahí los "insets" dan 0)
            let rect = env.new_object("android/graphics/Rect", "()V", &[])?;
            env.call_method(&decor, "getWindowVisibleDisplayFrame", "(Landroid/graphics/Rect;)V", &[JValue::Object(&rect)])?;
            let visible_bottom = env.get_field(&rect, "bottom", "I")?.i()?;
            let mut loc = [0i32; 2];
            let arr = env.new_int_array(2)?;
            env.call_method(&decor, "getLocationOnScreen", "([I)V", &[JValue::Object(&arr)])?;
            env.get_int_array_region(&arr, 0, &mut loc)?;
            let height = env.call_method(&decor, "getHeight", "()I", &[])?.i()?;
            let by_frame = (loc[1] + height - visible_bottom).max(0);
            // y por las dudas, lo que dicen los insets (si la app no está por debajo de las barras)
            let insets = env.call_method(&decor, "getRootWindowInsets", "()Landroid/view/WindowInsets;", &[])?.l()?;
            let by_insets = if insets.as_raw().is_null() { 0 } else { env.call_method(&insets, "getSystemWindowInsetBottom", "()I", &[])?.i()? };
            Ok(by_frame.max(by_insets))
        })
    }

    /// Lo que dice el sistema: si no hay gestos, la barra de botones mide "navigation_bar_height".
    /// (aparte: si lo otro falla, esto igual cuenta)
    pub fn bottom_inset_by_mode() -> Result<i32, String> {
        with_env(|env, activity| nav_buttons_height(env, activity))
    }

    /// Alto de la barra de botones de Android (◁ ○ □), o 0 si se usan gestos.
    fn nav_buttons_height(env: &mut jni::JNIEnv, activity: &JObject) -> jni::errors::Result<i32> {
        let resolver = env.call_method(activity, "getContentResolver", "()Landroid/content/ContentResolver;", &[])?.l()?;
        // Android: 0 = tres botones, 1 = dos botones, 2 = gestos
        let key = env.new_string("navigation_mode")?;
        let mode = env.call_static_method("android/provider/Settings$Secure", "getInt", "(Landroid/content/ContentResolver;Ljava/lang/String;I)I", &[JValue::Object(&resolver), JValue::Object(&key), JValue::Int(0)])?.i()?;
        // Xiaomi (MIUI / HyperOS): 1 = gestos de pantalla completa
        let key = env.new_string("force_fsg_nav_bar")?;
        let fsg = env.call_static_method("android/provider/Settings$Global", "getInt", "(Landroid/content/ContentResolver;Ljava/lang/String;I)I", &[JValue::Object(&resolver), JValue::Object(&key), JValue::Int(0)])?.i()?;
        if mode == 2 || fsg == 1 {
            return Ok(0);
        }
        let res = env.call_method(activity, "getResources", "()Landroid/content/res/Resources;", &[])?.l()?;
        let (name, kind, pkg) = (env.new_string("navigation_bar_height")?, env.new_string("dimen")?, env.new_string("android")?);
        let id = env.call_method(&res, "getIdentifier", "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)I", &[JValue::Object(&name), JValue::Object(&kind), JValue::Object(&pkg)])?.i()?;
        if id == 0 {
            return Ok(0);
        }
        env.call_method(&res, "getDimensionPixelSize", "(I)I", &[JValue::Int(id)])?.i()
    }

    pub fn metered() -> Result<bool, String> {
        with_env(|env, activity| {
            let name = env.new_string("connectivity")?;
            let cm = env.call_method(activity, "getSystemService", "(Ljava/lang/String;)Ljava/lang/Object;", &[JValue::Object(&name)])?.l()?;
            env.call_method(&cm, "isActiveNetworkMetered", "()Z", &[])?.z()
        })
    }
}
