//! The parts that pages share (`docs/design.md` §40), in a file and in a site.

use webcraft_model::file::{FileError, from_json, from_json_up_to, to_json};
use webcraft_model::{Element, Href, Page, Rect, Site, Tag, keep_parts, parts, parts_ok, places};

fn link(to: &str) -> Element {
    Element::new(Tag::A { href: Href::Page(to.into()) }, "Link").with_text(to)
}

fn header() -> Element {
    let mut el =
        Element::new(Tag::Header, "Top").with_children(vec![Element::new(Tag::Nav, "Menu").with_children(vec![link("index"), link("about")])]);
    el.part = Some("masthead".into());
    el
}

fn page(slug: &str, body: Vec<Element>) -> Page {
    let json = format!(r#"{{"slug": "{slug}", "title": "{slug}", "body": []}}"#);
    Page { body, ..serde_json::from_str(&json).expect("a page") }
}

/// Three pages with one header; on the last it is inside a box.
fn site() -> Site {
    let mut site: Site = serde_json::from_str(r##"{"name": "S", "lang": "en", "breakpoints": [], "pages": []}"##).expect("a site");
    let main = |text: &str| Element::new(Tag::Main, "Main").with_children(vec![Element::new(Tag::P, "").with_text(text)]);
    site.pages = vec![
        page("index", vec![header(), main("one")]),
        page("about", vec![header(), main("two")]),
        page("last", vec![Element::new(Tag::Div, "Box").with_children(vec![header()])]),
    ];
    site
}

#[test]
fn a_part_is_in_the_file_once_and_opens_on_every_page() {
    let site = site();
    let text = to_json(&site).expect("saves");
    assert_eq!(text.matches("\"nav\"").count(), 1, "{text}");
    assert_eq!(text.matches("\"part\": \"masthead\"").count(), 4, "one for each place, and its own: {text}");
    let value: serde_json::Value = serde_json::from_str(&text).expect("JSON");
    assert_eq!(value["site"]["pages"][1]["body"][0], serde_json::json!({"part": "masthead"}));
    assert_eq!(value["version"], 3);
    assert_eq!(from_json(&text).expect("opens"), site);
    assert_eq!(to_json(&from_json(&text).expect("opens")).expect("saves"), text);
    assert_eq!(from_json_up_to(&text, 2), Err(FileError::TooNew(3)), "an older build would find a page with no header");
    // A site with none is written as it was.
    let mut plain = site;
    plain.pages.truncate(1);
    plain.pages[0].body[0].part = None;
    let text = to_json(&plain).expect("saves");
    assert!(!text.contains("part") && text.contains("\"version\": 1"), "{text}");
}

#[test]
fn where_a_copy_is_drawn_is_its_own() {
    let mut site = site();
    let rect = |x: f64| Some(Rect { x, y: 0.0, w: 10.0, h: 10.0 });
    for (page, x) in [(0, 1.0), (1, 2.0)] {
        let mut free = Element::new(Tag::Div, "Free").with_children(vec![Element { drawn: rect(x), ..header() }]);
        free.layout = webcraft_model::Layout::Free;
        site.pages[page].body[0] = free;
    }
    parts_ok(&site).expect("they are the same but for their places");
    let text = to_json(&site).expect("saves");
    assert_eq!(from_json(&text).expect("opens"), site);
}

#[test]
fn a_file_whose_parts_and_places_dont_fit_is_refused_in_words() {
    let text = to_json(&site()).expect("saves");
    let no = |text: String| from_json(&text).expect_err("refused").to_string();
    for (from, to, why) in [
        (
            "{\n            \"part\": \"masthead\"\n          }",
            "{\"part\": \"footer\"}",
            "a place for the part \"footer\", which the site doesn't have",
        ),
        ("\"parts\": {\n    \"masthead\"", "\"parts\": {\n    \"menu\"", "the part \"menu\", and no page has a place for it"),
        ("\"masthead\"", "\"Head er\"", "the part name \"Head er\""),
    ] {
        assert!(text.contains(from), "{from} in {text}");
        let said = no(text.replace(from, to));
        assert!(said.contains(why), "{why}: {said}");
    }
    // An element that isn't a place still has to have what every element has, and is said where it is.
    let mut value: serde_json::Value = serde_json::from_str(&text).expect("JSON");
    value["site"]["pages"][0]["body"][1].as_object_mut().expect("an element").remove("tag");
    let said = no(value.to_string());
    assert!(said.contains("missing field `tag`") && said.contains("site.pages[0].body[1]"), "{said}");
}

#[test]
fn copies_are_the_same_and_no_part_holds_another() {
    let mut unlike = site();
    unlike.pages[1].body[0].name = "Other".into();
    assert_eq!(parts_ok(&unlike), Err("two copies of the part \"masthead\" aren't the same".into()));
    assert!(matches!(to_json(&unlike), Err(FileError::WouldNotReopen(_))), "one of them would be lost");
    let mut nested = site();
    let mut inner = link("index");
    inner.part = Some("home".into());
    for page in &mut nested.pages[..2] {
        page.body[0].children[0].children[0] = inner.clone();
    }
    nested.pages.pop();
    assert_eq!(parts_ok(&nested), Err("the part \"masthead\" holds the part \"home\"; a part holds no other".into()));
}

#[test]
fn a_change_of_one_copy_is_given_to_the_others_and_an_added_one_becomes_what_is_there() {
    let before = site();
    let was = parts(&before);
    assert_eq!((was.len(), places(&before, "masthead"), places(&before, "footer")), (1, 3, 0));
    let mut site = before.clone();
    site.pages[2].body[0].children[0].children[0].children.push(link("last"));
    keep_parts(&mut site, &was, false);
    parts_ok(&site).expect("the same everywhere");
    assert_eq!(site.pages[0].body[0].children[0].children.len(), 3);
    let mut site = before.clone();
    let mut other = Element::new(Tag::Div, "Something else");
    other.part = Some("masthead".into());
    site.pages[0].body.push(other);
    keep_parts(&mut site, &was, true);
    assert_eq!((site.pages[0].body[2].clone(), &site.pages[1..]), (header(), &before.pages[1..]));
}
