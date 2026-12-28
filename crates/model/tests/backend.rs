//! WC-13b1: the backend as data (`docs/design.md` §18). Each rule of `backend_ok` is shown refused, with its sentence, and the
//! allowed shape beside it; a file is refused for the same reasons, and a site without a backend is written as it always was.
//! `docs/examples/wc13b1/contact.webcraft` is the example site (a contact form flow: Validate, Store, Notify, Respond); to
//! rewrite it after a deliberate change, run `WEBCRAFT_BLESS=1 cargo test -p webcraft-model --test backend` and read the diff.

use std::path::PathBuf;

use webcraft_model::file::{FileError, from_json, to_json};
use webcraft_model::{
    Backend, Collection, Compare, Element, Every, Field, FieldKind, Flow, FormFlowFault, Input, InputKind, Letters, Literal, Looks, Method, Node,
    NodeKind, Page, Port, Response, Site, Tag, Trigger, ValueSource, assignable, backend_ok, form_fields, form_flow_fault, form_flows_ok, literal_ok,
    output_kind, trigger_fields,
};

fn text(max: u32) -> FieldKind {
    FieldKind::Text { max }
}

fn long() -> FieldKind {
    FieldKind::LongText { max: 5000 }
}

fn number() -> FieldKind {
    FieldKind::Number { min: None, max: None, whole: false }
}

fn collection(name: &str, fields: Vec<Field>) -> Collection {
    Collection { name: name.into(), fields, shown_to: None }
}

fn site_with(backend: Backend, body: Vec<Element>) -> Site {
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
        backend,
        host: None,
        name: "Contact".into(),
        lang: "en".into(),
        pages: vec![
            Page {
                slug: "index".into(),
                title: "Contact".into(),
                body,
                code: None,
                access: Default::default(),
                inputs: Vec::new(),
                item: None,
                feed: None,
            },
            Page {
                slug: "thanks".into(),
                title: "Thanks".into(),
                body: Vec::new(),
                code: None,
                access: Default::default(),
                inputs: Vec::new(),
                item: None,
                feed: None,
            },
        ],
        breakpoints: vec![],
        tokens: vec![],
        theme: webcraft_model::Theme::default(),
    }
}

fn site(backend: Backend) -> Site {
    site_with(backend, Vec::new())
}

fn with_flow(flow: Flow) -> Site {
    site(Backend {
        collections: vec![collection("notes", vec![Field::new("body", text(100)).required(), Field::new("size", number())])],
        flows: vec![flow],
        ..Default::default()
    })
}

fn request(id: &str, nodes: Vec<Node>) -> Flow {
    Flow {
        id: id.into(),
        trigger: Trigger::Request {
            method: Method::Post,
            path: format!("/api/{id}"),
            fields: vec![Field::new("body", text(100)).required(), Field::new("size", number())],
        },
        start: nodes.first().map(|n| n.id.clone()),
        nodes,
        access: Default::default(),
    }
}

fn value(id: &str, kind: FieldKind, v: Literal) -> Node {
    Node::new(id, NodeKind::Value { source: ValueSource::Literal { kind, value: v } })
}

fn refused(site: &Site) -> String {
    backend_ok(site).expect_err("refused").to_string()
}

// ---- the contact form flow -------------------------------------------------------------------------------------------

fn control(tag: Tag, label: &str) -> Element {
    Element::new(Tag::Label { control: None }, label).with_text(label).with_children(vec![Element::new(tag, "Field")])
}

fn input(kind: InputKind, name: &str, required: bool) -> Tag {
    Tag::Input { kind, name: name.into(), id: None, required, placeholder: None, value: None, min: None, max: None, from: None }
}

fn contact_form() -> Element {
    Element::new(Tag::Form { action: "/contact".into(), flow: Some("contact".into()) }, "Contact form").with_children(vec![
        control(input(InputKind::Text, "name", true), "Your name"),
        control(input(InputKind::Email, "email", true), "Your email"),
        control(Tag::Textarea { name: "message".into(), id: None, required: true, placeholder: None, value: None, from: None }, "Message"),
        Element::new(Tag::Submit, "Send").with_text("Send"),
    ])
}

/// The example: Validate, then Store, then Notify, then Respond.
fn contact() -> Site {
    let trigger = |field: &str| Input::wire("trigger", field);
    let checked = |field: &str| Input::wire("validate", field);
    let validate = Node::new(
        "validate",
        NodeKind::Validate {
            fields: vec![
                Field::new("name", text(100)).required(),
                Field::new("email", FieldKind::Email).required(),
                Field::new("message", long()).required(),
            ],
        },
    )
    .with_input("name", trigger("name"))
    .with_input("email", trigger("email"))
    .with_input("message", trigger("message"))
    .then(Port::Next, "store");
    let store = Node::new("store", NodeKind::Store { collection: "messages".into() })
        .with_input("name", checked("name"))
        .with_input("email", checked("email"))
        .with_input("message", checked("message"))
        .then(Port::Next, "notify");
    let notify = Node::new("notify", NodeKind::Notify { subject: "New message from the contact form".into() })
        .with_input("message", checked("message"))
        .then(Port::Next, "respond");
    let respond = Node::new("respond", NodeKind::Respond { response: Response::Page { page: "thanks".into(), values: Default::default() } });
    let backend = Backend {
        collections: vec![collection(
            "messages",
            vec![
                Field::new("name", text(100)).required(),
                Field::new("email", FieldKind::Email).required(),
                Field::new("message", long()).required(),
                Field::new("topic", FieldKind::Choice { options: vec!["general".into(), "press".into()] }),
            ],
        )],
        flows: vec![Flow {
            id: "contact".into(),
            trigger: Trigger::Form,
            start: Some("validate".into()),
            nodes: vec![validate, store, notify, respond],
            access: Default::default(),
        }],
        ..Default::default()
    };
    site_with(backend, vec![Element::new(Tag::Main, "Content").with_children(vec![contact_form()])])
}

#[test]
fn the_example_site_is_valid_and_is_its_file() {
    let site = contact();
    backend_ok(&site).expect("the example is valid");
    let text = to_json(&site).expect("saves");
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/wc13b1/contact.webcraft");
    if std::env::var_os("WEBCRAFT_BLESS").is_some() {
        std::fs::write(&path, &text).expect("writes");
    }
    let file = std::fs::read_to_string(&path).expect("the example file; bless with WEBCRAFT_BLESS=1");
    assert_eq!(file, text, "the example differs from what the test builds; bless it and read the diff");
    assert_eq!(from_json(&file).expect("opens"), site);
}

#[test]
fn the_flows_trigger_fields_are_the_forms_controls() {
    let site = contact();
    let fields = trigger_fields(&site, &site.backend.flows[0]).expect("fields");
    let names: Vec<&str> = fields.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["name", "email", "message", "time.now", "time.today"], "and when it runs, last");
    assert_eq!(fields[1].kind, FieldKind::Email);
    assert_eq!(fields[2].kind, FieldKind::LongText { max: 10_000 });
    assert!(fields.iter().all(|f| f.required));
    assert_eq!(output_kind(&site, &site.backend.flows[0], "store", "id"), Some(FieldKind::Ref { collection: "messages".into() }));
}

#[test]
fn a_form_makes_a_field_of_each_kind_of_control() {
    let radio = |v: &str| {
        let mut t = input(InputKind::Radio, "plan", false);
        if let Tag::Input { value, .. } = &mut t {
            *value = Some(v.into());
        }
        Element::new(t, "")
    };
    let mut number = input(InputKind::Number, "age", false);
    if let Tag::Input { min, max, .. } = &mut number {
        *min = Some("1".into());
        *max = Some("9".into());
    }
    let boxed = |v: &str| {
        let mut t = input(InputKind::Checkbox, "tags", false);
        if let Tag::Input { value, .. } = &mut t {
            *value = Some(v.into());
        }
        Element::new(t, "")
    };
    let form = Element::new(Tag::Form { action: "/x".into(), flow: None }, "F").with_children(vec![
        radio("a"),
        radio("b"),
        Element::new(number, ""),
        Element::new(input(InputKind::Checkbox, "agree", false), ""),
        boxed("x"),
        boxed("y"),
        Element::new(input(InputKind::Date, "day", false), ""),
        Element::new(input(InputKind::Tel, "phone", false), ""),
    ]);
    let got: Vec<(String, FieldKind)> = form_fields(&form).expect("fields").into_iter().map(|f| (f.name, f.kind)).collect();
    let want = vec![
        ("plan".to_owned(), FieldKind::Choice { options: vec!["a".into(), "b".into()] }),
        ("age".to_owned(), FieldKind::Number { min: Some(1.0), max: Some(9.0), whole: false }),
        ("agree".to_owned(), FieldKind::Bool),
        ("tags".to_owned(), FieldKind::List { of: Box::new(FieldKind::Choice { options: vec!["x".into(), "y".into()] }) }),
        ("day".to_owned(), FieldKind::Date),
        ("phone".to_owned(), text(40)),
    ];
    assert_eq!(got, want);
}

// ---- limits and names --------------------------------------------------------------------------------------------------

#[test]
fn a_site_without_a_backend_is_written_as_it_always_was() {
    let site = site(Backend::default());
    let text = to_json(&site).expect("saves");
    assert!(!text.contains("backend"), "no backend key");
    assert_eq!(from_json(&text).expect("opens"), site);
    assert_eq!(backend_ok(&site), Ok(()));
}

#[test]
fn the_limits_are_refused() {
    let many = |n: usize| (0..n).map(|i| collection(&format!("c{i}"), vec![])).collect::<Vec<_>>();
    assert_eq!(backend_ok(&site(Backend { collections: many(64), flows: vec![], ..Default::default() })), Ok(()));
    assert!(refused(&site(Backend { collections: many(65), flows: vec![], ..Default::default() })).contains("at most 64 collections"));
    let fields = |n: usize| (0..n).map(|i| Field::new(format!("f{i}"), FieldKind::Bool)).collect::<Vec<_>>();
    assert_eq!(backend_ok(&site(Backend { collections: vec![collection("c", fields(128))], flows: vec![], ..Default::default() })), Ok(()));
    assert!(
        refused(&site(Backend { collections: vec![collection("c", fields(129))], flows: vec![], ..Default::default() }))
            .contains("at most 128 fields")
    );
    let flows = |n: usize| (0..n).map(|i| request(&format!("f{i}"), vec![])).collect::<Vec<_>>();
    assert_eq!(backend_ok(&site(Backend { collections: vec![], flows: flows(256), ..Default::default() })), Ok(()));
    assert!(refused(&site(Backend { collections: vec![], flows: flows(257), ..Default::default() })).contains("at most 256 flows"));
    let nodes = |n: usize| (0..n).map(|i| value(&format!("n{i}"), FieldKind::Bool, Literal::Bool(true))).collect::<Vec<_>>();
    assert_eq!(backend_ok(&with_flow(request("f", nodes(512)))), Ok(()));
    assert!(refused(&with_flow(request("f", nodes(513)))).contains("at most 512 nodes"));
}

#[test]
fn names_follow_the_rule() {
    for bad in ["Notes", "1notes", "no-tes", "", "no tes", &"a".repeat(33)] {
        let why = refused(&site(Backend { collections: vec![collection(bad, vec![])], flows: vec![], ..Default::default() }));
        assert!(why.contains("must start with a-z"), "{bad:?}: {why}");
    }
    assert_eq!(backend_ok(&site(Backend { collections: vec![collection(&"a".repeat(32), vec![])], flows: vec![], ..Default::default() })), Ok(()));
    let why =
        refused(&site(Backend { collections: vec![collection("c", vec![Field::new("Bad", FieldKind::Bool)])], flows: vec![], ..Default::default() }));
    assert!(why.contains("field name"), "{why}");
    let why = refused(&with_flow(request("Bad Flow", vec![])));
    assert!(why.contains("flow id"), "{why}");
    let why = refused(&with_flow(request("f", vec![value("Bad", FieldKind::Bool, Literal::Bool(true))])));
    assert!(why.contains("node id"), "{why}");
}

#[test]
fn names_are_unique_and_the_reserved_ones_are_refused() {
    let dup = site(Backend { collections: vec![collection("a", vec![]), collection("a", vec![])], flows: vec![], ..Default::default() });
    assert!(refused(&dup).contains("two collections are called"));
    let id = site(Backend { collections: vec![collection("a", vec![Field::new("id", FieldKind::Bool)])], flows: vec![], ..Default::default() });
    assert!(refused(&id).contains("can't be called id"));
    let twice = site(Backend {
        collections: vec![collection("a", vec![Field::new("x", FieldKind::Bool), Field::new("x", FieldKind::Bool)])],
        flows: vec![],
        ..Default::default()
    });
    assert!(refused(&twice).contains("is there twice"));
    let flows = site(Backend { collections: vec![], flows: vec![request("f", vec![]), request("f", vec![])], ..Default::default() });
    assert!(refused(&flows).contains("two flows are called"));
    let nodes = with_flow(request("f", vec![value("n", FieldKind::Bool, Literal::Bool(true)), value("n", FieldKind::Bool, Literal::Bool(true))]));
    assert!(refused(&nodes).contains("two nodes are called"));
    let trigger = with_flow(request("f", vec![value("trigger", FieldKind::Bool, Literal::Bool(true))]));
    assert!(refused(&trigger).contains("can't be called trigger"));
    let routes = site(Backend {
        collections: vec![],
        flows: vec![request("a", vec![]), {
            let mut f = request("b", vec![]);
            f.trigger = request("a", vec![]).trigger;
            f
        }],
        ..Default::default()
    });
    assert!(refused(&routes).contains("already triggered by post /api/a"));
    let messages = |id: &str| Flow {
        id: id.into(),
        trigger: Trigger::Message { name: "m".into(), fields: vec![] },
        start: None,
        nodes: vec![],
        access: Default::default(),
    };
    assert!(
        refused(&site(Backend { collections: vec![], flows: vec![messages("a"), messages("b")], ..Default::default() })).contains("take the message")
    );
}

#[test]
fn request_paths_are_paths_on_the_server() {
    for bad in ["", "api", "//evil.example", "/a?b", "https://x.example/"] {
        let mut flow = request("f", vec![]);
        flow.trigger = Trigger::Request { method: Method::Get, path: bad.into(), fields: vec![] };
        assert!(backend_ok(&with_flow(flow)).is_err(), "{bad:?}");
    }
}

// ---- field kinds -------------------------------------------------------------------------------------------------------

#[test]
fn field_kinds_are_judged() {
    let bad = |kind: FieldKind| {
        refused(&site(Backend { collections: vec![collection("c", vec![Field::new("x", kind)])], flows: vec![], ..Default::default() }))
    };
    assert!(bad(text(0)).contains("1 to 1000"));
    assert!(bad(text(1001)).contains("1 to 1000"));
    assert!(bad(FieldKind::LongText { max: 100_001 }).contains("1 to 100000"));
    assert!(bad(FieldKind::Choice { options: vec![] }).contains("1 to 64 options"));
    assert!(bad(FieldKind::Choice { options: (0..65).map(|i| i.to_string()).collect() }).contains("1 to 64 options"));
    assert!(bad(FieldKind::Choice { options: vec!["a".into(), "a".into()] }).contains("there twice"));
    assert!(bad(FieldKind::Choice { options: vec!["a\nb".into()] }).contains("one line"));
    assert!(bad(FieldKind::Number { min: Some(2.0), max: Some(1.0), whole: false }).contains("over its largest"));
    assert!(bad(FieldKind::Number { min: Some(f64::NAN), max: None, whole: false }).contains("are numbers"));
    assert!(bad(FieldKind::Ref { collection: "ghost".into() }).contains("no collection \"ghost\""));
    assert!(bad(FieldKind::List { of: Box::new(FieldKind::List { of: Box::new(FieldKind::Bool) }) }).contains("not of lists"));
    let fine = |kind: FieldKind| {
        backend_ok(&site(Backend { collections: vec![collection("c", vec![Field::new("x", kind)])], flows: vec![], ..Default::default() }))
    };
    assert_eq!(fine(text(1000)), Ok(()));
    assert_eq!(fine(FieldKind::List { of: Box::new(FieldKind::Ref { collection: "c".into() }) }), Ok(()));
}

// ---- next ---------------------------------------------------------------------------------------------------------------

#[test]
fn a_collections_field_may_be_unique_when_it_is_one_short_value() {
    let site =
        |kind: FieldKind| site(Backend { collections: vec![collection("things", vec![Field::new("code", kind).unique()])], ..Backend::default() });
    let fits = [
        text(20),
        FieldKind::Email,
        FieldKind::Url,
        number(),
        FieldKind::Date,
        FieldKind::DateTime,
        FieldKind::Choice { options: vec!["a".into()] },
        FieldKind::Ref { collection: "things".into() },
        FieldKind::Person,
    ];
    for kind in fits {
        let site = site(kind);
        backend_ok(&site).unwrap_or_else(|why| panic!("{why}"));
        assert_eq!(webcraft_model::file::file_version(&site), 3, "an older build would drop it");
    }
    for kind in [long(), FieldKind::Bool, FieldKind::Sealed, FieldKind::Picture { side: None }, FieldKind::List { of: Box::new(text(20)) }] {
        assert!(refused(&site(kind)).contains("can't be unique"));
    }
}

fn chain(links: &[(&str, Port, &str)]) -> Site {
    let mut nodes: Vec<Node> = Vec::new();
    for (from, port, to) in links {
        for id in [from, to] {
            if !nodes.iter().any(|n| n.id == *id) {
                let kind = match *id {
                    "each" | "loop" => NodeKind::ForEach,
                    _ => NodeKind::Notify { subject: "s".into() },
                };
                nodes.push(Node::new(*id, kind));
            }
        }
        if let Some(n) = nodes.iter_mut().find(|n| n.id == *from) {
            n.next.insert(*port, (*to).to_owned());
        }
    }
    with_flow(request("f", nodes))
}

#[test]
fn next_must_name_a_node_of_the_flow_and_an_exit_the_kind_has() {
    assert_eq!(backend_ok(&chain(&[("a", Port::Next, "b")])), Ok(()));
    let mut s = chain(&[("a", Port::Next, "b")]);
    s.backend.flows[0].nodes[0].next.insert(Port::Next, "ghost".into());
    assert!(refused(&s).contains("isn't one of the flow's nodes"));
    let mut s = chain(&[("a", Port::Next, "b")]);
    s.backend.flows[0].nodes[0].next.insert(Port::Then, "b".into());
    assert!(refused(&s).contains("has no then exit"));
    let mut s = chain(&[("a", Port::Next, "b")]);
    s.backend.flows[0].start = Some("ghost".into());
    assert!(refused(&s).contains("starts at"));
    let mut s = site(Backend::default());
    s.backend.flows = vec![request(
        "f",
        vec![
            Node::new("r", NodeKind::Respond { response: Response::Page { page: "thanks".into(), values: Default::default() } })
                .then(Port::Next, "r"),
        ],
    )];
    assert!(refused(&s).contains("has no next exit"), "a respond ends the flow");
}

#[test]
fn next_is_acyclic_except_through_foreach() {
    assert!(refused(&chain(&[("a", Port::Next, "b"), ("b", Port::Next, "a")])).contains("run in a circle"));
    assert!(refused(&chain(&[("a", Port::Next, "a")])).contains("run in a circle"));
    assert!(refused(&chain(&[("each", Port::Done, "a"), ("a", Port::Next, "each")])).contains("run in a circle"), "a loop by done is a circle");
    // The body of a forEach may come back to it: that is how it loops.
    assert_eq!(backend_ok(&chain(&[("each", Port::Each, "a"), ("a", Port::Next, "each")])), Ok(()));
    assert_eq!(backend_ok(&chain(&[("each", Port::Each, "a"), ("a", Port::Next, "b"), ("each", Port::Done, "b")])), Ok(()));
}

// ---- wires ---------------------------------------------------------------------------------------------------------------

fn store(from: Input) -> Node {
    Node::new("s", NodeKind::Store { collection: "notes".into() }).with_input("body", from)
}

#[test]
fn a_wires_kinds_must_match() {
    let flow = |nodes| with_flow(request("f", nodes));
    // trigger.body is a text; the store's body is a text of 100.
    assert_eq!(backend_ok(&flow(vec![store(Input::wire("trigger", "body"))])), Ok(()));
    // trigger.size is a number; the store's body is a text.
    let why = refused(&flow(vec![store(Input::wire("trigger", "size"))]));
    assert!(why.contains("takes text of up to 100 characters, and trigger.size is a number"), "{why}");
    // A text that is longer than the input takes.
    let long = value("v", text(500), Literal::Text("x".into()));
    let why = refused(&flow(vec![long, store(Input::wire("v", "value"))]));
    assert!(why.contains("takes text of up to 100 characters, and v.value is text of up to 500 characters"), "{why}");
    let why = refused(&flow(vec![store(Input::wire("ghost", "body"))]));
    assert!(why.contains("isn't one of the flow's nodes"), "{why}");
    let why = refused(&flow(vec![store(Input::wire("trigger", "ghost"))]));
    assert!(why.contains("which it doesn't have"), "{why}");
    let why =
        refused(&flow(vec![Node::new("s", NodeKind::Store { collection: "notes".into() }).with_input("ghost", Input::Literal(Literal::Bool(true)))]));
    assert!(why.contains("has no input \"ghost\""), "{why}");
}

#[test]
fn a_literal_must_be_a_value_of_the_kind() {
    let flow = |lit| with_flow(request("f", vec![store(Input::Literal(lit))]));
    assert_eq!(backend_ok(&flow(Literal::Text("hello".into()))), Ok(()));
    assert!(refused(&flow(Literal::Number(1.0))).contains("isn't the kind of value"));
    assert!(refused(&flow(Literal::Text("x".repeat(101)))).contains("at most 100"));
    assert!(refused(&flow(Literal::Text("a\nb".into()))).contains("on one line"));
    // Each kind, by its own rule.
    let kinds = |kind: &FieldKind, ok: &[Literal], bad: &[Literal]| {
        for l in ok {
            assert_eq!(literal_ok(kind, l), Ok(()), "{kind:?} takes {l:?}");
        }
        for l in bad {
            assert!(literal_ok(kind, l).is_err(), "{kind:?} refuses {l:?}");
        }
    };
    let t = |s: &str| Literal::Text(s.into());
    kinds(&FieldKind::Email, &[t("a@b.example")], &[t("a b@c.d"), t("nope"), t("@b.c"), t("a@b")]);
    kinds(&FieldKind::Url, &[t("https://a.example/x")], &[t("javascript:alert(1)"), t("https://"), t("ftp://a.b")]);
    kinds(
        &FieldKind::Number { min: Some(1.0), max: Some(3.0), whole: true },
        &[Literal::Number(2.0)],
        &[Literal::Number(0.0), Literal::Number(4.0), Literal::Number(1.5), Literal::Number(f64::NAN)],
    );
    kinds(&FieldKind::Bool, &[Literal::Bool(false)], &[t("true")]);
    kinds(&FieldKind::Date, &[t("2026-12-03")], &[t("2026-02-30"), t("12/03/2026"), t("2026-1-3")]);
    kinds(&FieldKind::DateTime, &[t("2026-12-03T10:00:00Z")], &[t("2026-12-03"), t("yesterday")]);
    kinds(&FieldKind::Choice { options: vec!["a".into()] }, &[t("a")], &[t("b")]);
    kinds(&FieldKind::Ref { collection: "c".into() }, &[], &[t("id")]);
}

#[test]
fn what_fits_where() {
    let (n, w) = (number(), FieldKind::Number { min: Some(0.0), max: Some(10.0), whole: true });
    assert!(assignable(&w, &n) && !assignable(&n, &w), "a bounded whole number fits a number, not the other way");
    assert!(assignable(&text(10), &text(10)) && assignable(&text(10), &long()) && !assignable(&text(200), &text(100)));
    assert!(!assignable(&long(), &text(10_000)), "a long text never fits a line");
    assert!(assignable(&FieldKind::Email, &text(254)) && !assignable(&FieldKind::Email, &text(100)));
    assert!(!assignable(&text(10), &FieldKind::Email), "a text isn't an email");
    assert!(assignable(&FieldKind::Choice { options: vec!["a".into()] }, &FieldKind::Choice { options: vec!["a".into(), "b".into()] }));
    assert!(!assignable(&FieldKind::Choice { options: vec!["c".into()] }, &FieldKind::Choice { options: vec!["a".into()] }));
    let r = |c: &str| FieldKind::Ref { collection: c.into() };
    assert!(assignable(&r("a"), &r("a")) && !assignable(&r("a"), &r("b")) && !assignable(&r("a"), &text(100)));
    let list = |k: FieldKind| FieldKind::List { of: Box::new(k) };
    assert!(assignable(&list(text(5)), &list(text(9))) && !assignable(&list(text(9)), &list(text(5))) && !assignable(&text(5), &list(text(5))));
    assert!(assignable(&FieldKind::Date, &FieldKind::Date) && !assignable(&FieldKind::Date, &FieldKind::DateTime));
}

#[test]
fn data_wires_do_not_run_in_circles() {
    let a = Node::new("a", NodeKind::Validate { fields: vec![Field::new("x", FieldKind::Bool)] }).with_input("x", Input::wire("b", "x"));
    let b = Node::new("b", NodeKind::Validate { fields: vec![Field::new("x", FieldKind::Bool)] }).with_input("x", Input::wire("a", "x"));
    assert!(refused(&with_flow(request("f", vec![a, b]))).contains("depends on itself"));
    let a = Node::new("a", NodeKind::Validate { fields: vec![Field::new("x", FieldKind::Bool)] }).with_input("x", Input::wire("a", "x"));
    assert!(refused(&with_flow(request("f", vec![a]))).contains("depends on itself"));
}

#[test]
fn an_if_compares_two_values_of_one_kind() {
    let lit = |id: &str, kind: FieldKind, v: Literal| value(id, kind, v);
    let cmp = |op, l: Input, r: Input| Node::new("c", NodeKind::If { op }).with_input("left", l).with_input("right", r);
    let ok = with_flow(request("f", vec![cmp(Compare::Gt, Input::wire("trigger", "size"), Input::Literal(Literal::Number(3.0)))]));
    assert_eq!(backend_ok(&ok), Ok(()));
    let mixed = with_flow(request("f", vec![cmp(Compare::Eq, Input::wire("trigger", "size"), Input::Literal(Literal::Text("3".into())))]));
    assert!(refused(&mixed).contains("two sides aren't"));
    let strings = with_flow(request("f", vec![cmp(Compare::Lt, Input::wire("trigger", "body"), Input::Literal(Literal::Text("m".into())))]));
    assert!(refused(&strings).contains("compared by size"));
    let equal = with_flow(request("f", vec![cmp(Compare::Eq, Input::wire("trigger", "body"), Input::Literal(Literal::Text("m".into())))]));
    assert_eq!(backend_ok(&equal), Ok(()));
    let _ = lit;
    let nexts = Node::new("c", NodeKind::If { op: Compare::Eq })
        .with_input("left", Input::wire("trigger", "body"))
        .with_input("right", Input::Literal(Literal::Text("m".into())))
        .then(Port::Then, "y")
        .then(Port::Else, "y");
    let y = Node::new("y", NodeKind::Notify { subject: "s".into() });
    assert_eq!(backend_ok(&with_flow(request("f", vec![nexts, y]))), Ok(()));
}

#[test]
fn a_foreach_takes_a_list_and_gives_its_item() {
    let list = Node::new("l", NodeKind::List { collection: "notes".into(), filter: None, limit: 10 });
    let each = |from: Input| Node::new("e", NodeKind::ForEach).with_input("items", from);
    let get = Node::new("g", NodeKind::Get { collection: "notes".into() }).with_input("id", Input::wire("e", "item"));
    let ok = with_flow(request("f", vec![list.clone(), each(Input::wire("l", "items")), get]));
    assert_eq!(backend_ok(&ok), Ok(()));
    let why = refused(&with_flow(request("f", vec![each(Input::wire("trigger", "body"))])));
    assert!(why.contains("takes a list, and trigger.body is text of up to 100 characters"), "{why}");
    let why = refused(&with_flow(request("f", vec![each(Input::Literal(Literal::Text("x".into())))])));
    assert!(why.contains("takes a list"), "{why}");
    // An item of a list of ids is an id: it doesn't fit a text.
    let notify = Node::new("n", NodeKind::Notify { subject: "s".into() }).with_input("message", Input::wire("e", "item"));
    let why = refused(&with_flow(request("f", vec![list, each(Input::wire("l", "items")), notify])));
    assert!(why.contains("takes long text of up to") && why.contains("e.item is a reference to"), "{why}");
    // A foreach is never the source of another: its item is not a list.
    let two = Node::new("e2", NodeKind::ForEach).with_input("items", Input::wire("e", "item"));
    assert!(backend_ok(&with_flow(request("f", vec![each(Input::wire("e", "item")), two]))).is_err());
}

#[test]
fn nodes_are_configured_with_what_exists() {
    let node = |kind| with_flow(request("f", vec![Node::new("n", kind)]));
    assert!(refused(&node(NodeKind::Store { collection: "ghost".into() })).contains("no collection \"ghost\""));
    assert!(refused(&node(NodeKind::Get { collection: "ghost".into() })).contains("no collection"));
    assert!(refused(&node(NodeKind::List { collection: "notes".into(), filter: None, limit: 0 })).contains("1 to 1000"));
    assert!(refused(&node(NodeKind::List { collection: "notes".into(), filter: None, limit: 1001 })).contains("1 to 1000"));
    assert!(refused(&node(NodeKind::List { collection: "notes".into(), filter: Some("ghost".into()), limit: 5 })).contains("no field \"ghost\""));
    assert_eq!(backend_ok(&node(NodeKind::List { collection: "notes".into(), filter: Some("body".into()), limit: 5 })), Ok(()));
    assert!(
        refused(&node(NodeKind::Respond { response: Response::Page { page: "ghost".into(), values: Default::default() } })).contains("doesn't have")
    );
    assert!(refused(&node(NodeKind::Respond { response: Response::Redirect { to: "https://x.example".into() } })).contains("isn't a path"));
    assert!(refused(&node(NodeKind::Respond { response: Response::Redirect { to: String::new() } })).contains("needs a path"));
    assert_eq!(backend_ok(&node(NodeKind::Respond { response: Response::Json { fields: vec![Field::new("ok", FieldKind::Bool)] } })), Ok(()));
    assert!(refused(&node(NodeKind::Notify { subject: " ".into() })).contains("one line of 1 to 200"));
    assert!(refused(&node(NodeKind::Notify { subject: "a\nb".into() })).contains("one line"));
    assert!(refused(&node(NodeKind::Value { source: ValueSource::Request { field: "ghost".into() } })).contains("no field \"ghost\""));
    let bad = NodeKind::Value { source: ValueSource::Literal { kind: FieldKind::Bool, value: Literal::Text("x".into()) } };
    assert!(backend_ok(&node(bad)).is_err());
    let request_value = Node::new("v", NodeKind::Value { source: ValueSource::Request { field: "size".into() } });
    let wired = Node::new("s", NodeKind::Validate { fields: vec![Field::new("n", number())] }).with_input("n", Input::wire("v", "value"));
    assert_eq!(backend_ok(&with_flow(request("f", vec![request_value, wired]))), Ok(()));
}

// ---- forms ---------------------------------------------------------------------------------------------------------------

#[test]
fn a_form_names_a_flow_that_exists_and_takes_a_form() {
    let form = |flow: &str, name: &str| {
        Element::new(Tag::Form { action: "/c".into(), flow: Some(flow.into()) }, "F")
            .with_children(vec![Element::new(input(InputKind::Text, name, false), "")])
    };
    let flow = |id: &str, trigger: Trigger| Flow { id: id.into(), trigger, start: None, nodes: vec![], access: Default::default() };
    let with = |flows, body| site_with(Backend { collections: vec![], flows, ..Default::default() }, body);
    assert_eq!(backend_ok(&with(vec![flow("c", Trigger::Form)], vec![form("c", "a")])), Ok(()));
    // A form naming a flow that isn't there (or doesn't take a form) opens and edits, so it can be mended in any order (#61);
    // export and serve refuse it through `form_flows_ok`.
    let missing = with(vec![], vec![form("c", "a")]);
    assert_eq!(backend_ok(&missing), Ok(()));
    assert_eq!(form_flow_fault(&missing, "c"), Some(FormFlowFault::Missing));
    let why = form_flows_ok(&missing).expect_err("refused at export").to_string();
    assert!(why.contains("names the flow \"c\", which doesn't exist"), "{why}");
    let scheduled = with(vec![flow("c", Trigger::Schedule { every: Every::Day })], vec![form("c", "a")]);
    assert_eq!(backend_ok(&scheduled), Ok(()));
    assert_eq!(form_flow_fault(&scheduled, "c"), Some(FormFlowFault::NotForm));
    let why = form_flows_ok(&scheduled).expect_err("refused at export").to_string();
    assert!(why.contains("isn't triggered by a form"), "{why}");
    assert_eq!(form_flows_ok(&with(vec![flow("c", Trigger::Form)], vec![form("c", "a")])), Ok(()));
    let why = refused(&with(vec![flow("c", Trigger::Form)], vec![form("c", "Full-Name")]));
    assert!(why.contains("name of a control of a form that names a flow"), "{why}");
    // Two flows can't take one action.
    let why = refused(&with(vec![flow("c", Trigger::Form), flow("d", Trigger::Form)], vec![form("c", "a"), form("d", "a")]));
    assert!(why.contains("already belongs to the flow"), "{why}");
    // Two forms of one flow may.
    assert_eq!(backend_ok(&with(vec![flow("c", Trigger::Form)], vec![form("c", "a"), form("c", "a")])), Ok(()));
    // But not disagree about a field.
    let why = refused(&with(
        vec![flow("c", Trigger::Form)],
        vec![
            form("c", "a"),
            Element::new(Tag::Form { action: "/c".into(), flow: Some("c".into()) }, "G")
                .with_children(vec![Element::new(input(InputKind::Email, "a", false), "")]),
        ],
    ));
    assert!(why.contains("don't agree on what \"a\" is"), "{why}");
    // A request trigger at the form's action is the same address.
    let mut s = with(vec![flow("c", Trigger::Form), request("r", vec![])], vec![form("c", "a")]);
    s.backend.flows[1].trigger = Trigger::Request { method: Method::Post, path: "/c".into(), fields: vec![] };
    assert!(refused(&s).contains("already belongs"));
}

// ---- the file ----------------------------------------------------------------------------------------------------------------

#[test]
fn a_file_with_a_broken_backend_is_refused() {
    let mut s = contact();
    s.backend.flows[0].nodes[1].inputs.insert("name".into(), Input::wire("trigger", "email"));
    let text = serde_json::to_string(&webcraft_model::file::SiteFile { format: "webcraft".into(), version: 1, parts: Default::default(), site: s })
        .expect("json");
    match from_json(&text) {
        Err(FileError::BadBackend(why)) => assert!(why.contains("takes text of up to 100 characters, and trigger.email is an email"), "{why}"),
        other => panic!("not refused: {other:?}"),
    }
    assert!(
        to_json(&{
            let mut s = contact();
            s.backend.collections[0].name = "Bad".into();
            s
        })
        .is_err()
    );
}

#[test]
fn an_unknown_kind_is_refused_with_the_version_the_file_says() {
    let text = to_json(&contact()).expect("saves");
    // The first `from` after `after`: the page's own `form` tag comes before the flow's trigger.
    for (after, from, to, word) in [
        ("\"flows\"", "\"type\": \"notify\"", "\"type\": \"teleport\"", "node kind"),
        ("\"flows\"", "\"type\": \"form\"", "\"type\": \"carrierPigeon\"", "trigger kind"),
        ("\"collections\"", "\"type\": \"email\"", "\"type\": \"colour\"", "field kind"),
    ] {
        let start = text.find(after).expect(after);
        let at = start + text[start..].find(from).expect(from);
        let changed = format!("{}{}{}", &text[..at], to, &text[at + from.len()..]);
        match from_json(&changed) {
            Err(FileError::BadBackend(why)) => {
                let name = to.rsplit(' ').next().unwrap_or("").trim_matches('"');
                assert!(why.contains(word) && why.contains("version 1") && why.contains(name), "{why}");
            }
            other => panic!("{word}: {other:?}"),
        }
    }
    // A file of a newer version is refused as such, whatever it holds.
    let newer = text.replace("\"version\": 1", &format!("\"version\": {}", webcraft_model::file::VERSION + 1)).replacen(
        "\"type\": \"notify\"",
        "\"type\": \"teleport\"",
        1,
    );
    assert_eq!(from_json(&newer), Err(FileError::TooNew(u64::from(webcraft_model::file::VERSION) + 1)));
}

#[test]
fn a_site_written_before_the_backend_reads_unchanged() {
    let old =
        r#"{"format":"webcraft","version":1,"site":{"name":"S","lang":"en","pages":[{"slug":"index","title":"T","body":[]}],"breakpoints":[]}}"#;
    let site = from_json(old).expect("opens");
    assert!(site.backend.is_empty());
    let form = r#"{"type":"form","value":{"action":"/x"}}"#;
    let tag: Tag = serde_json::from_str(form).expect("a form without a flow");
    assert_eq!(tag, Tag::Form { action: "/x".into(), flow: None });
    assert_eq!(serde_json::to_string(&tag).expect("json"), form);
}

#[test]
fn a_text_says_in_words_what_it_does_not_look_like() {
    let test_net = Looks { starts: vec!["5".into(), "7".into()], letters: Some(Letters::Plain), min: Some(6), without: Some("1111".into()) };
    for (text, why) in [
        ("5abcDE", None),
        ("7abc19", None),
        ("4abcDE", Some("must begin with 5 or 7")),
        ("5abc-E", Some("must hold only digits and the letters a to z")),
        ("5abcé1", Some("must hold only digits and the letters a to z")),
        ("5abc", Some("must be at least 6 characters long")),
        ("5a1111b", Some("must not have 1111 in it")),
    ] {
        assert_eq!(test_net.fault(text).as_deref(), why, "{text}");
    }
    let only = |letters| Looks { letters: Some(letters), ..Looks::default() };
    assert_eq!(only(Letters::Hex).fault("00Ffg").as_deref(), Some("must hold only digits and the letters a to f"));
    assert_eq!(only(Letters::Base64).fault("aB3+/="), None);
    assert!(only(Letters::Digits).fault("12a").is_some());
}

#[test]
fn only_a_validated_text_is_told_what_to_look_like() {
    let five = || Looks { starts: vec!["5".into()], ..Looks::default() };
    let check = |field: Field| {
        let mut site = contact();
        let Some(NodeKind::Validate { fields }) = site.backend.flows[0].nodes.iter_mut().map(|n| &mut n.kind).find(|k| k.word() == "validate") else {
            panic!("the example checks its form")
        };
        *fields.iter_mut().find(|f| f.name == "message").expect("message") = Field { name: "message".into(), ..field };
        backend_ok(&site).map(|()| webcraft_model::file::file_version(&site))
    };
    let text = |max| Field::new("message", FieldKind::LongText { max });
    let whys = |looks: Looks| check(text(10).looking(looks)).map_err(|e| e.why);
    assert_eq!(whys(five()), Ok(3), "an older build would drop it");
    for (looks, word) in [
        (Looks::default(), "says nothing"),
        (Looks { min: Some(11), ..five() }, "1 to 10"),
        (Looks { min: Some(0), ..five() }, "1 to 10"),
        (Looks { starts: vec!["a".into(); 9], ..Looks::default() }, "at most 8"),
        (Looks { without: Some("a\nb".into()), ..Looks::default() }, "one line"),
    ] {
        assert!(whys(looks.clone()).is_err_and(|w| w.contains(word)), "{looks:?}: {:?}", whys(looks.clone()));
    }
    assert!(check(Field::new("n", FieldKind::Bool).looking(five())).is_err_and(|e| e.why.contains("only a text")));
    let kept = site(Backend { collections: vec![collection("things", vec![text(10).looking(five())])], ..Backend::default() });
    assert!(backend_ok(&kept).is_err_and(|e| e.why.contains("only a validate node")));
}
