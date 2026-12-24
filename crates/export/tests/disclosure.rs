//! WC-17b: `details` and `summary` are written in every target, the way HTML has them.

use webcraft_export::targets::{Target, export_target};
use webcraft_model::{Element, Page, Site, Tag};

fn site() -> Site {
    let question = |q: &str, a: &str| {
        Element::new(Tag::Details, q).with_children(vec![Element::new(Tag::Summary, "").with_text(q), Element::new(Tag::P, "").with_text(a)])
    };
    let body = vec![Element::new(Tag::Main, "Content").with_children(vec![
        Element::new(Tag::Heading(1), "").with_text("Help"),
        question("When do you open?", "At nine."),
        question("Is there parking?", "Yes, behind the shop."),
    ])];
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
        name: "Help".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Help".into(),
            body,
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        }],
        breakpoints: vec![],
        tokens: vec![],
        theme: webcraft_model::Theme::default(),
    }
}

#[test]
fn the_plain_export_writes_a_details_that_starts_with_its_summary() {
    let files = export_target(&site(), Target::Html).expect("exports");
    let html = &files.iter().find(|f| f.path == "index.html").expect("a page").contents;
    let want = "<details>\n    <summary>When do you open?</summary>\n    <p>At nine.</p>\n  </details>";
    assert!(html.contains(want), "{html}");
    // No class, no wrapper, no script: the elements are the designer's.
    assert!(!html.contains("<details class") && !html.contains("<summary class"), "{html}");
    assert!(!html.contains("<script"), "{html}");
}

#[test]
fn every_target_writes_both_elements_for_each_question() {
    for target in Target::ALL {
        let files = export_target(&site(), target).expect("exports");
        let all: String = files.iter().map(|f| f.contents.as_str()).collect::<Vec<_>>().join("\n");
        assert_eq!(all.matches("<details").count(), 2, "{}: two details", target.id());
        assert_eq!(all.matches("<summary").count(), 2, "{}: two summaries", target.id());
        assert_eq!(all.matches("</details>").count(), 2, "{}: both closed", target.id());
        assert!(all.contains("When do you open?") && all.contains("Yes, behind the shop."), "{}", target.id());
    }
}
