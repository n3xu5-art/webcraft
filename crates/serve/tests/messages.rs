//! WC-26b: messages between services, in one process (`docs/design.md` §22), end to end against the shop example
//! (`docs/examples/wc26a/shop.webcraft`: `web` takes the form and sends `order_placed`, `orders` stores it and sends `order_stored`,
//! `mail` takes that and notifies). A real server on a free port, a test clock, and the hidden seams of `webcraft_serve::MessageSeams`.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use sqlx::Row;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use webcraft_model::Site;
use webcraft_model::file::from_json;
use webcraft_serve::{MessageSeams, Options, Running, start};

const SHOP: &str = include_str!("../../../docs/examples/wc26a/shop.webcraft");
/// The test clock starts here, in seconds since 1970.
const T0: i64 = 1_800_000_000;
const DAY: i64 = 24 * 60 * 60;
const ORDER: &str = "item=lamp&email=ada%40example.org";
/// A marker that only a visitor could have sent: it must be in no log line, no list and no status.
const MARKER: &str = "SECRET-MARKER-7731";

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

async fn http(addr: SocketAddr, method: &str, path: &str, body: &[u8]) -> Reply {
    let mut head = format!("{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n");
    if method == "POST" {
        head.push_str("Content-Type: application/x-www-form-urlencoded\r\n");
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

struct Fx {
    running: Running,
    addr: SocketAddr,
    status: SocketAddr,
    data: PathBuf,
    clock: Arc<AtomicI64>,
    seams: MessageSeams,
    log: Arc<Mutex<Vec<String>>>,
}

impl Fx {
    fn log(&self) -> String {
        self.log.lock().map(|l| l.join("\n")).unwrap_or_default()
    }
    fn set_clock(&self, t: i64) {
        self.clock.store(t, Ordering::SeqCst);
    }
    async fn order(&self, body: &str) -> Reply {
        http(self.addr, "POST", "/order", body.as_bytes()).await
    }
    async fn status(&self) -> Value {
        let r = http(self.status, "GET", webcraft_serve::STATUS_PATH, b"").await;
        assert_eq!(r.status, 200, "{}", r.text());
        r.json()
    }
    /// The database of `service` (a site with services keeps one each, in `services/<id>/`).
    async fn pool(&self, service: &str) -> sqlx::SqlitePool {
        pool_at(&self.data.join("services").join(service)).await
    }
}

async fn pool_at(dir: &Path) -> sqlx::SqlitePool {
    sqlx::SqlitePool::connect(&format!("sqlite://{}?mode=rw", dir.join("site.db").display())).await.expect("opens the database")
}

fn folder(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("messages-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn shop() -> Site {
    from_json(SHOP).expect("the example opens")
}

async fn launch(site: Site, name: &str) -> Fx {
    let log = Arc::new(Mutex::new(Vec::new()));
    let sink = log.clone();
    let clock = Arc::new(AtomicI64::new(T0));
    let ticking = clock.clone();
    let data = folder(name);
    let mut options = Options::new("127.0.0.1:0".parse().expect("an address"), data.clone());
    options.status = Some("127.0.0.1:0".parse().expect("an address"));
    options.rate = webcraft_serve::RateLimit { burst: 1000, per_second: 1000.0 };
    options.clock = Arc::new(move || ticking.load(Ordering::SeqCst));
    options.log = Arc::new(move |line| {
        if let Ok(mut lines) = sink.lock() {
            lines.push(line.to_owned());
        }
    });
    let seams = MessageSeams { poll: Duration::from_millis(40), crash_after_commit: Arc::new(AtomicU32::new(0)), fault: Arc::new(AtomicU32::new(0)) };
    options.message_seams = seams.clone();
    let running = start(site, options).await.expect("starts");
    let (addr, status) = (running.addr(), running.status_addr().expect("a status address"));
    Fx { running, addr, status, data, clock, seams, log }
}

/// Waits (up to 10 s) until `what` is true.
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

/// Puts a row straight into `service`'s outbox, as an earlier run of the server (or a fault) might have left one.
async fn plant(pool: &sqlx::SqlitePool, id: &str, message: &str, data: &str, created: i64, next_try: i64) {
    sqlx::query("INSERT INTO _webcraft_outbox_events (id, message, data, created, attempts, next_try) VALUES (?1, ?2, ?3, ?4, 0, ?5)")
        .bind(id)
        .bind(message)
        .bind(data)
        .bind(created)
        .bind(next_try)
        .execute(pool)
        .await
        .expect("plants a row");
}

fn notified(data: &Path) -> Vec<String> {
    let Ok(dir) = std::fs::read_dir(data.join("outbox")) else { return Vec::new() };
    dir.filter_map(|e| e.ok()).map(|e| std::fs::read_to_string(e.path()).unwrap_or_default()).collect()
}

/// The operator's commands run on a runtime of their own, so from a test they run on a thread of their own.
async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    tokio::task::spawn_blocking(work).await.expect("the thread finishes")
}

#[tokio::test]
async fn a_form_post_on_web_is_stored_by_orders_and_told_by_mail() {
    let s = launch(shop(), "chain").await;
    let r = s.order(ORDER).await;
    assert_eq!(r.status, 200, "{}", r.text());

    let orders = s.pool("orders").await;
    until("the order is stored", || async { count(&orders, "SELECT COUNT(*) FROM orders").await == 1 }).await;
    until("mail has told someone", || async { notified(&s.data).len() == 1 }).await;
    let told = notified(&s.data);
    assert!(told[0].contains("Subject: A new order") && told[0].contains("Flow: send_receipt") && told[0].contains("ada@example.org"), "{}", told[0]);

    // Delivered: both outboxes empty, both receivers have the id in their inbox.
    let (web, mail) = (s.pool("web").await, s.pool("mail").await);
    until("the outboxes are empty", || async {
        count(&web, "SELECT COUNT(*) FROM _webcraft_outbox_events").await == 0
            && count(&orders, "SELECT COUNT(*) FROM _webcraft_outbox_events").await == 0
    })
    .await;
    assert_eq!(count(&orders, "SELECT COUNT(*) FROM _webcraft_inbox").await, 1);
    assert_eq!(count(&mail, "SELECT COUNT(*) FROM _webcraft_inbox").await, 1);
    assert_eq!(count(&web, "SELECT COUNT(*) FROM _webcraft_inbox").await, 0);
    // One delivery is not a line of the log.
    assert!(!s.log().contains("dead"), "{}", s.log());
    s.running.stop().await;
}

#[tokio::test]
async fn each_services_data_is_in_its_own_database() {
    let s = launch(shop(), "own").await;
    s.order(ORDER).await;
    let orders = s.pool("orders").await;
    until("the order is stored", || async { count(&orders, "SELECT COUNT(*) FROM orders").await == 1 }).await;

    // The site-wide database isn't made; the table is in `orders`' file and in no other.
    assert!(!s.data.join("site.db").exists(), "no site-wide database");
    for service in ["web", "orders", "mail"] {
        assert!(s.data.join("services").join(service).join("site.db").is_file(), "{service} has a database");
    }
    for service in ["web", "mail"] {
        let pool = s.pool(service).await;
        let tables = count(&pool, "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'orders'").await;
        assert_eq!(tables, 0, "{service} has no orders table");
    }
    s.running.stop().await;
}

#[tokio::test]
async fn a_flow_that_fails_after_a_send_sends_nothing() {
    // The form flow sends, then reaches a Validate whose required field nothing is wired to: the request is refused, and the
    // transaction that held the outbox row is rolled back with it.
    let mut file: Value = serde_json::from_str(SHOP).expect("json");
    let nodes = file["site"]["backend"]["flows"][0]["nodes"].as_array_mut().expect("nodes");
    nodes[0]["next"] = json!({"next": "check"});
    nodes.push(json!({
        "id": "check",
        "kind": {"type": "validate", "fields": [{"name": "zzz", "kind": {"type": "text", "max": 10}, "required": true}]},
        "next": {"next": "thanks"}
    }));
    let site = from_json(&file.to_string()).expect("opens");
    let s = launch(site, "rollback").await;
    let r = s.order(ORDER).await;
    assert_eq!(r.status, 400, "{}", r.text());
    // Give the dispatchers every chance to find something.
    tokio::time::sleep(Duration::from_millis(300)).await;
    let (web, orders) = (s.pool("web").await, s.pool("orders").await);
    assert_eq!(count(&web, "SELECT COUNT(*) FROM _webcraft_outbox_events").await, 0);
    assert_eq!(count(&orders, "SELECT COUNT(*) FROM orders").await, 0);
    assert_eq!(count(&orders, "SELECT COUNT(*) FROM _webcraft_inbox").await, 0);
    s.running.stop().await;
}

#[tokio::test]
async fn a_delivery_that_crashes_after_the_receiver_commits_runs_the_flow_once() {
    let s = launch(shop(), "crash").await;
    s.seams.crash_after_commit.store(1, Ordering::SeqCst);
    s.order(ORDER).await;
    let (web, orders) = (s.pool("web").await, s.pool("orders").await);
    until("the crash happened", || async { s.seams.crash_after_commit.load(Ordering::SeqCst) == 0 }).await;
    // The row is delivered a second time: the inbox has its id, so the flow doesn't run again and the row is only deleted.
    until("the outbox is empty", || async { count(&web, "SELECT COUNT(*) FROM _webcraft_outbox_events").await == 0 }).await;
    until("mail has told someone", || async { !notified(&s.data).is_empty() }).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(count(&orders, "SELECT COUNT(*) FROM orders").await, 1, "the receiving flow ran once");
    assert_eq!(count(&orders, "SELECT COUNT(*) FROM _webcraft_inbox").await, 1);
    assert_eq!(notified(&s.data).len(), 1, "and so did what it sent on");
    s.running.stop().await;
}

#[tokio::test]
async fn the_same_id_delivered_twice_runs_once() {
    let s = launch(shop(), "twice").await;
    let (web, orders) = (s.pool("web").await, s.pool("orders").await);
    let data = r#"{"item":"lamp","email":"ada@example.org"}"#;
    plant(&web, "sameid", "order_placed", data, T0, T0).await;
    until("the first is delivered", || async {
        count(&orders, "SELECT COUNT(*) FROM orders").await == 1 && count(&web, "SELECT COUNT(*) FROM _webcraft_outbox_events").await == 0
    })
    .await;
    // The same id comes again, as when a delete failed after the receiver had committed.
    plant(&web, "sameid", "order_placed", data, T0, T0).await;
    until("the second is gone", || async { count(&web, "SELECT COUNT(*) FROM _webcraft_outbox_events").await == 0 }).await;
    assert_eq!(count(&orders, "SELECT COUNT(*) FROM orders").await, 1, "it ran once");
    s.running.stop().await;
}

#[tokio::test]
async fn bad_data_is_dead_at_once_and_nothing_of_it_is_in_the_log_or_the_status() {
    let s = launch(shop(), "bad").await;
    let (web, orders) = (s.pool("web").await, s.pool("orders").await);
    plant(&web, "badrow", "order_placed", &format!(r#"{{"item":"{MARKER}","email":"not-an-email"}}"#), T0, T0).await;
    until("the row is dead", || async { count(&web, "SELECT COUNT(*) FROM _webcraft_outbox_events WHERE dead_reason IS NOT NULL").await == 1 }).await;
    let row = sqlx::query("SELECT attempts, dead_reason FROM _webcraft_outbox_events").fetch_one(&web).await.expect("a row");
    let reason: String = row.get(1);
    assert_eq!(reason, "email must be an email address");
    assert_eq!(count(&orders, "SELECT COUNT(*) FROM orders").await, 0, "the flow never ran");

    let log = s.log();
    assert!(log.contains("service web: the message order_placed is dead: email must be an email address"), "{log}");
    assert!(!log.contains(MARKER) && !log.contains("not-an-email"), "{log}");
    let status = s.status().await;
    assert_eq!(status["services"]["web"]["outbox"], json!({"waiting": 0, "oldest_age_s": 0, "dead": 1}));
    assert!(!status.to_string().contains(MARKER));
    // Gone from its own outbox only when the operator says so: it is still there, with its reason.
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(count(&web, "SELECT COUNT(*) FROM _webcraft_outbox_events WHERE dead_reason IS NOT NULL").await, 1);
    s.running.stop().await;
}

#[tokio::test]
async fn a_message_nobody_takes_any_more_is_dead() {
    let s = launch(shop(), "untaken").await;
    let web = s.pool("web").await;
    plant(&web, "gone", "no_such_message", "{}", T0, T0).await;
    until("the row is dead", || async {
        count(&web, "SELECT COUNT(*) FROM _webcraft_outbox_events WHERE dead_reason = 'no flow takes it'").await == 1
    })
    .await;
    s.running.stop().await;
}

#[tokio::test]
async fn a_faulting_receiver_is_retried_with_backoff_and_dead_after_seven_days() {
    let s = launch(shop(), "fault").await;
    s.seams.fault.store(1_000_000, Ordering::SeqCst);
    let web = s.pool("web").await;
    s.order(ORDER).await;
    let state = || async {
        let row = sqlx::query("SELECT attempts, next_try, dead_reason FROM _webcraft_outbox_events").fetch_one(&web).await.expect("a row");
        (row.get::<i64, _>(0), row.get::<i64, _>(1), row.get::<Option<String>, _>(2))
    };
    // The first try faults at once: one more try in 1 s.
    until("the first fault", || async { state().await.0 == 1 }).await;
    assert_eq!(state().await, (1, T0 + 1, None));

    // Each later try waits twice as long, up to 5 minutes. The clock doesn't move until the test moves it, so nothing is tried early.
    let mut now = T0;
    let mut waits = Vec::new();
    for tries in 2..=12 {
        now += 10_000;
        s.set_clock(now);
        until("the next try", || async { state().await.0 == tries }).await;
        let (_, next, dead) = state().await;
        assert_eq!(dead, None);
        waits.push(next - now);
    }
    assert_eq!(&waits[..4], &[2, 4, 8, 16], "doubling: {waits:?}");
    assert!(waits.iter().all(|w| *w <= 300), "capped at 5 minutes: {waits:?}");
    assert_eq!(*waits.last().unwrap_or(&0), 300);
    assert_eq!(count(&s.pool("orders").await, "SELECT COUNT(*) FROM orders").await, 0);

    // Seven days after it was made it gives up, with the last fault in a few words.
    s.set_clock(T0 + 7 * DAY + 1);
    until("the row is dead", || async { state().await.2.is_some() }).await;
    assert_eq!(state().await.2.as_deref(), Some("a fault was made for a test"));
    let log = s.log();
    assert!(log.contains("service web: the message order_placed is dead: a fault was made for a test"), "{log}");
    assert!(!log.contains("ada@example.org"), "{log}");
    s.running.stop().await;
}

#[tokio::test]
async fn a_full_outbox_fails_the_flow_and_drops_nothing() {
    let s = launch(shop(), "full").await;
    let web = s.pool("web").await;
    // 10,000 rows waiting, none due for a long while.
    sqlx::query(
        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 10000) \
         INSERT INTO _webcraft_outbox_events (id, message, data, created, attempts, next_try) \
         SELECT 'row' || i, 'order_placed', '{}', ?1, 0, ?2 FROM n",
    )
    .bind(T0 - 100)
    .bind(T0 + 100 * DAY)
    .execute(&web)
    .await
    .expect("fills the outbox");
    let r = s.order(ORDER).await;
    assert_eq!(r.status, 503, "{}", r.text());
    assert!(s.log().contains("flow place_order: the outbox of service web is full"), "{}", s.log());
    assert_eq!(count(&web, "SELECT COUNT(*) FROM _webcraft_outbox_events").await, 10_000, "nothing was added or dropped");
    let status = s.status().await;
    assert_eq!(status["services"]["web"]["outbox"], json!({"waiting": 10_000, "oldest_age_s": 100, "dead": 0}));
    assert_eq!(status["flows"]["place_order"]["failures"], 1);
    s.running.stop().await;
}

#[tokio::test]
async fn status_has_an_entry_for_each_service() {
    let s = launch(shop(), "status").await;
    let status = s.status().await;
    let names: Vec<&String> = status["services"].as_object().expect("services").keys().collect();
    assert_eq!(names, ["mail", "orders", "web"]);
    for id in ["web", "orders", "mail"] {
        assert_eq!(
            status["services"][id],
            json!({"outbox": {"waiting": 0, "oldest_age_s": 0, "dead": 0}, "inbox": {"count": 0}, "peers": {}, "refused": {"signature": 0, "timestamp": 0, "format": 0, "unknown": 0}})
        );
    }
    s.order(ORDER).await;
    until("mail has told someone", || async { !notified(&s.data).is_empty() }).await;
    // Counted at most once a second, so look again after that.
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let status = s.status().await;
    assert_eq!(status["services"]["orders"]["inbox"]["count"], 1);
    assert_eq!(status["services"]["mail"]["inbox"]["count"], 1);
    assert_eq!(status["services"]["web"]["inbox"]["count"], 0);
    assert_eq!(status["storage"]["rows"]["orders"], 1);
    assert!(status["storage"]["db_bytes"].as_u64().unwrap_or(0) > 0);
    s.running.stop().await;
}

#[tokio::test]
async fn a_site_without_services_is_one_service_called_site() {
    let mut site = shop();
    site.backend.services.clear();
    site.backend.front = None;
    let s = launch(site, "single").await;
    s.order(ORDER).await;
    until("mail has told someone", || async { !notified(&s.data).is_empty() }).await;
    // As before WC-26b: the one database is the data folder's own, and there is no `services` folder.
    assert!(s.data.join("site.db").is_file());
    assert!(!s.data.join("services").exists());
    let pool = pool_at(&s.data).await;
    assert_eq!(count(&pool, "SELECT COUNT(*) FROM orders").await, 1);
    let status = s.status().await;
    assert_eq!(status["services"].as_object().map(|o| o.keys().cloned().collect::<Vec<_>>()), Some(vec!["site".to_owned()]));
    s.running.stop().await;
}

#[tokio::test]
async fn the_messages_commands_list_retry_and_drop_dead_rows_and_never_show_data() {
    let s = launch(shop(), "admin").await;
    let (web, orders) = (s.pool("web").await, s.pool("orders").await);
    let good = r#"{"item":"lamp","email":"ada@example.org"}"#;
    plant(&web, "AAAAAAAAAAAAAAAAAAAAAA", "order_placed", &format!(r#"{{"item":"{MARKER}","email":"nope"}}"#), T0, T0).await;
    until("the row is dead", || async { count(&web, "SELECT COUNT(*) FROM _webcraft_outbox_events WHERE dead_reason IS NOT NULL").await == 1 }).await;
    let Fx { running, data, .. } = s;
    running.stop().await;
    let pool_of = |service: &str| {
        let dir = data.join("services").join(service);
        async move { pool_at(&dir).await }
    };

    let site = shop();
    let list = blocking({
        let (site, data) = (site.clone(), data.clone());
        move || webcraft_serve::admin::dead_messages(&site, &data)
    })
    .await
    .expect("lists");
    assert_eq!(list.len(), 1);
    assert_eq!((list[0].id.as_str(), list[0].service.as_str(), list[0].message.as_str()), ("AAAAAAAAAAAAAAAAAAAAAA", "web", "order_placed"));
    assert_eq!((list[0].attempts, list[0].reason.as_str()), (1, "email must be an email address"));
    assert!(!format!("{list:?}").contains(MARKER), "no data in the list");

    // Short, unknown and absent ids are refused with a sentence.
    let drop_of = |who: &'static str| {
        let (site, data) = (site.clone(), data.clone());
        async move { blocking(move || webcraft_serve::admin::drop_message(&site, &data, who)).await.expect_err("refused").to_string() }
    };
    assert!(drop_of("AAAA").await.contains("at least the first 8"));
    assert!(drop_of("ZZZZZZZZZZ").await.contains("no such dead message"));

    // Retry: the row is waiting again, with a fresh start. With good data this time it would go through; here it is the same bad row,
    // so it dies again, which is what a retry of data that can't get better does.
    blocking({
        let (site, data) = (site.clone(), data.clone());
        move || webcraft_serve::admin::retry_message(&site, &data, "AAAAAAAA", T0 + 5)
    })
    .await
    .expect("retries");
    let row = sqlx::query("SELECT attempts, created, next_try, dead_reason FROM _webcraft_outbox_events").fetch_one(&web).await.expect("a row");
    assert_eq!((row.get::<i64, _>(0), row.get::<i64, _>(1), row.get::<i64, _>(2), row.get::<Option<String>, _>(3)), (0, T0 + 5, T0 + 5, None));
    // A row that isn't dead can't be retried or dropped by this.
    assert!(drop_of("AAAAAAAA").await.contains("no such dead message"));

    // Put good data in the row and let a new server deliver it.
    sqlx::query("UPDATE _webcraft_outbox_events SET data = ?1").bind(good).execute(&web).await.expect("updates");
    web.close().await;
    orders.close().await;
    let mut options = Options::new("127.0.0.1:0".parse().expect("an address"), data.clone());
    options.message_seams.poll = Duration::from_millis(40);
    options.clock = Arc::new(|| T0 + 100);
    let again = start(site.clone(), options).await.expect("starts");
    let orders = pool_of("orders").await;
    until("the order is stored", || async { count(&orders, "SELECT COUNT(*) FROM orders").await == 1 }).await;
    again.stop().await;

    // Drop: a dead row goes.
    let web = pool_of("web").await;
    plant(&web, "BBBBBBBBBBBBBBBBBBBBBB", "order_placed", "[]", T0, T0).await;
    sqlx::query("UPDATE _webcraft_outbox_events SET dead_reason = 'for the test' WHERE id = 'BBBBBBBBBBBBBBBBBBBBBB'")
        .execute(&web)
        .await
        .expect("kills");
    blocking({
        let (site, data) = (site.clone(), data.clone());
        move || webcraft_serve::admin::drop_message(&site, &data, "BBBBBBBB")
    })
    .await
    .expect("drops");
    assert_eq!(count(&web, "SELECT COUNT(*) FROM _webcraft_outbox_events").await, 0);
}

#[tokio::test]
async fn the_people_of_a_site_with_services_are_in_the_front_services_folder() {
    let site = shop();
    assert_eq!(webcraft_serve::admin::people_dir(&site, Path::new("/data")), PathBuf::from("/data/services/web"));
    let mut plain = site;
    plain.backend.services.clear();
    plain.backend.front = None;
    assert_eq!(webcraft_serve::admin::people_dir(&plain, Path::new("/data")), PathBuf::from("/data"));
}

#[tokio::test]
async fn a_flow_run_from_a_message_counts_in_the_status() {
    let s = launch(shop(), "counted").await;
    assert_eq!(s.order(ORDER).await.status, 200);
    let orders = s.pool("orders").await;
    until("the order is stored", || async { count(&orders, "SELECT COUNT(*) FROM orders").await == 1 }).await;
    until("mail has told someone", || async { notified(&s.data).len() == 1 }).await;
    let status = s.status().await;
    let flows = status["flows"].as_object().expect("flows");
    // The flow that takes a message ran once, with no failure; the Notify files are `storage.mail`, the messages `services.<id>.outbox`.
    let ran: Vec<(&String, u64)> = flows.iter().map(|(id, f)| (id, f["runs"].as_u64().unwrap_or(0))).collect();
    assert!(ran.iter().all(|(_, runs)| *runs == 1), "each flow of the chain ran once: {ran:?}");
    assert!(flows.values().all(|f| f["failures"] == 0), "{flows:?}");
    assert!(status["storage"].get("outbox").is_none() && status["storage"]["mail"]["limit"].is_u64(), "{}", status["storage"]);
    s.running.stop().await;
}
