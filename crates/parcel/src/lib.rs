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

/// The kinds of need this release knows, as the file writes them.
pub const NEED_KINDS: [&str; 2] = ["makeKeys", "checkKeys"];

/// One thing to do on the offline machine. A fixed set, as nodes are: a parcel names what to do and never carries code.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Need {
    /// Make a key in use and a spare for the list `list` (`seal/<list>.pub.asc` on the server).
    MakeKeys { list: String },
    /// Open the test message `in/<list>.check.asc`, sealed to the list's keys, with each key held offline. `expect` is the SHA-256 of what it
    /// says, in hexadecimal, so that [`take`] can tell it was opened without being able to open it.
    CheckKeys { list: String, expect: String },
}

impl Need {
    pub fn list(&self) -> &str {
        match self {
            Need::MakeKeys { list } | Need::CheckKeys { list, .. } => list,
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
    /// One line for each key: its fingerprint, a space, and [`OPENED`] with the SHA-256 of what it opened, or why it couldn't.
    CheckLines,
}

/// The one table of what each need carries.
pub fn returns(need: &Need) -> Carries {
    match need {
        Need::MakeKeys { list } => Carries { brings: Vec::new(), returns: vec![(format!("{list}.pub.asc"), Returned::PublicKeys)] },
        Need::CheckKeys { list, .. } => {
            Carries { brings: vec![format!("{list}.check.asc")], returns: vec![(format!("{list}.check.txt"), Returned::CheckLines)] }
        }
    }
}

/// `parcel.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub format: String,
    pub version: u32,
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
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(max.saturating_add(1)).read_to_end(&mut bytes))
        .map_err(|_| ParcelError(format!("{name} can't be read")))?;
    if bytes.len() as u64 > max {
        return fail(format!("{name} is over {} KiB", max / 1024));
    }
    Ok(Some(bytes))
}

impl Manifest {
    /// Reads and judges `parcel.json` in `dir`.
    pub fn read(dir: &Path) -> Result<Self, ParcelError> {
        let bytes = read_file(&dir.join("parcel.json"), MAX_MANIFEST)?.ok_or_else(|| ParcelError("has no parcel.json".to_owned()))?;
        let value: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| ParcelError(format!("parcel.json isn't JSON: {e}")))?;
        if value.get("format").and_then(serde_json::Value::as_str) != Some(FORMAT) {
            return fail("parcel.json isn't a WebCraft parcel");
        }
        let version = value.get("version").and_then(serde_json::Value::as_u64).unwrap_or(0);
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
        if self.site.chars().count() > 200 || self.site.chars().any(char::is_control) {
            return fail("names its site in more than one line of 200 characters");
        }
        let mut files = std::collections::BTreeSet::new();
        for need in &self.needs {
            webcraft_model::name_ok("list of keys", need.list()).map_err(ParcelError)?;
            if let Need::CheckKeys { expect, .. } = need
                && (expect.len() != 64 || !expect.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()))
            {
                return fail("has a check whose expected answer isn't 64 lower-case hexadecimal digits");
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

/// The SHA-256 of `text`, in lower-case hexadecimal.
pub fn sha256_hex(text: &[u8]) -> String {
    Sha256::digest(text).iter().map(|b| format!("{b:02x}")).collect()
}

/// What `make` is asked for: a need's kind and its list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wanted {
    MakeKeys(String),
    CheckKeys(String),
}

/// Makes the parcel `dir` (which must not exist) for the site `site`, keeping its data in `data`. A check seals a fresh test message to the
/// list's keys as they are now, so that only someone holding them can say what it holds.
pub fn make(dir: &Path, site: &str, data: &Path, wanted: &[Wanted], now: i64) -> Result<Manifest, ParcelError> {
    if dir.exists() {
        return fail(format!("{} is there already: a parcel is made into a new folder", dir.display()));
    }
    let mut needs = Vec::new();
    let mut files: Vec<(PathBuf, String)> = Vec::new();
    for w in wanted {
        match w {
            Wanted::MakeKeys(list) => needs.push(Need::MakeKeys { list: list.clone() }),
            Wanted::CheckKeys(list) => {
                webcraft_model::name_ok("list of keys", list).map_err(ParcelError)?;
                let keys = data.join("seal").join(format!("{list}.pub.asc"));
                let bytes = read_file(&keys, MAX_FILE)?.ok_or_else(|| ParcelError(format!("can't check {list}: {} isn't there", keys.display())))?;
                let recipients =
                    webcraft_seal::Recipients::parse(&bytes).map_err(|why| ParcelError(format!("can't check {list}: its file {why}")))?;
                let mut nonce = [0u8; 16];
                getrandom::fill(&mut nonce).map_err(|_| ParcelError("got no random bytes from the system".to_owned()))?;
                let token: String = nonce.iter().map(|b| format!("{b:02x}")).collect();
                let text = format!("A test from WebCraft, made {}.\nIf you can read this, the key works: {token}\n", said(now));
                let sealed =
                    recipients.seal(&text, now).map_err(|_| ParcelError(format!("can't check {list}: none of its keys can be sealed to now")))?;
                needs.push(Need::CheckKeys { list: list.clone(), expect: sha256_hex(text.as_bytes()) });
                files.push((PathBuf::from(format!("{list}.check.asc")), sealed));
            }
        }
    }
    let manifest = Manifest {
        format: FORMAT.to_owned(),
        version: VERSION,
        site: site.chars().filter(|c| !c.is_control()).take(200).collect(),
        made: said(now),
        needs,
    };
    manifest.check()?;
    let io = |e: std::io::Error| ParcelError(format!("couldn't be written: {e}"));
    std::fs::create_dir_all(dir.join("in")).map_err(io)?;
    std::fs::create_dir_all(dir.join("out")).map_err(io)?;
    for (name, text) in files {
        std::fs::write(dir.join("in").join(name), text).map_err(io)?;
    }
    let json = serde_json::to_string_pretty(&manifest).map_err(|e| ParcelError(e.to_string()))?;
    std::fs::write(dir.join("parcel.json"), json + "\n").map_err(io)?;
    Ok(manifest)
}

fn said(at: i64) -> String {
    chrono::DateTime::from_timestamp(at, 0).map(|t| t.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)).unwrap_or_default()
}

/// What [`take`] did with one file sent back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Taken {
    /// New keys for `list` are in place; the file they replaced, if there was one, is kept beside them with `.old`.
    Installed { list: String, fingerprints: Vec<String> },
    /// What each key said of the test.
    Checked { list: String, opened: Vec<String>, not: Vec<(String, String)> },
    /// A need whose file isn't there: not done yet.
    NotDone { list: String, file: String },
}

/// Takes back what the parcel `dir` holds in `out/`, for the site keeping its data in `data`: only the files the table names, each checked
/// as its kind says. Anything else in `out/` is left alone, and named in the second list.
pub fn take(dir: &Path, data: &Path) -> Result<(Vec<Taken>, Vec<String>), ParcelError> {
    let manifest = Manifest::read(dir)?;
    let out = dir.join("out");
    let mut done = Vec::new();
    let mut expected = std::collections::BTreeSet::new();
    for need in &manifest.needs {
        for (file, kind) in returns(need).returns {
            expected.insert(file.clone());
            let Some(bytes) = read_file(&out.join(&file), MAX_FILE)? else {
                done.push(Taken::NotDone { list: need.list().to_owned(), file });
                continue;
            };
            done.push(match (kind, need) {
                (Returned::PublicKeys, _) => install(data, need.list(), &bytes)?,
                (Returned::CheckLines, Need::CheckKeys { list, expect }) => checked(list, expect, &bytes)?,
                (Returned::CheckLines, _) => return fail("has a check's answer for a need that isn't a check"),
            });
        }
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
    Ok((done, left))
}

/// Puts new public keys in place of the list's, after `webcraft-seal`'s check, keeping the file they replace.
fn install(data: &Path, list: &str, bytes: &[u8]) -> Result<Taken, ParcelError> {
    let keys = webcraft_seal::Recipients::parse(bytes).map_err(|why| ParcelError(format!("sent back keys for {list}, and the file {why}")))?;
    let dir = data.join("seal");
    let io = |e: std::io::Error| ParcelError(format!("couldn't put the keys in place: {e}"));
    std::fs::create_dir_all(&dir).map_err(io)?;
    let file = dir.join(format!("{list}.pub.asc"));
    if file.exists() {
        std::fs::rename(&file, dir.join(format!("{list}.pub.asc.old"))).map_err(io)?;
    }
    // Written whole beside it and moved into place, so a running server never reads half of it.
    let part = dir.join(format!(".{list}.pub.asc.part"));
    std::fs::write(&part, bytes).and_then(|()| std::fs::rename(&part, &file)).map_err(io)?;
    Ok(Taken::Installed { list: list.to_owned(), fingerprints: keys.keys().iter().map(|k| k.fingerprint().to_owned()).collect() })
}

/// Reads a check's answer: lines of a fingerprint and what came of it, judged against the expected digest.
fn checked(list: &str, expect: &str, bytes: &[u8]) -> Result<Taken, ParcelError> {
    let text = std::str::from_utf8(bytes).map_err(|_| ParcelError(format!("sent back a check of {list} that isn't text")))?;
    let (mut opened, mut not) = (Vec::new(), Vec::new());
    for line in text.lines().filter(|l| !l.trim().is_empty()).take(64) {
        let (fingerprint, said) = line.split_once(' ').unwrap_or((line, ""));
        let fingerprint: String = fingerprint.chars().filter(char::is_ascii_hexdigit).take(64).collect();
        match said.strip_prefix(OPENED).map(str::trim) {
            Some(digest) if digest == expect => opened.push(fingerprint),
            Some(_) => not.push((fingerprint, "it opened something else than the test".to_owned())),
            None => not.push((fingerprint, said.chars().filter(|c| !c.is_control()).take(200).collect())),
        }
    }
    Ok(Taken::Checked { list: list.to_owned(), opened, not })
}
