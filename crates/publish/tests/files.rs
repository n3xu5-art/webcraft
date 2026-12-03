//! The shared host layout, against a store in memory: the same flows the folder has, in both layouts, and what the layout
//! promises about files that are not WebCraft's.

use webcraft_publish::files::{FilesHost, Layout, MARKER, META};
use webcraft_publish::store::{MAX_FILE_BYTES, MAX_SITE_FILES, MemoryStore, Store};
use webcraft_publish::{Approve, DraftBuild, Host, OutFile};

fn file(path: &str, contents: &str) -> OutFile {
    OutFile { path: path.to_owned(), contents: contents.to_owned() }
}

fn build(word: &str) -> DraftBuild {
    DraftBuild {
        live: vec![file("index.html", &format!("<h1>{word}</h1>")), file("style.css", "h1{}")],
        review: vec![file("index.html", &format!("<h1>{word}</h1><script src=\"review/review.js\"></script>")), file("review/review.js", "// layer")],
        ..DraftBuild::default()
    }
}

fn text(store: &MemoryStore, path: &str) -> String {
    String::from_utf8_lossy(&store.read(path).unwrap_or_default()).into_owned()
}

const LAYOUTS: [Layout; 4] = [
    Layout { live_at_top: false, draft_tokens: false },
    Layout { live_at_top: false, draft_tokens: true },
    Layout { live_at_top: true, draft_tokens: false },
    Layout { live_at_top: true, draft_tokens: true },
];

/// Where the live site and WebCraft's own parts are, for a layout.
fn places(layout: Layout) -> (&'static str, &'static str) {
    if layout.live_at_top { ("", META) } else { ("live/", "") }
}

#[test]
fn draft_promote_versions_and_restore_in_every_layout() {
    for layout in LAYOUTS {
        let (live, meta) = places(layout);
        let store = MemoryStore::new();
        let mut host = FilesHost::claim_store(store.clone(), layout, "h1").expect("claim");
        assert!(host.capabilities().promote && host.capabilities().notes);
        assert!(host.versions().expect("versions").is_empty());

        let one = host.draft(&build("one")).expect("draft");
        assert_eq!(one.label, "1");
        assert!(store.paths().iter().any(|p| p.starts_with(&format!("{meta}drafts/1")) && p.ends_with("review/review.js")), "{layout:?}");
        assert!(store.read(&format!("{live}index.html")).is_none(), "a draft changes nothing that is live: {layout:?}");

        host.promote(&one.id).expect("promote");
        assert_eq!(text(&store, &format!("{live}index.html")), "<h1>one</h1>", "live is the plain build: {layout:?}");
        assert!(!store.paths().iter().any(|p| p.starts_with(&format!("{live}review"))), "no review layer is ever live");
        assert_eq!(text(&store, &format!("{meta}versions/1/index.html")), "<h1>one</h1>");

        let two = host.draft(&build("two")).expect("draft 2");
        let list = host.versions().expect("versions");
        assert_eq!(list.iter().map(|v| (v.id.as_str(), v.live, v.was_live)).collect::<Vec<_>>(), vec![("2", false, false), ("1", true, true)]);

        host.promote(&two.id).expect("promote 2");
        assert_eq!(text(&store, &format!("{live}index.html")), "<h1>two</h1>");
        host.restore("1").expect("restore");
        assert_eq!(text(&store, &format!("{live}index.html")), "<h1>one</h1>");

        let mut extra = build("three");
        extra.live.push(file("extra/page.html", "x"));
        let three = host.draft(&extra).expect("draft 3");
        host.promote(&three.id).expect("promote 3");
        assert!(store.read(&format!("{live}extra/page.html")).is_some());
        host.restore("1").expect("restore");
        assert!(store.read(&format!("{live}extra/page.html")).is_none(), "a file the restored version lacks is removed: {layout:?}");

        let four = host.draft(&build("four")).expect("draft 4");
        assert!(host.restore(&four.id).is_err(), "a draft that was never live can't be put back");
        assert!(host.promote("nope").is_err() && host.promote("99").is_err());
    }
}

#[test]
fn a_draft_on_a_served_host_has_a_random_name() {
    let store = MemoryStore::new();
    let mut host = FilesHost::claim_store(store.clone(), Layout::for_remote(false), "h1").expect("claim");
    let a = host.draft(&build("a")).expect("draft");
    let b = host.draft(&build("b")).expect("draft");
    let draft_dirs: Vec<String> = store
        .paths()
        .iter()
        .filter_map(|p| p.strip_prefix("drafts/").and_then(|r| r.split('/').next()).map(str::to_owned))
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    assert_eq!(draft_dirs.len(), 2);
    for dir in &draft_dirs {
        let (n, token) = dir.split_once('-').expect("n-token");
        assert!(n.parse::<u32>().is_ok());
        assert_eq!(token.len(), 12, "{dir}");
        assert!(token.bytes().all(|b| b.is_ascii_hexdigit()), "{dir}");
    }
    assert_ne!(draft_dirs[0].split_once('-').map(|x| x.1), draft_dirs[1].split_once('-').map(|x| x.1), "each draft has its own token");
    assert!(a.url.contains("drafts/1-") && b.url.contains("drafts/2-"), "{} {}", a.url, b.url);
    // Promote finds the staged folder by its token.
    host.promote(&b.id).expect("promote");
}

#[test]
fn live_at_the_top_never_touches_what_isnt_webcrafts() {
    let store = MemoryStore::new();
    let layout = Layout::for_remote(true);
    // The web root already holds someone's files, one with the name of the site's own page.
    store.plant("robots.txt", b"theirs", 1);
    store.plant("blog/post.html", b"theirs", 1);
    store.plant("index.html", b"their home page", 1);
    let mut host = FilesHost::claim_store(store.clone(), layout, "h1").expect("claim");
    let d = host.draft(&build("one")).expect("draft");

    // A file of theirs with the same name as one of the site's is not replaced, and nothing at all is written.
    let err = host.promote(&d.id).expect_err("their index.html is in the way");
    assert!(err.sentence().contains("index.html") && err.sentence().contains("didn't publish"), "{err}");
    assert_eq!(text(&store, "index.html"), "their home page");
    assert!(store.read("style.css").is_none(), "nothing was written before the refusal");

    // They move it away; now it goes live beside their other files.
    store.plant("index.html.theirs", b"their home page", 1);
    store.clone().delete("index.html").expect("moved away");
    host.promote(&d.id).expect("promote");
    assert_eq!(text(&store, "index.html"), "<h1>one</h1>");
    assert_eq!(text(&store, "robots.txt"), "theirs");
    assert_eq!(text(&store, "blog/post.html"), "theirs");

    // A later version without style.css removes it, and only it; their files stay.
    let mut next = build("two");
    next.live.retain(|f| f.path != "style.css");
    let two = host.draft(&next).expect("draft 2");
    host.promote(&two.id).expect("promote 2");
    assert!(store.read("style.css").is_none(), "WebCraft's own old file goes");
    assert_eq!(text(&store, "robots.txt"), "theirs");
    assert_eq!(text(&store, "blog/post.html"), "theirs");
    assert_eq!(text(&store, "index.html.theirs"), "their home page");
    // Nothing of WebCraft's is outside _webcraft/ except the site itself.
    for p in store.paths() {
        assert!(p.starts_with(META) || ["index.html", "robots.txt", "blog/post.html", "index.html.theirs"].contains(&p.as_str()), "{p}");
    }
    host.restore("1").expect("restore 1");
    assert!(store.read("style.css").is_some() && store.read("robots.txt").is_some());
}

#[test]
fn an_unmarked_base_is_never_written_to() {
    for layout in LAYOUTS {
        let (_, meta) = places(layout);
        let store = MemoryStore::new();
        // No marker: open is refused before anything is written.
        assert!(FilesHost::open_store(store.clone(), layout, "h1").is_err());
        assert!(store.paths().is_empty());
        // Someone's own live/ (or _webcraft/) is never adopted.
        let theirs = if layout.live_at_top { "_webcraft/theirs.txt" } else { "live/theirs.txt" };
        store.plant(theirs, b"keep me", 1);
        assert!(FilesHost::claim_store(store.clone(), layout, "h1").is_err(), "{layout:?}");
        assert_eq!(text(&store, theirs), "keep me");
        store.clone().delete(theirs).expect("cleared");
        // Claimed: the marker holds the id, and only that id opens it.
        FilesHost::claim_store(store.clone(), layout, "h1").expect("claim");
        assert_eq!(text(&store, &format!("{meta}{MARKER}")).trim(), "h1");
        assert!(FilesHost::open_store(store.clone(), layout, "h1").is_ok());
        assert!(FilesHost::open_store(store.clone(), layout, "other").is_err());
    }
}

#[test]
fn notes_are_the_snapshot_files_in_the_notes_folder() {
    for layout in [Layout::for_remote(false), Layout::for_remote(true)] {
        let (_, meta) = places(layout);
        let store = MemoryStore::new();
        let mut host = FilesHost::claim_store(store.clone(), layout, "h1").expect("claim");
        assert!(host.notes(None).expect("none yet").is_empty());
        store.plant(&format!("{meta}notes/ann.json"), b"{\"a\":1}", 1_000);
        store.plant(&format!("{meta}notes/readme.txt"), b"not notes", 1_000);
        store.plant(&format!("{meta}notes/deep/bob.json"), b"{}", 1_000);
        let got = host.notes(None).expect("notes");
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!(got[0].id, "ann");
        assert!(host.notes(Some("2999-01-01T00:00:00Z")).expect("since").is_empty());
        assert_eq!(host.notes(Some("1970-01-01T00:00:00Z")).expect("since long ago").len(), 1);
        assert!(host.upload("0123").is_err());
    }
}

#[test]
fn hostile_file_names_and_sizes_are_refused() {
    let store = MemoryStore::new();
    let mut host = FilesHost::claim_store(store.clone(), Layout::for_remote(false), "h1").expect("claim");
    for bad in ["../escape.html", "/abs.html", "a/../../b.html", "a\\b.html", "", "a//b.html", "a/./b.html", "line\nbreak.html"] {
        let mut b = build("x");
        b.live.push(file(bad, "x"));
        let err = host.draft(&b).expect_err(bad);
        assert!(err.sentence().contains("can't be written"), "{bad}: {err}");
    }
    assert!(!store.paths().iter().any(|p| p.starts_with("drafts") || p.starts_with("staged")), "a refused draft wrote nothing");
    let mut big = build("x");
    big.live.push(OutFile { path: "huge.bin".into(), contents: "x".repeat(usize::try_from(MAX_FILE_BYTES).unwrap_or(0) + 1) });
    assert!(host.draft(&big).expect_err("too large").sentence().contains("MB"));
    let mut many = build("x");
    many.live = (0..=MAX_SITE_FILES).map(|i| file(&format!("p{i}.html"), "x")).collect();
    assert!(host.draft(&many).expect_err("too many").sentence().contains("2000"));
}

#[test]
fn a_damaged_list_is_said_and_not_overwritten() {
    let store = MemoryStore::new();
    store.plant("versions.json", b"not json", 1);
    let mut host = FilesHost::claim_store(store.clone(), Layout::for_remote(false), "h1").expect("claim");
    assert!(host.versions().is_err());
    assert!(host.draft(&build("x")).is_err());
    assert_eq!(text(&store, "versions.json"), "not json");
    // A list that names a path that isn't WebCraft's to touch is refused too.
    let store = MemoryStore::new();
    let mut host = FilesHost::claim_store(store.clone(), Layout::for_remote(true), "h1").expect("claim");
    store.plant(
        "_webcraft/versions.json",
        br#"{"format":"webcraft-versions","version":1,"next":1,"live":null,"entries":[],"liveFiles":["../../etc/passwd"]}"#,
        1,
    );
    assert!(host.versions().is_err());
}

#[test]
fn the_test_writes_and_removes_a_file_of_its_own() {
    for layout in [Layout::for_remote(false), Layout::for_remote(true)] {
        let store = MemoryStore::new();
        store.plant("theirs.txt", b"x", 1);
        let mut host = FilesHost::claim_store(store.clone(), layout, "h1").expect("claim");
        let said = host.test().expect("test");
        assert!(said.starts_with("The folder can be used. It holds 0 drafts or versions."), "{said}");
        assert!(!store.paths().iter().any(|p| p.contains(".webcraft-test")), "the test file is removed");
        assert_eq!(text(&store, "theirs.txt"), "x");
    }
}

// ---- The Files area's single-file calls (WC-19) ----

#[test]
fn live_files_list_get_and_put_in_both_places() {
    for top in [false, true] {
        let layout = Layout { live_at_top: top, draft_tokens: false };
        let (live, meta) = places(layout);
        let store = MemoryStore::new();
        let mut host = FilesHost::claim_store(store.clone(), layout, "h1").expect("claim");
        store.plant(&format!("{live}index.html"), b"old", 1_700_000_000);
        store.plant(&format!("{live}images/a.png"), b"png", 1_700_000_100);
        let one = host.draft(&build("one")).expect("draft");

        // Only the live site is listed: no marker, no drafts, no `live/` in the names.
        let listed = host.live_files().expect("list");
        let names: Vec<&str> = listed.iter().map(|l| l.path.as_str()).collect();
        assert_eq!(names, ["images/a.png", "index.html"], "top={top}");
        assert_eq!(listed.last().and_then(|l| l.modified), Some(1_700_000_000));
        assert_eq!(host.live_get("images/a.png").expect("get"), b"png");
        assert!(host.live_get("nope.html").is_err());

        // A file that is there is not written over unless the caller says it asked; nothing else changes.
        let err = host.live_put("index.html", b"new", false).expect_err("not asked");
        assert!(err.sentence().contains("index.html is on the host now"), "{}", err.sentence());
        assert_eq!(text(&store, &format!("{live}index.html")), "old");
        assert!(host.live_put("index.html", b"new", true).expect("replace"));
        assert_eq!(text(&store, &format!("{live}index.html")), "new");
        assert!(!host.live_put("about.html", b"about", false).expect("add"));
        assert_eq!(text(&store, &format!("{live}about.html")), "about");

        // The versions are untouched, and no call deletes: the draft is still there.
        assert_eq!(host.versions().expect("versions").len(), 1);
        assert!(store.paths().iter().any(|p| p.starts_with(&format!("{meta}drafts/{}", one.id))));
    }
}

#[test]
fn live_files_leaves_webcraft_own_parts_and_bad_paths_alone() {
    let layout = Layout { live_at_top: true, draft_tokens: false };
    let store = MemoryStore::new();
    let mut host = FilesHost::claim_store(store.clone(), layout, "h1").expect("claim");
    host.draft(&build("one")).expect("draft");
    assert!(host.live_files().expect("list").is_empty(), "the marker and _webcraft/ are not the site's files");
    for path in [MARKER, ".webcraft-host", "_webcraft/versions.json", "_webcraft", "../x", "/x", "a//b", "a\\b"] {
        assert!(host.live_put(path, b"x", true).is_err(), "{path}");
        assert!(host.live_get(path).is_err(), "{path}");
    }
    assert!(host.live_put("big.bin", &vec![0u8; MAX_FILE_BYTES as usize + 1], true).is_err());
    assert_eq!(store.read(&format!("{META}{MARKER}")).map(|b| b.starts_with(b"h1")), Some(true));
}
