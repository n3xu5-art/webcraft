//! `webcraft-cli serve --onion` end to end (WC-25b): real listeners on loopback, and each test writes Tor's PROXY protocol line itself.
//! Run against the contact example with the onion profile.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use webcraft_model::file::from_json;
use webcraft_model::{ONION_CSP, Profile, Site};
use webcraft_serve::{Options, RateLimit, Running, ServeError, start, torrc};

const CONTACT: &str = include_str!("../../../docs/examples/wc13b1/contact.webcraft");
const TORRC_GOLDEN: &str = include_str!("data/onion-torrc.txt");
const GOOD_FORM: &str = "name=Ada&email=a%40b.org&message=Hi";

/// A line as Tor writes it, for circuit `id`.
fn line(id: u32) -> Vec<u8> {
    format!("PROXY TCP6 fc00:dead:beef:4dad::{:x}:{:x} ::1 65535 80\r\n", id >> 16, id & 0xffff).into_bytes()
}

fn onion_site() -> Site {
    let mut site: Site = from_json(CONTACT).expect("the example opens");
    site.profile = Profile::Onion;
    site
}

fn folder(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("onion-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

struct Fixture {
    running: Running,
    addr: SocketAddr,
    log: Arc<Mutex<Vec<String>>>,
}

fn options(name: &str, log: &Arc<Mutex<Vec<String>>>) -> Options {
    let sink = log.clone();
    let mut options = Options::new("127.0.0.1:0".parse().expect("an address"), folder(name));
    options.onion = true;
    options.log = Arc::new(move |l| {
        if let Ok(mut lines) = sink.lock() {
            lines.push(l.to_owned());
        }
    });
    options
}

async fn launch_with(name: &str, change: impl FnOnce(&mut Options)) -> Fixture {
    let log = Arc::new(Mutex::new(Vec::new()));
    let mut o = options(name, &log);
    change(&mut o);
    let running = start(onion_site(), o).await.expect("starts");
    let addr = running.addr();
    Fixture { running, addr, log }
}

async fn launch(name: &str) -> Fixture {
    launch_with(name, |_| {}).await
}

/// Sends `raw` and reads until the server closes; whatever arrived before a reset counts.
async fn exchange(addr: SocketAddr, raw: &[u8]) -> Vec<u8> {
    let mut stream = TcpStream::connect(addr).await.expect("connects");
    let _ = stream.write_all(raw).await;
    let mut got = Vec::new();
    let mut buf = [0u8; 8192];
    let reading = async {
        loop {
            match stream.read(&mut buf).await {
                Ok(0) | Err(_) => break,
                Ok(n) => got.extend_from_slice(&buf[..n]),
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(10), reading).await.expect("the server answers or closes in time");
    got
}

struct Reply {
    status: u16,
    headers: Vec<(String, String)>,
}

impl Reply {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

fn parse(got: &[u8]) -> Reply {
    let head = String::from_utf8_lossy(got).into_owned();
    let mut lines = head.split("\r\n");
    let status = lines.next().and_then(|l| l.split(' ').nth(1)).and_then(|s| s.parse().ok()).expect("a status line");
    let headers =
        lines.take_while(|l| !l.is_empty()).filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned())).collect();
    Reply { status, headers }
}

fn request(method: &str, path: &str, body: &str) -> Vec<u8> {
    format!("{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\n\r\n{body}", body.len())
        .into_bytes()
}

async fn via(addr: SocketAddr, circuit: u32, method: &str, path: &str, body: &str) -> Reply {
    let mut raw = line(circuit);
    raw.extend(request(method, path, body));
    parse(&exchange(addr, &raw).await)
}

#[tokio::test]
async fn a_good_line_passes_and_the_page_carries_the_onion_headers() {
    let s = launch("good").await;
    let reply = via(s.addr, 0x2a, "GET", "/", "").await;
    assert_eq!(reply.status, 200);
    assert_eq!(reply.header("content-security-policy"), Some(ONION_CSP));
    assert_eq!(reply.header("referrer-policy"), Some("no-referrer"));
    assert_eq!(reply.header("x-frame-options"), Some("DENY"));
    assert_eq!(reply.header("cross-origin-opener-policy"), Some("same-origin"));
    assert_eq!(reply.header("x-content-type-options"), Some("nosniff"));
    assert!(reply.header("server").is_none(), "no Server header");
    // Nothing else is new: every header is one of these (`connection` echoes the test request's own).
    let known = [
        "content-type",
        "content-length",
        "cache-control",
        "date",
        "content-security-policy",
        "x-content-type-options",
        "referrer-policy",
        "x-frame-options",
        "cross-origin-opener-policy",
        "connection",
    ];
    for (name, _) in &reply.headers {
        assert!(known.contains(&name.to_ascii_lowercase().as_str()), "an unexpected header: {name}");
    }
    // An answer that is an error carries them too.
    let missing = via(s.addr, 0x2a, "GET", "/nothing-here", "").await;
    assert_eq!(missing.status, 404);
    assert_eq!(missing.header("x-frame-options"), Some("DENY"));
    assert_eq!(missing.header("cross-origin-opener-policy"), Some("same-origin"));
    s.running.stop().await;
}

#[tokio::test]
async fn a_connection_without_a_good_line_is_closed_with_nothing_sent() {
    let s = launch_with("bad", |o| o.onion_header_wait = Duration::from_millis(400)).await;
    let get = request("GET", "/", "");
    let mut v2 = b"\r\n\r\n\0\r\nQUIT\n\x21\x11\x00\x0c".to_vec();
    v2.extend_from_slice(&[0; 12]);
    v2.extend_from_slice(&get);
    let with = |head: &[u8]| {
        let mut raw = head.to_vec();
        raw.extend_from_slice(&get);
        raw
    };
    let mut too_long = b"PROXY TCP6 fc00:dead:beef:4dad::0:2a ::1 65535 80".to_vec();
    too_long.extend(std::iter::repeat_n(b' ', 120));
    too_long.extend_from_slice(b"\r\n");
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("no header", get.clone()),
        ("a version 2 header", v2),
        ("TCP4", with(b"PROXY TCP4 192.0.2.1 192.0.2.2 65535 80\r\n")),
        ("UNKNOWN", with(b"PROXY UNKNOWN\r\n")),
        ("a source outside Tor's block", with(b"PROXY TCP6 2001:db8::2a ::1 65535 80\r\n")),
        ("a line over 107 bytes", with(&too_long)),
        ("no CRLF", with(b"PROXY TCP6 fc00:dead:beef:4dad::0:2a ::1 65535 80\n")),
        ("half a line, then silence", b"PROXY TCP6 fc00:dead:beef:".to_vec()),
    ];
    for (what, raw) in cases {
        let started = std::time::Instant::now();
        let got = exchange(s.addr, &raw).await;
        assert!(got.is_empty(), "{what}: the server sent {} bytes", got.len());
        if what.starts_with("half") {
            assert!(started.elapsed() >= Duration::from_millis(300), "{what}: closed before the wait ran out");
        }
    }
    // A client that opens a connection and sends nothing is let go at the limit, and the server goes on.
    let silent = exchange(s.addr, b"").await;
    assert!(silent.is_empty());
    assert_eq!(via(s.addr, 1, "GET", "/", "").await.status, 200);
    // The refusals are noted once, without anything about them.
    let log = s.log.lock().expect("log").join("\n");
    assert_eq!(log.matches("PROXY line was closed").count(), 1, "{log}");
    s.running.stop().await;
}

#[tokio::test]
async fn a_slow_header_is_closed_at_the_limit() {
    let s = launch_with("slow", |o| o.onion_header_wait = Duration::from_millis(300)).await;
    let mut stream = TcpStream::connect(s.addr).await.expect("connects");
    stream.write_all(b"PROXY TCP6 fc00:dead:beef:4dad::0:2a ::1 65535 80").await.expect("writes");
    tokio::time::sleep(Duration::from_millis(600)).await;
    // The rest comes too late: the connection is already closed.
    let _ = stream.write_all(b"\r\nGET / HTTP/1.1\r\nHost: x\r\n\r\n").await;
    let mut got = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(5), stream.read_to_end(&mut got)).await.expect("closed");
    assert!(got.is_empty());
    s.running.stop().await;
}

#[tokio::test]
async fn each_circuit_has_its_own_bucket() {
    let s = launch_with("buckets", |o| o.rate = RateLimit { burst: 2, per_second: 0.001 }).await;
    for _ in 0..2 {
        assert_eq!(via(s.addr, 100, "POST", "/contact", GOOD_FORM).await.status, 200);
    }
    // The third post of circuit 100 is refused, on a connection of its own as well as on the same one.
    let refused = via(s.addr, 100, "POST", "/contact", GOOD_FORM).await;
    assert_eq!(refused.status, 429);
    assert!(refused.header("retry-after").is_some());
    assert_eq!(refused.header("x-frame-options"), Some("DENY"));
    // Another circuit is not limited by it: its own two posts go through, and reading is never limited.
    for _ in 0..2 {
        assert_eq!(via(s.addr, 200, "POST", "/contact", GOOD_FORM).await.status, 200);
    }
    assert_eq!(via(s.addr, 200, "POST", "/contact", GOOD_FORM).await.status, 429);
    assert_eq!(via(s.addr, 100, "GET", "/", "").await.status, 200);
    // Circuits that differ only in their top bits are not the same circuit.
    assert_eq!(via(s.addr, 0x0001_0064, "POST", "/contact", GOOD_FORM).await.status, 200);
    s.running.stop().await;
}

#[tokio::test]
async fn no_circuit_id_or_address_is_logged() {
    let s = launch_with("log", |o| o.rate = RateLimit { burst: 1, per_second: 0.001 }).await;
    let id = 0xC0FF_EE42u32;
    assert_eq!(via(s.addr, id, "POST", "/contact", GOOD_FORM).await.status, 200);
    assert_eq!(via(s.addr, id, "POST", "/contact", GOOD_FORM).await.status, 429);
    let _ = exchange(s.addr, b"GET / HTTP/1.1\r\n\r\n").await;
    let _ = exchange(s.addr, b"PROXY TCP6 fc00:dead:beef:4dad::c0ff:ee42 ::1 65535 80").await;
    let log = s.log.lock().expect("log").join("\n").to_ascii_lowercase();
    for secret in ["c0ff", "ee42", &id.to_string(), "dead:beef", "fc00", "4dad"] {
        assert!(!log.contains(secret), "the log holds {secret}: {log}");
    }
    s.running.stop().await;
}

#[tokio::test]
async fn the_flag_rules_each_refuse_with_a_sentence() {
    async fn refused(site: Site, name: &str, change: impl FnOnce(&mut Options)) -> String {
        let log = Arc::new(Mutex::new(Vec::new()));
        let mut o = options(name, &log);
        change(&mut o);
        match start(site, o).await {
            Err(e) => e.to_string(),
            Ok(running) => {
                running.stop().await;
                panic!("{name}: it started");
            }
        }
    }
    let plain: Site = from_json(CONTACT).expect("opens");
    let said = refused(plain, "plain", |_| {}).await;
    assert!(said.contains("--onion needs a site with the onion profile"), "{said}");

    let said = refused(onion_site(), "without", |o| o.onion = false).await;
    assert!(said.contains("onion profile") && said.contains("only with --onion"), "{said}");

    let said = refused(onion_site(), "listen", |o| o.listen = "0.0.0.0:0".parse().expect("an address")).await;
    assert!(said.contains("--onion listens on this machine only"), "{said}");

    let said = refused(onion_site(), "status", |o| {
        o.status = Some("0.0.0.0:0".parse().expect("an address"));
        o.status_public = false;
    })
    .await;
    assert!(said.contains("--onion keeps the status on this machine only"), "{said}");

    let said = refused(onion_site(), "public", |o| {
        o.status = Some("127.0.0.1:0".parse().expect("an address"));
        o.status_public = true;
    })
    .await;
    assert!(said.contains("--status-public can't be used with --onion"), "{said}");

    let said = refused(onion_site(), "url", |o| o.public_url = Some("https://example.org".to_owned())).await;
    assert!(said.contains("--public-url can't be used with --onion"), "{said}");

    // Loopback status is fine: it starts, and answers.
    let ok = launch_with("status", |o| o.status = Some("127.0.0.1:0".parse().expect("an address"))).await;
    assert!(ok.running.status_addr().is_some());
    ok.running.stop().await;
}

#[test]
fn print_torrc_is_golden() {
    let got = torrc(std::path::Path::new("/var/lib/tor/webcraft-site"), "127.0.0.1:8080".parse().expect("an address")).expect("prints");
    assert_eq!(got, TORRC_GOLDEN, "the lines changed; if that is meant, update tests/data/onion-torrc.txt");
    for needed in [
        "HiddenServiceDir ",
        "HiddenServicePort 80 127.0.0.1:8080",
        "HiddenServiceExportCircuitID haproxy",
        "HiddenServicePoWDefensesEnabled 1",
        "HiddenServiceMaxStreams 64",
        "0.4.8",
    ] {
        assert!(got.contains(needed), "{needed}");
    }
    // Every directive has a comment above it.
    let lines: Vec<&str> = got.lines().collect();
    for (i, l) in lines.iter().enumerate() {
        if l.starts_with("Hidden") {
            assert!(i > 0 && lines[i - 1].starts_with('#'), "{l} has no comment above it");
        }
    }
}

#[test]
fn print_torrc_quotes_what_tor_would_misread_and_refuses_what_it_cannot_write() {
    let listen: SocketAddr = "127.0.0.1:8080".parse().expect("an address");
    let quoted = torrc(std::path::Path::new("/var/lib/tor/my site #1"), listen).expect("prints");
    assert!(quoted.contains("HiddenServiceDir \"/var/lib/tor/my site #1\"\n"), "{quoted}");
    let escaped = torrc(std::path::Path::new("/var/lib/tor/a\"b\\c"), listen).expect("prints");
    assert!(escaped.contains("HiddenServiceDir \"/var/lib/tor/a\\\"b\\\\c\"\n"), "{escaped}");
    let said = |r: Result<String, ServeError>| r.expect_err("refused").to_string();
    assert!(said(torrc(std::path::Path::new("/var/lib/tor/a\nHiddenServicePort 80 10.0.0.1:1"), listen)).contains("control character"));
    assert!(said(torrc(std::path::Path::new("relative/dir"), listen)).contains("absolute"));
    assert!(said(torrc(std::path::Path::new("/var/lib/tor/x"), "0.0.0.0:8080".parse().expect("an address"))).contains("loopback"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_design_with_an_onion_mirror_is_served_as_both_from_one_data_folder() {
    let mut site: Site = from_json(CONTACT).expect("the example opens");
    site.mirrors = vec![webcraft_model::Mirror { id: "onion".into(), name: None, profile: Profile::Onion, sign_in: None }];
    let log = Arc::new(Mutex::new(Vec::new()));
    let onion = options("two-mirrors", &log);
    let mut clear = onion.clone();
    clear.onion = false;
    // The design itself is its main version: it isn't an onion site, and is refused as one.
    let err = start(site.clone(), onion.clone()).await.err().expect("refused").to_string();
    assert!(err.contains("onion profile"), "{err}");
    let data = onion.data.clone();
    let clear = start(site.clone(), clear).await.expect("the clearnet site starts");
    let onion = start(site.version("onion").expect("the mirror"), onion).await.expect("the mirror starts beside it");
    // The same form, sent many times to both at once: every row is kept, in the one database.
    let post = |addr: SocketAddr, lead: Vec<u8>| async move {
        let mut stream = TcpStream::connect(addr).await.expect("connects");
        let head = format!(
            "POST /contact HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\n\r\n{GOOD_FORM}",
            GOOD_FORM.len()
        );
        stream.write_all(&[lead, head.into_bytes()].concat()).await.expect("sends");
        let mut got = Vec::new();
        tokio::time::timeout(Duration::from_secs(20), stream.read_to_end(&mut got)).await.expect("in time").expect("answers");
        String::from_utf8_lossy(&got).lines().next().unwrap_or_default().to_owned()
    };
    let mut sent = tokio::task::JoinSet::new();
    for i in 0..8u32 {
        sent.spawn(post(clear.addr(), Vec::new()));
        sent.spawn(post(onion.addr(), line(i + 1)));
    }
    while let Some(answer) = sent.join_next().await {
        let answer = answer.expect("ran");
        assert!(answer.contains(" 200") || answer.contains(" 303"), "{answer}");
    }
    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}?mode=ro", data.join("site.db").display())).await.expect("opens");
    let rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM messages").fetch_one(&pool).await.expect("counts");
    assert_eq!(rows, 16);
    pool.close().await;
    clear.stop().await;
    onion.stop().await;
}
