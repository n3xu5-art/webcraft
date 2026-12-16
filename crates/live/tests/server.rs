//! The live edit server over a real socket, in process (WC-20b, `docs/design.md` §33.3): what it serves, what it refuses, and how a
//! change reaches the editor and its answer comes back.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use webcraft_live::{Answer, LiveEdit, MAX_BODY, PAGE_CSP};

/// Sends `request` as it is and reads the whole answer.
fn send(port: u16, request: &[u8]) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connects");
    stream.set_read_timeout(Some(Duration::from_secs(10))).expect("timeout");
    // A refusal can come before the whole body is read; the rest of the write may then fail, which is the refusal working.
    let _ = stream.write_all(request);
    let mut answer = Vec::new();
    let _ = stream.read_to_end(&mut answer);
    String::from_utf8_lossy(&answer).into_owned()
}

fn status(answer: &str) -> u16 {
    answer.split(' ').nth(1).and_then(|s| s.parse().ok()).unwrap_or(0)
}

fn body(answer: &str) -> &str {
    answer.split_once("\r\n\r\n").map_or("", |(_, b)| b)
}

/// The token, read back from the address the editor would open.
fn token(live: &LiveEdit) -> String {
    let address = live.page_address("x");
    address.split('/').nth(4).expect("a token").to_owned()
}

fn get(live: &LiveEdit, path: &str) -> String {
    let port = live.port();
    send(port, format!("GET /e/{}/{path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n", token(live)).as_bytes())
}

fn post(live: &LiveEdit, host: &str, origin: Option<&str>, kind: &str, json: &str) -> String {
    let port = live.port();
    let origin = origin.map(|o| format!("Origin: {o}\r\n")).unwrap_or_default();
    let head = format!(
        "POST /e/{}/_wce/text HTTP/1.1\r\nHost: {host}\r\n{origin}Content-Type: {kind}\r\nContent-Length: {}\r\n\r\n",
        token(live),
        json.len()
    );
    send(port, [head.as_bytes(), json.as_bytes()].concat().as_slice())
}

fn here(live: &LiveEdit) -> String {
    format!("127.0.0.1:{}", live.port())
}

fn started() -> LiveEdit {
    let live = LiveEdit::start(|| {}).expect("starts");
    live.set(7, [("index.html".to_owned(), "<p>hello</p>".to_owned()), ("edit/edit.js".to_owned(), "1;".to_owned())]);
    live
}

#[test]
fn it_listens_on_loopback_and_its_address_holds_a_long_random_token() {
    let a = started();
    let b = started();
    assert!(a.page_address("index.html").starts_with(&format!("http://127.0.0.1:{}/e/", a.port())));
    let token = token(&a);
    assert_eq!(token.len(), 32, "128 bits, as hex");
    assert!(token.chars().all(|c| c.is_ascii_hexdigit()));
    assert_ne!(token, self::token(&b), "each start makes its own");
}

#[test]
fn it_serves_the_build_and_the_version_with_no_store_and_the_page_policy() {
    let live = started();
    let page = get(&live, "index.html");
    assert_eq!(status(&page), 200, "{page}");
    assert_eq!(body(&page), "<p>hello</p>");
    assert!(page.contains("Content-Type: text/html; charset=utf-8\r\n"));
    assert!(page.contains("Cache-Control: no-store\r\n"));
    assert!(page.contains(&format!("Content-Security-Policy: {PAGE_CSP}\r\n")));
    assert!(page.contains("X-Content-Type-Options: nosniff\r\n"));
    assert!(page.contains("Referrer-Policy: no-referrer\r\n"));
    assert!(!page.to_ascii_lowercase().contains("access-control"), "no CORS headers: {page}");
    assert!(get(&live, "edit/edit.js").contains("Content-Type: text/javascript"));
    assert_eq!(body(&get(&live, "")), "<p>hello</p>", "the folder is its index page");
    assert_eq!(body(&get(&live, "_wce/version")), r#"{"version":7}"#);
    assert_eq!(status(&get(&live, "missing.html")), 404);
    live.set(8, Vec::new());
    assert_eq!(body(&get(&live, "_wce/version")), r#"{"version":8}"#);
    assert_eq!(status(&get(&live, "index.html")), 404, "the old build is gone with its version");
}

#[test]
fn the_policy_is_the_one_webcraft_serve_gives_a_page() {
    let serve = include_str!("../../serve/src/app.rs");
    assert!(serve.contains(&format!("pub const PAGE_CSP: &str = \"{PAGE_CSP}\";")), "the copy drifted from crates/serve's");
}

#[test]
fn a_wrong_token_or_another_address_is_not_found() {
    let live = started();
    let port = live.port();
    let mut wrong = token(&live);
    wrong.replace_range(..1, if wrong.starts_with('0') { "1" } else { "0" });
    for target in [format!("/e/{wrong}/index.html"), "/e//index.html".to_owned(), "/index.html".to_owned(), format!("/{}/index.html", token(&live))] {
        let answer = send(port, format!("GET {target} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n").as_bytes());
        assert_eq!(status(&answer), 404, "{target}: {answer}");
        assert!(!answer.contains("hello"));
    }
}

#[test]
fn a_rebinding_host_is_refused_even_with_the_token() {
    let live = started();
    let port = live.port();
    let token = token(&live);
    for host in [format!("evil.example:{port}"), format!("localhost:{port}"), "127.0.0.1".to_owned(), format!("127.0.0.1:{}", port.wrapping_add(1))] {
        let answer = send(port, format!("GET /e/{token}/index.html HTTP/1.1\r\nHost: {host}\r\n\r\n").as_bytes());
        assert_eq!(status(&answer), 421, "{host}: {answer}");
        assert!(!answer.contains("hello"));
    }
    let none = send(port, format!("GET /e/{token}/index.html HTTP/1.1\r\n\r\n").as_bytes());
    assert_eq!(status(&none), 421, "no Host at all");
}

#[test]
fn a_change_from_a_foreign_origin_or_not_as_json_is_refused_before_the_editor_sees_it() {
    let live = started();
    let here = here(&live);
    let json = r#"{"page":"index","path":"0","version":7,"text":"hi"}"#;
    for origin in [Some("https://evil.example"), Some("null"), Some("http://localhost"), None] {
        let answer = post(&live, &here, origin, "application/json", json);
        assert_eq!(status(&answer), 403, "{origin:?}: {answer}");
    }
    let form = post(&live, &here, Some(&format!("http://{here}")), "text/plain", json);
    assert_eq!(status(&form), 415, "a simple request (no preflight) is refused: {form}");
    assert!(live.take_changes().is_empty(), "nothing reached the editor");
}

#[test]
fn a_body_too_large_is_refused() {
    let live = started();
    let port = live.port();
    let here = here(&live);
    let head = format!(
        "POST /e/{}/_wce/text HTTP/1.1\r\nHost: {here}\r\nOrigin: http://{here}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
        token(&live),
        MAX_BODY + 1
    );
    let answer = send(port, [head.into_bytes(), vec![b' '; MAX_BODY + 1]].concat().as_slice());
    assert_eq!(status(&answer), 413, "{answer}");
    let no_length = format!(
        "POST /e/{}/_wce/text HTTP/1.1\r\nHost: {here}\r\nOrigin: http://{here}\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n",
        token(&live)
    );
    assert_eq!(status(&send(port, no_length.as_bytes())), 411, "Content-Length is required");
    let huge_head = format!("GET /e/{}/index.html HTTP/1.1\r\nHost: {here}\r\nX-Pad: {}\r\n\r\n", token(&live), "a".repeat(9000));
    assert_eq!(status(&send(port, huge_head.as_bytes())), 431);
    assert!(live.take_changes().is_empty());
}

#[test]
fn a_change_that_is_not_one_webcraft_wrote_is_refused() {
    let live = started();
    let here = here(&live);
    let origin = format!("http://{here}");
    for json in [
        "not json",
        r#"{"path":"0","version":7,"text":"hi"}"#,
        r#"{"page":"index","path":"0/x","version":7,"text":"hi"}"#,
        r#"{"page":"index","path":"","version":7,"text":"hi"}"#,
        r#"{"page":"index","path":"0","version":-1,"text":"hi"}"#,
        r#"{"page":"index","path":"0","version":7}"#,
        "{\"page\":\"index\",\"path\":\"0\",\"version\":7,\"text\":\"a\\u0000b\"}",
        "{\"page\":\"index\",\"path\":\"0\",\"version\":7,\"text\":\"a\\tb\"}",
    ] {
        let answer = post(&live, &here, Some(&origin), "application/json", json);
        assert_eq!(status(&answer), 400, "{json}: {answer}");
        assert!(body(&answer).starts_with(r#"{"error":"#));
    }
    assert!(live.take_changes().is_empty());
}

/// A change as the editor saw it: page, path, version and words.
type Seen = (String, Vec<usize>, u64, String);

/// Posts `json` from another thread, as the browser would, while this thread plays the editor and answers each change with `answer`.
/// Returns the server's answer and the changes the editor saw.
fn round_trip(live: &LiveEdit, json: &'static str, answer: Answer) -> (String, Vec<Seen>) {
    let (port, token, here) = (live.port(), token(live), here(live));
    let browser = std::thread::spawn(move || {
        let head = format!(
            "POST /e/{token}/_wce/text HTTP/1.1\r\nHost: {here}\r\nOrigin: http://{here}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\n\r\n",
            json.len()
        );
        send(port, [head.as_bytes(), json.as_bytes()].concat().as_slice())
    });
    let mut seen = Vec::new();
    let until = Instant::now() + Duration::from_secs(10);
    while !browser.is_finished() && Instant::now() < until {
        for change in live.take_changes() {
            seen.push((change.page.clone(), change.path.clone(), change.version, change.text.clone()));
            change.answer.send(answer.clone()).expect("the server waits");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    (browser.join().expect("browser"), seen)
}

#[test]
fn a_change_reaches_the_editor_and_its_answer_comes_back() {
    let woken = Arc::new(AtomicUsize::new(0));
    let woke = Arc::clone(&woken);
    let live = LiveEdit::start(move || {
        woke.fetch_add(1, Ordering::SeqCst);
    })
    .expect("starts");
    let (answer, seen) = round_trip(&live, r#"{"page":"about","path":"1/0/2","version":7,"text":"New words\nand a line"}"#, Answer::Done(8));
    assert_eq!(status(&answer), 200, "{answer}");
    assert_eq!(body(&answer), r#"{"version":8}"#);
    assert_eq!(seen, [("about".to_owned(), vec![1, 0, 2], 7, "New words\nand a line".to_owned())]);
    assert_eq!(woken.load(Ordering::SeqCst), 1, "the editor was woken to look");
}

#[test]
fn a_stale_version_is_409_and_a_refusal_says_why() {
    let live = started();
    let json = r#"{"page":"index","path":"0","version":3,"text":"hi"}"#;
    let (stale, _) = round_trip(&live, json, Answer::Stale);
    assert_eq!(status(&stale), 409, "{stale}");
    assert!(body(&stale).contains("This page changed in WebCraft. Reload to edit it."));
    let (refused, _) = round_trip(&live, json, Answer::Refused("Not this one.".to_owned()));
    assert_eq!(status(&refused), 422, "{refused}");
    assert_eq!(body(&refused), r#"{"error":"Not this one."}"#);
}

#[test]
fn it_stops_when_dropped() {
    let live = started();
    let port = live.port();
    drop(live);
    assert!(TcpStream::connect(("127.0.0.1", port)).is_err(), "nothing listens once it is dropped");
}
