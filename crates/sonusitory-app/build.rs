// Embeds the icon in the Windows executable (Explorer, taskbar pins, shortcuts).
fn main() {
    println!("cargo:rerun-if-changed=assets/brand/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("assets/brand/icon.ico")
            .compile()
            .expect("embed the Windows icon");
    }
}
