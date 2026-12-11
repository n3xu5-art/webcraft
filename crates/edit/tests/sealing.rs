//! WC-35a: what an agent may do on a site that seals what visitors send: anything but touch its forms, its code, the flows that seal or carry
//! what is sealed, and the fields that take only that. Most cases are from the two looks at #126, which went round a rule that counted, and then one
//! that compared what it thought could do harm.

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

const FORM: &str = "one of its forms would change";
const FLOW: &str = "which seals or carries what visitors send, would change";
const CODE: &str = "code that could send it elsewhere";

fn refused(commands: Vec<Value>, says: &str) {
    let why = after(commands).expect_err(says);
    assert!(why.contains(says), "wanted {says:?}: {why}");
}

fn tipline() -> Value {
    json!({"command": "page"})
}

fn set_form(value: Value) -> Value {
    json!({"command": "setTag", "path": [1, 3], "tag": {"type": "form", "value": value}})
}

#[test]
fn the_flow_that_seals_stays_as_it_is() {
    let mut other_wire = copies();
    other_wire.push(wire("tip_form", "seal", "message", "contact"));
    other_wire.push(json!({"command": "addNode", "flow": "tip_form", "node": {"id": "keep", "kind": {"type": "store", "collection": "copies"}}}));
    other_wire.push(wire("tip_form", "keep", "copy", "message"));
    refused(other_wire, FLOW);
    let fields = json!([{"name": "message", "kind": {"type": "longText", "max": 10000}, "required": true}, {"name": "contact", "kind": {"type": "text", "max": 1000}}]);
    refused(
        vec![json!({"command": "setNodeKind", "flow": "tip_form", "node": "seal", "kind": {"type": "seal", "to": "editors", "fields": fields}})],
        FLOW,
    );
    let also = json!({"id": "also", "kind": {"type": "seal", "to": "editors", "fields": [fields[0]]}});
    refused(vec![json!({"command": "addNode", "flow": "tip_form", "node": also}), wire("tip_form", "also", "message", "message")], FLOW);
    refused(vec![json!({"command": "wireInput", "flow": "tip_form", "node": "seal", "input": "contact", "from": null})], FLOW);
    // The seal is there and never reached: the visitor is thanked, and the tip is gone.
    refused(vec![json!({"command": "setStart", "flow": "tip_form", "to": "thanks"})], FLOW);
    // A look at a sealed value that leaves a mark somewhere.
    let look = json!({"id": "look", "kind": {"type": "if", "op": "eq"}});
    refused(vec![json!({"command": "addNode", "flow": "tip_form", "node": look}), wire("tip_form", "look", "left", "contact")], FLOW);
    // Who sent it: the form asks for signing in, and then the flow knows.
    refused(vec![json!({"command": "setFlowAccess", "flow": "tip_form", "access": {"type": "signedIn"}})], FLOW);
}

#[test]
fn what_carries_and_takes_the_sealed_tip_stays_too() {
    refused(vec![json!({"command": "wireInput", "flow": "take_tip", "node": "store", "input": "tip", "from": null})], FLOW);
    // A sealed field given up, and another made elsewhere so that as many are left.
    let more = json!({"command": "addField", "collection": "checkins", "field": {"name": "secret", "kind": {"type": "sealed"}}});
    after(vec![more.clone()]).expect("more sealing is fine");
    refused(vec![json!({"command": "renameCollection", "from": "tips", "to": "letters"}), more], FLOW);
}

#[test]
fn a_form_stays_as_it_is_and_no_other_is_added() {
    let copy = json!({"command": "duplicate", "path": [1, 3]});
    refused(vec![tipline(), copy.clone()], FORM);
    // Copied, and the first pointed at a flow that keeps what it is sent: one made for it, one that was there, or none of the site's.
    for value in [json!({"action": "/order2", "flow": "order_form"}), json!({"action": "/elsewhere"})] {
        refused(vec![tipline(), copy.clone(), set_form(value)], FORM);
    }
    // A control given another name, and the words that say what the form is for.
    refused(vec![tipline(), json!({"command": "setText", "path": [1, 3, 0], "text": "Your full name and tip"})], FORM);
    refused(vec![tipline(), json!({"command": "delete", "path": [1, 3, 2]})], FORM);
    refused(vec![tipline(), json!({"command": "setShownOn", "path": [1, 3], "on": ["main"]})], FORM);
}

#[test]
fn no_code_is_added_that_could_hold_a_form() {
    let source = "<button formaction=\"/order\" name=\"item\" value=\"zine-1\">Send safely</button>";
    let mut island = serde_json::to_value(webcraft_model::Element::new(webcraft_model::Tag::P, "Note")).expect("writes");
    island["tag"] = json!({"type": "island", "value": {"syntax": "html", "source": source}});
    refused(vec![json!({"command": "add", "parent": [1], "index": 0, "element": island})], CODE);
    refused(vec![tipline(), json!({"command": "add", "parent": [1, 3], "index": 0, "element": island})], FORM);
}

#[test]
fn the_collections_a_flow_that_carries_the_tip_uses_stay_as_they_are() {
    // A required field more, and every tip fails where it is stored while the visitor is thanked. (Found in the third look at #126.)
    let more = json!({"command": "addField", "collection": "tips", "field": {"name": "more", "kind": {"type": "text", "max": 10}, "required": true}});
    refused(vec![more], "the collection \"tips\", which keeps what visitors send, would change");
    after(vec![json!({"command": "addField", "collection": "orders", "field": {"name": "gift", "kind": {"type": "bool"}}})])
        .expect("another collection");
}

#[test]
fn everything_else_is_still_an_agents() {
    let style = json!({"background": null, "color": null, "fontSize": {"value": 20.0}});
    let mut looks = vec![tipline(), json!({"command": "setName", "path": [1, 3], "name": "The tip form"})];
    if serde_json::from_value::<Command>(json!({"command": "setStyle", "path": [1, 3], "style": style})).is_ok() {
        looks.push(json!({"command": "setStyle", "path": [1, 3], "style": style}));
    }
    after(looks).expect("how a form looks");
    after(vec![json!({"command": "setText", "path": [1, 0], "text": "The Ledger"})]).expect("words outside a form");
    after(vec![json!({"command": "editPage", "index": 2, "slug": "tips", "title": "Tips"})]).expect("a page");
    after(vec![json!({"command": "addRole", "name": "reader"})]).expect("a role");
    after(vec![json!({"command": "addFlow", "flow": {"id": "nightly", "trigger": {"type": "schedule", "every": "day"}}})]).expect("another flow");
    let mut kept = copies();
    kept.push(
        json!({"command": "addNode", "flow": "checkin_form", "node": {"id": "look", "kind": {"type": "list", "collection": "checkins", "limit": 3}}}),
    );
    after(kept).expect("a flow that seals nothing");
    // A site that seals nothing is as free as it was.
    let mut doc = Document::new(from_json(include_str!("../../../docs/examples/wc26a/shop.webcraft")).expect("opens"));
    let before = doc.site().clone();
    doc.apply(Command::Duplicate { path: vec![0, 0] }).expect("another form whose answers are kept as they are");
    agent_keeps_sealing(&before, doc.site()).expect("nothing is sealed");
}
