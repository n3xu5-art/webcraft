//! Alerts' channels end to end (WC-22e2, `docs/design.md` §30): a real server with an `alerts.toml`, a stand-in ntfy server on a
//! loopback port that keeps what it is sent, the mail folder, the counts in status, and `--alerts-test`. No network.

mod common;

use std::io::{Read as _, Write as _};
use std::net::{SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, AtomicU16, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use common::{exchange, parse};
use serde_json::Value;
use webcraft_model::Site;
use webcraft_model::file::from_json;
use webcraft_serve::{Options, Running, STATUS_PATH, alerts_test, start};

const CONTACT: &str = include_str!("../../../docs/examples/wc13b1/contact.webcraft");
const TOKEN: &str = "tk_secret_never_shown_1234";

fn contact() -> Site {
    from_json(CONTACT).expect("the example opens")
}

fn folder(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("alerts-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a folder");
    dir
}

fn put(dir: &Path, name: &str, text: &str) {
    std::fs::write(dir.join(name), text).expect("written");
}

#[cfg(unix)]
fn chmod(dir: &Path, name: &str, mode: u32) {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::set_permissions(dir.join(name), std::fs::Permissions::from_mode(mode)).expect("mode set");
}

/// A stand-in ntfy server: it keeps each request whole and answers with `answer`'s status.
struct Ntfy {
    addr: SocketAddr,
    seen: Arc<Mutex<Vec<String>>>,
    answer: Arc<AtomicU16>,
}

impl Ntfy {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
        let addr = listener.local_addr().expect("its address");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let answer = Arc::new(AtomicU16::new(200));
        let (kept, status) = (seen.clone(), answer.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let mut got = Vec::new();
                let mut buf = [0u8; 4096];
                while let Ok(n) = stream.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    got.extend_from_slice(&buf[..n]);
                    let text = String::from_utf8_lossy(&got);
                    if let Some(end) = text.find("\r\n\r\n") {
                        let length = text[..end]
                            .lines()
                            .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap_or(0)))
                            .unwrap_or(0);
                        if got.len() >= end + 4 + length {
                            break;
                        }
                    }
                }
                kept.lock().expect("lock").push(String::from_utf8_lossy(&got).into_owned());
                let code = status.load(Ordering::Relaxed);
                let extra = if (300..400).contains(&code) { "Location: http://127.0.0.1:1/elsewhere\r\n" } else { "" };
                let _ = write!(stream, "HTTP/1.1 {code} X\r\n{extra}Content-Length: 0\r\nConnection: close\r\n\r\n");
            }
        });
        Self { addr, seen, answer }
    }

    fn url(&self) -> String {
        format!("http://{}/my-site-alerts", self.addr)
    }

    fn requests(&self) -> Vec<String> {
        self.seen.lock().map(|s| s.clone()).unwrap_or_default()
    }
}

struct Fixture {
    _running: Running,
    status: SocketAddr,
    data: PathBuf,
    log: Arc<Mutex<Vec<String>>>,
    clock: Arc<AtomicI64>,
}

fn now() -> i64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn options(data: &Path, log: &Arc<Mutex<Vec<String>>>, clock: &Arc<AtomicI64>) -> Options {
    let mut options = Options::new("127.0.0.1:0".parse().expect("an address"), data.to_path_buf());
    options.status = Some("127.0.0.1:0".parse().expect("an address"));
    let sink = log.clone();
    options.log = Arc::new(move |line| {
        if let Ok(mut lines) = sink.lock() {
            lines.push(line.to_owned());
        }
    });
    let seen = clock.clone();
    options.clock = Arc::new(move || seen.load(Ordering::Relaxed));
    options.alerts_every = Duration::from_millis(100);
    options
}

async fn launch(name: &str, prepare: impl FnOnce(&Path)) -> Fixture {
    let data = folder(name);
    prepare(&data);
    let log = Arc::new(Mutex::new(Vec::new()));
    let clock = Arc::new(AtomicI64::new(now()));
    let running = start(contact(), options(&data, &log, &clock)).await.expect("starts");
    let status = running.status_addr().expect("a status address");
    Fixture { _running: running, status, data, log, clock }
}

impl Fixture {
    async fn status(&self) -> Value {
        let raw = format!("GET {STATUS_PATH} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Length: 0\r\n\r\n").into_bytes();
        let r = parse(&exchange(self.status, &raw).await, false);
        assert_eq!(r.status, 200);
        r.json()
    }

    fn lines(&self) -> String {
        self.log.lock().map(|l| l.join("\n")).unwrap_or_default()
    }

    /// Waits until `done` holds, or fails after a few seconds.
    async fn until(&self, what: &str, mut done: impl FnMut() -> bool) {
        let began = Instant::now();
        while !done() {
            assert!(began.elapsed() < Duration::from_secs(10), "waited too long for {what}; the log: {}", self.lines());
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    fn mail(&self) -> Vec<String> {
        let mut files: Vec<String> = std::fs::read_dir(self.data.join("outbox"))
            .map(|d| d.filter_map(|e| e.ok()).filter_map(|e| std::fs::read_to_string(e.path()).ok()).collect())
            .unwrap_or_default();
        files.sort();
        files
    }
}

/// A canary that is there but doesn't verify (there is no operator key): a condition that holds from the first look.
fn bad_canary(dir: &Path) {
    put(dir, "canary.txt.asc", "not a signed message\n");
}

#[tokio::test]
async fn an_alert_goes_to_ntfy_with_the_token_and_to_the_mail_folder_and_is_counted() {
    let ntfy = Ntfy::start();
    let url = ntfy.url();
    let s = launch("both", |d| {
        bad_canary(d);
        put(d, "alerts.toml", &format!("ntfy = \"{url}\"\nntfy_token_file = \"ntfy.token\"\nmail = true\n"));
        put(d, "ntfy.token", &format!("{TOKEN}\n"));
        #[cfg(unix)]
        chmod(d, "ntfy.token", 0o600);
    })
    .await;
    s.until("the ntfy alert", || !ntfy.requests().is_empty()).await;
    let request = &ntfy.requests()[0];
    assert!(request.starts_with("POST /my-site-alerts "), "{request}");
    assert!(request.contains(&format!("authorization: Bearer {TOKEN}")) || request.contains(&format!("Authorization: Bearer {TOKEN}")), "{request}");
    assert!(request.ends_with("the canary doesn't verify."), "{request}");
    s.until("the mail alert", || !s.mail().is_empty()).await;
    let mail = &s.mail()[0];
    assert!(mail.contains("the canary doesn't verify.") && mail.contains("Alert: "), "{mail}");
    let status = s.status().await;
    let alerts = &status["alerts"];
    assert_eq!(alerts["ntfy"]["on"], true);
    assert_eq!(alerts["ntfy"]["sent"], 1);
    assert_eq!(alerts["mail"]["sent"], 1);
    assert_eq!(alerts["ntfy"]["failed"], 0);
    assert_eq!(status["storage"]["mail"]["waiting"], 1, "an alert counts against the outbox like any message");
    let lines = s.lines();
    assert!(lines.contains("alerts go to the ntfy server at 127.0.0.1 and the mail folder"), "{lines}");
    assert!(!lines.contains(TOKEN) && !status.to_string().contains(TOKEN), "the token is never shown");
    // Said once: the next looks send nothing more while it holds.
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(ntfy.requests().len(), 1);
}

#[tokio::test]
async fn a_refused_send_is_tried_once_more_then_counted_failed_and_a_redirect_is_not_followed() {
    let ntfy = Ntfy::start();
    ntfy.answer.store(302, Ordering::Relaxed);
    let url = ntfy.url();
    let s = launch("redirect", |d| {
        bad_canary(d);
        put(d, "alerts.toml", &format!("ntfy = \"{url}\"\n"));
    })
    .await;
    s.until("the first try", || ntfy.requests().len() == 1).await;
    s.until("the first failure logged", || s.lines().contains("tried once more at the next check")).await;
    assert!(s.lines().contains("a redirect, which isn't followed"), "{}", s.lines());
    s.clock.fetch_add(60, Ordering::Relaxed);
    s.until("the second try", || ntfy.requests().len() == 2).await;
    s.until("the failure counted", || s.lines().contains("and was dropped")).await;
    let status = s.status().await;
    assert_eq!(status["alerts"]["ntfy"]["failed"], 1);
    assert_eq!(status["alerts"]["ntfy"]["sent"], 0);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(ntfy.requests().len(), 2, "no third try, and the redirect's address is never asked");
}

#[tokio::test]
async fn a_refused_token_is_said_without_the_token() {
    let ntfy = Ntfy::start();
    ntfy.answer.store(403, Ordering::Relaxed);
    let url = ntfy.url();
    let s = launch("refused", |d| {
        bad_canary(d);
        put(d, "alerts.toml", &format!("ntfy = \"{url}\"\nntfy_token_file = \"ntfy.token\"\n"));
        put(d, "ntfy.token", TOKEN);
        #[cfg(unix)]
        chmod(d, "ntfy.token", 0o600);
    })
    .await;
    s.until("the refusal logged", || s.lines().contains("the ntfy server refused the token")).await;
    assert!(!s.lines().contains(TOKEN));
}

#[cfg(unix)]
#[tokio::test]
async fn a_token_file_others_can_read_stops_the_start_naming_its_mode() {
    let data = folder("mode");
    put(&data, "alerts.toml", "ntfy = \"https://ntfy.example.org/my-site\"\nntfy_token_file = \"ntfy.token\"\n");
    put(&data, "ntfy.token", TOKEN);
    chmod(&data, "ntfy.token", 0o644);
    let log = Arc::new(Mutex::new(Vec::new()));
    let clock = Arc::new(AtomicI64::new(now()));
    let Err(e) = start(contact(), options(&data, &log, &clock)).await else { panic!("a readable token file is refused") };
    let said = e.to_string();
    assert!(said.contains("ntfy.token") && said.contains("0644") && said.contains("chmod 600"), "{said}");
    assert!(!said.contains(TOKEN));
}

#[tokio::test]
async fn a_wrong_setting_stops_the_start_naming_its_line() {
    let data = folder("wrong");
    put(&data, "alerts.toml", "mail = true\nntfy = \"http://ntfy.example.org/x\"\n");
    let log = Arc::new(Mutex::new(Vec::new()));
    let clock = Arc::new(AtomicI64::new(now()));
    let Err(e) = start(contact(), options(&data, &log, &clock)).await else { panic!("plain http to another host is refused") };
    assert!(e.to_string().contains("https://"), "{e}");
}

#[tokio::test]
async fn with_no_alerts_file_nothing_is_said_or_sent() {
    let s = launch("none", bad_canary).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!s.lines().contains("alert"), "{}", s.lines());
    assert!(s.mail().is_empty());
    let status = s.status().await;
    assert_eq!(status["alerts"]["ntfy"]["on"], false);
    assert_eq!(status["alerts"]["mail"]["on"], false);
}

#[tokio::test]
async fn the_test_sends_one_alert_through_each_channel() {
    let ntfy = Ntfy::start();
    let data = folder("test");
    put(&data, "alerts.toml", &format!("ntfy = \"{}\"\nmail = true\n", ntfy.url()));
    let site = contact();
    let lines = tokio::task::spawn_blocking(move || alerts_test(&site, &data, false)).await.expect("ran").expect("set up");
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines.iter().all(|(_, ok)| *ok), "{lines:?}");
    assert!(lines[0].0.starts_with("ntfy: sent to 127.0.0.1"));
    assert!(lines[1].0.starts_with("mail: written to outbox/"));
    assert!(ntfy.requests()[0].ends_with(&format!("test alert from {}", contact().name)));
    ntfy.answer.store(500, Ordering::Relaxed);
    let data = folder("test2");
    put(&data, "alerts.toml", &format!("ntfy = \"{}\"\n", ntfy.url()));
    let site = contact();
    let lines = tokio::task::spawn_blocking(move || alerts_test(&site, &data, false)).await.expect("ran").expect("set up");
    assert_eq!(lines, vec![("ntfy: not sent: the ntfy server refused the alert".to_owned(), false)]);
}
