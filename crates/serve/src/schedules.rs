//! Flows that run on a schedule (WC-32, `docs/design.md` §25).
//!
//! A flow whose trigger is a schedule runs every hour (on the hour), every day (at midnight) or every week (at midnight as Monday
//! begins), all in UTC. Each service keeps a row per scheduled flow in `_webcraft_schedules`, in its own database: when the flow is
//! due, and when it last ran. One task per service looks at the rows and runs what is due, one flow at a time.
//!
//! - **Once for each time.** A run moves `due` to the next time **in the flow's own transaction**. If it commits, that time has run; if
//!   it fails, or the server stops in the middle, nothing it stored stays and the flow is still due. The move names the `due` it
//!   read, so of two processes on one database only one runs it.
//! - **A time that was missed runs once.** A server that was stopped over ten due times runs the flow once when it starts, not ten
//!   times: `due` always moves to the first time after now.
//! - **A fault** (a node fault, a busy database, a flow that took too long) is tried again after `1 s × 2^attempts`, at most
//!   [`BACKOFF_CAP`] seconds, for as long as it takes. A flow that refuses itself (a `Validate`, or a `Get` for a row that isn't there) has
//!   had its turn: it waits for its next time.
//! - **A clock that jumps back** would leave `due` far ahead, and the flow asleep until the clock caught up. A `due` more than two
//!   periods ahead is set again from now.
//!
//! No one is asking, so a scheduled flow has no request, no person and no one to answer: its `Respond` is ignored. Logs name the flow and
//! what went wrong in a few words, never a value.

use std::collections::BTreeMap;
use std::sync::{Arc, Weak};
use std::time::Duration;

use chrono::{DateTime, Days, DurationRound, NaiveDate, NaiveTime, SecondsFormat, TimeDelta, Utc, Weekday};
use sqlx::Row;
use webcraft_model::{Backend, Every, Flow, SITE_SERVICE, Trigger};

use crate::app::AppState;
use crate::flow::{Here, Run, Stop};
use crate::messages::{BACKOFF_CAP, backoff, take};
use crate::store::{Db, DbFault, fault};

const TABLE: &str = "CREATE TABLE IF NOT EXISTS _webcraft_schedules (
    flow TEXT PRIMARY KEY NOT NULL,
    every TEXT NOT NULL,
    due INTEGER NOT NULL,
    next_try INTEGER NOT NULL,
    attempts INTEGER NOT NULL DEFAULT 0,
    last_run INTEGER
)";

/// The word for a schedule, in the table and the status.
fn word(every: Every) -> &'static str {
    match every {
        Every::Hour => "hour",
        Every::Day => "day",
        Every::Week => "week",
    }
}

/// How long it is between two times, in seconds.
fn period(every: Every) -> i64 {
    match every {
        Every::Hour => 60 * 60,
        Every::Day => 24 * 60 * 60,
        Every::Week => 7 * 24 * 60 * 60,
    }
}

/// The first time of the schedule after `now` (seconds since 1970), never `now` itself. A moment `chrono` can't hold is one period on.
pub(crate) fn next_after(every: Every, now: i64) -> i64 {
    let midnight = |d: NaiveDate| d.and_time(NaiveTime::MIN).and_utc().timestamp();
    let next = DateTime::from_timestamp(now, 0).and_then(|t| match every {
        Every::Hour => t.duration_trunc(TimeDelta::hours(1)).ok()?.checked_add_signed(TimeDelta::hours(1)).map(|t| t.timestamp()),
        Every::Day => t.date_naive().succ_opt().map(midnight),
        Every::Week => t.date_naive().week(Weekday::Mon).checked_first_day()?.checked_add_days(Days::new(7)).map(midnight),
    });
    next.unwrap_or_else(|| now.saturating_add(period(every)))
}

/// A time as the log and the status say it.
pub(crate) fn said(at: i64) -> Option<String> {
    DateTime::<Utc>::from_timestamp(at, 0).map(|t| t.to_rfc3339_opts(SecondsFormat::Secs, true))
}

/// A flow that runs on a schedule.
pub(crate) struct Scheduled<'a> {
    /// Its place in the site's list, which is its counters' place in the status.
    index: usize,
    flow: &'a Flow,
    every: Every,
}

/// The scheduled flows of `service`, in the site's order.
pub(crate) fn of_service<'a>(backend: &'a Backend, service: &str) -> Vec<Scheduled<'a>> {
    backend
        .flows
        .iter()
        .enumerate()
        .filter_map(|(index, flow)| match flow.trigger {
            Trigger::Schedule { every } if backend.service_of_flow(&flow.id).unwrap_or(SITE_SERVICE) == service => {
                Some(Scheduled { index, flow, every })
            }
            _ => None,
        })
        .collect()
}

/// Makes the table match the site: a row for each scheduled flow of the service, and no other. A flow that is new, or whose schedule
/// changed, is due at its next time, never at once. A service with no scheduled flow has no table. Gives when each flow is due.
pub(crate) async fn prepare(db: &Db, flows: &[Scheduled<'_>], now: i64) -> Result<Vec<(String, i64)>, DbFault> {
    let no = |e: sqlx::Error| fault(&e);
    let mut tx = db.begin().await?;
    if flows.is_empty() {
        sqlx::query("DROP TABLE IF EXISTS _webcraft_schedules").execute(&mut *tx).await.map_err(no)?;
        tx.commit().await.map_err(no)?;
        return Ok(Vec::new());
    }
    sqlx::query(TABLE).execute(&mut *tx).await.map_err(no)?;
    let mut kept: BTreeMap<String, (String, i64)> = BTreeMap::new();
    for r in sqlx::query("SELECT flow, every, due FROM _webcraft_schedules").fetch_all(&mut *tx).await.map_err(no)? {
        kept.insert(r.try_get(0).map_err(no)?, (r.try_get(1).map_err(no)?, r.try_get(2).map_err(no)?));
    }
    for gone in kept.keys().filter(|id| !flows.iter().any(|s| s.flow.id == **id)) {
        sqlx::query("DELETE FROM _webcraft_schedules WHERE flow = ?1").bind(gone).execute(&mut *tx).await.map_err(no)?;
    }
    let mut out = Vec::new();
    for Scheduled { flow, every, .. } in flows {
        if let Some((was, due)) = kept.get(&flow.id)
            && was == word(*every)
        {
            out.push((flow.id.clone(), *due));
            continue;
        }
        let due = next_after(*every, now);
        sqlx::query(
            "INSERT INTO _webcraft_schedules (flow, every, due, next_try, attempts) VALUES (?1, ?2, ?3, ?3, 0)
             ON CONFLICT (flow) DO UPDATE SET every = excluded.every, due = excluded.due, next_try = excluded.next_try, attempts = 0",
        )
        .bind(&flow.id)
        .bind(word(*every))
        .bind(due)
        .execute(&mut *tx)
        .await
        .map_err(no)?;
        out.push((flow.id.clone(), due));
    }
    tx.commit().await.map_err(no)?;
    Ok(out)
}

/// One scheduled flow's row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub every: String,
    /// When it is due. In the past while a failed run is being tried again.
    pub due: i64,
    pub next_try: i64,
    /// Tries that failed since it was last due.
    pub attempts: i64,
    /// When it last ran to its end.
    pub last_run: Option<i64>,
}

/// Every row of the table, by flow id.
async fn entries(pool: &sqlx::SqlitePool) -> Result<BTreeMap<String, Entry>, DbFault> {
    let no = |e: sqlx::Error| fault(&e);
    let mut out = BTreeMap::new();
    for r in sqlx::query("SELECT flow, every, due, next_try, attempts, last_run FROM _webcraft_schedules").fetch_all(pool).await.map_err(no)? {
        out.insert(
            r.try_get(0).map_err(no)?,
            Entry {
                every: r.try_get(1).map_err(no)?,
                due: r.try_get(2).map_err(no)?,
                next_try: r.try_get(3).map_err(no)?,
                attempts: r.try_get(4).map_err(no)?,
                last_run: r.try_get(5).map_err(no)?,
            },
        );
    }
    Ok(out)
}

/// The scheduled flows of `service` for the operator's status; nothing for a service with none.
pub(crate) async fn stats(st: &AppState, service: &str) -> Result<BTreeMap<String, Entry>, DbFault> {
    match st.db_of(service) {
        Some(db) if !of_service(&st.site.backend, service).is_empty() => entries(db.reader()).await,
        _ => Ok(BTreeMap::new()),
    }
}

/// How one run ended, when it didn't work.
enum Missed {
    /// Another process has run this time.
    Taken,
    /// It can't go better by trying again: it waits for its next time.
    Over(String),
    /// A fault: tried again soon.
    Again(String),
}

/// Runs a flow due at `entry.due`, in one transaction that also moves `due` to its next time.
async fn run(st: &AppState, service: &str, db: &Db, scheduled: &Scheduled<'_>, entry: &Entry, now: i64) -> Result<(), Missed> {
    let Scheduled { index, flow, every } = *scheduled;
    let again = |f: DbFault| Missed::Again(f.word().to_owned());
    let mut tx = db.begin().await.map_err(again)?;
    let moved = sqlx::query("UPDATE _webcraft_schedules SET due = ?1, next_try = ?1, attempts = 0, last_run = ?2 WHERE flow = ?3 AND due = ?4")
        .bind(next_after(every, now))
        .bind(now)
        .bind(&flow.id)
        .bind(entry.due)
        .execute(&mut *tx)
        .await
        .map_err(|e| again(fault(&e)))?;
    if moved.rows_affected() != 1 {
        return Err(Missed::Taken);
    }
    if take(&st.seams.fault) {
        return Err(Missed::Again("a fault was made for a test".to_owned()));
    }
    let counters = st.status.flow(index);
    counters.inspect(|c| c.ran());
    let run = Run::new(&st.site, flow, Some(db), BTreeMap::new())
        .begun(tx)
        .sealing(&st.sealing)
        .within(&st.limits)
        .at((st.clock)(), st.data.today((st.clock)()));
    let run = match st.wakes.get(service) {
        Some(wake) => run.here(Here { service, clock: &st.clock, wake }),
        None => run,
    };
    let missed = match crate::limits::within(crate::Limits::time(st.limits.flow_seconds), run.run()).await.ok_or(()) {
        Ok(Ok(done)) => {
            st.write_notifications(&flow.id, &done.outbox);
            return Ok(());
        }
        Ok(Err(stop @ (Stop::Refused(_) | Stop::NotFound))) => return Err(Missed::Over(stop.reason())),
        Ok(Err(stop)) => Missed::Again(stop.reason()),
        Err(_) => Missed::Again("the flow took too long".to_owned()),
    };
    counters.inspect(|c| c.failed());
    Err(missed)
}

/// One look at the scheduled flows of `service`: runs each that is due, in the site's order.
async fn round(st: &AppState, service: &str) {
    let Some(db) = st.db_of(service) else { return };
    let Ok(rows) = entries(db.pool()).await else { return };
    for scheduled in of_service(&st.site.backend, service) {
        let Scheduled { flow, every, .. } = scheduled;
        let Some(entry) = rows.get(&flow.id) else { continue };
        let now = (st.clock)();
        // The clock went back a long way: `due` was set when it was ahead.
        let asleep = entry.due.saturating_sub(now) > period(every).saturating_mul(2);
        if !asleep {
            let waiting = entry.next_try > now && entry.next_try.saturating_sub(now) <= BACKOFF_CAP;
            if entry.due > now || waiting {
                continue;
            }
        }
        let missed = if asleep { Err(Missed::Over("the clock went back".to_owned())) } else { run(st, service, db, &scheduled, entry, now).await };
        let (sql, at) = match &missed {
            Ok(()) => {
                if entry.attempts > 0 {
                    st.log(&format!("flow {}: its scheduled run worked, after {} that failed", flow.id, entry.attempts));
                }
                continue;
            }
            Err(Missed::Taken) => continue,
            Err(Missed::Over(why)) => {
                st.log(&format!("flow {}: its scheduled run stopped: {why}. It waits for its next time", flow.id));
                ("UPDATE _webcraft_schedules SET due = ?1, next_try = ?1, attempts = 0 WHERE flow = ?2 AND due = ?3", next_after(every, now))
            }
            Err(Missed::Again(why)) => {
                // One line for a row of failures, not one a try.
                if entry.attempts == 0 {
                    st.log(&format!("flow {}: its scheduled run failed: {why}. It is tried again", flow.id));
                }
                (
                    "UPDATE _webcraft_schedules SET next_try = ?1, attempts = attempts + 1 WHERE flow = ?2 AND due = ?3",
                    now.saturating_add(backoff(entry.attempts)),
                )
            }
        };
        // When this fails the flow is still due, and the next look tries it again.
        let _ = sqlx::query(sql).bind(at).bind(&flow.id).bind(entry.due).execute(db.pool()).await;
    }
}

/// Runs the scheduled flows of one service, looking every `poll`. It holds the state only while it works, so a stopped server is not
/// kept alive by it.
pub(crate) async fn runner(weak: Weak<AppState>, service: String, poll: Duration) {
    loop {
        let Some(st): Option<Arc<AppState>> = weak.upgrade() else { return };
        round(&st, &service).await;
        drop(st);
        tokio::time::sleep(poll).await;
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn at(text: &str) -> i64 {
        DateTime::parse_from_rfc3339(text).unwrap().timestamp()
    }

    #[test]
    fn the_next_time_is_on_the_hour_at_midnight_or_as_monday_begins_and_always_later() {
        for (every, now, next) in [
            (Every::Hour, "2026-12-11T10:29:08Z", "2026-12-11T11:00:00Z"),
            (Every::Hour, "2026-12-11T11:00:00Z", "2026-12-11T12:00:00Z"),
            (Every::Hour, "2026-12-31T23:59:59Z", "2027-01-01T00:00:00Z"),
            (Every::Day, "2026-12-11T10:29:08Z", "2026-12-12T00:00:00Z"),
            (Every::Day, "2028-02-28T12:00:00Z", "2028-02-29T00:00:00Z"),
            (Every::Day, "2026-12-12T00:00:00Z", "2026-12-13T00:00:00Z"),
            // 2026-12-11 is a Friday, and 2026-12-14 a Monday.
            (Every::Week, "2026-12-11T10:29:08Z", "2026-12-14T00:00:00Z"),
            (Every::Week, "2026-12-13T23:59:59Z", "2026-12-14T00:00:00Z"),
            (Every::Week, "2026-12-14T00:00:00Z", "2026-12-21T00:00:00Z"),
        ] {
            assert_eq!(next_after(every, at(now)), at(next), "{every:?} {now}");
        }
        // A clock that makes no sense gives a later time and no panic.
        for every in [Every::Hour, Every::Day, Every::Week] {
            assert!(next_after(every, i64::MIN) > i64::MIN && next_after(every, -1) >= 0);
            assert!(next_after(every, 8_210_266_876_799) > 8_210_266_876_799);
            assert_eq!(next_after(every, i64::MAX), i64::MAX);
        }
    }
}
