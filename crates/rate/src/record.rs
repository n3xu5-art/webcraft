//! The record of a rating (`rating.json`): written by the rating run and by nothing else. Its keys are sorted
//! (it is built as a JSON value, whose objects are ordered maps), so a run that finds the same things writes
//! the same bytes; and a run that finds the same things on another day, or at another commit, leaves the file
//! as it is rather than changing its date.

use std::path::Path;

use serde_json::{Map, Value, json};

use crate::checks::{Axis, Check, Reached, Verdict};

/// What a record is built from.
pub struct Inputs<'a> {
    pub checks: &'a [Check],
    pub a: &'a Reached,
    pub s: &'a Reached,
    pub letters: &'a str,
    pub code: &'a str,
    pub date: &'a str,
    pub commit: &'a str,
    pub browser: &'a str,
    pub hash: &'a str,
    pub entry_hash: &'a str,
    pub script_hash: &'a str,
    pub origins: &'a [String],
    pub storage: &'a [String],
}

fn verdict(v: Verdict) -> &'static str {
    match v {
        Verdict::Pass => "pass",
        Verdict::Fail => "fail",
        Verdict::Undecided => "undecided",
    }
}

/// The record as a JSON value.
pub fn build(i: &Inputs<'_>) -> Value {
    let checks: Vec<Value> = i
        .checks
        .iter()
        .map(|c| {
            let ladder = if c.axis == Axis::A { i.a } else { i.s };
            // A check above the level a ladder stopped at is shown, and doesn't count.
            let counted = c.level <= ladder.digit.saturating_add(1);
            let mut m = Map::new();
            m.insert("id".into(), json!(c.id));
            m.insert("axis".into(), json!(if c.axis == Axis::A { "A" } else { "S" }));
            m.insert("level".into(), json!(c.level));
            if let Some(rule) = c.rule {
                m.insert("rule".into(), json!(rule));
            }
            m.insert("result".into(), json!(verdict(c.verdict)));
            m.insert("sentence".into(), json!(c.sentence));
            m.insert("counted".into(), json!(counted));
            Value::Object(m)
        })
        .collect();
    json!({
        "code": i.code,
        "accessibility": i.a.digit,
        "security": i.s.digit,
        "letters": i.letters,
        "stoppedBy": { "accessibility": i.a.stopped_by, "security": i.s.stopped_by },
        "checks": checks,
        "date": i.date,
        "commit": i.commit,
        "browser": i.browser,
        "hash": i.hash,
        "entryHash": i.entry_hash,
        "scriptHash": i.script_hash,
        "origins": i.origins,
        "storage": i.storage,
        "manual": Vec::<Value>::new(),
    })
}

/// The text of a record: pretty, sorted, with a final newline.
pub fn text(record: &Value) -> String {
    let mut s = serde_json::to_string_pretty(record).unwrap_or_default();
    s.push('\n');
    s
}

/// Whether two records say the same thing: everything but the day and the commit.
pub fn same_findings(a: &Value, b: &Value) -> bool {
    let strip = |v: &Value| {
        let mut v = v.clone();
        if let Some(m) = v.as_object_mut() {
            m.remove("date");
            m.remove("commit");
        }
        v
    };
    strip(a) == strip(b)
}

/// Writes `record` to `path` unless the file already says the same; returns whether it wrote.
pub fn write(path: &Path, record: &Value) -> Result<bool, String> {
    if let Ok(existing) = std::fs::read_to_string(path)
        && let Ok(old) = serde_json::from_str::<Value>(&existing)
        && same_findings(&old, record)
    {
        return Ok(false);
    }
    std::fs::write(path, text(record)).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(true)
}
