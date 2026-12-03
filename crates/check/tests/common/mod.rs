//! A small web server on this machine (`std::net`) for tests only: it answers from a function of the method and path, keeps every
//! request it saw, and notes whether two were ever being answered at once. Nothing here reaches a real server.
#![allow(dead_code)]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

/// One answer.
pub struct Resp {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Resp {
    pub fn html(body: &str) -> Resp {
        Resp { status: 200, headers: vec![("Content-Type".into(), "text/html; charset=utf-8".into())], body: body.as_bytes().to_vec() }
    }
    pub fn xml(body: &str) -> Resp {
        Resp { status: 200, headers: vec![("Content-Type".into(), "application/xml".into())], body: body.as_bytes().to_vec() }
    }
    pub fn text(body: &str) -> Resp {
        Resp { status: 200, headers: vec![("Content-Type".into(), "text/plain".into())], body: body.as_bytes().to_vec() }
    }
    pub fn png() -> Resp {
        Resp { status: 200, headers: vec![("Content-Type".into(), "image/png".into())], body: vec![0x89, b'P', b'N', b'G'] }
    }
    pub fn status(status: u16) -> Resp {
        Resp { status, headers: vec![("Content-Type".into(), "text/plain".into())], body: b"no".to_vec() }
    }
    pub fn redirect(to: &str) -> Resp {
        Resp { status: 302, headers: vec![("Location".into(), to.to_owned())], body: Vec::new() }
    }
}

#[derive(Clone, Debug)]
pub struct Seen {
    pub method: String,
    pub path: String,
    pub user_agent: String,
}

pub struct Server {
    pub base: String,
    seen: Arc<Mutex<Vec<Seen>>>,
    most_at_once: Arc<AtomicUsize>,
}

impl Server {
    /// `handler` is given the server's own base address (`http://127.0.0.1:port`), the method and the path and query.
    pub fn start(handler: impl Fn(&str, &str, &str) -> Resp + Send + Sync + 'static) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let base = format!("http://127.0.0.1:{}", listener.local_addr().expect("addr").port());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let in_flight = Arc::new(AtomicUsize::new(0));
        let most = Arc::new(AtomicUsize::new(0));
        let handler = Arc::new(handler);
        let (seen2, most2) = (seen.clone(), most.clone());
        let own = base.clone();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (handler, seen, in_flight, most, own) = (handler.clone(), seen2.clone(), in_flight.clone(), most2.clone(), own.clone());
                thread::spawn(move || serve(stream, &own, &*handler, &seen, &in_flight, &most));
            }
        });
        Server { base, seen, most_at_once: most }
    }

    pub fn seen(&self) -> Vec<Seen> {
        self.seen.lock().expect("lock").clone()
    }

    pub fn paths(&self) -> Vec<String> {
        self.seen().into_iter().map(|s| s.path).collect()
    }

    pub fn most_at_once(&self) -> usize {
        self.most_at_once.load(Ordering::SeqCst)
    }
}

fn serve(
    mut stream: TcpStream,
    own: &str,
    handler: &(dyn Fn(&str, &str, &str) -> Resp + Send + Sync),
    seen: &Mutex<Vec<Seen>>,
    in_flight: &AtomicUsize,
    most: &AtomicUsize,
) {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let Ok(n) = stream.read(&mut chunk) else { return };
        if n == 0 {
            return;
        }
        buf.extend_from_slice(&chunk[..n]);
        if buf.windows(4).any(|w| w == b"\r\n\r\n") {
            break;
        }
        if buf.len() > 64 * 1024 {
            return;
        }
    }
    let head = String::from_utf8_lossy(&buf).into_owned();
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or("").split(' ');
    let method = first.next().unwrap_or("").to_owned();
    let path = first.next().unwrap_or("").to_owned();
    let user_agent = lines
        .filter_map(|l| l.split_once(':'))
        .find(|(k, _)| k.eq_ignore_ascii_case("user-agent"))
        .map(|(_, v)| v.trim().to_owned())
        .unwrap_or_default();
    seen.lock().expect("lock").push(Seen { method: method.clone(), path: path.clone(), user_agent });
    let now = in_flight.fetch_add(1, Ordering::SeqCst) + 1;
    most.fetch_max(now, Ordering::SeqCst);
    let resp = handler(own, &method, &path);
    thread::sleep(Duration::from_millis(3));
    in_flight.fetch_sub(1, Ordering::SeqCst);
    let mut out = format!("HTTP/1.1 {} X\r\nContent-Length: {}\r\nConnection: close\r\n", resp.status, resp.body.len());
    for (k, v) in &resp.headers {
        out.push_str(&format!("{k}: {v}\r\n"));
    }
    out.push_str("\r\n");
    let _ = stream.write_all(out.as_bytes());
    if method != "HEAD" {
        let _ = stream.write_all(&resp.body);
    }
    let _ = stream.flush();
}
