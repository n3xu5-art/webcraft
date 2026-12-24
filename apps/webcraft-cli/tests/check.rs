//! `webcraft-cli check`: the problems of a site, as lines or as JSON, and `--strict`.

mod common;

use common::{fresh_folder, run, site};
use serde_json::{Value, json};
use webcraft_model::file::to_json;
use webcraft_model::{Element, Page, Site, Tag};

/// A site with a page that has no `main` and no `h1` (two problems of the page), and one page with a
/// heading that skips a level (a problem of an element, at a path).
fn untidy() -> Site {
    let skipping = Page {
        slug: "skips".into(),
        title: "Skips".into(),
        body: vec![
            Element::new(Tag::Main, "")
                .with_children(vec![Element::new(Tag::Heading(1), "").with_text("One"), Element::new(Tag::Heading(4), "").with_text("Four")]),
        ],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
    let lonely = Page {
        slug: "lonely".into(),
        title: "Lonely".into(),
        body: vec![Element::new(Tag::P, "").with_text("Alone")],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
    Site {
        style_island: None,
        fonts: Vec::new(),
        handover: false,
        designer: None,
        handover_note: None,
        backend: Default::default(),
        profile: Default::default(),
        canary_days: webcraft_model::DEFAULT_CANARY_DAYS,
        island_scripts: Default::default(),
        time_zone: None,
        sitemap: true,
        version_address: None,
        mirrors: Vec::new(),
        mirror: None,
        host: None,
        name: "Untidy".into(),
        lang: "en".into(),
        pages: vec![lonely, skipping],
        breakpoints: vec![],
        tokens: vec![],
        theme: webcraft_model::Theme::default(),
    }
}

#[test]
fn a_clean_site_prints_nothing_and_exits_zero_even_when_strict() {
    let folder = fresh_folder("check-clean");
    let file = folder.join("slice.webcraft");
    std::fs::write(&file, to_json(&site()).expect("saves")).expect("writes");

    let run_plain = run(&["check".as_ref(), file.as_ref(), "--strict".as_ref()]);
    assert_eq!(run_plain.status.code(), Some(0));
    assert!(run_plain.stdout.is_empty() && run_plain.stderr.is_empty());
    let json_run = run(&["check".as_ref(), file.as_ref(), "--json".as_ref()]);
    assert_eq!(serde_json::from_slice::<Value>(&json_run.stdout).expect("json"), json!([]));
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}

#[test]
fn problems_are_one_sentence_a_line_and_do_not_fail_unless_strict() {
    let folder = fresh_folder("check-lines");
    let file = folder.join("untidy.webcraft");
    std::fs::write(&file, to_json(&untidy()).expect("saves")).expect("writes");

    let lenient = run(&["check".as_ref(), file.as_ref()]);
    assert_eq!(lenient.status.code(), Some(0));
    let text = String::from_utf8_lossy(&lenient.stdout).into_owned();
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines.contains(&"page \"lonely\" has no main element"), "{text}");
    assert!(lines.iter().any(|l| l.contains("goes from an h1 to an h4")), "{text}");
    assert!(lenient.stderr.is_empty());

    let strict = run(&["check".as_ref(), file.as_ref(), "--strict".as_ref()]);
    assert_eq!(strict.status.code(), Some(1), "strict exits 1 when there are problems");
    assert_eq!(String::from_utf8_lossy(&strict.stdout), text, "and prints the same lines");
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}

#[test]
fn json_is_an_array_of_page_path_and_problem() {
    let folder = fresh_folder("check-json");
    let file = folder.join("untidy.webcraft");
    std::fs::write(&file, to_json(&untidy()).expect("saves")).expect("writes");

    let out = run(&["check".as_ref(), file.as_ref(), "--json".as_ref()]);
    assert_eq!(out.status.code(), Some(0));
    let rows: Value = serde_json::from_slice(&out.stdout).expect("json");
    let rows = rows.as_array().expect("an array");
    assert!(rows.iter().all(|r| r.as_object().is_some_and(|o| o.len() == 3)), "{rows:?}");
    assert!(rows.contains(&json!({"page": "lonely", "path": null, "problem": "page \"lonely\" has no main element"})), "{rows:?}");
    let skipped = rows.iter().find(|r| r["page"] == "skips").expect("the skipped heading");
    assert_eq!(skipped["path"], json!([0, 1]), "the h4: the second child of the main");
    assert!(skipped["problem"].as_str().is_some_and(|s| s.contains("skipping a level")));

    let strict = run(&["check".as_ref(), file.as_ref(), "--json".as_ref(), "--strict".as_ref()]);
    assert_eq!(strict.status.code(), Some(1));
    assert_eq!(serde_json::from_slice::<Value>(&strict.stdout).expect("json").as_array().map(Vec::len), Some(rows.len()));
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}

#[test]
fn a_missing_or_bad_file_exits_one_with_one_line() {
    let folder = fresh_folder("check-bad");
    let bad = folder.join("bad.webcraft");
    std::fs::write(&bad, "{\"format\": \"other\"}").expect("writes");
    for file in [folder.join("missing.webcraft"), bad] {
        let out = run(&["check".as_ref(), file.as_ref()]);
        assert_eq!(out.status.code(), Some(1));
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(stderr.lines().count(), 1, "{stderr}");
        assert!(stderr.starts_with("webcraft-cli: "), "{stderr}");
        assert!(out.stdout.is_empty());
    }
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}
