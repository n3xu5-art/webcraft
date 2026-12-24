//! `Site::designer` and `Site::handover_note` (WC-16e): optional plain text, left out of the file when empty, bounded,
//! and an older file opens unchanged.

use webcraft_model::file::{FileError, from_json, to_json};
use webcraft_model::{Element, MAX_DESIGNER_CHARS, MAX_HANDOVER_NOTE_CHARS, Page, Site, Tag, Theme};

fn site(designer: Option<&str>, note: Option<&str>) -> Site {
    Site {
        style_island: None,
        name: "Chair Co.".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Home".into(),
            body: vec![Element::new(Tag::Heading(1), "").with_text("Chairs")],
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        }],
        breakpoints: vec![],
        tokens: vec![],
        fonts: vec![],
        theme: Theme::default(),
        handover: true,
        designer: designer.map(str::to_owned),
        handover_note: note.map(str::to_owned),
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
    }
}

/// The file text of `site`, built by hand so a bad value can be written.
fn raw(site: &Site) -> String {
    serde_json::to_string(&serde_json::json!({"format": "webcraft", "version": 1, "site": site})).unwrap()
}

#[test]
fn the_fields_round_trip_and_a_site_without_them_writes_neither() {
    let with = site(Some("Nova, nova@example.org"), Some("Change the hours here.\nCall me for the rest."));
    let back = from_json(&to_json(&with).unwrap()).unwrap();
    assert_eq!(back.designer.as_deref(), Some("Nova, nova@example.org"));
    assert_eq!(back.handover_note.as_deref(), Some("Change the hours here.\nCall me for the rest."));
    let plain = to_json(&site(None, None)).unwrap();
    assert!(!plain.contains("designer") && !plain.contains("handoverNote"), "{plain}");
    let old = from_json(&plain).unwrap();
    assert_eq!((old.designer, old.handover_note), (None, None));
}

#[test]
fn the_limits_are_in_characters_and_the_edge_is_allowed() {
    let who = "é".repeat(MAX_DESIGNER_CHARS);
    let note = "é".repeat(MAX_HANDOVER_NOTE_CHARS);
    assert!(from_json(&raw(&site(Some(&who), Some(&note)))).is_ok());
    for (designer, note) in [(Some("é".repeat(MAX_DESIGNER_CHARS + 1)), None), (None, Some("é".repeat(MAX_HANDOVER_NOTE_CHARS + 1)))] {
        match from_json(&raw(&site(designer.as_deref(), note.as_deref()))) {
            Err(FileError::BadHandover(why)) => assert!(why.contains("at most"), "{why}"),
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn blank_text_and_control_characters_are_refused() {
    let bad: [(Option<&str>, Option<&str>); 7] = [
        (Some(""), None),
        (Some("   "), None),
        (Some("two\nlines"), None),
        (Some("bell\u{7}"), None),
        (None, Some(" \n ")),
        (None, Some("nul\u{0}")),
        (None, Some("escape\u{1b}[31m")),
    ];
    for (designer, note) in bad {
        assert!(matches!(from_json(&raw(&site(designer, note))), Err(FileError::BadHandover(_))), "{designer:?} {note:?}");
    }
    // Line breaks and tabs are fine in the note.
    assert!(from_json(&raw(&site(None, Some("a\r\n\tb")))).is_ok());
}
