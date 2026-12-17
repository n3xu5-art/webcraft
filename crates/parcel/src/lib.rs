//! The parcel (WC-37a, `docs/design.md` §28.2): a folder carried to an offline machine and back.
//!
//! ```text
//! <name>.parcel/
//!   parcel.json   the needs, in order, and who asked
//!   in/           what the needs bring
//!   out/          what the sidecar sends back, and nothing else
//! ```
//!
//! **What may come back is one table** ([`returns`]), read by the sidecar when it writes `out/` and by [`take`] when it reads it, so the two
//! can't disagree. No need's kind returns a secret key or anything a sealed message held. Everything in a parcel is hostile input on both
//! sides: sizes and names are capped, nothing but `in/` and `out/` is read, and no link is followed.
//!
//! This crate makes and takes parcels on the online side. It encrypts a test message (through `webcraft-seal`) and never decrypts: the
//! offline side's work is `webcraft-offline`'s.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::fmt;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// The `format` of `parcel.json`.
pub const FORMAT: &str = "webcraft-parcel";
/// The newest version read.
pub const VERSION: u32 = 1;
/// The most needs a parcel holds.
pub const MAX_NEEDS: usize = 64;
/// The most bytes of `parcel.json`.
pub const MAX_MANIFEST: u64 = 1024 * 1024;
/// The most bytes of one file in `in/` or `out/`.
pub const MAX_FILE: u64 = 4 * 1024 * 1024;
/// The words of a check that opened its message.
pub const OPENED: &str = "opened";
/// The words of a check that didn't.
pub const NOT_OPENED: &str = "not opened";

/// The most sealed tips one `openTips` need carries.
pub const MAX_TIPS: usize = 256;

/// The kinds of need this release knows, as the file writes them.
pub const NEED_KINDS: [&str; 3] = ["makeKeys", "checkKeys", "openTips"];

/// One thing to do on the offline machine. A fixed set, as nodes are: a parcel names what to do and never carries code.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Need {
    /// Make a key in use and a spare for the list `list` (`seal/<list>.pub.asc` on the server).
    MakeKeys { list: String },
    /// Open each key's own test, `in/<list>.<fingerprint>.check.asc`, sealed to that key alone, with the key held offline. Each test carries a
    /// value of its own that only the online side's record ([`Record`]) knows the digest of, so one key's answer can't stand for another's,
    /// and none can be made up by whoever carries the parcel. `keys` are the fingerprints, which aren't secret.
    CheckKeys { list: String, keys: Vec<String> },
    /// Open the sealed tips `in/<list>.tip.<id>.asc`, sealed to the list's keys, show them one at a time, and save any the person chooses as
    /// plain files on the offline machine (WC-37c). `tips` are the rows' ids, which aren't secret. Nothing a tip held comes back: at most the
    /// ids of those the person marked read ([`Returned::ReadIds`]).
    OpenTips { list: String, tips: Vec<String> },
}

impl Need {
    pub fn list(&self) -> &str {
        match self {
            Need::MakeKeys { list } | Need::CheckKeys { list, .. } | Need::OpenTips { list, .. } => list,
        }
    }
}

/// What a need may bring in, and what it may send back: file names under `in/` and `out/`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Carries {
    pub brings: Vec<String>,
    pub returns: Vec<(String, Returned)>,
}

/// What a file sent back is, which says how [`take`] checks it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Returned {
    /// Armoured public keys and nothing else: `webcraft-seal`'s file check, which refuses a secret key.
    PublicKeys,
    /// One line for each key: its fingerprint, a space, and [`OPENED`] with the value its own test held, or [`NOT_OPENED`]. Nothing else
    /// ([`answer_ok`]); and the sidecar sends a value only from a message that is a test, word for word ([`test_value`]), so nothing else that
    /// was opened can travel in one.
    CheckLines,
    /// Ids of the need's own tips, a line each, each once and in the need's order, maybe none ([`read_ids`]): which the person marked read.
    /// An id is a row's id, which the online side gave, and the order is fixed, so the file can say only which of those. That choice is the one
    /// thing it can carry: at most one bit a tip, [`MAX_TIPS`] in all, chosen by the person (`docs/design.md` §28.3).
    ReadIds,
}

/// The one table of what each need carries.
pub fn returns(need: &Need) -> Carries {
    match need {
        Need::MakeKeys { list } => Carries { brings: Vec::new(), returns: vec![(format!("{list}.pub.asc"), Returned::PublicKeys)] },
        Need::CheckKeys { list, keys } => Carries {
            brings: keys.iter().map(|key| test_file(list, key)).collect(),
            returns: vec![(format!("{list}.check.txt"), Returned::CheckLines)],
        },
        Need::OpenTips { list, tips } => {
            Carries { brings: tips.iter().map(|id| tip_file(list, id)).collect(), returns: vec![(format!("{list}.read.txt"), Returned::ReadIds)] }
        }
    }
}

/// The file a sealed tip is brought in as, under `in/`.
pub fn tip_file(list: &str, id: &str) -> String {
    format!("{list}.tip.{id}.asc")
}

pub use webcraft_model::tip_id_ok;

/// The ids a `read.txt` names, when it is only lines of ids among `tips`, each once and in the order of `tips`, every line ended with a line feed (no carriage return);
/// none at all is an empty file. `None` for anything else. The one reader of the format, used on both sides.
pub fn read_ids(bytes: &[u8], tips: &[String]) -> Option<Vec<String>> {
    let text = std::str::from_utf8(bytes).ok()?;
    if text.contains('\r') || !(text.is_empty() || text.ends_with('\n')) {
        return None;
    }
    let mut ids: Vec<String> = Vec::new();
    let mut after = None;
    for line in text.lines() {
        // In the need's own order, so the order can't carry anything: only which ids are there can.
        let at = tips.iter().position(|t| t == line)?;
        if after.is_some_and(|before| at <= before) {
            return None;
        }
        after = Some(at);
        ids.push(line.to_owned());
    }
    Some(ids)
}

/// `parcel.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub format: String,
    pub version: u32,
    /// Names the online side's [`Record`] of the parcel: 32 lower-case hexadecimal digits.
    pub id: String,
    /// The site's name, to show.
    pub site: String,
    /// When it was made, RFC 3339.
    pub made: String,
    pub needs: Vec<Need>,
}

/// Why a parcel can't be used; the sentence follows "the parcel".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParcelError(pub String);

impl fmt::Display for ParcelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ParcelError {}

fn fail<T>(why: impl Into<String>) -> Result<T, ParcelError> {
    Err(ParcelError(why.into()))
}

/// The file a key's test is brought in as, under `in/`.
pub fn test_file(list: &str, key: &str) -> String {
    format!("{list}.{key}.check.asc")
}

/// The text of a key's test: what it is, which list and key, and `value`, 64 hexadecimal digits that only the online side knew.
pub fn test_text(list: &str, key: &str, value: &str) -> String {
    format!("A test from WebCraft.\nList: {list}\nKey: {key}\nIf you can read this, the key works. Its answer: {value}\n")
}

/// The value a test holds, when `text` is that list's and that key's test word for word; `None` for anything else, so a sealed tip put in a
/// test's place sends nothing of itself back.
pub fn test_value(text: &str, list: &str, key: &str) -> Option<String> {
    let whole = test_text(list, key, "");
    let value = text.strip_prefix(whole.strip_suffix('\n')?)?.strip_suffix('\n')?;
    hex_of(value, 64).then(|| value.to_owned())
}

/// Opens a file that isn't a link and won't wait, as a FIFO would: `O_NOFOLLOW`, so a link swapped in after it was looked at is refused too.
#[cfg(unix)]
fn open_plain(path: &Path) -> std::io::Result<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt as _;
    std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK).open(path)
}

#[cfg(not(unix))]
fn open_plain(path: &Path) -> std::io::Result<std::fs::File> {
    std::fs::File::open(path)
}

/// Reads a plain file of at most `max` bytes that isn't a link. `Ok(None)` when it isn't there.
pub fn read_file(path: &Path, max: u64) -> Result<Option<Vec<u8>>, ParcelError> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let meta = match std::fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return fail(format!("{name} can't be read")),
    };
    if !meta.is_file() {
        return fail(format!("{name} isn't a plain file (a link or a folder is never followed)"));
    }
    // Judged again by what was opened, so nothing put in its place since is read.
    let file = open_plain(path).map_err(|_| ParcelError(format!("{name} can't be read (a link is never followed)")))?;
    if !file.metadata().is_ok_and(|m| m.is_file()) {
        return fail(format!("{name} isn't a plain file (a link or a folder is never followed)"));
    }
    let mut bytes = Vec::new();
    file.take(max.saturating_add(1)).read_to_end(&mut bytes).map_err(|_| ParcelError(format!("{name} can't be read")))?;
    if bytes.len() as u64 > max {
        return fail(format!("{name} is over {} KiB", max / 1024));
    }
    Ok(Some(bytes))
}

impl Manifest {
    /// Reads and judges `parcel.json` in `dir`.
    pub fn read(dir: &Path) -> Result<Self, ParcelError> {
        if !real_folder(dir) {
            return fail("isn't a folder of its own (a link is never followed)");
        }
        let bytes = read_file(&dir.join("parcel.json"), MAX_MANIFEST)?.ok_or_else(|| ParcelError("has no parcel.json".to_owned()))?;
        let value: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| ParcelError(format!("parcel.json isn't JSON: {e}")))?;
        if value.get("format").and_then(serde_json::Value::as_str) != Some(FORMAT) {
            return fail("parcel.json isn't a WebCraft parcel");
        }
        let version = value.get("version").and_then(serde_json::Value::as_u64).unwrap_or(0);
        if version == 0 {
            return fail("parcel.json says no version");
        }
        if version > u64::from(VERSION) {
            return fail(format!("is version {version}, and this program reads up to {VERSION}: use a newer one"));
        }
        if let Some(needs) = value.get("needs").and_then(serde_json::Value::as_array) {
            for kind in needs.iter().filter_map(|n| n.get("kind").and_then(serde_json::Value::as_str)) {
                if !NEED_KINDS.contains(&kind) {
                    return fail(format!("asks for {kind:?}, which this program doesn't know: use a newer one"));
                }
            }
        }
        let manifest: Manifest = serde_json::from_value(value).map_err(|e| ParcelError(format!("parcel.json can't be used: {e}")))?;
        manifest.check()?;
        Ok(manifest)
    }

    /// The rules the types can't say.
    pub fn check(&self) -> Result<(), ParcelError> {
        if self.needs.is_empty() || self.needs.len() > MAX_NEEDS {
            return fail(format!("has 1 to {MAX_NEEDS} needs, not {}", self.needs.len()));
        }
        if !hex_of(&self.id, 32) {
            return fail("has an id that isn't 32 lower-case hexadecimal digits");
        }
        if self.site.chars().count() > 200 || self.site.chars().any(char::is_control) {
            return fail("names its site in more than one line of 200 characters");
        }
        let mut files = std::collections::BTreeSet::new();
        for need in &self.needs {
            webcraft_model::name_ok("list of keys", need.list()).map_err(ParcelError)?;
            if let Need::CheckKeys { keys, .. } = need {
                if keys.is_empty() || keys.len() > 64 || !keys.iter().all(|k| fingerprint_ok(k)) {
                    return fail("has a check whose keys aren't 1 to 64 fingerprints");
                }
                if keys.iter().enumerate().any(|(i, k)| keys[..i].contains(k)) {
                    return fail("names a key twice in one check");
                }
            }
            if let Need::OpenTips { tips, .. } = need {
                if tips.is_empty() || tips.len() > MAX_TIPS || !tips.iter().all(|t| tip_id_ok(t)) {
                    return fail(format!("has tips to open whose ids aren't 1 to {MAX_TIPS} ids of letters, digits, - and _"));
                }
                if tips.iter().enumerate().any(|(i, t)| tips[..i].contains(t)) {
                    return fail("names a tip twice");
                }
            }
            for (file, _) in returns(need).returns {
                if !files.insert(file.clone()) {
                    return fail(format!("asks twice for {file}"));
                }
            }
        }
        Ok(())
    }
}

fn hex_of(text: &str, len: usize) -> bool {
    text.len() == len && text.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// A version 4 or 6 fingerprint, in upper-case hexadecimal.
fn fingerprint_ok(key: &str) -> bool {
    (key.len() == 40 || key.len() == 64) && key.bytes().all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b))
}

/// A check's answer read: each key and what it said, `Some(value)` for [`OPENED`] and `None` for [`NOT_OPENED`]. `None` when it is anything
/// but such lines, at most 64 and one a key. The one reader of the format, used on both sides.
pub fn read_answer(bytes: &[u8]) -> Option<Vec<(String, Option<String>)>> {
    let text = std::str::from_utf8(bytes).ok()?;
    // Exactly as the sidecar writes it: every line ended with a line feed, and no carriage return.
    if text.contains('\r') || !(text.is_empty() || text.ends_with('\n')) {
        return None;
    }
    let mut said: Vec<(String, Option<String>)> = Vec::new();
    for line in text.lines() {
        let (key, rest) = line.split_once(' ')?;
        let value = if rest == NOT_OPENED {
            None
        } else {
            let value = rest.strip_prefix(OPENED)?.strip_prefix(' ')?;
            if !hex_of(value, 64) {
                return None;
            }
            Some(value.to_owned())
        };
        if !fingerprint_ok(key) || said.len() == 64 || said.iter().any(|(k, _)| k == key) {
            return None;
        }
        said.push((key.to_owned(), value));
    }
    Some(said)
}

/// Whether a check's answer is only lines of a fingerprint and [`OPENED`] with a value, or [`NOT_OPENED`], at most one a key.
pub fn answer_ok(bytes: &[u8]) -> bool {
    read_answer(bytes).is_some()
}

/// The SHA-256 of `text`, in lower-case hexadecimal.
pub fn sha256_hex(text: &[u8]) -> String {
    Sha256::digest(text).iter().map(|b| format!("{b:02x}")).collect()
}

/// What `make` is asked for: a need's kind and its list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wanted {
    MakeKeys(String),
    CheckKeys(String),
    /// The list the tips were sealed to, and each tip: its row's id and the sealed value, as `serve` stored it.
    OpenTips {
        list: String,
        tips: Vec<(String, String)>,
    },
}

/// The online side's record of a parcel it made, in `<data>/parcels/<id>.json`: what was asked for, and what only it knows. [`take`] believes
/// this and not the parcel, which whoever carries it can change. Once taken, it becomes `<id>.taken.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    pub id: String,
    pub made: String,
    pub asked: Vec<Asked>,
}

/// One need, as the online side asked for it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Asked {
    /// `replaces` is the SHA-256 of the list's keys file when the parcel was made (`None`: there was none): new keys go in only over that
    /// file, so an older parcel can't put back keys a newer one replaced. `installed` once they went in, so taking the parcel again doesn't
    /// put them in twice.
    MakeKeys {
        list: String,
        replaces: Option<String>,
        #[serde(default)]
        installed: bool,
    },
    /// A test for each key, sealed to it alone; each must answer with its own test's value.
    CheckKeys { list: String, tests: Vec<KeyTest> },
    /// The ids of the tips it carried.
    OpenTips { list: String, tips: Vec<String> },
}

/// One key's test, as the record keeps it: `expect` is the SHA-256 of the value it holds, never the value.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyTest {
    pub key: String,
    pub expect: String,
}

impl Asked {
    fn need(&self) -> Need {
        match self {
            Asked::MakeKeys { list, .. } => Need::MakeKeys { list: list.clone() },
            Asked::CheckKeys { list, tests } => Need::CheckKeys { list: list.clone(), keys: tests.iter().map(|t| t.key.clone()).collect() },
            Asked::OpenTips { list, tips } => Need::OpenTips { list: list.clone(), tips: tips.clone() },
        }
    }
}

/// The folder of the records in `data`.
pub const RECORDS: &str = "parcels";

/// Makes the parcel `dir` (which must not exist) for the site `site`, keeping its data in `data`, and the record of it there. A check seals a
/// fresh test to each of the list's keys that can be sealed to now, to it alone; the digest of what each holds stays in the record.
pub fn make(dir: &Path, site: &str, data: &Path, wanted: &[Wanted], now: i64) -> Result<Manifest, ParcelError> {
    // Anything there, a link that leads nowhere included, is refused: the folder is made new, and nothing is made through a link.
    if std::fs::symlink_metadata(dir).is_ok() {
        return fail(format!("{} is there already: a parcel is made into a new folder", dir.display()));
    }
    let random = |n: usize| -> Result<String, ParcelError> {
        let mut bytes = vec![0u8; n];
        getrandom::fill(&mut bytes).map_err(|_| ParcelError("got no random bytes from the system".to_owned()))?;
        Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
    };
    let id = random(16)?;
    let mut asked = Vec::new();
    let mut files: Vec<(PathBuf, String)> = Vec::new();
    for w in wanted {
        match w {
            Wanted::MakeKeys(list) => {
                webcraft_model::name_ok("list of keys", list).map_err(ParcelError)?;
                let now_there = read_file(&data.join("seal").join(format!("{list}.pub.asc")), MAX_FILE)?;
                asked.push(Asked::MakeKeys { list: list.clone(), replaces: now_there.map(|b| sha256_hex(&b)), installed: false });
            }
            Wanted::CheckKeys(list) => {
                webcraft_model::name_ok("list of keys", list).map_err(ParcelError)?;
                let keys = data.join("seal").join(format!("{list}.pub.asc"));
                let bytes = read_file(&keys, MAX_FILE)?.ok_or_else(|| ParcelError(format!("can't check {list}: {} isn't there", keys.display())))?;
                let recipients =
                    webcraft_seal::Recipients::parse(&bytes).map_err(|why| ParcelError(format!("can't check {list}: its file {why}")))?;
                let mut tests = Vec::new();
                for key in recipients.keys().iter().filter(|k| k.standing(now).is_ok()) {
                    let fingerprint = key.fingerprint().to_owned();
                    let value = random(32)?;
                    let sealed = recipients
                        .only(&fingerprint)
                        .and_then(|one| one.seal(&test_text(list, &fingerprint, &value), now).ok())
                        .ok_or_else(|| ParcelError(format!("can't check {list}: its key {fingerprint} can't be sealed to")))?;
                    files.push((PathBuf::from(test_file(list, &fingerprint)), sealed));
                    tests.push(KeyTest { key: fingerprint, expect: sha256_hex(value.as_bytes()) });
                }
                if tests.is_empty() {
                    return fail(format!("can't check {list}: none of its keys can be sealed to now"));
                }
                asked.push(Asked::CheckKeys { list: list.clone(), tests });
            }
            Wanted::OpenTips { list, tips } => {
                webcraft_model::name_ok("list of keys", list).map_err(ParcelError)?;
                let mut ids = Vec::new();
                for (id, sealed) in tips {
                    if !tip_id_ok(id) {
                        return fail(format!(
                            "can't carry a tip whose id isn't 1 to 64 letters, digits, - and _ ({:?})",
                            id.chars().take(80).collect::<String>()
                        ));
                    }
                    // Only a sealed value goes on the stick: whatever else a field held would travel readable.
                    if !webcraft_model::sealed_ok(sealed) || !webcraft_seal::is_sealed_message(sealed) {
                        return fail(format!("can't carry the tip {id}: it isn't a sealed message, so it would travel readable"));
                    }
                    files.push((PathBuf::from(tip_file(list, id)), sealed.clone()));
                    ids.push(id.clone());
                }
                asked.push(Asked::OpenTips { list: list.clone(), tips: ids });
            }
        }
    }
    let needs = asked.iter().map(Asked::need).collect();
    let site = site.chars().filter(|c| !c.is_control()).take(200).collect();
    let manifest = Manifest { format: FORMAT.to_owned(), version: VERSION, id: id.clone(), site, made: said(now), needs };
    manifest.check()?;
    let io = |e: std::io::Error| ParcelError(format!("couldn't be written: {e}"));
    let records = data.join(RECORDS);
    std::fs::create_dir_all(&records).map_err(io)?;
    let record = Record { id: id.clone(), made: said(now), asked };
    write_new(
        &records.join(format!("{id}.json")),
        (serde_json::to_string_pretty(&record).map_err(|e| ParcelError(e.to_string()))? + "\n").as_bytes(),
    )?;
    if let Some(parent) = dir.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(io)?;
    }
    std::fs::create_dir(dir).map_err(io)?;
    std::fs::create_dir(dir.join("in")).map_err(io)?;
    std::fs::create_dir(dir.join("out")).map_err(io)?;
    for (name, text) in files {
        write_new(&dir.join("in").join(name), text.as_bytes())?;
    }
    let json = serde_json::to_string_pretty(&manifest).map_err(|e| ParcelError(e.to_string()))?;
    write_new(&dir.join("parcel.json"), (json + "\n").as_bytes())?;
    Ok(manifest)
}

/// Writes a file that must not be there yet, so nothing in the way (a link, a file left behind) is followed or written over.
pub fn write_new(path: &Path, bytes: &[u8]) -> Result<(), ParcelError> {
    use std::io::Write as _;
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .and_then(|mut f| f.write_all(bytes).and_then(|()| f.sync_all()))
        .map_err(|e| ParcelError(format!("couldn't write {}: {e}", path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default())))
}

/// Whether `dir` is a folder of its own, not a link to one.
pub fn real_folder(dir: &Path) -> bool {
    std::fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir())
}

fn said(at: i64) -> String {
    chrono::DateTime::from_timestamp(at, 0).map(|t| t.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)).unwrap_or_default()
}

/// What [`take`] did with one need.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Taken {
    /// New keys for `list` are in place; the file they replaced is kept beside them, named for when it was replaced.
    Installed { list: String, fingerprints: Vec<String> },
    /// New keys for `list` came back and were **not** put in place: the operator must compare these with what the sidecar showed and say so.
    ToConfirm { list: String, fingerprints: Vec<String> },
    /// What each key the test was sealed to said of it. A key that sent no answer is among `not`.
    Checked { list: String, opened: Vec<String>, not: Vec<(String, String)> },
    /// The tips were opened on the offline machine; `read` are the ids the person chose to say they read (none, when they chose to say
    /// nothing).
    Opened { list: String, read: Vec<String> },
    /// A need whose file isn't there: not done yet.
    NotDone { list: String, file: String },
}

impl Taken {
    /// Whether this leaves nothing for the operator to do.
    pub fn settled(&self) -> bool {
        match self {
            Taken::Installed { .. } | Taken::Opened { .. } => true,
            Taken::Checked { not, .. } => not.is_empty(),
            Taken::ToConfirm { .. } | Taken::NotDone { .. } => false,
        }
    }
}

/// Takes back what the parcel `dir` holds in `out/`, for the site keeping its data in `data`, by the online side's record of it and not by what
/// the parcel says it asked for. A list's new keys are put in place only when every one of their fingerprints is in `accept`: the operator
/// compares them with what the sidecar showed. A fingerprint in `accept` that came back for no list is refused, and so are keys for a list whose
/// keys changed since the parcel was made. Everything is judged before anything is changed, and one take runs at a time in a data folder. When everything is settled the record is marked taken, and the parcel can't be taken
/// again. Anything in `out/` the record doesn't name is left alone, and named in the second list.
pub fn take(dir: &Path, data: &Path, accept: &[String], now: i64) -> Result<(Vec<Taken>, Vec<String>), ParcelError> {
    let manifest = Manifest::read(dir)?;
    let records = data.join(RECORDS);
    let record_file = records.join(format!("{}.json", manifest.id));
    let _lock = Lock::take(&records.join(".take.lock"), now)?;
    if records.join(format!("{}.taken.json", manifest.id)).exists() {
        return fail("was taken back already");
    }
    let bytes = read_file(&record_file, MAX_MANIFEST)?
        .ok_or_else(|| ParcelError("wasn't made here: there is no record of it in this data folder".to_owned()))?;
    let record: Record = serde_json::from_slice(&bytes).map_err(|e| ParcelError(format!("has a record that can't be read: {e}")))?;
    if record.id != manifest.id || record.asked.iter().map(Asked::need).collect::<Vec<_>>() != manifest.needs {
        return fail("asks for something else than what was made: it was changed on the way, so nothing in it is used");
    }
    let out = dir.join("out");
    if out.exists() && !real_folder(&out) {
        return fail("has an out/ that isn't a folder of its own");
    }
    let mut given = std::collections::BTreeSet::new();
    for a in accept {
        let typed: String = a.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_uppercase();
        if !fingerprint_ok(&typed) {
            return fail(format!(
                "can't be taken with --accept {:?}: a fingerprint is 40 or 64 hexadecimal digits, typed from the offline machine's screen",
                a.chars().take(80).collect::<String>()
            ));
        }
        given.insert(typed);
    }
    let mut came_back = std::collections::BTreeSet::new();
    // Judged first, all of it.
    let mut plan: Vec<(Taken, Option<Vec<u8>>)> = Vec::new();
    let mut expected = std::collections::BTreeSet::new();
    for asked in &record.asked {
        let need = asked.need();
        for (file, _) in returns(&need).returns {
            expected.insert(file.clone());
            if let Asked::MakeKeys { list, installed: true, .. } = asked {
                // Put in place by an earlier take of this parcel: said again, never put in twice.
                let bytes = read_file(&out.join(&file), MAX_FILE).ok().flatten().unwrap_or_default();
                let fingerprints: Vec<String> = webcraft_seal::Recipients::parse(&bytes)
                    .map(|k| k.keys().iter().map(|k| k.fingerprint().to_owned()).collect())
                    .unwrap_or_default();
                came_back.extend(fingerprints.iter().cloned());
                plan.push((Taken::Installed { list: list.clone(), fingerprints }, None));
                continue;
            }
            let Some(bytes) = read_file(&out.join(&file), MAX_FILE)? else {
                plan.push((Taken::NotDone { list: need.list().to_owned(), file }, None));
                continue;
            };
            plan.push(match asked {
                Asked::MakeKeys { list, replaces, .. } => {
                    let keys = webcraft_seal::Recipients::parse(&bytes)
                        .map_err(|why| ParcelError(format!("sent back keys for {list}, and the file {why}")))?;
                    if keys.keys().iter().filter(|k| k.standing(now).is_ok()).count() < 2 {
                        return fail(format!(
                            "sent back fewer than two keys for {list} that can be sealed to: a key and a spare are needed, so that losing one loses nothing"
                        ));
                    }
                    let fingerprints: Vec<String> = keys.keys().iter().map(|k| k.fingerprint().to_owned()).collect();
                    came_back.extend(fingerprints.iter().cloned());
                    if fingerprints.iter().all(|f| given.contains(f)) {
                        let now_there = read_file(&data.join("seal").join(format!("{list}.pub.asc")), MAX_FILE)?.map(|b| sha256_hex(&b));
                        if &now_there != replaces {
                            return fail(format!(
                                "was made before the keys for {list} last changed, so its keys would put back older ones: make a new parcel. Nothing was put in place"
                            ));
                        }
                        (Taken::Installed { list: list.clone(), fingerprints }, Some(bytes))
                    } else {
                        (Taken::ToConfirm { list: list.clone(), fingerprints }, None)
                    }
                }
                Asked::CheckKeys { list, tests } => (checked(list, tests, &bytes)?, None),
                Asked::OpenTips { list, tips } => {
                    let read = read_ids(&bytes, tips).ok_or_else(|| {
                        ParcelError(format!("sent back a list of tips read for {list} that isn't only ids of the tips it carried, each once"))
                    })?;
                    (Taken::Opened { list: list.clone(), read }, None)
                }
            });
        }
    }
    if let Some(stray) = given.iter().find(|f| !came_back.contains(*f)) {
        return fail(format!("brought back no key {stray}, which --accept names: nothing was put in place"));
    }
    let mut record = record;
    let mut put = Vec::new();
    for (taken, bytes) in &plan {
        if let (Taken::Installed { list, .. }, Some(bytes)) = (taken, bytes) {
            install(data, list, bytes, now).map_err(|e| ParcelError(format!("{e}{}", already(&put))))?;
            put.push(list.clone());
            for asked in &mut record.asked {
                if let Asked::MakeKeys { list: l, installed, .. } = asked
                    && l == list
                {
                    *installed = true;
                }
            }
            save_record(&record_file, &record).map_err(|e| ParcelError(format!("{e}{}", already(&put))))?;
        }
    }
    if plan.iter().all(|(t, _)| t.settled()) {
        std::fs::rename(&record_file, records.join(format!("{}.taken.json", manifest.id)))
            .map_err(|e| ParcelError(format!("couldn't mark the record taken: {e}{}", already(&put))))?;
        sync_folder(&records);
    }
    let mut left = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&out) {
        for entry in entries.flatten().take(1000) {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !expected.contains(&name) {
                left.push(name);
            }
        }
    }
    left.sort();
    Ok((plan.into_iter().map(|(t, _)| t).collect(), left))
}

/// What an error says after keys went in, so the operator knows they did.
fn already(put: &[String]) -> String {
    if put.is_empty() { String::new() } else { format!(". The keys for {} were put in place before this", put.join(", ")) }
}

/// Writes the record anew in one step.
fn save_record(path: &Path, record: &Record) -> Result<(), ParcelError> {
    let part = path.with_extension("json.part");
    if std::fs::symlink_metadata(&part).is_ok() {
        std::fs::remove_file(&part).map_err(|e| ParcelError(format!("couldn't keep its record: {e}")))?;
    }
    write_new(&part, (serde_json::to_string_pretty(record).map_err(|e| ParcelError(e.to_string()))? + "\n").as_bytes())?;
    std::fs::rename(&part, path).map_err(|e| ParcelError(format!("couldn't keep its record: {e}")))?;
    if let Some(dir) = path.parent() {
        sync_folder(dir);
    }
    Ok(())
}

/// One take at a time in a data folder, whichever parcel: a file made new among the records, saying which process and when, and removed when
/// the take ends. One left by a take that was stopped is said, with what it says, and removed by hand.
struct Lock(PathBuf);

impl Lock {
    fn take(path: &Path, now: i64) -> Result<Lock, ParcelError> {
        use std::io::Write as _;
        match std::fs::OpenOptions::new().write(true).create_new(true).open(path) {
            Ok(mut file) => {
                let _ = writeln!(file, "process {}, from {}", std::process::id(), said(now));
                Ok(Lock(path.to_owned()))
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                let held = read_file(path, 200)
                    .ok()
                    .flatten()
                    .map(|b| String::from_utf8_lossy(&b).trim().chars().filter(|c| !c.is_control()).collect::<String>());
                fail(format!(
                    "can't be taken now: another take is running in this data folder, or one was stopped ({}). If none is running, remove {} and take it again",
                    held.filter(|h| !h.is_empty()).unwrap_or_else(|| "it says nothing".to_owned()),
                    path.display()
                ))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => fail("wasn't made here: there is no record of it in this data folder"),
            Err(e) => fail(format!("couldn't be taken: {e}")),
        }
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Writes a folder's list of names to the disk, so a rename in it outlasts a loss of power. Where a folder can't be opened for this, as on
/// Windows, the rename stands as the system keeps it.
fn sync_folder(dir: &Path) {
    if let Ok(folder) = std::fs::File::open(dir) {
        let _ = folder.sync_all();
    }
}

/// Puts new public keys in place of the list's in one step: the new file is written whole beside it and renamed over it, so a running server
/// reads the old keys or the new ones and never none. The file replaced is kept, named for when, and never written over.
fn install(data: &Path, list: &str, bytes: &[u8], now: i64) -> Result<(), ParcelError> {
    let dir = data.join("seal");
    let io = |e: std::io::Error| ParcelError(format!("couldn't put the keys in place: {e}"));
    if dir.exists() && !real_folder(&dir) {
        return fail("can't put keys in place: seal/ in the data folder isn't a folder of its own");
    }
    std::fs::create_dir_all(&dir).map_err(io)?;
    let file = dir.join(format!("{list}.pub.asc"));
    let part = dir.join(format!(".{list}.pub.asc.part"));
    if std::fs::symlink_metadata(&part).is_ok() {
        std::fs::remove_file(&part).map_err(io)?;
    }
    write_new(&part, bytes)?;
    if let Some(old) = read_file(&file, MAX_FILE)? {
        let stamp = chrono::DateTime::from_timestamp(now, 0).map(|t| t.format("%Y%m%dT%H%M%SZ").to_string()).unwrap_or_default();
        let kept = (0..100).map(|n| dir.join(if n == 0 { format!("{list}.pub.asc.{stamp}.old") } else { format!("{list}.pub.asc.{stamp}-{n}.old") }));
        let mut done = false;
        for path in kept {
            if write_new(&path, &old).is_ok() {
                done = true;
                break;
            }
        }
        if !done {
            return fail("couldn't keep the keys it would replace");
        }
    }
    std::fs::rename(&part, &file).map_err(io)?;
    sync_folder(&dir);
    Ok(())
}

/// Reads a check's answer, a line for each key, judged against what the record knows: each key's test and the digest of the value it held. A
/// key the record names that sent no line, or another value, didn't open its test; a line for a key the record doesn't name is ignored. An
/// answer that is anything but such lines is refused whole.
fn checked(list: &str, tests: &[KeyTest], bytes: &[u8]) -> Result<Taken, ParcelError> {
    let said = read_answer(bytes).ok_or_else(|| ParcelError(format!("sent back a check of {list} that isn't only a line for each key")))?;
    let (mut opened, mut not) = (Vec::new(), Vec::new());
    for test in tests {
        match said.iter().find(|(k, _)| *k == test.key).map(|(_, v)| v) {
            Some(Some(value)) if sha256_hex(value.as_bytes()) == test.expect => opened.push(test.key.clone()),
            Some(Some(_)) => not.push((test.key.clone(), "it answered with something else than its test held".to_owned())),
            Some(None) => not.push((test.key.clone(), "it couldn't open its test".to_owned())),
            None => not.push((test.key.clone(), "it sent no answer".to_owned())),
        }
    }
    Ok(Taken::Checked { list: list.to_owned(), opened, not })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_test_word_for_word_gives_its_value() {
        let key = "A".repeat(40);
        let value = "0123456789abcdef".repeat(4);
        assert_eq!(test_value(&test_text("tips", &key, &value), "tips", &key).as_deref(), Some(value.as_str()));
        assert_eq!(test_value(&test_text("tips", &key, &value), "orders", &key), None, "another list's");
        assert_eq!(test_value(&test_text("tips", &key, &value), "tips", &"B".repeat(40)), None, "another key's");
        assert_eq!(test_value(&(test_text("tips", &key, &value) + "more"), "tips", &key), None);
        assert_eq!(test_value("message:\n    meet at nine\n", "tips", &key), None);
    }
}
