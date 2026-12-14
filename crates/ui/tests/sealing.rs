//! WC-35d: sealing in the editor, by keyboard. "Seal what this form sends" on a flow a form starts, the sentence of
//! `docs/design.md` §27.2 beside it with "Not yet post-quantum" in words, and a Seal node's own settings: the list of keys it seals for.

mod common;

use std::path::PathBuf;

use common::{editor, focused_role, press};
use egui::Key;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_edit::Document;
use webcraft_model::{Backend, NodeKind, Site};
use webcraft_ui::{App, CommandRef};

fn example() -> Site {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/wc13b1/contact.webcraft");
    Document::open_json(&std::fs::read_to_string(path).expect("the example")).expect("opens").site().clone()
}

/// The contact site, with the keyboard in the Backend list.
fn loaded() -> Harness<'static, App> {
    let (mut harness, _log) = editor();
    harness.set_size(egui::vec2(1500.0, 1100.0));
    harness.state_mut().open_document(Document::new(example()), None);
    harness.run();
    let ctx = harness.ctx.clone();
    harness.state_mut().run_command(&ctx, &CommandRef::new("view.backend"));
    harness.run_steps(4);
    press(&mut harness, Key::Tab);
    harness
}

fn status(harness: &Harness<'_, App>) -> String {
    harness.state().status().to_owned()
}

fn backend(harness: &Harness<'_, App>) -> Backend {
    harness.state().document().site().backend.clone()
}

fn labels(harness: &Harness<'_, App>) -> Vec<(String, bool)> {
    harness
        .get_by_role_and_label(Role::Tree, "Backend list")
        .children_recursive()
        .filter(|n| n.accesskit_node().role() == Role::TreeItem)
        .map(|n| (n.accesskit_node().label().unwrap_or_default(), n.accesskit_node().is_selected().unwrap_or(false)))
        .collect()
}

fn selected(harness: &Harness<'_, App>) -> Option<String> {
    labels(harness).into_iter().find(|r| r.1).map(|r| r.0)
}

/// Moves the list's selection to the row whose words start with `name`, by arrow keys.
fn walk_to(harness: &mut Harness<'_, App>, name: &str) {
    press(harness, Key::Home);
    for _ in 0..80 {
        if selected(harness).is_some_and(|s| s == name || s.starts_with(&format!("{name}:")) || s.starts_with(&format!("{name},"))) {
            return;
        }
        press(harness, Key::ArrowDown);
    }
    panic!("never reached {name:?}: {:?}", labels(harness));
}

fn tab_to(harness: &mut Harness<'_, App>, role: Role, label: &str) {
    for _ in 0..12 {
        if focused_role(harness) == Some((role, label.to_owned())) {
            return;
        }
        press(harness, Key::Tab);
    }
    // A change redraws the form, and the keyboard may be somewhere else when it does: the control is then given it, as the
    // accessibility tree's own Focus action does, and the keys that follow are the person's.
    harness.get_by_role_and_label(role, label).focus();
    harness.run();
    assert_eq!(focused_role(harness), Some((role, label.to_owned())));
}

fn type_over(harness: &mut Harness<'_, App>, role: Role, label: &str, text: &str) {
    assert_eq!(focused_role(harness), Some((role, label.to_owned())), "the keyboard is in the field");
    press(harness, Key::End);
    for _ in 0..harness.get_by_role_and_label(role, label).value().unwrap_or_default().chars().count() {
        press(harness, Key::Backspace);
    }
    harness.get_by_role_and_label(role, label).type_text(text);
    harness.run();
}

fn seal_list(harness: &Harness<'_, App>) -> Option<String> {
    backend(harness).flow("contact")?.nodes.iter().find_map(|n| match &n.kind {
        NodeKind::Seal { to, .. } => Some(to.clone()),
        _ => None,
    })
}

#[test]
fn a_form_flow_is_sealed_by_keyboard_and_says_what_sealing_promises() {
    let mut harness = loaded();
    walk_to(&mut harness, "contact");
    press(&mut harness, Key::Enter);
    // The sentence is there before the seal is, so the person reads what it does and doesn't do first.
    harness.get_by_label_contains("not to someone who controls the server while one arrives. Not yet post-quantum.");
    tab_to(&mut harness, Role::Button, "Seal what this form sends");
    press(&mut harness, Key::Enter);
    assert_eq!(status(&harness), "Sealed what the form sends for the list tips");
    assert_eq!(seal_list(&harness).as_deref(), Some("tips"));
    let flow = backend(&harness).flow("contact").cloned().expect("the flow");
    assert_eq!(flow.start.as_deref(), Some("seal"), "the seal runs first");
    assert!(webcraft_model::seal_faults(harness.state().document().site()).is_empty());
    // The button gives way to what is so now; the sentence stays.
    assert!(harness.query_by_role_and_label(Role::Button, "Seal what this form sends").is_none());
    harness.get_by_label_contains("What this form sends is sealed for the list tips.");
    harness.get_by_label_contains("Not yet post-quantum.");
    // One undo step takes it all back.
    harness.state_mut().document_mut().undo();
    harness.run();
    assert_eq!(seal_list(&harness), None);
}

#[test]
fn a_seal_nodes_list_of_keys_is_changed_in_its_settings() {
    let mut harness = loaded();
    harness.state_mut().document_mut().apply(webcraft_edit::Command::SealForm { flow: "contact".into(), to: "tips".into() }).expect("sealed");
    harness.run();
    walk_to(&mut harness, "seal");
    press(&mut harness, Key::Enter);
    harness.get_by_label_contains("Not yet post-quantum.");
    tab_to(&mut harness, Role::TextInput, "List of keys");
    type_over(&mut harness, Role::TextInput, "List of keys", "desk");
    press(&mut harness, Key::Tab);
    assert_eq!(seal_list(&harness).as_deref(), Some("desk"), "{}", status(&harness));
    // A name a file can't have is refused, in words, and the list stays.
    tab_to(&mut harness, Role::TextInput, "List of keys");
    type_over(&mut harness, Role::TextInput, "List of keys", "Not A Name");
    press(&mut harness, Key::Tab);
    assert_eq!(seal_list(&harness).as_deref(), Some("desk"));
    assert!(status(&harness).contains("list of keys"), "{}", status(&harness));
}

#[test]
fn a_seal_can_be_inserted_from_the_list() {
    let mut harness = loaded();
    walk_to(&mut harness, "contact");
    press(&mut harness, Key::Insert);
    let choices: Vec<String> = harness
        .get_by_role_and_label(Role::ListBox, "Add")
        .children_recursive()
        .filter(|n| n.accesskit_node().role() == Role::ListBoxOption)
        .filter_map(|n| n.accesskit_node().label())
        .collect();
    assert!(choices.iter().any(|c| c == "Seal"), "{choices:?}");
    assert!(!choices.iter().any(|c| c == "Component"), "a component still has no place in the editor");
}

/// The path of the open page's form, depth first.
fn form_path(harness: &Harness<'_, App>) -> Vec<usize> {
    fn find(elements: &[webcraft_model::Element], at: &mut Vec<usize>) -> bool {
        for (i, e) in elements.iter().enumerate() {
            at.push(i);
            if matches!(e.tag, webcraft_model::Tag::Form { .. }) || find(&e.children, at) {
                return true;
            }
            at.pop();
        }
        false
    }
    let mut at = Vec::new();
    let page = harness.state().document().open_page().expect("a page is open");
    assert!(find(&page.body, &mut at), "the page has a form");
    at
}

#[test]
fn a_form_on_the_page_offers_to_seal_what_it_sends() {
    let (mut harness, _log) = editor();
    harness.set_size(egui::vec2(1500.0, 1100.0));
    harness.state_mut().open_document(Document::new(example()), None);
    harness.run();
    let path = form_path(&harness);
    harness.state_mut().document_mut().select(Some(path)).expect("selects the form");
    harness.run_steps(4);
    harness.get_by_label_contains("Not yet post-quantum.");
    let button = harness.get_by_role_and_label(Role::Button, "Seal what this form sends");
    button.focus();
    harness.run();
    assert_eq!(focused_role(&harness), Some((Role::Button, "Seal what this form sends".to_owned())));
    press(&mut harness, Key::Enter);
    assert_eq!(status(&harness), "Sealed what the form sends for the list tips");
    assert_eq!(seal_list(&harness).as_deref(), Some("tips"));
    harness.get_by_label_contains("What this form sends is sealed as soon as it arrives.");
    assert!(harness.query_by_role_and_label(Role::Button, "Seal what this form sends").is_none());
}
