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
use webcraft_mcp::{catalogue_entry_schema, catalogue_script_schema, command_schema, file_schema, review_notes_schema, site_check_schema};
use webcraft_model::file::{SiteFile, VERSION, from_json, to_json};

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

/// The files people start from, so the newest version the schema has to know is among them.
#[test]
fn every_sample_is_a_file_the_schema_describes() {
    let schema = file_schema();
    let samples = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../samples");
    let inside = |dir: &std::path::Path| -> Vec<PathBuf> { std::fs::read_dir(dir).expect("a folder").map(|e| e.expect("an entry").path()).collect() };
    let files: Vec<PathBuf> = inside(&samples).iter().filter(|p| p.is_dir()).flat_map(|p| inside(p)).collect();
    let mut seen = 0;
    for file in files.iter().filter(|p| p.extension().is_some_and(|e| e == "webcraft")) {
        let text = std::fs::read_to_string(file).expect("reads");
        validate(&schema, &serde_json::from_str(&text).expect("JSON")).unwrap_or_else(|why| panic!("{}: {why}", file.display()));
        seen += 1;
    }
    assert!(seen > 1, "the samples are there");
}

#[test]
fn the_review_notes_schema_is_its_published_file() {
    matches_file(&review_notes_schema(), "review-notes.schema.json");
}

#[test]
fn the_site_check_schema_is_its_published_file() {
    matches_file(&site_check_schema(), "webcraft-site-check.schema.json");
}

#[test]
fn the_catalogue_schemas_are_their_published_files() {
    matches_file(&catalogue_entry_schema(), "webcraft-catalogue-entry.schema.json");
    matches_file(&catalogue_script_schema(), "webcraft-catalogue-script.schema.json");
}

#[test]
fn the_validators_catalogue_patterns_are_the_schemas() {
    assert_eq!(common::validate::CATALOGUE_ID_PATTERN, webcraft_mcp::CATALOGUE_ID_PATTERN);
    assert_eq!(common::validate::CATALOGUE_HOST_PATTERN, webcraft_mcp::CATALOGUE_HOST_PATTERN);
    assert!(webcraft_mcp::CATALOGUE_STEP_PATTERN.starts_with("^(press "));
}

#[test]
fn every_catalogue_entry_and_script_matches_its_schema_and_an_unknown_step_does_not() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../catalogue");
    let mut seen = 0;
    for dir in std::fs::read_dir(&root).expect("the catalogue").flatten().filter(|d| d.path().is_dir()) {
        for (file, schema) in [("entry.json", catalogue_entry_schema()), ("script.json", catalogue_script_schema())] {
            let path = dir.path().join(file);
            let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            let value: Value = serde_json::from_str(&text).expect("json");
            validate(&schema, &value).unwrap_or_else(|e| panic!("{} doesn't match its schema: {e}", path.display()));
        }
        seen += 1;
    }
    assert!(seen > 0, "the catalogue has entries");
    for bad in ["scroll down", "press", "expect colour red", "width abc", "run alert(1)"] {
        let value = json!({"steps": [bad]});
        assert!(validate(&catalogue_script_schema(), &value).is_err(), "{bad:?} is not a step");
    }
    assert!(validate(&catalogue_entry_schema(), &json!({"id": "Bad Id", "kind": "element", "name": "x"})).is_err());
    assert!(
        validate(&catalogue_entry_schema(), &json!({"id": "ok", "kind": "element", "name": "x", "code": "alert(1)"})).is_err(),
        "an entry carries no code"
    );
}

#[test]
fn both_schemas_declare_their_dialect_and_every_ref_resolves() {
    for schema in [command_schema(), file_schema(), review_notes_schema(), catalogue_entry_schema(), catalogue_script_schema()] {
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
        // The designer's say-so is not part of what an agent may send.
        json!({"command": "setHandover", "on": false, "designer": true}),
        json!({"command": "setRole", "path": [0], "role": "free", "designer": true}),
        json!({"command": "setTokenRole", "id": "brand", "role": "free", "designer": true}),
        json!({"command": "setDesigner", "who": "Eve", "designer": true}),
        json!({"command": "setHandoverNote", "note": "Eve", "designer": true}),
        json!({"command": "setRole", "path": [0], "role": "secret"}),
        json!({"command": "setReviewMark", "path": [0], "mark": {"kind": "fill", "id": "Bad Id", "label": "x"}}),
        json!({"command": "setReviewMark", "path": [0], "mark": {"kind": "fill", "id": "ok", "label": ""}}),
        json!({"command": "setReviewMark", "path": [0], "mark": {"kind": "ask", "id": "ok", "question": "x"}, "extra": 1}),
        json!({"command": "setReviewMark", "path": [0], "mark": {"kind": "slot", "id": "ok", "label": "x", "ratio": [0, 3]}}),
        json!({"command": "setReviewMark", "path": [0], "mark": {"kind": "slot", "id": "ok", "label": "x", "ratio": [1, 2, 3]}}),
        json!({"command": "setReviewMark", "path": [0], "mark": {"kind": "shout", "label": "x"}}),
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
        ("a later version", |v| v["version"] = json!(VERSION + 1)),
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
        let file = SiteFile { format: "webcraft".into(), version: 1, parts: Default::default(), site: s };
        let value = serde_json::to_value(&file).expect("serialises");
        let checked = validate(&file_schema(), &value);
        prop_assert!(checked.is_ok(), "{checked:?} for {value}");
    }
}

#[test]
fn the_new_commands_are_accepted_with_the_limits_the_schema_states() {
    let cmd = command_schema();
    let good = [
        json!({"command": "setReviewMark", "path": [1, 2], "mark": {"kind": "fill", "id": "phone", "label": "Your phone number"}}),
        json!({"command": "setReviewMark", "path": [1], "mark": {"kind": "ask", "id": "q-1", "question": "When are you open?"}}),
        json!({"command": "setReviewMark", "path": [1], "mark": {"kind": "note", "label": "Comment on this"}}),
        json!({"command": "setReviewMark", "path": [1], "mark": {"kind": "slot", "id": "logo", "label": "Your logo", "ratio": [16, 9]}}),
        json!({"command": "setReviewMark", "path": [1], "mark": {"kind": "slot", "id": "logo", "label": "Your logo", "ratio": null}}),
        json!({"command": "setReviewMark", "path": [1], "mark": null}),
        json!({"command": "setRole", "path": [0], "role": "content"}),
        json!({"command": "setTokenRole", "id": "brand", "role": "locked"}),
        json!({"command": "setHandover", "on": true}),
        json!({"command": "setProfile", "profile": "onion"}),
        json!({"command": "setProfile", "profile": "none"}),
        json!({"command": "setCanaryDays", "days": 1}),
        json!({"command": "setCanaryDays", "days": 365}),
        json!({"command": "setIslandScripts", "scripts": "hashed"}),
        json!({"command": "setIslandScripts", "scripts": "blocked"}),
        json!({"command": "addMirror", "mirror": {"id": "onion", "profile": "onion", "name": "Hidden", "signIn": []}}),
        json!({"command": "editMirror", "id": "onion", "mirror": {"id": "tor"}}),
        json!({"command": "removeMirror", "id": "onion"}),
        json!({"command": "setShownOn", "path": [1], "on": ["main", "onion"]}),
        json!({"command": "setShownOn", "path": [1], "on": []}),
    ];
    for value in good {
        validate(&cmd, &value).unwrap_or_else(|why| panic!("{value}: {why}"));
        serde_json::from_value::<Command>(value).expect("reads");
    }
    assert!(validate(&cmd, &json!({"command": "setProfile", "profile": "cluster"})).is_err(), "a profile this release doesn't know is refused");
    assert!(validate(&cmd, &json!({"command": "setProfile"})).is_err());
    for days in [json!(0), json!(65_536), json!(-1), json!(1.5), json!("14")] {
        assert!(validate(&cmd, &json!({"command": "setCanaryDays", "days": days})).is_err(), "{days}");
    }
    assert!(validate(&cmd, &json!({"command": "setCanaryDays"})).is_err());
    for scripts in [json!("unsafe-inline"), json!("nonce"), json!(true), json!("Hashed")] {
        assert!(validate(&cmd, &json!({"command": "setIslandScripts", "scripts": scripts})).is_err(), "{scripts}");
    }
    assert!(validate(&cmd, &json!({"command": "setIslandScripts"})).is_err());
    assert!(validate(&cmd, &json!({"command": "addMirror", "mirror": {"id": "Tor"}})).is_err());
    assert!(validate(&cmd, &json!({"command": "setShownOn", "path": [1]})).is_err());
    let edge = |id: String, label: String| json!({"command": "setReviewMark", "path": [0], "mark": {"kind": "fill", "id": id, "label": label}});
    assert!(validate(&cmd, &edge("a".repeat(64), "x".repeat(500))).is_ok(), "the limits themselves are allowed");
    assert!(validate(&cmd, &edge("a".repeat(65), "x".into())).is_err());
    assert!(validate(&cmd, &edge("a".into(), "x".repeat(501))).is_err());
}

/// An agent speaks JSON and the schema it is shown has no designer flag; and whatever JSON it sends, a
/// command that carries one is read without it, so the document refuses it while the design is kept.
#[test]
fn an_agents_command_can_never_carry_the_designers_flag() {
    let cmd = command_schema();
    let Value::Array(commands) = &cmd["oneOf"] else { panic!("the schema is a list of commands") };
    for command in commands {
        let name = command["properties"]["command"]["const"].as_str().unwrap_or_default();
        assert!(command["properties"].get("designer").is_none(), "{name} offers a designer flag");
        assert_eq!(command["additionalProperties"], json!(false), "{name} accepts fields it doesn't list");
    }
    // The only property called `designer` anywhere is the site's own field (who to ask), a string: never the flag, a boolean.
    fn designers(value: &Value, found: &mut Vec<Value>) {
        match value {
            Value::Object(map) => {
                if let Some(Value::Object(props)) = map.get("properties") {
                    found.extend(props.get("designer").cloned());
                }
                map.values().for_each(|v| designers(v, found));
            }
            Value::Array(list) => list.iter().for_each(|v| designers(v, found)),
            _ => {}
        }
    }
    let mut found = Vec::new();
    designers(&cmd, &mut found);
    assert!(found.iter().all(|p| p["type"] == json!("string")), "a designer flag is in the schema: {found:?}");

    let handed_over = |roles: bool| {
        let mut site = slice_site();
        site.handover = true;
        if roles {
            site.pages[0].body[0].role = webcraft_model::Role::Locked;
        }
        webcraft_edit::Document::new(site)
    };
    for sent in [
        json!({"command": "setHandover", "on": false, "designer": true}),
        json!({"command": "setRole", "path": [0], "role": "free", "designer": true}),
        json!({"command": "setTokenRole", "id": "ink", "role": "free", "designer": true}),
        json!({"command": "setDesigner", "who": "Eve", "designer": true}),
        json!({"command": "setHandoverNote", "note": "Eve", "designer": true}),
    ] {
        let read: Command = serde_json::from_value(sent.clone()).expect("a command that parses");
        let mut doc = handed_over(true);
        let before = doc.site().clone();
        let err = doc.apply(read).expect_err("an agent unlocked the design");
        assert!(matches!(err, webcraft_edit::EditError::Protected(_)) || matches!(err, webcraft_edit::EditError::NoToken(_)), "{sent}: {err}");
        assert_eq!(doc.site(), &before, "{sent} changed the site");
        assert!(doc.site().handover);
    }
}

/// A snapshot as the feedback layer writes one.
fn snapshot() -> Value {
    json!({
        "format": "webcraft-review-notes", "version": 1, "site": "slice", "page": "index", "sentAt": "2026-11-28T09:30:00.123Z",
        "name": "A reader", "general": "Lovely.\nMore soon.",
        "fills": {"headline": "Plain files you keep"}, "answers": {"opening-time": "Nine."}, "notes": {"Comment on the header": "Bigger logo."},
        "uploads": [
            {"slot": "hero", "name": "shop.jpg", "note": "For: A better picture", "key": "uploads/1-shop.jpg"},
            {"name": "menu.pdf", "note": "", "data": "data:application/pdf;base64,AAAA"}
        ]
    })
}

#[test]
fn a_snapshot_is_accepted_and_what_breaks_a_limit_is_refused() {
    let schema = review_notes_schema();
    validate(&schema, &snapshot()).expect("a snapshot matches");
    let empty = json!({"format": "webcraft-review-notes", "version": 1, "site": "s", "page": "p", "sentAt": "2026-11-28T09:30:00+01:00",
        "name": "", "general": "", "fills": {}, "answers": {}, "notes": {}, "uploads": []});
    validate(&schema, &empty).expect("so does an empty one");
    let with = |key: &str, value: Value| {
        let mut v = snapshot();
        v[key] = value;
        v
    };
    let many = |n: usize| Value::Object((0..n).map(|i| (format!("id-{i}"), json!("x"))).collect());
    let upload = |extra: Value| {
        let mut u = json!({"name": "a.png", "note": ""});
        u.as_object_mut().expect("an object").extend(extra.as_object().expect("an object").clone());
        u
    };
    assert!(validate(&schema, &with("general", json!("x".repeat(20_000)))).is_ok(), "the limit itself is allowed");
    assert!(validate(&schema, &with("fills", many(200))).is_ok());
    assert!(validate(&schema, &with("uploads", Value::Array((0..50).map(|_| upload(json!({"key": "k"}))).collect()))).is_ok());
    let bad = [
        ("a long text", with("general", json!("x".repeat(20_001)))),
        ("a long name", with("name", json!("x".repeat(20_001)))),
        ("too many fills", with("fills", many(201))),
        ("too many answers", with("answers", many(201))),
        ("too many notes", with("notes", many(201))),
        ("too many uploads", with("uploads", Value::Array((0..51).map(|_| upload(json!({"key": "k"}))).collect()))),
        ("a fill id that isn't one", with("fills", json!({"Bad Id": "x"}))),
        ("a label that is empty", with("notes", json!({"": "x"}))),
        ("a label over 500 characters", with("notes", json!({"x".repeat(501): "x"}))),
        ("another format", with("format", json!("other"))),
        ("another version", with("version", json!(2))),
        ("a date that isn't one", with("sentAt", json!("yesterday"))),
        ("a site that isn't a slug", with("site", json!("Not A Slug"))),
        ("an upload with neither key nor data", with("uploads", json!([upload(json!({}))]))),
        ("an upload with both", with("uploads", json!([upload(json!({"key": "k", "data": "data:,"}))]))),
        ("data that isn't a data URL", with("uploads", json!([upload(json!({"data": "https://example.com/x"}))]))),
        ("an upload with a field of its own", with("uploads", json!([upload(json!({"key": "k", "size": 4}))]))),
        ("a field of its own", with("extra", json!(1))),
    ];
    for (what, value) in bad {
        assert!(validate(&schema, &value).is_err(), "the schema accepted {what}");
    }
    let mut missing = snapshot();
    missing.as_object_mut().expect("an object").remove("uploads");
    assert!(validate(&schema, &missing).is_err(), "the schema accepted a snapshot with no uploads");
}
