//! The `.webcraft` file: a site round-trips through JSON, and each refusal is tested.

use webcraft_model::file::{FORMAT, FileError, MAX_FILE_BYTES, from_json, to_json};
use webcraft_model::{Align, Alt, Breakpoint, Direction, Element, Href, Layout, Overrides, Page, Rect, Site, Stack, Tag, drawing_ok};

fn stack(direction: Direction, gap: f64) -> Layout {
    Layout::Stack(Stack { direction, gap, wrap: false, padding: [16.0; 4], main: Align::Start, cross: Align::Stretch })
}

/// A two-page site: a link between the pages, an image with alt text, a stack layout and a
/// breakpoint override.
fn site() -> Site {
    let mut menu = Element::new(Tag::Ul, "Menu").with_layout(stack(Direction::Column, 8.0)).with_children(vec![
        Element::new(Tag::Li, "Item").with_children(vec![Element::new(Tag::A { href: Href::Page("about".into()) }, "Link").with_text("About")]),
    ]);
    menu.at.insert("wide".into(), Overrides { layout: Some(stack(Direction::Row, 24.0)), width: None });
    let home = Page {
        slug: "index".into(),
        title: "Home".into(),
        body: vec![
            Element::new(Tag::Nav, "").with_children(vec![menu]),
            Element::new(Tag::Img { src: "hero.png".into(), alt: Alt::Text("A page being drawn".into()) }, "Hero"),
        ],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
    let about = Page {
        slug: "about".into(),
        title: "About".into(),
        body: vec![Element::new(Tag::Heading(1), "").with_text("About"), Element::new(Tag::P, "").with_text("Plain files you own.")],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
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
        name: "Slice".into(),
        lang: "en".into(),
        pages: vec![home, about],
        breakpoints: vec![Breakpoint { id: "wide".into(), min_width: 768.0 }],
        tokens: Vec::new(),
        theme: webcraft_model::Theme::default(),
    }
}

fn as_value(site: &Site) -> serde_json::Value {
    serde_json::from_str(&to_json(site).expect("writes")).expect("is JSON")
}

#[test]
fn site_round_trips_equal() {
    let site = site();
    let text = to_json(&site).expect("writes");
    assert_eq!(from_json(&text), Ok(site.clone()));
    let value = as_value(&site);
    assert_eq!(value["format"], FORMAT);
    assert_eq!(value["version"], 1);
}

#[test]
fn refuses_a_file_over_the_size_limit() {
    let text = " ".repeat(MAX_FILE_BYTES + 1);
    assert_eq!(from_json(&text), Err(FileError::TooLarge(MAX_FILE_BYTES + 1)));
}

#[test]
fn refuses_a_wrong_format() {
    let mut value = as_value(&site());
    value["format"] = "figcraft".into();
    assert_eq!(from_json(&value.to_string()), Err(FileError::BadFormat));
}

#[test]
fn refuses_a_newer_version() {
    let mut value = as_value(&site());
    value["version"] = (webcraft_model::file::VERSION + 1).into();
    assert_eq!(from_json(&value.to_string()), Err(FileError::TooNew(u64::from(webcraft_model::file::VERSION) + 1)));
}

#[test]
fn a_newer_version_with_fields_it_does_not_know_is_still_too_new() {
    let mut value = as_value(&site());
    value["version"] = (webcraft_model::file::VERSION + 1).into();
    value["somethingNew"] = true.into();
    assert_eq!(from_json(&value.to_string()), Err(FileError::TooNew(u64::from(webcraft_model::file::VERSION) + 1)));
}

#[test]
fn a_site_without_a_style_island_is_still_written_as_version_1() {
    let text = to_json(&site()).expect("writes");
    assert!(text.contains("\n  \"version\": 1,\n"), "{text}");
    assert!(!text.contains("styleIsland"), "{text}");
    let back = from_json(&text).expect("reads");
    assert_eq!(back.style_island, None);
    assert_eq!(to_json(&back).expect("writes again"), text, "the bytes do not move when there is no stylesheet code");
}

#[test]
fn a_site_with_a_style_island_is_version_2_and_reads_back_equal() {
    let mut site = site();
    site.style_island = Some("a:hover { color: red; }\n".into());
    let text = to_json(&site).expect("writes");
    let value: serde_json::Value = serde_json::from_str(&text).expect("json");
    assert_eq!(value["version"], 2);
    assert_eq!(value["site"]["styleIsland"], "a:hover { color: red; }\n");
    assert_eq!(from_json(&text).expect("reads"), site);
}

#[test]
fn a_site_that_says_where_a_text_stands_is_version_3_and_reads_back_equal() {
    let mut site = site();
    site.pages[0].body[0].style.align = Some(webcraft_model::TextAlign::End);
    let text = to_json(&site).expect("writes");
    let value: serde_json::Value = serde_json::from_str(&text).expect("json");
    assert_eq!((&value["version"], &value["site"]["pages"][0]["body"][0]["style"]["align"]), (&3.into(), &"end".into()));
    assert_eq!(from_json(&text).expect("reads"), site);
}

#[test]
fn style_island_refuses_an_import_a_remote_address_and_an_oversize_source() {
    use webcraft_model::{MAX_STYLE_ISLAND_BYTES, style_island_error};
    assert_eq!(style_island_error("a:hover { color: red; }\n"), None);
    assert_eq!(style_island_error("a { background: url(\"images/a.png\"); }\n"), None);
    assert!(style_island_error("@import \"other.css\";\n").unwrap().contains("@import"));
    assert!(style_island_error("a { background: url(\"https://example.com/a.png\"); }\n").unwrap().contains("isn't a file"));
    assert!(style_island_error("a { background: url(../secret.png); }\n").unwrap().contains("isn't a file"));
    let over = "a".repeat(MAX_STYLE_ISLAND_BYTES + 1);
    assert!(style_island_error(&over).unwrap().contains(&MAX_STYLE_ISLAND_BYTES.to_string()));
    let mut site = site();
    site.style_island = Some("@import \"x.css\";".into());
    assert!(matches!(to_json(&site), Err(FileError::WouldNotReopen(_))));
    let file = serde_json::json!({"format": "webcraft", "version": 2, "site": site});
    assert!(matches!(from_json(&file.to_string()), Err(FileError::BadStyle(_))));
}

#[test]
fn style_island_refuses_an_escaped_url_an_escaped_import_and_a_remote_image_set_string() {
    use webcraft_model::style_island_error;
    let escaped_url = style_island_error(r"\75 rl(https://evil.test/x)").expect("an escaped url is refused");
    assert!(escaped_url.contains("CSS escapes"), "{escaped_url}");
    let escaped_import = style_island_error("@\\69mport \"https://evil.test/a.css\";").expect("an escaped import is refused");
    assert!(escaped_import.contains("CSS escapes"), "{escaped_import}");
    let remote = style_island_error("a { background-image: image-set(\"https://example.com/a.png\" 1x); }\n").expect("a remote image-set is fetched");
    assert!(remote.contains("isn't a file"), "{remote}");
    assert_eq!(style_island_error("a { background-image: image-set(\"images/a.png\" 1x); }\n"), None);
    // The same string check for a vendor prefix and for `src()`, and not for a string that nothing fetches.
    let webkit = style_island_error("a { background-image: -webkit-image-set(\"https://example.com/a.png\" 1x); }\n").expect("webkit image-set");
    assert!(webkit.contains("isn't a file"), "{webkit}");
    let src = style_island_error("a { background-image: SRC(\"https://example.com/a.png\"); }\n").expect("src()");
    assert!(src.contains("isn't a file"), "{src}");
    assert_eq!(style_island_error("a { background-image: image-set(\"images/a.png\" 1x, \"images/b.png\" 2x); }\n"), None);
    assert_eq!(style_island_error("a::before { content: \"https://example.com/a.png\"; }\n"), None);
    assert_eq!(style_island_error("/* \\75 rl(https://evil.test/x) */ a { color: red; }\n"), None);
}

#[test]
fn refuses_text_that_is_not_a_site() {
    assert!(matches!(from_json("not json"), Err(FileError::Json(_))));
    assert!(matches!(from_json("{\"format\":\"webcraft\",\"version\":1}"), Err(FileError::Json(_))));
}

#[test]
fn deep_nesting_is_refused_not_recursed() {
    let text = "[".repeat(10_000);
    assert!(matches!(from_json(&text), Err(FileError::Json(_))));
}

#[test]
fn a_site_that_would_not_reopen_is_not_saved() {
    let mut s = site();
    s.breakpoints[0].min_width = f64::NAN;
    assert!(matches!(to_json(&s), Err(FileError::WouldNotReopen(_))));
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect { x, y, w, h }
}

/// A one-page site with a drawing: a `Free` element holding two drawn children.
fn drawing() -> Site {
    let mut a = Element::new(Tag::Div, "A");
    a.drawn = Some(rect(0.0, 0.0, 100.0, 40.0));
    let mut b = Element::new(Tag::Div, "B");
    b.drawn = Some(rect(120.0, 0.0, 100.0, 40.0));
    let card = Element::new(Tag::Section, "Card").with_layout(Layout::Free).with_children(vec![a, b]);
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
        name: "Drawn".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Home".into(),
            body: vec![card],
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        }],
        breakpoints: vec![Breakpoint { id: "wide".into(), min_width: 768.0 }],
        tokens: Vec::new(),
        theme: webcraft_model::Theme::default(),
    }
}

/// The path of the first child of the drawing in `drawing()`, to break it.
fn first_child(site: &mut Site) -> &mut Element {
    &mut site.pages[0].body[0].children[0]
}

#[test]
fn a_site_with_a_free_element_round_trips() {
    let site = drawing();
    assert_eq!(drawing_ok(&site), Ok(()));
    let text = to_json(&site).expect("writes");
    let value: serde_json::Value = serde_json::from_str(&text).expect("is JSON");
    assert_eq!(value["site"]["pages"][0]["body"][0]["layout"], serde_json::json!({"type": "free"}));
    assert_eq!(value["site"]["pages"][0]["body"][0]["children"][1]["drawn"], serde_json::json!({"x": 120.0, "y": 0.0, "w": 100.0, "h": 40.0}));
    assert_eq!(from_json(&text), Ok(site));
}

#[test]
fn a_file_without_drawings_has_no_drawn_field_and_reads_as_before() {
    let text = to_json(&site()).expect("writes");
    assert!(!text.contains("\"drawn\""));
    assert!(!text.contains("\"free\""));
    // A file written before `drawn` existed has no such key on any element.
    let old = r#"{"format":"webcraft","version":1,"site":{"name":"Old","lang":"en","breakpoints":[],
        "pages":[{"slug":"index","title":"Home","body":[{"tag":{"type":"p"},"name":"P","text":"Hi","layout":{"type":"flow"},
        "width":{"type":"auto"},"height":{"type":"auto"},"style":{"background":null,"color":null,"fontSize":null},"at":{},"children":[]}]}]}}"#;
    let read = from_json(old).expect("an old file reads");
    assert_eq!(read.pages[0].body[0].drawn, None);
    assert_eq!(read.pages[0].body[0].text.as_deref(), Some("Hi"));
}

fn refused_with(site: &Site, needle: &str) {
    match from_json(&serde_json::to_string(&serde_json::json!({"format": "webcraft", "version": 1, "site": site})).expect("JSON")) {
        Err(FileError::BadDrawing(sentence)) => assert!(sentence.contains(needle), "{sentence}"),
        other => panic!("expected BadDrawing, got {other:?}"),
    }
    assert!(matches!(to_json(site), Err(FileError::WouldNotReopen(_))), "saving should be refused too");
    assert!(drawing_ok(site).is_err());
}

#[test]
fn a_drawn_child_of_a_non_drawing_is_refused_with_a_sentence() {
    let mut s = drawing();
    s.pages[0].body[0].layout = Layout::Flow;
    refused_with(&s, "\"A\" on page \"index\" is drawn but its parent isn't a drawing");
    let mut s = site();
    s.pages[0].body[1].drawn = Some(rect(0.0, 0.0, 1.0, 1.0));
    refused_with(&s, "\"Hero\" on page \"index\" is drawn but its parent isn't a drawing");
}

#[test]
fn a_child_of_a_drawing_without_a_rectangle_is_refused() {
    let mut s = drawing();
    first_child(&mut s).drawn = None;
    refused_with(&s, "\"A\" on page \"index\" is inside a drawing but has no drawn rectangle");
}

#[test]
fn rectangles_that_are_empty_not_finite_or_out_of_range_are_refused() {
    for bad in [
        rect(0.0, 0.0, 0.0, 10.0),
        rect(0.0, 0.0, 10.0, -1.0),
        rect(f64::INFINITY, 0.0, 10.0, 10.0),
        rect(0.0, 100_000.5, 10.0, 10.0),
        rect(0.0, 0.0, 100_001.0, 10.0),
        rect(-100_001.0, 0.0, 10.0, 10.0),
    ] {
        let mut s = drawing();
        first_child(&mut s).drawn = Some(bad);
        assert!(drawing_ok(&s).is_err());
        assert!(matches!(to_json(&s), Err(FileError::WouldNotReopen(_))));
    }
    let mut s = drawing();
    first_child(&mut s).drawn = Some(rect(-100_000.0, 100_000.0, 100_000.0, 1.0));
    assert_eq!(drawing_ok(&s), Ok(()), "the limits themselves are allowed");
    let mut s = drawing();
    first_child(&mut s).drawn = Some(rect(0.0, 0.0, 0.0, 10.0));
    refused_with(&s, "\"A\" on page \"index\" has a drawn rectangle");
}

#[test]
fn free_never_appears_in_an_override_and_a_free_element_has_no_layout_overrides() {
    let mut s = drawing();
    s.pages[0].body[0].at.insert("wide".into(), Overrides { layout: Some(stack(Direction::Row, 8.0)), width: None });
    refused_with(&s, "\"Card\" on page \"index\" is a drawing but also has a layout at a breakpoint");
    let mut s = drawing();
    s.pages[0].body[0].at.insert("wide".into(), Overrides { layout: None, width: Some(webcraft_model::Length::Px(300.0)) });
    assert_eq!(drawing_ok(&s), Ok(()), "a width override on a drawing is fine");
    let mut s = site();
    s.pages[0].body[0].at.insert("wide".into(), Overrides { layout: Some(Layout::Free), width: None });
    refused_with(&s, "has a breakpoint layout that is a drawing");
}

#[test]
fn a_read_error_says_where_in_the_file_it_is() {
    let text = to_json(&site()).unwrap();
    // Take the first element's `tag` out of the second page's first child, so the sentence must name the page, the element and the line.
    let mut value: serde_json::Value = serde_json::from_str(&text).unwrap();
    value["site"]["pages"][1]["body"][0].as_object_mut().unwrap().remove("tag");
    let broken = serde_json::to_string_pretty(&value).unwrap();
    let Err(FileError::Json(why)) = from_json(&broken) else { panic!("read a file with a missing tag") };
    assert!(why.contains("site.pages[1].body[0]"), "{why}");
    assert!(why.contains("missing field `tag`"), "{why}");
    assert!(why.contains("line ") && why.contains("column "), "{why}");
    // A wrong kind of value deeper down names the field itself.
    let mut value: serde_json::Value = serde_json::from_str(&text).unwrap();
    value["site"]["pages"][0]["body"][0]["children"][0]["name"] = serde_json::json!(5);
    let broken = serde_json::to_string_pretty(&value).unwrap();
    let Err(FileError::Json(why)) = from_json(&broken) else { panic!("read a file with a number for a name") };
    assert!(why.contains("site.pages[0].body[0].children[0].name"), "{why}");
}
