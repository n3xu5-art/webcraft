//! WC-32: flows that run on a schedule (`docs/design.md` §25), end to end: a real server on a free port, a test clock that is moved by
//! hand, and the hidden seams of `webcraft_serve::MessageSeams`.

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
const HOUR: i64 = 60 * 60;
const DAY: i64 = 24 * HOUR;
/// Friday 2027-01-15, 08:00:00 UTC, on the hour. The test clock starts ten minutes later.
const EIGHT: i64 = 1_800_000_000;
const T0: i64 = EIGHT + 600;
/// Long enough for many looks of the runner (one every 20 ms), when nothing should happen.
const QUIET: Duration = Duration::from_millis(400);

struct Fx {
    running: Running,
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
    async fn status(&self) -> Value {
        let mut stream = TcpStream::connect(self.status).await.expect("connects");
        let ask = format!("GET {} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n", webcraft_serve::STATUS_PATH);
        stream.write_all(ask.as_bytes()).await.expect("asks");
        let mut got = Vec::new();
        tokio::time::timeout(Duration::from_secs(10), stream.read_to_end(&mut got)).await.expect("in time").expect("answers");
        let split = got.windows(4).position(|w| w == b"\r\n\r\n").expect("a whole head");
        serde_json::from_slice(&got[split + 4..]).expect("json")
    }
    /// The status of the scheduled flow `id`, once the kept count of rows (a second old at most) is asked for again.
    async fn schedule(&self, id: &str) -> Value {
        tokio::time::sleep(Duration::from_millis(1100)).await;
        self.status().await["schedules"][id].clone()
    }
}

fn folder(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("schedules-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

async fn launch(site: Site, data: PathBuf, now: i64) -> Fx {
    let log = Arc::new(Mutex::new(Vec::new()));
    let sink = log.clone();
    let clock = Arc::new(AtomicI64::new(now));
    let ticking = clock.clone();
    let mut options = Options::new("127.0.0.1:0".parse().expect("an address"), data.clone());
    options.status = Some("127.0.0.1:0".parse().expect("an address"));
    options.clock = Arc::new(move || ticking.load(Ordering::SeqCst));
    options.log = Arc::new(move |line| {
        if let Ok(mut lines) = sink.lock() {
            lines.push(line.to_owned());
        }
    });
    let seams = MessageSeams { poll: Duration::from_millis(20), crash_after_commit: Arc::default(), fault: Arc::new(AtomicU32::new(0)) };
    options.message_seams = seams.clone();
    let running = start(site, options).await.expect("starts");
    let status = running.status_addr().expect("a status address");
    Fx { running, status, data, clock, seams, log }
}

/// The shop's pages with a backend of its own: a collection `marks`, and a flow `tick` that stores a mark and tells the owner.
fn ticking(every: &str) -> Value {
    let mut file: Value = serde_json::from_str(SHOP).expect("json");
    for page in file["site"]["pages"].as_array_mut().expect("pages") {
        page["body"] = json!([]);
    }
    file["site"]["backend"] = json!({
        "collections": [{"name": "marks", "fields": [{"name": "text", "kind": {"type": "text", "max": 100}, "required": true}]}],
        "flows": [{
            "id": "tick",
            "trigger": {"type": "schedule", "every": every},
            "start": "mark",
            "nodes": [
                {"id": "mark", "kind": {"type": "store", "collection": "marks"}, "inputs": {"text": "it was time"}, "next": {"next": "tell"}},
                {"id": "tell", "kind": {"type": "notify", "subject": "It was time"}, "inputs": {"message": "It was time."}}
            ]
        }]
    });
    file
}

fn site(file: &Value) -> Site {
    from_json(&file.to_string()).expect("the site opens")
}

async fn pool_at(dir: &Path) -> sqlx::SqlitePool {
    sqlx::SqlitePool::connect(&format!("sqlite://{}?mode=rw", dir.join("site.db").display())).await.expect("opens the database")
}

async fn count(dir: &Path, sql: &'static str) -> i64 {
    let pool = pool_at(dir).await;
    let n = sqlx::query(sql).fetch_one(&pool).await.expect("runs").get::<i64, _>(0);
    pool.close().await;
    n
}

async fn marks(dir: &Path) -> i64 {
    count(dir, "SELECT COUNT(*) FROM marks").await
}

async fn until_marks(dir: &Path, wanted: i64) {
    for _ in 0..250 {
        if marks(dir).await == wanted {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("gave up waiting for {wanted} marks: there are {}", marks(dir).await);
}

fn notified(data: &Path) -> usize {
    std::fs::read_dir(data.join("outbox")).map(|d| d.count()).unwrap_or(0)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_flow_runs_on_the_hour_once_and_again_the_next_hour() {
    let s = launch(site(&ticking("hour")), folder("hour"), T0).await;
    assert!(s.log().contains("the flow tick runs on a schedule: next at 2027-01-15T09:00:00Z"), "{}", s.log());
    assert!(!s.log().contains("not run yet"), "{}", s.log());
    // Not at start, and not a second early.
    tokio::time::sleep(QUIET).await;
    s.set_clock(EIGHT + HOUR - 1);
    tokio::time::sleep(QUIET).await;
    assert_eq!(marks(&s.data).await, 0);
    s.set_clock(EIGHT + HOUR);
    until_marks(&s.data, 1).await;
    // Once for the time, however often the runner looks.
    tokio::time::sleep(QUIET).await;
    assert_eq!((marks(&s.data).await, notified(&s.data)), (1, 1));
    assert_eq!(
        s.schedule("tick").await,
        json!({"every": "hour", "due": "2027-01-15T10:00:00Z", "last_run": "2027-01-15T09:00:00Z", "failed_tries": 0})
    );
    assert_eq!(s.status().await["flows"]["tick"]["runs"], 1);
    s.set_clock(EIGHT + 2 * HOUR + 5);
    until_marks(&s.data, 2).await;
    s.running.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn times_missed_while_it_was_stopped_run_once_at_the_start() {
    let data = folder("missed");
    let s = launch(site(&ticking("hour")), data.clone(), T0).await;
    s.running.stop().await;
    // Ten hours later.
    let s = launch(site(&ticking("hour")), data.clone(), T0 + 10 * HOUR).await;
    until_marks(&data, 1).await;
    tokio::time::sleep(QUIET).await;
    assert_eq!(marks(&data).await, 1, "one run for the ten");
    assert_eq!(s.schedule("tick").await["due"], "2027-01-15T19:00:00Z");
    s.running.stop().await;
    // A restart in the same hour runs nothing.
    let s = launch(site(&ticking("hour")), data.clone(), T0 + 10 * HOUR + 60).await;
    tokio::time::sleep(QUIET).await;
    assert_eq!(marks(&data).await, 1);
    s.running.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_fault_stores_nothing_is_tried_again_and_is_logged_once() {
    let s = launch(site(&ticking("day")), folder("fault"), T0).await;
    s.seams.fault.store(3, Ordering::SeqCst);
    let midnight = EIGHT + 16 * HOUR;
    s.set_clock(midnight);
    // The first try fails; the next is a second away, and the clock stands still.
    for _ in 0..100 {
        if s.seams.fault.load(Ordering::SeqCst) == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    tokio::time::sleep(QUIET).await;
    assert_eq!((s.seams.fault.load(Ordering::SeqCst), marks(&s.data).await, notified(&s.data)), (2, 0, 0));
    assert_eq!(s.schedule("tick").await, json!({"every": "day", "due": "2027-01-16T00:00:00Z", "last_run": null, "failed_tries": 1}));
    // Two more fail, after 1 and 2 seconds, and the one 4 seconds after that works.
    for (at, left) in [(1, 1), (3, 0)] {
        s.set_clock(midnight + at);
        for _ in 0..100 {
            if s.seams.fault.load(Ordering::SeqCst) == left {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        tokio::time::sleep(QUIET).await;
        assert_eq!((s.seams.fault.load(Ordering::SeqCst), marks(&s.data).await), (left, 0));
    }
    s.set_clock(midnight + 7);
    until_marks(&s.data, 1).await;
    assert_eq!(s.schedule("tick").await["due"], "2027-01-17T00:00:00Z");
    let log = s.log();
    assert_eq!(log.matches("its scheduled run failed").count(), 1, "{log}");
    assert_eq!(log.matches("its scheduled run worked, after 3 that failed").count(), 1, "{log}");
    s.running.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_flow_that_refuses_itself_stores_nothing_and_waits_for_its_next_time() {
    let mut file = ticking("hour");
    let nodes = file["site"]["backend"]["flows"][0]["nodes"].as_array_mut().expect("nodes");
    nodes[0]["next"]["next"] = json!("check");
    nodes.push(json!({
        "id": "check",
        "kind": {"type": "validate", "fields": [{"name": "zzz", "kind": {"type": "text", "max": 10}, "required": true}]},
        "next": {"next": "tell"}
    }));
    let s = launch(site(&file), folder("refused"), T0).await;
    s.set_clock(EIGHT + HOUR);
    tokio::time::sleep(QUIET).await;
    s.set_clock(EIGHT + HOUR + 1000);
    tokio::time::sleep(QUIET).await;
    let log = s.log();
    assert_eq!(log.matches("its scheduled run stopped: the flow refused it: zzz").count(), 1, "{log}");
    assert_eq!((marks(&s.data).await, notified(&s.data)), (0, 0), "what it stored before it stopped is gone");
    assert_eq!(s.schedule("tick").await, json!({"every": "hour", "due": "2027-01-15T10:00:00Z", "last_run": null, "failed_tries": 0}));
    s.running.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_clock_that_was_ahead_does_not_put_a_flow_to_sleep() {
    let data = folder("clock");
    // Started, and due, a year ahead.
    let s = launch(site(&ticking("day")), data.clone(), T0 + 365 * DAY).await;
    s.set_clock(T0);
    tokio::time::sleep(QUIET).await;
    assert_eq!(s.schedule("tick").await["due"], "2027-01-16T00:00:00Z");
    assert!(s.log().contains("the clock went back"), "{}", s.log());
    s.set_clock(EIGHT + 16 * HOUR);
    until_marks(&data, 1).await;
    // A step back of a second across the time doesn't run it twice.
    s.set_clock(EIGHT + 16 * HOUR - 1);
    tokio::time::sleep(QUIET).await;
    s.set_clock(EIGHT + 16 * HOUR + 1);
    tokio::time::sleep(QUIET).await;
    assert_eq!(marks(&data).await, 1);
    s.running.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_changed_schedule_starts_afresh_and_a_site_without_one_keeps_no_table() {
    let data = folder("changed");
    let s = launch(site(&ticking("hour")), data.clone(), T0).await;
    s.running.stop().await;
    // Every week now, two hours on: the hour that was due is not run, and Monday is.
    let s = launch(site(&ticking("week")), data.clone(), T0 + 2 * HOUR).await;
    tokio::time::sleep(QUIET).await;
    assert_eq!(marks(&data).await, 0);
    assert_eq!(s.schedule("tick").await["due"], "2027-01-18T00:00:00Z");
    s.running.stop().await;
    let mut file = ticking("week");
    file["site"]["backend"]["flows"] = json!([]);
    let s = launch(site(&file), data.clone(), T0 + 30 * DAY).await;
    assert_eq!(count(&data, "SELECT COUNT(*) FROM sqlite_master WHERE name = '_webcraft_schedules'").await, 0);
    assert_eq!(s.status().await["schedules"], json!({}));
    s.running.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_scheduled_flow_needs_no_collection() {
    let mut file = ticking("hour");
    file["site"]["backend"]["collections"] = json!([]);
    file["site"]["backend"]["flows"][0]["start"] = json!("tell");
    file["site"]["backend"]["flows"][0]["nodes"].as_array_mut().expect("nodes").remove(0);
    let s = launch(site(&file), folder("bare"), T0).await;
    s.set_clock(EIGHT + HOUR);
    for _ in 0..250 {
        if notified(&s.data) == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    tokio::time::sleep(QUIET).await;
    assert_eq!(notified(&s.data), 1);
    s.running.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn with_services_a_scheduled_flow_runs_in_its_own_and_its_message_reaches_another() {
    let mut file: Value = serde_json::from_str(SHOP).expect("json");
    file["site"]["backend"]["flows"].as_array_mut().expect("flows").push(json!({
        "id": "standing_order",
        "trigger": {"type": "schedule", "every": "day"},
        "start": "send",
        "nodes": [{"id": "send", "kind": {"type": "send", "message": "order_placed"}, "inputs": {"item": "lamp", "email": "ada@example.org"}}]
    }));
    file["site"]["backend"]["services"][0]["flows"].as_array_mut().expect("flows").push(json!("standing_order"));
    let s = launch(site(&file), folder("services"), T0).await;
    let of = |service: &str| s.data.join("services").join(service);
    for (service, tables) in [("web", 1), ("orders", 0), ("mail", 0)] {
        assert_eq!(count(&of(service), "SELECT COUNT(*) FROM sqlite_master WHERE name = '_webcraft_schedules'").await, tables, "{service}");
    }
    s.set_clock(EIGHT + 16 * HOUR);
    for _ in 0..250 {
        if notified(&s.data) == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(count(&of("orders"), "SELECT COUNT(*) FROM orders").await, 1);
    assert_eq!(notified(&s.data), 1, "the order's receipt");
    s.running.stop().await;
}

/// The mails to the owner, each as its whole text, in the order they were written.
fn mails(data: &Path) -> Vec<String> {
    let Ok(folder) = std::fs::read_dir(data.join("outbox")) else { return Vec::new() };
    let mut files: Vec<PathBuf> = folder.map(|e| e.expect("an entry").path()).collect();
    files.sort();
    files.iter().map(|f| std::fs::read_to_string(f).expect("reads")).collect()
}

#[tokio::test]
async fn the_crm_tells_the_owner_each_day_how_many_answers_are_late_and_nothing_when_none_is() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../samples/crm/crm.webcraft");
    let crm = from_json(&std::fs::read_to_string(file).expect("the sample")).expect("opens");
    let fx = launch(crm, folder("crm"), T0).await;
    // Each day is done when the flow is due again.
    let day = async |n: i64| {
        fx.set_clock(T0 + n * DAY);
        for _ in 0..40 {
            if fx.schedule("late_answers").await["last_run"].as_str().is_some_and(|at| at.starts_with(&format!("2027-01-{}T", 15 + n))) {
                return;
            }
        }
        panic!("day {n} didn't run: {} {}", fx.schedule("late_answers").await, fx.log());
    };
    let pool = pool_at(&fx.data).await;
    let sql = async |statement: &'static str| sqlx::query(statement).execute(&pool).await.expect("runs");
    sql("INSERT INTO contacts (id, name) VALUES ('a', 'Ada Park')").await;
    // Expected on the 16th, the day this first runs: due, and not late.
    sql("INSERT INTO deals (id, contact, title, amount, stage, expected) VALUES
        ('due', 'a', 'Posters', 1, 'New', '2027-01-16'), ('later', 'a', 'Zines', 1, 'Quoted', '2027-02-01'),
        ('won', 'a', 'Cards', 1, 'Won', '2027-01-02'), ('lost', 'a', 'Pins', 1, 'Lost', '2027-01-02')")
    .await;
    day(1).await;
    assert_eq!(mails(&fx.data), Vec::<String>::new());
    day(2).await;
    let sent = mails(&fx.data);
    assert!(sent.len() == 1 && sent[0].contains("Answers are late") && sent[0].contains("late: 1."), "{sent:?}");
    assert!(!sent[0].contains("Posters") && !sent[0].contains("Ada"), "the mail says how many, and never whose: {sent:?}");
    sql("UPDATE deals SET stage = 'Won' WHERE id = 'due'").await;
    day(3).await;
    assert_eq!(mails(&fx.data).len(), 1);
    pool.close().await;
    fx.running.stop().await;
}
