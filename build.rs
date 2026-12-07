//! Le pone el logo al .exe de Windows. Si falta la herramienta de recursos de Windows, compila igual
//! (el .exe queda sin ícono, pero la ventana lo muestra igual).
fn main() {
    println!("cargo:rerun-if-changed=assets/logo/panel.ico");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/logo/panel.ico");
        res.set("ProductName", "Panel");
        res.set("FileDescription", "Panel · lector de mangas");
        if let Err(e) = res.compile() {
            println!("cargo:warning=no se pudo poner el ícono al .exe: {e}");
        }
    }
}
