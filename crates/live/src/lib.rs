//! Editing an element's words in the person's own browser (WC-20b, `docs/design.md` §33): a small server on `127.0.0.1` that serves the
//! edit build (`webcraft_export::edit_build`) and hands each change back to the editor, which judges it and applies it as an ordinary
//! `SetText`. This crate knows nothing of sites or commands: it serves the files it is given and passes on page, path, version and words.
//!
//! Locked to this computer and this session: it listens on loopback only; every address is under a random 128-bit token, made when it
//! starts and never written anywhere; the `Host` header must be this address (no DNS rebinding); a change must be a JSON POST whose
//! `Origin` is this address, with no CORS headers; a body over 64 KiB is refused; and every answer says `no-store` and carries a policy
//! that runs only the build's own files. Nothing the browser sends is read as HTML: a change is a page, a path, a version and words.
//!
//! The editor has no async runtime and this needs a few files and two routes, so it is `std::net` on a thread of its own, one request
//! per connection.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

/// The largest body a change may have.
pub const MAX_BODY: usize = 64 * 1024;
/// The longest path a change may name, in steps, by default. The editor finds the element itself; this only bounds what is read.
/// `agents.path_steps` in `[limits]` is the person's own.
pub const MAX_PATH: usize = 256;
/// The largest request head read.
const MAX_HEAD: usize = 8 * 1024;
/// How long a read or a write on a connection may wait.
const IO_WAIT: Duration = Duration::from_secs(5);
/// How long a change waits for the editor to take it.
const EDITOR_WAIT: Duration = Duration::from_secs(5);
/// How often the listening thread looks whether it should stop.
const STOP_CHECK: Duration = Duration::from_millis(25);
/// The policy every answer carries: `webcraft-serve`'s page policy (`PAGE_CSP`, crates/serve/src/app.rs), so the edit build runs only its
/// own files, as a published page does. Copied, not shared: this crate stays free of the server's dependencies. A test checks the copy.
pub const PAGE_CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'";

/// A change of an element's words, from the browser, for the editor to judge.
#[derive(Debug)]
pub struct Change {
    /// The page's slug.
    pub page: String,
    /// The element's path in the page, as the edit build wrote it (the whole design's).
    pub path: Vec<usize>,
    /// The version the browser's page was built from.
    pub version: u64,
    /// The new words.
    pub text: String,
    /// Where the editor's answer goes.
    pub answer: SyncSender<Answer>,
}

/// The editor's answer to a [`Change`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// Applied; the document is now at this version.
    Done(u64),
    /// The page changed in WebCraft since the browser's copy was built, or the element isn't there any more.
    Stale,
    /// Refused, with the reason in words.
    Refused(String),
}

/// What the server serves: the edit build and the version it was built from.
#[derive(Default)]
struct Served {
    version: u64,
    files: HashMap<String, String>,
}

/// The running server. Dropping it stops it.
pub struct LiveEdit {
    port: u16,
    token: String,
    served: Arc<Mutex<Served>>,
    changes: Receiver<Change>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl LiveEdit {
    /// Starts the server on a free port of `127.0.0.1`. `wake` is called when a change arrives, so the editor looks at it soon.
    pub fn start(wake: impl Fn() + Send + 'static) -> std::io::Result<LiveEdit> {
        let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let token = new_token()?;
        let served = Arc::new(Mutex::new(Served::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let (send, changes) = mpsc::sync_channel(8);
        let server = Server { port, token: token.clone(), served: Arc::clone(&served), changes: send, wake: Box::new(wake) };
        let stopping = Arc::clone(&stop);
        let thread = std::thread::Builder::new().name("webcraft-live-edit".to_owned()).spawn(move || {
            while !stopping.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => server.serve(stream),
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(STOP_CHECK),
                    Err(_) => std::thread::sleep(STOP_CHECK),
                }
            }
        })?;
        Ok(LiveEdit { port, token, served, changes, stop, thread: Some(thread) })
    }

    /// The port it listens on.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// The address of a page of the edit build, like `http://127.0.0.1:5123/e/<token>/index.html`. For the person's browser only:
    /// never written to a file or a log.
    pub fn page_address(&self, file: &str) -> String {
        format!("http://127.0.0.1:{}/e/{}/{file}", self.port, self.token)
    }

    /// The version the files are of.
    pub fn version(&self) -> u64 {
        self.served.lock().map_or(0, |s| s.version)
    }

    /// Serves `files` (an edit build: path and contents) as the document at `version`. The browser reloads when it sees the version
    /// move on.
    pub fn set(&self, version: u64, files: impl IntoIterator<Item = (String, String)>) {
        let files = files.into_iter().collect();
        if let Ok(mut served) = self.served.lock() {
            served.version = version;
            served.files = files;
        }
    }

    /// The changes that have come from the browser and wait for the editor's answer.
    pub fn take_changes(&self) -> Vec<Change> {
        self.changes.try_iter().collect()
    }
}

impl Drop for LiveEdit {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// 128 random bits as 32 hex digits.
fn new_token() -> std::io::Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|e| std::io::Error::other(e.to_string()))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Whether `a` and `b` are the same, taking as long whatever their first difference.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

struct Server {
    port: u16,
    token: String,
    served: Arc<Mutex<Served>>,
    changes: SyncSender<Change>,
    wake: Box<dyn Fn() + Send>,
}

/// One request, as far as the server reads it.
struct Request {
    method: String,
    target: String,
    host: Option<String>,
    origin: Option<String>,
    content_type: Option<String>,
    body: Vec<u8>,
}

/// An answer: status, content type, body.
type Reply = (u16, &'static str, Vec<u8>);

impl Server {
    fn serve(&self, stream: TcpStream) {
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(IO_WAIT));
        let _ = stream.set_write_timeout(Some(IO_WAIT));
        let reply = match read_request(&stream) {
            Ok(request) => self.answer(&request),
            Err(status) => error(status, "That request couldn't be read."),
        };
        write_reply(stream, reply);
    }

    fn answer(&self, request: &Request) -> Reply {
        let here = format!("127.0.0.1:{}", self.port);
        // A page of another site reaches this port by a name it controls (DNS rebinding): its Host is that name, not this address.
        if request.host.as_deref() != Some(here.as_str()) {
            return error(421, "This server answers only at its own address.");
        }
        let target = request.target.split(['?', '#']).next().unwrap_or_default();
        let Some(rest) = target.strip_prefix("/e/") else { return error(404, "Not found.") };
        let (token, path) = rest.split_once('/').unwrap_or((rest, ""));
        if !same(token, &self.token) {
            return error(404, "Not found.");
        }
        match (request.method.as_str(), path) {
            ("GET", "_wce/version") => {
                let version = self.served.lock().map_or(0, |s| s.version);
                (200, "application/json", serde_json::json!({ "version": version }).to_string().into_bytes())
            }
            ("POST", "_wce/text") => self.change(request, &here),
            ("GET", file) => {
                let file = if file.is_empty() { "index.html" } else { file };
                let found = self.served.lock().ok().and_then(|s| s.files.get(file).cloned());
                match found {
                    Some(contents) => (200, content_type(file), contents.into_bytes()),
                    None => error(404, "Not found."),
                }
            }
            _ => error(405, "Not allowed."),
        }
    }

    fn change(&self, request: &Request, here: &str) -> Reply {
        if request.origin.as_deref() != Some(format!("http://{here}").as_str()) {
            return error(403, "Changes come only from the pages this server serves.");
        }
        let json =
            request.content_type.as_deref().and_then(|t| t.split(';').next()).is_some_and(|t| t.trim().eq_ignore_ascii_case("application/json"));
        if !json {
            return error(415, "A change is sent as JSON.");
        }
        let (page, path, version, text) = match read_change(&request.body) {
            Ok(change) => change,
            Err(why) => return error(400, why),
        };
        let (answer, wait) = mpsc::sync_channel(1);
        if self.changes.try_send(Change { page, path, version, text, answer }).is_err() {
            return error(503, "WebCraft is busy. Try again.");
        }
        (self.wake)();
        match wait.recv_timeout(EDITOR_WAIT) {
            Ok(Answer::Done(version)) => (200, "application/json", serde_json::json!({ "version": version }).to_string().into_bytes()),
            Ok(Answer::Stale) => error(409, "This page changed in WebCraft. Reload to edit it."),
            Ok(Answer::Refused(why)) => error(422, &why),
            Err(_) => error(503, "WebCraft didn't answer. Try again."),
        }
    }
}

/// A change's fields, each checked: a page slug, a path of indexes, a version, and words with no control character but a line break.
/// The words have no length limit of their own, as typing in the canvas has none; the body's 64 KiB bounds them.
fn read_change(body: &[u8]) -> Result<(String, Vec<usize>, u64, String), &'static str> {
    let value: serde_json::Value = serde_json::from_slice(body).map_err(|_| "A change is a JSON object.")?;
    let page =
        value.get("page").and_then(serde_json::Value::as_str).filter(|p| !p.is_empty() && p.len() <= 200).ok_or("The change names no page.")?;
    let path_text = value.get("path").and_then(serde_json::Value::as_str).ok_or("The change names no element.")?;
    let path: Vec<usize> =
        path_text.split('/').map(str::parse).collect::<Result<_, _>>().map_err(|_| "The element's path isn't one WebCraft wrote.")?;
    if path.is_empty() || path.len() > webcraft_model::limits::most(webcraft_model::limits::current().agents.path_steps) {
        return Err("The element's path isn't one WebCraft wrote.");
    }
    let version = value.get("version").and_then(serde_json::Value::as_u64).ok_or("The change says no version.")?;
    let text = value.get("text").and_then(serde_json::Value::as_str).ok_or("The change has no words.")?;
    if text.chars().any(|c| c.is_control() && c != '\n') {
        return Err("The words have a character that can't be shown.");
    }
    Ok((page.to_owned(), path, version, text.to_owned()))
}

/// Reads one request: its head (at most 8 KiB), then a body of exactly `Content-Length` bytes (at most 64 KiB).
fn read_request(stream: &TcpStream) -> Result<Request, u16> {
    let mut reader = BufReader::new(stream.take((MAX_HEAD + MAX_BODY) as u64));
    let mut head = Vec::new();
    loop {
        let mut line = Vec::new();
        let n = reader.read_until(b'\n', &mut line).map_err(|_| 408u16)?;
        if n == 0 {
            return Err(400);
        }
        head.extend_from_slice(&line);
        if head.len() > MAX_HEAD {
            return Err(431);
        }
        if line == b"\r\n" || line == b"\n" {
            break;
        }
    }
    let head = String::from_utf8(head).map_err(|_| 400u16)?;
    let mut lines = head.lines();
    let mut first = lines.next().ok_or(400u16)?.split(' ');
    let (method, target) = (first.next().ok_or(400u16)?.to_owned(), first.next().ok_or(400u16)?.to_owned());
    let (mut host, mut origin, mut content_type, mut length) = (None, None, None, None);
    for line in lines {
        let Some((name, value)) = line.split_once(':') else { continue };
        let value = value.trim().to_owned();
        match name.trim().to_ascii_lowercase().as_str() {
            "host" => host = Some(value),
            "origin" => origin = Some(value),
            "content-type" => content_type = Some(value),
            "content-length" => length = Some(value.parse::<usize>().map_err(|_| 400u16)?),
            "transfer-encoding" => return Err(411),
            _ => {}
        }
    }
    let mut body = Vec::new();
    if method == "POST" {
        let length = length.ok_or(411u16)?;
        if length > MAX_BODY {
            return Err(413);
        }
        body.resize(length, 0);
        reader.read_exact(&mut body).map_err(|_| 400u16)?;
    }
    Ok(Request { method, target, host, origin, content_type, body })
}

fn error(status: u16, why: &str) -> Reply {
    (status, "application/json", serde_json::json!({ "error": why }).to_string().into_bytes())
}

fn content_type(file: &str) -> &'static str {
    match file.rsplit('.').next().unwrap_or_default() {
        "html" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        _ => "text/plain; charset=utf-8",
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        409 => "Conflict",
        411 => "Length Required",
        413 => "Content Too Large",
        415 => "Unsupported Media Type",
        421 => "Misdirected Request",
        422 => "Unprocessable Content",
        431 => "Request Header Fields Too Large",
        _ => "Service Unavailable",
    }
}

fn write_reply(mut stream: TcpStream, (status, kind, body): Reply) {
    let head = format!(
        "HTTP/1.1 {status} {}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nContent-Security-Policy: {PAGE_CSP}\r\n\
         X-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n",
        reason(status),
        body.len()
    );
    let _ = stream.write_all(head.as_bytes()).and_then(|()| stream.write_all(&body)).and_then(|()| stream.flush());
}
