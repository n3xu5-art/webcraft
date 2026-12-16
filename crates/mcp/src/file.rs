//! The schema of a `.webcraft` file.

use serde_json::{Value, json};

use crate::model::model_defs;
use crate::parts::{DIALECT, constant, def, defs, obj, without_empty_descriptions};

/// The JSON Schema of a `.webcraft` file: `format`, `version`, `site`, and everything in it.
pub fn file_schema() -> Value {
    let mut schema = obj(
        json!({"format": constant("webcraft"), "version": {"enum": [1, 2], "description": "The file version; this release writes 2 for a site with services, pages that show data, mirrors or stylesheet code, and 1 for every other, and reads up to 2."}, "site": def("site")}),
        &["format", "version", "site"],
        "A WebCraft site file (.webcraft). Opening one also checks what a schema can't say: page and colour names, drawings, and which element may hold which.",
    );
    schema["$schema"] = json!(DIALECT);
    schema["title"] = json!("WebCraft site file");
    schema["$defs"] = defs(model_defs());
    without_empty_descriptions(schema)
}
