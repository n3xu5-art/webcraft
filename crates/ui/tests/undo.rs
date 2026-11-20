//! Undo and redo: from the keyboard and from the Edit menu, and what the menu items say.

mod common;

use common::{editor, press, press_with};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_edit::Command;
use webcraft_ui::App;

fn rename(harness: &mut Harness<'_, App>, name: &str) {
    harness.state_mut().document_mut().apply(Command::SetName { path: vec![0], name: name.into(), group: None }).unwrap();
    harness.run();
}

fn name(harness: &Harness<'_, App>) -> String {
    harness.state().document().site().pages[0].body[0].name.clone()
}

/// Opens the Edit menu from the keyboard (F10, Right, Down) and says whether Undo and Redo can be
/// chosen. Leaves the menu with Esc.
fn edit_menu_enabled(harness: &mut Harness<'_, App>) -> (bool, bool) {
    press(harness, Key::F10);
    press(harness, Key::ArrowRight);
    press(harness, Key::ArrowDown);
    let enabled = |harness: &Harness<'_, App>, label: &str| !harness.get_by_role_and_label(Role::MenuItem, label).accesskit_node().is_disabled();
    let state = (enabled(harness, "Undo"), enabled(harness, "Redo"));
    press(harness, Key::Escape);
    press(harness, Key::Escape);
    state
}

#[test]
fn the_undo_item_is_disabled_on_a_fresh_document() {
    let (mut harness, _log) = editor();
    assert_eq!(edit_menu_enabled(&mut harness), (false, false));
    rename(&mut harness, "Content");
    assert_eq!(edit_menu_enabled(&mut harness), (true, false));
}

#[test]
fn ctrl_z_undoes_a_command_and_ctrl_shift_z_redoes_it() {
    let (mut harness, _log) = editor();
    let before = harness.state().document().site().clone();
    rename(&mut harness, "Content");
    let after = harness.state().document().site().clone();
    let revision = harness.state().document().revision();
    assert_ne!(before, after);

    press_with(&mut harness, Modifiers::CTRL, Key::Z);
    assert_ne!(harness.state().document().revision(), revision, "the revision moves");
    assert_eq!(harness.state().document().site(), &before, "the site is as it was");
    assert_eq!(harness.state().status(), "Undone.");
    assert_eq!(edit_menu_enabled(&mut harness), (false, true), "now there is only a redo");

    press_with(&mut harness, Modifiers::CTRL | Modifiers::SHIFT, Key::Z);
    assert_eq!(harness.state().document().site(), &after);
    assert_eq!(harness.state().status(), "Redone.");
    press_with(&mut harness, Modifiers::CTRL, Key::Z);
    press_with(&mut harness, Modifiers::CTRL, Key::Y);
    assert_eq!(harness.state().document().site(), &after, "Ctrl+Y redoes as well");
}

#[test]
fn undo_with_nothing_to_undo_says_so() {
    let (mut harness, _log) = editor();
    press_with(&mut harness, Modifiers::CTRL, Key::Z);
    assert_eq!(harness.state().status(), "Nothing to undo.");
    assert!(!harness.state().is_edited());
}

#[test]
fn the_edit_menu_runs_undo_from_the_keyboard() {
    let (mut harness, _log) = editor();
    rename(&mut harness, "Content");
    press(&mut harness, Key::F10);
    press(&mut harness, Key::ArrowRight);
    // Opening the menu with Down puts the keyboard on its first enabled item, Undo. (Edit has another
    // enabled item now, Preferences…, so a second Down would move on to it; the accessibility tree
    // shows the item a frame after the menu has it, so what is asserted is what Enter then does.)
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::Enter);
    assert_eq!(harness.state().status(), "Undone.");
    assert_eq!(name(&harness), "");
}

#[test]
fn shortcuts_wait_while_a_menu_is_open() {
    let (mut harness, _log) = editor();
    rename(&mut harness, "Content");
    press(&mut harness, Key::F10);
    press(&mut harness, Key::ArrowDown);
    press_with(&mut harness, Modifiers::CTRL, Key::Z);
    assert_eq!(name(&harness), "Content", "the open menu holds the keys");
}
