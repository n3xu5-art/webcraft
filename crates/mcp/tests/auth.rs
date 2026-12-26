//! WC-24a: sign-in and roles in the two published schemas, checked with the one validator of this crate's tests. Good and bad
//! calls of each new command, the example file against the file schema, and files that break the schema's rules.

mod common;

use std::path::PathBuf;

use common::validate::validate;
use serde_json::{Value, json};
use webcraft_edit::Command;
use webcraft_mcp::{command_schema, file_schema};
use webcraft_model::file::{from_json, to_json};

fn example() -> webcraft_model::Site {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/wc24a/members.webcraft");
    from_json(&std::fs::read_to_string(path).expect("the example")).expect("opens")
}

#[test]
fn the_example_file_matches_the_file_schema() {
    let value: Value = serde_json::from_str(&to_json(&example()).expect("saves")).expect("json");
    validate(&file_schema(), &value).expect("the file matches its schema");
}

#[test]
fn a_file_with_broken_sign_in_does_not_match_the_file_schema() {
    let good: Value = serde_json::from_str(&to_json(&example()).expect("saves")).expect("json");
    for (what, mutate) in [
        (
            "a provider kind it doesn't know",
            (|v: &mut Value| v["site"]["backend"]["auth"][0]["kind"]["type"] = json!("carrierPigeon")) as fn(&mut Value),
        ),
        ("an openId provider with no issuer", |v| v["site"]["backend"]["auth"][0]["kind"] = json!({"type": "openId"})),
        ("an openId issuer that isn't https", |v| {
            v["site"]["backend"]["auth"][0]["kind"] = json!({"type": "openId", "issuer": "http://id.example.org"})
        }),
        ("a provider with no label", |v| {
            v["site"]["backend"]["auth"][0].as_object_mut().expect("object").remove("label");
        }),
        ("an empty label", |v| v["site"]["backend"]["auth"][0]["label"] = json!("")),
        ("a label over 80", |v| v["site"]["backend"]["auth"][0]["label"] = json!("x".repeat(81))),
        ("nine providers", |v| {
            let one = v["site"]["backend"]["auth"][0].clone();
            v["site"]["backend"]["auth"] = Value::Array(vec![one; 9]);
        }),
        ("a role that isn't a name", |v| v["site"]["backend"]["roles"][0] = json!("Not A Name")),
        ("an access that isn't one", |v| v["site"]["pages"][1]["access"] = json!({"type": "nobody"})),
        ("a role access with no name", |v| v["site"]["backend"]["flows"][1]["access"] = json!({"type": "role"})),
        ("a page access that is a word", |v| v["site"]["pages"][1]["access"] = json!("signedIn")),
    ] {
        let mut v = good.clone();
        mutate(&mut v);
        assert!(validate(&file_schema(), &v).is_err(), "the schema accepted a file with {what}");
    }
}

#[test]
fn every_sign_in_command_matches_the_command_schema_and_reads() {
    let good = [
        json!({"command": "addProvider", "provider": {"id": "n3xu5", "kind": {"type": "n3xu5"}, "label": "Sign in with n3xu5"}}),
        json!({"command": "addProvider", "provider": {"id": "work", "kind": {"type": "openId", "issuer": "https://id.example.org/realms/main"}, "label": "Work"}}),
        json!({"command": "removeProvider", "id": "work"}),
        json!({"command": "setProvider", "provider": {"id": "gh", "kind": {"type": "github"}, "label": "GitHub"}}),
        json!({"command": "addRole", "name": "editor"}),
        json!({"command": "removeRole", "name": "editor"}),
        json!({"command": "renameRole", "from": "editor", "to": "writer"}),
        json!({"command": "keepRoleApart", "role": "judge", "notWith": ["editor"]}),
        json!({"command": "setFlowAccess", "flow": "f", "access": {"type": "anyone"}}),
        json!({"command": "setFlowAccess", "flow": "f", "access": {"type": "signedIn"}}),
        json!({"command": "setFlowAccess", "flow": "f", "access": {"type": "role", "name": "editor"}}),
        json!({"command": "setPageAccess", "index": 1, "access": {"type": "signedIn"}}),
        json!({"command": "addFlow", "flow": {"id": "f", "trigger": {"type": "form"}, "access": {"type": "signedIn"}}}),
        json!({"command": "addPage", "index": 1, "page": {"slug": "members", "title": "Members", "body": [], "access": {"type": "signedIn"}}}),
        json!({"command": "addCollection", "collection": {"name": "posts", "fields": [{"name": "author", "kind": {"type": "person"}, "required": true}]}}),
        json!({"command": "addField", "collection": "posts", "field": {"name": "who", "kind": {"type": "list", "of": {"type": "person"}}}}),
    ];
    for value in good {
        validate(&command_schema(), &value).unwrap_or_else(|e| panic!("{e} for {value}"));
        let read: Command = serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("{e} for {value}"));
        assert_eq!(serde_json::to_value(&read).expect("writes")["command"], value["command"]);
    }
    let bad = [
        json!({"command": "addProvider", "provider": {"id": "x", "kind": {"type": "carrierPigeon"}, "label": "X"}}),
        json!({"command": "addProvider", "provider": {"id": "X Y", "kind": {"type": "google"}, "label": "X"}}),
        json!({"command": "addProvider", "provider": {"id": "x", "kind": {"type": "google"}}}),
        json!({"command": "addProvider", "provider": {"id": "x", "kind": {"type": "openId", "issuer": "ftp://example.org"}, "label": "X"}}),
        json!({"command": "removeProvider"}),
        json!({"command": "addRole"}),
        json!({"command": "renameRole", "from": "a"}),
        json!({"command": "keepRoleApart", "role": "a"}),
        json!({"command": "setFlowAccess", "flow": "f", "access": {"type": "everyone"}}),
        json!({"command": "setFlowAccess", "flow": "f", "access": {"type": "role"}}),
        json!({"command": "setFlowAccess", "flow": "f"}),
        json!({"command": "setPageAccess", "index": -1, "access": {"type": "anyone"}}),
        json!({"command": "setPageAccess", "access": {"type": "anyone"}}),
        json!({"command": "addField", "collection": "posts", "field": {"name": "who", "kind": {"type": "person", "of": 1}}}),
    ];
    for value in bad {
        assert!(validate(&command_schema(), &value).is_err(), "the schema accepted {value}");
    }
    // A call the schema lets through but the model refuses: the document's own sentence says why.
    let value = json!({"command": "setFlowAccess", "flow": "f", "access": {"type": "role", "name": "Bad Name"}});
    assert!(validate(&command_schema(), &value).is_err());
}
