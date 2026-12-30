//! The rating run's checks, each on a page made to pass it and a page made to fail it; that an undecided check
//! stops the ladder; that a record is the same bytes on a re-run; that the CI step notices a changed fragment
//! and is satisfied by a new rating; and that a script with an unknown step is refused.
//!
//! The checks that read the browser run Chromium on pages written here and served from `127.0.0.1`; they skip
//! (and say so) on a machine with no browser. Everything else runs anywhere.

use std::path::PathBuf;
use std::sync::Mutex;

use serde_json::{Value, json};
use webcraft_export::OutFile;
use webcraft_model::{Element, Site, Tag};
use webcraft_rate::catalogue::{self, Entry, Kind, Origin, catalogue_dir};
use webcraft_rate::checks::{Axis, Check, Facts, Letters, TargetExport, Verdict, all_checks, digit, letters, static_checks};
use webcraft_rate::driver::Tools;
use webcraft_rate::fixture;
use webcraft_rate::observe::Run;
use webcraft_rate::record;
use webcraft_rate::run::{drive, rate_entry, recheck};
use webcraft_rate::script::Steps;
use webcraft_rate::serve::{PAGE_CSP, Server, no_script_csp};

/// One browser at a time: each run starts Chromium, and the pages are small but the machine is shared.
static BROWSER: Mutex<()> = Mutex::new(());

fn tools() -> Option<Tools> {
    match Tools::find() {
        Ok(t) => Some(t),
        Err(why) => {
            eprintln!("skipped: {why}");
            None
        }
    }
}

fn entry(origins: &[&str]) -> Entry {
    Entry {
        protection: None,
        id: "probe".into(),
        kind: Kind::Element,
        name: "Probe".into(),
        pattern: Some("link".into()),
        provider: None,
        origins: origins.iter().map(|h| Origin { host: (*h).into(), receives: "the reader's address".into() }).collect(),
        stores: Vec::new(),
        csp: Vec::new(),
        terms: None,
    }
}

fn steps(lines: &[&str]) -> Steps {
    Steps::new(&lines.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>()).expect("steps")
}

/// A site that passes WebCraft's own check, for the model half of level 1.
fn clean_site() -> Site {
    fixture::site_of(&[Element::new(Tag::P, "Text").with_text("A paragraph.")]).expect("a fixture site")
}

const BASE_CSS: &str = "body { margin: 0; font: 16px/1.5 sans-serif; background: #fff; color: #111; }\nheader { position: sticky; top: 0; background: #003; color: #fff; padding: 12px; }\nhtml { scroll-padding-top: 80px; }\n.t { display: inline-block; min-width: 32px; min-height: 32px; padding: 6px 12px; }\n.room { height: 1600px; }\n";

fn page(head: &str, body: &str) -> String {
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>Probe</title>\n<link rel=\"stylesheet\" href=\"style.css\">\n{head}</head>\n<body>\n<header>Probe site</header>\n<main>\n<h1>Probe page</h1>\n{body}\n<div class=\"room\"></div>\n</main>\n</body>\n</html>\n"
    )
}

/// The files of a probe page: its markup in `main`, its extra rules after the base ones.
fn files(head: &str, body: &str, css: &str) -> Vec<OutFile> {
    vec![
        OutFile { path: "index.html".into(), contents: page(head, body) },
        OutFile { path: "style.css".into(), contents: format!("{BASE_CSS}{css}") },
    ]
}

fn bytes(files: &[OutFile]) -> Vec<(String, Vec<u8>)> {
    files.iter().map(|f| (f.path.clone(), f.contents.clone().into_bytes())).collect()
}

const CLEAN_BODY: &str = "<a class=\"t\" href=\"index.html\">Go to the start page</a>";
const READ: [&str; 4] = ["press Tab", "expect focus \"Go to the start page\"", "expect role link", "expect name \"Go to the start page\""];
const SETTINGS: [&str; 5] = ["reduced motion", "forced colours", "width 320", "text-zoom 200", "scripts off"];

fn script(lines: &[&str]) -> Steps {
    let mut all: Vec<&str> = lines.to_vec();
    all.extend(SETTINGS);
    steps(&all)
}

/// Runs a probe page and returns every check on it, and what the browser saw.
fn judge_run(tools: &Tools, files: &[OutFile], steps: &Steps, entry: &Entry, exports: &[TargetExport]) -> (Vec<Check>, Run) {
    let _one = BROWSER.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let run = drive(tools, &bytes(files), steps, false).expect("the browser ran");
    let site = clean_site();
    let checks = all_checks(&Facts { entry, steps, site: &site, files, exports, run: Some(&run) });
    (checks, run)
}

fn judge(tools: &Tools, files: &[OutFile], steps: &Steps, entry: &Entry, exports: &[TargetExport]) -> Vec<Check> {
    judge_run(tools, files, steps, entry, exports).0
}

fn verdict(checks: &[Check], id: &str) -> Verdict {
    checks.iter().find(|c| c.id == id).unwrap_or_else(|| panic!("no check {id}")).verdict
}

fn sentence(checks: &[Check], id: &str) -> String {
    checks.iter().find(|c| c.id == id).map(|c| c.sentence.clone()).unwrap_or_default()
}

/// Level-1 checks that need no browser, on hand-written files.
fn statics(files: &[OutFile], exports: &[TargetExport]) -> Vec<Check> {
    let site = clean_site();
    let (entry, steps) = (entry(&[]), script(&[]));
    static_checks(&Facts { entry: &entry, steps: &steps, site: &site, files, exports, run: None })
}

// ---- level 1 and the static half of S1: no browser ----

#[test]
fn a_clean_page_passes_every_static_check() {
    let escaped =
        [TargetExport { target: "html".into(), files: Ok(vec![OutFile { path: "index.html".into(), contents: "<p>&lt;b&gt;</p>".into() }]) }];
    let found = statics(&files("", CLEAN_BODY, ""), &escaped);
    assert!(found.iter().all(|c| c.verdict == Verdict::Pass), "{:#?}", found.iter().filter(|c| c.verdict != Verdict::Pass).collect::<Vec<_>>());
}

#[test]
fn an_input_with_no_label_fails_ax_13_and_a_labelled_one_passes() {
    let bad = statics(&files("", "<input type=\"text\" name=\"q\">", ""), &[]);
    assert_eq!(verdict(&bad, "a1-ax-13"), Verdict::Fail, "{}", sentence(&bad, "a1-ax-13"));
    let good = statics(&files("", "<label for=\"q\">Search</label><input id=\"q\" type=\"text\" name=\"q\">", ""), &[]);
    assert_eq!(verdict(&good, "a1-ax-13"), Verdict::Pass);
}

#[test]
fn a_positive_tabindex_fails_ax_17_and_zero_or_less_passes() {
    let bad = statics(&files("", "<a class=\"t\" tabindex=\"3\" href=\"index.html\">Go to the start page</a>", ""), &[]);
    assert_eq!(verdict(&bad, "a1-ax-17"), Verdict::Fail, "{}", sentence(&bad, "a1-ax-17"));
    let good = statics(&files("", "<a class=\"t\" tabindex=\"0\" href=\"index.html\">Go to the start page</a>", ""), &[]);
    assert_eq!(verdict(&good, "a1-ax-17"), Verdict::Pass);
}

#[test]
fn text_that_says_click_here_fails_ax_14_and_an_image_with_no_alt_fails_ax_12() {
    let bad = statics(&files("", "<a href=\"index.html\">click here</a><img src=\"photo.svg\">", ""), &[]);
    assert_eq!(verdict(&bad, "a1-ax-14"), Verdict::Fail);
    assert_eq!(verdict(&bad, "a1-ax-12"), Verdict::Fail);
}

#[test]
fn an_inline_handler_or_a_javascript_address_fails_s1_and_a_plain_button_passes() {
    for bad in ["<button type=\"button\" onclick=\"go()\">Go</button>", "<a href=\"javascript:go()\">Go</a>"] {
        let found = statics(&files("", bad, ""), &[]);
        assert_eq!(verdict(&found, "s1-no-inline-handlers"), Verdict::Fail, "{bad}");
    }
    let good = statics(&files("", "<button type=\"button\">Go</button>", ""), &[]);
    assert_eq!(verdict(&good, "s1-no-inline-handlers"), Verdict::Pass);
}

#[test]
fn a_script_from_another_origin_with_no_integrity_fails_s1_and_a_pinned_one_passes() {
    let bad = statics(&files("<script src=\"https://cdn.example/lib.js\"></script>\n", CLEAN_BODY, ""), &[]);
    assert_eq!(verdict(&bad, "s1-integrity"), Verdict::Fail);
    let good = statics(
        &files("<script src=\"https://cdn.example/lib.js\" integrity=\"sha384-x\" crossorigin=\"anonymous\"></script>\n", CLEAN_BODY, ""),
        &[],
    );
    assert_eq!(verdict(&good, "s1-integrity"), Verdict::Pass);
}

#[test]
fn a_field_that_comes_out_unescaped_fails_s1_and_an_escaped_one_passes() {
    let export =
        |html: &str| vec![TargetExport { target: "html".into(), files: Ok(vec![OutFile { path: "index.html".into(), contents: html.into() }]) }];
    let f = files("", CLEAN_BODY, "");
    let bad = statics(&f, &export("<p>\"><webcraft-hostile onfocus=alert(1) x=\"></p>"));
    assert_eq!(verdict(&bad, "s1-escaped"), Verdict::Fail, "{}", sentence(&bad, "s1-escaped"));
    let good = statics(&f, &export("<p>&quot;&gt;&lt;webcraft-hostile onfocus=alert(1) x=&quot;&gt;</p>"));
    assert_eq!(verdict(&good, "s1-escaped"), Verdict::Pass);
    let none = statics(&f, &[]);
    assert_eq!(verdict(&none, "s1-escaped"), Verdict::Undecided, "no export, no answer");
}

#[test]
fn a_field_a_reader_types_into_is_judged_by_the_page_that_shows_it_back() {
    let escaped =
        [TargetExport { target: "html".into(), files: Ok(vec![OutFile { path: "index.html".into(), contents: "<p>&lt;b&gt;</p>".into() }]) }];
    let with_field = statics(&files("", "<label for=\"q\">Q</label><input id=\"q\">", ""), &escaped);
    assert_eq!(verdict(&with_field, "s1-escaped"), Verdict::Undecided, "{}", sentence(&with_field, "s1-escaped"));
    // With the page `serve` answers with, where what was sent stands as text, it can say.
    let answer = |html: &str| {
        let page = OutFile { path: "index.html".into(), contents: html.into() };
        [escaped[0].clone(), TargetExport { target: webcraft_rate::checks::ANSWER.into(), files: Ok(vec![page]) }]
    };
    let field = files("", "<label for=\"q\">Q</label><input id=\"q\">", "");
    for (html, expected) in [
        ("<p>&lt;webcraft-hostile onfocus=alert(1)&gt;</p>", Verdict::Pass),
        ("<p><webcraft-hostile onfocus=alert(1)></p>", Verdict::Fail),
        ("<p>Thank you</p>", Verdict::Undecided),
    ] {
        let checks = statics(&field, &answer(html));
        assert_eq!(verdict(&checks, "s1-escaped"), expected, "{}", sentence(&checks, "s1-escaped"));
    }
    // A password field is the one field that must not come back filled in.
    let password = files("", "<label for=\"p\">P</label><input id=\"p\" type=\"password\">", "");
    for (html, expected) in [
        ("<input type=\"password\">", Verdict::Pass),
        ("<input type=\"password\" value=\"&lt;webcraft-hostile onfocus=alert(1)&gt;\">", Verdict::Fail),
    ] {
        let checks = statics(&password, &answer(html));
        assert_eq!(verdict(&checks, "s1-escaped"), expected, "{}", sentence(&checks, "s1-escaped"));
    }
    let without = statics(&files("", CLEAN_BODY, ""), &escaped);
    assert!(sentence(&without, "s1-escaped").contains("no field a reader types into"));
}

// ---- the ladder ----

fn fake(id: &str, axis: Axis, level: u8, verdict: Verdict) -> Check {
    Check { id: id.into(), axis, level, rule: None, verdict, sentence: String::new() }
}

#[test]
fn an_undecided_check_stops_the_ladder_as_a_fail_does() {
    let checks = vec![
        fake("a1", Axis::A, 1, Verdict::Pass),
        fake("a2", Axis::A, 2, Verdict::Pass),
        fake("a3x", Axis::A, 3, Verdict::Pass),
        fake("a3y", Axis::A, 3, Verdict::Undecided),
        fake("a4", Axis::A, 4, Verdict::Pass),
        fake("s1", Axis::S, 1, Verdict::Pass),
        fake("s2", Axis::S, 2, Verdict::Fail),
        fake("s3", Axis::S, 3, Verdict::Pass),
    ];
    let a = digit(&checks, Axis::A);
    assert_eq!((a.digit, a.stopped_by.as_deref()), (2, Some("a3y")), "level 4 passed but level 3 didn't");
    let s = digit(&checks, Axis::S);
    assert_eq!((s.digit, s.stopped_by.as_deref()), (1, Some("s2")));
    let none: Vec<Check> = Vec::new();
    assert_eq!(digit(&none, Axis::A).digit, 5, "a ladder with no checks is not a rating; the run always has checks");
}

#[test]
fn a_script_without_the_step_a_check_needs_leaves_that_check_undecided() {
    let Some(tools) = tools() else { return };
    // No `width 320`, so reflow can't be decided; everything else about the page is clean.
    let s = steps(&["press Tab", READ[1], READ[2], READ[3], "reduced motion", "forced colours", "text-zoom 200", "scripts off"]);
    let checks = judge(&tools, &files("", CLEAN_BODY, ""), &s, &entry(&[]), &[]);
    assert_eq!(verdict(&checks, "a4-reflow"), Verdict::Undecided, "{}", sentence(&checks, "a4-reflow"));
    let a = digit(&checks, Axis::A);
    assert_eq!(
        (a.digit, a.stopped_by.as_deref()),
        (3, Some("a4-reflow")),
        "{:#?}",
        checks.iter().filter(|c| c.verdict != Verdict::Pass).collect::<Vec<_>>()
    );
}

// ---- level 2 to 5 and the security levels, in the browser ----

#[test]
fn a_clean_page_passes_every_check_in_the_browser_except_what_it_leaves_undecided() {
    let Some(tools) = tools() else { return };
    let checks =
        judge(&tools, &files("", CLEAN_BODY, ""), &script(&READ), &entry(&[]), &[TargetExport { target: "html".into(), files: Ok(Vec::new()) }]);
    let not_passing: Vec<String> =
        checks.iter().filter(|c| c.verdict != Verdict::Pass).map(|c| format!("{} {:?}: {}", c.id, c.verdict, c.sentence)).collect();
    // The export check has no files to read here, which is its own finding; nothing else may fail.
    assert_eq!(not_passing.iter().filter(|s| !s.starts_with("s1-escaped")).count(), 0, "{not_passing:#?}");
}

/// One fault, the check it must fail, and the page that is the same without it.
struct Case {
    what: &'static str,
    check: &'static str,
    bad: (&'static str, &'static str, &'static str),
    good: (&'static str, &'static str, &'static str),
}

#[test]
fn each_check_fails_on_the_fault_it_names_and_passes_without_it() {
    let Some(tools) = tools() else { return };
    let faint =
        ("", "<p class=\"faint\">Some faint words</p><a class=\"t\" href=\"index.html\">Go to the start page</a>", ".faint { color: #bbb; }\n");
    let strong =
        ("", "<p class=\"faint\">Some faint words</p><a class=\"t\" href=\"index.html\">Go to the start page</a>", ".faint { color: #333; }\n");
    let spin = ".spin { width: 20px; height: 20px; background: #036; animation: spin 1s linear infinite; }\n@keyframes spin { to { transform: rotate(1turn); } }\n";
    let calm = ".spin { width: 20px; height: 20px; background: #036; animation: spin 1s linear infinite; }\n@keyframes spin { to { transform: rotate(1turn); } }\n@media (prefers-reduced-motion: reduce) { .spin { animation: none; } }\n";
    let spinner = "<div class=\"spin\"></div><a class=\"t\" href=\"index.html\">Go to the start page</a>";
    let small = "<a class=\"s\" href=\"index.html\">Go to the start page</a><a class=\"s\" href=\"index.html\">Go to the start page</a>";
    let cases = [
        Case { what: "text at 1.9:1", check: "a2-text-contrast", bad: faint, good: strong },
        Case {
            what: "a focus style removed",
            check: "a3-focus-visible",
            bad: ("", CLEAN_BODY, "a:focus, a:focus-visible { outline: none; }\n"),
            good: ("", CLEAN_BODY, "a:focus-visible { outline: 3px solid #036; outline-offset: 2px; }\n"),
        },
        Case { what: "an animation that ignores reduced motion", check: "a3-reduced-motion", bad: ("", spinner, spin), good: ("", spinner, calm) },
        Case {
            what: "an input with no label, so no name",
            check: "a4-names",
            bad: ("", "<input type=\"text\" name=\"q\">", ""),
            good: ("", "<label for=\"q\">Search</label> <input id=\"q\" type=\"text\" name=\"q\">", ""),
        },
        Case {
            what: "two 16 px targets side by side",
            check: "a5-target-size",
            bad: ("", small, ".s { display: inline-block; width: 16px; height: 16px; overflow: hidden; font-size: 1px; }\n"),
            good: ("", small, ".s { display: inline-block; width: 32px; height: 32px; overflow: hidden; font-size: 1px; margin-right: 8px; }\n"),
        },
        Case {
            what: "an inline script under n3xu5's page CSP",
            check: "s3-csp-clean",
            bad: ("<script>document.title = \"changed\";</script>\n", CLEAN_BODY, ""),
            good: ("", CLEAN_BODY, ""),
        },
    ];
    for case in cases {
        let run = |(head, body, css): (&str, &str, &str)| judge(&tools, &files(head, body, css), &script(&READ), &entry(&[]), &[]);
        let bad = run(case.bad);
        assert_eq!(verdict(&bad, case.check), Verdict::Fail, "{}: {}", case.what, sentence(&bad, case.check));
        let good = run(case.good);
        assert_eq!(verdict(&good, case.check), Verdict::Pass, "without {}: {}", case.what, sentence(&good, case.check));
    }
}

#[test]
fn a_request_to_an_origin_the_entry_doesnt_list_fails_s1_and_a_listed_one_passes() {
    let Some(tools) = tools() else { return };
    // Another origin: a second server on `127.0.0.1`, which is a different origin by its port.
    let other = Server::start(&[("p.svg".to_owned(), b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>".to_vec())], None).expect("a second server");
    let body = format!("{CLEAN_BODY}<img src=\"{}\" alt=\"\">", other.url("p.svg"));
    let f = files("", &body, "");
    let bad = judge(&tools, &f, &script(&READ), &entry(&[]), &[]);
    assert_eq!(verdict(&bad, "s1-origins-declared"), Verdict::Fail, "{}", sentence(&bad, "s1-origins-declared"));
    assert_eq!(verdict(&bad, "s3-same-origin"), Verdict::Fail);
    assert!(other.hits().iter().any(|p| p == "p.svg"), "the browser asked the other server for the picture");
    let host = other.addr().to_string();
    let good = judge(&tools, &f, &script(&READ), &entry(&[&host]), &[]);
    assert_eq!(verdict(&good, "s1-origins-declared"), Verdict::Pass, "{}", sentence(&good, "s1-origins-declared"));
    assert_eq!(verdict(&good, "s3-same-origin"), Verdict::Fail, "a listed origin is still not the same origin");
}

// ---- a frame the run can't look inside ----

/// A run of one page whose only finding is the frames on it.
fn run_with_frames(frames: &[&str]) -> Run {
    serde_json::from_value(json!({ "browser": "test", "scenarios": [{ "id": "light", "status": 200, "own": "127.0.0.1:9", "frames": frames }] }))
        .expect("a run")
}

fn frame_checks(run: &Run, f: &[OutFile], e: &Entry) -> Vec<Check> {
    let steps = script(&READ);
    let site = clean_site();
    all_checks(&Facts { entry: e, steps: &steps, site: &site, files: f, exports: &[], run: Some(run) })
}

#[test]
fn a_frame_from_another_origin_leaves_level_2_undecided_and_adds_j_and_d() {
    let f = files("", CLEAN_BODY, "");
    let e = entry(&[]);
    for frame in ["https://www.youtube-nocookie.com/embed/YbJOTdZBX1g", ""] {
        let run = run_with_frames(&[frame]);
        let checks = frame_checks(&run, &f, &e);
        let check = checks.iter().find(|c| c.id == "a2-frames-checked").expect("the check");
        assert_eq!((check.axis, check.level, check.verdict), (Axis::A, 2, Verdict::Undecided), "{frame:?}: {}", check.sentence);
        assert!(digit(&checks, Axis::A).digit <= 1, "{frame:?}");
        assert_eq!(letters(&Letters { entry: &e, run: Some(&run), files: &f, manual: false }), "JD", "{frame:?}");
    }
}

#[test]
fn a_frame_of_the_pages_own_origin_or_one_the_browser_refused_is_checked() {
    let f = files("", CLEAN_BODY, "");
    let e = entry(&[]);
    for frames in [vec![], vec!["http://127.0.0.1:9/inner.html"], vec!["chrome-error://chromewebdata/"]] {
        let run = run_with_frames(&frames);
        let checks = frame_checks(&run, &f, &e);
        assert_eq!(verdict(&checks, "a2-frames-checked"), Verdict::Pass, "{frames:?}: {}", sentence(&checks, "a2-frames-checked"));
        assert_eq!(letters(&Letters { entry: &e, run: Some(&run), files: &f, manual: false }), "", "{frames:?}");
    }
}

// ---- what needs script is observed ----

const SAVE_READ: [&str; 5] = ["press Tab", "expect focus \"Save\"", "expect role button", "press Enter", "expect name \"Save\""];

#[test]
fn a_button_that_does_nothing_passes_the_scripts_off_checks_and_has_no_j() {
    let Some(tools) = tools() else { return };
    let f = files("", "<button type=\"button\" class=\"t\">Save</button>", "");
    let e = entry(&[]);
    let (checks, run) = judge_run(&tools, &f, &script(&SAVE_READ), &e, &[]);
    assert_eq!(verdict(&checks, "a3-no-script"), Verdict::Pass, "{}", sentence(&checks, "a3-no-script"));
    assert_eq!(verdict(&checks, "s4-works-without-script"), Verdict::Pass, "{}", sentence(&checks, "s4-works-without-script"));
    assert_eq!(letters(&Letters { entry: &e, run: Some(&run), files: &f, manual: false }), "", "an inert button needs no script");
}

#[test]
fn a_control_whose_effect_needs_a_script_fails_both_and_has_j() {
    let Some(tools) = tools() else { return };
    let head = "<script>addEventListener(\"DOMContentLoaded\", function () { var b = document.getElementById(\"b\"); b.addEventListener(\"click\", function () { b.textContent = \"Shown\"; }); });</script>\n";
    let f = files(head, "<button type=\"button\" id=\"b\" class=\"t\">Show</button>", "");
    let e = entry(&[]);
    let steps = script(&["press Tab", "expect focus \"Show\"", "press Enter", "expect name \"Shown\""]);
    let (checks, run) = judge_run(&tools, &f, &steps, &e, &[]);
    assert_eq!(verdict(&checks, "a3-no-script"), Verdict::Fail, "{}", sentence(&checks, "a3-no-script"));
    assert_eq!(verdict(&checks, "s4-works-without-script"), Verdict::Fail, "{}", sentence(&checks, "s4-works-without-script"));
    assert!(letters(&Letters { entry: &e, run: Some(&run), files: &f, manual: false }).contains('J'));
}

#[test]
fn a_control_the_script_never_acts_on_leaves_the_question_undecided() {
    let Some(tools) = tools() else { return };
    let f = files("", "<button type=\"button\" class=\"t\">Save</button>", "");
    let steps = script(&["press Tab", "expect focus \"Save\"", "expect role button"]);
    let checks = judge(&tools, &f, &steps, &entry(&[]), &[]);
    assert_eq!(verdict(&checks, "a3-no-script"), Verdict::Undecided, "{}", sentence(&checks, "a3-no-script"));
}

// ---- S2: the text the reader acts on names where it goes ----

fn watched(provider: Option<&str>, button_text: &str, contact_at_step: usize) -> Vec<Check> {
    let own = "127.0.0.1:1";
    let requests = vec![format!("http://{own}/index.html"), "https://player.example/embed".to_owned()];
    let run: Run = serde_json::from_value(json!({
        "scenarios": [{
            "id": "light", "own": own, "status": 200,
            "requests": requests,
            "reqAt": (0..3).map(|i| if i < contact_at_step { 1 } else { 2 }).collect::<Vec<_>>(),
            "states": [{"step": 2, "sel": "b", "before": {"text": button_text}, "after": {"text": button_text}}],
            "ax": {"load": [{"sel": "b", "tag": "button", "label": button_text, "role": "button", "name": button_text}]},
        }]
    }))
    .expect("a run");
    let mut e = entry(&["player.example"]);
    e.provider = provider.map(Into::into);
    let (site, steps) = (clean_site(), script(&[]));
    let facts = Facts { entry: &e, steps: &steps, site: &site, files: &[], exports: &[], run: Some(&run) };
    all_checks(&facts)
}

#[test]
fn a_button_that_names_the_provider_before_the_contact_passes_s2_and_one_that_doesnt_fails() {
    let good = watched(Some("YouTube"), "Play here (loads YouTube)", 2);
    assert_eq!(verdict(&good, "s2-names-destination"), Verdict::Pass, "{}", sentence(&good, "s2-names-destination"));
    let bad = watched(Some("YouTube"), "Play here", 2);
    assert_eq!(verdict(&bad, "s2-names-destination"), Verdict::Fail, "{}", sentence(&bad, "s2-names-destination"));
    let no_provider = watched(None, "Play here (loads YouTube)", 2);
    assert_eq!(verdict(&no_provider, "s2-names-destination"), Verdict::Undecided);
    let quiet = {
        let (site, steps, e) = (clean_site(), script(&[]), entry(&[]));
        let f = Facts { entry: &e, steps: &steps, site: &site, files: &[], exports: &[], run: None };
        all_checks(&f)
    };
    assert_eq!(verdict(&quiet, "s2-names-destination"), Verdict::Pass, "an entry that lists no origin needs no text");
}

// ---- the record, the CI step, the script ----

fn sample_record(date: &str, commit: &str, sentence: &str) -> Value {
    let checks = vec![fake("a1", Axis::A, 1, Verdict::Pass), fake("s1", Axis::S, 1, Verdict::Pass)];
    let a = digit(&checks, Axis::A);
    let s = digit(&checks, Axis::S);
    let mut checks = checks;
    checks[0].sentence = sentence.into();
    record::build(&record::Inputs {
        checks: &checks,
        a: &a,
        s: &s,
        letters: "",
        code: "AS11",
        date,
        commit,
        browser: "Chrome/1",
        hash: "h",
        entry_hash: "e",
        script_hash: "s",
        origins: &[],
        storage: &[],
    })
}

#[test]
fn a_record_is_the_same_bytes_on_another_day_at_another_commit_and_changes_when_a_finding_does() {
    let dir = scratch("record");
    let path = dir.join("rating.json");
    assert!(record::write(&path, &sample_record("2026-11-30", "aaa", "fine")).expect("writes"), "the first write writes");
    let first = std::fs::read_to_string(&path).expect("reads");
    assert!(!record::write(&path, &sample_record("2026-12-01", "bbb", "fine")).expect("writes"), "the same findings leave the file alone");
    assert_eq!(std::fs::read_to_string(&path).expect("reads"), first, "byte for byte");
    assert!(record::write(&path, &sample_record("2026-12-02", "ccc", "different")).expect("writes"), "a different finding is written");
    let text = record::text(&sample_record("d", "c", "x"));
    let parsed: Value = serde_json::from_str(&text).expect("json");
    let mut sorted: Vec<String> = parsed.as_object().expect("an object").keys().cloned().collect();
    let written: Vec<String> = sorted.clone();
    sorted.sort();
    assert_eq!(written, sorted, "keys are sorted");
}

fn scratch(what: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("rate-{what}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a scratch folder");
    dir
}

fn copy_entry(id: &str, to: &std::path::Path) -> PathBuf {
    let from = catalogue_dir().join(id);
    let dir = to.join(id);
    std::fs::create_dir_all(&dir).expect("folder");
    for name in ["entry.json", "fragment.webcraft", "script.json", "rating.json"] {
        std::fs::copy(from.join(name), dir.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
    }
    dir
}

#[test]
fn the_ci_step_fails_when_a_fragment_changes_and_passes_after_the_entry_is_rated_again() {
    let root = scratch("ci");
    let dir = copy_entry("paragraph", &root);
    assert_eq!(recheck(&dir), Vec::<String>::new(), "a committed record matches its entry");
    let fragment = std::fs::read_to_string(dir.join("fragment.webcraft")).expect("reads");
    assert!(fragment.contains("A paragraph of text."));
    std::fs::write(dir.join("fragment.webcraft"), fragment.replace("A paragraph of text.", "A different paragraph.")).expect("writes");
    let wrong = recheck(&dir);
    assert!(wrong.iter().any(|w| w.contains("re-rate this entry: `cargo xtask rate paragraph`")), "{wrong:?}");
    let Some(tools) = tools() else { return };
    let _one = BROWSER.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let loaded = catalogue::load(&dir).expect("loads");
    let rated = rate_entry(&tools, &loaded, "test", "2026-12-01", false).expect("rates");
    record::write(&dir.join("rating.json"), &rated.record).expect("writes");
    assert_eq!(recheck(&dir), Vec::<String>::new(), "after the run, the record matches");
}

#[test]
fn a_record_rated_on_other_files_or_an_edited_script_is_stale() {
    let root = scratch("stale");
    let dir = copy_entry("heading", &root);
    assert_eq!(recheck(&dir), Vec::<String>::new());
    let script = std::fs::read_to_string(dir.join("script.json")).expect("reads");
    std::fs::write(dir.join("script.json"), script.replace("width 320", "width 330")).expect("writes");
    assert!(recheck(&dir).iter().any(|w| w.contains("re-rate this entry")), "an edited script means a new rating");
    let dir = copy_entry("div", &root);
    std::fs::remove_file(dir.join("rating.json")).expect("removes");
    assert!(recheck(&dir).iter().any(|w| w.contains("no rating.json")));
}

#[test]
fn a_rating_run_twice_writes_the_same_record() {
    let Some(tools) = tools() else { return };
    let _one = BROWSER.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let loaded = catalogue::load(&catalogue_dir().join("heading")).expect("loads");
    let (first, second) = (
        rate_entry(&tools, &loaded, "one", "2026-12-01", false).expect("rates"),
        rate_entry(&tools, &loaded, "two", "2026-12-02", false).expect("rates"),
    );
    assert!(record::same_findings(&first.record, &second.record), "{}\n{}", record::text(&first.record), record::text(&second.record));
    let dir = scratch("twice");
    assert!(record::write(&dir.join("rating.json"), &first.record).expect("writes"));
    let before = std::fs::read(dir.join("rating.json")).expect("reads");
    assert!(!record::write(&dir.join("rating.json"), &second.record).expect("writes"));
    assert_eq!(std::fs::read(dir.join("rating.json")).expect("reads"), before);
    assert_eq!(first.code, second.code);
}

#[test]
fn a_script_with_a_step_the_driver_doesnt_know_is_refused() {
    for bad in [
        "scroll down",
        "press",
        "press Tab Tab",
        "click Save now",
        "expect focus",
        "expect colour red",
        "width abc",
        "width 5",
        "text-zoom 900",
        "scripts off now",
        "evaluate alert(1)",
        "press Ta b!",
    ] {
        let text = json!({"steps": [bad]}).to_string();
        assert!(Steps::from_json(&text).is_err(), "{bad:?} was accepted");
    }
    assert!(Steps::from_json(&json!({"steps": ["scripts off", "scripts off"]}).to_string()).is_err(), "twice");
    assert!(Steps::from_json(&json!({"steps": ["press Tab"], "code": "alert(1)"}).to_string()).is_err(), "an entry carries no code");
    for good in [
        "press Tab",
        "press Shift+Tab",
        "click \"Play here\"",
        "expect focus \"Menu\"",
        "expect role button",
        "expect state expanded true",
        "expect origin www.youtube-nocookie.com",
        "expect no-origin",
        "scripts off",
        "reduced motion",
        "forced colours",
        "width 320",
        "text-zoom 200",
    ] {
        let step = webcraft_rate::script::Step::parse(good).unwrap_or_else(|e| panic!("{good:?}: {e}"));
        assert_eq!(step.text(), good, "a step reads back as it was written");
    }
}

// ---- the server ----

fn get(addr: std::net::SocketAddr, path: &str) -> String {
    use std::io::{Read, Write};
    let mut stream = std::net::TcpStream::connect(addr).expect("connects");
    write!(stream, "GET /{path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n").expect("writes");
    let mut out = String::new();
    stream.read_to_string(&mut out).expect("reads");
    out
}

#[test]
fn the_server_listens_on_loopback_only_and_sends_the_page_csp_unchanged() {
    let files = vec![("index.html".to_owned(), b"<p>hi</p>".to_vec())];
    let server = Server::start(&files, Some(PAGE_CSP)).expect("starts");
    assert!(server.addr().ip().is_loopback(), "{}", server.addr());
    assert_eq!(server.addr().ip().to_string(), "127.0.0.1");
    let answer = get(server.addr(), "");
    assert!(answer.starts_with("HTTP/1.1 200 OK"), "{answer}");
    assert!(answer.contains(&format!("Content-Security-Policy: {PAGE_CSP}\r\n")), "the header is the constant, verbatim");
    assert!(answer.contains("Referrer-Policy: no-referrer"));
    assert!(get(server.addr(), "missing").starts_with("HTTP/1.1 404"));
    assert_eq!(
        PAGE_CSP,
        "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'",
        "n3xu5's PAGE_CSP, as copied on 2026-11-30"
    );
}

#[test]
fn the_no_script_policy_is_the_page_policy_with_only_script_src_changed() {
    let none = no_script_csp();
    assert_eq!(none, PAGE_CSP.replace("script-src 'self'", "script-src 'none'"));
    assert!(none.contains("script-src 'none'") && !none.contains("script-src 'self'"));
    assert_eq!(none.split("; ").count(), PAGE_CSP.split("; ").count(), "no directive added or dropped");
    let files = vec![("index.html".to_owned(), b"x".to_vec())];
    let plain = Server::start(&files, None).expect("starts");
    assert!(!get(plain.addr(), "").contains("Content-Security-Policy"), "a server with no policy sends none");
}

#[test]
fn every_committed_record_matches_its_entry() {
    let mut wrong = Vec::new();
    let folders = catalogue::folders(&catalogue_dir()).expect("the catalogue");
    assert!(folders.len() >= 27, "the catalogue has an entry for each element");
    for dir in folders {
        wrong.extend(recheck(&dir));
    }
    assert_eq!(wrong, Vec::<String>::new());
}

#[test]
fn the_fixture_is_a_page_with_a_language_a_title_a_sticky_header_and_a_main_with_an_h1() {
    let fx = fixture::build(&[Element::new(Tag::P, "Text").with_text("x")]).expect("builds");
    let html = &fx.files.iter().find(|f| f.path == "index.html").expect("index").contents;
    assert!(
        html.contains("<html lang=\"en\">")
            && html.contains("<title>Fixture page</title>")
            && html.contains("<header")
            && html.contains("<main")
            && html.contains("<h1>")
    );
    let css = &fx.files.iter().find(|f| f.path == "style.css").expect("css").contents;
    assert!(css.contains("position: sticky") && css.contains("prefers-color-scheme: dark"), "sticky, and a dark mode from the preset");
    assert_eq!(fx.hash.len(), 64);
    assert_eq!(fx.hash, fixture::build(&[Element::new(Tag::P, "Text").with_text("x")]).expect("builds").hash, "the same fragment, the same hash");
    assert_ne!(fx.hash, fixture::build(&[Element::new(Tag::P, "Text").with_text("y")]).expect("builds").hash);
}

/// What was sent in each field of the catalogue's contact form comes back in the page, in the field and in words, and only as text.
#[test]
fn what_is_sent_in_a_form_comes_back_as_text() {
    let folder = webcraft_rate::catalogue::catalogue_dir().join("contact-form");
    let loaded = webcraft_rate::catalogue::load(&folder).expect("the entry");
    let html = webcraft_rate::data::sent_back(&loaded.fragment, webcraft_rate::checks::HOSTILE).expect("an answer").expect("it has fields");
    let scan = webcraft_rate::html::scan(&html);
    assert_eq!(scan.hostile_elements, 0);
    assert!(scan.reader_fields >= 3 && html.matches("&lt;webcraft-hostile").count() >= scan.reader_fields * 2, "{html}");
    let card = webcraft_rate::catalogue::load(&folder.with_file_name("card")).expect("the entry");
    assert_eq!(webcraft_rate::data::sent_back(&card.fragment, "x").expect("no fault"), None);
}
