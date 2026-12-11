//! The editor gaps the Quiet Ledger dogfood run found (`docs/dogfood/quiet-ledger.md`, gaps 1, 2, 3, 16 and 18), each driven by
//! keyboard in a harness that checks every widget has a name: a form chooses its flow in Properties, Insert puts a new element last
//! in a container or right after anything else, the Insert menu is grouped (and searchable), the Backend area opens wide, and Insert,
//! Form starts with only its Send button.

mod common;

use common::slice::slice_site;
use common::{editor, insert_in, press, press_with};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_edit::Document;
use webcraft_model::{Element, Tag, Trigger};
use webcraft_ui::{App, Region};

/// The page's `main` (its second top-level element) and the intro paragraph inside it.
const MAIN: [usize; 1] = [1];
const INTRO: [usize; 2] = [1, 1];

fn open(selected: &[usize]) -> Harness<'static, App> {
    let (mut harness, _log) = editor();
    harness.state_mut().open_document(Document::new(slice_site()), None);
    harness.state_mut().document_mut().select(Some(selected.to_vec())).unwrap();
    harness.run();
    harness
}

fn body(harness: &Harness<'_, App>) -> Vec<Element> {
    harness.state().document().open_page().unwrap().body.clone()
}

fn status(harness: &Harness<'_, App>) -> String {
    harness.state().status().to_owned()
}

// ---- Gap 2: insert order -------------------------------------------------------------------------------------------------------

#[test]
fn inserting_with_a_container_selected_puts_the_new_element_last_in_it_and_says_so() {
    let mut harness = open(&MAIN);
    let before = body(&harness)[1].children.len();
    insert_in(&mut harness, "Text", "Paragraph");
    let main = &body(&harness)[1];
    assert_eq!(main.children.len(), before + 1);
    assert_eq!(main.children.last().unwrap().tag, Tag::P, "last in the container");
    assert_eq!(status(&harness), "Added: Paragraph (last in Content)");
    // The new one is selected, so inserting again goes right after it, not first.
    insert_in(&mut harness, "Text", "Heading 2");
    let main = &body(&harness)[1];
    assert_eq!(main.children.len(), before + 2);
    assert_eq!(main.children[before].tag, Tag::P);
    assert_eq!(main.children[before + 1].tag, Tag::Heading(2));
    assert_eq!(status(&harness), "Added: Heading 2 (after Paragraph)");
}

#[test]
fn inserting_with_something_else_selected_puts_the_new_element_right_after_it() {
    let mut harness = open(&INTRO);
    insert_in(&mut harness, "Text", "Heading 3");
    let main = &body(&harness)[1];
    assert_eq!(main.children[1].tag, Tag::P);
    assert_eq!(main.children[2].tag, Tag::Heading(3), "right after the paragraph, not last");
    assert_eq!(status(&harness), "Added: Heading 3 (after Intro)");
}

// ---- Gap 3: the grouped Insert menu --------------------------------------------------------------------------------------------

#[test]
fn the_insert_menu_is_grouped_and_every_group_opens_by_keyboard() {
    let mut harness = open(&MAIN);
    common::open_insert_menu(&mut harness);
    let top: Vec<String> = common::menu_items(&harness).into_iter().map(|(l, _)| l).skip_while(|l| l != "Insert").skip(1).collect();
    for group in ["Insert…", "Structure", "Text", "Media", "Tables", "Forms", "Parts"] {
        assert!(top.iter().any(|l| l == group), "{group} is in the Insert menu: {top:?}");
    }
    assert!(!top.iter().any(|l| l == "Paragraph"), "the items are in the submenus, not in a flat list: {top:?}");
    assert!(top.len() < 15, "a short list: {top:?}");
    press(&mut harness, Key::Escape);
    press(&mut harness, Key::Escape);
    // Each group's items are reached by keyboard.
    insert_in(&mut harness, "Structure", "Section");
    insert_in(&mut harness, "Media", "Figure");
    insert_in(&mut harness, "Parts", "Code island…");
}

#[test]
fn insert_dots_opens_a_search_list_by_keyboard_and_enter_adds_what_it_found() {
    let mut harness = open(&MAIN);
    press_with(&mut harness, Modifiers::COMMAND, Key::I);
    harness.get_by_role_and_label(Role::Dialog, "Insert");
    harness.get_by_role_and_label(Role::TextInput, "Search");
    harness.get_by_role_and_label(Role::ListBox, "Items to insert");
    harness.key_press(Key::P);
    harness.run();
    harness.event(egui::Event::Text("quote".into()));
    harness.run();
    harness.get_by_role_and_label(Role::ListBoxOption, "Quote (Text)");
    press(&mut harness, Key::Enter);
    let main = &body(&harness)[1];
    assert_eq!(main.children.last().unwrap().tag, Tag::Blockquote);
    assert_eq!(status(&harness), "Added: Quote (last in Content)");
    assert!(harness.query_by_role_and_label(Role::Dialog, "Insert").is_none(), "the list closed");
}

#[test]
fn the_search_list_closes_with_escape_and_adds_nothing() {
    let mut harness = open(&MAIN);
    let before = body(&harness);
    press_with(&mut harness, Modifiers::COMMAND, Key::I);
    press(&mut harness, Key::Escape);
    assert!(harness.query_by_role_and_label(Role::Dialog, "Insert").is_none());
    assert_eq!(body(&harness), before);
}

// ---- Gap 18: an empty form -----------------------------------------------------------------------------------------------------

#[test]
fn insert_form_starts_with_only_its_send_button() {
    let mut harness = open(&MAIN);
    insert_in(&mut harness, "Forms", "Form");
    let main = &body(&harness)[1];
    let form = main.children.last().unwrap();
    assert!(matches!(form.tag, Tag::Form { .. }));
    assert_eq!(form.children.len(), 1, "no field to delete: {:?}", form.children);
    assert_eq!(form.children[0].tag, Tag::Submit);
    assert_eq!(form.children[0].text.as_deref(), Some("Send"));
}

// ---- Gap 1: a form chooses its flow --------------------------------------------------------------------------------------------

/// Inserts a form and selects it; the keyboard goes to the Properties panel's "Sends to flow" box.
fn form_selected() -> Harness<'static, App> {
    let mut harness = open(&MAIN);
    insert_in(&mut harness, "Forms", "Form");
    harness
}

/// Opens the "Sends to flow" box and chooses `entry` with the arrows: Down from the current choice, or Up when `up`.
fn choose_flow(harness: &mut Harness<'_, App>, entry: &str, up: bool) {
    let combo = harness.get_by_role_and_label(Role::ComboBox, "Sends to flow");
    combo.focus();
    harness.run();
    press(harness, Key::Enter);
    if harness.query_by_role_and_label(Role::Button, "A new flow…").is_none() {
        // The box was left open or shut by the last choice: Enter again.
        press(harness, Key::Enter);
    }
    for _ in 0..16 {
        if common::focused_role(harness) == Some((Role::Button, entry.to_owned())) {
            press(harness, Key::Enter);
            return;
        }
        press(harness, if up { Key::ArrowUp } else { Key::ArrowDown });
    }
    panic!(
        "never reached {entry:?}: {:?} {:?}",
        common::focused_role(harness),
        harness
            .root()
            .children_recursive()
            .filter(|n| n.accesskit_node().role() == Role::Button)
            .map(|n| n.accesskit_node().label())
            .collect::<Vec<_>>()
    );
}

fn form_flow(harness: &Harness<'_, App>) -> Option<String> {
    let main = &body(harness)[1];
    match &main.children.last().unwrap().tag {
        Tag::Form { flow, .. } => flow.clone(),
        other => panic!("not a form: {other:?}"),
    }
}

#[test]
fn a_form_sends_to_none_by_default_and_properties_offers_a_new_flow() {
    let mut harness = form_selected();
    assert_eq!(form_flow(&harness), None);
    harness.get_by_role_and_label(Role::ComboBox, "Sends to flow");
    choose_flow(&mut harness, "A new flow…", false);
    let flow = form_flow(&harness).expect("the form names the new flow");
    let site = harness.state().document().site();
    let made = site.backend.flow(&flow).expect("the flow exists");
    assert_eq!(made.trigger, Trigger::Form, "a form-triggered flow");
    assert!(status(&harness).contains(&flow), "{}", status(&harness));
    assert_eq!(webcraft_model::form_flows_ok(site), Ok(()));
}

#[test]
fn a_form_can_be_pointed_at_an_existing_form_flow_and_back_to_none() {
    let mut harness = form_selected();
    choose_flow(&mut harness, "A new flow…", false);
    let first = form_flow(&harness).unwrap();
    // A second form, sent to a flow of its own, then to the first one's.
    harness.state_mut().document_mut().select(Some(vec![1])).unwrap();
    harness.run();
    insert_in(&mut harness, "Forms", "Form");
    choose_flow(&mut harness, "A new flow…", false);
    let second = form_flow(&harness).unwrap();
    assert_ne!(first, second, "a fresh name each time");
    choose_flow(&mut harness, &first, false);
    assert_eq!(form_flow(&harness), Some(first));
    choose_flow(&mut harness, "None", false);
    assert_eq!(form_flow(&harness), None);
}

// ---- Gap 16: the Backend area opens wide ----------------------------------------------------------------------------------------

#[test]
fn the_backend_area_takes_at_least_six_hundred_points_beside_the_other_bottom_areas() {
    let (mut harness, _log) = editor();
    harness.state_mut().open_document(Document::new(slice_site()), None);
    harness.run();
    // Code and Problems share the bottom; showing Backend too must not shrink it to a third of 1100.
    let others = harness.state().region_rect(Region::Code).width();
    show_backend(&mut harness);
    harness.run();
    let width = harness.state().region_rect(Region::Backend).width();
    assert!(width >= 599.0, "the Backend area is {width} wide");
    assert!(harness.state().region_rect(Region::Code).width() > 100.0, "the others keep room (they had {others})");
    assert!(harness.state().region_rect(Region::Problems).width() > 100.0);
}

/// Shows the Backend area, as View, Backend does.
fn show_backend(harness: &mut Harness<'_, App>) {
    let ctx = harness.ctx.clone();
    harness.state_mut().run_command(&ctx, &craft_menu::CommandRef::new("view.backend"));
    harness.run();
}
