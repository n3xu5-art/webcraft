//! Edit → Preferences…: the Agents section. Driven from the keyboard, with the accessibility check
//! on: what the dialog names, what it changes, and how it closes.

mod common;

use common::{editor, focused_role, press};
use craft_control::agents::WhenAppClosed;
use egui::Key;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_ui::App;

const EDIT: usize = 1;

/// Opens Edit → Preferences… from the keyboard: F10, Right, Down to the Edit menu, then the item.
fn open_preferences(harness: &mut Harness<'_, App>) {
    press(harness, Key::F10);
    for _ in 0..EDIT {
        press(harness, Key::ArrowRight);
    }
    press(harness, Key::ArrowDown);
    harness.get_by_role_and_label(Role::MenuItem, "Preferences…").click();
    harness.run();
}

#[test]
fn preferences_is_in_the_edit_menu_and_opens_a_dialog_with_the_agents_section() {
    let (mut harness, _log) = editor();
    open_preferences(&mut harness);
    assert!(harness.state().dialog_open());
    harness.get_by_role_and_label(Role::Dialog, "Preferences");
    assert!(harness.query_by_label("Agents").is_some());
    // The first control has the keyboard, named by its visible label.
    assert_eq!(focused_role(&harness), Some((Role::CheckBox, "Let agents use this window".to_owned())));
}

#[test]
fn letting_agents_in_and_the_closed_app_choice_are_changes_the_app_can_take() {
    let (mut harness, _log) = editor();
    assert!(harness.state().agent_settings().allow_agent_control, "agents may use the window until the person says otherwise");
    assert_eq!(harness.state().agent_settings().when_app_closed, WhenAppClosed::Launch);
    assert!(harness.state_mut().take_agent_settings_change().is_none());

    open_preferences(&mut harness);
    // Space toggles the focused check box.
    press(&mut harness, Key::Space);
    assert!(!harness.state().agent_settings().allow_agent_control);
    let change = harness.state_mut().take_agent_settings_change().expect("the app is told");
    assert!(!change.allow_agent_control);
    assert!(harness.state_mut().take_agent_settings_change().is_none(), "once");
    assert_eq!(harness.state().status(), "Agents may not use this window.");

    harness.get_by_role_and_label(Role::RadioButton, "Say that WebCraft is closed").click();
    harness.run();
    assert_eq!(harness.state_mut().take_agent_settings_change().expect("changed").when_app_closed, WhenAppClosed::Error);
    harness.get_by_role_and_label(Role::RadioButton, "Open WebCraft").click();
    harness.run();
    assert_eq!(harness.state().agent_settings().when_app_closed, WhenAppClosed::Launch);
    let radio = harness.get_by_role_and_label(Role::RadioButton, "Open WebCraft");
    assert_eq!(radio.accesskit_node().toggled(), Some(egui::accesskit::Toggled::True), "the choice is a state of the control");
    harness.get_by_role_and_label(Role::RadioGroup, "When WebCraft is closed and an agent asks for something:");
}

#[test]
fn there_is_no_folder_to_choose_until_files_come() {
    let (mut harness, _log) = editor();
    open_preferences(&mut harness);
    assert!(harness.query_by_label_contains("folder").is_none(), "the read and write folders wait for WC-11c");
    assert!(harness.query_by_label_contains("Folder").is_none());
}

#[test]
fn settings_set_at_start_up_are_not_a_change() {
    let (mut harness, _log) = editor();
    let mut saved = harness.state().agent_settings().clone();
    saved.allow_agent_control = false;
    harness.state_mut().set_agent_settings(saved.clone());
    assert!(harness.state_mut().take_agent_settings_change().is_none());
    assert_eq!(harness.state().agent_settings(), &saved);
}

#[test]
fn the_dialog_says_when_the_launchers_switch_is_off_and_not_when_it_is_on() {
    let (mut harness, _log) = editor();
    harness.state_mut().set_agents_switch(false);
    open_preferences(&mut harness);
    harness.get_by_label_contains("Agents can't connect yet");
    press(&mut harness, Key::Escape);
    harness.state_mut().set_agents_switch(true);
    open_preferences(&mut harness);
    assert!(harness.query_by_label_contains("Agents can't connect yet").is_none());
}

#[test]
fn escape_closes_it_and_gives_the_keyboard_back_to_the_pages() {
    let (mut harness, _log) = editor();
    open_preferences(&mut harness);
    press(&mut harness, Key::Escape);
    assert!(!harness.state().dialog_open());
    assert!(harness.query_by_role_and_label(Role::Dialog, "Preferences").is_none());
    assert_eq!(harness.state().status(), "Closed the preferences.");
    let (_, name) = focused_role(&harness).expect("something has the keyboard");
    assert!(name.contains("Home"), "the Pages list, on the open page: {name}");
}

#[test]
fn close_button_closes_it() {
    let (mut harness, _log) = editor();
    open_preferences(&mut harness);
    harness.get_by_role_and_label(Role::Button, "Close").click();
    harness.run();
    assert!(!harness.state().dialog_open());
}
