//! `Site::host` (WC-16d): the file holds which provider and its settings, refuses what can't be used, and an older file opens.

use webcraft_model::file::{FileError, from_json, to_json};
use webcraft_model::{Element, HostRef, Page, Site, Tag, Theme};

fn site(host: Option<HostRef>) -> Site {
    Site {
        name: "Chair Co.".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Home".into(),
            body: vec![Element::new(Tag::Heading(1), "").with_text("Chairs")],
            code: None,
        }],
        breakpoints: vec![],
        tokens: vec![],
        fonts: vec![],
        theme: Theme::default(),
        handover: false,
        designer: None,
        handover_note: None,
        host,
    }
}

fn folder() -> HostRef {
    HostRef::Folder { id: "chair-co-1".into(), path: "/home/me/published".into(), gate: false, live_at_top: false }
}

fn cloudflare() -> HostRef {
    HostRef::Cloudflare { id: "chair-co-2".into(), account: "0123456789abcdef0123456789abcdef".into(), worker: "chair-co".into() }
}

#[test]
fn a_host_round_trips_and_a_file_without_one_is_unchanged() {
    for host in [folder(), cloudflare()] {
        let text = to_json(&site(Some(host.clone()))).unwrap();
        assert_eq!(from_json(&text).unwrap().host, Some(host));
    }
    let plain = to_json(&site(None)).unwrap();
    assert!(!plain.contains("host"), "a site with no host writes no host: {plain}");
    assert_eq!(from_json(&plain).unwrap().host, None);
}

#[test]
fn the_file_holds_settings_and_no_secret_field() {
    let text = to_json(&site(Some(cloudflare()))).unwrap();
    for word in ["secret", "password", "apitoken", "readkey", "gate", "authorization"] {
        assert!(!text.to_lowercase().contains(word), "{word} in {text}");
    }
    assert!(text.contains("\"provider\": \"cloudflare\""), "{text}");
}

#[test]
fn settings_that_cannot_be_used_are_refused_with_a_sentence() {
    let bad = [
        HostRef::Folder { id: String::new(), path: "/x".into(), gate: false, live_at_top: false },
        HostRef::Folder { id: "Upper".into(), path: "/x".into(), gate: false, live_at_top: false },
        HostRef::Folder { id: "a".into(), path: "  ".into(), gate: false, live_at_top: false },
        HostRef::Folder { id: "a".into(), path: "/x\u{0}y".into(), gate: false, live_at_top: false },
        HostRef::Cloudflare { id: "a".into(), account: "not an id".into(), worker: "w".into() },
        HostRef::Cloudflare { id: "a".into(), account: "abc".into(), worker: "-w".into() },
        HostRef::Cloudflare { id: "a".into(), account: "abc".into(), worker: "w-".into() },
        HostRef::Cloudflare { id: "a".into(), account: "abc".into(), worker: "W".into() },
        HostRef::Cloudflare { id: "a".into(), account: "abc".into(), worker: "w".repeat(64) },
    ];
    for host in bad {
        let text = serde_json::to_string(&serde_json::json!({"format": "webcraft", "version": 1, "site": site(Some(host.clone()))})).unwrap();
        match from_json(&text) {
            Err(FileError::BadHost(why)) => assert!(!why.is_empty()),
            other => panic!("{host:?} opened: {other:?}"),
        }
    }
}

#[test]
fn a_folder_host_records_only_whether_a_shared_word_is_kept() {
    // An older file has no `gate`: it opens as a folder with no shared word.
    let old = to_json(&site(Some(folder()))).unwrap();
    assert!(!old.contains("gate"), "gate is left out when false: {old}");
    let Some(HostRef::Folder { gate, .. }) = from_json(&old).unwrap().host else { panic!("a folder host") };
    assert!(!gate);
    assert!(old.contains("\"provider\": \"folder\""), "{old}");
    // With a word kept, it is a flag and nothing more.
    let kept = HostRef::Folder { id: "chair-co-1".into(), path: "/home/me/published".into(), gate: true, live_at_top: false };
    let text = to_json(&site(Some(kept.clone()))).unwrap();
    assert!(text.contains("\"gate\": true"), "{text}");
    assert_eq!(from_json(&text).unwrap().host, Some(kept));
}
