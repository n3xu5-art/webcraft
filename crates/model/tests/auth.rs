//! WC-24a: sign-in and roles in the model (`docs/design.md` §20). Each rule of `backend_ok` that concerns providers, roles and
//! `access` is shown refused, with its sentence, and its allowed shape beside it; a file without sign-in is written exactly as it
//! was. `docs/examples/wc24a/members.webcraft` is the example site (a members-only page, a flow for `signedIn`, one for the role
//! `editor`); to rewrite it after a deliberate change, run `WEBCRAFT_BLESS=1 cargo test -p webcraft-model --test auth` and read
//! the diff.

use std::path::PathBuf;

use webcraft_model::file::{FileError, from_json, to_json};
use webcraft_model::{
    Access, Backend, Collection, Element, Every, Field, FieldKind, Flow, Input, Literal, Method, N3XU5_ISSUER, Node, NodeKind, Page, Port, Provider,
    ProviderKind, Response, SignUp, Site, Tag, Trigger, assignable, backend_ok, checkable, issuer_ok, literal_ok, output_kind, request_fields,
    trigger_fields,
};

fn text(max: u32) -> FieldKind {
    FieldKind::Text { max }
}

fn provider(id: &str, kind: ProviderKind) -> Provider {
    Provider { id: id.into(), kind, label: format!("Sign in with {id}") }
}

fn open_id(issuer: &str) -> ProviderKind {
    ProviderKind::OpenId { issuer: issuer.into() }
}

fn page(slug: &str, access: Access) -> Page {
    let body = vec![Element::new(Tag::Main, "Content").with_children(vec![Element::new(Tag::Heading(1), "Title").with_text(slug)])];
    Page { slug: slug.into(), title: slug.into(), body, code: None, access, inputs: Vec::new(), item: None, feed: None }
}

fn base(backend: Backend, pages: Vec<Page>) -> Site {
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
        name: "Members".into(),
        lang: "en".into(),
        pages,
        breakpoints: vec![],
        tokens: vec![],
        theme: webcraft_model::Theme::default(),
    }
}

fn request(id: &str, access: Access) -> Flow {
    Flow {
        id: id.into(),
        trigger: Trigger::Request { method: Method::Get, path: format!("/api/{id}"), fields: vec![] },
        start: None,
        nodes: vec![],
        access,
    }
}

fn refused(site: &Site) -> String {
    backend_ok(site).expect_err("refused").to_string()
}

/// A backend with one provider, the role `editor`, and these flows.
fn with(flows: Vec<Flow>) -> Site {
    base(
        Backend { auth: vec![provider("n3xu5", ProviderKind::N3xu5)], roles: vec!["editor".into()], flows, ..Default::default() },
        vec![page("index", Access::Anyone)],
    )
}

// ---- the example -----------------------------------------------------------------------------------------------------------

/// The example: a members-only page, a flow for anyone signed in, and one for the role `editor` that stores who wrote the post.
fn members() -> Site {
    let me = Flow {
        id: "me".into(),
        trigger: Trigger::Request { method: Method::Get, path: "/api/me".into(), fields: vec![] },
        start: Some("respond".into()),
        nodes: vec![
            Node::new("respond", NodeKind::Respond { response: Response::Json { fields: vec![Field::new("person", FieldKind::Person).required()] } })
                .with_input("person", Input::wire("trigger", "person.id")),
        ],
        access: Access::SignedIn,
    };
    let write = Flow {
        id: "write".into(),
        trigger: Trigger::Request { method: Method::Post, path: "/api/posts".into(), fields: vec![Field::new("title", text(100)).required()] },
        start: Some("store".into()),
        nodes: vec![
            Node::new("store", NodeKind::Store { collection: "posts".into() })
                .with_input("title", Input::wire("trigger", "title"))
                .with_input("author", Input::wire("trigger", "person.id"))
                .then(Port::Next, "respond"),
            Node::new(
                "respond",
                NodeKind::Respond {
                    response: Response::Json { fields: vec![Field::new("post", FieldKind::Ref { collection: "posts".into() }).required()] },
                },
            )
            .with_input("post", Input::wire("store", "id")),
        ],
        access: Access::Role { name: "editor".into() },
    };
    let backend = Backend {
        collections: vec![Collection {
            name: "posts".into(),
            fields: vec![Field::new("title", text(100)).required(), Field::new("author", FieldKind::Person).required()],
            shown_to: None,
        }],
        flows: vec![me, write],
        auth: vec![provider("n3xu5", ProviderKind::N3xu5), provider("github", ProviderKind::Github)],
        roles: vec!["editor".into()],
        ..Default::default()
    };
    base(backend, vec![page("index", Access::Anyone), page("members", Access::SignedIn)])
}

#[test]
fn the_example_site_is_valid_and_is_its_file() {
    let site = members();
    backend_ok(&site).expect("the example is valid");
    let text = to_json(&site).expect("saves");
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/wc24a/members.webcraft");
    if std::env::var_os("WEBCRAFT_BLESS").is_some() {
        std::fs::write(&path, &text).expect("writes");
    }
    let file = std::fs::read_to_string(&path).expect("the example file; bless with WEBCRAFT_BLESS=1");
    assert_eq!(file, text, "the example differs from what the test builds; bless it and read the diff");
    assert_eq!(from_json(&file).expect("opens"), site);
}

// ---- files without sign-in are as they were -------------------------------------------------------------------------------

#[test]
fn a_site_without_sign_in_is_written_with_none_of_its_words() {
    let flow = request("hello", Access::Anyone);
    let site = base(
        Backend {
            collections: vec![Collection { name: "notes".into(), fields: vec![Field::new("body", text(10))], shown_to: None }],
            flows: vec![flow],
            ..Default::default()
        },
        vec![page("index", Access::Anyone)],
    );
    let written = to_json(&site).expect("saves");
    for word in ["auth", "roles", "access", "person"] {
        assert!(!written.contains(word), "{word} is written in a file that doesn't use it:\n{written}");
    }
    assert_eq!(to_json(&from_json(&written).expect("opens")).expect("saves"), written);
    assert!(Backend::default().is_empty());
}

#[test]
fn the_files_written_before_sign_in_still_open_and_are_written_byte_for_byte() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/wc13b1/contact.webcraft");
    let file = std::fs::read_to_string(path).expect("the older example");
    let site = from_json(&file).expect("opens");
    assert!(site.backend.auth.is_empty() && site.backend.roles.is_empty());
    assert!(site.pages.iter().all(|p| p.access == Access::Anyone) && site.backend.flows.iter().all(|f| f.access == Access::Anyone));
    assert_eq!(to_json(&site).expect("saves"), file);
}

#[test]
fn a_sign_in_site_round_trips() {
    let site = members();
    let written = to_json(&site).expect("saves");
    assert_eq!(from_json(&written).expect("opens"), site);
    assert!(written.contains("\"signedIn\"") && written.contains("\"role\"") && written.contains("\"n3xu5\"") && written.contains("\"person\""));
}

// ---- providers -------------------------------------------------------------------------------------------------------------

#[test]
fn provider_ids_are_names_and_unique_and_at_most_eight() {
    let ok = |n: usize| {
        base(
            Backend { auth: (0..n).map(|i| provider(&format!("p{i}"), ProviderKind::Google)).collect(), ..Default::default() },
            vec![page("index", Access::Anyone)],
        )
    };
    assert_eq!(backend_ok(&ok(8)), Ok(()));
    assert!(refused(&ok(9)).contains("at most 8 sign-in providers"));
    let twice = base(
        Backend { auth: vec![provider("a", ProviderKind::Google), provider("a", ProviderKind::Github)], ..Default::default() },
        vec![page("index", Access::Anyone)],
    );
    assert!(refused(&twice).contains("two providers are called \"a\""));
    let mut bad = ok(1);
    bad.backend.auth[0].id = "Bad Id".into();
    assert!(refused(&bad).contains("provider id"), "{}", refused(&bad));
}

#[test]
fn a_label_is_one_line_of_one_to_eighty_characters() {
    let with_label = |label: &str| {
        let mut site = with(vec![]);
        site.backend.auth[0].label = label.into();
        site
    };
    assert_eq!(backend_ok(&with_label("Sign in with n3xu5")), Ok(()));
    assert_eq!(backend_ok(&with_label(&"x".repeat(80))), Ok(()));
    for bad in ["", "   ", &"x".repeat(81), "two\nlines", "tab\there"] {
        assert!(refused(&with_label(bad)).contains("label is one line of plain text, 1 to 80"), "{bad:?}");
    }
}

#[test]
fn an_open_id_issuer_is_an_https_address_with_a_host_and_nothing_else() {
    for good in [
        "https://id.example.org",
        "https://id.example.org/",
        "https://id.example.org/realms/main",
        "https://id.example.org:8443/realms/main",
        "https://login.example-corp.com",
    ] {
        assert_eq!(issuer_ok(good), Ok(()), "{good}");
        let mut site = with(vec![]);
        site.backend.auth.push(provider("corp", open_id(good)));
        assert_eq!(backend_ok(&site), Ok(()), "{good}");
    }
    for bad in [
        "http://id.example.org",
        "id.example.org",
        "https://",
        "https:///path",
        "https://user@id.example.org",
        "https://user:pass@id.example.org",
        "https://id.example.org?x=1",
        "https://id.example.org/#frag",
        "https://id.example.org/a b",
        "https://id.example.org:port",
        "https://id.example.org:",
        "https://.example.org",
        "https://id.example.org\\evil",
        "ftp://id.example.org",
        "javascript:alert(1)",
    ] {
        assert!(issuer_ok(bad).is_err(), "{bad} was accepted");
        let mut site = with(vec![]);
        site.backend.auth.push(provider("corp", open_id(bad)));
        let why = refused(&site);
        assert!(why.contains("issuer"), "{bad}: {why}");
    }
    let long = format!("https://example.org/{}", "a".repeat(512));
    assert!(issuer_ok(&long).unwrap_err().contains("at most 512"));
    let longest = format!("https://example.org/{}", "a".repeat(512 - "https://example.org/".len()));
    assert_eq!(issuer_ok(&longest), Ok(()));
}

#[test]
fn n3xu5_google_and_github_take_no_issuer_and_n3xu5s_is_one_constant() {
    for kind in ["n3xu5", "google", "github"] {
        let text = to_json(&with(vec![]))
            .expect("saves")
            .replace("\"type\": \"n3xu5\"", &format!("\"type\": \"{kind}\",\n        \"issuer\": \"https://x.example\""));
        assert!(
            matches!(&from_json(&text), Err(FileError::BadBackend(why)) if why.contains("takes a setting it doesn't have")),
            "{kind} took an issuer"
        );
    }
    assert_eq!(provider("a", ProviderKind::N3xu5).issuer(), Some(N3XU5_ISSUER));
    assert_eq!(N3XU5_ISSUER, "https://sso.n3xu5.art");
    assert_eq!(provider("a", ProviderKind::Github).issuer(), None);
    assert_eq!(provider("a", open_id("https://id.example.org")).issuer(), Some("https://id.example.org"));
}

#[test]
fn a_provider_kind_this_release_does_not_know_is_said_so() {
    let text = to_json(&with(vec![])).expect("saves").replace("\"n3xu5\"", "\"carrierPigeon\"");
    match from_json(&text) {
        Err(FileError::BadBackend(why)) => assert!(why.contains("provider kind") && why.contains("carrierPigeon"), "{why}"),
        other => panic!("{other:?}"),
    }
    // A known one is not mistaken for a node kind, nor a node kind for a provider's.
    assert!(from_json(&to_json(&members()).expect("saves")).is_ok());
}

// ---- roles -----------------------------------------------------------------------------------------------------------------

#[test]
fn roles_are_names_and_unique_and_at_most_thirty_two() {
    let roles = |names: Vec<String>| base(Backend { roles: names, ..Default::default() }, vec![page("index", Access::Anyone)]);
    assert_eq!(backend_ok(&roles((0..32).map(|i| format!("r{i}")).collect())), Ok(()));
    assert!(refused(&roles((0..33).map(|i| format!("r{i}")).collect())).contains("at most 32 roles"));
    assert!(refused(&roles(vec!["a".into(), "a".into()])).contains("two roles are called \"a\""));
    assert!(refused(&roles(vec!["Not A Name".into()])).contains("role name"));
    assert!(refused(&roles(vec![String::new()])).contains("role name"));
}

// ---- access ----------------------------------------------------------------------------------------------------------------

#[test]
fn an_access_naming_a_role_names_one_that_exists() {
    assert_eq!(backend_ok(&with(vec![request("a", Access::Role { name: "editor".into() })])), Ok(()));
    let why = refused(&with(vec![request("a", Access::Role { name: "ghost".into() })]));
    assert!(why.contains("the role \"ghost\" isn't one of the site's roles") && why.contains("flow a"), "{why}");
    let mut site = with(vec![]);
    site.pages[0].access = Access::Role { name: "ghost".into() };
    let why = refused(&site);
    assert!(why.contains("the role \"ghost\"") && why.contains("page"), "{why}");
    site.pages[0].access = Access::Role { name: "editor".into() };
    assert_eq!(backend_ok(&site), Ok(()));
}

#[test]
fn an_access_other_than_anyone_needs_a_provider() {
    for access in [Access::SignedIn, Access::Role { name: "editor".into() }] {
        let mut site = with(vec![request("a", access.clone())]);
        site.backend.auth.clear();
        assert!(refused(&site).contains("no way to sign in"), "{access:?}");
        let mut site = with(vec![]);
        site.backend.auth.clear();
        site.pages[0].access = access.clone();
        assert!(refused(&site).contains("no way to sign in"), "{access:?}");
    }
    let mut anyone = with(vec![request("a", Access::Anyone)]);
    anyone.backend.auth.clear();
    assert_eq!(backend_ok(&anyone), Ok(()));
}

#[test]
fn a_flow_started_by_a_schedule_or_a_message_is_for_anyone() {
    let scheduled = |access| Flow { trigger: Trigger::Schedule { every: Every::Day }, ..request("job", access) };
    let message = |access| Flow { trigger: Trigger::Message { name: "ping".into(), fields: vec![] }, ..request("job", access) };
    for make in [&scheduled as &dyn Fn(Access) -> Flow, &message] {
        assert_eq!(backend_ok(&with(vec![make(Access::Anyone)])), Ok(()));
        for access in [Access::SignedIn, Access::Role { name: "editor".into() }] {
            let why = refused(&with(vec![make(access)]));
            assert!(why.contains("a schedule or a message starts is for anyone"), "{why}");
        }
    }
    // A form or a request may be restricted.
    assert_eq!(backend_ok(&with(vec![Flow { trigger: Trigger::Form, ..request("f", Access::SignedIn) }])), Ok(()));
    assert_eq!(backend_ok(&with(vec![request("r", Access::SignedIn)])), Ok(()));
}

// ---- reserved paths --------------------------------------------------------------------------------------------------------

#[test]
fn page_slugs_form_actions_and_request_paths_may_not_be_webcrafts_own() {
    for slug in ["_webcraft", "_webcraft/x", "_webcraft_x_is_fine"] {
        let mut site = with(vec![]);
        site.pages.push(page(slug, Access::Anyone));
        let result = backend_ok(&site);
        if slug == "_webcraft_x_is_fine" {
            assert_eq!(result, Ok(()));
        } else {
            assert!(result.expect_err("refused").why.contains("WebCraft's own"), "{slug}");
        }
    }
    for path in ["/_webcraft/auth/sign-in", "/_webcraft", "/_webcraft/"] {
        let flow = Flow { trigger: Trigger::Request { method: Method::Get, path: path.into(), fields: vec![] }, ..request("r", Access::Anyone) };
        assert!(refused(&with(vec![flow])).contains("WebCraft's own"), "{path}");
        let form = Element::new(Tag::Form { action: path.into(), flow: None }, "Form");
        let mut site = with(vec![]);
        site.pages[0].body = vec![Element::new(Tag::Main, "Content").with_children(vec![form])];
        assert!(refused(&site).contains("WebCraft's own"), "{path}");
    }
    for fine in ["/_webcrafty", "/webcraft", "/api/_webcraft"] {
        let flow = Flow { trigger: Trigger::Request { method: Method::Get, path: fine.into(), fields: vec![] }, ..request("r", Access::Anyone) };
        assert_eq!(backend_ok(&with(vec![flow])), Ok(()), "{fine}");
    }
}

// ---- trigger fields --------------------------------------------------------------------------------------------------------

#[test]
fn trigger_fields_give_the_person_only_when_access_is_not_anyone() {
    let site = members();
    let write = site.backend.flow("write").expect("flow");
    let names = |flow: &Flow| trigger_fields(&site, flow).expect("fields").into_iter().map(|f| f.name).collect::<Vec<_>>();
    assert_eq!(names(write), ["title", "person.id", "person.name", "person.roles", "time.now", "time.today"]);
    let fields = trigger_fields(&site, write).expect("fields");
    assert_eq!(fields[1], Field::new("person.id", FieldKind::Person).required());
    assert!(!fields[2].required && matches!(fields[2].kind, FieldKind::Text { .. }));
    assert_eq!(fields[3].kind, FieldKind::List { of: Box::new(text(32)) });
    assert!(fields[3].required);
    // What the request carries is without them, so the exported schema and `serve`'s check don't ask for what no request sends.
    assert_eq!(request_fields(&site, write).expect("fields").len(), 1);
    // Without access, none.
    let mut open = site.clone();
    open.backend.flows[1].access = Access::Anyone;
    assert_eq!(names(&open.backend.flows[1]), ["title", "time.now", "time.today"]);
    assert_eq!(output_kind(&site, write, "trigger", "person.id"), Some(FieldKind::Person));
    assert_eq!(output_kind(&open, &open.backend.flows[1], "trigger", "person.id"), None);
}

#[test]
fn a_wire_from_a_person_field_needs_a_flow_that_is_not_for_anyone() {
    let mut site = members();
    backend_ok(&site).expect("valid");
    site.backend.flows[1].access = Access::Anyone;
    assert!(refused(&site).contains("person.id"), "{}", refused(&site));
}

// ---- the person kind -------------------------------------------------------------------------------------------------------

#[test]
fn a_person_is_an_opaque_id_stored_as_text() {
    let person = FieldKind::Person;
    assert!(assignable(&person, &person));
    assert!(assignable(&person, &text(43)) && assignable(&person, &text(100)));
    assert!(!assignable(&person, &text(42)));
    assert!(!assignable(&text(100), &person), "only a person's id is a person");
    assert!(!assignable(&FieldKind::Email, &person));
    assert!(checkable(&text(100), &person) && checkable(&person, &person));
    assert!(literal_ok(&person, &Literal::Text("abc".into())).is_err(), "a person is never written as a literal");
    let mut site = with(vec![]);
    site.backend.collections.push(Collection {
        name: "log".into(),
        fields: vec![Field::new("who", FieldKind::List { of: Box::new(person.clone()) })],
        shown_to: None,
    });
    assert_eq!(backend_ok(&site), Ok(()));
    assert!(webcraft_model::FIELD_KINDS.contains(&"person"));
    let written = serde_json::to_string(&person).expect("json");
    assert_eq!(written, "{\"type\":\"person\"}");
}

#[test]
fn a_value_of_a_person_kind_is_refused_as_a_literal_in_a_flow() {
    let mut site = members();
    site.backend.flows[0].nodes.push(Node::new(
        "who",
        NodeKind::Value { source: webcraft_model::ValueSource::Literal { kind: FieldKind::Person, value: Literal::Text("x".into()) } },
    ));
    assert!(refused(&site).contains("person"), "{}", refused(&site));
}

// ---- the operator's signed files (WC-25c) ----------------------------------------------------------------------------------

#[test]
fn canary_and_mirrors_are_reserved_as_slugs_actions_and_paths() {
    for slug in ["canary.txt", "mirrors.txt", "/canary.txt"] {
        let mut site = with(vec![]);
        site.pages.push(page(slug, Access::Anyone));
        let why = backend_ok(&site).expect_err("refused").why;
        assert!(why.contains("WebCraft's own") && why.contains("canary.txt and mirrors.txt"), "{slug}: {why}");
    }
    for path in ["/canary.txt", "/mirrors.txt", "canary.txt"] {
        let flow = Flow { trigger: Trigger::Request { method: Method::Get, path: path.into(), fields: vec![] }, ..request("r", Access::Anyone) };
        assert!(refused(&with(vec![flow])).contains("WebCraft's own"), "{path}");
        let form = Element::new(Tag::Form { action: path.into(), flow: None }, "Form");
        let mut site = with(vec![]);
        site.pages[0].body = vec![Element::new(Tag::Main, "Content").with_children(vec![form])];
        assert!(refused(&site).contains("WebCraft's own"), "{path}");
    }
    // Names that only look like them stay free.
    for fine in ["/canary", "/canary-txt", "/mirrors.txt.html", "/canary.txt/x", "/old/canary.txt", "/canary.text"] {
        let flow = Flow { trigger: Trigger::Request { method: Method::Get, path: fine.into(), fields: vec![] }, ..request("r", Access::Anyone) };
        assert_eq!(backend_ok(&with(vec![flow])), Ok(()), "{fine}");
    }
    for fine in ["canary", "mirrors", "canary-txt"] {
        let mut site = with(vec![]);
        site.pages.push(page(fine, Access::Anyone));
        assert_eq!(backend_ok(&site), Ok(()), "{fine}");
    }
}

// ---- local accounts (WC-25d) ------------------------------------------------------------------------------------------------

fn local(sign_up: SignUp) -> ProviderKind {
    ProviderKind::Local { sign_up }
}

#[test]
fn a_local_provider_round_trips_defaults_to_closed_and_takes_only_sign_up() {
    let mut site = with(vec![]);
    site.backend.auth = vec![provider("here", local(SignUp::Invite))];
    assert_eq!(backend_ok(&site), Ok(()));
    let text = to_json(&site).expect("saves");
    assert!(text.contains("\"type\": \"local\"") && text.contains("\"signUp\": \"invite\""), "{text}");
    assert_eq!(from_json(&text).expect("opens"), site);
    // Without `signUp` it is closed: only the operator's codes make accounts.
    let bare: String = text.lines().filter(|l| !l.contains("\"signUp\"")).collect::<Vec<_>>().join("\n").replace("\"local\",\n", "\"local\"\n");
    let opened = from_json(&bare).expect("opens without signUp");
    assert_eq!(opened.backend.auth[0].kind, local(SignUp::Closed), "{bare}");
    // An issuer, or any other setting, is refused when the file is read.
    let issuer = text.replace("\"signUp\": \"invite\"", "\"signUp\": \"invite\",\n        \"issuer\": \"https://x.example\"");
    assert!(matches!(&from_json(&issuer), Err(FileError::BadBackend(why)) if why.contains("local one has signUp")), "{issuer}");
    assert!(provider("here", local(SignUp::Open)).is_local());
    assert_eq!(provider("here", local(SignUp::Open)).issuer(), None);
}

#[test]
fn a_site_has_at_most_one_local_provider() {
    let mut site = with(vec![]);
    site.backend.auth = vec![provider("here", local(SignUp::Open)), provider("there", local(SignUp::Closed))];
    assert!(refused(&site).contains("at most one provider of local accounts"));
    site.backend.auth = vec![provider("here", local(SignUp::Open)), provider("n3xu5", ProviderKind::N3xu5)];
    assert_eq!(backend_ok(&site), Ok(()), "a local provider beside another kind is fine");
}
