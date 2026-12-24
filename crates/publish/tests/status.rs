//! The client's status page of a draft (WC-22c): written when the draft is made, from what the host knows then, with the
//! words for how approval works on each kind of host.

use webcraft_model::{Element, HostRef, Page, Site, Tag, Theme};
use webcraft_publish::files::{FilesHost, Layout};
use webcraft_publish::store::MemoryStore;
use webcraft_publish::{Approve, Memory, approval_words, make_draft};

fn site(name: &str) -> Site {
    Site {
        style_island: None,
        backend: Default::default(),
        profile: Default::default(),
        canary_days: webcraft_model::DEFAULT_CANARY_DAYS,
        island_scripts: Default::default(),
        time_zone: None,
        sitemap: true,
        version_address: None,
        mirrors: Vec::new(),
        mirror: None,
        name: name.into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Home".into(),
            body: vec![Element::new(Tag::Main, "Main").with_text("Chairs")],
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
        host: None,
    }
}

fn folder() -> HostRef {
    HostRef::Folder { id: "h1".into(), path: "/unused".into(), gate: false, live_at_top: false, public: None }
}

fn status_of(store: &MemoryStore, n: u32) -> String {
    let path = store.paths().into_iter().find(|p| p.starts_with(&format!("drafts/{n}")) && p.ends_with("review/status.html")).expect("a status page");
    String::from_utf8_lossy(&store.read(&path).unwrap_or_default()).into_owned()
}

#[test]
fn a_draft_with_nothing_live_says_so_and_says_which_draft_it_is() {
    let store = MemoryStore::new();
    let mut host = FilesHost::claim_store(store.clone(), Layout { live_at_top: false, draft_tokens: false }, "h1").expect("claim");
    make_draft(&mut host, &Memory::new(), &folder(), &site("Chair Co."), vec![]).expect("draft");
    let page = status_of(&store, 1);
    assert!(page.contains("<h1>Chair Co.: where this draft stands</h1>"), "{page}");
    assert!(page.contains("This is draft 1, made "), "{page}");
    assert!(page.contains("Nothing is live yet."), "{page}");
    assert!(page.contains("This draft has had 0 notes so far."), "{page}");
    assert!(page.contains("press Make live"), "{page}");
    assert!(page.contains("there is nothing to put back yet"), "{page}");
    // The draft's own pages link to it, and the plain build that goes live has neither the page nor the link.
    let index = store.paths().into_iter().find(|p| p.starts_with("drafts/1") && p.ends_with("index.html")).expect("the draft's page");
    assert!(String::from_utf8_lossy(&store.read(&index).unwrap_or_default()).contains("data-review-status=\"review/status.html\""));
    assert!(!store.paths().iter().any(|p| p.starts_with("staged/") && p.contains("status")), "{:?}", store.paths());
}

#[test]
fn a_draft_made_while_a_version_is_live_says_which_and_since_when() {
    let store = MemoryStore::new();
    let mut host = FilesHost::claim_store(store.clone(), Layout { live_at_top: false, draft_tokens: false }, "h1").expect("claim");
    let tokens = Memory::new();
    let first = make_draft(&mut host, &tokens, &folder(), &site("Chair Co."), vec![]).expect("draft 1");
    host.promote(&first.id).expect("promote");
    make_draft(&mut host, &tokens, &folder(), &site("Chair Co."), vec![]).expect("draft 2");
    let page = status_of(&store, 2);
    assert!(page.contains("This is draft 2, made "), "{page}");
    assert!(page.contains("Version 1 has been live since "), "{page}");
    assert!(!page.contains("Nothing is live yet"), "{page}");
    // Version 1 is live now, so there is no earlier one to put back.
    assert!(page.contains("there is nothing to put back yet"), "{page}");
    // After a second version has been live, the first can be put back.
    let second = make_draft(&mut host, &tokens, &folder(), &site("Chair Co."), vec![]).expect("draft 3");
    host.promote(&second.id).expect("promote 3");
    make_draft(&mut host, &tokens, &folder(), &site("Chair Co."), vec![]).expect("draft 4");
    let page = status_of(&store, 4);
    assert!(page.contains("Version 3 has been live since "), "{page}");
    assert!(page.contains("press Put back"), "{page}");
}

#[test]
fn a_site_name_is_escaped_on_the_page() {
    let store = MemoryStore::new();
    let mut host = FilesHost::claim_store(store.clone(), Layout { live_at_top: false, draft_tokens: false }, "h1").expect("claim");
    make_draft(&mut host, &Memory::new(), &folder(), &site("<script>alert(1)</script> & Co."), vec![]).expect("draft");
    let page = status_of(&store, 1);
    assert!(!page.contains("<script"), "{page}");
    assert!(page.contains("&lt;script&gt;alert(1)&lt;/script&gt; &amp; Co."), "{page}");
}

fn all_hosts() -> Vec<(&'static str, HostRef)> {
    let id = || "h".to_owned();
    vec![
        ("folder", HostRef::Folder { id: id(), path: "/x".into(), gate: false, live_at_top: false, public: None }),
        (
            "sftp",
            HostRef::Sftp {
                id: id(),
                host: "h.example".into(),
                user: "u".into(),
                port: 22,
                path: String::new(),
                gate: false,
                live_at_top: false,
                public: None,
            },
        ),
        (
            "webdav",
            HostRef::WebDav { id: id(), url: "https://dav.example/".into(), user: String::new(), gate: false, live_at_top: false, public: None },
        ),
        (
            "s3",
            HostRef::S3 {
                public: None,
                id: id(),
                endpoint: "https://s3.example".into(),
                region: "r".into(),
                bucket: "b".into(),
                prefix: String::new(),
                path_style: false,
                gate: false,
                live_at_top: false,
            },
        ),
        (
            "github",
            HostRef::GitHub {
                id: id(),
                owner: "o".into(),
                repo: "r".into(),
                branch: "gh-pages".into(),
                folder: String::new(),
                gate: false,
                public: None,
            },
        ),
        (
            "forgejo",
            HostRef::Forgejo {
                public: None,
                id: id(),
                base: "https://codeberg.org".into(),
                owner: "o".into(),
                repo: "r".into(),
                branch: "pages".into(),
                folder: String::new(),
                gate: false,
            },
        ),
        ("netlify", HostRef::Netlify { id: id(), site: "s".into(), gate: false, public: None }),
        ("cloudflare", HostRef::Cloudflare { id: id(), account: "a".into(), worker: "w".into(), public: None }),
        (
            "n3xu5",
            HostRef::N3xu5 {
                id: id(),
                issuer: "https://sso.example".into(),
                api: "https://n3.example".into(),
                site: 7,
                name: "Chair Co.".into(),
                public: None,
            },
        ),
    ]
}

#[test]
fn every_kind_of_host_has_its_own_approval_and_put_back_words() {
    let mut seen = std::collections::BTreeSet::new();
    for (kind, host) in all_hosts() {
        let (approve, back) = approval_words(&host);
        assert!(approve.contains("open Publish") && back.contains("open Publish"), "{kind}: {approve} / {back}");
        assert!(approve.contains("Only a person can do this"), "{kind}: only a person approves");
        assert!(seen.insert(approve.clone()) || kind == "sftp" || kind == "webdav" || kind == "s3", "{kind} repeats another host's words");
        match kind {
            "n3xu5" => {
                assert!(approve.contains("Ask to make live") && approve.contains("owner approves it on n3xu5's own go-live page"), "{approve}");
                assert!(back.contains("Ask to put back"), "{back}");
            }
            "netlify" => assert!(approve.contains("Netlify then replaces everything on the site"), "{approve}"),
            "github" => assert!(approve.contains("gh-pages branch") && back.contains("gh-pages branch"), "{approve} / {back}"),
            "forgejo" => assert!(approve.contains("pages branch"), "{approve}"),
            "cloudflare" => assert!(approve.contains("the version that visitors get"), "{approve}"),
            _ => assert!(approve.contains("copies this draft over the live site"), "{approve}"),
        }
        if kind != "n3xu5" {
            assert!(approve.contains("press Make live") && back.contains("press Put back"), "{kind}");
        }
    }
}
