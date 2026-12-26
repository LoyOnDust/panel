//! Lo que necesita el lector de .cbr (unrar, que está en C++) para compilar en Android.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("android") {
        return;
    }
    // la biblioteca de C++ va adentro de Panel (así el .apk no tiene que llevar otra aparte)
    println!("cargo:rustc-link-lib=c++_static");
    println!("cargo:rustc-link-lib=c++abi");
    // unrar pide "pthread" por separado, y en Android eso ya es parte de la libc: se le da un archivo que dice eso
    let out = std::env::var("OUT_DIR").unwrap();
    std::fs::write(std::path::Path::new(&out).join("libpthread.a"), "INPUT(-lc)").unwrap();
    println!("cargo:rustc-link-search=native={out}");
}