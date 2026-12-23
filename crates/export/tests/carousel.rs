//! Carousels (issue #206, `docs/design.md` §36.3): what export writes, the script and rules it brings, that every target takes it,
//! what the model refuses, where one may stand, what the checks report, and the file rules (version 2).

mod common;

use webcraft_export::carousel::{CAROUSEL_JS, CAROUSEL_SCRIPT};
use webcraft_export::targets::{Target, export_target};
use webcraft_export::{ExportError, Problem, check, export};
use webcraft_model::file::{FileError, file_version, from_json, to_json};
use webcraft_model::{Element, Href, MAX_SLIDES, Profile, Site, Tag, carousel_ok, content_ok};

fn slide(words: &str) -> Element {
    Element::new(Tag::Figure, "Slide").with_children(vec![Element::new(Tag::Figcaption, "Caption").with_text(words)])
}

fn carousel(label: &str, slides: usize) -> Element {
    Element::new(Tag::Carousel, "Projects").with_text(label).with_children((1..=slides).map(|i| slide(&format!("Project {i}"))).collect())
}

/// A home page with an `h1`, `main` and `el`, and a second page.
fn site_with(el: Element) -> Site {
    let main = |title: &str, more: Vec<Element>| {
        let mut kids = vec![Element::new(Tag::Heading(1), "Title").with_text(title)];
        kids.extend(more);
        vec![Element::new(Tag::Main, "Main").with_children(kids)]
    };
    common::site(vec![common::page("index", "Home", main("Home", vec![el])), common::page("about", "About", main("About", Vec::new()))])
}

fn file<'a>(files: &'a [webcraft_export::OutFile], path: &str) -> &'a str {
    &files.iter().find(|f| f.path == path).unwrap_or_else(|| panic!("{path} is written")).contents
}

/// The home page's carousel to the end of `main`, on one line.
fn written(site: &Site) -> String {
    let files = export(site).unwrap_or_else(|e| panic!("export: {e}"));
    let html = file(&files, "index.html");
    let start = html.find("<section").expect("the carousel");
    let end = html.rfind("</main>").expect("main");
    html[start..end].split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn a_carousel_is_a_labelled_section_whose_slides_scroll_in_a_strip_that_takes_focus() {
    let html = written(&site_with(carousel("Our projects", 3)));
    assert!(html.starts_with("<section aria-roledescription=\"carousel\" aria-label=\"Our projects\" data-carousel>"), "{html}");
    assert!(html.contains("<div role=\"group\" tabindex=\"0\" aria-label=\"Our projects, slides\" aria-live=\"polite\" data-slides>"), "{html}");
    for n in 1..=3 {
        assert!(html.contains(&format!("<div role=\"group\" aria-roledescription=\"slide\" aria-label=\"{n} of 3\" data-slide>")), "{html}");
        assert!(html.contains(&format!("Project {n}")), "{html}");
    }
    // The label is spoken, never drawn: it appears only in the two attributes.
    assert_eq!(html.matches("Our projects").count(), 2, "{html}");
}

#[test]
fn the_script_and_rules_come_only_with_a_carousel_and_never_under_the_onion_profile() {
    let files = export(&site_with(carousel("Our projects", 2))).expect("export");
    assert_eq!(files.iter().filter(|f| f.path == CAROUSEL_JS).count(), 1);
    assert_eq!(file(&files, CAROUSEL_JS), CAROUSEL_SCRIPT);
    for page in ["index.html", "about.html"] {
        assert!(file(&files, page).contains("<script src=\"carousel.js\"></script>"), "{page} links the script");
    }
    let css: String = files.iter().filter(|f| f.path.ends_with(".css")).map(|f| f.contents.as_str()).collect();
    assert!(css.contains("scroll-snap-type: x mandatory") && css.contains("prefers-reduced-motion: no-preference"), "{css}");
    assert!(!CAROUSEL_SCRIPT.contains("Our projects") && !CAROUSEL_SCRIPT.contains("Project 1"), "the script holds no designer's words");
    assert!(!CAROUSEL_SCRIPT.contains("setInterval") && !CAROUSEL_SCRIPT.contains("setTimeout"), "nothing moves by itself");

    let plain = export(&site_with(Element::new(Tag::P, "Text").with_text("No carousel"))).expect("export");
    assert!(plain.iter().all(|f| f.path != CAROUSEL_JS && !f.contents.contains("carousel.js") && !f.contents.contains("data-slides")));

    let mut onion = site_with(carousel("Our projects", 2));
    onion.profile = Profile::Onion;
    let files = export(&onion).unwrap_or_else(|e| panic!("an onion site may hold a carousel: {e}"));
    assert!(files.iter().all(|f| f.path != CAROUSEL_JS && !f.contents.contains("carousel.js")), "no script under the onion profile");
    assert!(file(&files, "index.html").contains("data-slides"), "the strip still scrolls");
}

#[test]
fn every_target_writes_one() {
    let site = site_with(carousel("Our projects", 3));
    for target in Target::ALL {
        let files = export_target(&site, target).unwrap_or_else(|e| panic!("{target:?}: {e}"));
        let all: String = files.iter().map(|f| f.contents.as_str()).collect();
        assert!(all.contains("aria-roledescription=\"carousel\""), "{target:?} lost the carousel");
        assert!(all.contains("3 of 3"), "{target:?} lost a slide");
        assert!(files.iter().any(|f| f.path.ends_with(CAROUSEL_JS)), "{target:?} writes carousel.js");
    }
}

#[test]
fn the_model_asks_for_a_label_and_two_to_thirty_slides() {
    let refused = |el: Element| {
        let site = site_with(el);
        let why = carousel_ok(&site).expect_err("refused");
        assert!(matches!(export(&site), Err(ExportError::Carousel(_))));
        why
    };
    assert!(refused(carousel("  ", 3)).contains("needs a label"));
    assert!(refused(carousel("Our projects", 1)).contains("at least 2"));
    assert!(refused(carousel("Our projects", MAX_SLIDES + 1)).contains("at most 30"));
    assert!(refused(carousel(&"x".repeat(201), 2)).contains("at most 200"));
    assert!(carousel_ok(&site_with(carousel("Our projects", MAX_SLIDES))).is_ok());
}

#[test]
fn a_carousel_stands_where_a_div_may_never_in_a_link_or_another_carousel() {
    let one = |body: Vec<Element>| content_ok(&common::site(vec![common::page("index", "Home", body)]));
    let link = Element::new(Tag::A { href: Href::Url("https://example.com".into()) }, "Link").with_children(vec![carousel("A", 2)]);
    assert!(one(vec![link]).is_err());
    let button = Element::new(Tag::Button, "Button").with_children(vec![carousel("A", 2)]);
    assert!(one(vec![button]).is_err());
    let nested = carousel("Outer", 1).with_children(vec![slide("x"), Element::new(Tag::Div, "Box").with_children(vec![carousel("Inner", 2)])]);
    let why = one(vec![nested]).expect_err("a carousel in a carousel");
    assert!(why.to_string().contains("another carousel"), "{why}");
    assert!(one(vec![Element::new(Tag::P, "").with_children(vec![carousel("A", 2)])]).is_err());
    assert!(one(vec![Element::new(Tag::Section, "").with_children(vec![carousel("A", 2)])]).is_ok());
}

#[test]
fn an_empty_slide_is_reported_by_its_place() {
    let mut el = carousel("Our projects", 2);
    el.children.push(Element::new(Tag::Div, "Empty"));
    el.children.push(Element::new(Tag::Img { src: "a.png".into(), alt: webcraft_model::Alt::Text("A".into()) }, "Picture"));
    let found: Vec<Problem> = check(&site_with(el)).into_iter().filter(|p| matches!(p, Problem::EmptySlide { .. })).collect();
    assert_eq!(found, vec![Problem::EmptySlide { page: "index".into(), path: vec![0, 1, 2] }]);
}

#[test]
fn a_site_with_a_carousel_is_file_version_2_and_round_trips() {
    let site = site_with(carousel("Our projects", 2));
    assert_eq!(file_version(&site), 2);
    let text = to_json(&site).expect("save");
    assert_eq!(from_json(&text).expect("open"), site);
    // A file whose carousel lost its label by hand is refused on open.
    let changed = text.replacen("\"Our projects\"", "\"\"", 1);
    assert!(matches!(from_json(&changed), Err(FileError::BadCarousel(_))), "{:?}", from_json(&changed).err());
}
