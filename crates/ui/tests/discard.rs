//! The question about unsaved changes drawn in the editor's own window (the web build's), driven by keyboard.

mod common;

use std::path::PathBuf;

use common::{editor, focused_role, has, press, press_with};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::Harness;
use webcraft_edit::Command;
use webcraft_ui::{Answer, App};

fn asking() -> (Harness<'static, App>, std::rc::Rc<std::cell::RefCell<common::Log>>) {
    let (mut harness, log) = editor();
    log.borrow_mut().in_window = true;
    harness.state_mut().document_mut().apply(Command::SetName { path: vec![0], name: "Content".into(), group: None }).unwrap();
    harness.run();
    // New on unsaved changes: the question comes up and nothing has happened yet.
    press_with(&mut harness, Modifiers::CTRL, Key::N);
    harness.run_steps(3);
    (harness, log)
}

fn content_name(harness: &Harness<'_, App>) -> String {
    harness.state().document().site().pages[0].body[0].name.clone()
}

#[test]
fn the_question_is_a_modal_dialog_that_takes_the_keyboard_with_save_as_the_default() {
    let (mut harness, log) = asking();
    assert!(harness.state().dialog_open());
    assert!(has(&harness, Role::Dialog, "Unsaved changes"));
    common::fits_a_phone(&mut harness);
    assert_eq!(focused_role(&harness), Some((Role::Button, "Save".to_owned())));
    assert!(has(&harness, Role::Button, "Don't save") && has(&harness, Role::Button, "Cancel"));
    assert_eq!(log.borrow().asks, ["confirm_discard"]);
    assert_eq!(content_name(&harness), "Content", "nothing happens before the person chooses");
    assert!(log.borrow().written.is_empty());
}

#[test]
fn enter_chooses_save_which_asks_where_and_then_goes_on() {
    let (mut harness, log) = asking();
    log.borrow_mut().answer("save_as", Answer::Path(PathBuf::from("/out/site.webcraft")));
    press(&mut harness, Key::Enter);
    harness.run_steps(5);
    assert_eq!(log.borrow().written.len(), 1, "saved");
    assert_eq!(content_name(&harness), "", "then New ran");
    assert!(!harness.state().dialog_open());
}

#[test]
fn tab_to_dont_save_and_enter_goes_on_without_writing() {
    let (mut harness, log) = asking();
    press(&mut harness, Key::Tab);
    assert_eq!(focused_role(&harness), Some((Role::Button, "Don't save".to_owned())));
    press(&mut harness, Key::Enter);
    harness.run_steps(4);
    assert!(log.borrow().written.is_empty());
    assert_eq!(content_name(&harness), "");
    assert!(!harness.state().dialog_open());
    assert!(!has(&harness, Role::Dialog, "Unsaved changes"));
}

#[test]
fn escape_cancels_and_leaves_the_document_and_the_keyboard_where_they_were() {
    let (mut harness, log) = asking();
    press(&mut harness, Key::Escape);
    harness.run_steps(4);
    assert!(log.borrow().written.is_empty());
    assert_eq!(content_name(&harness), "Content");
    assert!(harness.state().is_edited(), "still unsaved");
    assert!(!harness.state().dialog_open());
    assert!(!has(&harness, Role::Dialog, "Unsaved changes"));
    let focus = focused_role(&harness);
    assert!(focus.as_ref().is_some_and(|(_, name)| name != "Save" && name != "Cancel"), "the keyboard is back in the editor: {focus:?}");
}

#[test]
fn tabbing_to_cancel_and_pressing_enter_cancels_too() {
    let (mut harness, _log) = asking();
    press(&mut harness, Key::Tab);
    press(&mut harness, Key::Tab);
    assert_eq!(focused_role(&harness), Some((Role::Button, "Cancel".to_owned())));
    press(&mut harness, Key::Enter);
    harness.run_steps(4);
    assert_eq!(content_name(&harness), "Content");
    assert!(!harness.state().dialog_open());
}

#[test]
fn a_platform_that_asks_for_itself_gets_no_dialog() {
    let (mut harness, log) = editor();
    harness.state_mut().document_mut().apply(Command::SetName { path: vec![0], name: "Content".into(), group: None }).unwrap();
    harness.run();
    log.borrow_mut().answer("confirm_discard", Answer::Choice(webcraft_ui::Choice::Cancel));
    press_with(&mut harness, Modifiers::CTRL, Key::N);
    harness.run_steps(3);
    assert!(!has(&harness, Role::Dialog, "Unsaved changes"));
}
