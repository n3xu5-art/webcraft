//! The server a rating run reads the fixture from: `std::net` on `127.0.0.1` only, a thread for each
//! connection, no other crate. It sends each file with n3xu5's page headers, and a second server sends the
//! same with `script-src 'none'` (`docs/design.md` §15.3).
//!
//! It binds the loopback address and nothing else, so nothing outside this machine can reach it, and it
//! sends nothing the browser didn't ask for by name.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// n3xu5's page CSP, copied verbatim from n3xu5-rs `crates/site/src/headers.rs` (`PAGE_CSP`, the line
/// `pub const PAGE_CSP`; the file's last commit was `2313123`), on 2026-11-30. It is the policy a member's page is
/// served with; a rating of "same origin" (S3) is a rating of how an entry behaves under exactly this text.
/// If n3xu5's changes, this is copied again, not edited.
pub const PAGE_CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'";

/// [`PAGE_CSP`] with its `script-src 'self'` replaced by `script-src 'none'`: what a Shielded space would
/// accept (S4). Made from the line above, so the two can't drift apart.
pub fn no_script_csp() -> String {
    PAGE_CSP.replacen("script-src 'self'", "script-src 'none'", 1)
}

/// The most bytes of a request read. A browser's request line and headers are far smaller.
const MAX_REQUEST: usize = 16 * 1024;

/// What a request is answered with: the files by path, and the policy.
struct Site {
    files: BTreeMap<String, (String, Vec<u8>)>,
    /// The `Content-Security-Policy` sent, or none.
    csp: Option<String>,
    /// The cookies set with each page.
    cookies: Vec<String>,
}

/// A running server. It stops when dropped.
pub struct Server {
    addr: SocketAddr,
    stop: Arc<AtomicBool>,
    hits: Arc<Mutex<Vec<String>>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

/// The media type of a path, by its ending.
fn media_type(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or_default() {
        "html" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "svg" => "image/svg+xml",
        "json" => "application/json",
        "png" => "image/png",
        "mp3" => "audio/mpeg",
        "mp4" => "video/mp4",
        "txt" => "text/plain; charset=utf-8",
        "vtt" => "text/vtt; charset=utf-8",
        _ => "application/octet-stream",
    }
}

impl Server {
    /// Starts serving `files` (path, contents) on a free port of `127.0.0.1`, each answer carrying `csp`
    /// (`None` sends no policy: the page as a host that sets none would serve it, which is how the
    /// accessibility run reads it, so that what a policy blocks is judged on the security ladder and not
    /// twice). `/` is the file `index.html`.
    pub fn start(files: &[(String, Vec<u8>)], csp: Option<&str>) -> std::io::Result<Server> {
        Server::start_setting(files, csp, &[])
    }

    /// [`Server::start`], with `cookies` set with each page, as `serve` sets them with a page people sign in on.
    pub fn start_setting(files: &[(String, Vec<u8>)], csp: Option<&str>, cookies: &[String]) -> std::io::Result<Server> {
        let listener = TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0))?;
        let addr = listener.local_addr()?;
        let site = Arc::new(Site {
            files: files.iter().map(|(p, b)| (p.clone(), (media_type(p).to_owned(), b.clone()))).collect(),
            csp: csp.map(str::to_owned),
            cookies: cookies.to_vec(),
        });
        let stop = Arc::new(AtomicBool::new(false));
        let hits = Arc::new(Mutex::new(Vec::new()));
        let thread = {
            let (stop, hits) = (Arc::clone(&stop), Arc::clone(&hits));
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    if stop.load(Ordering::SeqCst) {
                        break;
                    }
                    if let Ok(stream) = stream {
                        let (site, hits) = (Arc::clone(&site), Arc::clone(&hits));
                        std::thread::spawn(move || answer(stream, &site, &hits));
                    }
                }
            })
        };
        Ok(Server { addr, stop, hits, thread: Some(thread) })
    }

    /// The address it listens on.
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// The page's address (`http://127.0.0.1:PORT/index.html`).
    pub fn url(&self, path: &str) -> String {
        format!("http://{}/{path}", self.addr)
    }

    /// The paths asked for so far, in order, 404s included.
    pub fn hits(&self) -> Vec<String> {
        self.hits.lock().map(|h| h.clone()).unwrap_or_default()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // One connection wakes the accept loop so it sees the flag.
        let _ = TcpStream::connect_timeout(&self.addr, Duration::from_secs(1));
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Reads one request and answers it. Only `GET` and `HEAD` are answered; anything else is a 405.
fn answer(mut stream: TcpStream, site: &Site, hits: &Mutex<Vec<String>>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut buf = Vec::new();
    let mut chunk = [0u8; 2048];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") && buf.len() < MAX_REQUEST {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n.min(chunk.len())]),
        }
    }
    let head = String::from_utf8_lossy(&buf);
    let mut line = head.lines().next().unwrap_or_default().split(' ');
    let (method, target) = (line.next().unwrap_or_default(), line.next().unwrap_or_default());
    if method.is_empty() {
        // A speculative connection that sent nothing.
        return;
    }
    let path = target.split(['?', '#']).next().unwrap_or_default().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    if let Ok(mut h) = hits.lock() {
        h.push(path.to_owned());
    }
    let (status, kind, body): (&str, &str, &[u8]) = match (method, site.files.get(path)) {
        ("GET" | "HEAD", Some((kind, body))) => ("200 OK", kind, body),
        ("GET" | "HEAD", None) => ("404 Not Found", "text/plain; charset=utf-8", b"not found\n"),
        _ => ("405 Method Not Allowed", "text/plain; charset=utf-8", b"method not allowed\n"),
    };
    // n3xu5's page headers (`page_headers`): the type, no referrer, the CSP; and the always-on ones that
    // apply to plain HTTP (the HSTS header is for HTTPS and is left out here).
    let policy = site.csp.as_deref().map(|c| format!("Content-Security-Policy: {c}\r\n")).unwrap_or_default();
    let cookies: String = site.cookies.iter().filter(|_| kind.starts_with("text/html")).map(|c| format!("Set-Cookie: {c}\r\n")).collect();
    let mut out = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n{policy}{cookies}Referrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nPermissions-Policy: camera=(), microphone=(), geolocation=(), payment=()\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len(),
    )
    .into_bytes();
    if method != "HEAD" {
        out.extend_from_slice(body);
    }
    let _ = stream.write_all(&out);
    let _ = stream.flush();
}
