//! The folder provider: a folder chosen once, which any host that syncs a folder (a shared drive, a web server's
//! directory, a static host that deploys from a repository) can serve.
//!
//! Since WC-16f1 a folder is [`FilesHost`] on [`LocalDir`], the [`Store`] that is a directory on this computer; the layout of
//! `drafts/`, `staged/`, `live/`, `versions/`, `versions.json` and `notes/` is [`crate::files`]'s, shared with every other
//! host that holds files.
//!
//! Every file is written to a temporary name and renamed into place (`craft-atomic`), so a reader of the folder never
//! sees half a file. Nothing outside the folder is touched, and a link (a symbolic link or a Windows junction) anywhere
//! under it is refused rather than followed.

use std::fs;
use std::path::{Path, PathBuf};

use crate::PublishError;
use crate::files::{FilesHost, Layout};
use crate::store::{Listed, MAX_FILE_BYTES, MAX_GET_BYTES, MAX_LISTED, Store, path_ok, prefix_ok, too_large};

pub use crate::files::{MARKER, MAX_NOTE_BYTES, MAX_NOTE_FILES};

/// A folder as a host.
pub type Folder = FilesHost<LocalDir>;

impl FilesHost<LocalDir> {
    /// Makes `root` the folder of the host `id`, as Connect a host does once the person has chosen it: writes the
    /// marker. A folder that already has a `live/` WebCraft didn't make (no marker) is refused, so connecting never
    /// adopts files that are someone else's.
    pub fn claim_folder(root: &Path, id: &str, live_at_top: bool) -> Result<Folder, PublishError> {
        let dir = LocalDir::new(root)?;
        FilesHost::claim_store(dir, Layout { live_at_top, draft_tokens: live_at_top }, id)
    }

    /// [`Folder::claim_folder`] with the live site under `live/`.
    pub fn claim(root: &Path, id: &str) -> Result<Folder, PublishError> {
        Folder::claim_folder(root, id, false)
    }

    /// The folder host `id` at `root`: an existing folder (not a link) whose marker holds `id`. Anything else is refused
    /// before a file is touched.
    pub fn open_folder(root: &Path, id: &str, live_at_top: bool) -> Result<Folder, PublishError> {
        let dir = LocalDir::new(root)?;
        FilesHost::open_store(dir, Layout { live_at_top, draft_tokens: live_at_top }, id)
    }

    /// [`Folder::open_folder`] with the live site under `live/`.
    pub fn open(root: &Path, id: &str) -> Result<Folder, PublishError> {
        Folder::open_folder(root, id, false)
    }
}

/// A directory on this computer, as a [`Store`].
#[derive(Debug)]
pub struct LocalDir {
    root: PathBuf,
}

impl LocalDir {
    /// `root` when it is an existing folder (not a link).
    pub fn new(root: &Path) -> Result<LocalDir, PublishError> {
        let meta = fs::symlink_metadata(root).map_err(|e| PublishError::clean("The folder can't be used: ", &e.to_string(), &[]))?;
        if meta.file_type().is_symlink() {
            return Err(PublishError::new("The folder is a link. WebCraft doesn't follow links; choose the real folder."));
        }
        if !meta.is_dir() {
            return Err(PublishError::new("The path isn't a folder."));
        }
        Ok(LocalDir { root: root.to_owned() })
    }

    fn path(&self, rel: &str) -> PathBuf {
        let mut path = self.root.clone();
        for part in rel.split('/').filter(|p| !p.is_empty()) {
            path.push(part);
        }
        path
    }

    /// A path inside the root, for a sentence.
    fn show(&self, path: &Path) -> String {
        path.strip_prefix(&self.root).map_or_else(|_| "A path".to_owned(), |p| p.display().to_string())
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

    fn walk(&self, dir: &Path, out: &mut Vec<Listed>, depth: usize) -> Result<(), PublishError> {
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
                self.walk(&path, out, depth + 1)?;
                continue;
            }
            let rel = path.strip_prefix(&self.root).map_err(|_| PublishError::new("A path would have left the folder."))?;
            let rel = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/");
            let modified = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
            out.push(Listed { path: rel, size: Some(meta.len()), modified: Some(modified), link: !meta.is_file() });
            if out.len() > MAX_LISTED {
                return Err(PublishError::new("The folder holds too many files for WebCraft to list."));
            }
        }
        Ok(())
    }

    /// Removes folders left empty under `dir`, and `dir` itself unless it is the root (best effort).
    fn prune(&self, dir: &Path) {
        let mut here = dir.to_owned();
        while here != self.root && here.starts_with(&self.root) {
            if fs::remove_dir(&here).is_err() {
                break;
            }
            if !here.pop() {
                break;
            }
        }
    }
}

impl Store for LocalDir {
    fn describe(&self) -> String {
        format!("the folder {}", self.root.display())
    }

    fn address(&self, path: &str) -> String {
        self.path(path).display().to_string()
    }

    fn list(&mut self, prefix: &str) -> Result<Vec<Listed>, PublishError> {
        prefix_ok(prefix)?;
        let dir = self.path(prefix);
        if !prefix.is_empty() {
            // Every folder on the way is checked, so a link in the middle isn't followed.
            let mut here = self.root.clone();
            for part in prefix.split('/').filter(|p| !p.is_empty()) {
                here.push(part);
                match fs::symlink_metadata(&here) {
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
                    Err(e) => return Err(PublishError::clean(&format!("{} can't be read: ", self.show(&here)), &e.to_string(), &[])),
                    Ok(meta) if meta.is_dir() => {}
                    Ok(_) => {
                        return Err(PublishError::new(format!(
                            "{} is a link or a file where a folder belongs; WebCraft won't follow it.",
                            self.show(&here)
                        )));
                    }
                }
            }
        }
        let mut out = Vec::new();
        self.walk(&dir, &mut out, 0)?;
        out.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(out)
    }

    fn get(&mut self, path: &str) -> Result<Option<Vec<u8>>, PublishError> {
        path_ok(path)?;
        let full = self.path(path);
        match fs::symlink_metadata(&full) {
            Err(_) => Ok(None),
            Ok(meta) if !meta.is_file() => Err(PublishError::new(format!("{path} is a link or not a file; WebCraft won't follow it."))),
            Ok(meta) if meta.len() > MAX_GET_BYTES => Err(PublishError::new(format!("{path} is too large to be WebCraft's."))),
            Ok(_) => fs::read(&full).map(Some).map_err(|e| PublishError::clean(&format!("{path} can't be read: "), &e.to_string(), &[])),
        }
    }

    fn put(&mut self, path: &str, bytes: &[u8]) -> Result<(), PublishError> {
        path_ok(path)?;
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_FILE_BYTES {
            return Err(too_large(path, bytes.len()));
        }
        let full = self.path(path);
        let parent = full.parent().ok_or_else(|| PublishError::new("A path had no folder."))?;
        self.make_dirs(parent)?;
        if let Ok(meta) = fs::symlink_metadata(&full)
            && !meta.is_file()
        {
            return Err(PublishError::new(format!("{} is a link or a folder where a file belongs; WebCraft won't write over it.", self.show(&full))));
        }
        craft_atomic::atomic_write(&full, bytes)
            .map_err(|e| PublishError::clean(&format!("{} couldn't be written: ", self.show(&full)), &e.to_string(), &[]))
    }

    fn delete(&mut self, path: &str) -> Result<(), PublishError> {
        path_ok(path)?;
        let full = self.path(path);
        match fs::symlink_metadata(&full) {
            Err(_) => return Ok(()),
            Ok(meta) if meta.is_dir() => return Ok(()),
            Ok(_) => {}
        }
        fs::remove_file(&full).map_err(|e| PublishError::clean(&format!("{} couldn't be removed: ", self.show(&full)), &e.to_string(), &[]))?;
        if let Some(parent) = full.parent() {
            self.prune(parent);
        }
        Ok(())
    }

    fn exists(&mut self, path: &str) -> Result<bool, PublishError> {
        path_ok(path)?;
        Ok(fs::symlink_metadata(self.path(path)).is_ok())
    }
}
