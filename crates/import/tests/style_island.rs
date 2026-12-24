//! A hand-written stylesheet keeps the top-level rules the reader read none of, in source order.
//! A rule the reader did read, or a selector list it read part of, is still only reported.

use webcraft_import::import;
use webcraft_model::{Element, Page, Site, Tag};

fn read(css: &str) -> (Site, webcraft_import::ImportReport) {
    let html = "<main><h1>Notes</h1><p class=\"card\">Hello</p><a href=\"https://example.com/\">Example</a></main>";
    import(&[("index.html".to_owned(), html.to_owned())], css)
}

fn mentions(report: &webcraft_import::ImportReport, what: &str) -> bool {
    report.items.iter().any(|item| item.what.contains(what))
}

#[test]
fn a_hand_written_sheet_keeps_unread_rules_in_source_order() {
    let css = "\
a:hover { color: red; }
p:focus-visible { outline: 3px solid blue; }
@keyframes spin { from { opacity: 0; } to { opacity: 1; } }
@media (max-width: 600px) { .card { padding: 8px; } }
@media (prefers-reduced-motion: reduce) { .card { animation: none; } }
";
    let (site, report) = read(css);
    let island = site.style_island.expect("the unread rules are kept");
    let hover = island.find("a:hover").expect("hover");
    let focus = island.find(":focus-visible").expect("focus");
    let frames = island.find("@keyframes spin").expect("keyframes");
    let max = island.find("max-width: 600px").expect("max-width");
    let motion = island.find("prefers-reduced-motion").expect("reduced motion");
    assert!(hover < focus && focus < frames && frames < max && max < motion, "{island}");
    assert!(island.contains("color: red"), "kept as written: {island}");
    assert!(island.contains("outline: 3px solid blue"), "{island}");
    assert!(mentions(&report, "5 stylesheet rules"), "{:?}", report.items);
    assert!(report.items.iter().any(|item| item.why.contains("can't check what they do")), "{:?}", report.items);
    assert!(!report.items.iter().any(|item| item.what.contains("a:hover") && item.why.contains("isn't read")), "{:?}", report.items);
}

#[test]
fn a_mixed_selector_a_shadow_and_a_rem_width_are_still_only_reported() {
    let css = "\
a, a:hover { color: blue; }
.card { box-shadow: 0 1px 2px #000; width: 10rem; }
";
    let (site, report) = read(css);
    assert_eq!(site.style_island, None, "a rule the reader read any of is not kept: {:?}", site.style_island);
    assert!(mentions(&report, "a:hover"), "the unread selector of a mixed list is reported: {:?}", report.items);
    assert!(mentions(&report, "box-shadow"), "a declaration the model has no field for is reported: {:?}", report.items);
    assert!(mentions(&report, "10rem") || mentions(&report, "rem"), "a rem width is reported: {:?}", report.items);
}

#[test]
fn an_import_and_a_remote_address_are_not_kept() {
    let css = "\
@import \"other.css\";
a:hover { background: url(\"https://example.com/a.png\"); }
p:focus { color: red; }
";
    let (site, report) = read(css);
    let island = site.style_island.expect("the focus rule is kept");
    assert!(island.contains("p:focus"), "{island}");
    assert!(!island.contains("@import") && !island.contains("https://"), "{island}");
    assert!(mentions(&report, "@import"), "{:?}", report.items);
    assert!(report.items.iter().any(|item| item.why.contains("isn't a file")), "{:?}", report.items);
}

#[test]
fn a_site_with_stylesheet_code_exports_and_reads_back_to_the_same_sheet() {
    let site = Site {
        island_scripts: Default::default(),
        time_zone: None,
        sitemap: true,
        version_address: None,
        mirror: None,
        mirrors: Vec::new(),
        style_island: Some("a:hover { color: red; }\n".into()),
        name: "Notes".into(),
        lang: "en".into(),
        pages: vec![Page {
            inputs: Vec::new(),
            item: None,
            feed: None,
            slug: "index".into(),
            title: "Notes".into(),
            body: vec![Element::new(Tag::Main, "Main").with_children(vec![Element::new(Tag::Heading(1), "Title").with_text("Notes")])],
            code: None,
            access: Default::default(),
        }],
        breakpoints: Vec::new(),
        tokens: Vec::new(),
        fonts: Vec::new(),
        theme: Default::default(),
        handover: false,
        designer: None,
        handover_note: None,
        backend: Default::default(),
        profile: Default::default(),
        canary_days: webcraft_model::DEFAULT_CANARY_DAYS,
        host: None,
    };
    let first = webcraft_export::export(&site).expect("exports");
    let css = first.iter().find(|f| f.path == webcraft_export::STYLESHEET).map(|f| f.contents.clone()).unwrap_or_default();
    let pages: Vec<_> = first.into_iter().filter(|f| f.path.ends_with(".html")).map(|f| (f.path, f.contents)).collect();
    let (back, _) = import(&pages, &css);
    assert_eq!(back.style_island.as_deref(), Some("a:hover { color: red; }\n"));
    let second = webcraft_export::export(&back).expect("exports again");
    let again = second.iter().find(|f| f.path == webcraft_export::STYLESHEET).map(|f| f.contents.clone()).unwrap_or_default();
    assert_eq!(again, css);
}

#[test]
fn an_exported_site_reads_back_with_no_stylesheet_island() {
    let main = Element::new(Tag::Main, "Main").with_children(vec![Element::new(Tag::Heading(1), "Title").with_text("Notes")]);
    let site = Site {
        island_scripts: Default::default(),
        time_zone: None,
        sitemap: true,
        version_address: None,
        mirror: None,
        mirrors: Vec::new(),
        style_island: None,
        name: "Notes".into(),
        lang: "en".into(),
        pages: vec![Page {
            inputs: Vec::new(),
            item: None,
            feed: None,
            slug: "index".into(),
            title: "Notes".into(),
            body: vec![main],
            code: None,
            access: Default::default(),
        }],
        breakpoints: Vec::new(),
        tokens: Vec::new(),
        fonts: Vec::new(),
        theme: Default::default(),
        handover: false,
        designer: None,
        handover_note: None,
        backend: Default::default(),
        profile: Default::default(),
        canary_days: webcraft_model::DEFAULT_CANARY_DAYS,
        host: None,
    };
    let out = webcraft_export::export(&site).expect("exports");
    let css = out.iter().find(|f| f.path == webcraft_export::STYLESHEET).map(|f| f.contents.clone()).unwrap_or_default();
    let pages: Vec<_> = out.into_iter().filter(|f| f.path.ends_with(".html")).map(|f| (f.path, f.contents)).collect();
    let (back, report) = import(&pages, &css);
    assert_eq!(back.style_island, None);
    assert!(report.items.is_empty(), "{:?}", report.items);
}
