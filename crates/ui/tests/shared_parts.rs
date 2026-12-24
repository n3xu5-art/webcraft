//! Parts that pages share, by keyboard (`docs/design.md` §40): shared from Properties, renamed, added to another page from Insert…, changed in
//! one place for all of them, and taken out of the part again.

mod common;

use common::slice::slice_site;
use common::{editor, has, press, press_with};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_edit::Document;
use webcraft_model::{Element, Href, Tag, places};
use webcraft_ui::App;

/// The slice site with a small header first on its first page, and one more page with nothing on it; the header selected.
fn site() -> Harness<'static, App> {
    let mut site = slice_site();
    let link = Element::new(Tag::A { href: Href::Page(site.pages[0].slug.clone()) }, "Home link").with_text("Home");
    let header = Element::new(Tag::Header, "Top bar").with_children(vec![link]);
    site.pages[0].body.insert(0, header);
    let mut last = site.pages[0].clone();
    (last.slug, last.title, last.body) = ("last".into(), "Last".into(), Vec::new());
    site.pages.push(last);
    let (mut harness, _log) = editor();
    harness.set_size(egui::vec2(1100.0, 1700.0));
    harness.state_mut().open_document(Document::new(site), None);
    select(&mut harness, vec![0]);
    harness
}

fn select(harness: &mut Harness<'_, App>, path: Vec<usize>) {
    harness.state_mut().document_mut().select(Some(path)).unwrap();
    harness.run();
}

fn press_button(harness: &mut Harness<'_, App>, label: &str) {
    harness.get_by_role_and_label(Role::Button, label).focus();
    harness.run();
    press(harness, Key::Space);
    harness.run();
}

fn says(harness: &Harness<'_, App>, words: &str) -> bool {
    harness.query_all_by_label_contains(words).next().is_some()
}

fn first(harness: &Harness<'_, App>, page: usize) -> Element {
    harness.state().document().site().pages[page].body[0].clone()
}

#[test]
fn a_header_is_shared_added_to_another_page_and_changed_on_both() {
    let mut harness = site();
    assert!(says(&harness, "Only on this page."));
    press_button(&mut harness, "Share with other pages");
    assert_eq!(first(&harness, 0).part.as_deref(), Some("top-bar"), "called after the element");
    assert!(harness.state().status().starts_with("Shared."), "{}", harness.state().status());
    assert!(says(&harness, "Shared, and only here so far."));
    assert!(harness.query_all_by_role(Role::TreeItem).any(|n| n.accesskit_node().label().is_some_and(|l| l == "header Top bar (shared)")));

    // On the other page it is a row of Insert….
    harness.state_mut().document_mut().set_page(2).unwrap();
    harness.run();
    press_with(&mut harness, Modifiers::COMMAND, Key::I);
    harness.run();
    harness.event(egui::Event::Text("shared".into()));
    harness.run();
    assert!(says(&harness, "top-bar (Shared parts)"));
    press(&mut harness, Key::Enter);
    harness.run();
    assert_eq!(first(&harness, 2), first(&harness, 0));
    assert_eq!(harness.state().status(), "Added: top-bar");

    // What is in it says where it stands, and has nothing to press; a change of it is on both pages.
    select(&mut harness, vec![0, 0]);
    assert!(says(&harness, "In the shared part top-bar. Places that have it: 2."));
    assert!(!has(&harness, Role::Button, "Stop sharing here") && !has(&harness, Role::Button, "Share with other pages"));
    let name = harness.get_by_role_and_label(Role::TextInput, "Name");
    name.focus();
    harness.run();
    harness.event(egui::Event::Text("X".into()));
    harness.run();
    assert!(first(&harness, 0).children[0].name.contains('X'));
    assert_eq!(first(&harness, 2), first(&harness, 0));
}

#[test]
fn a_part_is_renamed_and_a_name_that_wont_do_is_refused_in_words() {
    let mut harness = site();
    press_button(&mut harness, "Share with other pages");
    for (typed, part, status) in [("2", "top-bar2", None), (" Bar", "top-bar2", Some("uses characters other than a-z, 0-9 and -"))] {
        harness.get_by_role_and_label(Role::TextInput, "Shared as").focus();
        harness.run();
        press(&mut harness, Key::End);
        harness.event(egui::Event::Text(typed.into()));
        harness.run();
        press(&mut harness, Key::Tab);
        harness.run();
        assert_eq!(first(&harness, 0).part.as_deref(), Some(part));
        assert!(status.is_none_or(|s| harness.state().status().contains(s)), "{}", harness.state().status());
    }
}

#[test]
fn one_copy_can_stop_being_shared() {
    let mut harness = site();
    press_button(&mut harness, "Share with other pages");
    press_button(&mut harness, "Stop sharing here");
    assert_eq!(first(&harness, 0).part, None);
    assert_eq!(harness.state().status(), "This copy belongs to this page alone now.");
    assert_eq!(places(harness.state().document().site(), "top-bar"), 0);
    assert!(has(&harness, Role::Button, "Share with other pages"));
}
