//! The schema of a review draft's notes (`docs/design.md` §14.4): the snapshot the feedback layer sends to a
//! host's notes address, or saves as a file. Any host or script can produce or read one.

use serde_json::{Value, json};
use webcraft_edit::notes::{MAX_DATA, MAX_ENTRIES, MAX_ID, MAX_LABEL, MAX_NAME, MAX_PAGE, MAX_SITE, MAX_TEXT, MAX_UPLOADS};

use crate::parts::{DIALECT, constant, def, defs, obj, without_empty_descriptions};

/// The JSON Schema of a snapshot of a reader's notes: who and where, the words, and the files.
pub fn review_notes_schema() -> Value {
    let id_pattern = format!("^[a-z0-9-]{{1,{MAX_ID}}}$");
    let id = json!({"type": "string", "pattern": id_pattern});
    let mut schema = obj(
        json!({
            "format": constant("webcraft-review-notes"),
            "version": {"const": 1, "description": "The format version; this release writes 1."},
            "site": {"type": "string", "pattern": "^[a-z0-9-]+$", "minLength": 1, "maxLength": MAX_SITE, "description": "The site's name as a slug, from the draft's body (data-review-site)."},
            "page": {"type": "string", "pattern": "^[a-z0-9-]+$", "minLength": 1, "maxLength": MAX_PAGE, "description": "The page's name (its slug) the notes were written on."},
            "sentAt": {"type": "string", "format": "date-time", "description": "When the notes were sent or saved, as RFC 3339."},
            "name": {"$ref": "#/$defs/text", "description": "The reader's name, or empty."},
            "general": {"$ref": "#/$defs/text", "description": "The reader's general comments, or empty."},
            "fills": {
                "type": "object", "maxProperties": MAX_ENTRIES, "propertyNames": id, "additionalProperties": def("text"),
                "description": "The words the reader typed over a blank, by the mark's id."
            },
            "answers": {
                "type": "object", "maxProperties": MAX_ENTRIES, "propertyNames": id, "additionalProperties": def("text"),
                "description": "The reader's answer to each question, by the mark's id."
            },
            "notes": {
                "type": "object", "maxProperties": MAX_ENTRIES, "propertyNames": {"type": "string", "minLength": 1, "maxLength": MAX_LABEL}, "additionalProperties": def("text"),
                "description": "The reader's comment on each section, by the section's label. Two sections with one label share a comment."
            },
            "uploads": {"type": "array", "maxItems": MAX_UPLOADS, "items": def("upload"), "description": "The files the reader added."},
        }),
        &["format", "version", "site", "page", "sentAt", "name", "general", "fills", "answers", "notes", "uploads"],
        "The notes a reader of a WebCraft review draft sends back or saves: one page's snapshot, whole each time; the newest wins.",
    );
    schema["$schema"] = json!(DIALECT);
    schema["title"] = json!("WebCraft review notes");
    schema["$defs"] = defs(vec![
        ("text", json!({"type": "string", "maxLength": MAX_TEXT})),
        (
            "upload",
            json!({
                "type": "object",
                "additionalProperties": false,
                "required": ["name", "note"],
                "properties": {
                    "slot": {"type": "string", "pattern": format!("^[a-z0-9-]{{1,{MAX_ID}}}$"), "description": "The id of the picture slot it was added to; left out for a file attached to the notes in general."},
                    "name": {"type": "string", "minLength": 1, "maxLength": MAX_NAME, "description": "The file's name."},
                    "note": {"$ref": "#/$defs/text", "description": "Where it belongs, in words."},
                    "key": {"type": "string", "minLength": 1, "maxLength": MAX_TEXT, "description": "Where the host kept the file, as the uploads address answered."},
                    "data": {"type": "string", "pattern": "^data:", "maxLength": MAX_DATA, "description": "The file itself, as a data URL, when no uploads address was given."}
                },
                "oneOf": [{"required": ["key"]}, {"required": ["data"]}],
                "description": "A file the reader added: kept by the host (key) or inside the notes (data), one of the two."
            }),
        ),
    ]);
    without_empty_descriptions(schema)
}
