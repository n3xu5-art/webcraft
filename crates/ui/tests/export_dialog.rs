//! File → Export…: the format is chosen first, from the keyboard, with the accessibility check on;
//! then the folder is asked for and the site is written in that format.

mod common;

use std::path::PathBuf;

use common::slice::slice_site;
use common::{editor, focused_role, press, press_with};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_ui::{Answer, Styles, Target};

#[test]
fn export_opens_a_dialog_with_a_choice_of_formats_and_a_sentence_each() {
    let (mut harness, log) = editor();
    press_with(&mut harness, Modifiers::CTRL, Key::E);
    assert!(harness.state().dialog_open());
    harness.get_by_role_and_label(Role::Dialog, "Export");
    harness.get_by_role_and_label(Role::RadioGroup, "Write the site as:");
    for name in [
        "Plain HTML and CSS",
        "Nunjucks templates (.njk)",
        "Go templates with content files",
        "Liquid templates with front matter",
        "Astro components (.astro)",
        "Jinja-style templates for Rust",
        "JSX components (.jsx)",
        "Solid JSX components (.jsx)",
        "Vue single-file components (.vue)",
        "Svelte components (.svelte)",
        "Web Components (custom elements)",
    ] {
        harness.get_by_role_and_label(Role::RadioButton, name);
    }
    assert!(harness.query_by_label_contains("Builds with Eleventy").is_some(), "each choice says what it writes");
    for tool in ["React", "Solid", "Vue", "Svelte"] {
        assert!(harness.query_by_label_contains(&format!("Builds with {tool}.")).is_some(), "{tool}");
    }
    assert!(harness.query_by_label_contains("Needs no build.").is_some());
    // The first control has the keyboard, named by its visible label, and the plain files are chosen.
    assert_eq!(focused_role(&harness), Some((Role::RadioButton, "Plain HTML and CSS".to_owned())));
    let plain = harness.get_by_role_and_label(Role::RadioButton, "Plain HTML and CSS");
    assert_eq!(plain.accesskit_node().toggled(), Some(egui::accesskit::Toggled::True));
    assert!(log.borrow().asks.is_empty(), "no folder is asked for yet");
}

#[test]
fn a_chosen_format_is_the_one_written_into_the_chosen_folder() {
    let (mut harness, log) = editor();
    harness.state_mut().open_document(webcraft_edit::Document::new(slice_site()), None);
    harness.run();
    log.borrow_mut().answer("export_folder", Answer::Path(PathBuf::from("/out/hugo")));
    press_with(&mut harness, Modifiers::CTRL, Key::E);
    harness.get_by_role_and_label(Role::RadioButton, "Go templates with content files").click();
    harness.run();
    let hugo = harness.get_by_role_and_label(Role::RadioButton, "Go templates with content files");
    assert_eq!(hugo.accesskit_node().toggled(), Some(egui::accesskit::Toggled::True), "the choice is a state of the control");
    harness.get_by_role_and_label(Role::Button, "Choose folder…").click();
    harness.run_steps(3);
    assert_eq!(log.borrow().asks, ["export_folder"]);
    assert_eq!(log.borrow().targets, [Target::Hugo]);
    assert_eq!(log.borrow().styles, [Styles::Plain], "plain classes unless Tailwind is chosen");
    assert_eq!(log.borrow().exports, [PathBuf::from("/out/hugo")]);
    assert!(!harness.state().dialog_open());
    assert!(log.borrow().told[0].ends_with(" files written"), "{:?}", log.borrow().told);
}

#[test]
fn the_classes_are_chosen_beside_the_format_and_the_choice_is_what_is_written() {
    let (mut harness, log) = editor();
    harness.state_mut().open_document(webcraft_edit::Document::new(slice_site()), None);
    harness.run();
    log.borrow_mut().answer("export_folder", Answer::Path(PathBuf::from("/out/tw")));
    press_with(&mut harness, Modifiers::CTRL, Key::E);
    harness.get_by_role_and_label(Role::RadioGroup, "Write the classes as:");
    let plain = harness.get_by_role_and_label(Role::RadioButton, "Semantic classes and a stylesheet");
    assert_eq!(plain.accesskit_node().toggled(), Some(egui::accesskit::Toggled::True), "plain classes are the default");
    assert!(harness.query_by_label_contains("one stylesheet holds the rules").is_some(), "the choice says what it writes");
    harness.get_by_role_and_label(Role::RadioButton, "Utility classes").click();
    harness.run();
    assert!(harness.query_by_label_contains("Builds with Tailwind CSS").is_some(), "and says it again when it changes");
    let tailwind = harness.get_by_role_and_label(Role::RadioButton, "Utility classes");
    assert_eq!(tailwind.accesskit_node().toggled(), Some(egui::accesskit::Toggled::True));
    harness.get_by_role_and_label(Role::RadioButton, "Vue single-file components (.vue)").click();
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Choose folder…").click();
    harness.run_steps(3);
    assert_eq!(log.borrow().targets, [Target::Vue]);
    assert_eq!(log.borrow().styles, [Styles::Tailwind]);
    assert_eq!(log.borrow().exports, [PathBuf::from("/out/tw")]);
}

#[test]
fn escape_and_cancel_close_the_dialog_and_write_nothing() {
    let (mut harness, log) = editor();
    press_with(&mut harness, Modifiers::CTRL, Key::E);
    press(&mut harness, Key::Escape);
    assert!(!harness.state().dialog_open());
    assert_eq!(harness.state().status(), "Cancelled.");
    press_with(&mut harness, Modifiers::CTRL, Key::E);
    harness.get_by_role_and_label(Role::Button, "Cancel").click();
    harness.run();
    assert!(!harness.state().dialog_open());
    assert!(log.borrow().asks.is_empty());
    assert!(log.borrow().exports.is_empty());
}
