//! WC-28a: the commands for pages that show data, as data, one undo step each; and `SetShownTo`, which only the designer can give
//! (the flag is never read from JSON, so no agent, file or script can open data to a page).

use serde_json::json;
use webcraft_edit::{Command, Document, EditError};
use webcraft_model::{
    Access, Backend, Collection, Element, Field, FieldKind, Flow, Href, Input, Node, NodeKind, Page, Provider, ProviderKind, RepeatFilter, Response,
    Site, Tag, Trigger, backend_ok,
};

fn el(tag: Tag, name: &str) -> Element {
    Element::new(tag, name)
}

fn hole(name: &str) -> Element {
    el(Tag::Hole { name: name.into() }, "")
}

/// A site with sign-in, the role `editor`, a hidden collection `posts` and a page `index` that holds a main.
fn site() -> Site {
    let main = el(Tag::Main, "Content");
    let page =
        Page { slug: "index".into(), title: "Home".into(), body: vec![main], code: None, access: Access::Anyone, inputs: Vec::new(), item: None };
    let thanks = Page {
        slug: "thanks".into(),
        title: "Thanks".into(),
        body: vec![el(Tag::Main, "Content")],
        code: None,
        access: Access::Anyone,
        inputs: Vec::new(),
        item: None,
    };
    let backend = Backend {
        collections: vec![Collection { name: "posts".into(), fields: vec![Field::new("title", FieldKind::Text { max: 100 })], shown_to: None }],
        flows: vec![Flow {
            id: "order".into(),
            trigger: Trigger::Form,
            start: Some("done".into()),
            nodes: vec![Node::new("done", NodeKind::Respond { response: Response::Page { page: "thanks".into(), values: Default::default() } })],
            access: Access::Anyone,
        }],
        auth: vec![Provider { id: "n3xu5".into(), kind: ProviderKind::N3xu5, label: "Sign in".into() }],
        roles: vec!["editor".into()],
        ..Default::default()
    };
    Site {
        style_island: None,
        name: "Ledger".into(),
        lang: "en".into(),
        pages: vec![page, thanks],
        breakpoints: vec![],
        tokens: vec![],
        fonts: vec![],
        theme: Default::default(),
        handover: false,
        designer: None,
        handover_note: None,
        host: None,
        backend,
        profile: Default::default(),
        canary_days: webcraft_model::DEFAULT_CANARY_DAYS,
        island_scripts: Default::default(),
        time_zone: None,
        sitemap: true,
        version_address: None,
        mirrors: Vec::new(),
        mirror: None,
    }
}

fn doc() -> Document {
    Document::open_json(&webcraft_model::file::to_json(&site()).expect("saves")).expect("opens")
}

/// Applies a command that must be accepted, and checks it is one undo step.
fn done(doc: &mut Document, command: Command) {
    let before = doc.site().clone();
    doc.apply(command).expect("applied");
    assert_ne!(*doc.site(), before);
    assert!(doc.undo());
    assert_eq!(*doc.site(), before, "one undo step takes it back");
    assert!(doc.redo());
}

fn from_agent(value: serde_json::Value) -> Command {
    serde_json::from_value(value).expect("a command an agent could send")
}

#[test]
fn the_designer_opens_a_collection_to_a_page_and_each_step_is_one_undo() {
    let mut doc = doc();
    done(&mut doc, Command::SetShownTo { collection: "posts".into(), shown_to: Some(Access::Anyone), designer: true });
    done(
        &mut doc,
        Command::Add {
            parent: vec![0],
            index: 0,
            element: el(Tag::Repeat { collection: "posts".into(), filter: None, order: None, limit: Some(10), group: None }, "Rows").with_children(
                vec![el(Tag::P, "").with_children(vec![hole("title")]), el(Tag::A { href: Href::Hole("title".into()) }, "Link").with_text("Open")],
            ),
        },
    );
    // A hole is made with the ordinary tag commands.
    done(&mut doc, Command::SetTag { path: vec![0, 0, 0, 0], tag: Tag::Hole { name: "id".into() } });
    assert_eq!(backend_ok(doc.site()), Ok(()));
    // Hiding the collection again is refused while a page still shows it, and nothing is made.
    let (site, undoable) = (doc.site().clone(), doc.can_undo());
    let err = doc.apply(Command::SetShownTo { collection: "posts".into(), shown_to: None, designer: true }).expect_err("refused");
    assert!(err.to_string().contains("isn't shown to anyone"), "{err}");
    assert_eq!((doc.site().clone(), doc.can_undo()), (site, undoable));
}

#[test]
fn set_shown_to_is_refused_from_an_agent_and_from_a_file_and_changes_nothing() {
    let mut doc = doc();
    let (site, revision, undoable) = (doc.site().clone(), doc.revision(), doc.can_undo());
    // The command as an agent would write it, with and without the flag it can't carry: serde skips `designer`, so it is false.
    for value in [
        json!({"command": "setShownTo", "collection": "posts", "shownTo": {"type": "anyone"}}),
        json!({"command": "setShownTo", "collection": "posts", "shownTo": {"type": "anyone"}, "designer": true}),
    ] {
        let command = from_agent(value);
        assert!(matches!(&command, Command::SetShownTo { designer: false, .. }), "{command:?}");
        let err = doc.apply(command).expect_err("refused");
        assert!(matches!(err, EditError::Protected(_)), "{err:?}");
        assert!(err.to_string().contains("designer"), "{err}");
    }
    assert_eq!((doc.site().clone(), doc.revision(), doc.can_undo()), (site, revision, undoable));
    assert!(doc.site().backend.collection("posts").is_some_and(|c| c.shown_to.is_none()));
    // The flag is not written either: the command round-trips as data without it.
    let written = serde_json::to_value(Command::SetShownTo { collection: "posts".into(), shown_to: None, designer: true }).expect("writes");
    assert!(written.get("designer").is_none(), "{written}");
}

#[test]
fn an_agent_cannot_open_data_by_carrying_shown_to_in_with_a_collection_either() {
    let mut doc = doc();
    let sneaky = Collection { name: "tips".into(), fields: vec![], shown_to: Some(Access::Anyone) };
    let err = doc.apply(Command::AddCollection { collection: sneaky }).expect_err("refused");
    assert!(err.to_string().contains("setShownTo"), "{err}");
    let from_json = from_agent(json!({"command": "addCollection", "collection": {"name": "tips", "fields": [], "shownTo": {"type": "signedIn"}}}));
    assert!(doc.apply(from_json).is_err());
    assert!(doc.site().backend.collection("tips").is_none());
    // Without it, a collection is added hidden, as before.
    doc.apply(Command::AddCollection { collection: Collection { name: "tips".into(), fields: vec![], shown_to: None } }).expect("added");
}

#[test]
fn set_shown_to_is_the_designers_even_when_handed_over_and_is_never_undone_into_the_agents_hands() {
    let mut doc = doc();
    doc.apply(Command::SetHandover { on: true, designer: true }).expect("handed over");
    let err = doc.apply(Command::SetShownTo { collection: "posts".into(), shown_to: Some(Access::Anyone), designer: false }).expect_err("refused");
    assert!(matches!(err, EditError::Protected(_)));
    let err = doc.apply(Command::SetPageItem { index: 0, item: None }).expect_err("refused");
    assert!(err.to_string().contains("designer"), "{err}");
    let err = doc.apply(Command::SetPageInputs { index: 0, inputs: vec![] }).expect_err("refused");
    assert!(err.to_string().contains("designer"), "{err}");
}

#[test]
fn page_inputs_and_item_are_set_by_commands_and_judged() {
    let mut doc = doc();
    done(&mut doc, Command::SetPageInputs { index: 1, inputs: vec![Field::new("order", FieldKind::Text { max: 20 })] });
    done(&mut doc, Command::SetShownTo { collection: "posts".into(), shown_to: Some(Access::Anyone), designer: true });
    done(&mut doc, Command::SetPageItem { index: 0, item: Some("posts".into()) });
    // An item page has no inputs, and an unknown collection is no item.
    let err = doc.apply(Command::SetPageInputs { index: 0, inputs: vec![Field::new("x", FieldKind::Bool)] }).expect_err("refused");
    assert!(err.to_string().contains("no inputs"), "{err}");
    let err = doc.apply(Command::SetPageItem { index: 1, item: Some("ghosts".into()) }).expect_err("refused");
    assert!(err.to_string().contains("\"ghosts\""), "{err}");
    let err = doc.apply(Command::SetPageItem { index: 9, item: None }).expect_err("refused");
    assert!(err.to_string().contains("no page at 9"), "{err}");
    // Removing an input a flow's answer or a hole still uses is refused.
    done(&mut doc, Command::SetPageItem { index: 0, item: None });
}

#[test]
fn a_flows_answer_is_wired_through_the_ordinary_commands() {
    let mut doc = doc();
    // An input a flow's answer doesn't give may be added only while it isn't required: add it, wire it, then require it.
    done(&mut doc, Command::SetPageInputs { index: 1, inputs: vec![Field::new("order", FieldKind::Text { max: 20 })] });
    let literal = |text: &str| Input::Literal(webcraft_model::Literal::Text(text.into()));
    // WireInput on a page answer writes `values`, not `inputs`.
    done(&mut doc, Command::WireInput { flow: "order".into(), node: "done".into(), input: "order".into(), from: Some(literal("B2")) });
    let node = doc.site().backend.flow("order").and_then(|f| f.node("done")).expect("node").clone();
    assert!(node.inputs.is_empty());
    assert!(matches!(&node.kind, NodeKind::Respond { response: Response::Page { values, .. } } if values.contains_key("order")));
    // Now it may be required, and the value can't be taken away again.
    done(&mut doc, Command::SetPageInputs { index: 1, inputs: vec![Field::new("order", FieldKind::Text { max: 20 }).required()] });
    let err = doc.apply(Command::WireInput { flow: "order".into(), node: "done".into(), input: "order".into(), from: None }).expect_err("refused");
    assert!(err.to_string().contains("doesn't give it"), "{err}");
    // The node's own settings carry values too.
    let with_value = NodeKind::Respond { response: Response::Page { page: "thanks".into(), values: [("order".to_owned(), literal("C3"))].into() } };
    done(&mut doc, Command::SetNodeKind { flow: "order".into(), node: "done".into(), kind: with_value });
}

#[test]
fn renaming_a_role_follows_shown_to_and_removing_one_is_refused_while_it_is_used() {
    let mut doc = doc();
    done(&mut doc, Command::SetShownTo { collection: "posts".into(), shown_to: Some(Access::Role { name: "editor".into() }), designer: true });
    let err = doc.apply(Command::RemoveRole { name: "editor".into() }).expect_err("refused");
    assert!(err.to_string().contains("collection \"posts\""), "{err}");
    doc.apply(Command::RenameRole { from: "editor".into(), to: "writer".into() }).expect("renamed");
    assert_eq!(doc.site().backend.collection("posts").and_then(|c| c.shown_to.clone()), Some(Access::Role { name: "writer".into() }));
}

#[test]
fn a_repeat_with_a_filter_is_added_like_any_element() {
    let mut doc = doc();
    done(&mut doc, Command::SetShownTo { collection: "posts".into(), shown_to: Some(Access::Anyone), designer: true });
    done(&mut doc, Command::SetPageInputs { index: 0, inputs: vec![Field::new("wanted", FieldKind::Text { max: 100 })] });
    let repeat = el(
        Tag::Repeat {
            collection: "posts".into(),
            filter: Some(RepeatFilter { field: "title".into(), value: "wanted".into() }),
            order: None,
            limit: Some(5),
            group: None,
        },
        "Rows",
    );
    done(&mut doc, Command::Add { parent: vec![0], index: 0, element: repeat });
    // Taking the input away while the filter uses it is refused.
    let err = doc.apply(Command::SetPageInputs { index: 0, inputs: vec![] }).expect_err("refused");
    assert!(err.to_string().contains("\"wanted\""), "{err}");
}
