//! The Publish area's Status tab (WC-22b) by keyboard: nothing live, a good site, a broken link, a page that fails, and the
//! Check now button off while a check runs. The live site is a small server on this machine (the one `webcraft-check`'s own
//! tests use); nothing here reaches another computer.

mod common;

#[path = "../../check/tests/common/mod.rs"]
mod server;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use common::{Log, editor, focused_role, press};
use egui::Key;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use server::{Resp, Server};
use webcraft_edit::Document;
use webcraft_model::{Element, HostRef, Page, Site, Tag, Theme};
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
    let dir = std::env::temp_dir().join(format!("webcraft-ui-status-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("mkdir");
    dir
}

/// A folder host, and the Publish area showing. `address` is the host's public address.
fn open(dir: &Path, address: Option<&str>) -> (Harness<'static, App>, Rc<RefCell<Log>>) {
    webcraft_publish::folder::Folder::claim(dir, "chairs").expect("claim the folder");
    let host =
        HostRef::Folder { id: "chairs".into(), path: dir.display().to_string(), gate: false, live_at_top: false, public: address.map(str::to_owned) };
    let (mut harness, log) = editor();
    harness.state_mut().open_document(Document::new(site(Some(host))), None);
    harness.run();
    let ctx = harness.ctx.clone();
    harness.state_mut().run_command(&ctx, &CommandRef::new("view.publish"));
    harness.run();
    (harness, log)
}

fn status_line(harness: &Harness<'_, App>) -> String {
    harness.state().status().to_owned()
}

/// Every label in the tree.
fn labels(harness: &Harness<'_, App>) -> Vec<String> {
    harness.root().children_recursive().filter_map(|n| n.accesskit_node().label().or_else(|| n.accesskit_node().value())).collect()
}

fn has_label(harness: &Harness<'_, App>, text: &str) -> bool {
    labels(harness).iter().any(|l| l == text)
}

fn label_starting(harness: &Harness<'_, App>, prefix: &str) -> String {
    labels(harness).into_iter().find(|l| l.starts_with(prefix)).unwrap_or_else(|| panic!("no label starts with {prefix:?}: {:?}", labels(harness)))
}

fn rows(harness: &Harness<'_, App>) -> Vec<String> {
    harness
        .root()
        .children_recursive()
        .filter(|n| n.accesskit_node().role() == Role::ListBoxOption)
        .filter_map(|n| n.accesskit_node().label())
        .collect()
}

/// Moves the keyboard to the control with this role and name by Tab, starting from the Publish heading (F6).
fn tab_to(harness: &mut Harness<'_, App>, role: Role, name: &str) {
    for _ in 0..12 {
        if focused_role(harness).is_some_and(|(r, n)| r == Role::Heading && n == "Publish") {
            break;
        }
        press(harness, Key::F6);
    }
    for _ in 0..20 {
        if focused_role(harness) == Some((role, name.to_owned())) {
            return;
        }
        press(harness, Key::Tab);
    }
    panic!("never reached {name:?}: {:?}", focused_role(harness));
}

fn open_status_tab(harness: &mut Harness<'_, App>) {
    tab_to(harness, Role::Tab, "Status");
    press(harness, Key::Enter);
    harness.run_steps(2);
}

fn check_now(harness: &mut Harness<'_, App>) {
    tab_to(harness, Role::Button, "Check now");
    press(harness, Key::Enter);
    harness.run_steps(6);
}

/// Makes a draft and makes it live, all by keyboard through the confirmation.
fn go_live(harness: &mut Harness<'_, App>) {
    harness.get_by_role_and_label(Role::Button, "Make a draft").click();
    harness.run_steps(4);
    for _ in 0..12 {
        press(harness, Key::F6);
        if focused_role(harness).is_some_and(|(r, n)| r == Role::Heading && n == "Publish") {
            break;
        }
    }
    for _ in 0..12 {
        press(harness, Key::Tab);
        if focused_role(harness).is_some_and(|(r, _)| r == Role::ListBoxOption) {
            break;
        }
    }
    press(harness, Key::Enter);
    press(harness, Key::Tab);
    press(harness, Key::Enter);
    harness.run_steps(4);
}

fn doc(title: &str, main: &str) -> String {
    format!("<!doctype html><html lang=en><head><title>{title}</title></head><body><main>{main}</main></body></html>")
}

fn sitemap(base: &str, paths: &[&str]) -> String {
    let urls: String = paths.iter().map(|p| format!("<url><loc>{base}{p}</loc></url>")).collect();
    format!("<?xml version=\"1.0\"?><urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">{urls}</urlset>")
}

#[test]
fn with_nothing_live_the_tab_says_so_and_offers_no_check() {
    let dir = scratch("nothing");
    let (mut harness, log) = open(&dir, None);
    // The tabs are a tab list, and Publish is chosen.
    harness.get_by_role_and_label(Role::TabList, "Publish views");
    assert!(harness.get_by_role_and_label(Role::Tab, "Publish").accesskit_node().is_selected() == Some(true));
    open_status_tab(&mut harness);
    assert!(harness.get_by_role_and_label(Role::Tab, "Status").accesskit_node().is_selected() == Some(true));
    assert!(label_starting(&harness, "Nothing is live yet").contains("public address"));
    assert!(harness.query_by_role_and_label(Role::Button, "Check now").is_none());
    assert!(label_starting(&harness, "Which version is live isn't known yet").contains("Refresh versions"));
    assert!(!log.borrow().published.contains(&"check"));
    // Left goes back to the Publish tab, with the keyboard on it.
    press(&mut harness, Key::ArrowLeft);
    assert_eq!(focused_role(&harness), Some((Role::Tab, "Publish".to_owned())));
    assert!(harness.query_by_role_and_label(Role::Button, "Make a draft").is_some());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_good_site_is_up_and_says_which_version_is_live() {
    let server = Server::start(|base, _m, path| match path {
        "/sitemap.xml" => Resp::xml(&sitemap(base, &["/", "/about"])),
        "/" => Resp::html(&doc("Home", "<a href=\"/about\">About</a>")),
        "/about" => Resp::html(&doc("About", "<a href=\"/\">Home</a>")),
        _ => Resp::status(404),
    });
    let dir = scratch("good");
    let (mut harness, log) = open(&dir, Some(&server.base));
    go_live(&mut harness);
    open_status_tab(&mut harness);
    label_starting(&harness, "Live address: http://127.0.0.1:");
    assert!(label_starting(&harness, "Not checked yet").contains("Check now"));
    check_now(&mut harness);
    assert_eq!(log.borrow().published.iter().filter(|k| **k == "check").count(), 1);
    let summary = "Your site is up. 2 pages, all loaded. No broken links or images.";
    assert_eq!(status_line(&harness), summary, "the status line, a live region, says how the site is");
    assert!(has_label(&harness, summary), "and it is the first line of the tab");
    assert!(label_starting(&harness, "Checked ").ends_with(" UTC."), "{}", label_starting(&harness, "Checked "));
    label_starting(&harness, "Certificate: there is none");
    let version = label_starting(&harness, "Version 1 is live, made ");
    assert!(version.ends_with('.'), "{version}");
    let pages: Vec<String> = rows(&harness).into_iter().filter(|r| r.starts_with('/')).collect();
    assert_eq!(pages.len(), 2, "{pages:?}");
    assert!(pages[0].starts_with("/: loaded, ") && pages[0].ends_with(" ms"), "{pages:?}");
    assert!(pages[1].starts_with("/about: loaded, "), "{pages:?}");
    assert!(has_label(&harness, "No problems found."));
    // The keyboard is back on Check now, and the rows are lists by keyboard.
    assert_eq!(focused_role(&harness), Some((Role::Button, "Check now".to_owned())));
    press(&mut harness, Key::Tab);
    assert_eq!(focused_role(&harness).map(|(r, _)| r), Some(Role::ListBoxOption));
    press(&mut harness, Key::ArrowDown);
    assert!(focused_role(&harness).is_some_and(|(_, n)| n.starts_with("/about: loaded")), "{:?}", focused_role(&harness));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_broken_link_is_a_problem_row_the_keyboard_reaches() {
    let server = Server::start(|base, _m, path| match path {
        "/sitemap.xml" => Resp::xml(&sitemap(base, &["/", "/about", "/blank"])),
        "/" => Resp::html(&doc("Home", "<a href=\"/gone\">Gone</a> <a href=\"/about\">About</a>")),
        "/about" => Resp::html(&doc("About", "")),
        "/blank" => Resp::html("<!doctype html><html lang=en><head></head><body><p>x</p></body></html>"),
        _ => Resp::status(404),
    });
    let dir = scratch("broken");
    let (mut harness, _log) = open(&dir, Some(&server.base));
    open_status_tab(&mut harness);
    check_now(&mut harness);
    assert_eq!(status_line(&harness), "Your site is up. 3 pages, all loaded. 1 broken link. 1 page lacks a main area or a title.");
    let all = rows(&harness);
    let problems: Vec<&String> = all.iter().filter(|r| r.contains("broken link") || r.contains("no main") || r.contains("no title")).collect();
    assert_eq!(problems.len(), 3, "{all:?}");
    assert!(problems.iter().any(|r| r.starts_with("/: broken link /gone (404)")), "{problems:?}");
    assert!(problems.iter().any(|r| r.starts_with("/blank: no main area")), "{problems:?}");
    assert!(problems.iter().any(|r| r.starts_with("/blank: no title")), "{problems:?}");
    // Tab into the problems list, and arrow through its rows.
    for _ in 0..8 {
        press(&mut harness, Key::Tab);
        if focused_role(&harness).is_some_and(|(r, n)| r == Role::ListBoxOption && n.contains("broken link")) {
            break;
        }
        if focused_role(&harness).is_some_and(|(r, n)| r == Role::ListBoxOption && n.contains("no main")) {
            break;
        }
    }
    assert!(focused_role(&harness).is_some_and(|(r, n)| r == Role::ListBoxOption && n.starts_with("/")), "{:?}", focused_role(&harness));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_page_that_fails_is_counted_and_listed() {
    let server = Server::start(|base, _m, path| match path {
        "/sitemap.xml" => Resp::xml(&sitemap(base, &["/", "/a", "/b", "/c"])),
        "/" | "/a" => Resp::html(&doc("Page", "")),
        "/robots.txt" => Resp::status(404),
        _ => Resp::status(500),
    });
    let dir = scratch("fails");
    let (mut harness, _log) = open(&dir, Some(&server.base));
    open_status_tab(&mut harness);
    check_now(&mut harness);
    assert!(status_line(&harness).starts_with("2 pages didn't load. 2 of 4 loaded."), "{}", status_line(&harness));
    let all = rows(&harness);
    assert!(all.iter().any(|r| r.starts_with("/b: didn't load (500)")), "{all:?}");
    assert!(all.iter().any(|r| r.starts_with("/c: the page didn't load")), "{all:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn check_now_is_off_while_a_check_runs_and_the_window_goes_on() {
    let server = Server::start(|base, _m, path| match path {
        "/sitemap.xml" => Resp::xml(&sitemap(base, &["/"])),
        "/" => Resp::html(&doc("Home", "")),
        _ => Resp::status(404),
    });
    let dir = scratch("busy");
    let (mut harness, log) = open(&dir, Some(&server.base));
    open_status_tab(&mut harness);
    log.borrow_mut().hold_publish = true;
    check_now(&mut harness);
    assert_eq!(status_line(&harness), "Checking the site…");
    assert!(harness.get_by_role_and_label(Role::Button, "Check now").accesskit_node().is_disabled());
    assert!(has_label(&harness, "Checking the site…"));
    // The window still answers: the tab list works while the check waits.
    tab_to(&mut harness, Role::Tab, "Publish");
    press(&mut harness, Key::Enter);
    assert!(harness.query_by_role_and_label(Role::Button, "Make a draft").is_some());
    assert_eq!(log.borrow().published.iter().filter(|k| **k == "check").count(), 1);
    log.borrow_mut().hold_publish = false;
    log.borrow_mut().release_publish();
    harness.run_steps(6);
    assert!(status_line(&harness).starts_with("Your site is up. 1 page, all loaded."), "{}", status_line(&harness));
    open_status_tab(&mut harness);
    assert!(!harness.get_by_role_and_label(Role::Button, "Check now").accesskit_node().is_disabled());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_status_tab_checks_the_address_typed_in_the_host_details() {
    let server = Server::start(|base, _m, path| match path {
        "/sitemap.xml" => Resp::xml(&sitemap(base, &["/"])),
        "/" => Resp::html(&doc("Home", "<p>hi</p>")),
        _ => Resp::status(404),
    });
    let dir = scratch("typed");
    let (mut harness, log) = open(&dir, None);
    // No address yet: the Status tab says where to type one, and offers no check.
    open_status_tab(&mut harness);
    assert!(label_starting(&harness, "Nothing is live yet").contains("host details"));
    assert!(harness.query_by_role_and_label(Role::Button, "Check now").is_none());
    // Back on the Publish tab, the host details take the address by keyboard.
    press(&mut harness, Key::ArrowLeft);
    harness.get_by_role_and_label(Role::Button, "Host details…").click();
    harness.run_steps(3);
    assert_eq!(focused_role(&harness), Some((Role::TextInput, "Public address (optional)".to_owned())));
    harness.event(egui::Event::Text(server.base.clone()));
    harness.run();
    press(&mut harness, Key::Enter);
    harness.run_steps(2);
    assert!(status_line(&harness).starts_with("Saved the public address."), "{}", status_line(&harness));
    open_status_tab(&mut harness);
    label_starting(&harness, "Live address: http://127.0.0.1:");
    check_now(&mut harness);
    assert_eq!(log.borrow().published.iter().filter(|k| **k == "check").count(), 1);
    assert!(status_line(&harness).starts_with("Your site is up. 1 page, all loaded."), "{}", status_line(&harness));
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------------------------
// A served site's own status (issue 69): a fixed answer from a server on this machine.

const STATUS_V1: &str = r#"{
    "version": 1, "webcraft": "0.1.0", "started": "2026-12-14T00:00:00Z", "uptime_s": 60,
    "site": {"pages": 1, "problems": {}},
    "flows": {"contact": {"runs": 12, "failures": 1, "refused": 2, "last_failure": "the time limit"},
              "signup": {"runs": 3, "failures": 0, "refused": 0, "last_failure": null}},
    "pages": {},
    "storage": {"db_bytes": 4096, "rows": {"messages": 40, "people": 1}, "mail": {"waiting": 3, "limit": 1000}},
    "schedules": {},
    "services": {"site": {"outbox": {"waiting": 2, "oldest_age_s": 5, "dead": 0}, "inbox": {"count": 1}}},
    "rate": {"limited": 4},
    "canary": {}, "sealing": {}
}"#;

fn json(body: &'static str) -> Resp {
    Resp { status: 200, headers: vec![("Content-Type".into(), "application/json".into())], body: body.as_bytes().to_vec() }
}

/// Types the status address and chooses Read status, by keyboard.
fn read_status(harness: &mut Harness<'_, App>, address: &str) {
    tab_to(harness, Role::TextInput, "Status address:");
    harness.get_by_role_and_label(Role::TextInput, "Status address:").type_text(address);
    harness.run();
    press(harness, Key::Tab);
    assert_eq!(focused_role(harness), Some((Role::Button, "Read status".to_owned())));
    press(harness, Key::Enter);
    harness.run_steps(6);
}

#[test]
fn a_served_sites_status_shows_its_counts_in_words() {
    let server = Server::start(|_base, _m, path| match path {
        "/.well-known/webcraft-status" => json(STATUS_V1),
        _ => Resp::status(404),
    });
    let dir = scratch("served");
    // Nothing is live on the host, and the server's status is still there to read.
    let (mut harness, log) = open(&dir, None);
    open_status_tab(&mut harness);
    assert!(harness.get_by_role_and_label(Role::Button, "Read status").accesskit_node().is_disabled(), "off until an address is typed");
    read_status(&mut harness, &server.base);
    assert_eq!(log.borrow().published.iter().filter(|k| **k == "status").count(), 1);
    assert_eq!(server.paths(), vec!["/.well-known/webcraft-status".to_owned()], "one request, to the status path");
    let summary = "The server answered. 1 flow failure since it started.";
    assert_eq!(status_line(&harness), summary, "the status line, a live region, says it");
    assert!(has_label(&harness, summary));
    assert!(labels(&harness).iter().any(|l| l.starts_with("Read ") && l.ends_with(" UTC.")), "says when it was read");
    let served: Vec<String> = harness
        .get_by_role_and_label(Role::ListBox, "Server status")
        .children_recursive()
        .filter(|n| n.accesskit_node().role() == Role::ListBoxOption)
        .filter_map(|n| n.accesskit_node().label())
        .collect();
    assert_eq!(
        served,
        vec![
            "Flow contact: 12 runs, 1 failure, 2 refused. Last failure: the time limit.",
            "Flow signup: 3 runs, no failures, 0 refused.",
            "Collection messages: 40 rows",
            "Collection people: 1 row",
            "Mail for you: 3 waiting, of at most 1000",
            "Outbox of site: 2 waiting, of at most 10000",
            "Posts refused by the rate limit: 4",
        ],
        "a failure is said in words, never by colour alone"
    );
    // The rows are a list the keyboard reaches and moves through.
    press(&mut harness, Key::Tab);
    assert_eq!(focused_role(&harness).map(|(r, _)| r), Some(Role::ListBoxOption));
    press(&mut harness, Key::ArrowDown);
    assert_eq!(focused_role(&harness).map(|(_, n)| n), Some("Flow signup: 3 runs, no failures, 0 refused.".to_owned()));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_status_of_another_version_is_said_not_guessed() {
    let server = Server::start(|_base, _m, path| match path {
        "/.well-known/webcraft-status" => json(r#"{"version": 2, "flows": {"contact": {"runs": 1}}}"#),
        "/broken" => json(r#"{"version": 1, "error": "the database is locked"}"#),
        _ => Resp::status(404),
    });
    let dir = scratch("served-other");
    let (mut harness, _log) = open(&dir, None);
    open_status_tab(&mut harness);
    read_status(&mut harness, &server.base);
    assert_eq!(status_line(&harness), "WebCraft can't read this status answer: it is version 2, and only version 1 is read.");
    assert!(!rows(&harness).iter().any(|r| r.starts_with("Flow")), "nothing is shown from an answer that isn't read");
    // A server that answers but couldn't read its database says so.
    harness.get_by_role_and_label(Role::TextInput, "Status address:").focus();
    harness.run();
    harness.key_press_modifiers(egui::Modifiers::COMMAND, Key::A);
    let address = format!("{}/broken", server.base);
    harness.get_by_role_and_label(Role::TextInput, "Status address:").type_text(&address);
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Read status").click();
    harness.run_steps(6);
    assert_eq!(status_line(&harness), "The server answered, but couldn't read its database: the database is locked.");
    let _ = std::fs::remove_dir_all(&dir);
}
