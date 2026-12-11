//! Sets `WEBCRAFT_GIT_REV` to the commit this crate is built from, for the `Containerfile` that `containers.rs` writes. It never fails the
//! build: with no `git`, no `.git`, or an answer that isn't a commit id, nothing is set and the export falls back to `main`.
//!
//! It reruns when the build script changes, when `HEAD` moves, and when the branch `HEAD` names moves: those files are only named when they
//! exist, since Cargo reruns on every build for a path that isn't there.

use std::path::PathBuf;
use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok().filter(|o| o.status.success())?;
    let text = String::from_utf8(out.stdout).ok()?.trim().to_owned();
    (!text.is_empty()).then_some(text)
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=WEBCRAFT_GIT_REV");
    println!("cargo:rerun-if-env-changed=WEBCRAFT_BUILD_SHA");
    // A rev given in the environment (a packager's, a build from a tarball) wins over git. `WEBCRAFT_BUILD_SHA` is the commit the
    // suite's release workflow exports (`packaging/env.sh`), so one variable carries it: `WEBCRAFT_GIT_REV` names it here.
    let given = ["WEBCRAFT_GIT_REV", "WEBCRAFT_BUILD_SHA"].iter().find_map(|name| std::env::var(name).ok().filter(|r| is_commit(r)));
    let Some(rev) = given.or_else(|| git(&["rev-parse", "HEAD"]).filter(|r| is_commit(r))) else { return };
    for path in ["HEAD"].into_iter().map(str::to_owned).chain(git(&["symbolic-ref", "-q", "HEAD"])) {
        if let Some(file) = git(&["rev-parse", "--git-path", &path]).map(PathBuf::from).filter(|p| p.exists()) {
            println!("cargo:rerun-if-changed={}", file.display());
        }
    }
    println!("cargo:rustc-env=WEBCRAFT_GIT_REV={rev}");
}

/// A full commit id: 40 hex digits (or 64, for a SHA-256 repository).
fn is_commit(text: &str) -> bool {
    matches!(text.len(), 40 | 64) && text.bytes().all(|b| b.is_ascii_hexdigit())
}
