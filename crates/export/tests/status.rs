//! The client's status page of a review draft (`docs/design.md` §16.3, WC-22c): its words, its structure, that it holds nothing
//! that runs or reaches out, that every value is escaped, that the layer's bar links to it only when it exists, and that its
//! colours read in both themes. Golden files are `tests/golden/status/<variant>.html`; bless them with
//! `WEBCRAFT_BLESS=1 cargo test -p webcraft-export --test status` and read the diff.

use std::path::PathBuf;

use webcraft_export::{LAYER_CSS, LAYER_JS, LiveState, OutFile, ReviewOptions, STATUS_PATH, StatusFacts, number_status, review, review_with_status};

mod common;
use common::slice::slice_site;

fn facts(live: LiveState) -> StatusFacts {
    StatusFacts {
        site: "Chair Co.".into(),
        draft: None,
        made: "3 December 2026".into(),
        live,
        notes: 0,
        approve: "in WebCraft, open Publish, choose this draft and press Make live, then confirm.".into(),
        put_back: "in WebCraft, open Publish, choose the earlier version that was live and press Put back, then confirm.".into(),
    }
}

fn status_of(files: &[OutFile]) -> &str {
    &files.iter().find(|f| f.path == STATUS_PATH).expect("a status page").contents
}

fn golden(name: &str, got: &str) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/status").join(format!("{name}.html"));
    if std::env::var_os("WEBCRAFT_BLESS").is_some() {
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("makes the folder");
        std::fs::write(&path, got).expect("writes the golden file");
        return;
    }
    let want = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert_eq!(got, want, "{name} differs from its golden file");
}

#[test]
fn a_draft_with_nothing_live_matches_its_golden_file() {
    let files = review_with_status(&slice_site(), &ReviewOptions::default(), &facts(LiveState::Nothing)).expect("exports");
    golden("nothing-live", status_of(&files));
}

#[test]
fn a_numbered_draft_beside_a_live_version_matches_its_golden_file() {
    let mut f = facts(LiveState::Version { label: "3".into(), since: Some("1 December 2026".into()) });
    f.draft = Some("4".into());
    f.notes = 2;
    let files = review_with_status(&slice_site(), &ReviewOptions::default(), &f).expect("exports");
    golden("live-version", status_of(&files));
}

#[test]
fn a_host_that_numbers_the_draft_later_has_it_said_and_nothing_else_changes() {
    let files = review_with_status(&slice_site(), &ReviewOptions::default(), &facts(LiveState::Nothing)).expect("exports");
    assert!(status_of(&files).contains("This is a draft, made 3 December 2026."));
    let numbered = number_status(&files, "7");
    assert!(status_of(&numbered).contains("This is draft 7, made 3 December 2026."));
    for (a, b) in files.iter().zip(&numbered) {
        assert_eq!(a.path, b.path);
        if a.path != STATUS_PATH {
            assert_eq!(a.contents, b.contents, "{} changed", a.path);
        }
    }
    // The number is text on a page, escaped like the rest.
    assert!(status_of(&number_status(&files, "<b>")).contains("This is draft &lt;b&gt;, made"));
}

#[test]
fn the_page_is_a_plain_page_with_landmarks_a_heading_and_a_list_and_nothing_that_runs_or_reaches_out() {
    let files = review_with_status(&slice_site(), &ReviewOptions::default(), &facts(LiveState::Unknown)).expect("exports");
    let page = status_of(&files);
    for want in [
        "<html lang=\"en\">",
        "<title>Chair Co.: where this draft stands</title>",
        "<nav aria-label=\"Draft\">",
        "<main>",
        "<h1>",
        "<ul>",
        "<li>To approve this draft: ",
        "<li>To put the last version back: ",
    ] {
        assert!(page.contains(want), "{want}\n{page}");
    }
    assert_eq!(page.matches("<h1>").count(), 1);
    assert!(page.contains("This page couldn't find out which version is live."));
    assert!(page.contains("<a href=\"../index.html\">Back to the draft</a>"), "{page}");
    // Nothing runs, posts, loads or reaches another site; the one thing it links to besides the draft is the layer's stylesheet.
    for never in [
        "<script", "<form", "<img", "<iframe", "<object", "<embed", "<video", "<audio", "<style", " onclick", " onload", " onerror", "http://",
        "https://", "src=", "@import", "url(",
    ] {
        assert!(!page.contains(never), "the page holds {never:?}\n{page}");
    }
    assert_eq!(page.matches("href=").count(), 2, "{page}");
    assert!(page.contains("<link rel=\"stylesheet\" href=\"review.css\">"));
}

#[test]
fn every_value_is_escaped() {
    let mut f = facts(LiveState::Version { label: "<i>".into(), since: Some("\"soon\" & <later>".into()) });
    f.site = "<script>alert(1)</script> & \"Co.\"".into();
    f.draft = Some("<b>".into());
    f.made = "<today>".into();
    f.approve = "press <Make live> & \"go\"".into();
    f.put_back = "<back>".into();
    let files = review_with_status(&slice_site(), &ReviewOptions::default(), &f).expect("exports");
    let page = status_of(&files);
    assert!(
        !page.contains("<script") && !page.contains("<i>") && !page.contains("<b>") && !page.contains("<today>") && !page.contains("<back>"),
        "{page}"
    );
    for want in [
        "&lt;script&gt;alert(1)&lt;/script&gt; &amp;",
        "Version &lt;i&gt; has been live since &quot;soon&quot; &amp; &lt;later&gt;",
        "press &lt;Make live&gt; &amp;",
    ] {
        assert!(page.contains(want), "{want}\n{page}");
    }
}

#[test]
fn words_that_are_too_long_or_hold_a_control_character_are_refused() {
    let mut f = facts(LiveState::Nothing);
    f.site = "x".repeat(2001);
    assert!(review_with_status(&slice_site(), &ReviewOptions::default(), &f).is_err());
    let mut f = facts(LiveState::Nothing);
    f.approve = "a\u{0}b".into();
    assert!(review_with_status(&slice_site(), &ReviewOptions::default(), &f).is_err());
}

#[test]
fn the_bar_links_to_the_page_only_when_the_draft_has_one() {
    let with = review_with_status(&slice_site(), &ReviewOptions::default(), &facts(LiveState::Nothing)).expect("exports");
    let without = review(&slice_site(), &ReviewOptions::default()).expect("exports");
    assert_eq!(with.last().map(|f| f.path.as_str()), Some(STATUS_PATH), "the page is written last");
    assert!(without.iter().all(|f| f.path != STATUS_PATH));
    for f in with.iter().filter(|f| f.path.ends_with(".html") && !f.path.contains('/') && f.path != STATUS_PATH) {
        assert!(f.contents.contains(" data-review-status=\"review/status.html\">"), "{}", f.path);
    }
    for f in without.iter().filter(|f| f.path.ends_with(".html")) {
        assert!(!f.contents.contains("data-review-status"), "{}", f.path);
    }
    // Apart from that one attribute and the extra page, it is the same draft.
    for (a, b) in with.iter().zip(&without) {
        assert_eq!(a.contents.replace(" data-review-status=\"review/status.html\"", ""), b.contents, "{}", a.path);
    }
    // The layer takes only that exact page, as a plain link beside Help, and has no other way to reach out for it.
    assert!(LAYER_JS.contains("body.dataset.reviewStatus === \"review/status.html\""));
    assert!(LAYER_JS.contains("h(\"a\", { href: cfg.status }, T.status)") && LAYER_JS.contains("status: \"Status\""));
}

/// `(r, g, b)` of `#rrggbb`.
fn rgb(hex: &str) -> [f64; 3] {
    let v = |i: usize| f64::from(u8::from_str_radix(&hex[i..i + 2], 16).expect("a hex colour")) / 255.0;
    [v(1), v(3), v(5)]
}

fn luminance(hex: &str) -> f64 {
    let [r, g, b] = rgb(hex).map(|c| if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn contrast(a: &str, b: &str) -> f64 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// The value of custom property `name` in `css` (the first one in it).
fn token(css: &str, name: &str) -> String {
    let at = css.find(&format!("{name}: #")).unwrap_or_else(|| panic!("no {name}"));
    let from = at + name.len() + 2;
    css[from..from + 7].to_owned()
}

#[test]
fn the_page_reads_at_four_and_a_half_to_one_in_both_themes() {
    let dark_at = LAYER_CSS.find("@media (prefers-color-scheme: dark)").expect("a dark set");
    let (light, dark) = (&LAYER_CSS[..dark_at], &LAYER_CSS[dark_at..]);
    // The page's text, its small print and its links, each on the page's own background.
    for (theme, css) in [("light", light), ("dark", dark)] {
        let paper = token(css, "--wcr-paper");
        for name in ["--wcr-ink", "--wcr-muted", "--wcr-accent"] {
            let ratio = contrast(&token(css, name), &paper);
            assert!(ratio >= 4.5, "{theme} {name} on the page is {ratio:.2}:1");
        }
    }
    // And the page's rules use exactly those tokens, so the check above is about what it shows.
    let rules = &LAYER_CSS[LAYER_CSS.find(".wcr-status-page {").expect("the page's rules")..];
    for want in ["color: var(--wcr-ink)", "background: var(--wcr-paper)", "color: var(--wcr-accent)", "color: var(--wcr-muted)"] {
        assert!(rules.contains(want), "{want}");
    }
    assert!(!rules.contains('#'), "the page's rules use tokens, never a colour of their own");
    // The bar's link is the bar's colours, as its buttons are.
    for theme_css in [light, dark] {
        assert!(contrast(&token(theme_css, "--wcr-dock-ink"), &token(theme_css, "--wcr-dock-btn")) >= 4.5);
    }
    assert!(LAYER_CSS.contains(".wcr-dock a {") && LAYER_CSS.contains(".wcr-dock a:focus-visible"));
}
