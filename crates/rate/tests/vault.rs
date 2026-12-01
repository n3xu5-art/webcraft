//! The cross-check with the standard's own checker (`docs/design.md` §15.3): level 1 asks the accessibility
//! rules AX-08 to AX-14 of the exported page and of WebCraft's `check`; the Vault's `check_accessibility.py` asks
//! them of the same page's source. This test runs that one file on every fixture, and on pages made to break
//! each rule, and fails where the two disagree, so the Rust checks can't drift from the standard's.
//!
//! It runs only when `N3XU5_STANDARDS` is the Vault's `00-ecosystem/20-n3xu5/00-core/checks/` folder, and it
//! runs only `check_accessibility.py` (standard library Python, which does no network for a file argument)
//! with `python3 -I`, so nothing in the folder but that file is read as code.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::process::Command;

use webcraft_export::OutFile;
use webcraft_model::{Element, Tag};
use webcraft_rate::catalogue::{self, catalogue_dir};
use webcraft_rate::checks::{Facts, Verdict, static_checks};
use webcraft_rate::fixture;
use webcraft_rate::script::Steps;

/// The rules the two sides both decide, with the words the Vault checker's findings use for each.
const RULES: [(&str, &str); 8] = [
    ("AX-08", "h1 elements"),
    ("AX-09", "heading jump"),
    ("AX-10", "3.1.1"),
    ("AX-11", "2.4.2"),
    ("AX-12", "1.1.1"),
    ("AX-13", "3.3.2"),
    ("AX-14", "2.4.4"),
    ("AX-03", "1.4.3"),
];

fn checker() -> Option<PathBuf> {
    let Some(dir) = std::env::var_os("N3XU5_STANDARDS") else {
        eprintln!("skipped: N3XU5_STANDARDS is not set (the Vault's 00-core/checks/ folder)");
        return None;
    };
    let script = PathBuf::from(dir).join("check_accessibility.py");
    if script.is_file() {
        Some(script)
    } else {
        eprintln!("skipped: {} is not a file", script.display());
        None
    }
}

/// The rules the Vault's checker reports on `html`.
fn vault(script: &std::path::Path, name: &str, html: &str) -> BTreeSet<&'static str> {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("vault-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a scratch folder");
    let file = dir.join(format!("{name}.html"));
    std::fs::write(&file, html).expect("writes the page");
    let out = Command::new("python3").arg("-I").arg(script).arg(&file).output().expect("runs python3");
    let text = String::from_utf8_lossy(&out.stdout);
    RULES
        .iter()
        .filter(|(_, words)| text.lines().any(|l| l.contains(words) || (*words == "1.4.3" && l.contains("background unknown"))))
        .map(|(rule, _)| *rule)
        .collect()
}

/// The same rules as level 1 decides them for the page's files (and, for contrast, the model's own check).
fn ours(files: &[OutFile], site: &webcraft_model::Site) -> BTreeSet<&'static str> {
    let entry = catalogue::Entry::from_json(r#"{"id":"probe","kind":"element","name":"Probe"}"#).expect("an entry");
    let steps = Steps::new(&[]).expect("no steps");
    let found = static_checks(&Facts { entry: &entry, steps: &steps, site, files, exports: &[], run: None });
    let mut rules: BTreeSet<&'static str> = RULES
        .iter()
        .filter(|(rule, _)| *rule != "AX-03")
        .filter(|(rule, _)| found.iter().any(|c| c.rule == Some(*rule) && c.verdict == Verdict::Fail))
        .map(|(rule, _)| *rule)
        .collect();
    // Contrast is decided from the model, in `a1-check`, and from the browser at level 2.
    if webcraft_export::check(site).iter().any(|p| p.ax() == Some("AX-03")) {
        rules.insert("AX-03");
    }
    rules
}

/// The page with its stylesheet inline, which is the only way the Vault's checker reads CSS.
fn inline(files: &[OutFile]) -> String {
    let html = &files.iter().find(|f| f.path == "index.html").expect("a page").contents;
    let css = files.iter().find(|f| f.path == "style.css").map_or("", |f| f.contents.as_str());
    html.replace("<link rel=\"stylesheet\" href=\"style.css\">", &format!("<style>\n{css}</style>"))
}

#[test]
fn level_one_agrees_with_the_vaults_checker_on_every_catalogue_fixture() {
    let Some(script) = checker() else { return };
    let mut disagreements = Vec::new();
    for dir in catalogue::folders(&catalogue_dir()).expect("the catalogue") {
        let loaded = catalogue::load(&dir).expect("loads");
        let fx = fixture::build(&loaded.fragment).expect("builds");
        let (theirs, mine) = (vault(&script, &loaded.entry.id, &inline(&fx.files)), ours(&fx.files, &fx.site));
        if theirs != mine {
            disagreements.push(format!("{}: the Vault's checker says {theirs:?}, level 1 says {mine:?}", loaded.entry.id));
        }
    }
    assert_eq!(disagreements, Vec::<String>::new());
}

fn page(lang: &str, title: &str, body: &str) -> Vec<OutFile> {
    let html = format!(
        "<!doctype html>\n<html{lang}>\n<head>\n<meta charset=\"utf-8\">\n<title>{title}</title>\n<link rel=\"stylesheet\" href=\"style.css\">\n</head>\n<body>\n{body}\n</body>\n</html>\n"
    );
    vec![
        OutFile { path: "index.html".into(), contents: html },
        OutFile { path: "style.css".into(), contents: "body { background: #fff; color: #111; }\n".into() },
    ]
}

#[test]
fn level_one_agrees_with_the_vaults_checker_on_a_page_made_to_break_each_rule() {
    let Some(script) = checker() else { return };
    let site = fixture::site_of(&[Element::new(Tag::P, "Text").with_text("x")]).expect("a fixture site");
    let en = " lang=\"en\"";
    let pages: Vec<(&str, Vec<OutFile>)> = vec![
        (
            "clean",
            page(
                en,
                "T",
                "<h1>A</h1><h2>B</h2><img src=\"a.svg\" alt=\"\"><a href=\"b.html\">Opening times</a><label for=\"q\">Q</label><input id=\"q\">",
            ),
        ),
        ("two-h1", page(en, "T", "<h1>A</h1><h1>B</h1>")),
        ("no-h1", page(en, "T", "<h2>A</h2>")),
        ("heading-jump", page(en, "T", "<h1>A</h1><h3>B</h3>")),
        ("no-lang", page("", "T", "<h1>A</h1>")),
        ("no-title", page(en, "", "<h1>A</h1>")),
        ("no-alt", page(en, "T", "<h1>A</h1><img src=\"a.svg\">")),
        ("vague-link", page(en, "T", "<h1>A</h1><a href=\"b.html\">Click here</a>")),
        ("empty-link", page(en, "T", "<h1>A</h1><a href=\"b.html\"></a>")),
        ("no-label", page(en, "T", "<h1>A</h1><input name=\"q\">")),
        ("labelled-by-title", page(en, "T", "<h1>A</h1><input name=\"q\" title=\"Search\">")),
        ("aria-label", page(en, "T", "<h1>A</h1><textarea aria-label=\"Notes\"></textarea>")),
    ];
    let mut disagreements = Vec::new();
    for (name, files) in pages {
        let (theirs, mine) = (vault(&script, name, &inline(&files)), ours(&files, &site));
        if theirs != mine {
            disagreements.push(format!("{name}: the Vault's checker says {theirs:?}, level 1 says {mine:?}"));
        }
    }
    assert_eq!(disagreements, Vec::<String>::new());
}
