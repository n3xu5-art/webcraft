//! WC-35a: what an agent may do on a site that seals what visitors send. The first three cases are from the review of #126, where a guard that
//! only counted let each of them through.

use serde_json::{Value, json};
use webcraft_edit::{Command, Document, EditError, agent_keeps_sealing};
use webcraft_model::file::from_json;

const LEDGER: &str = include_str!("../../../docs/dogfood/quiet-ledger/ledger.webcraft");

/// What the guard says of these commands, each of which the document itself allows.
fn after(commands: Vec<Value>) -> Result<(), String> {
    let mut doc = Document::new(from_json(LEDGER).expect("opens"));
    let before = doc.site().clone();
    for command in commands {
        let said = command.to_string();
        if command["command"] == "page" {
            doc.set_page(2).expect("the tipline");
            continue;
        }
        let command: Command = serde_json::from_value(command).unwrap_or_else(|e| panic!("{said}: {e}"));
        doc.apply(command).unwrap_or_else(|e| panic!("{said}: {e}"));
    }
    agent_keeps_sealing(&before, doc.site()).map_err(|why| {
        assert!(matches!(why, EditError::Protected(_)) && why.to_string().contains("only the designer can do that"), "{why}");
        why.to_string()
    })
}

fn wire(flow: &str, node: &str, input: &str, output: &str) -> Value {
    json!({"command": "wireInput", "flow": flow, "node": node, "input": input, "from": {"node": "trigger", "output": output}})
}

/// A collection that takes plain text, and what it takes to put it in the form's service.
fn copies() -> Vec<Value> {
    let field = json!({"name": "copy", "kind": {"type": "longText", "max": 10000}});
    vec![json!({"command": "addCollection", "collection": {"name": "copies", "fields": [field]}})]
}

#[test]
fn a_seal_wired_to_something_else_is_refused_though_it_has_as_many_wires() {
    let mut commands = copies();
    commands.push(wire("tip_form", "seal", "message", "contact"));
    commands.push(json!({"command": "addNode", "flow": "tip_form", "node": {"id": "keep", "kind": {"type": "store", "collection": "copies"}}}));
    commands.push(wire("tip_form", "keep", "copy", "message"));
    let why = after(commands).expect_err("refused");
    assert!(why.contains("\"message\"") && why.contains("no longer be sealed"), "{why}");
}

#[test]
fn a_form_copied_and_the_first_pointed_at_a_flow_that_keeps_it_plain_is_refused() {
    let mut commands = copies();
    let keep = json!({"id": "keep", "kind": {"type": "store", "collection": "copies"}});
    commands.push(json!({"command": "addFlow", "flow": {"id": "plain", "trigger": {"type": "form"}, "start": "keep", "nodes": [keep]}}));
    commands.push(json!({"command": "page"}));
    commands.push(json!({"command": "duplicate", "path": [1, 3]}));
    commands.push(json!({"command": "setTag", "path": [1, 3], "tag": {"type": "form", "value": {"action": "/tip2", "flow": "plain"}}}));
    // Pointed at a flow that keeps nothing yet: allowed, and then the wire that would keep the tip is not.
    after(commands.clone()).expect("nothing is kept yet");
    commands.push(wire("plain", "keep", "copy", "message"));
    let why = after(commands).expect_err("refused");
    assert!(why.contains("the flow \"plain\" would keep \"message\" unsealed"), "{why}");
}

#[test]
fn a_form_sent_to_a_plain_flow_that_was_there_or_off_the_site_is_refused() {
    // The form is copied first, so that the flow that seals keeps its fields: without that the document itself refuses.
    let to = |value: Value| {
        let point = json!({"command": "setTag", "path": [1, 3], "tag": {"type": "form", "value": value}});
        vec![json!({"command": "page"}), json!({"command": "duplicate", "path": [1, 3]}), point]
    };
    for value in [json!({"action": "/order2", "flow": "order_form"}), json!({"action": "/elsewhere"})] {
        let why = after(to(value.clone())).expect_err(&value.to_string());
        assert!(why.contains("another form whose answers aren't sealed"), "{why}");
    }
}

#[test]
fn other_keys_are_refused_and_so_is_one_list_more() {
    let why = after(vec![json!({"command": "setNodeKind", "flow": "tip_form", "node": "seal", "kind": {"type": "seal", "to": "editors", "fields": [
        {"name": "message", "kind": {"type": "longText", "max": 10000}, "required": true}, {"name": "contact", "kind": {"type": "text", "max": 1000}}]}})])
    .expect_err("refused");
    assert!(why.contains("sealed to other keys"), "{why}");
    let field = json!({"name": "message", "kind": {"type": "longText", "max": 10000}});
    let more =
        json!({"command": "addNode", "flow": "tip_form", "node": {"id": "also", "kind": {"type": "seal", "to": "editors", "fields": [field]}}});
    let why = after(vec![more, wire("tip_form", "also", "message", "message")]).expect_err("refused");
    assert!(why.contains("sealed to other keys"), "{why}");
}

#[test]
fn a_wire_taken_out_is_refused_and_so_is_a_sealed_field_taken_away() {
    let why =
        after(vec![json!({"command": "wireInput", "flow": "tip_form", "node": "seal", "input": "contact", "from": null})]).expect_err("refused");
    assert!(why.contains("\"contact\"") && why.contains("no longer be sealed"), "{why}");
    let unwire = json!({"command": "wireInput", "flow": "take_tip", "node": "store", "input": "tip", "from": null});
    let why = after(vec![unwire, json!({"command": "removeField", "collection": "tips", "name": "tip"})]).expect_err("refused");
    assert!(why.contains("takes only sealed values"), "{why}");
}

#[test]
fn more_sealing_new_names_and_everything_else_are_still_an_agents() {
    after(vec![json!({"command": "addField", "collection": "checkins", "field": {"name": "secret", "kind": {"type": "sealed"}}})])
        .expect("more sealing");
    after(vec![json!({"command": "renameCollection", "from": "tips", "to": "letters"})]).expect("another name");
    after(vec![json!({"command": "editPage", "index": 2, "slug": "tips", "title": "Tips"})]).expect("a page");
    after(vec![json!({"command": "addRole", "name": "reader"})]).expect("a role");
    after(vec![json!({"command": "setText", "path": [1, 0], "text": "The Ledger"})]).expect("words");
    // A site that seals nothing is as free as it was.
    let mut doc = Document::new(from_json(include_str!("../../../docs/examples/wc26a/shop.webcraft")).expect("opens"));
    let before = doc.site().clone();
    doc.apply(Command::Duplicate { path: vec![0, 0] }).expect("another form whose answers are kept as they are");
    agent_keeps_sealing(&before, doc.site()).expect("nothing is sealed");
}
