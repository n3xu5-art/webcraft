//! The line map `export_with_map` returns, on the slice site (the one `slice.rs` compares with the
//! golden files): where each element and each class's rules are in the files it writes.

use std::path::PathBuf;

use webcraft_export::{Lines, STYLESHEET, export, export_with_map};
use webcraft_model::{Element, Href, Page, Site, Tag};

// The slice site, as the editor's tests build it: one description of it besides `slice.rs`.
#[path = "../../ui/tests/common/slice.rs"]
mod slice;

fn lines(first: usize, last: usize) -> Lines {
    Lines { first, last }
}

fn line_of(text: &str, number: usize) -> &str {
    text.lines().nth(number - 1).unwrap_or_default()
}

#[test]
fn the_index_page_maps_its_header_and_its_heading() {
    let (files, map) = export_with_map(&slice::slice_site()).expect("exports");
    assert_eq!(map.pages.len(), 2);
    let index = &map.pages[0];
    assert_eq!(index.html.get(&vec![0]), Some(&lines(10, 21)), "the header");
    assert_eq!(index.html.get(&vec![1, 0]), Some(&lines(23, 23)), "the h1 is on one line");
    assert_eq!(index.class.get(&vec![1, 0]).map(String::as_str), Some("title"));
    // The lines are of the text that was written.
    let html = &files[0].contents;
    assert!(line_of(html, 10).starts_with("<header"), "{}", line_of(html, 10));
    assert_eq!(line_of(html, 21), "</header>");
    assert!(line_of(html, 23).contains("<h1 class=\"title\">"));
    // Every range opens on a line with its tag and closes on a line that closes it.
    for (path, range) in &index.html {
        assert!(range.first <= range.last, "{path:?}");
        assert!(line_of(html, range.first).trim_start().starts_with('<'), "{path:?}");
        let last = line_of(html, range.last).trim_end();
        assert!(last.ends_with('>'), "{path:?}");
    }
}

#[test]
fn the_title_rule_and_the_shared_header_rules_are_where_the_stylesheet_has_them() {
    let (files, map) = export_with_map(&slice::slice_site()).expect("exports");
    assert_eq!(map.css.get("title"), Some(&vec![lines(92, 94)]));
    assert_eq!(map.css.get("site-header"), Some(&vec![lines(69, 77), lines(114, 119)]), "the base rule, then the @media one");
    let css = &files[2].contents;
    assert_eq!(files[2].path, STYLESHEET);
    assert_eq!(line_of(css, 69), ".site-header {");
    assert_eq!(line_of(css, 77), "}");
    assert_eq!(line_of(css, 113), "@media (min-width: 768px) {");
    assert_eq!(line_of(css, 114), "  .site-header {");
    assert_eq!(line_of(css, 119), "  }");
    assert_eq!(line_of(css, 92), ".title {");
    assert_eq!(line_of(css, 94), "}");
}

#[test]
fn the_about_header_shares_the_rule_and_an_element_without_a_class_has_no_entry() {
    let (_, map) = export_with_map(&slice::slice_site()).expect("exports");
    let about = &map.pages[1];
    assert_eq!(about.class.get(&vec![0]).map(String::as_str), Some("site-header"));
    assert!(about.html.contains_key(&vec![0]));
    // The footer's paragraph and the main on About have no rules of their own.
    assert!(map.pages[0].html.contains_key(&vec![2, 0]));
    assert!(!map.pages[0].class.contains_key(&vec![2, 0]));
    assert!(about.html.contains_key(&vec![1]));
    assert!(!about.class.contains_key(&vec![1]));
}

#[test]
fn export_and_export_with_map_write_the_same_files_and_the_golden_ones() {
    let site = slice::slice_site();
    let plain = export(&site).expect("exports");
    let (files, _) = export_with_map(&site).expect("exports");
    assert_eq!(plain, files);
    let golden = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    for file in &files {
        let want = std::fs::read_to_string(golden.join(&file.path)).expect("golden file");
        assert_eq!(file.contents, want, "{}", file.path);
    }
}

#[test]
fn a_text_with_a_newline_in_it_still_gets_the_right_lines() {
    let mut site = slice::slice_site();
    let p = Element::new(Tag::P, "").with_text("one\ntwo");
    let after = Element::new(Tag::A { href: Href::Url("https://example.org/".into()) }, "").with_text("after");
    site.pages = vec![Page {
        slug: "index".into(),
        title: "Home".into(),
        body: vec![p, after],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    }];
    let (files, map) = export_with_map(&site).expect("exports");
    let html = &files[0].contents;
    let page = &map.pages[0];
    assert_eq!(page.html.get(&vec![0]), Some(&lines(10, 11)));
    let second = page.html.get(&vec![1]).expect("the link");
    assert!(line_of(html, second.first).contains("<a href="), "{}", line_of(html, second.first));
}

#[test]
fn a_refused_site_returns_the_error_and_no_map() {
    let mut site = slice::slice_site();
    site.pages = vec![Page {
        slug: "index".into(),
        title: "Home".into(),
        body: vec![Element::new(Tag::A { href: Href::Page("gone".into()) }, "").with_text("x")],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    }];
    let refused: Site = site;
    assert!(export_with_map(&refused).is_err());
}
