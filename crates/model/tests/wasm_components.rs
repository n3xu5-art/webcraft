//! WC-27a: components in the model (`docs/design.md` §23). Each rule of `backend_ok` is shown refused with its sentence beside the
//! allowed shape; a file without components is written as it always was.

use std::path::PathBuf;

use webcraft_model::file::{file_version, from_json, to_json};
use webcraft_model::{
    Backend, Collection, Element, Field, FieldKind, Flow, Grants, Input, MAX_COMPONENT_FIELDS, MAX_COMPONENTS, MAX_HTTP_GRANTS, Method, Node,
    NodeKind, Page, Port, Profile, Response, Service, Site, Tag, Trigger, assignable, backend_ok, origin_ok, output_kind,
};

fn text(max: u32) -> FieldKind {
    FieldKind::Text { max }
}

fn site_with(backend: Backend) -> Site {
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

const HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn component(file: &str, sha256: &str, inputs: Vec<Field>, outputs: Vec<Field>, grants: Grants) -> NodeKind {
    NodeKind::Component { file: file.into(), sha256: sha256.into(), inputs, outputs, grants }
}

/// A component that makes a slug from a title, with `grants`.
fn slug_maker(grants: Grants) -> NodeKind {
    component(
        "components/slug_maker.wasm",
        HASH,
        vec![Field::new("title", text(100)).required()],
        vec![Field::new("slug", text(100)).required()],
        grants,
    )
}

fn collections() -> Vec<Collection> {
    vec![
        Collection { name: "orders".into(), fields: vec![Field::new("item", text(100))], shown_to: None },
        Collection { name: "notes".into(), fields: vec![Field::new("body", text(100))], shown_to: None },
    ]
}

/// A request flow that wires `title` into the component and answers with its `slug`.
fn backend_with(kind: NodeKind) -> Backend {
    let flow = Flow {
        id: "slugify".into(),
        trigger: Trigger::Request { method: Method::Post, path: "/api/slug".into(), fields: vec![Field::new("title", text(100)).required()] },
        start: Some("make".into()),
        nodes: vec![
            Node::new("make", kind).with_input("title", Input::wire("trigger", "title")).then(Port::Next, "answer"),
            Node::new("answer", NodeKind::Respond { response: Response::Json { fields: vec![Field::new("slug", text(100)).required()] } })
                .with_input("slug", Input::wire("make", "slug")),
        ],
        access: Default::default(),
    };
    Backend { collections: collections(), flows: vec![flow], ..Backend::default() }
}

fn site_of(kind: NodeKind) -> Site {
    site_with(backend_with(kind))
}

fn refused(site: &Site) -> String {
    backend_ok(site).expect_err("refused").to_string()
}

fn grants(read: &[&str], write: &[&str], http: &[&str]) -> Grants {
    let own = |l: &[&str]| l.iter().map(|s| (*s).to_owned()).collect();
    Grants { read: own(read), write: own(write), http: own(http) }
}

#[test]
fn a_component_node_with_typed_fields_and_no_grants_is_valid_and_its_wires_are_checked_like_any_nodes() {
    let site = site_of(slug_maker(Grants::default()));
    backend_ok(&site).expect("valid");
    // Its outputs come from the declared fields.
    let flow = &site.backend.flows[0];
    assert_eq!(output_kind(&site, flow, "make", "slug"), Some(text(100)));
    assert_eq!(output_kind(&site, flow, "make", "nothing"), None);
    // A wire into its input is judged by the declared kind: a number can't fill a text.
    let mut wrong = site.clone();
    wrong.backend.flows[0].trigger =
        Trigger::Request { method: Method::Post, path: "/api/slug".into(), fields: vec![Field::new("title", FieldKind::Bool).required()] };
    assert!(refused(&wrong).contains("title"), "{}", refused(&wrong));
    assert!(!assignable(&FieldKind::Bool, &text(100)));
    // An input a component doesn't declare is refused.
    let mut extra = site.clone();
    extra.backend.flows[0].nodes[0] = extra.backend.flows[0].nodes[0].clone().with_input("subtitle", Input::wire("trigger", "title"));
    assert!(refused(&extra).contains("no input"), "{}", refused(&extra));
    // An output it doesn't declare can't be wired from.
    let mut missing = site.clone();
    missing.backend.flows[0].nodes[1] = missing.backend.flows[0].nodes[1].clone().with_input("slug", Input::wire("make", "url"));
    assert!(refused(&missing).contains("doesn't have"), "{}", refused(&missing));
}

#[test]
fn the_file_is_components_name_wasm_and_no_other_path() {
    let with =
        |file: &str| site_of(component(file, HASH, vec![Field::new("title", text(100))], vec![Field::new("slug", text(100))], Grants::default()));
    for good in ["components/slug_maker.wasm", "components/a.wasm", "components/x9_y.wasm"] {
        backend_ok(&with(good)).unwrap_or_else(|e| panic!("{good}: {e}"));
    }
    for bad in [
        "slug_maker.wasm",
        "components/slug_maker.wat",
        "components/slug_maker",
        "components/Slug.wasm",
        "components/9slug.wasm",
        "components/a/b.wasm",
        "components/../site.wasm",
        "components/..wasm",
        "/components/slug.wasm",
        "components//slug.wasm",
        "components/slug-maker.wasm",
        "components/.wasm",
        "components/slug.wasm ",
        "other/slug.wasm",
        "components/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.wasm",
        "",
    ] {
        let why = refused(&with(bad));
        assert!(why.contains("component file") || why.contains("components/"), "{bad:?}: {why}");
    }
}

#[test]
fn the_hash_is_64_lower_case_hex_characters() {
    let with = |h: &str| site_of(component("components/slug_maker.wasm", h, vec![], vec![Field::new("slug", text(100))], Grants::default()));
    // The site's wiring of `title` doesn't matter here: the component declares no inputs, so the wire is refused later than the hash is.
    let hash_error = |h: &str| {
        let mut s = with(h);
        s.backend.flows[0].nodes[0].inputs.clear();
        backend_ok(&s).err().map(|e| e.to_string())
    };
    assert_eq!(hash_error(HASH), None);
    for bad in [&HASH[..63], &format!("{HASH}0"), &HASH.to_uppercase(), &HASH.replace('0', "g"), "", "sha256:abc"] {
        let why = hash_error(bad).expect("refused");
        assert!(why.contains("SHA-256"), "{bad:?}: {why}");
    }
}

#[test]
fn at_most_32_inputs_and_32_outputs_named_and_kinded_as_fields_are() {
    let many = |n: usize| (0..n).map(|i| Field::new(format!("f{i}"), text(10))).collect::<Vec<_>>();
    let with = |inputs: Vec<Field>, outputs: Vec<Field>| {
        let mut s = site_of(component("components/slug_maker.wasm", HASH, inputs, outputs, Grants::default()));
        s.backend.flows[0].nodes[0].inputs.clear();
        s.backend.flows[0].nodes[1].inputs.clear();
        s
    };
    backend_ok(&with(many(MAX_COMPONENT_FIELDS), many(MAX_COMPONENT_FIELDS))).expect("32 and 32 are allowed");
    assert!(refused(&with(many(MAX_COMPONENT_FIELDS + 1), vec![])).contains("at most 32 inputs"));
    assert!(refused(&with(vec![], many(MAX_COMPONENT_FIELDS + 1))).contains("at most 32 outputs"));
    // Unique, named as fields are, never `id`, no list of lists.
    let twice = vec![Field::new("a", text(10)), Field::new("a", text(10))];
    assert!(refused(&with(twice.clone(), vec![])).contains("twice"));
    assert!(refused(&with(vec![], twice)).contains("twice"));
    assert!(refused(&with(vec![Field::new("Bad Name", text(10))], vec![])).contains("field name"));
    assert!(refused(&with(vec![], vec![Field::new("id", text(10))])).contains("id"));
    let nested = FieldKind::List { of: Box::new(FieldKind::List { of: Box::new(text(10)) }) };
    assert!(refused(&with(vec![Field::new("rows", nested)], vec![])).contains("list"));
    let list = FieldKind::List { of: Box::new(text(10)) };
    backend_ok(&with(vec![Field::new("rows", list)], vec![])).expect("a list of one thing is allowed");
    assert!(refused(&with(vec![Field::new("t", text(0))], vec![])).contains("characters"));
    assert!(refused(&with(vec![], vec![Field::new("r", FieldKind::Ref { collection: "ghosts".into() })])).contains("ghosts"));
}

#[test]
fn read_and_write_grants_name_collections_of_the_flows_own_service_once_each() {
    let good = grants(&["orders", "notes"], &["orders"], &[]);
    backend_ok(&site_of(slug_maker(good))).expect("collections of the site are allowed");
    let why = refused(&site_of(slug_maker(grants(&["ghosts"], &[], &[]))));
    assert!(why.contains("read") && why.contains("ghosts") && why.contains("isn't a collection"), "{why}");
    let why = refused(&site_of(slug_maker(grants(&[], &["ghosts"], &[]))));
    assert!(why.contains("write") && why.contains("ghosts"), "{why}");
    let why = refused(&site_of(slug_maker(grants(&["orders", "orders"], &[], &[]))));
    assert!(why.contains("read") && why.contains("twice"), "{why}");
    let why = refused(&site_of(slug_maker(grants(&[], &["notes", "notes"], &[]))));
    assert!(why.contains("write") && why.contains("twice"), "{why}");
    // The same name may be in both lists: read and write are different grants.
    backend_ok(&site_of(slug_maker(grants(&["orders"], &["orders"], &[])))).expect("both is allowed");

    // Services (§22): a component reaches only the collections of its own flow's service.
    let mut split = backend_with(slug_maker(grants(&["orders"], &[], &[])));
    split.services = vec![
        Service { id: "web".into(), collections: vec!["notes".into()], flows: vec!["slugify".into()] },
        Service { id: "shop".into(), collections: vec!["orders".into()], flows: vec![] },
    ];
    let why = refused(&site_with(split.clone()));
    assert!(why.contains("orders") && why.contains("shop") && why.contains("web"), "{why}");
    split.flows[0].nodes[0].kind = slug_maker(grants(&["notes"], &["notes"], &[]));
    backend_ok(&site_with(split)).expect("its own service's collection is allowed");
}

#[test]
fn http_grants_are_https_origins_with_no_path_and_nothing_private() {
    for good in [
        "https://api.example.org",
        "https://api.example.org:8443",
        "https://example.org",
        "https://93.184.216.34",
        "https://[2606:4700:4700::1111]",
        "https://[2606:4700:4700::1111]:8443",
        "https://a-b.example.co.uk",
        "https://localhost.example.org",
    ] {
        origin_ok(good).unwrap_or_else(|e| panic!("{good}: {e}"));
        backend_ok(&site_of(slug_maker(grants(&[], &[], &[good])))).unwrap_or_else(|e| panic!("{good}: {e}"));
    }
    for bad in [
        "http://api.example.org",
        "ftp://api.example.org",
        "api.example.org",
        "https://",
        "https://api.example.org/",
        "https://api.example.org/v1",
        "https://api.example.org?x=1",
        "https://api.example.org#top",
        "https://user@api.example.org",
        "https://user:pw@api.example.org",
        "https://api.example.org:",
        "https://api.example.org:0",
        "https://api.example.org:65536",
        "https://api.example.org:80a",
        "https://API.example.org",
        "https://api example.org",
        "https://api.example.org\\x",
        "https://.example.org",
        "https://example..org",
        "https://-bad.example.org",
        "https://bücher.example",
        "https://localhost",
        "https://app.localhost",
        "https://127.0.0.1",
        "https://127.1.2.3:8080",
        "https://10.0.0.1",
        "https://172.16.0.9",
        "https://172.31.255.255",
        "https://192.168.1.1",
        "https://169.254.169.254",
        "https://0.0.0.0",
        "https://100.64.0.1",
        "https://255.255.255.255",
        "https://[::1]",
        "https://[::]",
        "https://[fe80::1]",
        "https://[fd00::1]",
        "https://[fc00::1]",
        "https://[::ffff:127.0.0.1]",
        "https://[::ffff:10.0.0.1]",
        "https://[2606:4700:4700::1111",
        "https://[not-an-address]",
        "https://[::1]x",
        "https://2130706433",
        "https://0x7f.1",
        "https://127.0.0",
    ] {
        assert!(origin_ok(bad).is_err(), "{bad:?} was allowed");
        let why = refused(&site_of(slug_maker(grants(&[], &[], &[bad]))));
        assert!(why.contains("origin") || why.contains("http"), "{bad:?}: {why}");
    }
    // Twice, and at most 16.
    let why = refused(&site_of(slug_maker(grants(&[], &[], &["https://a.example.org", "https://a.example.org"]))));
    assert!(why.contains("twice"), "{why}");
    let many = |n: usize| (0..n).map(|i| format!("https://h{i}.example.org")).collect::<Vec<_>>();
    let list = |n: usize| Grants { http: many(n), ..Grants::default() };
    backend_ok(&site_of(slug_maker(list(MAX_HTTP_GRANTS)))).expect("16 are allowed");
    assert!(refused(&site_of(slug_maker(list(MAX_HTTP_GRANTS + 1)))).contains("at most 16"));
}

#[test]
fn the_onion_profile_refuses_any_http_grant_and_nothing_else() {
    let mut onion = site_of(slug_maker(grants(&["orders"], &["orders"], &["https://api.example.org"])));
    onion.profile = Profile::Onion;
    let why = refused(&onion);
    assert!(why.contains("onion") && why.contains("http"), "{why}");
    onion.backend.flows[0].nodes[0].kind = slug_maker(grants(&["orders"], &["orders"], &[]));
    backend_ok(&onion).expect("read and write grants are allowed under the onion profile");
    let mut open = onion.clone();
    open.profile = Profile::None;
    open.backend.flows[0].nodes[0].kind = slug_maker(grants(&[], &[], &["https://api.example.org"]));
    backend_ok(&open).expect("http grants are allowed without a profile");
}

#[test]
fn at_most_64_component_nodes_in_a_site() {
    let site_of_n = |n: usize| {
        let mut s = site_of(slug_maker(Grants::default()));
        let flow = &mut s.backend.flows[0];
        for i in 0..n.saturating_sub(1) {
            flow.nodes.push(Node::new(format!("more{i}"), slug_maker(Grants::default())).with_input("title", Input::wire("trigger", "title")));
        }
        s
    };
    backend_ok(&site_of_n(MAX_COMPONENTS)).expect("64 are allowed");
    let why = refused(&site_of_n(MAX_COMPONENTS + 1));
    assert!(why.contains("at most 64 component nodes"), "{why}");
}

#[test]
fn grants_are_written_as_lists_left_out_when_empty_and_read_back() {
    let none = to_json(&site_of(slug_maker(Grants::default()))).expect("saves");
    assert!(!none.contains("grants"), "{none}");
    assert!(none.contains("\"type\": \"component\"") && none.contains("components/slug_maker.wasm"), "{none}");
    let some = site_of(slug_maker(grants(&["orders"], &[], &["https://api.example.org"])));
    let text = to_json(&some).expect("saves");
    assert!(text.contains("\"read\"") && text.contains("\"http\"") && !text.contains("\"write\""), "{text}");
    assert_eq!(from_json(&text).expect("reads back"), some);
    // A grant this release doesn't know is refused, not dropped.
    let changed = text.replacen("\"read\"", "\"exec\"", 1);
    assert!(from_json(&changed).is_err(), "an unknown grant was read");
    // A node kind the file names that isn't a component is still refused by its word.
    let wrong = none.replacen("\"component\"", "\"wasm\"", 1);
    assert!(from_json(&wrong).expect_err("refused").to_string().contains("node kind"));
}

/// An older build reads a file with a component as an unknown node kind and refuses it, so no file version is needed (a version that
/// can't be read is refused too, but the kind already is): the file is written as version 1, as it would be without the component.
#[test]
fn a_site_with_a_component_is_version_1_and_a_site_with_services_is_still_version_2() {
    let site = site_of(slug_maker(grants(&["orders"], &[], &[])));
    assert_eq!(file_version(&site), 1);
    assert!(to_json(&site).expect("saves").contains("\"version\": 1"));
    let mut split = backend_with(slug_maker(Grants::default()));
    split.services = vec![Service { id: "web".into(), collections: vec!["orders".into(), "notes".into()], flows: vec!["slugify".into()] }];
    assert_eq!(file_version(&site_with(split)), 2);
}

#[test]
fn files_without_components_are_written_byte_for_byte_as_before() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples");
    let mut seen = 0;
    for entry in std::fs::read_dir(&dir).expect("the examples") {
        let folder = entry.expect("an entry").path();
        for file in std::fs::read_dir(&folder).expect("a folder").flatten().map(|f| f.path()) {
            if file.extension().is_some_and(|e| e == "webcraft") {
                let original = std::fs::read_to_string(&file).expect("reads");
                let site = from_json(&original).expect("opens");
                assert_eq!(to_json(&site).expect("saves"), original, "{} is not written as it was", file.display());
                assert!(!original.contains("component") && !original.contains("grants"));
                seen += 1;
            }
        }
    }
    assert!(seen >= 4, "the examples were found ({seen})");
}

/// An address a page or a name may lead to is only the internet's: never this machine, its network, or a cloud's own.
#[test]
fn an_address_of_this_machine_or_its_network_is_not_public() {
    for ip in ["93.184.215.14", "100.63.0.1", "172.32.0.1", "2606:2800:21f::1", "::ffff:8.8.8.8"] {
        assert!(webcraft_model::is_public(ip.parse().expect("an address")), "{ip}");
    }
    for ip in [
        "127.0.0.1",
        "10.1.2.3",
        "172.16.0.1",
        "192.168.1.1",
        "169.254.169.254",
        "100.64.0.1",
        "0.0.0.0",
        "198.18.0.1",
        "192.0.0.8",
        "203.0.113.5",
        "224.0.0.1",
        "255.255.255.255",
        "::1",
        "::",
        "fc00::1",
        "fe80::1",
        "ff02::1",
        "::ffff:127.0.0.1",
        "2001:db8::1",
        "2002:7f00:1::",
        "64:ff9b::7f00:1",
    ] {
        assert!(!webcraft_model::is_public(ip.parse().expect("an address")), "{ip}");
    }
}
