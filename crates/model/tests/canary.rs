//! `Site::canary_days` (WC-25c): 14 unless set and then left out of the file, at least 1, judged by one function that the file reader
//! uses, and an older file opens unchanged.

use webcraft_model::file::{FileError, from_json, to_json};
use webcraft_model::{DEFAULT_CANARY_DAYS, Element, MAX_CANARY_DAYS, MIN_CANARY_DAYS, Page, Site, Tag, Theme, canary_days_ok, site_canary_ok};

fn site(days: u16) -> Site {
    Site {
        style_island: None,
        name: "Hidden".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Home".into(),
            body: vec![Element::new(Tag::Heading(1), "").with_text("Home")],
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
        canary_days: days,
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
fn the_default_is_fourteen_and_is_left_out_of_the_file() {
    assert_eq!(DEFAULT_CANARY_DAYS, 14);
    let plain = to_json(&site(DEFAULT_CANARY_DAYS)).unwrap();
    assert!(!plain.contains("canaryDays"), "{plain}");
    assert_eq!(from_json(&plain).unwrap().canary_days, DEFAULT_CANARY_DAYS, "a file without it (every older file) gets the default");
    let set = to_json(&site(30)).unwrap();
    assert!(set.contains("\"canaryDays\": 30") || set.contains("\"canaryDays\":30"), "{set}");
    assert_eq!(from_json(&set).unwrap().canary_days, 30);
}

#[test]
fn any_number_of_days_from_one_is_allowed_and_zero_is_refused() {
    // No ceiling of taste: how long the operator lets their canary go unsigned is theirs to choose (Nova, 2026-12-23).
    assert_eq!((MIN_CANARY_DAYS, MAX_CANARY_DAYS), (1, u16::MAX));
    for days in [1, 2, 14, 365, 366, 1000, u16::MAX] {
        assert_eq!(canary_days_ok(days), Ok(()), "{days}");
        assert_eq!(site_canary_ok(&site(days)), Ok(()), "{days}");
        assert_eq!(from_json(&to_json(&site(days)).unwrap()).unwrap().canary_days, days);
    }
    let why = canary_days_ok(0).expect_err("refused").to_string();
    assert!(why.contains("at least 1 day") && why.contains('0'), "{why}");
    assert!(site_canary_ok(&site(0)).is_err());
    match from_json(&raw(&site(0))) {
        Err(FileError::BadCanary(why)) => assert!(why.contains("at least 1"), "{why}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_number_that_isnt_a_whole_number_of_days_is_not_read() {
    let mut value: serde_json::Value = serde_json::from_str(&raw(&site(14))).unwrap();
    for bad in [serde_json::json!(-1), serde_json::json!(1.5), serde_json::json!("14"), serde_json::json!(70000)] {
        value["site"]["canaryDays"] = bad.clone();
        assert!(from_json(&value.to_string()).is_err(), "{bad}");
    }
}
