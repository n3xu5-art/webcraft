//! The operator's limits (`docs/design.md` §38): `limits.toml` in `--data`, beside `alerts.toml` and read the same way. Every limit
//! that keeps a visitor, a peer or a provider from making the server do too much is one of the operator's, not the software's (Nova,
//! 2026-12-23: "Abuse limits are by operator"). Each key defaults to what `serve` did before the file existed, and `0` means no limit:
//! then only the machine bounds it. No file is the defaults; a key the file doesn't know, a value that isn't a whole number, or a key set
//! twice stops the start with the line and why.
//!
//! `webcraft-cli serve --print-limits` writes the file with every key at its default, to start from.

use std::path::Path;
use std::time::Duration;

use crate::ServeError;
use crate::channels::{TomlValue, parse_value, read_small, strip_comment};

/// The operator's limits file, in the data folder.
pub const LIMITS_FILE: &str = "limits.toml";

/// What a limit is: a number, or none (`0` in the file).
pub type Most = Option<u64>;

/// The limits `serve` keeps to. `None` is no limit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Limits {
    /// `posts.burst`: posts in a row one address (or onion circuit) may make before it is slowed.
    pub post_burst: Most,
    /// `posts.per_hour`: posts an hour an address gets back, a little at a time.
    pub post_per_hour: Most,
    /// `posts.peers_remembered`: addresses the post limit remembers at once; past it the table is emptied.
    pub peers_remembered: Most,
    /// `requests.at_once`: requests handled at one time; the rest wait.
    pub requests_at_once: Most,
    /// `requests.body_bytes`: the largest request body read.
    pub body_bytes: Most,
    /// `requests.fields`: the most query or form pairs read from one sign-in request.
    pub request_fields: Most,
    /// `requests.seconds`: how long a request body may take to arrive.
    pub request_seconds: Most,
    /// `pictures.bytes`: the largest request that carries pictures, and the largest picture kept.
    pub picture_bytes: Most,
    /// `pictures.pixels`: the most pixels a picture is opened with.
    pub picture_pixels: Most,
    /// `pictures.seconds`: how long a request that carries pictures may take to arrive.
    pub picture_seconds: Most,
    /// `pictures.arriving`: requests that carry pictures read at one time; one more is asked to come back.
    pub pictures_arriving: Most,
    /// `pictures.opening`: pictures opened at one time; the rest wait.
    pub pictures_opening: Most,
    /// `pictures.kept_bytes`: the bytes of all the pictures kept; past it no more are taken.
    pub pictures_kept_bytes: Most,
    /// `flows.seconds`: how long one flow run may take.
    pub flow_seconds: Most,
    /// `onion.waiting`: connections waiting to send Tor's PROXY line at once (`--onion`).
    pub onion_waiting: Most,
    /// `sign_in.form_bytes`: the largest local sign-in form body read.
    pub sign_in_form_bytes: Most,
    /// `sign_in.param_chars`: the longest `next` or `code` a sign-in takes.
    pub sign_in_param_chars: Most,
    /// `sign_in.failures_remembered`: names whose failed local sign-ins are remembered; past it the oldest are forgotten.
    pub sign_in_failures_remembered: Most,
    /// `sign_in.sessions`: the places where one person can be signed in; past it the one that was used longest ago is signed out.
    pub sign_in_sessions: Most,
    /// `pages.bytes`: the bytes of a filled page written before it is cut short, the rest a "More" link away.
    pub page_bytes: Most,
    /// `pages.rows`: the rows one repeat or month grid reads for a request. None by default.
    pub page_rows: Most,
    /// `flows.steps`: the nodes one flow run may run in all.
    pub flow_steps: Most,
    /// `flows.each`: the times one `ForEach` may go round.
    pub flow_each: Most,
    /// `flows.depth`: how deep loops may nest.
    pub flow_depth: Most,
    /// `flows.seals`: the times one run may seal.
    pub flow_seals: Most,
    /// `outbox.messages`: the messages the outbox holds; past it a `Notify` fails rather than fill the disk.
    pub outbox_messages: Most,
    /// `messages.waiting`: messages between services waiting at once, per receiving service.
    pub messages_waiting: Most,
    /// `messages.wait_seconds`: how long a message between services may wait to be delivered.
    pub message_wait_seconds: Most,
    /// `outside.answer_bytes`: the most bytes of a sign-in provider's or a peer's answer read.
    pub answer_bytes: Most,
}

impl Default for Limits {
    /// What `serve` did before `limits.toml` existed, and does without one; `pages.rows` alone was never limited.
    fn default() -> Self {
        Self {
            post_burst: Some(60),
            post_per_hour: Some(3600),
            peers_remembered: Some(10_000),
            requests_at_once: Some(256),
            body_bytes: Some(64 * 1024),
            request_fields: Some(16),
            request_seconds: Some(10),
            picture_bytes: Some(20 * 1024 * 1024),
            picture_pixels: Some(50_000_000),
            picture_seconds: Some(60),
            pictures_arriving: Some(16),
            pictures_opening: Some(1),
            pictures_kept_bytes: Some(10 * 1024 * 1024 * 1024),
            flow_seconds: Some(15),
            onion_waiting: Some(256),
            sign_in_form_bytes: Some(8 * 1024),
            sign_in_param_chars: Some(2048),
            sign_in_failures_remembered: Some(10_000),
            sign_in_sessions: Some(100),
            page_bytes: Some(1024 * 1024),
            page_rows: None,
            flow_steps: Some(10_000),
            flow_each: Some(1000),
            flow_depth: Some(16),
            flow_seals: Some(32),
            outbox_messages: Some(10_000),
            messages_waiting: Some(10_000),
            message_wait_seconds: Some(15 * 60),
            answer_bytes: Some(1024 * 1024),
        }
    }
}

/// Each key, what it sets, and what it says in `--print-limits`.
type Field = (&'static str, fn(&mut Limits) -> &mut Most, &'static str);

const FIELDS: &[Field] = &[
    ("posts.burst", |l| &mut l.post_burst, "posts in a row one address may make before it is slowed"),
    ("posts.per_hour", |l| &mut l.post_per_hour, "posts an hour an address gets back, a little at a time"),
    ("posts.peers_remembered", |l| &mut l.peers_remembered, "addresses the post limit remembers at once"),
    ("requests.at_once", |l| &mut l.requests_at_once, "requests handled at one time; the rest wait"),
    ("requests.body_bytes", |l| &mut l.body_bytes, "the largest request body read"),
    ("requests.fields", |l| &mut l.request_fields, "query or form pairs read from one sign-in request"),
    ("requests.seconds", |l| &mut l.request_seconds, "how long a request body may take to arrive"),
    ("pictures.bytes", |l| &mut l.picture_bytes, "the largest request that carries pictures, and the largest picture kept"),
    ("pictures.pixels", |l| &mut l.picture_pixels, "pixels a picture is opened with; opening one takes four to twelve bytes of memory for each"),
    ("pictures.seconds", |l| &mut l.picture_seconds, "how long a request that carries pictures may take to arrive"),
    ("pictures.arriving", |l| &mut l.pictures_arriving, "requests that carry pictures read at one time; one more is asked to come back"),
    ("pictures.opening", |l| &mut l.pictures_opening, "pictures opened at one time; the rest wait"),
    ("pictures.kept_bytes", |l| &mut l.pictures_kept_bytes, "bytes of all the pictures kept; past it no more are taken"),
    ("onion.waiting", |l| &mut l.onion_waiting, "connections waiting to send Tor's PROXY line at once"),
    ("sign_in.form_bytes", |l| &mut l.sign_in_form_bytes, "the largest local sign-in form read"),
    ("sign_in.param_chars", |l| &mut l.sign_in_param_chars, "the longest next or code a sign-in takes"),
    ("sign_in.failures_remembered", |l| &mut l.sign_in_failures_remembered, "names whose failed sign-ins are remembered"),
    ("sign_in.sessions", |l| &mut l.sign_in_sessions, "the places where one person can be signed in"),
    ("pages.bytes", |l| &mut l.page_bytes, "bytes of a filled page before it is cut short with a More link"),
    ("pages.rows", |l| &mut l.page_rows, "rows one list or month grid reads for a request"),
    ("flows.steps", |l| &mut l.flow_steps, "nodes one flow run may run in all"),
    ("flows.each", |l| &mut l.flow_each, "times one ForEach may go round"),
    ("flows.depth", |l| &mut l.flow_depth, "how deep loops may nest"),
    ("flows.seals", |l| &mut l.flow_seals, "times one run may seal"),
    ("flows.seconds", |l| &mut l.flow_seconds, "how long one flow run may take"),
    ("outbox.messages", |l| &mut l.outbox_messages, "messages the outbox holds"),
    ("messages.waiting", |l| &mut l.messages_waiting, "messages between services waiting at once, per service"),
    ("messages.wait_seconds", |l| &mut l.message_wait_seconds, "how long a message between services may wait"),
    ("outside.answer_bytes", |l| &mut l.answer_bytes, "bytes read of a sign-in provider's or a peer's answer"),
];

impl Limits {
    /// `n`, or as many as a `usize` holds when there is no limit.
    pub fn count(most: Most) -> usize {
        most.map_or(usize::MAX, |n| usize::try_from(n).unwrap_or(usize::MAX))
    }

    /// The most bytes of one message's `data` between services: twice a request's body, since what a request carries is larger once
    /// it is sealed (WC-35a). No limit when the body has none.
    pub fn data_bytes(&self) -> usize {
        self.body_bytes.map_or(usize::MAX, |b| Self::count(Some(b)).saturating_mul(2))
    }

    /// The most bytes of one CloudEvent between services: a message's data and room for the envelope.
    pub fn event_bytes(&self) -> usize {
        self.data_bytes().saturating_add(4096)
    }

    /// Sets the post limit: `burst` posts in a row, `per_hour` an hour back. For tests and embedding programs.
    pub fn set_posts(&mut self, burst: u64, per_hour: u64) {
        self.post_burst = (burst > 0).then_some(burst);
        self.post_per_hour = (per_hour > 0).then_some(per_hour);
    }

    /// `n` seconds, or `None` when there is no limit.
    pub fn time(most: Most) -> Option<Duration> {
        most.map(Duration::from_secs)
    }

    /// The text `--print-limits` writes: every key at its default, each with what it is.
    pub fn defaults_file() -> String {
        Self::default().to_file()
    }

    /// These limits written as a `limits.toml`, every key with what it is for (`webcraft-cli serve --print-limits`).
    pub fn to_file(&self) -> String {
        let mut defaults = self.clone();
        let mut out = format!(
            "# {LIMITS_FILE}: the limits webcraft-cli serve keeps to, in the --data folder. Each line is key = a whole number;\n# 0 is no limit, so only the machine bounds it. A key left out keeps the value written here.\n"
        );
        for (key, field, about) in FIELDS {
            out.push('\n');
            out.push_str(&format!("# {about}\n"));
            out.push_str(&format!("{key} = {}\n", field(&mut defaults).unwrap_or(0)));
        }
        out
    }
}

/// Runs `work` within `time`, or with no time limit when it is `None`; `None` back when the time ran out.
pub async fn within<F: std::future::Future>(time: Option<Duration>, work: F) -> Option<F::Output> {
    match time {
        Some(t) => tokio::time::timeout(t, work).await.ok(),
        None => Some(work.await),
    }
}

/// Reads `limits.toml` in `data` onto `base`: each key the file sets replaces that limit. `base` as it is when there is no file.
pub fn read_limits(data: &Path, base: Limits) -> Result<Limits, ServeError> {
    let path = data.join(LIMITS_FILE);
    let text = match read_small(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(base),
        Err(e) => return Err(ServeError::new(format!("{LIMITS_FILE}: {e}"))),
    };
    parse_limits(&text, base)
}

/// Reads the text of a `limits.toml` onto `base`.
pub fn parse_limits(text: &str, base: Limits) -> Result<Limits, ServeError> {
    let fail = |line: usize, why: &str| ServeError::new(format!("{LIMITS_FILE}: line {line}: {why}"));
    let mut limits = base;
    let mut seen: Vec<&str> = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let line = i + 1;
        let content = strip_comment(raw).trim();
        if content.is_empty() {
            continue;
        }
        let Some((key, value)) = content.split_once('=') else { return Err(fail(line, "each line is key = a whole number")) };
        let key = key.trim();
        let Some((name, field, _)) = FIELDS.iter().find(|(k, _, _)| *k == key) else {
            let known: Vec<&str> = FIELDS.iter().map(|(k, _, _)| *k).collect();
            return Err(fail(line, &format!("{key} isn't a limit; the limits are {}", known.join(", "))));
        };
        if seen.contains(name) {
            return Err(fail(line, &format!("{key} is set twice")));
        }
        seen.push(name);
        let Some(TomlValue::Number(n)) = parse_value(value.trim()) else {
            return Err(fail(line, &format!("{key} is a whole number; 0 is no limit")));
        };
        *field(&mut limits) = (n > 0).then_some(n);
    }
    Ok(limits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_file_is_the_defaults_and_the_defaults_file_reads_back_as_them() {
        let dir = std::env::temp_dir().join(format!("webcraft-limits-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        assert_eq!(read_limits(&dir, Limits::default()).expect("reads"), Limits::default());
        assert_eq!(parse_limits(&Limits::defaults_file(), Limits::default()).expect("reads"), Limits::default());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_key_sets_its_limit_and_zero_is_no_limit() {
        let l = parse_limits("requests.body_bytes = 1_048_576 # a megabyte\npages.rows = 50\nflows.steps = 0\n", Limits::default()).expect("reads");
        assert_eq!(l.body_bytes, Some(1_048_576));
        assert_eq!(l.page_rows, Some(50));
        assert_eq!(l.flow_steps, None);
        assert_eq!(Limits::count(l.flow_steps), usize::MAX);
        assert_eq!(l.flow_each, Limits::default().flow_each, "a key left out keeps its default");
    }

    #[test]
    fn a_wrong_file_says_the_line_and_why() {
        for (text, why) in [
            ("posts.burst = 3\nposts.burst = 4\n", "line 2: posts.burst is set twice"),
            ("speed = 9\n", "line 1: speed isn't a limit"),
            ("pages.rows = \"many\"\n", "line 1: pages.rows is a whole number"),
            ("pages.rows = -1\n", "line 1: pages.rows is a whole number"),
            ("pages.rows\n", "line 1: each line is key = a whole number"),
        ] {
            let err = parse_limits(text, Limits::default()).expect_err("refused").to_string();
            assert!(err.contains(why), "{text:?}: {err}");
        }
    }
}
