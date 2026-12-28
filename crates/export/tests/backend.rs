//! WC-13b1: what a site's backend is written as (`docs/design.md` §18.5): `openapi.json`, one JSON Schema per collection and the
//! first SQL migration, beside the pages and only when the site has a backend. The example is `docs/examples/wc13b1/contact.webcraft`
//! (a contact form flow: Validate, Store, Notify, Respond). To update the golden folder after a deliberate change, run
//! `WEBCRAFT_BLESS=1 cargo test -p webcraft-export --test backend` and read the diff before committing.

use std::path::PathBuf;

use webcraft_export::backend::{files, migration, openapi};
use webcraft_export::targets::{Target, export_target};
use webcraft_export::{ExportError, export};
use webcraft_model::file::from_json;
use webcraft_model::{Collection, Field, FieldKind, Flow, Method, Node, NodeKind, Response, Site, Trigger};

fn example() -> Site {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/wc13b1/contact.webcraft");
    from_json(&std::fs::read_to_string(path).expect("the example")).expect("opens")
}

fn golden(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/backend").join(name)
}

#[test]
fn the_example_is_written_as_its_golden_files() {
    let bless = std::env::var_os("WEBCRAFT_BLESS").is_some();
    let written = files(&example());
    let paths: Vec<&str> = written.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["openapi.json", "schemas/messages.schema.json", "migrations/0001_init.sql"]);
    for f in &written {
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
fn export_writes_the_files_beside_the_pages_in_every_target() {
    let site = example();
    let plain = export(&site).expect("exports");
    let paths: Vec<&str> = plain.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(
        paths,
        ["index.html", "thanks.html", "style.css", "openapi.json", "schemas/messages.schema.json", "migrations/0001_init.sql"],
        "the pages, the stylesheet, then the backend"
    );
    for target in Target::ALL {
        let out = export_target(&site, target).expect("exports");
        for name in ["openapi.json", "schemas/messages.schema.json", "migrations/0001_init.sql"] {
            assert!(out.iter().any(|f| f.path.ends_with(name)), "{target:?} writes {name}: {:?}", out.iter().map(|f| &f.path).collect::<Vec<_>>());
        }
    }
    let eleventy = export_target(&site, Target::Eleventy).expect("exports");
    let config = &eleventy.iter().find(|f| f.path == "eleventy.config.mjs").expect("a config").contents;
    for name in ["openapi.json", "schemas", "migrations"] {
        assert!(config.contains(&format!("addPassthroughCopy(\"{name}\")")), "{config}");
    }
}

#[test]
fn a_site_without_a_backend_writes_exactly_what_it_did() {
    let mut site = example();
    site.backend = Default::default();
    // The form no longer names a flow.
    for page in &mut site.pages {
        page.body.clear();
    }
    let out = export(&site).expect("exports");
    let paths: Vec<&str> = out.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["index.html", "thanks.html", "style.css"]);
    assert!(files(&site).is_empty());
}

#[test]
fn a_backend_a_file_would_refuse_is_not_exported() {
    let mut site = example();
    site.backend.collections[0].name = "Bad Name".into();
    assert!(matches!(export(&site), Err(ExportError::Backend(_))));
}

#[test]
fn the_openapi_document_has_a_path_for_each_http_trigger_and_none_for_the_rest() {
    let mut site = example();
    let fields =
        vec![Field::new("q", FieldKind::Text { max: 50 }).required(), Field::new("n", FieldKind::Number { min: None, max: None, whole: true })];
    let search = Flow {
        id: "search".into(),
        trigger: Trigger::Request { method: Method::Get, path: "/api/search".into(), fields: fields.clone() },
        start: Some("answer".into()),
        nodes: vec![Node::new("answer", NodeKind::Respond { response: Response::Json { fields: vec![Field::new("ok", FieldKind::Bool)] } })],
        access: Default::default(),
    };
    let add = Flow {
        id: "add".into(),
        trigger: Trigger::Request { method: Method::Post, path: "/api/search".into(), fields },
        start: None,
        nodes: vec![Node::new("go", NodeKind::Respond { response: Response::Redirect { to: "/thanks.html".into() } })],
        access: Default::default(),
    };
    let nightly = Flow {
        id: "nightly".into(),
        trigger: Trigger::Schedule { every: webcraft_model::Every::Day },
        start: None,
        nodes: vec![],
        access: Default::default(),
    };
    let heard = Flow {
        id: "heard".into(),
        trigger: Trigger::Message { name: "heard".into(), fields: vec![] },
        start: None,
        nodes: vec![],
        access: Default::default(),
    };
    site.backend.flows.extend([search, add, nightly, heard]);
    webcraft_model::backend_ok(&site).expect("valid");
    let doc = openapi(&site);
    let paths = doc["paths"].as_object().expect("paths");
    assert_eq!(paths.keys().map(String::as_str).collect::<Vec<_>>(), ["/api/search", "/contact"], "schedules and messages are not HTTP");
    let get = &doc["paths"]["/api/search"]["get"];
    assert_eq!(get["parameters"][0]["name"], "q");
    assert_eq!(get["parameters"][0]["required"], true);
    assert_eq!(get["responses"]["200"]["content"]["application/json"]["schema"]["properties"]["ok"]["type"], "boolean");
    let post = &doc["paths"]["/api/search"]["post"];
    assert_eq!(post["responses"]["303"]["headers"]["Location"]["schema"]["type"], "string");
    assert!(post["requestBody"]["content"].get("application/json").is_some());
    assert_eq!(doc["paths"]["/contact"]["post"]["responses"]["200"]["content"]["text/html"]["schema"]["type"], "string");
}

#[test]
fn the_migration_is_one_table_per_collection_with_its_checks() {
    let mut site = example();
    site.backend.collections.push(Collection {
        name: "replies".into(),
        fields: vec![
            Field::new("to", FieldKind::Ref { collection: "messages".into() }).required(),
            Field::new("n", FieldKind::Number { min: Some(0.0), max: Some(5.0), whole: true }),
            Field::new("score", FieldKind::Number { min: None, max: None, whole: false }),
            Field::new("flag", FieldKind::Bool),
            Field::new("day", FieldKind::Date),
            Field::new("when", FieldKind::DateTime),
            Field::new("tags", FieldKind::List { of: Box::new(FieldKind::Text { max: 20 }) }),
            Field::new("mood", FieldKind::Choice { options: vec!["it's fine".into(), "no".into()] }),
        ],
        shown_to: None,
    });
    let sql = migration(&site);
    for want in [
        "CREATE TABLE \"messages\" (",
        "\"id\" TEXT PRIMARY KEY NOT NULL",
        "\"name\" TEXT NOT NULL CHECK (length(\"name\") BETWEEN 1 AND 100)",
        "\"topic\" TEXT CHECK (\"topic\" IN ('general', 'press'))",
        "\"to\" TEXT NOT NULL REFERENCES \"messages\" (\"id\")",
        "\"n\" INTEGER CHECK (\"n\" >= 0) CHECK (\"n\" <= 5)",
        "\"score\" REAL",
        "\"flag\" INTEGER CHECK (\"flag\" IN (0, 1))",
        "CHECK (date(\"day\") = \"day\")",
        "CHECK (\"when\" IS NULL OR julianday(\"when\") IS NOT NULL)",
        "CHECK (json_valid(\"tags\") AND json_type(\"tags\") = 'array')",
        "'it''s fine'",
    ] {
        assert!(sql.contains(want), "{want:?} is not in\n{sql}");
    }
    assert_eq!(sql.matches("CREATE TABLE").count(), 2);
}

#[test]
fn the_same_site_is_written_as_the_same_text() {
    assert_eq!(files(&example()), files(&example()));
}

#[test]
fn the_unique_fields_are_a_migration_of_their_own_and_only_when_there_are_any() {
    let mut site = example();
    let email = site.backend.collections[0].fields.iter_mut().find(|f| f.name == "email").expect("an email");
    email.unique = true;
    let with = files(&site);
    let unique = with.iter().find(|f| f.path == "migrations/0002_unique.sql").expect("written");
    let index = "\nCREATE UNIQUE INDEX \"messages.email.unique\" ON \"messages\" (\"email\" COLLATE NOCASE);\n";
    assert!(unique.contents.ends_with(index), "{}", unique.contents);
    // The rest is as it was, so a database made before still takes the first migration.
    let rest: Vec<_> = with.iter().filter(|f| f.path != unique.path).cloned().collect();
    assert_eq!(rest, files(&example()));
}

#[test]
fn a_form_that_sends_a_picture_sends_its_parts_and_a_row_holds_the_pictures_id() {
    let text = include_str!("../../../samples/market/market.webcraft");
    let site = webcraft_model::file::from_json(text).expect("the market");
    let html = webcraft_export::export(&site).expect("exports").into_iter().find(|f| f.path == "add.html").expect("the page").contents;
    assert!(html.contains(" method=\"post\" action=\"/things/add\" enctype=\"multipart/form-data\">"), "{html}");
    assert!(html.contains(" type=\"file\" name=\"photo\" accept=\"image/jpeg,image/png,image/webp\">"), "{html}");
    let doc = webcraft_export::backend::openapi(&site);
    let content = &doc["paths"]["/things/add"]["post"]["requestBody"]["content"];
    assert!(content.get("application/x-www-form-urlencoded").is_none());
    assert_eq!(content["multipart/form-data"]["encoding"]["photo"]["contentType"], "image/jpeg, image/png, image/webp");
    assert_eq!(content["multipart/form-data"]["schema"]["properties"]["photo"]["type"], serde_json::Value::Null);
    let sql = webcraft_export::backend::migration(&site);
    assert!(sql.contains("\"photo\" TEXT CHECK (length(\"photo\") = 32 AND \"photo\" NOT GLOB '*[^0-9a-f]*')"), "{sql}");
}
