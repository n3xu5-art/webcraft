//! The values a request carries and a flow passes along, and the one check every value gets (`docs/design.md` §18.1, §18.4).
//!
//! A request is read into [`Value`]s field by field, against the fields of the flow's trigger and nothing else, before any node
//! runs. A value fits a kind by the model's own rule ([`webcraft_model::literal_ok`], the one that judges a literal written in a
//! site file), so what `serve` takes and what the exported schema and SQL say are the same limits. A refusal names the field and
//! what it should be; it never repeats what was sent.

use std::collections::BTreeMap;

use serde_json::{Map, Number};
use webcraft_model::{Field, FieldKind, Literal, MAX_LIST_LIMIT, PERSON_ID_CHARS, literal_ok};

/// A value in a request or between nodes.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// Any text kind: text, long text, email, address, day, moment, choice and a row's id.
    Text(String),
    Number(f64),
    Bool(bool),
    List(Vec<Value>),
}

/// A request that doesn't match the fields: which one, and what it should have been. No value sent is in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub field: String,
    pub why: String,
}

impl Refusal {
    pub(crate) fn new(field: &str, why: impl Into<String>) -> Self {
        Self { field: field.to_owned(), why: why.into() }
    }
}

/// The most characters of a row's id a request may name.
const MAX_ID_CHARS: usize = 64;
/// The most characters a number is written with.
const MAX_NUMBER_CHARS: usize = 64;
/// The most `name=value` pairs of a form or query read; a hostile body can't make more work than this.
pub const MAX_PAIRS: usize = 1000;

/// What a field must be, in words ("an email address"), for a refusal.
pub fn expect(kind: &FieldKind) -> String {
    match kind {
        FieldKind::Text { max } => format!("text of at most {max} characters on one line"),
        FieldKind::LongText { max } => format!("text of at most {max} characters"),
        FieldKind::Email => "an email address".to_owned(),
        FieldKind::Url => "an http or https address".to_owned(),
        FieldKind::Number { min, max, whole } => {
            let what = if *whole { "a whole number" } else { "a number" };
            match (min, max) {
                (Some(lo), Some(hi)) => format!("{what} from {lo} to {hi}"),
                (Some(lo), None) => format!("{what} of at least {lo}"),
                (None, Some(hi)) => format!("{what} of at most {hi}"),
                (None, None) => what.to_owned(),
            }
        }
        FieldKind::Bool => "yes or no".to_owned(),
        FieldKind::Date => "a day written YYYY-MM-DD".to_owned(),
        FieldKind::DateTime => "a date and time written as RFC 3339".to_owned(),
        FieldKind::Choice { options } => format!("one of: {}", options.join(", ")),
        FieldKind::Ref { .. } => "the id of a row".to_owned(),
        FieldKind::Sealed => "a sealed message".to_owned(),
        FieldKind::Picture { .. } => "a picture: a JPEG, PNG or WebP file".to_owned(),
        FieldKind::SealedPicture => "a sealed picture".to_owned(),
        FieldKind::Person => format!("a person's id: {PERSON_ID_CHARS} letters, digits, - and _"),
        FieldKind::List { of } => format!("a list of at most {MAX_LIST_LIMIT}, each {}", expect(of)),
    }
}

/// Whether `value` is a value of `kind`: the model's rule for a literal, and for a row's id and a list the bounds below.
pub fn fits(kind: &FieldKind, value: &Value) -> bool {
    match (kind, value) {
        (FieldKind::Ref { .. }, Value::Text(t)) => !t.is_empty() && t.chars().count() <= MAX_ID_CHARS && !t.chars().any(char::is_control),
        (FieldKind::Person, Value::Text(t)) => person_id_ok(t),
        (FieldKind::Sealed, Value::Text(t)) => webcraft_model::sealed_ok(t),
        // Its id, which is made here: nothing a request says is ever read as one.
        (kind @ (FieldKind::Picture { .. } | FieldKind::SealedPicture), Value::Text(t)) => crate::pictures::id_fits(kind, t),
        (FieldKind::List { of }, Value::List(items)) => items.len() <= MAX_LIST_LIMIT as usize && items.iter().all(|i| fits(of, i)),
        (FieldKind::Number { .. }, Value::Number(n)) => literal_ok(kind, &Literal::Number(*n)).is_ok(),
        (FieldKind::Bool, Value::Bool(_)) => true,
        (
            FieldKind::Text { .. }
            | FieldKind::LongText { .. }
            | FieldKind::Email
            | FieldKind::Url
            | FieldKind::Date
            | FieldKind::DateTime
            | FieldKind::Choice { .. },
            Value::Text(t),
        ) => literal_ok(kind, &Literal::Text(t.clone())).is_ok(),
        _ => false,
    }
}

/// Whether `text` is a person's opaque id: base64url without padding, [`PERSON_ID_CHARS`] characters (a SHA-256).
fn person_id_ok(text: &str) -> bool {
    text.len() == PERSON_ID_CHARS as usize && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// A browser's line ends and tabs in a long text, as the one-character-for-one text the model's rule takes.
fn long_text(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n").replace('\t', " ")
}

/// Whether a kind is read as text and is empty when its text is.
fn is_texty(kind: &FieldKind) -> bool {
    !matches!(kind, FieldKind::Number { .. } | FieldKind::Bool | FieldKind::List { .. })
}

/// One text of a form or query read as a value of `kind`; `None` when it can't be read as one.
fn parse_text(kind: &FieldKind, raw: &str) -> Option<Value> {
    match kind {
        FieldKind::Number { .. } => {
            let text = raw.trim();
            if text.len() > MAX_NUMBER_CHARS {
                return None;
            }
            text.parse::<f64>().ok().filter(|n| n.is_finite()).map(Value::Number)
        }
        FieldKind::Bool => Some(Value::Bool(!matches!(raw.trim(), "false" | "0" | "off" | "no"))),
        FieldKind::LongText { .. } => Some(Value::Text(long_text(raw))),
        FieldKind::Email | FieldKind::Url | FieldKind::Date | FieldKind::DateTime | FieldKind::Person => Some(Value::Text(raw.trim().to_owned())),
        // A form or query can't carry one: the model refuses such a trigger, and only a seal node makes one.
        FieldKind::Sealed | FieldKind::SealedPicture => None,
        // Only a file is one (`crate::pictures`).
        FieldKind::Picture { .. } => None,
        FieldKind::List { .. } => None,
        _ => Some(Value::Text(raw.to_owned())),
    }
}

pub(crate) fn wrong(field: &Field) -> Refusal {
    Refusal::new(&field.name, format!("must be {}", expect(&field.kind)))
}

pub(crate) fn missing(field: &Field) -> Refusal {
    Refusal::new(&field.name, "is required")
}

/// The request of a form or a query, read against `fields`: every field of the flow, once, by its kind. A field the flow doesn't
/// name is ignored (a browser sends a submit button's name); one named twice (except a list) is refused.
pub fn from_pairs(fields: &[Field], pairs: &[(String, String)]) -> Result<BTreeMap<String, Value>, Refusal> {
    let mut out = BTreeMap::new();
    for field in fields {
        let sent: Vec<&str> = pairs.iter().filter(|(k, _)| *k == field.name).map(|(_, v)| v.as_str()).collect();
        let value = match &field.kind {
            FieldKind::Bool => {
                // A checkbox sends its name when checked and nothing when not.
                let on = sent.iter().any(|v| !matches!(v.trim(), "false" | "0" | "off" | "no"));
                if field.required && !on {
                    return Err(missing(field));
                }
                Some(Value::Bool(on))
            }
            FieldKind::List { of } => {
                let items: Vec<&&str> = sent.iter().filter(|v| !v.is_empty()).collect();
                if items.is_empty() {
                    if field.required {
                        return Err(missing(field));
                    }
                    Some(Value::List(Vec::new()))
                } else {
                    let mut list = Vec::with_capacity(items.len().min(MAX_LIST_LIMIT as usize));
                    for item in items {
                        list.push(parse_text(of, item).ok_or_else(|| wrong(field))?);
                    }
                    Some(Value::List(list))
                }
            }
            kind => match sent.as_slice() {
                [] => None,
                [one] => {
                    // Nothing but spaces says nothing, so it doesn't stand in for what a field must have.
                    if one.trim().is_empty() { None } else { Some(parse_text(kind, one).ok_or_else(|| wrong(field))?) }
                }
                _ => return Err(Refusal::new(&field.name, "was sent more than once")),
            },
        };
        match value {
            Some(v) => {
                if !fits(&field.kind, &v) {
                    return Err(wrong(field));
                }
                out.insert(field.name.clone(), v);
            }
            None if field.required => return Err(missing(field)),
            None => {}
        }
    }
    Ok(out)
}

/// One JSON value read as a value of `kind`; `None` when it isn't of that shape.
fn from_json_value(kind: &FieldKind, json: &serde_json::Value) -> Option<Value> {
    match (kind, json) {
        (FieldKind::Number { .. }, serde_json::Value::Number(n)) => n.as_f64().filter(|n| n.is_finite()).map(Value::Number),
        (FieldKind::Bool, serde_json::Value::Bool(b)) => Some(Value::Bool(*b)),
        (FieldKind::LongText { .. }, serde_json::Value::String(s)) => Some(Value::Text(long_text(s))),
        (FieldKind::List { of }, serde_json::Value::Array(items)) => {
            if items.len() > MAX_LIST_LIMIT as usize {
                return None;
            }
            items.iter().map(|i| from_json_value(of, i)).collect::<Option<Vec<_>>>().map(Value::List)
        }
        (FieldKind::Number { .. } | FieldKind::Bool | FieldKind::List { .. } | FieldKind::Picture { .. } | FieldKind::SealedPicture, _) => None,
        (_, serde_json::Value::String(s)) => Some(Value::Text(s.clone())),
        _ => None,
    }
}

/// The request of a JSON body, read against `fields`. As the exported schema says, nothing else is allowed in it.
pub fn from_json(fields: &[Field], body: &Map<String, serde_json::Value>) -> Result<BTreeMap<String, Value>, Refusal> {
    if body.keys().any(|k| !fields.iter().any(|f| f.name == *k)) {
        // Never repeated: a hostile name can be as long as the body.
        return Err(Refusal::new("", "the request has a field this flow doesn't take"));
    }
    let mut out = BTreeMap::new();
    for field in fields {
        let value = match body.get(&field.name) {
            None | Some(serde_json::Value::Null) => None,
            Some(serde_json::Value::String(s)) if s.trim().is_empty() && is_texty(&field.kind) => None,
            Some(json) => Some(from_json_value(&field.kind, json).ok_or_else(|| wrong(field))?),
        };
        match value {
            Some(v) => {
                if !fits(&field.kind, &v) {
                    return Err(wrong(field));
                }
                out.insert(field.name.clone(), v);
            }
            None if field.required => return Err(missing(field)),
            None => {}
        }
    }
    Ok(out)
}

/// A value as JSON: a whole number as an integer.
pub fn to_json(value: &Value) -> serde_json::Value {
    match value {
        Value::Text(t) => serde_json::Value::String(t.clone()),
        Value::Bool(b) => serde_json::Value::Bool(*b),
        Value::Number(n) => number_json(*n),
        Value::List(items) => serde_json::Value::Array(items.iter().map(to_json).collect()),
    }
}

fn number_json(n: f64) -> serde_json::Value {
    // 2^53: every whole number up to it is an f64 exactly.
    if n.fract() == 0.0 && n.abs() < 9_007_199_254_740_992.0 {
        return serde_json::Value::Number(Number::from(n as i64));
    }
    Number::from_f64(n).map_or(serde_json::Value::Null, serde_json::Value::Number)
}

/// A value from what was stored for a list (a JSON array of the list's items); `None` when it isn't one of `of`.
pub fn from_stored_list(of: &FieldKind, text: &str) -> Option<Value> {
    match serde_json::from_str::<serde_json::Value>(text).ok()? {
        json @ serde_json::Value::Array(_) => from_json_value(&FieldKind::List { of: Box::new(of.clone()) }, &json),
        _ => None,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect()
    }

    fn fields() -> Vec<Field> {
        vec![
            Field::new("n", FieldKind::Number { min: Some(1.0), max: Some(9.0), whole: true }).required(),
            Field::new("pick", FieldKind::Choice { options: vec!["a".to_owned(), "b".to_owned()] }),
            Field::new("agree", FieldKind::Bool),
            Field::new("tags", FieldKind::List { of: Box::new(FieldKind::Choice { options: vec!["x".to_owned(), "y".to_owned()] }) }),
            Field::new("when", FieldKind::Date),
        ]
    }

    #[test]
    fn a_form_is_read_by_the_kinds_of_its_fields() {
        let got = from_pairs(
            &fields(),
            &pairs(&[("n", " 4 "), ("pick", "b"), ("agree", "on"), ("tags", "x"), ("tags", "y"), ("when", "2026-12-03"), ("extra", "ignored")]),
        )
        .unwrap();
        assert_eq!(got["n"], Value::Number(4.0));
        assert_eq!(got["pick"], Value::Text("b".to_owned()));
        assert_eq!(got["agree"], Value::Bool(true));
        assert_eq!(got["tags"], Value::List(vec![Value::Text("x".to_owned()), Value::Text("y".to_owned())]));
        assert!(!got.contains_key("extra"));
        // An unchecked box is a no, and no tags an empty list; neither is required.
        let got = from_pairs(&fields(), &pairs(&[("n", "1")])).unwrap();
        assert_eq!((got["agree"].clone(), got["tags"].clone()), (Value::Bool(false), Value::List(vec![])));
    }

    #[test]
    fn what_doesnt_fit_names_its_field() {
        let bad = |list: &[(&str, &str)]| from_pairs(&fields(), &pairs(list)).unwrap_err().field;
        assert_eq!(bad(&[("n", "10")]), "n");
        assert_eq!(bad(&[("n", "2.5")]), "n");
        assert_eq!(bad(&[("n", "NaN")]), "n");
        assert_eq!(bad(&[("n", "1e999")]), "n");
        assert_eq!(bad(&[("n", "")]), "n");
        assert_eq!(bad(&[("n", "1"), ("pick", "c")]), "pick");
        assert_eq!(bad(&[("n", "1"), ("tags", "z")]), "tags");
        assert_eq!(bad(&[("n", "1"), ("when", "2026-02-30")]), "when");
        assert_eq!(bad(&[("n", "1"), ("n", "2")]), "n");
    }

    #[test]
    fn json_is_read_by_the_same_kinds() {
        let body = |v: serde_json::Value| v.as_object().cloned().unwrap();
        let got = from_json(&fields(), &body(serde_json::json!({"n": 3, "agree": false, "tags": ["y"]}))).unwrap();
        assert_eq!((got["n"].clone(), got["agree"].clone()), (Value::Number(3.0), Value::Bool(false)));
        for bad in [
            serde_json::json!({"n": "3"}),
            serde_json::json!({"n": 3, "agree": "yes"}),
            serde_json::json!({"n": 3, "tags": "x"}),
            serde_json::json!({"n": 3, "tags": [1]}),
            serde_json::json!({"n": null}),
            serde_json::json!({"n": 3, "zzz": 1}),
        ] {
            assert!(from_json(&fields(), &body(bad)).is_err());
        }
    }

    #[test]
    fn a_person_is_read_as_an_opaque_id_of_43_url_safe_characters() {
        let id = "A".repeat(43);
        let who = vec![Field::new("who", FieldKind::Person).required()];
        let got = from_pairs(&who, &pairs(&[("who", &id)])).unwrap();
        assert_eq!(got["who"], Value::Text(id.clone()));
        let mixed = "abcDEF012-_".repeat(4)[..43].to_owned();
        assert!(from_json(&who, &serde_json::json!({"who": mixed}).as_object().cloned().unwrap()).is_ok());
        for bad in [
            "",
            "short",
            &"A".repeat(42),
            &"A".repeat(44),
            &format!("{}+", "A".repeat(42)),
            &format!("{}=", "A".repeat(42)),
            &format!("{}é", "A".repeat(41)),
        ] {
            assert_eq!(from_pairs(&who, &pairs(&[("who", bad)])).unwrap_err().field, "who", "{bad:?}");
        }
        assert!(expect(&FieldKind::Person).contains("43"));
        // As text a person fits the kind's own check, never another kind's.
        assert!(fits(&FieldKind::Person, &Value::Text(id)));
        assert!(!fits(&FieldKind::Person, &Value::Number(1.0)));
    }
}
