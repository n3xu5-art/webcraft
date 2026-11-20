//! The two published schemas: they equal their files in `docs/schema/`, they say what the types
//! write (a proptest of commands and of sites), and they refuse what is not a command or a file.

mod common;

use std::path::PathBuf;

use common::slice::slice_site;
use common::strategies::{command, site};
use common::validate::validate;
use proptest::prelude::*;
use serde_json::{Value, json};
use webcraft_edit::Command;
use webcraft_mcp::{command_schema, file_schema};
use webcraft_model::file::{SiteFile, from_json, to_json};

fn docs(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/schema").join(name)
}

/// The text of a schema as published: pretty, with a final newline.
fn published(schema: &Value) -> String {
    let mut text = serde_json::to_string_pretty(schema).expect("a schema is JSON");
    text.push('\n');
    text
}

/// Compares `schema` with `docs/schema/<name>`; `WEBCRAFT_BLESS=1` writes it instead.
fn matches_file(schema: &Value, name: &str) {
    let want = published(schema);
    let path = docs(name);
    if std::env::var_os("WEBCRAFT_BLESS").is_some() {
        std::fs::create_dir_all(path.parent().expect("the folder")).expect("makes docs/schema");
        std::fs::write(&path, &want).expect("writes the schema");
        return;
    }
    let got =
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}; bless with WEBCRAFT_BLESS=1 cargo test -p webcraft-mcp", path.display()));
    assert_eq!(got, want, "{name} differs from what the code builds; bless with WEBCRAFT_BLESS=1 cargo test -p webcraft-mcp and read the diff");
}

#[test]
fn the_command_schema_is_its_published_file() {
    matches_file(&command_schema(), "webcraft-command.schema.json");
}

#[test]
fn the_file_schema_is_its_published_file() {
    matches_file(&file_schema(), "webcraft-file.schema.json");
}

#[test]
fn both_schemas_declare_their_dialect_and_every_ref_resolves() {
    for schema in [command_schema(), file_schema()] {
        assert_eq!(schema["$schema"], "https://json-schema.org/draft/2020-12/schema");
        let text = serde_json::to_string(&schema).expect("json");
        for part in text.split("\"$ref\":\"#/$defs/").skip(1) {
            let name = part.split('"').next().expect("a name");
            assert!(schema["$defs"].get(name).is_some(), "no definition {name}");
        }
    }
}

#[test]
fn the_golden_site_file_is_accepted() {
    let text = to_json(&slice_site()).expect("the slice site saves");
    let value: Value = serde_json::from_str(&text).expect("json");
    validate(&file_schema(), &value).expect("the file matches its schema");
    assert!(from_json(&text).is_ok(), "and it opens");
}

#[test]
fn a_command_in_the_brief_is_accepted() {
    let value = json!({"command": "setText", "path": [0, 1], "text": "Hi", "group": null});
    validate(&command_schema(), &value).expect("matches");
    let read: Command = serde_json::from_value(value).expect("reads");
    assert_eq!(read, Command::SetText { path: vec![0, 1], text: Some("Hi".into()), group: None });
}

#[test]
fn what_is_not_a_command_or_a_file_is_refused() {
    let cmd = command_schema();
    let bad = [
        json!({"command": "explode", "path": []}),
        json!({"command": "delete"}),
        json!({"command": "delete", "path": [-1]}),
        json!({"command": "delete", "path": [0], "extra": 1}),
        json!({"command": "delete", "path": "0"}),
        json!({"command": "setWidth", "path": [0], "length": {"type": "px"}}),
        json!({"command": "setWidth", "path": [0], "length": {"type": "em", "value": 1}}),
        json!({"command": "setStyle", "path": [0], "style": {"background": "red"}}),
        json!({"command": "setStyle", "path": [0], "style": {"background": "#12345"}}),
        json!({"command": "editBreakpoint", "id": "a", "minWidth": "wide"}),
        json!([]),
        json!(null),
    ];
    for value in bad {
        assert!(validate(&cmd, &value).is_err(), "the schema accepted {value}");
    }
    let file = file_schema();
    let text = to_json(&slice_site()).expect("saves");
    let good: Value = serde_json::from_str(&text).expect("json");
    for (what, mutate) in [
        ("another format", (|v: &mut Value| v["format"] = json!("figcraft")) as fn(&mut Value)),
        ("another version", |v| v["version"] = json!(2)),
        ("no site", |v| {
            v.as_object_mut().expect("object").remove("site");
        }),
        ("an unknown tag", |v| v["site"]["pages"][0]["body"][0]["tag"] = json!({"type": "marquee"})),
        ("a bad page", |v| v["site"]["pages"][0]["body"] = json!("nothing")),
    ] {
        let mut v = good.clone();
        mutate(&mut v);
        assert!(validate(&file, &v).is_err(), "the schema accepted a file with {what}");
    }
}

proptest! {
    /// Every command writes JSON that the schema accepts, and reads back as itself.
    #[test]
    fn every_command_matches_the_schema_and_round_trips(c in command()) {
        let value = serde_json::to_value(&c).expect("serialises");
        let checked = validate(&command_schema(), &value);
        prop_assert!(checked.is_ok(), "{checked:?} for {value}");
        let back: Command = serde_json::from_value(value).expect("reads back");
        prop_assert_eq!(back, c);
    }

    /// Every site writes a file that the schema accepts (opening it is `from_json`'s business: a
    /// random site often breaks the content rules).
    #[test]
    fn every_site_matches_the_schema(s in site()) {
        let file = SiteFile { format: "webcraft".into(), version: 1, site: s };
        let value = serde_json::to_value(&file).expect("serialises");
        let checked = validate(&file_schema(), &value);
        prop_assert!(checked.is_ok(), "{checked:?} for {value}");
    }
}
