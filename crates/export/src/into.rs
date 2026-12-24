//! Export into an existing project, owning only what WebCraft writes (`docs/design.md` §12.2).
//!
//! A project keeps `.webcraft/manifest.json`: every file WebCraft wrote and the SHA-256 of what it
//! wrote. [`plan`] compares the files of an export with the project and the manifest and says what
//! would happen to each one, before anything is written; [`apply`] does exactly that.
//!
//! The rules, for each file the export writes:
//! - it doesn't exist: written ([`Action::Create`]);
//! - WebCraft wrote it before and its hash still matches: rewritten ([`Action::Replace`]);
//! - it already holds exactly what would be written: left as it is ([`Action::Same`]), and claimed
//!   in the manifest only if WebCraft wrote it before;
//! - WebCraft wrote it before and it has changed: left alone, with the new version beside it as
//!   `<name>.webcraft-new` ([`Action::KeepEdited`]);
//! - WebCraft never wrote it and it exists: left alone, new version beside it
//!   ([`Action::KeepExisting`]).
//!
//! A file in the manifest that this export no longer writes is left where it is and reported
//! ([`Action::NoLongerWritten`]), and dropped from the manifest only if nobody has changed it.
//! **Nothing is ever deleted**, a file whose hash doesn't match is never overwritten, nothing is
//! written outside the project, and no symbolic link is followed (see [`look`]). The manifest is
//! written last. A manifest that can't be read is an error, never a fresh start.

use std::collections::BTreeMap;
#[cfg(not(target_arch = "wasm32"))]
use std::collections::BTreeSet;
#[cfg(not(target_arch = "wasm32"))]
use std::io::Read as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
#[cfg(not(target_arch = "wasm32"))]
use sha2::{Digest, Sha256};

#[cfg(not(target_arch = "wasm32"))]
use crate::Site;
#[cfg(not(target_arch = "wasm32"))]
use crate::tailwind::Styles;
#[cfg(not(target_arch = "wasm32"))]
use crate::targets::{Report, Target, export_report};
use crate::{ExportError, OutFile};

/// The folder in the project that is WebCraft's own.
pub const MANIFEST_DIR: &str = ".webcraft";
/// The manifest, relative to the project.
pub const MANIFEST_PATH: &str = ".webcraft/manifest.json";
/// What is added to a file's name for the new version written beside a file that was left alone.
pub const BESIDE: &str = ".webcraft-new";
/// The manifest's `format`.
pub const FORMAT: &str = "webcraft-manifest";
/// The manifest's `version`.
pub const VERSION: u32 = 1;
/// The largest manifest that is read: `files.manifest_bytes` in `[limits]` (4 MiB by default; `u64::MAX` for no limit).
#[cfg(not(target_arch = "wasm32"))]
fn max_manifest() -> u64 {
    webcraft_model::limits::most_bytes(webcraft_model::limits::current().files.manifest_bytes)
}
/// The largest file that is hashed; a larger one counts as changed: `files.hashed_bytes` (64 MiB by default).
#[cfg(not(target_arch = "wasm32"))]
fn max_hashed() -> u64 {
    webcraft_model::limits::most_bytes(webcraft_model::limits::current().files.hashed_bytes)
}

/// What a project's `.webcraft/manifest.json` holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    /// Always [`FORMAT`].
    pub format: String,
    /// Always [`VERSION`].
    pub version: u32,
    /// The site's name, when it was written.
    pub site: String,
    /// The target's id, when it was written.
    pub target: String,
    /// The styles' id, when it was written.
    pub styles: String,
    /// Each file WebCraft wrote: its path relative to the project, and the SHA-256 (lowercase hex) of
    /// what it wrote.
    pub files: BTreeMap<String, String>,
}

/// What an export is of, for the manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Meta {
    pub site: String,
    pub target: String,
    pub styles: String,
}

/// Why an export into a project can't go ahead. Nothing has been written when one of these is
/// returned from [`plan`]; from [`apply`] see its documentation.
#[derive(Debug)]
pub enum IntoError {
    Export(ExportError),
    /// A path that isn't a plain path inside the project: absolute, with `..`, empty parts,
    /// backslashes or colons, or inside WebCraft's own folder.
    BadPath(String),
    /// A symbolic link on the way to a file; none is followed.
    Link(String),
    /// A file where a folder is needed (the path names the file).
    NotAFolder(String),
    /// A folder or something else that isn't a file where a file is to be written.
    NotAFile(String),
    /// The manifest can't be read; the sentence says why.
    Manifest(String),
    /// The project changed between the plan and the writing, so nothing more was written.
    Changed(String),
    Io {
        path: String,
        why: String,
    },
}

impl std::fmt::Display for IntoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            IntoError::Export(e) => e.fmt(f),
            IntoError::BadPath(p) => write!(f, "{p:?} is not a path inside the project"),
            IntoError::Link(p) => write!(f, "{p:?} is, or is inside, a symbolic link; WebCraft doesn't write through those"),
            IntoError::NotAFolder(p) => write!(f, "{p:?} is a file, and a folder is needed there"),
            IntoError::NotAFile(p) => write!(f, "{p:?} is not an ordinary file, so WebCraft can't write a file there"),
            IntoError::Manifest(why) => write!(f, "{MANIFEST_PATH} can't be read ({why}); nothing was written. Fix or move it to start again"),
            IntoError::Changed(p) => write!(f, "{p:?} changed since the plan was made; nothing more was written, plan again"),
            IntoError::Io { path, why } => write!(f, "{path}: {why}"),
        }
    }
}

impl std::error::Error for IntoError {}

impl From<ExportError> for IntoError {
    fn from(e: ExportError) -> Self {
        IntoError::Export(e)
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn io(path: &str, e: &std::io::Error) -> IntoError {
    IntoError::Io { path: path.to_owned(), why: e.to_string() }
}

/// What happens to a file's new version when the file itself is left alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Beside {
    /// `<name>.webcraft-new` doesn't exist: written.
    Create,
    /// It exists, WebCraft wrote it and nobody changed it: rewritten.
    Replace,
    /// It already holds exactly this.
    Same,
    /// It exists and is not WebCraft's to overwrite: the new version isn't written at all.
    Blocked,
}

/// What happens to one path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Doesn't exist: written.
    Create,
    /// WebCraft's, unchanged: rewritten.
    Replace,
    /// Already holds exactly what would be written: nothing to do.
    Same,
    /// WebCraft wrote it, someone changed it: left alone, new version beside.
    KeepEdited(Beside),
    /// WebCraft never wrote it: left alone, new version beside.
    KeepExisting(Beside),
    /// In the manifest, and this export doesn't write it: left where it is. `edited` says whether it
    /// has changed since (and so stays in the manifest).
    NoLongerWritten { edited: bool },
}

/// One path of the plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Relative to the project, with `/` between parts.
    pub path: String,
    pub action: Action,
}

impl Entry {
    /// Where the new version goes when this file is left alone.
    pub fn beside_path(&self) -> String {
        format!("{}{BESIDE}", self.path)
    }

    /// Whether this file is left as it is although the export would change it (or no longer writes it):
    /// what the person is told about.
    pub fn is_kept(&self) -> bool {
        matches!(self.action, Action::KeepEdited(_) | Action::KeepExisting(_) | Action::NoLongerWritten { .. })
    }

    /// How many files writing this entry writes (0, or 1; the new version beside counts).
    fn writes(&self) -> usize {
        match self.action {
            Action::Create | Action::Replace => 1,
            Action::KeepEdited(b) | Action::KeepExisting(b) => usize::from(matches!(b, Beside::Create | Beside::Replace)),
            Action::Same | Action::NoLongerWritten { .. } => 0,
        }
    }
}

impl std::fmt::Display for Entry {
    /// One plain sentence, for the command line.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let path = &self.path;
        let beside = |b: Beside| -> String {
            match b {
                Beside::Create | Beside::Replace => format!("new version written beside it as {path}{BESIDE}"),
                Beside::Same => format!("{path}{BESIDE} already holds the new version"),
                Beside::Blocked => format!("{path}{BESIDE} exists and is not WebCraft's to overwrite, so the new version was not written"),
            }
        };
        match self.action {
            Action::Create => write!(f, "write {path}"),
            Action::Replace => write!(f, "rewrite {path} (WebCraft's, unchanged)"),
            Action::Same => write!(f, "same {path} (already holds this)"),
            Action::KeepEdited(b) => write!(f, "kept {path}: changed since WebCraft wrote it; {}", beside(b)),
            Action::KeepExisting(b) => write!(f, "kept {path}: it was there and WebCraft never wrote it; {}", beside(b)),
            Action::NoLongerWritten { edited } => {
                write!(f, "left {path}: no longer written by WebCraft; remove it yourself if you don't need it")?;
                if edited { write!(f, " (it has been changed since)") } else { Ok(()) }
            }
        }
    }
}

/// What an export into a project would do, worked out before anything is written.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    project: PathBuf,
    meta: Meta,
    files: Vec<OutFile>,
    entries: Vec<Entry>,
    previous: Option<Manifest>,
    manifest: Manifest,
}

impl Plan {
    /// The project folder.
    pub fn project(&self) -> &Path {
        &self.project
    }

    /// Every path, in order: the export's files by path, then the files no longer written.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The manifest that will be written last.
    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    /// How many files [`apply`] writes, not counting the manifest.
    pub fn writes(&self) -> usize {
        self.entries.iter().map(Entry::writes).sum()
    }

    /// The entries the person is told about (see [`Entry::is_kept`]).
    pub fn kept(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(|e| e.is_kept())
    }
}

#[cfg(not(target_arch = "wasm32"))]
use crate::components::hex;
/// The SHA-256 of `bytes`, in lowercase hexadecimal (one copy, in `components`).
pub use crate::components::sha256_hex;

/// Checks that `path` is a plain relative path: parts separated by `/`, none empty, `.` or `..`, no
/// backslash, colon or control character.
fn check_syntax(path: &str) -> Result<(), IntoError> {
    let bad = || IntoError::BadPath(path.to_owned());
    if path.is_empty() || path.chars().any(|c| c.is_control() || c == '\\' || c == ':') {
        return Err(bad());
    }
    for part in path.split('/') {
        if part.is_empty() || part == "." || part == ".." || part.trim() != part {
            return Err(bad());
        }
    }
    Ok(())
}

/// Checks that `path` is a path WebCraft may write inside a project: a plain relative path (no
/// absolute path, `..`, empty part, backslash, colon or control character) that is not inside
/// WebCraft's own folder, `.webcraft`.
pub fn check_path(path: &str) -> Result<(), IntoError> {
    check_syntax(path)?;
    if path.split('/').next().is_some_and(|first| first.eq_ignore_ascii_case(MANIFEST_DIR)) {
        return Err(IntoError::BadPath(path.to_owned()));
    }
    Ok(())
}

/// What is on disk at a path.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Found {
    Missing,
    File,
    /// A folder, or anything else that is not an ordinary file.
    Other,
}

/// Looks at `rel` below `root`, one part at a time, without following anything: a symbolic link at
/// any part (the last one included, inside the project or out of it) is an error, and so is a file
/// where a folder is needed. Parts that don't exist yet can't be links, so the walk stops there.
#[cfg(not(target_arch = "wasm32"))]
fn look(root: &Path, rel: &str) -> Result<Found, IntoError> {
    check_syntax(rel)?;
    let mut here = root.to_path_buf();
    let mut parts = rel.split('/').peekable();
    let mut so_far = String::new();
    while let Some(part) = parts.next() {
        if !so_far.is_empty() {
            so_far.push('/');
        }
        so_far.push_str(part);
        here.push(part);
        let meta = match std::fs::symlink_metadata(&here) {
            Ok(meta) => meta,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Found::Missing),
            Err(e) => return Err(io(&so_far, &e)),
        };
        let kind = meta.file_type();
        if kind.is_symlink() {
            return Err(IntoError::Link(so_far));
        }
        if parts.peek().is_some() {
            if !kind.is_dir() {
                return Err(IntoError::NotAFolder(so_far));
            }
        } else {
            return Ok(if kind.is_file() { Found::File } else { Found::Other });
        }
    }
    Ok(Found::Missing)
}

/// The SHA-256 of an ordinary file's bytes, or `None` when it is larger than [`max_hashed`] (which
/// counts as changed). Call it only after [`look`] said `File`.
#[cfg(not(target_arch = "wasm32"))]
fn hash_file(root: &Path, rel: &str) -> Result<Option<String>, IntoError> {
    let path = root.join(rel);
    let mut file = std::fs::File::open(&path).map_err(|e| io(rel, &e))?;
    let len = file.metadata().map_err(|e| io(rel, &e))?.len();
    let most = max_hashed();
    if len > most {
        return Ok(None);
    }
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    let mut total: u64 = 0;
    loop {
        let n = file.read(&mut buffer).map_err(|e| io(rel, &e))?;
        if n == 0 {
            break;
        }
        total = total.saturating_add(n as u64);
        if total > most {
            return Ok(None);
        }
        hasher.update(buffer.get(..n).unwrap_or(&[]));
    }
    Ok(Some(hex(hasher.finalize().as_slice())))
}

/// Reads the project's manifest: `None` when there is none yet. A manifest that is there and can't be
/// read (not JSON, the wrong format or version, a path outside the project, a bad hash, too large, a
/// folder, a symbolic link) is an error.
#[cfg(not(target_arch = "wasm32"))]
pub fn read_manifest(project: &Path) -> Result<Option<Manifest>, IntoError> {
    let bad = |why: &str| IntoError::Manifest(why.to_owned());
    match look(project, MANIFEST_PATH) {
        Ok(Found::Missing) => return Ok(None),
        Ok(Found::File) => {}
        Ok(Found::Other) => return Err(bad("it is not a file")),
        Err(IntoError::Link(_)) => return Err(bad("it is, or is inside, a symbolic link")),
        Err(IntoError::NotAFolder(_)) => return Err(bad(".webcraft is a file, not a folder")),
        Err(e) => return Err(e),
    }
    let path = project.join(MANIFEST_PATH);
    let len = std::fs::metadata(&path).map_err(|e| io(MANIFEST_PATH, &e))?.len();
    let most = max_manifest();
    if len > most {
        return Err(bad(&format!("it is larger than {most} bytes (files.manifest_bytes)")));
    }
    let text = std::fs::read_to_string(&path).map_err(|e| IntoError::Manifest(e.to_string()))?;
    let manifest: Manifest = serde_json::from_str(&text).map_err(|e| IntoError::Manifest(e.to_string()))?;
    if manifest.format != FORMAT {
        return Err(bad("its format is not webcraft-manifest"));
    }
    if manifest.version != VERSION {
        return Err(IntoError::Manifest(format!("it is version {}, and this WebCraft reads version {VERSION}", manifest.version)));
    }
    for (path, hash) in &manifest.files {
        if check_path(path).is_err() {
            return Err(IntoError::Manifest(format!("{path:?} is not a path inside the project")));
        }
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
            return Err(IntoError::Manifest(format!("the hash of {path:?} is not a SHA-256 in lowercase hex")));
        }
    }
    Ok(Some(manifest))
}

/// Works out what exporting `files` into `project` would do, given the manifest the project has (from
/// [`read_manifest`]). Writes nothing.
#[cfg(not(target_arch = "wasm32"))]
pub fn plan(project: &Path, files: &[OutFile], meta: &Meta, previous: Option<&Manifest>) -> Result<Plan, IntoError> {
    // The project itself is the person's choice and may be reached through a link; everything below it
    // is checked.
    let root = match std::fs::metadata(project) {
        Ok(m) if m.is_dir() => std::fs::canonicalize(project).map_err(|e| io(&project.display().to_string(), &e))?,
        Ok(_) => return Err(IntoError::NotAFolder(project.display().to_string())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => project.to_path_buf(),
        Err(e) => return Err(io(&project.display().to_string(), &e)),
    };
    let mut sorted: Vec<&OutFile> = files.iter().collect();
    sorted.sort_by(|a, b| a.path.cmp(&b.path));
    let mut seen = BTreeSet::new();
    for f in &sorted {
        check_path(&f.path)?;
        if f.path.ends_with(BESIDE) || !seen.insert(f.path.as_str()) {
            return Err(IntoError::BadPath(f.path.clone()));
        }
    }
    let owned = |path: &str| previous.and_then(|m| m.files.get(path)).map(String::as_str);
    let mut entries = Vec::with_capacity(sorted.len());
    let mut new_files: BTreeMap<String, String> = BTreeMap::new();
    for f in &sorted {
        let hash = sha256_hex(f.contents.as_bytes());
        let was = owned(&f.path);
        let action = match look(&root, &f.path)? {
            Found::Missing => Action::Create,
            Found::Other => return Err(IntoError::NotAFile(f.path.clone())),
            Found::File => {
                let on_disk = hash_file(&root, &f.path)?;
                if on_disk.as_deref() == Some(hash.as_str()) {
                    Action::Same
                } else if was.is_some() && on_disk.as_deref() == was {
                    Action::Replace
                } else {
                    let beside_path = format!("{}{BESIDE}", f.path);
                    let beside = beside_state(&root, &beside_path, &hash, owned(&beside_path))?;
                    if was.is_some() { Action::KeepEdited(beside) } else { Action::KeepExisting(beside) }
                }
            }
        };
        match action {
            Action::Create | Action::Replace => {
                new_files.insert(f.path.clone(), hash.clone());
            }
            // Identical bytes are WebCraft's only if WebCraft wrote the file before. A file the
            // project already had stays the project's, even when it happens to match: claiming it
            // would let a later export overwrite a file WebCraft never wrote.
            Action::Same => {
                if was.is_some() {
                    new_files.insert(f.path.clone(), hash.clone());
                }
            }
            // The old hash stays: next time the file is compared with what WebCraft wrote.
            Action::KeepEdited(_) => {
                if let Some(old) = was {
                    new_files.insert(f.path.clone(), old.to_owned());
                }
            }
            Action::KeepExisting(_) | Action::NoLongerWritten { .. } => {}
        }
        if let Action::KeepEdited(b) | Action::KeepExisting(b) = action {
            let beside_path = format!("{}{BESIDE}", f.path);
            match b {
                Beside::Create | Beside::Replace | Beside::Same => {
                    new_files.insert(beside_path, hash);
                }
                Beside::Blocked => {
                    if let Some(old) = owned(&beside_path) {
                        new_files.insert(beside_path, old.to_owned());
                    }
                }
            }
        }
        entries.push(Entry { path: f.path.clone(), action });
    }
    // What the manifest lists that this export doesn't write (a new version written beside counts as
    // written).
    if let Some(previous) = previous {
        let mut leftovers = Vec::new();
        for (path, old) in &previous.files {
            if seen.contains(path.as_str()) || beside_of_written(&entries, path) {
                continue;
            }
            // A path that can't be looked at safely (a link on the way) is not read, and counts as changed.
            let edited = match look(&root, path) {
                Ok(Found::Missing) => continue,
                Ok(Found::File) => hash_file(&root, path)?.as_deref() != Some(old.as_str()),
                Ok(Found::Other) | Err(IntoError::Link(_) | IntoError::NotAFolder(_)) => true,
                Err(e) => return Err(e),
            };
            if edited {
                new_files.insert(path.clone(), old.clone());
            }
            leftovers.push(Entry { path: path.clone(), action: Action::NoLongerWritten { edited } });
        }
        entries.extend(leftovers);
    }
    let manifest = Manifest {
        format: FORMAT.to_owned(),
        version: VERSION,
        site: meta.site.clone(),
        target: meta.target.clone(),
        styles: meta.styles.clone(),
        files: new_files,
    };
    Ok(Plan { project: root, meta: meta.clone(), files: files.to_vec(), entries, previous: previous.cloned(), manifest })
}

/// Whether `path` is the `.webcraft-new` of a file in `entries` that is being kept (so it is part of
/// this export, not a leftover).
#[cfg(not(target_arch = "wasm32"))]
fn beside_of_written(entries: &[Entry], path: &str) -> bool {
    path.strip_suffix(BESIDE)
        .is_some_and(|name| entries.iter().any(|e| e.path == name && matches!(e.action, Action::KeepEdited(_) | Action::KeepExisting(_))))
}

/// What happens to the new version written beside a file that is left alone.
#[cfg(not(target_arch = "wasm32"))]
fn beside_state(root: &Path, path: &str, hash: &str, owned: Option<&str>) -> Result<Beside, IntoError> {
    Ok(match look(root, path)? {
        Found::Missing => Beside::Create,
        Found::Other => Beside::Blocked,
        Found::File => {
            let on_disk = hash_file(root, path)?;
            if on_disk.as_deref() == Some(hash) {
                Beside::Same
            } else if owned.is_some() && on_disk.as_deref() == owned {
                Beside::Replace
            } else {
                Beside::Blocked
            }
        }
    })
}

/// Reads the project's manifest and works out the plan for `files` ([`read_manifest`], then [`plan`]).
#[cfg(not(target_arch = "wasm32"))]
pub fn plan_project(project: &Path, files: &[OutFile], meta: &Meta) -> Result<Plan, IntoError> {
    let previous = read_manifest(project)?;
    plan(project, files, meta, previous.as_ref())
}

/// Exports `site` as `target` with `styles` and plans writing it into `project`. Also returns the
/// export's report: what the table of utility classes had no row for, and the code the target did
/// not write.
#[cfg(not(target_arch = "wasm32"))]
pub fn plan_site(site: &Site, project: &Path, target: Target, styles: Styles) -> Result<(Plan, Report), IntoError> {
    let (files, report) = export_report(site, target, styles)?;
    let meta = Meta { site: site.name.clone(), target: target.id().to_owned(), styles: styles.id().to_owned() };
    Ok((plan_project(project, &files, &meta)?, report))
}

/// What [`apply`] wrote.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Written {
    /// The files written, not counting the manifest, by path (a new version beside is its own path).
    pub files: Vec<String>,
}

/// Writes the plan: each file as a temporary file renamed into place (a new file is created exclusively,
/// so one that appeared since the plan is never replaced), then the manifest, last. Before anything is
/// written the plan is worked out again; if the project is no longer as the plan saw it, nothing is
/// written and the error is [`IntoError::Changed`]. If a write fails part-way, what was written is
/// recorded in the manifest on a best-effort basis and the error is returned.
#[cfg(not(target_arch = "wasm32"))]
pub fn apply(plan: &Plan) -> Result<Written, IntoError> {
    let again = self::plan(&plan.project, &plan.files, &plan.meta, read_manifest(&plan.project)?.as_ref())?;
    if again.entries != plan.entries {
        let which = plan.entries.iter().zip(&again.entries).find(|(a, b)| a != b).map_or_else(|| MANIFEST_PATH.to_owned(), |(a, _)| a.path.clone());
        return Err(IntoError::Changed(which));
    }
    std::fs::create_dir_all(&plan.project).map_err(|e| io(&plan.project.display().to_string(), &e))?;
    let mut written = Written::default();
    let mut recorded = plan.previous.as_ref().map_or_else(BTreeMap::new, |m| m.files.clone());
    let result = write_files(plan, &mut written, &mut recorded);
    match result {
        Ok(()) => {
            write_manifest(&plan.project, &plan.manifest)?;
            Ok(written)
        }
        Err(e) => {
            // Record what did get written, so the next export knows those files are WebCraft's.
            let partial = Manifest { files: recorded, ..plan.manifest.clone() };
            let _ = write_manifest(&plan.project, &partial);
            Err(e)
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn write_files(plan: &Plan, written: &mut Written, recorded: &mut BTreeMap<String, String>) -> Result<(), IntoError> {
    let contents: BTreeMap<&str, &str> = plan.files.iter().map(|f| (f.path.as_str(), f.contents.as_str())).collect();
    for entry in &plan.entries {
        let Some(text) = contents.get(entry.path.as_str()) else { continue };
        let hash = sha256_hex(text.as_bytes());
        let (path, how) = match entry.action {
            Action::Create => (entry.path.clone(), Beside::Create),
            Action::Replace => (entry.path.clone(), Beside::Replace),
            Action::KeepEdited(b) | Action::KeepExisting(b) => (entry.beside_path(), b),
            Action::Same | Action::NoLongerWritten { .. } => continue,
        };
        if matches!(how, Beside::Same | Beside::Blocked) {
            continue;
        }
        write_one(&plan.project, &path, text, how == Beside::Replace)?;
        recorded.insert(path.clone(), hash);
        written.files.push(path);
    }
    Ok(())
}

/// Writes one file: its folders first, after looking once more at every part of its path.
#[cfg(not(target_arch = "wasm32"))]
fn write_one(root: &Path, rel: &str, text: &str, replace: bool) -> Result<(), IntoError> {
    let found = look(root, rel)?;
    let exists = match found {
        Found::Missing => false,
        Found::File => true,
        Found::Other => return Err(IntoError::NotAFile(rel.to_owned())),
    };
    if exists != replace {
        return Err(IntoError::Changed(rel.to_owned()));
    }
    let path = root.join(rel);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| io(rel, &e))?;
    }
    let result = if replace { craft_atomic::atomic_write(&path, text.as_bytes()) } else { craft_atomic::write_new(&path, text.as_bytes()) };
    result.map_err(|e| if e.kind() == std::io::ErrorKind::AlreadyExists { IntoError::Changed(rel.to_owned()) } else { io(rel, &e) })
}

/// The manifest as it is written: sorted, indented, ending in a newline.
#[cfg(not(target_arch = "wasm32"))]
fn manifest_text(manifest: &Manifest) -> Result<String, IntoError> {
    let mut text = serde_json::to_string_pretty(manifest).map_err(|e| IntoError::Manifest(e.to_string()))?;
    text.push('\n');
    Ok(text)
}

#[cfg(not(target_arch = "wasm32"))]
fn write_manifest(root: &Path, manifest: &Manifest) -> Result<(), IntoError> {
    let text = manifest_text(manifest)?;
    let exists = match look(root, MANIFEST_PATH)? {
        Found::Missing => false,
        Found::File => true,
        Found::Other => return Err(IntoError::NotAFile(MANIFEST_PATH.to_owned())),
    };
    let path = root.join(MANIFEST_PATH);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| io(MANIFEST_PATH, &e))?;
    }
    let result = if exists { craft_atomic::atomic_write(&path, text.as_bytes()) } else { craft_atomic::write_new(&path, text.as_bytes()) };
    result.map_err(|e| io(MANIFEST_PATH, &e))
}
