//! WC-13b1: the commands that change a site's backend. Each is shown applied (and undone), and refused (leaving the site, its
//! history and its revision as they were) with its sentence. The example is `docs/examples/wc13b1/contact.webcraft`.

use std::path::PathBuf;

use serde_json::json;
use webcraft_edit::{After, Command, Document, EditError};
use webcraft_model::{Collection, Element, Field, FieldKind, Flow, Input, Literal, Node, NodeKind, Port, Response, Tag, Trigger, backend_ok};

fn contact() -> Document {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/wc13b1/contact.webcraft");
    Document::open_json(&std::fs::read_to_string(path).expect("the example")).expect("opens")
}

fn text(max: u32) -> FieldKind {
    FieldKind::Text { max }
}

/// Applies the command, checks the backend is still valid, and that undo brings back exactly what was.
fn done(doc: &mut Document, command: Command) {
    let before = doc.site().clone();
    doc.apply(command).expect("applied");
    assert_eq!(backend_ok(doc.site()), Ok(()));
    assert_ne!(*doc.site(), before, "it changed something");
    assert!(doc.undo());
    assert_eq!(*doc.site(), before, "undo brings back what was");
    assert!(doc.redo());
}

/// Refuses the command with a sentence holding `says`, and changes nothing: not the site, not the history, not the revision.
fn refused(doc: &mut Document, command: Command, says: &str) {
    let (site, revision, undoable) = (doc.site().clone(), doc.revision(), doc.can_undo());
    let err = doc.apply(command).expect_err("refused");
    assert!(matches!(err, EditError::Backend(_)), "{err:?}");
    assert!(err.to_string().contains(says), "{err} should say {says:?}");
    assert_eq!(*doc.site(), site, "nothing changed");
    assert_eq!((doc.revision(), doc.can_undo()), (revision, undoable), "no history was made");
}

fn flow_node<'a>(doc: &'a Document, id: &str) -> &'a Node {
    doc.site().backend.flow("contact").and_then(|f| f.node(id)).expect("the node")
}

fn notes() -> Collection {
    Collection { name: "notes".into(), fields: vec![Field::new("body", text(100)).required()], shown_to: None }
}

#[test]
fn a_collection_is_added_renamed_and_removed() {
    let mut doc = contact();
    done(&mut doc, Command::AddCollection { collection: notes() });
    refused(&mut doc, Command::AddCollection { collection: notes() }, "two collections are called");
    refused(
        &mut doc,
        Command::AddCollection { collection: Collection { name: "Bad Name".into(), fields: vec![], shown_to: None } },
        "collection name",
    );
    let refs = Collection { name: "tagged".into(), fields: vec![Field::new("note", FieldKind::Ref { collection: "ghost".into() })], shown_to: None };
    refused(&mut doc, Command::AddCollection { collection: refs }, "no collection \"ghost\"");
    done(&mut doc, Command::RemoveCollection { name: "notes".into() });
    refused(&mut doc, Command::RemoveCollection { name: "ghost".into() }, "there is no collection \"ghost\"");
}

#[test]
fn removing_a_collection_a_node_or_a_ref_uses_is_refused() {
    let mut doc = contact();
    refused(&mut doc, Command::RemoveCollection { name: "messages".into() }, "no collection \"messages\"");
    doc.apply(Command::AddCollection { collection: notes() }).expect("added");
    let by = Collection { name: "by".into(), fields: vec![Field::new("note", FieldKind::Ref { collection: "notes".into() })], shown_to: None };
    doc.apply(Command::AddCollection { collection: by }).expect("added");
    refused(&mut doc, Command::RemoveCollection { name: "notes".into() }, "no collection \"notes\" to refer to");
}

#[test]
fn renaming_a_collection_reaches_every_ref_and_node() {
    let mut doc = contact();
    let by = Collection {
        name: "by".into(),
        fields: vec![
            Field::new("note", FieldKind::Ref { collection: "messages".into() }),
            Field::new("many", FieldKind::List { of: Box::new(FieldKind::Ref { collection: "messages".into() }) }),
        ],
        shown_to: None,
    };
    doc.apply(Command::AddCollection { collection: by }).expect("added");
    let change = NodeKind::Update { collection: "messages".into() };
    let remove = NodeKind::Delete { collection: "messages".into(), with_referrers: true };
    for (id, kind) in [("change", change), ("remove", remove)] {
        doc.apply(Command::AddNode { flow: "contact".into(), node: Node::new(id, kind) }).expect("added");
    }
    done(&mut doc, Command::RenameCollection { from: "messages".into(), to: "inbox".into() });
    for node in ["store", "change", "remove"] {
        assert_eq!(flow_node(&doc, node).kind.collection(), Some("inbox"), "{node}");
    }
    let by = doc.site().backend.collection("by").expect("by");
    assert_eq!(by.fields[0].kind, FieldKind::Ref { collection: "inbox".into() });
    assert_eq!(by.fields[1].kind, FieldKind::List { of: Box::new(FieldKind::Ref { collection: "inbox".into() }) });
    refused(&mut doc, Command::RenameCollection { from: "inbox".into(), to: "by".into() }, "two collections are called");
    refused(&mut doc, Command::RenameCollection { from: "inbox".into(), to: "Bad".into() }, "collection name");
    refused(&mut doc, Command::RenameCollection { from: "ghost".into(), to: "x".into() }, "there is no collection");
}

#[test]
fn a_field_is_added_renamed_and_removed() {
    let mut doc = contact();
    let add = |name: &str, kind| Command::AddField { collection: "messages".into(), field: Field::new(name, kind) };
    done(&mut doc, add("phone", text(40)));
    refused(&mut doc, add("name", text(10)), "is there twice");
    refused(&mut doc, add("id", text(10)), "can't be called id");
    refused(&mut doc, add("x", text(0)), "1 to 1000");
    refused(&mut doc, Command::AddField { collection: "ghost".into(), field: Field::new("x", text(5)) }, "there is no collection");
    // The topic isn't wired anywhere, so it can go; the message is wired from the store's input.
    done(&mut doc, Command::RemoveField { collection: "messages".into(), name: "topic".into() });
    refused(&mut doc, Command::RemoveField { collection: "messages".into(), name: "message".into() }, "has no input \"message\"");
    refused(&mut doc, Command::RemoveField { collection: "messages".into(), name: "ghost".into() }, "has no field \"ghost\"");
}

#[test]
fn renaming_a_field_reaches_the_inputs_the_filters_and_the_wires() {
    let mut doc = contact();
    let list = Node::new("recent", NodeKind::List { collection: "messages".into(), filter: Some("email".into()), limit: 5 })
        .with_input("value", Input::wire("validate", "email"));
    let get = Node::new("one", NodeKind::Get { collection: "messages".into() }).with_input("id", Input::wire("store", "id"));
    let notify = Node::new("tell", NodeKind::Notify { subject: "s".into() }).with_input("message", Input::wire("one", "message"));
    let change = Node::new("change", NodeKind::Update { collection: "messages".into() }).with_input("message", Input::wire("validate", "message"));
    let second = webcraft_model::RepeatFilter {
        field: "message".into(),
        by: webcraft_model::FilterBy::IsNot(webcraft_model::Literal::Text("a".into())),
        and: None,
    };
    let filter = webcraft_model::RepeatFilter {
        field: "email".into(),
        by: webcraft_model::FilterBy::Is(webcraft_model::Literal::Text("a@example.org".into())),
        and: Some(Box::new(second)),
    };
    let count = Node::new("count", NodeKind::Total { collection: "messages".into(), filter: Some(filter), sum: None });
    for node in [list, get, notify, change, count] {
        doc.apply(Command::AddNode { flow: "contact".into(), node }).expect("added");
    }
    done(&mut doc, Command::RenameField { collection: "messages".into(), from: "message".into(), to: "body".into() });
    for node in ["store", "change"] {
        assert!(flow_node(&doc, node).inputs.contains_key("body") && !flow_node(&doc, node).inputs.contains_key("message"), "{node}");
    }
    let NodeKind::Total { filter: Some(filter), .. } = &flow_node(&doc, "count").kind else { panic!("a total") };
    assert_eq!(filter.each().map(|f| f.field.as_str()).collect::<Vec<_>>(), ["email", "body"], "a filter after another follows it too");
    assert_eq!(flow_node(&doc, "tell").inputs.get("message"), Some(&Input::wire("one", "body")), "a wire from a get follows the field");
    assert_eq!(flow_node(&doc, "validate").inputs.len(), 3, "a validate's own fields are its own");
    assert_eq!(
        flow_node(&doc, "notify").inputs.get("message"),
        Some(&Input::wire("validate", "message")),
        "a validate's output is not the collection's"
    );
    done(&mut doc, Command::RenameField { collection: "messages".into(), from: "email".into(), to: "address".into() });
    assert!(matches!(&flow_node(&doc, "recent").kind, NodeKind::List { filter: Some(f), .. } if f == "address"));
    refused(&mut doc, Command::RenameField { collection: "messages".into(), from: "name".into(), to: "topic".into() }, "is there twice");
    refused(&mut doc, Command::RenameField { collection: "messages".into(), from: "ghost".into(), to: "x".into() }, "has no field");
}

#[test]
fn renaming_a_flow_reaches_every_form_and_the_service_that_owns_it() {
    let mut doc = contact();
    done(&mut doc, Command::RenameFlow { from: "contact".into(), to: "enquiry".into() });
    assert_eq!(doc.site().backend.flows[0].id, "enquiry");
    let form = &doc.site().pages[0].body[0].children[0];
    assert!(matches!(&form.tag, Tag::Form { flow: Some(id), .. } if id == "enquiry"), "the form follows the rename");
    doc.apply(Command::AddFlow { flow: Flow { id: "other".into(), trigger: Trigger::Form, start: None, nodes: vec![], access: Default::default() } })
        .expect("added");
    refused(&mut doc, Command::RenameFlow { from: "enquiry".into(), to: "other".into() }, "two flows are called");
    refused(&mut doc, Command::RenameFlow { from: "enquiry".into(), to: "Bad".into() }, "flow id");
    refused(&mut doc, Command::RenameFlow { from: "ghost".into(), to: "x".into() }, "there is no flow");
    doc.apply(Command::AddService { id: "web".into() }).expect("the first service takes every flow");
    done(&mut doc, Command::RenameFlow { from: "enquiry".into(), to: "ask".into() });
    assert_eq!(doc.site().backend.service("web").map(|s| s.flows.clone()), Some(vec!["ask".to_owned(), "other".to_owned()]));
}

#[test]
fn renaming_a_node_reaches_the_start_the_exits_and_the_wires() {
    let mut doc = contact();
    done(&mut doc, Command::RenameNode { flow: "contact".into(), from: "validate".into(), to: "check".into() });
    let flow = doc.site().backend.flow("contact").expect("the flow");
    assert_eq!(flow.start.as_deref(), Some("check"), "the start follows the rename");
    assert!(flow.node("check").is_some() && flow.node("validate").is_none());
    assert_eq!(flow_node(&doc, "store").inputs.get("name"), Some(&Input::wire("check", "name")), "a wire follows the rename");
    assert_eq!(flow_node(&doc, "notify").inputs.get("message"), Some(&Input::wire("check", "message")));
    done(&mut doc, Command::RenameNode { flow: "contact".into(), from: "store".into(), to: "save".into() });
    assert_eq!(flow_node(&doc, "check").next.get(&Port::Next).map(String::as_str), Some("save"), "an exit follows the rename");
    refused(&mut doc, Command::RenameNode { flow: "contact".into(), from: "check".into(), to: "save".into() }, "two nodes are called");
    refused(&mut doc, Command::RenameNode { flow: "contact".into(), from: "check".into(), to: "Bad".into() }, "node id");
    refused(&mut doc, Command::RenameNode { flow: "contact".into(), from: "check".into(), to: "trigger".into() }, "can't be called trigger");
    refused(&mut doc, Command::RenameNode { flow: "contact".into(), from: "ghost".into(), to: "x".into() }, "has no node");
    refused(&mut doc, Command::RenameNode { flow: "ghost".into(), from: "check".into(), to: "x".into() }, "there is no flow");
}

#[test]
fn a_flow_is_added_and_removed_unless_a_form_names_it() {
    let mut doc = contact();
    let flow = Flow {
        id: "ping".into(),
        trigger: Trigger::Request { method: webcraft_model::Method::Get, path: "/ping".into(), fields: vec![] },
        start: None,
        nodes: vec![],
        access: Default::default(),
    };
    done(&mut doc, Command::AddFlow { flow: flow.clone() });
    refused(&mut doc, Command::AddFlow { flow: flow.clone() }, "two flows are called");
    refused(&mut doc, Command::RemoveFlow { id: "contact".into() }, "a form sends to the flow \"contact\"");
    refused(&mut doc, Command::RemoveFlow { id: "ghost".into() }, "there is no flow");
    // A form that names a flow keeps it: the flow can go once the form is gone, or names another.
    doc.apply(Command::AddFlow { flow: Flow { id: "other".into(), trigger: Trigger::Form, start: None, nodes: vec![], access: Default::default() } })
        .expect("added");
    let form = Element::new(Tag::Form { action: "/other".into(), flow: Some("other".into()) }, "Other form");
    doc.apply(Command::Add { parent: vec![0], index: 0, element: form }).expect("a form names the flow");
    refused(&mut doc, Command::RemoveFlow { id: "other".into() }, "a form sends to the flow \"other\"");
    doc.apply(Command::Delete { path: vec![0, 0] }).expect("the form goes");
    done(&mut doc, Command::RemoveFlow { id: "other".into() });
    let tag = Tag::Form { action: "/contact".into(), flow: Some("ghost".into()) };
    // The contact flow would lose the form its fields come from.
    refused(&mut doc, Command::SetTag { path: vec![0, 0], tag }, "which it doesn't have");
}

#[test]
fn a_form_may_name_a_flow_before_it_is_made() {
    // #61: a form naming a flow that isn't there yet doesn't block the backend's commands, the one that mends it included.
    let mut doc = contact();
    let form = Element::new(Tag::Form { action: "/later".into(), flow: Some("later".into()) }, "Later form")
        .with_children(vec![Element::new(Tag::Submit, "").with_text("Send")]);
    doc.apply(Command::Add { parent: vec![0], index: 0, element: form }).expect("the form names a flow not made yet");
    assert!(doc.problems().iter().any(|p| p.to_string().contains("\"later\", which doesn't exist")), "{:?}", doc.problems());
    done(&mut doc, Command::AddCollection { collection: notes() });
    doc.apply(Command::AddFlow { flow: Flow { id: "later".into(), trigger: Trigger::Form, start: None, nodes: vec![], access: Default::default() } })
        .expect("mended");
    assert!(!doc.problems().iter().any(|p| p.to_string().contains("\"later\"")), "{:?}", doc.problems());
}

#[test]
fn a_node_is_added_wired_and_removed() {
    let mut doc = contact();
    let value = |id: &str| Node::new(id, NodeKind::Value { source: webcraft_model::ValueSource::Request { field: "email".into() } });
    done(&mut doc, Command::AddNode { flow: "contact".into(), node: value("who") });
    refused(&mut doc, Command::AddNode { flow: "contact".into(), node: value("validate") }, "two nodes are called");
    refused(&mut doc, Command::AddNode { flow: "contact".into(), node: value("trigger") }, "can't be called trigger");
    refused(&mut doc, Command::AddNode { flow: "ghost".into(), node: value("x") }, "there is no flow");
    refused(&mut doc, Command::AddNode { flow: "contact".into(), node: value("x").then(Port::Next, "ghost") }, "isn't one of the flow's nodes");
    doc.apply(Command::AddNode { flow: "contact".into(), node: value("who") }).expect_err("twice");
    // Something reads it, so it can't go.
    doc.apply(Command::AddNode { flow: "contact".into(), node: value("who") }).ok();
    done(&mut doc, Command::RemoveNode { flow: "contact".into(), node: "who".into() });
    refused(&mut doc, Command::RemoveNode { flow: "contact".into(), node: "store".into() }, "goes to \"store\"");
    refused(&mut doc, Command::RemoveNode { flow: "contact".into(), node: "validate".into() }, "starts at \"validate\"");
    refused(&mut doc, Command::RemoveNode { flow: "contact".into(), node: "ghost".into() }, "has no node");
}

#[test]
fn an_input_is_wired_and_cleared() {
    let mut doc = contact();
    let wire =
        |node: &str, input: &str, from: Option<Input>| Command::WireInput { flow: "contact".into(), node: node.into(), input: input.into(), from };
    done(&mut doc, wire("notify", "message", None));
    done(&mut doc, wire("notify", "message", Some(Input::wire("trigger", "message"))));
    done(&mut doc, wire("store", "name", Some(Input::Literal(Literal::Text("Anonymous".into())))));
    refused(&mut doc, wire("store", "name", Some(Input::Literal(Literal::Number(3.0)))), "isn't the kind of value");
    refused(&mut doc, wire("store", "email", Some(Input::wire("trigger", "name"))), "takes an email, and trigger.name is text of up to");
    refused(&mut doc, wire("store", "nope", Some(Input::wire("trigger", "name"))), "has no input \"nope\"");
    refused(&mut doc, wire("store", "name", Some(Input::wire("ghost", "name"))), "isn't one of the flow's nodes");
    refused(
        &mut doc,
        wire("validate", "name", Some(Input::wire("store", "id"))),
        "checks text of up to 100 characters, and store.id is a reference to messages",
    );
    refused(&mut doc, wire("ghost", "name", None), "has no node");
    // A node can't read what comes from itself.
    refused(&mut doc, wire("validate", "name", Some(Input::wire("validate", "name"))), "depends on itself");
}

#[test]
fn what_runs_next_is_set_and_may_not_loop() {
    let mut doc = contact();
    let next =
        |node: &str, port: Port, to: Option<&str>| Command::SetNext { flow: "contact".into(), node: node.into(), port, to: to.map(str::to_owned) };
    done(&mut doc, next("notify", Port::Next, None));
    done(&mut doc, next("validate", Port::Next, Some("notify")));
    refused(&mut doc, next("notify", Port::Next, Some("validate")), "run in a circle");
    refused(&mut doc, next("store", Port::Next, Some("store")), "run in a circle");
    refused(&mut doc, next("store", Port::Then, Some("notify")), "has no then exit");
    refused(&mut doc, next("respond", Port::Next, Some("notify")), "has no next exit");
    refused(&mut doc, next("store", Port::Next, Some("ghost")), "isn't one of the flow's nodes");
    // A forEach may loop through its each.
    let each = Node::new("each", NodeKind::ForEach);
    let list = Node::new("all", NodeKind::List { collection: "messages".into(), filter: None, limit: 10 });
    for node in [list, each.with_input("items", Input::wire("all", "items"))] {
        doc.apply(Command::AddNode { flow: "contact".into(), node }).expect("added");
    }
    doc.apply(next("each", Port::Each, Some("store"))).expect("each goes to the store");
    // The store goes back to the each: a loop through a forEach's each is the one loop there is.
    doc.apply(next("store", Port::Next, Some("each"))).expect("a loop through a foreach");
    refused(&mut doc, next("each", Port::Done, Some("store")), "run in a circle");
}

#[test]
fn the_start_is_set_and_cleared() {
    let mut doc = contact();
    done(&mut doc, Command::SetStart { flow: "contact".into(), to: Some("store".into()) });
    done(&mut doc, Command::SetStart { flow: "contact".into(), to: None });
    refused(&mut doc, Command::SetStart { flow: "contact".into(), to: Some("ghost".into()) }, "starts at \"ghost\"");
    refused(&mut doc, Command::SetStart { flow: "ghost".into(), to: None }, "there is no flow");
}

#[test]
fn a_field_is_replaced_by_one_of_its_own_name() {
    let mut doc = contact();
    let topic = |kind: FieldKind| Command::SetField { collection: "messages".into(), field: Field::new("topic", kind) };
    done(&mut doc, topic(FieldKind::Choice { options: vec!["general".into(), "press".into(), "jobs".into()] }));
    done(&mut doc, Command::SetField { collection: "messages".into(), field: Field::new("topic", FieldKind::Bool).required() });
    refused(&mut doc, Command::SetField { collection: "messages".into(), field: Field::new("ghost", FieldKind::Bool) }, "has no field \"ghost\"");
    refused(&mut doc, Command::SetField { collection: "ghost".into(), field: Field::new("topic", FieldKind::Bool) }, "there is no collection");
    refused(&mut doc, topic(FieldKind::Text { max: 0 }), "1 to");
    // A node still reads the email as an email.
    refused(&mut doc, Command::SetField { collection: "messages".into(), field: Field::new("email", FieldKind::Bool) }, "takes");
}

#[test]
fn a_trigger_is_replaced_unless_a_wire_or_a_form_still_needs_it() {
    let mut doc = contact();
    let set = |trigger: Trigger| Command::SetTrigger { flow: "contact".into(), trigger };
    refused(&mut doc, set(Trigger::Schedule { every: webcraft_model::Every::Day }), "which it doesn't have");
    let mut doc = contact();
    doc.apply(Command::AddFlow { flow: Flow { id: "ping".into(), trigger: Trigger::Form, start: None, nodes: vec![], access: Default::default() } })
        .expect("added");
    done(&mut doc, Command::SetTrigger { flow: "ping".into(), trigger: Trigger::Schedule { every: webcraft_model::Every::Week } });
    refused(&mut doc, Command::SetTrigger { flow: "ghost".into(), trigger: Trigger::Form }, "there is no flow");
    let request = Trigger::Request { method: webcraft_model::Method::Post, path: "no slash".into(), fields: vec![] };
    refused(&mut doc, Command::SetTrigger { flow: "ping".into(), trigger: request }, "path");
}

#[test]
fn a_nodes_settings_are_replaced_by_others_of_its_kind() {
    let mut doc = contact();
    doc.apply(Command::AddCollection {
        collection: Collection { name: "archive".into(), fields: vec![Field::new("name", text(100))], shown_to: None },
    })
    .expect("added");
    let set = |node: &str, kind: NodeKind| Command::SetNodeKind { flow: "contact".into(), node: node.into(), kind };
    done(&mut doc, set("notify", NodeKind::Notify { subject: "Another subject".into() }));
    // The store goes to a collection with one of its three fields: the inputs it no longer has go in the same step.
    let before = flow_node(&doc, "store").inputs.len();
    assert_eq!(before, 3);
    done(&mut doc, set("store", NodeKind::Store { collection: "archive".into() }));
    assert_eq!(flow_node(&doc, "store").inputs.keys().collect::<Vec<_>>(), ["name"]);
    assert!(doc.undo());
    assert_eq!(flow_node(&doc, "store").inputs.len(), 3, "undo brings the inputs back");
    assert!(doc.redo());
    refused(&mut doc, set("store", NodeKind::Notify { subject: "x".into() }), "remove \"store\" and add a notify node");
    refused(&mut doc, set("store", NodeKind::Store { collection: "ghost".into() }), "no collection");
    refused(&mut doc, set("notify", NodeKind::Notify { subject: String::new() }), "subject");
    refused(&mut doc, set("ghost", NodeKind::ForEach), "has no node");
}

#[test]
fn a_handed_over_site_leaves_the_backend_to_the_designer() {
    let mut doc = contact();
    doc.apply(Command::SetHandover { on: true, designer: true }).expect("handed over");
    let err = doc.apply(Command::AddCollection { collection: notes() }).expect_err("refused");
    assert!(matches!(err, EditError::Protected(_)), "{err:?}");
    assert!(err.to_string().contains("only be changed by the designer"));
}

fn tell(id: &str) -> Node {
    Node::new(id, NodeKind::Notify { subject: "s".into() }).with_input("message", Input::wire("validate", "message"))
}

fn next_of<'a>(doc: &'a Document, id: &str) -> Option<&'a str> {
    flow_node(doc, id).next.get(&Port::Next).map(String::as_str)
}

fn after(node: &str, port: Port) -> Option<After> {
    Some(After { node: node.into(), port })
}

#[test]
fn a_node_is_inserted_after_a_block_at_the_start_and_at_the_end() {
    let mut doc = contact();
    let insert = |node: Node, after: Option<After>| Command::InsertNode { flow: "contact".into(), node, after };
    done(&mut doc, insert(tell("first"), after("validate", Port::Next)));
    assert_eq!((next_of(&doc, "validate"), next_of(&doc, "first")), (Some("first"), Some("store")), "it takes over where the exit went");
    // At the start: the new node becomes the start and goes on to the old one.
    let value = Node::new("seed", NodeKind::Value { source: webcraft_model::ValueSource::Request { field: "email".into() } });
    done(&mut doc, insert(value, None));
    let flow = doc.site().backend.flow("contact").expect("flow");
    assert_eq!(flow.start.as_deref(), Some("seed"));
    assert_eq!(next_of(&doc, "seed"), Some("validate"));
    // After a block with nothing after it, the new node ends the stack.
    done(&mut doc, Command::LiftNode { flow: "contact".into(), node: "respond".into() });
    done(&mut doc, insert(tell("last"), after("notify", Port::Next)));
    assert_eq!((next_of(&doc, "notify"), next_of(&doc, "last")), (Some("last"), None));
    // Into an empty flow, with no start.
    done(
        &mut doc,
        Command::AddFlow { flow: Flow { id: "empty".into(), trigger: Trigger::Form, start: None, nodes: vec![], access: Default::default() } },
    );
}

#[test]
fn inserting_a_node_is_refused_with_a_sentence() {
    let mut doc = contact();
    let insert = |node: Node, after: Option<After>| Command::InsertNode { flow: "contact".into(), node, after };
    refused(&mut doc, insert(tell("validate"), after("store", Port::Next)), "already has a node \"validate\"");
    refused(&mut doc, insert(tell("x"), after("ghost", Port::Next)), "has no node \"ghost\"");
    refused(&mut doc, insert(tell("x"), after("store", Port::Then)), "has no then exit");
    refused(&mut doc, insert(tell("x"), after("respond", Port::Next)), "has no next exit");
    refused(&mut doc, Command::InsertNode { flow: "ghost".into(), node: tell("x"), after: None }, "there is no flow");
    // Something that ends the flow can't go in front of what runs after.
    let end = Node::new("end", NodeKind::Respond { response: Response::Redirect { to: "/".into() } });
    refused(&mut doc, insert(end, after("validate", Port::Next)), "has no next exit, so it can't go in front of \"store\"");
    // A wire to a node that runs later is judged by the model, as for every command.
    let early = Node::new("early", NodeKind::Notify { subject: "s".into() }).with_input("message", Input::wire("ghost", "message"));
    refused(&mut doc, insert(early, after("validate", Port::Next)), "ghost");
}

#[test]
fn a_node_is_lifted_and_the_gap_closes() {
    let mut doc = contact();
    let lift = |node: &str| Command::LiftNode { flow: "contact".into(), node: node.into() };
    done(&mut doc, lift("store"));
    assert_eq!(next_of(&doc, "validate"), Some("notify"));
    assert!(doc.site().backend.flow("contact").expect("flow").node("store").is_none());
    // The last block: what went to it now goes nowhere.
    done(&mut doc, lift("respond"));
    assert_eq!(next_of(&doc, "notify"), None);
    // The start moves on to what the start went to.
    done(&mut doc, Command::InsertNode { flow: "contact".into(), node: tell("seed"), after: None });
    done(&mut doc, lift("seed"));
    assert_eq!(doc.site().backend.flow("contact").and_then(|f| f.start.as_deref()), Some("validate"));
}

#[test]
fn lifting_a_node_is_refused_while_it_is_read_or_holds_blocks() {
    let mut doc = contact();
    let lift = |node: &str| Command::LiftNode { flow: "contact".into(), node: node.into() };
    refused(&mut doc, lift("validate"), "\"store\" reads data from \"validate\"");
    refused(&mut doc, lift("ghost"), "has no node \"ghost\"");
    refused(&mut doc, Command::LiftNode { flow: "ghost".into(), node: "x".into() }, "there is no flow");
    let check = Node::new("check", NodeKind::If { op: webcraft_model::Compare::Eq })
        .with_input("left", Input::Literal(Literal::Text("a".into())))
        .with_input("right", Input::Literal(Literal::Text("a".into())))
        .then(Port::Then, "respond");
    doc.apply(Command::AddNode { flow: "contact".into(), node: check }).expect("added");
    refused(&mut doc, lift("check"), "still has blocks at its then exit");
    // Emptied, it can go.
    doc.apply(Command::SetNext { flow: "contact".into(), node: "check".into(), port: Port::Then, to: None }).expect("emptied");
    done(&mut doc, lift("check"));
}

#[test]
fn commands_are_data() {
    let text = json!([
        {"command": "addCollection", "collection": {"name": "notes", "fields": [{"name": "body", "kind": {"type": "text", "max": 100}, "required": true}]}},
        {"command": "addFlow", "flow": {"id": "add", "trigger": {"type": "request", "method": "post", "path": "/api/notes", "fields": [{"name": "body", "kind": {"type": "text", "max": 100}, "required": true}]}}},
        {"command": "addNode", "flow": "add", "node": {"id": "store", "kind": {"type": "store", "collection": "notes"}, "inputs": {"body": {"node": "trigger", "output": "body"}}}},
        {"command": "addNode", "flow": "add", "node": {"id": "done", "kind": {"type": "respond", "response": {"type": "json", "fields": [{"name": "ok", "kind": {"type": "bool"}}]}}, "inputs": {}}},
        {"command": "setStart", "flow": "add", "to": "store"},
        {"command": "setField", "collection": "notes", "field": {"name": "body", "kind": {"type": "longText", "max": 500}, "required": true}},
        {"command": "setTrigger", "flow": "add", "trigger": {"type": "request", "method": "put", "path": "/api/notes", "fields": [{"name": "body", "kind": {"type": "text", "max": 100}, "required": true}]}},
        {"command": "setNodeKind", "flow": "add", "node": "done", "kind": {"type": "respond", "response": {"type": "json", "fields": [{"name": "ok", "kind": {"type": "bool"}}, {"name": "note", "kind": {"type": "text", "max": 20}}]}}},
        {"command": "setNext", "flow": "add", "node": "store", "port": "next", "to": "done"},
        {"command": "wireInput", "flow": "add", "node": "done", "input": "ok", "from": null},
        {"command": "insertNode", "flow": "add", "node": {"id": "mid", "kind": {"type": "value", "source": {"type": "request", "field": "body"}}}, "after": {"node": "store", "port": "next"}},
        {"command": "insertNode", "flow": "add", "node": {"id": "first", "kind": {"type": "value", "source": {"type": "request", "field": "body"}}}, "after": null},
        {"command": "liftNode", "flow": "add", "node": "mid"},
    ]);
    let commands: Vec<Command> = serde_json::from_value(text).expect("they read");
    let mut doc = contact();
    for c in commands {
        doc.apply(c).expect("applied");
    }
    let flow = doc.site().backend.flow("add").expect("the flow");
    assert_eq!(flow.start.as_deref(), Some("first"), "the last insert at the start");
    assert_eq!(flow.node("store").and_then(|n| n.next.get(&Port::Next)).map(String::as_str), Some("done"));
    assert!(flow.node("mid").is_none(), "lifted");
    assert!(matches!(&flow.node("done").map(|n| &n.kind), Some(NodeKind::Respond { response: Response::Json { .. } })));
    // The whole site still saves and opens.
    let text = doc.to_json().expect("saves");
    assert!(Document::open_json(&text).is_ok());
}

// ---------------------------------------------------------------------------------------------
// WC-13d1b: a block dragged to another place is one MoveNode, one undo step.

fn move_to(node: &str, after: Option<After>) -> Command {
    Command::MoveNode { flow: "contact".into(), node: node.into(), after }
}

fn check(id: &str) -> Node {
    Node::new(id, NodeKind::If { op: webcraft_model::Compare::Eq })
        .with_input("left", Input::Literal(Literal::Text("a".into())))
        .with_input("right", Input::Literal(Literal::Text("a".into())))
}

#[test]
fn a_node_moves_in_one_step_and_the_gap_closes() {
    let mut doc = contact();
    // validate, store, notify, respond: notify goes up to run before store.
    done(&mut doc, move_to("notify", after("validate", Port::Next)));
    assert_eq!((next_of(&doc, "validate"), next_of(&doc, "notify"), next_of(&doc, "store")), (Some("notify"), Some("store"), Some("respond")));
    // And back down, after store.
    done(&mut doc, move_to("notify", after("store", Port::Next)));
    assert_eq!((next_of(&doc, "validate"), next_of(&doc, "store"), next_of(&doc, "notify")), (Some("store"), Some("notify"), Some("respond")));
    // To the start: what it read from must still run first, so a node that reads nothing can go there.
    done(
        &mut doc,
        Command::InsertNode {
            flow: "contact".into(),
            node: Node::new("seed", NodeKind::Value { source: webcraft_model::ValueSource::Request { field: "email".into() } }),
            after: after("notify", Port::Next),
        },
    );
    done(&mut doc, move_to("seed", None));
    let flow = doc.site().backend.flow("contact").expect("flow");
    assert_eq!((flow.start.as_deref(), next_of(&doc, "seed"), next_of(&doc, "notify")), (Some("seed"), Some("validate"), Some("respond")));
}

#[test]
fn moving_a_node_is_refused_with_a_sentence() {
    let mut doc = contact();
    refused(&mut doc, move_to("store", after("validate", Port::Next)), "\"store\" is already there");
    refused(&mut doc, move_to("store", after("store", Port::Next)), "\"store\" is already there");
    refused(&mut doc, move_to("validate", None), "\"validate\" is already there");
    refused(&mut doc, move_to("ghost", None), "has no node \"ghost\"");
    refused(&mut doc, move_to("store", after("ghost", Port::Next)), "has no node \"ghost\"");
    refused(&mut doc, move_to("store", after("notify", Port::Then)), "has no then exit");
    refused(&mut doc, move_to("notify", after("respond", Port::Next)), "has no next exit");
    // A node that ends the flow can't go in front of another.
    refused(&mut doc, move_to("respond", after("validate", Port::Next)), "has no next exit, so it can't go in front of \"store\"");
    // A node can't be moved to run before what it reads from, nor what it feeds to run after it.
    refused(&mut doc, move_to("store", None), "\"store\" reads data from \"validate\", which wouldn't run before it there");
    refused(&mut doc, move_to("validate", after("store", Port::Next)), "\"store\" reads data from \"validate\"");
    refused(&mut doc, Command::MoveNode { flow: "ghost".into(), node: "x".into(), after: None }, "there is no flow");
}

#[test]
fn a_c_block_moves_with_its_branches_and_never_into_them() {
    let mut doc = contact();
    let insert = |node: Node, after: Option<After>| Command::InsertNode { flow: "contact".into(), node, after };
    done(&mut doc, Command::LiftNode { flow: "contact".into(), node: "respond".into() });
    done(&mut doc, insert(check("outer"), after("notify", Port::Next)));
    done(&mut doc, insert(check("middle"), after("outer", Port::Then)));
    done(&mut doc, insert(tell("inner"), after("middle", Port::Then)));
    refused(&mut doc, move_to("outer", after("inner", Port::Next)), "\"outer\" can't go inside itself");
    refused(&mut doc, move_to("middle", after("middle", Port::Else)), "\"middle\" can't go inside itself");
    // From outer's then to its else, with inner still in middle's then.
    done(&mut doc, move_to("middle", after("outer", Port::Else)));
    let next = |id: &str, port: Port| flow_node(&doc, id).next.get(&port).cloned();
    assert_eq!((next("outer", Port::Then), next("outer", Port::Else)), (None, Some("middle".to_owned())));
    assert_eq!(next("middle", Port::Then).as_deref(), Some("inner"), "its branch went with it");
}
