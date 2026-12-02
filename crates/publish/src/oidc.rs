//! n3xu5's ordinary native sign-in (WC-16g; n3xu5-rs `docs/SSO.md`, "Native apps and games", RFC 8252): the system browser, PKCE
//! with S256, a loopback redirect, and a code redeemed with the verifier and no secret. WebCraft is the public client `webcraft`.
//!
//! - **The issuer is configurable** (`https://sso.n3xu5.art` by default); the two endpoints come from its discovery document.
//!   Both must be on the issuer's own origin, so the code and the verifier go only to where the person chose to sign in.
//! - **The listener** is `std::net` on `127.0.0.1` (the IP literal, never `localhost`) on any free port. It answers only a request
//!   for `/callback` whose `Host` is its own address and whose `state` is the one made for this sign-in; anything else gets a plain
//!   refusal and the wait goes on. It gives up after [`WAIT`].
//! - **No ID token is read.** WebCraft uses the access token only, which n3xu5's API checks on every request.
//! - **The token** comes back as a [`Secret`]. It is never put in an error: the code, the verifier and the state are blanked from
//!   every sentence that quotes the server ([`crate::secrets::redact`]).
//! - **No new crate:** the HTTP is [`crate::web::Web`] (`ureq`), the hash is `sha2`, the randomness `getrandom`.
//!
//! Only the editor window starts a sign-in (Connect, and "Sign in again"). No command-line or agent path does: they read the token
//! with [`crate::n3xu5::token`], which never opens a browser.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

use base64::Engine as _;
use craft_suite_account::Secret;
use serde_json::Value;
use sha2::{Digest as _, Sha256};
use url::Url;

use crate::PublishError;
use crate::secrets::redact;
use crate::web::{Call, Web};

/// The public client n3xu5 knows WebCraft as.
pub const CLIENT_ID: &str = "webcraft";
/// How long the listener waits for the browser to come back.
pub const WAIT: Duration = Duration::from_secs(300);
/// The most bytes of the discovery document and of the token answer.
const MAX_ANSWER: u64 = 256 * 1024;
/// The most bytes of a browser's request that are read.
const MAX_REQUEST: usize = 16 * 1024;
/// The longest a token may be said to last: a day. n3xu5's are an hour.
const MAX_LIFETIME: u64 = 86_400;

/// What a sign-in gave.
pub struct Signed {
    /// The access token.
    pub token: Secret,
    /// Seconds it lasts, from now.
    pub expires_in: u64,
    /// The scope the token carries, as n3xu5 says it (`openid site:12`).
    pub scope: String,
}

/// What opens the authorize address in a browser. In the app it is [`crate::browser::open`]; a test acts as the browser.
pub type OpenFn = dyn Fn(&str) -> Result<(), String> + Send + Sync;

/// A borrowed [`OpenFn`].
pub type Opener<'a> = &'a OpenFn;

/// Signs in with `issuer`, asking for `scope`, and waits at most `wait` for the browser to come back.
pub fn sign_in(issuer: &str, scope: &str, open: Opener<'_>, wait: Duration) -> Result<Signed, PublishError> {
    let web = Web::new();
    let (authorize, token_endpoint) = discover(&web, issuer)?;

    let listener = TcpListener::bind(("127.0.0.1", 0))
        .map_err(|_| PublishError::new("WebCraft couldn't listen on this computer for n3xu5 to send you back."))?;
    let port = listener.local_addr().map_err(|_| PublishError::new("WebCraft couldn't tell which port it listens on."))?.port();
    listener.set_nonblocking(true).map_err(|_| PublishError::new("WebCraft couldn't wait for n3xu5 to send you back."))?;
    let redirect = format!("http://127.0.0.1:{port}/callback");

    let verifier = Secret::new(random_b64(32)?);
    let state = Secret::new(random_b64(24)?);
    let challenge = b64(&Sha256::digest(verifier.expose().as_bytes()));

    let mut url = Url::parse(&authorize).map_err(|_| PublishError::new("n3xu5's sign-in address isn't one WebCraft can use."))?;
    url.query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("client_id", CLIENT_ID)
        .append_pair("redirect_uri", &redirect)
        .append_pair("scope", scope)
        .append_pair("state", state.expose())
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256");
    open(url.as_str()).map_err(PublishError::new)?;

    let code = Secret::new(wait_for_code(&listener, port, &state, wait)?);
    exchange(&web, &token_endpoint, &code, &verifier, &redirect)
}

/// Reads the issuer's discovery document: its authorize and token addresses, both on the issuer's own origin.
fn discover(web: &Web, issuer: &str) -> Result<(String, String), PublishError> {
    let base = Url::parse(issuer).map_err(|_| PublishError::new("The n3xu5 sign-in address isn't one WebCraft can use."))?;
    let at = format!("{}/.well-known/openid-configuration", issuer.trim_end_matches('/'));
    let reply = web.send(&Call {
        method: "GET",
        url: &at,
        headers: &[("Accept", "application/json".to_owned())],
        body: None,
        cap: MAX_ANSWER,
        doing: "reading n3xu5's sign-in settings",
        hidden: &[],
    })?;
    if reply.status != 200 {
        return Err(PublishError::new(format!(
            "n3xu5's sign-in server didn't give its settings (status {}). Check the sign-in address under Advanced.",
            reply.status
        )));
    }
    let doc: Value = serde_json::from_slice(&reply.body).unwrap_or(Value::Null);
    let endpoint = |key: &str| -> Result<String, PublishError> {
        let text = doc.get(key).and_then(Value::as_str).unwrap_or_default();
        let parsed = Url::parse(text).map_err(|_| PublishError::new("n3xu5's sign-in settings are missing an address WebCraft needs."))?;
        if parsed.origin() != base.origin() || !parsed.username().is_empty() || parsed.password().is_some() || parsed.fragment().is_some() {
            return Err(PublishError::new(
                "n3xu5's sign-in settings name an address that isn't on the sign-in server itself, so WebCraft won't use it.",
            ));
        }
        Ok(text.to_owned())
    };
    Ok((endpoint("authorization_endpoint")?, endpoint("token_endpoint")?))
}

/// Waits for the one request that carries this sign-in's `state`, answers it, and gives back its code.
fn wait_for_code(listener: &TcpListener, port: u16, state: &Secret, wait: Duration) -> Result<String, PublishError> {
    let started = Instant::now();
    let timed_out =
        || PublishError::new("n3xu5 didn't send you back to WebCraft within five minutes, so the sign-in stopped. Sign in again when you're ready.");
    loop {
        if started.elapsed() >= wait {
            return Err(timed_out());
        }
        let (mut stream, from) = match listener.accept() {
            Ok(pair) => pair,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(25));
                continue;
            }
            Err(_) => return Err(PublishError::new("WebCraft's wait for n3xu5 to send you back failed.")),
        };
        // Only this computer.
        if !from.ip().is_loopback() {
            continue;
        }
        let Some(request) = read_request(&mut stream, started, wait) else { continue };
        match judge(&request, port, state) {
            Judged::Refuse(status) => reply(&mut stream, status, "That isn't the sign-in WebCraft is waiting for."),
            Judged::Denied(why) => {
                reply(&mut stream, "200 OK", "n3xu5 didn't sign you in. You can close this tab and go back to WebCraft.");
                return Err(PublishError::clean("n3xu5 didn't sign you in: ", &why, &[state]));
            }
            Judged::Code(code) => {
                reply(&mut stream, "200 OK", "You can close this tab and go back to WebCraft.");
                return Ok(code);
            }
        }
    }
}

/// The request line and headers of one browser request, or `None` for something that isn't a request or came too slowly.
fn read_request(stream: &mut TcpStream, started: Instant, wait: Duration) -> Option<String> {
    let left = wait.saturating_sub(started.elapsed()).min(Duration::from_secs(5)).max(Duration::from_millis(1));
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(left)).ok()?;
    let mut data = Vec::new();
    let mut buffer = [0u8; 2048];
    while data.len() < MAX_REQUEST && !data.windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(n) => data.extend_from_slice(buffer.get(..n)?),
        }
    }
    String::from_utf8(data).ok()
}

enum Judged {
    /// Not for this sign-in: the status line to answer with, and the wait goes on.
    Refuse(&'static str),
    /// The right `state`, with an `error` instead of a code.
    Denied(String),
    Code(String),
}

/// Decides what one request is. The `state` must match, the path must be `/callback`, the method `GET`, and `Host` this listener's
/// own address (a page on another site can't make the browser deliver a code under another name).
fn judge(request: &str, port: u16, state: &Secret) -> Judged {
    let mut lines = request.split("\r\n");
    let first = lines.next().unwrap_or_default();
    let mut parts = first.split(' ');
    let (method, target) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
    if method != "GET" {
        return Judged::Refuse("405 Method Not Allowed");
    }
    let host_ok = lines
        .take_while(|l| !l.is_empty())
        .filter_map(|l| l.split_once(':'))
        .any(|(name, value)| name.trim().eq_ignore_ascii_case("host") && value.trim() == format!("127.0.0.1:{port}"));
    if !host_ok {
        return Judged::Refuse("400 Bad Request");
    }
    let Ok(parsed) = Url::parse(&format!("http://127.0.0.1:{port}{target}")) else { return Judged::Refuse("400 Bad Request") };
    if parsed.path() != "/callback" {
        return Judged::Refuse("404 Not Found");
    }
    let query: Vec<(String, String)> = parsed.query_pairs().map(|(k, v)| (k.into_owned(), v.into_owned())).collect();
    let get = |name: &str| query.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str());
    if get("state") != Some(state.expose()) {
        return Judged::Refuse("400 Bad Request");
    }
    if let Some(error) = get("error") {
        let said = get("error_description").unwrap_or(error);
        return Judged::Denied(said.to_owned());
    }
    match get("code") {
        Some(code) if !code.is_empty() && code.len() <= 2048 => Judged::Code(code.to_owned()),
        _ => Judged::Refuse("400 Bad Request"),
    }
}

/// Answers a browser request with a short plain page and closes.
fn reply(stream: &mut TcpStream, status: &str, text: &str) {
    let body = format!("<!doctype html><meta charset=\"utf-8\"><title>WebCraft</title><p>{text}</p>");
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'; style-src 'none'\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body.as_bytes());
    let _ = stream.flush();
}

/// Redeems the code with the verifier and no secret.
fn exchange(web: &Web, endpoint: &str, code: &Secret, verifier: &Secret, redirect: &str) -> Result<Signed, PublishError> {
    let form = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("grant_type", "authorization_code")
        .append_pair("code", code.expose())
        .append_pair("redirect_uri", redirect)
        .append_pair("client_id", CLIENT_ID)
        .append_pair("code_verifier", verifier.expose())
        .finish();
    let hidden = [code, verifier];
    let reply = web.send(&Call {
        method: "POST",
        url: endpoint,
        headers: &[("Content-Type", "application/x-www-form-urlencoded".to_owned()), ("Accept", "application/json".to_owned())],
        body: Some(form.as_bytes()),
        cap: MAX_ANSWER,
        doing: "signing in to n3xu5",
        hidden: &hidden,
    })?;
    let json: Value = serde_json::from_slice(&reply.body).unwrap_or(Value::Null);
    if reply.status != 200 {
        let said = json.get("error_description").and_then(Value::as_str).or_else(|| json.get("error").and_then(Value::as_str)).unwrap_or_default();
        let said = redact(said, &hidden);
        let said = if said.is_empty() { String::new() } else { format!(" It said: {said}") };
        return Err(PublishError::new(format!("n3xu5 wouldn't finish signing you in (status {}).{said}", reply.status)));
    }
    let token = json.get("access_token").and_then(Value::as_str).filter(|t| !t.is_empty() && t.len() <= 4096 && !t.chars().any(char::is_whitespace));
    let Some(token) = token else {
        return Err(PublishError::new("n3xu5's answer to the sign-in had no token WebCraft can use."));
    };
    if json.get("token_type").and_then(Value::as_str).is_some_and(|t| !t.eq_ignore_ascii_case("bearer")) {
        return Err(PublishError::new("n3xu5 gave a kind of token WebCraft doesn't use."));
    }
    let expires_in = json.get("expires_in").and_then(Value::as_u64).unwrap_or(3600).clamp(1, MAX_LIFETIME);
    let scope: String = json.get("scope").and_then(Value::as_str).unwrap_or_default().chars().filter(|c| !c.is_control()).take(512).collect();
    Ok(Signed { token: Secret::new(token), expires_in, scope })
}

/// The site a token's scope names (`site:12`), when it names exactly one.
pub fn site_of(scope: &str) -> Option<u64> {
    let mut found = None;
    for word in scope.split_whitespace() {
        if let Some(id) = word.strip_prefix("site:") {
            if id == "pick" {
                continue;
            }
            let n = id.parse::<u64>().ok().filter(|n| *n > 0 && *n <= webcraft_model::MAX_N3XU5_SITE)?;
            if found.replace(n).is_some() {
                return None;
            }
        }
    }
    found
}

fn b64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

fn random_b64(len: usize) -> Result<String, PublishError> {
    let mut raw = vec![0u8; len];
    getrandom::fill(&mut raw).map_err(|_| PublishError::new("This computer couldn't give WebCraft random numbers, so it can't sign in."))?;
    Ok(b64(&raw))
}
