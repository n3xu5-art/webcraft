//! The small pieces both schemas are made of. `craft-mcp-server` gives `object` (an object with
//! these properties, the required ones, and no others) and `string`; everything else a schema of the
//! model needs is written here with `json!`, in the same shape.

use craft_mcp_server::object;
pub(crate) use craft_mcp_server::string;
use serde_json::{Map, Value, json};

/// The JSON Schema dialect both files declare.
pub(crate) const DIALECT: &str = "https://json-schema.org/draft/2020-12/schema";

pub(crate) fn integer(desc: &str) -> Value {
    json!({"type": "integer", "minimum": 0, "description": desc})
}

pub(crate) fn number(desc: &str) -> Value {
    json!({"type": "number", "description": desc})
}

pub(crate) fn boolean(desc: &str) -> Value {
    json!({"type": "boolean", "description": desc})
}

/// A list of `items`.
pub(crate) fn array(items: Value, desc: &str) -> Value {
    json!({"type": "array", "items": items, "description": desc})
}

/// Exactly `n` numbers (padding: top, right, bottom, left).
pub(crate) fn numbers(n: usize, desc: &str) -> Value {
    json!({"type": "array", "items": {"type": "number"}, "minItems": n, "maxItems": n, "description": desc})
}

/// A reference to a definition in `$defs`.
pub(crate) fn def(name: &str) -> Value {
    json!({"$ref": format!("#/$defs/{name}")})
}

/// Any of `alternatives` (exactly one, for `oneOf`).
pub(crate) fn one_of(alternatives: Vec<Value>) -> Value {
    json!({"oneOf": alternatives})
}

/// `value` or `null`. Reading also accepts the key left out.
pub(crate) fn nullable(value: Value) -> Value {
    json!({"anyOf": [value, {"type": "null"}]})
}

pub(crate) fn constant(value: &str) -> Value {
    json!({"const": value})
}

pub(crate) fn one_of_strings(names: &[&str], desc: &str) -> Value {
    json!({"type": "string", "enum": names, "description": desc})
}

/// A path: child indices from the page body down.
pub(crate) fn path(desc: &str) -> Value {
    array(json!({"type": "integer", "minimum": 0}), desc)
}

/// An object with `props` (a JSON object) and the `required` ones: `craft_mcp_server::object`.
pub(crate) fn obj(props: Value, required: &[&str], desc: &str) -> Value {
    let mut o = object(props, required);
    if !desc.is_empty() {
        o["description"] = json!(desc);
    }
    o
}

/// A tagged value as the model writes it: `{"type": name, "value": value}`.
pub(crate) fn variant(name: &str, value: Value) -> Value {
    obj(json!({"type": constant(name), "value": value}), &["type", "value"], "")
}

/// A variant that carries nothing: `{"type": name}`.
pub(crate) fn bare(name: &str) -> Value {
    obj(json!({"type": constant(name)}), &["type"], "")
}

/// Definitions in one `$defs` object, by name.
pub(crate) fn defs(list: Vec<(&str, Value)>) -> Value {
    let mut m = Map::new();
    for (name, schema) in list {
        m.insert(name.to_owned(), schema);
    }
    Value::Object(m)
}

/// Takes out every `"description": ""` the helpers leave when a part has nothing to say, so the
/// published schemas carry only descriptions that say something. The schema is ours and a few
/// levels deep, so a plain walk does.
pub fn without_empty_descriptions(mut schema: Value) -> Value {
    let mut todo = vec![&mut schema];
    while let Some(v) = todo.pop() {
        match v {
            Value::Object(map) => {
                if map.get("description").is_some_and(|d| d.as_str() == Some("")) {
                    map.remove("description");
                }
                todo.extend(map.values_mut());
            }
            Value::Array(items) => todo.extend(items.iter_mut()),
            _ => {}
        }
    }
    schema
}
