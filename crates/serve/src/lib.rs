//! `webcraft-cli serve`: runs a WebCraft site (`docs/design.md` §11.4, §16.2, §18; WC-13c).
//!
//! It serves the site's pages and files, and runs its backend flows: a form posted to its action, or a request at a method and
//! path, is read against the flow's trigger fields, and only then do the flow's nodes run (`Validate`, `Store`, `Get`, `List`,
//! `Respond`, `Notify`, `If`, `ForEach`, `Value`), each seeing only what is wired to it. Rows live in a SQLite file in the data
//! folder, made by the export's own `migrations/0001_init.sql`; a `Notify` writes a file to `outbox/` there.
//!
//! **Nothing from the site file runs.** A node is one of a fixed set written in this crate; a statement of SQL is built from
//! collection and field names the model has checked, and every value is a bind; a page or file is looked up in a table read at
//! start, never by a path. **Hostile input:** a body over 64 KiB, a field past its kind's limit, a binary or a malformed body, a
//! flood from one address, a flow that loops: each is refused or bounded, and none panics. **Logs** carry no request value and no
//! address.
//!
//! A site with services (WC-26a) runs them all in this one process, each with its own database (`services/<id>/site.db`), and its
//! services talk by messages (WC-26b, `messages`): a `Send` writes an outbox row in the sending flow's transaction, and a dispatcher
//! runs the flow that takes it in a transaction that also records the message's id in the receiving service's inbox. A message's data is
//! never logged, listed or put in the status. With `--service <id>` (WC-26c, `peers`) a process runs one service on its own, and a message to
//! a service run elsewhere goes to that peer as a signed CloudEvent over HTTP, which the receiver checks (size and type, timestamp, signature
//! in constant time, and only then the JSON) before it runs the same delivery.
//!
//! With `--onion` (WC-25b, `docs/design.md` §21.1) it is a Tor onion service: loopback only, each connection begins with Tor's PROXY
//! protocol line (`proxy`), requests are limited per circuit and no address is kept, and the pages carry the onion headers.
//!
//! A flow with a schedule (WC-32, `schedules`) runs every hour, day or week in UTC: once for each time, in a transaction that also sets when
//! it is next due, and once after a stop that missed it.
//!
//! A `Seal` node (WC-35a, `seal` and `sealing`) encrypts what a visitor sends to the operator's OpenPGP keys, before the flow writes anything.
//! With no usable key the flow is refused. Nothing here decrypts.
//!
//! The operator's signed canary and mirrors list (WC-25c, `canary`) is served from the data folder as written and checked against the
//! operator's public key by craft-libs' OpenPGP crate; WebCraft never holds a secret key.
//!
//! Only this crate and the command line depend on the HTTP server and the database: the web build never sees them.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

pub mod admin;
mod alerts;
mod app;
mod auth;
mod canary;
mod channels;
mod files;
mod flow;
pub mod gathered;
mod islands;
mod limits;
mod local;
mod messages;
mod months;
mod oidc;
mod parts;
mod peers;
mod people;
mod pictures;
mod proxy;
mod ranges;
mod rate;
mod render;
pub mod rows;
mod schedules;
mod sealing;
mod sessions;
mod status;
mod store;
mod value;

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::Router;
use axum::extract::connect_info::Connected;
use axum::serve::{IncomingStream, Listener};
use tower::limit::ConcurrencyLimitLayer;
use webcraft_model::Site;

pub use app::PAGE_CSP;
pub use canary::{Clock, KEY_FILE, MAX_FILE, RECHECK_SECONDS, system_clock};
pub use channels::{ALERTS_FILE, alerts_test};
pub use limits::{LIMITS_FILE, Limits, parse_limits, read_limits};
#[doc(hidden)]
pub use messages::Seams as MessageSeams;
pub use peers::{
    CONTENT_TYPE as EVENT_CONTENT_TYPE, EVENTS_PATH, KEY_VARIABLE as CLUSTER_KEY_VARIABLE, MAX_EVENT, SIGNATURE_HEADER, SKEW as EVENT_SKEW,
    TIMESTAMP_HEADER, parse_peer,
};
pub use proxy::{HEADER_WAIT, MAX_LINE};
pub use sealing::check_keys as check_seal_keys;
pub use status::STATUS_PATH;
pub use store::GRID_BATCH;

use app::{AppState, Outbox, handle};
use files::Files;
use rate::Peer;
use store::Db;

/// How long a stop waits for requests in progress.
const STOP_WAIT: Duration = Duration::from_secs(5);

/// Where log lines go.
pub type Log = Arc<dyn Fn(&str) + Send + Sync>;

/// Where environment variables are read from (the client id and secret of each sign-in provider).
pub type Env = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

/// The process's own environment.
pub fn process_env() -> Env {
    Arc::new(|name| std::env::var(name).ok())
}

/// A log that writes each line to standard error. A closed standard error is not an error.
pub fn stderr_log() -> Log {
    Arc::new(|line| {
        use std::io::Write as _;
        let _ = writeln!(std::io::stderr(), "webcraft-serve: {line}");
    })
}

/// Why the site can't be served, in one sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServeError(String);

impl ServeError {
    pub(crate) fn new(why: impl Into<String>) -> Self {
        Self(why.into())
    }
}

impl std::fmt::Display for ServeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ServeError {}

/// The longest `sub` taken (OpenID Connect Core §2).
const MAX_SUB: usize = 255;

/// A person named by the provider's id and their `sub` there. The `sub` is secret enough to never be printed or logged, so [`Debug`]
/// hides it and no sentence here repeats it.
#[derive(Clone, PartialEq, Eq)]
pub struct Owner {
    provider: String,
    sub: String,
}

impl std::fmt::Debug for Owner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Owner").field("provider", &self.provider).finish_non_exhaustive()
    }
}

impl Owner {
    /// `<provider-id>:<sub>`. The provider's id has no colon (it is a name), so everything after the first colon is `sub`: 1 to 255
    /// characters, no control character.
    pub fn parse(text: &str) -> Result<Self, ServeError> {
        let wrong = || {
            ServeError::new(
                "--owner is <provider-id>:<sub>: the id of one of the site's sign-in providers, a colon, and the person's `sub` at that provider (1 to 255 characters)",
            )
        };
        let (provider, sub) = text.split_once(':').ok_or_else(wrong)?;
        if provider.is_empty() || sub.is_empty() || sub.chars().count() > MAX_SUB || sub.chars().any(char::is_control) {
            return Err(wrong());
        }
        Ok(Self { provider: provider.to_owned(), sub: sub.to_owned() })
    }
}

/// How to serve.
#[derive(Clone)]
pub struct Options {
    /// The address to listen on; port 0 takes a free one.
    pub listen: SocketAddr,
    /// The folder for the database and the outbox. Everything written is inside it.
    pub data: PathBuf,
    /// The folder the site's own files (pictures, fonts) are read from: where the site file is.
    pub assets: Option<PathBuf>,
    /// The limits the server keeps to before `limits.toml` in `data` is read (each key the file sets replaces one of these): the
    /// defaults in the command line, and whatever a test or an embedding program wants otherwise.
    pub limits: Limits,
    pub log: Log,
    /// A second address to answer the operator's status on (`GET /.well-known/webcraft-status`, and nothing else). Off when `None`.
    pub status: Option<SocketAddr>,
    /// Allow the status address to be one that isn't this machine's. Anyone who can reach it can read it.
    pub status_public: bool,
    /// The address providers send people back to after they sign in, like `https://example.org` (`--public-url`). Required when the
    /// site has providers, unless `listen` is a loopback address, which then stands for itself. Must be https unless it is loopback.
    pub public_url: Option<String>,
    /// Where `WEBCRAFT_AUTH_<ID>_CLIENT_ID` and `_SECRET` are read from; the process's environment unless a test says otherwise.
    pub env: Env,
    /// People to give every role of the site (`--owner <provider-id>:<sub>`): at start when they have signed in before, at their first
    /// sign-in when they haven't. Needs a provider of that id in the site.
    pub owners: Vec<Owner>,
    /// Serve as a Tor onion service (`--onion`, WC-25b, `docs/design.md` §21.1): every connection must begin with Tor's PROXY protocol
    /// line, requests are counted per circuit, and no address is kept. Needs a site with the onion profile, and a site with that profile
    /// is served only with this. `listen` and `status` must be loopback, `status_public` and `public_url` are refused.
    pub onion: bool,
    /// For tests: where the time comes from, in seconds since 1970. It dates how old the signed canary is and paces how often its files are
    /// looked at again. [`system_clock`] in the command line.
    #[doc(hidden)]
    pub clock: Clock,
    /// For tests: how long an onion connection has for its PROXY line. [`HEADER_WAIT`] in the command line.
    #[doc(hidden)]
    pub onion_header_wait: Duration,
    /// For tests: `(from, to)` origins. A request to a provider at `from` is sent to `to`, and a provider's own addresses may then be
    /// `http://`. The model refuses an `http://` issuer, so a provider on a loopback port is reached through an `https://` name this
    /// way. Empty in the command line.
    #[doc(hidden)]
    pub provider_rewrite: Vec<(String, String)>,
    /// For tests: how often the dispatchers look, and two faults to cause (`messages::Seams`). Inert in the command line.
    #[doc(hidden)]
    pub message_seams: MessageSeams,
    /// Run only this service of the site (`--service <id>`, WC-26c, `docs/design.md` §22.1): its request triggers, its message triggers,
    /// its database, its outbox and its dispatcher, and the pages only when it is the front service. Needs `WEBCRAFT_CLUSTER_KEY` in
    /// `env`. `None` runs every service in this process, as before, with no key and no peers.
    pub service: Option<String>,
    /// Where the other services are, as `(service id, address)` (`--peer <id>=<address>`, [`parse_peer`]). Only with `service`.
    pub peers: Vec<(String, String)>,
    /// Allow a `--peer` over plain `http://` to a host with no dot in its name (a container's or a Compose service's) or to a private address
    /// (RFC 1918, RFC 4193, loopback) (`--private-network`, WC-26d). A relaxation: messages stay signed and timestamped, but without TLS
    /// anyone who can read that network can read them, so the operator says it keeps it private. Only with `service`, and refused under
    /// the onion profile.
    pub private_network: bool,
    /// For tests: how often alerts are checked (WC-22e2). [`ALERTS_EVERY`] in the command line.
    #[doc(hidden)]
    pub alerts_every: Duration,
}

/// How often the alert conditions are looked at (`docs/design.md` §30).
pub const ALERTS_EVERY: Duration = Duration::from_secs(60);

impl Options {
    /// Listening on `listen`, keeping data in `data`, with the default limit and the log on standard error.
    pub fn new(listen: SocketAddr, data: impl Into<PathBuf>) -> Self {
        Self {
            listen,
            data: data.into(),
            assets: None,
            limits: Limits::default(),
            log: stderr_log(),
            status: None,
            status_public: false,
            public_url: None,
            env: process_env(),
            owners: Vec::new(),
            onion: false,
            clock: system_clock(),
            onion_header_wait: HEADER_WAIT,
            provider_rewrite: Vec::new(),
            message_seams: MessageSeams::default(),
            service: None,
            peers: Vec::new(),
            private_network: false,
            alerts_every: ALERTS_EVERY,
        }
    }
}

/// A server that is running.
pub struct Running {
    addr: SocketAddr,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    task: tokio::task::JoinHandle<()>,
    status: Option<StatusServer>,
    state: Arc<AppState>,
    /// Drops the onion buckets that have filled up again (only under `--onion`).
    sweeper: Option<tokio::task::JoinHandle<()>>,
    /// Looks at the operator's files once a minute (the signed canary, the keys to seal to), so a stale canary or a key that ends is logged
    /// though no one asks for it.
    canary_watch: tokio::task::JoinHandle<()>,
    /// Hand messages between services (WC-26b), and run the scheduled flows (WC-32).
    dispatchers: Vec<tokio::task::JoinHandle<()>>,
}

/// The status listener, when there is one.
struct StatusServer {
    addr: SocketAddr,
    stop: tokio::sync::oneshot::Sender<()>,
    task: tokio::task::JoinHandle<()>,
}

impl Running {
    /// The address the status is answered on, when it is on.
    pub fn status_addr(&self) -> Option<SocketAddr> {
        self.status.as_ref().map(|s| s.addr)
    }

    /// How many times the rows have been counted for the status since the start. Counting happens at most once a second.
    pub fn row_count_runs(&self) -> u64 {
        self.state.status.row_count_runs()
    }

    /// The address it listens on.
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// Stops it: no new requests, those in progress get a few seconds, then the database is closed.
    pub async fn stop(mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(status) = self.status.take() {
            let _ = status.stop.send(());
            let mut task = status.task;
            if tokio::time::timeout(STOP_WAIT, &mut task).await.is_err() {
                task.abort();
            }
        }
        if tokio::time::timeout(STOP_WAIT, &mut self.task).await.is_err() {
            self.task.abort();
        }
        if let Some(sweeper) = self.sweeper.take() {
            sweeper.abort();
        }
        self.canary_watch.abort();
        // A delivery that is stopped here leaves its row, and the inbox sorts out whether it ran: the next start finds out. A scheduled run
        // that is stopped here is rolled back, and is still due at the next start.
        for d in &self.dispatchers {
            d.abort();
        }
        for (_, db) in self.state.all_dbs() {
            db.close().await;
        }
    }
}

/// Whether the site's parts send each other messages, which take tables of their own.
fn sends(site: &Site) -> bool {
    !site.backend.services.is_empty()
        || site.backend.flows.iter().any(|f| {
            matches!(f.trigger, webcraft_model::Trigger::Message { .. })
                || f.nodes.iter().any(|n| matches!(n.kind, webcraft_model::NodeKind::Send { .. }))
        })
}

/// Opens the database of the service `id`, made if need be (WC-26b): the data folder's own `site.db` when the site lists no services, else
/// `services/<id>/site.db`, from that service's own migration, one of the `backend` files. The people and sessions of sign-in live in the front
/// service's. `None` when the service keeps nothing.
async fn open_service(site: &Site, backend: &[webcraft_export::OutFile], data: &Path, id: &str) -> Result<Option<Db>, ServeError> {
    let split = !site.backend.services.is_empty();
    let collections: Vec<webcraft_model::Collection> = match site.backend.service(id) {
        Some(service) if split => service.collections.iter().filter_map(|c| site.backend.collection(c).cloned()).collect(),
        _ => site.backend.collections.clone(),
    };
    let sign_in = !site.backend.auth.is_empty() && id == store::front_service(&site.backend);
    if !(split || sign_in || sends(site) || !collections.is_empty() || !schedules::of_service(&site.backend, id).is_empty()) {
        return Ok(None);
    }
    let path = if split {
        format!("{}/{id}/{}", store::SERVICES_DIR, webcraft_export::backend::MIGRATION)
    } else {
        webcraft_export::backend::MIGRATION.to_owned()
    };
    let migration = backend.iter().find(|f| f.path == path).map(|f| f.contents.as_str()).filter(|_| !collections.is_empty());
    let dir = store::db_dir(&site.backend, data, id);
    std::fs::create_dir_all(&dir).map_err(|e| ServeError::new(format!("{}: {e}", dir.display())))?;
    Db::open(&dir, migration, &collections, sign_in, sends(site)).await.map(Some)
}

/// Loads `site` and starts serving it. The site must be one that exports (the model's checks and export's refusals are the same
/// ones): anything else is refused with the sentence export gives.
pub async fn start(site: Site, options: Options) -> Result<Running, ServeError> {
    let log = options.log.clone();
    // A design with mirrors (WC-34) is served as its main version; `webcraft-cli serve --mirror` hands over the one it was asked for.
    let site = site.published().into_owned();
    check_onion_flags(&site, &options)?;
    // A page that shows data is filled from the rows of its collections (WC-28b). Run apart, a service has only its own rows, so a page
    // that shows another service's is refused until the page can be asked of the service that owns them (WC-28d).
    if options.service.is_some() {
        let front = store::front_service(&site.backend);
        for page in site.pages.iter().filter(|p| webcraft_model::page_has_data(p)) {
            for collection in webcraft_model::collections_shown(&site, page) {
                let owner = site.backend.service_of_collection(collection).unwrap_or(webcraft_model::SITE_SERVICE);
                if owner != front {
                    return Err(ServeError::new(format!(
                        "the page {:?} shows data from service {owner:?}; run them together until WC-28d (pages are served by {front:?})",
                        page.slug
                    )));
                }
            }
        }
    }
    // A component is a WebAssembly file this release can't run, and a flow that skipped it would answer as if it had (WC-27a, §23.2).
    if site.backend.flows.iter().any(|f| f.nodes.iter().any(|n| matches!(n.kind, webcraft_model::NodeKind::Component { .. }))) {
        return Err(ServeError::new("this site has component nodes; webcraft-cli serve runs them from WC-27b"));
    }
    if let Some(addr) = options.status
        && !addr.ip().is_loopback()
        && !options.status_public
    {
        return Err(ServeError::new(format!(
            "the status address {addr} is not on this machine: use an address like 127.0.0.1:8081, or add --status-public if anyone who can reach it may read it"
        )));
    }
    // A page or a flow that isn't for anyone needs a way to sign in: the model's check says so, and it is checked again here, since
    // serving it to everyone is the one mistake that can't be undone.
    let signing_in = !site.backend.auth.is_empty();
    if !signing_in && (site.pages.iter().any(|p| !p.access.is_anyone()) || site.backend.flows.iter().any(|f| !f.access.is_anyone())) {
        return Err(ServeError::new("this site has pages or flows for signed-in people and no way to sign in: add a provider first"));
    }
    if !options.owners.is_empty() {
        if !signing_in {
            return Err(ServeError::new("--owner needs a site with sign-in providers: this one has none"));
        }
        if options.owners.iter().any(|o| !site.backend.auth.iter().any(|p| p.id == o.provider)) {
            return Err(ServeError::new("--owner names a provider this site doesn't have: use the id of one of its sign-in providers"));
        }
    }
    // Services apart (WC-26c): this process runs one, with a key and a peer for each service it sends to. Anything missing stops the start.
    let service_ids = store::service_ids(&site.backend);
    let cluster = match &options.service {
        Some(local) => {
            if !service_ids.contains(local) {
                return Err(ServeError::new(format!("this site has no service called {local:?}: its services are {}", service_ids.join(", "))));
            }
            if signing_in && *local != store::front_service(&site.backend) {
                return Err(ServeError::new(format!(
                    "this site has sign-in providers, which live in its front service ({}): run that one, not {local}",
                    store::front_service(&site.backend)
                )));
            }
            let cluster = peers::Cluster::setup(&site, local, &options.peers, options.private_network, &options.env, log.clone())?;
            if options.private_network {
                log(PRIVATE_NETWORK_LINE);
            }
            Some(cluster)
        }
        None if options.private_network => {
            return Err(ServeError::new("--private-network needs --service: without it no message leaves this process"));
        }
        None if !options.peers.is_empty() => return Err(ServeError::new("--peer needs --service: without it every service runs in this process")),
        None => None,
    };
    let local_ids: Vec<String> = service_ids.iter().filter(|id| options.service.as_ref().is_none_or(|s| s == *id)).cloned().collect();
    let exported = webcraft_export::export_served(&site).map_err(|e| ServeError::new(e.to_string()))?;
    let backend = webcraft_export::backend::files(&site);
    let (files, warnings) = Files::new(&site, exported, &backend, options.assets.as_deref());
    for w in &warnings {
        log(w);
    }
    std::fs::create_dir_all(&options.data).map_err(|e| ServeError::new(format!("{}: {e}", options.data.display())))?;
    let front = store::front_service(&site.backend);
    let searched = webcraft_model::searched(&site);
    let messaging = sends(&site);
    let mut dbs: std::collections::BTreeMap<String, Db> = std::collections::BTreeMap::new();
    for id in &local_ids {
        let Some(mut db) = open_service(&site, &backend, &options.data, id).await? else { continue };
        let scheduled = schedules::of_service(&site.backend, id);
        let dir = store::db_dir(&site.backend, &options.data, id);
        db.index_words(&searched).await?;
        let due = schedules::prepare(&db, &scheduled, (options.clock)())
            .await
            .map_err(|f| ServeError::new(format!("the schedules couldn't be kept in {}: {}", dir.display(), f.word())))?;
        for (flow, at) in due {
            log(&format!("the flow {flow} runs on a schedule: next at {}", schedules::said(at).unwrap_or_default()));
        }
        dbs.insert(id.clone(), db);
    }
    let db = dbs.remove(&front);
    // The keys this process's flows seal to (WC-35a): read now, and every one must work, or the site isn't served.
    let sealed_to: std::collections::BTreeSet<String> = site
        .backend
        .flows
        .iter()
        .filter(|f| local_ids.iter().any(|id| id == site.backend.service_of_flow(&f.id).unwrap_or(webcraft_model::SITE_SERVICE)))
        .flat_map(|f| &f.nodes)
        .filter_map(|n| match &n.kind {
            webcraft_model::NodeKind::Seal { to, .. } => Some(to.clone()),
            _ => None,
        })
        .collect();
    let sealing = Arc::new(sealing::Sealing::start(options.data.clone(), sealed_to, options.clock.clone(), log.clone())?);
    let outbox = Outbox::open(options.data.join("outbox"))?;
    let listener =
        tokio::net::TcpListener::bind(options.listen).await.map_err(|e| ServeError::new(format!("can't listen on {}: {e}", options.listen)))?;
    let addr = listener.local_addr().map_err(|e| ServeError::new(e.to_string()))?;
    if options.onion && !addr.ip().is_loopback() {
        return Err(ServeError::new(format!("--onion listens on this machine only: {addr} is not a loopback address")));
    }
    // The operator's limits (design §38): `limits.toml` in the data folder, onto what the options say.
    let limits = limits::read_limits(&options.data, options.limits.clone())?;
    if limits != options.limits {
        log(&format!("keeping to the limits in {}", limits::LIMITS_FILE));
    }
    // Sign-in: the public address, every provider's variables, then each provider's discovery document and keys. Anything wrong stops
    // the start, with a sentence.
    let auth = if signing_in {
        let (origin, secure) = auth::public_origin(options.public_url.as_deref(), addr)?;
        Some(auth::setup(&site, origin, secure, options.env.clone(), options.provider_rewrite.clone(), &limits).await?)
    } else {
        None
    };
    if let (Some(auth), Some(db)) = (&auth, &db)
        && !options.owners.is_empty()
    {
        auth::set_owners(auth, db, &site.backend, &options.owners).await?;
        log("an owner is set: they have every role of the site, or will at their first sign-in");
    }
    // The operator's signed canary and mirrors list (WC-25c): read now, which logs the key's fingerprint when there is a key.
    let canary = Arc::new(canary::Canary::new(options.data.clone(), site.canary_days, options.clock.clone(), log.clone()));
    // Where alerts go (WC-22e2): `alerts.toml` in the data folder, or none, which says nothing.
    let alerts = channels::read_config(&options.data, options.onion)?;
    let mut app = AppState::new(
        site,
        files,
        db,
        rate::Limiter::new(&limits),
        outbox.holding(limits.outbox_messages),
        log.clone(),
        canary.clone(),
        sealing.clone(),
        options.service.clone(),
    )?;
    app.data.set_max_rows(limits.page_rows.map(|n| u32::try_from(n).unwrap_or(u32::MAX)));
    app.limits = Arc::new(limits.clone());
    app.desk = pictures::Desk::new(&limits);
    app.cluster = cluster;
    app.auth = auth;
    app.others = dbs;
    app.clock = options.clock.clone();
    app.seams = options.message_seams.clone();
    if messaging {
        app.wakes = local_ids.iter().map(|id| (id.clone(), Arc::new(tokio::sync::Notify::new()))).collect();
        app.slots = Arc::new(messages::slots(&local_ids));
    }
    let state = Arc::new(app);
    if !addr.ip().is_loopback() {
        log("listening beyond this machine, and without TLS: put it behind something that has it");
    }
    let status_listener = match options.status {
        Some(wanted) => {
            Some(tokio::net::TcpListener::bind(wanted).await.map_err(|e| ServeError::new(format!("can't listen for status on {wanted}: {e}")))?)
        }
        None => None,
    };
    // One dispatcher for each service that has an outbox (WC-26b): woken by the flows that send, and by a poll.
    let mut dispatchers: Vec<tokio::task::JoinHandle<()>> = state
        .wakes
        .iter()
        .map(|(id, wake)| tokio::spawn(messages::dispatcher(Arc::downgrade(&state), id.clone(), wake.clone(), state.seams.poll)))
        .collect();
    // One runner for each service that has scheduled flows (WC-32).
    for id in local_ids.iter().filter(|id| !schedules::of_service(&state.site.backend, id).is_empty()) {
        dispatchers.push(tokio::spawn(schedules::runner(Arc::downgrade(&state), id.clone(), state.seams.poll)));
    }
    if let Some(config) = alerts {
        if let Some(line) = channels::start_line(&config) {
            log(&line);
        }
        dispatchers.push(tokio::spawn(channels::runner(Arc::downgrade(&state), config, options.alerts_every, log.clone())));
    }
    let router = Router::new()
        .fallback(handle)
        .layer(ConcurrencyLimitLayer::new(Limits::count(state.limits.requests_at_once).min(tokio::sync::Semaphore::MAX_PERMITS)))
        .with_state(state.clone());
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let served_log = log.clone();
    let sweeper = options.onion.then(|| {
        let weak = Arc::downgrade(&state);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(5)).await;
                match weak.upgrade() {
                    Some(st) => st.limiter.sweep(Instant::now()),
                    None => return,
                }
            }
        })
    });
    let canary_watch = {
        let weak = Arc::downgrade(&canary);
        let (sealing, state) = (Arc::downgrade(&sealing), Arc::downgrade(&state));
        let mut minutes = 0u32;
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(canary::RECHECK_SECONDS.unsigned_abs())).await;
                let Some(canary) = weak.upgrade() else { return };
                canary.refreshed().await;
                if let Some(sealing) = sealing.upgrade() {
                    sealing.refreshed().await;
                }
                // Once an hour the databases' logs are cut, so what was deleted isn't kept in them.
                minutes = (minutes + 1) % 60;
                if minutes == 0
                    && let Some(st) = state.upgrade()
                {
                    for (_, db) in st.all_dbs() {
                        db.cut_log().await;
                    }
                }
            }
        })
    };
    let task = if options.onion {
        let listener = proxy::OnionListener::new(listener, options.onion_header_wait, limits.onion_waiting, log.clone());
        tokio::spawn(serve(listener, router, stopped, served_log))
    } else {
        tokio::spawn(serve(listener, router, stopped, served_log))
    };
    if options.onion {
        log(&format!(
            "serving {} on http://{addr} as an onion service: a connection must begin with Tor's PROXY line, and no address is kept",
            state.site.name
        ));
    } else {
        log(&format!("serving {} on http://{addr}", state.site.name));
    }
    let status = match status_listener {
        Some(listener) => {
            let status_addr = listener.local_addr().map_err(|e| ServeError::new(e.to_string()))?;
            if status_addr.ip().is_loopback() {
                log(&format!("status on http://{status_addr}{STATUS_PATH}"));
            } else {
                log(&format!("status on http://{status_addr}{STATUS_PATH}: anyone who can reach this address can read it"));
            }
            let router = Router::new().fallback(status::handle).with_state(state.clone());
            let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
            let served_log = log.clone();
            let task = tokio::spawn(async move {
                let served = axum::serve(listener, router)
                    .with_graceful_shutdown(async {
                        let _ = stopped.await;
                    })
                    .await;
                if served.is_err() {
                    served_log("the status server stopped on an error");
                }
            });
            Some(StatusServer { addr: status_addr, stop, task })
        }
        None => None,
    };
    Ok(Running { addr, stop: Some(stop), task, status, state, sweeper, canary_watch, dispatchers })
}

/// Serves `router` on `listener` until `stopped`, with each request's [`Peer`] as its connection info.
async fn serve<L>(listener: L, router: Router, stopped: tokio::sync::oneshot::Receiver<()>, log: Log)
where
    L: Listener,
    L::Addr: std::fmt::Debug,
    Peer: for<'a> Connected<IncomingStream<'a, L>>,
{
    let served = axum::serve(listener, router.into_make_service_with_connect_info::<Peer>())
        .with_graceful_shutdown(async {
            let _ = stopped.await;
        })
        .await;
    if served.is_err() {
        log("the server stopped on an error");
    }
}

/// The rules `--onion` goes with (`docs/design.md` §21.1): the flag and the site's profile always go together, and nothing that
/// would show who is visiting, or send them elsewhere, is allowed beside it.
/// The one line logged at the start of a service run with `--private-network`.
pub const PRIVATE_NETWORK_LINE: &str = "--private-network: peers may be reached over plain http inside a network you keep private; messages stay signed and timestamped, but without TLS anyone who can read that network can read them";

fn check_onion_flags(site: &Site, options: &Options) -> Result<(), ServeError> {
    let is_onion_site = site.profile == webcraft_model::Profile::Onion;
    if options.private_network && (is_onion_site || options.onion) {
        return Err(ServeError::new(
            "--private-network can't be used with the onion profile: it lets peers be reached over plain http, and an onion site's services stay on one machine or go over onion addresses",
        ));
    }
    if options.onion && !is_onion_site {
        return Err(ServeError::new(
            "--onion needs a site with the onion profile: choose Onion in the site's settings (or set \"profile\": \"onion\") first",
        ));
    }
    if !options.onion {
        if is_onion_site {
            return Err(ServeError::new(
                "this site has the onion profile, so it is served only with --onion: without Tor's PROXY line it would have one rate limit for every visitor",
            ));
        }
        return Ok(());
    }
    if !options.listen.ip().is_loopback() {
        return Err(ServeError::new(format!(
            "--onion listens on this machine only: {} is not a loopback address (use 127.0.0.1:8080, and let Tor connect to it)",
            options.listen
        )));
    }
    if options.status_public {
        return Err(ServeError::new("--status-public can't be used with --onion: the status stays on this machine"));
    }
    if let Some(addr) = options.status
        && !addr.ip().is_loopback()
    {
        return Err(ServeError::new(format!("--onion keeps the status on this machine only: {addr} is not a loopback address")));
    }
    if options.public_url.is_some() {
        return Err(ServeError::new(
            "--public-url can't be used with --onion: the site has no address but its onion one, and no sign-in on another origin",
        ));
    }
    Ok(())
}

/// The lines to add to Tor's `torrc` for a hidden service in `dir` that connects to `listen` (`serve --onion --print-torrc <dir>`),
/// each with a comment above it saying what it does. `dir` is where Tor keeps the service's keys: an absolute path, which Tor makes
/// and only its own user may read. Nothing is written or started.
pub fn torrc(dir: &Path, listen: SocketAddr) -> Result<String, ServeError> {
    if !listen.ip().is_loopback() {
        return Err(ServeError::new(format!("--onion listens on this machine only: {listen} is not a loopback address")));
    }
    let Some(text) = dir.to_str() else {
        return Err(ServeError::new("the Tor service folder must be text"));
    };
    if !dir.is_absolute() {
        return Err(ServeError::new(
            "--print-torrc takes an absolute folder, like /var/lib/tor/webcraft-site: Tor reads it from its own working folder",
        ));
    }
    if text.chars().any(char::is_control) {
        return Err(ServeError::new("the Tor service folder can't hold a control character or a line break"));
    }
    // A path with a space, a `#` (which starts a comment), a quote or a backslash is written as a quoted string, as Tor reads one.
    let dir = if text.chars().any(|c| c.is_whitespace() || matches!(c, '#' | '"' | '\\')) {
        format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        text.to_owned()
    };
    Ok(format!(
        "# Where Tor keeps this service's keys and its .onion name. Tor makes the folder; only Tor's user should be able to read it.\n\
         HiddenServiceDir {dir}\n\
         # Sends visitors' port 80 to the WebCraft server. Run it with `webcraft-cli serve --onion --listen {listen}`.\n\
         HiddenServicePort 80 {listen}\n\
         # Tor writes a PROXY protocol version 1 line at the start of each connection, with the visitor's circuit id in its address.\n\
         # `serve --onion` limits each circuit on its own, keeps no address, and closes a connection without the line.\n\
         HiddenServiceExportCircuitID haproxy\n\
         # Makes visitors' Tor do a little proof of work when the service is under load, so a flood waits in line instead of in the\n\
         # server. Needs Tor 0.4.8 or later; an older Tor refuses to start with this line.\n\
         HiddenServicePoWDefensesEnabled 1\n\
         # The most streams (requests, in effect) one circuit may have open at once.\n\
         HiddenServiceMaxStreams 64\n"
    ))
}

/// Serves `site` until Ctrl+C (or SIGTERM), on a runtime of its own, then stops cleanly. For the command line.
pub fn run_blocking(site: Site, options: Options) -> Result<(), ServeError> {
    let log = options.log.clone();
    let runtime =
        tokio::runtime::Builder::new_multi_thread().enable_all().build().map_err(|e| ServeError::new(format!("couldn't start the runtime: {e}")))?;
    runtime.block_on(async move {
        let running = start(site, options).await?;
        wait_for_stop().await;
        log("stopping");
        running.stop().await;
        Ok(())
    })
}

/// Waits for Ctrl+C, or SIGTERM where there is one.
async fn wait_for_stop() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        match signal(SignalKind::terminate()) {
            Ok(mut term) => {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = term.recv() => {}
                }
            }
            Err(_) => {
                let _ = tokio::signal::ctrl_c().await;
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

/// The folder a site's files are read from: the one its file is in.
pub fn assets_of(site_file: &Path) -> PathBuf {
    match site_file.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    }
}
