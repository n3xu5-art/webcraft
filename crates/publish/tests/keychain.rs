//! Secrets through the keychain only: connect, use, disconnect removes the entries, a missing keychain is said plainly, and
//! nothing a secret touches is printed.

use webcraft_model::{Element, HostRef, Page, Site, Tag, Theme};
use webcraft_publish::cloudflare::{Connection, connect};
use webcraft_publish::notes::fetch;
use webcraft_publish::secrets::{self, redact};
use webcraft_publish::{
    Addresses, Can, Draft, DraftBuild, Host, Memory, NoteFile, PublishError, Reply, Request, Secret, TokenStore, Version, perform,
};

const TOKEN: &str = "cf-api-token-0123456789-SECRET";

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

fn connection(gate: Option<&str>) -> Connection {
    Connection {
        account: "0123456789abcdef0123456789abcdef".into(),
        worker: "chair-co".into(),
        token: Secret::new(TOKEN),
        gate: gate.map(Secret::new),
    }
}

#[test]
fn connect_keeps_three_entries_under_one_handle_scheme_and_disconnect_removes_them() {
    let store = Memory::new();
    let host = connect(&store, connection(Some("blue-door"))).expect("connect");
    assert_eq!(store.count(), 3);
    for what in [secrets::TOKEN, secrets::READ_KEY, secrets::GATE] {
        let handle = secrets::handle(&host, what);
        assert!(handle.starts_with(&format!("webcraft-host:{}:cloudflare:", host.id())), "{handle}");
        assert!(store.has(&handle), "{handle}");
    }
    assert_eq!(store.get(&secrets::handle(&host, secrets::TOKEN)).expect("get").expect("there").expose(), TOKEN);
    let key = store.get(&secrets::handle(&host, secrets::READ_KEY)).expect("get").expect("there");
    assert_eq!(key.len(), 64, "32 random bytes as hex");

    // What the site file holds has none of it.
    let file = webcraft_model::file::to_json(&site(Some(host.clone()))).expect("json");
    for secret in [TOKEN, key.expose(), "blue-door"] {
        assert!(!file.contains(secret), "a secret is in the site file");
    }

    match perform(Request::Disconnect { host: host.clone() }, &store, None) {
        Reply::Disconnected => {}
        _ => panic!("disconnect"),
    }
    assert_eq!(store.count(), 0, "disconnecting removes the entries");
    // Again is fine.
    assert!(matches!(perform(Request::Disconnect { host }, &store, None), Reply::Disconnected));

    // Without a shared word there are two entries.
    let store = Memory::new();
    connect(&store, connection(None)).expect("connect");
    assert_eq!(store.count(), 2);
}

#[test]
fn two_hosts_do_not_share_entries() {
    let store = Memory::new();
    let a = connect(&store, connection(None)).expect("a");
    let b = connect(&store, connection(None)).expect("b");
    assert_ne!(a.id(), b.id());
    assert_eq!(store.count(), 4);
    secrets::forget(&store, &a).expect("forget");
    assert_eq!(store.count(), 2);
    assert!(store.has(&secrets::handle(&b, secrets::TOKEN)));
}

#[test]
fn a_missing_or_refusing_keychain_is_said_plainly_and_nothing_is_kept() {
    let missing = Memory::missing("no Secret Service on this machine");
    let e = connect(&missing, connection(None)).expect_err("refused").to_string();
    assert!(e.contains("no keychain") && e.contains("no Secret Service on this machine"), "{e}");
    assert!(e.contains("never writes one to a file"), "{e}");
    assert_eq!(missing.count(), 0);

    let host = HostRef::Cloudflare { id: "abc".into(), account: "acc".into(), worker: "w".into(), public: None };
    for request in [Request::Test { host: host.clone() }, Request::Versions { host: host.clone() }, Request::Disconnect { host: host.clone() }] {
        match perform(request, &missing, None) {
            Reply::Failed(e) => assert!(e.sentence().contains("no keychain"), "{e}"),
            _ => panic!("a missing keychain must fail"),
        }
    }

    let refusing = Memory::refusing("the keychain is locked");
    let e = connect(&refusing, connection(Some("w"))).expect_err("refused").to_string();
    assert!(e.contains("locked"), "{e}");
    assert!(!e.contains(TOKEN), "{e}");
    assert_eq!(refusing.count(), 0, "nothing half kept");

    // A host whose token is gone says to connect again.
    let store = Memory::new();
    match perform(Request::Test { host }, &store, None) {
        Reply::Failed(e) => assert!(e.sentence().contains("Connect the host again"), "{e}"),
        _ => panic!("no token"),
    }
}

#[test]
fn an_empty_token_and_a_bad_worker_are_refused_before_anything_is_kept() {
    let store = Memory::new();
    let mut c = connection(None);
    c.token = Secret::new("   ");
    assert!(connect(&store, c).is_err());
    let mut c = connection(None);
    c.worker = "Bad Name".into();
    assert!(connect(&store, c).is_err());
    let mut c = connection(None);
    c.account = "has space".into();
    assert!(connect(&store, c).is_err());
    assert_eq!(store.count(), 0);
}

#[test]
fn secrets_are_not_printed_and_redact_blanks_them() {
    let secret = Secret::new(TOKEN);
    assert!(!format!("{secret:?}").contains(TOKEN));
    assert_eq!(redact(&format!("a {TOKEN} b"), &[&secret]), "a [hidden] b");
    assert_eq!(redact("Authorization: Bearer abc.def-ghi done", &[]), "Authorization: Bearer [hidden] done");
    assert_eq!(redact("BEARER   x", &[]), "BEARER   [hidden]");
    assert_eq!(redact("line\nbreak\ttab", &[]), "line break tab");
    let long = "x".repeat(1000);
    assert!(redact(&long, &[]).chars().count() <= 241);
    // The error type holds no secret when made from outside text.
    let e = PublishError::clean("It failed: ", &format!("token={TOKEN} Bearer {TOKEN}"), &[&secret]);
    assert!(!e.to_string().contains(TOKEN));
}

struct Canned;

impl Host for Canned {
    fn capabilities(&self) -> Can {
        Can { notes: true, ..Can::default() }
    }
    fn describe(&self) -> String {
        "canned".into()
    }
    fn addresses(&self) -> Addresses {
        Addresses::default()
    }
    fn test(&mut self) -> Result<String, PublishError> {
        Ok(String::new())
    }
    fn draft(&mut self, _: &DraftBuild) -> Result<Draft, PublishError> {
        Err(PublishError::new("no"))
    }
    fn versions(&mut self) -> Result<Vec<Version>, PublishError> {
        Ok(Vec::new())
    }
    fn notes(&mut self, _: Option<&str>) -> Result<Vec<NoteFile>, PublishError> {
        let snap = |name: &str, key: &str| {
            serde_json::json!({"format": "webcraft-review-notes", "version": 1, "uploads": [{"name": name, "note": "", "key": key}]}).to_string()
        };
        Ok(vec![
            NoteFile { id: "a".into(), json: snap("ok.png", "good") },
            NoteFile { id: "b".into(), json: snap("gone.png", "missing") },
            NoteFile { id: "c".into(), json: "not json".into() },
        ])
    }
    fn upload(&mut self, key: &str) -> Result<Vec<u8>, PublishError> {
        if key == "good" { Ok(vec![0x89, b'P', b'N', b'G']) } else { Err(PublishError::new("no such file")) }
    }
}

#[test]
fn notes_come_back_with_the_files_they_were_waiting_for_inside() {
    let (files, said) = fetch(&mut Canned, None).expect("fetch");
    assert_eq!(files.len(), 2, "the file that isn't a snapshot is skipped");
    let first: serde_json::Value = serde_json::from_str(&files[0].json).expect("json");
    let upload = &first["uploads"][0];
    assert!(upload.get("key").is_none());
    assert_eq!(upload["data"], "data:application/octet-stream;base64,iVBORw==");
    let second: serde_json::Value = serde_json::from_str(&files[1].json).expect("json");
    assert_eq!(second["uploads"][0]["key"], "missing", "a file that can't be fetched stays waiting");
    assert!(said.iter().any(|s| s.contains("gone.png couldn't be fetched")), "{said:?}");
    assert!(said.iter().any(|s| s.contains("isn't a snapshot")), "{said:?}");
}

#[test]
fn a_draft_is_built_with_the_hosts_addresses_and_the_kept_shared_word() {
    let dir = std::env::temp_dir().join(format!("webcraft-publish-keychain-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("mkdir");
    // A folder host has no notes address; its draft saves a notes file.
    let store = Memory::new();
    let host = HostRef::Folder { id: "chairs".into(), path: dir.display().to_string(), gate: true, live_at_top: false, public: None };
    // Connect a host marks the folder as this host's; nothing is written to a folder without that.
    webcraft_publish::folder::Folder::claim(&dir, "chairs").expect("claim");
    secrets::put(&store, &host, secrets::GATE, &Secret::new("blue-door")).expect("put");
    let reply = perform(Request::Draft { host: host.clone(), site: Box::new(site(Some(host.clone()))), assets: Vec::new() }, &store, None);
    let Reply::Drafted(draft) = reply else { panic!("draft") };
    let page = std::fs::read_to_string(dir.join("drafts/1/index.html")).expect("page");
    assert!(page.contains("data-review-gate=\"blue-door\""));
    assert!(!page.contains("data-review-notes"), "a folder has no notes address");
    let live = std::fs::read_to_string(dir.join("staged/1/index.html")).expect("live");
    assert!(!live.contains("data-review") && !live.contains("blue-door"), "the live build has no review layer and no word");

    // Going live is the confirmed button's: a request of its own.
    assert!(matches!(
        perform(Request::Promote { host: host.clone(), draft: draft.id.clone() }, &store, None),
        Reply::Promoted(webcraft_publish::Outcome::Live)
    ));
    assert_eq!(std::fs::read_to_string(dir.join("live/index.html")).expect("live"), live);
    let Reply::Versions(list) = perform(Request::Versions { host: host.clone() }, &store, None) else { panic!("versions") };
    assert!(list[0].live);
    let Reply::Notes { files, .. } = perform(Request::Notes { host: host.clone(), since: None }, &store, None) else { panic!("notes") };
    assert!(files.is_empty());
    assert!(matches!(perform(Request::Restore { host, version: "1".into() }, &store, None), Reply::Restored(webcraft_publish::Outcome::Live)));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_keychain_trait_is_the_only_way_in() {
    // `Memory` is a `TokenStore`; this is the same trait the app's `Keychain` implements.
    fn takes(_: &dyn TokenStore) {}
    takes(&Memory::new());
    takes(&webcraft_publish::Keychain);
}
