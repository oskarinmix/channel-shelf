//! Gives the Windows executable, and with it every window, the app icon.

fn main() {
    println!("cargo:rerun-if-changed=../../assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && let Err(error) = winresource::WindowsResource::new()
            .set_icon("../../assets/icon.ico")
            .set("ProductName", "Channel Shelf")
            .set("FileDescription", "Channel Shelf")
            .compile()
    {
        println!("cargo:warning=the executable has no icon: {error}");
    }
}
