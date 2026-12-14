//! A branch of a git repository as a [`Store`] (WC-16f2), over a service's own API: no git library and no `git` program.
//!
//! [`GitStore`] holds what every git service shares; a [`Forge`] is what differs (GitHub's git data API, Forgejo's and Gitea's
//! change-files call). Under [`crate::files::FilesHost`] with the live site at the top, the branch holds the site, WebCraft's own files
//! are in `_webcraft/` and anything else in the repository (a README, a `CNAME`) is left alone.
//!
//! - **Every write is one commit.** [`Store::put_many`] and [`Store::delete_many`] make one commit each (and [`Store::put`] and
//!   [`Store::delete`] are those with one file), with the message [`Store::note`] gave. A file that is already as it should be is
//!   left out; a write that would change nothing makes no commit.
//! - **Every read is of the branch as it is now.** Nothing is kept between calls: each starts by reading the branch's head.
//! - **Never a force.** A write that would not fast-forward (someone pushed meanwhile) is refused with a sentence and changes nothing;
//!   the next call reads the branch again. WebCraft never moves a branch backwards and never deletes one.

use std::collections::{BTreeMap, BTreeSet};

use sha1::{Digest as _, Sha1};

use crate::PublishError;
use crate::store::{Listed, MAX_FILE_BYTES, MAX_GET_BYTES, MAX_LISTED, Store, path_ok, prefix_ok, too_large};

/// The most entries of a repository's tree WebCraft reads.
pub const MAX_TREE_ENTRIES: usize = 200_000;

/// Where a branch is now: its latest commit and that commit's tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Head {
    pub commit: String,
    pub tree: String,
}

/// One file of a branch's tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeEntry {
    /// From the top of the repository, with `/`.
    pub path: String,
    /// The file's git id.
    pub sha: String,
    pub size: Option<u64>,
    /// A symbolic link or a submodule: never read, never written over.
    pub link: bool,
}

/// One change to the branch, at a path from the top of the repository.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Put(String, Vec<u8>),
    Delete(String),
}

/// What a git service does. A [`GitStore`] calls it after checking every path and size.
pub trait Forge {
    /// What the branch is, for a person: "GitHub, doug/chair-co, branch main". No secret.
    fn describe(&self) -> String;
    /// Where `path` (from the top of the repository) is, to show a person.
    fn address(&self, path: &str) -> String;
    /// Reads the branch's head now.
    fn head(&mut self) -> Result<Head, PublishError>;
    /// Every file of the head's tree, at any depth.
    fn tree(&mut self, head: &Head) -> Result<Vec<TreeEntry>, PublishError>;
    /// One file's bytes (at most [`MAX_GET_BYTES`]).
    fn blob(&mut self, entry: &TreeEntry) -> Result<Vec<u8>, PublishError>;
    /// Makes one commit on top of `head` with `changes`, and moves the branch to it without force. If the branch is no longer at
    /// `head`, nothing changes and the answer is a sentence that says so. `tree` is the tree `head` has, and each change differs
    /// from it.
    fn push(&mut self, head: &Head, tree: &[TreeEntry], changes: &[Change], message: &str) -> Result<(), PublishError>;
    /// Reads the repository and the branch and says what was found, or why the token can't be used. Changes nothing.
    fn check(&mut self) -> Result<String, PublishError>;
}

/// The id git gives a file with these bytes: SHA-1 of `blob <length>\0` and the bytes.
pub fn blob_id(bytes: &[u8]) -> String {
    let mut hash = Sha1::new();
    hash.update(format!("blob {}\0", bytes.len()).as_bytes());
    hash.update(bytes);
    hash.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// The sentence for a branch that moved while WebCraft was about to write to it.
pub fn moved_sentence(branch: &str) -> PublishError {
    PublishError::new(format!(
        "Someone else added to the branch {branch} while WebCraft was working, so WebCraft stopped and changed nothing on it. WebCraft never overwrites other people's work. It reads the branch again the next time: try again."
    ))
}

/// A tree item from a Forgejo, Gitea or GitHub tree listing as a [`TreeEntry`]: `None` for a folder
/// (folders are implied by their files) or an item WebCraft can't name. A symbolic link is mode
/// 120000; a submodule is a `commit`; both are kept as links.
pub(crate) fn tree_entry(item: &serde_json::Value) -> Option<TreeEntry> {
    use crate::api::{object_id_ok, text_at};
    let (kind, mode) = (text_at(item, &["type"]), text_at(item, &["mode"]));
    let (sha, path) = (text_at(item, &["sha"]), text_at(item, &["path"]));
    if kind == "tree" || !object_id_ok(sha) || path.is_empty() {
        return None;
    }
    Some(TreeEntry {
        path: path.to_owned(),
        sha: sha.to_owned(),
        size: item.get("size").and_then(serde_json::Value::as_u64),
        link: kind != "blob" || mode == "120000",
    })
}

/// A blob answer (`GET /git/blobs/{sha}`, the same shape on Forgejo, Gitea and GitHub) as the file's
/// bytes. `whose` names the server in the refusal ("The server's", "GitHub's").
pub(crate) fn blob_bytes(found: &serde_json::Value, entry: &TreeEntry, whose: &str) -> Result<Vec<u8>, PublishError> {
    use crate::api::text_at;
    use base64::Engine as _;
    if text_at(found, &["encoding"]) != "base64" || found.get("size").and_then(serde_json::Value::as_u64).is_some_and(|s| s > MAX_GET_BYTES) {
        return Err(PublishError::new(format!("{} isn't a file WebCraft can read back.", entry.path)));
    }
    let packed: String = text_at(found, &["content"]).chars().filter(|c| !c.is_whitespace()).collect();
    base64::engine::general_purpose::STANDARD
        .decode(packed)
        .map_err(|_| PublishError::new(format!("{whose} copy of {} wasn't readable.", entry.path)))
}

/// The repository answer's refusals (archived, or a token that can't write), the same on Forgejo,
/// Gitea and GitHub. `token_hint` is the host's own advice on making a token that can write.
/// On success, whether the token's write permission was confirmed (`None` when the server didn't say).
pub(crate) fn repo_writable(repo: &serde_json::Value, owner: &str, name: &str, token_hint: &str) -> Result<Option<bool>, PublishError> {
    use serde_json::Value;
    let (push, archived) = (repo.pointer("/permissions/push").and_then(Value::as_bool), repo.get("archived").and_then(Value::as_bool));
    if archived == Some(true) {
        return Err(PublishError::new(format!("The repository {owner}/{name} is archived, so nothing can be written to it.")));
    }
    if push == Some(false) {
        return Err(PublishError::new(format!("The token can read {owner}/{name} but not write to it. {token_hint}")));
    }
    Ok(push)
}

/// The words for a checked repository: whether it is private, and what the token can do with it.
pub(crate) fn repo_words(repo: &serde_json::Value, push: Option<bool>) -> (&'static str, &'static str) {
    let private = if repo.get("private").and_then(serde_json::Value::as_bool) == Some(true) { "private" } else { "public" };
    let can = if push == Some(true) {
        "can be read and written to"
    } else {
        "can be read (the token's write permission couldn't be confirmed until a draft is made)"
    };
    (private, can)
}

/// A branch as a store. `folder` is the folder of the repository the site is at the top of (empty: the top).
pub struct GitStore<F: Forge> {
    forge: F,
    folder: String,
    message: Option<String>,
}

impl<F: Forge> std::fmt::Debug for GitStore<F> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GitStore").field("what", &self.forge.describe()).field("folder", &self.folder).finish()
    }
}

/// The branch as it is: its head and the files in the folder, by path relative to the folder.
struct Snapshot {
    head: Head,
    /// Every file of the repository, for the forge.
    all: Vec<TreeEntry>,
    /// The files in the folder, by path relative to it.
    inside: BTreeMap<String, TreeEntry>,
}

impl<F: Forge> GitStore<F> {
    /// A store on `forge`, with the site at the top of `folder`.
    pub fn new(forge: F, folder: &str) -> GitStore<F> {
        GitStore { forge, folder: folder.trim_matches('/').to_owned(), message: None }
    }

    fn repo_path(&self, path: &str) -> String {
        if self.folder.is_empty() { path.to_owned() } else { format!("{}/{path}", self.folder) }
    }

    /// Reads the branch now.
    fn read(&mut self) -> Result<Snapshot, PublishError> {
        let head = self.forge.head()?;
        let all = self.forge.tree(&head)?;
        let prefix = if self.folder.is_empty() { String::new() } else { format!("{}/", self.folder) };
        let mut inside = BTreeMap::new();
        for entry in &all {
            let Some(rel) = entry.path.strip_prefix(&prefix) else { continue };
            // A name WebCraft could never have written is not WebCraft's to read, list or collide with.
            if path_ok(rel).is_err() {
                continue;
            }
            inside.insert(rel.to_owned(), entry.clone());
        }
        if inside.len() > MAX_LISTED {
            return Err(PublishError::new("The branch holds too many files for WebCraft to list."));
        }
        Ok(Snapshot { head, all, inside })
    }

    fn take_message(&mut self) -> String {
        self.message.take().unwrap_or_else(|| "WebCraft: update".to_owned())
    }

    /// The commit for `changes`, or nothing when every one is already so.
    fn commit(&mut self, snapshot: &Snapshot, wanted: Vec<Change>) -> Result<(), PublishError> {
        let message = self.take_message();
        let mut changes = Vec::new();
        for change in wanted {
            match change {
                Change::Put(path, bytes) => {
                    let rel = path.strip_prefix(&format!("{}/", self.folder)).unwrap_or(&path);
                    let same = snapshot.inside.get(rel).is_some_and(|e| !e.link && e.sha == blob_id(&bytes));
                    if !same {
                        changes.push(Change::Put(path, bytes));
                    }
                }
                Change::Delete(path) => changes.push(Change::Delete(path)),
            }
        }
        if changes.is_empty() {
            return Ok(());
        }
        self.forge.push(&snapshot.head, &snapshot.all, &changes, &message)
    }
}

/// A path git itself keeps for itself: nothing WebCraft writes may be named so.
fn dot_git(path: &str) -> bool {
    path.split('/').any(|part| part.eq_ignore_ascii_case(".git"))
}

impl<F: Forge> Store for GitStore<F> {
    fn describe(&self) -> String {
        if self.folder.is_empty() { self.forge.describe() } else { format!("{}, folder {}", self.forge.describe(), self.folder) }
    }

    fn noun(&self) -> &'static str {
        "branch"
    }

    fn address(&self, path: &str) -> String {
        self.forge.address(&self.repo_path(path))
    }

    fn list(&mut self, prefix: &str) -> Result<Vec<Listed>, PublishError> {
        prefix_ok(prefix)?;
        let wanted = prefix.trim_end_matches('/');
        let snapshot = self.read()?;
        if !wanted.is_empty()
            && let Some(entry) = snapshot.inside.get(wanted)
        {
            return Err(PublishError::new(format!("{wanted} is {} in the branch, not a folder.", if entry.link { "a link" } else { "a file" })));
        }
        let under = if wanted.is_empty() { String::new() } else { format!("{wanted}/") };
        Ok(snapshot
            .inside
            .iter()
            .filter(|(path, _)| path.starts_with(&under))
            .map(|(path, e)| Listed { path: path.clone(), size: e.size, modified: None, link: e.link })
            .collect())
    }

    fn get(&mut self, path: &str) -> Result<Option<Vec<u8>>, PublishError> {
        Ok(self.get_many(&[path.to_owned()])?.into_iter().next().flatten())
    }

    fn get_many(&mut self, paths: &[String]) -> Result<Vec<Option<Vec<u8>>>, PublishError> {
        for path in paths {
            path_ok(path)?;
        }
        let snapshot = self.read()?;
        let mut out = Vec::new();
        for path in paths {
            let Some(entry) = snapshot.inside.get(path) else {
                out.push(None);
                continue;
            };
            if entry.link {
                return Err(PublishError::new(format!("{path} is a link; WebCraft doesn't follow links.")));
            }
            if entry.size.is_some_and(|s| s > MAX_GET_BYTES) {
                return Err(PublishError::new(format!(
                    "{path} is larger than the {} MB WebCraft reads back from a host.",
                    MAX_GET_BYTES / 1_000_000
                )));
            }
            out.push(Some(self.forge.blob(entry)?));
        }
        Ok(out)
    }

    fn put(&mut self, path: &str, bytes: &[u8]) -> Result<(), PublishError> {
        self.put_many(&[(path.to_owned(), bytes.to_vec())])
    }

    fn put_many(&mut self, files: &[(String, Vec<u8>)]) -> Result<(), PublishError> {
        let mut wanted: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        for (path, bytes) in files {
            path_ok(path)?;
            if dot_git(path) {
                return Err(PublishError::new(format!("A file was named {path:?}, and git keeps .git for itself.")));
            }
            if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_FILE_BYTES {
                return Err(too_large(path, bytes.len()));
            }
            wanted.insert(path.clone(), bytes.clone());
        }
        let snapshot = self.read()?;
        let mut changes = Vec::new();
        for (path, bytes) in wanted {
            if snapshot.inside.get(&path).is_some_and(|e| e.link) {
                return Err(PublishError::new(format!("{path} is a link in the branch; WebCraft won't write over it.")));
            }
            changes.push(Change::Put(self.repo_path(&path), bytes));
        }
        self.commit(&snapshot, changes)
    }

    fn delete(&mut self, path: &str) -> Result<(), PublishError> {
        self.delete_many(&[path.to_owned()])
    }

    fn delete_many(&mut self, paths: &[String]) -> Result<(), PublishError> {
        for path in paths {
            path_ok(path)?;
        }
        let snapshot = self.read()?;
        // Only a file that is there is deleted (a path that isn't there is not an error), once each.
        let present: BTreeSet<&String> = paths.iter().filter(|p| snapshot.inside.contains_key(*p)).collect();
        let changes: Vec<Change> = present.into_iter().map(|p| Change::Delete(self.repo_path(p))).collect();
        self.commit(&snapshot, changes)
    }

    fn exists(&mut self, path: &str) -> Result<bool, PublishError> {
        path_ok(path)?;
        let snapshot = self.read()?;
        let folder = format!("{path}/");
        Ok(snapshot.inside.keys().any(|p| p == path || p.starts_with(&folder)))
    }

    fn note(&mut self, message: &str) {
        let clean: String = message.chars().filter(|c| !c.is_control()).take(200).collect();
        self.message = Some(clean);
    }

    fn check(&mut self) -> Result<Option<String>, PublishError> {
        self.forge.check().map(Some)
    }
}
