//! WC-13b1: the backend in the two published schemas, and the JSON Schemas export writes for its collections, all checked
//! with the one validator of this crate's tests (a keyword it doesn't know is an error, so a generated schema can't use one
//! that no test checks).

mod common;

use std::path::PathBuf;

use common::validate::validate;
use serde_json::{Value, json};
use webcraft_edit::Command;
use webcraft_export::backend::{collection_schema, files, openapi};
use webcraft_mcp::{command_schema, file_schema};
use webcraft_model::file::{from_json, to_json};

fn example() -> webcraft_model::Site {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/wc13b1/contact.webcraft");
    from_json(&std::fs::read_to_string(path).expect("the example")).expect("opens")
}

#[test]
fn the_example_file_matches_the_file_schema() {
    let text = to_json(&example()).expect("saves");
    let value: Value = serde_json::from_str(&text).expect("json");
    validate(&file_schema(), &value).expect("the file matches its schema");
}

#[test]
fn a_file_with_a_broken_backend_does_not_match_the_file_schema() {
    let text = to_json(&example()).expect("saves");
    let good: Value = serde_json::from_str(&text).expect("json");
    for (what, mutate) in [
        (
            "a node of a kind it doesn't know",
            (|v: &mut Value| v["site"]["backend"]["flows"][0]["nodes"][2]["kind"]["type"] = json!("teleport")) as fn(&mut Value),
        ),
        ("a bad name", |v| v["site"]["backend"]["collections"][0]["name"] = json!("Bad Name")),
        ("a text with no max", |v| {
            v["site"]["backend"]["collections"][0]["fields"][0]["kind"] = json!({"type": "text"});
        }),
        ("a list of lists", |v| {
            v["site"]["backend"]["collections"][0]["fields"][0]["kind"] = json!({"type": "list", "of": {"type": "list", "of": {"type": "bool"}}});
        }),
        ("an exit that isn't one", |v| v["site"]["backend"]["flows"][0]["nodes"][0]["next"] = json!({"sideways": "store"})),
        ("a trigger that isn't one", |v| v["site"]["backend"]["flows"][0]["trigger"] = json!({"type": "carrierPigeon"})),
        ("a flow that isn't a name", |v| v["site"]["pages"][0]["body"][0]["children"][0]["tag"]["value"]["flow"] = json!("Bad Flow")),
    ] {
        let mut v = good.clone();
        mutate(&mut v);
        assert!(validate(&file_schema(), &v).is_err(), "the schema accepted a file with {what}");
    }
}

#[test]
fn every_backend_command_matches_the_command_schema_and_reads() {
    let good = [
        json!({"command": "addCollection", "collection": {"name": "notes", "fields": [{"name": "body", "kind": {"type": "text", "max": 100}, "required": true}]}}),
        json!({"command": "renameCollection", "from": "notes", "to": "memos"}),
        json!({"command": "removeCollection", "name": "notes"}),
        json!({"command": "addField", "collection": "notes", "field": {"name": "size", "kind": {"type": "number", "min": 0, "whole": true}}}),
        json!({"command": "renameField", "collection": "notes", "from": "body", "to": "text"}),
        json!({"command": "removeField", "collection": "notes", "name": "body"}),
        json!({"command": "addFlow", "flow": {"id": "f", "trigger": {"type": "schedule", "every": "day"}}}),
        json!({"command": "renameFlow", "from": "f", "to": "g"}),
        json!({"command": "removeFlow", "id": "f"}),
        json!({"command": "addNode", "flow": "f", "node": {"id": "n", "kind": {"type": "list", "collection": "notes", "filter": "body", "limit": 10}, "inputs": {"value": "x"}, "next": {"next": "m"}}}),
        json!({"command": "renameNode", "flow": "f", "from": "n", "to": "m"}),
        json!({"command": "addNode", "flow": "f", "node": {"id": "n", "kind": {"type": "value", "source": {"type": "literal", "kind": {"type": "choice", "options": ["a"]}, "value": "a"}}}}),
        json!({"command": "removeNode", "flow": "f", "node": "n"}),
        json!({"command": "wireInput", "flow": "f", "node": "n", "input": "value", "from": {"node": "trigger", "output": "body"}}),
        json!({"command": "wireInput", "flow": "f", "node": "n", "input": "value", "from": 3}),
        json!({"command": "wireInput", "flow": "f", "node": "n", "input": "value", "from": null}),
        json!({"command": "setNext", "flow": "f", "node": "n", "port": "else", "to": "m"}),
        json!({"command": "setNext", "flow": "f", "node": "n", "port": "next", "to": null}),
        json!({"command": "setStart", "flow": "f", "to": "n"}),
        json!({"command": "setField", "collection": "notes", "field": {"name": "body", "kind": {"type": "longText", "max": 500}}}),
        json!({"command": "setTrigger", "flow": "f", "trigger": {"type": "schedule", "every": "week"}}),
        json!({"command": "setNodeKind", "flow": "f", "node": "n", "kind": {"type": "notify", "subject": "Hello"}}),
        json!({"command": "insertNode", "flow": "f", "node": {"id": "n", "kind": {"type": "forEach"}}, "after": {"node": "m", "port": "next"}}),
        json!({"command": "insertNode", "flow": "f", "node": {"id": "n", "kind": {"type": "forEach"}}, "after": null}),
        json!({"command": "insertNode", "flow": "f", "node": {"id": "n", "kind": {"type": "forEach"}}}),
        json!({"command": "liftNode", "flow": "f", "node": "n"}),
        json!({"command": "addNode", "flow": "f", "node": {"id": "n", "kind": {"type": "send", "message": "order_placed"}, "inputs": {"item": {"node": "trigger", "output": "item"}}}}),
        json!({"command": "setNodeKind", "flow": "f", "node": "n", "kind": {"type": "send", "message": "order_stored"}}),
        json!({"command": "addService", "id": "orders"}),
        json!({"command": "removeService", "id": "orders"}),
        json!({"command": "renameService", "from": "orders", "to": "sales"}),
        json!({"command": "moveToService", "flow": "f", "service": "orders"}),
        json!({"command": "moveToService", "collection": "notes", "service": "orders"}),
        json!({"command": "moveToService", "flow": "f", "collection": "notes", "service": "orders"}),
        json!({"command": "moveToService", "flow": null, "collection": "notes", "service": "orders"}),
        json!({"command": "setFront", "service": "web"}),
        json!({"command": "setFront", "service": null}),
    ];
    for value in good {
        validate(&command_schema(), &value).unwrap_or_else(|e| panic!("{e} for {value}"));
        let read: Command = serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("{e} for {value}"));
        assert_eq!(serde_json::to_value(&read).expect("writes")["command"], value["command"]);
    }
    let bad = [
        json!({"command": "addCollection", "collection": {"name": "Notes"}}),
        json!({"command": "addField", "collection": "notes", "field": {"name": "x", "kind": {"type": "colour"}}}),
        json!({"command": "setNext", "flow": "f", "node": "n", "port": "sideways", "to": null}),
        json!({"command": "addNode", "flow": "f", "node": {"id": "n", "kind": {"type": "notify"}}}),
        json!({"command": "removeFlow"}),
        json!({"command": "setStart", "flow": "f", "to": "n", "extra": 1}),
        json!({"command": "setNodeKind", "flow": "f", "node": "n"}),
        json!({"command": "insertNode", "flow": "f", "node": {"id": "n", "kind": {"type": "forEach"}}, "after": {"node": "m", "port": "sideways"}}),
        json!({"command": "liftNode", "flow": "f"}),
        json!({"command": "setTrigger", "flow": "f", "trigger": {"type": "carrierPigeon"}}),
        json!({"command": "addService"}),
        json!({"command": "addService", "id": "orders", "extra": 1}),
        json!({"command": "moveToService", "flow": "f"}),
        json!({"command": "setFront"}),
        json!({"command": "addNode", "flow": "f", "node": {"id": "n", "kind": {"type": "send"}}}),
        json!({"command": "addNode", "flow": "f", "node": {"id": "n", "kind": {"type": "send", "message": "Order Placed"}}}),
    ];
    for value in bad {
        assert!(validate(&command_schema(), &value).is_err(), "the schema accepted {value}");
    }
}

#[test]
fn a_collections_schema_accepts_its_rows_and_refuses_what_is_not_one() {
    let site = example();
    let schema = collection_schema(&site.backend.collections[0]);
    assert_eq!(schema["$schema"], "https://json-schema.org/draft/2020-12/schema");
    let row = json!({"id": "r1", "name": "Ada", "email": "ada@example.org", "message": "Hello", "topic": "press"});
    validate(&schema, &row).expect("a row");
    let mut optional_left_out = row.clone();
    optional_left_out.as_object_mut().expect("object").remove("topic");
    validate(&schema, &optional_left_out).expect("an optional field may be left out");
    for (what, edit) in [
        (
            "no name",
            (|r: &mut Value| {
                r.as_object_mut().expect("object").remove("name");
            }) as fn(&mut Value),
        ),
        ("an empty required text", |r| r["name"] = json!("")),
        ("a text over its max", |r| r["name"] = json!("x".repeat(101))),
        ("an email that isn't one", |r| r["email"] = json!("nope")),
        ("an option that isn't one", |r| r["topic"] = json!("spam")),
        ("a field the collection doesn't have", |r| r["extra"] = json!(1)),
        ("no id", |r| {
            r.as_object_mut().expect("object").remove("id");
        }),
    ] {
        let mut bad = row.clone();
        edit(&mut bad);
        assert!(validate(&schema, &bad).is_err(), "the schema accepted a row with {what}");
    }
}

#[test]
fn the_schemas_of_every_kind_validate_what_the_kind_holds() {
    use webcraft_model::{Collection, Field, FieldKind};
    let fields = vec![
        Field::new("n", FieldKind::Number { min: Some(1.0), max: Some(9.0), whole: true }).required(),
        Field::new("flag", FieldKind::Bool),
        Field::new("day", FieldKind::Date),
        Field::new("when", FieldKind::DateTime),
        Field::new("site", FieldKind::Url),
        Field::new("who", FieldKind::Ref { collection: "people".into() }),
        Field::new("tags", FieldKind::List { of: Box::new(FieldKind::Choice { options: vec!["a".into(), "b".into()] }) }),
    ];
    let schema = collection_schema(&Collection { name: "things".into(), fields, shown_to: None });
    let row = json!({"id": "1", "n": 3, "flag": true, "day": "2026-12-03", "when": "2026-12-03T10:00:00Z", "site": "https://a.example/", "who": "p1", "tags": ["a", "b"]});
    validate(&schema, &row).expect("a row");
    for (what, key, value) in [
        ("a number below its smallest", "n", json!(0)),
        ("a number over its largest", "n", json!(10)),
        ("a number that isn't whole", "n", json!(2.5)),
        ("a flag that isn't one", "flag", json!("yes")),
        ("a day that isn't one", "day", json!("12/03/2026")),
        ("a moment that isn't one", "when", json!("soon")),
        ("an address that isn't one", "site", json!("not an address")),
        ("a list with a stranger", "tags", json!(["c"])),
        ("a list that isn't one", "tags", json!("a")),
    ] {
        let mut bad = row.clone();
        bad[key] = value;
        assert!(validate(&schema, &bad).is_err(), "the schema accepted {what}");
    }
}

#[test]
fn the_openapi_document_is_a_plain_description_of_the_requests() {
    let doc = openapi(&example());
    assert_eq!(doc["openapi"], "3.1.0");
    let post = &doc["paths"]["/contact"]["post"];
    assert_eq!(post["operationId"], "contact");
    let body = &post["requestBody"]["content"]["application/x-www-form-urlencoded"]["schema"];
    validate(body, &json!({"name": "Ada", "email": "ada@example.org", "message": "Hi"})).expect("what the form sends");
    assert!(validate(body, &json!({"name": "Ada"})).is_err(), "the required fields are required");
    assert!(post["responses"].get("200").is_some() && post["responses"].get("400").is_some());
    // Nothing in it is a reference the document doesn't hold.
    assert!(!serde_json::to_string(&doc).expect("json").contains("$ref"));
}

#[test]
fn the_files_are_written_only_for_a_site_with_a_backend() {
    let site = example();
    let paths: Vec<String> = files(&site).into_iter().map(|f| f.path).collect();
    assert_eq!(paths, ["openapi.json", "schemas/messages.schema.json", "migrations/0001_init.sql"]);
    let mut none = site;
    none.backend = Default::default();
    assert!(files(&none).is_empty());
}

#[test]
fn the_shop_example_with_services_and_a_send_matches_the_file_schema() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/wc26a/shop.webcraft");
    let site = from_json(&std::fs::read_to_string(path).expect("the example")).expect("opens");
    let good: Value = serde_json::from_str(&to_json(&site).expect("saves")).expect("json");
    validate(&file_schema(), &good).expect("the file matches its schema");
    assert!(good["site"]["backend"]["services"].is_array() && good["site"]["backend"]["front"] == "web");
    for (what, mutate) in [
        ("a service with no id", (|v: &mut Value| v["site"]["backend"]["services"][0] = json!({"flows": []})) as fn(&mut Value)),
        ("a service that isn't a name", |v| v["site"]["backend"]["services"][0]["id"] = json!("Web Shop")),
        ("a service listing a thing that isn't a name", |v| v["site"]["backend"]["services"][0]["flows"] = json!(["Bad Flow"])),
        ("a front that isn't a name", |v| v["site"]["backend"]["front"] = json!("Web Shop")),
        ("a send with no message", |v| v["site"]["backend"]["flows"][0]["nodes"][0]["kind"] = json!({"type": "send"})),
    ] {
        let mut v = good.clone();
        mutate(&mut v);
        assert!(validate(&file_schema(), &v).is_err(), "the schema accepted a file with {what}");
    }
}
