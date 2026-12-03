//! The host that holds files, once: drafts, going live, versions and notes on any [`Store`] (WC-16f1).
//!
//! ```text
//! <meta>drafts/<n>[-<token>]/     the review build of draft n: what the person is shown
//! <meta>staged/<n>[-<token>]/     the plain build draft n goes live as (a draft's review layer is never published)
//! <live>                          the live site
//! <meta>versions/<n>/             every version that has been live, kept
//! <meta>versions.json             id, time, which is live, and (live at the top) the files WebCraft wrote there
//! <meta>notes/                    snapshot files dropped in by the designer, or by whatever the host does
//! <meta>.webcraft-host            marks the base as one host's: it holds the host's id
//! ```
//!
//! There are two layouts, chosen by [`Layout::live_at_top`]:
//!
//! - **`live/` under the base** (`<meta>` is empty, `<live>` is `live/`): the web server serves `<base>/live`. Everything in
//!   `live/` is WebCraft's, so going live makes it hold exactly the new version.
//! - **Live at the base itself** (`<meta>` is `_webcraft/`, `<live>` is the base): for hosts that serve the top of a bucket or a
//!   web root. The base may hold files that are not WebCraft's. Going live writes the new files, removes only files WebCraft
//!   wrote for an earlier version (`versions.json` lists them) and refuses a new file whose name is a file WebCraft didn't
//!   write, so nothing of anyone's is overwritten or removed.
//!
//! A host is only ever written to when its marker holds the host's id: a site file can come from anyone and name any host.
//! A draft is as private as its address: with [`Layout::draft_tokens`] a draft's folder name carries a random 12-character
//! token, which is the only thing that keeps it from being guessed.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::store::{Listed, MAX_FILE_BYTES, MAX_GET_BYTES, MAX_SITE_BYTES, MAX_SITE_FILES, Store, path_ok, too_large};
use crate::{Addresses, Approve, Asset, Can, Draft, DraftBuild, Host, NoteFile, OutFile, PublishError, Version, now_rfc3339, random_hex};

/// The most snapshot files `notes` reads in one go.
pub const MAX_NOTE_FILES: usize = 100;
/// The largest snapshot file `notes` reads.
pub const MAX_NOTE_BYTES: u64 = MAX_GET_BYTES;
/// The most drafts and versions the index holds.
const MAX_ENTRIES: usize = 10_000;
/// The largest `versions.json` read.
const MAX_INDEX_BYTES: usize = 4_000_000;
/// The most bytes of a marker read.
const MAX_MARKER: usize = 256;

/// The file that marks a base as connected to one site's host: it holds the host's id.
pub const MARKER: &str = ".webcraft-host";
/// The folder WebCraft's own parts go in when the live site is at the top.
pub const META: &str = "_webcraft/";

/// How a host lays out what it keeps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Layout {
    /// The live site is the base itself, and WebCraft's other parts are under `_webcraft/`.
    pub live_at_top: bool,
    /// A draft's folder name carries a random token, because the draft's address is what keeps it private.
    pub draft_tokens: bool,
}

impl Layout {
    /// What a host that is served over the web gets: tokens on drafts whenever they could be reached from outside.
    pub fn for_remote(live_at_top: bool) -> Layout {
        Layout { live_at_top, draft_tokens: true }
    }

    fn meta(self) -> &'static str {
        if self.live_at_top { META } else { "" }
    }

    fn live(self) -> &'static str {
        if self.live_at_top { "" } else { "live/" }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    id: u64,
    /// When the draft was made.
    when: String,
    /// When it went live first, if it has.
    was_live: Option<String>,
    /// The random part of the draft's folder names, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    token: Option<String>,
}

impl Entry {
    /// What the draft's folders under `drafts/` and `staged/` are called.
    fn folder(&self) -> String {
        match &self.token {
            Some(token) => format!("{}-{token}", self.id),
            None => self.id.to_string(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Index {
    format: String,
    version: u32,
    /// The next draft's number.
    next: u64,
    /// The id of the version that is live.
    live: Option<u64>,
    entries: Vec<Entry>,
    /// With the live site at the top: every file WebCraft has written there, so nothing else is removed or overwritten.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    live_files: Vec<String>,
}

const FORMAT: &str = "webcraft-versions";

/// A host on any [`Store`].
#[derive(Debug)]
pub struct FilesHost<S: Store> {
    store: S,
    layout: Layout,
    /// The marker is not written yet: a host whose every write is a commit (a git branch) writes it with the first write, so
    /// that connecting and testing change nothing on the host. See [`FilesHost::open_lazily`].
    unmarked: Option<String>,
}

impl<S: Store> FilesHost<S> {
    /// Makes the base the host `id`'s, as Connect a host does once the person has chosen it: writes the marker. A base that
    /// already has something of its own where WebCraft's parts go (a `live/`, or a `_webcraft/`) and no marker is refused, so
    /// connecting never adopts files that are someone else's.
    pub fn claim_store(mut store: S, layout: Layout, id: &str) -> Result<FilesHost<S>, PublishError> {
        let marker = marker_path(layout);
        if read_marker(&mut store, layout)?.is_none() {
            let (theirs, what) = if layout.live_at_top { ("_webcraft", "\"_webcraft\" folder") } else { ("live", "\"live\" folder") };
            if store.exists(theirs)? {
                return Err(PublishError::new(format!(
                    "The {} already has a {what} that WebCraft didn't make. Choose an empty {}, or one WebCraft published to before.",
                    store.noun(),
                    store.noun()
                )));
            }
        }
        store.put(&marker, format!("{id}\n").as_bytes())?;
        Ok(FilesHost { store, layout, unmarked: None })
    }

    /// The host `id` on `store`: its marker must hold `id`. Anything else is refused before a file is touched.
    pub fn open_store(mut store: S, layout: Layout, id: &str) -> Result<FilesHost<S>, PublishError> {
        match read_marker(&mut store, layout)? {
            Some(found) if found == id => Ok(FilesHost { store, layout, unmarked: None }),
            _ => Err(PublishError::new(format!(
                "This {} isn't connected to this site on this computer, so WebCraft won't write to it. Connect the host again and choose the {}.",
                store.noun(),
                store.noun()
            ))),
        }
    }

    /// The host `id` on a store where every write is a commit. A marker that is there must hold `id`, as in
    /// [`FilesHost::open_store`]. A marker that is not there is allowed, after the same refusal as [`FilesHost::claim_store`] of a
    /// base with a `_webcraft` or `live` folder of someone else's, and is written with the first write instead of now, so that
    /// connecting and testing make no commit.
    pub fn open_lazily(mut store: S, layout: Layout, id: &str) -> Result<FilesHost<S>, PublishError> {
        match read_marker(&mut store, layout)? {
            Some(found) if found == id => Ok(FilesHost { store, layout, unmarked: None }),
            Some(_) => Err(PublishError::new(format!(
                "This {} isn't connected to this site on this computer, so WebCraft won't write to it. Connect the host again and choose the {}.",
                store.noun(),
                store.noun()
            ))),
            None => {
                let (theirs, what) = if layout.live_at_top { ("_webcraft", "\"_webcraft\" folder") } else { ("live", "\"live\" folder") };
                if store.exists(theirs)? {
                    return Err(PublishError::new(format!(
                        "The {} already has a {what} that WebCraft didn't make. Choose an empty {}, or one WebCraft published to before.",
                        store.noun(),
                        store.noun()
                    )));
                }
                Ok(FilesHost { store, layout, unmarked: Some(id.to_owned()) })
            }
        }
    }

    /// Writes the marker if it has not been written yet.
    fn mark(&mut self) -> Result<(), PublishError> {
        if let Some(id) = self.unmarked.clone() {
            self.store.note("WebCraft: connect this site");
            self.store.put(&marker_path(self.layout), format!("{id}\n").as_bytes())?;
            self.unmarked = None;
        }
        Ok(())
    }

    /// The files of the live site, by their path in the site (no `live/`), for the Files area: links are left out and so are
    /// WebCraft's own parts (the marker and `_webcraft/` when the live site is at the top).
    pub fn live_files(&mut self) -> Result<Vec<Listed>, PublishError> {
        let live = self.layout.live();
        let listed = self.store.list(live.trim_end_matches('/'))?;
        let mut out = Vec::new();
        for file in listed {
            if file.link {
                continue;
            }
            let Some(path) = file.path.strip_prefix(live).map(str::to_owned) else { continue };
            if self.is_own(&path) {
                continue;
            }
            out.push(Listed { path, ..file });
        }
        Ok(out)
    }

    /// One file of the live site, by its path in the site.
    pub fn live_get(&mut self, path: &str) -> Result<Vec<u8>, PublishError> {
        self.live_path(path)?;
        let full = format!("{}{path}", self.layout.live());
        self.store.get(&full)?.ok_or_else(|| PublishError::new(format!("{path} isn't on the host any more.")))
    }

    /// Writes one file of the live site. A file that is there is replaced only when `replace` says so, because the person was
    /// asked about it; if it turns up when they weren't, nothing is written. Whether it replaced one is the answer.
    pub fn live_put(&mut self, path: &str, bytes: &[u8], replace: bool) -> Result<bool, PublishError> {
        self.live_path(path)?;
        if bytes.len() as u64 > MAX_FILE_BYTES {
            return Err(too_large(path, bytes.len()));
        }
        let full = format!("{}{path}", self.layout.live());
        let there = self.store.exists(&full)?;
        if there && !replace {
            return Err(PublishError::new(format!(
                "{path} is on the host now, and you haven't been asked about replacing it. Refresh the list, then choose Put again."
            )));
        }
        self.mark()?;
        self.store.note(&format!("WebCraft: put {path}"));
        self.store.put(&full, bytes)?;
        Ok(there)
    }

    /// Whether `path` (in the live site) is one of WebCraft's own parts, which the Files area never lists or touches.
    fn is_own(&self, path: &str) -> bool {
        self.layout.live_at_top && (path == MARKER || path == META.trim_end_matches('/') || path.starts_with(META))
    }

    fn live_path(&self, path: &str) -> Result<(), PublishError> {
        path_ok(path)?;
        if self.is_own(path) {
            return Err(PublishError::new(format!("{path} is one of WebCraft's own files on the host, so the Files area leaves it alone.")));
        }
        Ok(())
    }

    /// The store under the host.
    pub fn store(&self) -> &S {
        &self.store
    }

    /// The store under the host, to change.
    pub fn store_mut(&mut self) -> &mut S {
        &mut self.store
    }

    fn index_path(&self) -> String {
        format!("{}versions.json", self.layout.meta())
    }

    fn read_index(&mut self) -> Result<Index, PublishError> {
        let path = self.index_path();
        let Some(bytes) = self.store.get(&path)? else {
            return Ok(Index { format: FORMAT.to_owned(), version: 1, next: 1, ..Index::default() });
        };
        if bytes.len() > MAX_INDEX_BYTES {
            return Err(PublishError::new("versions.json is too large to be WebCraft's."));
        }
        let index: Index = serde_json::from_slice(&bytes)
            .map_err(|_| PublishError::new("versions.json isn't one WebCraft wrote. Move it away to start the list again."))?;
        if index.format != FORMAT || index.version != 1 || index.entries.len() > MAX_ENTRIES {
            return Err(PublishError::new("versions.json isn't one this WebCraft can read."));
        }
        if index.live_files.iter().any(|f| path_ok(f).is_err()) || index.live_files.len() > crate::store::MAX_LISTED {
            return Err(PublishError::new("versions.json lists files that aren't WebCraft's to touch."));
        }
        Ok(index)
    }

    fn write_index(&mut self, index: &Index) -> Result<(), PublishError> {
        let text = serde_json::to_string_pretty(index).map_err(|_| PublishError::new("The list of versions couldn't be written."))?;
        let path = self.index_path();
        self.store.put(&path, text.as_bytes())
    }

    fn number(id: &str, noun: &str) -> Result<u64, PublishError> {
        id.parse::<u64>().map_err(|_| PublishError::new(format!("{id:?} isn't a draft or version of this {noun}.")))
    }

    /// Checks a build's files before any is written.
    fn check_files(files: &[OutFile], assets: usize) -> Result<(), PublishError> {
        if files.len().saturating_add(assets) > MAX_SITE_FILES {
            return Err(PublishError::new(format!(
                "The site has {} files; a host can take at most {MAX_SITE_FILES}.",
                files.len().saturating_add(assets)
            )));
        }
        for file in files {
            path_ok(&file.path)?;
            if u64::try_from(file.contents.len()).unwrap_or(u64::MAX) > MAX_FILE_BYTES {
                return Err(too_large(&file.path, file.contents.len()));
            }
        }
        Ok(())
    }

    /// Writes the build's pages and the assets under `dir`.
    fn put_tree(&mut self, dir: &str, files: &[OutFile], assets: &[Asset]) -> Result<(), PublishError> {
        let pages = files.iter().map(|f| (format!("{dir}/{}", f.path), f.contents.clone().into_bytes()));
        let batch: Vec<(String, Vec<u8>)> = pages.chain(assets.iter().map(|a| (format!("{dir}/{}", a.path), a.bytes.clone()))).collect();
        self.store.put_many(&batch)
    }

    /// Every file under `dir` as (path relative to it, bytes). A link anywhere is an error.
    fn read_tree(&mut self, dir: &str) -> Result<Vec<(String, Vec<u8>)>, PublishError> {
        let listed = self.store.list(dir)?;
        if let Some(link) = listed.iter().find(|l| l.link) {
            return Err(PublishError::new(format!("{} is a link; WebCraft doesn't follow links.", link.path)));
        }
        if listed.len() > MAX_SITE_FILES {
            return Err(PublishError::new(format!("{dir} holds more than {MAX_SITE_FILES} files, which isn't a site WebCraft made.")));
        }
        let total: u64 = listed.iter().map(|l| l.size.unwrap_or(0)).sum();
        if total > MAX_SITE_BYTES {
            return Err(PublishError::new(format!("{dir} holds more than {} MB, which isn't a site WebCraft made.", MAX_SITE_BYTES / 1_000_000)));
        }
        let paths: Vec<String> = listed.iter().map(|l| l.path.clone()).collect();
        let got = self.store.get_many(&paths)?;
        let prefix = format!("{}/", dir.trim_end_matches('/'));
        let mut out = Vec::new();
        for (path, bytes) in paths.into_iter().zip(got) {
            let Some(bytes) = bytes else {
                return Err(PublishError::new(format!("{path} went missing while it was being read.")));
            };
            let rel = path.strip_prefix(&prefix).unwrap_or(&path).to_owned();
            out.push((rel, bytes));
        }
        Ok(out)
    }

    /// Makes the live site hold `files`, as the layout allows. See the module's documentation.
    fn replace_live(&mut self, files: &[(String, Vec<u8>)], index: &mut Index, what: &str) -> Result<(), PublishError> {
        let message = format!("WebCraft: {what}");
        for (path, bytes) in files {
            path_ok(path)?;
            if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_FILE_BYTES {
                return Err(too_large(path, bytes.len()));
            }
        }
        let live = self.layout.live();
        let new_paths: BTreeSet<String> = files.iter().map(|(p, _)| format!("{live}{p}")).collect();
        if self.layout.live_at_top {
            let owned: BTreeSet<&String> = index.live_files.iter().collect();
            let existing = self.store.list("")?;
            for found in &existing {
                if found.path.starts_with(META) || owned.contains(&found.path) {
                    continue;
                }
                if new_paths.contains(&found.path) {
                    return Err(PublishError::new(format!(
                        "The {} already has a file {} that WebCraft didn't publish, and the new site has a file of the same name. WebCraft won't replace it: move or rename one of them.",
                        self.store.noun(),
                        found.path
                    )));
                }
            }
            // Write down what is about to be written first, so a failure part-way leaves nothing WebCraft can't own up to.
            let before: BTreeSet<String> = index.live_files.iter().cloned().collect();
            index.live_files = before.union(&new_paths).cloned().collect();
            self.store.note(&message);
            self.write_index(index)?;
            let batch: Vec<(String, Vec<u8>)> = files.iter().map(|(p, b)| (format!("{live}{p}"), b.clone())).collect();
            self.store.note(&message);
            self.store.put_many(&batch)?;
            let stale: Vec<String> = before.difference(&new_paths).cloned().collect();
            self.store.note(&message);
            self.store.delete_many(&stale)?;
            index.live_files = new_paths.into_iter().collect();
            Ok(())
        } else {
            let batch: Vec<(String, Vec<u8>)> = files.iter().map(|(p, b)| (format!("{live}{p}"), b.clone())).collect();
            self.store.note(&message);
            self.store.put_many(&batch)?;
            let existing = self.store.list("live")?;
            if let Some(link) = existing.iter().find(|l| l.link) {
                return Err(PublishError::new(format!("{} is a link; WebCraft doesn't follow links.", link.path)));
            }
            let stale: Vec<String> = existing.into_iter().map(|l| l.path).filter(|p| !new_paths.contains(p)).collect();
            self.store.note(&message);
            self.store.delete_many(&stale)
        }
    }

    fn entry_folder(index: &Index, n: u64) -> Option<String> {
        index.entries.iter().find(|e| e.id == n).map(Entry::folder)
    }
}

fn marker_path(layout: Layout) -> String {
    format!("{}{MARKER}", layout.meta())
}

/// The host id the base's marker holds, if it has one.
fn read_marker<S: Store>(store: &mut S, layout: Layout) -> Result<Option<String>, PublishError> {
    match store.get(&marker_path(layout))? {
        None => Ok(None),
        Some(bytes) if bytes.len() > MAX_MARKER => {
            Err(PublishError::new(format!("The {}'s {MARKER} isn't a small file, so WebCraft won't use it.", store.noun())))
        }
        Some(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).trim().to_owned())),
    }
}

impl<S: Store> Host for FilesHost<S> {
    fn capabilities(&self) -> Can {
        Can { draft: true, promote: true, versions: true, restore: true, notes: true }
    }

    fn describe(&self) -> String {
        self.store.describe()
    }

    fn addresses(&self) -> Addresses {
        Addresses::default()
    }

    fn test(&mut self) -> Result<String, PublishError> {
        let index = self.read_index()?;
        let n = index.entries.len();
        let holds = format!("It holds {n} {}.", if n == 1 { "draft or version" } else { "drafts or versions" });
        // A list, then (unless the store says what it found without writing) a write and a delete of a small file in WebCraft's own
        // part of the host.
        self.store.list(if self.layout.live_at_top { "_webcraft" } else { "drafts" })?;
        if let Some(found) = self.store.check()? {
            return Ok(format!("{found} {holds}"));
        }
        let probe = format!("{}.webcraft-test", self.layout.meta());
        self.store.put(&probe, b"ok")?;
        if self.store.get(&probe)?.as_deref() != Some(b"ok".as_slice()) {
            return Err(PublishError::new(format!("The {} took a test file but didn't give it back the same.", self.store.noun())));
        }
        self.store
            .delete(&probe)
            .map_err(|e| PublishError::new(format!("The {} can be written to but a test file couldn't be removed: {e}", self.store.noun())))?;
        Ok(format!("The {} can be used. {holds}", self.store.noun()))
    }

    fn draft(&mut self, build: &DraftBuild) -> Result<Draft, PublishError> {
        build.check_assets()?;
        FilesHost::<S>::check_files(&build.live, build.assets.len())?;
        FilesHost::<S>::check_files(&build.review, build.assets.len())?;
        let mut index = self.read_index()?;
        let n = index.next.max(index.entries.iter().map(|e| e.id + 1).max().unwrap_or(1)).max(1);
        if index.entries.len() >= MAX_ENTRIES {
            return Err(PublishError::new(format!(
                "The {} holds too many drafts. Remove old ones from drafts/ and staged/ and versions.json.",
                self.store.noun()
            )));
        }
        let token = if self.layout.draft_tokens { Some(random_hex(6)?) } else { None };
        let entry = Entry { id: n, when: now_rfc3339(), was_live: None, token };
        let meta = self.layout.meta();
        let draft_dir = format!("{meta}drafts/{}", entry.folder());
        let staged_dir = format!("{meta}staged/{}", entry.folder());
        if self.store.exists(&draft_dir)? || self.store.exists(&staged_dir)? {
            return Err(PublishError::new(format!("The {} already has a draft {n} that isn't in its list. Move it away first.", self.store.noun())));
        }
        self.mark()?;
        self.store.note(&format!("WebCraft: draft {n}"));
        self.put_tree(&staged_dir, &build.live, &build.assets)?;
        self.store.note(&format!("WebCraft: draft {n}"));
        self.put_tree(&draft_dir, &build.review_numbered(&n.to_string()), &build.assets)?;
        index.next = n + 1;
        index.entries.push(entry);
        self.store.note(&format!("WebCraft: draft {n}"));
        self.write_index(&index)?;
        Ok(Draft { id: n.to_string(), label: n.to_string(), url: self.store.address(&format!("{draft_dir}/index.html")) })
    }

    fn versions(&mut self) -> Result<Vec<Version>, PublishError> {
        let index = self.read_index()?;
        let mut out: Vec<Version> = index
            .entries
            .iter()
            .map(|e| Version {
                id: e.id.to_string(),
                label: e.id.to_string(),
                when: e.was_live.clone().unwrap_or_else(|| e.when.clone()),
                live: index.live == Some(e.id),
                was_live: e.was_live.is_some(),
            })
            .collect();
        out.sort_by_key(|v| std::cmp::Reverse(v.id.parse::<u64>().unwrap_or(0)));
        Ok(out)
    }

    fn notes(&mut self, since: Option<&str>) -> Result<Vec<NoteFile>, PublishError> {
        let dir = format!("{}notes", self.layout.meta());
        let listed = self.store.list(&dir)?;
        let prefix = format!("{dir}/");
        let after = since.and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok()).map(|t| t.timestamp());
        let mut found: Vec<(i64, String, String)> = Vec::new();
        for Listed { path, size, modified, link } in listed {
            let Some(name) = path.strip_prefix(&prefix) else { continue };
            if link || name.contains('/') || !name.ends_with(".json") || size.is_some_and(|s| s > MAX_NOTE_BYTES) {
                continue;
            }
            // A host that doesn't say when a file changed gives every snapshot, every time: reading one twice is harmless.
            if let (Some(a), Some(m)) = (after, modified)
                && m <= a
            {
                continue;
            }
            found.push((modified.unwrap_or(0), name.to_owned(), path));
        }
        found.sort();
        found.truncate(MAX_NOTE_FILES);
        let mut out = Vec::new();
        for (_, name, path) in found {
            if let Some(bytes) = self.store.get(&path)?
                && let Ok(json) = String::from_utf8(bytes)
            {
                out.push(NoteFile { id: name.trim_end_matches(".json").to_owned(), json });
            }
        }
        Ok(out)
    }

    fn upload(&mut self, _key: &str) -> Result<Vec<u8>, PublishError> {
        Err(PublishError::new("A host that holds files keeps none apart from the notes: a reader's pictures travel inside the notes file."))
    }
}

impl<S: Store> Approve for FilesHost<S> {
    fn promote(&mut self, draft_id: &str) -> Result<crate::Outcome, PublishError> {
        let noun = self.store.noun();
        let n = FilesHost::<S>::number(draft_id, noun)?;
        let mut index = self.read_index()?;
        self.mark()?;
        let Some(folder) = FilesHost::<S>::entry_folder(&index, n) else {
            return Err(PublishError::new(format!("The {noun} has no draft {n}.")));
        };
        let staged = format!("{}staged/{folder}", self.layout.meta());
        let files = self.read_tree(&staged).map_err(|e| PublishError::new(format!("Draft {n} can't be made live: {e}")))?;
        if files.is_empty() {
            return Err(PublishError::new(format!("Draft {n} has no files to make live.")));
        }
        // Keep it as a version first, so a failure part-way never loses what was live or what is going live.
        let kept = format!("{}versions/{n}", self.layout.meta());
        if !self.store.exists(&kept)? {
            let batch: Vec<(String, Vec<u8>)> = files.iter().map(|(p, b)| (format!("{kept}/{p}"), b.clone())).collect();
            self.store.note(&format!("WebCraft: keep draft {n} as a version"));
            self.store.put_many(&batch)?;
        }
        self.replace_live(&files, &mut index, &format!("make draft {n} live"))?;
        index.live = Some(n);
        if let Some(entry) = index.entries.iter_mut().find(|e| e.id == n)
            && entry.was_live.is_none()
        {
            entry.was_live = Some(now_rfc3339());
        }
        self.store.note(&format!("WebCraft: draft {n} is live"));
        self.write_index(&index).map(|()| crate::Outcome::Live)
    }

    fn restore(&mut self, version_id: &str) -> Result<crate::Outcome, PublishError> {
        let n = FilesHost::<S>::number(version_id, self.store.noun())?;
        let mut index = self.read_index()?;
        self.mark()?;
        if !index.entries.iter().any(|e| e.id == n && e.was_live.is_some()) {
            return Err(PublishError::new(format!("Version {n} was never live, so there is nothing to put back. Make the draft live instead.")));
        }
        let kept = format!("{}versions/{n}", self.layout.meta());
        let files = self.read_tree(&kept).map_err(|e| PublishError::new(format!("Version {n} can't be put back: {e}")))?;
        if files.is_empty() {
            return Err(PublishError::new(format!("Version {n} has no files; it can't be put back.")));
        }
        self.replace_live(&files, &mut index, &format!("put version {n} back"))?;
        index.live = Some(n);
        self.store.note(&format!("WebCraft: put version {n} back"));
        self.write_index(&index).map(|()| crate::Outcome::Live)
    }
}
