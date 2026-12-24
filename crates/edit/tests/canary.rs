//! WC-25c: `SetCanaryDays`. It applies and undoes as one step, reads and writes as data, is open to agents (it has no designer
//! flag), keeps to at least 1 day, changes nothing else, and while the site is handed over it is the designer's, as the profile is.

use webcraft_edit::{Command, Document, EditError};
use webcraft_model::{DEFAULT_CANARY_DAYS, Element, Page, Site, Tag, Theme};

fn site() -> Site {
    Site {
        style_island: None,
        name: "Hidden".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Home".into(),
            body: vec![Element::new(Tag::Main, "Main").with_children(vec![Element::new(Tag::Heading(1), "").with_text("Home")])],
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
        handover: false,
        designer: None,
        handover_note: None,
        backend: Default::default(),
        profile: Default::default(),
        canary_days: DEFAULT_CANARY_DAYS,
        island_scripts: Default::default(),
        time_zone: None,
        sitemap: true,
        version_address: None,
        mirrors: Vec::new(),
        mirror: None,
        host: None,
    }
}

#[test]
fn the_days_are_set_and_one_undo_takes_them_back() {
    let mut doc = Document::new(site());
    let before = doc.site().clone();
    doc.apply(Command::SetCanaryDays { days: 30 }).expect("applies");
    assert_eq!(doc.site().canary_days, 30);
    let mut expected = before.clone();
    expected.canary_days = 30;
    assert_eq!(*doc.site(), expected, "nothing else changed");
    assert!(doc.undo());
    assert_eq!(*doc.site(), before);
    assert!(doc.redo());
    assert_eq!(doc.site().canary_days, 30);
}

#[test]
fn zero_days_is_refused_and_nothing_is_changed() {
    let days = 0u16;
    let mut doc = Document::new(site());
    let before = doc.site().clone();
    let err = doc.apply(Command::SetCanaryDays { days }).expect_err("refused");
    assert!(matches!(err, EditError::Canary(_)), "{err:?}");
    assert!(err.to_string().contains("at least 1"), "{err}");
    assert_eq!(*doc.site(), before);
    assert!(!doc.can_undo(), "no history was made");
    // No ceiling of taste: how long a canary may go unsigned is the operator's choice (Nova, 2026-12-23).
    for days in [1u16, 14, 365, 366, 1000, u16::MAX] {
        Document::new(site()).apply(Command::SetCanaryDays { days }).expect("any number of days the number holds");
    }
}

#[test]
fn it_reads_and_writes_as_data_with_no_designer_flag() {
    let command = Command::SetCanaryDays { days: 7 };
    let json = serde_json::to_value(&command).expect("writes");
    assert_eq!(json, serde_json::json!({"command": "setCanaryDays", "days": 7}));
    assert_eq!(serde_json::from_value::<Command>(json).expect("reads"), command);
    assert!(serde_json::from_value::<Command>(serde_json::json!({"command": "setCanaryDays", "days": -1})).is_err());
    assert!(serde_json::from_value::<Command>(serde_json::json!({"command": "setCanaryDays", "days": 70000})).is_err());
}

#[test]
fn while_handed_over_it_is_the_designers_as_the_profile_is() {
    let mut s = site();
    s.handover = true;
    let mut doc = Document::new(s);
    let before = doc.site().clone();
    let err = doc.apply(Command::SetCanaryDays { days: 30 }).expect_err("refused");
    assert!(matches!(err, EditError::Protected(_)), "{err:?}");
    assert!(err.to_string().contains("designer"), "{err}");
    assert_eq!(*doc.site(), before);
    doc.apply(Command::SetHandover { on: false, designer: true }).expect("taken back");
    doc.apply(Command::SetCanaryDays { days: 30 }).expect("open again");
}
