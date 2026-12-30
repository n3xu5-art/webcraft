//! The schemas of a catalogue entry's two data files (`docs/design.md` §15.3): `entry.json`, what the
//! entry is, and `script.json`, how the one fixed driver tests it. An entry carries no code, so a script is a
//! list of steps from a fixed set, each one line of text. `fragment.webcraft` is a `.webcraft` file and has
//! that schema; `rating.json` is written only by the rating run.
//!
//! Reading is stricter than the schema where a pattern can't say it (`webcraft-rate` refuses a step it
//! doesn't know and an id that isn't a folder name); the schema says what to write.

use serde_json::{Value, json};

use crate::parts::{DIALECT, array, def, defs, obj, without_empty_descriptions};

/// The most steps in a script and the most bytes in one step, as `webcraft-rate` reads them.
const MAX_STEPS: usize = 200;
const MAX_STEP_BYTES: usize = 200;

/// The ways a step may be written, as one pattern: `press Tab`, `click "Play here"`, `expect focus "Menu"`,
/// `expect role button`, `expect name "Menu"`, `expect state expanded true`, `expect origin host`,
/// `expect no-origin`, `scripts off`, `reduced motion`, `forced colours`, `width 320`, `text-zoom 200`.
pub const CATALOGUE_STEP_PATTERN: &str = r#"^(press [A-Za-z0-9]{1,16}(\+[A-Za-z0-9]{1,16})*|click ".*"|expect focus ".*"|expect role [^ "]+|expect name ".*"|expect state [^ "]+ [^ "]+|expect origin [A-Za-z0-9.-]+|expect no-origin|scripts off|reduced motion|forced colours|width [0-9]{3,4}|text-zoom [0-9]{3})$"#;

/// The pattern of an entry's id and of a host an entry lists.
pub const CATALOGUE_ID_PATTERN: &str = "^[a-z0-9]([a-z0-9-]{0,62}[a-z0-9])?$";
pub const CATALOGUE_HOST_PATTERN: &str = "^[A-Za-z0-9.-]{1,253}$";

/// The JSON Schema of an `entry.json`.
pub fn catalogue_entry_schema() -> Value {
    let text = json!({"type": "string", "minLength": 1, "maxLength": 200});
    let mut schema = obj(
        json!({
            "id": {"type": "string", "pattern": CATALOGUE_ID_PATTERN, "description": "The entry's id, 1 to 64 of a-z, 0-9 and -, and the name of its folder."},
            "kind": {"type": "string", "enum": ["element", "widget", "third-party"], "description": "An element (one of WebCraft's own tags), a widget (a composition of them) or a third-party feature (another party's code or requests)."},
            "name": {"type": "string", "minLength": 1, "maxLength": 100, "description": "What Insert calls it."},
            "pattern": {"type": "string", "minLength": 1, "maxLength": 64, "description": "The WAI-ARIA pattern or role it follows, if it follows one."},
            "provider": {"type": "string", "minLength": 1, "maxLength": 100, "description": "Third-party features: who provides it."},
            "origins": array(def("origin"), "Every other origin it contacts, with what each receives. An element has none."),
            "stores": array(def("store"), "What it keeps on the reader's device: each key, and the values it may hold."),
            "csp": array(text.clone(), "What a host's CSP must allow for it (third-party features)."),
            "terms": {"type": "string", "format": "uri", "maxLength": 500, "description": "Where the provider's terms are (third-party features)."},
            "protection": obj(
                json!({
                    "protects": {"type": "string", "minLength": 1, "maxLength": 600, "description": "What it protects, and from whom."},
                    "doesNotProtect": {"type": "string", "minLength": 1, "maxLength": 600, "description": "What it doesn't protect."},
                    "evidence": obj(
                        json!({
                            "tests": {"type": "array", "minItems": 1, "maxItems": 20, "items": text, "description": "The files of tests behind the two sentences, from the root of the repository."},
                            "reviewed": {"type": "string", "minLength": 10, "maxLength": 10, "description": "The day, as 2026-12-31, when someone who hadn't written the code read it."},
                        }),
                        &["tests", "reviewed"],
                        "What stands behind the two sentences.",
                    ),
                }),
                &["protects", "doesNotProtect", "evidence"],
                "Parts that take a secret: what they protect and what they don't, in words. It is no grade: the rating says nothing about it.",
            ),
        }),
        &["id", "kind", "name"],
        "A catalogue entry: what it is. The entry's other files are its fragment, its test script and its rating.",
    );
    schema["$schema"] = json!(DIALECT);
    schema["title"] = json!("WebCraft catalogue entry");
    schema["$defs"] = defs(vec![
        (
            "origin",
            obj(
                json!({
                    "host": {"type": "string", "pattern": CATALOGUE_HOST_PATTERN, "description": "The host the browser contacts."},
                    "receives": {"type": "string", "minLength": 1, "maxLength": 300, "description": "What the reader's browser sends it, at least the reader's address and, unless the referrer policy stops it, the page's."},
                }),
                &["host", "receives"],
                "Another origin an entry's page contacts.",
            ),
        ),
        (
            "store",
            obj(
                json!({
                    "key": {"type": "string", "minLength": 1, "maxLength": 200, "description": "A key of localStorage or sessionStorage."},
                    "values": array(json!({"type": "string", "maxLength": 200}), "The values it may hold: a preference, never anything that tells one reader from another."),
                }),
                &["key", "values"],
                "Something an entry keeps on the reader's device.",
            ),
        ),
    ]);
    without_empty_descriptions(schema)
}

/// The JSON Schema of a `script.json`.
pub fn catalogue_script_schema() -> Value {
    let mut schema = obj(
        json!({
            "steps": {
                "type": "array",
                "maxItems": MAX_STEPS,
                "items": {"type": "string", "maxLength": MAX_STEP_BYTES, "pattern": CATALOGUE_STEP_PATTERN},
                "description": "The steps, in order. `scripts off` says what follows is read with scripts off, and appears at most once."
            },
        }),
        &["steps"],
        "A catalogue entry's test script: data, run by one fixed driver. A step the driver doesn't know is an error.",
    );
    schema["$schema"] = json!(DIALECT);
    schema["title"] = json!("WebCraft catalogue test script");
    without_empty_descriptions(schema)
}
