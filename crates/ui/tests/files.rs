//! New, Open, Save, Export and the window title, through `Files`.

mod common;

use std::path::PathBuf;

use common::slice::slice_site;
use common::{editor, press, press_with};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_edit::Command;
use webcraft_ui::{Answer, Choice};

fn edit(harness: &mut egui_kittest::Harness<'_, webcraft_ui::App>) {
    harness.state_mut().document_mut().apply(Command::SetName { path: vec![0], name: "Content".into(), group: None }).unwrap();
    harness.run();
}

/// Opens the File menu from the keyboard and moves down to the item `steps` below the first.
fn file_menu_item(harness: &mut egui_kittest::Harness<'_, webcraft_ui::App>, steps: usize) {
    press(harness, Key::F10);
    // the bar's Down opens the menu with its first item lit
    press(harness, Key::ArrowDown);
    for _ in 0..steps {
        press(harness, Key::ArrowDown);
    }
}

#[test]
fn file_open_from_the_keyboard_asks_open_and_the_answer_loads_the_site() {
    let (mut harness, log) = editor();
    let path = PathBuf::from("/sites/slice.webcraft");
    log.borrow_mut().files.insert(path.clone(), webcraft_model::file::to_json(&slice_site()).unwrap());
    log.borrow_mut().answer("open", Answer::Path(path.clone()));

    // F10 puts the keyboard on the bar, Down opens File and lights New, and Down again lights Open…
    file_menu_item(&mut harness, 1);
    let open = harness.get_by_role_and_label(Role::MenuItem, "Open…");
    assert!(open.accesskit_node().is_focused(), "Open… has the keyboard");
    press(&mut harness, Key::Enter);
    harness.run_steps(3);

    assert_eq!(log.borrow().asks, ["open"]);
    assert_eq!(harness.state().document().site(), &slice_site());
    assert_eq!(harness.state().path(), Some(path.as_path()));
    assert!(!harness.state().is_edited());
    harness.get_by_role_and_label(Role::ListBoxOption, "Home (index)");
    harness.get_by_role_and_label(Role::ListBoxOption, "About (about)");
    assert_eq!(harness.state().recent(), ["/sites/slice.webcraft"]);
    assert!(harness.state().status().starts_with("Opened"), "the status line says so: {}", harness.state().status());
}

#[test]
fn a_file_that_cannot_be_read_is_told_as_a_sentence() {
    let (mut harness, log) = editor();
    log.borrow_mut().answer("open", Answer::Path(PathBuf::from("/missing.webcraft")));
    press_with(&mut harness, Modifiers::CTRL, Key::O);
    harness.run_steps(3);
    assert_eq!(log.borrow().told, ["Couldn't open /missing.webcraft: no such file"]);
    assert_eq!(harness.state().document().site().name, "Untitled", "the document is as it was");
}

#[test]
fn new_on_a_dirty_document_asks_to_discard_and_cancel_leaves_it_as_it_was() {
    let (mut harness, log) = editor();
    edit(&mut harness);
    let before = harness.state().document().site().clone();
    let revision = harness.state().document().revision();
    assert!(harness.state().is_edited());
    log.borrow_mut().answer("confirm_discard", Answer::Choice(Choice::Cancel));

    press_with(&mut harness, Modifiers::CTRL, Key::N);
    harness.run_steps(3);

    assert_eq!(log.borrow().asks, ["confirm_discard"]);
    assert_eq!(log.borrow().details, ["Untitled"]);
    assert_eq!(harness.state().document().site(), &before);
    assert_eq!(harness.state().document().revision(), revision);
    assert!(harness.state().is_edited(), "still unsaved");
    assert!(!harness.state().dialog_open(), "nothing is left waiting");
}

#[test]
fn new_on_a_clean_document_asks_nothing_and_dont_save_starts_over() {
    let (mut harness, log) = editor();
    press_with(&mut harness, Modifiers::CTRL, Key::N);
    harness.run_steps(2);
    assert!(log.borrow().asks.is_empty(), "nothing to lose, nothing to ask");

    edit(&mut harness);
    log.borrow_mut().answer("confirm_discard", Answer::Choice(Choice::DontSave));
    press_with(&mut harness, Modifiers::CTRL, Key::N);
    harness.run_steps(3);
    assert_eq!(harness.state().document().site().pages[0].body[0].name, "");
    assert!(!harness.state().is_edited());
    assert_eq!(log.borrow().written.len(), 0, "Don't save writes nothing");
}

#[test]
fn save_in_the_confirm_question_asks_where_then_writes_then_goes_on() {
    let (mut harness, log) = editor();
    edit(&mut harness);
    log.borrow_mut().answer("confirm_discard", Answer::Choice(Choice::Save));
    log.borrow_mut().answer("save_as", Answer::Path(PathBuf::from("/out/site.webcraft")));
    press_with(&mut harness, Modifiers::CTRL, Key::N);
    harness.run_steps(5);
    assert_eq!(log.borrow().asks, ["confirm_discard", "save_as"]);
    assert_eq!(log.borrow().details[1], "Untitled.webcraft");
    let written = log.borrow().written.clone();
    assert_eq!(written.len(), 1);
    assert_eq!(written[0].0, PathBuf::from("/out/site.webcraft"));
    let saved = webcraft_model::file::from_json(&written[0].1).unwrap();
    assert_eq!(saved.pages[0].body[0].name, "Content");
    assert_eq!(harness.state().document().site().pages[0].body[0].name, "", "then New ran");
    assert_eq!(harness.state().path(), None);
}

#[test]
fn save_writes_to_the_path_and_a_failed_write_leaves_the_document_edited() {
    let (mut harness, log) = editor();
    log.borrow_mut().answer("save_as", Answer::Path(PathBuf::from("/out/a.webcraft")));
    press_with(&mut harness, Modifiers::CTRL, Key::S);
    harness.run_steps(3);
    assert_eq!(log.borrow().asks, ["save_as"]);
    assert_eq!(log.borrow().written.len(), 1);

    edit(&mut harness);
    log.borrow_mut().write_fails = Some("disk full".into());
    press_with(&mut harness, Modifiers::CTRL, Key::S);
    harness.run_steps(2);
    assert_eq!(log.borrow().asks, ["save_as"], "the path is known, so nothing is asked");
    assert_eq!(log.borrow().told, ["Couldn't save /out/a.webcraft: disk full"]);
    assert!(harness.state().is_edited(), "nothing was written, so the changes are still unsaved");
    assert!(harness.state().title().contains("(edited)"));

    log.borrow_mut().write_fails = None;
    press_with(&mut harness, Modifiers::CTRL, Key::S);
    harness.run_steps(2);
    assert!(!harness.state().is_edited());
}

#[test]
fn export_of_the_slice_site_writes_once_and_tells_three_files_written() {
    let (mut harness, log) = editor();
    harness.state_mut().open_document(webcraft_edit::Document::new(slice_site()), None);
    harness.run();
    log.borrow_mut().answer("export_folder", Answer::Path(PathBuf::from("/out/site")));
    press_with(&mut harness, Modifiers::CTRL, Key::E);
    assert!(log.borrow().asks.is_empty(), "the format is chosen before the folder is asked for");
    harness.get_by_role_and_label(Role::Button, "Next").click();
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Choose folder…").click();
    harness.run_steps(3);
    assert_eq!(log.borrow().asks, ["export_folder"]);
    assert_eq!(log.borrow().exports, [PathBuf::from("/out/site")], "write_site is called once");
    assert_eq!(log.borrow().targets, [webcraft_ui::Target::Html], "plain files unless another format is chosen");
    assert_eq!(log.borrow().told, ["3 files written"]);
    assert_eq!(harness.state().status(), "3 files written");
}

#[test]
fn export_lists_the_problems_as_warnings_and_still_writes() {
    let (mut harness, log) = editor();
    log.borrow_mut().answer("export_folder", Answer::Path(PathBuf::from("/out/site")));
    press_with(&mut harness, Modifiers::CTRL, Key::E);
    harness.get_by_role_and_label(Role::Button, "Next").click();
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Choose folder…").click();
    harness.run_steps(3);
    let told = log.borrow().told.clone();
    assert_eq!(told.len(), 1);
    assert!(told[0].starts_with("2 files written. Warnings:\n- "), "{}", told[0]);
    assert!(told[0].contains("has no h1 heading"), "{}", told[0]);
}

#[test]
fn the_window_title_names_the_site_and_marks_unsaved_changes() {
    let (mut harness, _log) = editor();
    assert_eq!(harness.state().title(), "Untitled — WebCraft");
    edit(&mut harness);
    assert_eq!(harness.state().title(), "Untitled (edited) — WebCraft");
}
