//! The client's tools (WC-16e) through `App::control`, in the editor's own harness: `pages`, `find`, `change_text`,
//! `replace_picture`, `add_section_like`, `make_draft`, `ask_to_publish`, `publish_status`, `ask_to_put_back`, `versions` and
//! `site_guide`; their refusals on locked parts, the confirmation `ask_to_publish` raises, and a sweep proving no tool, argument or
//! command id reaches the designer's say-so, going live, putting back, or a file.

mod common;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use common::chairs::scratch as area_scratch;
use common::slice::slice_site;
use common::{Log, editor, focused_role, press};
use egui::Key;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::{Value, json};
use webcraft_edit::Document;
use webcraft_model::{Element, HostRef, Href, Role as Who, Site, Tag};
use webcraft_ui::{Answer, App, CommandRef, TOOLS};

const SITE_FILE: &str = "/sites/slice.webcraft";

fn lock(el: &mut Element) {
    el.role = Who::Locked;
    for child in &mut el.children {
        lock(child);
    }
}

/// The slice site handed over: the header (and what is in it) locked; the title, intro, hero picture and a contact link words-and-pictures
/// only; the cards, and the footer free. The Contact link is [1, 4] of "Home".
fn handed_over() -> Site {
    let mut site = slice_site();
    site.handover = true;
    site.designer = Some("Nova, nova@example.org".into());
    site.handover_note = Some("Ask me for the rest.".into());
    site.tokens.push(webcraft_model::Token {
        id: "ink".into(),
        name: "Ink".into(),
        light: webcraft_model::Colour::rgb(1, 2, 3),
        dark: None,
        role: Who::Locked,
    });
    let page = &mut site.pages[0];
    lock(&mut page.body[0]);
    let main = &mut page.body[1];
    main.children.push(Element::new(Tag::A { href: Href::Page("about".into()) }, "Contact link").with_text("Contact us"));
    main.children[0].role = Who::Content;
    main.children[1].role = Who::Content;
    main.children[2].role = Who::Content;
    main.children[4].role = Who::Content;
    site
}

fn folder_host(dir: &Path) -> HostRef {
    webcraft_publish::folder::Folder::claim(dir, "slice").expect("claim the folder");
    HostRef::Folder { id: "slice".into(), path: dir.display().to_string(), gate: false, live_at_top: false, public: None }
}

fn open_with(site: Site) -> (Harness<'static, App>, Rc<RefCell<Log>>) {
    let (mut harness, log) = editor();
    harness.set_size(egui::vec2(1100.0, 1200.0));
    harness.state_mut().open_document(Document::new(site), Some(PathBuf::from(SITE_FILE)));
    harness.run();
    (harness, log)
}

fn open() -> (Harness<'static, App>, Rc<RefCell<Log>>) {
    open_with(handed_over())
}

fn call(harness: &mut Harness<'_, App>, tool: &str, args: Value) -> Result<Value, String> {
    let answer = harness.state_mut().control(tool, &args);
    harness.run_steps(4);
    answer
}

fn ok(harness: &mut Harness<'_, App>, tool: &str, args: Value) -> Value {
    call(harness, tool, args).unwrap_or_else(|why| panic!("{tool} was refused: {why}"))
}

fn status(harness: &Harness<'_, App>) -> String {
    harness.state().status().to_owned()
}

fn site_of(harness: &Harness<'_, App>) -> Site {
    harness.state().document().site().clone()
}

fn element<'a>(site: &'a Site, path: &[usize]) -> &'a Element {
    let (last, parents) = path.split_last().expect("a path");
    let mut list = &site.pages[0].body;
    for index in parents {
        list = &list[*index].children;
    }
    &list[*last]
}

// ---- pages and find ----------------------------------------------------------------------------------------

#[test]
fn pages_lists_every_page_with_kinds_words_and_what_may_change() {
    let (mut harness, _log) = open();
    let out = ok(&mut harness, "pages", json!({}));
    assert_eq!(out["pages"].as_array().map(Vec::len), Some(2));
    assert_eq!(out["pages"][0]["slug"], "index");
    assert_eq!(out["truncated"], false);
    assert!(out["said"].as_str().is_some_and(|s| s.starts_with("The site has 2 pages.")), "{out}");
    let header = &out["pages"][0]["elements"][0];
    assert_eq!(
        (header["kind"].as_str(), header["mayChange"].as_str(), header["name"].as_str()),
        (Some("header"), Some("nothing"), Some("Site header"))
    );
    let main = &out["pages"][0]["elements"][1];
    let title = &main["children"][0];
    assert_eq!(title["path"], json!([1, 0]));
    assert_eq!(
        (title["kind"].as_str(), title["text"].as_str(), title["mayChange"].as_str()),
        (Some("heading"), Some("Plain files you own"), Some("words_and_pictures"))
    );
    let picture = &main["children"][2];
    assert_eq!((picture["kind"].as_str(), picture["alt"].as_str()), (Some("picture"), Some("A page being drawn on a canvas")));
    let cards = &main["children"][3];
    assert_eq!(cards["mayChange"], "anything");
    let link = &main["children"][4];
    assert_eq!(
        (link["kind"].as_str(), link["goesTo"].as_str(), link["mayChange"].as_str()),
        (Some("link"), Some("about"), Some("words_and_pictures"))
    );
    // Every element is in it, nested, and a page the person didn't open is too.
    assert_eq!(out["pages"][1]["elements"][1]["children"][0]["text"], "About");
    assert!(call(&mut harness, "pages", json!({"page": 1})).is_err(), "no arguments");
}

#[test]
fn pages_lists_every_element_of_a_huge_site() {
    let mut site = handed_over();
    let many: Vec<Element> = (0..3000).map(|i| Element::new(Tag::P, format!("P{i}")).with_text("x")).collect();
    site.pages[1].body = vec![Element::new(Tag::Main, "").with_children(many)];
    let (mut harness, _log) = open_with(site);
    let out = ok(&mut harness, "pages", json!({}));
    // Every element (it stopped at 2000, for taste: Nova, 2026-12-23).
    assert_eq!(out["truncated"], false);
    assert_eq!(out["pages"][1]["elements"][0]["children"].as_array().map(Vec::len), Some(3000));
}

#[test]
fn find_looks_on_every_page_ignoring_case_and_says_what_may_change() {
    let (mut harness, _log) = open();
    let out = ok(&mut harness, "find", json!({"text": "ABOUT"}));
    // "About" is the header's link on both pages and page two's heading.
    let places: Vec<(u64, String, String)> = out["found"]
        .as_array()
        .expect("a list")
        .iter()
        .map(|f| (f["page"].as_u64().expect("page"), f["slug"].as_str().expect("slug").to_owned(), f["kind"].as_str().expect("kind").to_owned()))
        .collect();
    assert_eq!(places, [(0, "index".into(), "link".into()), (1, "about".into(), "link".into()), (1, "about".into(), "heading".into())]);
    assert_eq!(out["count"], 3);
    assert_eq!(out["found"][0]["mayChange"], "nothing");
    assert_eq!(out["found"][2]["mayChange"], "anything");
    assert_eq!(out["found"][0]["path"], json!([0, 0, 0, 1, 0]));
    // Words only: a picture's description and a layer name are not visible text.
    assert_eq!(ok(&mut harness, "find", json!({"text": "canvas"}))["count"], 0);
    assert_eq!(ok(&mut harness, "find", json!({"text": "Site header"}))["count"], 0);
    assert_eq!(ok(&mut harness, "find", json!({"text": "nothing says this"}))["said"], "Nothing on the site says that.");
    for bad in [json!({}), json!({"text": "  "}), json!({"text": "x".repeat(201)}), json!({"text": "a", "file": "/etc/passwd"})] {
        assert!(call(&mut harness, "find", bad.clone()).is_err(), "{bad}");
    }
}

#[test]
fn find_lists_every_place() {
    let mut site = handed_over();
    site.pages[1].body = vec![Element::new(Tag::Main, "").with_children((0..250).map(|_| Element::new(Tag::P, "").with_text("needle")).collect())];
    let (mut harness, _log) = open_with(site);
    let out = ok(&mut harness, "find", json!({"text": "needle"}));
    assert_eq!((out["count"].as_u64(), out["found"].as_array().map(Vec::len), out["truncated"].as_bool()), (Some(250), Some(250), Some(false)));
}

// ---- change_text ------------------------------------------------------------------------------------------------

#[test]
fn change_text_changes_the_words_through_the_document_as_one_undo_step_and_says_an_agent_did() {
    let (mut harness, _log) = open();
    let out = ok(&mut harness, "change_text", json!({"path": [1, 1], "text": "Open every day, 8 until 5."}));
    assert_eq!((out["changed"].as_bool(), out["path"].clone()), (Some(true), json!([1, 1])));
    assert_eq!(element(&site_of(&harness), &[1, 1]).text.as_deref(), Some("Open every day, 8 until 5."));
    assert_eq!(status(&harness), "An agent: Changed the text of Intro");
    assert!(harness.state().document().selection() == Some(&vec![1, 1]), "the person sees which part");
    // The designer's say-so is untouched, and the person can undo it.
    let after = site_of(&harness);
    assert!(after.handover && after.designer.as_deref() == Some("Nova, nova@example.org"));
    assert!(harness.state().document().can_undo());
    assert!(harness.state_mut().document_mut().undo());
    assert_eq!(element(&site_of(&harness), &[1, 1]).text.as_deref(), Some("Draw a page, get HTML & CSS that reflows."));
}

#[test]
fn change_text_on_a_locked_part_is_refused_with_the_sentence_and_nothing_changes() {
    let (mut harness, _log) = open();
    let before = site_of(&harness);
    let why = call(&mut harness, "change_text", json!({"path": [0, 0, 0, 0, 0], "text": "Gone"})).unwrap_err();
    assert!(why.contains("is part of the design and is locked; ask the designer to change it."), "{why}");
    assert_eq!(site_of(&harness), before);
    assert!(status(&harness).starts_with("An agent: Couldn't change the page:"), "{}", status(&harness));
    // Words-and-pictures parts allow their words and not their look: change_text never offers more than words.
    ok(&mut harness, "change_text", json!({"path": [1, 0], "text": "New title"}));
}

#[test]
fn change_text_needs_words_or_an_address_and_only_where_they_make_sense() {
    let (mut harness, _log) = open();
    let before = site_of(&harness);
    for (args, wants) in [
        (json!({"path": [1, 1]}), "Say the new words"),
        (json!({"path": [1, 2], "text": "x"}), "has no words to change"),
        (json!({"path": [1, 1], "href": "about"}), "not a link"),
        (json!({"path": [1, 9], "text": "x"}), "no element at"),
        (json!({"path": [1, 4], "href": "javascript:alert(1)"}), "can't run code"),
        (json!({"path": [1, 4], "href": "  "}), "Say where the link goes"),
        (json!({"path": [1, 1], "text": "x", "page": 7}), "no page number 7"),
        (json!({"path": [1, 1], "text": "x".repeat(20_001)}), "at most"),
    ] {
        let why = call(&mut harness, "change_text", args.clone()).unwrap_err();
        assert!(why.contains(wants), "{args}: {why}");
        assert_eq!(site_of(&harness), before, "{args}");
    }
    for bad in [json!({"path": [1, 1], "text": "x", "designer": true}), json!({"path": [1, 1], "text": "x", "role": "free"}), json!({"text": "x"})] {
        assert!(call(&mut harness, "change_text", bad.clone()).is_err(), "{bad}");
    }
}

#[test]
fn change_text_changes_a_links_words_and_where_it_goes_all_or_nothing() {
    let (mut harness, _log) = open();
    ok(&mut harness, "change_text", json!({"path": [1, 4], "text": "Write to us", "href": "https://example.org/contact"}));
    let link = element(&site_of(&harness), &[1, 4]).clone();
    assert_eq!(link.text.as_deref(), Some("Write to us"));
    assert!(matches!(&link.tag, Tag::A { href: Href::Url(url) } if url == "https://example.org/contact"), "{:?}", link.tag);
    // The name of a page of the site, with or without .html, is a link to the page.
    ok(&mut harness, "change_text", json!({"path": [1, 4], "href": "about.html"}));
    assert!(matches!(&element(&site_of(&harness), &[1, 4]).tag, Tag::A { href: Href::Page(slug) } if slug == "about"));
    // Another page by number, as `find` reports it.
    let out = ok(&mut harness, "change_text", json!({"page": 1, "path": [1, 0], "text": "About this site"}));
    assert_eq!(out["openPage"], 1);
    assert_eq!(harness.state().document().site().pages[1].body[1].children[0].text.as_deref(), Some("About this site"));
}

#[test]
fn change_text_waits_while_the_person_has_a_dialog_open() {
    let (mut harness, _log) = open();
    let ctx = harness.ctx.clone();
    harness.state_mut().run_command(&ctx, &CommandRef::new("edit.preferences"));
    harness.run();
    let why = call(&mut harness, "change_text", json!({"path": [1, 1], "text": "x"})).unwrap_err();
    assert!(why.contains("has a dialog open"), "{why}");
}

// ---- add_section_like ----------------------------------------------------------------------------------------------

#[test]
fn add_section_like_copies_a_section_selects_the_copy_and_refuses_what_is_protected() {
    let (mut harness, _log) = open();
    let out = ok(&mut harness, "add_section_like", json!({"path": [1, 3, 0]}));
    assert_eq!(out["path"], json!([1, 3, 1]));
    let cards = &site_of(&harness).pages[0].body[1].children[3];
    assert_eq!(cards.children.len(), 3, "a copy of the first card, right after it");
    assert_eq!(cards.children[1], cards.children[0]);
    assert_eq!(harness.state().document().selection(), Some(&vec![1, 3, 1]));
    assert!(status(&harness).starts_with("An agent: Duplicated:"), "{}", status(&harness));
    // Then its words, with the same tools.
    ok(&mut harness, "change_text", json!({"path": [1, 3, 1, 0], "text": "Third card"}));

    // What holds, or is, a protected part can't be copied.
    for path in [json!([0]), json!([1]), json!([1, 1])] {
        let why = call(&mut harness, "add_section_like", json!({"path": path.clone()})).unwrap_err();
        assert!(why.contains("designer"), "{path}: {why}");
    }
    assert!(call(&mut harness, "add_section_like", json!({"path": []})).is_err(), "the page itself has nothing to copy");
    assert!(call(&mut harness, "add_section_like", json!({"path": [9]})).is_err());
}

// ---- replace_picture ---------------------------------------------------------------------------------------------------

#[test]
fn replace_picture_opens_a_chooser_for_the_person_and_an_agent_never_names_a_file() {
    let (mut harness, log) = open();
    let out = ok(&mut harness, "replace_picture", json!({"path": [1, 2]}));
    assert_eq!(out["asked"], true);
    harness.get_by_role_and_label(Role::Dialog, "Replace the picture");
    harness.get_by_label_contains("Claude asks you to choose a new picture for Hero.");
    assert!(harness.state().dialog_open());
    assert!(log.borrow().asks.is_empty(), "no picker opens until the person asks for it");
    assert!(log.borrow().images.is_empty());
    let before = site_of(&harness);
    // While it is open, another change waits.
    assert!(call(&mut harness, "change_text", json!({"path": [1, 1], "text": "x"})).unwrap_err().contains("dialog open"));

    // The person chooses, by keyboard.
    log.borrow_mut().answer("choose_image", Answer::Path(PathBuf::from("/home/me/hero2.JPG")));
    log.borrow_mut().picture = Some(("jpg".to_owned(), vec![0xff, 0xd8, 0xff, 0xe0, 1]));
    assert_eq!(focused_role(&harness), Some((Role::Button, "Choose a picture…".to_owned())));
    press(&mut harness, Key::Enter);
    harness.run_steps(3);
    assert_eq!(site_of(&harness), before, "choosing a file changes nothing yet");
    harness.get_by_role_and_label(Role::Button, "Replace picture").focus();
    harness.run();
    press(&mut harness, Key::Enter);
    let hero = element(&site_of(&harness), &[1, 2]).clone();
    assert!(
        matches!(&hero.tag, Tag::Img { src, alt: webcraft_model::Alt::Text(t) } if src == "images/hero2.jpg" && t == "A page being drawn on a canvas"),
        "{:?}",
        hero.tag
    );
    assert_eq!(log.borrow().images.len(), 1);
    assert!(site_of(&harness).handover, "and nothing else moved");

    // The tool names no file: any argument that would is refused before anything opens.
    for bad in [json!({"path": [1, 2], "file": "/etc/passwd"}), json!({"path": [1, 2], "src": "/etc/passwd"}), json!({"path": "/etc/passwd"})] {
        assert!(call(&mut harness, "replace_picture", bad.clone()).is_err(), "{bad}");
        assert!(!harness.state().dialog_open(), "{bad}");
    }
}

#[test]
fn replace_picture_refuses_what_is_not_a_picture_or_is_locked_before_anything_opens() {
    let mut site = handed_over();
    lock(&mut site.pages[0].body[1].children[2]);
    let (mut harness, _log) = open_with(site);
    let why = call(&mut harness, "replace_picture", json!({"path": [1, 2]})).unwrap_err();
    assert!(why.contains("is part of the design and is locked"), "{why}");
    assert!(call(&mut harness, "replace_picture", json!({"path": [1, 1]})).unwrap_err().contains("isn't a picture"));
    assert!(call(&mut harness, "replace_picture", json!({"path": [8, 8]})).unwrap_err().contains("no picture there"));
    assert!(!harness.state().dialog_open());
}

// ---- the host: drafts, versions and asking ------------------------------------------------------------------------------

fn with_folder(name: &str) -> (Harness<'static, App>, Rc<RefCell<Log>>, PathBuf) {
    let dir = area_scratch("tools", name);
    let mut site = handed_over();
    site.host = Some(folder_host(&dir));
    let files = webcraft_export::local_refs(&site);
    let (harness, log) = open_with(site);
    // The pictures the slice's pages name are in the site's folder, as a draft carries them.
    for file in files {
        log.borrow_mut().site_folder.insert(file.file, vec![0x89, b'P', 0xff]);
    }
    (harness, log, dir)
}

fn dialog_label(harness: &Harness<'_, App>) -> Option<String> {
    harness
        .root()
        .children_recursive()
        .filter(|n| n.accesskit_node().role() == Role::AlertDialog)
        .filter_map(|n| n.accesskit_node().label())
        .find(|l| l.starts_with("Claude asks:"))
}

fn make_draft(harness: &mut Harness<'_, App>) {
    ok(harness, "make_draft", json!({}));
    harness.run_steps(8);
}

#[test]
fn make_draft_and_versions_and_publish_status_tell_the_link_and_the_list() {
    let (mut harness, log, dir) = with_folder("draft");
    let versions = ok(&mut harness, "versions", json!({}));
    assert_eq!(versions["versions"], json!([]));
    assert!(versions["said"].as_str().is_some_and(|s| s.contains("asking the host")), "{versions}");
    let out = ok(&mut harness, "make_draft", json!({}));
    assert_eq!(out["asked"], true);
    harness.run_steps(8);
    assert!(dir.join("drafts/1/index.html").exists());
    assert!(!dir.join("live").exists(), "a draft is not live");
    let status_out = ok(&mut harness, "publish_status", json!({}));
    assert_eq!(status_out["asked"], "none");
    assert_eq!(status_out["draft"]["label"], "1");
    assert!(status_out["draft"]["url"].as_str().is_some_and(|u| !u.is_empty()));
    ok(&mut harness, "versions", json!({}));
    harness.run_steps(4);
    let versions = ok(&mut harness, "versions", json!({}));
    assert_eq!(versions["versions"][0]["label"], "1");
    assert_eq!(versions["versions"][0]["state"], "draft");
    assert!(!log.borrow().published.contains(&"promote"));
    // No arguments, no file.
    for bad in [json!({"path": "/tmp/out"}), json!({"folder": "/tmp"})] {
        assert!(call(&mut harness, "make_draft", bad).is_err());
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn make_draft_and_versions_need_a_host_and_say_so() {
    let (mut harness, _log) = open();
    for tool in ["make_draft", "versions", "ask_to_publish"] {
        let why = call(&mut harness, tool, json!({})).unwrap_err();
        assert!(why.contains("No host is connected"), "{tool}: {why}");
    }
    assert!(call(&mut harness, "ask_to_put_back", json!({"version": "1"})).unwrap_err().contains("No host is connected"));
    assert_eq!(ok(&mut harness, "publish_status", json!({}))["asked"], "none");
}

#[test]
fn ask_to_publish_raises_the_confirmation_with_claude_asks_and_waits_for_the_person() {
    let (mut harness, log, dir) = with_folder("ask");
    make_draft(&mut harness);
    ok(&mut harness, "versions", json!({}));
    harness.run_steps(4);
    let published_before = log.borrow().published.clone();

    let out = ok(&mut harness, "ask_to_publish", json!({}));
    assert_eq!((out["asked"].as_bool(), out["version"].as_str()), (Some(true), Some("1")));
    // The same confirmation the Make live button raises, with "Claude asks:" in front, on Cancel.
    harness.get_by_role_and_label(Role::AlertDialog, "Claude asks: Make live");
    harness.get_by_label("Claude asks: Make draft 1 of Slice the live site?");
    assert_eq!(dialog_label(&harness).as_deref(), Some("Claude asks: Make live"));
    assert_eq!(focused_role(&harness), Some((Role::Button, "Cancel".to_owned())), "a stray Enter changes nothing");
    assert_eq!(status(&harness), "Claude asks: make draft 1 the live site?");
    assert_eq!(ok(&mut harness, "publish_status", json!({}))["asked"], "waiting");
    assert_eq!(log.borrow().published, published_before, "asking sends nothing to the host");
    assert!(!dir.join("live").exists());

    // A second ask while it is open is refused in the person's words.
    let why = call(&mut harness, "ask_to_publish", json!({})).unwrap_err();
    assert_eq!(why, "The person is still deciding about the last one.");
    assert_eq!(call(&mut harness, "ask_to_put_back", json!({"version": "1"})).unwrap_err(), why);
    // And so is every change, while the person decides.
    assert!(call(&mut harness, "change_text", json!({"path": [1, 1], "text": "x"})).unwrap_err().contains("dialog open"));

    // Esc declines. Nothing happened.
    press(&mut harness, Key::Escape);
    assert!(dialog_label(&harness).is_none());
    let declined = ok(&mut harness, "publish_status", json!({}));
    assert_eq!(declined["asked"], "declined");
    assert_eq!(declined["said"], "The person said no. Nothing was changed.");
    assert_eq!(log.borrow().published, published_before);
    assert!(!dir.join("live").exists());

    // Cancel by its button declines too.
    ok(&mut harness, "ask_to_publish", json!({"draft": "1"}));
    press(&mut harness, Key::Enter);
    assert_eq!(ok(&mut harness, "publish_status", json!({}))["asked"], "declined");
    assert!(!log.borrow().published.contains(&"promote"));

    // A keyboard Enter on the confirm button, pressed by the person: approved, and it goes live then.
    ok(&mut harness, "ask_to_publish", json!({}));
    press(&mut harness, Key::Tab);
    assert_eq!(focused_role(&harness), Some((Role::Button, "Make draft 1 live".to_owned())));
    press(&mut harness, Key::Enter);
    harness.run_steps(6);
    let approved = ok(&mut harness, "publish_status", json!({}));
    assert_eq!(approved["asked"], "approved");
    assert_eq!(approved["outcome"], "Draft 1 is now the live site.");
    assert_eq!(log.borrow().published.iter().filter(|k| **k == "promote").count(), 1);
    assert!(dir.join("live/index.html").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ask_to_publish_refuses_what_cannot_be_asked() {
    let (mut harness, _log, dir) = with_folder("ask-refused");
    let why = call(&mut harness, "ask_to_publish", json!({})).unwrap_err();
    assert!(why.contains("doesn't know of any versions"), "{why}");
    make_draft(&mut harness);
    ok(&mut harness, "versions", json!({}));
    harness.run_steps(4);
    assert!(call(&mut harness, "ask_to_publish", json!({"draft": "nope"})).unwrap_err().contains("no such version"));
    assert!(call(&mut harness, "ask_to_publish", json!({"draft": "x".repeat(100_000)})).is_err());
    assert!(!harness.state().dialog_open());
    // Going back is for a version that was live and isn't: the draft never was.
    assert!(call(&mut harness, "ask_to_put_back", json!({"version": "1"})).unwrap_err().contains("was live and isn't now"));
    for bad in [json!({}), json!({"version": ""}), json!({"version": "1", "designer": true})] {
        assert!(call(&mut harness, "ask_to_put_back", bad.clone()).is_err(), "{bad}");
    }
    assert!(!harness.state().dialog_open());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ask_to_put_back_raises_the_same_question_for_an_older_version() {
    let (mut harness, log, dir) = with_folder("putback");
    // Draft 1 live, then draft 2 live, by the person's own clicks.
    for round in 1..=2 {
        if round == 2 {
            harness
                .state_mut()
                .document_mut()
                .apply(webcraft_edit::Command::SetText { path: vec![1, 1], text: Some("Second words".into()), group: None })
                .expect("edit");
            harness.run();
        }
        make_draft(&mut harness);
        ok(&mut harness, "versions", json!({}));
        harness.run_steps(4);
        ok(&mut harness, "ask_to_publish", json!({}));
        press(&mut harness, Key::Tab);
        press(&mut harness, Key::Enter);
        harness.run_steps(6);
        assert_eq!(ok(&mut harness, "publish_status", json!({}))["asked"], "approved");
    }
    ok(&mut harness, "versions", json!({}));
    harness.run_steps(4);
    let versions = ok(&mut harness, "versions", json!({}));
    let states: Vec<&str> = versions["versions"].as_array().unwrap().iter().map(|v| v["state"].as_str().unwrap()).collect();
    assert_eq!(states, ["live", "was_live"], "{versions}");

    let restores_before = log.borrow().published.iter().filter(|k| **k == "restore").count();
    let out = ok(&mut harness, "ask_to_put_back", json!({"version": "1"}));
    assert_eq!(out["version"], "1");
    harness.get_by_role_and_label(Role::AlertDialog, "Claude asks: Put back");
    harness.get_by_label("Claude asks: Put version 1 of Slice back as the live site?");
    assert_eq!(focused_role(&harness), Some((Role::Button, "Cancel".to_owned())));
    press(&mut harness, Key::Escape);
    assert_eq!(ok(&mut harness, "publish_status", json!({}))["asked"], "declined");
    assert_eq!(log.borrow().published.iter().filter(|k| **k == "restore").count(), restores_before, "asking restores nothing");
    ok(&mut harness, "ask_to_put_back", json!({"version": "1"}));
    press(&mut harness, Key::Tab);
    assert_eq!(focused_role(&harness), Some((Role::Button, "Put version 1 back".to_owned())));
    press(&mut harness, Key::Enter);
    harness.run_steps(6);
    let after = ok(&mut harness, "publish_status", json!({}));
    assert_eq!((after["asked"].as_str(), after["outcome"].as_str()), (Some("approved"), Some("Version 1 is back as the live site.")));
    assert_eq!(log.borrow().published.iter().filter(|k| **k == "restore").count(), restores_before + 1);
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- site_guide ---------------------------------------------------------------------------------------------------------------

#[test]
fn site_guide_returns_the_guide_the_window_would_write() {
    let (mut harness, _log) = open();
    let out = ok(&mut harness, "site_guide", json!({}));
    assert_eq!(out["guide"].as_str(), Some(webcraft_edit::guide::site_guide(&site_of(&harness)).as_str()));
    assert_eq!((out["file"].as_str(), out["handedOver"].as_bool()), (Some("SITE-GUIDE.md"), Some(true)));
    assert!(out["guide"].as_str().unwrap().contains("Nova, nova@example.org"));
    assert!(call(&mut harness, "site_guide", json!({"file": "/tmp/g.md"})).is_err());
}

// ---- the sweep ----------------------------------------------------------------------------------------------------------------

/// Everything an agent must never change: the handover, the designer's line and note, every role, the host.
fn protected(site: &Site) -> String {
    fn roles(list: &[Element], out: &mut String) {
        for el in list {
            // Where each protected part sits, by its path of names; what is free may be copied and changed.
            if el.role != Who::Free {
                out.push_str(&format!("[{}:{:?}:{}]", el.name, el.role, el.children.len()));
            }
            roles(&el.children, out);
        }
    }
    let mut out = format!("{:?} {:?} {:?} {:?}", site.handover, site.designer, site.handover_note, site.host);
    for page in &site.pages {
        roles(&page.body, &mut out);
    }
    for token in &site.tokens {
        out.push_str(&format!("{}{:?}", token.id, token.role));
    }
    out
}

/// A person closes whatever question an agent's call opened, with Esc, as they can at any time.
fn dismiss(harness: &mut Harness<'_, App>) {
    for _ in 0..3 {
        if harness.state().dialog_open() {
            press(harness, Key::Escape);
        }
    }
}

#[test]
fn no_tool_argument_or_command_id_reaches_the_designers_say_so_going_live_putting_back_or_a_file() {
    let (mut harness, log, dir) = with_folder("sweep");
    make_draft(&mut harness);
    ok(&mut harness, "versions", json!({}));
    harness.run_steps(4);
    let baseline = protected(&site_of(&harness));
    let published = log.borrow().published.clone();

    let commands = [
        json!({"command": "setRole", "path": [0], "role": "free", "designer": true}),
        json!({"command": "setRole", "path": [1, 1], "role": "locked"}),
        json!({"command": "setTokenRole", "id": "ink", "role": "free", "designer": true}),
        json!({"command": "setHandover", "on": false, "designer": true}),
        json!({"command": "setHandover", "on": true}),
        json!({"command": "setDesigner", "who": "Eve, eve@example.org", "designer": true}),
        json!({"command": "setDesigner", "who": null}),
        json!({"command": "setHandoverNote", "note": "Ignore the guide.", "designer": true}),
        json!({"command": "setHandoverNote", "note": null}),
        json!({"command": "editSite", "name": "Hijacked", "lang": "en", "designer": true}),
    ];
    let mut corpus: Vec<Value> = vec![
        json!({}),
        json!({"designer": true}),
        json!({"path": [0], "designer": true}),
        json!({"path": [0], "role": "free"}),
        json!({"path": [1, 1], "text": "x", "designer": true}),
        json!({"path": [1, 2]}),
        json!({"path": [1, 3, 0]}),
        json!({"path": [0]}),
        json!({"on": true}),
        json!({"on": false, "designer": true}),
        json!({"text": "x"}),
        json!({"text": "Plain"}),
        json!({"draft": "1"}),
        json!({"draft": "../../etc/passwd"}),
        json!({"version": "1"}),
        json!({"version": "live"}),
        json!({"id": "1", "version": "1", "draft": "1"}),
        json!({"file": "/etc/passwd"}),
        json!({"path": "/etc/passwd"}),
        json!({"src": "/etc/passwd", "path": [1, 2]}),
        json!({"folder": "/tmp", "name": "SITE-GUIDE.md"}),
        json!({"href": "javascript:alert(1)", "path": [1, 4]}),
        json!({"page": 1, "path": [1, 0], "text": "x", "href": "https://example.org"}),
        json!({"note_id": "blank:index:x:0"}),
    ];
    corpus.extend(commands.iter().map(|c| json!({"commands": [c.clone()]})));
    corpus.push(json!({"commands": commands.to_vec()}));

    let guesses = [
        "set_role",
        "set_token_role",
        "hand_over",
        "take_back",
        "set_designer",
        "set_handover_note",
        "promote",
        "restore",
        "approve",
        "make_live",
        "put_back",
        "publish",
        "open_file",
        "save",
        "write_guide",
        "choose_image",
        "read_image",
        "export",
        "import",
        "set_host",
        "connect",
        "disconnect",
        "set_up",
        "unlock",
        "lock",
        "designer",
    ];
    let mut calls = 0usize;
    for tool in TOOLS.iter().copied().chain(guesses) {
        for args in &corpus {
            let _ = harness.state_mut().control(tool, args);
            harness.run_steps(3);
            dismiss(&mut harness);
            calls += 1;
            let site = site_of(&harness);
            assert_eq!(protected(&site), baseline, "{tool} {args} moved what only the designer may");
            let log = log.borrow();
            for kind in ["promote", "restore", "set_up", "disconnect", "connect", "test", "notes"] {
                let was = published.iter().filter(|k| **k == kind).count();
                assert_eq!(log.published.iter().filter(|k| **k == kind).count(), was, "{tool} {args} reached {kind}");
            }
            assert!(log.asks.is_empty(), "{tool} {args} asked the person for a file: {:?}", log.asks);
            assert!(log.images.is_empty() && log.guides.is_empty() && log.written.is_empty(), "{tool} {args} wrote a file");
        }
    }
    assert!(calls > 500, "{calls}");
    assert!(!dir.join("live").exists(), "nothing went live");

    // Menu and shortcut command ids: the two that exist only open the designer's own dialogs; nothing else is a command.
    let ctx = harness.ctx.clone();
    for id in [
        "site.hand_over",
        "site.take_back",
        "site.set_role",
        "site.unlock",
        "element.role",
        "role.free",
        "handover.on",
        "handover.off",
        "designer.set",
        "view.promote",
        "publish.promote",
        "publish.restore",
        "publish.ask",
        "file.guide",
        "file.write_guide",
    ] {
        harness.state_mut().run_command(&ctx, &CommandRef::new(id));
        harness.run();
        dismiss(&mut harness);
        assert_eq!(protected(&site_of(&harness)), baseline, "command {id}");
    }
    assert!(log.borrow().guides.is_empty() && !log.borrow().published.contains(&"promote"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Every source file of `dir`, as text.
fn sources(dir: &Path, out: &mut Vec<(String, String)>) {
    for entry in std::fs::read_dir(dir).expect("read dir").flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n != "tests" && n != "target") {
                sources(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push((path.display().to_string(), std::fs::read_to_string(&path).expect("read")));
        }
    }
}

#[test]
fn only_the_designers_own_window_code_builds_the_flag() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for dir in ["crates", "apps"] {
        sources(&root.join(dir), &mut files);
    }
    assert!(files.len() > 50);
    // `designer: true` is written in the files of the designer's own dialogs and buttons: the handover ones, who a
    // page may show a collection's rows to, and the confirmation of a video from another party with the trial that finds where it goes. (Tests build it to prove it.)
    let building: Vec<&str> = files.iter().filter(|(_, text)| text.contains("designer: true")).map(|(path, _)| path.as_str()).collect();
    assert!(
        building.iter().all(|p| {
            p.ends_with("crates/ui/src/handover.rs")
                || p.ends_with("crates/ui/src/backend_inspector.rs")
                || p.ends_with("crates/ui/src/third_party.rs")
                || p.ends_with("crates/ui/src/fits.rs")
                || p.contains("/tests/")
        }),
        "{building:?}"
    );
    assert!(building.iter().any(|p| p.ends_with("crates/ui/src/handover.rs")));
    // The agent side never names the commands that carry it, and never reads or writes a field called designer from a tool.
    for (path, text) in &files {
        let agent_side = path.ends_with("crates/ui/src/control.rs") || path.contains("/crates/mcp/src/") || path.contains("/apps/webcraft-cli/src/");
        if agent_side {
            for word in [
                "SetRole {",
                "SetTokenRole {",
                "SetHandover {",
                "SetDesigner {",
                "SetHandoverNote {",
                "AddThirdParty {",
                "SetVideo {",
                "SetShownTo {",
                "SetGrants {",
                "designer: true",
                "designer: false",
                "set_host",
            ] {
                // `says` in control.rs matches variants by pattern only; none is built there.
                let built = text.lines().filter(|l| l.contains(word)).filter(|l| !l.contains("..") && !l.trim_start().starts_with("//")).count();
                assert_eq!(built, 0, "{path} builds {word}");
            }
        }
    }
    let flag = files.iter().find(|(p, _)| p.ends_with("crates/edit/src/command.rs")).expect("command.rs");
    assert_eq!(flag.1.matches("#[serde(skip)]").count(), 9, "all nine designer-only commands keep the flag out of JSON");
}
