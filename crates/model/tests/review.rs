//! Review marks and edit roles in the file (`docs/design.md` §14.3, §14.6): every mark and role round
//! trips, a file without them is byte for byte what it was, and a file that breaks a rule of a mark is refused.

use serde_json::{Value, json};
use webcraft_model::file::{FileError, from_json, to_json};
use webcraft_model::{Alt, Colour, Element, Page, ReviewMark, Role, Site, Tag, Theme, Token, review_ok};

fn site_with(body: Vec<Element>) -> Site {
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
        name: "Review".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Home".into(),
            body,
            code: None,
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

fn marked(tag: Tag, mark: ReviewMark) -> Element {
    let mut e = Element::new(tag, "Marked");
    e.review = Some(mark);
    e
}

fn fill(id: &str) -> ReviewMark {
    ReviewMark::Fill { id: id.into(), label: "Your phone number".into() }
}

fn refused(site: &Site) -> String {
    review_ok(site).expect_err("the site should break a rule").to_string()
}

#[test]
fn every_mark_and_role_round_trips_through_the_file() {
    let mut fill_el = marked(Tag::P, fill("phone")).with_text("555-0100");
    fill_el.role = Role::Content;
    let ask = marked(Tag::Div, ReviewMark::Ask { id: "hours".into(), question: "When are you open?\nWeekends too?".into() });
    let note = marked(Tag::Section, ReviewMark::Note { label: "Comment on this section".into() });
    let slot = marked(
        Tag::Img { src: "".into(), alt: Alt::Decorative },
        ReviewMark::Slot { id: "logo".into(), label: "Your logo".into(), ratio: Some((16, 9)) },
    );
    let free_slot = marked(Tag::Div, ReviewMark::Slot { id: "photo".into(), label: "A photo".into(), ratio: None });
    let mut locked = Element::new(Tag::Header, "Banner");
    locked.role = Role::Locked;
    let mut site = site_with(vec![fill_el, ask, note, slot, free_slot, locked]);
    site.handover = true;
    site.tokens.push(Token { id: "brand".into(), name: "Brand".into(), light: Colour::rgb(1, 2, 3), dark: None, role: Role::Locked });
    site.tokens.push(Token { id: "ink".into(), name: "Ink".into(), light: Colour::rgb(0, 0, 0), dark: None, role: Role::Content });

    let text = to_json(&site).expect("writes");
    assert_eq!(from_json(&text), Ok(site));
}

#[test]
fn the_file_writes_camel_case_with_a_kind_and_leaves_out_what_is_empty() {
    let mut site = site_with(vec![
        marked(
            Tag::Img { src: "a.png".into(), alt: Alt::Decorative },
            ReviewMark::Slot { id: "pic".into(), label: "A picture".into(), ratio: Some((4, 3)) },
        ),
        Element::new(Tag::P, "Plain").with_text("Nothing marked"),
    ]);
    site.handover = true;
    site.pages[0].body[1].role = Role::Locked;
    let value: Value = serde_json::from_str(&to_json(&site).expect("writes")).expect("json");
    assert_eq!(value["site"]["handover"], true);
    assert_eq!(value["site"]["pages"][0]["body"][0]["review"], json!({"kind": "slot", "id": "pic", "label": "A picture", "ratio": [4, 3]}));
    assert_eq!(value["site"]["pages"][0]["body"][1]["role"], "locked");
    // Free is the default, nothing marked is nothing written.
    assert!(value["site"]["pages"][0]["body"][0].get("role").is_none());
    assert!(value["site"]["pages"][0]["body"][1].get("review").is_none());
}

#[test]
fn a_site_without_marks_or_roles_is_written_as_it_always_was() {
    let site = site_with(vec![Element::new(Tag::P, "Plain").with_text("Hello")]);
    let text = to_json(&site).expect("writes");
    for word in ["review", "role", "handover"] {
        assert!(!text.contains(word), "{word} was written for a site that has none");
    }
}

#[test]
fn an_older_file_opens_unchanged() {
    let text = to_json(&site_with(vec![Element::new(Tag::P, "Plain").with_text("Hello")])).expect("writes");
    let site = from_json(&text).expect("opens");
    assert!(!site.handover);
    assert_eq!(site.pages[0].body[0].review, None);
    assert_eq!(site.pages[0].body[0].role, Role::Free);
}

#[test]
fn a_mark_with_a_bad_id_or_words_or_shape_is_refused() {
    let bad_ids = ["", "Phone", "has space", "under_score", &"a".repeat(65)];
    for id in bad_ids {
        let site = site_with(vec![marked(Tag::P, fill(id)).with_text("x")]);
        assert!(refused(&site).contains("id"), "id {id:?}");
        let text = serde_json::to_string(&json!({"format": "webcraft", "version": 1, "site": site})).expect("json");
        assert!(matches!(from_json(&text), Err(FileError::BadReview(_))), "the file with id {id:?} opened");
    }
    for words in ["", "   ", "\u{7}bell", "tab\there", &"x".repeat(501)] {
        let site = site_with(vec![marked(Tag::P, ReviewMark::Fill { id: "a".into(), label: words.into() }).with_text("x")]);
        assert!(refused(&site).contains("label"), "label {words:?}");
        let site = site_with(vec![marked(Tag::Div, ReviewMark::Note { label: words.into() })]);
        assert!(refused(&site).contains("label"), "note {words:?}");
    }
    // A question may run over several lines; a label may not, and neither may hold other control characters.
    let long = "x".repeat(500);
    assert!(review_ok(&site_with(vec![marked(Tag::Div, ReviewMark::Ask { id: "q".into(), question: long.clone() })])).is_ok());
    assert!(review_ok(&site_with(vec![marked(Tag::Div, ReviewMark::Ask { id: "q".into(), question: "a\nb".into() })])).is_ok());
    assert!(refused(&site_with(vec![marked(Tag::Div, ReviewMark::Note { label: "a\nb".into() })])).contains("plain text"));
    assert!(refused(&site_with(vec![marked(Tag::Div, ReviewMark::Ask { id: "q".into(), question: "a\u{0}b".into() })])).contains("plain text"));
    for ratio in [(0, 1), (1, 0)] {
        let slot = ReviewMark::Slot { id: "s".into(), label: "A picture".into(), ratio: Some(ratio) };
        assert!(refused(&site_with(vec![marked(Tag::Div, slot)])).contains("shape"), "ratio {ratio:?}");
    }
}

#[test]
fn an_id_is_unique_within_its_page_but_may_repeat_on_another() {
    let two = vec![
        marked(Tag::P, fill("same")).with_text("a"),
        Element::new(Tag::Div, "Box")
            .with_children(vec![marked(Tag::Div, ReviewMark::Slot { id: "same".into(), label: "A picture".into(), ratio: None })]),
    ];
    let sentence = refused(&site_with(two.clone()));
    assert!(sentence.contains("same"), "{sentence}");
    assert!(sentence.contains("already"), "{sentence}");
    // Notes have no id, so any number of them is fine.
    let notes = vec![marked(Tag::Div, ReviewMark::Note { label: "One".into() }), marked(Tag::Div, ReviewMark::Note { label: "Two".into() })];
    assert!(review_ok(&site_with(notes)).is_ok());
    // The same id on two pages is two different ids.
    let mut site = site_with(vec![marked(Tag::P, fill("same")).with_text("a")]);
    site.pages.push(Page {
        slug: "about".into(),
        title: "About".into(),
        body: vec![marked(Tag::P, fill("same")).with_text("b")],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    });
    assert!(review_ok(&site).is_ok());
}

#[test]
fn a_file_with_a_hostile_mark_is_refused_on_opening_and_on_saving() {
    let text = to_json(&site_with(vec![marked(Tag::P, fill("ok")).with_text("x")])).expect("writes");
    let mut value: Value = serde_json::from_str(&text).expect("json");
    value["site"]["pages"][0]["body"][0]["review"]["id"] = json!("NOT AN ID");
    let err = from_json(&value.to_string()).expect_err("refused");
    assert!(matches!(err, FileError::BadReview(_)));
    assert!(err.to_string().contains("review marks"), "{err}");
    // A tag the file doesn't know.
    value["site"]["pages"][0]["body"][0]["review"] = json!({"kind": "explode", "id": "x"});
    assert!(matches!(from_json(&value.to_string()), Err(FileError::Json(_))));
    // Saving a site that breaks the rule is refused too, so a file that can't open is never written.
    let bad = site_with(vec![marked(Tag::P, fill("")).with_text("x")]);
    assert!(matches!(to_json(&bad), Err(FileError::WouldNotReopen(_))));
}
