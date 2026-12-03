//! `webcraft-cli schema`: the published schemas, as the files in `docs/schema/` have them.

mod common;

use common::run;
use serde_json::Value;

fn published(name: &str) -> String {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/schema").join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[test]
fn command_file_notes_and_site_check_print_the_published_schemas() {
    for (which, file) in [
        ("command", "webcraft-command.schema.json"),
        ("file", "webcraft-file.schema.json"),
        ("notes", "review-notes.schema.json"),
        ("site-check", "webcraft-site-check.schema.json"),
    ] {
        let out = run(&["schema".as_ref(), which.as_ref()]);
        assert_eq!(out.status.code(), Some(0));
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        assert_eq!(text, published(file), "schema {which}");
        let schema: Value = serde_json::from_str(&text).expect("JSON");
        assert_eq!(schema["$schema"], "https://json-schema.org/draft/2020-12/schema");
    }
}

#[test]
fn an_unknown_schema_is_a_usage_error() {
    let out = run(&["schema".as_ref(), "everything".as_ref()]);
    assert_eq!(out.status.code(), Some(2));
}
