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
//! Only this crate and the command line depend on the HTTP server and the database: the web build never sees them.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

pub mod admin;
mod app;
mod auth;
mod files;
mod flow;
mod oidc;
mod people;
mod rate;
mod status;
mod store;
mod value;

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use tower::limit::ConcurrencyLimitLayer;
use webcraft_model::Site;

pub use app::{MAX_BODY, MAX_OUTBOX, PAGE_CSP};
pub use rate::RateLimit;
pub use status::STATUS_PATH;

use app::{AppState, Outbox, handle};
use files::Files;
use store::Db;

/// The most requests handled at one time; the rest wait.
const MAX_IN_FLIGHT: usize = 256;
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
    pub rate: RateLimit,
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
    /// For tests: `(from, to)` origins. A request to a provider at `from` is sent to `to`, and a provider's own addresses may then be
    /// `http://`. The model refuses an `http://` issuer, so a provider on a loopback port is reached through an `https://` name this
    /// way. Empty in the command line.
    #[doc(hidden)]
    pub provider_rewrite: Vec<(String, String)>,
}

impl Options {
    /// Listening on `listen`, keeping data in `data`, with the default limit and the log on standard error.
    pub fn new(listen: SocketAddr, data: impl Into<PathBuf>) -> Self {
        Self {
            listen,
            data: data.into(),
            assets: None,
            rate: RateLimit::default(),
            log: stderr_log(),
            status: None,
            status_public: false,
            public_url: None,
            env: process_env(),
            owners: Vec::new(),
            provider_rewrite: Vec::new(),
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
        if let Some(db) = &self.state.db {
            db.close().await;
        }
    }
}

/// Loads `site` and starts serving it. The site must be one that exports (the model's checks and export's refusals are the same
/// ones): anything else is refused with the sentence export gives.
pub async fn start(site: Site, options: Options) -> Result<Running, ServeError> {
    let log = options.log.clone();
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
    let exported = webcraft_export::export(&site).map_err(|e| ServeError::new(e.to_string()))?;
    let backend = webcraft_export::backend::files(&site);
    let migration = backend.iter().find(|f| f.path == webcraft_export::backend::MIGRATION).map(|f| f.contents.clone());
    let (files, warnings) = Files::new(&site, exported, &backend, options.assets.as_deref());
    for w in &warnings {
        log(w);
    }
    std::fs::create_dir_all(&options.data).map_err(|e| ServeError::new(format!("{}: {e}", options.data.display())))?;
    let db = if signing_in || !site.backend.collections.is_empty() {
        let sql = migration.filter(|_| !site.backend.collections.is_empty());
        Some(Db::open(&options.data, sql.as_deref(), &site.backend.collections, signing_in).await?)
    } else {
        None
    };
    let outbox = Outbox::open(options.data.join("outbox"))?;
    let listener =
        tokio::net::TcpListener::bind(options.listen).await.map_err(|e| ServeError::new(format!("can't listen on {}: {e}", options.listen)))?;
    let addr = listener.local_addr().map_err(|e| ServeError::new(e.to_string()))?;
    // Sign-in: the public address, every provider's variables, then each provider's discovery document and keys. Anything wrong stops
    // the start, with a sentence.
    let auth = if signing_in {
        let (origin, secure) = auth::public_origin(options.public_url.as_deref(), addr)?;
        Some(auth::setup(&site, origin, secure, options.env.clone(), options.provider_rewrite.clone()).await?)
    } else {
        None
    };
    if let (Some(auth), Some(db)) = (&auth, &db)
        && !options.owners.is_empty()
    {
        auth::set_owners(auth, db, &site.backend.roles, &options.owners).await?;
        log("an owner is set: they have every role of the site, or will at their first sign-in");
    }
    let mut app = AppState::new(site, files, db, rate::Limiter::new(options.rate), outbox, options.data.clone(), log.clone())?;
    app.auth = auth;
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
    let router = Router::new().fallback(handle).layer(ConcurrencyLimitLayer::new(MAX_IN_FLIGHT)).with_state(state.clone());
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let served_log = log.clone();
    let task = tokio::spawn(async move {
        let served = axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>())
            .with_graceful_shutdown(async {
                let _ = stopped.await;
            })
            .await;
        if served.is_err() {
            served_log("the server stopped on an error");
        }
    });
    log(&format!("serving {} on http://{addr}", state.site.name));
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
    Ok(Running { addr, stop: Some(stop), task, status, state })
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
