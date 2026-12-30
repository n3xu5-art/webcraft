//! The server's one handler: a request is a flow's trigger, or a file of the site, or nothing.
//!
//! **Order of work for a flow request**, so a hostile one costs as little as possible: the route is found by method and path (a
//! path the site doesn't know is a 404 before anything is read); a post is counted against its address's budget (429); a body
//! over the operator's `requests.body_bytes` (`limits.toml`) is refused from its declared length before any of it is read (413), and what is read is bounded again; the
//! body is read into the trigger's fields and every field is judged by its kind (400, naming the field, never repeating what was
//! sent); only then does the first node run. The answer is built from what the flow said, and every answer carries the page
//! policy, `nosniff` and no referrer.
//!
//! Logs: one line when something goes wrong, naming the flow and node (ids from the site file) and what went wrong in a few
//! words. No request value, no path of a request, no address, no circuit id.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use axum::body::{Body, Bytes, to_bytes};
use axum::extract::{ConnectInfo, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::response::Response;
use chrono::Utc;
use webcraft_model::{Access, Field, FieldKind, Flow, Site, Trigger, forms_naming, request_fields};

use crate::auth::{self, Auth, Gate};
use crate::canary::Clock;
use crate::canary::{Canary, Which};
use crate::files::Files;
use crate::flow::{Answer, Here, Message, Run, Stop};
use crate::parts::Visit;
use crate::pictures::{self, Pictures, Wrong};
use crate::rate::{Limiter, Peer};
use crate::status::{STATUS_PATH, Status};
use crate::store::Db;
use crate::value::{MAX_PAIRS, Refusal, expect, from_json, from_pairs, missing, wrong};
use crate::{Log, ServeError};

/// n3xu5's page policy, as `webcraft-rate`'s `PAGE_CSP` has it (copied from n3xu5-rs `crates/site/src/headers.rs` on 2026-11-30;
/// when that changes it is copied again). A site served here is held to what a site on n3xu5 is held to: no inline script, no other
/// origin, forms post to the site itself. Each video the site embeds adds its own `frame-src` (`webcraft_export::video`).
pub const PAGE_CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'";

/// What a path and method trigger.
struct Route {
    method: Method,
    flow: usize,
}

/// The folder of messages `Notify` writes.
pub struct Outbox {
    dir: PathBuf,
    count: AtomicUsize,
    /// The most messages it holds (`outbox.messages`); past it a `Notify` fails rather than fill the disk.
    most: usize,
}

impl Outbox {
    pub fn open(dir: PathBuf) -> Result<Self, ServeError> {
        std::fs::create_dir_all(&dir).map_err(|e| ServeError::new(format!("{}: {e}", dir.display())))?;
        let count = std::fs::read_dir(&dir).map(|d| d.count()).map_err(|e| ServeError::new(format!("{}: {e}", dir.display())))?;
        Ok(Self { dir, count: AtomicUsize::new(count), most: crate::Limits::count(crate::Limits::default().outbox_messages) })
    }

    /// Holds at most `most` messages (`outbox.messages` in `limits.toml`; `None` is no limit).
    pub fn holding(mut self, most: crate::limits::Most) -> Self {
        self.most = crate::Limits::count(most);
        self
    }

    /// The most messages it holds, `None` for no limit, for status.
    pub fn most(&self) -> Option<usize> {
        (self.most != usize::MAX).then_some(self.most)
    }

    /// Writes one message as a file of its own, whole or not at all, never over another. The text is the subject and the
    /// message; no address is in it, because none is in the site file (real mail is a later slice).
    fn write(&self, flow: &str, message: &Message) -> Result<String, &'static str> {
        let now = Utc::now();
        self.write_text(&format!("Subject: {}\nDate: {}\nFlow: {flow}\n\n{}\n", message.subject, now.to_rfc3339(), message.body))
    }

    /// Writes an alert (WC-22e2) as a message of its own, for the operator's mail program; it counts against the outbox's limit like
    /// any message.
    pub(crate) fn write_alert(&self, site: &str, text: &str) -> Result<String, &'static str> {
        let now = Utc::now();
        // 989 characters: a mail line is at most 998 (RFC 5322 §2.1.1), less "Subject: ". It was 120, for taste.
        let subject: String = format!("{site}: {text}").chars().filter(|c| !c.is_control()).take(989).collect();
        self.write_text(&format!("Subject: {subject}\nDate: {}\nAlert: {site}\n\n{text}\n", now.to_rfc3339()))
    }

    fn write_text(&self, text: &str) -> Result<String, &'static str> {
        if self.count.load(Ordering::Relaxed) >= self.most {
            return Err("the outbox is full");
        }
        let now = Utc::now();
        for _ in 0..4 {
            let mut random = [0u8; 4];
            getrandom::fill(&mut random).map_err(|_| "no random bytes")?;
            let tag: String = random.iter().map(|b| format!("{b:02x}")).collect();
            let name = format!("{}-{tag}.txt", now.format("%Y%m%dT%H%M%SZ"));
            match craft_atomic::write_new(&self.dir.join(&name), text.as_bytes()) {
                Ok(()) => {
                    self.count.fetch_add(1, Ordering::Relaxed);
                    return Ok(name);
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(_) => return Err("the file couldn't be written"),
            }
        }
        Err("no free file name")
    }
}

/// Everything a request needs, built once.
pub struct AppState {
    pub site: Site,
    /// The operator's limits (`limits.toml`, design §38).
    pub limits: Arc<crate::Limits>,
    pub files: Files,
    /// The database of the front service (`crate::store::front_service`): the whole site's when it lists no services. It also holds
    /// the people and sessions of sign-in. The other services' databases are in `others`; [`AppState::db_of`] finds either.
    pub db: Option<Db>,
    pub others: BTreeMap<String, Db>,
    front_service: String,
    /// The dispatcher of each service that has an outbox, to wake after a flow that sent commits (WC-26b).
    pub wakes: BTreeMap<String, Arc<tokio::sync::Notify>>,
    /// Flows that may run from messages at once, by service.
    pub slots: Arc<BTreeMap<String, Arc<tokio::sync::Semaphore>>>,
    /// Where the time comes from (seconds since 1970): the outbox's `created` and `next_try`.
    pub clock: Clock,
    /// For tests (`crate::messages::Seams`); inert in the command line.
    pub seams: crate::messages::Seams,
    /// The fields of each flow's trigger, by flow index.
    fields: Vec<Vec<Field>>,
    routes: HashMap<String, Vec<Route>>,
    pub limiter: Limiter,
    outbox: Outbox,
    pub status: Status,
    log: Log,
    csp: HeaderValue,
    /// The policy of each page whose island scripts may run (#85b), by its file name; every other answer has `csp`.
    page_csp: HashMap<String, HeaderValue>,
    /// Whether the site holds itself to the onion profile: it is then served only with `--onion` (WC-25b), and its answers carry two
    /// more headers.
    onion: bool,
    /// Sign-in, when the site has providers (WC-24b).
    pub auth: Option<Auth>,
    /// Who may read each page, by its file name (`members.html`), for the pages that aren't for anyone.
    page_access: HashMap<String, Access>,
    /// The pages that show data (WC-28b): drawn per request, never served from the table of files.
    pub data: crate::render::DataPages,
    /// The operator's signed canary and mirrors list (WC-25c).
    pub canary: Arc<Canary>,
    /// The operator's keys that `Seal` nodes encrypt to (WC-35a).
    pub sealing: Arc<crate::sealing::Sealing>,
    /// The one service this process runs (`serve --service`, WC-26c); `None` when it runs them all.
    pub service: Option<String>,
    /// The key, the peers and the HTTP client of a service run apart (WC-26c).
    pub cluster: Option<crate::peers::Cluster>,
    /// Who may send a picture now (WC-48).
    pub desk: crate::pictures::Desk,
    /// What each alert channel has sent (WC-22e2), for status.
    pub alerts: Arc<crate::channels::AlertCounts>,
}

impl AppState {
    #[allow(clippy::too_many_arguments)] // one argument for each thing a server is built from
    pub fn new(
        site: Site,
        files: Files,
        db: Option<Db>,
        limiter: Limiter,
        outbox: Outbox,
        log: Log,
        canary: Arc<Canary>,
        sealing: Arc<crate::sealing::Sealing>,
        service: Option<String>,
    ) -> Result<Self, ServeError> {
        let mut fields = Vec::new();
        let mut routes: HashMap<String, Vec<Route>> = HashMap::new();
        let mut add = |path: &str, method: Method, flow: usize| -> Result<(), ServeError> {
            let list = routes.entry(path.to_owned()).or_default();
            if list.iter().any(|r| r.method == method && r.flow != flow) {
                return Err(ServeError::new(format!("two flows are triggered by {method} {path}")));
            }
            if !list.iter().any(|r| r.method == method) {
                list.push(Route { method, flow });
            }
            Ok(())
        };
        for (i, flow) in site.backend.flows.iter().enumerate() {
            fields.push(request_fields(&site, flow).map_err(ServeError::new)?);
            // A service run apart answers only its own flows' requests.
            if let Some(local) = &service
                && site.backend.service_of_flow(&flow.id).unwrap_or(webcraft_model::SITE_SERVICE) != local
            {
                continue;
            }
            match &flow.trigger {
                Trigger::Request { method, path, .. } => {
                    let method = match method {
                        webcraft_model::Method::Get => Method::GET,
                        webcraft_model::Method::Post => Method::POST,
                        webcraft_model::Method::Put => Method::PUT,
                        webcraft_model::Method::Delete => Method::DELETE,
                    };
                    add(path, method, i)?;
                }
                Trigger::Form => {
                    let mut any = false;
                    for form in forms_naming(&site, &flow.id) {
                        if let webcraft_model::Tag::Form { action, .. } = &form.tag
                            && !action.is_empty()
                        {
                            add(action, Method::POST, i)?;
                            any = true;
                        }
                    }
                    if !any {
                        log(&format!("the flow {} has no form with an action to post to", flow.id));
                    }
                }
                // A message is taken by the dispatcher of the service that sends it (WC-26b, `crate::messages`), and a scheduled flow is
                // run by its service's runner (WC-32, `crate::schedules`).
                Trigger::Message { .. } | Trigger::Schedule { .. } => {}
            }
        }
        // The onion profile (WC-25a) sends the policy it writes into each page, so a header and a meta say the same thing.
        let mut csp = if site.profile == webcraft_model::Profile::Onion { webcraft_model::ONION_CSP } else { PAGE_CSP }.to_owned();
        let extra = webcraft_export::video::csp_line(&webcraft_export::video::third_party(&site));
        if !extra.is_empty() {
            csp.push_str("; ");
            csp.push_str(&extra);
        }
        let islands = crate::islands::policy(&site, &csp)?;
        for line in &islands.lines {
            log(line);
        }
        let csp = HeaderValue::try_from(csp).map_err(|_| ServeError::new("the page policy isn't a header"))?;
        let data = crate::render::DataPages::new(&site)?;
        if data.months_fell_back() {
            log(&format!("the site's language {:?} has no month names of its own here, so month headings are in English", site.lang));
        }
        let status = Status::new(&site, data.slugs()).with_island_scripts(islands.allowed, islands.blocked);
        let page_access = site.pages.iter().filter(|p| !p.access.is_anyone()).map(|p| (format!("{}.html", p.slug), p.access.clone())).collect();
        let onion = site.profile == webcraft_model::Profile::Onion;
        let front_service = crate::store::front_service(&site.backend);
        Ok(Self {
            site,
            files,
            db,
            others: BTreeMap::new(),
            front_service,
            wakes: BTreeMap::new(),
            slots: Arc::new(BTreeMap::new()),
            clock: crate::system_clock(),
            seams: crate::messages::Seams::default(),
            fields,
            routes,
            limiter,
            outbox,
            status,
            limits: Arc::new(crate::Limits::default()),
            log,
            csp,
            page_csp: islands.by_file,
            onion,
            auth: None,
            page_access,
            data,
            canary,
            sealing,
            service,
            cluster: None,
            desk: crate::pictures::Desk::default(),
            alerts: Arc::default(),
        })
    }

    /// Whether `service` is run by this process: every one when it runs them all, else the one it was given.
    pub fn is_local(&self, service: &str) -> bool {
        self.service.as_deref().is_none_or(|s| s == service)
    }

    /// The services this process runs.
    pub fn local_ids(&self) -> Vec<String> {
        crate::store::service_ids(&self.site.backend).into_iter().filter(|s| self.is_local(s)).collect()
    }

    /// Whether pages and files are served here: always, unless this process runs one service that is not the front one.
    pub fn serves_pages(&self) -> bool {
        self.service.as_deref().is_none_or(|s| s == self.front_service)
    }

    /// The database of `service`.
    pub fn db_of(&self, service: &str) -> Option<&Db> {
        if service == self.front_service { self.db.as_ref() } else { self.others.get(service) }
    }

    /// Each service's id and database, the front service first.
    pub fn all_dbs(&self) -> Vec<(&str, &Db)> {
        let mut out: Vec<(&str, &Db)> = self.db.iter().map(|d| (self.front_service.as_str(), d)).collect();
        out.extend(self.others.iter().map(|(k, v)| (k.as_str(), v)));
        out
    }

    /// Writes what the `Notify` nodes of a committed run made, one file each, and logs each.
    pub fn write_notifications(&self, flow: &str, messages: &[Message]) {
        for message in messages {
            match self.outbox.write(flow, message) {
                Ok(name) => self.log(&format!("flow {flow}: wrote outbox/{name}")),
                Err(why) => self.log(&format!("flow {flow}: a message wasn't written: {why}")),
            }
        }
    }

    /// The messages in the outbox now.
    /// Writes an alert into the outbox for the operator's mail program (WC-22e2).
    pub(crate) fn outbox_alert(&self, text: &str) -> Result<String, &'static str> {
        self.outbox.write_alert(&self.site.name, text)
    }

    /// The most messages the outbox holds (`outbox.messages`), `None` for no limit.
    pub fn outbox_most(&self) -> Option<usize> {
        self.outbox.most()
    }

    pub fn outbox_waiting(&self) -> usize {
        self.outbox.count.load(Ordering::Relaxed)
    }

    pub fn log(&self, line: &str) {
        (self.log)(line);
    }
}

/// The stylesheet of the pages `serve` writes itself: sign-in, sign-up, refusals. A file, since the onion profile's policy takes no inline
/// style.
const OWN_CSS_PATH: &str = "/_webcraft/pages.css";

/// Margins, and fields and buttons big enough to read and press. Colours and letters stay the site's own.
const OWN_CSS: &str = ":where(body) {
  font-family: system-ui, sans-serif;
  line-height: 1.5;
}

main {
  box-sizing: border-box;
  max-width: 40rem;
  margin-inline: auto;
  padding: 32px 16px;
  overflow-wrap: anywhere;
}

main p {
  margin-block: 16px;
}

main ul {
  padding: 0;
  list-style: none;
}

main a {
  display: inline-block;
  padding-block: 10px;
}

input:not([type=\"hidden\"]), button {
  box-sizing: border-box;
  min-height: 44px;
  padding: 8px 12px;
  font: inherit;
}

input:not([type=\"hidden\"]) {
  width: 100%;
  max-width: 24rem;
}
";

/// A page `serve` writes itself, whose `main` is markup already escaped. `styled` puts the site's own stylesheet under [`OWN_CSS`].
pub(crate) fn own_page(lang: &str, styled: bool, title: &str, main: &str) -> String {
    let (lang, title) = (craft_html::escape(lang), craft_html::escape(title));
    let site = if styled { "<link rel=\"stylesheet\" href=\"/style.css\">\n" } else { "" };
    format!(
        "<!doctype html>\n<html lang=\"{lang}\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{title}</title>\n{site}<link rel=\"stylesheet\" href=\"{OWN_CSS_PATH}\">\n</head>\n<body>\n<main>\n<h1>{title}</h1>\n{main}</main>\n</body>\n</html>\n"
    )
}

pub(crate) fn html_page(title: &str, message: &str) -> String {
    let message = craft_html::escape(message);
    own_page("en", false, title, &format!("<p>{message}</p>\n<p><a href=\"/\">Back to the site</a></p>\n"))
}

pub(crate) fn respond(status: StatusCode, content_type: &'static str, body: impl Into<Body>) -> Response {
    let mut r = Response::new(body.into());
    *r.status_mut() = status;
    r.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    r
}

/// What a refusal of a request looks like to a person (a page) or a program (JSON).
pub(crate) fn error(json: bool, status: StatusCode, title: &str, field: Option<&str>, why: &str) -> Response {
    let mut r = if json {
        let mut o = serde_json::Map::new();
        o.insert("error".to_owned(), serde_json::Value::String(why.to_owned()));
        if let Some(f) = field.filter(|f| !f.is_empty()) {
            o.insert("field".to_owned(), serde_json::Value::String(f.to_owned()));
        }
        respond(status, "application/json", serde_json::Value::Object(o).to_string())
    } else {
        respond(status, "text/html; charset=utf-8", html_page(title, why))
    };
    r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

fn refused(json: bool, r: &Refusal) -> Response {
    let why = if r.field.is_empty() { r.why.clone() } else { format!("{} {}.", r.field, r.why) };
    if json {
        error(true, StatusCode::BAD_REQUEST, "That wasn't accepted", Some(&r.field), &why)
    } else {
        error(false, StatusCode::BAD_REQUEST, "That wasn't accepted", None, &format!("{why} Go back, fix it and send it again; nothing was saved."))
    }
}

/// A path as a file name: its `%` escapes undone; `None` when one is broken or the result isn't text.
pub(crate) fn unescape(path: &str) -> Option<String> {
    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = bytes.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The declared length of the body, when it is a number.
fn declared_length(headers: &HeaderMap) -> Option<usize> {
    headers.get(header::CONTENT_LENGTH)?.to_str().ok()?.trim().parse().ok()
}

/// The media type of the request body, lower case, without its parameters.
fn media_type(headers: &HeaderMap) -> String {
    headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.split(';').next().unwrap_or("").trim().to_ascii_lowercase())
        .unwrap_or_default()
}

/// Adds the headers every answer carries. The onion profile adds `X-Frame-Options` and `Cross-Origin-Opener-Policy` and no others
/// (`docs/design.md` §21.1); no answer has a `Server` header.
fn secure(mut r: Response, csp: &HeaderValue, onion: bool) -> Response {
    let h = r.headers_mut();
    if onion {
        h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
        h.insert(header::HeaderName::from_static("cross-origin-opener-policy"), HeaderValue::from_static("same-origin"));
    }
    h.insert(header::CONTENT_SECURITY_POLICY, csp.clone());
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    r
}

/// The handler of every request.
pub async fn handle(State(st): State<Arc<AppState>>, ConnectInfo(peer): ConnectInfo<Peer>, req: Request) -> Response {
    let r = dispatch(&st, peer, req).await;
    // A page whose island scripts may run has its own policy (#85b); the mark says which page an answer is.
    let csp = r.extensions().get::<crate::islands::PageFile>().and_then(|p| st.page_csp.get(&p.0)).unwrap_or(&st.csp).clone();
    secure(r, &csp, st.onion)
}

async fn dispatch(st: &Arc<AppState>, peer: Peer, req: Request) -> Response {
    let method = req.method().clone();
    let path = req.uri().path().to_owned();
    // The status is on its own listener only: here it is a path like any other the site doesn't have.
    if path == STATUS_PATH {
        return not_found();
    }
    // The operator's signed canary and mirrors list, on any site, onion or not: the file as written, or a 404 like any path the site
    // doesn't have.
    if let Some(which) = Which::of_path(&path) {
        return signed_file(st, which, &method).await;
    }
    // Events from the other services (WC-26c): only on a service run apart that takes messages.
    if path == crate::peers::EVENTS_PATH && crate::peers::takes_messages(st) {
        return crate::peers::receive(st, peer, req).await;
    }
    if path == OWN_CSS_PATH && (method == Method::GET || method == Method::HEAD) {
        return respond(StatusCode::OK, "text/css; charset=utf-8", OWN_CSS);
    }
    if let Some(id) = path.strip_prefix(crate::pictures::PATH) {
        return crate::pictures::send(st, id, &method, req.headers()).await;
    }
    // Sign-in's own paths (`/_webcraft/auth/…`); a site without providers has none of them.
    if path.starts_with(auth::PREFIX) {
        return match &st.auth {
            Some(a) => auth::handle(st, a, peer, req).await,
            None => not_found(),
        };
    }
    if let Some(routes) = st.routes.get(&path) {
        return match routes.iter().find(|r| r.method == method) {
            Some(route) => flow_request(st, route.flow, peer, req).await,
            None if method == Method::GET || method == Method::HEAD => read_file(st, &method, &path, req.uri().query(), req.headers()).await,
            None => {
                let allow = routes.iter().map(|r| r.method.as_str()).collect::<Vec<_>>().join(", ");
                let mut r =
                    error(false, StatusCode::METHOD_NOT_ALLOWED, "That can't be done here", None, "This address doesn't take that kind of request.");
                if let Ok(v) = HeaderValue::try_from(allow) {
                    r.headers_mut().insert(header::ALLOW, v);
                }
                r
            }
        };
    }
    if method == Method::GET || method == Method::HEAD {
        read_file(st, &method, &path, req.uri().query(), req.headers()).await
    } else if st.serves_pages() && (st.files.has(&unescape(&path).unwrap_or_default()) || data_target(st, &path).is_some()) {
        let mut r = error(false, StatusCode::METHOD_NOT_ALLOWED, "That can't be done here", None, "This page can only be read.");
        r.headers_mut().insert(header::ALLOW, HeaderValue::from_static("GET, HEAD"));
        r
    } else {
        not_found()
    }
}

/// One of the operator's signed files, byte for byte as written: plain text, never kept by anyone in between.
async fn signed_file(st: &AppState, which: Which, method: &Method) -> Response {
    let Some(bytes) = st.canary.get(which).await else { return not_found() };
    if *method != Method::GET && *method != Method::HEAD {
        let mut r = error(false, StatusCode::METHOD_NOT_ALLOWED, "That can't be done here", None, "This page can only be read.");
        r.headers_mut().insert(header::ALLOW, HeaderValue::from_static("GET, HEAD"));
        return r;
    }
    let len = bytes.len();
    let body = if *method == Method::HEAD { Body::empty() } else { Body::from(bytes) };
    let mut r = respond(StatusCode::OK, "text/plain; charset=utf-8", body);
    if *method == Method::HEAD
        && let Ok(len) = HeaderValue::try_from(len.to_string())
    {
        r.headers_mut().insert(header::CONTENT_LENGTH, len);
    }
    r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

pub(crate) fn not_found() -> Response {
    error(false, StatusCode::NOT_FOUND, "Not found", None, "There is nothing at this address.")
}

/// What a path asks for when it is a page that shows data (WC-28b).
fn data_target(st: &AppState, path: &str) -> Option<crate::render::Target> {
    if !st.data.any() {
        return None;
    }
    let home = st.files.home_slug();
    st.data.target(&st.site, home.as_deref(), &unescape(path)?)
}

/// A page or file, after the gate: a page that isn't for anyone is shown to a person who may see it and to nobody else.
async fn read_file(st: &AppState, method: &Method, path: &str, query: Option<&str>, headers: &HeaderMap) -> Response {
    if !st.serves_pages() {
        return not_found();
    }
    // A page's feed (#203g, #203h) is behind its page's gate.
    if st.data.any()
        && let Some(slug) = unescape(path).and_then(|p| st.data.feed_target(&st.site, &p))
    {
        if let (Some(auth), Some(page)) = (&st.auth, st.site.pages.iter().find(|p| p.slug == slug)) {
            match auth.gate(st, headers, &page.access).await {
                Gate::Open(_) => {}
                refused => return auth::turn_away(st, &refused, false, path),
            }
        }
        return crate::render::feed(st, &slug, *method == Method::HEAD).await;
    }
    // A page that shows data is never in the table of files: it is drawn for each request, after the same gate as any page.
    if let Some(target) = data_target(st, path) {
        let mut who = None;
        if let (Some(auth), Some(page)) = (&st.auth, st.site.pages.iter().find(|p| p.slug == target.slug)) {
            match auth.gate(st, headers, &page.access).await {
                Gate::Open(person) => who = person,
                refused => {
                    st.status.page(&target.slug).inspect(|c| c.refused());
                    return auth::turn_away(st, &refused, false, path);
                }
            }
        }
        let next = form_urlencoded::parse(query.unwrap_or_default().as_bytes()).take(MAX_PAIRS).find(|(k, _)| k == "next").map(|(_, v)| v);
        let visit = Visit { headers, next: auth::safe_next(next.as_deref(), &st.limits), said: None };
        return crate::render::page(st, &target, query, &BTreeMap::new(), who.as_ref(), &visit, *method == Method::HEAD).await;
    }
    // A file of `media/` that only a podcast's episode names (#203h): sent while a row names it, and nothing else of the folder.
    if st.data.any()
        && let Some(p) = unescape(path)
        && p.starts_with("/media/")
        && !st.files.has(&p)
        && let Some(r) = crate::render::episode_file(st, &p, method, headers).await
    {
        return r;
    }
    let Some(auth) = &st.auth else { return static_file(st, method, path, headers).await };
    let name = unescape(path).and_then(|p| if p == "/" { st.files.home_file() } else { p.strip_prefix('/').map(str::to_owned) });
    let Some(access) = name.as_deref().and_then(|n| st.page_access.get(n)) else { return static_file(st, method, path, headers).await };
    match auth.gate(st, headers, access).await {
        Gate::Open(_) => {
            let mut r = static_file(st, method, path, headers).await;
            // What only some people may read is kept by nobody in between.
            r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            r
        }
        refused => auth::turn_away(st, &refused, false, path),
    }
}

async fn static_file(st: &AppState, method: &Method, path: &str, headers: &HeaderMap) -> Response {
    let Some(file) = unescape(path).and_then(|p| st.files.find(&p)) else {
        return not_found();
    };
    let bytes = match &file.held {
        crate::files::Held::Memory(bytes) => bytes,
        // Audio, video and a large file: from disk, a part at a time (`docs/design.md` §35.2). No page is ever sent this way.
        crate::files::Held::Disk(relative) => {
            let Some(root) = st.files.root() else { return not_found() };
            return crate::ranges::from_disk(root, relative, file.content_type, method, headers).await;
        }
    };
    let body = if *method == Method::HEAD { Body::empty() } else { Body::from(bytes.clone()) };
    let mut r = respond(StatusCode::OK, file.content_type, body);
    if *method == Method::HEAD
        && let Ok(len) = HeaderValue::try_from(bytes.len().to_string())
    {
        r.headers_mut().insert(header::CONTENT_LENGTH, len);
    }
    r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    if let Some(name) = unescape(path).and_then(|p| if p == "/" { st.files.home_file() } else { p.strip_prefix('/').map(str::to_owned) }) {
        r.extensions_mut().insert(crate::islands::PageFile(name));
    }
    r
}

/// The request's fields, read from its body or its query. A `Refusal` is the request's fault; a `Response` is a refusal already made.
async fn read_request(
    st: &AppState,
    flow: &Flow,
    fields: &[Field],
    req: Request,
) -> Result<(BTreeMap<String, crate::value::Value>, Pictures), Box<Response>> {
    let limits = &*st.limits;
    let json = matches!(flow.trigger, Trigger::Request { .. });
    let (parts, body) = req.into_parts();
    let query_only = matches!(parts.method, Method::GET | Method::DELETE);
    let pairs_of = |bytes: &[u8]| -> Result<Vec<(String, String)>, Refusal> {
        let pairs: Vec<(String, String)> = form_urlencoded::parse(bytes).take(MAX_PAIRS + 1).map(|(k, v)| (k.into_owned(), v.into_owned())).collect();
        if pairs.len() > MAX_PAIRS {
            return Err(Refusal::new("", "the request has too many fields"));
        }
        Ok(pairs)
    };
    if query_only {
        let pairs = pairs_of(parts.uri.query().unwrap_or("").as_bytes()).map_err(|r| Box::new(refused(json, &r)))?;
        return from_pairs(fields, &pairs).map(|v| (v, Pictures::new())).map_err(|r| Box::new(refused(json, &r)));
    }
    let kind = media_type(&parts.headers);
    let is_form = kind == "application/x-www-form-urlencoded";
    let is_json = kind == "application/json";
    if kind == pictures::FORM && fields.iter().any(|f| matches!(f.kind, FieldKind::Picture { .. })) {
        return read_pictures(st, flow, fields, &parts.headers, body).await;
    }
    if !(is_form || (is_json && json)) {
        return Err(Box::new(error(
            json,
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "That can't be read",
            None,
            "The request must be sent as a form (application/x-www-form-urlencoded).",
        )));
    }
    // The operator's limits (`requests.body_bytes`, `requests.seconds` in `limits.toml`).
    let most = crate::Limits::count(limits.body_bytes);
    let too_big = || error(json, StatusCode::PAYLOAD_TOO_LARGE, "That is too big", None, &format!("The request is larger than {} KiB.", most / 1024));
    let declared = declared_length(&parts.headers);
    if declared.is_some_and(|n| n > most) {
        return Err(Box::new(too_big()));
    }
    let bytes: Bytes = match crate::limits::within(crate::Limits::time(limits.request_seconds), to_bytes(body, most)).await {
        Some(Ok(b)) => b,
        Some(Err(_)) if declared.is_none_or(|n| n > most) => return Err(Box::new(too_big())),
        Some(Err(_)) => return Err(Box::new(error(json, StatusCode::BAD_REQUEST, "That can't be read", None, "The request body couldn't be read."))),
        None => return Err(Box::new(error(json, StatusCode::REQUEST_TIMEOUT, "Too slow", None, "The request took too long to arrive."))),
    };
    if is_form {
        let pairs = pairs_of(&bytes).map_err(|r| Box::new(refused(json, &r)))?;
        from_pairs(fields, &pairs).map(|v| (v, Pictures::new())).map_err(|r| Box::new(refused(json, &r)))
    } else {
        let object = if bytes.iter().all(u8::is_ascii_whitespace) {
            serde_json::Map::new()
        } else {
            match serde_json::from_slice::<serde_json::Value>(&bytes) {
                Ok(serde_json::Value::Object(o)) => o,
                _ => return Err(Box::new(refused(true, &Refusal::new("", "the body must be a JSON object")))),
            }
        };
        from_json(fields, &object).map(|v| (v, Pictures::new())).map_err(|r| Box::new(refused(true, &r)))
    }
}

/// The fields of a form that carries pictures (WC-48). Every other field is judged before the first picture is opened.
async fn read_pictures(
    st: &AppState,
    flow: &Flow,
    fields: &[Field],
    headers: &HeaderMap,
    body: Body,
) -> Result<(BTreeMap<String, crate::value::Value>, Pictures), Box<Response>> {
    let refuse = |field: &str, why: String| Box::new(refused(false, &Refusal::new(field, why)));
    let say = |status, title: &str, why: &str| Box::new(error(false, status, title, None, why));
    let Ok(_place) = st.desk.arrive() else {
        let mut r = say(StatusCode::SERVICE_UNAVAILABLE, "Try again", "Many pictures are being sent right now. Please try again in a moment.");
        r.headers_mut().insert(header::RETRY_AFTER, HeaderValue::from_static("10"));
        return Err(r);
    };
    let most = crate::Limits::count(st.limits.picture_bytes);
    let mebibytes = (most / (1024 * 1024)).max(1);
    let too_big = || {
        say(
            StatusCode::PAYLOAD_TOO_LARGE,
            "That is too big",
            &format!("What you sent is larger than {mebibytes} MiB. Go back and choose a smaller picture."),
        )
    };
    let read = pictures::read(body, declared_length(headers), most);
    let bytes = match crate::limits::within(crate::Limits::time(st.limits.picture_seconds), read).await {
        Some(Ok(Some(bytes))) => bytes,
        Some(Ok(None)) => return Err(too_big()),
        Some(Err(())) => return Err(say(StatusCode::BAD_REQUEST, "That can't be read", "What you sent couldn't be read.")),
        None => {
            return Err(say(
                StatusCode::REQUEST_TIMEOUT,
                "Too slow",
                "The picture took too long to arrive. Try a smaller one, or a faster connection.",
            ));
        }
    };
    let kind = headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or_default();
    let parts = pictures::parts(kind, &bytes, MAX_PAIRS);
    let Some(parts) = parts else { return Err(refuse("", "The form wasn't whole.".to_owned())) };
    let (of_pictures, others): (Vec<&Field>, Vec<&Field>) = fields.iter().partition(|f| matches!(f.kind, FieldKind::Picture { .. }));
    let texts = parts.iter().filter(|p| !p.file).map(|p| Some((p.name.to_owned(), std::str::from_utf8(p.bytes).ok()?.to_owned())));
    let Some(pairs) = texts.collect::<Option<Vec<_>>>() else { return Err(refuse("", "The form isn't text.".to_owned())) };
    let others: Vec<Field> = others.into_iter().cloned().collect();
    let mut request = from_pairs(&others, &pairs).map_err(|r| Box::new(refused(false, &r)))?;
    let mut files = Vec::new();
    for field in of_pictures {
        if pairs.iter().any(|(name, text)| *name == field.name && !text.trim().is_empty()) {
            return Err(Box::new(refused(false, &wrong(field))));
        }
        // A browser sends an empty file where none was chosen.
        let mut sent = parts.iter().filter(|p| p.file && p.name == field.name && !p.bytes.is_empty());
        match (sent.next(), sent.next()) {
            (Some(one), None) => files.push((field, bytes.slice_ref(one.bytes))),
            (Some(_), Some(_)) => return Err(refuse(&field.name, "was sent more than once".to_owned())),
            (None, _) if field.required => return Err(Box::new(refused(false, &missing(field)))),
            (None, _) => {}
        }
    }
    let side = pictures::side_of(&st.site.backend, flow);
    let (values, pictures) = pictures::take(&st.desk, &st.limits, side, files).await.map_err(|(field, why)| match why {
        Wrong::NotOne => refuse(&field, format!("must be {}", expect(&FieldKind::Picture { side: None }))),
        Wrong::TooLarge => refuse(&field, "is a picture with too many pixels: choose a smaller one".to_owned()),
    })?;
    request.extend(values);
    Ok((request, pictures))
}

async fn flow_request(st: &Arc<AppState>, index: usize, peer: Peer, req: Request) -> Response {
    let (Some(flow), Some(fields)) = (st.site.backend.flows.get(index), st.fields.get(index)) else {
        return not_found();
    };
    let json = matches!(flow.trigger, Trigger::Request { .. });
    if !matches!(*req.method(), Method::GET | Method::HEAD) && !st.limiter.allow(peer, Instant::now()) {
        let mut r = error(json, StatusCode::TOO_MANY_REQUESTS, "Slow down", None, "Too many requests from here. Wait a moment and try again.");
        if let Ok(v) = HeaderValue::try_from(st.limiter.retry_after().as_secs().to_string()) {
            r.headers_mut().insert(header::RETRY_AFTER, v);
        }
        return r;
    }
    let counters = st.status.flow(index);
    // Who is asking, when the flow is for some and not others (WC-24b): the same-origin rule first, then the gate.
    let mut person = None;
    let headers = if st.auth.is_some() { req.headers().clone() } else { HeaderMap::new() };
    if let Some(auth) = &st.auth {
        let unsafe_method = !matches!(*req.method(), Method::GET | Method::HEAD);
        if unsafe_method && auth.has_cookie(req.headers()) && !auth.same_origin(req.headers()) {
            counters.inspect(|c| c.refused());
            return auth::cross_site(json);
        }
        match auth.gate(st, req.headers(), &flow.access).await {
            Gate::Open(who) => person = who,
            refused => {
                counters.inspect(|c| c.refused());
                // A form can't be sent again after signing in, so it comes back to the site's front page, not to the form's address.
                return auth::turn_away(st, &refused, json, "/");
            }
        }
    }
    let (mut request, pictures) = match read_request(st, flow, fields, req).await {
        Ok(r) => r,
        Err(response) => {
            counters.inspect(|c| c.refused());
            return *response;
        }
    };
    if let Some(p) = person {
        request.insert("person.id".to_owned(), crate::value::Value::Text(p.id));
        request.insert("person.name".to_owned(), crate::value::Value::Text(p.name));
        request.insert("person.roles".to_owned(), crate::value::Value::List(p.roles.into_iter().map(crate::value::Value::Text).collect()));
    }
    counters.inspect(|c| c.ran());
    let service = st.site.backend.service_of_flow(&flow.id).unwrap_or(webcraft_model::SITE_SERVICE);
    let mut run = Run::new(&st.site, flow, st.db_of(service), request)
        .with(pictures, &st.desk)
        .sealing(&st.sealing)
        .within(&st.limits)
        .at((st.clock)(), st.data.today((st.clock)()));
    if let Some(wake) = st.wakes.get(service) {
        run = run.here(Here { service, clock: &st.clock, wake });
    }
    let run = run.run();
    let result = match crate::limits::within(crate::Limits::time(st.limits.flow_seconds), run).await {
        Some(r) => r,
        None => {
            counters.inspect(|c| c.failed());
            st.log(&format!("flow {}: it took too long and was stopped", flow.id));
            return error(json, StatusCode::SERVICE_UNAVAILABLE, "Try again", None, "This took too long. Nothing was saved; please try again.");
        }
    };
    match result {
        Ok(done) => {
            st.write_notifications(&flow.id, &done.outbox);
            // A flow for anyone may not hand out a page that isn't for anyone.
            let mut who = None;
            if let (Answer::Page { page: slug, .. }, Some(auth)) = (&done.answer, &st.auth)
                && let Some(access) = st.page_access.get(&format!("{slug}.html"))
            {
                match auth.gate(st, &headers, access).await {
                    Gate::Open(person) => who = person,
                    refused => return auth::turn_away(st, &refused, json, "/"),
                }
            }
            answer(st, flow, done.answer, who.as_ref(), &headers).await
        }
        Err(Stop::Refused(r)) => refused(json, &r),
        Err(Stop::NotFound) => {
            let mut r = not_found();
            if json {
                r = error(true, StatusCode::NOT_FOUND, "Not found", None, "There is no such row.");
            }
            r
        }
        Err(Stop::Busy) => {
            counters.inspect(|c| c.failed());
            let mut r = error(json, StatusCode::SERVICE_UNAVAILABLE, "Try again", None, "The site is busy. Please try again in a moment.");
            r.headers_mut().insert(header::RETRY_AFTER, HeaderValue::from_static("1"));
            r
        }
        Err(Stop::PicturesFull) => {
            counters.inspect(|c| c.failed());
            st.log(&format!("flow {}: the pictures kept reach pictures.kept_bytes (limits.toml)", flow.id));
            error(
                json,
                StatusCode::INSUFFICIENT_STORAGE,
                "No room for pictures",
                None,
                "There is no room here for more pictures now. Nothing was saved.",
            )
        }
        Err(Stop::NoKey(list)) => {
            counters.inspect(|c| c.failed());
            st.log(&format!("flow {}: refused, since no key for {list} can be used", flow.id));
            let mut r = error(
                json,
                StatusCode::SERVICE_UNAVAILABLE,
                "This can't be taken now",
                None,
                "What you sent couldn't be protected, so it wasn't kept: nothing was saved. Please try again another day, or reach us another way.",
            );
            r.headers_mut().insert(header::RETRY_AFTER, HeaderValue::from_static("86400"));
            r
        }
        Err(Stop::OutboxFull(service)) => {
            counters.inspect(|c| c.failed());
            st.log(&format!("flow {}: the outbox of service {service} is full", flow.id));
            let mut r = error(
                json,
                StatusCode::SERVICE_UNAVAILABLE,
                "Try again later",
                None,
                "The site can't take this right now. Nothing was saved; please try again later.",
            );
            r.headers_mut().insert(header::RETRY_AFTER, HeaderValue::from_static("60"));
            r
        }
        Err(Stop::Fault { node, what }) => {
            counters.inspect(|c| c.failed());
            st.log(&format!("flow {}: node {node}: {what}", flow.id));
            error(json, StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong", None, "Something went wrong on our side. Nothing was saved.")
        }
    }
}

async fn answer(st: &AppState, flow: &Flow, answer: Answer, who: Option<&crate::people::Person>, headers: &HeaderMap) -> Response {
    let mut r = match answer {
        // A page that shows data is drawn with what the flow gave it (WC-28b); any other is the page as exported.
        Answer::Page { page, values } if st.data.has(&page) => {
            let visit = Visit { headers, next: "/".to_owned(), said: None };
            return crate::render::page(st, &crate::render::Target { slug: page, id: None }, None, &values, who, &visit, false).await;
        }
        Answer::Page { page: slug, .. } => match st.files.page(&slug).and_then(|f| f.bytes().map(|b| (f.content_type, b))) {
            Some((content_type, bytes)) => respond(StatusCode::OK, content_type, Body::from(bytes.clone())),
            None => {
                st.log(&format!("flow {}: it answers with a page that isn't there", flow.id));
                return error(false, StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong", None, "Something went wrong on our side.");
            }
        },
        Answer::Redirect(to) => match HeaderValue::try_from(to) {
            Ok(location) => {
                let mut r = respond(StatusCode::SEE_OTHER, "text/plain; charset=utf-8", Body::empty());
                r.headers_mut().insert(header::LOCATION, location);
                r
            }
            Err(_) => {
                st.log(&format!("flow {}: its redirect isn't a header", flow.id));
                return error(false, StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong", None, "Something went wrong on our side.");
            }
        },
        Answer::Json(value) => respond(StatusCode::OK, "application/json", value.to_string()),
        Answer::NoContent => {
            let mut r = Response::new(Body::empty());
            *r.status_mut() = StatusCode::NO_CONTENT;
            r
        }
    };
    r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}
