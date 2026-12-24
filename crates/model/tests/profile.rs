//! `Site::profile` (WC-25a): `none` is the default and is left out of the file, so a site without a profile is written byte for byte as
//! before and an older file opens unchanged; `onion` round-trips; a profile this release doesn't know is refused; and each profile's
//! rules are data with an id, a sentence and a check.

use std::path::PathBuf;

use webcraft_model::file::{from_json, to_json};
use webcraft_model::profile::{check, first};
use webcraft_model::{Element, IslandSyntax, Page, Profile, RuleId, Site, Tag, Theme};

fn site(profile: Profile) -> Site {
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
        profile,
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
fn onion_round_trips_and_none_is_left_out_of_the_file() {
    let text = to_json(&site(Profile::Onion)).expect("saves");
    assert!(text.contains("\"profile\": \"onion\""), "{text}");
    assert_eq!(from_json(&text).expect("opens").profile, Profile::Onion);
    let plain = to_json(&site(Profile::None)).expect("saves");
    assert!(!plain.contains("profile"), "{plain}");
    assert_eq!(from_json(&plain).expect("opens").profile, Profile::None);
}

#[test]
fn a_file_without_a_profile_is_written_byte_for_byte_as_it_was() {
    for example in ["wc13b1/contact.webcraft", "wc16c/chair-co.webcraft", "wc16d/chair-co.webcraft", "wc24a/members.webcraft"] {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples").join(example);
        let text = std::fs::read_to_string(&path).expect("the example");
        let opened = from_json(&text).expect("opens");
        assert_eq!(opened.profile, Profile::None, "{example}");
        assert_eq!(to_json(&opened).expect("saves"), text.trim_end_matches('\n'), "{example} is written as it was");
    }
}

#[test]
fn a_profile_this_release_doesnt_know_is_refused() {
    let text = to_json(&site(Profile::Onion)).expect("saves").replace("\"onion\"", "\"cluster\"");
    assert!(from_json(&text).is_err());
}

#[test]
fn the_rules_are_data_with_an_id_a_sentence_and_a_check() {
    assert!(Profile::None.rules().is_empty());
    let ids: Vec<RuleId> = Profile::Onion.rules().iter().map(|r| r.id).collect();
    assert_eq!(ids, [RuleId::NoScript, RuleId::NoOtherOrigin, RuleId::NoClearnetSignIn]);
    for rule in Profile::Onion.rules() {
        assert!(rule.allows.ends_with('.') && rule.allows.len() > 40, "{}", rule.allows);
    }
    assert_eq!(serde_json::to_value(RuleId::NoClearnetSignIn).expect("json"), serde_json::json!("noClearnetSignIn"));
    assert_eq!(RuleId::NoScript.word(), "noScript");
}

#[test]
fn nothing_is_found_without_a_profile_and_the_first_is_named_with_one() {
    let mut s = site(Profile::None);
    s.pages[0].body.push(Element::new(Tag::Island { syntax: IslandSyntax::Html, source: "<script>x</script>".into() }, "Island"));
    assert!(check(&s).is_empty() && first(&s).is_none());
    s.profile = Profile::Onion;
    let found = first(&s).expect("a finding");
    assert_eq!((found.rule, found.page.as_str(), found.path), (RuleId::NoScript, "index", vec![1]));
}

#[test]
fn the_csp_is_the_one_of_the_design() {
    assert_eq!(
        webcraft_model::ONION_CSP,
        "default-src 'none'; style-src 'self'; img-src 'self'; font-src 'self'; form-action 'self'; frame-ancestors 'none'; base-uri 'none'"
    );
}
