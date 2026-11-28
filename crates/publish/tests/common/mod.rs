//! A stand-in for Cloudflare, for tests only: a server on this machine (`std::net`) that speaks the calls the provider
//! makes, keeps what it was sent, and records every request so a test can read them. Nothing here reaches a real server.
#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;

pub const ACCOUNT: &str = "0123456789abcdef0123456789abcdef";
pub const WORKER: &str = "chair-co";
pub const TOKEN: &str = "cf-api-token-0123456789-SECRET";
pub const UPLOAD_JWT: &str = "upload-jwt-AAAA.BBBB.CCCC";
pub const DONE_JWT: &str = "completion-jwt-DDDD.EEEE.FFFF";

/// One request as the stand-in saw it.
#[derive(Clone, Debug)]
pub struct Recorded {
    pub method: String,
    /// Path and query, as sent.
    pub target: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Recorded {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }

    pub fn path(&self) -> &str {
        self.target.split('?').next().unwrap_or("")
    }

    pub fn body_text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    pub fn json(&self) -> serde_json::Value {
        serde_json::from_slice(&self.body).unwrap_or(serde_json::Value::Null)
    }

    /// Everything of the request except the `Authorization` header, as one text.
    pub fn all_but_authorization(&self) -> String {
        let mut text = format!("{} {}\n", self.method, self.target);
        for (k, v) in &self.headers {
            if !k.eq_ignore_ascii_case("authorization") {
                text.push_str(&format!("{k}: {v}\n"));
            }
        }
        text.push_str(&self.body_text());
        text
    }
}

#[derive(Default)]
pub struct State {
    pub requests: Vec<Recorded>,
    /// Hashes Cloudflare already has.
    pub have: BTreeSet<String>,
    pub bucket_made: bool,
    pub versions: Vec<(String, u64)>,
    /// Deployments, newest first: the version id each serves.
    pub deployments: Vec<String>,
    pub worker_exists: bool,
    /// The files of each version as uploaded, by version id: path -> hash.
    pub manifests: BTreeMap<String, BTreeMap<String, String>>,
    pending_manifest: BTreeMap<String, String>,
    /// A status and body to answer every request with (set by a test for the error cases).
    pub force: Option<(u16, String)>,
    /// What the notes endpoint holds.
    pub notes: Vec<serde_json::Value>,
    pub files: BTreeMap<String, Vec<u8>>,
    pub read_key: Option<String>,
    pub version_counter: u64,
}

pub struct StandIn {
    pub base: String,
    pub state: Arc<Mutex<State>>,
}

impl StandIn {
    pub fn start() -> StandIn {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let base = format!("http://127.0.0.1:{}", listener.local_addr().expect("addr").port());
        let state = Arc::new(Mutex::new(State { worker_exists: true, ..State::default() }));
        let shared = state.clone();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let shared = shared.clone();
                thread::spawn(move || serve(stream, &shared));
            }
        });
        StandIn { base, state }
    }

    pub fn requests(&self) -> Vec<Recorded> {
        self.state.lock().expect("lock").requests.clone()
    }

    pub fn clear(&self) {
        self.state.lock().expect("lock").requests.clear();
    }
}

fn serve(mut stream: TcpStream, state: &Mutex<State>) {
    let Some(request) = read_request(&mut stream) else { return };
    let (status, body) = {
        let mut guard = state.lock().expect("lock");
        guard.requests.push(request.clone());
        route(&mut guard, &request)
    };
    let text = format!("HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
    let _ = stream.write_all(text.as_bytes());
    let _ = stream.write_all(&body);
    let _ = stream.flush();
}

fn read_request(stream: &mut TcpStream) -> Option<Recorded> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    let head_end = loop {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let mut lines = head.split("\r\n");
    let first = lines.next()?;
    let mut parts = first.split(' ');
    let method = parts.next()?.to_owned();
    let target = parts.next()?.to_owned();
    let headers: Vec<(String, String)> = lines.filter_map(|l| l.split_once(':').map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))).collect();
    let length = headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("content-length")).and_then(|(_, v)| v.parse::<usize>().ok()).unwrap_or(0);
    let mut body = buf[head_end..].to_vec();
    while body.len() < length {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    Some(Recorded { method, target, headers, body })
}

fn ok(result: serde_json::Value) -> (u16, Vec<u8>) {
    (200, serde_json::json!({"success": true, "errors": [], "messages": [], "result": result}).to_string().into_bytes())
}

fn bearer(r: &Recorded) -> String {
    r.header("authorization").and_then(|v| v.strip_prefix("Bearer ")).unwrap_or("").to_owned()
}

fn route(s: &mut State, r: &Recorded) -> (u16, Vec<u8>) {
    if let Some((status, body)) = &s.force {
        return (*status, body.clone().into_bytes());
    }
    let account = format!("/client/v4/accounts/{ACCOUNT}");
    let script = format!("{account}/workers/scripts/{WORKER}");
    let path = r.path();
    // The Worker's own address (the stand-in is also the site).
    if path.starts_with("/_webcraft/") {
        if s.read_key.as_deref() != Some(bearer(r).as_str()) {
            return (401, br#"{"ok":false}"#.to_vec());
        }
        if path == "/_webcraft/notes" {
            return (200, serde_json::json!({"notes": s.notes, "truncated": false}).to_string().into_bytes());
        }
        if let Some(key) = path.strip_prefix("/_webcraft/uploads/") {
            return match s.files.get(key) {
                Some(bytes) => (200, bytes.clone()),
                None => (404, br#"{"ok":false}"#.to_vec()),
            };
        }
    }
    if bearer(r) != TOKEN && bearer(r) != UPLOAD_JWT && !path.starts_with("/_webcraft/") {
        return (
            403,
            serde_json::json!({"success": false, "errors": [{"code": 10000, "message": "Authentication error"}], "result": null})
                .to_string()
                .into_bytes(),
        );
    }
    match (r.method.as_str(), path) {
        ("GET", p) if p == format!("{account}/workers/subdomain") => ok(serde_json::json!({"subdomain": "sam"})),
        ("POST", p) if p == format!("{account}/r2/buckets") => {
            if s.bucket_made {
                (409, serde_json::json!({"success": false, "errors": [{"code": 10004, "message": "The bucket you tried to create already exists"}], "result": null}).to_string().into_bytes())
            } else {
                s.bucket_made = true;
                ok(serde_json::json!({"name": "webcraft-chair-co"}))
            }
        }
        ("POST", p) if p == format!("{script}/assets-upload-session") => {
            let manifest = r.json().get("manifest").cloned().unwrap_or_default();
            let mut missing = Vec::new();
            s.pending_manifest.clear();
            if let Some(map) = manifest.as_object() {
                for (path, entry) in map {
                    let hash = entry.get("hash").and_then(|h| h.as_str()).unwrap_or("").to_owned();
                    s.pending_manifest.insert(path.clone(), hash.clone());
                    if !s.have.contains(&hash) && !missing.contains(&hash) {
                        missing.push(hash);
                    }
                }
            }
            if missing.is_empty() {
                ok(serde_json::json!({"jwt": DONE_JWT, "buckets": []}))
            } else {
                ok(serde_json::json!({"jwt": UPLOAD_JWT, "buckets": [missing]}))
            }
        }
        ("POST", p) if p == format!("{account}/workers/assets/upload") => {
            let text = r.body_text();
            for line in text.lines() {
                if let Some(rest) = line.strip_prefix("Content-Disposition: form-data; name=\"")
                    && let Some((name, _)) = rest.split_once('"')
                {
                    s.have.insert(name.to_owned());
                }
            }
            (201, serde_json::json!({"success": true, "errors": [], "messages": [], "result": {"jwt": DONE_JWT}}).to_string().into_bytes())
        }
        ("POST", p) if p == format!("{script}/versions") => {
            if !s.worker_exists {
                return (404, serde_json::json!({"success": false, "errors": [{"code": 10007, "message": "This Worker does not exist on your account."}], "result": null}).to_string().into_bytes());
            }
            s.version_counter += 1;
            let id = format!("{:08x}-aaaa-4bbb-8ccc-{:012x}", 0xabcd_0000u32 + s.version_counter as u32, s.version_counter);
            s.versions.push((id.clone(), s.version_counter));
            let manifest = s.pending_manifest.clone();
            s.manifests.insert(id.clone(), manifest);
            // Remember what the version was told: the read key is in its secret_text binding.
            let text = r.body_text();
            if let Some(i) = text.find("\"READ_KEY\"") {
                let tail = &text[i..];
                if let Some(j) = tail.find("\"text\":\"") {
                    let value = &tail[j + 8..];
                    if let Some(k) = value.find('"') {
                        s.read_key = Some(value[..k].to_owned());
                    }
                }
            }
            ok(serde_json::json!({"id": id, "number": s.version_counter}))
        }
        ("PUT", p) if p == script => {
            s.worker_exists = true;
            s.version_counter += 1;
            let id = format!("{:08x}-aaaa-4bbb-8ccc-{:012x}", 0xabcd_0000u32 + s.version_counter as u32, s.version_counter);
            s.versions.push((id.clone(), s.version_counter));
            s.deployments.insert(0, id.clone());
            ok(serde_json::json!({"id": id}))
        }
        ("POST", p) if p == format!("{script}/subdomain") => ok(serde_json::json!({"enabled": true, "previews_enabled": true})),
        ("GET", p) if p == format!("{script}/versions") => {
            if !s.worker_exists {
                return (404, serde_json::json!({"success": false, "errors": [{"code": 10007, "message": "This Worker does not exist on your account."}], "result": null}).to_string().into_bytes());
            }
            let items: Vec<_> = s
                .versions
                .iter()
                .map(|(id, n)| serde_json::json!({"id": id, "number": n, "metadata": {"created_on": format!("2026-11-28T10:0{}:00Z", n % 10)}}))
                .collect();
            ok(serde_json::json!({"items": items}))
        }
        ("GET", p) if p == format!("{script}/deployments") => {
            let list: Vec<_> =
                s.deployments.iter().map(|id| serde_json::json!({"id": "d", "versions": [{"version_id": id, "percentage": 100}]})).collect();
            ok(serde_json::json!({"deployments": list}))
        }
        ("POST", p) if p == format!("{script}/deployments") => {
            let id = r.json()["versions"][0]["version_id"].as_str().unwrap_or("").to_owned();
            s.deployments.insert(0, id);
            ok(serde_json::json!({"id": "d"}))
        }
        _ => (
            404,
            serde_json::json!({"success": false, "errors": [{"code": 7000, "message": "No route for that URI"}], "result": null})
                .to_string()
                .into_bytes(),
        ),
    }
}
