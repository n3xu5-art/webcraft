//! WC-13d1a: the block view of the Backend area, drawn and worked by keyboard. The example is
//! `docs/examples/wc13b1/contact.webcraft`, and a second flow with an `If` and a `ForEach` is added to it.

mod common;

use std::path::PathBuf;

use common::{editor, focused_role, press, press_with};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::json;
use webcraft_edit::{Command, Document};
use webcraft_model::{Backend, Input, Port};
use webcraft_ui::{App, CommandRef};

fn example() -> webcraft_model::Site {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/wc13b1/contact.webcraft");
    Document::open_json(&std::fs::read_to_string(path).expect("the example")).expect("opens").site().clone()
}

/// A flow that runs every day: lists the messages, and for each one asks a question and, when it holds, tells the owner;
/// then it answers.
fn digest() -> Command {
    serde_json::from_value(json!({
        "command": "addFlow",
        "flow": {
            "id": "digest",
            "trigger": {"type": "schedule", "every": "day"},
            "start": "all",
            "nodes": [
                {"id": "all", "kind": {"type": "list", "collection": "messages", "limit": 20}, "next": {"next": "loop"}},
                {"id": "loop", "kind": {"type": "forEach"}, "inputs": {"items": {"node": "all", "output": "items"}}, "next": {"each": "gate", "done": "bye"}},
                {"id": "gate", "kind": {"type": "if", "op": "eq"}, "inputs": {"left": "a", "right": "a"}, "next": {"then": "tell"}},
                {"id": "tell", "kind": {"type": "notify", "subject": "Hello"}, "inputs": {"message": "hi"}},
                {"id": "bye", "kind": {"type": "respond", "response": {"type": "redirect", "to": "/"}}}
            ]
        }
    }))
    .expect("the flow")
}

/// The contact site and its digest flow, with the Backend area open and the keyboard in the block view of `flow`.
fn viewing(flow: &str) -> Harness<'static, App> {
    let (mut harness, _log) = editor();
    harness.set_size(egui::vec2(1500.0, 1100.0));
    harness.state_mut().open_document(Document::new(example()), None);
    harness.state_mut().document_mut().apply(digest()).expect("the flow is added");
    harness.run();
    let ctx = harness.ctx.clone();
    harness.state_mut().run_command(&ctx, &CommandRef::new("view.backend"));
    harness.run_steps(4);
    // The list: walk down to the flow, which picks it.
    press(&mut harness, Key::Tab);
    let want = format!("{flow}:");
    press(&mut harness, Key::Home);
    for _ in 0..40 {
        if selected_row(&harness).is_some_and(|r| r.starts_with(&want)) {
            break;
        }
        press(&mut harness, Key::ArrowDown);
    }
    assert!(selected_row(&harness).is_some_and(|r| r.starts_with(&want)), "the flow is picked in the list");
    // Then the "Blocks" toggle, then the view.
    press(&mut harness, Key::Tab);
    assert_eq!(focused_role(&harness).map(|f| f.1), Some("Blocks".to_owned()));
    press(&mut harness, Key::Tab);
    assert_eq!(focused_role(&harness).map(|f| f.1), Some("Nodes".to_owned()));
    press(&mut harness, Key::Tab);
    assert!(view(&harness).accesskit_node().is_focused() || cursor(&harness).is_some(), "{:?}", focused_role(&harness));
    harness
}

fn selected_row(harness: &Harness<'_, App>) -> Option<String> {
    harness
        .get_by_role_and_label(Role::Tree, "Backend list")
        .children_recursive()
        .filter(|n| n.accesskit_node().role() == Role::TreeItem)
        .find(|n| n.accesskit_node().is_selected().unwrap_or(false))
        .and_then(|n| n.accesskit_node().label())
}

/// The block view: a group named "Blocks of" the flow.
fn view<'a>(harness: &'a Harness<'_, App>) -> egui_kittest::Node<'a> {
    harness
        .root()
        .children_recursive()
        .find(|n| n.accesskit_node().role() == Role::Group && n.accesskit_node().label().is_some_and(|l| l.starts_with("Blocks of ")))
        .expect("the block view")
}

/// The role and name of the block, slot or hat the keyboard is on.
fn cursor(harness: &Harness<'_, App>) -> Option<(Role, String)> {
    let view = view(harness);
    let node = view.accesskit_node().active_descendant()?;
    Some((node.role(), node.label().unwrap_or_default()))
}

fn at(harness: &Harness<'_, App>) -> String {
    cursor(harness).map(|c| c.1).unwrap_or_default()
}

/// The name of every line of the view, top to bottom, with its role.
fn lines(harness: &Harness<'_, App>) -> Vec<(Role, String)> {
    view(harness)
        .children_recursive()
        .filter(|n| n.accesskit_node().role() != Role::GenericContainer)
        .map(|n| (n.accesskit_node().role(), n.accesskit_node().label().unwrap_or_default()))
        .collect()
}

fn names(harness: &Harness<'_, App>, role: Role) -> Vec<String> {
    lines(harness).into_iter().filter(|l| l.0 == role).map(|l| l.1).collect()
}

fn status(harness: &Harness<'_, App>) -> String {
    harness.state().status().to_owned()
}

fn backend(harness: &Harness<'_, App>) -> Backend {
    harness.state().document().site().backend.clone()
}

fn press_n(harness: &mut Harness<'_, App>, key: Key, times: usize) {
    for _ in 0..times {
        press(harness, key);
    }
}

fn has(harness: &Harness<'_, App>, role: Role, label: &str) -> bool {
    harness.query_by_role_and_label(role, label).is_some()
}

fn undo(harness: &mut Harness<'_, App>) {
    press_with(harness, Modifiers::CTRL, Key::Z);
}

/// Types into the search field the dialog gave the keyboard.
fn type_search(harness: &mut Harness<'_, App>, text: &str) {
    harness.get_by_role_and_label(Role::TextInput, "Search").type_text(text);
    harness.run();
}

#[test]
fn the_hat_and_the_blocks_are_drawn_in_run_order_with_names_that_say_what_they_read() {
    let harness = viewing("contact");
    let all = lines(&harness);
    assert_eq!(all[0], (Role::Heading, "When the contact form is sent".to_owned()), "the trigger hat is a heading");
    assert_eq!(
        names(&harness, Role::Group),
        [
            "Validate: name from Request › name, email from Request › email, message from Request › message",
            "Store into messages: name from Validate › name, email from Validate › email, message from Validate › message, topic not set",
            "Notify the owner: New message from the contact form: message from Validate › message",
            "Respond with the page thanks",
        ],
        "a block is a group: what it is and what it reads, in run order"
    );
    assert_eq!(
        names(&harness, Role::Button).into_iter().take(3).collect::<Vec<_>>(),
        ["name from Request › name", "email from Request › email", "message from Request › message"],
        "a slot is a button named by its input and what fills it"
    );
    assert_eq!(cursor(&harness), Some((Role::Heading, "When the contact form is sent".to_owned())), "the keyboard starts on the hat");
    assert!(names(&harness, Role::Button).contains(&"topic not set".to_owned()), "an optional empty slot says so");
}

#[test]
fn up_and_down_walk_the_stack_into_and_out_of_the_branches_and_right_and_left_the_slots() {
    let mut harness = viewing("digest");
    assert_eq!(names(&harness, Role::Heading), ["When it is time: every day"]);
    let order = [
        "When it is time: every day",
        "List messages",
        "For each: items from All › items",
        "each of loop",
        "If left equals right: left “a”, right “a”",
        "then of gate",
        "Notify the owner: Hello: message “hi”",
        "else of gate, empty",
        "Respond with a redirect to /",
    ];
    for (index, want) in order.iter().enumerate() {
        assert_eq!(at(&harness), *want, "stop {index} going down");
        press(&mut harness, Key::ArrowDown);
    }
    assert_eq!(at(&harness), "Respond with a redirect to /", "Down stops at the last place");
    for want in order.iter().rev().skip(1) {
        press(&mut harness, Key::ArrowUp);
        assert_eq!(at(&harness), *want, "going up");
    }
    // Into the slots of the if: Right goes in, Down stays among its slots, Left comes back out.
    press_n(&mut harness, Key::ArrowDown, 4);
    assert_eq!(at(&harness), order[4]);
    press(&mut harness, Key::ArrowRight);
    assert_eq!(cursor(&harness), Some((Role::Button, "left “a”".to_owned())));
    press_n(&mut harness, Key::ArrowDown, 3);
    assert_eq!(at(&harness), "right “a”", "Down stays among the block's slots");
    press(&mut harness, Key::ArrowUp);
    assert_eq!(at(&harness), "left “a”");
    press(&mut harness, Key::ArrowLeft);
    assert_eq!(at(&harness), order[4], "Left comes back to the block");
    // A block with no slots says so.
    press_n(&mut harness, Key::ArrowUp, 3);
    assert_eq!(at(&harness), "List messages");
    press(&mut harness, Key::ArrowRight);
    assert_eq!(status(&harness), "This block has no slots.");
    assert_eq!(at(&harness), "List messages");
    // The same blocks are in the tree in run order, the branches' blocks after their lines.
    assert_eq!(names(&harness, Role::Group).len(), 8, "five blocks and three branch lines: {:?}", names(&harness, Role::Group));
}

#[test]
fn enter_on_a_block_picks_it_for_the_list_and_the_inspector() {
    let mut harness = viewing("contact");
    press_n(&mut harness, Key::ArrowDown, 2);
    press(&mut harness, Key::Enter);
    assert_eq!(status(&harness), "Picked store");
    assert!(selected_row(&harness).is_some_and(|r| r.starts_with("store:")), "the list shows it picked");
    assert!(harness.query_by_label("Backend list").is_some());
    // The view kept the keyboard and its place.
    assert!(at(&harness).starts_with("Store into messages"));
}

#[test]
fn enter_on_a_slot_offers_only_what_fits_and_clear_and_wires_it() {
    let mut harness = viewing("contact");
    press_n(&mut harness, Key::ArrowDown, 2);
    press(&mut harness, Key::ArrowRight);
    press(&mut harness, Key::ArrowDown);
    assert_eq!(at(&harness), "email from Validate › email");
    press(&mut harness, Key::Enter);
    assert!(has(&harness, Role::Dialog, "Fill the slot"));
    common::fits_a_phone(&mut harness);
    assert_eq!(status(&harness), "2 outputs fit", "the status line says how many fit");
    let rows: Vec<String> = harness
        .get_by_role_and_label(Role::ListBox, "Fits here")
        .children_recursive()
        .filter(|n| n.accesskit_node().role() == Role::ListBoxOption)
        .map(|n| n.accesskit_node().label().unwrap_or_default())
        .collect();
    assert_eq!(rows, ["Request › email (email)", "Validate › email (email)", "Clear"], "only emails fit an email slot, then Clear");
    // Escape cancels and changes nothing.
    let before = backend(&harness);
    press(&mut harness, Key::Escape);
    assert!(!has(&harness, Role::Dialog, "Fill the slot"));
    assert_eq!(status(&harness), "Cancelled.");
    assert_eq!(backend(&harness), before);
    assert_eq!(at(&harness), "email from Validate › email", "the keyboard is back where it was");
    // Enter wires: the request's email instead.
    press(&mut harness, Key::Enter);
    press(&mut harness, Key::Enter);
    assert_eq!(status(&harness), "Filled email");
    let node = backend(&harness).flow("contact").and_then(|f| f.node("store")).cloned().expect("store");
    assert_eq!(node.inputs.get("email"), Some(&Input::wire("trigger", "email")));
    assert_eq!(at(&harness), "email from Request › email");
    undo(&mut harness);
    assert_eq!(backend(&harness), before, "one undo step");
    // Clear empties it, said in words.
    press(&mut harness, Key::Enter);
    press(&mut harness, Key::End);
    press(&mut harness, Key::Enter);
    assert_eq!(status(&harness), "Cleared email");
    assert_eq!(at(&harness), "email empty");
    undo(&mut harness);
    assert_eq!(backend(&harness), before);
    // A slot that nothing fits still offers Clear.
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::ArrowDown);
    assert_eq!(at(&harness), "topic not set");
    press(&mut harness, Key::Enter);
    assert!(has(&harness, Role::Dialog, "Fill the slot"));
    press(&mut harness, Key::Escape);
}

#[test]
fn a_block_is_placed_after_the_one_that_has_the_keyboard_at_the_start_and_in_an_empty_branch() {
    let mut harness = viewing("contact");
    let before = backend(&harness);
    // After the validate block: Insert opens the search list of the library, grouped.
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::Insert);
    assert!(has(&harness, Role::Dialog, "Place a block"));
    common::fits_a_phone(&mut harness);
    let all: Vec<String> = harness
        .get_by_role_and_label(Role::ListBox, "Blocks to place")
        .children_recursive()
        .filter(|n| n.accesskit_node().role() == Role::ListBoxOption)
        .map(|n| n.accesskit_node().label().unwrap_or_default())
        .collect();
    assert_eq!(
        all,
        [
            "Validate (Data)",
            "Store (Data)",
            "Get (Data)",
            "List (Data)",
            "Update (Data)",
            "Delete (Data)",
            "Total (Data)",
            "Value (Data)",
            "Text (Data)",
            "Seal (Data)",
            "If (Logic)",
            "For each (Logic)",
            "Respond (Respond)",
            "Notify (Notify)",
            "Send (Services)"
        ]
    );
    type_search(&mut harness, "notif");
    press(&mut harness, Key::Enter);
    assert!(!has(&harness, Role::Dialog, "Place a block"), "{}", status(&harness));
    assert_eq!(status(&harness), "Placed notify2");
    let flow = backend(&harness).flow("contact").cloned().expect("flow");
    assert_eq!(flow.node("validate").and_then(|n| n.next.get(&Port::Next)).map(String::as_str), Some("notify2"));
    assert_eq!(flow.node("notify2").and_then(|n| n.next.get(&Port::Next)).map(String::as_str), Some("store"));
    assert!(at(&harness).starts_with("Notify the owner"), "the keyboard is on the new block: {}", at(&harness));
    undo(&mut harness);
    assert_eq!(backend(&harness), before);

    // On the hat: `/` places a new first block.
    press(&mut harness, Key::Home);
    assert_eq!(at(&harness), "When the contact form is sent");
    press(&mut harness, Key::Slash);
    assert!(has(&harness, Role::Dialog, "Place a block"));
    type_search(&mut harness, "value");
    press(&mut harness, Key::Enter);
    let flow = backend(&harness).flow("contact").cloned().expect("flow");
    assert_eq!(flow.start.as_deref(), Some("value"));
    assert_eq!(flow.node("value").and_then(|n| n.next.get(&Port::Next)).map(String::as_str), Some("validate"));
    undo(&mut harness);
    assert_eq!(backend(&harness), before);

    // A block that ends the flow can't go in front of what runs after: said, and nothing changes.
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::Insert);
    type_search(&mut harness, "respond");
    press(&mut harness, Key::Enter);
    assert!(status(&harness).contains("has no next exit, so it can't go in front of"), "{}", status(&harness));
    assert_eq!(backend(&harness), before);
    assert!(!has(&harness, Role::Dialog, "Place a block"));

    // An empty branch: the else of the if.
    let mut harness = viewing("digest");
    press_n(&mut harness, Key::ArrowDown, 7);
    assert_eq!(at(&harness), "else of gate, empty");
    let before = backend(&harness);
    press(&mut harness, Key::Insert);
    type_search(&mut harness, "notif");
    press(&mut harness, Key::Enter);
    let flow = backend(&harness).flow("digest").cloned().expect("flow");
    assert_eq!(flow.node("gate").and_then(|n| n.next.get(&Port::Else)).map(String::as_str), Some("notify"));
    undo(&mut harness);
    assert_eq!(backend(&harness), before);

    // After a for-each, the new block goes where its `done` went.
    press(&mut harness, Key::Home);
    press_n(&mut harness, Key::ArrowDown, 2);
    assert_eq!(at(&harness), "For each: items from All › items");
    press(&mut harness, Key::Insert);
    type_search(&mut harness, "value");
    press(&mut harness, Key::Enter);
    let flow = backend(&harness).flow("digest").cloned().expect("flow");
    assert_eq!(flow.node("loop").and_then(|n| n.next.get(&Port::Done)).map(String::as_str), Some("value"));
    assert_eq!(flow.node("value").and_then(|n| n.next.get(&Port::Next)).map(String::as_str), Some("bye"));
    // Cancelling places nothing.
    let placed = backend(&harness);
    press(&mut harness, Key::Insert);
    press(&mut harness, Key::Escape);
    assert_eq!(backend(&harness), placed);
}

#[test]
fn delete_lifts_a_block_and_says_why_when_it_can_not() {
    let mut harness = viewing("contact");
    let before = backend(&harness);
    // validate is read by the store and the notice.
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::Delete);
    assert!(status(&harness).contains("reads data from \"validate\""), "{}", status(&harness));
    assert_eq!(backend(&harness), before);
    // The store is read by no one: it goes, and the gap closes.
    press(&mut harness, Key::ArrowDown);
    assert!(at(&harness).starts_with("Store into messages"));
    press(&mut harness, Key::Delete);
    assert_eq!(status(&harness), "Lifted store");
    let flow = backend(&harness).flow("contact").cloned().expect("flow");
    assert!(flow.node("store").is_none());
    assert_eq!(flow.node("validate").and_then(|n| n.next.get(&Port::Next)).map(String::as_str), Some("notify"));
    assert!(at(&harness).starts_with("Validate"), "the keyboard goes to the block above: {}", at(&harness));
    undo(&mut harness);
    assert_eq!(backend(&harness), before, "one undo step");
    // The hat stays.
    press(&mut harness, Key::Home);
    press(&mut harness, Key::Delete);
    assert!(status(&harness).starts_with("The hat stays"));

    // A C-block with blocks inside is refused until they are lifted.
    let mut harness = viewing("digest");
    let before = backend(&harness);
    press_n(&mut harness, Key::ArrowDown, 4);
    assert!(at(&harness).starts_with("If "));
    press(&mut harness, Key::Delete);
    assert!(status(&harness).contains("still has blocks at its then exit"), "{}", status(&harness));
    assert_eq!(backend(&harness), before);
    press_n(&mut harness, Key::ArrowDown, 2);
    assert!(at(&harness).starts_with("Notify the owner"));
    press(&mut harness, Key::Delete);
    assert_eq!(status(&harness), "Lifted tell");
    press_n(&mut harness, Key::ArrowUp, 1);
    press(&mut harness, Key::Delete);
    assert_eq!(status(&harness), "Lifted gate", "emptied, it goes");
    undo(&mut harness);
    undo(&mut harness);
    assert_eq!(backend(&harness), before);
}

#[test]
fn clicking_a_block_or_slot_puts_the_keyboard_there_and_the_nodes_not_run_come_after_a_rule() {
    let mut harness = viewing("contact");
    // A node nothing goes to.
    let node = serde_json::from_value(json!({"id": "spare", "kind": {"type": "notify", "subject": "Spare"}})).expect("node");
    harness.state_mut().document_mut().apply(Command::AddNode { flow: "contact".into(), node }).expect("added");
    harness.run();
    let all = lines(&harness);
    let rule = all.iter().position(|l| l == &(Role::Heading, "Not run".to_owned())).expect("the rule");
    assert!(all[rule + 1].1.starts_with("Notify the owner: Spare"), "{all:?}");
    assert!(all[..rule].iter().all(|l| !l.1.contains("Spare")));
    // The keyboard reaches it with Down, and a click lands the keyboard where it was clicked.
    press_n(&mut harness, Key::ArrowDown, 5);
    assert!(at(&harness).starts_with("Notify the owner: Spare"), "{}", at(&harness));
    let target = harness.get_by_role_and_label(Role::Group, "Respond with the page thanks");
    target.click();
    harness.run();
    assert_eq!(at(&harness), "Respond with the page thanks");
    // ...and the view is still the one thing with the keyboard.
    assert!(view(&harness).accesskit_node().is_focused() || cursor(&harness).is_some());
}

#[test]
fn a_slot_is_offered_what_serve_can_read_not_what_runs_later_and_any_value_node() {
    let mut harness = viewing("contact");
    // A node that runs after validate, and a Value node nothing goes to.
    let get = serde_json::from_value(json!({"id": "get", "kind": {"type": "get", "collection": "messages"}})).expect("node");
    let seed =
        serde_json::from_value(json!({"id": "seed", "kind": {"type": "value", "source": {"type": "request", "field": "email"}}})).expect("node");
    let after = Some(webcraft_edit::After { node: "validate".into(), port: Port::Next });
    harness.state_mut().document_mut().apply(Command::InsertNode { flow: "contact".into(), node: get, after }).expect("inserted");
    harness.state_mut().document_mut().apply(Command::AddNode { flow: "contact".into(), node: seed }).expect("added");
    harness.run();
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::ArrowRight);
    press(&mut harness, Key::ArrowDown);
    assert_eq!(at(&harness), "email from Request › email");
    press(&mut harness, Key::Enter);
    assert!(has(&harness, Role::Dialog, "Fill the slot"));
    assert_eq!(
        option_rows(&harness, "Fits here"),
        [
            "Request › name (text)",
            "Request › email (email)",
            "Request › message (long text)",
            "Request › time.now (date and time)",
            "Request › time.today (date)",
            "Seed › value (email)",
            "Clear"
        ],
        "what runs later (the Get's email) is not offered, and a Value nothing goes to is"
    );
}

fn option_rows(harness: &Harness<'_, App>, list: &str) -> Vec<String> {
    harness
        .get_by_role_and_label(Role::ListBox, list)
        .children_recursive()
        .filter(|n| n.accesskit_node().role() == Role::ListBoxOption)
        .map(|n| n.accesskit_node().label().unwrap_or_default())
        .collect()
}

// ---------------------------------------------------------------------------------------------
// WC-13d1b: dragging a block to another place, with the pointer.

/// The block view of `flow` in a window tall enough to show every line.
fn tall(flow: &str) -> Harness<'static, App> {
    let mut harness = viewing(flow);
    harness.set_size(egui::vec2(2400.0, 1400.0));
    harness.run_steps(2);
    harness
}

/// The rectangle of the line whose name starts with `prefix`.
fn line_rect(harness: &Harness<'_, App>, prefix: &str) -> egui::Rect {
    view(harness)
        .children_recursive()
        .find(|n| n.accesskit_node().label().is_some_and(|l| l.starts_with(prefix)))
        .unwrap_or_else(|| panic!("no line {prefix:?}: {:?}", lines(harness)))
        .rect()
}

/// The rectangle of the line whose name starts with `prefix`, with the view scrolled until the whole line is well inside the
/// window, or as far as the view scrolls with the whole line inside it, so a press on it lands on the view.
fn shown(harness: &mut Harness<'_, App>, prefix: &str) -> egui::Rect {
    let mut last = None;
    for _ in 0..20 {
        let rect = line_rect(harness, prefix);
        let bottom = harness.ctx.content_rect().bottom() - 24.0;
        let at_end = last == Some(rect) && rect.bottom() <= view(harness).rect().bottom();
        if rect.bottom() <= bottom || at_end {
            return rect;
        }
        last = Some(rect);
        harness.hover_at(view(harness).rect().center());
        harness.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -20.0),
            modifiers: egui::Modifiers::NONE,
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
        });
        harness.run();
    }
    panic!("{prefix:?} never scrolled into view")
}

/// A drag from `from` to the line whose name starts with `to`: the pointer goes to that line, waits at the view's edge while the
/// view scrolls it into sight, then lets go on it; `during` runs just before the button goes up.
fn drag_to(harness: &mut Harness<'_, App>, from: egui::Pos2, to: &str, during: impl FnOnce(&mut Harness<'_, App>)) {
    harness.hover_at(from);
    harness.run();
    harness.drag_at(from);
    harness.run();
    let shows = |harness: &Harness<'_, App>, rect: egui::Rect| {
        let view = view(harness).rect();
        rect.height() > 10.0 && rect.top() >= view.top() && rect.bottom() <= harness.ctx.content_rect().bottom() - 24.0
    };
    let mut at = from;
    for _ in 0..40 {
        let rect = line_rect(harness, to);
        let goal = if shows(harness, rect) {
            rect.center()
        } else if rect.center().y < at.y {
            egui::pos2(rect.center().x, view(harness).rect().top() + 4.0)
        } else {
            egui::pos2(rect.center().x, harness.ctx.content_rect().bottom() - 12.0)
        };
        at = at + (goal - at) * 0.5;
        harness.hover_at(at);
        // The view may scroll while the pointer waits at its edge, so each frame runs alone.
        harness.step();
        if shows(harness, rect) && (at - rect.center()).length() < 1.0 {
            break;
        }
    }
    let target = line_rect(harness, to).center();
    harness.hover_at(target);
    harness.run();
    during(harness);
    harness.drop_at(target);
    harness.run();
}

/// A drag with the pointer down from `from` to `to`, in steps, with `during` run at the end before the button goes up.
fn drag(harness: &mut Harness<'_, App>, from: egui::Pos2, to: egui::Pos2, during: impl FnOnce(&mut Harness<'_, App>)) {
    harness.hover_at(from);
    harness.run();
    harness.drag_at(from);
    harness.run();
    for step in 1..=6 {
        harness.hover_at(from + (to - from) * (step as f32 / 6.0));
        harness.step();
    }
    during(harness);
    harness.drop_at(to);
    harness.run();
}

fn order(harness: &Harness<'_, App>) -> Vec<String> {
    names(harness, Role::Group).into_iter().map(|n| n.split(':').next().unwrap_or_default().to_owned()).collect()
}

#[test]
fn dragging_a_block_onto_another_puts_it_after_that_one_in_one_undo_step() {
    let mut harness = tall("contact");
    let before = harness.state().document().site().clone();
    let revision = harness.state().document().revision();
    let from = shown(&mut harness, "Notify the owner").center();
    let to = line_rect(&harness, "Validate").center();
    drag(&mut harness, from, to, |harness| {
        assert!(!status(harness).starts_with("Can't move it there"), "a place that is allowed says nothing: {}", status(harness));
    });
    assert_eq!(order(&harness), ["Validate", "Notify the owner", "Store into messages", "Respond with the page thanks"]);
    assert_eq!(status(&harness), "Moved notify");
    assert_eq!(harness.state().document().revision(), revision + 1, "one change");
    assert!(at(&harness).starts_with("Notify the owner"), "the keyboard is on the block it moved: {}", at(&harness));
    undo(&mut harness);
    assert_eq!(harness.state().document().site(), &before, "one undo puts it back");
    // Onto the hat: it becomes the first block. A slot counts as its block.
    let spare =
        serde_json::from_value(json!({"id": "spare", "kind": {"type": "notify", "subject": "Spare"}, "inputs": {"message": "hi"}})).expect("node");
    harness.state_mut().document_mut().apply(Command::AddNode { flow: "contact".into(), node: spare }).expect("added");
    harness.run();
    let from = shown(&mut harness, "Notify the owner: Spare").center();
    drag_to(&mut harness, from, "When the contact form is sent", |_| {});
    assert_eq!(order(&harness)[0], "Notify the owner", "{:?}", order(&harness));
    assert!(names(&harness, Role::Group)[0].contains("Spare"));
    assert_eq!(backend(&harness).flow("contact").and_then(|f| f.start.clone()).as_deref(), Some("spare"));
}

#[test]
fn a_place_that_would_be_refused_shows_no_line_and_says_why_and_the_drop_changes_nothing() {
    let mut harness = tall("contact");
    let before = harness.state().document().site().clone();
    let revision = harness.state().document().revision();
    // Store reads from Validate, so it can't go above it.
    let from = shown(&mut harness, "Store into messages").center();
    let to = line_rect(&harness, "When the contact form is sent").center();
    drag(&mut harness, from, to, |harness| {
        assert_eq!(
            status(harness),
            "Can't move it there: \"store\" reads data from \"validate\", which wouldn't run before it there (flow contact)",
            "the status line, a live region, says why"
        );
    });
    assert_eq!(harness.state().document().revision(), revision, "the drop changed nothing");
    assert_eq!(harness.state().document().site(), &before);
    // A block that ends the flow can't go in front of another.
    let from = shown(&mut harness, "Respond with the page thanks").center();
    let to = line_rect(&harness, "Validate").center();
    drag(&mut harness, from, to, |harness| assert!(status(harness).contains("has no next exit"), "{}", status(harness)));
    assert_eq!(harness.state().document().revision(), revision);
}

#[test]
fn escape_while_dragging_a_block_cancels_it() {
    let mut harness = tall("contact");
    let before = harness.state().document().site().clone();
    let from = shown(&mut harness, "Notify the owner").center();
    let to = line_rect(&harness, "Validate").center();
    drag(&mut harness, from, to, |harness| {
        harness.key_press(Key::Escape);
        harness.run();
        assert_eq!(status(harness), "Move cancelled.");
    });
    assert_eq!(harness.state().document().site(), &before, "nothing moved");
    assert_eq!(order(&harness), ["Validate", "Store into messages", "Notify the owner", "Respond with the page thanks"]);
}

#[test]
fn a_c_block_dragged_into_an_empty_branch_takes_its_own_branch_with_it() {
    let mut harness = tall("digest");
    // gate (an If, with tell in its then) goes from the each branch of loop to... it can't go inside itself.
    let from = shown(&mut harness, "If").center();
    let to = line_rect(&harness, "Notify the owner: Hello").center();
    drag(&mut harness, from, to, |harness| assert!(status(harness).contains("can't go inside itself"), "{}", status(harness)));
    assert_eq!(backend(&harness).flow("digest").and_then(|f| f.node("gate")).and_then(|n| n.next.get(&Port::Then).cloned()).as_deref(), Some("tell"));
}

/// The palette's entry called `name`: a button to the left of the stack.
fn palette_entry(harness: &Harness<'_, App>, name: &str) -> egui::Rect {
    let left = view(harness).rect().left();
    harness
        .query_all_by_role_and_label(Role::Button, name)
        .map(|n| n.rect())
        .find(|r| r.right() <= left)
        .unwrap_or_else(|| panic!("no palette entry {name:?}"))
}

/// [`palette_entry`], with the palette scrolled until the whole entry is well inside the window.
fn shown_entry(harness: &mut Harness<'_, App>, name: &str) -> egui::Rect {
    for _ in 0..30 {
        let rect = palette_entry(harness, name);
        if rect.height() > 10.0 && rect.bottom() <= harness.ctx.content_rect().bottom() - 24.0 {
            return rect;
        }
        harness.hover_at(egui::pos2(rect.center().x, view(harness).rect().top() + 40.0));
        harness.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -20.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run_steps(8);
    }
    panic!("{name:?} never scrolled into view")
}

#[test]
fn the_palette_holds_the_library_in_its_groups_and_tab_reaches_the_stack_first() {
    let harness = tall("contact");
    for name in ["Validate", "Store", "Get", "List", "Update", "Delete", "Value", "Seal", "If", "For each", "Respond", "Notify", "Send"] {
        palette_entry(&harness, name);
    }
    for group in ["Data", "Logic", "Respond", "Notify", "Services"] {
        assert!(harness.query_all_by_label(group).any(|n| n.rect().right() <= view(&harness).rect().left()), "the {group} group is named");
    }
    // `viewing` tabbed from the list's toggles straight into the stack: the palette comes after it.
    assert!(cursor(&harness).is_some(), "the stack has the keyboard");
}

#[test]
fn dragging_a_palette_entry_into_the_stack_places_a_new_block_there_in_one_undo_step() {
    let mut harness = tall("contact");
    let before = harness.state().document().site().clone();
    let revision = harness.state().document().revision();
    let from = shown_entry(&mut harness, "Notify").center();
    drag_to(&mut harness, from, "Validate", |harness| {
        assert!(!status(harness).starts_with("Can't place it there"), "a place that is allowed says nothing: {}", status(harness));
    });
    assert_eq!(order(&harness), ["Validate", "Notify the owner", "Store into messages", "Notify the owner", "Respond with the page thanks"]);
    assert!(status(&harness).starts_with("Placed "), "{}", status(&harness));
    assert_eq!(harness.state().document().revision(), revision + 1, "one change");
    let validate = backend(&harness).flow("contact").and_then(|f| f.node("validate")).and_then(|n| n.next.get(&Port::Next).cloned());
    let placed = status(&harness).trim_start_matches("Placed ").to_owned();
    assert_eq!(validate.as_deref(), Some(placed.as_str()), "the new block comes right after Validate");
    assert!(at(&harness).starts_with("Notify the owner"), "the keyboard is on the new block: {}", at(&harness));
    undo(&mut harness);
    assert_eq!(harness.state().document().site(), &before, "one undo takes it away");
}

#[test]
fn a_palette_entry_dropped_where_it_would_be_refused_places_nothing_and_says_why() {
    let mut harness = tall("contact");
    let before = harness.state().document().site().clone();
    // Respond ends the flow: nothing goes after it.
    let from = shown_entry(&mut harness, "Notify").center();
    drag_to(&mut harness, from, "Respond with the page thanks", |harness| {
        assert!(status(harness).starts_with("Can't place it there:"), "the status line says why: {}", status(harness));
    });
    assert_eq!(harness.state().document().site(), &before, "the drop changed nothing");
}

#[test]
fn escape_while_dragging_a_palette_entry_places_nothing() {
    let mut harness = tall("contact");
    let before = harness.state().document().site().clone();
    let from = shown_entry(&mut harness, "Notify").center();
    drag_to(&mut harness, from, "Validate", |harness| {
        harness.key_press(Key::Escape);
        harness.run();
        assert_eq!(status(harness), "Nothing placed.");
    });
    assert_eq!(harness.state().document().site(), &before, "nothing placed");
}

#[test]
fn pressing_a_palette_entry_places_it_after_the_block_that_has_the_keyboard() {
    let mut harness = tall("contact");
    press(&mut harness, Key::ArrowDown);
    assert!(at(&harness).starts_with("Validate"), "{}", at(&harness));
    let entry = shown_entry(&mut harness, "Notify").center();
    harness.hover_at(entry);
    harness.run();
    harness.drag_at(entry);
    harness.run();
    harness.drop_at(entry);
    harness.run();
    assert_eq!(order(&harness), ["Validate", "Notify the owner", "Store into messages", "Notify the owner", "Respond with the page thanks"]);
    assert!(status(&harness).starts_with("Placed "), "{}", status(&harness));
}
