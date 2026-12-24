//! The schema of a `.webcraft` file.

use serde_json::{Value, json};
use webcraft_model::file::VERSION;

use crate::model::model_defs;
use crate::parts::{DIALECT, constant, def, defs, obj, without_empty_descriptions};

/// The JSON Schema of a `.webcraft` file: `format`, `version`, `site`, and everything in it.
pub fn file_schema() -> Value {
    let mut schema = obj(
        json!({"format": constant("webcraft"), "version": {"enum": (1..=VERSION).collect::<Vec<_>>(), "description": format!("The file version; this release writes 3 for a site with a field that a person fills in and that starts from the site's data, 2 for another site with services, pages that show data, mirrors or stylesheet code, and 1 for every other, and reads up to {VERSION}.")}, "site": def("site")}),
        &["format", "version", "site"],
        "A WebCraft site file (.webcraft). Opening one also checks what a schema can't say: page and colour names, drawings, and which element may hold which.",
    );
    schema["$schema"] = json!(DIALECT);
    schema["title"] = json!("WebCraft site file");
    schema["$defs"] = defs(model_defs());
    without_empty_descriptions(schema)
}
