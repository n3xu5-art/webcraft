//! A small JSON Schema validator for exactly the keywords the two schemas use. A keyword it does not
//! know is an error, so a schema can't grow a rule that no test checks. `craft_mcp_server::check_arguments`
//! only looks at the top level of a tool's arguments, which is too shallow for a tree of elements.

use serde_json::Value;

const COLOUR_PATTERN: &str = "^#([0-9a-fA-F]{6}|[0-9a-fA-F]{8})$";
const MARK_ID_PATTERN: &str = "^[a-z0-9-]{1,64}$";

/// Whether `instance` is valid against the schema `root` (a whole schema with its `$defs`).
pub fn validate(root: &Value, instance: &Value) -> Result<(), String> {
    check(root, root, instance, "$")
}

fn check(root: &Value, schema: &Value, v: &Value, at: &str) -> Result<(), String> {
    let Some(map) = schema.as_object() else { return Err(format!("{at}: the schema is not an object")) };
    for (key, rule) in map {
        match key.as_str() {
            "description" | "title" | "$schema" | "$defs" | "properties" | "required" | "additionalProperties" | "items" => {}
            "$ref" => {
                let name = rule.as_str().and_then(|r| r.strip_prefix("#/$defs/")).ok_or("a $ref that is not #/$defs/name")?;
                let target = root["$defs"].get(name).ok_or_else(|| format!("no definition {name}"))?;
                check(root, target, v, at)?;
            }
            "type" => {
                let names: Vec<&str> = match rule {
                    Value::String(s) => vec![s.as_str()],
                    Value::Array(a) => a.iter().filter_map(Value::as_str).collect(),
                    _ => return Err("bad type".into()),
                };
                if !names.iter().any(|t| type_is(t, v)) {
                    return Err(format!("{at}: not of type {rule}"));
                }
            }
            "const" => {
                if v != rule {
                    return Err(format!("{at}: not the constant {rule}"));
                }
            }
            "enum" => {
                if !rule.as_array().is_some_and(|a| a.contains(v)) {
                    return Err(format!("{at}: not one of {rule}"));
                }
            }
            "pattern" if rule == MARK_ID_PATTERN => {
                let ok = v
                    .as_str()
                    .is_some_and(|s| (1..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'));
                if !ok {
                    return Err(format!("{at}: not a review mark id"));
                }
            }
            "pattern" => {
                if rule != COLOUR_PATTERN {
                    return Err(format!("the validator does not know the pattern {rule}"));
                }
                let ok = v
                    .as_str()
                    .and_then(|s| s.strip_prefix('#'))
                    .is_some_and(|h| matches!(h.len(), 6 | 8) && h.bytes().all(|b| b.is_ascii_hexdigit()));
                if !ok {
                    return Err(format!("{at}: not a colour"));
                }
            }
            "minLength" | "maxLength" => {
                if let Some(s) = v.as_str() {
                    let bound = rule.as_u64().ok_or("bad bound")?;
                    let len = s.chars().count() as u64;
                    if (key == "minLength" && len < bound) || (key == "maxLength" && len > bound) {
                        return Err(format!("{at}: {len} characters against {key} {bound}"));
                    }
                }
            }
            "minimum" | "maximum" => {
                if let Some(n) = v.as_f64() {
                    let bound = rule.as_f64().ok_or("bad bound")?;
                    if (key == "minimum" && n < bound) || (key == "maximum" && n > bound) {
                        return Err(format!("{at}: {n} is outside {key} {bound}"));
                    }
                }
            }
            "minItems" | "maxItems" => {
                if let Some(a) = v.as_array() {
                    let bound = rule.as_u64().ok_or("bad bound")?;
                    let len = a.len() as u64;
                    if (key == "minItems" && len < bound) || (key == "maxItems" && len > bound) {
                        return Err(format!("{at}: {len} items against {key} {bound}"));
                    }
                }
            }
            "oneOf" | "anyOf" => {
                let alts = rule.as_array().ok_or("bad alternatives")?;
                let ok = alts.iter().filter(|alt| check(root, alt, v, at).is_ok()).count();
                if (key == "oneOf" && ok != 1) || (key == "anyOf" && ok == 0) {
                    return Err(format!("{at}: matches {ok} of the {} alternatives of {key}", alts.len()));
                }
            }
            other => return Err(format!("the validator does not know the keyword {other}")),
        }
    }
    // Object and array keywords, which need the instance's shape.
    if let Some(o) = v.as_object() {
        for r in map.get("required").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
            if !o.contains_key(r) {
                return Err(format!("{at}: missing {r}"));
            }
        }
        let props = map.get("properties").and_then(Value::as_object);
        for (k, value) in o {
            let here = format!("{at}.{k}");
            match props.and_then(|p| p.get(k)) {
                Some(p) => check(root, p, value, &here)?,
                None => match map.get("additionalProperties") {
                    Some(Value::Bool(false)) => return Err(format!("{here}: not a known property")),
                    Some(Value::Bool(true)) | None => {}
                    Some(extra) => check(root, extra, value, &here)?,
                },
            }
        }
    }
    if let (Some(a), Some(items)) = (v.as_array(), map.get("items")) {
        for (i, value) in a.iter().enumerate() {
            check(root, items, value, &format!("{at}[{i}]"))?;
        }
    }
    Ok(())
}

fn type_is(name: &str, v: &Value) -> bool {
    match name {
        "string" => v.is_string(),
        "number" => v.is_number(),
        "integer" => v.is_i64() || v.is_u64(),
        "boolean" => v.is_boolean(),
        "array" => v.is_array(),
        "object" => v.is_object(),
        "null" => v.is_null(),
        _ => false,
    }
}
