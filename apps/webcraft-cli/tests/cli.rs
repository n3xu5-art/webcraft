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
        name: "Lonely".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "lonely".into(),
            title: "Lonely".into(),
            body: vec![Element::new(Tag::Heading(1), "").with_text("Alone")],
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        }],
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

// ---- export --into (WC-14a) ----

/// The files under `dir`, by relative path, with their bytes.
fn files_under(dir: &std::path::Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    fn walk(root: &std::path::Path, here: &std::path::Path, out: &mut std::collections::BTreeMap<String, Vec<u8>>) {
        for entry in std::fs::read_dir(here).expect("reads the folder") {
            let path = entry.expect("entry").path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                out.insert(path.strip_prefix(root).expect("inside").to_string_lossy().into_owned(), std::fs::read(&path).expect("reads"));
            }
        }
    }
    let mut out = std::collections::BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}

#[test]
fn export_into_a_project_keeps_a_developers_edit_and_dry_run_writes_nothing() {
    let folder = fresh_folder("into");
    let input = folder.join("slice.webcraft");
    std::fs::write(&input, to_json(&site()).expect("the slice site saves")).expect("writes the site file");
    let project = folder.join("project");
    std::fs::create_dir_all(&project).expect("project");
    std::fs::write(project.join("README.md"), "mine").expect("writes");
    let into = |dry: bool| {
        let mut args: Vec<&std::ffi::OsStr> = vec!["export".as_ref(), "--target".as_ref(), "react".as_ref(), "--into".as_ref(), project.as_ref()];
        if dry {
            args.push("--dry-run".as_ref());
        }
        args.push(input.as_ref());
        common::run(&args)
    };

    // A dry run says what it would do and writes nothing.
    let before = files_under(&project);
    let dry = into(true);
    assert!(dry.status.success(), "stderr: {}", String::from_utf8_lossy(&dry.stderr));
    let said = String::from_utf8_lossy(&dry.stdout);
    assert!(said.contains("write src/pages/About.jsx") && said.contains("dry run: ") && said.contains("nothing was written"), "{said}");
    assert_eq!(files_under(&project), before, "--dry-run wrote something");

    // The first export writes the files and the manifest, and leaves the README alone.
    let first = into(false);
    assert!(first.status.success(), "stderr: {}", String::from_utf8_lossy(&first.stderr));
    let manifest = std::fs::read_to_string(project.join(".webcraft/manifest.json")).expect("manifest");
    assert!(manifest.contains("\"webcraft-manifest\"") && manifest.contains("src/pages/About.jsx"), "{manifest}");
    assert_eq!(std::fs::read_to_string(project.join("README.md")).expect("readme"), "mine");

    // A developer edits a component; the same export again keeps it and writes the new version beside.
    let component = project.join("src/pages/About.jsx");
    let mut edited = std::fs::read_to_string(&component).expect("component");
    edited.push_str("// my edit\n");
    std::fs::write(&component, &edited).expect("edits");
    let second = into(false);
    assert!(second.status.success(), "stderr: {}", String::from_utf8_lossy(&second.stderr));
    let said = String::from_utf8_lossy(&second.stdout);
    assert!(
        said.contains("kept src/pages/About.jsx: changed since WebCraft wrote it; new version written beside it as src/pages/About.jsx.webcraft-new"),
        "{said}"
    );
    assert_eq!(std::fs::read_to_string(&component).expect("kept"), edited);
    assert!(project.join("src/pages/About.jsx.webcraft-new").is_file());

    // --into and a folder together, and --dry-run alone, are refused.
    let both = common::run(&["export".as_ref(), "--into".as_ref(), project.as_ref(), input.as_ref(), folder.join("out").as_ref()]);
    assert_eq!(both.status.code(), Some(2));
    let lone = common::run(&["export".as_ref(), "--dry-run".as_ref(), input.as_ref(), folder.join("out").as_ref()]);
    assert_eq!(lone.status.code(), Some(2));
    let neither = common::run(&["export".as_ref(), input.as_ref()]);
    assert_eq!(neither.status.code(), Some(2));
    assert!(!folder.join("out").exists());

    // A manifest that can't be read is an error that writes nothing.
    std::fs::write(project.join(".webcraft/manifest.json"), "not json").expect("breaks it");
    let before = files_under(&project);
    let broken = into(false);
    assert_eq!(broken.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&broken.stderr).contains("manifest.json can't be read"), "{}", String::from_utf8_lossy(&broken.stderr));
    assert_eq!(files_under(&project), before);
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}

// ---- the review draft (WC-16b) ----

use webcraft_model::ReviewMark;

/// The slice site with a blank, a comment button and a question.
fn marked() -> Site {
    let mut s = site();
    s.pages[0].body[0].review = Some(ReviewMark::Note { label: "Comment on the header".into() });
    s.pages[0].body[1].children[0].review = Some(ReviewMark::Fill { id: "headline".into(), label: "Your headline".into() });
    let mut question = Element::new(Tag::Div, "Question");
    question.review = Some(ReviewMark::Ask { id: "opening-time".into(), question: "What is your opening time?".into() });
    s.pages[0].body.push(question);
    s
}

fn webcraft(args: &[&str]) -> std::process::Output {
    common::run(&args.iter().map(std::ffi::OsStr::new).collect::<Vec<_>>())
}

#[test]
fn export_review_writes_a_draft_with_its_layer() {
    let folder = fresh_folder("review");
    let input = folder.join("slice.webcraft");
    std::fs::write(&input, to_json(&marked()).expect("saves")).expect("writes the site file");
    let (input_path, out) = (input.to_str().expect("a path"), folder.join("draft"));
    let out_path = out.to_str().expect("a path");
    let run =
        webcraft(&["export", "--review", "--notes", "/_n3xu5/notes", "--uploads", "/_n3xu5/uploads", "--gate", "open sesame", input_path, out_path]);
    assert!(run.status.success(), "stderr: {}", String::from_utf8_lossy(&run.stderr));
    assert_eq!(String::from_utf8_lossy(&run.stdout), "index.html\nabout.html\nstyle.css\nreview/review.css\nreview/review.js\n");
    let home = std::fs::read_to_string(out.join("index.html")).expect("the home page");
    assert!(home.contains("data-review-notes=\"/_n3xu5/notes\" data-review-uploads=\"/_n3xu5/uploads\" data-review-gate=\"open sesame\""), "{home}");
    assert!(home.contains("<div data-review=\"ask\" data-review-id=\"opening-time\">What is your opening time?</div>"), "{home}");
    assert_eq!(std::fs::read_to_string(out.join("review/review.js")).expect("the script"), webcraft_export::LAYER_JS);
    assert!(out.join("review/review.css").is_file());

    // Without addresses the draft saves a file; the same command, no flags.
    let bare = folder.join("bare");
    let run = webcraft(&["export", "--review", input_path, bare.to_str().expect("a path")]);
    assert!(run.status.success(), "stderr: {}", String::from_utf8_lossy(&run.stderr));
    let home = std::fs::read_to_string(bare.join("index.html")).expect("the home page");
    assert!(home.contains("<body data-review-site=\"slice\" data-review-page=\"index\">"), "{home}");
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}

#[test]
fn export_review_refuses_what_a_draft_may_not_send_to_and_flags_that_need_review() {
    let folder = fresh_folder("review-refused");
    let input = folder.join("slice.webcraft");
    std::fs::write(&input, to_json(&marked()).expect("saves")).expect("writes the site file");
    let (input_path, out) = (input.to_str().expect("a path"), folder.join("draft"));
    let out_path = out.to_str().expect("a path");
    let run = webcraft(&["export", "--review", "--notes", "http://example.com/n", input_path, out_path]);
    assert_eq!(run.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_eq!(stderr.lines().count(), 1, "{stderr}");
    assert!(stderr.starts_with("webcraft-cli: the notes address"), "{stderr}");
    assert!(!out.exists(), "nothing is written when the options are refused");
    for args in [
        vec!["export", "--notes", "/n", input_path, out_path],
        vec!["export", "--gate", "x", input_path, out_path],
        vec!["export", "--review", "--uploads", "/u", input_path, out_path],
        vec!["export", "--review", "--target", "react", input_path, out_path],
    ] {
        assert_eq!(webcraft(&args).status.code(), Some(2), "{args:?} is a usage error");
    }
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}

#[test]
fn export_review_warns_about_two_comment_buttons_with_one_name() {
    let folder = fresh_folder("review-warning");
    let input = folder.join("slice.webcraft");
    let mut twice = marked();
    twice.pages[0].body[2].review = Some(ReviewMark::Note { label: "Comment on the header".into() });
    std::fs::write(&input, to_json(&twice).expect("saves")).expect("writes the site file");
    let out = folder.join("draft");
    let run = webcraft(&["export", "--review", input.to_str().expect("a path"), out.to_str().expect("a path")]);
    assert!(run.status.success());
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(stderr.contains("two sections on this page ask for comments with the same name"), "{stderr}");
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}
