//! WC-13d2a: the node view of the Backend area, laid out automatically and worked by keyboard. The example is
//! `docs/examples/wc13b1/contact.webcraft`, and a second flow with an `If` and a `ForEach` is added to it, as the block view's
//! tests do.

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

/// The contact site and its digest flow, with the Backend area open and the flow picked in its list; the keyboard is on the
/// list.
fn backend() -> Harness<'static, App> {
    let (mut harness, _log) = editor();
    harness.set_size(egui::vec2(3000.0, 1500.0));
    harness.state_mut().open_document(Document::new(example()), None);
    harness.state_mut().document_mut().apply(digest()).expect("the flow is added");
    harness.run();
    let ctx = harness.ctx.clone();
    harness.state_mut().run_command(&ctx, &CommandRef::new("view.backend"));
    harness.run_steps(4);
    press(&mut harness, Key::Tab);
    harness
}

fn pick(harness: &mut Harness<'_, App>, flow: &str) {
    let want = format!("{flow}:");
    press(harness, Key::Home);
    for _ in 0..40 {
        if selected_row(harness).is_some_and(|r| r.starts_with(&want)) {
            break;
        }
        press(harness, Key::ArrowDown);
    }
    assert!(selected_row(harness).is_some_and(|r| r.starts_with(&want)), "the flow is picked in the list");
}

/// The node view of `flow`, with the keyboard in it: Ctrl+2 from the list.
fn viewing(flow: &str) -> Harness<'static, App> {
    let mut harness = backend();
    pick(&mut harness, flow);
    press_with(&mut harness, Modifiers::CTRL, Key::Num2);
    assert!(has(&harness, Role::Group, &format!("Nodes of {flow}")), "the node view is shown");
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

/// The node view: a group named "Nodes of" the flow.
fn view<'a>(harness: &'a Harness<'_, App>) -> egui_kittest::Node<'a> {
    harness
        .root()
        .children_recursive()
        .find(|n| n.accesskit_node().role() == Role::Group && n.accesskit_node().label().is_some_and(|l| l.starts_with("Nodes of ")))
        .expect("the node view")
}

/// The role and name of the box, socket or exit the keyboard is on.
fn cursor(harness: &Harness<'_, App>) -> Option<(Role, String)> {
    let node = view(harness).accesskit_node().active_descendant()?;
    Some((node.role(), node.label().unwrap_or_default()))
}

fn at(harness: &Harness<'_, App>) -> String {
    cursor(harness).map(|c| c.1).unwrap_or_default()
}

/// The role and name of everything in the view, in the order of the tree.
fn all(harness: &Harness<'_, App>) -> Vec<(Role, String)> {
    view(harness)
        .children_recursive()
        .filter(|n| n.accesskit_node().role() != Role::GenericContainer)
        .map(|n| (n.accesskit_node().role(), n.accesskit_node().label().unwrap_or_default()))
        .collect()
}

fn names(harness: &Harness<'_, App>, role: Role) -> Vec<String> {
    all(harness).into_iter().filter(|l| l.0 == role).map(|l| l.1).collect()
}

/// The box (or socket) with this name, on the screen.
fn bounds(harness: &Harness<'_, App>, role: Role, label: &str) -> egui::Rect {
    let r = harness.get_by_role_and_label(role, label).accesskit_node().raw_bounds().expect("bounds");
    egui::Rect::from_min_max(egui::pos2(r.x0 as f32, r.y0 as f32), egui::pos2(r.x1 as f32, r.y1 as f32))
}

fn status(harness: &Harness<'_, App>) -> String {
    harness.state().status().to_owned()
}

fn backend_of(harness: &Harness<'_, App>) -> Backend {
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

/// A flow of two nodes, small enough to fit in the view.
fn ping() -> Command {
    serde_json::from_value(json!({
        "command": "addFlow",
        "flow": {
            "id": "ping",
            "trigger": {"type": "request", "method": "get", "path": "/ping", "fields": []},
            "start": "r",
            "nodes": [{"id": "r", "kind": {"type": "respond", "response": {"type": "redirect", "to": "/"}}}]
        }
    }))
    .expect("the flow")
}

fn rows(harness: &Harness<'_, App>, list: &str) -> Vec<String> {
    harness
        .get_by_role_and_label(Role::ListBox, list)
        .children_recursive()
        .filter(|n| n.accesskit_node().role() == Role::ListBoxOption)
        .map(|n| n.accesskit_node().label().unwrap_or_default())
        .collect()
}

/// Whether the node view has the keyboard.
fn in_view(harness: &Harness<'_, App>) -> bool {
    // The tree reports the focus on the view's active descendant, which is a node inside it.
    view(harness).children_recursive().any(|n| n.accesskit_node().is_focused())
}

const TRIGGER_NAME: &str = "When the contact form is sent";

#[test]
fn the_toggle_switches_the_view_by_button_and_by_ctrl_1_and_2_and_is_remembered_for_each_flow() {
    let mut harness = backend();
    pick(&mut harness, "contact");
    assert!(has(&harness, Role::Group, "Blocks of contact"), "blocks are the default");
    assert!(!has(&harness, Role::Group, "Nodes of contact"));
    // The button.
    harness.get_by_label("Nodes").click();
    harness.run();
    assert!(has(&harness, Role::Group, "Nodes of contact"));
    assert!(!has(&harness, Role::Group, "Blocks of contact"));
    assert_eq!(status(&harness), "Showing the nodes.");
    harness.get_by_label("Blocks").click();
    harness.run();
    assert!(has(&harness, Role::Group, "Blocks of contact"));
    assert_eq!(status(&harness), "Showing the blocks.");
    // The keys, which give the view the keyboard.
    press_with(&mut harness, Modifiers::CTRL, Key::Num2);
    assert!(has(&harness, Role::Group, "Nodes of contact"));
    assert!(in_view(&harness), "Ctrl+2 puts the keyboard in the node view: {:?}", focused_role(&harness));
    press_with(&mut harness, Modifiers::CTRL, Key::Num1);
    assert!(has(&harness, Role::Group, "Blocks of contact"));
    press_with(&mut harness, Modifiers::CTRL, Key::Num2);
    // Another flow has its own choice: blocks until it is changed. Back in the list with Shift+Tab, past the two buttons.
    press_n_with(&mut harness, Modifiers::SHIFT, Key::Tab, 3);
    assert!(harness.get_by_role_and_label(Role::Tree, "Backend list").children_recursive().any(|n| n.accesskit_node().is_focused()));
    pick(&mut harness, "digest");
    assert!(has(&harness, Role::Group, "Blocks of digest"), "the choice was for contact only");
    pick(&mut harness, "contact");
    assert!(has(&harness, Role::Group, "Nodes of contact"), "contact is still shown as nodes");
}

fn press_n_with(harness: &mut Harness<'_, App>, modifiers: Modifiers, key: Key, times: usize) {
    for _ in 0..times {
        press_with(harness, modifiers, key);
    }
}

#[test]
fn boxes_and_sockets_have_the_names_the_block_view_gives_and_say_what_they_are_wired_to() {
    let harness = viewing("contact");
    assert_eq!(
        names(&harness, Role::Group),
        [
            TRIGGER_NAME,
            "Validate: name from Request › name, email from Request › email, message from Request › message",
            "Store into messages: name from Validate › name, email from Validate › email, message from Validate › message, topic not set",
            "Notify the owner: New message from the contact form: message from Validate › message",
            "Respond with the page thanks",
        ],
        "a node is a group, named as the block view names its block, in run order, the trigger first"
    );
    let buttons = names(&harness, Role::Button);
    for want in [
        "email input, from Validate › email",
        "topic input, not set",
        "email output, goes to Store › email",
        "message output, goes to Store › message, Notify › message",
        "id output, not used",
        "next exit, goes to Store",
        "next exit, goes to Notify",
    ] {
        assert!(buttons.contains(&want.to_owned()), "{want:?} in {buttons:?}");
    }
    // The trigger's fields are its outputs; a socket is a child of its node.
    let trigger = harness.get_by_role_and_label(Role::Group, TRIGGER_NAME);
    let inside: Vec<String> = trigger
        .children_recursive()
        .filter(|n| n.accesskit_node().role() == Role::Button)
        .map(|n| n.accesskit_node().label().unwrap_or_default())
        .collect();
    assert_eq!(
        inside,
        [
            "name output, goes to Validate › name",
            "email output, goes to Validate › email",
            "message output, goes to Validate › message",
            "time.now output, not used",
            "time.today output, not used"
        ]
    );
    assert_eq!(cursor(&harness), Some((Role::Group, TRIGGER_NAME.to_owned())), "the keyboard starts on the trigger");
    // A socket says its kind in words too, so the colour and the shape are never the only sign.
    let socket = harness.get_by_role_and_label(Role::Button, "email input, from Validate › email");
    assert_eq!(socket.accesskit_node().description().as_deref(), Some("email"));
}

#[test]
fn an_if_and_a_for_each_have_an_exit_each_and_the_nodes_of_a_flow_are_named_in_run_order() {
    let harness = viewing("digest");
    assert_eq!(
        names(&harness, Role::Group),
        [
            "When it is time: every day",
            "List messages",
            "For each: items from All › items",
            "If left equals right: left “a”, right “a”",
            "Notify the owner: Hello: message “hi”",
            "Respond with a redirect to /",
        ]
    );
    let buttons = names(&harness, Role::Button);
    for want in [
        "items input, from All › items",
        "left input, “a”",
        "items output, goes to Loop › items",
        "item output, not used",
        "next exit, goes to Loop",
        "each exit, goes to Gate",
        "done exit, goes to Bye",
        "then exit, goes to Tell",
        "else exit, goes nowhere",
    ] {
        assert!(buttons.contains(&want.to_owned()), "{want:?} in {buttons:?}");
    }
    // A Respond ends the flow: it has no exit.
    let bye = harness.get_by_role_and_label(Role::Group, "Respond with a redirect to /");
    assert_eq!(bye.children_recursive().filter(|n| n.accesskit_node().role() == Role::Button).count(), 0);
}

#[test]
fn columns_follow_the_next_depth_and_the_nodes_not_run_come_last_under_their_heading() {
    let mut harness = viewing("digest");
    let rect = |harness: &Harness<'_, App>, name: &str| bounds(harness, Role::Group, name);
    let (hat, all, each, gate, tell, bye) = (
        rect(&harness, "When it is time: every day"),
        rect(&harness, "List messages"),
        rect(&harness, "For each: items from All › items"),
        rect(&harness, "If left equals right: left “a”, right “a”"),
        rect(&harness, "Notify the owner: Hello: message “hi”"),
        rect(&harness, "Respond with a redirect to /"),
    );
    assert!(
        hat.right() < all.left() && all.right() < each.left() && each.right() < gate.left() && gate.right() < tell.left(),
        "left to right by depth"
    );
    assert_eq!(gate.left(), bye.left(), "the for-each's each and done are in one column");
    assert!(gate.bottom() < bye.top(), "gate runs before bye, so it is above it");
    assert_eq!(hat.top(), all.top());
    // The same flow is laid out the same way in the next frame.
    harness.run();
    assert_eq!(rect(&harness, "If left equals right: left “a”, right “a”"), gate);

    // A node nothing goes to and nothing reads is not run: last, under a heading.
    let node = serde_json::from_value(json!({"id": "spare", "kind": {"type": "notify", "subject": "Spare"}})).expect("node");
    harness.state_mut().document_mut().apply(Command::AddNode { flow: "digest".into(), node }).expect("added");
    harness.run();
    assert!(has(&harness, Role::Heading, "Not run"));
    let spare = rect(&harness, "Notify the owner: Spare: message empty");
    assert!(spare.left() > tell.right(), "in a column of its own after all the others");
    assert!(bounds(&harness, Role::Heading, "Not run").left() <= spare.left() + 1.0);

    // A node that only feeds data is one column left of the node that reads it.
    let value = serde_json::from_value(
        json!({"id": "seed", "kind": {"type": "value", "source": {"type": "literal", "kind": {"type": "text", "max": 100}, "value": "x"}}}),
    )
    .expect("node");
    harness.state_mut().document_mut().apply(Command::AddNode { flow: "digest".into(), node: value }).expect("added");
    harness
        .state_mut()
        .document_mut()
        .apply(Command::WireInput { flow: "digest".into(), node: "tell".into(), input: "message".into(), from: Some(Input::wire("seed", "value")) })
        .expect("wired");
    harness.run();
    let seed = rect(&harness, "Value: “x”");
    let tell = rect(&harness, "Notify the owner: Hello: message from Seed › value");
    assert!(seed.right() < tell.left() && tell.left() - seed.right() < 150.0, "next to the node it feeds");
    assert!(seed.left() > gate.left() - 1.0, "a column left of the notice, which is a column right of gate");
}

#[test]
fn up_and_down_go_along_next_and_left_and_right_along_data_and_page_keys_visit_every_node() {
    let mut harness = viewing("digest");
    assert_eq!(at(&harness), "When it is time: every day");
    press(&mut harness, Key::ArrowDown);
    assert_eq!(at(&harness), "List messages");
    press(&mut harness, Key::ArrowDown);
    assert_eq!(at(&harness), "For each: items from All › items");
    press(&mut harness, Key::ArrowDown);
    assert_eq!(at(&harness), "If left equals right: left “a”, right “a”", "the first exit's node");
    assert_eq!(status(&harness), "Also: Bye", "the status line names the other");
    press(&mut harness, Key::ArrowDown);
    assert_eq!(at(&harness), "Notify the owner: Hello: message “hi”");
    press(&mut harness, Key::ArrowDown);
    assert_eq!(status(&harness), "Nothing runs after this node.");
    press_n(&mut harness, Key::ArrowUp, 2);
    assert_eq!(at(&harness), "For each: items from All › items");
    // Left goes to the node that feeds data in, Right to the one that reads it.
    press(&mut harness, Key::ArrowLeft);
    assert_eq!(at(&harness), "List messages");
    press(&mut harness, Key::ArrowRight);
    assert_eq!(at(&harness), "For each: items from All › items");
    press(&mut harness, Key::ArrowRight);
    assert_eq!(status(&harness), "No node reads this node's data.");
    press(&mut harness, Key::ArrowUp);
    press(&mut harness, Key::ArrowLeft);
    assert_eq!(status(&harness), "No data comes from another node.", "all reads nothing");
    // Page keys, Home and End walk the flat order, the way a screen reader reads the view.
    press(&mut harness, Key::Home);
    assert_eq!(at(&harness), "When it is time: every day");
    press_n(&mut harness, Key::PageDown, 5);
    assert_eq!(at(&harness), "Respond with a redirect to /");
    press(&mut harness, Key::PageUp);
    assert_eq!(at(&harness), "Notify the owner: Hello: message “hi”");
    press(&mut harness, Key::End);
    assert_eq!(at(&harness), "Respond with a redirect to /");

    // Several users: the first, and the rest named.
    let mut harness = viewing("contact");
    press(&mut harness, Key::ArrowDown);
    assert!(at(&harness).starts_with("Validate:"));
    press(&mut harness, Key::ArrowRight);
    assert!(at(&harness).starts_with("Store into messages"));
    assert_eq!(status(&harness), "Also: Notify");
    press(&mut harness, Key::ArrowLeft);
    assert!(at(&harness).starts_with("Validate:"));
    press(&mut harness, Key::ArrowLeft);
    assert_eq!(at(&harness), TRIGGER_NAME, "the request is a source too");
    press(&mut harness, Key::ArrowRight);
    assert!(at(&harness).starts_with("Validate:"), "and the trigger's users are the nodes that read it");
}

#[test]
fn tab_goes_through_the_sockets_and_exits_of_the_node_and_then_leaves_the_view() {
    let mut harness = viewing("contact");
    press_n(&mut harness, Key::ArrowDown, 2);
    assert!(at(&harness).starts_with("Store into messages"));
    let order = [
        "name input, from Validate › name",
        "email input, from Validate › email",
        "message input, from Validate › message",
        "topic input, not set",
        "id output, not used",
        "next exit, goes to Notify",
    ];
    for want in order {
        press(&mut harness, Key::Tab);
        assert_eq!(at(&harness), want);
        assert!(in_view(&harness), "the view keeps the keyboard");
    }
    for want in order.iter().rev().skip(1) {
        press_with(&mut harness, Modifiers::SHIFT, Key::Tab);
        assert_eq!(at(&harness), *want, "Shift+Tab goes back");
    }
    press_with(&mut harness, Modifiers::SHIFT, Key::Tab);
    assert!(at(&harness).starts_with("Store into messages"));
    // From the node itself, Shift+Tab leaves backwards: to the Nodes button.
    press_with(&mut harness, Modifiers::SHIFT, Key::Tab);
    assert!(!in_view(&harness));
    assert_eq!(focused_role(&harness).map(|f| f.1), Some("Nodes".to_owned()));
    // And Tab from the last exit leaves forwards, to the inspector.
    press(&mut harness, Key::Tab);
    assert!(in_view(&harness));
    press_n(&mut harness, Key::Tab, 6);
    assert!(at(&harness).starts_with("next exit"));
    press(&mut harness, Key::Tab);
    assert!(!in_view(&harness), "{:?}", focused_role(&harness));
    assert!(focused_role(&harness).is_some_and(|f| f.1 != "Nodes" && f.1 != "Blocks"), "{:?}", focused_role(&harness));
    // Arrows from a socket move between nodes, from the node it is in; Enter on an output says where it goes.
    press_with(&mut harness, Modifiers::SHIFT, Key::Tab);
    assert!(in_view(&harness));
    assert!(at(&harness).starts_with("next exit"));
    press(&mut harness, Key::ArrowDown);
    assert!(at(&harness).starts_with("Notify the owner"), "Down on an exit goes to the node it leads to: {}", at(&harness));
    press(&mut harness, Key::ArrowUp);
    assert!(at(&harness).starts_with("Store into messages"));
    press_n(&mut harness, Key::Tab, 5);
    assert_eq!(at(&harness), "id output, not used");
    press(&mut harness, Key::Enter);
    assert_eq!(status(&harness), "id output, not used");
}

#[test]
fn enter_on_a_node_picks_it_and_enter_on_an_input_offers_only_what_fits_and_clear_and_wires_it() {
    let mut harness = viewing("contact");
    press_n(&mut harness, Key::ArrowDown, 2);
    press(&mut harness, Key::Enter);
    assert_eq!(status(&harness), "Picked store");
    assert!(selected_row(&harness).is_some_and(|r| r.starts_with("store:")), "the list shows it picked");
    assert!(in_view(&harness), "the view kept the keyboard");

    press_n(&mut harness, Key::Tab, 2);
    assert_eq!(at(&harness), "email input, from Validate › email");
    let before = backend_of(&harness);
    press(&mut harness, Key::Enter);
    assert!(has(&harness, Role::Dialog, "Fill the slot"));
    assert_eq!(status(&harness), "2 outputs fit");
    assert_eq!(rows(&harness, "Fits here"), ["Request › email (email)", "Validate › email (email)", "Clear"]);
    press(&mut harness, Key::Escape);
    assert!(!has(&harness, Role::Dialog, "Fill the slot"));
    assert_eq!(status(&harness), "Cancelled.");
    assert_eq!(backend_of(&harness), before);
    assert_eq!(at(&harness), "email input, from Validate › email", "the keyboard is back where it was");
    assert!(in_view(&harness));
    press(&mut harness, Key::Enter);
    press(&mut harness, Key::Enter);
    assert_eq!(status(&harness), "Filled email");
    let node = backend_of(&harness).flow("contact").and_then(|f| f.node("store")).cloned().expect("store");
    assert_eq!(node.inputs.get("email"), Some(&Input::wire("trigger", "email")));
    assert_eq!(at(&harness), "email input, from Request › email");
    undo(&mut harness);
    assert_eq!(backend_of(&harness), before, "one undo step");
    press(&mut harness, Key::Enter);
    press(&mut harness, Key::End);
    press(&mut harness, Key::Enter);
    assert_eq!(status(&harness), "Cleared email");
    assert_eq!(at(&harness), "email input, empty");
    undo(&mut harness);
    assert_eq!(backend_of(&harness), before);
    // An input nothing fits still offers Clear.
    press_n(&mut harness, Key::Tab, 2);
    assert_eq!(at(&harness), "topic input, not set");
    press(&mut harness, Key::Enter);
    assert!(has(&harness, Role::Dialog, "Fill the slot"));
    assert_eq!(rows(&harness, "Fits here"), ["Clear"]);
    press(&mut harness, Key::Escape);
}

#[test]
fn enter_on_an_exit_lists_the_nodes_it_may_go_to_and_clear_and_a_loop_is_refused_with_its_sentence() {
    let mut harness = viewing("contact");
    press_n(&mut harness, Key::ArrowDown, 2);
    press_n(&mut harness, Key::Tab, 6);
    assert_eq!(at(&harness), "next exit, goes to Notify");
    let before = backend_of(&harness);
    press(&mut harness, Key::Enter);
    assert!(has(&harness, Role::Dialog, "Choose where it goes"));
    assert_eq!(status(&harness), "3 nodes to go to");
    let all = rows(&harness, "Goes to");
    assert_eq!(all.len(), 4);
    assert_eq!(all[0], "Validate (Validate)", "{all:?}");
    assert_eq!(all[1], "Notify (Notify the owner: New message from the contact form)");
    assert_eq!(all[3], "Clear");
    press(&mut harness, Key::Escape);
    assert_eq!(status(&harness), "Cancelled.");
    assert_eq!(at(&harness), "next exit, goes to Notify");
    assert_eq!(backend_of(&harness), before);

    // The respond instead of the notice: the notice is then not run.
    press(&mut harness, Key::Enter);
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::Enter);
    assert_eq!(status(&harness), "next exit now goes to respond");
    assert_eq!(at(&harness), "next exit, goes to Respond");
    let flow = backend_of(&harness).flow("contact").cloned().expect("flow");
    assert_eq!(flow.node("store").and_then(|n| n.next.get(&Port::Next)).map(String::as_str), Some("respond"));
    assert!(has(&harness, Role::Heading, "Not run"), "nothing goes to the notice now");
    undo(&mut harness);
    assert_eq!(backend_of(&harness), before, "one undo step");

    // Clear.
    press(&mut harness, Key::Enter);
    press(&mut harness, Key::End);
    press(&mut harness, Key::Enter);
    assert_eq!(status(&harness), "next exit now goes nowhere");
    assert_eq!(at(&harness), "next exit, goes nowhere");
    undo(&mut harness);

    // A loop: the notice going back to validate. Refused with the model's sentence, and nothing changes.
    press(&mut harness, Key::ArrowDown);
    assert!(at(&harness).starts_with("Notify the owner"), "{}", at(&harness));
    press_n(&mut harness, Key::Tab, 2);
    assert_eq!(at(&harness), "next exit, goes to Respond");
    press(&mut harness, Key::Enter);
    press(&mut harness, Key::Home);
    assert!(rows(&harness, "Goes to")[0].starts_with("Validate"));
    press(&mut harness, Key::Enter);
    assert!(status(&harness).starts_with("Couldn't change the backend:"), "{}", status(&harness));
    assert!(status(&harness).contains("circle"), "{}", status(&harness));
    assert_eq!(backend_of(&harness), before);
    assert!(in_view(&harness));
}

#[test]
fn a_node_is_placed_after_the_one_or_the_exit_that_has_the_keyboard_and_delete_lifts_it() {
    let mut harness = viewing("contact");
    let before = backend_of(&harness);
    // On the trigger: a new first node.
    press(&mut harness, Key::Slash);
    assert!(has(&harness, Role::Dialog, "Place a block"));
    type_search(&mut harness, "value");
    press(&mut harness, Key::Enter);
    let flow = backend_of(&harness).flow("contact").cloned().expect("flow");
    assert_eq!(flow.start.as_deref(), Some("value"));
    assert_eq!(flow.node("value").and_then(|n| n.next.get(&Port::Next)).map(String::as_str), Some("validate"));
    assert!(at(&harness).starts_with("Value:"), "the keyboard is on the new node: {}", at(&harness));
    undo(&mut harness);
    assert_eq!(backend_of(&harness), before);

    // On a node: after it, and the keyboard goes to the new one.
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::Insert);
    type_search(&mut harness, "notif");
    press(&mut harness, Key::Enter);
    assert_eq!(status(&harness), "Placed notify2");
    let flow = backend_of(&harness).flow("contact").cloned().expect("flow");
    assert_eq!(flow.node("validate").and_then(|n| n.next.get(&Port::Next)).map(String::as_str), Some("notify2"));
    assert_eq!(flow.node("notify2").and_then(|n| n.next.get(&Port::Next)).map(String::as_str), Some("store"));
    assert!(at(&harness).starts_with("Notify the owner"), "{}", at(&harness));
    assert!(in_view(&harness));
    undo(&mut harness);
    assert_eq!(backend_of(&harness), before);

    // A node that ends the flow can't go in front of what runs after: said, nothing changes.
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::Insert);
    type_search(&mut harness, "respond");
    press(&mut harness, Key::Enter);
    assert!(status(&harness).contains("has no next exit, so it can't go in front of"), "{}", status(&harness));
    assert_eq!(backend_of(&harness), before);
    assert!(in_view(&harness));

    // At an empty exit: the else of the if. Cancelling places nothing.
    let mut harness = viewing("digest");
    let before = backend_of(&harness);
    press_n(&mut harness, Key::ArrowDown, 3);
    press_n(&mut harness, Key::Tab, 3);
    assert_eq!(at(&harness), "then exit, goes to Tell");
    press(&mut harness, Key::Tab);
    assert_eq!(at(&harness), "else exit, goes nowhere");
    press(&mut harness, Key::Insert);
    press(&mut harness, Key::Escape);
    assert_eq!(backend_of(&harness), before);
    press(&mut harness, Key::Insert);
    type_search(&mut harness, "notif");
    press(&mut harness, Key::Enter);
    let flow = backend_of(&harness).flow("digest").cloned().expect("flow");
    assert_eq!(flow.node("gate").and_then(|n| n.next.get(&Port::Else)).map(String::as_str), Some("notify"));
    undo(&mut harness);
    assert_eq!(backend_of(&harness), before);

    // Delete lifts a node, and says why when it can't.
    let mut harness = viewing("contact");
    let before = backend_of(&harness);
    press(&mut harness, Key::Delete);
    assert!(status(&harness).starts_with("The trigger stays"), "{}", status(&harness));
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::Delete);
    assert!(status(&harness).contains("reads data from \"validate\""), "{}", status(&harness));
    assert_eq!(backend_of(&harness), before);
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::Tab);
    press(&mut harness, Key::Delete);
    assert!(status(&harness).starts_with("Delete lifts a node"), "{}", status(&harness));
    press_with(&mut harness, Modifiers::SHIFT, Key::Tab);
    press(&mut harness, Key::Delete);
    assert_eq!(status(&harness), "Lifted store");
    let flow = backend_of(&harness).flow("contact").cloned().expect("flow");
    assert!(flow.node("store").is_none());
    assert_eq!(flow.node("validate").and_then(|n| n.next.get(&Port::Next)).map(String::as_str), Some("notify"), "the gap closes");
    assert!(at(&harness).starts_with("Validate:"), "the keyboard goes to what ran before: {}", at(&harness));
    undo(&mut harness);
    assert_eq!(backend_of(&harness), before, "one undo step");
}

/// Types into the search field the dialog gave the keyboard.
fn type_search(harness: &mut Harness<'_, App>, text: &str) {
    harness.get_by_role_and_label(Role::TextInput, "Search").type_text(text);
    harness.run();
}

#[test]
fn clicking_a_box_a_socket_or_an_exit_puts_the_keyboard_there() {
    let mut harness = viewing("contact");
    // The view pans to the keyboard, so the box to click is the one in sight.
    press(&mut harness, Key::End);
    assert_eq!(at(&harness), "Respond with the page thanks");
    press(&mut harness, Key::Home);
    harness.get_by_role_and_label(Role::Button, "name output, goes to Validate › name").click();
    harness.run();
    assert_eq!(at(&harness), "name output, goes to Validate › name");
    press(&mut harness, Key::PageDown);
    assert!(at(&harness).starts_with("Validate:"));
    harness.get_by_role_and_label(Role::Button, "next exit, goes to Store").click();
    harness.run();
    assert_eq!(at(&harness), "next exit, goes to Store");
    press(&mut harness, Key::PageDown);
    harness.get_by_role_and_label(Role::Button, "topic input, not set").click();
    harness.run();
    assert_eq!(at(&harness), "topic input, not set");
    assert!(in_view(&harness));
    press(&mut harness, Key::End);
    harness.get_by_role_and_label(Role::Group, "Respond with the page thanks").click();
    harness.run();
    assert_eq!(at(&harness), "Respond with the page thanks");
    assert!(in_view(&harness));
}

#[test]
fn zoom_stays_between_50_and_200_percent_and_f_fits_the_flow() {
    let mut harness = viewing("contact");
    let width = |harness: &Harness<'_, App>| bounds(harness, Role::Group, TRIGGER_NAME).width();
    let at_100 = width(&harness);
    press_with(&mut harness, Modifiers::CTRL, Key::Equals);
    assert_eq!(status(&harness), "Zoom 125%");
    assert!((width(&harness) / at_100 - 1.25).abs() < 0.01);
    press_n_with(&mut harness, Modifiers::CTRL, Key::Equals, 6);
    assert_eq!(status(&harness), "Zoom 200%", "no further than 200%");
    assert!((width(&harness) / at_100 - 2.0).abs() < 0.01);
    press_n_with(&mut harness, Modifiers::CTRL, Key::Minus, 12);
    assert_eq!(status(&harness), "Zoom 50%", "no further than 50%");
    assert!((width(&harness) / at_100 - 0.5).abs() < 0.01);
    assert!(in_view(&harness), "zooming keeps the keyboard");

    // F fits a flow that is small enough to the view, centred, as large as that allows.
    let mut harness = viewing("contact");
    harness.state_mut().document_mut().apply(ping()).expect("the flow is added");
    harness.run();
    press_n_with(&mut harness, Modifiers::SHIFT, Key::Tab, 3);
    pick(&mut harness, "ping");
    press_with(&mut harness, Modifiers::CTRL, Key::Num2);
    press_n_with(&mut harness, Modifiers::CTRL, Key::Equals, 6);
    press(&mut harness, Key::F);
    assert!(status(&harness).starts_with("Fitted the flow at "), "{}", status(&harness));
    let area = view(&harness).accesskit_node().raw_bounds().expect("bounds");
    let area = egui::Rect::from_min_max(egui::pos2(area.x0 as f32, area.y0 as f32), egui::pos2(area.x1 as f32, area.y1 as f32));
    let trigger = bounds(&harness, Role::Group, "When GET /ping is asked");
    let respond = bounds(&harness, Role::Group, "Respond with a redirect to /");
    assert!(area.contains_rect(trigger) && area.contains_rect(respond), "everything is in view: {area:?} {trigger:?} {respond:?}");
    let fitted = trigger.width() / 250.0;
    assert!((0.5..=2.0).contains(&fitted));
    press(&mut harness, Key::F);
    assert!((bounds(&harness, Role::Group, "When GET /ping is asked").width() / 250.0 - fitted).abs() < 0.001, "fitting twice changes nothing");
}

#[test]
fn the_wheel_pans_and_ctrl_and_the_wheel_zooms_and_the_cursor_is_kept_in_sight() {
    let mut harness = viewing("digest");
    let area = view(&harness).accesskit_node().raw_bounds().expect("bounds");
    let middle = egui::pos2(((area.x0 + area.x1) / 2.0) as f32, ((area.y0 + area.y1) / 2.0) as f32);
    let first = bounds(&harness, Role::Group, "When it is time: every day");
    harness.hover_at(middle);
    harness.run();
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        delta: egui::vec2(-40.0, -30.0),
        modifiers: Modifiers::NONE,
    });
    harness.run();
    let moved = bounds(&harness, Role::Group, "When it is time: every day");
    assert!(moved.left() < first.left() - 20.0 && moved.top() < first.top() - 15.0, "the view panned: {first:?} then {moved:?}");
    assert!((moved.width() - first.width()).abs() < 0.01, "and did not zoom");
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        delta: egui::vec2(0.0, 60.0),
        modifiers: Modifiers { ctrl: true, command: true, ..Modifiers::NONE },
    });
    harness.run();
    let zoomed = bounds(&harness, Role::Group, "When it is time: every day");
    assert!(zoomed.width() > moved.width() * 1.05, "Ctrl and the wheel zoomed in: {moved:?} then {zoomed:?}");

    // The keyboard goes where the view isn't: the view pans to it.
    let mut harness = viewing("digest");
    press(&mut harness, Key::End);
    assert_eq!(at(&harness), "Respond with a redirect to /");
    let area = view(&harness).accesskit_node().raw_bounds().expect("bounds");
    let bye = bounds(&harness, Role::Group, "Respond with a redirect to /");
    assert!(bye.right() <= area.x1 as f32 + 0.5 && bye.left() >= area.x0 as f32 - 0.5, "{area:?} {bye:?}");
    press(&mut harness, Key::Home);
    let hat = bounds(&harness, Role::Group, "When it is time: every day");
    assert!(hat.left() >= area.x0 as f32 - 0.5 && hat.top() >= area.y0 as f32 - 0.5, "{area:?} {hat:?}");
}

#[test]
fn space_and_a_drag_pans_the_view_and_a_drag_without_space_does_not() {
    let mut harness = viewing("digest");
    let area = view(&harness).accesskit_node().raw_bounds().expect("bounds");
    let start = egui::pos2(area.x0 as f32 + 20.0, area.y1 as f32 - 20.0);
    let hat = |harness: &Harness<'_, App>| bounds(harness, Role::Group, "When it is time: every day");
    let first = hat(&harness);
    let drag = |harness: &mut Harness<'_, App>, by: egui::Vec2| {
        harness.hover_at(start);
        harness.run();
        harness.drag_at(start);
        harness.run();
        harness.hover_at(start + by);
        harness.run();
        harness.drop_at(start + by);
        harness.run();
    };
    drag(&mut harness, egui::vec2(60.0, 30.0));
    assert_eq!(hat(&harness), first, "a drag alone moves nothing");
    let space = |pressed| egui::Event::Key { key: Key::Space, pressed, modifiers: Modifiers::NONE, repeat: false, physical_key: None };
    harness.event(space(true));
    harness.run();
    drag(&mut harness, egui::vec2(60.0, 30.0));
    harness.event(space(false));
    harness.run();
    let moved = hat(&harness);
    assert!((moved.left() - first.left() - 60.0).abs() < 2.0 && (moved.top() - first.top() - 30.0).abs() < 2.0, "{first:?} then {moved:?}");
}

#[test]
fn an_input_is_offered_what_serve_can_read_not_what_runs_later_and_any_value_node() {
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
    press_n(&mut harness, Key::Tab, 2);
    assert_eq!(at(&harness), "email input, from Request › email");
    press(&mut harness, Key::Enter);
    assert!(has(&harness, Role::Dialog, "Fill the slot"));
    assert_eq!(
        rows(&harness, "Fits here"),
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
