//! Issue #85a: `SetIslandScripts`. It applies and undoes as one step, reads and writes as data, is open to agents (it has no designer
//! flag), changes nothing else, and while the site is handed over it is the designer's, as the profile is.

use webcraft_edit::{Command, Document, EditError};
use webcraft_model::{DEFAULT_CANARY_DAYS, Element, IslandScripts, Page, Site, Tag, Theme};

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
fn the_setting_is_changed_and_one_undo_takes_it_back() {
    let mut doc = Document::new(site());
    let before = doc.site().clone();
    doc.apply(Command::SetIslandScripts { scripts: IslandScripts::Hashed }).expect("applies");
    let mut expected = before.clone();
    expected.island_scripts = IslandScripts::Hashed;
    assert_eq!(*doc.site(), expected, "nothing else changed");
    assert!(doc.undo());
    assert_eq!(*doc.site(), before);
    assert!(doc.redo());
    assert_eq!(doc.site().island_scripts, IslandScripts::Hashed);
    doc.apply(Command::SetIslandScripts { scripts: IslandScripts::Blocked }).expect("and back");
    assert_eq!(doc.site().island_scripts, IslandScripts::Blocked);
}

#[test]
fn it_reads_and_writes_as_data_with_no_designer_flag() {
    let command = Command::SetIslandScripts { scripts: IslandScripts::Hashed };
    let json = serde_json::to_value(&command).expect("writes");
    assert_eq!(json, serde_json::json!({"command": "setIslandScripts", "scripts": "hashed"}));
    assert_eq!(serde_json::from_value::<Command>(json).expect("reads"), command);
    for bad in ["unsafe-inline", "nonce", "Hashed", ""] {
        assert!(serde_json::from_value::<Command>(serde_json::json!({"command": "setIslandScripts", "scripts": bad})).is_err(), "{bad}");
    }
}

#[test]
fn while_handed_over_it_is_the_designers_as_the_profile_is() {
    let mut s = site();
    s.handover = true;
    let mut doc = Document::new(s);
    let before = doc.site().clone();
    let err = doc.apply(Command::SetIslandScripts { scripts: IslandScripts::Hashed }).expect_err("refused");
    assert!(matches!(err, EditError::Protected(_)), "{err:?}");
    assert!(err.to_string().contains("designer"), "{err}");
    assert_eq!(*doc.site(), before);
    doc.apply(Command::SetHandover { on: false, designer: true }).expect("taken back");
    doc.apply(Command::SetIslandScripts { scripts: IslandScripts::Hashed }).expect("open again");
}
