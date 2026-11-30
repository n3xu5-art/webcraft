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

// ---- WC-16f1: SFTP, WebDAV and S3 hosts, and `liveAtTop` ----

fn sftp() -> HostRef {
    HostRef::Sftp {
        id: "h-1".into(),
        host: "web.example.test".into(),
        user: "me".into(),
        port: 22,
        path: "www/site".into(),
        gate: false,
        live_at_top: false,
    }
}

fn webdav() -> HostRef {
    HostRef::WebDav { id: "h-2".into(), url: "https://dav.example.test/site".into(), user: "doug".into(), gate: false, live_at_top: true }
}

fn s3() -> HostRef {
    HostRef::S3 {
        id: "h-3".into(),
        endpoint: "https://s3.example.test".into(),
        region: "eu-west-1".into(),
        bucket: "my-bucket".into(),
        prefix: "sites/doug".into(),
        path_style: true,
        gate: true,
        live_at_top: false,
    }
}

#[test]
fn the_new_hosts_round_trip_and_leave_out_what_is_false() {
    for host in [sftp(), webdav(), s3()] {
        assert!(webcraft_model::host_ref_ok(&host).is_ok(), "{host:?}");
        let text = to_json(&site(Some(host.clone()))).unwrap();
        assert_eq!(from_json(&text).unwrap().host, Some(host.clone()), "{text}");
        assert!(!text.contains("\"gate\": false") && !text.contains("\"liveAtTop\": false") && !text.contains("\"pathStyle\": false"), "{text}");
    }
    let text = to_json(&site(Some(webdav()))).unwrap();
    assert!(text.contains("\"provider\": \"webdav\"") && text.contains("\"liveAtTop\": true"), "{text}");
    let text = to_json(&site(Some(s3()))).unwrap();
    assert!(text.contains("\"provider\": \"s3\"") && text.contains("\"pathStyle\": true") && text.contains("\"gate\": true"), "{text}");
    assert!(webdav().live_at_top() && !sftp().live_at_top() && s3().has_gate() && !sftp().has_gate());
    assert_eq!((sftp().provider(), webdav().provider(), s3().provider()), ("sftp", "webdav", "s3"));
}

#[test]
fn an_sftp_host_without_a_port_or_folder_opens_with_the_defaults() {
    let mut value: serde_json::Value = serde_json::from_str(&to_json(&site(Some(sftp()))).unwrap()).unwrap();
    if let Some(host) = value.get_mut("site").and_then(|s| s.get_mut("host")).and_then(serde_json::Value::as_object_mut) {
        host.remove("port");
        host.remove("path");
    }
    let text = value.to_string();
    let Some(HostRef::Sftp { port, path, .. }) = from_json(&text).unwrap().host else { panic!("an sftp host") };
    assert_eq!((port, path.as_str()), (22, ""));
}

#[test]
fn hostile_settings_are_refused_on_file_open() {
    let mut bad: Vec<HostRef> = Vec::new();
    let with = |f: &dyn Fn(&mut HostRef)| {
        let mut h = sftp();
        f(&mut h);
        h
    };
    for host in ["-oProxyCommand=x", "a b", "h;x", "h$(x)", "", "a\nb", "h`x`", "ho|st", "h/st"] {
        bad.push(with(&|h| {
            if let HostRef::Sftp { host: x, .. } = h {
                *x = host.into()
            }
        }));
    }
    for user in ["-x", "a b", "", "a@b", "a;b", "a\nb"] {
        bad.push(with(&|h| {
            if let HostRef::Sftp { user: x, .. } = h {
                *x = user.into()
            }
        }));
    }
    bad.push(with(&|h| {
        if let HostRef::Sftp { port, .. } = h {
            *port = 0
        }
    }));
    for path in ["-x", "a\nb", "a/../b", "..", &"x".repeat(1025)] {
        bad.push(with(&|h| {
            if let HostRef::Sftp { path: x, .. } = h {
                *x = path.into()
            }
        }));
    }
    for host in &bad {
        assert!(webcraft_model::host_ref_ok(host).is_err(), "{host:?}");
        // And a file that names it refuses to open, as it does for any other bad host.
        let mut value: serde_json::Value = serde_json::from_str(&to_json(&site(Some(sftp()))).unwrap()).unwrap();
        value["site"]["host"] = serde_json::to_value(host).unwrap();
        assert!(from_json(&value.to_string()).is_err(), "{host:?}");
    }
}

#[test]
fn the_new_fields_are_in_the_published_schema_text() {
    // The schema itself is blessed in `webcraft-mcp`; here the names a file may use are the ones the model writes.
    let text = to_json(&site(Some(s3()))).unwrap();
    for name in ["endpoint", "region", "bucket", "prefix", "pathStyle", "gate"] {
        assert!(text.contains(&format!("\"{name}\"")), "{name} in {text}");
    }
}
