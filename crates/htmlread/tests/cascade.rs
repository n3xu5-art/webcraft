//! The cascade: the golden page with the golden sheet, specificity and source order, the `style`
//! attribute and `!important`, media, custom properties and `var()`, and hostile sizes.

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use proptest::prelude::*;
use webcraft_htmlread::css::{At, CssLimits, Declared, Sheet, Unresolved, inline, style_text, stylesheet_links};
use webcraft_htmlread::{Limits, Tree, parse};

fn golden(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../export/tests/golden").join(name);
    fs::read_to_string(path).expect("a golden file")
}

fn at(width: f64) -> At {
    At { width, dark: false }
}

/// The position of the first element named `name` in `Tree::elements` order.
fn pos(tree: &Tree, name: &str) -> usize {
    tree.elements().position(|e| e.name == name).unwrap_or_else(|| panic!("no <{name}>"))
}

/// The value of `property` on the element at `index`.
fn value<'a>(declared: &'a [Declared], index: usize, property: &str) -> Option<&'a str> {
    declared.get(index).and_then(|d| d.get(property)).map(|d| d.value.as_str())
}

/// A page whose one `style` element holds `css`, with `body` as its body.
fn page(css: &str, body: &str) -> Tree {
    parse(&format!("<!doctype html><html><head><style>{css}</style></head><body>{body}</body></html>"), Limits::default())
}

fn run(css: &str, body: &str, at: At) -> (Tree, Vec<Declared>, Vec<Unresolved>) {
    let tree = page(css, body);
    let sheet = Sheet::parse(&style_text(&tree), CssLimits::default());
    let (declared, unresolved) = sheet.cascade(&tree, at);
    (tree, declared, unresolved)
}

#[test]
fn the_golden_page_with_the_golden_sheet() {
    let tree = parse(&golden("index.html"), Limits::default());
    // The page links its sheet; the caller reads it.
    assert_eq!(stylesheet_links(&tree), ["style.css"]);
    let sheet = Sheet::parse(&golden("style.css"), CssLimits::default());
    let header = pos(&tree, "header");

    let (small, unresolved) = sheet.cascade(&tree, at(375.0));
    assert!(unresolved.is_empty(), "{unresolved:?}");
    assert_eq!(small.len(), tree.elements().count());
    assert_eq!(value(&small, header, "display"), Some("flex"));
    assert_eq!(value(&small, header, "flex-direction"), Some("column"));
    assert_eq!(value(&small, header, "align-items"), Some("flex-start"));

    let (wide, _) = sheet.cascade(&tree, at(1024.0));
    assert_eq!(value(&wide, header, "display"), Some("flex"));
    // The breakpoint rule comes later, at the same specificity: it wins.
    assert_eq!(value(&wide, header, "flex-direction"), Some("row"));
    assert_eq!(value(&wide, header, "align-items"), Some("center"));
    assert_eq!(value(&wide, header, "padding"), Some("16px 32px"));
    // The boundary: 768 applies, just under does not.
    assert_eq!(value(&sheet.cascade(&tree, at(768.0)).0, header, "flex-direction"), Some("row"));
    assert_eq!(value(&sheet.cascade(&tree, at(767.99)).0, header, "flex-direction"), Some("column"));
    // A header has no `*` declaration but box-sizing, from the `*` rule.
    assert_eq!(value(&small, header, "box-sizing"), Some("border-box"));

    // `body, h1, …` lists match each of their members.
    for name in ["body", "h1", "h2", "p", "ul"] {
        assert_eq!(value(&small, pos(&tree, name), "margin"), Some("0"), "{name}");
    }
    assert_eq!(value(&small, pos(&tree, "article"), "margin"), None);
    // `ul, ol` and then the list rule: padding-left only.
    assert_eq!(value(&small, pos(&tree, "ul"), "padding-left"), Some("24px"));
    // Specificity: `.title` (a class) over `h1` (a type), whatever the order.
    assert_eq!(value(&small, pos(&tree, "h1"), "font-size"), Some("2.5rem"));
    assert_eq!(value(&small, pos(&tree, "h2"), "font-size"), Some("1.5rem"));
    // `:root` matches `html`; `body` has both of its rules merged in order.
    assert_eq!(value(&small, pos(&tree, "html"), "color-scheme"), Some("light"));
    let body = pos(&tree, "body");
    assert_eq!(value(&small, body, "line-height"), Some("1.2"));
    assert_eq!(value(&small, body, "background-color"), Some("#ffffff"));
    assert_eq!(value(&small, body, "color"), Some("#1a1a1a"));
    assert_eq!(value(&small, pos(&tree, "img"), "max-width"), Some("100%"));
    // The grid has one column below the breakpoint and two from it.
    let cards = tree.elements().position(|e| e.attr("class") == Some("cards")).expect("the cards");
    assert_eq!(value(&small, cards, "grid-template-columns"), Some("minmax(0, 1fr)"));
    assert_eq!(value(&wide, cards, "grid-template-columns"), Some("minmax(0, 1fr) minmax(0, 1fr)"));
}

#[test]
fn specificity_beats_order_and_order_breaks_ties() {
    let body = r#"<p class="a b">x</p>"#;
    let (tree, d, _) =
        run("p { color: red } .a { color: green } p.a { color: blue } .b { color: pink } * { color: black; margin: 1px }", body, at(1000.0));
    let p = pos(&tree, "p");
    assert_eq!(value(&d, p, "color"), Some("blue")); // p.a: 11
    assert_eq!(value(&d, p, "margin"), Some("1px")); // only `*` has it

    let (tree, d, _) = run(".a { color: green } .b { color: pink }", body, at(1000.0));
    assert_eq!(value(&d, pos(&tree, "p"), "color"), Some("pink")); // equal: later wins
    let (tree, d, _) = run(".b { color: pink } .a { color: green }", body, at(1000.0));
    assert_eq!(value(&d, pos(&tree, "p"), "color"), Some("green"));

    // A rule applies at the highest specificity of its selectors that match.
    let (tree, d, _) = run("p.a, .zz { color: blue } .a { color: green }", body, at(1000.0));
    assert_eq!(value(&d, pos(&tree, "p"), "color"), Some("blue"));
    // Two classes beat one; an element with only one of them doesn't match.
    let (tree, d, _) = run(".a.b { color: one } .a { color: two }", r#"<p class="a b">x</p><p class="a">y</p>"#, at(1000.0));
    let ps: Vec<usize> = tree.elements().enumerate().filter(|(_, e)| e.name == "p").map(|(i, _)| i).collect();
    assert_eq!(value(&d, ps[0], "color"), Some("one"));
    assert_eq!(value(&d, ps[1], "color"), Some("two"));
    // `:root` (10) beats a type (1) in either order.
    for css in ["html { color: red } :root { color: blue }", ":root { color: blue } html { color: red }"] {
        let (tree, d, _) = run(css, "", at(1000.0));
        assert_eq!(value(&d, pos(&tree, "html"), "color"), Some("blue"), "{css}");
    }
    // A type is compared in lower case, classes exactly, from white space of any kind.
    let (tree, d, _) = run("div.x { color: red } .X { color: no }", "<DIV class=' \tx\n  y '>t</DIV>", at(1000.0));
    assert_eq!(value(&d, pos(&tree, "div"), "color"), Some("red"));
}

#[test]
fn only_the_first_thirty_two_classes_are_looked_at() {
    let classes: Vec<String> = (0..40).map(|i| format!("c{i}")).collect();
    let body = format!(r#"<p class="{}">x</p>"#, classes.join(" "));
    let (tree, d, _) = run(".c31 { a: yes } .c32 { b: no } .c39 { c: no }", &body, at(1000.0));
    let p = pos(&tree, "p");
    assert_eq!(value(&d, p, "a"), Some("yes"));
    assert_eq!(value(&d, p, "b"), None);
    assert_eq!(value(&d, p, "c"), None);
}

#[test]
fn the_style_attribute_comes_after_the_rules_and_important_beats_it() {
    let rules = ".a { color: blue; margin: 1px; padding: 2px !important }";
    let (tree, d, _) = run(rules, r#"<p class="a" style="color: green; padding: 9px; width: 3px">x</p>"#, at(1000.0));
    let p = pos(&tree, "p");
    assert_eq!(value(&d, p, "color"), Some("green")); // the attribute beats a rule, whatever its specificity
    assert_eq!(value(&d, p, "margin"), Some("1px"));
    assert_eq!(value(&d, p, "padding"), Some("2px")); // `!important` in a rule beats the attribute
    assert!(d.get(p).and_then(|d| d.get("padding")).is_some_and(|d| d.important));
    assert_eq!(value(&d, p, "width"), Some("3px"));
    // An important declaration in the attribute beats an important one in a rule.
    let (tree, d, _) = run(rules, r#"<p class="a" style="padding: 9px !important">x</p>"#, at(1000.0));
    assert_eq!(value(&d, pos(&tree, "p"), "padding"), Some("9px"));
    // Important beats specificity and order within the rules.
    let (tree, d, _) = run("p { color: red !important } p.a { color: blue }", r#"<p class="a">x</p>"#, at(1000.0));
    assert_eq!(value(&d, pos(&tree, "p"), "color"), Some("red"));
    // The attribute helper reads the same block on its own.
    let tree = parse(r#"<p style="Color: red; margin: 0 !important"></p>"#, Limits::default());
    let el = tree.elements().next().expect("the p");
    let got: Vec<(String, String, bool)> = inline(el).into_iter().map(|d| (d.name, d.value, d.important)).collect();
    assert_eq!(got, [("color".to_string(), "red".to_string(), false), ("margin".to_string(), "0".to_string(), true)]);
}

#[test]
fn media_decides_which_rules_apply() {
    let css = "p { color: a } @media (min-width: 600px) { p { color: b } } @media (prefers-color-scheme: dark) { p { color: c } } \
               @media (min-width: 900px) and (prefers-color-scheme: dark) { p { color: d } }";
    let body = "<p>x</p>";
    let color = |width: f64, dark: bool| {
        let (tree, d, _) = run(css, body, At { width, dark });
        value(&d, pos(&tree, "p"), "color").map(str::to_string)
    };
    assert_eq!(color(300.0, false).as_deref(), Some("a"));
    assert_eq!(color(600.0, false).as_deref(), Some("b"));
    assert_eq!(color(300.0, true).as_deref(), Some("c"));
    assert_eq!(color(600.0, true).as_deref(), Some("c")); // the dark rule is later than the width one
    assert_eq!(color(900.0, true).as_deref(), Some("d"));
    assert_eq!(color(f64::NAN, false).as_deref(), Some("a"));
}

#[test]
fn a_root_custom_property_and_a_dark_block_resolve_a_var() {
    let css = ":root { --brand: #112233; --gap: 8px } body { background-color: var(--brand); padding: var(--gap) var(--gap) } \
               @media (prefers-color-scheme: dark) { :root { --brand: #ddeeff } }";
    let (tree, light, unresolved) = run(css, "", at(1000.0));
    assert!(unresolved.is_empty(), "{unresolved:?}");
    let body = pos(&tree, "body");
    assert_eq!(value(&light, body, "background-color"), Some("#112233"));
    assert_eq!(value(&light, body, "padding"), Some("8px 8px"));
    // The root keeps its custom properties, as cascaded.
    assert_eq!(value(&light, pos(&tree, "html"), "--brand"), Some("#112233"));
    let (_, dark, _) = run(css, "", At { width: 1000.0, dark: true });
    assert_eq!(value(&dark, body, "background-color"), Some("#ddeeff"));
    // Custom properties cascade like others: `:root` (10) over `html` (1), `!important` over both.
    let (tree, d, _) =
        run(":root { --a: 1 } html { --a: 2 } html { --b: 1 !important } :root { --b: 2 } p { x: var(--a) var(--b) }", "<p>t</p>", at(1.0));
    assert_eq!(value(&d, pos(&tree, "p"), "x"), Some("1 1"));
    // Names keep their case.
    let (tree, d, u) = run(":root { --Brand: red } p { x: var(--brand); y: var(--Brand) }", "<p>t</p>", at(1.0));
    let p = pos(&tree, "p");
    assert_eq!(value(&d, p, "y"), Some("red"));
    assert_eq!(value(&d, p, "x"), None);
    assert_eq!(u.len(), 1);
}

#[test]
fn fallbacks_nested_variables_and_strings() {
    let css = ":root { --brand: red; --a: var(--b); --b: 4px } p { \
               c1: var(--missing, blue); c2: var(--missing, var(--also-missing, green)); c3: var(--missing, var(--brand)); \
               c4: var(--brand, blue); c5: var(--missing, 1px, 2px); c6: var( --brand ); c7: calc(var(--b) + 1px); \
               c8: var(--a); c9: \"var(--brand)\"; c10: VAR(--brand); c11: avar(--brand); c12: var(--missing,) }";
    let (tree, d, u) = run(css, "<p>t</p>", at(1.0));
    assert!(u.is_empty(), "{u:?}");
    let p = pos(&tree, "p");
    let want = [
        ("c1", "blue"),
        ("c2", "green"),
        ("c3", "red"),
        ("c4", "red"),
        ("c5", "1px, 2px"),
        ("c6", "red"),
        ("c7", "calc(4px + 1px)"),
        ("c8", "4px"),
        ("c9", "\"var(--brand)\""),
        ("c10", "red"),
        ("c11", "avar(--brand)"),
        ("c12", ""),
    ];
    for (name, expected) in want {
        assert_eq!(value(&d, p, name), Some(expected), "{name}");
    }
    // The root's own custom property that names another is substituted too.
    assert_eq!(value(&d, pos(&tree, "html"), "--a"), Some("4px"));
}

#[test]
fn what_cannot_be_resolved_is_left_out_and_listed() {
    let css = ":root { --a: var(--b); --b: var(--a); --self: var(--self) } \
               p { width: var(--nope); color: var(--a); height: var(--self, 1px); margin: 0; x: var(--bad name); y: var(--oops }";
    let (tree, d, u) = run(css, "<p>t</p>", at(1.0));
    let p = pos(&tree, "p");
    assert_eq!(value(&d, p, "margin"), Some("0"));
    for gone in ["width", "color", "x", "y"] {
        assert_eq!(value(&d, p, gone), None, "{gone}");
    }
    // As in CSS, a property in a cycle is invalid, and a var() with a fallback then uses it.
    assert_eq!(value(&d, p, "height"), Some("1px"));
    let reason = |element: usize, property: &str| {
        u.iter().find(|r| r.element == element && r.property == property).map(|r| r.reason.clone()).unwrap_or_default()
    };
    assert!(reason(p, "width").contains("--nope"), "{u:?}");
    assert!(reason(p, "color").contains("cycle"), "{u:?}");
    assert!(!reason(p, "x").is_empty() && !reason(p, "y").is_empty(), "{u:?}");
    // The cyclic custom properties themselves are gone from the root, and listed.
    let html = pos(&tree, "html");
    assert_eq!(value(&d, html, "--a"), None);
    assert!(reason(html, "--a").contains("cycle"), "{u:?}");
}

#[test]
fn an_invalid_custom_property_gives_way_to_the_nearest_fallback() {
    // --b uses --a, which is in a cycle, with a fallback: --b is red. --c uses --missing with no
    // fallback inside, so --c is invalid, and var(--c, blue) is blue.
    let css = ":root { --a: var(--z); --z: var(--a); --b: var(--a, red); --c: 1px var(--missing) } \
               p { color: var(--b); background: var(--c, blue); border-color: var(--c) }";
    let (tree, d, u) = run(css, "<p>t</p>", at(1.0));
    let p = pos(&tree, "p");
    assert_eq!(value(&d, p, "color"), Some("red"));
    assert_eq!(value(&d, p, "background"), Some("blue"));
    assert_eq!(value(&d, p, "border-color"), None, "no fallback: {u:?}");
}

#[test]
fn custom_properties_elsewhere_are_kept_not_substituted_and_listed_once() {
    let css = "body { --x: 1; color: var(--x) } p { --y: 2 } div { --z: 3 }";
    let (tree, d, u) = run(css, "<p>a</p><div>b</div>", at(1.0));
    let body = pos(&tree, "body");
    assert_eq!(value(&d, body, "--x"), Some("1"));
    assert_eq!(value(&d, pos(&tree, "p"), "--y"), Some("2"));
    assert_eq!(value(&d, body, "color"), None);
    let unsupported: Vec<&Unresolved> = u.iter().filter(|r| r.reason.contains("outside the root")).collect();
    assert_eq!(unsupported.len(), 1, "{u:?}");
    assert_eq!((unsupported[0].element, unsupported[0].property.as_str()), (body, "--x"));
    assert_eq!(u.len(), 2, "the unsupported note and the color that named --x: {u:?}");
    // With no `html` element there is no root, so no variable is defined.
    let tree = parse("<style>:root { --a: 1 } p { x: var(--a) }</style><p>t</p>", Limits::default());
    let sheet = Sheet::parse(&style_text(&tree), CssLimits::default());
    let (d, u) = sheet.cascade(&tree, at(1.0));
    assert_eq!(value(&d, pos(&tree, "p"), "x"), None);
    assert_eq!(u.len(), 1);
}

#[test]
fn nesting_and_growth_are_capped() {
    // A chain of 40 custom properties, each naming the next.
    let mut css = String::from(":root {");
    for i in 0..40 {
        css.push_str(&format!(" --v{i}: var(--v{}); ", i + 1));
    }
    css.push_str(" --v40: end } p { x: var(--v0) }");
    let tree = page(&css, "<p>t</p>");
    let p = pos(&tree, "p");
    let sheet = Sheet::parse(&style_text(&tree), CssLimits::default());
    let (d, u) = sheet.cascade(&tree, at(1.0));
    assert_eq!(value(&d, p, "x"), None);
    assert!(u.iter().any(|r| r.element == p && r.reason.contains("nested more than 32")), "{u:?}");
    let deeper = Sheet::parse(&style_text(&tree), CssLimits { var_depth: 64, ..CssLimits::default() });
    assert_eq!(value(&deeper.cascade(&tree, at(1.0)).0, p, "x"), Some("end"));

    // Each level doubles the one below: past the value cap long before the last.
    let mut css = String::from(":root {");
    for i in 0..30 {
        css.push_str(&format!(" --d{i}: var(--d{}) var(--d{}); ", i + 1, i + 1));
    }
    css.push_str(" --d30: xxxxxxxxxx } p { x: var(--d0) }");
    let tree = page(&css, "<p>t</p>");
    let p = pos(&tree, "p");
    let sheet = Sheet::parse(&style_text(&tree), CssLimits::default());
    let (d, u) = sheet.cascade(&tree, at(1.0));
    assert_eq!(value(&d, p, "x"), None);
    assert!(u.iter().any(|r| r.element == p && r.reason.contains("65536 bytes")), "{u:?}");
}

#[test]
fn a_very_deep_var_nesting_does_not_use_the_stack() {
    std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(|| {
            let depth = 5_000;
            let mut value = String::from("end");
            for _ in 0..depth {
                value = format!("var(--m,{value})");
            }
            let css = format!("p {{ x: {value} }}");
            let tree = parse("<html><p>t</p></html>", Limits::default());
            let sheet = Sheet::parse(&css, CssLimits { var_depth: 1_000_000, ..CssLimits::default() });
            assert!(!sheet.truncated);
            let (d, u) = sheet.cascade(&tree, at(1.0));
            assert_eq!(value_of(&d, &tree), Some("end"), "{u:?}");
        })
        .expect("a thread")
        .join()
        .expect("no overflow, no panic");
}

fn value_of<'a>(d: &'a [Declared], tree: &Tree) -> Option<&'a str> {
    value(d, pos(tree, "p"), "x")
}

#[test]
fn a_style_attribute_over_the_limits_is_listed() {
    let many: String = (0..600).map(|i| format!("a{i}: {i};")).collect();
    let (tree, d, u) = run("", &format!(r#"<p style="{many}">t</p>"#), at(1.0));
    let p = pos(&tree, "p");
    assert_eq!(d.get(p).map(|d| d.decls.len()), Some(512));
    assert!(u.iter().any(|r| r.element == p && r.property == "style"), "{u:?}");
}

#[test]
fn style_text_and_stylesheet_links_read_the_page() {
    let tree = parse(
        "<head><link rel=\"stylesheet\" href=\"a.css\"><link rel=\"icon\" href=\"i.png\"><LINK REL='Alternate Stylesheet' href=' b.css '>\
         <link rel=stylesheet><link rel=stylesheet href=\"\"><style>a { x: 1 }</style><style></style><style>b { x: 2 }</style></head><body><p style=x>t</p></body>",
        Limits::default(),
    );
    assert_eq!(stylesheet_links(&tree), ["a.css", "b.css"]);
    assert_eq!(style_text(&tree), "a { x: 1 }\nb { x: 2 }");
}

#[test]
fn ten_thousand_rules_against_ten_thousand_elements_finish() {
    let mut css = String::new();
    let mut body = String::new();
    for i in 0..10_000 {
        // A class rule, a compound with a type, and every element in one big list's worth of shared rules.
        css.push_str(&format!(".c{i} {{ order: {i} }}\n"));
        body.push_str(&format!("<div class=\"c{i} shared\">x</div>"));
    }
    let tree = page(&css, &body);
    let sheet = Sheet::parse(&style_text(&tree), CssLimits::default());
    assert_eq!(sheet.rules.len(), 10_000);
    let start = Instant::now();
    let (d, u) = sheet.cascade(&tree, at(1000.0));
    // Matching is by index, not rules times elements: that would be a hundred million comparisons.
    assert!(start.elapsed() < Duration::from_secs(5), "{:?}", start.elapsed());
    assert!(u.is_empty());
    let first = pos(&tree, "div");
    assert_eq!(value(&d, first, "order"), Some("0"));
    assert_eq!(value(&d, first + 9_999, "order"), Some("9999"));
}

#[test]
fn a_cascade_that_would_cost_too_much_stops_and_says_where() {
    // Ten thousand `*` rules match everything: 10 000 rules times 8 000 elements is over the budget.
    let css = "* { a: 1 }\n".repeat(10_000);
    let body = "<p>x</p>".repeat(8_000);
    let tree = page(&css, &body);
    let sheet = Sheet::parse(&style_text(&tree), CssLimits::default());
    assert_eq!(sheet.rules.len(), 10_000);
    let (d, u) = sheet.cascade(&tree, at(1.0));
    assert_eq!(d.len(), tree.elements().count());
    let stop = u.iter().find(|r| r.property.is_empty()).expect("a note where it stopped");
    assert!(stop.reason.contains("work limit"));
    assert!(stop.element > 0 && d.get(stop.element).is_some_and(|d| d.decls.is_empty()));
    assert_eq!(d.last().map(|d| d.decls.len()), Some(0));
    assert_eq!(d.first().map(|d| d.decls.len()), Some(1));
}

// ---------------------------------------------------------------------------------------------
// Hostile input.

const SOUP: &[&str] = &[
    "{",
    "}",
    ";",
    ":",
    ",",
    "\"",
    "'",
    "\\",
    "/*",
    "*/",
    "/",
    "*",
    "(",
    ")",
    "[",
    "]",
    "@media",
    "@import",
    "@",
    ".",
    "#",
    "!important",
    "var(",
    "--x",
    "--y",
    "p",
    "a",
    ".c",
    ":root",
    "::before",
    "min-width",
    "(min-width: 3px)",
    "(prefers-color-scheme: dark)",
    " ",
    "\n",
    "1",
    "-",
    "<!--",
    "-->",
    "é",
];

fn soup() -> impl Strategy<Value = String> {
    proptest::collection::vec(proptest::sample::select(SOUP), 0..120).prop_map(|v| v.concat())
}

fn small_tree() -> Tree {
    parse(
        "<html><head><style>p{--x:1}</style></head><body class=c style=\"--x: var(--y); color: red\"><p class='c a' style='margin:var(--x)'>t<div class=c>u</div></p></body></html>",
        Limits::default(),
    )
}

proptest! {
    #[test]
    fn arbitrary_text_is_never_a_panic(css in ".{0,400}") {
        let sheet = Sheet::parse(&css, CssLimits::default());
        let tree = small_tree();
        let (declared, _) = sheet.cascade(&tree, at(500.0));
        prop_assert_eq!(declared.len(), tree.elements().count());
    }

    #[test]
    fn brace_and_quote_soup_is_never_a_panic(css in soup(), style in soup()) {
        let sheet = Sheet::parse(&css, CssLimits::default());
        let tree = parse(&format!("<html><body class=c style='{}'><p class=a>t</p></body></html>", style.replace('\'', "&#39;")), Limits::default());
        let (declared, _) = sheet.cascade(&tree, At { width: 400.0, dark: true });
        prop_assert_eq!(declared.len(), tree.elements().count());
        for tight in [CssLimits { rules: 2, decls_per_rule: 2, selectors_per_rule: 2, value_len: 8, var_depth: 2, ..CssLimits::DEFAULT }, CssLimits { var_depth: 0, ..CssLimits::default() }] {
            let sheet = Sheet::parse(&css, tight);
            let _ = sheet.cascade(&tree, at(400.0));
        }
    }

    #[test]
    fn caps_hold_whatever_the_text(css in soup()) {
        let limits = CssLimits { rules: 3, decls_per_rule: 3, selectors_per_rule: 3, value_len: 16, var_depth: 3, ..CssLimits::DEFAULT };
        let sheet = Sheet::parse(&css, limits);
        prop_assert!(sheet.rules.len() <= 3 && sheet.skipped.len() <= 3);
        for r in &sheet.rules {
            prop_assert!(r.decls.len() <= 3 && r.selectors.len() <= 3 && !r.selectors.is_empty());
            prop_assert!(r.decls.iter().all(|d| d.value.len() <= 16));
        }
    }
}
