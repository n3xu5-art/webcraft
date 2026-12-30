//! Sign-in in `serve` (WC-24b, `docs/design.md` §20.1): the paths under `/_webcraft/auth/`, the session cookie, the same-origin rule
//! and who may ask for what.
//!
//! - `sign-in?next=`: a plain page of links, one per provider, no script.
//! - `start/<id>?next=`: a new state, nonce and PKCE verifier kept server-side (only the state's hash), then a redirect to the provider.
//! - `callback/<id>`: the state is taken (once only), the code is exchanged and the ID token verified ([`crate::oidc`]), the person is
//!   made or found, a session is made, the cookie is set, and the person is sent to `next`.
//! - `sign-out` (POST): the session is deleted and the cookie cleared.
//!
//! **Cookie.** A random 256-bit id from `getrandom`, base64url; only its SHA-256 is stored. `__Host-webcraft-session`, HttpOnly,
//! Secure, SameSite=Lax, path `/`; on a loopback address over plain HTTP it is `webcraft-session` without Secure.
//!
//! **Same origin.** A request that changes something (any method but GET and HEAD) and carries the session cookie must say it comes from
//! this site: `Sec-Fetch-Site` is `same-origin` or `none`, or, when that header is missing, `Origin` is the site's public address.
//!
//! **Nothing about a person is logged or shown.** A refusal is a plain page in words that echo nothing that was sent.

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use axum::body::Body;
use axum::extract::Request;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::response::Response;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::Utc;
use openidconnect::url::{Host, Url};
use webcraft_model::{Access, Site};

use crate::app::{AppState, error, own_page, respond};
use crate::oidc::{Http, Oidc, Provider};
use crate::people::{self, Person};
use crate::store::DbFault;
use crate::{Env, ServeError};

/// Where every sign-in path is.
pub const PREFIX: &str = "/_webcraft/auth/";
/// The cookie on a site served over https.
const COOKIE_SECURE: &str = "__Host-webcraft-session";
/// The cookie on a loopback address over plain http, which is for designing.
const COOKIE_LOOPBACK: &str = "webcraft-session";
/// The cookie that ties a started sign-in to the browser that started it, on https and on loopback.
const SIGNIN_SECURE: &str = "__Host-webcraft-signin";
const SIGNIN_LOOPBACK: &str = "webcraft-signin";
/// How long that cookie lives, in seconds (the pending state's ten minutes).
const SIGNIN_SECONDS: u64 = 600;
/// The length of a session id, a state, and a PKCE verifier as base64url of 32 bytes.
const TOKEN_CHARS: usize = 43;

/// Everything sign-in needs, built at start.
pub struct Auth {
    pub oidc: Oidc,
    /// The site's local accounts (WC-25d, `docs/design.md` §21.3), when it offers them.
    pub local: Option<Arc<crate::local::Local>>,
    /// The site's public address as a browser writes it in `Origin`: `https://example.org`, no path and no trailing slash.
    origin: String,
    secure: bool,
    cookie: &'static str,
    signin_cookie: &'static str,
}

/// What the public address is and whether the cookie is Secure, from `--public-url` or from the address listened on.
///
/// A public address is `https://…`, or `http://…` on a loopback host (`localhost`, `127.x.x.x`, `::1`). It is only an origin: no user
/// info, path, query or fragment. Without one, a loopback listen address stands for itself and anything else is refused.
pub fn public_origin(public_url: Option<&str>, listen: SocketAddr) -> Result<(String, bool), ServeError> {
    let Some(text) = public_url else {
        if listen.ip().is_loopback() {
            return Ok((format!("http://{listen}"), false));
        }
        return Err(ServeError::new(format!(
            "sign-in needs --public-url https://… (the address people reach this site at): {listen} isn't a loopback address, so there is nothing to assume"
        )));
    };
    let url = Url::parse(text).map_err(|_| ServeError::new("--public-url isn't an address; write it like https://example.org"))?;
    let plain = || ServeError::new("--public-url is only the site's address, like https://example.org: no user info, path, query or fragment");
    if !url.username().is_empty() || url.password().is_some() || url.query().is_some() || url.fragment().is_some() || url.path() != "/" {
        return Err(plain());
    }
    let loopback = match url.host() {
        Some(Host::Domain(d)) => d.eq_ignore_ascii_case("localhost"),
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        None => return Err(plain()),
    };
    match url.scheme() {
        "https" => Ok((url.origin().ascii_serialization(), true)),
        "http" if loopback => Ok((url.origin().ascii_serialization(), false)),
        _ => Err(ServeError::new(
            "--public-url must be https://…: sign-in over plain http is only allowed on a loopback address like http://127.0.0.1:8080",
        )),
    }
}

/// Finds every provider of the site. Every variable is checked before any provider is asked for anything.
pub async fn setup(
    site: &Site,
    origin: String,
    secure: bool,
    env: Env,
    rewrite: Vec<(String, String)>,
    limits: &crate::Limits,
) -> Result<Auth, ServeError> {
    let get = |name: &str| env(name);
    let mut credentials = Vec::new();
    // Local accounts need no credentials and no discovery: they are this site's own.
    let remote: Vec<_> = site.backend.auth.iter().filter(|p| !p.is_local()).cloned().collect();
    for declared in &remote {
        credentials.push(Provider::credentials(declared, &get)?);
    }
    let http = Arc::new(Http::new(rewrite)?.answering(limits.answer_bytes));
    let mut providers = Vec::new();
    for (declared, creds) in remote.into_iter().zip(credentials) {
        let redirect = format!("{origin}{PREFIX}callback/{}", declared.id);
        let client = http.clone();
        let found = tokio::task::spawn_blocking(move || Provider::discover(&declared, creds, &redirect, &client))
            .await
            .map_err(|_| ServeError::new("finding a sign-in provider failed"))??;
        providers.push(Arc::new(found));
    }
    let auth_list = site.backend.auth.clone();
    let local_limits = limits.clone();
    let local = tokio::task::spawn_blocking(move || crate::local::Local::new(&auth_list, &local_limits))
        .await
        .map_err(|_| ServeError::new("local accounts couldn't be set up"))?
        .map_err(|e| ServeError::new(format!("local accounts couldn't be set up: {e}")))?
        .map(Arc::new);
    Ok(Auth {
        oidc: Oidc { providers, http },
        local,
        origin,
        secure,
        cookie: if secure { COOKIE_SECURE } else { COOKIE_LOOPBACK },
        signin_cookie: if secure { SIGNIN_SECURE } else { SIGNIN_LOOPBACK },
    })
}

/// Gives each owner every role of the site that one person may have now when they have signed in before, and otherwise keeps them pending until they do.
pub async fn set_owners(auth: &Auth, db: &crate::store::Db, site: &webcraft_model::Backend, owners: &[crate::Owner]) -> Result<(), ServeError> {
    let broken = |_| ServeError::new("the database couldn't keep an owner");
    for owner in owners {
        let Some(provider) = auth.oidc.provider(&owner.provider) else {
            if auth.local.as_ref().is_some_and(|l| l.id == owner.provider) {
                return Err(ServeError::new("--owner can't name a local account: make it, then give it roles with webcraft-cli people grant"));
            }
            return Err(ServeError::new("--owner names a provider this site doesn't have"));
        };
        let id = people::person_id(&provider.issuer, &owner.sub);
        if people::person_exists(db.pool(), &id).await.map_err(broken)? {
            people::grant_all(db.pool(), &id, &site.roles, site).await.map_err(broken)?;
        } else {
            people::owner_add(db.pool(), &owner.provider, &owner.sub).await.map_err(broken)?;
        }
    }
    Ok(())
}

/// `next` as a path on this site, or `/`. It must start with `/` and not `//`, have no backslash, and nothing a browser strips or
/// reads as another character (a control character or a space: a tab or a newline in `//evil.test` would make it one). Anything else
/// is `/`.
pub fn safe_next(next: Option<&str>, limits: &crate::Limits) -> String {
    match next {
        Some(n) if n.len() <= crate::Limits::count(limits.sign_in_param_chars) && webcraft_export::fill::path_on_site(n) => n.to_owned(),
        _ => "/".to_owned(),
    }
}

fn token_ok(token: &str) -> bool {
    token.len() == TOKEN_CHARS && token.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// 32 random bytes as 43 base64url characters.
pub(crate) fn random_token() -> Result<String, ()> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| ())?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

/// Where a person signs in before they go to `next`: the site's own page for it (WC-36), else `/_webcraft/auth/sign-in`.
pub(crate) fn sign_in_address(st: &AppState, next: &str) -> String {
    let own = st.data.places.address(webcraft_model::ServedPart::SignIn, next);
    own.unwrap_or_else(|| format!("{PREFIX}sign-in?next={}", crate::parts::encoded(next)))
}

/// A `303 See Other` to `to`, never cached (sign-in and local accounts both answer with it).
pub(crate) fn redirect(to: &str) -> Response {
    let mut r = respond(StatusCode::SEE_OTHER, "text/plain; charset=utf-8", Body::empty());
    if let Ok(v) = HeaderValue::try_from(to) {
        r.headers_mut().insert(header::LOCATION, v);
    }
    r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

/// What the gate on a page or a flow decided.
pub enum Gate {
    /// Go on, as this person (`None` when the access is `anyone`).
    Open(Option<Person>),
    /// Nobody is signed in.
    SignIn,
    /// Someone is, and may not.
    Forbidden,
    /// The database couldn't be asked.
    Unavailable,
}

impl Auth {
    fn token(&self, headers: &HeaderMap) -> Option<String> {
        self.cookie_named(headers, self.cookie)
    }

    fn cookie_named(&self, headers: &HeaderMap, wanted: &str) -> Option<String> {
        for value in headers.get_all(header::COOKIE) {
            let Ok(text) = value.to_str() else { continue };
            for part in text.split(';') {
                if let Some((name, value)) = part.trim().split_once('=')
                    && name == wanted
                    && token_ok(value)
                {
                    return Some(value.to_owned());
                }
            }
        }
        None
    }

    /// The session cookie's value, when it is well formed.
    pub fn session_token(&self, headers: &HeaderMap) -> Option<String> {
        self.token(headers)
    }

    /// The sign-in cookie's value, when it is well formed: what a local account's form must carry back.
    pub fn signin_token(&self, headers: &HeaderMap) -> Option<String> {
        self.cookie_named(headers, self.signin_cookie)
    }

    pub fn signin_cookie_value(&self, token: &str) -> HeaderValue {
        self.cookie_value(self.signin_cookie, token, SIGNIN_SECONDS)
    }

    pub fn signin_cookie_clear(&self) -> HeaderValue {
        self.cookie_value(self.signin_cookie, "", 0)
    }

    pub fn session_cookie_value(&self, token: &str) -> HeaderValue {
        self.cookie_value(self.cookie, token, people::SESSION_SECONDS.unsigned_abs())
    }

    /// Whether the request carries the session cookie at all (it may not be a good one).
    pub fn has_cookie(&self, headers: &HeaderMap) -> bool {
        headers
            .get_all(header::COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .any(|t| t.split(';').any(|p| p.trim().split_once('=').is_some_and(|(n, _)| n == self.cookie)))
    }

    /// The person signed in, when the request has a session that hasn't ended.
    pub async fn person(&self, st: &AppState, headers: &HeaderMap) -> Result<Option<Person>, DbFault> {
        let (Some(token), Some(db)) = (self.token(headers), st.db.as_ref()) else { return Ok(None) };
        let mut person = people::session_lookup(db, &people::hash_token(&token), Utc::now().timestamp()).await?;
        if let Some(p) = &mut person {
            p.roles = st.site.backend.roles_held(&p.roles);
        }
        Ok(person)
    }

    /// Whether a person with `access` is let in. The answer is the same for every page or flow someone may not have.
    pub async fn gate(&self, st: &AppState, headers: &HeaderMap, access: &Access) -> Gate {
        if access.is_anyone() {
            return Gate::Open(None);
        }
        let person = match self.person(st, headers).await {
            Ok(Some(p)) => p,
            Ok(None) => return Gate::SignIn,
            Err(_) => return Gate::Unavailable,
        };
        match access {
            Access::Role { name } if !person.roles.iter().any(|r| r == name) => Gate::Forbidden,
            _ => Gate::Open(Some(person)),
        }
    }

    /// Whether a request that changes something comes from this site (see the module's note).
    pub fn same_origin(&self, headers: &HeaderMap) -> bool {
        match headers.get("sec-fetch-site").and_then(|v| v.to_str().ok()) {
            Some(site) => site == "same-origin" || site == "none",
            None => headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()).is_some_and(|o| o == self.origin),
        }
    }

    fn cookie_value(&self, name: &str, value: &str, max_age: u64) -> HeaderValue {
        let secure = if self.secure { "; Secure" } else { "" };
        HeaderValue::try_from(format!("{name}={value}; Path=/; Max-Age={max_age}; HttpOnly; SameSite=Lax{secure}"))
            .unwrap_or_else(|_| HeaderValue::from_static(""))
    }

    /// The counters of every provider, for the status: `(id, sign-ins, refused)`.
    pub fn counts(&self) -> Vec<(String, u64, u64)> {
        let mut out: Vec<(String, u64, u64)> =
            self.oidc.providers.iter().map(|p| (p.id.clone(), p.sign_ins.load(Ordering::Relaxed), p.refused.load(Ordering::Relaxed))).collect();
        if let Some(l) = &self.local {
            out.push((l.id.clone(), l.sign_ins.load(Ordering::Relaxed), l.failures.load(Ordering::Relaxed)));
        }
        out
    }
}

/// The answer to a page or a form for someone who may not have it: a page that signs them in and brings them back, or a plain 403.
pub fn turn_away(st: &AppState, gate: &Gate, json: bool, next: &str) -> Response {
    match gate {
        Gate::SignIn if json => error(true, StatusCode::UNAUTHORIZED, "Sign in", None, "Sign in first."),
        Gate::SignIn => redirect(&sign_in_address(st, next)),
        Gate::Forbidden => error(json, StatusCode::FORBIDDEN, "Not for you", None, "You can't use this."),
        Gate::Unavailable => error(json, StatusCode::SERVICE_UNAVAILABLE, "Try again", None, "The site is busy. Please try again in a moment."),
        Gate::Open(_) => error(json, StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong", None, "Something went wrong on our side."),
    }
}

/// The refusal of a request that changes something and doesn't come from this site.
pub fn cross_site(json: bool) -> Response {
    error(json, StatusCode::FORBIDDEN, "That didn't come from this site", None, "This request didn't come from this site, so it wasn't done.")
}

fn plain(status: StatusCode, title: &str, why: &str) -> Response {
    error(false, status, title, None, why)
}

/// The sign-in paths. `rest` is what follows `/_webcraft/auth/`.
pub async fn handle(st: &Arc<AppState>, auth: &Auth, peer: crate::rate::Peer, req: Request) -> Response {
    let method = req.method().clone();
    let path = req.uri().path().to_owned();
    let rest = path.strip_prefix(PREFIX).unwrap_or_default();
    let (name, id) = rest.split_once('/').map_or((rest, ""), |(a, b)| (a, b));
    let query: Vec<(String, String)> = form_urlencoded::parse(req.uri().query().unwrap_or("").as_bytes())
        .take(crate::Limits::count(st.limits.request_fields))
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    let param = |key: &str| query.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str());
    let reads = method == Method::GET || method == Method::HEAD;
    if name == "local" {
        return match &auth.local {
            Some(local) if !id.contains('/') => {
                let (local, id) = (local.clone(), id.to_owned());
                crate::local::handle(st, auth, &local, peer, req, &id).await
            }
            _ => plain(StatusCode::NOT_FOUND, "Not found", "There is nothing at this address."),
        };
    }
    if id.contains('/') {
        return plain(StatusCode::NOT_FOUND, "Not found", "There is nothing at this address.");
    }
    match (name, id) {
        ("sessions", "") if reads || method == Method::POST => {
            let next = safe_next(param("next"), &st.limits);
            crate::sessions::handle(st, auth, peer, req, &next).await
        }
        ("sign-in", "") if reads => sign_in_page(st, auth, param("next")),
        ("start", id) if method == Method::GET => start(st, auth, id, peer, param("next")).await,
        ("callback", id) if method == Method::GET => callback(st, auth, id, peer, &query, req.headers()).await,
        ("sign-out", "") if method == Method::POST => sign_out(st, auth, peer, req.headers()).await,
        ("sign-in", "") | ("start", _) | ("callback", _) | ("sign-out", "") | ("sessions", "") => {
            let mut r = plain(StatusCode::METHOD_NOT_ALLOWED, "That can't be done here", "This address doesn't take that kind of request.");
            r.headers_mut().insert(
                header::ALLOW,
                HeaderValue::from_static(match name {
                    "sign-out" => "POST",
                    "sessions" => "GET, HEAD, POST",
                    _ => "GET, HEAD",
                }),
            );
            r
        }
        _ => plain(StatusCode::NOT_FOUND, "Not found", "There is nothing at this address."),
    }
}

fn sign_in_page(st: &AppState, auth: &Auth, next: Option<&str>) -> Response {
    let next = safe_next(next, &st.limits);
    if let Some(own) = st.data.places.address(webcraft_model::ServedPart::SignIn, &next) {
        return redirect(&own);
    }
    let encoded: String = form_urlencoded::byte_serialize(next.as_bytes()).collect();
    let mut links = String::new();
    if let Some(local) = &auth.local {
        let label = craft_html::escape(&local.label);
        links.push_str(&format!("<li><a href=\"{PREFIX}local/sign-in?next={encoded}\">{label}</a></li>\n"));
    }
    for p in &auth.oidc.providers {
        let label = craft_html::escape(&p.label);
        let id = craft_html::escape(&p.id);
        links.push_str(&format!("<li><a href=\"{PREFIX}start/{id}?next={encoded}\">{label}</a></li>\n"));
    }
    let main = format!("<ul>\n{links}</ul>\n<p><a href=\"/\">Back to the site</a></p>\n");
    let body = own_page(&st.site.lang, st.files.has("/style.css"), "Sign in", &main);
    let mut r = respond(StatusCode::OK, "text/html; charset=utf-8", body);
    r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

async fn start(st: &Arc<AppState>, auth: &Auth, id: &str, peer: crate::rate::Peer, next: Option<&str>) -> Response {
    let Some(provider) = auth.oidc.provider(id) else {
        return plain(StatusCode::NOT_FOUND, "Not found", "There is no such way to sign in here.");
    };
    if !st.limiter.allow(peer, std::time::Instant::now()) {
        return plain(StatusCode::TOO_MANY_REQUESTS, "Slow down", "Too many requests from here. Wait a moment and try again.");
    }
    let (Some(db), Ok(state), Ok(nonce), Ok(verifier), Ok(browser)) =
        (st.db.as_ref(), random_token(), random_token(), random_token(), random_token())
    else {
        st.log("sign-in: it couldn't be started");
        return plain(StatusCode::SERVICE_UNAVAILABLE, "Try again", "Signing in isn't available just now. Please try again in a moment.");
    };
    let next = safe_next(next, &st.limits);
    if people::pending_add(
        db,
        &people::NewPending {
            state_hash: &people::hash_token(&state),
            browser_hash: &people::hash_token(&browser),
            provider: &provider.id,
            nonce: &nonce,
            verifier: &verifier,
            next: &next,
        },
        Utc::now().timestamp(),
    )
    .await
    .is_err()
    {
        st.log("sign-in: the database couldn't keep a started sign-in");
        return plain(StatusCode::SERVICE_UNAVAILABLE, "Try again", "Signing in isn't available just now. Please try again in a moment.");
    }
    // The sign-in belongs to this browser: only a callback that brings this cookie back can finish it.
    let mut r = redirect(provider.authorize_url(&state, &nonce, &verifier).as_str());
    r.headers_mut().append(header::SET_COOKIE, auth.cookie_value(auth.signin_cookie, &browser, SIGNIN_SECONDS));
    r
}

/// A callback that can't be finished: counted for the provider, logged as a word, and answered in words.
fn refuse(st: &AppState, provider: &Provider, status: StatusCode, word: &str, why: &str) -> Response {
    provider.refused.fetch_add(1, Ordering::Relaxed);
    st.log(&format!("sign-in with {}: refused: {word}", provider.id));
    plain(status, "That sign-in wasn't completed", why)
}

async fn callback(st: &Arc<AppState>, auth: &Auth, id: &str, peer: crate::rate::Peer, query: &[(String, String)], headers: &HeaderMap) -> Response {
    let Some(provider) = auth.oidc.provider(id).cloned() else {
        return plain(StatusCode::NOT_FOUND, "Not found", "There is no such way to sign in here.");
    };
    if !st.limiter.allow(peer, std::time::Instant::now()) {
        return plain(StatusCode::TOO_MANY_REQUESTS, "Slow down", "Too many requests from here. Wait a moment and try again.");
    }
    let get = |key: &str| query.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str());
    let again = "Go back to the site and sign in again.";
    let (Some(db), Some(state)) = (st.db.as_ref(), get("state").filter(|s| token_ok(s))) else {
        return refuse(
            st,
            &provider,
            StatusCode::BAD_REQUEST,
            "the state was missing or malformed",
            &format!("This isn't a sign-in this site started. {again}"),
        );
    };
    let Some(browser) = auth.cookie_named(headers, auth.signin_cookie) else {
        return refuse(
            st,
            &provider,
            StatusCode::BAD_REQUEST,
            "the sign-in was not started in this browser",
            &format!("This sign-in was started in another browser. {again}"),
        );
    };
    let now = Utc::now().timestamp();
    // The state is taken before anything else is looked at, so a link that goes wrong is spent.
    let pending = match people::pending_take(db, &people::hash_token(state), &people::hash_token(&browser), &provider.id, now).await {
        Ok(Some(p)) => p,
        Ok(None) => {
            return refuse(
                st,
                &provider,
                StatusCode::BAD_REQUEST,
                "the state was unknown, used, or too old",
                &format!("This sign-in has expired, was already used, or was started in another browser. {again}"),
            );
        }
        Err(_) => {
            st.log("sign-in: the database couldn't be read");
            return plain(StatusCode::SERVICE_UNAVAILABLE, "Try again", "Signing in isn't available just now. Please try again in a moment.");
        }
    };
    if get("error").is_some() {
        return refuse(
            st,
            &provider,
            StatusCode::BAD_REQUEST,
            "the provider reported an error",
            &format!("The provider didn't sign you in. {again}"),
        );
    }
    let Some(code) = get("code").filter(|c| !c.is_empty() && c.len() <= crate::Limits::count(st.limits.sign_in_param_chars)) else {
        return refuse(
            st,
            &provider,
            StatusCode::BAD_REQUEST,
            "there was no code",
            &format!("The provider sent nothing to sign you in with. {again}"),
        );
    };
    let (http, worker, code_text, verifier, nonce) = (auth.oidc.http.clone(), provider.clone(), code.to_owned(), pending.verifier, pending.nonce);
    let identity = match tokio::task::spawn_blocking(move || worker.complete(&http, &code_text, &verifier, &nonce)).await {
        Ok(Ok(identity)) => identity,
        Ok(Err(fault)) => {
            let status = if fault == crate::oidc::Fault::Unreachable { StatusCode::BAD_GATEWAY } else { StatusCode::BAD_REQUEST };
            return refuse(st, &provider, status, fault.word(), &format!("The provider's answer wasn't accepted. {again}"));
        }
        Err(_) => return plain(StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong", "Something went wrong on our side."),
    };
    let person = people::person_id(&provider.issuer, &identity.sub);
    let Ok(session) = random_token() else {
        st.log("sign-in: no random bytes");
        return plain(StatusCode::SERVICE_UNAVAILABLE, "Try again", "Signing in isn't available just now. Please try again in a moment.");
    };
    let saved = async {
        people::person_upsert(db, &person, &provider.issuer, &identity.sub, identity.name.as_deref(), &provider.id, now).await?;
        // An owner named by `--owner` who hadn't signed in yet gets every role now.
        people::owner_apply(db, &provider.id, &identity.sub, &person, &st.site.backend).await?;
        let before = auth.token(headers).map(|t| people::hash_token(&t));
        let most = st.limits.sign_in_sessions;
        people::session_create(db, &people::hash_token(&session), &person, &provider.id, before.as_deref(), most, now).await
    };
    if saved.await.is_err() {
        st.log("sign-in: the database couldn't keep a person");
        return plain(StatusCode::SERVICE_UNAVAILABLE, "Try again", "Signing in isn't available just now. Please try again in a moment.");
    }
    provider.sign_ins.fetch_add(1, Ordering::Relaxed);
    let mut r = redirect(&safe_next(Some(&pending.next), &st.limits));
    r.headers_mut().append(header::SET_COOKIE, auth.cookie_value(auth.cookie, &session, people::SESSION_SECONDS.unsigned_abs()));
    r.headers_mut().append(header::SET_COOKIE, auth.cookie_value(auth.signin_cookie, "", 0));
    r
}

async fn sign_out(st: &Arc<AppState>, auth: &Auth, peer: crate::rate::Peer, headers: &HeaderMap) -> Response {
    if !st.limiter.allow(peer, std::time::Instant::now()) {
        return plain(StatusCode::TOO_MANY_REQUESTS, "Slow down", "Too many requests from here. Wait a moment and try again.");
    }
    if auth.has_cookie(headers) && !auth.same_origin(headers) {
        return cross_site(false);
    }
    if let (Some(token), Some(db)) = (auth.token(headers), st.db.as_ref())
        && people::session_delete(db, &people::hash_token(&token)).await.is_err()
    {
        st.log("sign-in: the database couldn't end a session");
        return plain(StatusCode::SERVICE_UNAVAILABLE, "Try again", "Signing out isn't available just now. Please try again in a moment.");
    }
    let mut r = redirect("/");
    r.headers_mut().append(header::SET_COOKIE, auth.cookie_value(auth.cookie, "", 0));
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_is_a_path_on_this_site_or_slash() {
        for bad in ["//evil.test", "https://evil.test", "/\\evil.test", "javascript:alert(1)", "evil", "", "/\t/evil.test", "/a\nb", "/a b", "/\\"] {
            assert_eq!(safe_next(Some(bad), &crate::Limits::default()), "/", "{bad:?}");
        }
        assert_eq!(safe_next(None, &crate::Limits::default()), "/");
        assert_eq!(safe_next(Some("/members?x=1"), &crate::Limits::default()), "/members?x=1");
        assert_eq!(safe_next(Some("/a/b.html"), &crate::Limits::default()), "/a/b.html");
        assert_eq!(safe_next(Some(&format!("/{}", "a".repeat(3000))), &crate::Limits::default()), "/");
    }

    fn listen(text: &str) -> SocketAddr {
        text.parse().unwrap_or_else(|_| SocketAddr::from(([0, 0, 0, 0], 0)))
    }

    #[test]
    fn the_public_address_is_https_or_loopback() {
        assert_eq!(public_origin(None, listen("127.0.0.1:8080")).ok(), Some(("http://127.0.0.1:8080".to_owned(), false)));
        assert_eq!(public_origin(None, listen("[::1]:8080")).ok(), Some(("http://[::1]:8080".to_owned(), false)));
        assert!(public_origin(None, listen("0.0.0.0:8080")).is_err());
        assert_eq!(public_origin(Some("https://example.org"), listen("0.0.0.0:8080")).ok(), Some(("https://example.org".to_owned(), true)));
        assert_eq!(
            public_origin(Some("https://example.org:8443/"), listen("0.0.0.0:8080")).ok(),
            Some(("https://example.org:8443".to_owned(), true))
        );
        assert_eq!(public_origin(Some("http://localhost:3000"), listen("127.0.0.1:3000")).ok(), Some(("http://localhost:3000".to_owned(), false)));
        for bad in [
            "http://example.org",
            "http://192.0.2.1:8080",
            "ftp://example.org",
            "https://example.org/path",
            "https://u@example.org",
            "https://example.org?x=1",
            "example.org",
            "https://",
        ] {
            assert!(public_origin(Some(bad), listen("127.0.0.1:1")).is_err(), "{bad}");
        }
    }
}
