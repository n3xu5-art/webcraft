//! WC-34: `--mirror` on the command line (`docs/design.md` §26), with the dogfood site.

mod common;

use std::ffi::OsStr;
use std::path::PathBuf;

use common::{fresh_folder, run};

fn ledger() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/dogfood/quiet-ledger/ledger.webcraft")
}

fn export(mirror: Option<&str>, name: &str) -> (bool, String, String) {
    let out = fresh_folder(name);
    let site = ledger();
    let mut args: Vec<&OsStr> = vec![OsStr::new("export"), site.as_os_str(), out.as_os_str()];
    if let Some(m) = mirror {
        args.extend([OsStr::new("--mirror"), OsStr::new(m)]);
    }
    let done = run(&args);
    let page = std::fs::read_to_string(out.join("tipline.html")).unwrap_or_default();
    (done.status.success(), page, String::from_utf8_lossy(&done.stderr).into_owned())
}

#[test]
fn export_writes_the_version_it_is_asked_for() {
    let (ok, page, said) = export(None, "mirrors-main");
    assert!(ok, "{said}");
    assert!(page.contains("use the onion mirror") && !page.contains("keeps no address") && !page.contains("Content-Security-Policy"));
    let (ok, same, _) = export(Some("main"), "mirrors-main-named");
    assert!(ok && same == page, "main is the site itself");
    let (ok, page, said) = export(Some("onion"), "mirrors-onion");
    assert!(ok, "{said}");
    assert!(page.contains("keeps no address") && !page.contains("use the onion mirror") && page.contains("Content-Security-Policy"));
}

#[test]
fn an_unknown_mirror_is_refused_with_the_ones_there_are() {
    let (ok, page, said) = export(Some("tor"), "mirrors-unknown");
    assert!(!ok && page.is_empty());
    assert!(said.contains("no mirror called \"tor\": its versions are main, onion"), "{said}");
}

#[test]
fn people_uses_the_mirrors_own_sign_in() {
    let data = fresh_folder("mirrors-people");
    let site = ledger();
    let add = |mirror: &[&str]| {
        let mut args: Vec<&OsStr> = vec![OsStr::new("people"), site.as_os_str(), OsStr::new("--data"), data.as_os_str()];
        args.extend(mirror.iter().map(OsStr::new));
        args.extend(["add", "wren"].map(OsStr::new));
        let done = run(&args);
        format!("{}{}", String::from_utf8_lossy(&done.stdout), String::from_utf8_lossy(&done.stderr))
    };
    let (main, onion) = (add(&[]), add(&["--mirror", "onion"]));
    assert!(main.contains("local accounts"), "the clearnet site has none: {main}");
    assert_ne!(main, onion, "the onion mirror has them, so it is past that refusal");
}
