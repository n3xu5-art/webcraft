//! A stand-in n3xu5 for tests (`std::net`, written by the tests): discovery, the token endpoint and the routes of MEMBER-SITES §5.1 as
//! n3xu5-rs builds them (`crates/web/src/apps/sites.rs`). Used by the publish crate's tests and the editor's. Nothing here reaches
//! another computer.
#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use crate::standin::{Req, Resp, Server, serve};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use webcraft_model::HostRef;

pub const TOKEN: &str = "n3x-access-token-0123456789-SECRET";
pub const SITE: u64 = 7;

#[derive(Default)]
pub struct World {
    /// Hashes the site already holds.
    pub blobs: BTreeSet<String>,
    /// The bodies of every draft made.
    pub drafts: Vec<Value>,
    pub puts: Vec<String>,
    pub finished: Vec<u64>,
    /// Requests for a version to go live: (request, version).
    pub golive: Vec<(u64, u64)>,
    /// What the state of each request says.
    pub states: BTreeMap<u64, String>,
    /// The live version, which a token can never change.
    pub live: Option<u64>,
    pub role: &'static str,
    pub max_file_bytes: u64,
    /// What the codes seen at the token endpoint were, and the form fields.
    pub forms: Vec<BTreeMap<String, String>>,
    /// The site number the token says it carries.
    pub scope: String,
    /// The address `golive` names for the approval page.
    pub approve: Option<String>,
    pub notes: Vec<Value>,
    pub versions: Vec<Value>,
}

pub type Shared = Arc<Mutex<World>>;

pub fn world() -> Shared {
    Arc::new(Mutex::new(World { role: "owner", max_file_bytes: 25_000_000, scope: format!("openid site:{SITE}"), ..World::default() }))
}

pub fn json_resp(status: u16, body: &Value) -> Resp {
    Resp { status, headers: vec![("Content-Type".into(), "application/json".into())], body: body.to_string().into_bytes() }
}

pub fn sha(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

pub fn b64url(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, b)| n | (u32::from(*b) << (16 - 8 * i)));
        for i in 0..=chunk.len() {
            out.push(char::from(TABLE[((n >> (18 - 6 * i)) & 63) as usize]));
        }
    }
    out
}

pub fn form_of(body: &str) -> BTreeMap<String, String> {
    url::form_urlencoded::parse(body.as_bytes()).map(|(k, v)| (k.into_owned(), v.into_owned())).collect()
}

pub fn handler(world: Shared, base: Arc<Mutex<String>>) -> impl Fn(&Req) -> Resp + Send + Sync + 'static {
    move |req: &Req| {
        let base = base.lock().expect("base").clone();
        let mut w = world.lock().expect("lock");
        let path = req.path();
        if path == "/.well-known/openid-configuration" {
            return json_resp(
                200,
                &json!({"issuer": base, "authorization_endpoint": format!("{base}/oidc/authorize"), "token_endpoint": format!("{base}/oidc/token")}),
            );
        }
        if path == "/oidc/token" {
            let form = form_of(&req.body_text());
            w.forms.push(form.clone());
            if form.get("code").map(String::as_str) == Some("bad-code") {
                return json_resp(400, &json!({"error": "invalid_grant", "error_description": "the code bad-code was used"}));
            }
            return json_resp(200, &json!({"access_token": TOKEN, "token_type": "Bearer", "expires_in": 3600, "scope": w.scope}));
        }
        if req.header("authorization") != Some(format!("Bearer {TOKEN}").as_str()) {
            return json_resp(401, &json!({"error": "invalid token"}));
        }
        let Some(rest) = path.strip_prefix(&format!("/api/sites/{SITE}")) else { return json_resp(401, &json!({"error": "invalid token"})) };
        let parts: Vec<&str> = rest.trim_matches('/').split('/').filter(|p| !p.is_empty()).collect();
        match (req.method.as_str(), parts.as_slice()) {
            ("GET", []) => json_resp(
                200,
                &json!({"id": SITE, "name": "Chair Co", "host": "doug", "address": "https://chair.doug.n3xu5.art/", "role": w.role,
                    "limits": {"max_file_bytes": w.max_file_bytes, "max_files": 10000, "open_drafts": 5, "draft_link_days": 90},
                    "quota": {"used": 1_000_000, "total": 501_000_000u64, "left": 500_000_000u64}, "can": ["draft"]}),
            ),
            ("POST", ["drafts"]) => {
                let body = req.json();
                let mut missing = Vec::new();
                for f in body["files"].as_array().into_iter().flatten().chain(body["review"].as_array().into_iter().flatten()) {
                    let h = f["sha256"].as_str().expect("hash").to_owned();
                    if !w.blobs.contains(&h) && !missing.contains(&h) {
                        missing.push(h);
                    }
                }
                w.drafts.push(body);
                json_resp(200, &json!({"version": 40 + w.drafts.len(), "missing": missing}))
            }
            ("PUT", ["blobs", hash]) => {
                assert_eq!(sha(&req.body), *hash, "the bytes are the blob the hash names");
                w.blobs.insert((*hash).to_owned());
                w.puts.push((*hash).to_owned());
                json_resp(200, &json!({"ok": true}))
            }
            ("POST", ["drafts", v, "finish"]) => {
                w.finished.push(v.parse().expect("v"));
                json_resp(200, &json!({"url": "https://abcdefghijklmnopqrstuvwxyz.drafts.n3xu5.art/", "expires": 9_999_999_999u64}))
            }
            ("POST", ["golive"]) => {
                let version = req.json()["version"].as_u64().expect("version");
                let request = 100 + w.golive.len() as u64;
                w.golive.push((request, version));
                w.states.insert(request, "pending".to_owned());
                let approve = w.approve.clone().unwrap_or_else(|| format!("https://n3xu5.art/sites/{SITE}/approve/{request}"));
                json_resp(200, &json!({"request": request, "approve": approve}))
            }
            ("GET", ["golive", r]) => {
                let r: u64 = r.parse().expect("r");
                match w.states.get(&r) {
                    Some(state) => json_resp(200, &json!({"request": r, "version": 41, "state": state, "asked_at": 1, "decided_at": null})),
                    None => json_resp(404, &json!({"error": "not found"})),
                }
            }
            ("GET", ["versions"]) => {
                let before = req.param("before").and_then(|b| b.parse::<u64>().ok()).unwrap_or(u64::MAX);
                let all: Vec<&Value> = w.versions.iter().filter(|v| v["version"].as_u64().is_some_and(|id| id < before)).collect();
                let page: Vec<Value> = all.iter().take(2).map(|v| (*v).clone()).collect();
                json_resp(200, &json!({"versions": page, "more": all.len() > 2}))
            }
            ("GET", ["notes"]) => {
                let since = req.param("since").and_then(|b| b.parse::<u64>().ok()).unwrap_or(0);
                let all: Vec<&Value> = w.notes.iter().filter(|n| n["id"].as_u64().is_some_and(|id| id > since)).collect();
                let page: Vec<Value> = all.iter().take(2).map(|v| (*v).clone()).collect();
                json_resp(200, &json!({"notes": page, "more": all.len() > 2}))
            }
            ("GET", ["uploads", key]) if *key == "k1" => Resp { status: 200, headers: vec![], body: b"PICTURE".to_vec() },
            ("GET", ["uploads", _]) => json_resp(404, &json!({"error": "not found"})),
            _ => json_resp(404, &json!({"error": "not found"})),
        }
    }
}

pub fn pair() -> (Shared, Server) {
    let w = world();
    let base = Arc::new(Mutex::new(String::new()));
    let server = serve(handler(w.clone(), base.clone()));
    *base.lock().expect("base") = server.base.clone();
    (w, server)
}

pub fn host_ref(server: &Server) -> HostRef {
    HostRef::N3xu5 { id: "abc123".into(), issuer: server.base.clone(), api: server.base.clone(), site: SITE, name: "Chair Co".into(), public: None }
}
