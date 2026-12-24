//! WC-25a: `SetProfile`. It applies and undoes as one step, reads and writes as data, is open to agents (it has no designer flag),
//! changes nothing else, and while the site is handed over it is the designer's, as the theme is.

use webcraft_edit::{Command, Document, EditError};
use webcraft_model::{Element, Page, Profile, Site, Tag, Theme};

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

#[test]
fn the_profile_is_set_and_one_undo_takes_it_back() {
    let mut doc = Document::new(site());
    let before = doc.site().clone();
    doc.apply(Command::SetProfile { profile: Profile::Onion }).expect("applies");
    assert_eq!(doc.site().profile, Profile::Onion);
    let mut expected = before.clone();
    expected.profile = Profile::Onion;
    assert_eq!(*doc.site(), expected, "nothing else changed");
    assert!(doc.undo());
    assert_eq!(*doc.site(), before);
    assert!(doc.redo());
    doc.apply(Command::SetProfile { profile: Profile::None }).expect("applies");
    assert_eq!(doc.site().profile, Profile::None);
}

#[test]
fn a_site_that_breaks_the_profile_may_still_be_given_it_and_the_check_says_so() {
    let mut s = site();
    s.pages[0].body.push(Element::new(Tag::Island { syntax: webcraft_model::IslandSyntax::Html, source: "<script>x</script>".into() }, "Island"));
    let mut doc = Document::new(s);
    assert!(!doc.problems().iter().any(|p| matches!(p, webcraft_export::Problem::Profile { .. })));
    doc.apply(Command::SetProfile { profile: Profile::Onion }).expect("applies: breaking a rule is a problem, not a refusal");
    assert!(doc.problems().iter().any(|p| matches!(p, webcraft_export::Problem::Profile { .. })));
}

#[test]
fn it_reads_and_writes_as_data_with_no_designer_flag() {
    let command = Command::SetProfile { profile: Profile::Onion };
    let json = serde_json::to_value(&command).expect("writes");
    assert_eq!(json, serde_json::json!({"command": "setProfile", "profile": "onion"}));
    assert_eq!(serde_json::from_value::<Command>(json).expect("reads"), command);
    assert!(serde_json::from_value::<Command>(serde_json::json!({"command": "setProfile", "profile": "cluster"})).is_err());
}

#[test]
fn while_handed_over_it_is_the_designers_as_the_theme_is() {
    let mut s = site();
    s.handover = true;
    let mut doc = Document::new(s);
    let before = doc.site().clone();
    let err = doc.apply(Command::SetProfile { profile: Profile::Onion }).expect_err("refused");
    assert!(matches!(err, EditError::Protected(_)), "{err:?}");
    assert!(err.to_string().contains("designer"), "{err}");
    assert_eq!(*doc.site(), before);
    assert!(!doc.can_undo(), "no history was made");
    doc.apply(Command::SetHandover { on: false, designer: true }).expect("taken back");
    doc.apply(Command::SetProfile { profile: Profile::Onion }).expect("open again");
}
