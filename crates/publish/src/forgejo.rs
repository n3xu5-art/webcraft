//! A Forgejo or Gitea server (Codeberg, or one's own), as a git branch (WC-16f2), over its REST API and `ureq`.
//!
//! Docs read for each call: the Gitea API reference (docs.gitea.com/api/next, "Gitea API 29-dev"; the operation pages named below)
//! and Forgejo's own API usage page (<https://forgejo.org/docs/latest/user/api-usage/>), which says the API is Swagger documented at
//! `/api/swagger` on each server, that `Authorization: token <token>` is the form (`Bearer` and basic also work) and that versions
//! with one major number are compatible. These calls assume the API every Gitea since 1.20 and every Forgejo has, under `/api/v1`;
//! a server that is older answers 404 to the change-files call and says so in a sentence.
//!
//! 1. `GET /repos/{owner}/{repo}/branches/{branch}`: the branch's `commit.id`. (<https://docs.gitea.com/api/next/operations/repo-get-branch/>.)
//! 2. `GET /repos/{owner}/{repo}/git/trees/{commit}?recursive=true&per_page=1000&page=N`: the files, with `sha`, `size` and `mode`, page by
//!    page until `truncated` is false. (<https://docs.gitea.com/api/next/operations/get-tree/>.)
//! 3. `GET /repos/{owner}/{repo}/git/blobs/{sha}`: one file's base64 `content`. (<https://docs.gitea.com/api/next/operations/get-blob/>.)
//! 4. `POST /repos/{owner}/{repo}/contents` ("modify multiple files in a repository", `ChangeFilesOptions`): `{branch, message, files:
//!    [{operation, path, content, sha}]}` with `operation` `create`, `update` (with the file's current `sha`) or `delete` (with `sha`). All
//!    of it is one commit on the branch; the server answers 201 with the commit. (<https://docs.gitea.com/api/next/operations/repo-change-files/>.)
//!    WebCraft sends no `new_branch`, `force_push`, `author` or `committer`.
//! 5. Testing the connection reads `GET /repos/{owner}/{repo}` for `permissions.push` and `archived`
//!    (<https://docs.gitea.com/api/next/operations/repo-get/>) and step 1; it makes no commit.
//!
//! **No fast-forward check exists in that call:** the server commits on the branch's head as it is when the request arrives. WebCraft
//! protects the other person's work two ways: it reads the branch again immediately before the call and refuses if it has moved, and
//! every `update` and `delete` carries the file's `sha`, which the server refuses (409 or 422) when the file has changed. A `create` of
//! a file that has appeared is refused as well. A push in the instant between WebCraft's last read and the call that touches none of the
//! files WebCraft writes is the one case that lands (on top, as a new commit) and loses nothing. There is no force.

use base64::Engine as _;
use craft_suite_account::Secret;
use serde_json::{Value, json};
use webcraft_model::HostRef;

use crate::PublishError;
use crate::api::{Api, Body, Service, object_id_ok, text_at};
use crate::git::{Change, Forge, GitStore, Head, TreeEntry, moved_sentence};
use crate::store::MAX_GET_BYTES;
use crate::web::encode_path;

const MAX_BLOB_ANSWER: u64 = MAX_GET_BYTES * 4 / 3 + 4096;
/// The most pages of a tree WebCraft reads.
const MAX_PAGES: usize = 200;

/// A repository's branch on a Forgejo or Gitea server.
pub struct Forgejo {
    api: Api,
    /// `<server>/api/v1`
    base: String,
    server: String,
    owner: String,
    repo: String,
    branch: String,
}

/// A store on the branch a [`HostRef::Forgejo`] names, with its token from the keychain.
pub fn open(host: &HostRef, token: Secret) -> Result<GitStore<Forgejo>, PublishError> {
    webcraft_model::host_ref_ok(host).map_err(|e| PublishError::new(format!("The server's settings can't be used: {e}.")))?;
    let HostRef::Forgejo { base, owner, repo, branch, folder, .. } = host else {
        return Err(PublishError::new("That isn't a Forgejo or Gitea host."));
    };
    let server = base.trim_end_matches('/').to_owned();
    let api = Api::new(Service::Forgejo, "token", token, vec![("Accept", "application/json".to_owned()), ("User-Agent", "WebCraft".to_owned())]);
    Ok(GitStore::new(
        Forgejo { api, base: format!("{server}/api/v1"), server, owner: owner.clone(), repo: repo.clone(), branch: branch.clone() },
        folder,
    ))
}

impl Forgejo {
    fn url(&self, rest: &str) -> String {
        format!("{}/repos/{}/{}{rest}", self.base, self.owner, self.repo)
    }

    fn commit_id(&self) -> Result<String, PublishError> {
        let found = self.api.json("GET", &self.url(&format!("/branches/{}", encode_path(&self.branch))), Body::None, "reading the branch")?;
        let id = text_at(&found, &["commit", "id"]);
        if !object_id_ok(id) {
            return Err(PublishError::new("The server's answer about the branch wasn't one WebCraft can read."));
        }
        Ok(id.to_owned())
    }
}

impl Forge for Forgejo {
    fn describe(&self) -> String {
        format!("{}, {}/{}, branch {}", self.server, self.owner, self.repo, self.branch)
    }

    fn address(&self, path: &str) -> String {
        format!("{}/{} on {}, branch {}: {path}", self.owner, self.repo, self.server, self.branch)
    }

    fn head(&mut self) -> Result<Head, PublishError> {
        // The trees call takes the commit; the tree's own id isn't needed.
        let commit = self.commit_id()?;
        Ok(Head { tree: String::new(), commit })
    }

    fn tree(&mut self, head: &Head) -> Result<Vec<TreeEntry>, PublishError> {
        let mut out: Vec<TreeEntry> = Vec::new();
        for page in 1..=MAX_PAGES {
            let url = self.url(&format!("/git/trees/{}?recursive=true&per_page=1000&page={page}", head.commit));
            let found = self.api.json("GET", &url, Body::None, "listing the branch's files")?;
            let Some(items) = found.get("tree").and_then(Value::as_array) else {
                return Err(PublishError::new("The server's answer about the branch's files wasn't one WebCraft can read."));
            };
            for item in items {
                let (kind, mode) = (text_at(item, &["type"]), text_at(item, &["mode"]));
                let (sha, path) = (text_at(item, &["sha"]), text_at(item, &["path"]));
                if kind == "tree" || !object_id_ok(sha) || path.is_empty() {
                    continue;
                }
                out.push(TreeEntry {
                    path: path.to_owned(),
                    sha: sha.to_owned(),
                    size: item.get("size").and_then(Value::as_u64),
                    link: kind != "blob" || mode == "120000",
                });
            }
            if out.len() > crate::git::MAX_TREE_ENTRIES {
                return Err(PublishError::new("The repository has too many files for WebCraft."));
            }
            if found.get("truncated").and_then(Value::as_bool) != Some(true) || items.is_empty() {
                return Ok(out);
            }
        }
        Err(PublishError::new("The repository has too many files for WebCraft."))
    }

    fn blob(&mut self, entry: &TreeEntry) -> Result<Vec<u8>, PublishError> {
        let reply = self.api.send("GET", &self.url(&format!("/git/blobs/{}", entry.sha)), Body::None, MAX_BLOB_ANSWER, "reading a file")?;
        let found = self.api.ok(&reply, "reading a file")?;
        if text_at(&found, &["encoding"]) != "base64" || found.get("size").and_then(Value::as_u64).is_some_and(|s| s > MAX_GET_BYTES) {
            return Err(PublishError::new(format!("{} isn't a file WebCraft can read back.", entry.path)));
        }
        let packed: String = text_at(&found, &["content"]).chars().filter(|c| !c.is_whitespace()).collect();
        base64::engine::general_purpose::STANDARD
            .decode(packed)
            .map_err(|_| PublishError::new(format!("The server's copy of {} wasn't readable.", entry.path)))
    }

    fn push(&mut self, head: &Head, tree: &[TreeEntry], changes: &[Change], message: &str) -> Result<(), PublishError> {
        let mut files: Vec<Value> = Vec::new();
        for change in changes {
            let known = |path: &str| tree.iter().find(|e| e.path == path && !e.link);
            match change {
                Change::Put(path, bytes) => {
                    let content = base64::engine::general_purpose::STANDARD.encode(bytes);
                    match known(path) {
                        Some(entry) => files.push(json!({"operation": "update", "path": path, "content": content, "sha": entry.sha})),
                        None => files.push(json!({"operation": "create", "path": path, "content": content})),
                    }
                }
                Change::Delete(path) => {
                    if let Some(entry) = known(path) {
                        files.push(json!({"operation": "delete", "path": path, "sha": entry.sha}));
                    }
                }
            }
        }
        if files.is_empty() {
            return Ok(());
        }
        // Read the branch once more, right before: the call below has no fast-forward check of its own.
        if self.commit_id()? != head.commit {
            return Err(moved_sentence(&self.branch));
        }
        let body = json!({"branch": self.branch, "message": message, "files": files});
        let reply = self.api.send("POST", &self.url("/contents"), Body::Json(&body), crate::api::MAX_JSON, "making the commit")?;
        if (200..300).contains(&reply.status) {
            return Ok(());
        }
        if (reply.status == 409 || reply.status == 422) && self.commit_id().is_ok_and(|now| now != head.commit) {
            return Err(moved_sentence(&self.branch));
        }
        if reply.status == 404 {
            return Err(PublishError::new(
                "The server doesn't know the call WebCraft uses to change several files in one commit, or the branch or repository isn't there. WebCraft needs Forgejo or Gitea 1.20 or newer.",
            ));
        }
        Err(self.api.error(&reply, "making the commit"))
    }

    fn check(&mut self) -> Result<String, PublishError> {
        let repo = self.api.json("GET", &self.url(""), Body::None, "reading the repository")?;
        let (push, archived) = (repo.pointer("/permissions/push").and_then(Value::as_bool), repo.get("archived").and_then(Value::as_bool));
        if archived == Some(true) {
            return Err(PublishError::new(format!("The repository {}/{} is archived, so nothing can be written to it.", self.owner, self.repo)));
        }
        if push == Some(false) {
            return Err(PublishError::new(format!(
                "The token can read {}/{} but not write to it. Make an access token that can read and write repositories, and connect again.",
                self.owner, self.repo
            )));
        }
        self.commit_id()?;
        let private = if repo.get("private").and_then(Value::as_bool) == Some(true) { "private" } else { "public" };
        let can = if push == Some(true) {
            "can be read and written to"
        } else {
            "can be read (the token's write permission couldn't be confirmed until a draft is made)"
        };
        Ok(format!("The {private} repository {}/{} on {} and its branch {} {can}.", self.owner, self.repo, self.server, self.branch))
    }
}
