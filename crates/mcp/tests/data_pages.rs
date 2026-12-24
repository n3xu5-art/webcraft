//! WC-28a: what an agent is told about pages that show data. `setShownTo`, who may see a collection on a page, is the designer's own
//! choice: it is not in the command schema or the `apply` tool's schema, and a command that says it anyway is refused by the document.

mod common;

use common::slice::slice_site;
use common::validate::validate;
use serde_json::{Value, json};
use webcraft_edit::{Command, Document, EditError};
use webcraft_mcp::{command_schema, file_schema, tool_list};

fn names(schema: &Value) -> Vec<String> {
    let Value::Array(commands) = &schema["oneOf"] else { panic!("a list of commands") };
    commands.iter().filter_map(|c| c["properties"]["command"]["const"].as_str().map(str::to_owned)).collect()
}

#[test]
fn set_shown_to_is_not_in_the_command_schema_or_the_apply_tools_schema() {
    let schema = command_schema();
    let all = names(&schema);
    assert!(all.iter().any(|n| n == "setPageInputs") && all.iter().any(|n| n == "setPageItem"), "the agent may set inputs and items: {all:?}");
    assert!(!all.iter().any(|n| n == "setShownTo"), "setShownTo is in the command schema");
    let sent = json!({"command": "setShownTo", "collection": "posts", "shownTo": {"type": "anyone"}});
    assert!(validate(&schema, &sent).is_err(), "the schema accepts setShownTo");
    let apply = tool_list().into_iter().find(|t| t["name"] == "apply").expect("apply");
    assert!(validate(&apply["inputSchema"], &json!({"commands": [sent]})).is_err(), "the apply tool accepts setShownTo");
    assert!(!apply["inputSchema"].to_string().contains("setShownTo"), "the apply tool names setShownTo");
    // The file schema does describe a collection's shownTo: a file is the designer's, and an agent can't write one in.
    assert!(file_schema().to_string().contains("shownTo"));
}

#[test]
fn a_set_shown_to_that_is_sent_anyway_is_refused_whatever_it_carries() {
    let mut doc = Document::new(slice_site());
    doc.apply(Command::AddCollection { collection: webcraft_model::Collection { name: "posts".into(), fields: vec![], shown_to: None } })
        .expect("a hidden collection");
    let before = doc.site().clone();
    for sent in [
        json!({"command": "setShownTo", "collection": "posts", "shownTo": {"type": "anyone"}}),
        json!({"command": "setShownTo", "collection": "posts", "shownTo": {"type": "anyone"}, "designer": true}),
        json!({"command": "setShownTo", "collection": "posts", "shownTo": null, "designer": true}),
    ] {
        let read: Command = serde_json::from_value(sent.clone()).expect("a command that parses");
        let err = doc.apply(read).expect_err("an agent opened data to a page");
        assert!(matches!(err, EditError::Protected(_)), "{sent}: {err:?}");
        assert_eq!(doc.site(), &before, "{sent} changed the site");
    }
}

#[test]
fn the_new_commands_and_tags_match_the_schema() {
    let schema = command_schema();
    for sent in [
        json!({"command": "setPageInputs", "index": 0, "inputs": [{"name": "order", "kind": {"type": "text", "max": 20}, "required": true}]}),
        json!({"command": "setPageItem", "index": 0, "item": "posts"}),
        json!({"command": "setPageItem", "index": 0, "item": null}),
        json!({"command": "setTag", "path": [0], "tag": {"type": "hole", "value": {"name": "title"}}}),
        json!({"command": "setTag", "path": [0], "tag": {"type": "repeat", "value": {"collection": "posts", "limit": 10}}}),
        json!({"command": "setTag", "path": [0], "tag": {"type": "repeat", "value": {"collection": "posts", "limit": 100_000}}}),
        json!({"command": "setTag", "path": [0], "tag": {"type": "repeat", "value": {"collection": "posts"}}}),
        json!({"command": "setTag", "path": [0], "tag": {"type": "a", "value": {"href": {"type": "hole", "value": "path"}}}}),
    ] {
        validate(&schema, &sent).unwrap_or_else(|e| panic!("{sent}: {e}"));
    }
    for bad in [
        json!({"command": "setTag", "path": [0], "tag": {"type": "repeat", "value": {"collection": "posts", "limit": 0}}}),
        json!({"command": "setPageInputs", "index": 0, "inputs": (0..17).map(|i| json!({"name": format!("v{i}"), "kind": {"type": "bool"}})).collect::<Vec<_>>()}),
    ] {
        assert!(validate(&schema, &bad).is_err(), "{bad} was accepted");
    }
}
