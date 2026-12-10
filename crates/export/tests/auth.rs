//! WC-24a: what sign-in adds to a site's export (`docs/design.md` §20.1): the OpenAPI's `securitySchemes` (one per provider) and
//! `security` on each operation that isn't for anyone, a sentence about the role, the `person` kind's schema and column, and the
//! export report's line for each page that only `webcraft-cli serve` can keep private. The example is
//! `docs/examples/wc24a/members.webcraft` (a members-only page, a flow for `signedIn`, one for the role `editor`). To update the
//! golden folder after a deliberate change, run `WEBCRAFT_BLESS=1 cargo test -p webcraft-export --test auth` and read the diff.

use std::path::PathBuf;

use serde_json::json;
use webcraft_export::Styles;
use webcraft_export::backend::{files, kind_schema, openapi};
use webcraft_export::targets::{Target, export_report};
use webcraft_model::file::from_json;
use webcraft_model::{Access, FieldKind, Provider, ProviderKind, Site};

fn example() -> Site {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/wc24a/members.webcraft");
    from_json(&std::fs::read_to_string(path).expect("the example")).expect("opens")
}

fn golden(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/backend-auth").join(name)
}

#[test]
fn the_example_is_written_as_its_golden_files() {
    let bless = std::env::var_os("WEBCRAFT_BLESS").is_some();
    let written = files(&example());
    let paths: Vec<&str> = written.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["openapi.json", "schemas/posts.schema.json", "migrations/0001_init.sql"]);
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
fn each_provider_is_a_security_scheme() {
    let doc = openapi(&example());
    let schemes = &doc["components"]["securitySchemes"];
    assert_eq!(schemes["n3xu5"]["type"], "openIdConnect");
    assert_eq!(schemes["n3xu5"]["openIdConnectUrl"], "https://sso.n3xu5.art/.well-known/openid-configuration");
    assert_eq!(schemes["github"]["type"], "oauth2");
    let flow = &schemes["github"]["flows"]["authorizationCode"];
    assert_eq!(flow["authorizationUrl"], "https://github.com/login/oauth/authorize");
    assert_eq!(flow["tokenUrl"], "https://github.com/login/oauth/access_token");
    assert_eq!(schemes.as_object().expect("an object").len(), 2);
}

#[test]
fn google_and_an_open_id_provider_are_discovered_from_their_issuer() {
    let mut site = example();
    let label = |s: &str| format!("Sign in with {s}");
    site.backend.auth = vec![
        Provider { id: "google".into(), kind: ProviderKind::Google, label: label("Google") },
        Provider { id: "work".into(), kind: ProviderKind::OpenId { issuer: "https://id.example.org/realms/main/".into() }, label: label("work") },
    ];
    let schemes = &openapi(&site)["components"]["securitySchemes"];
    assert_eq!(schemes["google"]["openIdConnectUrl"], "https://accounts.google.com/.well-known/openid-configuration");
    assert_eq!(schemes["work"]["openIdConnectUrl"], "https://id.example.org/realms/main/.well-known/openid-configuration");
    assert_eq!(schemes["work"]["description"], "Sign in with work");
}

#[test]
fn a_local_provider_is_an_api_key_in_the_session_cookie() {
    let mut site = example();
    site.backend.auth =
        vec![Provider { id: "here".into(), kind: ProviderKind::Local { sign_up: webcraft_model::SignUp::Invite }, label: "Sign in here".into() }];
    let doc = openapi(&site);
    assert_eq!(
        doc["components"]["securitySchemes"]["here"],
        json!({"type": "apiKey", "in": "cookie", "name": "__Host-webcraft-session", "description": "Sign in here"}),
        "nothing is discovered from an address: signing in is the site's own form, and what a client then carries is the cookie"
    );
    assert_eq!(doc["components"]["securitySchemes"].as_object().map(serde_json::Map::len), Some(1));
}

#[test]
fn an_operation_that_isnt_for_anyone_lists_every_provider_and_a_role_is_said() {
    let doc = openapi(&example());
    let me = &doc["paths"]["/api/me"]["get"];
    assert_eq!(me["security"], json!([{"n3xu5": []}, {"github": []}]));
    assert!(me.get("description").is_none(), "signed in is no role");
    let write = &doc["paths"]["/api/posts"]["post"];
    assert_eq!(write["security"], me["security"]);
    assert_eq!(write["description"], "Only signed-in people with the role editor may ask.");
}

#[test]
fn the_request_does_not_carry_who_is_asking() {
    let doc = openapi(&example());
    let body = &doc["paths"]["/api/posts"]["post"]["requestBody"]["content"]["application/json"]["schema"];
    let names: Vec<&String> = body["properties"].as_object().expect("properties").keys().collect();
    assert_eq!(names, ["title"], "person.* comes from the session, not the body");
    assert_eq!(body["required"], json!(["title"]));
}

#[test]
fn a_flow_for_anyone_has_no_security_and_a_site_without_providers_has_no_schemes() {
    let mut site = example();
    site.backend.flows.retain(|f| f.id == "write");
    site.backend.flows[0].access = Access::Anyone;
    // The wire from the person would fail the model's check, so take it away: this is only the export's shape.
    site.backend.flows[0].nodes[0].inputs.remove("author");
    let doc = openapi(&site);
    assert!(doc["paths"]["/api/posts"]["post"].get("security").is_none());
    assert!(doc["paths"]["/api/posts"]["post"].get("description").is_none());
    site.backend.auth.clear();
    assert!(openapi(&site)["components"].get("securitySchemes").is_none());
}

#[test]
fn a_person_is_an_opaque_id_in_the_schema_and_a_checked_column_in_the_table() {
    let schema = kind_schema(&FieldKind::Person, true);
    assert_eq!(schema["type"], "string");
    assert_eq!((schema["minLength"].as_u64(), schema["maxLength"].as_u64()), (Some(43), Some(43)));
    assert_eq!(schema["pattern"], "^[A-Za-z0-9_-]+$");
    let sql = &files(&example())[2].contents;
    assert!(sql.contains("\"author\" TEXT NOT NULL CHECK (length(\"author\") = 43)"), "{sql}");
}

#[test]
fn every_static_target_reports_each_page_it_cannot_keep_private() {
    let site = example();
    for target in Target::ALL {
        for styles in [Styles::Plain, Styles::Tailwind] {
            let (_, report) = export_report(&site, target, styles).unwrap_or_else(|e| panic!("{target:?}: {e}"));
            assert_eq!(report.private_pages.len(), 1, "{target:?}");
            assert_eq!(report.private_pages[0].page, "members");
            assert_eq!(
                report.private_pages[0].to_string(),
                "page \"members\" is for signed-in people, but a static export is open to everyone: only webcraft-cli serve keeps it private"
            );
        }
    }
    let mut site = site;
    site.pages[0].access = Access::Role { name: "editor".into() };
    let (_, report) = export_report(&site, Target::Html, Styles::Plain).expect("exports");
    assert_eq!(report.private_pages.len(), 2);
    assert!(report.private_pages[0].to_string().contains("people with the role editor"));
    // A public site has none.
    site.pages.iter_mut().for_each(|p| p.access = Access::Anyone);
    site.backend.flows.clear();
    let (_, report) = export_report(&site, Target::Html, Styles::Plain).expect("exports");
    assert!(report.private_pages.is_empty());
}

#[test]
fn the_pages_are_still_written_as_ordinary_files() {
    let out = webcraft_export::export(&example()).expect("exports");
    let paths: Vec<&str> = out.iter().map(|f| f.path.as_str()).collect();
    assert!(paths.contains(&"members.html"), "{paths:?}");
}
