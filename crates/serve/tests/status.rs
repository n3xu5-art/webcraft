//! The operator's status end to end (WC-22d): a real server and a real status listener on free ports, against the contact example
//! and one more site whose flows can fail.

mod common;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{Reply, request};
use serde_json::{Value, json};
use webcraft_model::Site;
use webcraft_model::file::from_json;
use webcraft_serve::{Options, Running, STATUS_PATH, start};
/// No limit on posts.
const NO_POST_LIMIT: (u64, u64) = (0, 0);
/// The default post limit: 60 at once, 3600 an hour back.
const DEFAULT_POSTS: (u64, u64) = (60, 3600);

const CONTACT: &str = include_str!("../../../docs/examples/wc13b1/contact.webcraft");
const SCHEMA: &str = include_str!("../../../docs/status.schema.json");

async fn http(addr: SocketAddr, method: &str, path: &str, content_type: Option<&str>, body: &[u8]) -> Reply {
    let headers: Vec<(&str, &str)> = content_type.map(|t| ("Content-Type", t)).into_iter().collect();
    request(addr, method, path, &headers, body).await
}

async fn get(addr: SocketAddr, path: &str) -> Reply {
    http(addr, "GET", path, None, b"").await
}

async fn post_form(addr: SocketAddr, path: &str, body: &str) -> Reply {
    http(addr, "POST", path, Some("application/x-www-form-urlencoded"), body.as_bytes()).await
}

async fn status(s: &Fixture) -> Reply {
    get(s.status, STATUS_PATH).await
}

struct Fixture {
    running: Running,
    addr: SocketAddr,
    status: SocketAddr,
    log: Arc<Mutex<Vec<String>>>,
}

fn folder(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("status-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn options(data: PathBuf, posts: (u64, u64), log: &Arc<Mutex<Vec<String>>>) -> Options {
    let sink = log.clone();
    let mut options = Options::new("127.0.0.1:0".parse().expect("an address"), data);
    options.limits.set_posts(posts.0, posts.1);
    options.status = Some("127.0.0.1:0".parse().expect("an address"));
    options.log = Arc::new(move |line| {
        if let Ok(mut lines) = sink.lock() {
            lines.push(line.to_owned());
        }
    });
    options
}

async fn launch(site: Site, name: &str, posts: (u64, u64)) -> Fixture {
    let log = Arc::new(Mutex::new(Vec::new()));
    let running = start(site, options(folder(name), posts, &log)).await.expect("starts");
    let (addr, status) = (running.addr(), running.status_addr().expect("a status address"));
    Fixture { running, addr, status, log }
}

fn contact() -> Site {
    from_json(CONTACT).expect("the example opens")
}

async fn contact_server(name: &str) -> Fixture {
    launch(contact(), name, NO_POST_LIMIT).await
}

/// What was logged after the two start-up lines (which name the operator's own addresses).
fn lines(s: &Fixture) -> String {
    s.log.lock().map(|l| l.iter().skip(2).cloned().collect::<Vec<_>>().join("\n")).unwrap_or_default()
}

// A small check of a value against the schema file: the parts of JSON Schema 2020-12 that file uses (type, const, required,
// properties, additionalProperties, minimum, and a date-time format on strings). No validator crate is in the workspace.
fn is_type(value: &Value, name: &str) -> bool {
    match name {
        "object" => value.is_object(),
        "string" => value.is_string(),
        "boolean" => value.is_boolean(),
        "integer" => value.is_u64() || value.is_i64(),
        "null" => value.is_null(),
        _ => false,
    }
}

fn validate(value: &Value, schema: &Value, root: &Value, at: &str, errors: &mut Vec<String>) {
    // A reference into the schema's own `$defs` (`#/$defs/name`).
    if let Some(target) = schema.get("$ref").and_then(Value::as_str).and_then(|r| r.strip_prefix('#')).and_then(|path| root.pointer(path)) {
        return validate(value, target, root, at, errors);
    }
    if let Some(c) = schema.get("const")
        && c != value
    {
        errors.push(format!("{at}: not {c}"));
    }
    if let Some(t) = schema.get("type") {
        let names: Vec<&str> = match t {
            Value::String(s) => vec![s.as_str()],
            Value::Array(a) => a.iter().filter_map(Value::as_str).collect(),
            _ => Vec::new(),
        };
        if !names.iter().any(|n| is_type(value, n)) {
            errors.push(format!("{at}: not of type {names:?}"));
            return;
        }
    }
    if let (Some(min), Some(n)) = (schema.get("minimum").and_then(Value::as_i64), value.as_i64())
        && n < min
    {
        errors.push(format!("{at}: under {min}"));
    }
    if schema.get("format").and_then(Value::as_str) == Some("date-time")
        && let Some(text) = value.as_str()
        && chrono::DateTime::parse_from_rfc3339(text).is_err()
    {
        errors.push(format!("{at}: not a date-time"));
    }
    if let Some(object) = value.as_object() {
        for key in schema.get("required").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
            if !object.contains_key(key) {
                errors.push(format!("{at}: missing {key}"));
            }
        }
        let properties = schema.get("properties").and_then(Value::as_object);
        for (key, v) in object {
            let child = format!("{at}/{key}");
            match (properties.and_then(|p| p.get(key)), schema.get("additionalProperties")) {
                (Some(s), _) => validate(v, s, root, &child, errors),
                (None, Some(Value::Bool(false))) => errors.push(format!("{child}: not allowed")),
                (None, Some(s @ Value::Object(_))) => validate(v, s, root, &child, errors),
                (None, _) => {}
            }
        }
    }
}

fn matches_schema(value: &Value) -> Vec<String> {
    let schema: Value = serde_json::from_str(SCHEMA).expect("the schema is JSON");
    assert_eq!(schema["$schema"], "https://json-schema.org/draft/2020-12/schema");
    let mut errors = Vec::new();
    validate(value, &schema, &schema, "", &mut errors);
    errors
}

/// The contact site with a flow that fails when it runs: its Store has a field nothing is wired to, as serve's own fault test has it.
fn failing() -> Site {
    let mut file: Value = serde_json::from_str(CONTACT).expect("json");
    file["site"]["backend"]["flows"][0]["nodes"][1]["inputs"].as_object_mut().expect("inputs").remove("email");
    from_json(&file.to_string()).expect("opens")
}

const GOOD: &str = "name=Ada+Lovelace&email=ada%40example.org&message=Hello%0D%0Athere";

#[tokio::test]
async fn status_is_off_unless_asked_for() {
    let log = Arc::new(Mutex::new(Vec::new()));
    let mut o = options(folder("off"), DEFAULT_POSTS, &log);
    o.status = None;
    let running = start(contact(), o).await.expect("starts");
    assert_eq!(running.status_addr(), None);
    assert_eq!(get(running.addr(), STATUS_PATH).await.status, 404);
    running.stop().await;
}

#[tokio::test]
async fn an_address_beyond_this_machine_is_refused_without_status_public() {
    let log = Arc::new(Mutex::new(Vec::new()));
    let mut o = options(folder("public"), DEFAULT_POSTS, &log);
    o.status = Some("0.0.0.0:0".parse().expect("an address"));
    let Err(why) = start(contact(), o).await else { panic!("it should be refused") };
    let why = why.to_string();
    assert!(why.contains("0.0.0.0:0") && why.contains("--status-public"), "{why}");

    // With the flag it starts, and says in the log that anyone who can reach it can read it.
    let mut o = options(folder("public2"), DEFAULT_POSTS, &log);
    o.status = Some("0.0.0.0:0".parse().expect("an address"));
    o.status_public = true;
    let running = start(contact(), o).await.expect("starts");
    let logged = log.lock().map(|l| l.join("\n")).unwrap_or_default();
    assert!(logged.contains("anyone who can reach this address can read it"), "{logged}");
    running.stop().await;
}

#[tokio::test]
async fn the_answer_matches_its_schema_and_carries_the_right_headers() {
    let s = contact_server("schema").await;
    let r = status(&s).await;
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(r.header("content-type"), Some("application/json"));
    assert_eq!(r.header("cache-control"), Some("no-store"));
    assert_eq!(r.header("x-content-type-options"), Some("nosniff"));
    assert!(r.headers.iter().all(|(k, _)| !k.to_ascii_lowercase().starts_with("access-control-")), "no CORS headers");
    let body = r.json();
    let errors = matches_schema(&body);
    assert!(errors.is_empty(), "{errors:?} in {body}");
    assert_eq!(body["version"], 1);
    assert_eq!(body["site"]["pages"], contact().pages.len());
    assert_eq!(body["flows"]["contact"], json!({"runs": 0, "failures": 0, "refused": 0, "last_failure": null}));
    assert_eq!(body["storage"]["rows"]["messages"], 0);
    assert_eq!(body["storage"]["mail"], json!({"waiting": 0, "limit": 10000}));
    // No canary files: nothing is present, and there is no key (WC-25c).
    let nothing = json!({"present": false, "verified": false, "signed": null, "age_days": null, "stale": false, "reason": null});
    assert_eq!(body["canary"], json!({"operator_key": null, "canary": nothing, "mirrors": nothing}));
    // The checker itself can fail: a body that breaks the schema is found.
    let mut broken = body.clone();
    broken["storage"]["mail"]["waiting"] = json!("many");
    broken["extra"] = json!(1);
    assert!(matches_schema(&broken).len() >= 2);
    s.running.stop().await;
}

#[tokio::test]
async fn counts_move_after_a_good_post_a_refused_post_a_failure_and_a_flood() {
    let s = contact_server("counts").await;
    assert_eq!(post_form(s.addr, "/contact", GOOD).await.status, 200);
    assert_eq!(post_form(s.addr, "/contact", "name=Ada&message=Hi").await.status, 400);
    let body = status(&s).await.json();
    assert_eq!(body["flows"]["contact"]["runs"], 1);
    assert_eq!(body["flows"]["contact"]["refused"], 1);
    assert_eq!(body["flows"]["contact"]["failures"], 0);
    assert_eq!(body["flows"]["contact"]["last_failure"], Value::Null);
    assert_eq!(body["storage"]["rows"]["messages"], 1);
    assert_eq!(body["storage"]["mail"]["waiting"], 1);
    assert!(body["storage"]["db_bytes"].as_u64().unwrap_or(0) > 0);
    assert_eq!(body["rate"]["limited"], 0);
    assert!(matches_schema(&body).is_empty());
    s.running.stop().await;

    // A flow that fails: failures and last_failure move, and nothing was stored.
    let f = launch(failing(), "failing", NO_POST_LIMIT).await;
    assert_eq!(post_form(f.addr, "/contact", GOOD).await.status, 500);
    let body = status(&f).await.json();
    assert_eq!(body["flows"]["contact"]["runs"], 1);
    assert_eq!(body["flows"]["contact"]["failures"], 1);
    assert!(body["flows"]["contact"]["last_failure"].as_str().is_some_and(|t| chrono::DateTime::parse_from_rfc3339(t).is_ok()), "{body}");
    assert_eq!(body["storage"]["rows"]["messages"], 0);
    assert!(matches_schema(&body).is_empty());
    f.running.stop().await;

    // A flood: a bucket of two, then the rest are limited.
    let l = launch(contact(), "flood", (2, 1)).await;
    for _ in 0..5 {
        let _ = post_form(l.addr, "/contact", GOOD).await;
    }
    let body = status(&l).await.json();
    assert_eq!(body["rate"]["limited"], 3);
    assert_eq!(body["flows"]["contact"]["runs"], 2);
    l.running.stop().await;
}

#[tokio::test]
async fn nothing_a_visitor_sent_is_in_the_status_or_the_log() {
    let s = contact_server("private").await;
    post_form(s.addr, "/contact", "name=Zebulon+Q&email=zeb%40secret.example&message=private+words+here").await;
    post_form(s.addr, "/contact", "name=Zebulon+Q&message=private+words+here").await;
    let _ = get(s.addr, "/a-path-only-a-visitor-would-ask-for").await;
    let text = status(&s).await.text();
    let log = lines(&s);
    for secret in ["Zebulon", "zeb", "secret", "private", "words", "a-path-only", "127.0.0.1", "localhost"] {
        assert!(!text.contains(secret), "{secret} in the status: {text}");
        assert!(!log.contains(secret), "{secret} in the log: {log}");
    }
    s.running.stop().await;
}

#[tokio::test]
async fn the_sites_own_listener_never_answers_the_status_path() {
    let s = contact_server("sitepath").await;
    for method in ["GET", "HEAD", "POST"] {
        let r = http(s.addr, method, STATUS_PATH, Some("application/x-www-form-urlencoded"), b"").await;
        assert_eq!(r.status, 404, "{method}");
        assert!(!r.text().contains("\"version\""));
    }
    s.running.stop().await;
}

#[tokio::test]
async fn other_paths_are_404_and_other_methods_405_on_the_status_listener() {
    let s = contact_server("others").await;
    for path in ["/", "/contact", "/index.html", "/.well-known/webcraft-status/", "/.well-known/other"] {
        let r = get(s.status, path).await;
        assert_eq!(r.status, 404, "{path}");
        assert!(!r.text().contains("\"version\""));
    }
    for method in ["POST", "PUT", "DELETE", "PATCH", "HEAD"] {
        let r = http(s.status, method, STATUS_PATH, None, b"").await;
        assert_eq!(r.status, 405, "{method}");
        assert_eq!(r.header("allow"), Some("GET"), "{method}");
    }
    // A wrong method on a wrong path is a 404: there is nothing there.
    assert_eq!(http(s.status, "POST", "/contact", None, b"").await.status, 404);
    s.running.stop().await;
}

#[tokio::test]
async fn a_burst_of_status_requests_counts_the_rows_at_most_once_a_second() {
    let s = contact_server("burst").await;
    let started = std::time::Instant::now();
    let mut handles = Vec::new();
    for _ in 0..40 {
        let addr = s.status;
        handles.push(tokio::spawn(async move { get(addr, STATUS_PATH).await.status }));
    }
    for h in handles {
        assert_eq!(h.await.expect("joins"), 200);
    }
    let runs = s.running.row_count_runs();
    let seconds = started.elapsed().as_secs() + 1;
    assert!(runs >= 1 && runs <= seconds, "{runs} counts in {seconds} s");
    // After a second the answer is asked for again.
    tokio::time::sleep(Duration::from_millis(1100)).await;
    post_form(s.addr, "/contact", GOOD).await;
    let body = status(&s).await.json();
    assert_eq!(body["storage"]["rows"]["messages"], 1);
    s.running.stop().await;
}

#[tokio::test]
async fn a_site_with_services_answers_with_an_entry_for_each_and_matches_its_schema() {
    // WC-26b: the shop example has three services; the contact example, which lists none, has the one called `site`.
    let shop: Site = from_json(include_str!("../../../docs/examples/wc26a/shop.webcraft")).expect("the example opens");
    let s = launch(shop, "services", DEFAULT_POSTS).await;
    let body = status(&s).await.json();
    let errors = matches_schema(&body);
    assert!(errors.is_empty(), "{errors:?} in {body}");
    let ids: Vec<&String> = body["services"].as_object().expect("services").keys().collect();
    assert_eq!(ids, ["mail", "orders", "web"]);
    s.running.stop().await;

    let s = contact_server("services-none").await;
    let body = status(&s).await.json();
    assert_eq!(
        body["services"],
        json!({"site": {"outbox": {"waiting": 0, "oldest_age_s": 0, "dead": 0}, "inbox": {"count": 0}, "peers": {}, "refused": {"signature": 0, "timestamp": 0, "format": 0, "unknown": 0}}}),
        "a site without services is one service, site"
    );
    s.running.stop().await;
}
