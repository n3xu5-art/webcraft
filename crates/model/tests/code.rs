//! Code islands and page code (`docs/design.md` §12.5): the serde shape, the file reader's refusals
//! and the content rules. The text is never read, only measured and searched for its marker line.

use webcraft_model::file::{FileError, SiteFile, from_json, to_json};
use webcraft_model::{
    Element, IslandSyntax, MAX_ISLAND_BYTES, MAX_PAGE_CODE_BYTES, Page, PageCode, Site, Tag, Theme, code_ok, content_ok, may_follow, may_hold,
};

fn island(syntax: IslandSyntax, source: &str) -> Element {
    Element::new(Tag::Island { syntax, source: source.into() }, "Code")
}

fn site_with(body: Vec<Element>, code: Option<PageCode>) -> Site {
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
        name: "Code".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Home".into(),
            body,
            code,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        }],
        breakpoints: Vec::new(),
        tokens: Vec::new(),
        theme: Theme::default(),
    }
}

fn page_code(syntax: IslandSyntax, lines: &[&str]) -> PageCode {
    PageCode { syntax, source: lines.join("\n") }
}

#[test]
fn an_island_and_page_code_round_trip_in_the_shape_the_brief_gives() {
    let code = page_code(
        IslandSyntax::Jsx,
        &["import { useState } from 'react';", "export default function Page() {", "  return (", "    {/* webcraft:content */}", "  );", "}"],
    );
    let site = site_with(
        vec![Element::new(Tag::Main, "Main").with_children(vec![island(IslandSyntax::Jsx, "{items.map((i) => <li>{i}</li>)}")])],
        Some(code),
    );
    let text = to_json(&site).expect("saves");
    assert_eq!(from_json(&text), Ok(site.clone()));
    let value: serde_json::Value = serde_json::from_str(&text).expect("json");
    let tag = &value["site"]["pages"][0]["body"][0]["children"][0]["tag"];
    assert_eq!(tag, &serde_json::json!({"type": "island", "value": {"syntax": "jsx", "source": "{items.map((i) => <li>{i}</li>)}"}}));
    assert_eq!(value["site"]["pages"][0]["code"]["syntax"], "jsx");
}

#[test]
fn every_syntax_has_its_own_name_in_the_file_and_one_marker() {
    for syntax in IslandSyntax::ALL {
        assert_eq!(serde_json::to_value(syntax).expect("json"), syntax.word());
        if !syntax.for_page() {
            let site = site_with(vec![island(syntax, "<em>x</em>")], None);
            assert_eq!(from_json(&to_json(&site).expect("saves")), Ok(site), "{}", syntax.word());
            continue;
        }
        let site = site_with(vec![island(syntax, "x")], Some(page_code(syntax, &["before", &format!("  {}  ", syntax.marker()), "after"])));
        assert_eq!(from_json(&to_json(&site).expect("saves")), Ok(site), "{}", syntax.word());
    }
}

#[test]
fn a_page_without_code_is_written_as_before() {
    let site = site_with(vec![Element::new(Tag::P, "").with_text("Hi")], None);
    assert!(!to_json(&site).expect("saves").contains("\"code\""));
}

/// The file as it would be on disk, written without `to_json`'s own check, as another program could.
fn written(site: &Site) -> String {
    serde_json::to_string(&SiteFile { format: "webcraft".into(), version: 1, parts: Default::default(), site: site.clone() }).expect("json")
}

fn refused(site: &Site) -> String {
    match from_json(&written(site)) {
        Err(FileError::BadCode(why) | FileError::BadContent(why)) => why,
        other => panic!("expected a refusal for code, got {other:?}"),
    }
}

#[test]
fn the_reader_refuses_an_island_with_children() {
    let mut el = island(IslandSyntax::Vue, "x");
    el.children.push(Element::new(Tag::P, ""));
    assert!(refused(&site_with(vec![el], None)).contains("can't be inside a piece of code"));
}

#[test]
fn the_reader_refuses_an_island_with_text() {
    let el = island(IslandSyntax::Vue, "x").with_text("hello");
    assert!(refused(&site_with(vec![el], None)).contains("can't have text of its own"));
}

#[test]
fn the_reader_refuses_island_source_over_64_kib_and_takes_exactly_64_kib() {
    let at = "a".repeat(MAX_ISLAND_BYTES);
    assert!(from_json(&to_json(&site_with(vec![island(IslandSyntax::Jsx, &at)], None)).expect("saves")).is_ok());
    let over = "a".repeat(MAX_ISLAND_BYTES + 1);
    assert!(refused(&site_with(vec![island(IslandSyntax::Jsx, &over)], None)).contains("65536"));
}

#[test]
fn the_reader_refuses_page_code_over_1_mib() {
    let marker = IslandSyntax::Jsx.marker();
    let mut source = format!("{marker}\n");
    source.push_str(&"a".repeat(MAX_PAGE_CODE_BYTES));
    let site = site_with(Vec::new(), Some(PageCode { syntax: IslandSyntax::Jsx, source }));
    assert!(code_ok(&site).is_err());
    assert!(refused(&site).contains("1048576"));
}

#[test]
fn the_reader_refuses_page_code_without_exactly_one_marker_line() {
    for syntax in IslandSyntax::ALL.into_iter().filter(|syntax| syntax.for_page()) {
        let marker = syntax.marker();
        let none = site_with(Vec::new(), Some(page_code(syntax, &["a", "b"])));
        assert!(refused(&none).contains("exactly one line"), "{syntax:?} none");
        let two = site_with(Vec::new(), Some(page_code(syntax, &[marker, "a", marker])));
        assert!(refused(&two).contains("it has 2"), "{syntax:?} two");
        // The marker among other text on its line is not the marker line.
        let inside = site_with(Vec::new(), Some(page_code(syntax, &[&format!("x {marker}")])));
        assert!(refused(&inside).contains("it has 0"), "{syntax:?} inside");
    }
    // Another syntax's marker is no marker.
    let wrong = site_with(Vec::new(), Some(page_code(IslandSyntax::Jsx, &[IslandSyntax::Vue.marker()])));
    assert!(refused(&wrong).contains("exactly one line"));
}

#[test]
fn an_island_may_stand_wherever_an_element_may_except_in_an_image() {
    let island = Tag::Island { syntax: IslandSyntax::Jsx, source: String::new() };
    for parent in [
        Some(Tag::Main),
        Some(Tag::Div),
        Some(Tag::Ul),
        Some(Tag::Ol),
        Some(Tag::Table),
        Some(Tag::Tbody),
        Some(Tag::Tr),
        Some(Tag::P),
        Some(Tag::Li),
        None,
    ] {
        assert!(may_hold(parent.as_ref(), &island), "{parent:?}");
    }
    let img = Tag::Img { src: "a.png".into(), alt: webcraft_model::Alt::Decorative };
    assert!(!may_hold(Some(&img), &island));
    // It holds nothing, whatever it is given.
    assert!(!may_hold(Some(&island), &Tag::P));
    assert!(!may_hold(Some(&island), &island));
    assert!(may_follow(Some(&Tag::Table), &[Element::new(Tag::Tbody, "")], &island));
}

#[test]
fn content_ok_places_islands_among_list_items_and_cells_and_does_not_look_inside() {
    let list = Element::new(Tag::Ul, "List").with_children(vec![island(IslandSyntax::Jsx, "{rows}"), Element::new(Tag::Li, "").with_text("x")]);
    let row = Element::new(Tag::Tr, "Row").with_children(vec![island(IslandSyntax::Vue, "<td v-for=\"c in cells\">{{ c }}</td>")]);
    let table = Element::new(Tag::Table, "Table").with_children(vec![Element::new(Tag::Tbody, "").with_children(vec![row])]);
    let site = site_with(vec![Element::new(Tag::Main, "").with_children(vec![list, table])], None);
    assert_eq!(content_ok(&site), Ok(()));
    // In an image it is refused, with the image's own sentence.
    let img = Element::new(Tag::Img { src: "a.png".into(), alt: webcraft_model::Alt::Decorative }, "Pic")
        .with_children(vec![island(IslandSyntax::Jsx, "x")]);
    assert!(content_ok(&site_with(vec![img], None)).is_err());
}

#[test]
fn an_island_has_no_text_of_its_own() {
    assert!(!webcraft_model::may_have_text(&Tag::Island { syntax: IslandSyntax::Jsx, source: String::new() }));
}

#[test]
fn a_deep_tree_is_checked_without_recursion() {
    let mut el = island(IslandSyntax::Jsx, "x");
    for _ in 0..50_000 {
        el = Element::new(Tag::Div, "").with_children(vec![el]);
    }
    // 50,000 levels deep: walked on a stack of its own, so this returns instead of overflowing.
    let site = site_with(vec![el], None);
    assert_eq!(code_ok(&site), Ok(()));
    std::mem::forget(site);
}

#[test]
fn html_is_an_element_only_and_an_unknown_syntax_is_refused_without_a_new_file_version() {
    assert_eq!(webcraft_model::file::file_version(&site_with(vec![], None)), 1, "an html island is a syntax word, not a new file version");
    let site = site_with(vec![island(IslandSyntax::Html, "<em>x</em>")], None);
    let text = to_json(&site).expect("saves");
    assert!(text.contains("\"version\": 1") && text.contains("\"syntax\": \"html\""));
    assert_eq!(from_json(&text).expect("opens"), site);

    // HTML has no marker line, even when the source holds the comment the other syntaxes use.
    let comment = IslandSyntax::Html.marker();
    let code = PageCode { syntax: IslandSyntax::Html, source: format!("before\n  {comment}  \n") };
    assert_eq!(code.marker_lines(), 0);
    assert!(webcraft_model::page_code_error(&code).is_some_and(|why| why.contains("not as the page's code")));
    assert!(refused(&site_with(Vec::new(), Some(code))).contains("not as the page's code"));

    let changed = text.replacen("\"syntax\": \"html\"", "\"syntax\": \"cobol\"", 1);
    match from_json(&changed) {
        Err(FileError::BadCode(why)) => {
            assert!(why.contains("cobol") && why.contains("version 1") && why.contains("isn't one this release knows"), "{why}");
        }
        other => panic!("an unknown syntax should be refused with a sentence, got {other:?}"),
    }
}

#[test]
fn the_tsx_syntaxes_share_the_jsx_marker_and_say_what_they_are() {
    let marker = "{/* webcraft:content */}";
    for syntax in [IslandSyntax::Jsx, IslandSyntax::Tsx, IslandSyntax::SolidJsx, IslandSyntax::SolidTsx] {
        assert_eq!(syntax.marker(), marker, "{syntax:?}");
    }
    assert_eq!(IslandSyntax::Tsx.name(), "TSX");
    assert_eq!(IslandSyntax::SolidTsx.name(), "Solid TSX");
    // Each comes after its JSX twin in the editor's order.
    let at = |syntax| IslandSyntax::ALL.iter().position(|s| *s == syntax).expect("listed");
    assert_eq!(at(IslandSyntax::Tsx), at(IslandSyntax::Jsx) + 1);
    assert_eq!(at(IslandSyntax::SolidTsx), at(IslandSyntax::SolidJsx) + 1);
    let code = page_code(IslandSyntax::Tsx, &["const n: number = 1;", marker]);
    assert_eq!(code.marker_lines(), 1);
    assert!(webcraft_model::page_code_error(&code).is_none());
}
