//! Edit → Preferences…: the Agents section. Driven from the keyboard, with the accessibility check
//! on: what the dialog names, what it changes, and how it closes.

mod common;

use common::{editor, focused_role, press};
use craft_control::agents::WhenAppClosed;
use egui::Key;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_ui::{App, Prefs};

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
    common::fits_a_phone(&mut harness);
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

/// What the desktop does at start when nobody has answered yet: WebCraft's own defaults (agents off)
/// and the question. A plain `editor()` is also how the web build starts, and it never asks.
fn first_run(harness: &mut Harness<'_, App>) {
    let prefs = Prefs::default();
    assert!(!prefs.agents.allow_agent_control && !prefs.agents_asked);
    harness.state_mut().set_agent_settings(prefs.agents);
    harness.state_mut().consider_agents_question(false);
    harness.run();
}

#[test]
fn the_question_appears_on_a_fresh_start_and_enter_is_no_and_it_does_not_come_back() {
    let (mut harness, _log) = editor();
    assert!(
        harness.query_by_role_and_label(Role::Dialog, "Let AI agents use WebCraft?").is_none(),
        "until the desktop asks, and on the web build, there is no question"
    );
    first_run(&mut harness);
    harness.get_by_role_and_label(Role::Dialog, "Let AI agents use WebCraft?");
    harness.get_by_label("Agents connect only from this computer. You can change this later in Preferences.");
    assert_eq!(focused_role(&harness), Some((Role::Button, "No".to_owned())), "No is the default and has the keyboard");
    press(&mut harness, Key::Enter);
    assert!(harness.query_by_role_and_label(Role::Dialog, "Let AI agents use WebCraft?").is_none());
    assert!(!harness.state().agent_settings().allow_agent_control, "No leaves the control server with nothing to listen for");
    assert!(harness.state().agents_asked());
    let change = harness.state_mut().take_agent_settings_change().expect("the answer is saved the way a Preferences change is");
    assert!(!change.allow_agent_control);
    assert!(harness.state_mut().take_agent_settings_change().is_none(), "once");

    let (mut again, _log) = editor();
    again.state_mut().set_agent_settings(change);
    again.state_mut().consider_agents_question(true);
    again.run();
    assert!(again.query_by_role(Role::Dialog).is_none(), "a saved answer is not asked again");
    assert!(!again.state().dialog_open());
}

#[test]
fn escape_is_no_and_the_keyboard_returns_to_the_pages() {
    let (mut harness, _log) = editor();
    first_run(&mut harness);
    assert_eq!(focused_role(&harness), Some((Role::Button, "No".to_owned())), "the dialog takes the keyboard");
    press(&mut harness, Key::Escape);
    assert!(!harness.state().dialog_open());
    assert!(!harness.state().agent_settings().allow_agent_control);
    assert!(harness.state().agents_asked());
    let (_, name) = focused_role(&harness).expect("the keyboard went back to the pages");
    assert!(name.contains("Home"), "the Pages list, on the open page: {name}");
}

#[test]
fn yes_then_no_round_trips_through_preferences() {
    let (mut harness, _log) = editor();
    first_run(&mut harness);
    harness.get_by_role_and_label(Role::Button, "Yes, on this computer only").click();
    harness.run();
    assert!(harness.state().agent_settings().allow_agent_control);
    assert!(harness.state().agents_asked());
    let yes = harness.state_mut().take_agent_settings_change().expect("Yes is a change");
    assert!(yes.allow_agent_control);

    open_preferences(&mut harness);
    let allow = harness.get_by_role_and_label(Role::CheckBox, "Let agents use this window");
    assert_eq!(allow.accesskit_node().toggled(), Some(egui::accesskit::Toggled::True), "Preferences shows the Yes");
    press(&mut harness, Key::Space);
    assert!(!harness.state().agent_settings().allow_agent_control);
    let no = harness.state_mut().take_agent_settings_change().expect("turning it off in Preferences is a change");
    assert!(!no.allow_agent_control);
}

#[test]
fn the_language_box_follows_the_system_until_another_is_chosen_and_the_choice_is_a_change() {
    let (mut harness, _log) = editor();
    assert_eq!(harness.state().language(), "auto");
    harness.state_mut().set_language("auto");
    assert!(harness.state_mut().take_language_change().is_none(), "set at start-up, not chosen");
    open_preferences(&mut harness);
    let combo = harness.get_by_role_and_label(Role::ComboBox, "Language");
    assert_eq!(combo.accesskit_node().value().as_deref(), Some("Same as the system"));
    combo.click();
    harness.run();
    // With no catalogs embedded, English is the one language besides the system's.
    harness.get_by_label("English").click();
    harness.run();
    assert_eq!(harness.state().language(), "en");
    assert_eq!(harness.state_mut().take_language_change().as_deref(), Some("en"));
    assert!(harness.state_mut().take_language_change().is_none(), "once");
    assert_eq!(webcraft_ui::tr("Preferences"), "Preferences");
    harness.state_mut().set_language("auto");
}

#[test]
fn the_language_is_kept_and_defaults_to_the_systems() {
    assert_eq!(Prefs::default().language, "auto");
    let old: Prefs = serde_json::from_str(r#"{ "simple": true }"#).expect("reads");
    assert_eq!(old.language, "auto", "settings saved before the choice existed follow the system");
}
