//! File → Open Site Folder…: a folder of HTML files and a stylesheet opens as a new, unsaved site,
//! and what wasn't kept is listed in Problems.

mod common;
#[path = "../../import/tests/common/same.rs"]
mod same;

use std::path::PathBuf;

use common::slice::slice_site;
use common::{Log, editor, press};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use webcraft_edit::Command;
use webcraft_ui::{Answer, App, Choice, SiteFiles};

const FOLDER: &str = "/sites/golden";

/// The golden export folder's files, as the desktop would read them.
fn golden() -> SiteFiles {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../export/tests/golden");
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap_or_default();
    SiteFiles {
        pages: vec![("about.html".to_owned(), read("about.html")), ("index.html".to_owned(), read("index.html"))],
        css: read("style.css"),
        skipped: Vec::new(),
    }
}

/// Two pages; `about` has an `em`, which the model doesn't hold.
fn hand_written() -> SiteFiles {
    let page = |title: &str, body: &str| {
        format!("<!doctype html><html lang=\"en\"><head><title>{title}</title></head><body><main><h1>{title}</h1>{body}</main></body></html>")
    };
    SiteFiles {
        pages: vec![
            ("index.html".to_owned(), page("Home", "<p>Hello</p>")),
            ("about.html".to_owned(), page("About", "<p class=intro><em>big</em></p>")),
        ],
        css: String::new(),
        skipped: vec!["no style.css".to_owned()],
    }
}

fn open_folder(harness: &mut Harness<'_, App>, log: &std::rc::Rc<std::cell::RefCell<Log>>, files: Result<SiteFiles, String>) {
    log.borrow_mut().folders.insert(PathBuf::from(FOLDER), files);
    log.borrow_mut().answer("open_folder", Answer::Path(PathBuf::from(FOLDER)));
    // The File menu from the keyboard: Open Site Folder… follows Open… and Open Recent.
    press(harness, Key::F10);
    press(harness, Key::ArrowDown);
    press(harness, Key::ArrowDown);
    press(harness, Key::ArrowDown);
    press(harness, Key::ArrowDown);
    harness.get_by_role_and_label(Role::MenuItem, "Open Site Folder…");
    press(harness, Key::Enter);
    harness.run_steps(4);
}

#[test]
fn the_golden_export_folder_opens_as_the_test_site_unsaved_with_everything_kept() {
    let (mut harness, log) = editor();
    open_folder(&mut harness, &log, Ok(golden()));
    assert_eq!(log.borrow().asks, ["open_folder"]);
    let site = harness.state().document().site();
    assert_eq!(site.pages.iter().map(|p| p.slug.as_str()).collect::<Vec<_>>(), ["index", "about"]);
    assert_eq!(same::normalised(site), same::normalised(&slice_site()), "the same site but for the names export doesn't write");
    assert_eq!(harness.state().document().page(), 0, "on its first page");
    assert_eq!(harness.state().path(), None, "a new document with no file");
    assert!(harness.state().recent().is_empty());
    assert_eq!(harness.state().status(), "Opened 2 pages from \"golden\"; everything was kept.");
    assert!(harness.query_by_role_and_label(Role::List, "Not kept when opening").is_none(), "nothing to list");
    harness.get_by_role_and_label(Role::ListBoxOption, "About (about)");
}

#[test]
fn a_page_with_an_em_is_listed_and_enter_on_the_row_opens_its_page() {
    let (mut harness, log) = editor();
    open_folder(&mut harness, &log, Ok(hand_written()));
    assert_eq!(harness.state().status(), "Opened 2 pages from \"golden\"; 2 things weren't kept (see Problems).");
    harness.get_by_role_and_label(Role::List, "Not kept when opening");
    harness.get_by_role_and_label(
        Role::ListItem,
        "about.html: the HTML code \"<em>big</em>\" — kept as code: WebCraft can't draw it, so it is kept as written. The check reports it, and a site that holds this code rates X until the code is replaced",
    );
    harness.get_by_role_and_label(Role::ListItem, "no style.css");
    assert_eq!(harness.state().document().page(), 0);

    // F6 to the Problems area, Tab into the first list, Enter on its first row.
    for _ in 0..6 {
        press(&mut harness, Key::F6);
    }
    press(&mut harness, Key::Tab);
    press(&mut harness, Key::Enter);
    assert_eq!(harness.state().document().page(), 1, "the page the row names is open");
    assert_eq!(harness.state().document().selection(), None, "no element is selected");
    assert_eq!(harness.state().status(), "Opened page: About");
    assert!(!harness.state().is_edited(), "listing is not an edit");
}

#[test]
fn unsaved_changes_are_asked_about_first() {
    let (mut harness, log) = editor();
    harness.state_mut().document_mut().apply(Command::SetName { path: vec![0], name: "Content".into(), group: None }).unwrap();
    harness.run();
    log.borrow_mut().folders.insert(PathBuf::from(FOLDER), Ok(golden()));
    log.borrow_mut().answer("confirm_discard", Answer::Choice(Choice::Cancel));
    log.borrow_mut().answer("open_folder", Answer::Path(PathBuf::from(FOLDER)));
    let before = harness.state().document().site().clone();

    press(&mut harness, Key::F10);
    for _ in 0..4 {
        press(&mut harness, Key::ArrowDown);
    }
    press(&mut harness, Key::Enter);
    harness.run_steps(4);
    assert_eq!(log.borrow().asks, ["confirm_discard"], "the folder is not asked for after Cancel");
    assert_eq!(harness.state().document().site(), &before);
    assert!(harness.state().is_edited());

    log.borrow_mut().answer("confirm_discard", Answer::Choice(Choice::DontSave));
    press(&mut harness, Key::F10);
    for _ in 0..4 {
        press(&mut harness, Key::ArrowDown);
    }
    press(&mut harness, Key::Enter);
    harness.run_steps(6);
    assert_eq!(log.borrow().asks, ["confirm_discard", "confirm_discard", "open_folder"]);
    assert_eq!(log.borrow().details[1], "Untitled");
    assert_eq!(harness.state().document().site().pages.len(), 2);
    assert!(!harness.state().is_edited());
}

#[test]
fn a_read_error_is_told_as_a_sentence_and_changes_nothing() {
    let (mut harness, log) = editor();
    let before = harness.state().document().site().clone();
    open_folder(&mut harness, &log, Err("there are no .html files in /sites/golden".to_owned()));
    assert_eq!(log.borrow().told, ["Couldn't open /sites/golden: there are no .html files in /sites/golden"]);
    assert_eq!(harness.state().document().site(), &before);
    assert!(harness.query_by_role_and_label(Role::List, "Not kept when opening").is_none());
    assert!(!harness.state().dialog_open());
}

#[test]
fn save_after_opening_asks_where_suggesting_the_folders_name() {
    let (mut harness, log) = editor();
    open_folder(&mut harness, &log, Ok(golden()));
    log.borrow_mut().answer("save_as", Answer::Path(PathBuf::from("/out/golden.webcraft")));
    harness.key_press_modifiers(Modifiers::CTRL, Key::S);
    harness.run_steps(4);
    assert_eq!(log.borrow().asks, ["open_folder", "save_as"]);
    assert_eq!(log.borrow().details[1], "golden.webcraft");
    let written = log.borrow().written.clone();
    assert_eq!(written.len(), 1);
    let saved = webcraft_model::file::from_json(&written[0].1).unwrap();
    assert_eq!(same::normalised(&saved), same::normalised(&slice_site()), "what is saved is the site, and no list of what wasn't kept");
    assert!(!written[0].1.contains("Not kept"));
}

#[test]
fn the_list_goes_when_another_site_is_started() {
    let (mut harness, log) = editor();
    open_folder(&mut harness, &log, Ok(hand_written()));
    harness.get_by_role_and_label(Role::List, "Not kept when opening");
    harness.key_press_modifiers(Modifiers::CTRL, Key::N);
    harness.run_steps(3);
    assert!(harness.query_by_role_and_label(Role::List, "Not kept when opening").is_none());
}
