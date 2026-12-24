//! Commands as data (WC-11a): every variant writes JSON and reads back as itself, the shape is the one
//! the brief names, and reading is never trusted: bad JSON is an error, never a panic, and a command
//! that reads is still judged by `Document::apply`.

use proptest::prelude::*;
use serde_json::{Value, json};
use webcraft_edit::{Command, Document, EditError};
use webcraft_model::{
    Align, Alt, Breakpoint, Colour, Direction, Element, Grid, Href, Layout, Length, Overrides, Page, Paint, Rect, Scope, Stack, Style, Tag, Theme,
    Token, Track,
};
use webcraft_reflow::{Item, Note, Proposal};

fn rect() -> Rect {
    Rect { x: 1.0, y: 2.5, w: 30.0, h: 40.0 }
}

fn token() -> Token {
    Token {
        id: "ink".into(),
        name: "Ink".into(),
        light: Colour::rgb(0, 0, 0),
        dark: Some(Colour { r: 255, g: 255, b: 255, a: 128 }),
        role: Default::default(),
    }
}

fn proposal() -> Proposal {
    Proposal {
        layout: Layout::Stack(Stack {
            direction: Direction::Row,
            gap: 8.0,
            wrap: true,
            padding: [1.0, 2.0, 3.0, 4.0],
            main: Align::SpaceBetween,
            cross: Align::Center,
        }),
        items: vec![
            Item::Child { index: 0, width: Length::Fill, height: Length::Auto },
            Item::Group {
                name: "Group".into(),
                rect: rect(),
                width: Length::Px(10.0),
                height: Length::Max(20.0),
                proposal: Proposal {
                    layout: Layout::Flow,
                    items: vec![Item::Child { index: 1, width: Length::Auto, height: Length::Auto }],
                    notes: vec![],
                },
            },
        ],
        notes: vec![
            Note::UnevenGaps(vec![1.0, 2.0]),
            Note::MixedAlignment,
            Note::Reordered,
            Note::FixedColumns,
            Note::RowGapDiffers { column: 4.0, row: 8.0 },
        ],
    }
}

/// One of every variant, with data in every field.
fn every_command() -> Vec<Command> {
    let element = Element::new(Tag::Img { src: "a.png".into(), alt: Alt::Text("A".into()) }, "Pic");
    let mut with_overrides = Element::new(Tag::Th { scope: Scope::Col }, "Cell").with_text("x");
    with_overrides.at.insert(
        "wide".into(),
        Overrides {
            layout: Some(Layout::Grid(Grid { columns: vec![Track::Fr(1.0), Track::Px(2.0), Track::Auto], gap: 1.0, padding: [0.0; 4] })),
            width: Some(Length::Fill),
        },
    );
    vec![
        Command::Add { parent: vec![0], index: 1, element },
        Command::Add { parent: vec![], index: 0, element: with_overrides },
        Command::Delete { path: vec![0, 1] },
        Command::Duplicate { path: vec![2] },
        Command::Move { path: vec![0], parent: vec![1], index: 0 },
        Command::SetTag { path: vec![0], tag: Tag::A { href: Href::Url("https://example.org".into()) } },
        Command::SetTag { path: vec![0], tag: Tag::Heading(2) },
        Command::SetName { path: vec![0], name: "Hero".into(), group: Some(7) },
        Command::SetText { path: vec![0], text: Some("Hi".into()), group: None },
        Command::SetText { path: vec![0], text: None, group: Some(u64::MAX) },
        Command::SetLayout { path: vec![0], layout: Layout::Flow },
        Command::SetWidth { path: vec![0], length: Length::Max(640.0) },
        Command::SetHeight { path: vec![0], length: Length::Px(10.5) },
        Command::SetStyle {
            path: vec![0],
            style: Style {
                background: Some(Paint::Token("ink".into())),
                color: Some(Paint::Colour(Colour::WHITE)),
                font_size: Some(16.0),
                ..Default::default()
            },
        },
        Command::SetOverride { path: vec![0], breakpoint: "wide".into(), overrides: Some(Overrides { layout: None, width: Some(Length::Auto) }) },
        Command::SetOverride { path: vec![0], breakpoint: "wide".into(), overrides: None },
        Command::AddPage {
            index: 1,
            page: Page {
                slug: "about".into(),
                title: "About".into(),
                body: vec![Element::new(Tag::Main, "")],
                code: None,
                access: Default::default(),
                inputs: Vec::new(),
                item: None,
                feed: None,
            },
        },
        Command::EditPage { index: 0, slug: "home".into(), title: "Home".into() },
        Command::RemovePage { index: 1 },
        Command::MovePage { from: 0, to: 1 },
        Command::AddBreakpoint { breakpoint: Breakpoint { id: "wide".into(), min_width: 768.0 } },
        Command::EditBreakpoint { id: "wide".into(), min_width: 800.0 },
        Command::RemoveBreakpoint { id: "wide".into() },
        Command::AddToken { token: token() },
        Command::EditToken { id: "ink".into(), token: token() },
        Command::RemoveToken { id: "ink".into() },
        Command::SetTheme {
            theme: Theme { font: None, line_height: None, remember: None, page: Paint::Colour(Colour::WHITE), text: Paint::Token("ink".into()) },
        },
        Command::EditSite { name: "Site".into(), lang: "en-GB".into() },
        Command::Unlayout { path: vec![0], rects: vec![rect(), rect()] },
        Command::SetDrawn { path: vec![0, 1], rect: rect(), group: Some(3) },
        Command::Draw { parent: vec![0], rect: rect() },
        Command::ApplyProposal { path: vec![0], proposal: proposal() },
    ]
}

#[test]
fn every_command_writes_json_and_reads_back_as_itself() {
    let all = every_command();
    // One of each variant: the 28 names, none twice or missing.
    let mut names: Vec<String> = all.iter().map(|c| serde_json::to_value(c).expect("json")["command"].as_str().expect("a name").to_owned()).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), 28, "{names:?}");
    for command in all {
        let text = serde_json::to_string(&command).expect("serialises");
        let back: Command = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{text}: {e}"));
        assert_eq!(back, command, "{text}");
    }
}

#[test]
fn a_command_is_tagged_by_command_in_camel_case() {
    let c = Command::SetText { path: vec![0, 1], text: Some("Hi".into()), group: None };
    assert_eq!(serde_json::to_value(&c).expect("json"), json!({"command": "setText", "path": [0, 1], "text": "Hi", "group": null}));
    let c = Command::EditBreakpoint { id: "wide".into(), min_width: 800.0 };
    assert_eq!(serde_json::to_value(&c).expect("json"), json!({"command": "editBreakpoint", "id": "wide", "minWidth": 800.0}));
    let c = Command::SetWidth { path: vec![0], length: Length::Max(640.0) };
    assert_eq!(serde_json::to_value(&c).expect("json"), json!({"command": "setWidth", "path": [0], "length": {"type": "max", "value": 640.0}}));
}

#[test]
fn optional_fields_may_be_left_out() {
    let read: Command = serde_json::from_value(json!({"command": "setText", "path": [0]})).expect("reads");
    assert_eq!(read, Command::SetText { path: vec![0], text: None, group: None });
}

#[test]
fn a_proposal_is_sent_as_data() {
    let p = proposal();
    let text = serde_json::to_string(&p).expect("json");
    assert_eq!(serde_json::from_str::<Proposal>(&text).expect("reads"), p);
    let value: Value = serde_json::from_str(&text).expect("json");
    assert_eq!(value["items"][0], json!({"type": "child", "value": {"index": 0, "width": {"type": "fill"}, "height": {"type": "auto"}}}));
    assert_eq!(value["notes"][1], json!({"type": "mixedAlignment"}));
}

#[test]
fn hostile_json_is_an_error_and_never_a_panic() {
    let deep = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
    let deep_element = format!(r#"{{"command":"add","parent":[],"index":0,"element":{}}}"#, "{\"children\":[".repeat(5000));
    let texts = [
        String::new(),
        "null".into(),
        "[]".into(),
        r#"{"command":"explode"}"#.into(),
        r#"{"command":"delete"}"#.into(),
        r#"{"command":"delete","path":[-1]}"#.into(),
        r#"{"command":"delete","path":[1.5]}"#.into(),
        r#"{"command":"delete","path":[18446744073709551616]}"#.into(),
        r#"{"command":"setTag","path":[0],"tag":{"type":"img","value":{"src":"a"}}}"#.into(),
        r#"{"command":"setStyle","path":[0],"style":{"background":"not a colour"}}"#.into(),
        r#"{"command":"editBreakpoint","id":"a","minWidth":1e999}"#.into(),
        r#"{"command":["delete"]}"#.into(),
        deep,
        deep_element,
    ];
    for text in texts {
        assert!(serde_json::from_str::<Command>(&text).is_err(), "read as a command: {}", text.chars().take(80).collect::<String>());
    }
}

#[test]
fn a_command_that_reads_is_still_judged_by_the_document() {
    // None of these is stopped by the reader; every one is refused by `apply`, and nothing changes.
    let hostile = [
        json!({"command": "delete", "path": [99]}),
        json!({"command": "delete", "path": []}),
        json!({"command": "add", "parent": [], "index": 18446744073709551615u64, "element": {"tag": {"type": "p"}, "name": "x", "text": null, "layout": {"type": "flow"}, "width": {"type": "auto"}, "height": {"type": "auto"}, "style": {}, "at": {}, "children": []}}),
        json!({"command": "move", "path": [0], "parent": [0, 0], "index": 0}),
        json!({"command": "editBreakpoint", "id": "wide", "minWidth": -5}),
        json!({"command": "addPage", "index": 0, "page": {"slug": "Bad Name", "title": "x", "body": []}}),
        json!({"command": "setStyle", "path": [0], "style": {"background": {"token": "nobody"}}}),
        json!({"command": "setLayout", "path": [0], "layout": {"type": "free"}}),
        json!({"command": "draw", "parent": [0], "rect": {"x": 0, "y": 0, "w": -1, "h": 1}}),
        json!({"command": "applyProposal", "path": [0], "proposal": {"layout": {"type": "flow"}, "items": [{"type": "child", "value": {"index": 4000000000u64, "width": {"type": "auto"}, "height": {"type": "auto"}}}], "notes": []}}),
        json!({"command": "setTag", "path": [0], "tag": {"type": "li"}}),
    ];
    let mut doc = Document::open_json(
        r#"{"format":"webcraft","version":1,"site":{"name":"S","lang":"en","pages":[{"slug":"index","title":"Home","body":[{"tag":{"type":"main"},"name":"M","text":null,"layout":{"type":"flow"},"width":{"type":"auto"},"height":{"type":"auto"},"style":{},"at":{},"children":[]}]}],"breakpoints":[{"id":"wide","minWidth":768}]}}"#,
    )
    .expect("opens");
    let before = doc.site().clone();
    for value in hostile {
        let command: Command = serde_json::from_value(value.clone()).unwrap_or_else(|e| panic!("{value}: {e}"));
        let refused: Result<(), EditError> = doc.apply(command);
        assert!(refused.is_err(), "the document accepted {value}");
        assert_eq!(doc.site(), &before, "{value} changed the site");
    }
    assert!(!doc.is_dirty() && !doc.can_undo());
}

fn any_json() -> impl Strategy<Value = Value> {
    let leaf = prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::from),
        any::<i64>().prop_map(Value::from),
        any::<f64>().prop_map(|f| json!(f)),
        ".{0,8}".prop_map(Value::from)
    ];
    leaf.prop_recursive(4, 64, 6, |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..5).prop_map(Value::Array),
            prop::collection::btree_map("[a-zA-Z]{1,8}", inner, 0..5).prop_map(|m| Value::Object(m.into_iter().collect())),
        ]
    })
}

proptest! {
    /// Whatever JSON arrives, reading it as a command or a proposal answers and does not panic.
    #[test]
    fn reading_any_json_never_panics(v in any_json(), name in "[a-zA-Z]{0,12}") {
        let _ = serde_json::from_value::<Command>(v.clone());
        let _ = serde_json::from_value::<Proposal>(v.clone());
        // With a real command name the fields are wrong in every way a generator finds.
        if let Value::Object(mut o) = v {
            for tag in ["add", "setTag", "setStyle", "setOverride", "unlayout", "applyProposal", "editToken", "addPage"] {
                o.insert("command".into(), Value::from(tag));
                let _ = serde_json::from_value::<Command>(Value::Object(o.clone()));
            }
            o.insert("command".into(), Value::from(name));
            let _ = serde_json::from_value::<Command>(Value::Object(o));
        }
    }
}
