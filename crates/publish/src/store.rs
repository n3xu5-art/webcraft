//! Where files can be kept: the one interface under every host that just holds files (WC-16f1).
//!
//! A [`Store`] is a place that holds files at `/`-separated relative paths: a folder on this computer, a folder on a server
//! reached with `sftp`, a WebDAV folder, an S3-style bucket. It knows nothing about drafts or versions; [`crate::files::FilesHost`]
//! does, once, for all of them.
//!
//! Every path a store is given is checked the way WebCraft checks every path ([`path_ok`]): relative, no `..`, no empty part,
//! no backslash and no control character. A store refuses what fails, whoever asked.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use crate::{PublishError, relative_path_ok};

/// The largest file WebCraft puts on a host.
pub const MAX_FILE_BYTES: u64 = 25_000_000;
/// The largest file WebCraft reads back from a host (a snapshot of notes may be larger than a site file).
pub const MAX_GET_BYTES: u64 = 40_000_000;
/// The most files a site may have on a host, drafts and live site each.
pub const MAX_SITE_FILES: usize = 2_000;
/// The most bytes of one site WebCraft keeps in memory while it moves a draft to live.
pub const MAX_SITE_BYTES: u64 = 250_000_000;
/// The most files a listing may hold before it is refused as not WebCraft's.
pub const MAX_LISTED: usize = 20_000;

/// One file a store lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    /// Relative to the store's base, with `/`.
    pub path: String,
    /// Its size, when the store says.
    pub size: Option<u64>,
    /// When it was last changed, as seconds since 1970, when the store says.
    pub modified: Option<i64>,
    /// It is a link, not a file. WebCraft never follows one.
    pub link: bool,
}

impl Listed {
    /// A plain file with nothing more known.
    pub fn file(path: impl Into<String>) -> Listed {
        Listed { path: path.into(), size: None, modified: None, link: false }
    }
}

/// A place that holds files. See the module's documentation.
///
/// The batch methods have a default that does one at a time; a store that pays for each call (`sftp` starts a program and
/// signs in) does a whole batch in one go.
pub trait Store {
    /// What it is, for a person to read: "the folder /srv/site", "the SFTP folder me@host:www". No secret.
    fn describe(&self) -> String;
    /// A short noun for sentences: "folder", "SFTP folder", "WebDAV folder", "bucket".
    fn noun(&self) -> &'static str {
        "folder"
    }
    /// Where `path` is on the host, to show a person ("the draft is at …"). Not necessarily a web address.
    fn address(&self, path: &str) -> String;
    /// Every file under `prefix` (`""` for the whole base), at any depth, sorted by path. A prefix that isn't there lists
    /// nothing. A prefix that is a link, or a file, is an error. More than [`MAX_LISTED`] files is an error.
    fn list(&mut self, prefix: &str) -> Result<Vec<Listed>, PublishError>;
    /// The file's bytes (at most [`MAX_GET_BYTES`]), or `None` when there is none.
    fn get(&mut self, path: &str) -> Result<Option<Vec<u8>>, PublishError>;
    /// Writes the file, making the folders above it. Atomic where the store allows: a reader sees the old file or the new
    /// one, never half of one.
    fn put(&mut self, path: &str, bytes: &[u8]) -> Result<(), PublishError>;
    /// Removes the file. A file that isn't there is not an error.
    fn delete(&mut self, path: &str) -> Result<(), PublishError>;
    /// Whether a file, or a folder with anything in it, is there.
    fn exists(&mut self, path: &str) -> Result<bool, PublishError>;

    /// Says what the next write is for, in a sentence a person reads ("WebCraft: draft 3"), for a store that keeps a history of its
    /// own (a git branch: it becomes the commit's message). Others ignore it. Whatever is said is used once, by the next write.
    fn note(&mut self, _message: &str) {}
    /// Checks, without writing anything, that the store can be read and written to, and says what it found. A store with nothing to
    /// check beyond a write leaves the default, and [`crate::files::FilesHost::test`] writes a small file and removes it. A store that
    /// would make a commit for each of those (a git branch) returns `Some` here, and the test makes no write at all.
    fn check(&mut self) -> Result<Option<String>, PublishError> {
        Ok(None)
    }

    /// [`Store::put`] for each.
    fn put_many(&mut self, files: &[(String, Vec<u8>)]) -> Result<(), PublishError> {
        for (path, bytes) in files {
            self.put(path, bytes)?;
        }
        Ok(())
    }
    /// [`Store::delete`] for each.
    fn delete_many(&mut self, paths: &[String]) -> Result<(), PublishError> {
        for path in paths {
            self.delete(path)?;
        }
        Ok(())
    }
    /// [`Store::get`] for each, in order.
    fn get_many(&mut self, paths: &[String]) -> Result<Vec<Option<Vec<u8>>>, PublishError> {
        paths.iter().map(|path| self.get(path)).collect()
    }
}

/// A store behind a pointer is a store, so the one host a window opened can be held without naming its kind.
impl<S: Store + ?Sized> Store for Box<S> {
    fn describe(&self) -> String {
        (**self).describe()
    }
    fn noun(&self) -> &'static str {
        (**self).noun()
    }
    fn address(&self, path: &str) -> String {
        (**self).address(path)
    }
    fn list(&mut self, prefix: &str) -> Result<Vec<Listed>, PublishError> {
        (**self).list(prefix)
    }
    fn get(&mut self, path: &str) -> Result<Option<Vec<u8>>, PublishError> {
        (**self).get(path)
    }
    fn put(&mut self, path: &str, bytes: &[u8]) -> Result<(), PublishError> {
        (**self).put(path, bytes)
    }
    fn delete(&mut self, path: &str) -> Result<(), PublishError> {
        (**self).delete(path)
    }
    fn exists(&mut self, path: &str) -> Result<bool, PublishError> {
        (**self).exists(path)
    }
    fn note(&mut self, message: &str) {
        (**self).note(message);
    }
    fn check(&mut self) -> Result<Option<String>, PublishError> {
        (**self).check()
    }
    fn put_many(&mut self, files: &[(String, Vec<u8>)]) -> Result<(), PublishError> {
        (**self).put_many(files)
    }
    fn delete_many(&mut self, paths: &[String]) -> Result<(), PublishError> {
        (**self).delete_many(paths)
    }
    fn get_many(&mut self, paths: &[String]) -> Result<Vec<Option<Vec<u8>>>, PublishError> {
        (**self).get_many(paths)
    }
}

/// `path` as a path WebCraft may give a store, or the sentence that says why not.
pub fn path_ok(path: &str) -> Result<(), PublishError> {
    if relative_path_ok(path) { Ok(()) } else { Err(PublishError::new(format!("A file was named {path:?}, which can't be written to a host."))) }
}

/// `prefix` as a prefix a store may list: empty, or a path.
pub fn prefix_ok(prefix: &str) -> Result<(), PublishError> {
    if prefix.is_empty() { Ok(()) } else { path_ok(prefix.trim_end_matches('/')) }
}

/// A file too large to put.
pub fn too_large(path: &str, len: usize) -> PublishError {
    PublishError::new(format!("{path} is {} MB; WebCraft puts files of at most {} MB on a host.", len / 1_000_000 + 1, MAX_FILE_BYTES / 1_000_000))
}

/// A file of `len` bytes is small enough for a host, or the sentence that says it isn't.
pub fn size_ok(path: &str, len: usize) -> Result<(), PublishError> {
    if u64::try_from(len).unwrap_or(u64::MAX) > MAX_FILE_BYTES { Err(too_large(path, len)) } else { Ok(()) }
}

/// [`path_ok`] and [`size_ok`]: a file a store may put.
pub fn file_ok(path: &str, len: usize) -> Result<(), PublishError> {
    path_ok(path)?;
    size_ok(path, len)
}

/// The parent folders of a file path, shortest first: `a/b/c.html` gives `a` and `a/b`.
pub fn parents(path: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(i) = path.get(at..).and_then(|rest| rest.find('/')) {
        at += i;
        if let Some(dir) = path.get(..at) {
            out.push(dir.to_owned());
        }
        at += 1;
    }
    out
}

type Objects = BTreeMap<String, (Vec<u8>, i64)>;

/// A store in memory, for tests and for trying a layout. Clones share the same files, so a test keeps one to look at what
/// the host wrote while the host owns the other.
#[derive(Clone, Debug, Default)]
pub struct MemoryStore {
    files: Arc<Mutex<Objects>>,
    clock: Arc<Mutex<i64>>,
}

impl MemoryStore {
    /// An empty store.
    pub fn new() -> MemoryStore {
        MemoryStore::default()
    }

    /// Puts a file as someone else would: no check, no atomicity, an explicit change time.
    pub fn plant(&self, path: &str, bytes: &[u8], modified: i64) {
        if let Ok(mut files) = self.files.lock() {
            files.insert(path.to_owned(), (bytes.to_vec(), modified));
        }
    }

    /// Every path held, sorted.
    pub fn paths(&self) -> Vec<String> {
        self.files.lock().map(|f| f.keys().cloned().collect()).unwrap_or_default()
    }

    /// One file's bytes.
    pub fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.files.lock().ok().and_then(|f| f.get(path).map(|(b, _)| b.clone()))
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, Objects>, PublishError> {
        self.files.lock().map_err(|_| PublishError::new("The in-memory store was left broken by another thread."))
    }
}

impl Store for MemoryStore {
    fn describe(&self) -> String {
        "a store in memory".to_owned()
    }

    fn address(&self, path: &str) -> String {
        format!("memory:{path}")
    }

    fn list(&mut self, prefix: &str) -> Result<Vec<Listed>, PublishError> {
        prefix_ok(prefix)?;
        let wanted = if prefix.is_empty() { String::new() } else { format!("{}/", prefix.trim_end_matches('/')) };
        let files = self.lock()?;
        let out: Vec<Listed> = files
            .iter()
            .filter(|(path, _)| path.starts_with(&wanted))
            .map(|(path, (bytes, modified))| Listed {
                path: path.clone(),
                size: u64::try_from(bytes.len()).ok(),
                modified: Some(*modified),
                link: false,
            })
            .collect();
        if out.len() > MAX_LISTED {
            return Err(PublishError::new("The host holds too many files for WebCraft to list."));
        }
        Ok(out)
    }

    fn get(&mut self, path: &str) -> Result<Option<Vec<u8>>, PublishError> {
        path_ok(path)?;
        Ok(self.lock()?.get(path).map(|(b, _)| b.clone()))
    }

    fn put(&mut self, path: &str, bytes: &[u8]) -> Result<(), PublishError> {
        file_ok(path, bytes.len())?;
        let mut clock = self.clock.lock().map_err(|_| PublishError::new("The in-memory store was left broken by another thread."))?;
        *clock += 1;
        let at = *clock;
        drop(clock);
        self.lock()?.insert(path.to_owned(), (bytes.to_vec(), at));
        Ok(())
    }

    fn delete(&mut self, path: &str) -> Result<(), PublishError> {
        path_ok(path)?;
        self.lock()?.remove(path);
        Ok(())
    }

    fn exists(&mut self, path: &str) -> Result<bool, PublishError> {
        path_ok(path)?;
        let folder = format!("{path}/");
        Ok(self.lock()?.keys().any(|p| p == path || p.starts_with(&folder)))
    }
}
