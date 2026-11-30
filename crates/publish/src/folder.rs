//! The folder provider: a folder chosen once, which any host that syncs a folder (a shared drive, a web server's
//! directory, a static host that deploys from a repository) can serve.
//!
//! ```text
//! drafts/<n>/      the review build of draft n: what the person is shown
//! staged/<n>/      the plain build draft n goes live as (a draft's review layer is never published)
//! live/            the live site
//! versions/<n>/    every version that has been live, kept
//! versions.json    id, time and which is live
//! notes/           snapshot files dropped in by the designer, or by whatever the folder's host does
//! ```
//!
//! Every file is written to a temporary name and renamed into place (`craft-atomic`), so a reader of the folder never
//! sees half a file. Nothing outside the folder is touched, and a link (a symbolic link or a Windows junction) anywhere
//! under it is refused rather than followed.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{Addresses, Approve, Can, Draft, DraftBuild, Host, NoteFile, OutFile, PublishError, Version, now_rfc3339, relative_path_ok};

/// The most snapshot files `notes` reads in one go.
pub const MAX_NOTE_FILES: usize = 100;
/// The largest snapshot file `notes` reads.
pub const MAX_NOTE_BYTES: u64 = 40_000_000;
/// The most drafts and versions the index holds.
const MAX_ENTRIES: usize = 10_000;
/// The largest `versions.json` read.
const MAX_INDEX_BYTES: u64 = 4_000_000;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    id: u64,
    /// When the draft was made.
    when: String,
    /// When it went live first, if it has.
    was_live: Option<String>,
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
}

const FORMAT: &str = "webcraft-versions";

/// A folder as a host.
#[derive(Debug)]
pub struct Folder {
    root: PathBuf,
}

/// The file that marks a folder as connected to one site's host: it holds the host's id. A site file names its folder
/// by path, and a site file can come from anyone, so nothing is written to, or removed from, a folder that doesn't
/// carry the marker of the host that asks: the person chose that folder in Connect a host on this computer.
pub const MARKER: &str = ".webcraft-host";

/// The most bytes of a marker read.
const MAX_MARKER: u64 = 256;

impl Folder {
    /// `root` when it is an existing folder (not a link).
    fn real_folder(root: &Path) -> Result<(), PublishError> {
        let meta = fs::symlink_metadata(root).map_err(|e| PublishError::clean("The folder can't be used: ", &e.to_string(), &[]))?;
        if meta.file_type().is_symlink() {
            return Err(PublishError::new("The folder is a link. WebCraft doesn't follow links; choose the real folder."));
        }
        if !meta.is_dir() {
            return Err(PublishError::new("The path isn't a folder."));
        }
        Ok(())
    }

    /// The host id the folder's marker holds, if it has one.
    fn marker_id(root: &Path) -> Result<Option<String>, PublishError> {
        let path = root.join(MARKER);
        match fs::symlink_metadata(&path) {
            Err(_) => Ok(None),
            Ok(meta) if !meta.is_file() || meta.len() > MAX_MARKER => {
                Err(PublishError::new("The folder's .webcraft-host isn't a small file, so WebCraft won't use the folder."))
            }
            Ok(_) => {
                let text =
                    fs::read_to_string(&path).map_err(|e| PublishError::clean("The folder's .webcraft-host can't be read: ", &e.to_string(), &[]))?;
                Ok(Some(text.trim().to_owned()))
            }
        }
    }

    /// Makes `root` the folder of the host `id`, as Connect a host does once the person has chosen it: writes the
    /// marker. A folder that already has a `live/` WebCraft didn't make (no marker) is refused, so connecting never
    /// adopts files that are someone else's.
    pub fn claim(root: &Path, id: &str) -> Result<Folder, PublishError> {
        Folder::real_folder(root)?;
        if Folder::marker_id(root)?.is_none() && fs::symlink_metadata(root.join("live")).is_ok() {
            return Err(PublishError::new(
                "The folder already has a \"live\" folder that WebCraft didn't make. Choose an empty folder, or one WebCraft published to before.",
            ));
        }
        let folder = Folder { root: root.to_owned() };
        folder.write_file(&root.join(MARKER), format!("{id}\n").as_bytes())?;
        Ok(folder)
    }

    /// The folder host `id` at `root`: an existing folder (not a link) whose marker holds `id`. Anything else is refused
    /// before a file is touched.
    pub fn open(root: &Path, id: &str) -> Result<Folder, PublishError> {
        Folder::real_folder(root)?;
        match Folder::marker_id(root)? {
            Some(found) if found == id => Ok(Folder { root: root.to_owned() }),
            _ => Err(PublishError::new(
                "This folder isn't connected to this site on this computer, so WebCraft won't write to it. Connect the host again and choose the folder.",
            )),
        }
    }

    fn index_path(&self) -> PathBuf {
        self.root.join("versions.json")
    }

    fn read_index(&self) -> Result<Index, PublishError> {
        let path = self.index_path();
        match fs::symlink_metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Index { format: FORMAT.to_owned(), version: 1, next: 1, ..Index::default() });
            }
            Err(e) => return Err(PublishError::clean("versions.json can't be read: ", &e.to_string(), &[])),
            Ok(meta) if !meta.is_file() => return Err(PublishError::new("versions.json is a link or not a file; WebCraft won't follow it.")),
            Ok(meta) if meta.len() > MAX_INDEX_BYTES => return Err(PublishError::new("versions.json is too large to be WebCraft's.")),
            Ok(_) => {}
        }
        let text = fs::read_to_string(&path).map_err(|e| PublishError::clean("versions.json can't be read: ", &e.to_string(), &[]))?;
        let index: Index = serde_json::from_str(&text)
            .map_err(|_| PublishError::new("versions.json isn't one WebCraft wrote. Move it away to start the list again."))?;
        if index.format != FORMAT || index.version != 1 || index.entries.len() > MAX_ENTRIES {
            return Err(PublishError::new("versions.json isn't one this WebCraft can read."));
        }
        Ok(index)
    }

    fn write_index(&self, index: &Index) -> Result<(), PublishError> {
        let text = serde_json::to_string_pretty(index).map_err(|_| PublishError::new("The list of versions couldn't be written."))?;
        self.write_file(&self.index_path(), text.as_bytes())
    }

    /// Writes one file through a temporary file and a rename, after checking every folder above it up to the root is a
    /// real folder inside it.
    fn write_file(&self, path: &Path, bytes: &[u8]) -> Result<(), PublishError> {
        let parent = path.parent().ok_or_else(|| PublishError::new("A path had no folder."))?;
        self.make_dirs(parent)?;
        if let Ok(meta) = fs::symlink_metadata(path)
            && !meta.is_file()
        {
            return Err(PublishError::new(format!("{} is a link or a folder where a file belongs; WebCraft won't write over it.", self.show(path))));
        }
        craft_atomic::atomic_write(path, bytes)
            .map_err(|e| PublishError::clean(&format!("{} couldn't be written: ", self.show(path)), &e.to_string(), &[]))
    }

    /// Makes `dir` and its parents inside the root, refusing a link on the way.
    fn make_dirs(&self, dir: &Path) -> Result<(), PublishError> {
        let rest = dir.strip_prefix(&self.root).map_err(|_| PublishError::new("A path would have left the folder."))?;
        let mut here = self.root.clone();
        for part in rest.components() {
            here.push(part);
            match fs::symlink_metadata(&here) {
                Ok(meta) if meta.is_dir() => {}
                Ok(_) => {
                    return Err(PublishError::new(format!(
                        "{} is a link or a file where a folder belongs; WebCraft won't follow it.",
                        self.show(&here)
                    )));
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    fs::create_dir(&here)
                        .map_err(|e| PublishError::clean(&format!("{} couldn't be made: ", self.show(&here)), &e.to_string(), &[]))?;
                }
                Err(e) => return Err(PublishError::clean(&format!("{} can't be read: ", self.show(&here)), &e.to_string(), &[])),
            }
        }
        Ok(())
    }

    /// A path inside the root, for a sentence.
    fn show(&self, path: &Path) -> String {
        path.strip_prefix(&self.root).map_or_else(|_| "A path".to_owned(), |p| p.display().to_string())
    }

    fn write_tree(&self, dir: &Path, files: &[OutFile]) -> Result<(), PublishError> {
        for file in files {
            if !relative_path_ok(&file.path) {
                return Err(PublishError::new(format!("A file was named {:?}, which can't be written inside a folder.", file.path)));
            }
        }
        for file in files {
            self.write_file(&dir.join(&file.path), file.contents.as_bytes())?;
        }
        Ok(())
    }

    /// Every regular file under `dir` as (relative path with `/`, bytes). A link, anywhere, is an error.
    fn read_tree(&self, dir: &Path) -> Result<Vec<(String, Vec<u8>)>, PublishError> {
        let mut out = Vec::new();
        self.walk(dir, dir, &mut out, 0)?;
        Ok(out)
    }

    fn walk(&self, base: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>, depth: usize) -> Result<(), PublishError> {
        if depth > 32 {
            return Err(PublishError::new("A folder is nested too deeply."));
        }
        let entries = fs::read_dir(dir).map_err(|e| PublishError::clean(&format!("{} can't be read: ", self.show(dir)), &e.to_string(), &[]))?;
        let mut names: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
        names.sort();
        for path in names {
            let meta = fs::symlink_metadata(&path)
                .map_err(|e| PublishError::clean(&format!("{} can't be read: ", self.show(&path)), &e.to_string(), &[]))?;
            if meta.is_dir() {
                self.walk(base, &path, out, depth + 1)?;
            } else if meta.is_file() {
                let rel = path.strip_prefix(base).map_err(|_| PublishError::new("A path would have left the folder."))?;
                let rel = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/");
                let bytes =
                    fs::read(&path).map_err(|e| PublishError::clean(&format!("{} can't be read: ", self.show(&path)), &e.to_string(), &[]))?;
                out.push((rel, bytes));
            } else {
                return Err(PublishError::new(format!("{} is a link; WebCraft doesn't follow links.", self.show(&path))));
            }
        }
        Ok(())
    }

    /// Makes `live/` hold exactly `files`: each written through a rename, then what isn't in the new version removed.
    fn replace_live(&self, files: &[(String, Vec<u8>)]) -> Result<(), PublishError> {
        let live = self.root.join("live");
        self.make_dirs(&live)?;
        for (path, bytes) in files {
            if !relative_path_ok(path) {
                return Err(PublishError::new(format!("A file was named {path:?}, which can't be written inside a folder.")));
            }
            self.write_file(&live.join(path), bytes)?;
        }
        let keep: std::collections::BTreeSet<&str> = files.iter().map(|(p, _)| p.as_str()).collect();
        for (path, _) in self.read_tree(&live)? {
            if !keep.contains(path.as_str()) {
                let target = live.join(&path);
                fs::remove_file(&target)
                    .map_err(|e| PublishError::clean(&format!("{} couldn't be removed: ", self.show(&target)), &e.to_string(), &[]))?;
            }
        }
        self.remove_empty_dirs(&live);
        Ok(())
    }

    /// Removes folders left empty (best effort: a folder that stays does no harm).
    fn remove_empty_dirs(&self, dir: &Path) {
        let Ok(entries) = fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            if fs::symlink_metadata(&path).is_ok_and(|m| m.is_dir()) {
                self.remove_empty_dirs(&path);
                let _ = fs::remove_dir(&path);
            }
        }
    }

    fn number(id: &str) -> Result<u64, PublishError> {
        id.parse::<u64>().map_err(|_| PublishError::new(format!("{id:?} isn't a draft or version of this folder.")))
    }
}

impl Host for Folder {
    fn capabilities(&self) -> Can {
        Can { draft: true, promote: true, versions: true, restore: true, notes: true }
    }

    fn describe(&self) -> String {
        format!("the folder {}", self.root.display())
    }

    fn addresses(&self) -> Addresses {
        Addresses::default()
    }

    fn test(&mut self) -> Result<String, PublishError> {
        let index = self.read_index()?;
        let probe = self.root.join(".webcraft-test");
        self.write_file(&probe, b"ok")?;
        fs::remove_file(&probe)
            .map_err(|e| PublishError::clean("The folder can be written to but a test file couldn't be removed: ", &e.to_string(), &[]))?;
        Ok(format!("The folder can be used. It holds {} draft or version{}.", index.entries.len(), if index.entries.len() == 1 { "" } else { "s" }))
    }

    fn draft(&mut self, build: &DraftBuild) -> Result<Draft, PublishError> {
        let mut index = self.read_index()?;
        let n = index.next.max(index.entries.iter().map(|e| e.id + 1).max().unwrap_or(1)).max(1);
        if index.entries.len() >= MAX_ENTRIES {
            return Err(PublishError::new("The folder holds too many drafts. Remove old ones from drafts/ and staged/ and versions.json."));
        }
        let draft_dir = self.root.join("drafts").join(n.to_string());
        let staged_dir = self.root.join("staged").join(n.to_string());
        if fs::symlink_metadata(&draft_dir).is_ok() || fs::symlink_metadata(&staged_dir).is_ok() {
            return Err(PublishError::new(format!("The folder already has a draft {n} that isn't in its list. Move it away first.")));
        }
        self.write_tree(&staged_dir, &build.live)?;
        self.write_tree(&draft_dir, &build.review)?;
        index.next = n + 1;
        index.entries.push(Entry { id: n, when: now_rfc3339(), was_live: None });
        self.write_index(&index)?;
        Ok(Draft { id: n.to_string(), label: n.to_string(), url: draft_dir.join("index.html").display().to_string() })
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
        let dir = self.root.join("notes");
        match fs::symlink_metadata(&dir) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(PublishError::clean("The notes folder can't be read: ", &e.to_string(), &[])),
            Ok(meta) if !meta.is_dir() => {
                return Err(PublishError::new("notes is a link or a file where a folder belongs; WebCraft won't follow it."));
            }
            Ok(_) => {}
        }
        let after = since.and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok()).map(|t| t.timestamp());
        let mut found: Vec<(i64, String, PathBuf)> = Vec::new();
        for entry in fs::read_dir(&dir).map_err(|e| PublishError::clean("The notes folder can't be read: ", &e.to_string(), &[]))?.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|n| n.to_str()).map(str::to_owned) else { continue };
            if !name.ends_with(".json") {
                continue;
            }
            let Ok(meta) = fs::symlink_metadata(&path) else { continue };
            if !meta.is_file() || meta.len() > MAX_NOTE_BYTES {
                continue;
            }
            let modified = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
            if after.is_some_and(|a| modified <= a) {
                continue;
            }
            found.push((modified, name, path));
        }
        found.sort();
        found.truncate(MAX_NOTE_FILES);
        let mut out = Vec::new();
        for (_, name, path) in found {
            if let Ok(json) = fs::read_to_string(&path) {
                out.push(NoteFile { id: name.trim_end_matches(".json").to_owned(), json });
            }
        }
        Ok(out)
    }

    fn upload(&mut self, _key: &str) -> Result<Vec<u8>, PublishError> {
        Err(PublishError::new("A folder keeps no files apart from the notes: a reader's pictures travel inside the notes file."))
    }
}

impl Approve for Folder {
    fn promote(&mut self, draft_id: &str) -> Result<(), PublishError> {
        let n = Folder::number(draft_id)?;
        let mut index = self.read_index()?;
        if !index.entries.iter().any(|e| e.id == n) {
            return Err(PublishError::new(format!("The folder has no draft {n}.")));
        }
        let staged = self.root.join("staged").join(n.to_string());
        let files = self.read_tree(&staged).map_err(|e| PublishError::new(format!("Draft {n} can't be made live: {e}")))?;
        if files.is_empty() {
            return Err(PublishError::new(format!("Draft {n} has no files to make live.")));
        }
        // Keep it as a version first, so a failure part-way never loses what was live or what is going live.
        let kept = self.root.join("versions").join(n.to_string());
        if fs::symlink_metadata(&kept).is_err() {
            for (path, bytes) in &files {
                self.write_file(&kept.join(path), bytes)?;
            }
        }
        self.replace_live(&files)?;
        index.live = Some(n);
        if let Some(entry) = index.entries.iter_mut().find(|e| e.id == n)
            && entry.was_live.is_none()
        {
            entry.was_live = Some(now_rfc3339());
        }
        self.write_index(&index)
    }

    fn restore(&mut self, version_id: &str) -> Result<(), PublishError> {
        let n = Folder::number(version_id)?;
        let mut index = self.read_index()?;
        if !index.entries.iter().any(|e| e.id == n && e.was_live.is_some()) {
            return Err(PublishError::new(format!("Version {n} was never live, so there is nothing to put back. Make the draft live instead.")));
        }
        let kept = self.root.join("versions").join(n.to_string());
        let files = self.read_tree(&kept).map_err(|e| PublishError::new(format!("Version {n} can't be put back: {e}")))?;
        if files.is_empty() {
            return Err(PublishError::new(format!("Version {n} has no files; it can't be put back.")));
        }
        self.replace_live(&files)?;
        index.live = Some(n);
        self.write_index(&index)
    }
}
