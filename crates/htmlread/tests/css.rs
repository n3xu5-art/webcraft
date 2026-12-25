//! Reading stylesheets: the exporter's golden `style.css`, each selector kind and its reason, strings,
//! comments, `!important`, each media form, and the caps.

use std::fs;
use std::path::PathBuf;

use webcraft_htmlread::css::{CssLimits, Media, Sheet};

fn golden(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../export/tests/golden").join(name);
    fs::read_to_string(path).expect("a golden file")
}

fn read(css: &str) -> Sheet {
    Sheet::parse(css, CssLimits::default())
}

/// The first rule's declarations as `name: value` strings.
fn decls(sheet: &Sheet, rule: usize) -> Vec<String> {
    let r = sheet.rules.get(rule).expect("a rule");
    r.decls.iter().map(|d| format!("{}: {}{}", d.name, d.value, if d.important { " !important" } else { "" })).collect()
}

fn skipped(sheet: &Sheet) -> Vec<(&str, &str)> {
    sheet.skipped.iter().map(|s| (s.text.as_str(), s.reason)).collect()
}

#[test]
fn the_golden_sheet_reads_rule_by_rule_with_its_media() {
    let sheet = read(&golden("style.css"));
    assert!(!sheet.truncated);
    // The menu's rules are among them: the import knows them as WebCraft's own by their words, and says nothing of them.
    let menu = [("nav ul", "combinator"), ("nav ol", "combinator"), (":where(nav a[aria-current=\"page\"])", "pseudo-class")];
    assert_eq!(skipped(&sheet), [&[("*::before", "pseudo-element"), ("*::after", "pseudo-element")][..], &menu].concat());
    // Each rule's selectors, in source order, then its media.
    let shown: Vec<(String, Media)> = sheet
        .rules
        .iter()
        .map(|r| {
            let names: Vec<String> = r
                .selectors
                .iter()
                .map(|s| {
                    let mut t = s.ty.clone().unwrap_or_else(|| if s.classes.is_empty() && !s.root { "*".into() } else { String::new() });
                    for c in &s.classes {
                        t.push('.');
                        t.push_str(c);
                    }
                    if s.root {
                        t.push_str(":root");
                    }
                    t
                })
                .collect();
            (names.join(", "), r.media)
        })
        .collect();
    let all = Media::All;
    let wide = Media::MinWidth(768.0);
    let expected: Vec<(&str, Media)> = vec![
        ("*", all),
        ("img", all),
        ("body, h1, h2, h3, h4, h5, h6, p, ul, ol, figure, blockquote", all),
        ("ul, ol", all),
        ("body", all),
        ("h1", all),
        ("h2", all),
        ("h3", all),
        ("h4", all),
        ("h5", all),
        ("h6", all),
        ("a", all),
        (":root", all),
        ("body", all),
        (".site-header", all),
        (".menu", all),
        (".content", all),
        (".title", all),
        (".intro", all),
        (".cards", all),
        (".card", all),
        (".site-header", wide),
        (".menu", wide),
        (".cards", wide),
    ];
    let expected: Vec<(String, Media)> = expected.into_iter().map(|(n, m)| (n.to_string(), m)).collect();
    assert_eq!(shown, expected);
    assert_eq!(decls(&sheet, 0), ["box-sizing: border-box"]);
    assert_eq!(decls(&sheet, 1), ["max-width: 100%", "height: auto"]);
    assert_eq!(decls(&sheet, 12), ["color-scheme: light"]);
    assert_eq!(decls(&sheet, 21), ["justify-content: space-between", "align-items: center", "padding: 16px 32px", "flex-direction: row"]);
    assert_eq!(decls(&sheet, 23), ["grid-template-columns: minmax(0, 1fr) minmax(0, 1fr)"]);
}

#[test]
fn each_selector_kind_is_read_or_skipped_with_its_reason() {
    let sheet = read(
        "p {a:1} * {a:1} .note.wide {a:1} p.note {a:1} :root {a:1} html:root {a:1} P.Note {a:1} .a.a {a:1} \
         #id {a:1} a[href] {a:1} a:hover {a:1} :not(.x) {a:1} p::before {a:1} p:after {a:1} p:first-line {a:1} \
         ul li {a:1} ul > li {a:1} h1 + p {a:1} h1 ~ p {a:1} svg|a {a:1} .1x {a:1} p% {a:1} :root(x) {a:1}",
    );
    let read_ok: Vec<(Option<&str>, Vec<&str>, bool)> =
        sheet.rules.iter().flat_map(|r| &r.selectors).map(|s| (s.ty.as_deref(), s.classes.iter().map(String::as_str).collect(), s.root)).collect();
    assert_eq!(
        read_ok,
        [
            (Some("p"), vec![], false),
            (None, vec![], false),
            (None, vec!["note", "wide"], false),
            (Some("p"), vec!["note"], false),
            (None, vec![], true),
            (Some("html"), vec![], true),
            (Some("p"), vec!["Note"], false), // the type is not case-sensitive, a class is
            (None, vec!["a", "a"], false),
        ]
    );
    assert_eq!(
        skipped(&sheet),
        [
            ("#id", "id"),
            ("a[href]", "attribute"),
            ("a:hover", "pseudo-class"),
            (":not(.x)", "pseudo-class"),
            ("p::before", "pseudo-element"),
            ("p:after", "pseudo-element"),
            ("p:first-line", "pseudo-element"),
            ("ul li", "combinator"),
            ("ul > li", "combinator"),
            ("h1 + p", "combinator"),
            ("h1 ~ p", "combinator"),
            ("svg|a", "namespace"),
            (".1x", "invalid class name"),
            ("p%", "unsupported selector"),
            (":root(x)", "pseudo-class"),
        ]
    );
}

#[test]
fn the_rest_of_a_list_still_applies_when_one_selector_is_skipped() {
    let sheet = read("h1, a:hover, .x, ul li { color: red }");
    assert_eq!(sheet.rules.len(), 1);
    assert_eq!(sheet.rules.first().map(|r| r.selectors.len()), Some(2));
    assert_eq!(skipped(&sheet), [("a:hover", "pseudo-class"), ("ul li", "combinator")]);
    // A rule whose selectors are all skipped is not a rule.
    let none = read("a:hover { color: red }");
    assert!(none.rules.is_empty());
    assert_eq!(skipped(&none), [("a:hover", "pseudo-class")]);
    // Commas in parentheses or strings do not split a list, and empty entries are listed.
    let tricky = read(":is(a, b), .x, , [title=\"a,b\"] { color: red }");
    assert_eq!(tricky.rules.first().map(|r| r.selectors.len()), Some(1));
    assert_eq!(skipped(&tricky), [(":is(a, b)", "pseudo-class"), ("", "empty selector"), ("[title=\"a,b\"]", "attribute")]);
}

#[test]
fn class_names_are_unescaped() {
    let sheet = read(".sm\\:p-4 {a:1} .\\31 23 {a:1} .caf\\e9 {a:1}");
    let classes: Vec<&str> = sheet.rules.iter().flat_map(|r| &r.selectors).flat_map(|s| &s.classes).map(String::as_str).collect();
    assert_eq!(classes, ["sm:p-4", "123", "caf\u{e9}"]);
}

#[test]
fn comments_strings_and_escapes_never_end_a_block_or_a_declaration() {
    let sheet = read(
        "/* a { color: red } */ a /* x */ { content: \"}{;\"; /* ; */ color: blue }\n\
         b { content: 'it\\'s; }'; background: url(data:image/png;base64,AA==); margin: 0 }\n\
         c { font-family: \"a/*b*/c\"; padding: 1px }",
    );
    assert_eq!(sheet.rules.len(), 3);
    assert_eq!(decls(&sheet, 0), ["content: \"}{;\"", "color: blue"]);
    assert_eq!(decls(&sheet, 1), ["content: 'it\\'s; }'", "background: url(data:image/png;base64,AA==)", "margin: 0"]);
    assert_eq!(decls(&sheet, 2), ["font-family: \"a/*b*/c\"", "padding: 1px"]);
    assert!(sheet.skipped.is_empty());
}

#[test]
fn an_unclosed_string_ends_at_its_line_and_an_unclosed_comment_at_the_end() {
    let sheet = read("a { content: \"oops\n color: red }\nb { color: blue }");
    assert_eq!(sheet.rules.len(), 2);
    assert_eq!(decls(&sheet, 1), ["color: blue"]);
    let sheet = read("a { color: red } /* never closed { b { color: blue }");
    assert_eq!(sheet.rules.len(), 1);
    let sheet = read("a { color: red; b: c");
    assert_eq!(decls(&sheet, 0), ["color: red", "b: c"]);
}

#[test]
fn declarations_have_lower_case_names_trimmed_values_and_important_taken_off() {
    let sheet = read("a { COLOR :  Red ; margin:0!important; padding: 1px ! IMPORTANT ;--Brand: #fff; --x:; : bad; bad; empty: ; width: 5px }");
    assert_eq!(decls(&sheet, 0), ["color: Red", "margin: 0 !important", "padding: 1px !important", "--Brand: #fff", "--x: ", "width: 5px"]);
    let first = sheet.rules.first().and_then(|r| r.decls.get(1)).expect("margin");
    assert!(first.important);
    assert_eq!(first.value, "0");
}

#[test]
fn legacy_comment_markers_and_statement_at_rules_are_handled() {
    let sheet = read("<!--\n@charset \"utf-8\";\n@import url(\"a;b.css\");\na { color: red }\n-->");
    assert_eq!(sheet.rules.len(), 1);
    assert_eq!(skipped(&sheet), [("@charset \"utf-8\"", "at-rule"), ("@import url(\"a;b.css\")", "at-rule")]);
}

#[test]
fn each_media_form_is_read_and_the_others_are_listed_whole() {
    let sheet = read(
        "@media (min-width: 768px) { a { x: 1 } }\n\
         @media screen and (min-width: 600.5px) { b { x: 2 } }\n\
         @MEDIA (prefers-color-scheme: dark) { c { x: 3 } }\n\
         @media (prefers-color-scheme: dark) and (min-width: 1024px) { d { x: 4 } }\n\
         @media screen and (min-width:1px) and (prefers-color-scheme: dark) { e { x: 5 } }\n\
         @media print { f { x: 6 } }\n\
         @media (min-width: 48em) { g { x: 7 } }\n\
         @media (max-width: 100px) { h { x: 8 } }\n\
         @media (prefers-color-scheme: light) { i { x: 9 } }\n\
         @media (min-width: 1px) and (min-width: 2px) { j { x: 10 } }\n\
         @media screen { k { x: 11 } }\n\
         @media (min-width: 5px) { @media (min-width: 6px) { l { x: 12 } } m { x: 13 } }\n\
         @font-face { font-family: x }\n\
         @keyframes spin { from { x: 1 } to { x: 2 } }\n\
         n { x: 14 }",
    );
    let media: Vec<Media> = sheet.rules.iter().map(|r| r.media).collect();
    assert_eq!(
        media,
        [
            Media::MinWidth(768.0),
            Media::MinWidth(600.5),
            Media::Dark,
            Media::MinWidthDark(1024.0),
            Media::MinWidthDark(1.0),
            Media::MinWidth(5.0), // m, after the nested block that was listed
            Media::All,
        ]
    );
    let heads: Vec<(&str, &str)> = skipped(&sheet);
    assert_eq!(
        heads,
        [
            ("@media print", "media query"),
            ("@media (min-width: 48em)", "media query"),
            ("@media (max-width: 100px)", "media query"),
            ("@media (prefers-color-scheme: light)", "media query"),
            ("@media (min-width: 1px) and (min-width: 2px)", "media query"),
            ("@media screen", "media query"),
            ("@media (min-width: 6px)", "nested at-rule"),
            ("@font-face", "at-rule"),
            ("@keyframes spin", "at-rule"),
        ]
    );
}

#[test]
fn caps_stop_the_read_and_set_truncated() {
    let limits = CssLimits { rules: 2, ..CssLimits::default() };
    let sheet = Sheet::parse("a{x:1} b{x:1} c{x:1} d{x:1}", limits);
    assert_eq!(sheet.rules.len(), 2);
    assert!(sheet.truncated);
    // Exactly at the cap is not over it.
    let sheet = Sheet::parse("a{x:1} b{x:1}", limits);
    assert!(!sheet.truncated);

    let limits = CssLimits { decls_per_rule: 2, ..CssLimits::default() };
    let sheet = Sheet::parse("a{x:1} b{x:1;y:2;z:3} c{x:1}", limits);
    assert_eq!(sheet.rules.len(), 1, "the rule that hit the cap is not kept, and nothing after it is read");
    assert!(sheet.truncated);

    let limits = CssLimits { selectors_per_rule: 2, ..CssLimits::default() };
    let sheet = Sheet::parse("a, b {x:1} c, d, e {x:1} f {x:1}", limits);
    assert_eq!(sheet.rules.len(), 1);
    assert!(sheet.truncated);

    let limits = CssLimits { value_len: 5, ..CssLimits::default() };
    let sheet = Sheet::parse("a{x:12345} b{x:123456} c{x:1}", limits);
    assert_eq!(sheet.rules.len(), 1);
    assert!(sheet.truncated);

    // The list of what was skipped is capped too.
    let limits = CssLimits { rules: 3, ..CssLimits::default() };
    let sheet = Sheet::parse("a:hover{x:1} b:hover{x:1} c:hover{x:1} d:hover{x:1}", limits);
    assert_eq!(sheet.skipped.len(), 3);
    assert!(sheet.truncated);
}

#[test]
fn deep_nesting_and_huge_input_do_not_use_the_stack() {
    std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(|| {
            for css in
                ["{".repeat(200_000), "@media (min-width: 1px) {".repeat(100_000), "a{".repeat(100_000), "\"".repeat(100_001), "/*".repeat(100_000)]
            {
                let sheet = read(&css);
                assert!(sheet.rules.len() <= 10_000);
            }
            let many = "a { color: red }\n".repeat(50_000);
            let sheet = read(&many);
            assert_eq!(sheet.rules.len(), 10_000);
            assert!(sheet.truncated);
        })
        .expect("a thread")
        .join()
        .expect("no overflow, no panic");
}
