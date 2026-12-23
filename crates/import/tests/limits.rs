//! Sites export writes that can't be read back as themselves, found by the round-trip property test
//! and left out of its generator (see its header). Each test says what reads back instead, so a change
//! to export that removes the ambiguity shows up here.

use webcraft_export::export;
use webcraft_import::import;
use webcraft_model::{Align, Alt, Element, Href, Layout, Page, Site, Stack, Tag};

fn site(body: Vec<Element>) -> Site {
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
        mirrors: Vec::new(),
        mirror: None,
        host: None,
        name: "Home".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Home".into(),
            body,
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
        }],
        breakpoints: vec![],
        tokens: vec![],
        theme: webcraft_model::Theme::default(),
    }
}

fn back(site: &Site) -> Site {
    let out = export(site).expect("exports");
    let css = out.iter().find(|f| f.path == "style.css").expect("css").contents.clone();
    let pages: Vec<_> = out.into_iter().filter(|f| f.path != "style.css").map(|f| (f.path, f.contents)).collect();
    let (read, report) = import(&pages, &css);
    assert!(report.items.is_empty(), "{:?}", report.items);
    read
}

#[test]
fn a_stack_main_of_stretch_and_a_cross_of_space_between_write_what_start_and_stretch_write() {
    let layout = Layout::Stack(Stack { main: Align::Stretch, cross: Align::SpaceBetween, ..Stack::default() });
    let read = back(&site(vec![Element::new(Tag::Div, "").with_layout(layout)]));
    let want = Layout::Stack(Stack { main: Align::Start, cross: Align::Stretch, ..Stack::default() });
    assert_eq!(read.pages[0].body[0].layout, want);
}

#[test]
fn a_fractional_font_size_is_rounded_to_four_places_of_rem() {
    let mut el = Element::new(Tag::P, "").with_text("x");
    el.style.font_size = Some(12.5);
    let read = back(&site(vec![el]));
    assert_eq!(read.pages[0].body[0].style.font_size, Some(12.5008));
}

#[test]
fn an_address_that_is_a_pages_file_name_reads_back_as_that_page() {
    let mut s = site(vec![Element::new(Tag::A { href: Href::Url("other.html".into()) }, "").with_text("x")]);
    s.pages.push(Page {
        slug: "other".into(),
        title: "Other".into(),
        body: vec![],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
    });
    let read = back(&s);
    assert_eq!(read.pages[0].body[0].tag, Tag::A { href: Href::Page("other".into()) });
}

#[test]
fn empty_alt_text_reads_back_as_decorative() {
    let el = Element::new(Tag::Img { src: "a.png".into(), alt: Alt::Text(String::new()) }, "");
    assert_eq!(back(&site(vec![el])).pages[0].body[0].tag, Tag::Img { src: "a.png".into(), alt: Alt::Decorative });
}

#[test]
fn a_paragraph_holding_a_block_is_refused_by_export_as_it_would_be_rebuilt_by_a_browser() {
    // Browsers close the paragraph first, so the site would not read back as itself. Export says so
    // instead (WC-10a); `content.rs` is the importer's side.
    let p = Element::new(Tag::P, "").with_text("a").with_children(vec![Element::new(Tag::Div, "").with_text("b")]);
    let err = export(&site(vec![p])).expect_err("refused");
    assert!(matches!(err, webcraft_export::ExportError::Content(_)), "{err:?}");
}

#[test]
fn a_page_with_no_title_reads_back_titled_with_the_site_name() {
    let mut s = site(vec![]);
    s.pages[0].title = String::new();
    assert_eq!(back(&s).pages[0].title, "Home");
}

#[test]
fn pages_read_back_in_index_then_name_order_whatever_order_the_site_had() {
    let mut s = site(vec![]);
    s.pages.insert(
        0,
        Page { slug: "zebra".into(), title: "Z".into(), body: vec![], code: None, access: Default::default(), inputs: Vec::new(), item: None },
    );
    let slugs: Vec<_> = back(&s).pages.into_iter().map(|p| p.slug).collect();
    assert_eq!(slugs, ["index", "zebra"]);
}
