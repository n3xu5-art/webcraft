//! The Files area (WC-19) by keyboard: the site's own files beside the connected host's, Put and Get one file at a time, each
//! asking first and saying what it would replace, and nothing deleting. The host is a real folder on this computer (the folder
//! provider's store); the keychain is in memory; the site's folder is the fake's.

mod common;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use common::{Log, editor, focused_role, press, tree_text};
use egui::Key;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_edit::Document;
use webcraft_model::{Element, HostRef, Page, Site, Tag, Theme};
use webcraft_publish::{Secret, secrets};
use webcraft_ui::{App, CommandRef};

fn site(host: Option<HostRef>) -> Site {
    Site {
        backend: Default::default(),
        profile: Default::default(),
        canary_days: webcraft_model::DEFAULT_CANARY_DAYS,
        mirrors: Vec::new(),
        mirror: None,
        fonts: Vec::new(),
        handover: false,
        designer: None,
        handover_note: None,
        host,
        name: "Chair Co.".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Home".into(),
            body: vec![Element::new(Tag::Heading(1), "Headline").with_text("Chairs")],
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
        }],
        breakpoints: Vec::new(),
        tokens: Vec::new(),
        theme: Theme::default(),
    }
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("webcraft-ui-files-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("mkdir");
    dir
}

/// A folder host as Connect a host leaves it, with the live site under `live/`.
fn folder_host(dir: &Path) -> HostRef {
    webcraft_publish::folder::Folder::claim(dir, "chairs").expect("claim the folder");
    HostRef::Folder { id: "chairs".into(), path: dir.display().to_string(), gate: false, live_at_top: false, public: None }
}

fn open(host: Option<HostRef>) -> (Harness<'static, App>, Rc<RefCell<Log>>) {
    let (mut harness, log) = editor();
    harness.state_mut().open_document(Document::new(site(host)), Some(PathBuf::from("/site/chairs.webcraft")));
    harness.run();
    (harness, log)
}

fn view_files(harness: &mut Harness<'_, App>) {
    let ctx = harness.ctx.clone();
    harness.state_mut().run_command(&ctx, &CommandRef::new("view.files"));
    harness.run_steps(4);
}

fn status(harness: &Harness<'_, App>) -> String {
    harness.state().status().to_owned()
}

fn rows(harness: &Harness<'_, App>) -> Vec<String> {
    harness
        .root()
        .children_recursive()
        .filter(|n| n.accesskit_node().role() == Role::ListBoxOption)
        .filter_map(|n| n.accesskit_node().label())
        .collect()
}

fn enabled(harness: &Harness<'_, App>, label: &str) -> bool {
    !harness.get_by_role_and_label(Role::Button, label).accesskit_node().is_disabled()
}

/// F6 to the Files heading, then Tab until the keyboard is on a row whose name starts with `prefix`.
fn into_list(harness: &mut Harness<'_, App>, prefix: &str) {
    for _ in 0..12 {
        if focused_role(harness) == Some((Role::Heading, "Files".to_owned())) {
            break;
        }
        press(harness, Key::F6);
    }
    for _ in 0..12 {
        press(harness, Key::Tab);
        if focused_role(harness).is_some_and(|(role, name)| role == Role::ListBoxOption && name.starts_with(prefix)) {
            return;
        }
    }
    panic!("the keyboard never reached a row starting {prefix:?}: {:?}", focused_role(harness));
}

fn press_until_focused(harness: &mut Harness<'_, App>, key: Key, role: Role, name: &str) {
    for _ in 0..8 {
        if focused_role(harness) == Some((role, name.to_owned())) {
            return;
        }
        press(harness, key);
    }
    panic!("never reached {role:?} {name:?}: {:?}", focused_role(harness));
}

fn live(dir: &Path, path: &str) -> Option<String> {
    std::fs::read_to_string(dir.join("live").join(path)).ok()
}

/// A host folder with an old index.html and an about.html of its own on the live site.
fn host_with_files(name: &str) -> (PathBuf, HostRef) {
    let dir = scratch(name);
    let host = folder_host(&dir);
    std::fs::create_dir_all(dir.join("live")).expect("live");
    std::fs::write(dir.join("live/index.html"), "old home").expect("index");
    std::fs::write(dir.join("live/about.html"), "about us").expect("about");
    (dir, host)
}

#[test]
fn the_area_is_hidden_until_chosen_and_both_sides_are_listed() {
    let (_dir, host) = host_with_files("lists");
    let (mut harness, log) = open(Some(host));
    log.borrow_mut().site_folder.insert("images/hero.png".into(), vec![1, 2, 3]);
    assert!(harness.query_by_role_and_label(Role::Region, "Files").is_none());
    view_files(&mut harness);
    harness.get_by_role_and_label(Role::Region, "Files");
    harness.get_by_role_and_label(Role::Heading, "Files");
    harness.get_by_role_and_label(Role::ListBox, "This site");
    harness.get_by_role_and_label(Role::ListBox, "On the host");

    let shown = rows(&harness);
    // What an export would write, then the site's pictures; each says whether the host has it.
    assert!(shown.iter().any(|r| r.starts_with("index.html, ") && r.ends_with(", on the host")), "{shown:?}");
    assert!(shown.iter().any(|r| r.starts_with("style.css, ") && r.ends_with(", not on the host")), "{shown:?}");
    assert!(shown.iter().any(|r| r == "images/hero.png, 3 bytes, not on the host"), "{shown:?}");
    // The host's files are the live site's, with no `live/` in their names and none of WebCraft's own parts.
    assert!(shown.iter().any(|r| r.starts_with("index.html, 8 bytes, changed 20")), "{shown:?}");
    assert!(shown.iter().any(|r| r.starts_with("about.html, 8 bytes, changed 20")), "{shown:?}");
    assert!(!shown.iter().any(|r| r.contains("webcraft-host") || r.contains("live/")), "{shown:?}");
    assert_eq!(log.borrow().published, ["host_files"]);
    assert!(status(&harness).starts_with("The host has 2 files"), "{}", status(&harness));
    // The host's note about the live folder is there, since this host keeps its live site under `live/`.
    assert!(tree_text(&harness).contains("Making a draft live replaces everything in the live folder"));
}

#[test]
fn a_put_asks_what_it_would_replace_and_only_the_confirm_button_writes() {
    let (dir, host) = host_with_files("put");
    let (mut harness, log) = open(Some(host));
    view_files(&mut harness);
    into_list(&mut harness, "index.html");

    // Enter asks. The question says what is there, the keyboard is on Cancel, and nothing has been sent.
    press(&mut harness, Key::Enter);
    harness.get_by_role_and_label(Role::AlertDialog, "Put a file on the host");
    harness.get_by_label("Put index.html on the host?");
    let text = tree_text(&harness);
    assert!(text.contains("Replaces index.html on the host, changed 20"), "{text}");
    assert!(text.contains("The file that is there now isn't kept."), "{text}");
    assert_eq!(focused_role(&harness), Some((Role::Button, "Cancel".to_owned())));
    assert_eq!(log.borrow().published, ["host_files"], "asking sends nothing");

    // A stray Enter on Cancel changes nothing, and the keyboard comes back to the area.
    press(&mut harness, Key::Enter);
    assert!(harness.query_by_role_and_label(Role::AlertDialog, "Put a file on the host").is_none());
    assert_eq!(live(&dir, "index.html").as_deref(), Some("old home"));
    assert_eq!(log.borrow().published, ["host_files"]);
    assert_eq!(status(&harness), "Cancelled. Nothing was changed.");
    assert_eq!(focused_role(&harness), Some((Role::Heading, "Files".to_owned())));

    // Escape cancels too.
    into_list(&mut harness, "index.html");
    press(&mut harness, Key::Enter);
    press(&mut harness, Key::Escape);
    assert_eq!(live(&dir, "index.html").as_deref(), Some("old home"));
    assert_eq!(log.borrow().published, ["host_files"]);

    // Confirming replaces it with what the site exports now, and the list is looked at again.
    into_list(&mut harness, "index.html");
    press(&mut harness, Key::Enter);
    press_until_focused(&mut harness, Key::Tab, Role::Button, "Replace index.html");
    press(&mut harness, Key::Enter);
    harness.run_steps(6);
    let now = live(&dir, "index.html").expect("index.html is on the host");
    assert!(now.contains("<h1>Chairs</h1>"), "{now}");
    assert_eq!(log.borrow().published, ["host_files", "host_put", "host_files"]);
    assert_eq!(status(&harness), "Put index.html: replaced the one there.");
    assert_eq!(live(&dir, "about.html").as_deref(), Some("about us"), "nothing else was touched");
}

#[test]
fn a_put_of_a_file_the_host_lacks_says_it_adds_and_a_picture_goes_from_the_sites_folder() {
    let (dir, host) = host_with_files("add");
    let (mut harness, log) = open(Some(host));
    log.borrow_mut().site_folder.insert("images/hero.png".into(), vec![9, 8, 7]);
    view_files(&mut harness);
    into_list(&mut harness, "index.html");
    // style.css, then the picture.
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::ArrowDown);
    assert_eq!(focused_role(&harness).map(|(_, n)| n.starts_with("images/hero.png")), Some(true));
    press(&mut harness, Key::Enter);
    let text = tree_text(&harness);
    assert!(text.contains("images/hero.png isn't on the host yet, so this adds it. Nothing is replaced."), "{text}");
    press_until_focused(&mut harness, Key::Tab, Role::Button, "Put images/hero.png");
    press(&mut harness, Key::Enter);
    harness.run_steps(6);
    assert_eq!(std::fs::read(dir.join("live/images/hero.png")).ok(), Some(vec![9, 8, 7]));
    assert!(rows(&harness).iter().any(|r| r.starts_with("images/hero.png, 3 bytes, changed")), "{:?}", rows(&harness));
}

#[test]
fn a_file_that_turned_up_on_the_host_after_the_list_is_not_written_over() {
    let (dir, host) = host_with_files("late");
    let (mut harness, log) = open(Some(host));
    view_files(&mut harness);
    // style.css is not on the host as far as the window knows; then someone else puts one there.
    into_list(&mut harness, "index.html");
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::Enter);
    harness.get_by_label("style.css isn't on the host yet, so this adds it. Nothing is replaced.");
    std::fs::write(dir.join("live/style.css"), "theirs").expect("their file");
    press_until_focused(&mut harness, Key::Tab, Role::Button, "Put style.css");
    press(&mut harness, Key::Enter);
    harness.run_steps(6);
    assert_eq!(live(&dir, "style.css").as_deref(), Some("theirs"), "the file that appeared is kept");
    assert!(status(&harness).contains("Couldn't put the file"), "{}", status(&harness));
    assert!(status(&harness).contains("you haven't been asked about replacing it"), "{}", status(&harness));
    assert_eq!(log.borrow().published.iter().filter(|k| **k == "host_put").count(), 1);
}

#[test]
fn a_get_asks_first_and_writes_beside_the_site_over_a_file_only_when_asked() {
    let (dir, host) = host_with_files("get");
    let (mut harness, log) = open(Some(host));
    log.borrow_mut().site_folder.insert("about.html".into(), b"my own about".to_vec());
    view_files(&mut harness);
    host_row(&mut harness, "about.html, 8 bytes, changed");
    // The site's folder has an about.html: the question says it would be replaced.
    press(&mut harness, Key::Enter);
    harness.get_by_role_and_label(Role::AlertDialog, "Get a file from the host");
    let text = tree_text(&harness);
    assert!(text.contains("Replaces about.html in the site's folder, changed 2023-11-14 22:13 UTC, 12 bytes."), "{text}");
    assert_eq!(focused_role(&harness), Some((Role::Button, "Cancel".to_owned())));
    assert!(log.borrow().site_writes.is_empty());
    press(&mut harness, Key::Escape);
    assert!(log.borrow().site_writes.is_empty(), "cancelled: nothing written");
    assert_eq!(log.borrow().published, ["host_files"], "cancelled: nothing even read");

    host_row(&mut harness, "about.html, 8 bytes, changed");
    press(&mut harness, Key::Enter);
    press_until_focused(&mut harness, Key::Tab, Role::Button, "Replace about.html");
    press(&mut harness, Key::Enter);
    harness.run_steps(6);
    assert_eq!(log.borrow().site_writes, [("about.html".to_owned(), 8, true)]);
    assert_eq!(log.borrow().site_folder.get("about.html").map(Vec::as_slice), Some(b"about us".as_slice()));
    assert!(status(&harness).starts_with("Got about.html from the host"), "{}", status(&harness));
    assert_eq!(live(&dir, "about.html").as_deref(), Some("about us"), "the host's file is unchanged");

    // A file the folder lacks is added, with no replacing.
    host_row(&mut harness, "index.html, 8 bytes, changed");
    press(&mut harness, Key::Enter);
    assert!(tree_text(&harness).contains("index.html isn't in the site's folder yet, so this adds it. Nothing is replaced."));
    press_until_focused(&mut harness, Key::Tab, Role::Button, "Get index.html");
    press(&mut harness, Key::Enter);
    harness.run_steps(6);
    assert_eq!(log.borrow().site_writes.last(), Some(&("index.html".to_owned(), 8, false)));
}

/// F6 to the Files heading, then Tab into the host's list (the one whose rows say when they changed), then arrows to the row.
fn host_row(harness: &mut Harness<'_, App>, prefix: &str) {
    for _ in 0..12 {
        if focused_role(harness) == Some((Role::Heading, "Files".to_owned())) {
            break;
        }
        press(harness, Key::F6);
    }
    for _ in 0..12 {
        press(harness, Key::Tab);
        if focused_role(harness).is_some_and(|(role, name)| role == Role::ListBoxOption && name.contains(", changed ")) {
            break;
        }
    }
    for _ in 0..8 {
        if focused_role(harness).is_some_and(|(_, name)| name.starts_with(prefix)) {
            return;
        }
        press(harness, Key::ArrowDown);
    }
    panic!("never reached a host row starting {prefix:?}: {:?}", focused_role(harness));
}

#[test]
fn nothing_deletes_and_the_site_file_is_not_a_get_target() {
    let (dir, host) = host_with_files("nodelete");
    let (mut harness, log) = open(Some(host));
    view_files(&mut harness);
    into_list(&mut harness, "index.html");
    press(&mut harness, Key::Delete);
    assert_eq!(status(&harness), "Nothing is deleted from here.");
    assert_eq!(live(&dir, "index.html").as_deref(), Some("old home"));
    assert_eq!(log.borrow().published, ["host_files"]);
    // A host file named like the site's own file is refused before anything is asked.
    std::fs::write(dir.join("live/chairs.webcraft"), "x").expect("file");
    harness.get_by_role_and_label(Role::Button, "Refresh files").click();
    harness.run_steps(6);
    host_row(&mut harness, "chairs.webcraft");
    press(&mut harness, Key::Enter);
    assert!(harness.query_by_role_and_label(Role::AlertDialog, "Get a file from the host").is_none());
    assert!(status(&harness).contains("That is the site's own file"), "{}", status(&harness));
}

#[test]
fn hosts_that_hold_no_files_and_no_host_say_so_and_ask_nothing() {
    let (mut harness, log) = open(None);
    view_files(&mut harness);
    harness.get_by_label("No host is connected. Connect one in Publish to see its files.");
    assert!(!enabled(&harness, "Put on the host") && !enabled(&harness, "Get from the host"));
    assert!(log.borrow().published.is_empty());

    for host in [
        HostRef::N3xu5 {
            id: "n".into(),
            issuer: "https://sso.n3xu5.art".into(),
            api: "https://n3xu5.art".into(),
            site: 1,
            name: "Chairs".into(),
            public: None,
        },
        HostRef::Cloudflare { id: "c".into(), account: "a".repeat(32), worker: "chairs".into(), public: None },
    ] {
        let (mut harness, log) = open(Some(host));
        view_files(&mut harness);
        let text = tree_text(&harness);
        assert!(text.contains("so there are no files to list or move here."), "{text}");
        assert!(!enabled(&harness, "Put on the host") && !enabled(&harness, "Get from the host"));
        assert!(log.borrow().published.is_empty(), "no request was made: {:?}", log.borrow().published);
    }
}

#[test]
fn the_window_does_not_wait_for_the_host_and_no_secret_is_shown() {
    let dir = scratch("busy");
    webcraft_publish::folder::Folder::claim(&dir, "chairs").expect("claim");
    let host = HostRef::Folder { id: "chairs".into(), path: dir.display().to_string(), gate: true, live_at_top: true, public: None };
    let (mut harness, log) = open(Some(host.clone()));
    let secret = "blue-door-4711";
    secrets::put(&log.borrow().keychain, &host, secrets::GATE, &Secret::new(secret)).expect("kept");
    // A slow host: the request waits, the window keeps drawing and says what it waits on, and Put and Get are not offered.
    log.borrow_mut().hold_publish = true;
    view_files(&mut harness);
    assert_eq!(log.borrow().published, ["host_files"]);
    assert!(!enabled(&harness, "Refresh files") && !enabled(&harness, "Put on the host") && !enabled(&harness, "Get from the host"));
    assert!(tree_text(&harness).contains("Listing the host's files…"));
    harness.run_steps(3);
    log.borrow_mut().hold_publish = false;
    log.borrow_mut().release_publish();
    harness.run_steps(6);
    assert!(enabled(&harness, "Refresh files"));
    // The live site is at the top: WebCraft's own folder is never listed or written.
    assert!(!rows(&harness).iter().any(|r| r.contains("_webcraft")), "{:?}", rows(&harness));
    into_list(&mut harness, "index.html");
    press(&mut harness, Key::Enter);
    let text = tree_text(&harness);
    assert!(!text.contains(secret) && !status(&harness).contains(secret), "no secret is shown");
    assert!(!log.borrow().told.iter().any(|t| t.contains(secret)));
    // At the top there is nothing about the next draft replacing a file put by hand.
    assert!(!text.contains("Making a draft live replaces everything"));
    press(&mut harness, Key::Escape);
}
