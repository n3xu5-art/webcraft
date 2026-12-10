//! WC-26e: services in the editor, by keyboard: the Backend list's Services group, a service's, a flow's and a collection's
//! inspector, a `Send`'s message, the block view's words and the node view's message wires. The examples are
//! `docs/examples/wc13b1/contact.webcraft` (one flow, no services) and `docs/examples/wc26a/shop.webcraft` (three services).

mod common;

use std::path::PathBuf;

use common::{editor, focused_role, press, press_with};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_edit::{Command, Document};
use webcraft_model::{Backend, NodeKind, Service, Site};
use webcraft_ui::{App, CommandRef};

fn open(example: &str) -> Site {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples").join(example);
    Document::open_json(&std::fs::read_to_string(path).expect("the example")).expect("opens").site().clone()
}

fn contact() -> Site {
    open("wc13b1/contact.webcraft")
}

fn shop() -> Site {
    open("wc26a/shop.webcraft")
}

/// The site, with the Backend area open and the keyboard in its list.
fn loaded(site: Site) -> Harness<'static, App> {
    let (mut harness, _log) = editor();
    harness.set_size(egui::vec2(3000.0, 2400.0));
    harness.state_mut().open_document(Document::new(site), None);
    harness.run();
    let ctx = harness.ctx.clone();
    harness.state_mut().run_command(&ctx, &CommandRef::new("view.backend"));
    harness.run_steps(4);
    press(&mut harness, Key::Tab);
    assert!(in_list(&harness));
    harness
}

fn status(harness: &Harness<'_, App>) -> String {
    harness.state().status().to_owned()
}

fn backend(harness: &Harness<'_, App>) -> Backend {
    harness.state().document().site().backend.clone()
}

fn rows(harness: &Harness<'_, App>) -> Vec<(String, bool)> {
    harness
        .get_by_role_and_label(Role::Tree, "Backend list")
        .children_recursive()
        .filter(|n| n.accesskit_node().role() == Role::TreeItem)
        .map(|n| (n.accesskit_node().label().unwrap_or_default(), n.accesskit_node().is_selected().unwrap_or(false)))
        .collect()
}

fn labels(harness: &Harness<'_, App>) -> Vec<String> {
    rows(harness).into_iter().map(|r| r.0).collect()
}

fn selected(harness: &Harness<'_, App>) -> Option<String> {
    rows(harness).into_iter().find(|r| r.1).map(|r| r.0)
}

fn in_list(harness: &Harness<'_, App>) -> bool {
    match focused_role(harness) {
        Some((Role::Tree, name)) => name == "Backend list",
        Some((Role::TreeItem, name)) => rows(harness).iter().any(|r| r.0 == name),
        _ => false,
    }
}

/// Moves the list's selection to the row with exactly this label, by arrow keys. `nth` counts rows with the same label.
fn walk_to_nth(harness: &mut Harness<'_, App>, label: &str, nth: usize) {
    assert!(in_list(harness), "the keyboard is in the list: {:?}", focused_role(harness));
    let at = labels(harness)
        .iter()
        .enumerate()
        .filter(|(_, l)| *l == label)
        .nth(nth)
        .map(|(i, _)| i)
        .unwrap_or_else(|| panic!("no row {label:?}: {:?}", labels(harness)));
    press(harness, Key::Home);
    for _ in 0..at {
        press(harness, Key::ArrowDown);
    }
    assert_eq!(selected(harness).as_deref(), Some(label));
}

fn walk_to(harness: &mut Harness<'_, App>, label: &str) {
    walk_to_nth(harness, label, 0);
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

fn tab_to(harness: &mut Harness<'_, App>, role: Role, label: &str) {
    for _ in 0..60 {
        if focused_role(harness) == Some((role, label.to_owned())) {
            return;
        }
        press(harness, Key::Tab);
    }
    // A change redraws the form, and the keyboard may be somewhere else when it does: the control is then given it, as the
    // accessibility tree's own Focus action does.
    harness.get_by_role_and_label(role, label).focus();
    harness.run();
    assert_eq!(focused_role(harness), Some((role, label.to_owned())));
}

fn choose(harness: &mut Harness<'_, App>, combo: &str, item: &str) {
    tab_to(harness, Role::ComboBox, combo);
    press(harness, Key::Enter);
    for _ in 0..24 {
        if focused_role(harness) == Some((Role::Button, item.to_owned())) {
            press(harness, Key::Enter);
            // The list it opened stays on screen until it is dismissed: the keyboard goes back to the combo box.
            press(harness, Key::Escape);
            harness.get_by_role_and_label(Role::ComboBox, combo).focus();
            harness.run();
            return;
        }
        press(harness, Key::ArrowDown);
    }
    panic!("the keyboard never reached {item:?} in {combo:?}: {:?}", focused_role(harness));
}

fn into_inspector(harness: &mut Harness<'_, App>) {
    assert!(in_list(harness));
    press(harness, Key::Enter);
}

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

fn has(harness: &Harness<'_, App>, role: Role, label: &str) -> bool {
    harness.query_by_role_and_label(role, label).is_some()
}

/// Names the thing the Add question makes (Insert, then the name, then Enter).
fn add_named(harness: &mut Harness<'_, App>, name: &str) {
    press(harness, Key::Insert);
    assert!(has(harness, Role::Dialog, "Add to the backend"));
    if focused_role(harness).is_some_and(|(role, _)| role == Role::ListBoxOption) {
        press(harness, Key::Tab);
    }
    type_over(harness, Role::TextInput, "Name", name);
    press(harness, Key::Enter);
    assert!(!has(harness, Role::Dialog, "Add to the backend"), "{}", status(harness));
}

fn service(id: &str, collections: &[&str], flows: &[&str]) -> Service {
    Service { id: id.into(), collections: collections.iter().map(|c| (*c).into()).collect(), flows: flows.iter().map(|f| (*f).into()).collect() }
}

/// The contact site split into `main` (everything) and `extra` (nothing).
fn split_contact() -> Site {
    let mut doc = Document::new(contact());
    doc.apply(Command::AddService { id: "main".into() }).expect("the first service");
    doc.apply(Command::AddService { id: "extra".into() }).expect("the second service");
    doc.site().clone()
}

#[test]
fn a_site_without_services_has_a_services_group_with_one_row_that_adds_the_first_and_says_everything_is_in_it() {
    let mut harness = loaded(contact());
    let list = labels(&harness);
    assert_eq!(&list[list.len() - 4..], ["Services", "Add a service", "Sign-in", "Roles"]);
    walk_to(&mut harness, "Add a service");
    press(&mut harness, Key::Enter);
    assert!(has(&harness, Role::Dialog, "Add to the backend"));
    assert_eq!(focused_role(&harness), Some((Role::TextInput, "Name".to_owned())));
    type_over(&mut harness, Role::TextInput, "Name", "main");
    press(&mut harness, Key::Enter);
    assert_eq!(backend(&harness).services, [service("main", &["messages"], &["contact"])]);
    assert!(status(&harness).starts_with("Added the service main."), "{}", status(&harness));
    assert!(status(&harness).contains("Everything is in it"), "{}", status(&harness));
    // Services › main › Collections / Flows, with the collection and the flow under them; Sign-in and Roles stay where they were.
    let list = labels(&harness);
    assert!(!list.contains(&"Add a service".to_owned()));
    let at = |label: &str| list.iter().position(|l| l == label).unwrap_or_else(|| panic!("{label:?} in {list:?}"));
    assert!(at("Services") < at("main") && at("main") < at("messages") && at("messages") < at("contact: a form is sent"));
    assert_eq!(list.iter().filter(|l| *l == "Collections").count(), 1, "one Collections group, inside the service");
    assert_eq!(&list[list.len() - 2..], ["Sign-in", "Roles"]);
    // Undo takes the service away in one step, and the list goes back to what it was.
    {
        let ctx = harness.ctx.clone();
        harness.state_mut().run_command(&ctx, &CommandRef::new("edit.undo"));
    }
    harness.run();
    assert!(backend(&harness).services.is_empty());
    assert!(labels(&harness).contains(&"Add a service".to_owned()));
}

#[test]
fn insert_on_the_services_group_adds_a_service_with_a_fresh_name_and_f2_and_delete_work_on_it() {
    let mut harness = loaded(split_contact());
    walk_to(&mut harness, "Services");
    press(&mut harness, Key::Insert);
    assert!(has(&harness, Role::Dialog, "Add to the backend"));
    assert_eq!(harness.get_by_role_and_label(Role::TextInput, "Name").value().as_deref(), Some("service"));
    press(&mut harness, Key::Escape);
    add_named(&mut harness, "third");
    assert_eq!(backend(&harness).services.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["main", "extra", "third"]);
    // A new service owns nothing, so it can go; one that owns something is refused with the model's sentence.
    assert_eq!(selected(&harness).as_deref(), Some("third"));
    press(&mut harness, Key::Delete);
    assert_eq!(status(&harness), "Removed the service third");
    walk_to(&mut harness, "main");
    press(&mut harness, Key::Delete);
    assert!(status(&harness).starts_with("Couldn't change the backend:"), "{}", status(&harness));
    assert!(status(&harness).contains("owns the collection"), "{}", status(&harness));
    assert_eq!(backend(&harness).services.len(), 2);
    // Insert on a service's Flows group adds a flow to that service, not to the first.
    walk_to_nth(&mut harness, "Flows", 1);
    add_named_flow(&mut harness, "later");
    assert_eq!(backend(&harness).services[1], service("extra", &[], &["later"]));
}

/// Insert in a Flows group asks what kind of flow, and then its name: the first kind is chosen.
fn add_named_flow(harness: &mut Harness<'_, App>, name: &str) {
    press(harness, Key::Insert);
    assert!(has(harness, Role::Dialog, "Add to the backend"));
    press(harness, Key::Tab);
    type_over(harness, Role::TextInput, "Name", name);
    press(harness, Key::Enter);
    assert!(!has(harness, Role::Dialog, "Add to the backend"), "{}", status(harness));
}

#[test]
fn a_flow_and_its_collection_move_together_in_one_command_and_one_undo_step() {
    let mut harness = loaded(split_contact());
    walk_to(&mut harness, "contact: a form is sent");
    into_inspector(&mut harness);
    // The choice is there with the service the flow is in, and offers to move the collection with it.
    tab_to(&mut harness, Role::ComboBox, "Service");
    assert_eq!(harness.get_by_role_and_label(Role::ComboBox, "Service").value().as_deref(), Some("main"));
    choose(&mut harness, "Service", "extra: Move with messages");
    assert_eq!(status(&harness), "Moved the flow contact and the collection messages to the service extra");
    assert_eq!(backend(&harness).services, [service("main", &[], &[]), service("extra", &["messages"], &["contact"])]);
    {
        let ctx = harness.ctx.clone();
        harness.state_mut().run_command(&ctx, &CommandRef::new("edit.undo"));
    }
    harness.run();
    assert_eq!(backend(&harness).services, [service("main", &["messages"], &["contact"]), service("extra", &[], &[])]);
}

#[test]
fn a_move_that_would_break_the_data_rule_is_refused_with_the_models_sentence_naming_the_node() {
    let mut harness = loaded(split_contact());
    walk_to(&mut harness, "contact: a form is sent");
    into_inspector(&mut harness);
    choose(&mut harness, "Service", "extra");
    assert!(status(&harness).starts_with("Couldn't change the backend:"), "{}", status(&harness));
    assert!(status(&harness).contains("node store"), "the node is named: {}", status(&harness));
    assert!(status(&harness).contains("a service keeps its own data"), "{}", status(&harness));
    assert_eq!(backend(&harness).services, [service("main", &["messages"], &["contact"]), service("extra", &[], &[])]);
    // The collection's own choice offers the flow too, and refuses a plain move the same way.
    into_list(&mut harness);
    walk_to(&mut harness, "messages");
    into_inspector(&mut harness);
    choose(&mut harness, "Service", "extra");
    assert!(status(&harness).starts_with("Couldn't change the backend:"), "{}", status(&harness));
    choose(&mut harness, "Service", "extra: Move with contact");
    assert_eq!(status(&harness), "Moved the collection messages and the flow contact to the service extra");
}

#[test]
fn renaming_a_service_by_f2_changes_the_front_that_names_it() {
    let mut harness = loaded(split_contact());
    walk_to(&mut harness, "extra");
    into_inspector(&mut harness);
    // Choosing the front: the check box is a plain choice, and the list says it in words.
    tab_to(&mut harness, Role::CheckBox, "Serves the pages");
    press(&mut harness, Key::Space);
    assert_eq!(backend(&harness).front.as_deref(), Some("extra"));
    assert_eq!(status(&harness), "The pages are served by the service extra");
    assert!(labels(&harness).contains(&"extra, serves the pages".to_owned()), "{:?}", labels(&harness));
    // Rename it.
    into_list(&mut harness);
    walk_to(&mut harness, "extra, serves the pages");
    press(&mut harness, Key::F2);
    assert!(has(&harness, Role::Dialog, "Rename"));
    type_over(&mut harness, Role::TextInput, "New name", "shopfront");
    press(&mut harness, Key::Enter);
    assert_eq!(backend(&harness).front.as_deref(), Some("shopfront"));
    assert_eq!(backend(&harness).services[1].id, "shopfront");
    assert_eq!(selected(&harness).as_deref(), Some("shopfront, serves the pages"));
    // And the front can be given up again.
    into_inspector(&mut harness);
    tab_to(&mut harness, Role::CheckBox, "Serves the pages");
    press(&mut harness, Key::Space);
    assert_eq!(backend(&harness).front, None);
    assert_eq!(status(&harness), "No service serves the pages now.");
}

#[test]
fn a_service_says_what_it_owns_and_the_messages_it_sends_and_takes_as_links_to_the_flows() {
    let mut harness = loaded(shop());
    walk_to(&mut harness, "orders");
    into_inspector(&mut harness);
    for link in ["Collection orders", "Flow take_order", "Sends order_stored, flow take_order", "Takes order_placed, flow take_order"] {
        assert!(has(&harness, Role::Link, link), "{link}");
    }
    harness.get_by_role_and_label(Role::Link, "Takes order_placed, flow take_order").focus();
    press(&mut harness, Key::Enter);
    assert_eq!(selected(&harness).as_deref(), Some("take_order: a message"));
    assert_eq!(status(&harness), "Picked the flow take_order");
}

#[test]
fn a_sends_message_is_a_choice_of_the_sites_messages_or_a_new_one_with_its_flow_and_typing_still_works() {
    let mut harness = loaded(shop());
    walk_to(&mut harness, "placed: send");
    into_inspector(&mut harness);
    assert_eq!(harness.get_by_role_and_label(Role::ComboBox, "Message").value().as_deref(), Some("order_placed"));
    assert!(has(&harness, Role::Link, "Taken in the service orders, flow take_order"));
    choose(&mut harness, "Message", "order_stored");
    assert_eq!(backend(&harness).flows[0].nodes[0].kind, NodeKind::Send { message: "order_stored".into() });
    assert!(has(&harness, Role::Link, "Taken in the service mail, flow send_receipt"), "the receiver's service follows the message");
    // A new message: asks for the name, and offers to make the flow that takes it.
    // (The question opens at once, so the list it came from is not dismissed afterwards, as `choose` does.)
    tab_to(&mut harness, Role::ComboBox, "Message");
    press(&mut harness, Key::Enter);
    for _ in 0..24 {
        if focused_role(&harness) == Some((Role::Button, "A new message…".to_owned())) {
            break;
        }
        press(&mut harness, Key::ArrowDown);
    }
    press(&mut harness, Key::Enter);
    assert!(has(&harness, Role::Dialog, "A new message"));
    type_over(&mut harness, Role::TextInput, "Name of the new message", "order_lost");
    press(&mut harness, Key::Enter);
    assert!(!has(&harness, Role::Dialog, "A new message"), "{}", status(&harness));
    let b = backend(&harness);
    assert_eq!(b.flows[0].nodes[0].kind, NodeKind::Send { message: "order_lost".into() });
    assert!(b.flow_taking("order_lost").is_some(), "the flow that takes it was made");
    assert!(status(&harness).contains("Made the flow that takes it: order_lost in the service web"), "{}", status(&harness));
    // Typing a name still works, and a name nobody takes is told so.
    into_list(&mut harness);
    walk_to(&mut harness, "placed: send");
    into_inspector(&mut harness);
    tab_to(&mut harness, Role::TextInput, "Message name");
    type_over(&mut harness, Role::TextInput, "Message name", "nothing_yet");
    press(&mut harness, Key::Enter);
    assert_eq!(backend(&harness).flows[0].nodes[0].kind, NodeKind::Send { message: "nothing_yet".into() });
    assert!(has(&harness, Role::Label, "No flow takes this message yet."));
}

fn block_names(harness: &Harness<'_, App>) -> Vec<String> {
    harness
        .root()
        .children_recursive()
        .filter(|n| n.accesskit_node().label().is_some())
        .filter(|n| n.accesskit_node().role() != Role::GenericContainer)
        .filter_map(|n| n.accesskit_node().label())
        .collect()
}

#[test]
fn the_block_view_says_where_a_send_goes_or_that_nobody_takes_it() {
    let mut harness = loaded(shop());
    walk_to(&mut harness, "place_order: a form is sent");
    assert!(block_names(&harness).iter().any(|n| n.starts_with("Send order_placed to orders")), "{:?}", block_names(&harness));
    // A message nobody takes.
    harness
        .state_mut()
        .document_mut()
        .apply(Command::SetNodeKind { flow: "place_order".into(), node: "placed".into(), kind: NodeKind::Send { message: "lost".into() } })
        .expect("set");
    harness.run();
    assert!(block_names(&harness).iter().any(|n| n.starts_with("Send lost: nobody takes it")), "{:?}", block_names(&harness));
}

/// The node view of `flow` in the shop, with the keyboard in it.
fn nodes_of(flow: &str) -> Harness<'static, App> {
    let mut harness = loaded(shop());
    let at = labels(&harness).iter().position(|l| l.starts_with(&format!("{flow}:"))).expect("the flow");
    press(&mut harness, Key::Home);
    for _ in 0..at {
        press(&mut harness, Key::ArrowDown);
    }
    press_with(&mut harness, Modifiers::CTRL, Key::Num2);
    assert!(has(&harness, Role::Group, &format!("Nodes of {flow}")));
    harness
}

fn cursor(harness: &Harness<'_, App>) -> Option<(Role, String)> {
    let view = harness
        .root()
        .children_recursive()
        .find(|n| n.accesskit_node().role() == Role::Group && n.accesskit_node().label().is_some_and(|l| l.starts_with("Nodes of ")))
        .expect("the node view");
    let node = view.accesskit_node().active_descendant()?;
    Some((node.role(), node.label().unwrap_or_default()))
}

#[test]
fn a_sends_node_has_a_message_wire_stub_that_names_the_receiver_and_enter_picks_the_receiving_flow() {
    let mut harness = nodes_of("place_order");
    let wire = "Message wire order_placed, to orders › take_order, in the service web";
    assert!(has(&harness, Role::Button, wire), "{:?}", block_names(&harness));
    // The box names its service, and so does its input.
    assert!(has(&harness, Role::Group, "Send order_placed to orders: item from Request › item, email from Request › email, in the service web"));
    // Down to the Send, Tab along its parts to the stub, Enter.
    press(&mut harness, Key::ArrowDown);
    assert!(cursor(&harness).is_some_and(|c| c.1.starts_with("Send order_placed to orders")), "{:?}", cursor(&harness));
    let mut guard = 0;
    while cursor(&harness).map(|c| c.1).as_deref() != Some(wire) {
        press(&mut harness, Key::Tab);
        guard += 1;
        assert!(guard < 12, "Tab never reached the stub: {:?}", cursor(&harness));
    }
    press(&mut harness, Key::Enter);
    assert_eq!(selected(&harness).as_deref(), Some("take_order: a message"));
    assert_eq!(status(&harness), "Picked the flow take_order");
    // The receiving flow's trigger shows where it comes from, and its box says its service.
    assert!(has(&harness, Role::Group, "When the message order_placed arrives, in the service orders"));
    assert!(has(&harness, Role::Button, "Message wire order_placed, from web › place_order, in the service orders"));
    // Enter on that goes back to the sending node.
    press(&mut harness, Key::Home);
    press(&mut harness, Key::Tab);
    let mut guard = 0;
    while cursor(&harness).is_none_or(|c| !c.1.starts_with("Message wire")) {
        press(&mut harness, Key::Tab);
        guard += 1;
        assert!(guard < 12, "Tab never reached the stub: {:?}", cursor(&harness));
    }
    press(&mut harness, Key::Enter);
    assert_eq!(selected(&harness).as_deref(), Some("placed: send"));
}

#[test]
fn a_send_nobody_takes_has_a_stub_that_says_so_and_enter_says_what_to_do() {
    let mut harness = nodes_of("place_order");
    harness
        .state_mut()
        .document_mut()
        .apply(Command::SetNodeKind { flow: "place_order".into(), node: "placed".into(), kind: NodeKind::Send { message: "lost".into() } })
        .expect("set");
    harness.run();
    let wire = "Message wire lost, nobody takes it, in the service web";
    assert!(has(&harness, Role::Button, wire), "{:?}", block_names(&harness));
    press(&mut harness, Key::ArrowDown);
    let mut guard = 0;
    while cursor(&harness).map(|c| c.1).as_deref() != Some(wire) {
        press(&mut harness, Key::Tab);
        guard += 1;
        assert!(guard < 12);
    }
    press(&mut harness, Key::Enter);
    assert!(status(&harness).starts_with("No flow takes this message yet."), "{}", status(&harness));
}

#[test]
fn the_problem_for_an_untaken_message_picks_the_send_node_in_the_backend_area() {
    let mut site = shop();
    site.backend.flows[0].nodes[0].kind = NodeKind::Send { message: "lost".into() };
    let (mut harness, _log) = editor();
    harness.set_size(egui::vec2(3000.0, 1500.0));
    harness.state_mut().open_document(Document::new(site), None);
    harness.run();
    let sentence = "The node \"placed\" of the flow \"place_order\" sends the message \"lost\", which no flow takes. Make a flow triggered by that message in Backend before publishing.";
    let row = harness.get_by_role_and_label(Role::ListItem, sentence);
    row.click();
    harness.run();
    press(&mut harness, Key::Enter);
    harness.run_steps(4);
    assert!(has(&harness, Role::Region, "Backend"), "the Backend area is shown");
    assert_eq!(selected(&harness).as_deref(), Some("placed: send"), "{}", status(&harness));
}

#[test]
fn a_site_without_services_shows_no_service_anywhere() {
    let mut harness = loaded(contact());
    walk_to(&mut harness, "contact: a form is sent");
    // The blocks and the node view, the inspector of a flow, a collection and a node.
    let words = |harness: &Harness<'_, App>| block_names(harness).into_iter().filter(|n| n.to_lowercase().contains("service")).collect::<Vec<_>>();
    assert_eq!(words(&harness), ["Services", "Add a service"], "only the list's Services group has the word, holding one row that adds the first");
    press_with(&mut harness, Modifiers::CTRL, Key::Num2);
    assert_eq!(words(&harness), ["Services", "Add a service"]);
    into_list(&mut harness);
    into_inspector(&mut harness);
    assert!(!has(&harness, Role::ComboBox, "Service"));
    assert_eq!(words(&harness), ["Services", "Add a service"]);
    into_list(&mut harness);
    walk_to(&mut harness, "messages");
    into_inspector(&mut harness);
    assert!(!has(&harness, Role::ComboBox, "Service"));
    assert_eq!(words(&harness), ["Services", "Add a service"]);
}

#[test]
fn a_send_in_a_site_without_services_has_its_wire_to_a_flow_but_no_service_is_said() {
    let mut site = shop();
    site.backend.services.clear();
    site.backend.front = None;
    let mut harness = loaded(site);
    let at = labels(&harness).iter().position(|l| l.starts_with("place_order:")).expect("the flow");
    press(&mut harness, Key::Home);
    for _ in 0..at {
        press(&mut harness, Key::ArrowDown);
    }
    assert!(block_names(&harness).iter().any(|n| n.starts_with("Send the message order_placed")), "{:?}", block_names(&harness));
    press_with(&mut harness, Modifiers::CTRL, Key::Num2);
    assert!(has(&harness, Role::Button, "Message wire order_placed, to take_order"));
    let said: Vec<String> = block_names(&harness).into_iter().filter(|n| n.to_lowercase().contains("service")).collect();
    assert_eq!(said, ["Services", "Add a service"], "{said:?}");
}
