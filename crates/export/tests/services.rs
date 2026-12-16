//! WC-26a: what a site split into services is written as (`docs/design.md` §22): `asyncapi.json` for its messages, and for each service
//! its own `services/<id>/openapi.json` and `services/<id>/migrations/0001_init.sql`, beside the whole-site files that stay as they
//! are. The example is `docs/examples/wc26a/shop.webcraft` (`web`, `orders` and `mail`). To update the golden folder after a deliberate
//! change, run `WEBCRAFT_BLESS=1 cargo test -p webcraft-export --test services` and read the diff before committing.

use std::path::PathBuf;

use webcraft_export::backend::{asyncapi, files};
use webcraft_export::targets::{Target, export_target};
use webcraft_export::{ExportError, Problem, check, export};
use webcraft_model::file::from_json;
use webcraft_model::{Backend, Site};

fn example() -> Site {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/wc26a/shop.webcraft");
    from_json(&std::fs::read_to_string(path).expect("the example")).expect("opens")
}

fn golden(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/services").join(name)
}

const WHOLE_SITE: [&str; 4] = ["openapi.json", "schemas/orders.schema.json", "migrations/0001_init.sql", "asyncapi.json"];
const PER_SERVICE: [&str; 6] = [
    "services/web/openapi.json",
    "services/web/migrations/0001_init.sql",
    "services/orders/openapi.json",
    "services/orders/migrations/0001_init.sql",
    "services/mail/openapi.json",
    "services/mail/migrations/0001_init.sql",
];

const DEPLOY: [&str; 4] = ["deploy/Containerfile", "deploy/compose.yaml", "deploy/.env.example", "deploy/README.md"];

#[test]
fn the_shop_is_written_as_its_golden_files() {
    let bless = std::env::var_os("WEBCRAFT_BLESS").is_some();
    let written = files(&example());
    let paths: Vec<&str> = written.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, WHOLE_SITE.iter().chain(PER_SERVICE.iter()).chain(DEPLOY.iter()).copied().collect::<Vec<_>>());
    for f in written.iter().filter(|f| !f.path.starts_with("deploy/")) {
        // (`deploy/` has its own golden files, in `tests/containers.rs`: they name the commit the build came from.)
        let path = golden(&f.path);
        if bless {
            std::fs::create_dir_all(path.parent().expect("a folder")).expect("makes the folder");
            std::fs::write(&path, &f.contents).expect("writes");
            continue;
        }
        let want = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}; bless with WEBCRAFT_BLESS=1", path.display()));
        assert_eq!(f.contents, want, "{} differs from its golden file", f.path);
    }
}

#[test]
fn the_asyncapi_document_has_a_channel_per_message_and_a_send_and_a_receive() {
    let doc = asyncapi(&example()).expect("the shop has messages");
    assert_eq!(doc["asyncapi"], "3.0.0");
    assert_eq!(doc["info"]["title"], "Shop");
    let channels: Vec<&str> = doc["channels"].as_object().expect("channels").keys().map(String::as_str).collect();
    assert_eq!(channels, ["order_placed", "order_stored"]);
    let ops = doc["operations"].as_object().expect("operations");
    let action = |id: &str| ops[id]["action"].as_str().unwrap_or_default().to_owned();
    assert_eq!(action("web_sends_order_placed"), "send");
    assert_eq!(action("orders_takes_order_placed"), "receive");
    assert_eq!(action("orders_sends_order_stored"), "send");
    assert_eq!(action("mail_takes_order_stored"), "receive");
    assert_eq!(ops.len(), 4);
    assert_eq!(ops["mail_takes_order_stored"]["channel"]["$ref"], "#/channels/order_stored");
    // The payload is the schema the OpenAPI writes for the same fields.
    let payload = &doc["channels"]["order_placed"]["messages"]["order_placed"]["payload"];
    assert_eq!(payload["required"], serde_json::json!(["item", "email"]));
    assert_eq!(payload["properties"]["email"]["format"], "email");
    assert_eq!(payload["additionalProperties"], false);
}

#[test]
fn each_service_has_its_own_requests_and_its_own_tables() {
    let out = files(&example());
    let text = |path: &str| out.iter().find(|f| f.path == path).unwrap_or_else(|| panic!("{path}")).contents.clone();
    let web: serde_json::Value = serde_json::from_str(&text("services/web/openapi.json")).expect("json");
    assert_eq!(web["paths"].as_object().expect("paths").keys().collect::<Vec<_>>(), ["/order"]);
    assert!(web["components"]["schemas"].as_object().expect("schemas").is_empty(), "web owns no collection");
    let orders: serde_json::Value = serde_json::from_str(&text("services/orders/openapi.json")).expect("json");
    assert!(orders["paths"].as_object().expect("paths").is_empty(), "a message trigger is not HTTP");
    assert!(orders["components"]["schemas"].get("orders").is_some());
    assert!(text("services/orders/migrations/0001_init.sql").contains("CREATE TABLE \"orders\""));
    assert!(!text("services/web/migrations/0001_init.sql").contains("CREATE TABLE"));
    assert!(!text("services/mail/migrations/0001_init.sql").contains("CREATE TABLE"));
    // The whole site's files stay as they are: every collection, every request.
    assert!(text("migrations/0001_init.sql").contains("CREATE TABLE \"orders\""));
    assert!(text("openapi.json").contains("\"/order\""));
}

#[test]
fn a_reference_to_another_services_collection_is_a_plain_id_in_a_services_migration() {
    let mut site = example();
    site.backend.collections.push(webcraft_model::Collection {
        name: "receipts".into(),
        fields: vec![webcraft_model::Field::new("order", webcraft_model::FieldKind::Ref { collection: "orders".into() })],
        shown_to: None,
    });
    site.backend.services[2].collections.push("receipts".into());
    webcraft_model::backend_ok(&site).expect("valid");
    let out = files(&site);
    let mail = &out.iter().find(|f| f.path == "services/mail/migrations/0001_init.sql").expect("mail's migration").contents;
    assert!(mail.contains("CREATE TABLE \"receipts\"") && !mail.contains("REFERENCES"), "{mail}");
    let whole = &out.iter().find(|f| f.path == "migrations/0001_init.sql").expect("the migration").contents;
    assert!(whole.contains("REFERENCES \"orders\""), "{whole}");
}

#[test]
fn a_site_without_services_writes_nothing_new() {
    let mut site = example();
    site.backend.services.clear();
    site.backend.front = None;
    let paths: Vec<String> = files(&site).into_iter().map(|f| f.path).collect();
    assert!(paths.iter().all(|p| !p.starts_with("services/")), "{paths:?}");
    // It still has messages, so the AsyncAPI document is written: one service, called site.
    assert!(paths.contains(&"asyncapi.json".to_owned()));
    let doc = asyncapi(&site).expect("messages");
    assert!(doc["operations"].get("site_sends_order_placed").is_some() && doc["operations"].get("site_takes_order_placed").is_some());
    // And a site with no message at all writes no AsyncAPI.
    let mut none = example();
    none.backend.flows.retain(|f| f.id == "send_receipt");
    none.backend.flows[0].trigger = webcraft_model::Trigger::Schedule { every: webcraft_model::Every::Day };
    none.backend.services.clear();
    none.backend.front = None;
    none.backend.collections.clear();
    for page in &mut none.pages {
        page.body.clear();
    }
    assert!(asyncapi(&none).is_none());
    assert!(files(&none).iter().all(|f| f.path != "asyncapi.json"));
    assert!(files(&Site { backend: Backend::default(), ..example() }).is_empty());
}

#[test]
fn export_writes_them_beside_the_pages_in_every_target() {
    let site = example();
    let plain = export(&site).expect("exports");
    let paths: Vec<&str> = plain.iter().map(|f| f.path.as_str()).collect();
    for name in WHOLE_SITE.iter().chain(PER_SERVICE.iter()) {
        assert!(paths.contains(name), "{name} in {paths:?}");
    }
    for target in Target::ALL {
        let out = export_target(&site, target).expect("exports");
        for name in ["asyncapi.json", "services/orders/openapi.json"] {
            assert!(out.iter().any(|f| f.path.ends_with(name)), "{target:?} writes {name}");
        }
    }
    let eleventy = export_target(&site, Target::Eleventy).expect("exports");
    let config = &eleventy.iter().find(|f| f.path == "eleventy.config.mjs").expect("a config").contents;
    for name in ["asyncapi.json", "services"] {
        assert!(config.contains(&format!("addPassthroughCopy(\"{name}\")")), "{config}");
    }
}

#[test]
fn a_message_no_flow_takes_is_a_problem_and_export_refuses_it() {
    let mut site = example();
    assert!(!check(&site).iter().any(|p| matches!(p, Problem::MessageNotTaken { .. })));
    // A message nobody takes has no fields to wire, so the send is left with nothing wired.
    site.backend.flows[0].nodes[0].kind = webcraft_model::NodeKind::Send { message: "order_lost".into() };
    site.backend.flows[0].nodes[0].inputs.clear();
    let problems: Vec<_> = check(&site).into_iter().filter(|p| matches!(p, Problem::MessageNotTaken { .. })).collect();
    assert_eq!(problems, vec![Problem::MessageNotTaken { flow: "place_order".into(), node: "placed".into(), message: "order_lost".into() }]);
    assert_eq!(
        problems[0].to_string(),
        "the node \"placed\" of the flow \"place_order\" sends the message \"order_lost\", which no flow takes; the site can't be published until a flow is triggered by it"
    );
    match export(&site) {
        Err(ExportError::Backend(why)) => assert!(why.to_string().contains("sends the message \"order_lost\", which no flow takes"), "{why}"),
        other => panic!("not refused: {other:?}"),
    }
    for target in Target::ALL {
        assert!(matches!(export_target(&site, target), Err(ExportError::Backend(_))), "{target:?}");
    }
}
