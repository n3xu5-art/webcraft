//! WC-13a in the editor: Insert → Form (and the parts of one) by keyboard. A form is placed with a labelled field and its button,
//! its parts are offered only where they fit (inside a form), a second field of a kind gets a name the first doesn't have, and
//! Problems says a form has no action until one is set. Every test drives by keyboard, in a harness that checks each widget has
//! a name.

mod common;

use common::editor;
use common::slice::slice_site;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use webcraft_edit::Document;
use webcraft_model::{Element, Tag, forms_ok};
use webcraft_ui::App;

const INTRO: [usize; 2] = [1, 1];

fn open(selected: &[usize]) -> Harness<'static, App> {
    let (mut harness, _log) = editor();
    harness.state_mut().open_document(Document::new(slice_site()), None);
    harness.state_mut().document_mut().select(Some(selected.to_vec())).unwrap();
    harness.run();
    harness
}

/// Chooses `item` from Insert by keyboard, through its submenu.
fn insert(harness: &mut Harness<'_, App>, item: &str) {
    common::insert_item(harness, item);
}

fn enabled(harness: &mut Harness<'_, App>, item: &str) -> bool {
    common::insert_item_enabled(harness, item)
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
    // It starts empty but for its button (a name field is the wrong default for most forms); a field is added with Insert, Field.
    assert_eq!(form.children.len(), 1, "{:?}", form.children);
    assert_eq!(form.children[0].tag, Tag::Submit);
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
    assert!(enabled(&mut harness, "Form"));
    for item in ["Label", "Field", "Text area", "Choice list", "Send button", "Choice"] {
        assert!(!enabled(&mut harness, item), "{item} needs a form");
    }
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
    for item in ["Label", "Field", "Text area", "Choice list", "Send button"] {
        assert!(enabled(&mut harness, item), "{item} fits in a form");
    }
    assert!(!enabled(&mut harness, "Form"), "never a form in a form");
    assert!(!enabled(&mut harness, "Choice"), "a choice goes in a choice list");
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
    assert_eq!(names.len(), 2, "the two inserted: {names:?}");
    let mut unique = names.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), 2, "no two share a name: {names:?}");
    assert_eq!(forms_ok(harness.state().document().site()), Ok(()));
    // Each inserted field is named by a label of its own.
    let problems = webcraft_export::check(harness.state().document().site());
    assert!(!problems.iter().any(|p| matches!(p, webcraft_export::Problem::UnlabelledControl { .. })), "{problems:?}");
}

#[test]
fn a_text_areas_starting_text_takes_more_than_one_line_and_tab_leaves_it() {
    use common::press;
    use egui::Key;
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;

    let mut harness = open(&INTRO);
    harness.set_size(egui::vec2(1100.0, 1600.0));
    insert(&mut harness, "Form");
    insert(&mut harness, "Text area");
    let areas = |harness: &Harness<'_, App>| {
        let page = body(harness);
        let mut found = Vec::new();
        for el in &page {
            find(el, &mut found, &|t| matches!(t, Tag::Textarea { .. }));
        }
        found.into_iter().cloned().collect::<Vec<_>>()
    };
    assert_eq!(areas(&harness).len(), 1, "{}", harness.state().status());
    // Insert leaves the new label selected; the text area is its one child.
    let mut at = harness.state().document().selection().cloned().unwrap();
    at.push(0);
    harness.state_mut().document_mut().select(Some(at)).unwrap();
    harness.run();
    harness.get_by_role_and_label(Role::MultilineTextInput, "Starting text").focus();
    harness.run();
    harness.event(egui::Event::Text("Dear editor,".to_owned()));
    harness.run();
    press(&mut harness, Key::Enter);
    harness.event(egui::Event::Text("thank you.".to_owned()));
    harness.run();
    // Enter made a new line and nothing is applied yet; Tab leaves the field and applies it.
    press(&mut harness, Key::Tab);
    harness.run();
    let el = areas(&harness).remove(0);
    assert_eq!(
        el.tag,
        Tag::Textarea {
            name: "message".to_owned(),
            id: None,
            required: false,
            placeholder: None,
            value: Some("Dear editor,\nthank you.".to_owned()),
            from: None,
        }
    );
    let html = webcraft_export::export(harness.state().document().site()).unwrap().into_iter().map(|f| f.contents).collect::<String>();
    assert!(html.contains("Dear editor,\nthank you.</textarea>"), "{html}");
}

/// A form that a list is searched by (WC-38f) needs no action, and the window says why instead of asking for one.
#[test]
fn a_search_form_is_said_to_need_no_action() {
    let element = |tag: &str| Element::new(serde_json::from_str(tag).expect("a tag"), "Search");
    let form = element(r#"{"type": "form", "value": {"action": ""}}"#).with_children(vec![
        element(r#"{"type": "input", "value": {"kind": "text", "name": "find"}}"#),
        element(r#"{"type": "submit"}"#).with_text("Find"),
    ]);
    let total = element(r#"{"type": "total", "value": {"collection": "people", "filter": {"field": "name", "finds": {"input": "find"}}}}"#);
    for (searched, says) in [(true, "searched by this form"), (false, "Not set.")] {
        let mut site = slice_site();
        site.backend.collections = serde_json::from_str(
            r#"[{"name": "people", "shownTo": {"type": "anyone"}, "fields": [{"name": "name", "kind": {"type": "text", "max": 100}}]}]"#,
        )
        .expect("a collection");
        let body = &mut site.pages[0].body;
        body.push(form.clone());
        if searched {
            body.push(total.clone());
        }
        let at = body.iter().position(|e| e.name == "Search").expect("the form");
        let (mut harness, _log) = editor();
        harness.state_mut().open_document(Document::new(site), None);
        harness.state_mut().document_mut().select(Some(vec![at])).unwrap();
        harness.run();
        for words in ["searched by this form", "Not set."] {
            assert_eq!(harness.query_by_label_contains(words).is_some(), words == says, "{words:?}, searched: {searched}");
        }
    }
}
