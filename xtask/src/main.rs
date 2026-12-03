//! `cargo xtask ci`: the gate. Formatting, lints with warnings as errors, every test, then the catalogue's
//! records re-checked with no browser. `cargo xtask rate [id…]`: rates catalogue entries in headless Chromium
//! and writes their records (`docs/design.md` §15.3).
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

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
        _ => {
            eprintln!("usage: cargo xtask ci | cargo xtask check-wasm | cargo xtask rate [--third-party] [id…]");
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
    if !wasm_ok() {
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
