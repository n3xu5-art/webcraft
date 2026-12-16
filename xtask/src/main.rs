//! `cargo xtask ci`: the gate. Formatting, lints with warnings as errors, every test, then the catalogue's
//! records re-checked with no browser. `cargo xtask rate [id…]`: rates catalogue entries in headless Chromium
//! and writes their records (`docs/design.md` §15.3). `cargo xtask version [set V]`: prints or sets the workspace version, the one the
//! suite's shared release workflow sets for a version override.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

mod cycle;

use webcraft_rate::catalogue::{self, Kind, catalogue_dir};
use webcraft_rate::driver::Tools;
use webcraft_rate::record;
use webcraft_rate::run::{rate_entry, recheck};

fn run(args: &[&str]) -> bool {
    eprintln!("xtask: cargo {}", args.join(" "));
    matches!(Command::new(env!("CARGO")).args(args).status(), Ok(s) if s.success())
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("ci") => ci(),
        Some("check-wasm") => check_wasm(),
        Some("rate") => rate(&args.collect::<Vec<_>>()),
        Some("version") => version(&args.collect::<Vec<_>>()),
        Some("cycle") => cycle_cmd(args.next().as_deref()),
        _ => {
            eprintln!(
                "usage: cargo xtask ci | cargo xtask check-wasm | cargo xtask rate [--third-party] [id…] | cargo xtask version [set VERSION] | cargo xtask cycle [pr-body]"
            );
            ExitCode::from(2)
        }
    }
}

/// The `version` under `[workspace.package]` in a root `Cargo.toml`, if it has one.
fn workspace_version(manifest: &str) -> Option<String> {
    let mut in_package = false;
    for line in manifest.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_package = line == "[workspace.package]";
        } else if in_package && let Some(rest) = line.strip_prefix("version") {
            let value = rest.trim_start().strip_prefix('=')?.trim();
            return Some(value.trim_matches('"').to_owned());
        }
    }
    None
}

/// The manifest with `[workspace.package] version` set to `new`; `None` when it has no such line.
fn with_workspace_version(manifest: &str, new: &str) -> Option<String> {
    let mut in_package = false;
    let mut done = false;
    let mut out = String::with_capacity(manifest.len() + 16);
    for line in manifest.split_inclusive('\n') {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_package = trimmed == "[workspace.package]";
        }
        if in_package && !done && trimmed.starts_with("version") && trimmed["version".len()..].trim_start().starts_with('=') {
            out.push_str(&format!("version = \"{new}\"\n"));
            done = true;
        } else {
            out.push_str(line);
        }
    }
    done.then_some(out)
}

/// A version the release workflow could name: digits, letters, dots and hyphens, starting with a digit, with `X.Y.Z` first.
fn is_version(text: &str) -> bool {
    let core = text.split('-').next().unwrap_or("");
    let parts: Vec<&str> = core.split('.').collect();
    text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        && parts.len() == 3
        && parts.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

/// `cargo xtask version` prints the workspace version; `cargo xtask version set V` writes it to the root `Cargo.toml` and brings
/// `Cargo.lock` along (offline), so a build with `--locked` still passes.
fn version(args: &[String]) -> ExitCode {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let path = root.join("Cargo.toml");
    let manifest = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) => {
            eprintln!("xtask: {}: {e}", path.display());
            return ExitCode::FAILURE;
        }
    };
    match args {
        [] => match workspace_version(&manifest) {
            Some(v) => {
                println!("{v}");
                ExitCode::SUCCESS
            }
            None => {
                eprintln!("xtask: no [workspace.package] version in {}", path.display());
                ExitCode::FAILURE
            }
        },
        [set, new] if set == "set" && is_version(new) => {
            let Some(text) = with_workspace_version(&manifest, new) else {
                eprintln!("xtask: no [workspace.package] version in {}", path.display());
                return ExitCode::FAILURE;
            };
            if let Err(e) = std::fs::write(&path, text) {
                eprintln!("xtask: {}: {e}", path.display());
                return ExitCode::FAILURE;
            }
            if run(&["update", "--workspace", "--offline"]) { ExitCode::SUCCESS } else { ExitCode::FAILURE }
        }
        _ => {
            eprintln!("usage: cargo xtask version | cargo xtask version set X.Y.Z[-pre]");
            ExitCode::from(2)
        }
    }
}

/// Crates that reach a network, which the sidecar's core must never depend on (`docs/design.md` §28.1).
const NETWORK_CRATES: [&str; 22] = [
    "tokio",
    "mio",
    "socket2",
    "hyper",
    "h2",
    "h3",
    "quinn",
    "axum",
    "reqwest",
    "ureq",
    "isahc",
    "curl",
    "rustls",
    "openssl",
    "native-tls",
    "tungstenite",
    "openidconnect",
    "sqlx",
    "async-std",
    "smol",
    "hickory-resolver",
    "trust-dns-resolver",
];
/// What may depend on the sidecar's core: itself, and the sidecar's own app when there is one.
const MAY_HOLD_OFFLINE: [&str; 2] = ["webcraft-offline", "webcraft-offline-app"];

/// The normal dependencies of `package`, one name a line.
fn tree(package: &str, invert: bool) -> Option<Vec<String>> {
    tree_for(package, invert, "all")
}

/// The sidecar's window is built for the desktop only: its tree on the web target (eframe's, which carries tokio through wasm-bindgen-futures)
/// is never shipped, so it is judged on these.
const DESKTOP_TARGETS: [&str; 6] = [
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
    "x86_64-pc-windows-msvc",
    "aarch64-pc-windows-msvc",
    "x86_64-apple-darwin",
    "aarch64-apple-darwin",
];

/// The normal dependencies of `package` on `target` (`all` for every target), one name a line.
fn tree_for(package: &str, invert: bool, target: &str) -> Option<Vec<String>> {
    // `-i` looks across the whole workspace for what depends on the package; `-p` alone, since `--workspace` with it lists every member's tree.
    let scope: &[&str] = if invert { &["--workspace", "-i"] } else { &["-p"] };
    let out = Command::new(env!("CARGO"))
        // Every target, so a dependency only Windows or macOS builds have is judged too.
        .args(["tree", "--locked", "--all-features", "--target", target])
        .args(scope)
        .args([package, "-e", "normal,build", "--prefix", "none", "--format", "{p}"])
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    Some(String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| l.split_whitespace().next().map(str::to_owned)).collect())
}

/// What may depend on what, for the sealing work (WC-37a): the sidecar's core has no network code, and nothing that runs on the online side has
/// the sidecar's core, which is the only code that decrypts.
fn boundaries_ok() -> bool {
    eprintln!("xtask: crate boundaries");
    let mut ok = true;
    // The sidecar's core and its window (WC-37b): neither depends on a network crate, and no file of either reaches for a socket.
    let core = tree("webcraft-offline", false).map(|t| vec![t]);
    let window = DESKTOP_TARGETS.iter().map(|t| tree_for("webcraft-offline-app", false, t)).collect::<Option<Vec<_>>>();
    for (package, folder, trees) in [("webcraft-offline", "crates/offline", core), ("webcraft-offline-app", "apps/webcraft-offline", window)] {
        let Some(trees) = trees else {
            eprintln!("xtask: cargo tree failed for {package}");
            return false;
        };
        let mut found: Vec<&str> = trees.iter().flat_map(|t| networked(t)).collect();
        found.sort_unstable();
        found.dedup();
        for crate_name in found {
            eprintln!("xtask: {package} depends on {crate_name}, which reaches a network; the sidecar must have no network code");
            ok = false;
        }
        // Its own code, every file of it and its build script, doesn't reach for sockets either.
        let mut files = vec![Path::new(folder).join("build.rs")];
        rust_files(&Path::new(folder).join("src"), &mut files);
        for file in files {
            if std::fs::read_to_string(&file).is_ok_and(|t| reaches_socket(&t)) {
                eprintln!("xtask: {} reaches for a socket; the sidecar must have no network code", file.display());
                ok = false;
            }
        }
    }
    // Everything in the workspace that depends on it, whatever the features and targets: only the sidecar may.
    match tree("webcraft-offline", true) {
        Some(holders) => {
            for holder in strays(&holders) {
                eprintln!("xtask: {holder} depends on webcraft-offline, which decrypts; that runs only in the sidecar");
                ok = false;
            }
        }
        None => {
            eprintln!("xtask: cargo tree -i failed for webcraft-offline");
            ok = false;
        }
    }
    ok
}

/// The crates of `tree` that reach a network.
fn networked(tree: &[String]) -> Vec<&str> {
    tree.iter().map(String::as_str).filter(|c| NETWORK_CRATES.contains(c)).collect()
}

/// The crates of `holders` (what depends on the sidecar's core) that may not.
fn strays(holders: &[String]) -> Vec<&str> {
    holders.iter().map(String::as_str).filter(|c| !MAY_HOLD_OFFLINE.contains(c)).collect()
}

/// Whether Rust source reaches for a socket: the standard library's, named or brought in with others, or the system's through libc or nix.
fn reaches_socket(text: &str) -> bool {
    const SAID: [&str; 12] = [
        "std::net",
        "TcpStream",
        "TcpListener",
        "UdpSocket",
        "UnixStream",
        "UnixListener",
        "UnixDatagram",
        "libc::socket",
        "nix::sys::socket",
        "use libc::*",
        // Another program can reach a network for it.
        "Command::new",
        "process::Command",
    ];
    const LIBC: [&str; 6] = ["socket", "connect", "bind", "sendto", "recvfrom", "getaddrinfo"];
    SAID.iter().any(|s| text.contains(s))
        || text
            .split("libc::{")
            .skip(1)
            .any(|rest| rest.split('}').next().is_some_and(|inside| inside.split([',', ' ', '\n']).any(|w| LIBC.contains(&w.trim()))))
        || text
            .split("std::{")
            .skip(1)
            .any(|rest| rest.split('}').next().is_some_and(|inside| inside.split([',', ' ', '\n']).any(|w| w.trim() == "net")))
}

/// Every `.rs` file under `dir`, found into `files`.
fn rust_files(dir: &Path, files: &mut Vec<PathBuf>) {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for path in entries.flatten().map(|e| e.path()) {
            if path.is_dir() {
                rust_files(&path, files);
            } else if path.extension().is_some_and(|e| e == "rs") {
                files.push(path);
            }
        }
    }
}

/// The weekly cycle's ledger and week records (`docs/cycle.md`); warnings are printed and don't fail.
fn cycle_ok() -> bool {
    eprintln!("xtask: the weekly cycle's records");
    let report = cycle::check_repo(&Path::new(env!("CARGO_MANIFEST_DIR")).join(".."), cycle::Day::today());
    for w in &report.warnings {
        eprintln!("xtask: warning: {w}");
    }
    for e in &report.errors {
        eprintln!("xtask: {e}");
    }
    report.errors.is_empty()
}

/// `cargo xtask cycle`: the cycle's records alone. `cargo xtask cycle pr-body`: a pull request's
/// description, from `PR_BODY` or standard input, for CI.
fn cycle_cmd(what: Option<&str>) -> ExitCode {
    match what {
        None => {
            if cycle_ok() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Some("pr-body") => {
            let body = std::env::var("PR_BODY").unwrap_or_else(|_| {
                let mut b = String::new();
                let _ = std::io::Read::read_to_string(&mut std::io::stdin(), &mut b);
                b
            });
            let errors = cycle::check_pr_body(&body);
            for e in &errors {
                eprintln!("xtask: {e}");
            }
            if errors.is_empty() {
                eprintln!("xtask: description PASS");
                ExitCode::SUCCESS
            } else {
                eprintln!("xtask: FAIL (the two lines are described in docs/cycle.md)");
                ExitCode::FAILURE
            }
        }
        Some(other) => {
            eprintln!("usage: cargo xtask cycle [pr-body] (not `{other}`)");
            ExitCode::from(2)
        }
    }
}

fn ci() -> ExitCode {
    let steps: [&[&str]; 3] = [
        &["fmt", "--all", "--check"],
        &["clippy", "--workspace", "--all-targets", "--locked", "--", "-D", "warnings"],
        &["test", "--workspace", "--locked"],
    ];
    for step in steps {
        if !run(step) {
            eprintln!("xtask: FAIL");
            return ExitCode::FAILURE;
        }
    }
    if !wasm_ok() || !boundaries_ok() || !cycle_ok() {
        eprintln!("xtask: FAIL");
        return ExitCode::FAILURE;
    }
    // The catalogue's records: no browser, so only what can be re-decided without one.
    eprintln!("xtask: catalogue records");
    let root = catalogue_dir();
    let folders = match catalogue::folders(&root) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("xtask: {e}");
            return ExitCode::FAILURE;
        }
    };
    let mut wrong = Vec::new();
    for dir in &folders {
        wrong.extend(recheck(dir));
    }
    if !wrong.is_empty() {
        for w in &wrong {
            eprintln!("xtask: {w}");
        }
        eprintln!("xtask: FAIL");
        return ExitCode::FAILURE;
    }
    eprintln!("xtask: {} catalogue record(s) match their entries", folders.len());
    eprintln!("xtask: PASS");
    ExitCode::SUCCESS
}

/// The crates the web build is made of (WC-18a1; `webcraft-web`, the web app itself, WC-18a2), checked for the browser's target. `webcraft-ui` is checked without its
/// default features: `publish` (the keychain, `ureq` and `rustls`) and the desktop's other native parts don't come along.
const WASM_CRATES: [&str; 9] = ["model", "style", "reflow", "edit", "preview", "export", "import", "ui", "web"];

fn wasm_ok() -> bool {
    let mut args = vec!["check", "--target", "wasm32-unknown-unknown", "--locked"];
    let packages: Vec<String> = WASM_CRATES.iter().map(|c| format!("webcraft-{c}")).collect();
    for p in &packages {
        args.extend(["-p", p]);
    }
    args.push("--no-default-features");
    run(&args)
}

/// `cargo xtask check-wasm`: only the web build's check (needs `rustup target add wasm32-unknown-unknown`).
fn check_wasm() -> ExitCode {
    if wasm_ok() {
        eprintln!("xtask: PASS");
        ExitCode::SUCCESS
    } else {
        eprintln!("xtask: FAIL (is the wasm32-unknown-unknown target installed?)");
        ExitCode::FAILURE
    }
}

/// The commit the run is made at, with `+dirty` when the tree has changes outside the catalogue.
fn commit(root: &Path) -> String {
    let git = |args: &[&str]| {
        Command::new("git")
            .args(args)
            .current_dir(root)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
    };
    let head = git(&["rev-parse", "--short=12", "HEAD"]).unwrap_or_else(|| "unknown".to_owned());
    let dirty = git(&["status", "--porcelain", "--", ".", ":(exclude)catalogue"]).is_some_and(|s| !s.is_empty());
    if dirty { format!("{head}+dirty") } else { head }
}

/// `cargo xtask rate [--third-party] [id…]`. Without the flag the run contacts nothing but `127.0.0.1` (the browser can't
/// resolve another name) and rates every entry that isn't a third-party feature, or the ones named. With it, the run may
/// contact the provider of each third-party entry named (every one when none is named), from its own empty browser
/// profile; it is the only command that does.
fn rate(args: &[String]) -> ExitCode {
    let third_party = args.iter().any(|a| a == "--third-party");
    let ids: Vec<String> = args.iter().filter(|a| *a != "--third-party").cloned().collect();
    if let Some(flag) = ids.iter().find(|a| a.starts_with('-')) {
        eprintln!("xtask: unknown option {flag:?}");
        return ExitCode::from(2);
    }
    let tools = match Tools::find() {
        Ok(t) => t,
        Err(why) => {
            eprintln!("xtask: can't rate: {why}");
            return ExitCode::from(2);
        }
    };
    let root = catalogue_dir();
    let folders = match catalogue::folders(&root) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("xtask: {e}");
            return ExitCode::FAILURE;
        }
    };
    let of_kind = |dir: &PathBuf| catalogue::load(dir).is_ok_and(|l| (l.entry.kind == Kind::ThirdParty) == third_party);
    let chosen: Vec<PathBuf> = if ids.is_empty() {
        folders.into_iter().filter(of_kind).collect()
    } else {
        let mut out = Vec::new();
        for id in ids {
            match folders.iter().find(|f| f.file_name().and_then(|n| n.to_str()) == Some(id.as_str())) {
                Some(f) => out.push(f.clone()),
                None => {
                    eprintln!("xtask: no catalogue entry {id:?}");
                    return ExitCode::FAILURE;
                }
            }
        }
        out
    };
    let repo = root.join("..");
    let (head, date) = (commit(&repo), chrono::Utc::now().date_naive().to_string());
    let mut failed = false;
    for dir in chosen {
        let loaded = match catalogue::load(&dir) {
            Ok(l) => l,
            Err(e) => {
                eprintln!("xtask: {e}");
                failed = true;
                continue;
            }
        };
        match rate_entry(&tools, &loaded, &head, &date, third_party) {
            Ok(rated) => match record::write(&dir.join("rating.json"), &rated.record) {
                Ok(wrote) => eprintln!("xtask: {:<16} {}{}", loaded.entry.id, rated.code, if wrote { "" } else { " (unchanged)" }),
                Err(e) => {
                    eprintln!("xtask: {e}");
                    failed = true;
                }
            },
            Err(e) => {
                eprintln!("xtask: {}: {e}", loaded.entry.id);
                failed = true;
            }
        }
    }
    if failed { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MANIFEST: &str = "[workspace]\nmembers = [\"x\"]\n\n[workspace.package]\nversion = \"0.1.0-alpha.1\"\nedition = \"2024\"\n\n[workspace.dependencies]\nversion = \"9\"\n";

    #[test]
    fn reads_and_sets_only_the_workspace_package_version() {
        assert_eq!(workspace_version(MANIFEST).as_deref(), Some("0.1.0-alpha.1"));
        let set = with_workspace_version(MANIFEST, "0.2.0-rc.1").unwrap_or_default();
        assert_eq!(workspace_version(&set).as_deref(), Some("0.2.0-rc.1"));
        assert!(set.contains("[workspace.dependencies]\nversion = \"9\""), "another table's version is left alone");
        assert!(with_workspace_version("[workspace]\n", "1.0.0").is_none());
    }

    fn names(n: &[&str]) -> Vec<String> {
        n.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn the_sidecars_boundaries_are_judged() {
        assert_eq!(networked(&names(&["pgp", "tokio", "serde", "ureq"])), ["tokio", "ureq"]);
        assert!(networked(&names(&["pgp", "sha2"])).is_empty());
        assert_eq!(strays(&names(&["webcraft-offline", "webcraft-offline-app", "webcraft-cli"])), ["webcraft-cli"]);
        for socket in [
            "use std::net::TcpStream;",
            "use std::{io, net};",
            "use std::{\n    fs,\n    net::UdpSocket,\n};",
            "libc::socket(2, 1, 0)",
            "use libc::{socket, connect};",
            "use libc::*;",
            "std::process::Command::new(\"curl\")",
        ] {
            assert!(reaches_socket(socket), "{socket}");
        }
        for fine in ["use std::{io, fs};", "// a network of nodes", "use std::path::Path;", "libc::O_NOFOLLOW", "use libc::{O_NOFOLLOW};"] {
            assert!(!reaches_socket(fine), "{fine}");
        }
    }

    #[test]
    fn only_release_versions_are_taken() {
        for good in ["0.1.0", "0.1.0-alpha.1", "1.2.3-rc.1"] {
            assert!(is_version(good), "{good}");
        }
        for bad in ["", "1.2", "v1.2.3", "1.2.3\n", "1.2.3;rm", "a.b.c", "1.2.3 "] {
            assert!(!is_version(bad), "{bad:?}");
        }
    }
}
