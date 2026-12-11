//! WC-26c: services apart, over CloudEvents (`docs/design.md` §22.1), end to end against the shop example
//! (`docs/examples/wc26a/shop.webcraft`): `web`, `orders` and `mail` are three `serve --service` instances (in-process, each its own
//! `Running`, data folder and port) that share a test key and a test clock. Nothing but loopback is reached.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use hmac::{Hmac, Mac};
use serde_json::{Value, json};
use sha2::Sha256;
use sqlx::Row;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use webcraft_model::Site;
use webcraft_model::file::from_json;
use webcraft_serve::{MessageSeams, Options, Running, start};

const SHOP: &str = include_str!("../../../docs/examples/wc26a/shop.webcraft");
const T0: i64 = 1_800_000_000;
const KEY_BYTES: [u8; 32] = [9u8; 32];
/// Only a visitor could have sent this: it must be in no log line, no status and no answer.
const MARKER: &str = "SECRET-MARKER-5519";

struct Reply {
    status: u16,
    body: Vec<u8>,
}

impl Reply {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

/// One request with the headers given, written by hand so a test can send what a client library wouldn't.
async fn http(addr: SocketAddr, method: &str, path: &str, headers: &[(&str, String)], body: &[u8]) -> Reply {
    let mut head = format!("{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n");
    for (k, v) in headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str(&format!("Content-Length: {}\r\n\r\n", body.len()));
    let mut raw = head.into_bytes();
    raw.extend_from_slice(body);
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
    tokio::time::timeout(Duration::from_secs(10), async {
        tokio::join!(writing, reading);
    })
    .await
    .expect("answers in time");
    let split = got.windows(4).position(|w| w == b"\r\n\r\n").expect("a whole head");
    let head = String::from_utf8_lossy(&got[..split]).into_owned();
    let status = head.lines().next().and_then(|l| l.split(' ').nth(1)).and_then(|s| s.parse().ok()).expect("a status");
    Reply { status, body: got[split + 4..].to_vec() }
}

struct Node {
    running: Running,
    addr: SocketAddr,
    status: SocketAddr,
    data: PathBuf,
    log: Arc<Mutex<Vec<String>>>,
}

impl Node {
    fn log(&self) -> String {
        self.log.lock().map(|l| l.join("\n")).unwrap_or_default()
    }
    async fn status(&self) -> Value {
        let r = http(self.status, "GET", webcraft_serve::STATUS_PATH, &[], b"").await;
        assert_eq!(r.status, 200, "{}", r.text());
        r.json()
    }
    async fn pool(&self, service: &str) -> sqlx::SqlitePool {
        sqlx::SqlitePool::connect(&format!("sqlite://{}?mode=rw", self.data.join("services").join(service).join("site.db").display()))
            .await
            .expect("opens the database")
    }
    /// A signed event to this node, made as another system holding the key would make it.
    async fn event(&self, at: i64, id: &str, kind: &str, data: Value) -> Reply {
        let body = event_body(id, kind, data);
        post_event(self.addr, Some(at), Some(&sign(&KEY_BYTES, at, &body)), "application/cloudevents+json", &body).await
    }
}

fn key_text() -> String {
    STANDARD.encode(KEY_BYTES)
}

fn sign(key: &[u8], at: i64, body: &[u8]) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("a key");
    mac.update(at.to_string().as_bytes());
    mac.update(b".");
    mac.update(body);
    let tag: String = mac.finalize().into_bytes().iter().map(|b| format!("{b:02x}")).collect();
    format!("v1={tag}")
}

fn event_body(id: &str, kind: &str, data: Value) -> Vec<u8> {
    json!({"specversion": "1.0", "id": id, "source": "/services/elsewhere", "type": kind, "time": "2027-01-15T08:00:00Z", "datacontenttype": "application/json", "data": data})
        .to_string()
        .into_bytes()
}

async fn post_event(addr: SocketAddr, at: Option<i64>, signature: Option<&str>, content_type: &str, body: &[u8]) -> Reply {
    let mut headers = vec![("Content-Type", content_type.to_owned())];
    if let Some(at) = at {
        headers.push(("X-WebCraft-Timestamp", at.to_string()));
    }
    if let Some(s) = signature {
        headers.push(("X-WebCraft-Signature", s.to_owned()));
    }
    http(addr, "POST", "/_webcraft/events", &headers, body).await
}

fn shop() -> Site {
    from_json(SHOP).expect("the example opens")
}

fn folder(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("peers-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn free_port() -> SocketAddr {
    std::net::TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()).expect("a free port")
}

struct Spec<'a> {
    name: &'a str,
    service: &'a str,
    peers: Vec<(&'a str, String)>,
    key: Option<String>,
    listen: Option<SocketAddr>,
    burst: u32,
    private_network: bool,
}

impl<'a> Spec<'a> {
    fn new(name: &'a str, service: &'a str) -> Self {
        Self { name, service, peers: Vec::new(), key: Some(key_text()), listen: None, burst: 1000, private_network: false }
    }
    fn peer(mut self, id: &'a str, at: SocketAddr) -> Self {
        self.peers.push((id, format!("http://{at}")));
        self
    }
}

async fn node(spec: Spec<'_>, clock: &Arc<AtomicI64>) -> Result<Node, String> {
    let log = Arc::new(Mutex::new(Vec::new()));
    let sink = log.clone();
    let ticking = clock.clone();
    let data = folder(spec.name);
    let mut options = Options::new(spec.listen.unwrap_or_else(|| "127.0.0.1:0".parse().expect("an address")), data.clone());
    options.status = Some("127.0.0.1:0".parse().expect("an address"));
    options.rate = webcraft_serve::RateLimit { burst: spec.burst, per_second: 0.001 };
    options.clock = Arc::new(move || ticking.load(Ordering::SeqCst));
    options.log = Arc::new(move |line| {
        if let Ok(mut lines) = sink.lock() {
            lines.push(line.to_owned());
        }
    });
    let key = spec.key;
    options.env = Arc::new(move |name| if name == "WEBCRAFT_CLUSTER_KEY" { key.clone() } else { None });
    options.message_seams = MessageSeams { poll: Duration::from_millis(40), ..MessageSeams::default() };
    options.service = Some(spec.service.to_owned());
    options.private_network = spec.private_network;
    options.peers = spec.peers.iter().map(|(id, url)| ((*id).to_owned(), url.clone())).collect();
    let running = start(shop(), options).await.map_err(|e| e.to_string())?;
    let (addr, status) = (running.addr(), running.status_addr().expect("a status address"));
    Ok(Node { running, addr, status, data, log })
}

/// The three services, started last receiver first so each knows where the next one is.
struct Shop {
    web: Node,
    orders: Node,
    mail: Node,
}

async fn shop_apart(name: &str, clock: &Arc<AtomicI64>) -> Shop {
    let mail = node(Spec::new(&format!("{name}-mail"), "mail"), clock).await.expect("mail starts");
    let orders = node(Spec::new(&format!("{name}-orders"), "orders").peer("mail", mail.addr), clock).await.expect("orders starts");
    let web = node(Spec::new(&format!("{name}-web"), "web").peer("orders", orders.addr), clock).await.expect("web starts");
    Shop { web, orders, mail }
}

impl Shop {
    async fn stop(self) {
        self.web.running.stop().await;
        self.orders.running.stop().await;
        self.mail.running.stop().await;
    }
}

fn clock() -> Arc<AtomicI64> {
    Arc::new(AtomicI64::new(T0))
}

async fn until<F, Fut>(what: &str, mut cond: F)
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    for _ in 0..250 {
        if cond().await {
            return;
        }
        tokio::time::sleep(Duration::from_millis(40)).await;
    }
    panic!("gave up waiting until {what}");
}

async fn count(pool: &sqlx::SqlitePool, sql: &'static str) -> i64 {
    sqlx::query(sql).fetch_one(pool).await.expect("runs").get::<i64, _>(0)
}

fn notified(data: &Path) -> Vec<String> {
    let Ok(dir) = std::fs::read_dir(data.join("outbox")) else { return Vec::new() };
    dir.filter_map(|e| e.ok()).map(|e| std::fs::read_to_string(e.path()).unwrap_or_default()).collect()
}

async fn order(n: &Node, item: &str) -> Reply {
    let body = format!("item={item}&email=ada%40example.org");
    http(n.addr, "POST", "/order", &[("Content-Type", "application/x-www-form-urlencoded".to_owned())], body.as_bytes()).await
}

const GOOD: fn() -> Value = || json!({"item": "lamp", "email": "ada@example.org"});

#[tokio::test]
async fn a_form_on_web_reaches_orders_and_then_mail_across_processes() {
    let clock = clock();
    let s = shop_apart("chain", &clock).await;
    let r = order(&s.web, MARKER).await;
    assert_eq!(r.status, 200, "{}", r.text());
    let orders = s.orders.pool("orders").await;
    until("the order is stored by orders", || async { count(&orders, "SELECT COUNT(*) FROM orders").await == 1 }).await;
    until("mail has told someone", || async { notified(&s.mail.data).len() == 1 }).await;
    let told = notified(&s.mail.data);
    assert!(told[0].contains("Flow: send_receipt") && told[0].contains("ada@example.org"), "{}", told[0]);
    // Each process kept only its own data: the order is not on web or mail.
    assert!(!s.web.data.join("services").join("orders").exists() && !s.mail.data.join("services").join("orders").exists());
    assert!(notified(&s.web.data).is_empty() && notified(&s.orders.data).is_empty());
    // Delivered: both outboxes empty, each receiver has the id in its inbox.
    let (web, mail) = (s.web.pool("web").await, s.mail.pool("mail").await);
    let orders_outbox = || count(&orders, "SELECT COUNT(*) FROM _webcraft_outbox_events");
    until("the outboxes are empty", || async {
        count(&web, "SELECT COUNT(*) FROM _webcraft_outbox_events").await == 0 && orders_outbox().await == 0
    })
    .await;
    assert_eq!(count(&orders, "SELECT COUNT(*) FROM _webcraft_inbox").await, 1);
    assert_eq!(count(&mail, "SELECT COUNT(*) FROM _webcraft_inbox").await, 1);
    // Pages are the front service's alone.
    let home = http(s.web.addr, "GET", "/", &[], b"").await;
    assert_eq!(home.status, 200);
    assert_eq!(http(s.orders.addr, "GET", "/", &[], b"").await.status, 404);
    assert_eq!(http(s.mail.addr, "GET", "/index.html", &[], b"").await.status, 404);
    // A service run apart answers only its own flows' requests.
    assert_eq!(order(&s.orders, "x").await.status, 404);
    // Status: web has delivered to its one peer.
    let status = s.web.status().await;
    let peer = &status["services"]["web"]["peers"]["orders"];
    assert_eq!(peer["failures"], 0, "{status}");
    assert!(peer["last_delivered"].is_string() && peer["last_failure_reason"].is_null(), "{status}");
    assert_eq!(status["services"].as_object().map(|o| o.len()), Some(1), "a service run apart reports only itself: {status}");
    assert_eq!(status["services"]["web"]["refused"], json!({"signature": 0, "timestamp": 0, "format": 0, "unknown": 0}));
    // What a visitor sent, the key and no signature are in no log and no status, and nothing was logged for a delivery.
    for n in [&s.web, &s.orders, &s.mail] {
        let (log, status) = (n.log(), n.status().await.to_string());
        for secret in [MARKER, &key_text(), "v1="] {
            assert!(!log.contains(secret) && !status.contains(secret), "{secret} leaked from {log}");
        }
        assert!(!log.contains("dead") && !log.contains("failing"), "{log}");
    }
    s.stop().await;
}

#[tokio::test]
async fn the_events_path_is_only_on_a_service_that_takes_messages() {
    let clock = clock();
    let s = shop_apart("path", &clock).await;
    // `web` has no message trigger: the path is a path the site doesn't have.
    let body = event_body("a", "webcraft.message.order_placed", GOOD());
    let r = post_event(s.web.addr, Some(T0), Some(&sign(&KEY_BYTES, T0, &body)), "application/cloudevents+json", &body).await;
    assert_eq!(r.status, 404);
    // On `orders` only POST.
    let r = http(s.orders.addr, "GET", "/_webcraft/events", &[], b"").await;
    assert_eq!(r.status, 405);
    s.stop().await;
}

#[tokio::test]
async fn refused_events_run_nothing_and_are_counted() {
    let clock = clock();
    let s = shop_apart("refused", &clock).await;
    let orders = s.orders.pool("orders").await;
    let good = event_body("one", "webcraft.message.order_placed", GOOD());
    let ct = "application/cloudevents+json";

    // A wrong key, and a timestamp 301 s off either way: the same 401 with the same words.
    let wrong_key = post_event(s.orders.addr, Some(T0), Some(&sign(&[1u8; 32], T0, &good)), ct, &good).await;
    let late = post_event(s.orders.addr, Some(T0 - 301), Some(&sign(&KEY_BYTES, T0 - 301, &good)), ct, &good).await;
    let early = post_event(s.orders.addr, Some(T0 + 301), Some(&sign(&KEY_BYTES, T0 + 301, &good)), ct, &good).await;
    for r in [&wrong_key, &late, &early] {
        assert_eq!(r.status, 401, "{}", r.text());
        assert_eq!(r.body, wrong_key.body, "the signature and the timestamp are not told apart");
    }
    // A timestamp that isn't one, and headers that are missing.
    let bad_ts = post_event(s.orders.addr, None, Some(&sign(&KEY_BYTES, T0, &good)), ct, &good).await;
    assert_eq!(bad_ts.status, 401);
    let no_sig = post_event(s.orders.addr, Some(T0), None, ct, &good).await;
    assert_eq!(no_sig.status, 401);
    // The body is not parsed before its signature has verified: garbage that is not signed is a 401, not a 400.
    let garbage = post_event(s.orders.addr, Some(T0), Some("v1=00"), ct, b"{ not json").await;
    assert_eq!(garbage.status, 401);

    // Too big, and the wrong content type, before anything else.
    let big = vec![b'x'; webcraft_serve::MAX_EVENT + 1];
    assert_eq!(post_event(s.orders.addr, Some(T0), Some(&sign(&KEY_BYTES, T0, &big)), ct, &big).await.status, 413);
    assert_eq!(post_event(s.orders.addr, Some(T0), Some(&sign(&KEY_BYTES, T0, &good)), "application/json", &good).await.status, 415);

    // Signed, but not a CloudEvent, or not one this service takes.
    let addr = s.orders.addr;
    let signed = |body: Vec<u8>| async move { post_event(addr, Some(T0), Some(&sign(&KEY_BYTES, T0, &body)), ct, &body).await };
    assert_eq!(signed(b"{ not json".to_vec()).await.status, 400);
    assert_eq!(signed(b"[1,2]".to_vec()).await.status, 400);
    let mut old = serde_json::from_slice::<Value>(&good).expect("json");
    old["specversion"] = json!("0.3");
    assert_eq!(signed(old.to_string().into_bytes()).await.status, 400);
    let mut no_id = serde_json::from_slice::<Value>(&good).expect("json");
    no_id.as_object_mut().expect("object").remove("id");
    assert_eq!(signed(no_id.to_string().into_bytes()).await.status, 400);
    let mut b64 = serde_json::from_slice::<Value>(&good).expect("json");
    b64["data_base64"] = json!("e30=");
    assert_eq!(signed(b64.to_string().into_bytes()).await.status, 400);
    assert_eq!(signed(event_body("two", "com.example.thing", GOOD())).await.status, 400);
    assert_eq!(signed(event_body("three", "webcraft.message.order_placed", json!([1]))).await.status, 400);
    // Data that doesn't fit the trigger's fields is a 400 that names the field and never repeats the value.
    let r = signed(event_body("four", "webcraft.message.order_placed", json!({"item": MARKER, "email": "not an email"}))).await;
    assert_eq!(r.status, 400);
    assert!(r.text().contains("email") && !r.text().contains(MARKER), "{}", r.text());
    // A message this service doesn't take (orders takes order_placed; order_stored is mail's, and there is no other).
    assert_eq!(signed(event_body("five", "webcraft.message.order_stored", GOOD())).await.status, 404);
    assert_eq!(signed(event_body("six", "webcraft.message.nothing_like_it", GOOD())).await.status, 404);

    // Nothing ran: no row, no inbox entry, nothing sent on, and nothing in the log.
    assert_eq!(count(&orders, "SELECT COUNT(*) FROM orders").await, 0);
    assert_eq!(count(&orders, "SELECT COUNT(*) FROM _webcraft_inbox").await, 0);
    assert_eq!(count(&orders, "SELECT COUNT(*) FROM _webcraft_outbox_events").await, 0);
    assert!(notified(&s.mail.data).is_empty());
    let log = s.orders.log();
    assert!(!log.contains(MARKER) && !log.contains("v1=") && !log.contains(&key_text()), "{log}");

    // The status counts them by kind: 3 signatures (wrong key, none, garbage), 3 timestamps (late, early, none), the unknown ones.
    let refused = &s.orders.status().await["services"]["orders"]["refused"];
    assert_eq!(refused["signature"], 3, "{refused}");
    assert_eq!(refused["timestamp"], 3, "{refused}");
    assert_eq!(refused["unknown"], 2, "{refused}");
    // 413, 415, and eight bad events (six malformed, one with the wrong type of data, one with data that doesn't fit).
    assert_eq!(refused["format"], 2 + 8, "{refused}");

    // The edge of the window is inside it, and a good event then runs.
    let r = s.orders.event(T0 + 300, "edge", "webcraft.message.order_placed", GOOD()).await;
    assert_eq!(r.status, 202, "{}", r.text());
    until("it ran", || async { count(&orders, "SELECT COUNT(*) FROM orders").await == 1 }).await;
    s.stop().await;
}

#[tokio::test]
async fn a_replayed_event_is_seen_and_runs_once() {
    let clock = clock();
    let s = shop_apart("replay", &clock).await;
    let orders = s.orders.pool("orders").await;
    let first = s.orders.event(T0, "same-id", "webcraft.message.order_placed", GOOD()).await;
    assert_eq!(first.status, 202, "{}", first.text());
    let again = s.orders.event(T0, "same-id", "webcraft.message.order_placed", GOOD()).await;
    assert_eq!(again.status, 409);
    assert_eq!(again.json(), json!({"seen": true}));
    assert_eq!(count(&orders, "SELECT COUNT(*) FROM orders").await, 1);
    assert_eq!(count(&orders, "SELECT COUNT(*) FROM _webcraft_inbox").await, 1);
    s.stop().await;
}

#[tokio::test]
async fn a_peer_that_is_down_is_retried_and_then_delivered() {
    let clock = clock();
    let later = free_port();
    let web = node(Spec::new("down-web", "web").peer("orders", later), &clock).await.expect("web starts");
    assert_eq!(order(&web, MARKER).await.status, 200);
    let outbox = web.pool("web").await;
    until("a try has failed", || async { count(&outbox, "SELECT COUNT(*) FROM _webcraft_outbox_events WHERE attempts > 0").await == 1 }).await;
    let status = web.status().await;
    let peer = &status["services"]["web"]["peers"]["orders"];
    assert!(peer["failures"].as_u64().is_some_and(|n| n >= 1), "{status}");
    assert!(peer["last_delivered"].is_null() && peer["last_failure_reason"].as_str().is_some_and(|r| r.contains("orders")), "{status}");
    assert_eq!(status["services"]["web"]["outbox"]["waiting"], 1);

    // Now it is up (and has a peer of its own, mail).
    let mail = node(Spec::new("down-mail", "mail"), &clock).await.expect("mail starts");
    let mut spec = Spec::new("down-orders", "orders").peer("mail", mail.addr);
    spec.listen = Some(later);
    let orders = node(spec, &clock).await.expect("orders starts on the address web was given");
    clock.store(T0 + 600, Ordering::SeqCst);
    let stored = orders.pool("orders").await;
    until("the order arrives", || async { count(&stored, "SELECT COUNT(*) FROM orders").await == 1 }).await;
    until("web's outbox is empty", || async { count(&outbox, "SELECT COUNT(*) FROM _webcraft_outbox_events").await == 0 }).await;
    let status = web.status().await;
    assert!(status["services"]["web"]["peers"]["orders"]["last_delivered"].is_string(), "{status}");
    // One line when the peer started failing and one when it recovered, not one per try, and nothing of the order.
    let log = web.log();
    assert_eq!(log.matches("is failing").count(), 1, "{log}");
    assert_eq!(log.matches("answers again").count(), 1, "{log}");
    assert!(!log.contains(MARKER) && !log.contains("dead"), "{log}");
    web.running.stop().await;
    orders.running.stop().await;
    mail.running.stop().await;
}

#[tokio::test]
async fn a_refusal_that_cannot_get_better_is_dead_at_once() {
    let clock = clock();
    // `orders` holds another key, so everything web sends it is a 401.
    let mut spec = Spec::new("dead-orders", "orders");
    spec.key = Some(STANDARD.encode([5u8; 32]));
    let mail = node(Spec::new("dead-mail", "mail"), &clock).await.expect("mail starts");
    spec = spec.peer("mail", mail.addr);
    let orders = node(spec, &clock).await.expect("orders starts");
    let web = node(Spec::new("dead-web", "web").peer("orders", orders.addr), &clock).await.expect("web starts");
    assert_eq!(order(&web, MARKER).await.status, 200);
    let outbox = web.pool("web").await;
    until("the row is dead", || async { count(&outbox, "SELECT COUNT(*) FROM _webcraft_outbox_events WHERE dead_reason IS NOT NULL").await == 1 })
        .await;
    let reason: String = sqlx::query("SELECT dead_reason FROM _webcraft_outbox_events").fetch_one(&outbox).await.expect("a row").get(0);
    assert!(reason.contains("401"), "{reason}");
    assert_eq!(count(&outbox, "SELECT attempts FROM _webcraft_outbox_events").await, 1, "not tried again");
    let log = web.log();
    assert_eq!(log.matches("is dead").count(), 1, "{log}");
    assert!(!log.contains(MARKER), "{log}");
    assert_eq!(web.status().await["services"]["web"]["outbox"]["dead"], 1);
    // The receiver counted the signature it refused.
    assert!(orders.status().await["services"]["orders"]["refused"]["signature"].as_u64().is_some_and(|n| n >= 1));
    web.running.stop().await;
    orders.running.stop().await;
    mail.running.stop().await;
}

#[tokio::test]
async fn starts_that_are_refused() {
    let clock = clock();
    let refused = |r: Result<Node, String>| match r {
        Ok(_) => panic!("it started"),
        Err(e) => e,
    };
    let peer = free_port();

    let mut no_key = Spec::new("start-nokey", "mail");
    no_key.key = None;
    let e = refused(node(no_key, &clock).await);
    assert!(e.contains("WEBCRAFT_CLUSTER_KEY") && e.contains("not set"), "{e}");

    let mut short = Spec::new("start-short", "mail");
    short.key = Some(STANDARD.encode([1u8; 31]));
    let e = refused(node(short, &clock).await);
    assert!(e.contains("WEBCRAFT_CLUSTER_KEY") && e.contains("short") && !e.contains(&STANDARD.encode([1u8; 31])), "{e}");

    let mut text = Spec::new("start-text", "mail");
    text.key = Some("not base64 at all !!".to_owned());
    assert!(refused(node(text, &clock).await).contains("WEBCRAFT_CLUSTER_KEY"));

    // web sends to orders, so it needs a peer for it; orders sends to mail.
    let e = refused(node(Spec::new("start-nopeer", "web"), &clock).await);
    assert!(e.contains("orders has no --peer"), "{e}");
    let e = refused(node(Spec::new("start-nopeer2", "orders").peer("web", peer), &clock).await);
    assert!(e.contains("mail has no --peer"), "{e}");

    // An address that is neither https nor loopback http, and one with a password in it, which is never repeated.
    let mut plain = Spec::new("start-http", "web");
    plain.peers = vec![("orders", "http://orders.example.org".to_owned())];
    let e = refused(node(plain, &clock).await);
    assert!(e.contains("orders") && e.contains("https"), "{e}");
    let mut secret = Spec::new("start-pw", "web");
    secret.peers = vec![("orders", "https://me:hunter2@orders.example.org".to_owned())];
    let e = refused(node(secret, &clock).await);
    assert!(!e.contains("hunter2"), "{e}");
    // https is fine (nothing is sent at start).
    let mut tls = Spec::new("start-https", "web");
    tls.peers = vec![("orders", "https://orders.example.org".to_owned())];
    let started = node(tls, &clock).await.expect("an https peer is accepted");
    started.running.stop().await;

    // Not a service of the site, itself, or twice.
    assert!(refused(node(Spec::new("start-unknown", "nobody"), &clock).await).contains("no service called"));
    assert!(refused(node(Spec::new("start-self", "mail").peer("mail", peer), &clock).await).contains("this process runs"));
    assert!(refused(node(Spec::new("start-nonsense", "mail").peer("nonsense", peer), &clock).await).contains("not a service"));
    assert!(refused(node(Spec::new("start-twice", "web").peer("orders", peer).peer("orders", peer), &clock).await).contains("twice"));
}

#[tokio::test]
async fn a_bad_signature_counts_against_the_senders_address() {
    let clock = clock();
    let mut spec = Spec::new("rate", "orders");
    spec.burst = 3;
    let mail = node(Spec::new("rate-mail", "mail"), &clock).await.expect("mail starts");
    spec = spec.peer("mail", mail.addr);
    let orders = node(spec, &clock).await.expect("orders starts");
    let body = event_body("x", "webcraft.message.order_placed", GOOD());
    let mut answers = Vec::new();
    for _ in 0..6 {
        answers.push(post_event(orders.addr, Some(T0), Some(&sign(&[3u8; 32], T0, &body)), "application/cloudevents+json", &body).await.status);
    }
    assert_eq!(&answers[..3], &[401, 401, 401], "{answers:?}");
    assert_eq!(answers[5], 429, "{answers:?}");
    // A good event is not counted: it still runs while the address is out of tokens.
    assert_eq!(orders.event(T0, "fine", "webcraft.message.order_placed", GOOD()).await.status, 202);
    orders.running.stop().await;
    mail.running.stop().await;
}

#[tokio::test]
async fn a_whole_site_in_one_process_needs_no_key_and_has_no_events_path() {
    let log = Arc::new(Mutex::new(Vec::<String>::new()));
    let sink = log.clone();
    let mut options = Options::new("127.0.0.1:0".parse().expect("an address"), folder("whole"));
    options.env = Arc::new(|_| None);
    options.log = Arc::new(move |l| {
        if let Ok(mut lines) = sink.lock() {
            lines.push(l.to_owned());
        }
    });
    let running = start(shop(), options).await.expect("starts with no key and no peers");
    let body = event_body("a", "webcraft.message.order_placed", GOOD());
    let r = post_event(running.addr(), Some(T0), Some(&sign(&KEY_BYTES, T0, &body)), "application/cloudevents+json", &body).await;
    assert_eq!(r.status, 404);
    running.stop().await;
    // --peer means nothing there, and says so.
    let mut options = Options::new("127.0.0.1:0".parse().expect("an address"), folder("whole-peer"));
    options.peers = vec![("orders".to_owned(), "https://orders.example.org".to_owned())];
    match start(shop(), options).await {
        Ok(_) => panic!("it started"),
        Err(e) => assert!(e.to_string().contains("--service"), "{e}"),
    }
}

#[tokio::test]
async fn private_network_allows_a_service_name_logs_one_line_and_is_refused_elsewhere() {
    let clock = clock();
    let line = webcraft_serve::PRIVATE_NETWORK_LINE;

    // A Compose service's name over plain http: refused without the flag, started with it, with the one line in the log.
    let mut named = Spec::new("pn-off", "web");
    named.peers = vec![("orders", "http://orders:8080".to_owned())];
    let e = node(named, &clock).await.err().expect("refused without the flag");
    assert!(e.contains("orders") && e.contains("--private-network"), "{e}");

    let mut named = Spec::new("pn-on", "web");
    named.peers = vec![("orders", "http://orders:8080".to_owned())];
    named.private_network = true;
    let started = node(named, &clock).await.expect("a service name is allowed with the flag");
    let log = started.log();
    assert_eq!(log.matches(line).count(), 1, "one line says so: {log}");
    assert!(log.contains("plain http") && log.contains("signed"), "{log}");
    started.running.stop().await;

    // A private address too; a node with no flag logs no such line.
    let mut address = Spec::new("pn-addr", "web");
    address.peers = vec![("orders", "http://10.0.0.7:8080".to_owned())];
    address.private_network = true;
    node(address, &clock).await.expect("a private address is allowed").running.stop().await;
    let plain = node(Spec::new("pn-none", "mail"), &clock).await.expect("starts");
    assert!(!plain.log().contains("--private-network"), "{}", plain.log());
    plain.running.stop().await;

    // A public name is refused even with the flag.
    let mut public = Spec::new("pn-public", "web");
    public.peers = vec![("orders", "http://orders.example.org".to_owned())];
    public.private_network = true;
    let e = node(public, &clock).await.err().expect("a public name is refused");
    assert!(e.contains("orders") && e.contains("--private-network"), "{e}");
    let mut public = Spec::new("pn-public-ip", "web");
    public.peers = vec![("orders", "http://203.0.113.9:8080".to_owned())];
    public.private_network = true;
    assert!(node(public, &clock).await.is_err());

    // It needs --service.
    let mut options = Options::new("127.0.0.1:0".parse().expect("an address"), folder("pn-noservice"));
    options.private_network = true;
    let e = start(shop(), options).await.err().expect("refused without --service").to_string();
    assert!(e.contains("--private-network") && e.contains("--service"), "{e}");
}

#[tokio::test]
async fn private_network_is_refused_under_the_onion_profile() {
    let mut site = shop();
    site.profile = webcraft_model::Profile::Onion;
    for onion in [false, true] {
        let mut options = Options::new("127.0.0.1:0".parse().expect("an address"), folder("pn-onion"));
        options.private_network = true;
        options.onion = onion;
        options.service = Some("web".to_owned());
        options.env = Arc::new(|name| if name == "WEBCRAFT_CLUSTER_KEY" { Some(key_text()) } else { None });
        options.peers = vec![("orders".to_owned(), "http://orders:8080".to_owned())];
        let e = start(site.clone(), options).await.err().expect("refused").to_string();
        assert!(e.contains("--private-network") && e.contains("onion"), "{e}");
    }
}
