//! The operator's lists of keys, and sealing to them while the site runs (WC-35a, `docs/design.md` §27.3). The cryptography is `crate::seal`'s.
//!
//! A `Seal` node names a list; the list is the file `seal/<name>.pub.asc` in the data folder, which holds 1 to 8 public keys. **At the start
//! every key of every list in use must work**, or the site isn't served: the operator is there to mend it. While it runs, the files are looked
//! at again at most once a minute, when they changed:
//!
//! - a file that reads takes the place of what was in use, whatever its keys are worth, so a revocation counts at once;
//! - a file that doesn't read, or is gone, leaves what was in use, and says so in the log and the status;
//! - a key that has expired or is revoked is left out while another works. With none, sealing fails, and the flow with it.
//!
//! Nothing here logs or reports a name or an address from a key: fingerprints, times and counts only.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::{Map, Value, json};
use tokio::sync::OwnedSemaphorePermit;

use crate::canary::{Clock, RECHECK_SECONDS, Stamp, read_plain, stamp_now};
use crate::{Log, ServeError};
use webcraft_seal::{Recipient, Recipients, SealFault};

/// The folder of the lists, in the data folder.
pub const DIR: &str = "seal";
/// The most bytes of a list that are read: eight keys with room to spare.
const MAX_LIST_FILE: u64 = 1024 * 1024;
const DAY: i64 = 86_400;
/// How long before a key ends the log begins to say so.
const WARN_BEFORE: i64 = 30 * DAY;

/// One list as it is in use.
struct Held {
    stamp: Option<Stamp>,
    keys: Recipients,
    /// What is wrong with the file now, when the keys in use are from before that.
    fault: Option<String>,
    /// When the file was last looked at, and the day a warning was last logged, by the clock.
    looked: i64,
    warned_day: Option<i64>,
}

struct List {
    held: Mutex<Held>,
    sealed: AtomicU64,
    failed: AtomicU64,
}

/// Every list the flows of this process seal to.
pub struct Sealing {
    dir: PathBuf,
    clock: Clock,
    log: Log,
    lists: BTreeMap<String, List>,
}

fn locked(held: &Mutex<Held>) -> MutexGuard<'_, Held> {
    held.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The file of a list, from the data folder. A list's name is a backend name (`a-z`, `0-9` and `_`), so it can't leave the folder.
fn file_of(name: &str) -> String {
    format!("{DIR}/{name}.pub.asc")
}

/// Reads a list's file, or says in a few words that follow its name why it can't be used.
fn read(path: &std::path::Path) -> Result<(Stamp, Recipients), String> {
    let (stamp, bytes) = match read_plain(path, MAX_LIST_FILE) {
        Ok(Some(read)) => read,
        Ok(None) => return Err("isn't there".to_owned()),
        Err(why) => return Err(format!("can't be used: {why}")),
    };
    Recipients::parse(&bytes).map(|keys| (stamp, keys)).map_err(|why| why.to_string())
}

/// Says once, when a list is read, that what is sealed to it could be opened by a large quantum computer one day: accepted, and said (Nova,
/// 2026-12-11).
fn say_if_not_post_quantum(log: &Log, name: &str, keys: &Recipients, now: i64) {
    if keys.keys().iter().any(|k| !k.post_quantum(now)) {
        log(&format!(
            "what is sealed for {name} is safe from anyone today, but not post-quantum: someone who keeps a copy could open it with a large quantum computer one day. No post-quantum key works in every OpenPGP program yet; see the guide"
        ));
    }
}

fn say_if_one(log: &Log, file: &str, keys: &Recipients) {
    if keys.keys().len() == 1 {
        log(&format!("{file} holds one key: if it is lost, everything sealed is lost. Add a spare kept somewhere else"));
    }
}

impl Sealing {
    /// Reads the lists `names` in the data folder `dir`. Every key must be one that can be encrypted to now, and is, once, to prove it.
    pub fn start(dir: PathBuf, names: impl IntoIterator<Item = String>, clock: Clock, log: Log) -> Result<Self, ServeError> {
        let now = clock();
        let mut lists = BTreeMap::new();
        for name in names {
            let file = file_of(&name);
            let no = |why: &str| ServeError::new(format!("this site seals what it is sent to the keys in {file} in the data folder, which {why}"));
            let (stamp, keys) = read(&dir.join(&file)).map_err(|why| no(&why))?;
            for key in keys.keys() {
                let which = key.fingerprint();
                key.standing(now).map_err(|why| no(&format!("holds the key {which}, and {why}")))?;
                log(&format!("what is sealed for {name} can be opened with the key {which}"));
            }
            say_if_one(&log, &file, &keys);
            say_if_not_post_quantum(&log, &name, &keys, now);
            let held = Held { stamp: Some(stamp), keys, fault: None, looked: now, warned_day: None };
            lists.insert(name, List { held: Mutex::new(held), sealed: AtomicU64::new(0), failed: AtomicU64::new(0) });
        }
        let sealing = Self { dir, clock, log, lists };
        sealing.warn(now);
        Ok(sealing)
    }

    /// Looks again at the files that are due, and reads what changed. Does disk work and signature checks: call it off the async threads.
    fn refresh(&self) {
        let now = (self.clock)();
        for (name, list) in &self.lists {
            let mut held = locked(&list.held);
            if now.saturating_sub(held.looked) < RECHECK_SECONDS && now >= held.looked {
                continue;
            }
            held.looked = now;
            let file = file_of(name);
            let path = self.dir.join(&file);
            let stamp = stamp_now(&path).ok().flatten();
            if stamp.is_some() && stamp == held.stamp {
                continue;
            }
            match read(&path) {
                Ok((stamp, keys)) => {
                    let names: Vec<&str> = keys.keys().iter().filter(|k| k.standing(now).is_ok()).map(|k| k.fingerprint()).collect();
                    let with = if names.is_empty() { "no key".to_owned() } else { names.join(", ") };
                    (self.log)(&format!("{file} changed: what is sealed for {name} can now be opened with {with}"));
                    say_if_one(&self.log, &file, &keys);
                    say_if_not_post_quantum(&self.log, name, &keys, now);
                    *held = Held { stamp: Some(stamp), keys, fault: None, looked: now, warned_day: None };
                }
                Err(why) => {
                    if held.fault.as_ref() != Some(&why) {
                        (self.log)(&format!("{file} {why}: the keys it held before stay in use"));
                    }
                    // Remembered by its stamp, so a file that stays wrong isn't read again and again.
                    held.stamp = stamp;
                    held.fault = Some(why);
                }
            }
        }
        self.warn(now);
    }

    /// Says once a day which keys have ended, and which end within a month.
    fn warn(&self, now: i64) {
        let day = now.div_euclid(DAY);
        for (name, list) in &self.lists {
            let mut held = locked(&list.held);
            if held.warned_day == Some(day) {
                continue;
            }
            let mut said = Vec::new();
            for key in held.keys.keys() {
                match key.standing(now) {
                    Err(why) => said.push(format!("the key {} for {name} can't be used: {why}", key.fingerprint())),
                    Ok(Some(end)) if end.saturating_sub(now) < WARN_BEFORE => {
                        said.push(format!("the key {} for {name} ends in {} days", key.fingerprint(), end.saturating_sub(now).div_euclid(DAY)));
                    }
                    Ok(_) => {}
                }
            }
            if held.keys.keys().iter().all(|k| k.standing(now).is_err()) {
                said.push(format!("no key for {name} can be used: what is sent for it is refused, and nothing of it is kept"));
            }
            if !said.is_empty() {
                held.warned_day = Some(day);
                said.iter().for_each(|line| (self.log)(line));
            }
        }
    }

    /// [`Self::refresh`], on a thread that may block, when any file is due a look.
    pub async fn refreshed(self: &Arc<Self>) {
        let now = (self.clock)();
        let due = self.lists.values().any(|l| {
            let looked = locked(&l.held).looked;
            now.saturating_sub(looked) >= RECHECK_SECONDS || now < looked
        });
        if due {
            let me = self.clone();
            let _ = tokio::task::spawn_blocking(move || me.refresh()).await;
        }
    }

    /// The keys of the list `name` that can be used now: each one's fingerprint and when it ends, the one that ends last at the end.
    /// `None` for a list that this process doesn't seal to.
    pub async fn usable(self: &Arc<Self>, name: &str) -> Option<Vec<(String, Option<i64>)>> {
        self.refreshed().await;
        let now = (self.clock)();
        let list = self.lists.get(name)?;
        let held = locked(&list.held);
        let mut keys: Vec<_> = held.keys.keys().iter().filter_map(|k| Some((k.fingerprint().to_owned(), k.standing(now).ok()?))).collect();
        keys.sort_by_key(|(_, end)| end.unwrap_or(i64::MAX));
        Some(keys)
    }

    /// Seals `text` to the keys of the list `name` that can be used now.
    pub async fn seal(self: &Arc<Self>, name: &str, text: String) -> Result<String, SealFault> {
        self.with(name, move |keys, now| keys.seal(&text, now)).await
    }

    /// Seals a file, as [`Self::seal`] does a text. `place` is given back when the work is done, even if nobody waits for it any more.
    pub async fn seal_file(self: &Arc<Self>, name: &str, file: Vec<u8>, place: Option<OwnedSemaphorePermit>) -> Result<Vec<u8>, SealFault> {
        self.with(name, move |keys, now| {
            let _place = place;
            keys.seal_file(file, now)
        })
        .await
    }

    async fn with<T: Send + 'static>(
        self: &Arc<Self>,
        name: &str,
        seal: impl FnOnce(&Recipients, i64) -> Result<T, SealFault> + Send + 'static,
    ) -> Result<T, SealFault> {
        self.refreshed().await;
        let Some(list) = self.lists.get(name) else { return Err(SealFault::Failed) };
        let keys = locked(&list.held).keys.clone();
        // Off the async threads: eight keys and 64 KiB take some milliseconds, a photo more, and other requests shouldn't wait for them.
        let now = (self.clock)();
        let done = tokio::task::spawn_blocking(move || seal(&keys, now)).await.unwrap_or(Err(SealFault::Failed));
        let count = if done.is_ok() { &list.sealed } else { &list.failed };
        count.fetch_add(1, Ordering::Relaxed);
        done
    }

    /// The `sealing` object of the status (`docs/status.md`).
    pub async fn status(self: &Arc<Self>) -> Value {
        self.refreshed().await;
        let now = (self.clock)();
        let one = |list: &List| {
            let held = locked(&list.held);
            let keys: Vec<Value> = held.keys.keys().iter().map(|key| key_object(key, now)).collect();
            json!({
                "keys": keys,
                "file_fault": held.fault,
                "sealed": list.sealed.load(Ordering::Relaxed),
                "failed": list.failed.load(Ordering::Relaxed),
            })
        };
        Value::Object(self.lists.iter().map(|(name, list)| (name.clone(), one(list))).collect::<Map<_, _>>())
    }
}

/// What `webcraft-cli seal check <file>` says of a file of public keys (WC-35c, `docs/design.md` §27.6), for those who make keys with GnuPG
/// rather than with the sidecar: whether `serve` would start with it, judged by the same code that seals.
///
/// `Ok` holds one object for each key, as the status's `sealing` gives them (`{ fingerprint, usable, post_quantum, ends, reason }`); `Err`
/// says in a few words why the file as a whole can't be used, to follow its name. Nothing of a key's name or address is in either.
pub fn check_keys(bytes: &[u8], now: i64) -> Result<Vec<Value>, String> {
    let keys = Recipients::parse(bytes).map_err(|why| why.to_string())?;
    Ok(keys.keys().iter().map(|key| key_object(key, now)).collect())
}

/// One key as the status and `seal check` say it: its fingerprint, whether it can be encrypted to at `now`, whether that would be post-quantum,
/// when it ends and why it can't be used.
fn key_object(key: &Recipient, now: i64) -> Value {
    let standing = key.standing(now);
    json!({
        "fingerprint": key.fingerprint(),
        "usable": standing.is_ok(),
        "post_quantum": key.post_quantum(now),
        "ends": standing.as_ref().ok().copied().flatten().and_then(crate::schedules::said),
        "reason": standing.err().map(|why| why.to_string()),
    })
}
