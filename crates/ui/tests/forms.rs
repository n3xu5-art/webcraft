//! WC-13a in the editor: Insert → Form (and the parts of one) by keyboard. A form is placed with a labelled field and its button,
//! its parts are offered only where they fit (inside a form), a second field of a kind gets a name the first doesn't have, and
//! Problems says a form has no action until one is set. Every test drives by keyboard, in a harness that checks each widget has
//! a name.

mod common;

use common::slice::slice_site;
use common::{editor, press};
use egui::Key;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_edit::Document;
use webcraft_model::{Element, InputKind, Tag, forms_ok};
use webcraft_ui::App;

const INTRO: [usize; 2] = [1, 1];
const INSERT: usize = 2;

fn open(selected: &[usize]) -> Harness<'static, App> {
    let (mut harness, _log) = editor();
    harness.state_mut().open_document(Document::new(slice_site()), None);
    harness.state_mut().document_mut().select(Some(selected.to_vec())).unwrap();
    harness.run();
    harness
}

fn open_insert(harness: &mut Harness<'_, App>) {
    press(harness, Key::F10);
    for _ in 0..INSERT {
        press(harness, Key::ArrowRight);
    }
    press(harness, Key::ArrowDown);
}

fn enabled(harness: &Harness<'_, App>, item: &str) -> bool {
    !harness.get_by_role_and_label(Role::MenuItem, item).accesskit_node().is_disabled()
}

/// Chooses `item` from Insert by keyboard: Down past the enabled items before it, then Enter.
fn insert(harness: &mut Harness<'_, App>, item: &str) {
    open_insert(harness);
    let mut labels: Vec<(String, bool)> = harness
        .root()
        .children_recursive()
        .filter(|n| n.accesskit_node().role() == Role::MenuItem)
        .map(|n| (n.accesskit_node().label().unwrap_or_default(), n.accesskit_node().is_disabled()))
        .collect();
    let start = labels.iter().position(|(label, _)| label == "Insert").expect("the menu title is in the bar") + 1;
    let labels = labels.split_off(start);
    let first = labels.iter().position(|(label, _)| label == item).expect("the item is in the open menu");
    assert!(!labels[first].1, "{item} is enabled");
    for _ in 0..labels[..first].iter().filter(|(_, disabled)| !disabled).count() {
        press(harness, Key::ArrowDown);
    }
    press(harness, Key::Enter);
}

fn body(harness: &Harness<'_, App>) -> Vec<Element> {
    harness.state().document().open_page().unwrap().body.clone()
}

fn find<'a>(el: &'a Element, found: &mut Vec<&'a Element>, want: &dyn Fn(&Tag) -> bool) {
    let mut todo = vec![el];
    while let Some(e) = todo.pop() {
        if want(&e.tag) {
            found.push(e);
        }
        todo.extend(e.children.iter());
    }
}

#[test]
fn a_form_is_inserted_with_a_labelled_field_and_its_button() {
    let mut harness = open(&INTRO);
    insert(&mut harness, "Form");
    let page = body(&harness);
    let mut forms = Vec::new();
    for el in &page {
        find(el, &mut forms, &|t| matches!(t, Tag::Form { .. }));
    }
    assert_eq!(forms.len(), 1);
    let form = forms[0];
    assert_eq!(form.tag, Tag::Form { action: String::new(), flow: None });
    // Its first part is a label that wraps a text field, and the last is the button.
    assert!(matches!(form.children[0].tag, Tag::Label { control: None }));
    assert!(matches!(form.children[0].children[0].tag, Tag::Input { kind: InputKind::Text, .. }));
    assert_eq!(form.children[0].text.as_deref(), Some("Your name"), "the label has words to type over");
    assert_eq!(form.children.last().unwrap().tag, Tag::Submit);
    assert_eq!(harness.state().status(), "Added: Form (after Intro)");
    assert_eq!(forms_ok(harness.state().document().site()), Ok(()));
    // The form has no action yet, and the check says so.
    let problems = webcraft_export::check(harness.state().document().site());
    assert!(problems.iter().any(|p| matches!(p, webcraft_export::Problem::FormNoAction { .. })), "{problems:?}");
    assert!(!problems.iter().any(|p| matches!(p, webcraft_export::Problem::UnlabelledControl { .. })), "{problems:?}");
}

#[test]
fn the_parts_of_a_form_are_offered_only_inside_one() {
    let mut harness = open(&INTRO);
    open_insert(&mut harness);
    assert!(enabled(&harness, "Form"));
    for item in ["Label", "Field", "Text area", "Choice list", "Send button", "Choice"] {
        assert!(!enabled(&harness, item), "{item} needs a form");
    }
    press(&mut harness, Key::Escape);
    press(&mut harness, Key::Escape);
    insert(&mut harness, "Form");
    // The form's own first label is selected after Insert? Select the button inside the form, and the parts fit.
    let form_at = {
        let doc = harness.state().document();
        doc.selection().cloned().expect("the new form is selected")
    };
    let mut inside = form_at.clone();
    inside.push(0);
    harness.state_mut().document_mut().select(Some(inside)).unwrap();
    harness.run();
    open_insert(&mut harness);
    for item in ["Label", "Field", "Text area", "Choice list", "Send button"] {
        assert!(enabled(&harness, item), "{item} fits in a form");
    }
    assert!(!enabled(&harness, "Form"), "never a form in a form");
    assert!(!enabled(&harness, "Choice"), "a choice goes in a choice list");
}

#[test]
fn a_second_field_gets_a_name_the_first_does_not_have() {
    let mut harness = open(&INTRO);
    insert(&mut harness, "Form");
    let mut at = harness.state().document().selection().cloned().expect("selected");
    at.push(0);
    harness.state_mut().document_mut().select(Some(at)).unwrap();
    harness.run();
    insert(&mut harness, "Field");
    insert(&mut harness, "Field");
    let page = body(&harness);
    let mut names = Vec::new();
    for el in &page {
        let mut fields = Vec::new();
        find(el, &mut fields, &|t| matches!(t, Tag::Input { .. }));
        names.extend(fields.iter().filter_map(|f| if let Tag::Input { name, .. } = &f.tag { Some(name.clone()) } else { None }));
    }
    assert_eq!(names.len(), 3, "the form's own field and two inserted: {names:?}");
    let mut unique = names.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), 3, "no two share a name: {names:?}");
    assert_eq!(forms_ok(harness.state().document().site()), Ok(()));
    // Each inserted field is named by a label of its own.
    let problems = webcraft_export::check(harness.state().document().site());
    assert!(!problems.iter().any(|p| matches!(p, webcraft_export::Problem::UnlabelledControl { .. })), "{problems:?}");
}
