//! The editor offers only what fits (WC-10b): Insert items, the moves and the Tag box are enabled
//! by asking the document whether it would accept the command. Every test drives by keyboard, in a
//! harness that checks each widget has a name.

mod common;

use common::slice::slice_site;
use common::{editor, focused_role, press};
use egui::Key;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_edit::Document;
use webcraft_model::{Element, Tag};
use webcraft_ui::App;

const INTRO: [usize; 2] = [1, 1];
const EMPTY_LIST: [usize; 2] = [1, 4];
const MENU_ITEM: [usize; 4] = [0, 0, 0, 0];
const EDIT: usize = 1;

/// The slice site with an empty bulleted list called "List" at the end of the main content.
fn site() -> webcraft_model::Site {
    let mut site = slice_site();
    site.pages[0].body[1].children.push(Element::new(Tag::Ul, "List"));
    site
}

fn open(selected: &[usize]) -> Harness<'static, App> {
    let (mut harness, _log) = editor();
    harness.state_mut().open_document(Document::new(site()), None);
    harness.state_mut().document_mut().select(Some(selected.to_vec())).unwrap();
    harness.run();
    harness
}

fn status(harness: &Harness<'_, App>) -> String {
    harness.state().status().to_owned()
}

/// Opens the menu `menus_in` places right of File from the keyboard: F10, Right, Down.
fn open_menu(harness: &mut Harness<'_, App>, menus_in: usize) {
    press(harness, Key::F10);
    for _ in 0..menus_in {
        press(harness, Key::ArrowRight);
    }
    press(harness, Key::ArrowDown);
}

fn enabled(harness: &Harness<'_, App>, item: &str) -> bool {
    !harness.get_by_role_and_label(Role::MenuItem, item).accesskit_node().is_disabled()
}

fn close_menus(harness: &mut Harness<'_, App>) {
    press(harness, Key::Escape);
    press(harness, Key::Escape);
}

#[test]
fn insert_after_a_paragraph_offers_blocks_and_not_list_or_table_parts() {
    let mut harness = open(&INTRO);
    assert!(common::insert_item_enabled(&mut harness, "Box"), "a box fits after a paragraph");
    assert!(common::insert_item_enabled(&mut harness, "Section"));
    assert!(!common::insert_item_enabled(&mut harness, "List item"), "an item goes only in a list");
    assert!(!common::insert_item_enabled(&mut harness, "Table row"));
    assert!(!common::insert_item_enabled(&mut harness, "Header cell"));

    // A window of its own for the insertion: the menus keep where they were after being read this many times.
    let mut harness = open(&INTRO);
    common::insert_item(&mut harness, "Box");
    let body = &harness.state().document().open_page().unwrap().body[1].children;
    assert_eq!(body[2].tag, Tag::Div, "the box is right after the paragraph: {}", status(&harness));
    assert_eq!(body.len(), 6);
    assert_eq!(status(&harness), "Added: Box (after Intro)");
}

#[test]
fn an_empty_list_takes_its_first_item_from_insert() {
    let mut harness = open(&EMPTY_LIST);
    assert!(common::insert_item_enabled(&mut harness, "List item"), "an item fits inside an empty list");

    common::insert_item(&mut harness, "List item");
    let list = &harness.state().document().open_page().unwrap().body[1].children[4];
    assert_eq!(list.children.len(), 1);
    assert_eq!(list.children[0].tag, Tag::Li);
    assert_eq!(status(&harness), "Added: List item (last in List)");
    assert_eq!(harness.state().document().selection(), Some(&vec![1, 4, 0]), "the new item is selected");
}

#[test]
fn nothing_selected_inserts_at_the_end_of_the_page() {
    let (mut harness, _log) = editor();
    harness.state_mut().open_document(Document::new(site()), None);
    harness.run();
    assert!(common::insert_item_enabled(&mut harness, "Box"));
    assert!(!common::insert_item_enabled(&mut harness, "List item"), "not at the top of a page");
    let (mut harness, _log) = editor();
    harness.state_mut().open_document(Document::new(site()), None);
    harness.run();
    common::insert_item(&mut harness, "Box");
    assert_eq!(harness.state().document().open_page().unwrap().body.len(), 4, "after header, content and footer");
    assert_eq!(status(&harness), "Added: Box");
}

#[test]
fn move_out_of_a_list_item_is_disabled_and_alt_left_says_why() {
    let mut harness = open(&MENU_ITEM);
    open_menu(&mut harness, EDIT);
    assert!(!enabled(&harness, "Move Out"), "an item can't leave its list for a navigation landmark");
    assert!(enabled(&harness, "Duplicate"));
    assert!(enabled(&harness, "Delete"));
    close_menus(&mut harness);

    // The shortcut acts with the menu closed and tells the refusal.
    press(&mut harness, Key::F6);
    press(&mut harness, Key::F6);
    press(&mut harness, Key::Tab);
    assert_eq!(focused_role(&harness), Some((Role::TreeItem, "li Item".to_owned())), "the keyboard is on the selected row");
    let before = harness.state().document().site().clone();
    harness.key_press_modifiers(egui::Modifiers::ALT, Key::ArrowLeft);
    harness.run();
    assert_eq!(harness.state().document().site(), &before, "nothing changed");
    assert!(status(&harness).starts_with("Couldn't change the page:"), "{}", status(&harness));
    assert!(status(&harness).contains("list item"), "{}", status(&harness));
}

#[test]
fn the_tag_box_greys_a_list_for_a_paragraph_with_text_and_says_why() {
    let mut harness = open(&INTRO);
    harness.get_by_role_and_label(Role::ComboBox, "Tag").click();
    harness.run();
    // The list draws the rows in view: the wheel brings the list entries down into it.
    common::reveal_entry(&mut harness, "Tag", "Bulleted list");
    let list = harness.get_by_role_and_label(Role::ListBox, "Tag").get_by_role_and_label(Role::ListBoxOption, "Bulleted list");
    assert!(list.accesskit_node().is_disabled());
    let why = list.accesskit_node().description().unwrap_or_default();
    assert!(!why.is_empty(), "the refusal is the option's description");
    assert!(why.contains("text"), "it is the document's sentence: {why}");
    // The ones that fit are still there to choose, and so is the one it already is.
    assert!(
        !harness.get_by_role_and_label(Role::ListBox, "Tag").get_by_role_and_label(Role::ListBoxOption, "Heading 2").accesskit_node().is_disabled()
    );
    assert!(
        !harness.get_by_role_and_label(Role::ListBox, "Tag").get_by_role_and_label(Role::ListBoxOption, "Paragraph").accesskit_node().is_disabled()
    );
    // Esc closes the list; nothing changed.
    press(&mut harness, Key::Escape);
    assert_eq!(harness.state().document().open_page().unwrap().body[1].children[1].tag, Tag::P);
}

#[test]
fn the_answers_are_kept_until_the_document_changes_and_then_worked_out_again() {
    let mut harness = open(&EMPTY_LIST);
    open_menu(&mut harness, EDIT);
    assert!(enabled(&harness, "Move Up"), "the list has the section before it");
    close_menus(&mut harness);
    let runs = harness.state().fits_runs();
    assert!(runs >= 1);
    for _ in 0..5 {
        harness.run();
    }
    assert_eq!(harness.state().fits_runs(), runs, "frames alone don't work them out again");

    common::insert_item(&mut harness, "List item");
    assert!(harness.state().fits_runs() > runs, "an edit does");
    open_menu(&mut harness, EDIT);
    assert!(!enabled(&harness, "Move Up"), "the new item is the first in its list");
    close_menus(&mut harness);
}
