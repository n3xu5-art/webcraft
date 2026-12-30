//! Sign-in in `webcraft-cli serve` end to end (WC-24b): a real server and a stand-in OpenID provider, both in this process on free
//! ports, and no network. The stand-in has a discovery document, a key set holding an RS256 key and ES256 keys, and a token endpoint
//! that checks the client's credentials, the redirect address and the PKCE verifier, and signs real tokens: RS256 with an RSA key
//! (`rsa`) and ES256 with a P-256 key (`p256`), the two dev-dependencies of this crate.
//!
//! The provider's issuer is `https://idp.test`, since the model refuses an `http://` issuer; `Options::provider_rewrite` sends the
//! server's requests for that name to the stand-in's loopback port. The test plays the browser: it follows each redirect by hand.

mod common;

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::extract::{Request, State};
use axum::http::{StatusCode, header};
use axum::response::Response;
use axum::routing::{get, post};
use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use common::{Reply, request};
use p256::ecdsa::SigningKey as EsKey;
use p256::ecdsa::signature::Signer as _;
use rsa::pkcs1v15::SigningKey as RsSigner;
use rsa::pkcs8::DecodePrivateKey as _;
use rsa::signature::{SignatureEncoding as _, Signer as _};
use rsa::traits::PublicKeyParts as _;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::Row;
use webcraft_model::file::from_json;
use webcraft_model::{Access, Provider, ProviderKind, Site};
use webcraft_serve::{Env, Options, Running, start};

const MEMBERS: &str = include_str!("../../../docs/examples/wc24a/members.webcraft");
const CONTACT: &str = include_str!("../../../docs/examples/wc13b1/contact.webcraft");
/// A throwaway key made for these tests only: it signs for a provider that exists nowhere.
const RSA_PEM: &str = include_str!("data/stand-in-idp-rsa.pem");
const ISSUER: &str = "https://idp.test";
const SECRET: &str = "s3cr3t-value-for-tests";
/// Fixed scalars for the two ES256 keys: nothing here needs them to be secret or random.
const ES1: [u8; 32] = [0x11; 32];
const ES2: [u8; 32] = [0x22; 32];

// ---------------------------------------------------------------------------------------------------------------------------------
// The stand-in provider.

#[derive(Clone, Copy, PartialEq)]
enum Alg {
    Es256,
    Rs256,
    None,
}

/// What the next ID token is like. The default is a good one.
#[derive(Clone)]
struct Scenario {
    alg: Alg,
    kid: Option<&'static str>,
    aud: Option<String>,
    iss: Option<String>,
    exp_in: i64,
    nonce: Option<String>,
    sub: String,
    name: Option<String>,
    /// Sign with the other ES256 key, under the first one's name: a signature that is well formed and wrong.
    wrong_key: bool,
    /// Flip a bit of the signature.
    tamper: bool,
}

impl Default for Scenario {
    fn default() -> Self {
        Self {
            alg: Alg::Es256,
            kid: None,
            aud: None,
            iss: None,
            exp_in: 3600,
            nonce: None,
            sub: "alice-subject".to_owned(),
            name: Some("Alice Example".to_owned()),
            wrong_key: false,
            tamper: false,
        }
    }
}

struct Issued {
    scenario: Scenario,
    client_id: String,
    nonce: String,
    challenge: String,
    redirect_uri: String,
}

struct Idp {
    addr: SocketAddr,
    rsa: rsa::RsaPrivateKey,
    es1: EsKey,
    es2: EsKey,
    published: Mutex<Vec<&'static str>>,
    codes: Mutex<HashMap<String, Issued>>,
    counter: AtomicUsize,
    discovery_hits: AtomicUsize,
    jwks_hits: AtomicUsize,
    token_hits: AtomicUsize,
    clients: HashMap<String, String>,
}

fn b64(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn json_response(value: &Value) -> Response {
    let mut r = Response::new(Body::from(value.to_string()));
    r.headers_mut().insert(header::CONTENT_TYPE, "application/json".parse().expect("a header"));
    r
}

impl Idp {
    async fn start() -> Arc<Idp> {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("binds");
        let addr = listener.local_addr().expect("an address");
        let clients = HashMap::from([("client-alpha".to_owned(), SECRET.to_owned()), ("client-bravo".to_owned(), SECRET.to_owned())]);
        let idp = Arc::new(Idp {
            addr,
            rsa: rsa::RsaPrivateKey::from_pkcs8_pem(RSA_PEM).expect("the test key reads"),
            es1: EsKey::from_slice(&ES1).expect("a key"),
            es2: EsKey::from_slice(&ES2).expect("a key"),
            published: Mutex::new(vec!["rs1", "es1"]),
            codes: Mutex::new(HashMap::new()),
            counter: AtomicUsize::new(0),
            discovery_hits: AtomicUsize::new(0),
            jwks_hits: AtomicUsize::new(0),
            token_hits: AtomicUsize::new(0),
            clients,
        });
        let router = Router::new()
            .route("/.well-known/openid-configuration", get(discovery))
            .route("/jwks", get(jwks))
            .route("/token", post(token))
            .with_state(idp.clone());
        tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        idp
    }

    fn base(&self) -> String {
        format!("http://{}", self.addr)
    }

    fn rewrite(&self) -> Vec<(String, String)> {
        vec![(ISSUER.to_owned(), self.base())]
    }

    fn publish(&self, kid: &'static str) {
        self.published.lock().expect("locks").push(kid);
    }

    fn jwk(&self, kid: &str) -> Value {
        match kid {
            "rs1" => {
                json!({"kty": "RSA", "kid": "rs1", "use": "sig", "alg": "RS256", "n": b64(&self.rsa.n().to_bytes_be()), "e": b64(&self.rsa.e().to_bytes_be())})
            }
            other => {
                let key = if other == "es1" { &self.es1 } else { &self.es2 };
                let point = key.verifying_key().to_sec1_point(false);
                json!({"kty": "EC", "crv": "P-256", "kid": other, "use": "sig", "alg": "ES256",
                    "x": b64(point.x().expect("x").as_slice()), "y": b64(point.y().expect("y").as_slice())})
            }
        }
    }

    /// What the browser would get from the provider after the person agrees: a code for this sign-in, remembered with what the ID token
    /// it buys will be like. `authorize` is the query of the address the server redirected to.
    fn issue(&self, authorize: &HashMap<String, String>, scenario: Scenario) -> String {
        let code = format!("code-{}", self.counter.fetch_add(1, Ordering::Relaxed));
        let want = |k: &str| authorize.get(k).cloned().unwrap_or_default();
        self.codes.lock().expect("locks").insert(
            code.clone(),
            Issued {
                scenario,
                client_id: want("client_id"),
                nonce: want("nonce"),
                challenge: want("code_challenge"),
                redirect_uri: want("redirect_uri"),
            },
        );
        code
    }

    fn id_token(&self, issued: &Issued) -> String {
        let s = &issued.scenario;
        let kid = s.kid.unwrap_or(match s.alg {
            Alg::Rs256 => "rs1",
            _ => "es1",
        });
        let alg = match s.alg {
            Alg::Es256 => "ES256",
            Alg::Rs256 => "RS256",
            Alg::None => "none",
        };
        let claims = json!({
            "iss": s.iss.clone().unwrap_or_else(|| ISSUER.to_owned()),
            "sub": s.sub,
            "aud": s.aud.clone().unwrap_or_else(|| issued.client_id.clone()),
            "exp": now() + s.exp_in,
            "iat": now() - 5,
            "nonce": s.nonce.clone().unwrap_or_else(|| issued.nonce.clone()),
            "name": s.name,
        });
        let header = json!({"alg": alg, "kid": kid, "typ": "JWT"});
        let input = format!("{}.{}", b64(header.to_string().as_bytes()), b64(claims.to_string().as_bytes()));
        let mut signature = match s.alg {
            Alg::Es256 => {
                let key = if s.wrong_key || kid == "es2" { &self.es2 } else { &self.es1 };
                let sig: p256::ecdsa::Signature = key.sign(input.as_bytes());
                sig.to_bytes().to_vec()
            }
            Alg::Rs256 => RsSigner::<Sha256>::new(self.rsa.clone()).sign(input.as_bytes()).to_vec(),
            Alg::None => Vec::new(),
        };
        if s.tamper
            && let Some(last) = signature.last_mut()
        {
            *last ^= 1;
        }
        format!("{input}.{}", b64(&signature))
    }
}

async fn discovery(State(idp): State<Arc<Idp>>) -> Response {
    idp.discovery_hits.fetch_add(1, Ordering::Relaxed);
    let base = idp.base();
    json_response(&json!({
        "issuer": ISSUER,
        "authorization_endpoint": format!("{base}/authorize"),
        "token_endpoint": format!("{base}/token"),
        "jwks_uri": format!("{base}/jwks"),
        "response_types_supported": ["code"],
        "subject_types_supported": ["public"],
        "id_token_signing_alg_values_supported": ["RS256", "ES256"],
        "token_endpoint_auth_methods_supported": ["client_secret_basic"],
        "scopes_supported": ["openid", "profile"],
        "code_challenge_methods_supported": ["S256"],
    }))
}

async fn jwks(State(idp): State<Arc<Idp>>) -> Response {
    idp.jwks_hits.fetch_add(1, Ordering::Relaxed);
    let kids = idp.published.lock().expect("locks").clone();
    json_response(&json!({"keys": kids.iter().map(|k| idp.jwk(k)).collect::<Vec<_>>()}))
}

fn bad_grant() -> Response {
    let mut r = json_response(&json!({"error": "invalid_grant"}));
    *r.status_mut() = StatusCode::BAD_REQUEST;
    r
}

async fn token(State(idp): State<Arc<Idp>>, req: Request) -> Response {
    idp.token_hits.fetch_add(1, Ordering::Relaxed);
    let (parts, body) = req.into_parts();
    let Ok(bytes) = to_bytes(body, 64 * 1024).await else { return bad_grant() };
    let form: HashMap<String, String> = form_urlencoded::parse(&bytes).map(|(k, v)| (k.into_owned(), v.into_owned())).collect();
    // client_secret_basic: the id and the secret, form-encoded, then base64.
    let basic = parts
        .headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Basic "))
        .and_then(|v| STANDARD.decode(v).ok());
    let Some((id, secret)) = basic.and_then(|b| String::from_utf8(b).ok()).and_then(|t| t.split_once(':').map(|(a, b)| (a.to_owned(), b.to_owned())))
    else {
        return bad_grant();
    };
    if idp.clients.get(&id) != Some(&secret) || form.get("grant_type").map(String::as_str) != Some("authorization_code") {
        return bad_grant();
    }
    // A code is good once.
    let Some(issued) = form.get("code").and_then(|c| idp.codes.lock().expect("locks").remove(c)) else { return bad_grant() };
    let verifier_ok = form.get("code_verifier").is_some_and(|v| b64(&Sha256::digest(v.as_bytes())) == issued.challenge);
    if issued.client_id != id || !verifier_ok || form.get("redirect_uri") != Some(&issued.redirect_uri) {
        return bad_grant();
    }
    json_response(&json!({"access_token": "access-token", "token_type": "bearer", "expires_in": 3600, "id_token": idp.id_token(&issued)}))
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The browser's side: raw HTTP to the server under test.

impl Reply {
    fn location(&self) -> String {
        self.header("location").unwrap_or_default().to_owned()
    }
    /// The first `name=value` pair of the `Set-Cookie` that sets a cookie (not one that clears it).
    fn cookie(&self) -> Option<String> {
        self.all("set-cookie").into_iter().find(|c| !c.contains("Max-Age=0")).and_then(|c| c.split(';').next()).map(str::to_owned)
    }
}

/// `POST /api/posts` with a session, as the members example's `write` flow takes it.
async fn add_post(addr: SocketAddr, cookie: &str, extra: &[(&str, &str)]) -> Reply {
    let mut headers: Vec<(&str, &str)> = vec![("Cookie", cookie), ("Content-Type", "application/json")];
    headers.extend_from_slice(extra);
    request(addr, "POST", "/api/posts", &headers, br#"{"title":"Hello"}"#).await
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The server under test.

struct Server {
    running: Running,
    addr: SocketAddr,
    status: SocketAddr,
    data: PathBuf,
    log: Arc<Mutex<Vec<String>>>,
}

fn vars() -> HashMap<String, String> {
    HashMap::from([
        ("WEBCRAFT_AUTH_ALPHA_CLIENT_ID".to_owned(), "client-alpha".to_owned()),
        ("WEBCRAFT_AUTH_ALPHA_SECRET".to_owned(), SECRET.to_owned()),
        ("WEBCRAFT_AUTH_BRAVO_CLIENT_ID".to_owned(), "client-bravo".to_owned()),
        ("WEBCRAFT_AUTH_BRAVO_SECRET".to_owned(), SECRET.to_owned()),
    ])
}

fn env_of(vars: HashMap<String, String>) -> Env {
    Arc::new(move |name| vars.get(name).cloned())
}

/// The members example, with two providers at the stand-in (`alpha` and `bravo`): `/api/me` for the signed in, `/api/posts` for
/// the `editor` role, and a page for the signed in.
fn members() -> Site {
    let mut site = from_json(MEMBERS).expect("the example opens");
    let openid = || ProviderKind::OpenId { issuer: ISSUER.to_owned() };
    site.backend.auth = vec![
        Provider { id: "alpha".to_owned(), kind: openid(), label: "Sign in with Alpha".to_owned() },
        Provider { id: "bravo".to_owned(), kind: openid(), label: "Sign in with Bravo".to_owned() },
    ];
    site
}

fn folder(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("auth-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn options(name: &str, idp: &Idp, log: &Arc<Mutex<Vec<String>>>) -> Options {
    let sink = log.clone();
    let mut options = Options::new("127.0.0.1:0".parse().expect("an address"), folder(name));
    options.limits.set_posts(0, 0);
    options.status = Some("127.0.0.1:0".parse().expect("an address"));
    options.env = env_of(vars());
    options.provider_rewrite = idp.rewrite();
    options.log = Arc::new(move |line| {
        if let Ok(mut lines) = sink.lock() {
            lines.push(line.to_owned());
        }
    });
    options
}

async fn launch_with(site: Site, name: &str, idp: &Idp, tweak: impl FnOnce(&mut Options)) -> Server {
    let log = Arc::new(Mutex::new(Vec::new()));
    let mut options = options(name, idp, &log);
    tweak(&mut options);
    let data = options.data.clone();
    let running = start(site, options).await.expect("starts");
    let (addr, status) = (running.addr(), running.status_addr().expect("a status address"));
    Server { running, addr, status, data, log }
}

async fn launch(name: &str, idp: &Idp) -> Server {
    launch_with(members(), name, idp, |_| {}).await
}

fn log_text(s: &Server) -> String {
    s.log.lock().map(|l| l.join("\n")).unwrap_or_default()
}

async fn open_pool(data: &Path) -> sqlx::SqlitePool {
    sqlx::SqlitePool::connect(&format!("sqlite://{}?mode=rwc", data.join("site.db").display())).await.expect("opens the database")
}

async fn sql(data: &Path, statement: &'static str) {
    let pool = open_pool(data).await;
    sqlx::query(statement).execute(&pool).await.expect("runs");
    pool.close().await;
}

async fn count(data: &Path, statement: &'static str) -> i64 {
    let pool = open_pool(data).await;
    let n = sqlx::query(statement).fetch_one(&pool).await.expect("runs").get::<i64, _>(0);
    pool.close().await;
    n
}

fn query_of(address: &str) -> HashMap<String, String> {
    let query = address.split_once('?').map_or("", |(_, q)| q);
    form_urlencoded::parse(query.as_bytes()).map(|(k, v)| (k.into_owned(), v.into_owned())).collect()
}

fn encode(text: &str) -> String {
    form_urlencoded::byte_serialize(text.as_bytes()).collect()
}

/// A person's id as the design writes it: base64url of SHA-256 over the issuer, a NUL byte and `sub`.
fn person_id(sub: &str) -> String {
    let mut hash = Sha256::new();
    hash.update(ISSUER.as_bytes());
    hash.update([0u8]);
    hash.update(sub.as_bytes());
    b64(&hash.finalize())
}

/// What the server redirected the browser to at the provider.
struct Started {
    /// The `webcraft-signin=…` pair the browser was given, as a `Cookie` header value.
    browser: String,
    address: String,
    query: HashMap<String, String>,
}

impl Started {
    fn state(&self) -> String {
        self.query.get("state").cloned().unwrap_or_default()
    }
}

async fn begin(s: &Server, provider: &str, next: &str) -> Started {
    let reply = request(s.addr, "GET", &format!("/_webcraft/auth/start/{provider}?next={}", encode(next)), &[], b"").await;
    assert_eq!(reply.status, 303, "{}", reply.text());
    let address = reply.location();
    assert!(address.starts_with("http://127.0.0.1:"), "{address}");
    let browser = reply.cookie().expect("the sign-in cookie");
    Started { query: query_of(&address), address, browser }
}

async fn callback(s: &Server, provider: &str, code: &str, state: &str, browser: Option<&str>) -> Reply {
    let headers: Vec<(&str, &str)> = browser.map(|b| ("Cookie", b)).into_iter().collect();
    request(s.addr, "GET", &format!("/_webcraft/auth/callback/{provider}?code={}&state={}", encode(code), encode(state)), &headers, b"").await
}

/// The whole sign-in, from the server's start link to its callback, as a browser would make it.
async fn sign_in(s: &Server, idp: &Idp, provider: &str, next: &str, scenario: Scenario) -> Reply {
    let started = begin(s, provider, next).await;
    let code = idp.issue(&started.query, scenario);
    callback(s, provider, &code, &started.state(), Some(&started.browser)).await
}

fn same_origin(cookie: &str) -> Vec<(&str, &str)> {
    vec![("Cookie", cookie), ("Sec-Fetch-Site", "same-origin")]
}

async fn signed_in(s: &Server, idp: &Idp, provider: &str) -> String {
    let reply = sign_in(s, idp, provider, "/", Scenario::default()).await;
    assert_eq!(reply.status, 303, "{}", reply.text());
    reply.cookie().expect("a session cookie")
}

async fn status_of(s: &Server) -> Value {
    request(s.status, "GET", "/.well-known/webcraft-status", &[], b"").await.json()
}

const EDITOR: &str = "UPDATE _webcraft_people SET roles = '[\"editor\"]'";

// ---------------------------------------------------------------------------------------------------------------------------------
// Tests.

#[tokio::test]
async fn a_person_signs_in_uses_the_site_and_signs_out() {
    let idp = Idp::start().await;
    let s = launch("happy", &idp).await;
    let who = person_id("alice-subject");

    // Signed out, a page for the signed in sends the person to sign in, and back.
    let page = request(s.addr, "GET", "/members.html", &[], b"").await;
    assert_eq!(page.status, 303);
    assert_eq!(page.location(), "/_webcraft/auth/sign-in?next=%2Fmembers.html");
    assert_eq!(request(s.addr, "GET", "/", &[], b"").await.status, 200, "the front page is for anyone");

    // The sign-in page: a plain page, one link per provider, no script.
    let sign = request(s.addr, "GET", &page.location(), &[], b"").await;
    assert_eq!(sign.status, 200);
    let html = sign.text();
    assert!(html.contains("Sign in with Alpha") && html.contains("Sign in with Bravo"), "{html}");
    assert!(html.contains("/_webcraft/auth/start/alpha?next=%2Fmembers.html"), "{html}");
    assert!(!html.contains("<script"), "{html}");
    assert!(html.contains("rel=\"stylesheet\""), "{html}");

    // Start: a redirect to the provider with a state, a nonce and a PKCE challenge, and the way back.
    let started = begin(&s, "alpha", "/members.html").await;
    assert!(started.address.starts_with(&format!("{}/authorize?", idp.base())), "{}", started.address);
    let q = &started.query;
    assert_eq!(q.get("response_type").map(String::as_str), Some("code"));
    assert_eq!(q.get("client_id").map(String::as_str), Some("client-alpha"));
    assert_eq!(q.get("code_challenge_method").map(String::as_str), Some("S256"));
    assert_eq!(q.get("redirect_uri").map(String::as_str), Some(format!("http://{}/_webcraft/auth/callback/alpha", s.addr).as_str()));
    assert!(q.get("scope").is_some_and(|v| v.split(' ').any(|w| w == "openid")));
    for key in ["state", "nonce", "code_challenge"] {
        assert!(q.get(key).is_some_and(|v| v.len() >= 43), "{key}");
    }

    // The callback: the cookie is set and the person is sent on.
    let code = idp.issue(&started.query, Scenario::default());
    let back = callback(&s, "alpha", &code, &started.state(), Some(&started.browser)).await;
    assert_eq!(back.status, 303, "{}", back.text());
    assert_eq!(back.location(), "/members.html");
    let set = back.all("set-cookie");
    assert_eq!(set.len(), 2, "the session, and the sign-in cookie cleared");
    assert!(set[0].starts_with("webcraft-session="), "{}", set[0]);
    for attr in ["Path=/", "HttpOnly", "SameSite=Lax", "Max-Age=2592000"] {
        assert!(set[0].contains(attr), "{}", set[0]);
    }
    assert!(!set[0].contains("Secure"), "plain http on loopback has no Secure cookie: {}", set[0]);
    assert_eq!(back.header("cache-control"), Some("no-store"));
    let cookie = back.cookie().expect("a cookie");
    let session = cookie.split_once('=').expect("a pair").1.to_owned();
    assert_eq!(session.len(), 43, "a 256-bit id as base64url");
    assert_eq!(idp.discovery_hits.load(Ordering::Relaxed), 2, "each provider's document is fetched once, at start");
    assert_eq!(idp.jwks_hits.load(Ordering::Relaxed), 2, "and its keys");

    // The database holds the hash of the session, never the session; and the person, never an email.
    let pool = open_pool(&s.data).await;
    let stored = sqlx::query("SELECT hash, person FROM _webcraft_sessions").fetch_all(&pool).await.expect("rows");
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].get::<String, _>(0), b64(&Sha256::digest(session.as_bytes())));
    assert_eq!(stored[0].get::<String, _>(1), who);
    let person = sqlx::query("SELECT issuer, sub, name, roles FROM _webcraft_people").fetch_one(&pool).await.expect("a person");
    assert_eq!(person.get::<String, _>(0), ISSUER);
    assert_eq!(person.get::<String, _>(1), "alice-subject");
    assert_eq!(person.get::<Option<String>, _>(2).as_deref(), Some("Alice Example"));
    assert_eq!(person.get::<String, _>(3), "[]");
    pool.close().await;
    assert_eq!(count(&s.data, "SELECT COUNT(*) FROM _webcraft_pending").await, 0, "the state was spent");

    // The page opens for them, and is kept by nobody.
    let own = request(s.addr, "GET", "/members.html", &[("Cookie", &cookie)], b"").await;
    assert_eq!(own.status, 200);
    assert_eq!(own.header("cache-control"), Some("no-store"));
    // A flow for the signed in sees them as `person.id`, and only that: not `sub`.
    let me = request(s.addr, "GET", "/api/me", &[("Cookie", &cookie)], b"").await;
    assert_eq!(me.status, 200, "{}", me.text());
    assert_eq!(me.json(), json!({"person": who}));
    // Signed out, the same request is a 401 as JSON.
    let anon = request(s.addr, "GET", "/api/me", &[], b"").await;
    assert_eq!(anon.status, 401);
    assert!(anon.json()["error"].is_string());

    // A flow for a role: 403 as JSON without it, and with it the `Store` gets `person.id`.
    let none = add_post(s.addr, &cookie, &[("Sec-Fetch-Site", "same-origin")]).await;
    assert_eq!(none.status, 403, "{}", none.text());
    assert!(none.json()["error"].is_string());
    sql(&s.data, EDITOR).await;
    let made = add_post(s.addr, &cookie, &[("Sec-Fetch-Site", "same-origin")]).await;
    assert_eq!(made.status, 200, "{}", made.text());
    let pool = open_pool(&s.data).await;
    let post = sqlx::query("SELECT author, title FROM posts").fetch_one(&pool).await.expect("a post");
    pool.close().await;
    assert_eq!(post.get::<String, _>(0), who, "person.id reached the Store");
    assert_eq!(post.get::<String, _>(1), "Hello");

    // The status counts, and names no one.
    let status = status_of(&s).await;
    assert_eq!(status["auth"]["alpha"], json!({"sign_ins": 1, "refused": 0, "sessions": 1}));
    assert_eq!(status["auth"]["bravo"], json!({"sign_ins": 0, "refused": 0, "sessions": 0}));
    assert!(!status.to_string().contains("alice"), "{status}");

    // Signing out ends the session and clears the cookie; the old cookie is nothing.
    let out = request(s.addr, "POST", "/_webcraft/auth/sign-out", &same_origin(&cookie), b"").await;
    assert_eq!(out.status, 303);
    assert_eq!(out.location(), "/");
    assert!(out.all("set-cookie").iter().any(|c| c.starts_with("webcraft-session=;") && c.contains("Max-Age=0")), "{:?}", out.all("set-cookie"));
    assert_eq!(count(&s.data, "SELECT COUNT(*) FROM _webcraft_sessions").await, 0);
    assert_eq!(request(s.addr, "GET", "/members.html", &[("Cookie", &cookie)], b"").await.status, 303);
    assert_eq!(request(s.addr, "GET", "/api/me", &[("Cookie", &cookie)], b"").await.status, 401);

    // Nothing secret or personal is in the log: no client secret, code, state, nonce, session, subject, name or person id.
    let log = log_text(&s);
    let nonce = q.get("nonce").cloned().unwrap_or_default();
    for secret in [SECRET, code.as_str(), started.state().as_str(), nonce.as_str(), session.as_str(), "alice", "Alice", who.as_str()] {
        assert!(!log.contains(secret), "the log holds {secret:?}: {log}");
    }
    s.running.stop().await;
}

#[tokio::test]
async fn an_rs256_token_signs_a_person_in_and_a_tampered_one_does_not() {
    let idp = Idp::start().await;
    let s = launch("rs256", &idp).await;
    let rs = Scenario { alg: Alg::Rs256, sub: "rita".to_owned(), ..Scenario::default() };
    let ok = sign_in(&s, &idp, "bravo", "/", rs.clone()).await;
    assert_eq!(ok.status, 303, "{}", ok.text());
    assert!(ok.cookie().is_some());
    let bad = sign_in(&s, &idp, "bravo", "/", Scenario { tamper: true, ..rs }).await;
    assert_eq!(bad.status, 400);
    assert!(bad.cookie().is_none());
    assert_eq!(count(&s.data, "SELECT COUNT(*) FROM _webcraft_sessions").await, 1);
    s.running.stop().await;
}

#[tokio::test]
async fn a_sign_in_that_fails_a_check_is_refused_in_words_and_signs_no_one_in() {
    let idp = Idp::start().await;
    let s = launch("refused", &idp).await;
    let secret_bits = ["wrong-nonce-value", "https://evil.test", "someone-else"];
    let cases: Vec<(&str, Scenario)> = vec![
        ("a wrong nonce", Scenario { nonce: Some(secret_bits[0].to_owned()), ..Scenario::default() }),
        ("a wrong issuer", Scenario { iss: Some(secret_bits[1].to_owned()), ..Scenario::default() }),
        ("a wrong audience", Scenario { aud: Some(secret_bits[2].to_owned()), ..Scenario::default() }),
        ("an expired token", Scenario { exp_in: -3600, ..Scenario::default() }),
        ("a signature of the wrong key", Scenario { wrong_key: true, ..Scenario::default() }),
        ("a tampered signature", Scenario { tamper: true, ..Scenario::default() }),
        ("no signature at all", Scenario { alg: Alg::None, ..Scenario::default() }),
    ];
    let mut refused = 0;
    for (what, scenario) in cases {
        let started = begin(&s, "alpha", "/").await;
        let code = idp.issue(&started.query, scenario);
        let reply = callback(&s, "alpha", &code, &started.state(), Some(&started.browser)).await;
        assert_eq!(reply.status, 400, "{what}: {}", reply.text());
        assert!(reply.all("set-cookie").is_empty(), "{what}: no cookie");
        let text = reply.text();
        assert!(text.contains("<main>"), "{what}: a plain page");
        for echoed in [code.as_str(), started.state().as_str(), secret_bits[0], secret_bits[1], secret_bits[2], "alice"] {
            assert!(!text.contains(echoed), "{what}: the page repeats {echoed}");
        }
        refused += 1;
    }

    // A state nobody started; the provider is never asked.
    let hits = idp.token_hits.load(Ordering::Relaxed);
    assert_eq!(callback(&s, "alpha", "some-code", &b64(&[7u8; 32]), Some(&format!("webcraft-signin={}", b64(&[3u8; 32])))).await.status, 400);
    refused += 1;
    // A state that isn't the right shape.
    assert_eq!(callback(&s, "alpha", "some-code", "short", None).await.status, 400);
    refused += 1;
    assert_eq!(idp.token_hits.load(Ordering::Relaxed), hits, "an unknown state never reaches the token endpoint");

    // A state is good once: the same link again is refused, and so is the state of another provider's sign-in.
    let started = begin(&s, "alpha", "/").await;
    let code = idp.issue(&started.query, Scenario::default());
    assert_eq!(callback(&s, "alpha", &code, &started.state(), Some(&started.browser)).await.status, 303);
    let again = callback(&s, "alpha", &code, &started.state(), Some(&started.browser)).await;
    assert_eq!(again.status, 400);
    assert!(again.all("set-cookie").is_empty());
    refused += 1;
    let started = begin(&s, "alpha", "/").await;
    let code = idp.issue(&started.query, Scenario::default());
    assert_eq!(callback(&s, "bravo", &code, &started.state(), Some(&started.browser)).await.status, 400, "alpha's state isn't bravo's");
    assert_eq!(callback(&s, "alpha", &code, &started.state(), Some(&started.browser)).await.status, 400, "and it is spent by the try");
    refused += 1;

    // A provider that says no; and a state past its ten minutes.
    let started = begin(&s, "alpha", "/").await;
    let denied = request(
        s.addr,
        "GET",
        &format!("/_webcraft/auth/callback/alpha?error=access_denied&state={}", started.state()),
        &[("Cookie", &started.browser)],
        b"",
    )
    .await;
    assert_eq!(denied.status, 400);
    refused += 1;
    let started = begin(&s, "alpha", "/").await;
    sql(&s.data, "UPDATE _webcraft_pending SET created = created - 700").await;
    let code = idp.issue(&started.query, Scenario::default());
    assert_eq!(callback(&s, "alpha", &code, &started.state(), Some(&started.browser)).await.status, 400);
    refused += 1;

    // alpha counted what it refused, and bravo the one state that wasn't its own.
    let status = status_of(&s).await;
    assert_eq!(status["auth"]["alpha"]["refused"], json!(refused));
    assert_eq!(status["auth"]["alpha"]["sign_ins"], json!(1));
    assert_eq!(status["auth"]["bravo"]["refused"], json!(1));
    assert_eq!(count(&s.data, "SELECT COUNT(*) FROM _webcraft_sessions").await, 1, "only the one good sign-in made a session");
    s.running.stop().await;
}

#[tokio::test]
async fn a_key_the_set_doesnt_have_is_fetched_once_and_a_new_one_is_trusted() {
    // A token that names a key which never appears: refused, after one more fetch of the key set, and not another for a minute.
    let idp = Idp::start().await;
    let s = launch("kid-unknown", &idp).await;
    assert_eq!(idp.jwks_hits.load(Ordering::Relaxed), 2);
    let unknown = Scenario { kid: Some("es2"), ..Scenario::default() };
    let refused = sign_in(&s, &idp, "alpha", "/", unknown.clone()).await;
    assert_eq!(refused.status, 400);
    assert_eq!(idp.jwks_hits.load(Ordering::Relaxed), 3, "the key set was fetched again, once");
    let again = sign_in(&s, &idp, "alpha", "/", unknown).await;
    assert_eq!(again.status, 400);
    assert_eq!(idp.jwks_hits.load(Ordering::Relaxed), 3, "and not again within the minute");
    s.running.stop().await;

    // A key that has been added since the start is found by that fetch, and the person is signed in.
    let idp = Idp::start().await;
    let s = launch("kid-new", &idp).await;
    idp.publish("es2");
    let rotated = sign_in(&s, &idp, "alpha", "/", Scenario { kid: Some("es2"), ..Scenario::default() }).await;
    assert_eq!(rotated.status, 303, "{}", rotated.text());
    assert_eq!(idp.jwks_hits.load(Ordering::Relaxed), 3);
    s.running.stop().await;
}

#[tokio::test]
async fn next_is_only_ever_a_path_on_this_site() {
    let idp = Idp::start().await;
    let s = launch("next", &idp).await;
    for bad in ["//evil.test", "https://evil.test", "/\\evil.test", "javascript:alert(1)", "/\t/evil.test", "evil.test"] {
        // On the sign-in page the link carries `/`, and a full sign-in lands there.
        let page = request(s.addr, "GET", &format!("/_webcraft/auth/sign-in?next={}", encode(bad)), &[], b"").await;
        assert!(page.text().contains("/_webcraft/auth/start/alpha?next=%2F\""), "{bad:?}: {}", page.text());
        let done = sign_in(&s, &idp, "alpha", bad, Scenario::default()).await;
        assert_eq!(done.status, 303, "{bad:?}");
        assert_eq!(done.location(), "/", "{bad:?}");
    }
    let fine = sign_in(&s, &idp, "alpha", "/members.html?x=1", Scenario::default()).await;
    assert_eq!(fine.location(), "/members.html?x=1");
    s.running.stop().await;
}

#[tokio::test]
async fn a_request_that_changes_something_must_come_from_this_site() {
    let idp = Idp::start().await;
    let s = launch("origin", &idp).await;
    let cookie = signed_in(&s, &idp, "alpha").await;
    sql(&s.data, EDITOR).await;
    let origin = format!("http://{}", s.addr);
    // Cross-site, same-site, a foreign Origin, and nothing to say where it came from: all refused, and nothing is stored.
    let refused: [(&str, Vec<(&str, &str)>); 5] = [
        ("cross-site", vec![("Sec-Fetch-Site", "cross-site")]),
        ("same-site", vec![("Sec-Fetch-Site", "same-site")]),
        ("a foreign origin", vec![("Origin", "https://evil.test")]),
        ("a null origin", vec![("Origin", "null")]),
        ("no sign of where it came from", vec![]),
    ];
    for (what, headers) in refused {
        let reply = add_post(s.addr, &cookie, &headers).await;
        assert_eq!(reply.status, 403, "{what}: {}", reply.text());
        assert!(reply.json()["error"].is_string(), "{what}");
    }
    assert_eq!(count(&s.data, "SELECT COUNT(*) FROM posts").await, 0);
    // The same-origin ones pass.
    assert_eq!(add_post(s.addr, &cookie, &[("Sec-Fetch-Site", "same-origin")]).await.status, 200);
    assert_eq!(add_post(s.addr, &cookie, &[("Sec-Fetch-Site", "none")]).await.status, 200);
    assert_eq!(add_post(s.addr, &cookie, &[("Origin", &origin)]).await.status, 200);
    assert_eq!(count(&s.data, "SELECT COUNT(*) FROM posts").await, 3);
    // Reads aren't held to it.
    assert_eq!(request(s.addr, "GET", "/api/me", &[("Cookie", &cookie), ("Sec-Fetch-Site", "cross-site")], b"").await.status, 200);
    // A cross-site sign-out is refused and the session stays; a same-origin one ends it.
    let out = request(s.addr, "POST", "/_webcraft/auth/sign-out", &[("Cookie", &cookie), ("Sec-Fetch-Site", "cross-site")], b"").await;
    assert_eq!(out.status, 403);
    assert_eq!(count(&s.data, "SELECT COUNT(*) FROM _webcraft_sessions").await, 1);
    let out = request(s.addr, "POST", "/_webcraft/auth/sign-out", &same_origin(&cookie), b"").await;
    assert_eq!(out.status, 303);
    assert_eq!(count(&s.data, "SELECT COUNT(*) FROM _webcraft_sessions").await, 0);
    s.running.stop().await;
}

#[tokio::test]
async fn a_page_for_a_role_is_a_403_for_someone_without_it_and_the_same_403_for_every_page() {
    let idp = Idp::start().await;
    let mut site = members();
    site.pages[1].access = Access::Role { name: "editor".to_owned() };
    let mut other = site.pages[0].clone();
    other.slug = "other".to_owned();
    other.access = Access::Role { name: "editor".to_owned() };
    site.pages.push(other);
    let s = launch_with(site, "role-page", &idp, |_| {}).await;
    assert_eq!(request(s.addr, "GET", "/members.html", &[], b"").await.status, 303);
    let cookie = signed_in(&s, &idp, "alpha").await;
    let denied = request(s.addr, "GET", "/members.html", &[("Cookie", &cookie)], b"").await;
    assert_eq!(denied.status, 403);
    assert!(denied.text().contains("<main>"));
    let other = request(s.addr, "GET", "/other.html", &[("Cookie", &cookie)], b"").await;
    assert_eq!(other.status, 403);
    assert_eq!(denied.body, other.body, "the answer is the same for every page they may not see");
    assert!(!denied.text().contains("editor"), "it doesn't name the role: {}", denied.text());
    sql(&s.data, EDITOR).await;
    assert_eq!(request(s.addr, "GET", "/members.html", &[("Cookie", &cookie)], b"").await.status, 200);
    // A HEAD is gated like a GET.
    assert_eq!(request(s.addr, "HEAD", "/other.html", &[], b"").await.status, 303);
    s.running.stop().await;
}

#[tokio::test]
async fn a_session_ends_when_it_is_old_or_unused() {
    let idp = Idp::start().await;
    let s = launch("expiry", &idp).await;
    let cookie = signed_in(&s, &idp, "alpha").await;
    assert_eq!(request(s.addr, "GET", "/members.html", &[("Cookie", &cookie)], b"").await.status, 200);
    // Used a minute ago or more: the use is written (once a minute); not before.
    sql(&s.data, "UPDATE _webcraft_sessions SET last_used = last_used - 120").await;
    let before = count(&s.data, "SELECT last_used FROM _webcraft_sessions").await;
    assert_eq!(request(s.addr, "GET", "/members.html", &[("Cookie", &cookie)], b"").await.status, 200);
    let after = count(&s.data, "SELECT last_used FROM _webcraft_sessions").await;
    assert!(after >= before + 100, "{before} -> {after}");
    assert_eq!(request(s.addr, "GET", "/members.html", &[("Cookie", &cookie)], b"").await.status, 200);
    assert_eq!(count(&s.data, "SELECT last_used FROM _webcraft_sessions").await, after, "written at most once a minute");
    // Unused for eight days: over. Made 31 days ago: over, however recently it was used.
    sql(&s.data, "UPDATE _webcraft_sessions SET last_used = last_used - 8 * 86400").await;
    assert_eq!(request(s.addr, "GET", "/members.html", &[("Cookie", &cookie)], b"").await.status, 303);
    assert_eq!(count(&s.data, "SELECT COUNT(*) FROM _webcraft_sessions").await, 0, "an ended session is deleted");
    let cookie = signed_in(&s, &idp, "alpha").await;
    sql(&s.data, "UPDATE _webcraft_sessions SET created = created - 31 * 86400").await;
    assert_eq!(request(s.addr, "GET", "/members.html", &[("Cookie", &cookie)], b"").await.status, 303);
    // Not a session at all: a made-up cookie of the right shape, and ones that aren't.
    for fake in [format!("webcraft-session={}", b64(&[1u8; 32])), "webcraft-session=short".to_owned(), "webcraft-session=".to_owned()] {
        assert_eq!(request(s.addr, "GET", "/members.html", &[("Cookie", &fake)], b"").await.status, 303, "{fake}");
    }
    s.running.stop().await;
}

#[tokio::test]
async fn started_sign_ins_are_kept_for_ten_minutes_and_at_most_ten_thousand() {
    let idp = Idp::start().await;
    let s = launch("pending", &idp).await;
    let pool = open_pool(&s.data).await;
    let mut tx = pool.begin().await.expect("begins");
    for i in 0..10_005 {
        sqlx::query("INSERT INTO _webcraft_pending (state_hash, browser_hash, provider, nonce, verifier, next, created) VALUES (?1, 'b', 'alpha', 'n', 'v', '/', strftime('%s','now'))")
            .bind(format!("row-{i}"))
            .execute(&mut *tx)
            .await
            .expect("inserts");
    }
    tx.commit().await.expect("commits");
    pool.close().await;
    begin(&s, "alpha", "/").await;
    assert_eq!(count(&s.data, "SELECT COUNT(*) FROM _webcraft_pending").await, 10_000);
    assert_eq!(count(&s.data, "SELECT COUNT(*) FROM _webcraft_pending WHERE state_hash = 'row-0'").await, 0, "the oldest were dropped");
    assert_eq!(count(&s.data, "SELECT COUNT(*) FROM _webcraft_pending WHERE state_hash = 'row-10004'").await, 1);
    // Rows past ten minutes go with the next one.
    sql(&s.data, "UPDATE _webcraft_pending SET created = created - 700").await;
    begin(&s, "alpha", "/").await;
    assert_eq!(count(&s.data, "SELECT COUNT(*) FROM _webcraft_pending").await, 1);
    s.running.stop().await;
}

#[tokio::test]
async fn the_cookie_is_host_prefixed_and_secure_behind_an_https_public_address() {
    let idp = Idp::start().await;
    let s = launch_with(members(), "https-public", &idp, |o| o.public_url = Some("https://site.example.org".to_owned())).await;
    let started = begin(&s, "alpha", "/").await;
    assert_eq!(started.query.get("redirect_uri").map(String::as_str), Some("https://site.example.org/_webcraft/auth/callback/alpha"));
    let code = idp.issue(&started.query, Scenario::default());
    let back = callback(&s, "alpha", &code, &started.state(), Some(&started.browser)).await;
    assert_eq!(back.status, 303, "{}", back.text());
    let set = back.all("set-cookie");
    assert!(set[0].starts_with("__Host-webcraft-session="), "{}", set[0]);
    for attr in ["Secure", "HttpOnly", "SameSite=Lax", "Path=/"] {
        assert!(set[0].contains(attr), "{}", set[0]);
    }
    assert!(!set[0].to_lowercase().contains("domain"), "{}", set[0]);
    // Behind that address, `Origin` has to be it.
    let cookie = back.cookie().expect("a cookie");
    sql(&s.data, EDITOR).await;
    assert_eq!(add_post(s.addr, &cookie, &[("Origin", "https://site.example.org")]).await.status, 200);
    let loopback = format!("http://{}", s.addr);
    assert_eq!(add_post(s.addr, &cookie, &[("Origin", &loopback)]).await.status, 403);
    s.running.stop().await;
}

#[tokio::test]
async fn a_site_that_cant_sign_people_in_safely_doesnt_start() {
    let idp = Idp::start().await;
    let opts = |name: &str| options(name, &idp, &Arc::new(Mutex::new(Vec::new())));
    let refused = |site: Site, o: Options| async move { start(site, o).await.err().expect("refused").to_string() };

    // A variable that is missing is named, and the one that is there is never printed.
    let mut o = opts("no-id");
    o.env = env_of(HashMap::from([("WEBCRAFT_AUTH_ALPHA_SECRET".to_owned(), "the-secret-must-not-leak".to_owned())]));
    let said = refused(members(), o).await;
    assert!(said.contains("WEBCRAFT_AUTH_ALPHA_CLIENT_ID"), "{said}");
    assert!(!said.contains("the-secret-must-not-leak"), "{said}");
    let mut o = opts("no-secret");
    o.env = env_of(HashMap::from([("WEBCRAFT_AUTH_ALPHA_CLIENT_ID".to_owned(), "client-id-value".to_owned())]));
    let said = refused(members(), o).await;
    assert!(said.contains("WEBCRAFT_AUTH_ALPHA_SECRET") && !said.contains("client-id-value"), "{said}");
    // An empty one is a missing one.
    let mut o = opts("empty");
    let mut v = vars();
    v.insert("WEBCRAFT_AUTH_ALPHA_SECRET".to_owned(), "  ".to_owned());
    o.env = env_of(v);
    assert!(refused(members(), o).await.contains("WEBCRAFT_AUTH_ALPHA_SECRET"));

    // GitHub is the next slice.
    let mut site = members();
    site.backend.auth.push(Provider { id: "gh".to_owned(), kind: ProviderKind::Github, label: "Sign in with GitHub".to_owned() });
    let said = refused(site, opts("github")).await;
    assert!(said.contains("GitHub") && said.contains("WC-24e"), "{said}");

    // A public address: needed beyond loopback, and https unless it is loopback.
    let mut o = opts("public-needed");
    o.listen = "0.0.0.0:0".parse().expect("an address");
    assert!(refused(members(), o).await.contains("--public-url"));
    for bad in ["http://site.example.org", "http://192.0.2.7:8080", "https://site.example.org/app", "site.example.org"] {
        let mut o = opts("public-bad");
        o.public_url = Some(bad.to_owned());
        assert!(refused(members(), o).await.contains("--public-url"), "{bad}");
    }
    let mut o = opts("public-loopback");
    o.listen = "0.0.0.0:0".parse().expect("an address");
    o.public_url = Some("http://localhost:3000".to_owned());
    let running = start(members(), o).await.expect("a loopback address over http is for designing");
    running.stop().await;

    // A provider that can't be found: the start fails, and says which.
    let mut o = opts("unreachable");
    o.provider_rewrite = vec![(ISSUER.to_owned(), "http://127.0.0.1:1".to_owned())];
    let said = refused(members(), o).await;
    assert!(said.contains("alpha") && said.contains("discovery"), "{said}");

    // Pages for the signed in and no way to sign in.
    let mut site = from_json(CONTACT).expect("opens");
    site.pages[1].access = Access::SignedIn;
    assert!(refused(site, opts("no-providers")).await.contains("no way to sign in"));

    // A site without sign-in is as it was: no paths of sign-in, and nothing asked of the environment.
    let mut o = opts("plain");
    o.env = env_of(HashMap::new());
    let running = start(from_json(CONTACT).expect("opens"), o).await.expect("starts");
    assert_eq!(request(running.addr(), "GET", "/_webcraft/auth/sign-in", &[], b"").await.status, 404);
    running.stop().await;
}

#[tokio::test]
async fn the_sign_in_paths_answer_only_what_they_should() {
    let idp = Idp::start().await;
    let s = launch("paths", &idp).await;
    assert_eq!(request(s.addr, "GET", "/_webcraft/auth/start/nobody", &[], b"").await.status, 404);
    assert_eq!(request(s.addr, "GET", "/_webcraft/auth/callback/nobody?state=x", &[], b"").await.status, 404);
    assert_eq!(request(s.addr, "GET", "/_webcraft/auth/nothing", &[], b"").await.status, 404);
    assert_eq!(request(s.addr, "GET", "/_webcraft/auth/start/alpha/extra", &[], b"").await.status, 404);
    let get_out = request(s.addr, "GET", "/_webcraft/auth/sign-out", &[], b"").await;
    assert_eq!(get_out.status, 405);
    assert_eq!(get_out.header("allow"), Some("POST"));
    assert_eq!(request(s.addr, "POST", "/_webcraft/auth/start/alpha", &[], b"").await.status, 405);
    // Signing out with no session at all is fine.
    assert_eq!(request(s.addr, "POST", "/_webcraft/auth/sign-out", &[], b"").await.status, 303);
    // Every answer carries the page policy.
    let page = request(s.addr, "GET", "/_webcraft/auth/sign-in", &[], b"").await;
    assert!(page.header("content-security-policy").is_some_and(|c| c.contains("script-src 'self'")));
    s.running.stop().await;
}

#[tokio::test]
async fn a_sign_in_belongs_to_the_browser_that_started_it() {
    let idp = Idp::start().await;
    let s = launch("bound", &idp).await;
    // Start sets the cookie: HttpOnly, Lax, ten minutes, no Secure on loopback; only its hash is stored.
    let reply = request(s.addr, "GET", "/_webcraft/auth/start/alpha", &[], b"").await;
    let set = reply.all("set-cookie");
    assert_eq!(set.len(), 1);
    assert!(set[0].starts_with("webcraft-signin="), "{}", set[0]);
    for attr in ["Path=/", "HttpOnly", "SameSite=Lax", "Max-Age=600"] {
        assert!(set[0].contains(attr), "{}", set[0]);
    }
    assert!(!set[0].contains("Secure"), "{}", set[0]);
    let value = set[0].split(';').next().and_then(|p| p.split_once('=')).map(|(_, v)| v.to_owned()).expect("a value");
    assert_eq!(value.len(), 43);
    let pool = open_pool(&s.data).await;
    let kept: i64 = sqlx::query("SELECT COUNT(*) FROM _webcraft_pending WHERE browser_hash = ?1")
        .bind(b64(&Sha256::digest(value.as_bytes())))
        .fetch_one(&pool)
        .await
        .expect("runs")
        .get(0);
    pool.close().await;
    assert_eq!(kept, 1);
    // The attacker's link, opened in a browser without the cookie, or with another sign-in cookie, is refused and no one is signed in.
    let started = Started { query: query_of(&reply.location()), address: reply.location(), browser: reply.cookie().expect("a cookie") };
    let code = idp.issue(&started.query, Scenario::default());
    let none = callback(&s, "alpha", &code, &started.state(), None).await;
    assert_eq!(none.status, 400);
    assert!(none.text().contains("another browser"), "{}", none.text());
    let other = format!("webcraft-signin={}", b64(&[9u8; 32]));
    let wrong = callback(&s, "alpha", &code, &started.state(), Some(&other)).await;
    assert_eq!(wrong.status, 400);
    assert!(wrong.all("set-cookie").is_empty());
    assert_eq!(count(&s.data, "SELECT COUNT(*) FROM _webcraft_sessions").await, 0);
    // The right browser still finishes it (the wrong tries didn't spend the state), and the sign-in cookie is cleared.
    let ok = callback(&s, "alpha", &code, &started.state(), Some(&started.browser)).await;
    assert_eq!(ok.status, 303, "{}", ok.text());
    assert!(ok.all("set-cookie").iter().any(|c| c.starts_with("webcraft-signin=;") && c.contains("Max-Age=0")), "{:?}", ok.all("set-cookie"));
    // Behind https it is host-prefixed and Secure.
    s.running.stop().await;
    let s = launch_with(members(), "bound-https", &idp, |o| o.public_url = Some("https://site.example.org".to_owned())).await;
    let reply = request(s.addr, "GET", "/_webcraft/auth/start/alpha", &[], b"").await;
    let set = reply.all("set-cookie");
    assert!(set[0].starts_with("__Host-webcraft-signin=") && set[0].contains("Secure"), "{}", set[0]);
    s.running.stop().await;
}

// ---------------------------------------------------------------------------------------------------------------------------------
// WC-24c: roles, `--owner`, and who wrote a row.

/// `webcraft_serve::admin` is blocking (it has a runtime of its own), so a test calls it off the async threads.
async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    tokio::task::spawn_blocking(work).await.expect("the work finished")
}

fn roles() -> webcraft_model::Backend {
    webcraft_model::Backend { roles: vec!["editor".to_owned()], ..webcraft_model::Backend::default() }
}

/// What the log, the status and every sentence said must not hold: the `sub`, the person's id, the name, the issuer.
fn assert_no_person(text: &str, what: &str) {
    for secret in ["alice-subject", "Alice", "idp.test", person_id("alice-subject").as_str()] {
        assert!(!text.contains(secret), "{what} holds {secret:?}: {text}");
    }
}

#[tokio::test]
async fn a_grant_or_a_revoke_from_the_command_line_is_seen_by_the_next_request() {
    let idp = Idp::start().await;
    let s = launch("grant-live", &idp).await;
    let cookie = signed_in(&s, &idp, "alpha").await;
    let who = person_id("alice-subject");
    let first8 = who[..8].to_owned();
    assert_eq!(add_post(s.addr, &cookie, &[("Sec-Fetch-Site", "same-origin")]).await.status, 403);

    // `people grant`, on the file the server is running on.
    let (data, id) = (s.data.clone(), first8.clone());
    let done = blocking(move || webcraft_serve::admin::grant(&data, &roles(), &id, "editor")).await.expect("granted");
    assert_eq!(done, webcraft_serve::admin::Change::Done);
    assert_eq!(add_post(s.addr, &cookie, &[("Sec-Fetch-Site", "same-origin")]).await.status, 200, "the very next request");
    let (data, id) = (s.data.clone(), who.clone());
    let list = blocking(move || webcraft_serve::admin::list(&data)).await.expect("listed");
    assert_eq!(list.len(), 1);
    assert_eq!((list[0].id.as_str(), list[0].name.as_deref(), list[0].provider.as_str()), (who.as_str(), Some("Alice Example"), "alpha"));
    assert_eq!(list[0].roles, ["editor"]);

    let data = s.data.clone();
    let id2 = id.clone();
    let again = blocking(move || webcraft_serve::admin::grant(&data, &roles(), &id2, "editor")).await.expect("said so");
    assert_eq!(again, webcraft_serve::admin::Change::Nothing);

    // The status counts people and roles, and names no one.
    let status = status_of(&s).await;
    assert_eq!(status["people"], json!(1));
    assert_eq!(status["roles"], json!({"editor": 1}));
    assert_no_person(&status.to_string(), "the status");

    // `people revoke`: the next request is a 403 again.
    let (data, id3) = (s.data.clone(), id.clone());
    let revoked = blocking(move || webcraft_serve::admin::revoke(&data, &roles(), &id3, "editor")).await.expect("revoked");
    assert_eq!(revoked, webcraft_serve::admin::Change::Done);
    assert_eq!(add_post(s.addr, &cookie, &[("Sec-Fetch-Site", "same-origin")]).await.status, 403);
    // Regranting for the post that follows, so the forgotten person has a row behind them.
    let data = s.data.clone();
    blocking(move || webcraft_serve::admin::grant(&data, &roles(), "x", "editor")).await.expect_err("too short an id");
    let (data, id4) = (s.data.clone(), id.clone());
    blocking(move || webcraft_serve::admin::grant(&data, &roles(), &id4, "editor")).await.expect("granted");
    assert_eq!(add_post(s.addr, &cookie, &[("Sec-Fetch-Site", "same-origin")]).await.status, 200);

    // `people forget`: the session is gone, the row they wrote keeps the id.
    let (data, id5) = (s.data.clone(), first8);
    blocking(move || webcraft_serve::admin::forget(&data, &id5)).await.expect("forgotten");
    assert_eq!(request(s.addr, "GET", "/api/me", &[("Cookie", &cookie)], b"").await.status, 401);
    assert_eq!(count(&s.data, "SELECT COUNT(*) FROM _webcraft_people").await, 0);
    assert_eq!(count(&s.data, "SELECT COUNT(*) FROM _webcraft_sessions").await, 0);
    let pool = open_pool(&s.data).await;
    let author: String = sqlx::query("SELECT author FROM posts").fetch_one(&pool).await.expect("the post stayed").get(0);
    pool.close().await;
    assert_eq!(author, who, "the row keeps an id that names no one now");
    // The status keeps its counts for a second.
    tokio::time::sleep(Duration::from_millis(1200)).await;
    let status = status_of(&s).await;
    assert_eq!((status["people"].clone(), status["roles"].clone()), (json!(0), json!({"editor": 0})));
    assert_no_person(&log_text(&s), "the log");
    s.running.stop().await;
}

#[tokio::test]
async fn an_owner_gets_every_role_at_start_when_they_have_signed_in_before() {
    let idp = Idp::start().await;
    let s = launch("owner-after", &idp).await;
    let cookie = signed_in(&s, &idp, "alpha").await;
    assert_eq!(add_post(s.addr, &cookie, &[("Sec-Fetch-Site", "same-origin")]).await.status, 403);
    let data = s.data.clone();
    s.running.stop().await;

    // The same data folder, started again with `--owner`: the role is there before anyone asks, on the old session.
    let owner = webcraft_serve::Owner::parse("alpha:alice-subject").expect("an owner");
    let s = launch_with(members(), "owner-after-2", &idp, |o| {
        o.data = data.clone();
        o.owners = vec![owner.clone()];
    })
    .await;
    assert_eq!(add_post(s.addr, &cookie, &[("Sec-Fetch-Site", "same-origin")]).await.status, 200);
    assert_eq!(count(&s.data, "SELECT COUNT(*) FROM _webcraft_owner").await, 0, "nothing is pending: they had signed in");
    let said = log_text(&s);
    assert!(said.contains("an owner is set"), "{said}");
    assert_eq!(said.matches("owner").count(), 1, "one line: {said}");
    assert_no_person(&said, "the log");
    assert!(!format!("{owner:?}").contains("alice"), "Debug hides the sub");
    s.running.stop().await;
}

#[tokio::test]
async fn an_owner_who_has_not_signed_in_yet_is_kept_pending_and_given_every_role_at_their_first_sign_in() {
    let idp = Idp::start().await;
    let owner = webcraft_serve::Owner::parse("alpha:alice-subject").expect("an owner");
    let s = launch_with(members(), "owner-before", &idp, |o| o.owners = vec![owner]).await;
    assert_eq!(count(&s.data, "SELECT COUNT(*) FROM _webcraft_owner").await, 1);
    assert_eq!(count(&s.data, "SELECT COUNT(*) FROM _webcraft_people").await, 0);
    let said = log_text(&s);
    assert!(said.contains("an owner is set"), "{said}");
    assert_no_person(&said, "the log");

    // Someone else signing in gets nothing.
    let other =
        sign_in(&s, &idp, "alpha", "/", Scenario { sub: "bob-subject".to_owned(), name: Some("Bob".to_owned()), ..Scenario::default() }).await;
    let bob = other.cookie().expect("a cookie");
    assert_eq!(add_post(s.addr, &bob, &[("Sec-Fetch-Site", "same-origin")]).await.status, 403);
    assert_eq!(count(&s.data, "SELECT COUNT(*) FROM _webcraft_owner").await, 1, "still waiting");
    // The same `sub` at another provider is another person, and gets nothing either.
    let at_bravo = sign_in(&s, &idp, "bravo", "/", Scenario::default()).await;
    let _ = at_bravo;
    assert_eq!(count(&s.data, "SELECT COUNT(*) FROM _webcraft_owner").await, 1, "still waiting");

    // The owner's first sign-in: every role, and nothing is pending any more.
    let cookie = signed_in(&s, &idp, "alpha").await;
    assert_eq!(add_post(s.addr, &cookie, &[("Sec-Fetch-Site", "same-origin")]).await.status, 200);
    assert_eq!(count(&s.data, "SELECT COUNT(*) FROM _webcraft_owner").await, 0);
    assert_eq!(status_of(&s).await["roles"], json!({"editor": 1}));
    assert_no_person(&log_text(&s), "the log");
    s.running.stop().await;
}

/// An owner who judged before they owned the site stops judging, and one who signs in later never starts (§45).
#[tokio::test]
async fn an_owner_is_given_no_role_that_is_kept_apart_from_another_and_loses_one_they_had() {
    let site = || {
        let mut site = members();
        site.backend.roles = ["judge", "editor"].map(str::to_owned).to_vec();
        site.backend.roles_apart = vec![webcraft_model::RoleApart { role: "judge".to_owned(), not_with: vec!["editor".to_owned()] }];
        site
    };
    let idp = Idp::start().await;
    let owner = webcraft_serve::Owner::parse("alpha:alice-subject").expect("an owner");
    let s = launch_with(site(), "owner-apart-later", &idp, |o| o.owners = vec![owner.clone()]).await;
    signed_in(&s, &idp, "alpha").await;
    assert_eq!(status_of(&s).await["roles"], json!({"judge": 0, "editor": 1}));
    s.running.stop().await;

    let s = launch_with(site(), "owner-apart", &idp, |_| ()).await;
    signed_in(&s, &idp, "alpha").await;
    let data = s.data.clone();
    let judge = move || webcraft_serve::admin::grant(&data, &site().backend, &webcraft_serve::admin::list(&data)?[0].id, "judge");
    blocking(judge).await.expect("granted");
    assert_eq!(status_of(&s).await["roles"], json!({"judge": 1, "editor": 0}));
    s.running.stop().await;
    let data = s.data.clone();
    let s = launch_with(site(), "owner-apart-2", &idp, |o| {
        o.data = data;
        o.owners = vec![owner];
    })
    .await;
    assert_eq!(status_of(&s).await["roles"], json!({"judge": 0, "editor": 1}));
    s.running.stop().await;
}

#[tokio::test]
async fn an_owner_that_cant_be_used_is_refused_without_repeating_what_was_typed() {
    let idp = Idp::start().await;
    let opts = |name: &str| options(name, &idp, &Arc::new(Mutex::new(Vec::new())));
    let refused = |site: Site, o: Options| async move { start(site, o).await.err().expect("refused").to_string() };

    // A provider the site doesn't have.
    let mut o = opts("owner-unknown");
    o.owners = vec![webcraft_serve::Owner::parse("nobody:very-secret-sub").expect("it parses")];
    let said = refused(members(), o).await;
    assert!(said.contains("--owner") && said.contains("provider"), "{said}");
    assert!(!said.contains("very-secret-sub") && !said.contains("nobody"), "{said}");
    // A site with no sign-in.
    let mut o = opts("owner-none");
    o.owners = vec![webcraft_serve::Owner::parse("alpha:very-secret-sub").expect("it parses")];
    let said = refused(from_json(CONTACT).expect("opens"), o).await;
    assert!(said.contains("--owner") && !said.contains("very-secret-sub"), "{said}");
    // A `sub` that is empty, too long or has a control character, or no colon at all.
    for bad in ["alpha:", ":sub", "alpha", &format!("alpha:{}", "a".repeat(256)), "alpha:a\nb"] {
        let said = webcraft_serve::Owner::parse(bad).expect_err("refused").to_string();
        assert!(said.contains("<provider-id>:<sub>"), "{said}");
        assert!(!said.contains("aaaa") && !said.contains("a\nb"), "{said}");
    }
    assert!(webcraft_serve::Owner::parse(&format!("alpha:{}", "a".repeat(255))).is_ok(), "255 characters is allowed");
    assert!(webcraft_serve::Owner::parse("alpha:with:colons").is_ok(), "a sub may hold a colon");
}

/// The members example with a flow that reads a post back: `GET /api/post?post=<id>`, for the signed in.
fn members_with_reading() -> Site {
    let mut value: Value = serde_json::from_str(MEMBERS).expect("JSON");
    let flows = value["site"]["backend"]["flows"].as_array_mut().expect("flows");
    flows.push(json!({
        "id": "read",
        "trigger": {"type": "request", "method": "get", "path": "/api/post",
            "fields": [{"name": "post", "kind": {"type": "ref", "collection": "posts"}, "required": true}]},
        "start": "get",
        "nodes": [
            {"id": "get", "kind": {"type": "get", "collection": "posts"},
             "inputs": {"id": {"node": "trigger", "output": "post"}}, "next": {"next": "respond"}},
            {"id": "respond", "kind": {"type": "respond", "response": {"type": "json", "fields": [
                {"name": "author", "kind": {"type": "person"}, "required": true},
                {"name": "title", "kind": {"type": "text", "max": 100}, "required": true}]}},
             "inputs": {"author": {"node": "get", "output": "author"}, "title": {"node": "get", "output": "title"}}}
        ],
        "access": {"type": "signedIn"}
    }));
    let mut site = from_json(&value.to_string()).expect("the example with a flow opens");
    let openid = || ProviderKind::OpenId { issuer: ISSUER.to_owned() };
    site.backend.auth = vec![Provider { id: "alpha".to_owned(), kind: openid(), label: "Sign in with Alpha".to_owned() }];
    site
}

#[tokio::test]
async fn a_store_wired_to_person_id_keeps_who_wrote_the_row_and_a_get_returns_the_opaque_id() {
    let idp = Idp::start().await;
    let s = launch_with(members_with_reading(), "person-field", &idp, |_| {}).await;
    let cookie = signed_in(&s, &idp, "alpha").await;
    sql(&s.data, EDITOR).await;
    let who = person_id("alice-subject");
    let made = add_post(s.addr, &cookie, &[("Sec-Fetch-Site", "same-origin")]).await;
    assert_eq!(made.status, 200, "{}", made.text());
    let post = made.json()["post"].as_str().expect("an id").to_owned();
    let pool = open_pool(&s.data).await;
    let stored: String = sqlx::query("SELECT author FROM posts WHERE id = ?1").bind(&post).fetch_one(&pool).await.expect("a post").get(0);
    pool.close().await;
    assert_eq!(stored, who, "the author is the opaque id, never the sub or the name");
    let read = request(s.addr, "GET", &format!("/api/post?post={post}"), &[("Cookie", &cookie)], b"").await;
    assert_eq!(read.status, 200, "{}", read.text());
    assert_eq!(read.json(), json!({"author": who, "title": "Hello"}));
    assert_no_person(&read.text().replace(&who, ""), "the answer");
    s.running.stop().await;
}

#[tokio::test]
async fn a_data_folder_made_before_roles_gets_its_provider_column_when_served_again() {
    let idp = Idp::start().await;
    let s = launch("old-folder", &idp).await;
    let data = s.data.clone();
    s.running.stop().await;
    // A table as WC-24b made it: no `provider` column.
    sql(&data, "DROP TABLE _webcraft_sessions").await;
    sql(&data, "DROP TABLE _webcraft_people").await;
    sql(
        &data,
        "CREATE TABLE _webcraft_people (id TEXT PRIMARY KEY NOT NULL, issuer TEXT NOT NULL, sub TEXT NOT NULL, name TEXT, roles TEXT NOT NULL DEFAULT '[]', created INTEGER NOT NULL, UNIQUE (issuer, sub))",
    )
    .await;
    let s = launch_with(members(), "old-folder-2", &idp, |o| o.data = data.clone()).await;
    let cookie = signed_in(&s, &idp, "bravo").await;
    assert_eq!(request(s.addr, "GET", "/api/me", &[("Cookie", &cookie)], b"").await.status, 200);
    let data = s.data.clone();
    let list = blocking(move || webcraft_serve::admin::list(&data)).await.expect("listed");
    assert_eq!(list[0].provider, "bravo");
    s.running.stop().await;
}

#[tokio::test]
async fn a_wrong_password_on_the_site_s_page_keeps_the_links_to_the_other_providers() {
    let idp = Idp::start().await;
    let mut site = members();
    let local = ProviderKind::Local { sign_up: webcraft_model::SignUp::Open };
    site.backend.auth.push(Provider { id: "local".to_owned(), kind: local, label: "Here".to_owned() });
    let part = webcraft_model::Element::new(webcraft_model::Tag::Served { part: webcraft_model::ServedPart::SignIn }, "");
    let mut join = site.pages[0].clone();
    join.slug = "join".to_owned();
    join.access = webcraft_model::Access::Anyone;
    join.body = vec![webcraft_model::Element::new(webcraft_model::Tag::Main, "").with_children(vec![part])];
    site.pages.push(join);
    let s = launch_with(site, "links", &idp, |_| {}).await;
    let get = request(s.addr, "GET", "/join.html", &[], b"").await;
    let token = get.all("set-cookie")[0].split(['=', ';']).nth(1).expect("a token").to_owned();
    let cookie = format!("webcraft-signin={token}");
    let mut headers = same_origin(&cookie);
    headers.push(("Content-Type", "application/x-www-form-urlencoded"));
    let form = format!("t={token}&page=join&name=ada&password=wrong");
    let wrong = request(s.addr, "POST", "/_webcraft/auth/local/sign-in", &headers, form.as_bytes()).await;
    assert_eq!((get.status, wrong.status), (200, 401));
    for html in [get, wrong].map(|r| String::from_utf8_lossy(&r.body).into_owned()) {
        for provider in ["alpha", "bravo"] {
            assert!(html.contains(&format!("href=\"/_webcraft/auth/start/{provider}?next=%2F\"")), "{html}");
        }
    }
    s.running.stop().await;
}

#[tokio::test]
async fn someone_from_another_provider_is_asked_for_no_password_here() {
    let idp = Idp::start().await;
    let mut site = members();
    let local = ProviderKind::Local { sign_up: webcraft_model::SignUp::Open };
    site.backend.auth.push(Provider { id: "local".to_owned(), kind: local, label: "Here".to_owned() });
    let part = |part| webcraft_model::Element::new(webcraft_model::Tag::Served { part }, "");
    let mut account = site.pages[0].clone();
    account.slug = "account".to_owned();
    account.access = webcraft_model::Access::SignedIn;
    let parts = vec![part(webcraft_model::ServedPart::Password), part(webcraft_model::ServedPart::RecoveryCode)];
    account.body = vec![webcraft_model::Element::new(webcraft_model::Tag::Main, "").with_children(parts)];
    site.pages.push(account);
    let s = launch_with(site, "elsewhere", &idp, |_| {}).await;
    let session = signed_in(&s, &idp, "alpha").await;
    let token = "0123456789abcdefghijklmnopqrstuvwxyzABCDEFG";
    let cookie = format!("{session}; webcraft-signin={token}");
    for path in ["/account.html", "/_webcraft/auth/local/password", "/_webcraft/auth/local/recovery-code"] {
        let r = request(s.addr, "GET", path, &[("Cookie", &cookie)], b"").await;
        let html = String::from_utf8_lossy(&r.body).into_owned();
        assert!(r.status == 200 && html.contains("You sign in through another service") && !html.contains("type=\"password\""), "{path}: {html}");
    }
    let mut headers = same_origin(&cookie);
    headers.push(("Content-Type", "application/x-www-form-urlencoded"));
    for part in ["password", "recovery-code"] {
        let form = format!("t={token}&current=a+password&password=another+password&again=another+password");
        let r = request(s.addr, "POST", &format!("/_webcraft/auth/local/{part}"), &headers, form.as_bytes()).await;
        let html = String::from_utf8_lossy(&r.body).into_owned();
        assert!(
            html.contains("You sign in through another service") && !html.contains("type=\"password\"") && !html.contains("recovery-code.txt"),
            "{part}: {html}"
        );
    }
    s.running.stop().await;
}
