//! A small JSON Schema validator for exactly the keywords the two schemas use. A keyword it does not
//! know is an error, so a schema can't grow a rule that no test checks. `craft_mcp_server::check_arguments`
//! only looks at the top level of a tool's arguments, which is too shallow for a tree of elements.

use serde_json::Value;

const COLOUR_PATTERN: &str = "^#([0-9a-fA-F]{6}|[0-9a-fA-F]{8})$";
const TIME_ZONE_PATTERN: &str = "^[A-Za-z][A-Za-z0-9_+-]*(/[A-Za-z][A-Za-z0-9_+-]*)*$";
const MARK_ID_PATTERN: &str = "^[a-z0-9-]{1,64}$";
const SLUG_PATTERN: &str = "^[a-z0-9-]+$";
// The catalogue's patterns, as `webcraft_mcp` writes them (a test in schemas.rs keeps these equal).
pub const CATALOGUE_ID_PATTERN: &str = "^[a-z0-9]([a-z0-9-]{0,62}[a-z0-9])?$";
pub const CATALOGUE_HOST_PATTERN: &str = "^[A-Za-z0-9.-]{1,253}$";
const STEP_VERBS: [&str; 13] = [
    "press ",
    "click ",
    "expect focus ",
    "expect role ",
    "expect name ",
    "expect state ",
    "expect origin ",
    "expect no-origin",
    "scripts off",
    "reduced motion",
    "forced colours",
    "width ",
    "text-zoom ",
];
const DATA_PATTERN: &str = "^data:";
// A form's control name or id (`webcraft_model::ident_ok`) and a form's action (`webcraft_model::action_ok`).
const IDENT_PATTERN: &str = "^[A-Za-z0-9_-]{1,64}$";
const ACTION_PATTERN: &str = "^(/[^\\s\"'<>\\\\?#`]*)?$";
// A backend name: a collection, field, flow or node (`webcraft_model::name_ok`).
const NAME_PATTERN: &str = "^[a-z][a-z0-9_]{0,31}$";
// A component's file (`webcraft_model::component_name`) and an `http` grant's shape (`webcraft_model::origin_ok` judges the host).
const COMPONENT_FILE_PATTERN: &str = "^components/[a-z][a-z0-9_]{0,31}\\.wasm$";
const ORIGIN_PATTERN: &str = "^https://[^/?#@\\s\\\\]+$";
// An `openId` provider's issuer (`webcraft_model::issuer_ok`, its shape; the model judges the host), and a person's opaque id.
const ISSUER_PATTERN: &str = "^https://[^@?#\\s\\\\]+$";
// A host's or a mirror's public address (`webcraft_model::public_address_ok`, its shape; the model judges the rest).
const PUBLIC_ADDRESS_PATTERN: &str = "^https?://[^@?#\\s\\\\]+$";
const PERSON_PATTERN: &str = "^[A-Za-z0-9_-]+$";
// An element's `entry.hash`: a SHA-256 in lowercase hex.
const HASH_PATTERN: &str = "^[0-9a-f]{64}$";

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
            "pattern" if rule == SLUG_PATTERN => {
                if !v.as_str().is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')) {
                    return Err(format!("{at}: not a slug"));
                }
            }
            "pattern" if rule == CATALOGUE_ID_PATTERN => {
                if !v.as_str().is_some_and(|s| {
                    (1..=64).contains(&s.len())
                        && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
                        && !s.starts_with('-')
                        && !s.ends_with('-')
                }) {
                    return Err(format!("{at}: not a catalogue id"));
                }
            }
            "pattern" if rule == CATALOGUE_HOST_PATTERN => {
                if !v.as_str().is_some_and(|s| (1..=253).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-'))
                {
                    return Err(format!("{at}: not a host"));
                }
            }
            "pattern" if rule.as_str().is_some_and(|r| r.starts_with("^(press ")) => {
                if !v.as_str().is_some_and(|s| {
                    STEP_VERBS.iter().any(|verb| s.starts_with(verb))
                        && !s.contains('\n')
                        && s.strip_prefix("width ")
                            .or_else(|| s.strip_prefix("text-zoom "))
                            .is_none_or(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
                }) {
                    return Err(format!("{at}: not a step the driver knows"));
                }
            }
            "pattern" if rule == HASH_PATTERN => {
                if !v.as_str().is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))) {
                    return Err(format!("{at}: not a signature"));
                }
            }
            "pattern" if rule == NAME_PATTERN => {
                let ok = v.as_str().is_some_and(|s| {
                    s.len() <= 32
                        && s.bytes().next().is_some_and(|b| b.is_ascii_lowercase())
                        && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
                });
                if !ok {
                    return Err(format!("{at}: not a backend name"));
                }
            }
            "pattern" if rule == IDENT_PATTERN => {
                if !v.as_str().is_some_and(|s| (1..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
                {
                    return Err(format!("{at}: not a name or id"));
                }
            }
            "pattern" if rule == ACTION_PATTERN => {
                let fine = |s: &str| {
                    s.is_empty()
                        || (s.len() <= 2048
                            && s.starts_with('/')
                            && !s.starts_with("//")
                            && !s.chars().any(|c| c.is_control() || c.is_whitespace() || "\"'<>\\?#`".contains(c)))
                };
                if !v.as_str().is_some_and(fine) {
                    return Err(format!("{at}: not an action"));
                }
            }
            "pattern" if rule == ISSUER_PATTERN => {
                let ok = v.as_str().is_some_and(|s| {
                    s.starts_with("https://") && s.len() > "https://".len() && !s.chars().any(|c| c.is_whitespace() || "@?#\\".contains(c))
                });
                if !ok {
                    return Err(format!("{at}: not an issuer address"));
                }
            }
            "pattern" if rule == PUBLIC_ADDRESS_PATTERN => {
                let ok = v.as_str().is_some_and(|s| {
                    let rest = s.strip_prefix("https://").or_else(|| s.strip_prefix("http://"));
                    rest.is_some_and(|r| !r.is_empty()) && !s.chars().any(|c| c.is_whitespace() || "@?#\\".contains(c))
                });
                if !ok {
                    return Err(format!("{at}: not a public address"));
                }
            }
            "pattern" if rule == COMPONENT_FILE_PATTERN => {
                let ok = v.as_str().and_then(|s| s.strip_prefix("components/")).and_then(|s| s.strip_suffix(".wasm")).is_some_and(|n| {
                    n.len() <= 32
                        && n.bytes().next().is_some_and(|b| b.is_ascii_lowercase())
                        && n.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
                });
                if !ok {
                    return Err(format!("{at}: not a component file"));
                }
            }
            "pattern" if rule == ORIGIN_PATTERN => {
                let ok = v
                    .as_str()
                    .and_then(|s| s.strip_prefix("https://"))
                    .is_some_and(|rest| !rest.is_empty() && !rest.chars().any(|c| c.is_whitespace() || "/?#@\\".contains(c)));
                if !ok {
                    return Err(format!("{at}: not an origin"));
                }
            }
            "uniqueItems" => {
                if let (Some(a), true) = (v.as_array(), rule == &Value::Bool(true))
                    && a.iter().enumerate().any(|(i, x)| a.iter().take(i).any(|y| y == x))
                {
                    return Err(format!("{at}: items are not unique"));
                }
            }
            "pattern" if rule == PERSON_PATTERN => {
                if !v.as_str().is_some_and(|s| s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') && !s.is_empty()) {
                    return Err(format!("{at}: not a person's id"));
                }
            }
            "pattern" if rule == DATA_PATTERN => {
                if !v.as_str().is_some_and(|s| s.starts_with("data:")) {
                    return Err(format!("{at}: not a data URL"));
                }
            }
            "format" => {
                if rule == "uri" {
                    if !v.as_str().is_some_and(|s| s.starts_with("https://") || s.starts_with("http://")) {
                        return Err(format!("{at}: not an address"));
                    }
                    continue;
                }
                if rule == "email" {
                    if !v.as_str().is_some_and(|s| s.split_once('@').is_some_and(|(l, d)| !l.is_empty() && d.contains('.'))) {
                        return Err(format!("{at}: not an email address"));
                    }
                    continue;
                }
                if rule == "date" {
                    if !v.as_str().is_some_and(|s| s.len() == 10 && date_time(&format!("{s}T00:00:00Z"))) {
                        return Err(format!("{at}: not a date"));
                    }
                    continue;
                }
                if rule != "date-time" {
                    return Err(format!("the validator does not know the format {rule}"));
                }
                if !v.as_str().is_some_and(date_time) {
                    return Err(format!("{at}: not an RFC 3339 date-time"));
                }
            }
            "maxProperties" => {
                if let Some(o) = v.as_object() {
                    let bound = rule.as_u64().ok_or("bad bound")?;
                    if o.len() as u64 > bound {
                        return Err(format!("{at}: {} properties against maxProperties {bound}", o.len()));
                    }
                }
            }
            "propertyNames" => {
                if let Some(o) = v.as_object() {
                    for name in o.keys() {
                        check(root, rule, &Value::String(name.clone()), &format!("{at}.{name} (the name)"))?;
                    }
                }
            }
            "pattern" if rule == TIME_ZONE_PATTERN => {
                // The site's time zone (#206e): parts split by `/`, each a letter and then letters, digits, `_`, `-` or `+`.
                let part = |p: &str| {
                    p.bytes().next().is_some_and(|b| b.is_ascii_alphabetic())
                        && p.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'+'))
                };
                if let Some(s) = v.as_str()
                    && !s.split('/').all(part)
                {
                    return Err(format!("{at}: {s:?} isn't shaped like an IANA time zone"));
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

/// An RFC 3339 date-time: `2026-11-28T09:30:00Z`, with optional fractions of a second and an offset instead of `Z`.
fn date_time(s: &str) -> bool {
    let b = s.as_bytes();
    let digits = |from: usize, n: usize| b.get(from..from + n).is_some_and(|d| d.iter().all(u8::is_ascii_digit));
    let at = |i: usize, c: u8| b.get(i) == Some(&c);
    if !(digits(0, 4)
        && at(4, b'-')
        && digits(5, 2)
        && at(7, b'-')
        && digits(8, 2)
        && (at(10, b'T') || at(10, b't'))
        && digits(11, 2)
        && at(13, b':')
        && digits(14, 2)
        && at(16, b':')
        && digits(17, 2))
    {
        return false;
    }
    let mut i = 19;
    if at(i, b'.') {
        i += 1;
        let start = i;
        while b.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        if i == start {
            return false;
        }
    }
    match b.get(i) {
        Some(b'Z' | b'z') => i + 1 == b.len(),
        Some(b'+' | b'-') => digits(i + 1, 2) && at(i + 3, b':') && digits(i + 4, 2) && i + 6 == b.len(),
        _ => false,
    }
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
