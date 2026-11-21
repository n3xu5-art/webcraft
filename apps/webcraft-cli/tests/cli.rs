//! Runs the built `webcraft-cli` binary on a saved slice site and checks its output against the
//! golden files of `webcraft-export`, and checks the error line for a missing input file.

mod common;

use common::{fresh_folder, golden_dir, run_webcraft, site};
use webcraft_model::file::to_json;
use webcraft_model::{Element, Page, Site, Tag};

#[test]
fn export_writes_the_golden_files() {
    let folder = fresh_folder("golden");
    let input = folder.join("slice.webcraft");
    let text = to_json(&site()).expect("the slice site saves");
    std::fs::write(&input, text).expect("writes the site file");
    let out = folder.join("out");

    let run = run_webcraft(&input, &out);
    assert!(run.status.success(), "stderr: {}", String::from_utf8_lossy(&run.stderr));
    assert_eq!(String::from_utf8_lossy(&run.stdout), "index.html\nabout.html\nstyle.css\n");
    assert!(run.stderr.is_empty(), "stderr: {}", String::from_utf8_lossy(&run.stderr));

    for name in ["index.html", "about.html", "style.css"] {
        let got = std::fs::read_to_string(out.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        let want = std::fs::read_to_string(golden_dir().join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(got, want, "{name} differs from its golden file");
    }
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}

#[test]
fn missing_input_exits_one_with_one_line_on_stderr() {
    let folder = fresh_folder("missing");
    let input = folder.join("missing.webcraft");
    let out = folder.join("out");

    let run = run_webcraft(&input, &out);
    assert_eq!(run.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_eq!(stderr.lines().count(), 1, "stderr: {stderr}");
    assert!(stderr.starts_with("webcraft-cli: "), "stderr: {stderr}");
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}

#[test]
fn a_page_without_main_exports_with_a_warning() {
    let folder = fresh_folder("warning");
    let input = folder.join("lonely.webcraft");
    let lonely = Site {
        name: "Lonely".into(),
        lang: "en".into(),
        pages: vec![Page { slug: "lonely".into(), title: "Lonely".into(), body: vec![Element::new(Tag::Heading(1), "").with_text("Alone")] }],
        breakpoints: vec![],
        tokens: Vec::new(),
        theme: webcraft_model::Theme::default(),
    };
    std::fs::write(&input, to_json(&lonely).expect("the site saves")).expect("writes the site file");
    let out = folder.join("out");

    let run = run_webcraft(&input, &out);
    assert!(run.status.success(), "stderr: {}", String::from_utf8_lossy(&run.stderr));
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(stderr.contains("warning: "), "stderr: {stderr}");
    assert!(stderr.contains("\"lonely\""), "stderr: {stderr}");
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}

#[test]
fn export_with_tailwind_styles_writes_the_utility_classes_and_the_build() {
    let folder = fresh_folder("tailwind");
    let input = folder.join("slice.webcraft");
    std::fs::write(&input, to_json(&site()).expect("the slice site saves")).expect("writes the site file");
    let out = folder.join("out");

    let run = common::run(&["export".as_ref(), "--styles".as_ref(), "tailwind".as_ref(), input.as_ref(), out.as_ref()]);
    assert!(run.status.success(), "stderr: {}", String::from_utf8_lossy(&run.stderr));
    assert_eq!(String::from_utf8_lossy(&run.stdout), "index.html\nabout.html\ntailwind.css\npackage.json\n");
    assert!(run.stderr.is_empty(), "everything export writes has a utility: {}", String::from_utf8_lossy(&run.stderr));
    let golden = golden_dir().join("tailwind/html");
    for name in ["index.html", "about.html", "tailwind.css", "package.json"] {
        let got = std::fs::read_to_string(out.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        let want = std::fs::read_to_string(golden.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(got, want, "{name} differs from its golden file");
    }
    assert!(!out.join("style.css").exists(), "style.css is what Tailwind builds");

    // Other styles are refused with the ones there are, and plain is what writes style.css.
    let bad = common::run(&["export".as_ref(), "--styles".as_ref(), "css".as_ref(), input.as_ref(), out.as_ref()]);
    assert_eq!(bad.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&bad.stderr);
    assert!(stderr.contains("choose one of plain, tailwind"), "{stderr}");
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}
