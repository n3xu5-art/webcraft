//! The Backend area (WC-13b2): its list and inspector, by keyboard.

mod common;

use std::path::PathBuf;

use common::{editor, focused_role, press, press_with};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_edit::Document;
use webcraft_model::Backend;
use webcraft_ui::{App, CommandRef};

fn example() -> webcraft_model::Site {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/wc13b1/contact.webcraft");
    Document::open_json(&std::fs::read_to_string(path).expect("the example")).expect("opens").site().clone()
}

/// The contact site as it was before its backend was made: the form names the flow, nothing else is there.
fn bare() -> Harness<'static, App> {
    let mut site = example();
    site.backend = Backend::default();
    let (mut harness, _log) = editor();
    harness.set_size(egui::vec2(1500.0, 1100.0));
    harness.state_mut().open_document(Document::new(site), None);
    harness.run();
    harness
}

/// The contact site with its backend, and the keyboard in the Backend list.
fn loaded() -> Harness<'static, App> {
    let (mut harness, _log) = editor();
    harness.set_size(egui::vec2(1500.0, 1100.0));
    harness.state_mut().open_document(Document::new(example()), None);
    harness.run();
    view_backend(&mut harness);
    press(&mut harness, Key::Tab);
    assert!(in_list(&harness));
    harness
}

fn view_backend(harness: &mut Harness<'_, App>) {
    let ctx = harness.ctx.clone();
    harness.state_mut().run_command(&ctx, &CommandRef::new("view.backend"));
    harness.run_steps(4);
}

fn status(harness: &Harness<'_, App>) -> String {
    harness.state().status().to_owned()
}

/// The rows of the Backend list, as the tree publishes them: name and whether selected.
fn rows(harness: &Harness<'_, App>) -> Vec<(String, bool)> {
    harness
        .get_by_role_and_label(Role::Tree, "Backend list")
        .children_recursive()
        .filter(|n| n.accesskit_node().role() == Role::TreeItem)
        .map(|n| (n.accesskit_node().label().unwrap_or_default(), n.accesskit_node().is_selected().unwrap_or(false)))
        .collect()
}

/// The name of the selected row: what is before its first colon or comma.
fn selected(harness: &Harness<'_, App>) -> Option<String> {
    rows(harness).into_iter().find(|r| r.1).map(|r| r.0.split([':', ',']).next().unwrap_or_default().to_owned())
}

/// Types `text` over what the focused field holds, as a person would: select all, then type.
fn type_over(harness: &mut Harness<'_, App>, role: Role, label: &str, text: &str) {
    assert_eq!(focused_role(harness), Some((role, label.to_owned())), "the keyboard is in the field");
    // End, then Backspace for each character there is.
    press(harness, Key::End);
    for _ in 0..harness.get_by_role_and_label(role, label).value().unwrap_or_default().chars().count() {
        press(harness, Key::Backspace);
    }
    harness.get_by_role_and_label(role, label).type_text(text);
    harness.run();
}

/// Tab until the keyboard is on the control with this role and name.
fn tab_to(harness: &mut Harness<'_, App>, role: Role, label: &str) {
    for _ in 0..40 {
        if focused_role(harness) == Some((role, label.to_owned())) {
            return;
        }
        press(harness, Key::Tab);
    }
    panic!("the keyboard never reached {role:?} {label:?}: {:?}", focused_role(harness));
}

/// Moves the list's selection to the row with this name, by arrow keys.
fn walk_to(harness: &mut Harness<'_, App>, name: &str) {
    assert!(in_list(harness), "the keyboard is in the list: {:?}", focused_role(harness));
    press(harness, Key::Home);
    for _ in 0..60 {
        if selected(harness).as_deref() == Some(name) {
            return;
        }
        press(harness, Key::ArrowDown);
    }
    panic!("never reached {name:?}: {:?}", rows(harness));
}

/// Whether the keyboard is in the Backend list (the tree has it, or its selected row is the active descendant).
fn in_list(harness: &Harness<'_, App>) -> bool {
    match focused_role(harness) {
        Some((Role::Tree, name)) => name == "Backend list",
        Some((Role::TreeItem, name)) => rows(harness).iter().any(|r| r.0 == name),
        _ => false,
    }
}

/// Gets the keyboard from wherever it is back into the list.
fn into_list(harness: &mut Harness<'_, App>) {
    for _ in 0..12 {
        if in_list(harness) {
            return;
        }
        if focused_role(harness) == Some((Role::Heading, "Backend".to_owned())) {
            press(harness, Key::Tab);
        } else {
            press(harness, Key::F6);
        }
    }
    panic!("never reached the list: {:?}", focused_role(harness));
}

/// Tabs to the picker `combo` and chooses `item` in it by keys.
fn choose(harness: &mut Harness<'_, App>, combo: &str, item: &str) {
    tab_to(harness, Role::ComboBox, combo);
    common::choose_by_keys(harness, combo, item, Key::ArrowDown);
}

/// Ticks the check box that has the keyboard with Space.
fn tick(harness: &mut Harness<'_, App>, label: &str) {
    tab_to(harness, Role::CheckBox, label);
    press(harness, Key::Space);
}

/// Types into the field with this name, which the keyboard reaches by Tab, and leaves it with Enter.
fn fill(harness: &mut Harness<'_, App>, label: &str, text: &str) {
    tab_to(harness, Role::TextInput, label);
    type_over(harness, Role::TextInput, label, text);
    press(harness, Key::Enter);
}

/// Presses Enter on the selected row of the list: the keyboard goes to the inspector's first control.
fn into_inspector(harness: &mut Harness<'_, App>) {
    assert!(in_list(harness));
    press(harness, Key::Enter);
}

/// The backend the example file holds.
fn wanted() -> Backend {
    example().backend
}

fn backend(harness: &Harness<'_, App>) -> Backend {
    harness.state().document().site().backend.clone()
}

/// Insert, then the name, then Enter: adds one thing in the list.
fn add(harness: &mut Harness<'_, App>, steps_down: usize, name: &str) {
    press(harness, Key::Insert);
    assert!(has(harness, Role::Dialog, "Add to the backend"));
    for _ in 0..steps_down {
        press(harness, Key::ArrowDown);
    }
    if focused_role(harness).is_some_and(|(role, _)| role == Role::ListBoxOption) {
        press(harness, Key::Tab);
    }
    type_over(harness, Role::TextInput, "Name", name);
    press(harness, Key::Enter);
    assert!(!has(harness, Role::Dialog, "Add to the backend"), "{}", status(harness));
}

fn has(harness: &Harness<'_, App>, role: Role, label: &str) -> bool {
    harness.query_by_role_and_label(role, label).is_some()
}

/// A count in words, by keyboard (WC-38g): a Total, a Text whose inputs are the names it holds, and the count wired to it.
#[test]
fn a_count_is_put_in_words_by_keyboard_and_a_name_taken_out_of_the_text_takes_its_wire_with_it() {
    use webcraft_model::{Input, NodeKind, Port};
    let mut harness = loaded();
    into_list(&mut harness);
    walk_to(&mut harness, "contact");
    add(&mut harness, 13, "count");
    add(&mut harness, 14, "words");
    walk_to(&mut harness, "words");
    into_inspector(&mut harness);
    fill(&mut harness, "Text", "Messages so far: {all}.");
    into_list(&mut harness);
    walk_to(&mut harness, "count");
    into_inspector(&mut harness);
    choose(&mut harness, "next goes to", "words");
    into_list(&mut harness);
    walk_to(&mut harness, "words");
    into_inspector(&mut harness);
    choose(&mut harness, "Input all", "from count.total");
    let node = |harness: &Harness<'_, App>, id: &str| backend(harness).flow("contact").unwrap().node(id).unwrap().clone();
    let count = node(&harness, "count");
    assert_eq!(count.kind, NodeKind::Total { collection: "messages".into(), filter: None, sum: None });
    assert_eq!(count.next.get(&Port::Next).map(String::as_str), Some("words"));
    assert_eq!(node(&harness, "words").inputs.get("all"), Some(&Input::wire("count", "total")), "{}", status(&harness));
    into_list(&mut harness);
    walk_to(&mut harness, "words");
    into_inspector(&mut harness);
    fill(&mut harness, "Text", "Look at your messages.");
    let words = node(&harness, "words");
    assert_eq!(words.kind, NodeKind::Text { text: "Look at your messages.".into() }, "{}", status(&harness));
    assert!(words.inputs.is_empty(), "no name, no input");
}

/// The whole contact flow, built by keyboard: the flow, the collection and its fields, the four nodes, what each takes and where
/// each goes on to. Then the site's backend is the file `docs/examples/wc13b1/contact.webcraft` holds.
#[test]
fn the_contact_flow_is_built_by_keyboard() {
    let mut harness = bare();
    assert!(!has(&harness, Role::Region, "Backend"), "the area is shown when View, Backend is chosen");
    view_backend(&mut harness);
    harness.get_by_role_and_label(Role::Region, "Backend");
    assert_eq!(focused_role(&harness), Some((Role::Heading, "Backend".to_owned())), "choosing the area gives it the keyboard");
    press(&mut harness, Key::Tab);
    assert_eq!(
        rows(&harness),
        [
            ("Collections".to_owned(), false),
            ("Flows".to_owned(), false),
            ("Services".to_owned(), false),
            ("Add a service".to_owned(), false),
            ("Sign-in".to_owned(), false),
            ("Roles".to_owned(), false)
        ]
    );

    // The flow, called what the form calls it: a form is sent.
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::ArrowDown);
    assert_eq!(selected(&harness).as_deref(), Some("Flows"));
    add(&mut harness, 0, "contact");
    assert_eq!(status(&harness), "Added the flow contact");

    // The collection and its four fields.
    walk_to(&mut harness, "Collections");
    add(&mut harness, 0, "messages");
    for name in ["name", "email", "message", "topic"] {
        add(&mut harness, 0, name);
    }
    assert_eq!(selected(&harness).as_deref(), Some("topic"));

    // Each field's kind and settings, in the inspector.
    walk_to(&mut harness, "name");
    into_inspector(&mut harness);
    tick(&mut harness, "Required");
    into_list(&mut harness);
    walk_to(&mut harness, "email");
    into_inspector(&mut harness);
    choose(&mut harness, "Kind", "Email");
    tick(&mut harness, "Required");
    into_list(&mut harness);
    walk_to(&mut harness, "message");
    into_inspector(&mut harness);
    choose(&mut harness, "Kind", "Long text");
    fill(&mut harness, "Longest", "5000");
    tick(&mut harness, "Required");
    into_list(&mut harness);
    walk_to(&mut harness, "topic");
    into_inspector(&mut harness);
    choose(&mut harness, "Kind", "Choice");
    tab_to(&mut harness, Role::MultilineTextInput, "Options, one per line");
    harness.get_by_role_and_label(Role::MultilineTextInput, "Options, one per line").set_text_value_accesskit("general\npress");
    harness.run();
    press(&mut harness, Key::Tab);
    assert_eq!(backend(&harness).collections[0].fields.len(), 4);
    assert_eq!(backend(&harness).collections, wanted().collections, "{:?}", status(&harness));

    // The four nodes, in the order they run.
    into_list(&mut harness);
    walk_to(&mut harness, "contact");
    add(&mut harness, 0, "validate");
    add(&mut harness, 1, "store");
    add(&mut harness, 5, "notify");
    add(&mut harness, 4, "respond");
    assert_eq!(status(&harness), "Added the node respond");

    // The flow starts at the validate node, which every other node follows.
    walk_to(&mut harness, "contact");
    into_inspector(&mut harness);
    choose(&mut harness, "Starts at", "validate");
    assert_eq!(status(&harness), "The flow starts at validate");
    into_list(&mut harness);

    // Validate: the three values checked, each from the request; then on to the store.
    walk_to(&mut harness, "validate");
    into_inspector(&mut harness);
    for _ in 0..3 {
        tab_to(&mut harness, Role::Button, "Add a field");
        press(&mut harness, Key::Enter);
    }
    for (n, name) in ["name", "email", "message"].into_iter().enumerate() {
        fill(&mut harness, &format!("Field {} name", n + 1), name);
    }
    choose(&mut harness, "Field 2 kind", "Email");
    choose(&mut harness, "Field 3 kind", "Long text");
    fill(&mut harness, "Field 3 longest", "5000");
    for n in 1..=3 {
        tick(&mut harness, &format!("Field {n} required"));
    }
    for name in ["name", "email", "message"] {
        choose(&mut harness, &format!("Input {name}"), &format!("from trigger.{name}"));
    }
    choose(&mut harness, "next goes to", "store");
    into_list(&mut harness);

    // Store: into messages (the first collection), each field from what was checked; then on to the notice.
    walk_to(&mut harness, "store");
    into_inspector(&mut harness);
    for name in ["name", "email", "message"] {
        choose(&mut harness, &format!("Input {name}"), &format!("from validate.{name}"));
    }
    choose(&mut harness, "next goes to", "notify");
    into_list(&mut harness);

    // Notify: the subject, the message it carries; then on to the answer.
    walk_to(&mut harness, "notify");
    into_inspector(&mut harness);
    fill(&mut harness, "Subject", "New message from the contact form");
    choose(&mut harness, "Input message", "from validate.message");
    choose(&mut harness, "next goes to", "respond");
    into_list(&mut harness);

    // Respond: the thanks page. It ends the flow, so it has no exit.
    walk_to(&mut harness, "respond");
    into_inspector(&mut harness);
    choose(&mut harness, "Page", "thanks");
    assert_eq!(backend(&harness), wanted(), "{}", status(&harness));
}

fn labels(harness: &Harness<'_, App>) -> Vec<String> {
    rows(harness).into_iter().map(|r| r.0).collect()
}

#[test]
fn the_list_shows_collections_fields_flows_and_nodes_in_the_order_they_run_with_their_kinds_in_words() {
    let mut harness = loaded();
    assert_eq!(
        labels(&harness),
        [
            "Collections",
            "messages",
            "name: text, required",
            "email: email, required",
            "message: long text, required",
            "topic: choice",
            "Flows",
            "contact: a form is sent",
            "validate: validate",
            "store: store",
            "notify: notify",
            "respond: respond",
            "Services",
            "Add a service",
            "Sign-in",
            "Roles",
        ]
    );
    let levels: Vec<usize> = harness
        .get_by_role_and_label(Role::Tree, "Backend list")
        .children_recursive()
        .filter(|n| n.accesskit_node().role() == Role::TreeItem)
        .map(|n| n.accesskit_node().data().level().unwrap_or(0))
        .collect();
    assert_eq!(levels, [1, 2, 3, 3, 3, 3, 1, 2, 3, 3, 3, 3, 1, 2, 1, 1], "collections and flows hold fields and nodes");
    // Nothing is only colour: a node no exit reaches says so.
    walk_to(&mut harness, "contact");
    add(&mut harness, 8, "loose");
    assert_eq!(labels(&harness).get(12).map(String::as_str), Some("loose: value, not reached"), "unreached nodes come after the others, marked");
    assert_eq!(labels(&harness).iter().position(|l| l == "respond: respond"), Some(11));
    // Closing a row hides what it holds, and the tree says it is closed.
    walk_to(&mut harness, "messages");
    press(&mut harness, Key::ArrowLeft);
    assert_eq!(labels(&harness).len(), 13, "the four fields are out of sight");
    press(&mut harness, Key::ArrowRight);
    assert_eq!(labels(&harness).len(), 17);
}

#[test]
fn delete_removes_what_nothing_uses_and_is_refused_with_the_reason_while_something_does() {
    let mut harness = loaded();
    let before = backend(&harness);
    // The store writes to messages, and a node goes on to the store: both are refused, the sentence in the status line.
    walk_to(&mut harness, "messages");
    press(&mut harness, Key::Delete);
    assert!(status(&harness).starts_with("Couldn't change the backend:"), "{}", status(&harness));
    assert!(status(&harness).contains("no collection \"messages\""), "{}", status(&harness));
    walk_to(&mut harness, "store");
    press(&mut harness, Key::Delete);
    assert!(status(&harness).contains("goes to \"store\""), "{}", status(&harness));
    walk_to(&mut harness, "validate");
    press(&mut harness, Key::Delete);
    assert!(status(&harness).contains("starts at \"validate\""), "{}", status(&harness));
    walk_to(&mut harness, "contact");
    press(&mut harness, Key::Delete);
    assert!(status(&harness).contains("a form sends to the flow \"contact\""), "{}", status(&harness));
    walk_to(&mut harness, "email");
    press(&mut harness, Key::Delete);
    assert!(status(&harness).contains("Couldn't"), "{}", status(&harness));
    assert_eq!(backend(&harness), before, "a refusal changes nothing");
    assert!(!harness.state().document().can_undo(), "and makes no undo step");
    // A heading is not a thing to remove.
    walk_to(&mut harness, "Collections");
    press(&mut harness, Key::Delete);
    assert_eq!(status(&harness), "Choose a collection, a field, a flow or a node to remove.");
    // The topic is used by nothing: it goes, the keyboard stays in the list on its collection, and one Ctrl+Z brings it back.
    walk_to(&mut harness, "topic");
    press(&mut harness, Key::Delete);
    assert_eq!(status(&harness), "Removed the field topic");
    assert_eq!(backend(&harness).collections[0].fields.len(), 3);
    assert_eq!(selected(&harness).as_deref(), Some("messages"));
    assert!(in_list(&harness));
    press_with(&mut harness, Modifiers::CTRL, Key::Z);
    assert_eq!(status(&harness), "Undone.");
    assert_eq!(backend(&harness), before);
    assert!(!harness.state().document().can_undo(), "that was the one step");
}

#[test]
fn f2_renames_a_collection_and_a_field_through_the_commands_and_undo_takes_it_back_in_one_step() {
    let mut harness = loaded();
    let before = backend(&harness);
    walk_to(&mut harness, "messages");
    press(&mut harness, Key::F2);
    assert!(has(&harness, Role::Dialog, "Rename"));
    common::fits_a_phone(&mut harness);
    assert_eq!(focused_role(&harness), Some((Role::TextInput, "New name".to_owned())));
    type_over(&mut harness, Role::TextInput, "New name", "Bad Name");
    press(&mut harness, Key::Enter);
    assert!(has(&harness, Role::Dialog, "Rename"), "a refused name keeps the question open");
    assert!(status(&harness).starts_with("Couldn't rename it:"), "{}", status(&harness));
    type_over(&mut harness, Role::TextInput, "New name", "enquiries");
    press(&mut harness, Key::Enter);
    assert!(!has(&harness, Role::Dialog, "Rename"));
    assert_eq!(status(&harness), "Renamed to enquiries");
    assert_eq!(selected(&harness).as_deref(), Some("enquiries"));
    assert!(in_list(&harness));
    let store = &backend(&harness).flows[0].nodes[1];
    assert!(matches!(&store.kind, webcraft_model::NodeKind::Store { collection } if collection == "enquiries"), "the store follows the rename");
    walk_to(&mut harness, "topic");
    press(&mut harness, Key::F2);
    type_over(&mut harness, Role::TextInput, "New name", "subject");
    press(&mut harness, Key::Enter);
    assert!(labels(&harness).contains(&"subject: choice".to_owned()));
    walk_to(&mut harness, "contact");
    press(&mut harness, Key::F2);
    assert!(has(&harness, Role::Dialog, "Rename"));
    type_over(&mut harness, Role::TextInput, "New name", "enquiry");
    press(&mut harness, Key::Enter);
    assert_eq!(status(&harness), "Renamed to enquiry");
    assert_eq!(selected(&harness).as_deref(), Some("enquiry"));
    assert_eq!(backend(&harness).flows[0].id, "enquiry");
    walk_to(&mut harness, "validate");
    press(&mut harness, Key::F2);
    type_over(&mut harness, Role::TextInput, "New name", "check");
    press(&mut harness, Key::Enter);
    assert_eq!(status(&harness), "Renamed to check");
    assert_eq!(selected(&harness).as_deref(), Some("check"));
    let flow = &backend(&harness).flows[0];
    assert_eq!(flow.start.as_deref(), Some("check"));
    assert_eq!(flow.nodes[1].inputs.get("name"), Some(&webcraft_model::Input::wire("check", "name")));
    press_with(&mut harness, Modifiers::CTRL, Key::Z);
    press_with(&mut harness, Modifiers::CTRL, Key::Z);
    press_with(&mut harness, Modifiers::CTRL, Key::Z);
    press_with(&mut harness, Modifiers::CTRL, Key::Z);
    assert_eq!(backend(&harness), before, "four renames, four undo steps");
    // Esc leaves the question and the keyboard comes back to the list.
    walk_to(&mut harness, "messages");
    press(&mut harness, Key::F2);
    press(&mut harness, Key::Escape);
    assert!(!has(&harness, Role::Dialog, "Rename"));
    assert!(in_list(&harness));
    assert_eq!(status(&harness), "Cancelled.");
}

#[test]
fn insert_asks_what_to_add_for_where_the_row_is_and_says_why_when_it_cannot() {
    let mut harness = bare();
    view_backend(&mut harness);
    press(&mut harness, Key::Tab);
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::ArrowDown);
    add(&mut harness, 0, "contact");
    walk_to(&mut harness, "contact");
    // A node that writes to a collection needs one first: the sentence stays in the question, which stays open.
    press(&mut harness, Key::Insert);
    let choices: Vec<String> = harness
        .get_by_role_and_label(Role::ListBox, "Add")
        .children_recursive()
        .filter(|n| n.accesskit_node().role() == Role::ListBoxOption)
        .filter_map(|n| n.accesskit_node().label())
        .collect();
    assert_eq!(
        choices,
        [
            "Validate",
            "Store",
            "Get",
            "List",
            "Respond",
            "Notify",
            "If",
            "For each",
            "Value",
            "Send",
            "Seal",
            "Update",
            "Delete",
            "Total",
            "Text",
            "A form is sent",
            "A request arrives",
            "A schedule",
            "A message"
        ]
    );
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::Enter);
    assert!(has(&harness, Role::Dialog, "Add to the backend"));
    common::fits_a_phone(&mut harness);
    assert_eq!(status(&harness), "Couldn't add it: Add a collection first.");
    // A name the model refuses is said, and the question stays.
    tab_to(&mut harness, Role::TextInput, "Name");
    type_over(&mut harness, Role::TextInput, "Name", "Not Ok");
    press(&mut harness, Key::Enter);
    assert!(has(&harness, Role::Dialog, "Add to the backend"));
    press(&mut harness, Key::Escape);
    assert!(!has(&harness, Role::Dialog, "Add to the backend"));
    assert!(in_list(&harness));
    // On a collection's heading only a collection is offered.
    walk_to(&mut harness, "Collections");
    press(&mut harness, Key::Insert);
    assert!(!has(&harness, Role::ListBox, "Add"), "one choice needs no list");
    assert_eq!(focused_role(&harness), Some((Role::TextInput, "Name".to_owned())));
    assert_eq!(harness.get_by_role_and_label(Role::TextInput, "Name").value().as_deref(), Some("collection"));
}

#[test]
fn the_inspector_changes_one_thing_in_one_undo_step_and_says_why_when_it_is_refused() {
    let mut harness = loaded();
    let before = backend(&harness);
    // A field's kind: the email is read as an email by the store, so it can't become a yes or no.
    walk_to(&mut harness, "email");
    into_inspector(&mut harness);
    assert_eq!(focused_role(&harness), Some((Role::TextInput, "Field name".to_owned())));
    choose(&mut harness, "Kind", "Yes or no");
    assert!(status(&harness).starts_with("Couldn't change the backend:"), "{}", status(&harness));
    assert_eq!(backend(&harness), before);
    // The topic can: a choice with a third option is one step.
    into_list(&mut harness);
    walk_to(&mut harness, "topic");
    into_inspector(&mut harness);
    tab_to(&mut harness, Role::MultilineTextInput, "Options, one per line");
    harness.get_by_role_and_label(Role::MultilineTextInput, "Options, one per line").set_text_value_accesskit("general\npress\njobs");
    harness.run();
    press(&mut harness, Key::Tab);
    let topic = backend(&harness).collections[0].fields[3].clone();
    assert_eq!(topic.kind, webcraft_model::FieldKind::Choice { options: vec!["general".into(), "press".into(), "jobs".into()] });
    assert!(harness.state_mut().document_mut().undo());
    assert_eq!(backend(&harness), before, "one step");
    assert!(!harness.state().document().can_undo());
    // A number the field can't be.
    into_list(&mut harness);
    walk_to(&mut harness, "name");
    into_inspector(&mut harness);
    fill(&mut harness, "Longest", "many");
    assert_eq!(status(&harness), "The longest is a whole number of characters.");
    fill(&mut harness, "Longest", "5000");
    assert!(
        status(&harness).starts_with("Couldn't change the backend:"),
        "the store can't take 5000 where the check allows 100: {}",
        status(&harness)
    );
    assert_eq!(backend(&harness), before);
    // A node's input comes from a list of the outputs that fit, and an exit from the flow's nodes.
    into_list(&mut harness);
    walk_to(&mut harness, "store");
    into_inspector(&mut harness);
    fill(&mut harness, "Input topic value", "general");
    assert_eq!(status(&harness), "Set the input topic");
    fill(&mut harness, "Input topic value", "");
    assert_eq!(status(&harness), "Cleared the input topic");
    choose(&mut harness, "next goes to", "respond");
    assert_eq!(status(&harness), "next goes to respond");
    assert!(harness.state_mut().document_mut().undo());
    assert!(harness.state_mut().document_mut().undo());
    assert!(harness.state_mut().document_mut().undo());
    assert_eq!(backend(&harness), before, "three changes, three steps");
}

#[test]
fn a_field_is_made_unique_in_the_inspector_and_a_kind_that_cannot_be_drops_it() {
    let mut harness = loaded();
    let unique = |harness: &Harness<'_, App>| backend(harness).collections[0].field("email").expect("the field").unique;
    walk_to(&mut harness, "email");
    into_inspector(&mut harness);
    tick(&mut harness, "Unique");
    assert!(unique(&harness), "{}", status(&harness));
    harness.state_mut().document_mut().undo();
    harness.run();
    assert!(!unique(&harness));
    // A long text can't be unique, so it isn't offered there.
    into_list(&mut harness);
    walk_to(&mut harness, "message");
    into_inspector(&mut harness);
    assert!(has(&harness, Role::CheckBox, "Required") && !has(&harness, Role::CheckBox, "Unique"));
}

#[test]
fn the_inspector_offers_only_the_outputs_that_fit_each_input() {
    let mut harness = loaded();
    walk_to(&mut harness, "store");
    into_inspector(&mut harness);
    tab_to(&mut harness, Role::ComboBox, "Input name");
    press(&mut harness, Key::Enter);
    let fits: Vec<String> = common::picker_entries(&harness, "Input name").into_iter().filter(|l| l.starts_with("from ")).collect();
    // The name is a text of at most 100: the validated name fits, the request's own (a text up to 1000) does not.
    assert_eq!(fits, ["from validate.name"]);
    press(&mut harness, Key::Escape);
    walk_to_inspector_exit(&mut harness);
}

fn walk_to_inspector_exit(harness: &mut Harness<'_, App>) {
    into_list(harness);
    walk_to(harness, "respond");
    into_inspector(harness);
    assert!(has(harness, Role::Group, "Exits"));
    assert!(harness.query_by_role_and_label(Role::ComboBox, "next goes to").is_none(), "an answer ends the flow: it has no exit");
}

#[test]
fn the_area_is_hidden_in_simple_mode_and_f6_skips_it() {
    let mut harness = loaded();
    assert!(has(&harness, Role::Region, "Backend"));
    let ctx = harness.ctx.clone();
    harness.state_mut().run_command(&ctx, &CommandRef::new("view.simple"));
    harness.run_steps(4);
    assert!(!has(&harness, Role::Region, "Backend"), "simple mode leaves it out");
    harness.state_mut().run_command(&ctx, &CommandRef::new("view.simple"));
    harness.run_steps(4);
    assert!(has(&harness, Role::Region, "Backend"), "and it comes back with the rest");
    harness.state_mut().run_command(&ctx, &CommandRef::new("view.backend"));
    harness.run_steps(4);
    assert!(!has(&harness, Role::Region, "Backend"), "View, Backend hides it again");
    assert_eq!(status(&harness), "Backend: hidden");
}

#[test]
fn the_lists_controls_have_roles_and_names_that_start_with_their_labels() {
    let mut harness = loaded();
    walk_to(&mut harness, "name");
    into_inspector(&mut harness);
    for (role, label) in [(Role::TextInput, "Field name"), (Role::ComboBox, "Kind"), (Role::TextInput, "Longest"), (Role::CheckBox, "Required")] {
        harness.get_by_role_and_label(role, label);
    }
    harness.get_by_role_and_label(Role::Group, "Field");
    assert_eq!(harness.get_by_role_and_label(Role::CheckBox, "Required").accesskit_node().toggled(), Some(egui::accesskit::Toggled::True));
    assert_eq!(harness.get_by_role_and_label(Role::ComboBox, "Kind").accesskit_node().value().as_deref(), Some("Text"));
}
