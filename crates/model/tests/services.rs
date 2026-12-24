//! WC-26a: services and messages in the model (`docs/design.md` §22). Each rule is shown refused with its sentence beside the
//! allowed shape; a file without services is written as it always was. `docs/examples/wc26a/shop.webcraft` is the example (a `web`
//! service whose form sends `order_placed`, an `orders` service that stores it and sends `order_stored`, and a `mail` service that
//! takes that and notifies); to rewrite it after a deliberate change, run
//! `WEBCRAFT_BLESS=1 cargo test -p webcraft-model --test services` and read the diff.

use std::path::PathBuf;

use webcraft_model::file::{from_json, to_json};
use webcraft_model::{
    Backend, Collection, Element, Field, FieldKind, Flow, Input, InputKind, MAX_SERVICES, Node, NodeKind, Page, Port, Response, SITE_SERVICE,
    Service, Site, Tag, Trigger, backend_ok, messages_ok, untaken_messages,
};

fn text(max: u32) -> FieldKind {
    FieldKind::Text { max }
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
        name: "Shop".into(),
        lang: "en".into(),
        pages: vec![
            Page {
                slug: "index".into(),
                title: "Shop".into(),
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

fn refused(site: &Site) -> String {
    backend_ok(site).expect_err("refused").to_string()
}

fn control(tag: Tag, label: &str) -> Element {
    Element::new(Tag::Label { control: None }, label).with_text(label).with_children(vec![Element::new(tag, "Field")])
}

fn input(kind: InputKind, name: &str) -> Tag {
    Tag::Input { kind, name: name.into(), id: None, required: true, placeholder: None, value: None, min: None, max: None, from: None }
}

fn order_form() -> Element {
    Element::new(Tag::Form { action: "/order".into(), flow: Some("place_order".into()) }, "Order form").with_children(vec![
        control(input(InputKind::Text, "item"), "What you want"),
        control(input(InputKind::Email, "email"), "Your email"),
        Element::new(Tag::Submit, "Order").with_text("Order"),
    ])
}

fn message(name: &str, fields: Vec<Field>) -> Trigger {
    Trigger::Message { name: name.into(), fields }
}

fn flow(id: &str, trigger: Trigger, nodes: Vec<Node>) -> Flow {
    Flow { id: id.into(), trigger, start: nodes.first().map(|n| n.id.clone()), nodes, access: Default::default() }
}

fn send(id: &str, message: &str) -> Node {
    Node::new(id, NodeKind::Send { message: message.into() })
}

fn shop_backend() -> Backend {
    let trigger = |field: &str| Input::wire("trigger", field);
    let place_order = flow(
        "place_order",
        Trigger::Form,
        vec![
            send("placed", "order_placed").with_input("item", trigger("item")).with_input("email", trigger("email")).then(Port::Next, "thanks"),
            Node::new("thanks", NodeKind::Respond { response: Response::Page { page: "thanks".into(), values: Default::default() } }),
        ],
    );
    let take_order = flow(
        "take_order",
        message("order_placed", vec![Field::new("item", text(1000)).required(), Field::new("email", FieldKind::Email).required()]),
        vec![
            Node::new("store", NodeKind::Store { collection: "orders".into() })
                .with_input("item", trigger("item"))
                .with_input("email", trigger("email"))
                .then(Port::Next, "stored"),
            send("stored", "order_stored").with_input("email", trigger("email")).with_input("order", Input::wire("store", "id")),
        ],
    );
    let send_receipt = flow(
        "send_receipt",
        message(
            "order_stored",
            vec![Field::new("email", FieldKind::Email).required(), Field::new("order", FieldKind::Ref { collection: "orders".into() }).required()],
        ),
        vec![Node::new("tell", NodeKind::Notify { subject: "A new order".into() }).with_input("message", trigger("email"))],
    );
    Backend {
        collections: vec![Collection {
            name: "orders".into(),
            fields: vec![Field::new("item", text(1000)).required(), Field::new("email", FieldKind::Email).required()],
            shown_to: None,
        }],
        flows: vec![place_order, take_order, send_receipt],
        services: vec![
            Service { id: "web".into(), collections: vec![], flows: vec!["place_order".into()] },
            Service { id: "orders".into(), collections: vec!["orders".into()], flows: vec!["take_order".into()] },
            Service { id: "mail".into(), collections: vec![], flows: vec!["send_receipt".into()] },
        ],
        front: Some("web".into()),
        ..Default::default()
    }
}

fn shop_with(backend: Backend) -> Site {
    site_with(backend, vec![Element::new(Tag::Main, "Content").with_children(vec![order_form()])])
}

fn shop() -> Site {
    shop_with(shop_backend())
}

#[test]
fn the_example_site_is_valid_and_is_its_file() {
    let site = shop();
    backend_ok(&site).expect("the example is valid");
    messages_ok(&site).expect("every message is taken");
    let text = to_json(&site).expect("saves");
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/wc26a/shop.webcraft");
    if std::env::var_os("WEBCRAFT_BLESS").is_some() {
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("makes the folder");
        std::fs::write(&path, &text).expect("writes");
    }
    let file = std::fs::read_to_string(&path).expect("the example file; bless with WEBCRAFT_BLESS=1");
    assert_eq!(file, text, "the example differs from what the test builds; bless it and read the diff");
    assert_eq!(from_json(&file).expect("opens"), site);
}

#[test]
fn a_file_without_services_is_written_byte_for_byte_as_before() {
    // The same backend with its services taken away writes neither key, and the rest is untouched.
    let mut backend = shop_backend();
    backend.services.clear();
    backend.front = None;
    let plain = to_json(&shop_with(backend)).expect("saves");
    assert!(!plain.contains("services") && !plain.contains("front"), "{plain}");
    // With services, the only difference is the two keys.
    let split = to_json(&shop()).expect("saves");
    let strip: String = split.lines().skip_while(|l| !l.contains("\"services\"")).take_while(|l| !l.contains("\"front\"")).collect();
    assert!(strip.contains("\"id\": \"web\""), "{strip}");
    assert_eq!(from_json(&plain).expect("opens").backend.services, Vec::new());
    // A service that owns nothing leaves out the empty lists, and an empty backend is empty still.
    assert_eq!(serde_json::to_string(&Service::new("a")).expect("json"), r#"{"id":"a"}"#);
    assert!(Backend::default().is_empty());
    assert!(!Backend { front: Some("a".into()), ..Default::default() }.is_empty());
    assert!(!Backend { services: vec![Service::new("a")], ..Default::default() }.is_empty());
    // The contact example (no services) is checked byte for byte in `backend.rs`; here, that a file that names none reads as one.
    let old = r#"{"format":"webcraft","version":1,"site":{"name":"S","lang":"en","pages":[{"slug":"index","title":"T","body":[]}],"breakpoints":[],"backend":{"roles":["a"]}}}"#;
    let site = from_json(old).expect("opens");
    assert!(site.backend.services.is_empty() && site.backend.front.is_none());
}

#[test]
fn a_site_without_services_is_one_service_called_site() {
    let mut backend = shop_backend();
    backend.services.clear();
    backend.front = None;
    assert_eq!(backend_ok(&shop_with(backend.clone())), Ok(()), "any flow may use any collection in one service");
    assert_eq!(backend.service_of_flow("take_order"), Some(SITE_SERVICE));
    assert_eq!(backend.service_of_collection("orders"), Some(SITE_SERVICE));
    assert_eq!(backend.service_of_flow("ghost"), None);
    assert_eq!(backend.service_of_collection("ghost"), None);
    let split = shop_backend();
    assert_eq!(split.service_of_flow("take_order"), Some("orders"));
    assert_eq!(split.service_of_flow("send_receipt"), Some("mail"));
    assert_eq!(split.service_of_collection("orders"), Some("orders"));
}

#[test]
fn service_ids_are_names_unique_and_few() {
    let mut s = shop();
    s.backend.services[2].id = "Mail".into();
    s.backend.front = Some("web".into());
    assert!(refused(&s).contains("the service id \"Mail\" must start with a-z"), "{}", refused(&s));
    let mut s = shop();
    s.backend.services[2].id = "web".into();
    assert!(refused(&s).contains("two services are called \"web\""), "{}", refused(&s));
    let mut s = shop();
    s.backend.services = (0..=MAX_SERVICES).map(|i| Service::new(format!("s{i}"))).collect();
    s.backend.front = None;
    assert!(refused(&s).contains(&format!("at most {MAX_SERVICES} services")), "{}", refused(&s));
}

#[test]
fn every_collection_and_flow_is_in_exactly_one_service() {
    let mut s = shop();
    s.backend.services[1].collections.clear();
    assert!(refused(&s).contains("no service owns it; every collection is in exactly one service"), "{}", refused(&s));
    let mut s = shop();
    s.backend.services[0].collections.push("orders".into());
    let why = refused(&s);
    assert!(why.contains("\"web\" and \"orders\" own it; every collection is in exactly one service"), "{why}");
    let mut s = shop();
    s.backend.services[2].flows.clear();
    assert!(refused(&s).contains("no service owns it; every flow is in exactly one service"), "{}", refused(&s));
    let mut s = shop();
    s.backend.services[0].flows.push("send_receipt".into());
    assert!(refused(&s).contains("own it; every flow is in exactly one service"), "{}", refused(&s));
    // Naming one that isn't there.
    let mut s = shop();
    s.backend.services[0].flows.push("ghost".into());
    assert!(refused(&s).contains("it owns the flow \"ghost\", which doesn't exist"), "{}", refused(&s));
    let mut s = shop();
    s.backend.services[0].collections.push("ghost".into());
    assert!(refused(&s).contains("it owns the collection \"ghost\", which doesn't exist"), "{}", refused(&s));
}

#[test]
fn front_names_a_service() {
    let mut s = shop();
    s.backend.front = Some("ghost".into());
    assert!(refused(&s).contains("the front service is \"ghost\", which isn't one of the site's services"), "{}", refused(&s));
    s.backend.front = Some("mail".into());
    assert_eq!(backend_ok(&s), Ok(()));
    s.backend.front = None;
    assert_eq!(backend_ok(&s), Ok(()));
    let mut s = shop();
    s.backend.services.clear();
    assert!(refused(&s).contains("the site has no services"), "{}", refused(&s));
}

#[test]
fn a_flow_uses_only_its_own_services_collections() {
    // The allowed shape is the example: `take_order` and `orders` are both in `orders`. Move the collection away.
    let mut s = shop();
    s.backend.services[1].collections.clear();
    s.backend.services[2].collections.push("orders".into());
    let why = refused(&s);
    assert!(
        why.contains("the flow \"take_order\" is in the service \"orders\", and the collection \"orders\" is in the service \"mail\"")
            && why.contains("ask \"mail\" by message")
            && why.contains("node store"),
        "{why}"
    );
    // A Get and a List are judged the same.
    for kind in [NodeKind::Get { collection: "orders".into() }, NodeKind::List { collection: "orders".into(), filter: None, limit: 5 }] {
        let mut s = shop();
        s.backend.flows[2].nodes.push(Node::new("look", kind));
        let why = refused(&s);
        assert!(why.contains("node look") && why.contains("the flow \"send_receipt\" is in the service \"mail\""), "{why}");
    }
    // Without services it is allowed.
    let mut s = shop();
    s.backend.flows[2].nodes.push(Node::new("look", NodeKind::List { collection: "orders".into(), filter: None, limit: 5 }));
    s.backend.services.clear();
    s.backend.front = None;
    assert_eq!(backend_ok(&s), Ok(()));
}

#[test]
fn a_send_names_a_message_and_wires_what_the_taker_wants() {
    let mut s = shop();
    s.backend.flows[0].nodes[0] = send("placed", "Order Placed");
    assert!(refused(&s).contains("the message name \"Order Placed\" must start with a-z"), "{}", refused(&s));
    // An input the receiving trigger doesn't have.
    let mut s = shop();
    s.backend.flows[0].nodes[0].inputs.insert("colour".into(), Input::wire("trigger", "item"));
    assert!(refused(&s).contains("a send node has no input \"colour\""), "{}", refused(&s));
    // A wire whose kind doesn't fit the field.
    let mut s = shop();
    s.backend.flows[0].nodes[0].inputs.insert("email".into(), Input::wire("trigger", "item"));
    assert!(refused(&s).contains("the input \"email\" takes an email, and trigger.item is text of up to"), "{}", refused(&s));
    // A literal of the wrong kind.
    let mut s = shop();
    s.backend.flows[0].nodes[0].inputs.insert("email".into(), Input::Literal(webcraft_model::Literal::Text("nope".into())));
    assert!(refused(&s).contains("isn't an email address"), "{}", refused(&s));
    // A send has next and no others.
    let mut s = shop();
    s.backend.flows[0].nodes[0].next.insert(Port::Then, "thanks".into());
    assert!(refused(&s).contains("a send node has no then exit"), "{}", refused(&s));
    // A send has no outputs to wire from.
    let mut s = shop();
    s.backend.flows[0].nodes[1] = Node::new("thanks", NodeKind::Notify { subject: "s".into() }).with_input("message", Input::wire("placed", "email"));
    assert!(refused(&s).contains("which it doesn't have"), "{}", refused(&s));
}

#[test]
fn a_message_is_taken_by_at_most_one_flow() {
    let mut s = shop();
    let twin = flow("twin", message("order_placed", vec![]), vec![]);
    s.backend.flows.push(twin);
    s.backend.services[2].flows.push("twin".into());
    assert!(refused(&s).contains("two flows take the message \"order_placed\""), "{}", refused(&s));
}

#[test]
fn a_message_may_stay_inside_a_service() {
    let mut s = shop();
    // `orders` sends to its own flow.
    s.backend.flows.push(flow("again", message("reorder", vec![Field::new("email", FieldKind::Email)]), vec![]));
    s.backend.services[1].flows.push("again".into());
    s.backend.flows[1].nodes.push(send("later", "reorder").with_input("email", Input::wire("trigger", "email")));
    assert_eq!(backend_ok(&s), Ok(()));
    assert_eq!(messages_ok(&s), Ok(()));
}

#[test]
fn a_message_no_flow_takes_is_a_problem_not_a_refusal() {
    let mut s = shop();
    s.backend.flows[0].nodes[0] = send("placed", "order_lost");
    assert_eq!(backend_ok(&s), Ok(()), "a flow can be made after the send");
    let found = untaken_messages(&s);
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].flow.as_str(), found[0].node.as_str(), found[0].message.as_str()), ("place_order", "placed", "order_lost"));
    let why = messages_ok(&s).expect_err("refused at export").to_string();
    assert!(why.contains("sends the message \"order_lost\", which no flow takes") && why.contains("place_order"), "{why}");
    assert!(untaken_messages(&shop()).is_empty());
}

#[test]
fn a_file_with_services_and_a_send_opens_and_a_newer_kind_is_still_refused() {
    let text = to_json(&shop()).expect("saves");
    assert!(from_json(&text).is_ok());
    assert!(text.contains("\"type\": \"send\""));
    let changed = text.replacen("\"type\": \"send\"", "\"type\": \"teleport\"", 1);
    let why = from_json(&changed).expect_err("refused").to_string();
    assert!(why.contains("node kind") && why.contains("teleport"), "{why}");
}

#[test]
fn a_site_with_services_is_version_2_and_every_other_is_version_1() {
    use webcraft_model::file::{FileError, file_version, from_json_up_to};
    let split = shop();
    assert_eq!(file_version(&split), 2);
    let text = to_json(&split).expect("saves");
    assert!(text.contains("\"version\": 2"), "{text}");
    assert_eq!(from_json(&text).expect("reads back"), split);
    // A build whose newest version is 1 refuses it rather than dropping the services.
    assert_eq!(from_json_up_to(&text, 1), Err(FileError::TooNew(2)));
    // No services: version 1, and a build of version 1 reads it.
    let mut backend = shop_backend();
    backend.services.clear();
    backend.front = None;
    let whole = shop_with(backend);
    assert_eq!(file_version(&whole), 1);
    let plain = to_json(&whole).expect("saves");
    assert!(plain.contains("\"version\": 1"));
    assert_eq!(from_json_up_to(&plain, 1).expect("an older build reads it"), whole);
}
