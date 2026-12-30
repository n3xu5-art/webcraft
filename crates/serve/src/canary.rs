//! The operator's signed canary and mirrors list (WC-25c, `docs/design.md` §21.1).
//!
//! The operator writes `canary.txt` and `mirrors.txt`, clearsigns each with their own OpenPGP key, and puts `canary.txt.asc`,
//! `mirrors.txt.asc` and their public key `operator.pub.asc` in the data folder. `serve` serves the two `.asc` files byte for byte at
//! `/canary.txt` and `/mirrors.txt`, and says in the status whether each verifies and how old it is. **WebCraft never holds a secret
//! key**: it only reads a public one.
//!
//! The only code that checks a signature is craft-libs' OpenPGP crate (`craft_openpgp::verify`, with `PublicKey`): this module hands
//! it the file and the one key and reads its answer. A file that doesn't verify is still served as written, so a reader can check it
//! themselves; status says `"verified": false` and why in a few words.
//!
//! The files are read at start and again when a file's modification time or size changes, looked at most once a minute (by the clock
//! the server was given, so a test can move it). Nothing from a file is ever logged: not its text, not its signature. The key's
//! fingerprint is public and is printed.

use std::fs::Metadata;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::SystemTime;

use axum::body::Bytes;
use chrono::{DateTime, SecondsFormat};
use craft_openpgp::{CantCheck, Checked, KeyRing, Outcome, PublicKey};
use serde_json::{Value, json};
use webcraft_export::canary::Canary as Said;

use crate::Log;

/// The operator's public key, in the data folder.
pub const KEY_FILE: &str = "operator.pub.asc";
/// The most bytes of a signed file that are read and served; a larger file isn't served.
pub const MAX_FILE: u64 = 64 * 1024;
/// The most bytes of the key file that are read.
const MAX_KEY_FILE: u64 = 256 * 1024;
/// How often, at most, the files are looked at again, in seconds.
pub const RECHECK_SECONDS: i64 = 60;
const DAY: i64 = 86_400;
/// How far ahead of this server's clock the signer's may be, in seconds.
const AHEAD: i64 = 600;

/// Where the time comes from: seconds since 1970. The system clock in the command line; a test moves its own.
pub type Clock = Arc<dyn Fn() -> i64 + Send + Sync>;

/// The system clock.
pub fn system_clock() -> Clock {
    Arc::new(|| chrono::Utc::now().timestamp())
}

/// One of the two signed files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    Canary,
    Mirrors,
}

impl Which {
    const ALL: [Which; 2] = [Which::Canary, Which::Mirrors];

    /// The request path that serves it.
    pub fn path(self) -> &'static str {
        match self {
            Which::Canary => "/canary.txt",
            Which::Mirrors => "/mirrors.txt",
        }
    }

    /// The file in the data folder.
    pub fn file(self) -> &'static str {
        match self {
            Which::Canary => "canary.txt.asc",
            Which::Mirrors => "mirrors.txt.asc",
        }
    }

    /// The word for it in a log line and in a status.
    fn word(self) -> &'static str {
        match self {
            Which::Canary => "canary",
            Which::Mirrors => "mirrors",
        }
    }

    /// The signed file a request path names.
    pub fn of_path(path: &str) -> Option<Which> {
        Which::ALL.into_iter().find(|w| w.path() == path)
    }

    fn index(self) -> usize {
        match self {
            Which::Canary => 0,
            Which::Mirrors => 1,
        }
    }
}

/// What a file looked like when it was read, to tell whether it has changed: its modification time and size and, where the system has them,
/// which file it is and when anything about it last changed, which a copy that keeps the modification time can't keep. `None` for a file
/// that isn't there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stamp {
    modified: Option<SystemTime>,
    len: u64,
    changed: (u64, i64, i64),
}

fn stamp_of(meta: &Metadata) -> Stamp {
    #[cfg(unix)]
    let changed = {
        use std::os::unix::fs::MetadataExt as _;
        (meta.ino(), meta.ctime(), meta.ctime_nsec())
    };
    #[cfg(not(unix))]
    let changed = (0, 0, 0);
    Stamp { modified: meta.modified().ok(), len: meta.len(), changed }
}

/// What came of checking a file's signature.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Verdict {
    verified: bool,
    /// When the signature was made, in seconds since 1970; only when it verified.
    signed: Option<i64>,
    /// A few words saying why it isn't verified.
    reason: Option<String>,
}

impl Verdict {
    fn not(reason: impl Into<String>) -> Self {
        Self { verified: false, signed: None, reason: Some(reason.into()) }
    }
}

/// One signed file as it was last read.
#[derive(Default)]
struct Slot {
    /// `None` until the file has been looked at, and for a file that isn't there.
    stamp: Option<Stamp>,
    looked: bool,
    /// The bytes served, when the file is there and may be served.
    bytes: Option<Bytes>,
    verdict: Verdict,
}

/// The operator's key as it was last read.
#[derive(Default)]
struct KeySlot {
    stamp: Option<Stamp>,
    looked: bool,
    /// The key and what it is checked with, or why it can't be used.
    key: Option<Result<Operator, String>>,
}

struct Operator {
    fingerprint: String,
    ring: KeyRing,
    /// One of the key's own addresses, which `verify` takes as the signer's.
    address: String,
}

#[derive(Default)]
struct Inner {
    /// When the files were last looked at, by the clock.
    checked: Option<i64>,
    key: KeySlot,
    slots: [Slot; 2],
    /// The day (by the clock) a stale canary was last logged.
    logged_day: Option<i64>,
}

/// The canary, the mirrors list and the key they are checked with.
pub struct Canary {
    dir: PathBuf,
    /// After how many days the canary is called stale (`Site::canary_days`).
    days: u16,
    clock: Clock,
    log: Log,
    inner: Mutex<Inner>,
}

fn locked(inner: &Mutex<Inner>) -> MutexGuard<'_, Inner> {
    inner.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Reads a plain file of at most `max` bytes, which isn't itself a link (the folders on the way are the operator's, and may be). `Ok(None)` when it isn't there; `Err` says why it can't be
/// used, in a few words.
pub(crate) fn read_plain(path: &Path, max: u64) -> Result<Option<(Stamp, Vec<u8>)>, &'static str> {
    let meta = match std::fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("it can't be read"),
    };
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err("it isn't a plain file");
    }
    if meta.len() > max {
        return Err("it is too large");
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path).and_then(|f| f.take(max.saturating_add(1)).read_to_end(&mut bytes)).map_err(|_| "it can't be read")?;
    if bytes.len() as u64 > max {
        return Err("it is too large");
    }
    Ok(Some((stamp_of(&meta), bytes)))
}

/// What a file's stamp is now, without reading it: `Ok(None)` for a file that isn't there.
pub(crate) fn stamp_now(path: &Path) -> Result<Option<Stamp>, ()> {
    match std::fs::symlink_metadata(path) {
        Ok(m) => Ok(Some(stamp_of(&m))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(()),
    }
}

/// The operator's one key, or why it can't be used.
fn read_key(bytes: &[u8]) -> Result<Operator, String> {
    let mut keys = match PublicKey::parse(bytes) {
        Ok(keys) => keys,
        Err(craft_openpgp::Error::TooLarge) => return Err(format!("{KEY_FILE} is larger than a public key can be")),
        Err(_) => return Err(format!("{KEY_FILE} holds no public key that can be read")),
    };
    if keys.len() != 1 {
        return Err(format!("{KEY_FILE} holds more than one key: it is the operator's one key"));
    }
    let key = keys.remove(0);
    let address = key.addresses().first().cloned().unwrap_or_default();
    let fingerprint = key.fingerprint().to_hex();
    let ring: KeyRing = std::iter::once(key).collect();
    Ok(Operator { fingerprint, ring, address })
}

/// A few words for why a signature could not be checked.
fn cant(why: &CantCheck) -> String {
    match why {
        CantCheck::NoPublicKey | CantCheck::NoMatchingKey => "signed by another key than the operator's".to_owned(),
        CantCheck::WeakAlgorithm(name) => format!("signed with a weak algorithm ({name})"),
        CantCheck::KeyRevoked => "the operator's key was revoked".to_owned(),
        CantCheck::KeyExpired => "the operator's key had expired when it signed".to_owned(),
        CantCheck::NotASigningKey => "the operator's key can't sign".to_owned(),
        CantCheck::SignatureExpired => "the signature has expired".to_owned(),
        CantCheck::TooLarge => "too large to check".to_owned(),
        CantCheck::UnknownAlgorithm | CantCheck::Unreadable => "the signature can't be read".to_owned(),
    }
}

/// Checks a file against the operator's key.
fn judge(bytes: &[u8], operator: &Result<Operator, String>, now: i64) -> Verdict {
    let operator = match operator {
        Ok(o) => o,
        Err(_) => return Verdict::not(format!("{KEY_FILE} can't be used")),
    };
    // The crate checks a message; a text with a plain-text header and the file after it is one.
    let mut message = b"Content-Type: text/plain; charset=utf-8\r\n\r\n".to_vec();
    message.extend_from_slice(bytes);
    let checked = craft_openpgp::verify(&message, &operator.address, &operator.ring, u64::try_from(now).unwrap_or(0), |_, _| true);
    let Some(Checked { outcome, coverage }) = checked else {
        return Verdict::not("not a cleartext-signed message");
    };
    match outcome {
        // Valid is a good signature whose key the reader hasn't marked Verified for an address, which the operator's one key doesn't
        // need: the key is the one the operator put there. What matters is that all of the text is signed.
        Outcome::Verified(signer) | Outcome::Valid { signer, .. } => {
            if !coverage.whole {
                Verdict::not("some of the text is not signed")
            } else if signer.fingerprint.to_hex() != operator.fingerprint {
                Verdict::not("signed by another key than the operator's")
            } else if i64::try_from(signer.signed).map_or(true, |at| at.saturating_sub(now) > AHEAD) {
                // Its age would count as none until that day comes.
                Verdict::not("signed at a time that hasn't come yet, by this server's clock")
            } else {
                Verdict { verified: true, signed: i64::try_from(signer.signed).ok(), reason: None }
            }
        }
        Outcome::Changed(_) => Verdict::not("the text was changed after it was signed"),
        Outcome::CantCheck { why, .. } => Verdict::not(cant(&why)),
    }
}

/// An RFC 3339 time in whole seconds, UTC.
fn rfc3339(seconds: i64) -> Option<String> {
    DateTime::from_timestamp(seconds, 0).map(|t| t.to_rfc3339_opts(SecondsFormat::Secs, true))
}

impl Canary {
    /// Reads the files in `dir` (which is made if need be by the caller) and logs the key's fingerprint, when there is a key.
    pub fn new(dir: PathBuf, days: u16, clock: Clock, log: Log) -> Self {
        let canary = Self { dir, days, clock, log, inner: Mutex::new(Inner::default()) };
        canary.refresh(true);
        canary
    }

    fn now(&self) -> i64 {
        (self.clock)()
    }

    /// Looks at the files again when a minute has passed since the last look (or `force`), and reads what changed. Does disk work and
    /// the signature checks: call it off the async threads.
    pub fn refresh(&self, force: bool) {
        let now = self.now();
        let mut inner = locked(&self.inner);
        if !force && inner.checked.is_some_and(|at| now.saturating_sub(at) < RECHECK_SECONDS && now >= at) {
            return;
        }
        inner.checked = Some(now);
        let key_changed = self.look_at_key(&mut inner);
        for which in Which::ALL {
            // Judged every time: a signature that has an end reaches it with no file changing.
            let changed = self.look_at(&mut inner, which) || key_changed;
            self.judge_slot(&mut inner, which, now, changed);
        }
        self.warn_if_stale(&mut inner, now);
    }

    /// Reads the key file if it changed; true when it did.
    fn look_at_key(&self, inner: &mut Inner) -> bool {
        let path = self.dir.join(KEY_FILE);
        let now = stamp_now(&path);
        if inner.key.looked && now.as_ref().is_ok_and(|s| *s == inner.key.stamp) {
            return false;
        }
        inner.key.looked = true;
        match read_plain(&path, MAX_KEY_FILE) {
            Ok(None) => {
                inner.key.stamp = None;
                inner.key.key = None;
            }
            Ok(Some((stamp, bytes))) => {
                inner.key.stamp = Some(stamp);
                let key = read_key(&bytes);
                match &key {
                    Ok(o) => (self.log)(&format!("the operator's key is {}", o.fingerprint)),
                    Err(why) => (self.log)(&format!("{why}: the canary and mirrors list can't be checked")),
                }
                inner.key.key = Some(key);
            }
            Err(why) => {
                // A file in the way is remembered by its stamp, so it is said once.
                inner.key.stamp = now.ok().flatten();
                (self.log)(&format!("{KEY_FILE} can't be used: {why}"));
                inner.key.key = Some(Err(format!("{KEY_FILE} can't be used: {why}")));
            }
        }
        true
    }

    /// Reads one signed file if it changed; true when it did.
    fn look_at(&self, inner: &mut Inner, which: Which) -> bool {
        let path = self.dir.join(which.file());
        let now = stamp_now(&path);
        let slot = &mut inner.slots[which.index()];
        if slot.looked && now.as_ref().is_ok_and(|s| *s == slot.stamp) {
            return false;
        }
        slot.looked = true;
        match read_plain(&path, MAX_FILE) {
            Ok(None) => {
                if slot.bytes.is_some() {
                    (self.log)(&format!("{} is gone: it is no longer served", which.file()));
                }
                *slot = Slot { looked: true, ..Slot::default() };
            }
            Ok(Some((stamp, bytes))) => {
                slot.stamp = Some(stamp);
                slot.bytes = Some(Bytes::from(bytes));
            }
            Err(why) => {
                (self.log)(&format!("{} isn't served: {why}", which.file()));
                *slot = Slot { stamp: now.ok().flatten(), looked: true, ..Slot::default() };
            }
        }
        true
    }

    fn judge_slot(&self, inner: &mut Inner, which: Which, now: i64, changed: bool) {
        let Some(bytes) = inner.slots[which.index()].bytes.clone() else {
            inner.slots[which.index()].verdict = Verdict::default();
            return;
        };
        let verdict = match &inner.key.key {
            Some(operator) => judge(&bytes, operator, now),
            None => Verdict::not(format!("no {KEY_FILE} to check it against")),
        };
        // Said when it is read, and not again until it changes. The text is never logged.
        let news = changed || inner.slots[which.index()].verdict != verdict;
        match (&verdict.reason, verdict.verified) {
            _ if !news => {}
            (None, true) => (self.log)(&format!("{} is signed by the operator's key", which.file())),
            (Some(why), _) => (self.log)(&format!("{} is not verified: {why}", which.file())),
            (None, false) => {}
        }
        inner.slots[which.index()].verdict = verdict;
    }

    /// Logs "the canary is N days old" once a day while a verified canary is stale.
    fn warn_if_stale(&self, inner: &mut Inner, now: i64) {
        let slot = &inner.slots[Which::Canary.index()];
        let Some(signed) = slot.verdict.signed.filter(|_| slot.bytes.is_some() && slot.verdict.verified) else { return };
        if !self.stale(signed, now) {
            return;
        }
        let day = now.div_euclid(DAY);
        if inner.logged_day == Some(day) {
            return;
        }
        inner.logged_day = Some(day);
        (self.log)(&format!("the canary is {} days old", age_days(signed, now)));
    }

    /// Whether a canary signed at `signed` is past `canary_days` at `now`.
    fn stale(&self, signed: i64, now: i64) -> bool {
        now.saturating_sub(signed) > i64::from(self.days).saturating_mul(DAY)
    }

    /// The file to serve, after looking again if a minute has passed. `None` when it isn't there.
    pub async fn get(self: &Arc<Self>, which: Which) -> Option<Bytes> {
        self.refreshed().await;
        locked(&self.inner).slots[which.index()].bytes.clone()
    }

    /// Looks at the files again when a minute has passed, on a thread that may block.
    pub async fn refreshed(self: &Arc<Self>) {
        let due = {
            let now = self.now();
            let inner = locked(&self.inner);
            inner.checked.is_none_or(|at| now.saturating_sub(at) >= RECHECK_SECONDS || now < at)
        };
        if due {
            let me = self.clone();
            let _ = tokio::task::spawn_blocking(move || me.refresh(false)).await;
        }
    }

    /// What a page says of the canary: the same judgement as the status's.
    pub async fn said(self: &Arc<Self>, in_words: impl Fn(i64) -> Option<String>) -> Said {
        self.refreshed().await;
        let now = self.now();
        let inner = locked(&self.inner);
        let slot = &inner.slots[Which::Canary.index()];
        if slot.bytes.is_none() {
            return Said::Missing;
        }
        if !matches!(inner.key.key, Some(Ok(_))) {
            return Said::NoKey;
        }
        let signed = slot.verdict.signed.filter(|_| slot.verdict.verified);
        let Some((at, day)) = signed.and_then(|at| Some((at, in_words(at)?))) else { return Said::Unconfirmed };
        Said::Signed { day, ago: age_days(at, now), most: self.days, old: self.stale(at, now) }
    }

    /// The `canary` object of the status (`docs/status.md`).
    pub async fn status(self: &Arc<Self>) -> Value {
        self.refreshed().await;
        let now = self.now();
        let inner = locked(&self.inner);
        let operator_key = match &inner.key.key {
            Some(Ok(o)) => json!(o.fingerprint),
            _ => Value::Null,
        };
        let one = |which: Which| {
            let slot = &inner.slots[which.index()];
            let present = slot.bytes.is_some();
            let signed = slot.verdict.signed.filter(|_| present && slot.verdict.verified);
            let age = signed.map(|s| age_days(s, now));
            // A file that is there but doesn't verify assures nothing, so it counts as stale (fail safe). An absent file isn't stale:
            // `present` says it is missing.
            let stale = match signed {
                Some(s) => self.stale(s, now),
                None => present,
            };
            json!({
                "present": present,
                "verified": present && slot.verdict.verified,
                "signed": signed.and_then(rfc3339),
                "age_days": age,
                "stale": stale,
                "reason": if present { slot.verdict.reason.clone() } else { None },
            })
        };
        json!({ "operator_key": operator_key, Which::Canary.word(): one(Which::Canary), Which::Mirrors.word(): one(Which::Mirrors) })
    }
}

/// Whole days between `signed` and `now`; 0 for a time that hasn't come.
fn age_days(signed: i64, now: i64) -> i64 {
    (now.saturating_sub(signed) / DAY).max(0)
}
