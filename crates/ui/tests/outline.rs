//! #203f: Insert › Outline from OPML… and File › Export List as OPML…, driven by keyboard and read from the accessibility tree.

mod common;

use common::{editor, insert_in, press};
use egui::Key;
use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_model::Tag;
use webcraft_ui::Answer;

const OPML: &str = "<opml version=\"2.0\"><head><title>Feeds</title></head><body>\
    <outline text=\"Garden Notes\" xmlUrl=\"https://garden.example.com/podcast.rss\" htmlUrl=\"https://garden.example.com/\" category=\"Home\"/>\
    <outline text=\"Friends\"><outline text=\"A note\"/></outline></body></opml>";

#[test]
fn an_outline_is_added_as_a_list_and_the_selected_list_is_exported_by_keyboard() {
    let (mut harness, log) = editor();
    log.borrow_mut().outline = Some(OPML.as_bytes().to_vec());
    log.borrow_mut().answer("choose_outline", Answer::Path("feeds.opml".into()));
    log.borrow_mut().answer("save_outline", Answer::Path("out.opml".into()));
    insert_in(&mut harness, "Parts", "Outline from OPML…");
    harness.run();
    harness.run();
    let status = harness.state().status().to_owned();
    assert!(status.starts_with("Added") && status.contains("Not kept:") && status.contains("category"), "{status}");
    let doc = harness.state().document();
    let path = doc.selection().cloned().expect("the new list is selected");
    let page = doc.open_page().expect("a page");
    let mut level = &page.body;
    let mut list = None;
    for &i in &path {
        list = level.get(i);
        level = &list.expect("there").children;
    }
    let list = list.expect("the list").clone();
    assert!(matches!(list.tag, Tag::Ul) && list.children.len() == 2, "{list:?}");
    harness.get_by_role_and_label(Role::Link, "Garden Notes");

    // File › Export List as OPML…, by keyboard to the File menu, then the item as assistive technology activates it.
    press(&mut harness, Key::F10);
    press(&mut harness, Key::ArrowDown);
    let item = harness.get_by_role_and_label(Role::MenuItem, "Export List as OPML…");
    assert!(!item.accesskit_node().is_disabled(), "a list is selected");
    item.click();
    harness.run();
    harness.run();
    let written = log.borrow().written.clone();
    let (to, text) = written.last().expect("written").clone();
    assert_eq!(to, std::path::PathBuf::from("out.opml"));
    let back = webcraft_import::opml::read_opml(text.as_bytes()).expect("an outline");
    assert_eq!(back.list, list);
    assert!(harness.state().status().starts_with("Saved the outline to"), "{}", harness.state().status());
}

#[test]
fn export_list_is_off_until_a_list_is_selected_and_a_bad_file_is_said() {
    let (mut harness, log) = editor();
    press(&mut harness, Key::F10);
    press(&mut harness, Key::ArrowDown);
    assert!(harness.get_by_role_and_label(Role::MenuItem, "Export List as OPML…").accesskit_node().is_disabled());
    press(&mut harness, Key::Escape);
    press(&mut harness, Key::Escape);
    log.borrow_mut().outline = Some(b"<rss version=\"2.0\"/>".to_vec());
    log.borrow_mut().answer("choose_outline", Answer::Path("feed.xml".into()));
    insert_in(&mut harness, "Parts", "Outline from OPML…");
    harness.run();
    harness.run();
    let status = harness.state().status();
    assert!(status.starts_with("Couldn't read the outline:") && status.contains("not an OPML outline"), "{status}");
}
