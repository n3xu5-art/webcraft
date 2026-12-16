//! WC-26a: the commands that split a backend into services (`docs/design.md` §22). Each is shown applied and undone as one step,
//! and refused (leaving the site, its history and its revision as they were) with its sentence. The example is
//! `docs/examples/wc26a/shop.webcraft`, with its services as the site has them; `split()` starts from the same shop with none.

use std::path::PathBuf;

use serde_json::json;
use webcraft_edit::{Command, Document, EditError};
use webcraft_model::{Collection, Field, FieldKind, Flow, Node, NodeKind, Service, Trigger, backend_ok};

fn shop() -> Document {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/wc26a/shop.webcraft");
    Document::open_json(&std::fs::read_to_string(path).expect("the example")).expect("opens")
}

/// The shop before it was split: the same flows and collection, no services.
fn whole() -> Document {
    let mut doc = shop();
    let mut site = doc.site().clone();
    site.backend.services.clear();
    site.backend.front = None;
    let text = webcraft_model::file::to_json(&site).expect("saves");
    doc = Document::open_json(&text).expect("opens");
    doc
}

fn done(doc: &mut Document, command: Command) {
    let before = doc.site().clone();
    let steps = doc.revision();
    doc.apply(command).expect("applied");
    assert_eq!(backend_ok(doc.site()), Ok(()));
    assert_ne!(*doc.site(), before, "it changed something");
    assert_ne!(doc.revision(), steps);
    assert!(doc.undo(), "one step");
    assert_eq!(*doc.site(), before, "undo brings back what was");
    assert!(doc.redo());
}

fn refused(doc: &mut Document, command: Command, says: &str) {
    let (site, revision, undoable) = (doc.site().clone(), doc.revision(), doc.can_undo());
    let err = doc.apply(command).expect_err("refused");
    assert!(matches!(err, EditError::Backend(_)), "{err:?}");
    assert!(err.to_string().contains(says), "{err} should say {says:?}");
    assert_eq!(*doc.site(), site, "nothing changed");
    assert_eq!((doc.revision(), doc.can_undo()), (revision, undoable), "no history was made");
}

fn names(doc: &Document) -> Vec<String> {
    doc.site().backend.services.iter().map(|s| s.id.clone()).collect()
}

#[test]
fn the_first_service_takes_everything_and_a_later_one_starts_empty() {
    let mut doc = whole();
    done(&mut doc, Command::AddService { id: "web".into() });
    let all = &doc.site().backend.services[0];
    assert_eq!(all.collections, ["orders"]);
    assert_eq!(all.flows, ["place_order", "take_order", "send_receipt"]);
    assert_eq!(backend_ok(doc.site()), Ok(()), "never half split");
    done(&mut doc, Command::AddService { id: "orders".into() });
    assert_eq!(doc.site().backend.services[1], Service::new("orders"));
    refused(&mut doc, Command::AddService { id: "orders".into() }, "there is already a service \"orders\"");
    refused(&mut doc, Command::AddService { id: "Bad Name".into() }, "service id");
}

#[test]
fn a_flow_or_a_collection_moves_to_another_service() {
    let mut doc = shop();
    done(&mut doc, Command::AddService { id: "extra".into() });
    done(&mut doc, Command::MoveToService { flow: Some("send_receipt".into()), collection: None, service: "extra".into() });
    done(&mut doc, Command::MoveToService { flow: Some("place_order".into()), collection: None, service: "orders".into() });
    refused(
        &mut doc,
        Command::MoveToService { flow: Some("place_order".into()), collection: None, service: "orders".into() },
        "it is already in the service \"orders\"",
    );
    refused(&mut doc, Command::MoveToService { flow: Some("ghost".into()), collection: None, service: "web".into() }, "there is no flow \"ghost\"");
    refused(&mut doc, Command::MoveToService { flow: None, collection: Some("ghost".into()), service: "web".into() }, "no collection \"ghost\"");
    refused(&mut doc, Command::MoveToService { flow: Some("take_order".into()), collection: None, service: "ghost".into() }, "no service \"ghost\"");
    refused(&mut doc, Command::MoveToService { flow: None, collection: None, service: "web".into() }, "the flow or the collection to move");
}

#[test]
fn a_flow_and_the_collection_it_uses_move_together() {
    let mut doc = whole();
    doc.apply(Command::AddService { id: "web".into() }).expect("the first service");
    doc.apply(Command::AddService { id: "orders".into() }).expect("a second");
    // One at a time either move would leave the flow reading another service's data; both in one step is allowed.
    refused(
        &mut doc,
        Command::MoveToService { flow: Some("take_order".into()), collection: None, service: "orders".into() },
        "ask \"web\" by message",
    );
    refused(
        &mut doc,
        Command::MoveToService { flow: None, collection: Some("orders".into()), service: "orders".into() },
        "ask \"orders\" by message",
    );
    done(&mut doc, Command::MoveToService { flow: Some("take_order".into()), collection: Some("orders".into()), service: "orders".into() });
    assert_eq!(doc.site().backend.service_of_flow("take_order"), Some("orders"));
    assert_eq!(doc.site().backend.service_of_collection("orders"), Some("orders"));
}

#[test]
fn a_move_that_breaks_the_data_rule_is_refused_naming_the_node() {
    let mut doc = shop();
    // The orders flow stores into `orders`; moving the collection away would leave its node reading another service's data.
    refused(
        &mut doc,
        Command::MoveToService { flow: None, collection: Some("orders".into()), service: "mail".into() },
        "the flow \"take_order\" is in the service \"orders\", and the collection \"orders\" is in the service \"mail\"",
    );
    refused(&mut doc, Command::MoveToService { flow: Some("take_order".into()), collection: None, service: "web".into() }, "node store");
    // Without a node that uses it, the collection moves freely.
    doc.apply(Command::SetNext { flow: "take_order".into(), node: "store".into(), port: webcraft_model::Port::Next, to: None }).expect("cleared");
    doc.apply(Command::RemoveNode { flow: "take_order".into(), node: "stored".into() }).expect("removed");
    doc.apply(Command::SetStart { flow: "take_order".into(), to: None }).expect("cleared");
    doc.apply(Command::RemoveNode { flow: "take_order".into(), node: "store".into() }).expect("removed");
    done(&mut doc, Command::MoveToService { flow: None, collection: Some("orders".into()), service: "mail".into() });
}

#[test]
fn a_service_is_removed_only_when_it_owns_nothing() {
    let mut doc = shop();
    refused(&mut doc, Command::RemoveService { id: "orders".into() }, "owns the collection \"orders\"");
    refused(&mut doc, Command::RemoveService { id: "mail".into() }, "owns the flow \"send_receipt\"");
    refused(&mut doc, Command::RemoveService { id: "ghost".into() }, "there is no service \"ghost\"");
    doc.apply(Command::AddService { id: "spare".into() }).expect("added");
    done(&mut doc, Command::RemoveService { id: "spare".into() });
    // Emptied by moving what it owns, a service goes; and a front that named it goes with it.
    doc.apply(Command::SetFront { service: Some("mail".into()) }).expect("front");
    doc.apply(Command::MoveToService { flow: Some("send_receipt".into()), collection: None, service: "web".into() }).expect("moved");
    done(&mut doc, Command::RemoveService { id: "mail".into() });
    assert_eq!(doc.site().backend.front, None);
    assert_eq!(names(&doc), ["web", "orders"]);
}

#[test]
fn a_rename_reaches_the_front() {
    let mut doc = shop();
    assert_eq!(doc.site().backend.front.as_deref(), Some("web"));
    done(&mut doc, Command::RenameService { from: "web".into(), to: "pages".into() });
    assert_eq!(doc.site().backend.front.as_deref(), Some("pages"));
    assert_eq!(names(&doc), ["pages", "orders", "mail"]);
    refused(&mut doc, Command::RenameService { from: "pages".into(), to: "mail".into() }, "there is already a service \"mail\"");
    refused(&mut doc, Command::RenameService { from: "ghost".into(), to: "x".into() }, "no service \"ghost\"");
    refused(&mut doc, Command::RenameService { from: "pages".into(), to: "Bad Name".into() }, "service id");
}

#[test]
fn the_front_is_set_and_cleared() {
    let mut doc = shop();
    done(&mut doc, Command::SetFront { service: Some("mail".into()) });
    done(&mut doc, Command::SetFront { service: None });
    refused(&mut doc, Command::SetFront { service: Some("ghost".into()) }, "no service \"ghost\"");
    let mut whole = whole();
    refused(&mut whole, Command::SetFront { service: Some("web".into()) }, "no service \"web\"");
}

#[test]
fn what_is_added_or_removed_in_a_split_site_stays_owned() {
    let mut doc = shop();
    // A new collection and flow go to the front (`web`); removing them takes them out of their service again.
    let notes = Collection { name: "notes".into(), fields: vec![Field::new("body", FieldKind::Text { max: 10 })], shown_to: None };
    doc.apply(Command::AddCollection { collection: notes }).expect("added");
    assert!(doc.site().backend.service("web").is_some_and(|s| s.collections == ["notes"]));
    let flow = Flow {
        id: "nightly".into(),
        trigger: Trigger::Schedule { every: webcraft_model::Every::Day },
        start: None,
        nodes: vec![],
        access: Default::default(),
    };
    doc.apply(Command::AddFlow { flow }).expect("added");
    assert!(doc.site().backend.service("web").is_some_and(|s| s.flows.contains(&"nightly".to_owned())));
    // Its flow may use its own service's collection, and not another's.
    let node = Node::new("n", NodeKind::List { collection: "notes".into(), filter: None, limit: 3 });
    doc.apply(Command::AddNode { flow: "nightly".into(), node }).expect("its own service's");
    let other = Node::new("m", NodeKind::List { collection: "orders".into(), filter: None, limit: 3 });
    refused(&mut doc, Command::AddNode { flow: "nightly".into(), node: other }, "ask \"orders\" by message");
    doc.apply(Command::RemoveNode { flow: "nightly".into(), node: "n".into() }).expect("removed");
    doc.apply(Command::RemoveFlow { id: "nightly".into() }).expect("removed");
    doc.apply(Command::RemoveCollection { name: "notes".into() }).expect("removed");
    assert_eq!(backend_ok(doc.site()), Ok(()));
    assert!(doc.site().backend.service("web").is_some_and(|s| s.collections.is_empty() && s.flows == ["place_order"]));
    // Renaming a collection reaches the service that owns it.
    doc.apply(Command::RenameCollection { from: "orders".into(), to: "sales".into() }).expect("renamed");
    assert_eq!(doc.site().backend.service("orders").map(|s| s.collections.clone()), Some(vec!["sales".to_owned()]));
}

#[test]
fn a_send_is_added_wired_and_judged() {
    let mut doc = shop();
    doc.apply(Command::SetNodeKind { flow: "place_order".into(), node: "placed".into(), kind: NodeKind::Send { message: "order_placed".into() } })
        .expect("same kind");
    refused(
        &mut doc,
        Command::WireInput {
            flow: "place_order".into(),
            node: "placed".into(),
            input: "email".into(),
            from: Some(webcraft_model::Input::wire("trigger", "item")),
        },
        "takes an email, and trigger.item is text of up to",
    );
    refused(
        &mut doc,
        Command::SetNodeKind { flow: "place_order".into(), node: "placed".into(), kind: NodeKind::Send { message: "Bad Name".into() } },
        "message name",
    );
}

#[test]
fn a_handed_over_site_keeps_services_to_the_designer() {
    let mut doc = shop();
    doc.apply(Command::AddService { id: "spare".into() }).expect("added");
    doc.apply(Command::SetHandover { on: true, designer: true }).expect("handed over");
    for command in [
        Command::AddService { id: "x".into() },
        Command::RemoveService { id: "spare".into() },
        Command::RenameService { from: "spare".into(), to: "post".into() },
        Command::MoveToService { flow: Some("send_receipt".into()), collection: None, service: "web".into() },
        Command::SetFront { service: None },
    ] {
        let err = doc.apply(command).expect_err("refused under a handover");
        assert!(err.to_string().contains("The backend can only be changed by the designer"), "{err}");
    }
}

#[test]
fn the_commands_are_data() {
    let mut doc = whole();
    for value in [
        json!({"command": "addService", "id": "web"}),
        json!({"command": "addService", "id": "orders"}),
        json!({"command": "moveToService", "flow": "take_order", "collection": "orders", "service": "orders"}),
        json!({"command": "renameService", "from": "web", "to": "pages"}),
        json!({"command": "setFront", "service": "pages"}),
        json!({"command": "setFront", "service": null}),
    ] {
        let command: Command = serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("{e} for {value}"));
        doc.apply(command).unwrap_or_else(|e| panic!("{e} for {value}"));
    }
    assert_eq!(backend_ok(doc.site()), Ok(()));
    assert_eq!(doc.site().backend.service_of_flow("take_order"), Some("orders"));
}
