//! WC-27a: what an agent is told about components. `setGrants` is the designer's alone, so no schema an agent is shown has a word for it,
//! and a component node an agent adds has no `grants` to set.

mod common;

use common::slice::slice_site;
use common::validate::validate;
use craft_mcp_server::check_arguments;
use serde_json::{Value, json};
use webcraft_mcp::{TOOL_NAMES, command_schema, file_schema, tool_list};
use webcraft_model::file::{from_json, to_json};
use webcraft_model::{Backend, Collection, Field, FieldKind, Flow, Grants, Method, Node, NodeKind, Trigger};

const HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn component(extra: Value) -> Value {
    let mut kind = json!({
        "type": "component", "file": "components/slug_maker.wasm", "sha256": HASH,
        "inputs": [{"name": "title", "kind": {"type": "text", "max": 100}, "required": true}],
        "outputs": [{"name": "slug", "kind": {"type": "text", "max": 100}}],
    });
    if let (Some(map), Value::Object(more)) = (kind.as_object_mut(), extra) {
        map.extend(more);
    }
    kind
}

fn add_node(kind: Value) -> Value {
    json!({"command": "addNode", "flow": "slugify", "node": {"id": "make", "kind": kind}})
}

#[test]
fn set_grants_is_not_in_the_command_schema_and_no_schema_has_a_grants_property() {
    let schema = command_schema();
    let Value::Array(commands) = &schema["oneOf"] else { panic!("the schema is a list of commands") };
    let names: Vec<&str> = commands.iter().filter_map(|c| c["properties"]["command"]["const"].as_str()).collect();
    assert!(names.contains(&"setComponent"), "an agent may change a component's file and hash");
    assert!(!names.contains(&"setGrants"), "setGrants is in the schema");
    let text = serde_json::to_string(&schema).expect("json");
    assert!(!text.contains("setGrants") && !text.contains("\"grants\""), "the agent's command schema has a word for grants");
    // The same for everything an agent can read of the tools: not one schema names grants.
    for tool in tool_list() {
        let text = serde_json::to_string(&tool).expect("json");
        assert!(!text.contains("setGrants") && !text.contains("\"grants\""), "{} offers grants", tool["name"]);
    }
    // The file's schema, which is what a site holds, does have them: the designer's file can say what a component may reach.
    let file = serde_json::to_string(&file_schema()).expect("json");
    assert!(file.contains("\"grants\""), "the file schema has grants");
}

#[test]
fn a_command_that_sets_grants_does_not_match_what_an_agent_is_shown() {
    let cmd = command_schema();
    let set = json!({"command": "setGrants", "flow": "slugify", "node": "make", "grants": {"read": ["orders"]}});
    assert!(validate(&cmd, &set).is_err(), "the schema accepted setGrants");
    assert!(validate(&cmd, &json!({"command": "setGrants", "flow": "slugify", "node": "make", "grants": {}, "designer": true})).is_err());
    // A component added with no grants matches; with the `grants` property, even an empty one, it doesn't.
    validate(&cmd, &add_node(component(json!({})))).expect("a component with no grants matches");
    for grants in [json!({}), json!({"read": ["orders"]}), json!({"http": ["https://api.example.org"]})] {
        let sent = add_node(component(json!({"grants": grants.clone()})));
        assert!(validate(&cmd, &sent).is_err(), "the schema accepted a component with grants {grants}");
    }
    // The same through insertNode, a whole flow, and setNodeKind.
    let insert = json!({"command": "insertNode", "flow": "slugify", "node": {"id": "make", "kind": component(json!({"grants": {"read": ["orders"]}}))}, "after": null});
    assert!(validate(&cmd, &insert).is_err());
    let flow = json!({"id": "f", "trigger": {"type": "request", "method": "post", "path": "/a", "fields": []},
                      "nodes": [{"id": "make", "kind": component(json!({"grants": {"read": ["orders"]}}))}]});
    assert!(validate(&cmd, &json!({"command": "addFlow", "flow": flow})).is_err());
    let set_kind = json!({"command": "setNodeKind", "flow": "slugify", "node": "make", "kind": component(json!({"grants": {"write": ["orders"]}}))});
    assert!(validate(&cmd, &set_kind).is_err());
    // setComponent matches with its own fields and nothing else.
    let ok = json!({"command": "setComponent", "flow": "slugify", "node": "make", "file": "components/slug_maker.wasm", "sha256": HASH,
                    "inputs": [], "outputs": []});
    validate(&cmd, &ok).expect("setComponent matches");
    let mut with_grants = ok.clone();
    with_grants["grants"] = json!({"read": ["orders"]});
    assert!(validate(&cmd, &with_grants).is_err(), "setComponent took a grants property");
    let mut bad_hash = ok.clone();
    bad_hash["sha256"] = json!("ABC");
    assert!(validate(&cmd, &bad_hash).is_err());
    let mut bad_file = ok;
    bad_file["file"] = json!("../x.wasm");
    assert!(validate(&cmd, &bad_file).is_err());
}

#[test]
fn the_apply_tool_takes_no_set_grants_and_no_component_with_grants() {
    let tools = tool_list();
    assert!(TOOL_NAMES.contains(&"apply"));
    let apply = tools.iter().find(|t| t["name"] == "apply").expect("apply");
    let schema = &apply["inputSchema"];
    // The arguments are checked deeply by the schema (the shallow `check_arguments` looks only at the top level, and the window checks again).
    let sends = |commands: Value| validate(schema, &json!({"commands": commands}));
    assert!(sends(json!([{"command": "setGrants", "flow": "slugify", "node": "make", "grants": {"read": ["orders"]}}])).is_err());
    assert!(sends(json!([add_node(component(json!({"grants": {"read": ["orders"]}})))])).is_err());
    sends(json!([add_node(component(json!({})))])).expect("a component with no grants is a command an agent may send");
    check_arguments(&tools, "apply", &json!({"commands": [add_node(component(json!({})))]})).expect("and the tool takes it");
    // No tool takes a command by another road: none of the others accepts a `commands` or a `grants` argument.
    for tool in &tools {
        if tool["name"] == "apply" {
            continue;
        }
        let props = tool["inputSchema"]["properties"].as_object().cloned().unwrap_or_default();
        assert!(!props.contains_key("commands") && !props.contains_key("grants"), "{} takes commands", tool["name"]);
    }
}

#[test]
fn the_file_schema_takes_a_site_with_grants() {
    let schema = file_schema();
    let mut site = slice_site();
    let node = Node::new(
        "make",
        NodeKind::Component {
            file: "components/slug_maker.wasm".into(),
            sha256: HASH.into(),
            inputs: vec![],
            outputs: vec![],
            grants: Grants { read: vec!["orders".into()], write: vec![], http: vec!["https://api.example.org".into()] },
        },
    );
    site.backend = Backend {
        collections: vec![Collection { name: "orders".into(), fields: vec![Field::new("item", FieldKind::Text { max: 100 })], shown_to: None }],
        flows: vec![Flow {
            id: "slugify".into(),
            trigger: Trigger::Request { method: Method::Post, path: "/api/slug".into(), fields: vec![] },
            start: Some("make".into()),
            nodes: vec![node],
            access: Default::default(),
        }],
        ..Backend::default()
    };
    let text = to_json(&site).expect("saves");
    let good: Value = serde_json::from_str(&text).expect("json");
    validate(&schema, &good).unwrap_or_else(|why| panic!("{why}"));
    assert_eq!(from_json(&text).expect("opens"), site);
    fn kind(v: &mut Value) -> &mut Value {
        &mut v["site"]["backend"]["flows"][0]["nodes"][0]["kind"]
    }
    let mut unknown = good.clone();
    kind(&mut unknown)["grants"]["exec"] = json!(["ls"]);
    assert!(validate(&schema, &unknown).is_err(), "an unknown grant matched the file schema");
    let mut hash = good.clone();
    kind(&mut hash)["sha256"] = json!("nope");
    assert!(validate(&schema, &hash).is_err());
    let mut origin = good.clone();
    kind(&mut origin)["grants"]["http"] = json!(["https://api.example.org/v1 and more"]);
    assert!(validate(&schema, &origin).is_err());
    let mut twice = good.clone();
    kind(&mut twice)["grants"]["read"] = json!(["orders", "orders"]);
    assert!(validate(&schema, &twice).is_err(), "a grant listed twice matched the file schema");
}
