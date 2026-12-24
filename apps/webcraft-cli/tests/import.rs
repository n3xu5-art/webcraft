//! `webcraft-cli import`: a folder of HTML and a stylesheet into a site file, with the report.

mod common;

use common::{fresh_folder, golden_dir, run, site};
use serde_json::{Value, json};
use webcraft_edit::Document;

/// A folder with the golden export of the slice site in it.
fn exported(folder: &std::path::Path) -> std::path::PathBuf {
    let dir = folder.join("dist");
    std::fs::create_dir(&dir).expect("makes the folder");
    for name in ["index.html", "about.html", "style.css"] {
        std::fs::copy(golden_dir().join(name), dir.join(name)).expect("copies a golden file");
    }
    dir
}

#[test]
fn an_exported_site_comes_back_with_nothing_left_out() {
    let folder = fresh_folder("import-golden");
    let dist = exported(&folder);
    let out = folder.join("back.webcraft");

    let run_it = run(&["import".as_ref(), dist.as_ref(), out.as_ref()]);
    assert_eq!(run_it.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&run_it.stderr));
    assert_eq!(String::from_utf8_lossy(&run_it.stdout), format!("wrote {}: 2 pages\n", out.display()), "no \"not kept\" line");

    let doc = Document::open_json(&std::fs::read_to_string(&out).expect("reads")).expect("the file opens");
    let slugs: Vec<&str> = doc.site().pages.iter().map(|p| p.slug.as_str()).collect();
    assert_eq!(slugs, ["index", "about"]);
    assert_eq!(doc.site().pages[0].body.len(), site().pages[0].body.len());
    assert_eq!(doc.site().name, "Home", "the home page's title");
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}

/// A hand-written folder: one page with things the model can't hold, a stylesheet, and a subfolder,
/// a symbolic link and a text file that are not read.
fn hand_written(folder: &std::path::Path) -> std::path::PathBuf {
    let dir = folder.join("hand");
    std::fs::create_dir(&dir).expect("makes the folder");
    std::fs::write(
        dir.join("index.html"),
        "<!doctype html><html lang=\"fr\"><head><title>Salut</title></head><body><main><h1>Bonjour</h1>\
         <div style=\"position:absolute\"><p>x</p></div><audio></audio><canvas></canvas></main></body></html>",
    )
    .expect("writes the page");
    std::fs::write(dir.join("style.css"), "h1 { color: #123456 }").expect("writes the sheet");
    std::fs::write(dir.join("notes.txt"), "not a page").expect("writes a note");
    std::fs::create_dir(dir.join("sub")).expect("makes a subfolder");
    #[cfg(unix)]
    std::os::unix::fs::symlink("index.html", dir.join("linked.html")).expect("makes a link");
    dir
}

#[test]
fn what_was_not_kept_and_what_was_not_read_is_listed() {
    let folder = fresh_folder("import-report");
    let dir = hand_written(&folder);
    let out = folder.join("hand.webcraft");

    let run_it = run(&["import".as_ref(), dir.as_ref(), out.as_ref()]);
    assert_eq!(run_it.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&run_it.stderr));
    let text = String::from_utf8_lossy(&run_it.stdout).into_owned();
    assert!(text.starts_with(&format!("wrote {}: 1 page\n", out.display())), "{text}");
    assert!(text.contains("not kept: index.html at [0, 1]: the `style` attribute of the `div`"), "{text}");
    assert!(text.contains("the HTML code \"<audio></audio>\""), "{text}");
    assert!(text.contains("rates X"), "{text}");
    assert!(text.contains("not read: sub: a folder, not read"), "{text}");
    #[cfg(unix)]
    assert!(text.contains("not read: linked.html: a symbolic link, not read"), "{text}");
    assert!(!text.contains("notes.txt"), "a file that is not HTML or CSS is not mentioned");
    assert!(Document::open_json(&std::fs::read_to_string(&out).expect("reads")).is_ok());

    let out_json = folder.join("hand-json.webcraft");
    let json_run = run(&["import".as_ref(), dir.as_ref(), out_json.as_ref(), "--json".as_ref()]);
    assert_eq!(json_run.status.code(), Some(0));
    let report: Value = serde_json::from_slice(&json_run.stdout).expect("the report is JSON");
    assert_eq!(report["pages"], 1);
    assert_eq!(report["site"], out_json.display().to_string());
    assert!(report["notKept"].as_array().is_some_and(|rows| rows.len() >= 3));
    assert_eq!(report["notKept"][0]["page"], "index.html");
    assert_eq!(report["notKept"][0]["path"], json!([0, 1]));
    assert!(report["notKept"][0]["what"].is_string() && report["notKept"][0]["why"].is_string());
    #[cfg(unix)]
    assert!(report["skipped"].as_array().is_some_and(|s| s.contains(&json!("sub: a folder, not read"))));
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}

#[test]
fn an_existing_output_and_a_folder_without_pages_are_refused() {
    let folder = fresh_folder("import-refused");
    let dir = hand_written(&folder);
    let out = folder.join("exists.webcraft");
    std::fs::write(&out, "mine").expect("writes");
    let run_it = run(&["import".as_ref(), dir.as_ref(), out.as_ref()]);
    assert_eq!(run_it.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&run_it.stderr).contains("already exists"));
    assert_eq!(std::fs::read_to_string(&out).expect("reads"), "mine", "the file is untouched");

    let empty = folder.join("empty");
    std::fs::create_dir(&empty).expect("makes the folder");
    let none = run(&["import".as_ref(), empty.as_ref(), folder.join("none.webcraft").as_ref()]);
    assert_eq!(none.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&none.stderr);
    assert_eq!(stderr.lines().count(), 1, "{stderr}");
    assert!(stderr.contains("there are no .html files in"), "{stderr}");
    assert!(!folder.join("none.webcraft").exists());

    let missing = run(&["import".as_ref(), folder.join("nowhere").as_ref(), folder.join("none.webcraft").as_ref()]);
    assert_eq!(missing.status.code(), Some(1));
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}

#[test]
fn a_folder_is_read_with_the_editors_limits() {
    let folder = fresh_folder("import-limits");
    let dir = folder.join("many");
    std::fs::create_dir(&dir).expect("makes the folder");
    for i in 0..502 {
        std::fs::write(dir.join(format!("p{i:04}.html")), "<main><h1>x</h1></main>").expect("writes a page");
    }
    let out = folder.join("many.webcraft");
    let run_it = run(&["import".as_ref(), dir.as_ref(), out.as_ref(), "--json".as_ref()]);
    assert_eq!(run_it.status.code(), Some(0));
    let report: Value = serde_json::from_slice(&run_it.stdout).expect("json");
    assert_eq!(report["pages"], 500, "at most 500 pages");
    assert_eq!(
        report["skipped"].as_array().map(|s| s.iter().filter(|x| x.as_str().is_some_and(|t| t.contains("more pages than the limit"))).count()),
        Some(2)
    );
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}

#[test]
fn a_framework_project_is_opened_from_its_source_with_its_code_kept() {
    let folder = fresh_folder("import-project");
    let project = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/import/tests/projects/vite-react-tsx");
    let out = folder.join("project.webcraft");
    let run_it = run(&["import".as_ref(), project.as_ref(), out.as_ref()]);
    assert_eq!(run_it.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&run_it.stderr));
    let text = String::from_utf8_lossy(&run_it.stdout).into_owned();
    assert!(text.starts_with(&format!("wrote {}: 1 page\n", out.display())), "{text}");
    assert_eq!(text.matches("TSX code").count(), 4, "{text}");
    let doc = Document::open_json(&std::fs::read_to_string(&out).expect("reads")).expect("the file opens");
    let page = &doc.site().pages[0];
    assert_eq!(doc.site().name, "vite-react-tsx");
    assert!(page.code.as_ref().is_some_and(|c| c.syntax == webcraft_model::IslandSyntax::Tsx && c.marker_lines() == 1));
    assert!(page.body[0].children.iter().any(|el| matches!(el.tag, webcraft_model::Tag::Island { .. })));

    // A project with no page file says what a project's pages are.
    let bare = folder.join("bare");
    std::fs::create_dir(&bare).expect("makes the folder");
    std::fs::write(bare.join("package.json"), "{ \"dependencies\": { \"react\": \"19\" } }").expect("writes");
    let none = run(&["import".as_ref(), bare.as_ref(), folder.join("bare.webcraft").as_ref()]);
    assert_eq!(none.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&none.stderr).contains("it is a project, but no page of it could be found or read in"),
        "{}",
        String::from_utf8_lossy(&none.stderr)
    );
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}
