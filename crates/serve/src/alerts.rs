//! Alerts' conditions and their state (WC-22e1, `docs/design.md` §30): which lines the site's counts have crossed, when an alert starts,
//! is said again and clears, and the hourly cap. `crate::channels` (WC-22e2) sends what it says.
//!
//! The counts are read from the status document (WC-22d, [`Reading::from_status`]), never from the site's rows or messages, so an alert can
//! say no more than status may, and every sentence here is fixed words around those values: a site name, flow, service and peer ids,
//! counts, ages and times. A reason a peer or a key gives, a field, a row or an address never reaches an alert.

use std::collections::{BTreeMap, VecDeque};

use chrono::{DateTime, Duration, Utc};
use serde_json::Value;

/// How far back "in the last 10 minutes" looks.
const WINDOW: Duration = Duration::minutes(10);
/// A condition that lasts is said again after this ("still: …").
const AGAIN: Duration = Duration::hours(6);
/// The canary's condition is said again once a day, as its log line is.
const CANARY_AGAIN: Duration = Duration::hours(24);
/// Alerts sent in an hour, per channel, before the rest are held back, unless `alerts.toml` sets `per_hour` (0 is no limit).
pub(crate) const MAX_PER_HOUR: u32 = 10;
/// The failures of one flow within the window that make it "failing".
const FLOW_FAILURES: u64 = 5;
/// Failed tries of a scheduled flow that make it "behind".
const SCHEDULE_TRIES: u64 = 3;
/// Failed tries of a peer within the window, with no delivery, that make it "unreachable".
const PEER_FAILURES: u64 = 5;
/// Requests the rate limit refused within the window that are "a lot".
const RATE_REFUSED: u64 = 100;
/// The two levels a folder or an outbox is "filling" at, in percent.
const LEVELS: [u8; 2] = [80, 95];
/// A sealing key that stops being usable within this is "ending".
const KEY_ENDING: Duration = Duration::days(14);

/// A count since the start, and when the last thing counted happened.
type Tally = (u64, Option<DateTime<Utc>>);

/// The counts alerts look at, read from one status document.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Reading {
    /// Each flow's failures since the start, and when the last was.
    pub flows: BTreeMap<String, Tally>,
    /// Each scheduled flow's failed tries in a row.
    pub schedules: BTreeMap<String, u64>,
    /// The mail folder: waiting, and its limit.
    pub mail: (u64, u64),
    /// Each service's outbox: waiting, and dead.
    pub outboxes: BTreeMap<String, (u64, u64)>,
    /// Each peer of a service run apart, by service and peer id: failed tries since the start, and the last delivery.
    pub peers: BTreeMap<(String, String), Tally>,
    /// Requests the rate limit refused since the start.
    pub limited: u64,
    pub db_bytes: u64,
    pub canary: Canary,
    /// Usable sealing keys, across every list, that stop being usable within 14 days.
    pub keys_ending: u64,
    /// Sends that couldn't be sealed since the start, across every list.
    pub sealing_failed: u64,
}

/// The canary as alerts see it (`docs/status.md`, "The signed canary and mirrors list").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Canary {
    /// Verified and fresh, or no canary at all: nothing to say.
    #[default]
    Fine,
    /// Verified, and signed this many days ago, past the site's `canaryDays`.
    Stale(u64),
    /// There, but its signature doesn't verify.
    Unverified,
}

impl Reading {
    /// The counts in a status document (`docs/status.schema.json`). A part that is missing or of another shape reads as nothing there.
    pub(crate) fn from_status(status: &Value, now: DateTime<Utc>) -> Self {
        let n = |v: &Value| v.as_u64().unwrap_or(0);
        let time = |v: &Value| v.as_str().and_then(|t| DateTime::parse_from_rfc3339(t).ok()).map(|t| t.with_timezone(&Utc));
        let mut r = Reading {
            flows: entries(&status["flows"]).map(|(id, f)| (id.clone(), (n(&f["failures"]), time(&f["last_failure"])))).collect(),
            schedules: entries(&status["schedules"]).map(|(id, s)| (id.clone(), n(&s["failed_tries"]))).collect(),
            mail: (n(&status["storage"]["mail"]["waiting"]), n(&status["storage"]["mail"]["limit"])),
            limited: n(&status["rate"]["limited"]),
            db_bytes: n(&status["storage"]["db_bytes"]),
            ..Reading::default()
        };
        for (service, s) in entries(&status["services"]) {
            r.outboxes.insert(service.clone(), (n(&s["outbox"]["waiting"]), n(&s["outbox"]["dead"])));
            for (peer, p) in entries(&s["peers"]) {
                r.peers.insert((service.clone(), peer.clone()), (n(&p["failures"]), time(&p["last_delivered"])));
            }
        }
        let canary = &status["canary"]["canary"];
        if canary["present"].as_bool() == Some(true) {
            r.canary = if canary["verified"].as_bool() != Some(true) {
                Canary::Unverified
            } else if canary["stale"].as_bool() == Some(true) {
                Canary::Stale(n(&canary["age_days"]))
            } else {
                Canary::Fine
            };
        }
        for (_, list) in entries(&status["sealing"]) {
            r.sealing_failed = r.sealing_failed.saturating_add(n(&list["failed"]));
            for key in list["keys"].as_array().into_iter().flatten() {
                if key["usable"].as_bool() == Some(true) && time(&key["ends"]).is_some_and(|ends| ends - now <= KEY_ENDING) {
                    r.keys_ending = r.keys_ending.saturating_add(1);
                }
            }
        }
        r
    }
}

/// The entries of a JSON object, or none.
fn entries(v: &Value) -> impl Iterator<Item = (&String, &Value)> {
    v.as_object().into_iter().flat_map(|m| m.iter())
}

/// A line that can be crossed. Its fields are ids from the site file and fixed levels, which an alert may name.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Condition {
    FlowFailing(String),
    ScheduleBehind(String),
    /// The mail folder (`None`) or a service's outbox, past a level in percent.
    Filling(Option<String>, u8),
    MessagesDied(String),
    PeerUnreachable(String, String),
    RateLimiting,
    DatabaseLarge,
    Canary,
    KeysEnding,
    SealingFailed,
}

/// What an alert is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Start,
    /// The condition has lasted 6 hours (a day for the canary) since it was last said.
    Still,
    Cleared,
}

/// One alert: the condition, what it is, and its whole text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Alert {
    pub condition: Condition,
    pub kind: Kind,
    pub text: String,
}

/// The conditions over time: called once a minute with the counts, it says which alerts are due.
pub(crate) struct Checker {
    site: String,
    /// `db_alert_mb` from `alerts.toml`, in bytes; `None` when not set.
    db_alert: Option<u64>,
    /// The readings of the last 10 minutes, oldest first.
    samples: VecDeque<(DateTime<Utc>, Reading)>,
    /// Each condition that holds, and when it was last said.
    active: BTreeMap<Condition, DateTime<Utc>>,
    /// How many messages may wait in a service's outbox (`messages.waiting` in `limits.toml`); `None` is no limit, so never "filling".
    outbox_limit: Option<u64>,
}

impl Checker {
    pub(crate) fn new(site: &str, db_alert_mb: Option<u64>) -> Self {
        Self {
            site: site.to_owned(),
            db_alert: db_alert_mb.map(|mb| mb.saturating_mul(1_000_000)),
            samples: VecDeque::new(),
            active: BTreeMap::new(),
            outbox_limit: crate::Limits::default().messages_waiting,
        }
    }

    /// Says how many messages may wait in a service's outbox (`messages.waiting`).
    pub(crate) fn outboxes_hold(mut self, most: crate::limits::Most) -> Self {
        self.outbox_limit = most;
        self
    }

    /// The alerts due at `now` given `reading`, in the order of their conditions.
    pub(crate) fn check(&mut self, now: DateTime<Utc>, reading: Reading) -> Vec<Alert> {
        self.samples.push_back((now, reading));
        while self.samples.front().is_some_and(|(t, _)| now - *t > WINDOW) {
            self.samples.pop_front();
        }
        let (Some((_, then)), Some((_, current))) = (self.samples.front(), self.samples.back()) else { return Vec::new() };
        let holding = self.conditions(then, current, now);
        let mut out = Vec::new();
        for (condition, text) in &holding {
            match self.active.get(condition) {
                None => {
                    self.active.insert(condition.clone(), now);
                    out.push(Alert { condition: condition.clone(), kind: Kind::Start, text: text.clone() });
                }
                Some(said) => {
                    let again = if *condition == Condition::Canary { CANARY_AGAIN } else { AGAIN };
                    if now - *said >= again {
                        self.active.insert(condition.clone(), now);
                        out.push(Alert { condition: condition.clone(), kind: Kind::Still, text: format!("still: {text}") });
                    }
                }
            }
        }
        let cleared: Vec<Condition> = self.active.keys().filter(|c| !holding.contains_key(*c)).cloned().collect();
        for condition in cleared {
            self.active.remove(&condition);
            let text = format!("cleared: {}", self.cleared_text(&condition));
            out.push(Alert { condition, kind: Kind::Cleared, text });
        }
        out.sort_by(|a, b| a.condition.cmp(&b.condition));
        out
    }

    /// Each condition that holds now, with the sentence that says it.
    fn conditions(&self, then: &Reading, now_reading: &Reading, now: DateTime<Utc>) -> BTreeMap<Condition, String> {
        let site = &self.site;
        let up = |now: u64, before: u64| now.saturating_sub(before);
        let mut out = BTreeMap::new();
        for (id, (failures, last)) in &now_reading.flows {
            let n = up(*failures, then.flows.get(id).map_or(0, |f| f.0));
            if n >= FLOW_FAILURES {
                let at = last.map(|t| format!(" (last at {} UTC)", t.format("%H:%M"))).unwrap_or_default();
                out.insert(Condition::FlowFailing(id.clone()), format!("{site}: flow `{id}` failed {n} times in the last 10 minutes{at}."));
            }
        }
        for (id, tries) in &now_reading.schedules {
            if *tries >= SCHEDULE_TRIES {
                out.insert(Condition::ScheduleBehind(id.clone()), format!("{site}: the scheduled flow `{id}` has failed {tries} tries in a row."));
            }
        }
        let mut filling = |place: Option<&String>, waiting: u64, limit: u64| {
            for level in LEVELS {
                if limit > 0 && waiting.saturating_mul(100) >= limit.saturating_mul(u64::from(level)) {
                    let pct = waiting.saturating_mul(100) / limit;
                    let what = place_words(place);
                    out.insert(Condition::Filling(place.cloned(), level), format!("{site}: {what} holds {waiting} of {limit} messages ({pct}%)."));
                }
            }
        };
        filling(None, now_reading.mail.0, now_reading.mail.1);
        for (service, (waiting, _)) in &now_reading.outboxes {
            filling(Some(service), *waiting, self.outbox_limit.unwrap_or(0));
        }
        for (service, (_, dead)) in &now_reading.outboxes {
            let n = up(*dead, then.outboxes.get(service).map_or(0, |o| o.1));
            if n > 0 {
                let messages = if n == 1 { "message" } else { "messages" };
                out.insert(
                    Condition::MessagesDied(service.clone()),
                    format!("{site}: {n} {messages} of service `{service}` gave up in the last 10 minutes; `webcraft-cli messages list` shows them."),
                );
            }
        }
        for ((service, peer), (failures, delivered)) in &now_reading.peers {
            let n = up(*failures, then.peers.get(&(service.clone(), peer.clone())).map_or(0, |p| p.0));
            let delivered_lately = delivered.is_some_and(|t| now - t <= WINDOW);
            if n >= PEER_FAILURES && !delivered_lately {
                out.insert(
                    Condition::PeerUnreachable(service.clone(), peer.clone()),
                    format!("{site}: service `{service}` can't reach its peer `{peer}` ({n} failed tries in the last 10 minutes)."),
                );
            }
        }
        let n = up(now_reading.limited, then.limited);
        if n >= RATE_REFUSED {
            out.insert(Condition::RateLimiting, format!("{site}: the rate limit refused {n} requests in the last 10 minutes."));
        }
        if let Some(limit) = self.db_alert
            && now_reading.db_bytes > limit
        {
            let (mb, limit_mb) = (now_reading.db_bytes / 1_000_000, limit / 1_000_000);
            out.insert(Condition::DatabaseLarge, format!("{site}: the database is {mb} MB, past the {limit_mb} MB set in alerts.toml."));
        }
        match now_reading.canary {
            Canary::Fine => {}
            Canary::Stale(days) => {
                out.insert(Condition::Canary, format!("{site}: the canary is {days} days old."));
            }
            Canary::Unverified => {
                out.insert(Condition::Canary, format!("{site}: the canary doesn't verify."));
            }
        }
        if now_reading.keys_ending > 0 {
            let n = now_reading.keys_ending;
            let keys = if n == 1 { "sealing key stops" } else { "sealing keys stop" };
            out.insert(Condition::KeysEnding, format!("{site}: {n} {keys} being usable within 14 days."));
        }
        let n = up(now_reading.sealing_failed, then.sealing_failed);
        if n > 0 {
            let sends = if n == 1 { "send" } else { "sends" };
            out.insert(Condition::SealingFailed, format!("{site}: {n} {sends} couldn't be sealed in the last 10 minutes."));
        }
        out
    }

    fn cleared_text(&self, condition: &Condition) -> String {
        let site = &self.site;
        match condition {
            Condition::FlowFailing(id) => format!("{site}: flow `{id}` is no longer failing."),
            Condition::ScheduleBehind(id) => format!("{site}: the scheduled flow `{id}` is running again."),
            Condition::Filling(place, level) => format!("{site}: {} is below {level}% full.", place_words(place.as_ref())),
            Condition::MessagesDied(service) => format!("{site}: no more messages of service `{service}` gave up in the last 10 minutes."),
            Condition::PeerUnreachable(service, peer) => format!("{site}: service `{service}` reaches its peer `{peer}` again."),
            Condition::RateLimiting => format!("{site}: the rate limit is refusing few requests again."),
            Condition::DatabaseLarge => format!("{site}: the database is back under the size set in alerts.toml."),
            Condition::Canary => format!("{site}: the canary is fresh and verifies."),
            Condition::KeysEnding => format!("{site}: no sealing key stops being usable within 14 days."),
            Condition::SealingFailed => format!("{site}: no send failed to be sealed in the last 10 minutes."),
        }
    }
}

/// The mail folder, or a service's outbox, in words.
fn place_words(place: Option<&String>) -> String {
    match place {
        None => "the mail folder".to_owned(),
        Some(service) => format!("the outbox of service `{service}`"),
    }
}

/// What the cap does with one alert.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Admit {
    Send,
    /// The first alert past the cap: send this in its place, and hold the rest back until the hour ends.
    Pause(String),
    Hold,
}

/// At most [`MAX_PER_HOUR`] alerts an hour on one channel (§30.1, "No flood").
pub(crate) struct Cap {
    /// The most alerts an hour (`per_hour` in `alerts.toml`); `None` is no limit.
    most: Option<u32>,
    hour_began: Option<DateTime<Utc>>,
    sent: u32,
    paused: bool,
    /// Alerts held back since the start, for status (WC-22e2).
    pub held_back: u64,
}

impl Default for Cap {
    fn default() -> Self {
        Self::holding(Some(MAX_PER_HOUR))
    }
}

impl Cap {
    /// At most `most` alerts an hour; `None` is no limit.
    pub(crate) fn holding(most: Option<u32>) -> Self {
        Self { most, hour_began: None, sent: 0, paused: false, held_back: 0 }
    }

    pub(crate) fn admit(&mut self, site: &str, now: DateTime<Utc>) -> Admit {
        let began = match self.hour_began {
            Some(began) if now - began < Duration::hours(1) => began,
            _ => {
                self.sent = 0;
                self.paused = false;
                self.hour_began = Some(now);
                now
            }
        };
        let most = self.most.unwrap_or(u32::MAX);
        if self.sent < most {
            self.sent = self.sent.saturating_add(1);
            return Admit::Send;
        }
        self.held_back = self.held_back.saturating_add(1);
        if self.paused {
            return Admit::Hold;
        }
        self.paused = true;
        let until = began + Duration::hours(1);
        Admit::Pause(format!(
            "{site}: more than {most} alerts this hour, so alerts are paused until {} UTC; status counts the ones held back.",
            until.format("%H:%M")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use serde_json::json;

    fn at(minute: i64) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 14, 14, 0, 0).single().expect("a time") + Duration::minutes(minute)
    }

    fn flows(failures: u64, last: Option<i64>) -> Reading {
        Reading { flows: BTreeMap::from([("contact".to_owned(), (failures, last.map(at)))]), ..Reading::default() }
    }

    fn texts(alerts: &[Alert]) -> Vec<&str> {
        alerts.iter().map(|a| a.text.as_str()).collect()
    }

    #[test]
    fn a_failing_flow_starts_once_is_said_again_after_six_hours_and_clears_once() {
        let mut c = Checker::new("contact-site", None);
        assert!(c.check(at(0), flows(0, None)).is_empty());
        assert!(c.check(at(1), flows(4, Some(1))).is_empty(), "4 is under the line");
        assert_eq!(
            texts(&c.check(at(2), flows(7, Some(2)))),
            ["contact-site: flow `contact` failed 7 times in the last 10 minutes (last at 14:02 UTC)."]
        );
        // Lasting is not news.
        for minute in 3..9 {
            assert!(c.check(at(minute), flows(7 + u64::try_from(minute).unwrap_or(0), Some(minute))).is_empty());
        }
        // The window moves on: the failures of minute 1 and before drop out, and the flow stops failing.
        let mut cleared = Vec::new();
        for minute in 9..30 {
            cleared.extend(c.check(at(minute), flows(15, Some(8))));
        }
        assert_eq!(texts(&cleared), ["cleared: contact-site: flow `contact` is no longer failing."]);
    }

    #[test]
    fn a_condition_that_never_clears_is_said_again_after_six_hours() {
        let mut c = Checker::new("s", None);
        let behind = |tries| Reading { schedules: BTreeMap::from([("nightly".to_owned(), tries)]), ..Reading::default() };
        assert_eq!(texts(&c.check(at(0), behind(3))), ["s: the scheduled flow `nightly` has failed 3 tries in a row."]);
        assert!(c.check(at(359), behind(4)).is_empty());
        let again = c.check(at(360), behind(5));
        assert_eq!(again.first().map(|a| a.kind), Some(Kind::Still));
        assert_eq!(texts(&again), ["still: s: the scheduled flow `nightly` has failed 5 tries in a row."]);
        assert_eq!(texts(&c.check(at(361), behind(0))), ["cleared: s: the scheduled flow `nightly` is running again."]);
        // Back again is a new start.
        assert_eq!(c.check(at(362), behind(3)).first().map(|a| a.kind), Some(Kind::Start));
    }

    #[test]
    fn filling_is_said_at_80_and_again_at_95() {
        let mut c = Checker::new("s", None);
        let mail = |waiting| Reading { mail: (waiting, 10_000), ..Reading::default() };
        assert!(c.check(at(0), mail(7_999)).is_empty());
        assert_eq!(texts(&c.check(at(1), mail(8_000))), ["s: the mail folder holds 8000 of 10000 messages (80%)."]);
        assert_eq!(texts(&c.check(at(2), mail(9_600))), ["s: the mail folder holds 9600 of 10000 messages (96%)."]);
        assert_eq!(
            texts(&c.check(at(3), mail(10))),
            ["cleared: s: the mail folder is below 80% full.", "cleared: s: the mail folder is below 95% full."]
        );
        let outbox = Reading { outboxes: BTreeMap::from([("orders".to_owned(), (9_500, 0))]), ..Reading::default() };
        let both = c.check(at(4), outbox);
        assert_eq!(texts(&both).len(), 2, "{both:?}");
        assert!(texts(&both).iter().all(|t| t.starts_with("s: the outbox of service `orders` holds 9500 of 10000 messages (95%).")));
    }

    #[test]
    fn the_other_lines() {
        let mut c = Checker::new("s", Some(100));
        let base = Reading {
            outboxes: BTreeMap::from([("orders".to_owned(), (0, 2))]),
            peers: BTreeMap::from([(("orders".to_owned(), "stock".to_owned()), (0, None))]),
            ..Reading::default()
        };
        assert!(c.check(at(0), base.clone()).is_empty());
        let bad = Reading {
            outboxes: BTreeMap::from([("orders".to_owned(), (0, 3))]),
            peers: BTreeMap::from([(("orders".to_owned(), "stock".to_owned()), (5, None))]),
            limited: 100,
            db_bytes: 100_000_001,
            canary: Canary::Stale(20),
            keys_ending: 1,
            sealing_failed: 2,
            ..Reading::default()
        };
        assert_eq!(
            texts(&c.check(at(1), bad)),
            [
                "s: 1 message of service `orders` gave up in the last 10 minutes; `webcraft-cli messages list` shows them.",
                "s: service `orders` can't reach its peer `stock` (5 failed tries in the last 10 minutes).",
                "s: the rate limit refused 100 requests in the last 10 minutes.",
                "s: the database is 100 MB, past the 100 MB set in alerts.toml.",
                "s: the canary is 20 days old.",
                "s: 1 sealing key stops being usable within 14 days.",
                "s: 2 sends couldn't be sealed in the last 10 minutes.",
            ]
        );
        // A delivery within the window means the peer is reached, whatever failed before it.
        let mut c = Checker::new("s", None);
        c.check(at(0), base.clone());
        let delivered = Reading { peers: BTreeMap::from([(("orders".to_owned(), "stock".to_owned()), (9, Some(at(1))))]), ..base };
        assert!(c.check(at(1), delivered).iter().all(|a| !matches!(a.condition, Condition::PeerUnreachable(..))));
    }

    #[test]
    fn the_canary_is_said_again_once_a_day_not_every_six_hours() {
        let mut c = Checker::new("s", None);
        let stale = Reading { canary: Canary::Unverified, ..Reading::default() };
        assert_eq!(texts(&c.check(at(0), stale.clone())), ["s: the canary doesn't verify."]);
        assert!(c.check(at(6 * 60), stale.clone()).is_empty());
        assert_eq!(c.check(at(24 * 60), stale).first().map(|a| a.kind), Some(Kind::Still));
    }

    #[test]
    fn the_cap_lets_ten_an_hour_through_then_pauses_once() {
        let mut cap = Cap::default();
        for i in 0..10 {
            assert_eq!(cap.admit("s", at(i)), Admit::Send);
        }
        assert_eq!(
            cap.admit("s", at(10)),
            Admit::Pause("s: more than 10 alerts this hour, so alerts are paused until 15:00 UTC; status counts the ones held back.".into())
        );
        assert_eq!(cap.admit("s", at(30)), Admit::Hold);
        assert_eq!(cap.held_back, 2);
        assert_eq!(cap.admit("s", at(60)), Admit::Send, "a new hour");
    }

    #[test]
    fn a_reading_takes_counts_from_status_and_nothing_else() {
        let now = at(0);
        let status = json!({
            "flows": { "contact": { "runs": 9, "failures": 3, "refused": 1, "last_failure": "2026-12-14T13:58:00Z" } },
            "schedules": { "nightly": { "every": "1d", "due": null, "last_run": null, "failed_tries": 2 } },
            "storage": { "db_bytes": 4096, "rows": {}, "mail": { "waiting": 5, "limit": 10000 } },
            "services": { "orders": {
                "outbox": { "waiting": 7, "oldest_age_s": 3, "dead": 1 },
                "inbox": { "count": 0 },
                "peers": { "stock": { "last_delivered": null, "failures": 4, "last_failure_reason": "the peer stock answered 503" } },
                "refused": { "signature": 0, "timestamp": 0, "format": 0, "unknown": 0 }
            } },
            "rate": { "limited": 12 },
            "canary": { "operator_key": null,
                "canary": { "present": true, "verified": true, "signed": "2026-11-01T00:00:00Z", "age_days": 43, "stale": true, "reason": null },
                "mirrors": { "present": false, "verified": false, "signed": null, "age_days": null, "stale": false, "reason": null } },
            "sealing": { "tips": { "keys": [
                { "fingerprint": "AB", "usable": true, "post_quantum": false, "ends": "2026-12-20T00:00:00Z", "reason": null },
                { "fingerprint": "CD", "usable": true, "post_quantum": false, "ends": null, "reason": null },
                { "fingerprint": "EF", "usable": false, "post_quantum": false, "ends": null, "reason": "expired" }
            ], "file_fault": null, "sealed": 4, "failed": 1 } }
        });
        let r = Reading::from_status(&status, now);
        assert_eq!(r.flows["contact"], (3, Some(at(-2))));
        assert_eq!(r.schedules["nightly"], 2);
        assert_eq!(r.mail, (5, 10_000));
        assert_eq!(r.outboxes["orders"], (7, 1));
        assert_eq!(r.peers[&("orders".to_owned(), "stock".to_owned())], (4, None));
        assert_eq!((r.limited, r.db_bytes), (12, 4096));
        assert_eq!(r.canary, Canary::Stale(43));
        assert_eq!((r.keys_ending, r.sealing_failed), (1, 1));
        // An answer with none of it reads as nothing to say.
        assert_eq!(Reading::from_status(&json!({ "version": 1, "error": "the database couldn't be read" }), now), Reading::default());
    }
}
