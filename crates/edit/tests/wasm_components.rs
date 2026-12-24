//! WC-27a: the commands for components (`docs/design.md` §23). `SetGrants` is the designer's alone: no command that can be written as
//! JSON reaches a grant, and a component an agent adds has none.

use serde_json::json;
use webcraft_edit::{After, Command, Document, EditError};
use webcraft_model::{
    Backend, Collection, Element, Field, FieldKind, Flow, Grants, Input, Method, Node, NodeKind, Page, Port, Profile, Response, Site, Tag, Trigger,
};

const HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const OTHER: &str = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";

fn text(max: u32) -> FieldKind {
    FieldKind::Text { max }
}

fn component(grants: Grants) -> NodeKind {
    NodeKind::Component {
        file: "components/slug_maker.wasm".into(),
        sha256: HASH.into(),
        inputs: vec![Field::new("title", text(100)).required()],
        outputs: vec![Field::new("slug", text(100)).required()],
        grants,
    }
}

fn grants(read: &[&str], write: &[&str], http: &[&str]) -> Grants {
    let own = |l: &[&str]| l.iter().map(|s| (*s).to_owned()).collect();
    Grants { read: own(read), write: own(write), http: own(http) }
}

/// A site whose flow `slugify` has a component node `make` (with `grants`) and a node `answer` that reads its `slug`.
fn site(grants: Grants) -> Site {
    let flow = Flow {
        id: "slugify".into(),
        trigger: Trigger::Request { method: Method::Post, path: "/api/slug".into(), fields: vec![Field::new("title", text(100)).required()] },
        start: Some("make".into()),
        nodes: vec![
            Node::new("make", component(grants)).with_input("title", Input::wire("trigger", "title")).then(Port::Next, "answer"),
            Node::new("answer", NodeKind::Respond { response: Response::Json { fields: vec![Field::new("slug", text(100)).required()] } })
                .with_input("slug", Input::wire("make", "slug")),
        ],
        access: Default::default(),
    };
    Site {
        style_island: None,
        fonts: Vec::new(),
        handover: false,
        designer: None,
        handover_note: None,
        profile: Default::default(),
        canary_days: webcraft_model::DEFAULT_CANARY_DAYS,
        island_scripts: Default::default(),
        time_zone: None,
        sitemap: true,
        version_address: None,
        mirrors: Vec::new(),
        mirror: None,
        backend: Backend {
            collections: vec![
                Collection { name: "orders".into(), fields: vec![Field::new("item", text(100))], shown_to: None },
                Collection { name: "notes".into(), fields: vec![Field::new("body", text(100))], shown_to: None },
            ],
            flows: vec![flow],
            ..Backend::default()
        },
        host: None,
        name: "Shop".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Shop".into(),
            body: vec![Element::new(Tag::Main, "Main")],
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        }],
        breakpoints: vec![],
        tokens: vec![],
        theme: webcraft_model::Theme::default(),
    }
}

fn kind_of<'a>(doc: &'a Document, node: &str) -> &'a NodeKind {
    &doc.site().backend.flows[0].node(node).expect("the node").kind
}

fn grants_of(doc: &Document, node: &str) -> Grants {
    match kind_of(doc, node) {
        NodeKind::Component { grants, .. } => grants.clone(),
        other => panic!("not a component: {other:?}"),
    }
}

/// What an agent sends: JSON, read the way the tools and `webcraft-cli apply` read it.
fn from_agent(value: serde_json::Value) -> Command {
    serde_json::from_value(value).expect("a command that parses")
}

fn set_grants(g: Grants, designer: bool) -> Command {
    Command::SetGrants { flow: "slugify".into(), node: "make".into(), grants: g, designer }
}

#[test]
fn the_designer_sets_grants_in_one_undo_step() {
    let mut doc = Document::new(site(Grants::default()));
    let g = grants(&["orders"], &["notes"], &["https://api.example.org"]);
    doc.apply(set_grants(g.clone(), true)).expect("the designer grants");
    assert_eq!(grants_of(&doc, "make"), g);
    assert!(doc.is_dirty());
    assert!(doc.undo());
    assert_eq!(grants_of(&doc, "make"), Grants::default(), "one undo takes the grant back");
    assert!(doc.redo());
    assert_eq!(grants_of(&doc, "make"), g);
    // Taking a grant away is a grant command too.
    doc.apply(set_grants(Grants::default(), true)).expect("the designer takes them back");
    assert_eq!(grants_of(&doc, "make"), Grants::default());
}

#[test]
fn set_grants_is_refused_to_every_source_but_the_designer_and_changes_nothing() {
    let mut doc = Document::new(site(Grants::default()));
    let before = doc.site().clone();
    // The command as an agent can write it: JSON. The flag is never read, whatever the JSON says.
    for sent in [
        json!({"command": "setGrants", "flow": "slugify", "node": "make", "grants": {"read": ["orders"]}}),
        json!({"command": "setGrants", "flow": "slugify", "node": "make", "grants": {"read": ["orders"]}, "designer": true}),
        json!({"command": "setGrants", "flow": "slugify", "node": "make", "grants": {"http": ["https://api.example.org"]}, "designer": true}),
        json!({"command": "setGrants", "flow": "slugify", "node": "make", "grants": {}}),
        // Even a command that names nothing real is refused for who sent it, before anything else.
        json!({"command": "setGrants", "flow": "nowhere", "node": "ghost", "grants": {"write": ["orders"]}, "designer": true}),
    ] {
        let err = doc.apply(from_agent(sent.clone())).expect_err("an agent granted a component something");
        assert!(matches!(&err, EditError::Protected(why) if why.contains("designer")), "{sent}: {err}");
        assert_eq!(doc.site(), &before, "{sent} changed the site");
        assert!(!doc.is_dirty() && !doc.can_undo(), "{sent} left a trace");
    }
    // The flag is not part of the command's JSON either way.
    let written = serde_json::to_value(set_grants(Grants::default(), true)).expect("writes");
    assert!(written.get("designer").is_none(), "{written}");
    assert_eq!(written["command"], "setGrants");
    // Handed over, the designer's own command is refused too, as every backend command is, until the site is taken back.
    let mut handed = site(Grants::default());
    handed.handover = true;
    let mut doc = Document::new(handed);
    assert!(matches!(doc.apply(set_grants(grants(&["orders"], &[], &[]), true)), Err(EditError::Protected(_))));
    assert!(matches!(doc.apply(set_grants(grants(&["orders"], &[], &[]), false)), Err(EditError::Protected(_))));
    assert_eq!(grants_of(&doc, "make"), Grants::default());
}

#[test]
fn a_designers_grant_is_judged_like_the_rest_of_the_backend() {
    let mut doc = Document::new(site(Grants::default()));
    let before = doc.site().clone();
    for (bad, why) in [
        (grants(&["ghosts"], &[], &[]), "ghosts"),
        (grants(&["orders", "orders"], &[], &[]), "twice"),
        (grants(&[], &[], &["http://api.example.org"]), "https"),
        (grants(&[], &[], &["https://10.0.0.1"]), "private"),
        (grants(&[], &[], &["https://api.example.org/v1"]), "path"),
    ] {
        let err = doc.apply(set_grants(bad, true)).expect_err("refused").to_string();
        assert!(err.contains(why), "{why}: {err}");
        assert_eq!(doc.site(), &before);
    }
    // The onion profile allows no http grant.
    doc.apply(Command::SetProfile { profile: Profile::Onion }).expect("onion");
    let err = doc.apply(set_grants(grants(&[], &[], &["https://api.example.org"]), true)).expect_err("refused").to_string();
    assert!(err.contains("onion"), "{err}");
    doc.apply(set_grants(grants(&["orders"], &["orders"], &[]), true)).expect("read and write are fine under it");
    // A node that isn't a component has no grants to set.
    let err = doc.apply(Command::SetGrants { flow: "slugify".into(), node: "answer".into(), grants: Grants::default(), designer: true });
    assert!(err.expect_err("refused").to_string().contains("not a component"));
}

#[test]
fn an_agent_adds_a_component_with_no_grants_and_any_grants_it_carries_are_refused() {
    let mut doc = Document::new(site(Grants::default()));
    let added = |id: &str, grants: serde_json::Value| {
        json!({"command": "addNode", "flow": "slugify", "node": {"id": id, "kind": {
            "type": "component", "file": "components/other.wasm", "sha256": HASH,
            "inputs": [{"name": "title", "kind": {"type": "text", "max": 100}}],
            "outputs": [{"name": "slug", "kind": {"type": "text", "max": 100}}],
            "grants": grants,
        }}})
    };
    // With no grants: added, and its grants are empty.
    doc.apply(from_agent(added("more", json!({})))).expect("added");
    assert_eq!(grants_of(&doc, "more"), Grants::default());
    // And a component whose JSON leaves `grants` out has none too.
    let bare = json!({"command": "addNode", "flow": "slugify", "node": {"id": "bare", "kind": {"type": "component", "file": "components/o.wasm", "sha256": HASH}}});
    doc.apply(from_agent(bare)).expect("added");
    assert_eq!(grants_of(&doc, "bare"), Grants::default());
    // With any grant, by any command that carries a node, it is refused and nothing changes.
    let before = doc.site().clone();
    for grants in [json!({"read": ["orders"]}), json!({"write": ["orders"]}), json!({"http": ["https://api.example.org"]})] {
        let err = doc.apply(from_agent(added("sneaky", grants.clone()))).expect_err("an agent's component got a grant");
        assert!(err.to_string().contains("no grants") && err.to_string().contains("designer"), "{grants}: {err}");
        assert_eq!(doc.site(), &before);
        let node = added("sneaky", grants.clone())["node"].clone();
        let insert = json!({"command": "insertNode", "flow": "slugify", "node": node.clone(), "after": null});
        assert!(doc.apply(from_agent(insert)).is_err(), "insertNode carried a grant in");
        let flow = json!({"id": "second", "trigger": {"type": "request", "method": "post", "path": "/api/two", "fields": []}, "start": "sneaky", "nodes": [node]});
        assert!(doc.apply(from_agent(json!({"command": "addFlow", "flow": flow}))).is_err(), "addFlow carried a grant in");
        assert_eq!(doc.site(), &before);
    }
    // setNodeKind can't change a grant either: the same grants are kept, others are refused.
    let granted = Document::new(site(grants(&["orders"], &[], &[])));
    let mut doc = granted;
    let swap = |g: serde_json::Value| {
        json!({"command": "setNodeKind", "flow": "slugify", "node": "make", "kind": {
            "type": "component", "file": "components/slug_maker.wasm", "sha256": OTHER,
            "inputs": [{"name": "title", "kind": {"type": "text", "max": 100}, "required": true}],
            "outputs": [{"name": "slug", "kind": {"type": "text", "max": 100}, "required": true}],
            "grants": g,
        }})
    };
    assert!(doc.apply(from_agent(swap(json!({"read": ["orders"], "write": ["orders"]})))).is_err());
    assert!(doc.apply(from_agent(swap(json!({})))).is_err(), "emptying a grant is the designer's too");
    doc.apply(from_agent(swap(json!({"read": ["orders"]})))).expect("the same grants stay");
    assert_eq!(grants_of(&doc, "make"), grants(&["orders"], &[], &[]));
}

#[test]
fn set_component_is_open_to_agents_and_keeps_the_grants() {
    let mut doc = Document::new(site(grants(&["orders"], &["orders"], &["https://api.example.org"])));
    let change = json!({
        "command": "setComponent", "flow": "slugify", "node": "make", "file": "components/slug_v2.wasm", "sha256": OTHER,
        "inputs": [{"name": "title", "kind": {"type": "text", "max": 100}, "required": true}, {"name": "extra", "kind": {"type": "bool"}}],
        "outputs": [{"name": "slug", "kind": {"type": "text", "max": 100}, "required": true}],
    });
    doc.apply(from_agent(change)).expect("an agent may change the file and the hash");
    match kind_of(&doc, "make") {
        NodeKind::Component { file, sha256, inputs, grants, .. } => {
            assert_eq!((file.as_str(), sha256.as_str(), inputs.len()), ("components/slug_v2.wasm", OTHER, 2));
            assert_eq!(*grants, self::grants(&["orders"], &["orders"], &["https://api.example.org"]), "the grants are the designer's and stay");
        }
        other => panic!("{other:?}"),
    }
    assert!(doc.undo());
    assert!(matches!(kind_of(&doc, "make"), NodeKind::Component { sha256, .. } if sha256 == HASH));
    // Dropping an input the node has wired drops the wire; dropping an output another node reads is refused.
    let drop_input = |outputs: serde_json::Value| {
        json!({"command": "setComponent", "flow": "slugify", "node": "make", "file": "components/slug_maker.wasm", "sha256": HASH,
               "inputs": [], "outputs": outputs})
    };
    let before = doc.site().clone();
    let err = doc.apply(from_agent(drop_input(json!([])))).expect_err("answer reads slug").to_string();
    assert!(err.contains("slug"), "{err}");
    assert_eq!(doc.site(), &before);
    doc.apply(from_agent(drop_input(json!([{"name": "slug", "kind": {"type": "text", "max": 100}, "required": true}])))).expect("fine");
    assert!(doc.site().backend.flows[0].node("make").expect("node").inputs.is_empty(), "the wire to a dropped input went with it");
    // Judged as any node is: a bad file, a bad hash, a node that isn't a component.
    let bad = |file: &str, sha: &str| {
        json!({"command": "setComponent", "flow": "slugify", "node": "make", "file": file, "sha256": sha, "inputs": [],
               "outputs": [{"name": "slug", "kind": {"type": "text", "max": 100}}]})
    };
    let before = doc.site().clone();
    assert!(doc.apply(from_agent(bad("../x.wasm", HASH))).is_err());
    assert!(doc.apply(from_agent(bad("components/a.wasm", "abc"))).is_err());
    assert!(doc.apply(from_agent(json!({"command": "setComponent", "flow": "slugify", "node": "answer", "file": "components/a.wasm", "sha256": HASH, "inputs": [], "outputs": []}))).is_err());
    assert_eq!(doc.site(), &before);
}

#[test]
fn renaming_a_collection_renames_the_grants_and_a_granted_collection_cannot_be_removed() {
    let mut doc = Document::new(site(grants(&["orders"], &["orders", "notes"], &[])));
    doc.apply(Command::RenameCollection { from: "orders".into(), to: "sales".into() }).expect("renamed");
    assert_eq!(grants_of(&doc, "make"), grants(&["sales"], &["sales", "notes"], &[]), "the same access under the new name");
    let before = doc.site().clone();
    let err = doc.apply(Command::RemoveCollection { name: "notes".into() }).expect_err("still granted");
    assert!(err.to_string().contains("notes"), "{err}");
    assert_eq!(doc.site(), &before);
    // A reference to the collection in a declared field follows a rename too.
    let mut s = site(Grants::default());
    if let NodeKind::Component { outputs, .. } = &mut s.backend.flows[0].nodes[0].kind {
        outputs.push(Field::new("order", FieldKind::Ref { collection: "orders".into() }));
    }
    let mut doc = Document::new(s);
    doc.apply(Command::RenameCollection { from: "orders".into(), to: "sales".into() }).expect("renamed");
    assert!(
        matches!(kind_of(&doc, "make"), NodeKind::Component { outputs, .. } if outputs.iter().any(|f| f.kind == FieldKind::Ref { collection: "sales".into() }))
    );
}

#[test]
fn insert_node_after_and_remove_work_for_a_component_like_any_node() {
    let mut doc = Document::new(site(Grants::default()));
    let node = Node::new("again", component(Grants::default())).with_input("title", Input::wire("trigger", "title"));
    doc.apply(Command::InsertNode { flow: "slugify".into(), node, after: Some(After { node: "make".into(), port: Port::Next }) }).expect("inserted");
    assert!(doc.site().backend.flows[0].node("again").is_some());
    doc.apply(Command::LiftNode { flow: "slugify".into(), node: "again".into() }).expect("lifted");
    assert!(doc.undo() && doc.undo());
}
