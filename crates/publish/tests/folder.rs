//! The folder provider end to end: draft, promote, versions, restore, notes. Writes are atomic, links are refused and nothing
//! is written outside the folder.

use std::fs;
use std::path::{Path, PathBuf};

use webcraft_publish::folder::Folder;
use webcraft_publish::{Approve, DraftBuild, Host, OutFile};

fn tmp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("webcraft-publish-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("mkdir");
    dir
}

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

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

#[test]
fn draft_promote_versions_restore_and_notes() {
    let root = tmp("flow");
    let mut host = Folder::claim(&root, "test-host").expect("claim");
    assert!(host.capabilities().promote && host.capabilities().notes);
    assert!(host.versions().expect("versions").is_empty());

    let one = host.draft(&build("one")).expect("draft");
    assert_eq!(one.label, "1");
    assert!(read(&root.join("drafts/1/index.html")).contains("review.js"), "the draft shows the review layer");
    assert!(!root.join("live").exists(), "a draft changes nothing that is live");

    host.promote(&one.id).expect("promote");
    assert_eq!(read(&root.join("live/index.html")), "<h1>one</h1>", "live is the plain build, with no review layer");
    assert!(!root.join("live/review").exists());
    assert_eq!(read(&root.join("versions/1/index.html")), "<h1>one</h1>");

    let two = host.draft(&build("two")).expect("draft 2");
    assert_eq!(two.label, "2");
    let list = host.versions().expect("versions");
    assert_eq!(list.iter().map(|v| (v.id.as_str(), v.live, v.was_live)).collect::<Vec<_>>(), vec![("2", false, false), ("1", true, true)]);

    host.promote(&two.id).expect("promote 2");
    assert_eq!(read(&root.join("live/index.html")), "<h1>two</h1>");
    let list = host.versions().expect("versions");
    assert_eq!(list.iter().map(|v| (v.id.as_str(), v.live)).collect::<Vec<_>>(), vec![("2", true), ("1", false)]);

    host.restore("1").expect("restore");
    assert_eq!(read(&root.join("live/index.html")), "<h1>one</h1>");
    assert!(host.versions().expect("versions").iter().any(|v| v.id == "1" && v.live));
    // Something only in version 2 is gone from live.
    let mut extra = build("three");
    extra.live.push(file("extra/page.html", "x"));
    let three = host.draft(&extra).expect("draft 3");
    host.promote(&three.id).expect("promote 3");
    assert!(root.join("live/extra/page.html").exists());
    host.restore("1").expect("restore");
    assert!(!root.join("live/extra/page.html").exists(), "a file the restored version lacks is removed");

    // A draft that was never live can't be "put back".
    let four = host.draft(&build("four")).expect("draft 4");
    assert!(host.restore(&four.id).is_err());
    assert!(host.promote("nope").is_err());
    assert!(host.promote("99").is_err());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn notes_are_the_snapshot_files_dropped_in_the_notes_folder() {
    let root = tmp("notes");
    let mut host = Folder::claim(&root, "test-host").expect("claim");
    assert!(host.notes(None).expect("none yet").is_empty());
    fs::create_dir(root.join("notes")).expect("mkdir");
    fs::write(root.join("notes/ann.json"), "{\"a\":1}").expect("write");
    fs::write(root.join("notes/readme.txt"), "not notes").expect("write");
    let got = host.notes(None).expect("notes");
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].id, "ann");
    assert!(host.notes(Some("2999-01-01T00:00:00Z")).expect("since").is_empty());
    assert!(host.upload("0123").is_err());
    let _ = fs::remove_dir_all(&root);
}

#[cfg(unix)]
#[test]
fn links_are_refused_and_nothing_is_written_outside_the_folder() {
    use std::os::unix::fs::symlink;
    let outside = tmp("outside");
    let root = tmp("links");

    // The folder itself is a link.
    let link_root = std::env::temp_dir().join(format!("webcraft-publish-linkroot-{}", std::process::id()));
    let _ = fs::remove_file(&link_root);
    symlink(&root, &link_root).expect("symlink");
    assert!(Folder::claim(&link_root, "test-host").is_err());
    let _ = fs::remove_file(&link_root);

    // A subfolder is a link to somewhere else: a draft is refused and the other place is untouched.
    symlink(&outside, root.join("drafts")).expect("symlink");
    let mut host = Folder::claim(&root, "test-host").expect("claim");
    let err = host.draft(&build("x")).expect_err("a linked drafts folder");
    assert!(err.sentence().contains("link"), "{err}");
    assert_eq!(fs::read_dir(&outside).expect("ls").count(), 0, "nothing was written through the link");
    fs::remove_file(root.join("drafts")).expect("rm link");
    let _ = fs::remove_dir_all(root.join("staged"));

    // A file inside live/ that is a link is refused and not followed.
    let one = host.draft(&build("one")).expect("draft");
    fs::create_dir_all(root.join("live")).expect("mkdir");
    fs::write(outside.join("precious.txt"), "keep").expect("write");
    symlink(outside.join("precious.txt"), root.join("live/index.html")).expect("symlink");
    assert!(host.promote(&one.id).is_err());
    assert_eq!(read(&outside.join("precious.txt")), "keep");

    // The notes folder as a link is refused.
    fs::remove_file(root.join("live/index.html")).expect("rm");
    symlink(&outside, root.join("notes")).expect("symlink");
    assert!(host.notes(None).is_err());
    let _ = fs::remove_dir_all(&root);
    let _ = fs::remove_dir_all(&outside);
}

#[test]
fn hostile_file_names_are_refused() {
    let root = tmp("names");
    let mut host = Folder::claim(&root, "test-host").expect("claim");
    for bad in ["../escape.html", "/abs.html", "a/../../b.html", "a\\b.html", "", "a//b.html", "a/./b.html"] {
        let mut b = build("x");
        b.live.push(file(bad, "x"));
        let err = host.draft(&b).expect_err(bad);
        assert!(err.sentence().contains("can't be written"), "{bad}: {err}");
    }
    assert!(!root.parent().expect("parent").join("escape.html").exists());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_damaged_list_is_said_and_not_overwritten() {
    let root = tmp("damaged");
    fs::write(root.join("versions.json"), "not json").expect("write");
    let mut host = Folder::claim(&root, "test-host").expect("claim");
    assert!(host.versions().is_err());
    assert!(host.draft(&build("x")).is_err());
    assert_eq!(read(&root.join("versions.json")), "not json");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn writes_leave_no_temporary_files() {
    let root = tmp("atomic");
    let mut host = Folder::claim(&root, "test-host").expect("claim");
    let d = host.draft(&build("one")).expect("draft");
    host.promote(&d.id).expect("promote");
    let mut names = Vec::new();
    fn walk(dir: &Path, names: &mut Vec<String>) {
        for e in fs::read_dir(dir).expect("ls").flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, names);
            } else {
                names.push(p.file_name().expect("n").to_string_lossy().into_owned());
            }
        }
    }
    walk(&root, &mut names);
    assert!(names.iter().all(|n| !n.contains(".tmp") && (!n.starts_with('.') || n == webcraft_publish::folder::MARKER)), "{names:?}");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_folder_is_written_only_when_its_marker_names_the_host() {
    let dir = std::env::temp_dir().join(format!("wc16d-marker-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    // A folder no one connected: refused before anything is touched, as a site file from elsewhere might name it.
    assert!(Folder::open(&dir, "abc").is_err());
    // Someone's own live/ is never adopted.
    std::fs::create_dir_all(dir.join("live")).expect("live");
    std::fs::write(dir.join("live/theirs.txt"), b"keep me").expect("theirs");
    assert!(Folder::claim(&dir, "abc").is_err());
    assert_eq!(std::fs::read(dir.join("live/theirs.txt")).expect("still there"), b"keep me");
    std::fs::remove_dir_all(dir.join("live")).expect("clear");
    // Claimed: the marker holds the id, and only that id opens it.
    Folder::claim(&dir, "abc").expect("claim");
    assert_eq!(std::fs::read_to_string(dir.join(".webcraft-host")).expect("marker").trim(), "abc");
    assert!(Folder::open(&dir, "abc").is_ok());
    assert!(Folder::open(&dir, "other").is_err());
    let _ = std::fs::remove_dir_all(&dir);
}
