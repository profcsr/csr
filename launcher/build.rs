//! Embeds the logo's icon (assets/brand/csr.ico) in csr.exe on Windows, and
//! tells the code whether Tako's logo (assets/brand/tako.png) is there to
//! bundle (`cfg(csr_tako_png)`; without it the button shows text only).
fn main() {
    println!("cargo:rerun-if-changed=assets/brand/csr.ico");
    // The folder, so adding or replacing the logo is noticed.
    println!("cargo:rerun-if-changed=assets/brand");
    println!("cargo:rustc-check-cfg=cfg(csr_tako_png)");
    if std::path::Path::new("assets/brand/tako.png").is_file() {
        println!("cargo:rustc-cfg=csr_tako_png");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // The exe's own imports are looked for in Windows' folder only
        // (LOAD_LIBRARY_SEARCH_SYSTEM32), never beside csr.exe.
        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
            println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
        }
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/brand/csr.ico");
        if let Err(e) = res.compile() {
            println!("cargo:warning=csr.exe icon not embedded: {e}");
        }
    }
}
