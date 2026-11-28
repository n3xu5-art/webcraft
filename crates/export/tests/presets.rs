//! The presets under `presets/`: each folder holds `<name>.webcraft`, a site to start from, and
//! `demo/`, what export writes for it. Every preset must open, have no problems (contrast is checked
//! in light and dark mode), and export to exactly its demo files, so the demo a reader opens is the
//! one WebCraft writes today. After a deliberate change, run `WEBCRAFT_BLESS=1 cargo test -p
//! webcraft-export --test presets` and read the diff before committing.

use std::path::{Path, PathBuf};

use webcraft_export::{check, export, write_to};
use webcraft_model::file;

fn presets_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../presets")
}

/// Each preset folder and its `.webcraft` file, sorted so failures read the same every run.
fn presets() -> Vec<(PathBuf, PathBuf)> {
    let mut out = Vec::new();
    let entries = std::fs::read_dir(presets_dir()).unwrap_or_else(|e| panic!("presets/: {e}"));
    for entry in entries {
        let dir = entry.expect("reads presets/").path();
        if !dir.is_dir() {
            continue;
        }
        let name = dir.file_name().and_then(|n| n.to_str()).expect("a preset folder name is text").to_owned();
        let site = dir.join(format!("{name}.webcraft"));
        assert!(site.is_file(), "{} has no {name}.webcraft", dir.display());
        out.push((dir, site));
    }
    out.sort();
    out
}

fn read(site: &Path) -> webcraft_model::Site {
    let text = std::fs::read_to_string(site).unwrap_or_else(|e| panic!("{}: {e}", site.display()));
    file::from_json(&text).unwrap_or_else(|e| panic!("{}: {e}", site.display()))
}

#[test]
fn there_is_at_least_one_preset() {
    assert!(!presets().is_empty());
}

#[test]
fn every_preset_opens_with_no_problems() {
    for (_, path) in presets() {
        let site = read(&path);
        let problems = check(&site);
        assert!(problems.is_empty(), "{}: {problems:?}", path.display());
    }
}

#[test]
fn every_preset_exports_to_its_demo() {
    let bless = std::env::var_os("WEBCRAFT_BLESS").is_some();
    for (dir, path) in presets() {
        let site = read(&path);
        let demo = dir.join("demo");
        if bless {
            for f in std::fs::read_dir(&demo).into_iter().flatten().flatten() {
                if !f.path().is_dir() {
                    let _ = std::fs::remove_file(f.path());
                }
            }
            write_to(&site, &demo).unwrap_or_else(|e| panic!("{}: {e}", demo.display()));
            continue;
        }
        let files = export(&site).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        for f in &files {
            let want = std::fs::read_to_string(demo.join(&f.path)).unwrap_or_else(|e| panic!("{}/{}: {e}", demo.display(), f.path));
            assert_eq!(f.contents, want, "{}/{} differs from what export writes", demo.display(), f.path);
        }
        let mut written: Vec<_> = files.iter().map(|f| f.path.clone()).collect();
        written.sort();
        // Folders are left out: `demo/fonts/` holds font files fetched by `just preset-fonts`, which
        // aren't part of the repository (house rule 3).
        let mut on_disk: Vec<_> = std::fs::read_dir(&demo)
            .unwrap_or_else(|e| panic!("{}: {e}", demo.display()))
            .map(|e| e.expect("reads demo/"))
            .filter(|e| !e.path().is_dir())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        on_disk.sort();
        assert_eq!(written, on_disk, "{} holds files export doesn't write", demo.display());
    }
}
