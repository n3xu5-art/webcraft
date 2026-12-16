//! The operator's status (`docs/status.md`, WC-22d): counters kept as the server runs, and the one JSON answer built from them.
//!
//! What is in it is counts and names that come from the site file (flow ids, collection names) and never anything a visitor
//! sent: no field's value, no row, no message text, no path asked for, no address, no header. The counters are atomics; a count of
//! rows is one `SELECT COUNT(*)` per collection, run at most once a second however often status is asked.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::response::Response;
use chrono::{DateTime, SecondsFormat, Utc};
use serde_json::{Map, Value, json};
use webcraft_model::Site;

use crate::MAX_OUTBOX;
use crate::app::AppState;
use crate::messages::{self, Stats};
use crate::schedules::{self, Entry};

/// The one path the status listener answers.
pub const STATUS_PATH: &str = "/.well-known/webcraft-status";
/// The version of the answer's shape.
const VERSION: u64 = 1;
/// How long a count of rows is kept before it is asked for again.
const COUNT_KEPT: Duration = Duration::from_secs(1);

/// What one flow has done since the server started.
#[derive(Default)]
pub struct FlowCounters {
    /// Requests, messages and scheduled times whose first node began to run.
    runs: AtomicU64,
    /// Runs that ended in a fault, a busy database or the time limit (not a request judged wrong, not a row that wasn't there).
    failures: AtomicU64,
    /// Requests refused before any node ran: a body too big, of the wrong kind or failing the trigger's fields.
    refused: AtomicU64,
    /// When the last failure was, in seconds since 1970; 0 when there has been none.
    last_failure: AtomicI64,
}

impl FlowCounters {
    pub fn ran(&self) {
        self.runs.fetch_add(1, Ordering::Relaxed);
    }

    pub fn refused(&self) {
        self.refused.fetch_add(1, Ordering::Relaxed);
    }

    pub fn failed(&self) {
        self.failures.fetch_add(1, Ordering::Relaxed);
        self.last_failure.store(Utc::now().timestamp().max(1), Ordering::Relaxed);
    }
}

/// What one page that shows data has done since the server started (WC-28b).
#[derive(Default)]
pub struct PageCounters {
    /// Times the page was drawn and sent.
    renders: AtomicU64,
    /// Times a request for it was turned away: not allowed in, or stopped by the run-time check of what it shows.
    refused: AtomicU64,
}

impl PageCounters {
    pub fn rendered(&self) {
        self.renders.fetch_add(1, Ordering::Relaxed);
    }

    pub fn refused(&self) {
        self.refused.fetch_add(1, Ordering::Relaxed);
    }
}

/// The row counts last asked for, and when.
struct Counted {
    at: Instant,
    rows: BTreeMap<String, u64>,
    /// The sessions that haven't ended, by provider (counted with the rows).
    sessions: BTreeMap<String, u64>,
    /// How many people there are, and how many have each role.
    people: (u64, BTreeMap<String, u64>),
    /// The outbox and inbox of each service (WC-26b).
    messages: BTreeMap<String, Stats>,
    /// When each scheduled flow is due and last ran (WC-32).
    schedules: BTreeMap<String, Entry>,
}

/// What one count of the rows gives: the rows of each collection, the live sessions by provider, the people and their roles, each
/// service's messages, and the scheduled flows.
type Counts = (BTreeMap<String, u64>, BTreeMap<String, u64>, (u64, BTreeMap<String, u64>), BTreeMap<String, Stats>, BTreeMap<String, Entry>);

/// Everything status needs, built once at start.
pub struct Status {
    started: DateTime<Utc>,
    began: Instant,
    pages: usize,
    /// The counts of `webcraft_export::check`, by kind of problem; the site doesn't change while it is served.
    problems: BTreeMap<String, u64>,
    /// The island scripts allowed by hash and those that don't run (#85b), worked out at start.
    island_scripts: (usize, usize),
    /// By flow index, beside the flow ids.
    flows: Vec<(String, FlowCounters)>,
    /// The pages that show data, by slug (from the site file).
    pages_shown: BTreeMap<String, PageCounters>,
    counted: tokio::sync::Mutex<Option<Counted>>,
    /// How many times the rows were counted (for the test of the once-a-second rule).
    count_runs: AtomicU64,
}

/// A kind of problem as a word: the name of its variant in snake case. Only the variant's name is read, never what it holds.
fn kind_of(problem: &webcraft_export::Problem) -> String {
    let debug = format!("{problem:?}");
    let name: String = debug.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
    let mut out = String::new();
    for (i, c) in name.chars().enumerate() {
        if c.is_ascii_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

impl Status {
    pub fn new<'a>(site: &Site, data_pages: impl Iterator<Item = &'a str>) -> Self {
        let mut problems = BTreeMap::new();
        for p in webcraft_export::check(site) {
            *problems.entry(kind_of(&p)).or_insert(0) += 1;
        }
        let flows = site.backend.flows.iter().map(|f| (f.id.clone(), FlowCounters::default())).collect();
        Self {
            started: Utc::now(),
            began: Instant::now(),
            pages: site.pages.len(),
            problems,
            island_scripts: (0, 0),
            flows,
            pages_shown: data_pages.map(|slug| (slug.to_owned(), PageCounters::default())).collect(),
            counted: tokio::sync::Mutex::new(None),
            count_runs: AtomicU64::new(0),
        }
    }

    /// With the counts of island scripts allowed by hash and of those that don't run (`crate::islands`).
    pub(crate) fn with_island_scripts(mut self, allowed: usize, blocked: usize) -> Self {
        self.island_scripts = (allowed, blocked);
        self
    }

    /// The counters of the flow at `index` in the site's list.
    pub fn flow(&self, index: usize) -> Option<&FlowCounters> {
        self.flows.get(index).map(|(_, c)| c)
    }

    /// The counters of the page `slug`, when it shows data.
    pub fn page(&self, slug: &str) -> Option<&PageCounters> {
        self.pages_shown.get(slug)
    }

    /// How many times the rows have been counted since the start.
    pub fn row_count_runs(&self) -> u64 {
        self.count_runs.load(Ordering::Relaxed)
    }

    /// The size of every service's database file and its write-ahead log, in bytes.
    fn db_bytes(st: &AppState) -> u64 {
        st.all_dbs().iter().map(|(_, db)| db.bytes()).sum()
    }

    /// The rows of each collection and each service's messages: kept for a second, and counted by one task at a time.
    async fn rows(&self, st: &AppState) -> Option<Counts> {
        let mut kept = self.counted.lock().await;
        if let Some(c) = kept.as_ref()
            && c.at.elapsed() < COUNT_KEPT
        {
            return Some((c.rows.clone(), c.sessions.clone(), c.people.clone(), c.messages.clone(), c.schedules.clone()));
        }
        self.count_runs.fetch_add(1, Ordering::Relaxed);
        let now = (st.clock)();
        let mut rows = BTreeMap::new();
        let mut messages = BTreeMap::new();
        let mut scheduled = BTreeMap::new();
        for id in st.local_ids() {
            scheduled.extend(schedules::stats(st, &id).await.ok()?);
            let stats = match st.db_of(&id) {
                Some(db) => {
                    rows.extend(db.count_rows().await.ok()?);
                    messages::stats(db, now).await.ok()?
                }
                None => Stats::default(),
            };
            messages.insert(id, stats);
        }
        // Sign-in is kept in the front service's database.
        let (sessions, people) = match (&st.auth, &st.db) {
            (Some(_), Some(db)) => {
                (crate::people::sessions_live(db, Utc::now().timestamp()).await.ok()?, crate::people::people_counts(db).await.ok()?)
            }
            _ => (BTreeMap::new(), (0, BTreeMap::new())),
        };
        *kept = Some(Counted {
            at: Instant::now(),
            rows: rows.clone(),
            sessions: sessions.clone(),
            people: people.clone(),
            messages: messages.clone(),
            schedules: scheduled.clone(),
        });
        Some((rows, sessions, people, messages, scheduled))
    }

    /// The answer, or `None` when the database couldn't be read.
    pub(crate) async fn body(&self, st: &AppState) -> Option<Value> {
        let (rows, sessions, (people, by_role), messages, scheduled) = self.rows(st).await?;
        let seconds = |t: DateTime<Utc>| t.to_rfc3339_opts(SecondsFormat::Secs, true);
        let mut flows = Map::new();
        for (id, c) in &self.flows {
            let last = c.last_failure.load(Ordering::Relaxed);
            let last = DateTime::from_timestamp(last, 0).filter(|_| last > 0).map(seconds);
            flows.insert(
                id.clone(),
                json!({
                    "runs": c.runs.load(Ordering::Relaxed),
                    "failures": c.failures.load(Ordering::Relaxed),
                    "refused": c.refused.load(Ordering::Relaxed),
                    "last_failure": last,
                }),
            );
        }
        let pages: Map<String, Value> = self
            .pages_shown
            .iter()
            .map(|(slug, c)| (slug.clone(), json!({ "renders": c.renders.load(Ordering::Relaxed), "refused": c.refused.load(Ordering::Relaxed) })))
            .collect();
        let schedules: Map<String, Value> = scheduled
            .iter()
            .map(|(id, e)| {
                let last = e.last_run.and_then(schedules::said);
                (id.clone(), json!({ "every": e.every, "due": schedules::said(e.due), "last_run": last, "failed_tries": e.attempts }))
            })
            .collect();
        let services: Map<String, Value> = messages
            .iter()
            .map(|(id, m)| {
                // What a service run apart (WC-26c) has with its peers and refused from them; nothing of either in a process that runs
                // every service.
                let mut peers = Map::new();
                let mut refused = [0u64; 4];
                if let Some(cluster) = &st.cluster {
                    refused = cluster.refused().counts();
                    for (peer, state) in &cluster.peers {
                        let s = cluster.stats(state);
                        let at = s.last_delivered.and_then(|t| DateTime::from_timestamp(t, 0)).map(seconds);
                        peers.insert(
                            peer.clone(),
                            json!({ "last_delivered": at, "failures": s.failures, "last_failure_reason": s.last_failure_reason }),
                        );
                    }
                }
                let entry = json!({
                    "outbox": { "waiting": m.waiting, "oldest_age_s": m.oldest_age_s, "dead": m.dead },
                    "inbox": { "count": m.inbox },
                    "peers": peers,
                    "refused": { "signature": refused[0], "timestamp": refused[1], "format": refused[2], "unknown": refused[3] },
                });
                (id.clone(), entry)
            })
            .collect();
        let mut body = json!({
            "version": VERSION,
            "webcraft": env!("CARGO_PKG_VERSION"),
            "started": seconds(self.started),
            "uptime_s": self.began.elapsed().as_secs(),
            "site": {
                "pages": self.pages,
                "problems": self.problems,
                "island_scripts": { "allowed": self.island_scripts.0, "blocked": self.island_scripts.1 },
            },
            "flows": flows,
            "pages": pages,
            "storage": {
                "db_bytes": Self::db_bytes(st),
                "rows": rows,
                // The files Notify writes for the operator's mail program; a service's `outbox` is its messages.
                "mail": { "waiting": st.outbox_waiting(), "limit": MAX_OUTBOX },
            },
            "schedules": schedules,
            "services": services,
            "rate": { "limited": st.limiter.limited() },
            "canary": st.canary.status().await,
            "sealing": st.sealing.status().await,
            "alerts": st.alerts.json(),
        });
        // Sign-in, when the site has providers: counts per provider, by the provider's id from the site file.
        if let (Some(auth), Some(object)) = (&st.auth, body.as_object_mut()) {
            let mut providers = Map::new();
            for (id, sign_ins, refused) in auth.counts() {
                let live = sessions.get(&id).copied().unwrap_or(0);
                providers.insert(id, json!({ "sign_ins": sign_ins, "refused": refused, "sessions": live }));
            }
            object.insert("auth".to_owned(), Value::Object(providers));
            // Counts only, and only of the roles the site declares (each is there, with 0 when no one has it).
            let roles: Map<String, Value> = st.site.backend.roles.iter().map(|r| (r.clone(), json!(by_role.get(r).copied().unwrap_or(0)))).collect();
            object.insert("people".to_owned(), json!(people));
            object.insert("roles".to_owned(), Value::Object(roles));
        }
        Some(body)
    }
}

fn reply(status: StatusCode, content_type: &'static str, body: impl Into<Body>) -> Response {
    let mut r = Response::new(body.into());
    *r.status_mut() = status;
    let h = r.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    r
}

/// The status listener's one handler: the status path by GET, a 404 for any other path, a 405 for any other method.
pub async fn handle(State(st): State<std::sync::Arc<AppState>>, req: Request) -> Response {
    if req.uri().path() != STATUS_PATH {
        return reply(StatusCode::NOT_FOUND, "text/plain; charset=utf-8", "Not found.\n");
    }
    if req.method() != Method::GET {
        let mut r = reply(StatusCode::METHOD_NOT_ALLOWED, "text/plain; charset=utf-8", "Only GET is answered here.\n");
        r.headers_mut().insert(header::ALLOW, HeaderValue::from_static("GET"));
        return r;
    }
    match st.status.body(&st).await {
        Some(body) => reply(StatusCode::OK, "application/json", body.to_string()),
        None => {
            st.log("status: the database couldn't be read");
            reply(
                StatusCode::SERVICE_UNAVAILABLE,
                "application/json",
                json!({"version": VERSION, "error": "the database couldn't be read"}).to_string(),
            )
        }
    }
}
