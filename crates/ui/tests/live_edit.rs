//! Editing text in the person's own browser, the editor's half (WC-20b, `docs/design.md` §33): a change that comes over a real socket
//! is judged against the document and applied as an ordinary `SetText`, one undo step, grouped as typing is; a stale one changes nothing.

mod common;

use std::cell::RefCell;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::rc::Rc;
use std::time::{Duration, Instant};

use common::{Fake, Log};
use webcraft_edit::{Command, Document};
use webcraft_model::{Element, Site, Tag};
use webcraft_ui::{App, blank_site};

/// A site of two pages, `index` and `about`, each a `main` holding a heading and a paragraph with words of their own.
fn site() -> Site {
    let mut site = blank_site();
    let words = |tag: Tag, text: &str| {
        let mut el = Element::new(tag, "");
        el.text = Some(text.to_owned());
        el
    };
    site.pages[0].body[0].children = vec![words(Tag::Heading(1), "Welcome"), words(Tag::P, "First words.")];
    let mut about = site.pages[0].clone();
    about.slug = "about".into();
    about.title = "About".into();
    about.body[0].children = vec![words(Tag::Heading(1), "About us"), words(Tag::P, "Who we are.")];
    site.pages.push(about);
    site
}

fn app() -> App {
    let mut app = App::new(Box::new(Fake(Rc::new(RefCell::new(Log::default())))));
    app.open_document(Document::new(site()), None);
    app
}

fn words(app: &App, page: usize, path: &[usize]) -> Option<String> {
    let mut el = &app.document().site().pages[page].body[path[0]];
    for &i in &path[1..] {
        el = &el.children[i];
    }
    el.text.clone()
}

/// `address` split into the port and the part after the host.
fn port_and_base(address: &str) -> (u16, String) {
    let rest = address.strip_prefix("http://127.0.0.1:").expect("loopback");
    let (port, path) = rest.split_once('/').expect("a path");
    let base = path.rsplit_once('/').expect("a folder").0;
    (port.parse().expect("a port"), format!("/{base}/"))
}

fn send(port: u16, request: String) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connects");
    stream.set_read_timeout(Some(Duration::from_secs(10))).expect("timeout");
    stream.write_all(request.as_bytes()).expect("writes");
    let mut answer = String::new();
    let _ = stream.read_to_string(&mut answer);
    answer
}

fn get(address: &str, file: &str) -> String {
    let (port, base) = port_and_base(address);
    send(port, format!("GET {base}{file} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"))
}

/// Posts a change as the browser's layer does, from another thread, while the editor takes its frames.
fn post(app: &mut App, address: &str, page: &str, path: &str, version: u64, text: &str) -> String {
    let (port, base) = port_and_base(address);
    let json = serde_json::json!({ "page": page, "path": path, "version": version, "text": text }).to_string();
    let request = format!(
        "POST {base}_wce/text HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: http://127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{json}",
        json.len()
    );
    let browser = std::thread::spawn(move || send(port, request));
    let until = Instant::now() + Duration::from_secs(10);
    while !browser.is_finished() && Instant::now() < until {
        app.live_edit_step();
        std::thread::sleep(Duration::from_millis(5));
    }
    browser.join().expect("browser")
}

fn status(answer: &str) -> u16 {
    answer.split(' ').nth(1).and_then(|s| s.parse().ok()).unwrap_or(0)
}

fn version(address: &str) -> u64 {
    let answer = get(address, "_wce/version");
    let body = answer.split_once("\r\n\r\n").expect("a body").1;
    serde_json::from_str::<serde_json::Value>(body).expect("json")["version"].as_u64().expect("a number")
}

#[test]
fn it_serves_the_edit_build_of_the_open_page_at_the_documents_version() {
    let mut app = app();
    let address = app.start_live_edit(&egui::Context::default()).expect("starts");
    assert!(address.ends_with("/index.html"), "{address}");
    assert_eq!(app.live_edit_address().as_deref(), Some(address.as_str()));
    let page = get(&address, "index.html");
    assert_eq!(status(&page), 200);
    assert!(page.contains(r#"data-wce-path="0/1" tabindex="0">First words."#), "{page}");
    assert!(page.contains("edit/edit.js"));
    assert_eq!(version(&address), app.document().revision());
}

#[test]
fn a_change_from_the_browser_is_one_undo_step_grouped_as_typing_is() {
    let mut app = app();
    let address = app.start_live_edit(&egui::Context::default()).expect("starts");
    let at = app.document().revision();
    let answer = post(&mut app, &address, "index", "0/1", at, "Better words.");
    assert_eq!(status(&answer), 200, "{answer}");
    assert_eq!(words(&app, 0, &[0, 1]).as_deref(), Some("Better words."));
    assert!(app.document().is_dirty());
    let now = app.document().revision();
    assert!(answer.ends_with(&format!(r#"{{"version":{now}}}"#)), "the answer names the new version: {answer}");
    assert_eq!(version(&address), now, "the build it names is the one served");
    assert!(get(&address, "index.html").contains(">Better words."));

    // The next change of the same element joins it, as the next key typed in a field does.
    let answer = post(&mut app, &address, "index", "0/1", now, "Best words.");
    assert_eq!(status(&answer), 200, "{answer}");
    assert!(app.document_mut().undo());
    assert_eq!(words(&app, 0, &[0, 1]).as_deref(), Some("First words."), "one undo takes both back");

    // Emptied, the element has no words of its own, as an emptied field leaves it.
    let now = app.document().revision();
    app.live_edit_step();
    let answer = post(&mut app, &address, "index", "0/0", now, "");
    assert_eq!(status(&answer), 200, "{answer}");
    assert_eq!(words(&app, 0, &[0, 0]), None);
}

#[test]
fn a_stale_version_or_a_missing_element_changes_nothing() {
    let mut app = app();
    let address = app.start_live_edit(&egui::Context::default()).expect("starts");
    let at = app.document().revision();
    app.document_mut().apply(Command::SetText { path: vec![0, 0], text: Some("Changed in WebCraft".into()), group: None }).expect("applies");
    let answer = post(&mut app, &address, "index", "0/1", at, "From the browser");
    assert_eq!(status(&answer), 409, "{answer}");
    assert_eq!(words(&app, 0, &[0, 1]).as_deref(), Some("First words."));
    let now = app.document().revision();
    for (page, path) in [("index", "0/9"), ("gone", "0/1"), ("index", "5")] {
        let answer = post(&mut app, &address, page, path, now, "x");
        assert_eq!(status(&answer), 409, "{page} {path}: {answer}");
    }
    let answer = post(&mut app, &address, "index", "0", now, "x");
    assert_eq!(status(&answer), 422, "an element that holds others keeps its words: {answer}");
    assert_eq!(app.document().revision(), now, "nothing changed");
}

#[test]
fn a_change_on_another_page_keeps_the_page_and_the_selection_open_in_the_editor() {
    let mut app = app();
    app.document_mut().select(Some(vec![0, 0])).expect("selects");
    let address = app.start_live_edit(&egui::Context::default()).expect("starts");
    let at = app.document().revision();
    let answer = post(&mut app, &address, "about", "0/1", at, "Who we are now.");
    assert_eq!(status(&answer), 200, "{answer}");
    assert_eq!(words(&app, 1, &[0, 1]).as_deref(), Some("Who we are now."));
    assert_eq!(app.document().page(), 0);
    assert_eq!(app.document().selection(), Some(&vec![0, 0]));
}

#[test]
fn the_browser_follows_changes_made_in_the_editor() {
    let mut app = app();
    let address = app.start_live_edit(&egui::Context::default()).expect("starts");
    app.document_mut().apply(Command::SetText { path: vec![0, 0], text: Some("Hello".into()), group: None }).expect("applies");
    let until = Instant::now() + Duration::from_secs(5);
    while version(&address) != app.document().revision() && Instant::now() < until {
        if let Some(wait) = app.live_edit_step() {
            std::thread::sleep(wait);
        }
    }
    assert_eq!(version(&address), app.document().revision());
    assert!(get(&address, "index.html").contains(">Hello<"));
}

#[test]
fn it_stops_when_asked_and_when_another_site_is_opened() {
    let mut app = app();
    let address = app.start_live_edit(&egui::Context::default()).expect("starts");
    let (port, _) = port_and_base(&address);
    app.stop_live_edit();
    assert!(app.live_edit_address().is_none());
    assert!(TcpStream::connect(("127.0.0.1", port)).is_err());
    let address = app.start_live_edit(&egui::Context::default()).expect("starts again");
    let (port, _) = port_and_base(&address);
    app.open_document(Document::new(site()), None);
    assert!(app.live_edit_address().is_none());
    assert!(TcpStream::connect(("127.0.0.1", port)).is_err());
}

// ---- View > Edit in browser (WC-20c) ------------------------------------------------------------------------------------------

/// The View menu's Edit in browser item, and whether it is checked.
fn menu_item(app: &App) -> Option<bool> {
    let bar = app.menu_bar(webcraft_ui::Platform::Linux);
    let view = bar.menus.iter().find(|m| m.title == "View")?;
    view.children.iter().find_map(|n| match n {
        craft_menu::Node::Item(i) if i.label == "Edit in browser" => Some(i.kind.checked().unwrap_or(false)),
        _ => None,
    })
}

fn choose(app: &mut App, ctx: &egui::Context) {
    app.run_command(ctx, &craft_menu::CommandRef::new("view.edit_in_browser"));
}

#[test]
fn edit_in_browser_opens_the_open_page_says_where_and_stops_when_chosen_again() {
    let log = Rc::new(RefCell::new(Log::default()));
    let mut app = App::new(Box::new(Fake(log.clone())));
    app.open_document(Document::new(site()), None);
    let ctx = egui::Context::default();
    assert_eq!(menu_item(&app), Some(false), "the item is in the View menu, off");

    choose(&mut app, &ctx);
    assert_eq!(menu_item(&app), Some(true));
    assert!(app.live_editing());
    let opened = log.borrow().opened.clone();
    let address = app.live_edit_address().expect("an address");
    assert_eq!(opened, std::slice::from_ref(&address), "the open page was opened in the browser, once");
    assert!(address.ends_with("/index.html"));
    assert_eq!(status(&get(&address, "index.html")), 200, "and it is served");
    let (port, base) = port_and_base(&address);
    let said = app.status().to_owned();
    assert!(said.contains(&format!("127.0.0.1:{port}")), "the status line says where: {said}");
    let token = base.trim_matches('/').trim_start_matches("e/");
    assert!(!said.contains(token), "and never the token: {said}");

    choose(&mut app, &ctx);
    assert_eq!(menu_item(&app), Some(false));
    assert!(!app.live_editing());
    assert!(app.status().contains("Stopped"), "{}", app.status());
    assert!(TcpStream::connect(("127.0.0.1", port)).is_err(), "the server stopped");
    assert_eq!(log.borrow().opened.len(), 1, "stopping opens nothing");
}
