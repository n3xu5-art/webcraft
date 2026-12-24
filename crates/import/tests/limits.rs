//! `[limits.import]` (design §38): the import keeps to the limits the program installed. A test binary of its own, because the
//! limits are the process's.

use webcraft_model::limits::{AppLimits, install};

#[test]
fn a_folder_is_read_to_the_persons_page_limit_and_0_is_none() {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("import-limits-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("folder");
    std::fs::write(dir.join("style.css"), "p { color: red }").expect("writes");
    for n in 0..5 {
        std::fs::write(dir.join(format!("p{n}.html")), "<p>x</p>").expect("writes");
    }
    let read = |path: &std::path::Path| std::fs::read_to_string(path).map_err(|e| e.to_string());
    let mut limits = AppLimits::default();
    limits.import.folder_pages = 2;
    install(limits.clone());
    let found = webcraft_import::read_folder(&dir, read).expect("reads");
    assert_eq!(found.skipped.iter().filter(|s| s.why == webcraft_import::Skip::TooManyPages).count(), 3, "{:?}", found.skipped);
    limits.import.folder_pages = 0;
    install(limits);
    let found = webcraft_import::read_folder(&dir, read).expect("reads");
    assert!(found.skipped.iter().all(|s| s.why != webcraft_import::Skip::TooManyPages), "{:?}", found.skipped);
    std::fs::remove_dir_all(&dir).expect("removes");
}
