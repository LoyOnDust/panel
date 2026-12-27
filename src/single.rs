//! Un solo Panel abierto: si ya hay uno, abrirlo de nuevo trae ese al frente y el nuevo se cierra solo.
use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

/// La marca de "ya estoy abierto". La suelta el sistema al cerrarse Panel, aunque se cierre mal.
static MARK: Mutex<Option<File>> = Mutex::new(None);

fn pid_file(dir: &Path) -> PathBuf {
    dir.join("abierto.pid")
}

/// Toma la marca de `dir`: `None` si la tiene otro. Si no se puede ni crear, no hay que frenar a Panel.
fn take(dir: &Path) -> Option<Option<File>> {
    let _ = std::fs::create_dir_all(dir);
    let Ok(f) = File::options().create(true).write(true).truncate(false).open(dir.join("abierto.lock")) else { return Some(None) };
    match f.try_lock() {
        Err(TryLockError::WouldBlock) => None,
        _ => Some(Some(f)),
    }
}

fn keep(dir: &Path, f: Option<File>) -> bool {
    *MARK.lock().unwrap() = f;
    let _ = std::fs::write(pid_file(dir), std::process::id().to_string());
    true
}

/// Panel se está cerrando: el que abra ahora no tiene que traer al frente esta ventana, sino esperar.
pub fn closing() {
    let _ = std::fs::remove_file(pid_file(&crate::music::data_dir()));
}

/// `true` si este Panel tiene que seguir; `false` si ya había uno (y quedó al frente).
pub fn claim() -> bool {
    let dir = crate::music::data_dir();
    // el otro puede estar recién abriendo (todavía sin ventana) o terminando de cerrarse
    for _ in 0..150 {
        if let Some(f) = take(&dir) {
            return keep(&dir, f);
        }
        let pid = std::fs::read_to_string(pid_file(&dir)).ok().and_then(|s| s.trim().parse().ok());
        if pid.is_some_and(show) {
            // por si justo se estaba cerrando: si suelta la marca, abre este
            for _ in 0..15 {
                std::thread::sleep(Duration::from_millis(100));
                if let Some(f) = take(&dir) {
                    return keep(&dir, f);
                }
            }
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    true
}

/// Suelta la marca: al actualizarse, el Panel nuevo abre antes de que este termine de cerrarse.
pub fn release() {
    *MARK.lock().unwrap() = None;
}

/// Trae al frente la ventana del programa `pid`; `false` si todavía (o ya) no tiene.
#[cfg(windows)]
fn show(pid: u32) -> bool {
    use std::ffi::c_void;
    type Hwnd = *mut c_void;
    #[link(name = "user32")]
    extern "system" {
        fn EnumWindows(f: extern "system" fn(Hwnd, isize) -> i32, data: isize) -> i32;
        fn GetWindowThreadProcessId(w: Hwnd, pid: *mut u32) -> u32;
        fn IsWindowVisible(w: Hwnd) -> i32;
        fn GetWindow(w: Hwnd, what: u32) -> Hwnd;
        fn IsIconic(w: Hwnd) -> i32;
        fn ShowWindow(w: Hwnd, how: i32) -> i32;
        fn SetForegroundWindow(w: Hwnd) -> i32;
        fn GetWindowTextLengthW(w: Hwnd) -> i32;
        fn SetWindowPos(w: Hwnd, after: Hwnd, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
    }
    const GW_OWNER: u32 = 4;
    const SW_RESTORE: i32 = 9;
    const NO_MOVE_SIZE: u32 = 0x1 | 0x2;
    struct Find {
        pid: u32,
        found: Hwnd,
    }
    extern "system" fn each(w: Hwnd, data: isize) -> i32 {
        // SAFETY: `data` es el `Find` de abajo, vivo mientras dura EnumWindows
        unsafe {
            let find = &mut *(data as *mut Find);
            let mut pid = 0;
            GetWindowThreadProcessId(w, &mut pid);
            if pid == find.pid && IsWindowVisible(w) != 0 && GetWindow(w, GW_OWNER).is_null() && GetWindowTextLengthW(w) > 0 {
                find.found = w;
                return 0;
            }
            1
        }
    }
    let mut find = Find { pid, found: std::ptr::null_mut() };
    // SAFETY: llamadas comunes de Windows, con una ventana que acaba de aparecer en la lista
    unsafe {
        EnumWindows(each, &mut find as *mut Find as isize);
        if find.found.is_null() {
            return false;
        }
        // minimizada: vuelve como estaba (si estaba maximizada, maximizada)
        if IsIconic(find.found) != 0 {
            ShowWindow(find.found, SW_RESTORE);
        }
        // si Windows no le cede el teclado, igual queda arriba de las demás (encima de todo y enseguida normal)
        if SetForegroundWindow(find.found) == 0 {
            SetWindowPos(find.found, -1isize as Hwnd, 0, 0, 0, 0, NO_MOVE_SIZE);
            SetWindowPos(find.found, -2isize as Hwnd, 0, 0, 0, 0, NO_MOVE_SIZE);
        }
    }
    true
}

#[cfg(not(windows))]
fn show(_pid: u32) -> bool {
    true
}

#[cfg(test)]
mod tests {
    #[test]
    fn la_marca_es_de_uno_solo_y_se_suelta() {
        let dir = std::env::temp_dir().join(format!("panel-uno-{}", std::process::id()));
        let first = super::take(&dir).unwrap();
        assert!(first.is_some());
        assert!(super::take(&dir).is_none());
        drop(first);
        assert!(super::take(&dir).is_some_and(|f| f.is_some()));
        let _ = std::fs::remove_dir_all(&dir);
    }
}