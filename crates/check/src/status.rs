//! Reading a served site's own status (`docs/status.md`): the JSON `webcraft-cli serve --status …` answers at
//! `/.well-known/webcraft-status`. The editor's Status tab shows a few of its counts (issue 69). Only version 1 is read; any other
//! answer is said to be one this WebCraft doesn't read, never guessed at.
//!
//! The answer comes from a server and is not trusted: it is read up to [`STATUS_CAP`], every name and reason in it is cut to a short
//! line with no control characters, and at most [`MAX_ENTRIES`] of each list are kept.

use serde_json::{Map, Value};
use url::Url;

use crate::fetch::{Fetcher, Method};

/// The path the status listener answers.
pub const STATUS_PATH: &str = "/.well-known/webcraft-status";
/// The most of a status answer read.
pub const STATUS_CAP: u64 = 1024 * 1024;
/// The most flows, collections or services kept from one answer.
pub const MAX_ENTRIES: usize = 500;
/// How many messages a service's outbox holds before a flow that sends fails (`docs/status.md`, `services`; `webcraft-serve`'s
/// `MAX_OUTBOX`).
pub const OUTBOX_LIMIT: u64 = 10_000;

/// The messages a served site's outbox may hold, to judge how full it is: `check.outbox` in `[limits]` ([`OUTBOX_LIMIT`] by default,
/// `u64::MAX` for no limit).
pub fn outbox_limit() -> u64 {
    webcraft_model::limits::most_bytes(webcraft_model::limits::current().check.outbox)
}
/// The longest name or reason kept.
const MAX_TEXT: usize = 200;

/// What a status address answered.
#[derive(Clone, Debug, PartialEq)]
pub enum ServedStatus {
    /// A version 1 answer.
    V1(StatusV1),
    /// The server answered version 1 but couldn't read its own database (`{"version": 1, "error": …}`).
    Failed(String),
    /// An answer this WebCraft doesn't read: another version, or not a status at all. The words say what it was.
    NotRead(String),
}

/// The counts the Status tab shows from a version 1 answer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StatusV1 {
    /// Each flow, by its id, in the order of their ids.
    pub flows: Vec<FlowCounts>,
    /// Rows in each collection, by its name.
    pub rows: Vec<(String, u64)>,
    /// The operator's mail files: waiting, and the most the folder holds.
    pub mail: (u64, u64),
    /// Each service's outbox: its id and the messages waiting (against [`outbox_limit`]).
    pub outboxes: Vec<(String, u64)>,
    /// Posts refused by the rate limit since the start.
    pub rate_limited: u64,
}

/// One flow's counts since the server started.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FlowCounts {
    pub id: String,
    pub runs: u64,
    pub failures: u64,
    pub refused: u64,
    /// The last failure's reason, if it failed.
    pub last_failure: Option<String>,
}

/// The address to ask: the one given, with [`STATUS_PATH`] when it names no path. An address that is not `http` or `https`, or has a
/// password in it, is an error sentence.
pub fn status_url(address: &str) -> Result<Url, String> {
    let mut url = crate::parse_address(address.trim())?;
    if url.path() == "/" || url.path().is_empty() {
        url.set_path(STATUS_PATH);
    }
    Ok(url)
}

/// Asks `address` for its status, once. A server that can't be reached is an error sentence; any answer is read by [`read_status`].
pub fn fetch_status(address: &str) -> Result<ServedStatus, String> {
    let url = status_url(address)?;
    let reply = Fetcher::new().once(Method::Get, &url, STATUS_CAP, None)?;
    if reply.truncated {
        return Ok(ServedStatus::NotRead("the answer is longer than a status answer can be".to_owned()));
    }
    if !(200..300).contains(&reply.status) && reply.status != 503 {
        return Ok(ServedStatus::NotRead(format!("the server answered {} instead of a status", reply.status)));
    }
    Ok(read_status(&reply.body))
}

/// Reads a status answer's body. Never fails: an answer it can't read is [`ServedStatus::NotRead`] with the reason.
pub fn read_status(body: &[u8]) -> ServedStatus {
    let Ok(value) = serde_json::from_slice::<Value>(body) else {
        return ServedStatus::NotRead("the answer isn't JSON".to_owned());
    };
    let Some(top) = value.as_object() else {
        return ServedStatus::NotRead("the answer isn't a JSON object".to_owned());
    };
    match top.get("version") {
        Some(v) if v.as_u64() == Some(1) => {}
        Some(v) => return ServedStatus::NotRead(format!("it is version {}, and only version 1 is read", line(&short_value(v)))),
        None => return ServedStatus::NotRead("it has no version".to_owned()),
    }
    if let Some(error) = top.get("error") {
        return ServedStatus::Failed(line(error.as_str().unwrap_or("no reason given")));
    }
    match read_v1(top) {
        Ok(status) => ServedStatus::V1(status),
        Err(missing) => ServedStatus::NotRead(format!("it says version 1 but {missing}")),
    }
}

fn read_v1(top: &Map<String, Value>) -> Result<StatusV1, String> {
    let object = |map: &Map<String, Value>, key: &str, whole: &str| -> Result<Map<String, Value>, String> {
        map.get(key).and_then(Value::as_object).cloned().ok_or_else(|| format!("{whole} is missing or not an object"))
    };
    let count = |map: &Map<String, Value>, key: &str, whole: &str| -> Result<u64, String> {
        map.get(key).and_then(Value::as_u64).ok_or_else(|| format!("{whole} is missing or not a count"))
    };
    let mut flows = Vec::new();
    for (id, flow) in object(top, "flows", "flows")?.iter().take(MAX_ENTRIES) {
        let flow = flow.as_object().ok_or_else(|| format!("flow {} is not an object", line(id)))?;
        let whole = |field: &str| format!("flow {}'s {field}", line(id));
        flows.push(FlowCounts {
            id: line(id),
            runs: count(flow, "runs", &whole("runs"))?,
            failures: count(flow, "failures", &whole("failures"))?,
            refused: count(flow, "refused", &whole("refused"))?,
            last_failure: flow.get("last_failure").and_then(Value::as_str).map(line),
        });
    }
    let storage = object(top, "storage", "storage")?;
    let mut rows = Vec::new();
    for (name, n) in object(&storage, "rows", "storage.rows")?.iter().take(MAX_ENTRIES) {
        rows.push((line(name), n.as_u64().ok_or_else(|| format!("the rows of {} are not a count", line(name)))?));
    }
    let mail = object(&storage, "mail", "storage.mail")?;
    let mail = (count(&mail, "waiting", "storage.mail.waiting")?, count(&mail, "limit", "storage.mail.limit")?);
    let mut outboxes = Vec::new();
    for (id, service) in object(top, "services", "services")?.iter().take(MAX_ENTRIES) {
        let whole = format!("service {}'s outbox", line(id));
        let outbox = service.get("outbox").and_then(Value::as_object).ok_or_else(|| format!("{whole} is missing"))?;
        outboxes.push((line(id), count(outbox, "waiting", &format!("{whole} waiting count"))?));
    }
    let rate_limited = count(&object(top, "rate", "rate")?, "limited", "rate.limited")?;
    Ok(StatusV1 { flows, rows, mail, outboxes, rate_limited })
}

/// A value as a few characters, for saying which version an answer claimed.
fn short_value(value: &Value) -> String {
    match value {
        Value::String(s) => format!("{s:?}"),
        other => other.to_string(),
    }
}

/// A server's words cut to one short line with no control characters.
fn line(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).take(MAX_TEXT).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANSWER: &str = r#"{
        "version": 1, "webcraft": "0.1.0", "started": "2026-12-14T00:00:00Z", "uptime_s": 60,
        "site": {"pages": 2, "problems": {}},
        "flows": {"contact": {"runs": 12, "failures": 1, "refused": 2, "last_failure": "the time limit"},
                  "signup": {"runs": 3, "failures": 0, "refused": 0, "last_failure": null}},
        "pages": {},
        "storage": {"db_bytes": 4096, "rows": {"messages": 40, "people": 7}, "mail": {"waiting": 3, "limit": 1000}},
        "schedules": {},
        "services": {"site": {"outbox": {"waiting": 2, "oldest_age_s": 5, "dead": 0}, "inbox": {"count": 1}}},
        "rate": {"limited": 4},
        "canary": {}, "sealing": {}
    }"#;

    #[test]
    fn a_version_1_answer_gives_its_counts() {
        let ServedStatus::V1(s) = read_status(ANSWER.as_bytes()) else { panic!("not read") };
        assert_eq!(s.flows.len(), 2);
        assert_eq!(s.flows[0], FlowCounts { id: "contact".into(), runs: 12, failures: 1, refused: 2, last_failure: Some("the time limit".into()) });
        assert_eq!(s.flows[1].last_failure, None);
        assert_eq!(s.rows, vec![("messages".to_owned(), 40), ("people".to_owned(), 7)]);
        assert_eq!(s.mail, (3, 1000));
        assert_eq!(s.outboxes, vec![("site".to_owned(), 2)]);
        assert_eq!(s.rate_limited, 4);
    }

    #[test]
    fn another_version_or_shape_is_said_not_guessed() {
        assert_eq!(read_status(br#"{"version": 2, "flows": {}}"#), ServedStatus::NotRead("it is version 2, and only version 1 is read".into()));
        assert_eq!(read_status(br#"{"version": "1"}"#), ServedStatus::NotRead("it is version \"1\", and only version 1 is read".into()));
        assert_eq!(read_status(b"{}"), ServedStatus::NotRead("it has no version".into()));
        assert_eq!(read_status(b"<html>"), ServedStatus::NotRead("the answer isn't JSON".into()));
        assert_eq!(read_status(b"[1]"), ServedStatus::NotRead("the answer isn't a JSON object".into()));
        assert_eq!(
            read_status(br#"{"version": 1, "flows": {}}"#),
            ServedStatus::NotRead("it says version 1 but storage is missing or not an object".into())
        );
        assert_eq!(read_status(br#"{"version": 1, "error": "the database is locked"}"#), ServedStatus::Failed("the database is locked".into()));
    }

    #[test]
    fn a_servers_words_are_cut_to_a_line() {
        let long = "x".repeat(1000);
        let body = ANSWER.replace("the time limit", &format!("a\\nb{long}"));
        let ServedStatus::V1(s) = read_status(body.as_bytes()) else { panic!("not read") };
        let reason = s.flows[0].last_failure.clone().unwrap_or_default();
        assert!(reason.starts_with("ab"));
        assert_eq!(reason.chars().count(), MAX_TEXT);
    }

    #[test]
    fn the_address_gets_the_status_path_when_it_names_none() {
        assert_eq!(status_url("http://127.0.0.1:8081").map(String::from).as_deref(), Ok("http://127.0.0.1:8081/.well-known/webcraft-status"));
        assert_eq!(status_url(" http://127.0.0.1:8081/ ").map(String::from).as_deref(), Ok("http://127.0.0.1:8081/.well-known/webcraft-status"));
        assert_eq!(status_url("https://ops.example.org/s").map(String::from).as_deref(), Ok("https://ops.example.org/s"));
        assert!(status_url("ftp://example.org").is_err());
        assert!(status_url("http://a:b@example.org").is_err());
    }
}
