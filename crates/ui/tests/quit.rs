//! Quitting and closing the window with unsaved changes.

mod common;

use common::editor;
use egui::{Event, Key, Modifiers, ViewportCommand, ViewportEvent, ViewportId};
use egui_kittest::Harness;
use webcraft_edit::Command;
use webcraft_ui::{Answer, App, Choice};

fn commands(harness: &Harness<'_, App>) -> Vec<ViewportCommand> {
    harness.output().viewport_output.get(&ViewportId::ROOT).map(|v| v.commands.clone()).unwrap_or_default()
}

/// Presses Ctrl+Q in one frame of its own, so that what that frame asked for can be read from
/// the output.
fn quit_chord(harness: &mut Harness<'_, App>) {
    let key = Event::Key { key: Key::Q, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::CTRL };
    harness.input_mut().events.push(key);
    harness.step();
}

/// Lets go of Q: a key that is still down would make the next press a repeat.
fn release_quit_key(harness: &mut Harness<'_, App>) {
    let key = Event::Key { key: Key::Q, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::CTRL };
    harness.input_mut().events.push(key);
    harness.step();
}

fn edit(harness: &mut Harness<'_, App>) {
    harness.state_mut().document_mut().apply(Command::SetName { path: vec![0], name: "Content".into(), group: None }).unwrap();
    harness.run();
}

#[test]
fn closing_the_window_with_unsaved_changes_is_cancelled_and_asks() {
    let (mut harness, log) = editor();
    edit(&mut harness);
    harness.input_mut().viewports.entry(ViewportId::ROOT).or_default().events.push(ViewportEvent::Close);
    harness.step();
    assert!(commands(&harness).contains(&ViewportCommand::CancelClose));
    assert_eq!(log.borrow().asks, ["confirm_discard"]);
    // Asking again before the answer comes does not ask twice.
    harness.input_mut().viewports.entry(ViewportId::ROOT).or_default().events.push(ViewportEvent::Close);
    harness.step();
    assert_eq!(log.borrow().asks, ["confirm_discard"]);
}

#[test]
fn closing_a_clean_window_is_left_alone() {
    let (mut harness, log) = editor();
    harness.input_mut().viewports.entry(ViewportId::ROOT).or_default().events.push(ViewportEvent::Close);
    harness.step();
    assert!(!commands(&harness).contains(&ViewportCommand::CancelClose));
    assert!(log.borrow().asks.is_empty());
}

#[test]
fn quit_with_unsaved_changes_closes_only_after_dont_save() {
    let (mut harness, log) = editor();
    edit(&mut harness);
    log.borrow_mut().answer("confirm_discard", Answer::Choice(Choice::Cancel));
    quit_chord(&mut harness);
    assert_eq!(log.borrow().asks, ["confirm_discard"]);
    harness.step(); // the answer arrives
    assert!(!commands(&harness).contains(&ViewportCommand::Close), "Cancel keeps the window");

    release_quit_key(&mut harness);
    log.borrow_mut().answer("confirm_discard", Answer::Choice(Choice::DontSave));
    quit_chord(&mut harness);
    assert_eq!(log.borrow().asks, ["confirm_discard", "confirm_discard"]);
    harness.step(); // the answer arrives: Don't save
    assert!(commands(&harness).contains(&ViewportCommand::Close), "Don't save closes");
}

#[test]
fn quit_with_nothing_unsaved_closes_at_once() {
    let (mut harness, log) = editor();
    quit_chord(&mut harness);
    assert!(log.borrow().asks.is_empty());
    assert!(commands(&harness).contains(&ViewportCommand::Close));
}
