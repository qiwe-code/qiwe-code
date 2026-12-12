#[cfg(windows)]
fn main() {
    // Reserve space for nested workspace layouts on the main UI thread.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bin=qiwe=/STACK:8388608");
    }
    println!("cargo:rerun-if-changed=assets/icon.ico");
    winresource::WindowsResource::new()
        .set_icon("assets/icon.ico")
        .set("ProductName", "QIWE Code")
        .set("FileDescription", "QIWE Code")
        .compile()
        .expect("compile the Windows application icon");
}

#[cfg(not(windows))]
fn main() {}
