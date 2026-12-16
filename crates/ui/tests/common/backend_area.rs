//! The Backend area by keyboard: open a site with the keyboard in the Backend list, read the list,
//! move along it and fill in the inspector's fields. Shared by the sign-in, services and sealing tests.

use std::path::PathBuf;

use egui::Key;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_edit::Document;
use webcraft_model::{Backend, Site};
use webcraft_ui::{App, CommandRef};

use super::{editor, focused_role, press};

/// The site in `docs/examples/<name>`.
pub fn example(name: &str) -> Site {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples").join(name);
    Document::open_json(&std::fs::read_to_string(path).expect("the example")).expect("opens").site().clone()
}

/// `site` in an editor of this size, with the Backend area open and a Tab pressed into its list.
pub fn open_backend(site: Site, size: egui::Vec2) -> Harness<'static, App> {
    let (mut harness, _log) = editor();
    harness.set_size(size);
    harness.state_mut().open_document(Document::new(site), None);
    harness.run();
    let ctx = harness.ctx.clone();
    harness.state_mut().run_command(&ctx, &CommandRef::new("view.backend"));
    harness.run_steps(4);
    press(&mut harness, Key::Tab);
    harness
}

pub fn status(harness: &Harness<'_, App>) -> String {
    harness.state().status().to_owned()
}

pub fn backend(harness: &Harness<'_, App>) -> Backend {
    harness.state().document().site().backend.clone()
}

/// The Backend list's rows: each one's label and whether it is selected.
pub fn rows(harness: &Harness<'_, App>) -> Vec<(String, bool)> {
    harness
        .get_by_role_and_label(Role::Tree, "Backend list")
        .children_recursive()
        .filter(|n| n.accesskit_node().role() == Role::TreeItem)
        .map(|n| (n.accesskit_node().label().unwrap_or_default(), n.accesskit_node().is_selected().unwrap_or(false)))
        .collect()
}

pub fn selected(harness: &Harness<'_, App>) -> Option<String> {
    rows(harness).into_iter().find(|r| r.1).map(|r| r.0)
}

pub fn in_list(harness: &Harness<'_, App>) -> bool {
    match focused_role(harness) {
        Some((Role::Tree, name)) => name == "Backend list",
        Some((Role::TreeItem, name)) => rows(harness).iter().any(|r| r.0 == name),
        _ => false,
    }
}

/// Moves the list's selection to the row whose words start with `name`, by arrow keys.
pub fn walk_to_named(harness: &mut Harness<'_, App>, name: &str) {
    press(harness, Key::Home);
    for _ in 0..80 {
        if selected(harness).is_some_and(|s| s == name || s.starts_with(&format!("{name}:")) || s.starts_with(&format!("{name},"))) {
            return;
        }
        press(harness, Key::ArrowDown);
    }
    panic!("never reached {name:?}: {:?}", rows(harness));
}

/// Replaces the text of the focused field with `text`, by keys.
pub fn type_over(harness: &mut Harness<'_, App>, role: Role, label: &str, text: &str) {
    assert_eq!(focused_role(harness), Some((role, label.to_owned())), "the keyboard is in the field");
    press(harness, Key::End);
    for _ in 0..harness.get_by_role_and_label(role, label).value().unwrap_or_default().chars().count() {
        press(harness, Key::Backspace);
    }
    harness.get_by_role_and_label(role, label).type_text(text);
    harness.run();
}

/// Tabs to the control, at most `tabs` times. A change redraws the form, and the keyboard may be
/// somewhere else when it does: the control is then given it, as the accessibility tree's own
/// Focus action does, and the keys that follow are the person's.
pub fn tab_to(harness: &mut Harness<'_, App>, role: Role, label: &str, tabs: usize) {
    for _ in 0..tabs {
        if focused_role(harness) == Some((role, label.to_owned())) {
            return;
        }
        press(harness, Key::Tab);
    }
    harness.get_by_role_and_label(role, label).focus();
    harness.run();
    assert_eq!(focused_role(harness), Some((role, label.to_owned())));
}
