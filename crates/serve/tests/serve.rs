//! `webcraft-cli serve` end to end: a real server on a free port, talked to over a socket, against the contact example
//! (`docs/examples/wc13b1/contact.webcraft`) and one more site whose flows use every node of the library.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use sqlx::Row;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use webcraft_model::Site;
use webcraft_model::file::from_json;
use webcraft_serve::{Options, RateLimit, Running, start};

const CONTACT: &str = include_str!("../../../docs/examples/wc13b1/contact.webcraft");

struct Reply {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Reply {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }
}

/// Sends `raw` and reads the answer to the end (every request says `Connection: close`). Whatever was received before an error
/// counts: a server that answers early and closes may reset the rest.
async fn http(addr: SocketAddr, raw: Vec<u8>) -> Reply {
    let mut stream = TcpStream::connect(addr).await.expect("connects");
    let (mut read, mut write) = stream.split();
    let writing = async {
        let _ = write.write_all(&raw).await;
    };
    let mut got = Vec::new();
    let reading = async {
        let mut buf = [0u8; 8192];
        loop {
            match read.read(&mut buf).await {
                Ok(0) | Err(_) => break,
                Ok(n) => got.extend_from_slice(&buf[..n]),
            }
        }
    };
    let both = async {
        tokio::join!(writing, reading);
    };
    tokio::time::timeout(Duration::from_secs(10), both).await.expect("answers in time");
    let split = got.windows(4).position(|w| w == b"\r\n\r\n").expect("a whole head");
    let head = String::from_utf8_lossy(&got[..split]).into_owned();
    let mut lines = head.lines();
    let status = lines.next().and_then(|l| l.split(' ').nth(1)).and_then(|s| s.parse().ok()).expect("a status");
    let headers = lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned())).collect();
    let mut body = got[split + 4..].to_vec();
    // A chunked answer is not used by this server for what is tested here; a plain length is.
    if let Some(n) = got.get(..split).and_then(|h| {
        String::from_utf8_lossy(h)
            .to_ascii_lowercase()
            .lines()
            .find_map(|l| l.strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap_or(0)))
    }) {
        body.truncate(n);
    }
    Reply { status, headers, body }
}

fn request(method: &str, path: &str, content_type: Option<&str>, body: &[u8]) -> Vec<u8> {
    let mut head = format!("{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n");
    if let Some(t) = content_type {
        head.push_str(&format!("Content-Type: {t}\r\n"));
    }
    head.push_str(&format!("Content-Length: {}\r\n\r\n", body.len()));
    let mut out = head.into_bytes();
    out.extend_from_slice(body);
    out
}

async fn get(addr: SocketAddr, path: &str) -> Reply {
    http(addr, request("GET", path, None, b"")).await
}

async fn post_form(addr: SocketAddr, path: &str, body: &str) -> Reply {
    http(addr, request("POST", path, Some("application/x-www-form-urlencoded"), body.as_bytes())).await
}

async fn post_json(addr: SocketAddr, path: &str, body: &Value) -> Reply {
    http(addr, request("POST", path, Some("application/json"), body.to_string().as_bytes())).await
}

/// A running server, its data folder and what it logged.
struct Fixture {
    running: Running,
    addr: SocketAddr,
    data: PathBuf,
    log: Arc<Mutex<Vec<String>>>,
}

fn folder(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("serve-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

async fn launch(site: Site, data: PathBuf, rate: RateLimit) -> Result<Fixture, webcraft_serve::ServeError> {
    let log = Arc::new(Mutex::new(Vec::new()));
    let sink = log.clone();
    let mut options = Options::new("127.0.0.1:0".parse().expect("an address"), data.clone());
    options.rate = rate;
    options.log = Arc::new(move |line| {
        if let Ok(mut lines) = sink.lock() {
            lines.push(line.to_owned());
        }
    });
    let running = start(site, options).await?;
    let addr = running.addr();
    Ok(Fixture { running, addr, data, log })
}

/// What was logged after the start-up line (which names the address it listens on, the operator's own).
fn lines(s: &Fixture) -> String {
    s.log.lock().map(|l| l.iter().skip(1).cloned().collect::<Vec<_>>().join("\n")).unwrap_or_default()
}

fn contact() -> Site {
    from_json(CONTACT).expect("the example opens")
}

async fn contact_server(name: &str) -> Fixture {
    launch(contact(), folder(name), RateLimit { burst: 1000, per_second: 1000.0 }).await.expect("starts")
}

async fn rows(data: &std::path::Path, sql: &'static str) -> Vec<sqlx::sqlite::SqliteRow> {
    let url = format!("sqlite://{}?mode=ro", data.join("site.db").display());
    let pool = sqlx::SqlitePool::connect(&url).await.expect("opens the database");
    let rows = sqlx::query(sql).fetch_all(&pool).await.expect("reads");
    pool.close().await;
    rows
}

fn outbox(data: &std::path::Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(data.join("outbox")).expect("an outbox").filter_map(|e| e.ok().map(|e| e.path())).collect();
    files.sort();
    files
}

#[tokio::test]
async fn a_good_post_stores_a_row_answers_and_writes_the_outbox() {
    let s = contact_server("good").await;
    let reply = post_form(s.addr, "/contact", "name=Ada+Lovelace&email=ada%40example.org&message=Hello%0D%0Athere&topic=press").await;
    // The flow's Respond is the page "thanks", sent as it is exported.
    let thanks = get(s.addr, "/thanks.html").await;
    assert_eq!((reply.status, reply.body.clone()), (200, thanks.body.clone()));
    assert_eq!(reply.header("content-type"), Some("text/html; charset=utf-8"));

    let stored = rows(&s.data, "SELECT id, name, email, message, topic FROM messages").await;
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].get::<String, _>("name"), "Ada Lovelace");
    assert_eq!(stored[0].get::<String, _>("email"), "ada@example.org");
    // A browser's line ends are one character each, as the exported table counts them.
    assert_eq!(stored[0].get::<String, _>("message"), "Hello\nthere");
    assert_eq!(stored[0].get::<String, _>("id").len(), 32);
    // The flow wires no `topic` to its Store: a field of the form it doesn't use is not stored.
    assert_eq!(stored[0].get::<Option<String>, _>("topic"), None);

    let files = outbox(&s.data);
    assert_eq!(files.len(), 1);
    let text = std::fs::read_to_string(&files[0]).expect("reads");
    assert!(text.starts_with("Subject: New message from the contact form\n"), "{text}");
    assert!(text.ends_with("\n\nHello\nthere\n"), "{text}");
    assert!(!text.contains('@'), "no address is in it: {text}");

    // One line says it was written; nothing the visitor sent is in any line.
    let log = lines(&s);
    assert!(log.contains("wrote outbox/"), "{log}");
    for secret in ["Ada", "Lovelace", "example.org", "Hello", "127.0.0.1"] {
        assert!(!log.contains(secret), "the log holds {secret}: {log}");
    }
    s.running.stop().await;
}

#[tokio::test]
async fn a_missing_required_field_is_a_400_naming_it_and_stores_nothing() {
    let s = contact_server("missing").await;
    let reply = post_form(s.addr, "/contact", "name=Ada&message=Hi").await;
    assert_eq!(reply.status, 400);
    assert!(reply.text().contains("email is required"), "{}", reply.text());
    // A required text that is sent empty is as good as missing.
    let empty = post_form(s.addr, "/contact", "name=&email=a%40b.org&message=Hi").await;
    assert_eq!(empty.status, 400);
    assert!(empty.text().contains("name is required"), "{}", empty.text());
    assert!(rows(&s.data, "SELECT id FROM messages").await.is_empty());
    assert!(outbox(&s.data).is_empty());
    s.running.stop().await;
}

#[tokio::test]
async fn a_wrong_kind_is_a_400() {
    let s = contact_server("kind").await;
    for body in ["name=Ada&email=not-an-email&message=Hi", "name=Ada&email=a%40b&message=Hi", "name=Ada&email=a%40b.org&message=Hi&name=Twice"] {
        let reply = post_form(s.addr, "/contact", body).await;
        assert_eq!(reply.status, 400, "{body}");
    }
    let reply = post_form(s.addr, "/contact", "name=Ada&email=not-an-email&message=Hi").await;
    assert!(reply.text().contains("email must be an email address"), "{}", reply.text());
    assert!(!reply.text().contains("not-an-email"), "a refusal never repeats what was sent");
    assert!(rows(&s.data, "SELECT id FROM messages").await.is_empty());
    s.running.stop().await;
}

#[tokio::test]
async fn an_oversized_body_is_a_413() {
    let s = contact_server("big").await;
    // Declared too large: refused before any of it is read.
    let head = b"POST /contact HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Type: application/x-www-form-urlencoded\r\nContent-Length: 70000\r\n\r\nname=Ada".to_vec();
    assert_eq!(http(s.addr, head).await.status, 413);
    // No length declared: refused when it grows past the cap.
    let mut chunked = b"POST /contact HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Type: application/x-www-form-urlencoded\r\nTransfer-Encoding: chunked\r\n\r\n".to_vec();
    for _ in 0..20 {
        chunked.extend_from_slice(b"1000\r\n");
        chunked.extend_from_slice(&[b'a'; 0x1000]);
        chunked.extend_from_slice(b"\r\n");
    }
    chunked.extend_from_slice(b"0\r\n\r\n");
    assert_eq!(http(s.addr, chunked).await.status, 413);
    assert!(rows(&s.data, "SELECT id FROM messages").await.is_empty());
    s.running.stop().await;
}

#[tokio::test]
async fn an_unknown_path_is_a_404_and_a_wrong_method_is_a_405() {
    let s = contact_server("paths").await;
    assert_eq!(get(s.addr, "/nope").await.status, 404);
    assert_eq!(get(s.addr, "/contact").await.status, 404, "the form's action is posted to, not read");
    assert_eq!(post_form(s.addr, "/nope", "a=b").await.status, 404);
    assert_eq!(http(s.addr, request("PUT", "/contact", Some("application/x-www-form-urlencoded"), b"a=b")).await.status, 405);
    assert_eq!(post_form(s.addr, "/index.html", "a=b").await.status, 405);
    // A path with `..` or a broken escape is only a path nothing is at.
    for path in ["/../../etc/passwd", "/%2e%2e/%2e%2e/etc/passwd", "/%zz", "/%ff", "//etc/passwd"] {
        assert_eq!(get(s.addr, path).await.status, 404, "{path}");
    }
    // The export's backend files are not served.
    for path in ["/openapi.json", "/migrations/0001_init.sql", "/schemas/messages.schema.json", "/site.db"] {
        assert_eq!(get(s.addr, path).await.status, 404, "{path}");
    }
    s.running.stop().await;
}

#[tokio::test]
async fn pages_and_files_are_served_with_their_type_and_the_page_policy() {
    let s = contact_server("pages").await;
    for (path, kind) in [
        ("/", "text/html; charset=utf-8"),
        ("/index.html", "text/html; charset=utf-8"),
        ("/thanks.html", "text/html; charset=utf-8"),
        ("/style.css", "text/css; charset=utf-8"),
    ] {
        let r = get(s.addr, path).await;
        assert_eq!(r.status, 200, "{path}");
        assert_eq!(r.header("content-type"), Some(kind), "{path}");
        assert!(r.header("content-security-policy").is_some_and(|p| p.contains("default-src 'self'") && p.contains("form-action 'self'")), "{path}");
        assert_eq!(r.header("x-content-type-options"), Some("nosniff"));
        assert!(!r.body.is_empty(), "{path}");
    }
    assert_eq!(get(s.addr, "/").await.body, get(s.addr, "/index.html").await.body, "/ is index.html");
    let head = http(s.addr, request("HEAD", "/", None, b"")).await;
    assert_eq!((head.status, head.body.len()), (200, 0));
    s.running.stop().await;
}

#[tokio::test]
async fn the_rate_limit_refuses_posts_after_its_budget_and_not_reads() {
    let s = launch(contact(), folder("rate"), RateLimit { burst: 3, per_second: 0.001 }).await.expect("starts");
    let good = "name=Ada&email=a%40b.org&message=Hi";
    for _ in 0..3 {
        assert_eq!(post_form(s.addr, "/contact", good).await.status, 200);
    }
    let refused = post_form(s.addr, "/contact", good).await;
    assert_eq!(refused.status, 429);
    assert!(refused.header("retry-after").is_some());
    assert_eq!(rows(&s.data, "SELECT id FROM messages").await.len(), 3, "the refused post stored nothing");
    assert_eq!(get(s.addr, "/").await.status, 200, "reading pages isn't limited");
    s.running.stop().await;
}

#[tokio::test]
async fn hostile_bodies_are_refused_and_the_server_goes_on() {
    let s = contact_server("hostile").await;
    let huge = format!("name={}&email=a%40b.org&message=Hi", "x".repeat(60_000));
    assert_eq!(post_form(s.addr, "/contact", &huge).await.status, 400, "a field past its kind's limit");
    let messages = format!("name=Ada&email=a%40b.org&message={}", "%00".repeat(1000));
    assert_eq!(post_form(s.addr, "/contact", &messages).await.status, 400, "control characters");
    let many: String = (0..2000).map(|i| format!("k{i}=v&")).collect();
    assert_eq!(post_form(s.addr, "/contact", &many).await.status, 400, "too many fields");
    // Bytes that are not text at all.
    let binary: Vec<u8> = (0..=255u8).cycle().take(5000).collect();
    let r = http(s.addr, request("POST", "/contact", Some("application/x-www-form-urlencoded"), &binary)).await;
    assert_eq!(r.status, 400);
    let r = http(s.addr, request("POST", "/contact", Some("application/x-www-form-urlencoded"), b"name=%FF%FE&email=%00&message=%C3")).await;
    assert_eq!(r.status, 400);
    // Not a form.
    assert_eq!(http(s.addr, request("POST", "/contact", Some("application/json"), b"{}")).await.status, 415);
    assert_eq!(http(s.addr, request("POST", "/contact", None, b"name=a")).await.status, 415);
    // A request line and headers of nonsense.
    let r = http(s.addr, b"POST /contact HTTP/1.1\r\nHost: x\r\nContent-Length: banana\r\nConnection: close\r\n\r\n".to_vec()).await;
    assert_eq!(r.status, 400);
    assert!(rows(&s.data, "SELECT id FROM messages").await.is_empty());
    // Still serving, and still storing a good one.
    assert_eq!(post_form(s.addr, "/contact", "name=Ada&email=a%40b.org&message=Hi").await.status, 200);
    assert_eq!(rows(&s.data, "SELECT id FROM messages").await.len(), 1);
    let log = s.log.lock().expect("log").join("\n");
    assert!(!log.contains("panick"), "{log}");
    s.running.stop().await;
}

#[tokio::test]
async fn a_data_folder_keeps_its_rows_and_refuses_another_site() {
    let dir = folder("again");
    let s = launch(contact(), dir.clone(), RateLimit::default()).await.expect("starts");
    assert_eq!(post_form(s.addr, "/contact", "name=Ada&email=a%40b.org&message=Hi").await.status, 200);
    s.running.stop().await;
    // The same site on the same folder: the migration is not run twice and the row is there.
    let s = launch(contact(), dir.clone(), RateLimit::default()).await.expect("starts again");
    assert_eq!(rows(&s.data, "SELECT id FROM messages").await.len(), 1);
    s.running.stop().await;
    // A site whose collections changed: refused, with a sentence, and nothing changed.
    let mut other = contact();
    other.backend.collections[0].fields.push(webcraft_model::Field::new("extra", webcraft_model::FieldKind::Bool));
    let refused = launch(other, dir.clone(), RateLimit::default()).await.err().expect("refused");
    assert!(refused.to_string().contains("different version"), "{refused}");
    let entries: Vec<String> =
        std::fs::read_dir(&dir).expect("lists").filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().into_owned())).collect();
    assert!(entries.iter().all(|n| n == "migrations" || n == "outbox" || n.starts_with("site.db")), "only its own files: {entries:?}");
}

#[tokio::test]
async fn a_site_that_does_not_export_is_refused() {
    let mut site = contact();
    site.pages.clear();
    let refused = launch(site, folder("refused"), RateLimit::default()).await.err().expect("refused");
    assert!(!refused.to_string().is_empty());
}

/// The contact site with more collections and flows, written as JSON in the shapes the file has.
fn rich() -> Site {
    let mut file: Value = serde_json::from_str(CONTACT).expect("json");
    let backend = &mut file["site"]["backend"];
    backend["collections"].as_array_mut().expect("collections").push(json!({
        "name": "items",
        "fields": [
            {"name": "title", "kind": {"type": "text", "max": 50}, "required": true},
            {"name": "qty", "kind": {"type": "number", "min": 0.0, "max": 100.0, "whole": true}}
        ]
    }));
    let flows = backend["flows"].as_array_mut().expect("flows");
    let w = |node: &str, output: &str| json!({"node": node, "output": output});
    // POST /api/items {title, qty?}: Validate, Store, answer {row}.
    flows.push(json!({
        "id": "add", "trigger": {"type": "request", "method": "post", "path": "/api/items", "fields": [
            {"name": "title", "kind": {"type": "text", "max": 50}, "required": true},
            {"name": "qty", "kind": {"type": "number", "min": 0.0, "max": 100.0, "whole": true}}]},
        "start": "check",
        "nodes": [
            {"id": "check", "kind": {"type": "validate", "fields": [
                {"name": "title", "kind": {"type": "text", "max": 50}, "required": true},
                {"name": "qty", "kind": {"type": "number", "min": 0.0, "max": 100.0, "whole": true}}]},
             "inputs": {"title": w("trigger", "title"), "qty": w("trigger", "qty")}, "next": {"next": "save"}},
            {"id": "save", "kind": {"type": "store", "collection": "items"},
             "inputs": {"title": w("check", "title"), "qty": w("check", "qty")}, "next": {"next": "answer"}},
            {"id": "answer", "kind": {"type": "respond", "response": {"type": "json", "fields": [
                {"name": "row", "kind": {"type": "ref", "collection": "items"}, "required": true}]}},
             "inputs": {"row": w("save", "id")}}
        ]
    }));
    // GET /api/item?id=…: Get, answer {title, qty}.
    flows.push(json!({
        "id": "show", "trigger": {"type": "request", "method": "get", "path": "/api/item", "fields": [
            {"name": "row", "kind": {"type": "ref", "collection": "items"}, "required": true}]},
        "start": "read",
        "nodes": [
            {"id": "read", "kind": {"type": "get", "collection": "items"}, "inputs": {"id": w("trigger", "row")}, "next": {"next": "answer"}},
            {"id": "answer", "kind": {"type": "respond", "response": {"type": "json", "fields": [
                {"name": "title", "kind": {"type": "text", "max": 50}, "required": true},
                {"name": "qty", "kind": {"type": "number", "min": 0.0, "max": 100.0, "whole": true}}]}},
             "inputs": {"title": w("read", "title"), "qty": w("read", "qty")}}
        ]
    }));
    // POST /api/digest: List the items, and for each one Get it and Notify its title; then answer with nothing in it.
    flows.push(json!({
        "id": "digest", "trigger": {"type": "request", "method": "post", "path": "/api/digest", "fields": []},
        "start": "all",
        "nodes": [
            {"id": "all", "kind": {"type": "list", "collection": "items", "limit": 3}, "next": {"next": "each"}},
            {"id": "each", "kind": {"type": "forEach"}, "inputs": {"items": w("all", "items")}, "next": {"each": "one", "done": "end"}},
            {"id": "one", "kind": {"type": "get", "collection": "items"}, "inputs": {"id": w("each", "item")}, "next": {"next": "tell"}},
            {"id": "tell", "kind": {"type": "notify", "subject": "An item"}, "inputs": {"message": w("one", "title")}},
            {"id": "end", "kind": {"type": "respond", "response": {"type": "json", "fields": []}}}
        ]
    }));
    // POST /api/size {qty}: If qty > 10, redirect to /big, else to /small.
    flows.push(json!({
        "id": "size", "trigger": {"type": "request", "method": "post", "path": "/api/size", "fields": [
            {"name": "qty", "kind": {"type": "number", "min": 0.0, "max": 1000.0, "whole": true}, "required": true}]},
        "start": "cmp",
        "nodes": [
            {"id": "cmp", "kind": {"type": "if", "op": "gt"}, "inputs": {"left": w("trigger", "qty"), "right": 10}, "next": {"then": "big", "else": "small"}},
            {"id": "big", "kind": {"type": "respond", "response": {"type": "redirect", "to": "/big"}}},
            {"id": "small", "kind": {"type": "respond", "response": {"type": "redirect", "to": "/small"}}}
        ]
    }));
    // POST /api/oops {title, id}: stores an item, then reads a row that may not exist: all or nothing.
    flows.push(json!({
        "id": "oops", "trigger": {"type": "request", "method": "post", "path": "/api/oops", "fields": [
            {"name": "title", "kind": {"type": "text", "max": 50}, "required": true},
            {"name": "row", "kind": {"type": "ref", "collection": "items"}, "required": true}]},
        "start": "save",
        "nodes": [
            {"id": "save", "kind": {"type": "store", "collection": "items"}, "inputs": {"title": w("trigger", "title")}, "next": {"next": "read"}},
            {"id": "read", "kind": {"type": "get", "collection": "items"}, "inputs": {"id": w("trigger", "row")}, "next": {"next": "done"}},
            {"id": "done", "kind": {"type": "respond", "response": {"type": "json", "fields": []}}}
        ]
    }));
    from_json(&file.to_string()).expect("the rich site opens")
}

async fn rich_server(name: &str) -> Fixture {
    launch(rich(), folder(name), RateLimit { burst: 1000, per_second: 1000.0 }).await.expect("starts")
}

#[tokio::test]
async fn request_triggers_run_validate_store_get_list_foreach_notify_and_respond() {
    let s = rich_server("nodes").await;
    for (title, qty) in [("one", 1), ("two", 2), ("three", 3), ("four", 4)] {
        let r = post_json(s.addr, "/api/items", &json!({"title": title, "qty": qty})).await;
        assert_eq!(r.status, 200, "{}", r.text());
        assert_eq!(r.header("content-type"), Some("application/json"));
        assert_eq!(r.json()["row"].as_str().map(str::len), Some(32));
    }
    let stored = rows(&s.data, "SELECT id, title, qty FROM items ORDER BY rowid").await;
    assert_eq!(stored.len(), 4);
    assert_eq!(stored[1].get::<i64, _>("qty"), 2, "a whole number is stored as an integer");

    // Get, by a query.
    let id = stored[2].get::<String, _>("id");
    let shown = get(s.addr, &format!("/api/item?row={id}")).await;
    assert_eq!((shown.status, shown.json()), (200, json!({"title": "three", "qty": 3})));
    assert_eq!(get(s.addr, "/api/item?row=nothing").await.status, 404);
    let r = get(s.addr, "/api/item").await;
    assert_eq!(r.status, 400);
    assert_eq!(r.json()["field"], "row");

    // List and ForEach: the limit is 3, so three messages, oldest first.
    let r = post_json(s.addr, "/api/digest", &json!({})).await;
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(r.json(), json!({}));
    let bodies: Vec<String> = outbox(&s.data).iter().map(|p| std::fs::read_to_string(p).expect("reads")).collect();
    assert_eq!(bodies.len(), 3);
    let mut titles: Vec<&str> = bodies.iter().filter_map(|b| b.rsplit("\n\n").next()).map(str::trim).collect();
    titles.sort_unstable();
    assert_eq!(titles, ["one", "three", "two"]);
    assert!(bodies.iter().all(|b| b.starts_with("Subject: An item\n")));

    // If.
    let big = post_json(s.addr, "/api/size", &json!({"qty": 11})).await;
    assert_eq!((big.status, big.header("location")), (303, Some("/big")));
    let small = post_json(s.addr, "/api/size", &json!({"qty": 10})).await;
    assert_eq!((small.status, small.header("location")), (303, Some("/small")));
    s.running.stop().await;
}

#[tokio::test]
async fn request_bodies_are_judged_before_any_node_runs() {
    let s = rich_server("judged").await;
    let cases = [
        (json!({"qty": 3}), "title"),
        (json!({"title": "x", "qty": 1.5}), "qty"),
        (json!({"title": "x", "qty": 101}), "qty"),
        (json!({"title": "x", "qty": "7"}), "qty"),
        (json!({"title": 5}), "title"),
        (json!({"title": "y".repeat(51)}), "title"),
        (json!({"title": "x", "other": 1}), ""),
    ];
    for (body, field) in cases {
        let r = post_json(s.addr, "/api/items", &body).await;
        assert_eq!(r.status, 400, "{body}");
        assert_eq!(r.json()["field"].as_str().unwrap_or(""), field, "{body}");
    }
    for raw in [&b"[1,2]"[..], b"null", b"not json", b"\xff\xfe", &"[".repeat(20_000).into_bytes()] {
        assert_eq!(http(s.addr, request("POST", "/api/items", Some("application/json"), raw)).await.status, 400);
    }
    // A form body is as good for a request trigger.
    assert_eq!(post_form(s.addr, "/api/items", "title=viaform&qty=5").await.status, 200);
    assert_eq!(rows(&s.data, "SELECT id FROM items").await.len(), 1);
    s.running.stop().await;
}

#[tokio::test]
async fn a_failing_flow_leaves_nothing_behind() {
    let s = rich_server("rollback").await;
    // The Store runs, then the Get finds nothing: 404, and the stored item is gone.
    let r = post_json(s.addr, "/api/oops", &json!({"title": "ghost", "row": "missing"})).await;
    assert_eq!(r.status, 404);
    assert!(rows(&s.data, "SELECT id FROM items").await.is_empty());
    // With a row to find it works, and both stay.
    let made = post_json(s.addr, "/api/items", &json!({"title": "real"})).await.json();
    let id = made["row"].as_str().expect("an id");
    assert_eq!(post_json(s.addr, "/api/oops", &json!({"title": "second", "row": id})).await.status, 200);
    assert_eq!(rows(&s.data, "SELECT id FROM items").await.len(), 2);
    s.running.stop().await;
}

#[tokio::test]
async fn a_fault_is_a_plain_500_and_one_log_line_without_values() {
    // A flow whose Store has a field nothing is wired to: the site file allows it (it is part-way through), serving can't.
    let mut file: Value = serde_json::from_str(CONTACT).expect("json");
    file["site"]["backend"]["flows"][0]["nodes"][1]["inputs"].as_object_mut().expect("inputs").remove("email");
    let site = from_json(&file.to_string()).expect("opens");
    let s = launch(site, folder("fault"), RateLimit::default()).await.expect("starts");
    let r = post_form(s.addr, "/contact", "name=Zed&email=zed%40secret.example&message=private+words").await;
    assert_eq!(r.status, 500);
    assert!(!r.text().contains("zed") && !r.text().contains("private"), "{}", r.text());
    let log = lines(&s);
    assert!(log.contains("flow contact: node store:"), "{log}");
    for secret in ["Zed", "zed", "secret", "private", "127.0.0.1"] {
        assert!(!log.contains(secret), "{secret} in {log}");
    }
    assert!(rows(&s.data, "SELECT id FROM messages").await.is_empty());
    s.running.stop().await;
}
