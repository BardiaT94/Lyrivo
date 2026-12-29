//! For Windows: the icon and the version of `lyrivo.exe`, for Explorer and the taskbar.

fn main() {
    println!("cargo:rerun-if-changed=assets/icon/lyrivo.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut r = winresource::WindowsResource::new();
    r.set_icon("assets/icon/lyrivo.ico").set("ProductName", "Lyrivo").set("FileDescription", "Lyrivo");
    if let Err(e) = r.compile() {
        println!("cargo:warning=lyrivo.exe gets no icon: {e}");
    }
}
