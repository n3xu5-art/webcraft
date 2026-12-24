//! `Site::host` (WC-16d): the file holds which provider and its settings, refuses what can't be used, and an older file opens.

use webcraft_model::file::{FileError, from_json, to_json};
use webcraft_model::{Element, HostRef, Page, Site, Tag, Theme};

fn site(host: Option<HostRef>) -> Site {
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
        host,
    }
}

fn folder() -> HostRef {
    HostRef::Folder { id: "chair-co-1".into(), path: "/home/me/published".into(), gate: false, live_at_top: false, public: None }
}

fn cloudflare() -> HostRef {
    HostRef::Cloudflare { id: "chair-co-2".into(), account: "0123456789abcdef0123456789abcdef".into(), worker: "chair-co".into(), public: None }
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
        HostRef::Folder { id: String::new(), path: "/x".into(), gate: false, live_at_top: false, public: None },
        HostRef::Folder { id: "Upper".into(), path: "/x".into(), gate: false, live_at_top: false, public: None },
        HostRef::Folder { id: "a".into(), path: "  ".into(), gate: false, live_at_top: false, public: None },
        HostRef::Folder { id: "a".into(), path: "/x\u{0}y".into(), gate: false, live_at_top: false, public: None },
        HostRef::Cloudflare { id: "a".into(), account: "not an id".into(), worker: "w".into(), public: None },
        HostRef::Cloudflare { id: "a".into(), account: "abc".into(), worker: "-w".into(), public: None },
        HostRef::Cloudflare { id: "a".into(), account: "abc".into(), worker: "w-".into(), public: None },
        HostRef::Cloudflare { id: "a".into(), account: "abc".into(), worker: "W".into(), public: None },
        HostRef::Cloudflare { id: "a".into(), account: "abc".into(), worker: "w".repeat(64), public: None },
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
    let kept = HostRef::Folder { id: "chair-co-1".into(), path: "/home/me/published".into(), gate: true, live_at_top: false, public: None };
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
        public: None,
    }
}

fn webdav() -> HostRef {
    HostRef::WebDav {
        id: "h-2".into(),
        url: "https://dav.example.test/site".into(),
        user: "doug".into(),
        gate: false,
        live_at_top: true,
        public: None,
    }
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
        public: None,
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

// ---- WC-16f2: git pages and Netlify ----

fn github() -> HostRef {
    HostRef::GitHub {
        id: "g-1".into(),
        owner: "chair-co-owner".into(),
        repo: "chair-co".into(),
        branch: "main".into(),
        folder: "docs".into(),
        gate: false,
        public: None,
    }
}

fn forgejo() -> HostRef {
    HostRef::Forgejo {
        id: "g-2".into(),
        base: "https://codeberg.example.test".into(),
        owner: "doug".into(),
        repo: "pages".into(),
        branch: "pages".into(),
        folder: String::new(),
        gate: true,
        public: None,
    }
}

fn netlify() -> HostRef {
    HostRef::Netlify { id: "g-3".into(), site: "chair-co.netlify.app".into(), gate: false, public: None }
}

#[test]
fn the_git_and_netlify_hosts_round_trip_and_leave_out_what_is_false() {
    for host in [github(), forgejo(), netlify()] {
        assert!(webcraft_model::host_ref_ok(&host).is_ok(), "{host:?}");
        let text = to_json(&site(Some(host.clone()))).unwrap();
        assert_eq!(from_json(&text).unwrap().host, Some(host.clone()), "{text}");
        assert!(!text.contains("\"gate\": false"), "{text}");
        for word in ["accesstoken", "secret", "password", "authorization"] {
            assert!(!text.to_lowercase().contains(word), "{word} in {text}");
        }
    }
    let text = to_json(&site(Some(github()))).unwrap();
    assert!(text.contains("\"provider\": \"github\"") && text.contains("\"folder\": \"docs\""), "{text}");
    assert!(github().live_at_top() && forgejo().live_at_top() && !netlify().live_at_top());
    assert!(forgejo().has_gate() && !github().has_gate());
    assert_eq!((github().provider(), forgejo().provider(), netlify().provider()), ("github", "forgejo", "netlify"));
}

#[test]
fn an_older_file_and_a_git_host_without_a_folder_open() {
    let mut value: serde_json::Value = serde_json::from_str(&to_json(&site(Some(github()))).unwrap()).unwrap();
    if let Some(host) = value.get_mut("site").and_then(|s| s.get_mut("host")).and_then(serde_json::Value::as_object_mut) {
        host.remove("folder");
    }
    let Some(HostRef::GitHub { folder, .. }) = from_json(&value.to_string()).unwrap().host else { panic!("a github host") };
    assert_eq!(folder, "");
    // A file with none of the new providers is unchanged: the same text as before.
    assert!(!to_json(&site(Some(folder_host()))).unwrap().contains("github"));
}

fn folder_host() -> HostRef {
    HostRef::Folder { id: "a".into(), path: "/x".into(), gate: false, live_at_top: false, public: None }
}

#[test]
fn hostile_git_and_netlify_settings_are_refused_on_file_open() {
    let mut bad: Vec<HostRef> = Vec::new();
    let gh = |f: &dyn Fn(&mut String, &mut String, &mut String, &mut String)| {
        let mut h = github();
        if let HostRef::GitHub { owner, repo, branch, folder, .. } = &mut h {
            f(owner, repo, branch, folder);
        }
        h
    };
    for owner in ["", "-a", "a-", "a b", "a/b", "a_b", &"a".repeat(40), "a\nb"] {
        bad.push(gh(&|o, _, _, _| *o = owner.into()));
    }
    for repo in ["", ".", "..", "a/b", "a b", "a\nb", &"a".repeat(101), "a?b"] {
        bad.push(gh(&|_, r, _, _| *r = repo.into()));
    }
    for branch in [
        "",
        "-x",
        "a..b",
        "a b",
        "a~b",
        "a^b",
        "a:b",
        "a?b",
        "a*b",
        "a[b",
        "a\\b",
        "/a",
        "a/",
        "a//b",
        "a.lock",
        "a@{b",
        "@",
        "a\nb",
        ".hidden",
        "a/.b",
        "a.",
        "--upload-pack=x",
    ] {
        bad.push(gh(&|_, _, b, _| *b = branch.into()));
    }
    for folder in ["/a", "-a", "a/", "a//b", "a/../b", "..", "a\\b", "a\nb", ".git", "a/.GIT/b", &"a".repeat(256)] {
        bad.push(gh(&|_, _, _, f| *f = folder.into()));
    }
    for base in ["", "http://example.test", "ftp://x", "https://u:p@x.test", "https://x.test/?a", "https://x .test"] {
        let mut h = forgejo();
        if let HostRef::Forgejo { base: b, .. } = &mut h {
            *b = base.into();
        }
        bad.push(h);
    }
    for site in ["", "-x", ".x", "a b", "a/b", "a\nb", "a?b", &"a".repeat(254)] {
        bad.push(HostRef::Netlify { id: "n".into(), site: site.into(), gate: false, public: None });
    }
    for host in &bad {
        assert!(webcraft_model::host_ref_ok(host).is_err(), "{host:?}");
        let mut value: serde_json::Value = serde_json::from_str(&to_json(&site(Some(github()))).unwrap()).unwrap();
        value["site"]["host"] = serde_json::to_value(host).unwrap();
        assert!(from_json(&value.to_string()).is_err(), "{host:?}");
    }
    // A local stand-in address is allowed over http for Forgejo, as for WebDAV.
    let mut local = forgejo();
    if let HostRef::Forgejo { base, .. } = &mut local {
        *base = "http://127.0.0.1:3000".into();
    }
    assert!(webcraft_model::host_ref_ok(&local).is_ok());
}

// ---- WC-16g: n3xu5 member sites ----

fn n3xu5() -> HostRef {
    HostRef::N3xu5 {
        id: "g-4".into(),
        issuer: "https://sso.n3xu5.art".into(),
        api: "https://n3xu5.art".into(),
        site: 12,
        name: "Chair Co".into(),
        public: None,
    }
}

#[test]
fn an_n3xu5_host_round_trips_with_nothing_secret_and_older_files_open_unchanged() {
    let host = n3xu5();
    assert!(webcraft_model::host_ref_ok(&host).is_ok());
    let text = to_json(&site(Some(host.clone()))).unwrap();
    assert_eq!(from_json(&text).unwrap().host, Some(host.clone()), "{text}");
    assert!(text.contains("\"provider\": \"n3xu5\"") && text.contains("\"site\": 12") && text.contains("\"issuer\""), "{text}");
    for word in ["accesstoken", "access_token", "secret", "password", "authorization", "expires"] {
        assert!(!text.to_lowercase().contains(word), "{word} in {text}");
    }
    assert_eq!((host.provider(), host.live_at_top(), host.has_gate()), ("n3xu5", false, false));
    // A file without a name still opens (the name is for people to read).
    let mut value: serde_json::Value = serde_json::from_str(&text).unwrap();
    value["site"]["host"].as_object_mut().unwrap().remove("name");
    let Some(HostRef::N3xu5 { name, .. }) = from_json(&value.to_string()).unwrap().host else { panic!("n3xu5") };
    assert_eq!(name, "");
    // Files written before n3xu5 existed are unchanged, and none says n3xu5.
    for older in [folder_host(), github(), netlify()] {
        assert!(!to_json(&site(Some(older))).unwrap().contains("n3xu5"));
    }
}

#[test]
fn n3xu5_addresses_are_origins_https_except_this_computer_and_dot_test_and_the_site_is_a_number() {
    let with = |issuer: &str, api: &str, site: u64, name: &str| HostRef::N3xu5 {
        id: "n".into(),
        issuer: issuer.into(),
        api: api.into(),
        site,
        name: name.into(),
        public: None,
    };
    for (issuer, api) in [
        ("https://sso.n3xu5.art", "https://n3xu5.art"),
        ("http://127.0.0.1:8081", "http://127.0.0.1:8080"),
        ("http://[::1]:8081", "http://[::1]:8080"),
        ("http://sso.n3xu5.test", "http://n3xu5.test:8080"),
        ("https://sso.example.test", "https://n3xu5.example.test"),
        ("http://sso.n3xu5.localhost:8080", "http://n3xu5.localhost:8080"),
    ] {
        assert!(webcraft_model::host_ref_ok(&with(issuer, api, 1, "")).is_ok(), "{issuer} {api}");
    }
    let mut bad = Vec::new();
    for address in [
        "",
        "http://n3xu5.art",
        "http://localhost:8080",
        "http://.localhost:8080",
        "http://test",
        "http://evil.test.example",
        "ftp://n3xu5.art",
        "https://u:p@n3xu5.art",
        "https://n3xu5.art/",
        "https://n3xu5.art/path",
        "https://n3xu5.art?x=1",
        "https://n3xu5.art#x",
        "https://n3xu5 .art",
        "javascript:alert(1)",
    ] {
        bad.push(with(address, "https://n3xu5.art", 1, ""));
        bad.push(with("https://sso.n3xu5.art", address, 1, ""));
    }
    bad.push(with("https://sso.n3xu5.art", "https://n3xu5.art", 0, ""));
    bad.push(with("https://sso.n3xu5.art", "https://n3xu5.art", u64::MAX, ""));
    bad.push(with("https://sso.n3xu5.art", "https://n3xu5.art", 1, "a\nb"));
    bad.push(with("https://sso.n3xu5.art", "https://n3xu5.art", 1, &"a".repeat(254)));
    for host in &bad {
        assert!(webcraft_model::host_ref_ok(host).is_err(), "{host:?}");
        let mut value: serde_json::Value = serde_json::from_str(&to_json(&site(Some(github()))).unwrap()).unwrap();
        value["site"]["host"] = serde_json::to_value(host).unwrap();
        assert!(from_json(&value.to_string()).is_err(), "{host:?}");
    }
}

fn with_public(mut host: HostRef, address: &str) -> HostRef {
    host.set_public(Some(address.to_owned()));
    host
}

#[test]
fn a_public_address_round_trips_and_an_older_file_without_one_opens_unchanged() {
    for host in [with_public(folder(), "https://chairs.example.com/"), with_public(cloudflare(), "http://localhost:8080/site/")] {
        let text = to_json(&site(Some(host.clone()))).unwrap();
        assert!(text.contains("\"public\""), "{text}");
        assert_eq!(from_json(&text).unwrap().host, Some(host));
    }
    // No address: nothing is written, so the file is what it was before and still opens, at the same version.
    let text = to_json(&site(Some(folder()))).unwrap();
    assert!(!text.contains("public"), "{text}");
    let before = r#"{"provider":"folder","id":"chair-co-1","path":"/home/me/published"}"#;
    let mut value: serde_json::Value = serde_json::from_str(&text).unwrap();
    value["site"]["host"] = serde_json::from_str(before).unwrap();
    let opened = from_json(&value.to_string()).unwrap();
    assert_eq!(opened.host, Some(folder()));
    assert_eq!(opened.host.as_ref().and_then(HostRef::public), None);
}

#[test]
fn a_public_address_is_http_or_https_with_no_login_in_it() {
    for good in [
        "https://chairs.example.com",
        "https://chairs.example.com/",
        "https://doug.github.io/site/",
        "http://chairs.example.com:8080/a/b",
        "http://127.0.0.1:3000/",
        "http://[::1]:3000/",
    ] {
        assert!(webcraft_model::public_address_ok(good), "{good}");
        assert!(webcraft_model::host_ref_ok(&with_public(folder(), good)).is_ok(), "{good}");
    }
    for bad in [
        "",
        "chairs.example.com",
        "ftp://chairs.example.com/",
        "javascript:alert(1)",
        "https://",
        "https:///path",
        "https://user:pass@chairs.example.com/",
        "https://user@chairs.example.com/",
        "https://chairs.example.com/ x",
        "https://chairs.example.com/?a=b",
        "https://chairs.example.com/#top",
        "https://chairs.example.com\\x",
        "https://chairs.example.com:port/",
        "https://chairs.example.com/\nx",
        "https://-bad.example.com/",
    ] {
        assert!(!webcraft_model::public_address_ok(bad), "{bad:?}");
        assert!(webcraft_model::host_ref_ok(&with_public(folder(), bad)).is_err(), "{bad:?}");
    }
    let long = format!("https://example.com/{}", "a".repeat(2100));
    assert!(!webcraft_model::public_address_ok(&long));
}

#[test]
fn a_pages_branch_has_an_address_from_its_settings_and_a_stored_one_wins() {
    let github = |repo: &str| HostRef::GitHub {
        id: "g1".into(),
        owner: "doug".into(),
        repo: repo.into(),
        branch: "main".into(),
        folder: String::new(),
        gate: false,
        public: None,
    };
    assert_eq!(github("site").public_address().as_deref(), Some("https://doug.github.io/site/"));
    assert_eq!(github("doug.github.io").public_address().as_deref(), Some("https://doug.github.io/"));
    // A site file made before addresses were kept still has its GitHub Pages address.
    assert_eq!(github("site").public(), None);
    assert_eq!(with_public(github("site"), "https://chairs.example.com/").public_address().as_deref(), Some("https://chairs.example.com/"));
    let codeberg = |repo: &str, branch: &str, base: &str| HostRef::Forgejo {
        id: "f1".into(),
        base: base.into(),
        owner: "Doug".into(),
        repo: repo.into(),
        branch: branch.into(),
        folder: String::new(),
        gate: false,
        public: None,
    };
    assert_eq!(codeberg("pages", "main", "https://codeberg.org").derived_public().as_deref(), Some("https://doug.codeberg.page/"));
    assert_eq!(codeberg("site", "pages", "https://codeberg.org/").derived_public().as_deref(), Some("https://doug.codeberg.page/site/"));
    assert_eq!(codeberg("site", "main", "https://codeberg.org").derived_public(), None);
    assert_eq!(codeberg("site", "pages", "https://git.example.com").derived_public(), None);
    // The others can't say from their settings.
    assert_eq!(folder().public_address(), None);
    assert_eq!(cloudflare().public_address(), None);
}
