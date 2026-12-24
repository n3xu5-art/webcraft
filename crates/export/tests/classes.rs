//! One class for identical rules, whatever the elements are called (`docs/design.md` §2).

use webcraft_export::export;
use webcraft_model::{Element, Length, Page, Site, Tag};

fn sized(name: &str, height: f64) -> Element {
    let mut e = Element::new(Tag::Div, name);
    e.height = Length::Px(height);
    e
}

fn files(body: Vec<Element>) -> (String, String) {
    let page = Page {
        slug: "index".into(),
        title: "Home".into(),
        body: vec![Element::new(Tag::Main, "Content").with_children(body)],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
    let site = Site {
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
        name: "Classes".into(),
        lang: "en".into(),
        pages: vec![page],
        breakpoints: vec![],
        tokens: Vec::new(),
        theme: webcraft_model::Theme::default(),
    };
    let files = export(&site).expect("exports");
    let get = |path: &str| files.iter().find(|f| f.path == path).map(|f| f.contents.clone()).unwrap_or_default();
    (get("index.html"), get("style.css"))
}

#[test]
fn elements_with_the_same_rules_share_the_first_ones_class_whatever_their_names() {
    let (html, css) = files(vec![sized("Box", 48.0), sized("Box 2", 48.0), sized("Box 3", 48.0)]);
    assert_eq!(html.matches(r#"<div class="box"></div>"#).count(), 3, "{html}");
    assert_eq!(css.matches("height: 48px;").count(), 1, "the rule is written once: {css}");
    assert!(!css.contains(".box-2"), "{css}");
}

#[test]
fn elements_with_other_rules_keep_classes_of_their_own() {
    let (html, css) = files(vec![sized("Box", 48.0), sized("Box", 60.0), sized("Tall", 60.0)]);
    assert!(html.contains(r#"<div class="box"></div>"#), "{html}");
    assert_eq!(html.matches(r#"<div class="box-2"></div>"#).count(), 2, "the two 60 px boxes share one class: {html}");
    assert!(css.contains(".box {\n  height: 48px;\n}") && css.contains(".box-2 {\n  height: 60px;\n}"), "{css}");
}
