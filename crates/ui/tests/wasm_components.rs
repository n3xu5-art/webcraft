//! WC-27a: an agent's `apply` in the open window can't grant a component anything (`docs/design.md` §23.1). The tool goes through
//! `App::control`, the same road every agent command takes.

mod common;

use common::editor;
use common::slice::slice_site;
use egui_kittest::Harness;
use serde_json::{Value, json};
use webcraft_edit::{Command, Document};
use webcraft_model::{Backend, Collection, Field, FieldKind, Flow, Grants, Method, Node, NodeKind, Trigger};
use webcraft_ui::App;

const HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn component(grants: Grants) -> NodeKind {
    NodeKind::Component { file: "components/slug_maker.wasm".into(), sha256: HASH.into(), inputs: vec![], outputs: vec![], grants }
}

/// The slice site with a backend: a collection `orders` and a flow `slugify` holding the component `make`, with no grants.
fn open() -> Harness<'static, App> {
    let mut site = slice_site();
    site.backend = Backend {
        collections: vec![Collection { name: "orders".into(), fields: vec![Field::new("item", FieldKind::Text { max: 100 })], shown_to: None }],
        flows: vec![Flow {
            id: "slugify".into(),
            trigger: Trigger::Request { method: Method::Post, path: "/api/slug".into(), fields: vec![] },
            start: Some("make".into()),
            nodes: vec![Node::new("make", component(Grants::default()))],
            access: Default::default(),
        }],
        ..Backend::default()
    };
    let (mut harness, _log) = editor();
    harness.state_mut().open_document(Document::new(site), None);
    harness.run();
    harness
}

fn call(harness: &mut Harness<'_, App>, commands: Vec<Value>) -> Result<Value, String> {
    let answer = harness.state_mut().control("apply", &json!({"commands": commands}));
    harness.run();
    answer
}

fn grants_of(harness: &Harness<'_, App>, node: &str) -> Grants {
    match &harness.state().document().site().backend.flows[0].node(node).expect("the node").kind {
        NodeKind::Component { grants, .. } => grants.clone(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_agents_apply_can_not_grant_a_component_anything() {
    let mut harness = open();
    let before = harness.state().document().site().clone();
    let grants = Grants { read: vec!["orders".into()], write: vec!["orders".into()], http: vec!["https://api.example.org".into()] };
    // The command as the window itself would build it, carrying the designer's say-so, and written as JSON: the flag does not survive.
    let designer = Command::SetGrants { flow: "slugify".into(), node: "make".into(), grants: grants.clone(), designer: true };
    let as_json = serde_json::to_value(&designer).expect("JSON");
    assert!(as_json.get("designer").is_none());
    for sent in [
        as_json,
        json!({"command": "setGrants", "flow": "slugify", "node": "make", "grants": {"read": ["orders"]}, "designer": true}),
        json!({"command": "setGrants", "flow": "slugify", "node": "make", "grants": {}}),
    ] {
        let why = call(&mut harness, vec![sent.clone()]).expect_err("an agent granted a component something");
        assert!(why.contains("designer"), "{sent}: {why}");
        assert_eq!(harness.state().document().site(), &before, "{sent} changed the site");
    }
    // A component an agent adds has no grants, and it can't bring any with it.
    let added = |id: &str, grants: Value| json!({"command": "addNode", "flow": "slugify", "node": {"id": id, "kind": {"type": "component", "file": "components/b.wasm", "sha256": HASH, "grants": grants}}});
    call(&mut harness, vec![added("fresh", json!({}))]).expect("a component with no grants is added");
    assert_eq!(grants_of(&harness, "fresh"), Grants::default());
    let site = harness.state().document().site().clone();
    let why = call(&mut harness, vec![added("sneaky", json!({"read": ["orders"]}))]).expect_err("refused");
    assert!(why.contains("no grants") || why.contains("grant"), "{why}");
    assert_eq!(harness.state().document().site(), &site);
    // The one grant there is on the site is still none: the person is the only one who can give it.
    assert_eq!(grants_of(&harness, "make"), Grants::default());
}
