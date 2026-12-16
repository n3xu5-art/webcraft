//! WC-31: an empty page, an empty Backend area and an empty Problems list each say what to do first, in one line, with the key
//! that does it. The key is read from the keymap, so it is right per platform.

mod common;

use common::editor;
use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_edit::Command;
use webcraft_model::{Element, Tag};
use webcraft_ui::{App, CommandRef};

const EMPTY_PAGE: &str = "This page is empty: add the first element with Insert… (Ctrl+I)";
const EMPTY_BACKEND: &str = "The backend is empty: pick Collections or Flows in the list, then add the first one (Insert)";
const EMPTY_PROBLEMS: &str = "When you are ready, write the site out with Export… (Ctrl+E)";

/// A label's accessible text is real text in the tree (a role of its own, not colour or a drawing).
fn says(harness: &egui_kittest::Harness<'_, App>, line: &str) {
    let node = harness.get_by_label(line);
    assert!(matches!(node.accesskit_node().role(), Role::Label), "{line:?} is a text label in the tree");
}

fn add_heading(harness: &mut egui_kittest::Harness<'_, App>) {
    let heading = Element::new(Tag::Heading(1), "Title").with_text("Welcome");
    harness.state_mut().document_mut().apply(Command::Add { parent: vec![0], index: 0, element: heading }).unwrap();
    harness.run();
}

#[test]
fn an_empty_page_says_how_to_add_the_first_element_and_stops_when_it_has_one() {
    let (mut harness, _log) = editor();
    says(&harness, EMPTY_PAGE);
    add_heading(&mut harness);
    assert!(harness.query_by_label(EMPTY_PAGE).is_none(), "a page with content has no hint");
}

#[test]
fn an_empty_backend_says_how_to_add_the_first_thing_and_stops_when_it_has_one() {
    let (mut harness, _log) = editor();
    harness.set_size(egui::vec2(1500.0, 1100.0));
    let ctx = harness.ctx.clone();
    harness.state_mut().run_command(&ctx, &CommandRef::new("view.backend"));
    harness.run_steps(4);
    says(&harness, EMPTY_BACKEND);
    let collection = webcraft_model::Collection { name: "notes".into(), fields: Vec::new(), shown_to: None };
    harness.state_mut().document_mut().apply(Command::AddCollection { collection }).unwrap();
    harness.run_steps(2);
    assert!(harness.query_by_label(EMPTY_BACKEND).is_none(), "a backend with something in it has no hint");
}

#[test]
fn an_empty_problems_list_says_what_to_do_next() {
    let (mut harness, _log) = editor();
    // A new site has a main but no h1, so the list has a problem until the page has a heading.
    assert!(harness.query_by_label(EMPTY_PROBLEMS).is_none(), "a list with problems has no hint");
    add_heading(&mut harness);
    harness.get_by_label("No problems found.");
    says(&harness, EMPTY_PROBLEMS);
}
