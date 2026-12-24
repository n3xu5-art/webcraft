//! Windows only: puts WebCraft's icon and its version details into `webcraft.exe`. Explorer shows them, and ArtCraft Launcher installs a
//! download only when the program's ProductVersion is the release's version.
//!
//! With no resource compiler it warns and the build goes on; `packaging/windows/package.ps1` refuses a program without them.

fn main() {
    const ICON: &str = "../../assets/icon/webcraft.ico";
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={ICON}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // The version comes from Cargo.toml, as `--version` does.
    let mut resource = winresource::WindowsResource::new();
    resource
        .set_icon(ICON)
        .set("ProductName", "WebCraft")
        .set("FileDescription", "WebCraft")
        .set("CompanyName", "n3xu5")
        .set("LegalCopyright", "Copyright (c) 2026 the WebCraft contributors. MIT OR Apache-2.0.")
        .set("OriginalFilename", "webcraft.exe")
        .set("InternalName", "webcraft");
    if let Err(error) = resource.compile() {
        println!("cargo:warning=webcraft.exe has no icon or version details: {error}");
    }
}
