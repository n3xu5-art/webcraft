//! Messages between services, in one process (WC-26b, `docs/design.md` §22.1, §22.2).
//!
//! A `Send` node writes a row into the outbox of its own service's database, **in the transaction of the flow that sends it**, so a
//! flow that fails sends nothing. A dispatcher (one task per service) reads the rows that are due and hands each to the flow that takes
//! its message, **in the transaction of that flow**, which also writes the row's id into the receiving service's inbox. Delivery is
//! therefore at least once, and the inbox makes the effect exactly once: an id that is already there has run, so the row is only
//! deleted. Nothing is ever delivered outside those two transactions. A message for a service that another process runs (WC-26c) is sent to
//! that peer by `crate::peers`, which runs the same [`run_message`] on the receiving side, so the inbox works the same way.
//!
//! - **The outbox, `_webcraft_outbox_events`:** `id` (128 random bits, base64url), `message` (the name), `data` (the wired fields as JSON),
//!   `created`, `attempts`, `next_try` and `dead_reason` (null while the row is waiting). At most `messages.waiting` (`limits.toml`) rows wait; past that a
//!   `Send` fails its flow, and never drops a message.
//! - **The inbox, `_webcraft_inbox`:** the ids that have run, with the day. Rows older than [`INBOX_KEPT`] are dropped: a row is dead
//!   after [`GIVE_UP`], so none can come back after that.
//! - **A fault** (a node fault, a busy database, a flow that took too long) is tried again after `1 s × 2^attempts`, at most
//!   [`BACKOFF_CAP`] seconds; once the row is [`GIVE_UP`] old it is dead, with the last fault in a few words. **Data that doesn't fit the
//!   receiving trigger's fields** is dead at once (it can't get better), and so is a message no flow takes any more. A dead row stays in
//!   the table for the operator (`webcraft-cli messages`).
//! - **Order:** rows are taken oldest first, but a row that faults waits while later ones go by: messages are not ordered.
//!
//! Every value is a bind and every table name is a constant. **`data` may hold what a visitor sent, so it is never logged, listed or
//! put in a status:** a dead row's reason names a field and what it should be, and nothing that was in it.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sqlx::{Row, SqlitePool};
use tokio::sync::Semaphore;
use webcraft_model::{Flow, SITE_SERVICE, Trigger};

use crate::app::AppState;
use crate::flow::{Here, Run, Stop};
use crate::peers::Sent;
use crate::store::{Db, DbFault, Tx, fault};
use crate::value::{Refusal, from_json};

/// How long a row is tried, in seconds, before it is dead: 7 days.
pub const GIVE_UP: i64 = 7 * 24 * 60 * 60;
/// The longest wait between two tries of one row, in seconds.
pub const BACKOFF_CAP: i64 = 5 * 60;
/// How long an inbox row is kept, in seconds: twice [`GIVE_UP`].
pub const INBOX_KEPT: i64 = 2 * GIVE_UP;
/// The most flows run from messages at once in one service.
pub const MAX_RUNNING: usize = 16;
/// How often a dispatcher looks for what is due, when nothing woke it.
pub const POLL: Duration = Duration::from_secs(5);
/// The most rows taken in one round.
const BATCH: i64 = 100;
/// The longest reason kept for a dead row, in characters.
const REASON_CHARS: usize = 200;
/// How often the inbox is trimmed, in seconds.
const TRIM_EVERY: i64 = 60 * 60;
const DAY: i64 = 24 * 60 * 60;

const OUTBOX: &str = "CREATE TABLE IF NOT EXISTS _webcraft_outbox_events (
    id TEXT PRIMARY KEY NOT NULL,
    message TEXT NOT NULL,
    data TEXT NOT NULL,
    created INTEGER NOT NULL,
    attempts INTEGER NOT NULL DEFAULT 0,
    next_try INTEGER NOT NULL,
    dead_reason TEXT
)";
const OUTBOX_DUE: &str = "CREATE INDEX IF NOT EXISTS _webcraft_outbox_due ON _webcraft_outbox_events (dead_reason, next_try)";
const INBOX: &str = "CREATE TABLE IF NOT EXISTS _webcraft_inbox (
    id TEXT PRIMARY KEY NOT NULL,
    received INTEGER NOT NULL
)";

/// Makes the outbox and the inbox, when they aren't there.
pub async fn create_tables(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    for sql in [OUTBOX, OUTBOX_DUE, INBOX] {
        sqlx::query(sql).execute(pool).await?;
    }
    Ok(())
}

/// What the tests may reach in, and nothing a command line has: how often a dispatcher looks, and two faults to cause.
#[doc(hidden)]
#[derive(Clone)]
pub struct Seams {
    /// How often a dispatcher, and the runner of scheduled flows, looks for what is due when nothing woke it. [`POLL`] in the command line.
    pub poll: Duration,
    /// How many times to stop a delivery after the receiver has committed and before the outbox row is deleted, as a crash there
    /// would. Zero in the command line.
    pub crash_after_commit: Arc<AtomicU32>,
    /// How many deliveries, and runs of scheduled flows, to fail with a node fault before the flow runs. Zero in the command line.
    pub fault: Arc<AtomicU32>,
}

impl Default for Seams {
    fn default() -> Self {
        Self { poll: POLL, crash_after_commit: Arc::new(AtomicU32::new(0)), fault: Arc::new(AtomicU32::new(0)) }
    }
}

/// One use of a counted seam: true when there was one to use.
pub(crate) fn take(counter: &AtomicU32) -> bool {
    counter.try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1)).is_ok()
}

/// Why a row wasn't written.
#[derive(Debug)]
pub enum Push {
    /// As many rows as the operator allows (`messages.waiting`) wait already.
    Full,
    Db(DbFault),
}

/// Writes one row into the outbox, in the sending flow's transaction `tx`. `data` is the fields as JSON.
/// At most `most` rows wait (`messages.waiting`); `None` is no limit, and then nothing is counted.
pub async fn push(tx: &mut Tx, message: &str, data: &str, now: i64, most: crate::limits::Most) -> Result<(), Push> {
    if let Some(most) = most.map(|m| i64::try_from(m).unwrap_or(i64::MAX)) {
        let waiting: i64 = sqlx::query("SELECT COUNT(*) FROM (SELECT 1 FROM _webcraft_outbox_events WHERE dead_reason IS NULL LIMIT ?1)")
            .bind(most)
            .fetch_one(&mut **tx)
            .await
            .and_then(|r| r.try_get(0))
            .map_err(|e| Push::Db(fault(&e)))?;
        if waiting >= most {
            return Err(Push::Full);
        }
    }
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|_| Push::Db(DbFault::Other))?;
    let id = URL_SAFE_NO_PAD.encode(bytes);
    sqlx::query("INSERT INTO _webcraft_outbox_events (id, message, data, created, attempts, next_try) VALUES (?1, ?2, ?3, ?4, 0, ?4)")
        .bind(id)
        .bind(message)
        .bind(data)
        .bind(now)
        .execute(&mut **tx)
        .await
        .map_err(|e| Push::Db(fault(&e)))?;
    Ok(())
}

/// Writes `id` into the inbox in the receiving flow's transaction. False when it was there already: the message ran before.
async fn inbox_take(tx: &mut Tx, id: &str, now: i64) -> Result<bool, DbFault> {
    // The day is enough to trim by, and the second a tip came in is nobody's to find later (`docs/design.md` §27.3).
    let day = now.div_euclid(DAY).saturating_mul(DAY);
    let done = sqlx::query("INSERT INTO _webcraft_inbox (id, received) VALUES (?1, ?2) ON CONFLICT (id) DO NOTHING")
        .bind(id)
        .bind(day)
        .execute(&mut **tx)
        .await
        .map_err(|e| fault(&e))?;
    Ok(done.rows_affected() == 1)
}

/// What the operator's status says of one service's outbox and inbox.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub waiting: u64,
    /// Seconds since the oldest waiting row was made; 0 when none waits.
    pub oldest_age_s: u64,
    pub dead: u64,
    pub inbox: u64,
}

/// Counts only: no row is read beyond its age.
pub async fn stats(db: &Db, now: i64) -> Result<Stats, DbFault> {
    if !db.messaging() {
        return Ok(Stats::default());
    }
    let waiting = sqlx::query("SELECT COUNT(*), MIN(created) FROM _webcraft_outbox_events WHERE dead_reason IS NULL")
        .fetch_one(db.reader())
        .await
        .map_err(|e| fault(&e))?;
    let count: i64 = waiting.try_get(0).map_err(|e| fault(&e))?;
    let oldest: Option<i64> = waiting.try_get(1).map_err(|e| fault(&e))?;
    let one = |sql: &'static str| async move {
        let n: i64 = sqlx::query(sql).fetch_one(db.reader()).await.and_then(|r| r.try_get(0)).map_err(|e| fault(&e))?;
        Ok::<u64, DbFault>(u64::try_from(n).unwrap_or(0))
    };
    let dead = one("SELECT COUNT(*) FROM _webcraft_outbox_events WHERE dead_reason IS NOT NULL").await?;
    let inbox = one("SELECT COUNT(*) FROM _webcraft_inbox").await?;
    Ok(Stats {
        waiting: u64::try_from(count).unwrap_or(0),
        oldest_age_s: oldest.map_or(0, |c| u64::try_from(now.saturating_sub(c)).unwrap_or(0)),
        dead,
        inbox,
    })
}

/// An outbox row that is due.
struct Due {
    id: String,
    message: String,
    data: String,
    created: i64,
    attempts: i64,
}

/// How one delivery ended.
pub(crate) enum Outcome {
    /// The receiving flow ran and committed.
    Delivered,
    /// The id was in the inbox: it ran before.
    Again,
    /// It can't get better: dead, with the reason.
    Dead(String),
    /// A fault: try again later, or die if the row is old enough.
    Retry(String),
}

/// How long to wait before the next try, in seconds, after `attempts` that failed before this one.
pub(crate) fn backoff(attempts: i64) -> i64 {
    (1i64 << attempts.clamp(0, 20)).min(BACKOFF_CAP)
}

/// A text for a reason or a log line: no control character, at most `max` characters.
pub fn plain(text: &str, max: usize) -> String {
    text.chars().filter(|c| !c.is_control()).take(max).collect()
}

pub(crate) fn refusal(r: &Refusal) -> String {
    if r.field.is_empty() { r.why.clone() } else { format!("{} {}", r.field, r.why) }
}

async fn due(db: &Db, now: i64) -> Result<Vec<Due>, DbFault> {
    let rows = sqlx::query(
        "SELECT id, message, data, created, attempts FROM _webcraft_outbox_events WHERE dead_reason IS NULL AND next_try <= ?1 ORDER BY created, rowid LIMIT ?2",
    )
    .bind(now)
    .bind(BATCH)
    .fetch_all(db.pool())
    .await
    .map_err(|e| fault(&e))?;
    let mut out = Vec::new();
    for r in rows {
        out.push(Due {
            id: r.try_get(0).map_err(|e| fault(&e))?,
            message: r.try_get(1).map_err(|e| fault(&e))?,
            data: r.try_get(2).map_err(|e| fault(&e))?,
            created: r.try_get(3).map_err(|e| fault(&e))?,
            attempts: r.try_get(4).map_err(|e| fault(&e))?,
        });
    }
    Ok(out)
}

/// The service whose flow takes the message, and the flow.
pub(crate) fn taker<'a>(st: &'a AppState, message: &str) -> Option<(&'a str, &'a Flow)> {
    let flow = st.site.backend.flow_taking(message)?;
    Some((st.site.backend.service_of_flow(&flow.id).unwrap_or(SITE_SERVICE), flow))
}

/// Takes one row to the flow that takes its message: in this process when the receiving service is run here, else to its peer over
/// CloudEvents (WC-26c, `crate::peers`).
async fn deliver(st: &AppState, sender: &str, row: &Due, slots: &BTreeMap<String, Arc<Semaphore>>) -> Outcome {
    let Some((receiver, flow)) = taker(st, &row.message) else { return Outcome::Dead("no flow takes it".to_owned()) };
    if row.data.len() > st.limits.data_bytes() {
        return Outcome::Dead(format!("the data is over {} KiB", st.limits.data_bytes() / 1024));
    }
    let object = match serde_json::from_str::<serde_json::Value>(&row.data) {
        Ok(serde_json::Value::Object(o)) => o,
        _ => return Outcome::Dead("the data isn't a JSON object".to_owned()),
    };
    if !st.is_local(receiver) {
        return remote(st, sender, receiver, row, object).await;
    }
    run_message(st, receiver, flow, &row.id, &object, slots).await
}

/// Sends one row to the peer that runs the receiving service.
async fn remote(st: &AppState, sender: &str, receiver: &str, row: &Due, object: serde_json::Map<String, serde_json::Value>) -> Outcome {
    let Some(cluster) = &st.cluster else { return Outcome::Dead("the flow that takes it can't be run".to_owned()) };
    match cluster.send(st, sender, receiver, &row.id, &row.message, object).await {
        Sent::Delivered | Sent::Again => Outcome::Delivered,
        Sent::Dead(reason) => Outcome::Dead(reason),
        Sent::Retry(reason) => Outcome::Retry(reason),
    }
}

/// Runs the flow `flow` of `receiver` for the message `id` whose data is `object`, in one transaction that also writes the id into the
/// receiving service's inbox. The same for a message handed over in this process and for one that came in as a CloudEvent.
pub(crate) async fn run_message(
    st: &AppState,
    receiver: &str,
    flow: &Flow,
    id: &str,
    object: &serde_json::Map<String, serde_json::Value>,
    slots: &BTreeMap<String, Arc<Semaphore>>,
) -> Outcome {
    let (Trigger::Message { fields, .. }, Some(db)) = (&flow.trigger, st.db_of(receiver)) else {
        return Outcome::Dead("the flow that takes it can't be run".to_owned());
    };
    // The same reading a request gets: each field judged by its kind, and nothing the trigger doesn't name.
    let request = match from_json(fields, object) {
        Ok(r) => r,
        Err(r) => return Outcome::Dead(refusal(&r)),
    };
    // At most `MAX_RUNNING` flows run from messages at once in a service.
    let _slot = match slots.get(receiver) {
        Some(s) => s.acquire().await.ok(),
        None => None,
    };
    if take(&st.seams.fault) {
        return Outcome::Retry("a fault was made for a test".to_owned());
    }
    let now = (st.clock)();
    let mut tx = match db.begin().await {
        Ok(tx) => tx,
        Err(f) => return Outcome::Retry(f.word().to_owned()),
    };
    match inbox_take(&mut tx, id, now).await {
        Ok(true) => {}
        // It ran before: dropping the transaction rolls it back, and the caller only deletes the row.
        Ok(false) => return Outcome::Again,
        Err(f) => return Outcome::Retry(f.word().to_owned()),
    }
    // A flow run from a message counts in the status like one run from a request: `runs`, and `failures` when it ends in a fault.
    let counters = st.site.backend.flows.iter().position(|f| f.id == flow.id).and_then(|index| st.status.flow(index));
    counters.inspect(|c| c.ran());
    let failed = || counters.inspect(|c| c.failed());
    let run =
        Run::new(&st.site, flow, Some(db), request).begun(tx).sealing(&st.sealing).within(&st.limits).at((st.clock)(), st.data.today((st.clock)()));
    let run = match st.wakes.get(receiver) {
        Some(wake) => run.here(Here { service: receiver, clock: &st.clock, wake }),
        None => run,
    };
    match crate::limits::within(crate::Limits::time(st.limits.flow_seconds), run.run()).await.ok_or(()) {
        // A message-run flow has no one to answer: its `Respond` is ignored, and its `Notify` is written now that it has committed.
        Ok(Ok(done)) => {
            st.write_notifications(&flow.id, &done.outbox);
            Outcome::Delivered
        }
        Ok(Err(stop @ Stop::Refused(_))) => Outcome::Dead(stop.reason()),
        Ok(Err(stop @ Stop::NotFound)) => Outcome::Retry(stop.reason()),
        Ok(Err(stop)) => {
            failed();
            Outcome::Retry(stop.reason())
        }
        Err(_) => {
            failed();
            Outcome::Retry("the flow took too long".to_owned())
        }
    }
}

/// Records how a delivery ended in the sending service's outbox. True when the row left the table.
async fn settle(st: &AppState, sender: &str, db: &Db, row: &Due, outcome: Outcome, now: i64) -> bool {
    match outcome {
        Outcome::Delivered | Outcome::Again => {
            if matches!(outcome, Outcome::Delivered) && take(&st.seams.crash_after_commit) {
                return false;
            }
            // When this fails the row stays, and the next try finds the id in the inbox and only deletes.
            sqlx::query("DELETE FROM _webcraft_outbox_events WHERE id = ?1").bind(&row.id).execute(db.pool()).await.is_ok()
        }
        Outcome::Dead(reason) => {
            kill(st, sender, db, row, &reason).await;
            false
        }
        Outcome::Retry(reason) => {
            if now.saturating_sub(row.created) >= GIVE_UP {
                kill(st, sender, db, row, &reason).await;
            } else {
                let _ =
                    sqlx::query("UPDATE _webcraft_outbox_events SET attempts = attempts + 1, next_try = ?1 WHERE id = ?2 AND dead_reason IS NULL")
                        .bind(now.saturating_add(backoff(row.attempts)))
                        .bind(&row.id)
                        .execute(db.pool())
                        .await;
            }
            false
        }
    }
}

/// Marks a row dead and logs one line: the service, the message's name and the reason, never the data.
async fn kill(st: &AppState, sender: &str, db: &Db, row: &Due, reason: &str) {
    let reason = plain(reason, REASON_CHARS);
    let done = sqlx::query("UPDATE _webcraft_outbox_events SET attempts = attempts + 1, dead_reason = ?1 WHERE id = ?2 AND dead_reason IS NULL")
        .bind(&reason)
        .bind(&row.id)
        .execute(db.pool())
        .await;
    if done.is_ok() {
        st.log(&format!("service {sender}: the message {} is dead: {reason}", plain(&row.message, 64)));
    }
}

/// One round for `service`: the rows that are due, oldest first, each to its flow. True when it should look again at once.
async fn round(st: &Arc<AppState>, service: &str, slots: &Arc<BTreeMap<String, Arc<Semaphore>>>) -> bool {
    let Some(db) = st.db_of(service) else { return false };
    let now = (st.clock)();
    let Ok(rows) = due(db, now).await else { return false };
    let full = i64::try_from(rows.len()).is_ok_and(|n| n >= BATCH);
    let mut left = 0usize;
    // The rows of a round run side by side (the slots bound them); a row is settled when its own delivery is.
    let mut tasks = tokio::task::JoinSet::new();
    for row in rows {
        let (st, slots, service) = (st.clone(), slots.clone(), service.to_owned());
        tasks.spawn(async move {
            let outcome = deliver(&st, &service, &row, &slots).await;
            match st.db_of(&service) {
                Some(db) => settle(&st, &service, db, &row, outcome, (st.clock)()).await,
                None => false,
            }
        });
    }
    while let Some(done) = tasks.join_next().await {
        if done.unwrap_or(false) {
            left += 1;
        }
    }
    full && left > 0
}

/// Drops what the inbox no longer needs.
async fn trim(db: &Db, now: i64) {
    let _ = sqlx::query("DELETE FROM _webcraft_inbox WHERE received < ?1").bind(now.saturating_sub(INBOX_KEPT)).execute(db.pool()).await;
}

/// The dispatcher of one service: woken after a flow that sent commits, and every `poll` otherwise, which also catches whatever is left
/// from before a restart. It holds the state only while it works, so a stopped server is not kept alive by it.
pub async fn dispatcher(weak: std::sync::Weak<AppState>, service: String, wake: Arc<tokio::sync::Notify>, poll: Duration) {
    let mut trimmed = i64::MIN;
    loop {
        let Some(st) = weak.upgrade() else { return };
        let slots = st.slots.clone();
        let again = round(&st, &service, &slots).await;
        let now = (st.clock)();
        if now.saturating_sub(trimmed) >= TRIM_EVERY {
            if let Some(db) = st.db_of(&service) {
                trim(db, now).await;
            }
            trimmed = now;
        }
        drop(st);
        if again {
            continue;
        }
        tokio::select! {
            () = wake.notified() => {}
            () = tokio::time::sleep(poll) => {}
        }
    }
}

/// A semaphore of [`MAX_RUNNING`] for each service.
pub fn slots(services: &[String]) -> BTreeMap<String, Arc<Semaphore>> {
    services.iter().map(|s| (s.clone(), Arc::new(Semaphore::new(MAX_RUNNING)))).collect()
}
