//! Issue #35: the rating tests ask for their Node tools from many threads, and from more than one `cargo test` process,
//! at the same moment. Before the install was guarded, each one ran `npm install` into one shared folder and a driver
//! could load a half-installed `puppeteer-core` ("does not provide an export named 'Extension'"). Here twelve threads
//! install into one empty folder at once, and every one must get a folder where `puppeteer-core` loads.
//!
//! Needs `node`, `npm` and the pinned packages in npm's cache (the install is offline); without them it skips and says
//! why. No browser is needed.

use std::path::PathBuf;
use std::process::Command;

use webcraft_rate::driver::{install, install_name};

fn fresh(label: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("rate-tools-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn loads(dir: &std::path::Path) -> Result<(), String> {
    let out = Command::new("node")
        .args([
            "--input-type=module",
            "-e",
            "const m = await import('puppeteer-core'); if (typeof m.default?.launch !== 'function') process.exit(3);",
        ])
        .current_dir(dir)
        .output()
        .map_err(|e| format!("node: {e}"))?;
    if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).into_owned()) }
}

#[test]
fn many_callers_at_once_all_get_a_whole_install() {
    // First, alone: does this machine have what an install needs at all?
    let probe = fresh("probe");
    if let Err(why) = install(&probe) {
        // The folder stays: `why` may name the files in it to fill npm's cache from.
        eprintln!("skipped: {why}");
        return;
    }
    let _ = std::fs::remove_dir_all(&probe);

    let base = fresh("race");
    let callers: Vec<_> = (0..12)
        .map(|_| {
            let base = base.clone();
            std::thread::spawn(move || install(&base).and_then(|dir| loads(&dir).map(|()| dir)))
        })
        .collect();
    let results: Vec<_> = callers.into_iter().map(|c| c.join().expect("the thread ran")).collect();
    let failed: Vec<&String> = results.iter().filter_map(|r| r.as_ref().err()).collect();
    assert!(failed.is_empty(), "{} of 12 callers got a broken install: {failed:#?}", failed.len());
    let expected = base.join(install_name());
    assert!(results.iter().all(|r| r.as_ref().ok() == Some(&expected)), "{results:?}");
    // Nothing is left half done beside the install: only it and its lock file.
    let mut left: Vec<String> =
        std::fs::read_dir(&base).expect("reads").map(|e| e.expect("entry").file_name().to_string_lossy().into_owned()).collect();
    left.sort();
    assert_eq!(left, vec![format!(".{}.lock", install_name()), install_name()]);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn a_folder_left_unfinished_is_replaced_not_used() {
    let probe = fresh("probe-2");
    if let Err(why) = install(&probe) {
        // The folder stays: `why` may name the files in it to fill npm's cache from.
        eprintln!("skipped: {why}");
        return;
    }
    let _ = std::fs::remove_dir_all(&probe);

    // What an install cut off half way would leave: the folder, a package.json, no finished mark.
    let base = fresh("unfinished");
    let half = base.join(install_name()).join("node_modules/puppeteer-core");
    std::fs::create_dir_all(&half).expect("folder");
    std::fs::write(half.join("package.json"), "{\"name\":\"puppeteer-core\",\"type\":\"module\",\"exports\":\"./index.js\"}").expect("writes");
    assert!(loads(&base.join(install_name())).is_err(), "the half install must not load, or this test shows nothing");
    let dir = install(&base).expect("installs");
    loads(&dir).expect("the replaced install loads");
    let _ = std::fs::remove_dir_all(&base);
}
