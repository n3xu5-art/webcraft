//! Opening an address in the person's own browser (WC-16g): n3xu5's sign-in, and the page where an owner makes a version live.
//!
//! `craft-update`'s `process::open` does the same job, but it is in a crate that brings `semver`, `tempfile`, `rustix` and more into
//! the build for one function, so the same openers are run directly: `explorer.exe` on Windows, `open` on macOS, and `xdg-open` (through
//! `flatpak-spawn --host` inside a Flatpak sandbox) elsewhere. The address is one separate argument; no shell is involved, and only an
//! `http://` or `https://` address is accepted, so it can never be read as an option or a file.
//!
//! Only the editor window and a sign-in it started call this. No command-line or agent path does (a test reads the sources).

use std::process::{Command, Stdio};

/// Opens `url` with the system's default handler. `Err` is a sentence for a person.
pub fn open(url: &str) -> Result<(), String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) || url.chars().any(|c| c.is_control() || c.is_whitespace()) || url.len() > 4096 {
        return Err("WebCraft only opens plain web addresses in the browser.".to_owned());
    }
    let mut command = if cfg!(target_os = "macos") {
        Command::new("open")
    } else if cfg!(windows) {
        Command::new("explorer.exe")
    } else if std::env::var_os("FLATPAK_ID").is_some() || std::path::Path::new("/.flatpak-info").exists() {
        let mut c = Command::new("flatpak-spawn");
        c.arg("--host").arg("xdg-open");
        c
    } else {
        Command::new("xdg-open")
    };
    command.arg(url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let mut child = command.spawn().map_err(|_| "WebCraft couldn't open your browser. Open it yourself and try again.".to_owned())?;
    // The opener is waited for on a thread of its own so it doesn't stay a zombie; nothing reads its answer.
    let _ = std::thread::Builder::new().name("webcraft-browser".to_owned()).spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}
