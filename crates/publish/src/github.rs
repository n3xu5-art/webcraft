//! GitHub, as a git branch (WC-16f2): the REST git data API, over `ureq`.
//!
//! Docs read for each call (docs.github.com, REST API, current when written: 2026-11-30). Every request carries
//! `Accept: application/vnd.github+json`, `X-GitHub-Api-Version: 2026-03-10` (the version the pages show) and a `User-Agent`
//! (required by GitHub). The token is a fine-grained personal access token with "Contents: Read and write" on the one repository.
//!
//! To make a commit, in this order:
//!
//! 1. `GET /repos/{owner}/{repo}/git/ref/heads/{branch}`: the branch's commit id. (<https://docs.github.com/en/rest/git/refs#get-a-reference>.)
//! 2. `GET /repos/{owner}/{repo}/git/commits/{sha}`: that commit's `tree.sha`. (<https://docs.github.com/en/rest/git/commits#get-a-commit-object>.)
//! 3. `GET /repos/{owner}/{repo}/git/trees/{tree}?recursive=1`: every file, with its id, size and mode; a `truncated` answer (over
//!    100,000 entries or 7 MB) is refused. (<https://docs.github.com/en/rest/git/trees#get-a-tree>.)
//! 4. For each file to write: `POST /repos/{owner}/{repo}/git/blobs` with `{content, encoding: "base64"}`, answered with a `sha`.
//!    (<https://docs.github.com/en/rest/git/blobs#create-a-blob>.)
//! 5. `POST /repos/{owner}/{repo}/git/trees` with `{base_tree, tree: [{path, mode: "100644", type: "blob", sha}]}`; a file to remove is
//!    an entry whose `sha` is `null`, and is sent only for a file that is in the tree (deleting one that isn't is an error).
//!    (<https://docs.github.com/en/rest/git/trees#create-a-tree>.)
//! 6. `POST /repos/{owner}/{repo}/git/commits` with `{message, tree, parents: [head]}`.
//!    (<https://docs.github.com/en/rest/git/commits#create-a-commit>.)
//! 7. `PATCH /repos/{owner}/{repo}/git/refs/heads/{branch}` with `{sha, force: false}`: the update must be a fast-forward. The page
//!    doesn't say which status a refusal has (it lists 409 and 422), so on either one the branch is read again: if it is no longer at the
//!    commit WebCraft built on, that is the "someone else pushed" sentence. (<https://docs.github.com/en/rest/git/refs#update-a-reference>.)
//!
//! Reading one file is `GET /repos/{owner}/{repo}/git/blobs/{sha}` (base64 `content`, up to 100 MB).
//! (<https://docs.github.com/en/rest/git/blobs#get-a-blob>.) Testing the connection reads `GET /repos/{owner}/{repo}` for
//! `permissions.push` and `archived` (<https://docs.github.com/en/rest/repos/repos#get-a-repository>) and then steps 1 and 2; it makes no
//! commit. Rate limits (403 or 429 with `x-ratelimit-remaining: 0` or `retry-after`, and a content-creation limit of about 80 a minute)
//! are one sentence (<https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api>).

use base64::Engine as _;
use craft_suite_account::Secret;
use serde_json::{Value, json};
use webcraft_model::HostRef;

use crate::PublishError;
use crate::api::{Api, Body, Service, object_id_ok, text_at};
use crate::cloudflare::Endpoints;
use crate::git::{Change, Forge, GitStore, Head, TreeEntry, moved_sentence};
use crate::store::MAX_GET_BYTES;
use crate::web::encode_path;

/// GitHub's API.
const API: &str = "https://api.github.com";
/// The REST API version asked for.
pub const API_VERSION: &str = "2026-03-10";
/// The most bytes of a file's JSON answer: its base64 form, with room.
const MAX_BLOB_ANSWER: u64 = MAX_GET_BYTES * 4 / 3 + 4096;

/// A GitHub repository's branch.
pub struct GitHub {
    api: Api,
    base: String,
    owner: String,
    repo: String,
    branch: String,
}

/// A store on the branch a [`HostRef::GitHub`] names, with its token from the keychain. `endpoints` is `None` in the app.
pub fn open(host: &HostRef, token: Secret, endpoints: Option<&Endpoints>) -> Result<GitStore<GitHub>, PublishError> {
    webcraft_model::host_ref_ok(host).map_err(|e| PublishError::new(format!("The GitHub host's settings can't be used: {e}.")))?;
    let HostRef::GitHub { owner, repo, branch, folder, .. } = host else {
        return Err(PublishError::new("That isn't a GitHub host."));
    };
    let base = endpoints.and_then(Endpoints::stand_in_base).unwrap_or(API).to_owned();
    let fixed = vec![
        ("Accept", "application/vnd.github+json".to_owned()),
        ("X-GitHub-Api-Version", API_VERSION.to_owned()),
        ("User-Agent", "WebCraft".to_owned()),
    ];
    let api = Api::new(Service::GitHub, "Bearer", token, fixed);
    Ok(GitStore::new(GitHub { api, base, owner: owner.clone(), repo: repo.clone(), branch: branch.clone() }, folder))
}

impl GitHub {
    fn url(&self, rest: &str) -> String {
        format!("{}/repos/{}/{}{rest}", self.base, self.owner, self.repo)
    }

    fn ref_url(&self) -> String {
        self.url(&format!("/git/ref/heads/{}", encode_path(&self.branch)))
    }

    /// The branch's commit id.
    fn commit_id(&self) -> Result<String, PublishError> {
        let found = self.api.json("GET", &self.ref_url(), Body::None, "reading the branch")?;
        let sha = text_at(&found, &["object", "sha"]);
        if !object_id_ok(sha) || text_at(&found, &["object", "type"]) != "commit" {
            return Err(PublishError::new("GitHub's answer about the branch wasn't one WebCraft can read."));
        }
        Ok(sha.to_owned())
    }

    fn tree_of(&self, commit: &str) -> Result<String, PublishError> {
        let found = self.api.json("GET", &self.url(&format!("/git/commits/{commit}")), Body::None, "reading the branch's latest commit")?;
        let tree = text_at(&found, &["tree", "sha"]);
        if !object_id_ok(tree) {
            return Err(PublishError::new("GitHub's answer about the commit wasn't one WebCraft can read."));
        }
        Ok(tree.to_owned())
    }

    fn create(&self, rest: &str, body: &Value, doing: &str) -> Result<String, PublishError> {
        let made = self.api.json("POST", &self.url(rest), Body::Json(body), doing)?;
        let sha = text_at(&made, &["sha"]);
        if !object_id_ok(sha) {
            return Err(PublishError::new(format!("GitHub's answer while {doing} wasn't one WebCraft can read.")));
        }
        Ok(sha.to_owned())
    }
}

impl Forge for GitHub {
    fn describe(&self) -> String {
        format!("GitHub, {}/{}, branch {}", self.owner, self.repo, self.branch)
    }

    fn address(&self, path: &str) -> String {
        format!("{}/{} on GitHub, branch {}: {path}", self.owner, self.repo, self.branch)
    }

    fn head(&mut self) -> Result<Head, PublishError> {
        let commit = self.commit_id()?;
        let tree = self.tree_of(&commit)?;
        Ok(Head { commit, tree })
    }

    fn tree(&mut self, head: &Head) -> Result<Vec<TreeEntry>, PublishError> {
        let found = self.api.json("GET", &self.url(&format!("/git/trees/{}?recursive=1", head.tree)), Body::None, "listing the branch's files")?;
        if found.get("truncated").and_then(Value::as_bool) == Some(true) {
            return Err(PublishError::new(
                "The repository has too many files for GitHub to list in one answer (over 100,000), so WebCraft can't use it. Use a repository for the site alone.",
            ));
        }
        let Some(items) = found.get("tree").and_then(Value::as_array) else {
            return Err(PublishError::new("GitHub's answer about the branch's files wasn't one WebCraft can read."));
        };
        if items.len() > crate::git::MAX_TREE_ENTRIES {
            return Err(PublishError::new("The repository has too many files for WebCraft."));
        }
        let mut out = Vec::new();
        for item in items {
            let (kind, mode) = (text_at(item, &["type"]), text_at(item, &["mode"]));
            // Folders are implied by their files. A symbolic link is mode 120000; a submodule is a `commit`.
            if kind == "tree" {
                continue;
            }
            let sha = text_at(item, &["sha"]);
            let path = text_at(item, &["path"]);
            if !object_id_ok(sha) || path.is_empty() {
                continue;
            }
            out.push(TreeEntry {
                path: path.to_owned(),
                sha: sha.to_owned(),
                size: item.get("size").and_then(Value::as_u64),
                link: kind != "blob" || mode == "120000",
            });
        }
        Ok(out)
    }

    fn blob(&mut self, entry: &TreeEntry) -> Result<Vec<u8>, PublishError> {
        let url = self.url(&format!("/git/blobs/{}", entry.sha));
        let reply = self.api.send("GET", &url, Body::None, MAX_BLOB_ANSWER, "reading a file")?;
        let found = self.api.ok(&reply, "reading a file")?;
        if text_at(&found, &["encoding"]) != "base64" || found.get("size").and_then(Value::as_u64).is_some_and(|s| s > MAX_GET_BYTES) {
            return Err(PublishError::new(format!("{} isn't a file WebCraft can read back.", entry.path)));
        }
        let packed: String = text_at(&found, &["content"]).chars().filter(|c| !c.is_whitespace()).collect();
        base64::engine::general_purpose::STANDARD
            .decode(packed)
            .map_err(|_| PublishError::new(format!("GitHub's copy of {} wasn't readable.", entry.path)))
    }

    fn push(&mut self, head: &Head, tree: &[TreeEntry], changes: &[Change], message: &str) -> Result<(), PublishError> {
        let mut entries: Vec<Value> = Vec::new();
        for change in changes {
            match change {
                Change::Put(path, bytes) => {
                    let content = base64::engine::general_purpose::STANDARD.encode(bytes);
                    let sha = self.create("/git/blobs", &json!({"content": content, "encoding": "base64"}), "uploading a file")?;
                    entries.push(json!({"path": path, "mode": "100644", "type": "blob", "sha": sha}));
                }
                Change::Delete(path) => {
                    // Deleting a file that isn't there is an error on GitHub's side, so only a file in the tree is sent.
                    if tree.iter().any(|e| e.path == *path) {
                        entries.push(json!({"path": path, "mode": "100644", "type": "blob", "sha": Value::Null}));
                    }
                }
            }
        }
        let new_tree = self.create("/git/trees", &json!({"base_tree": head.tree, "tree": entries}), "making the new tree")?;
        let commit = self.create("/git/commits", &json!({"message": message, "tree": new_tree, "parents": [head.commit]}), "making the commit")?;
        let url = self.url(&format!("/git/refs/heads/{}", encode_path(&self.branch)));
        let reply = self.api.send("PATCH", &url, Body::Json(&json!({"sha": commit, "force": false})), crate::api::MAX_JSON, "moving the branch")?;
        if (200..300).contains(&reply.status) {
            return Ok(());
        }
        if reply.status == 409 || reply.status == 422 {
            // A refusal of a fast-forward is a conflict or a validation failure; read the branch to tell which.
            if self.commit_id().is_ok_and(|now| now != head.commit) {
                return Err(moved_sentence(&self.branch));
            }
        }
        Err(self.api.error(&reply, "moving the branch"))
    }

    fn check(&mut self) -> Result<String, PublishError> {
        let repo = self.api.json("GET", &self.url(""), Body::None, "reading the repository")?;
        let (push, archived) = (repo.pointer("/permissions/push").and_then(Value::as_bool), repo.get("archived").and_then(Value::as_bool));
        if archived == Some(true) {
            return Err(PublishError::new(format!("The repository {}/{} is archived, so nothing can be written to it.", self.owner, self.repo)));
        }
        if push == Some(false) {
            return Err(PublishError::new(format!(
                "The token can read {}/{} but not write to it. Make a fine-grained personal access token for this one repository with Contents set to Read and write, and connect again.",
                self.owner, self.repo
            )));
        }
        self.head()?;
        let private = if repo.get("private").and_then(Value::as_bool) == Some(true) { "private" } else { "public" };
        let can = if push == Some(true) {
            "can be read and written to"
        } else {
            "can be read (the token's write permission couldn't be confirmed until a draft is made)"
        };
        Ok(format!("The {private} repository {}/{} and its branch {} {can}.", self.owner, self.repo, self.branch))
    }
}
