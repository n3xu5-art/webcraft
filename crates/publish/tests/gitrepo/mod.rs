//! A git repository kept in memory, and the two APIs of it that WebCraft speaks, as handlers for the stand-in server
//! (`tests/standin`, `std::net` on this machine): GitHub's REST git data API and Forgejo's and Gitea's change-files API. Nothing here
//! reaches another computer. The handlers are written from the documentation each call cites in `src/github.rs` and `src/forgejo.rs`,
//! and are as strict as it says: a tree that deletes a file that isn't there is refused, an update with the wrong `sha` is refused, a
//! ref that doesn't fast-forward is refused.
#![allow(dead_code)]

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use base64::Engine as _;
use serde_json::{Value, json};

use super::standin::{Req, Resp};

pub const TOKEN: &str = "ghp_test-token-0123456789-SECRET";

pub type Files = BTreeMap<String, Vec<u8>>;

pub struct Commit {
    pub id: String,
    pub parent: Option<String>,
    pub message: String,
    pub files: Files,
}

/// Something another person does at the moment a call arrives.
pub struct Race {
    /// The nth read of the branch (Forgejo) or the nth commit made through the API (GitHub), counted from 1.
    pub at: usize,
    pub path: String,
    pub bytes: Vec<u8>,
}

pub struct Repo {
    pub branch: String,
    pub commits: Vec<Commit>,
    counter: u64,
    blobs: HashMap<String, Vec<u8>>,
    trees: HashMap<String, BTreeMap<String, String>>,
    /// Every commit id -> its tree id (GitHub).
    tree_of: HashMap<String, String>,
    /// Commits made but not on the branch (GitHub makes a commit, then moves the branch).
    loose: HashMap<String, Commit>,
    /// Commits made through the API (not by `other_push`).
    pub made: usize,
    pub branch_reads: usize,
    pub race: Option<Race>,
    /// Every ref update: the body's `force` flag.
    pub forces: Vec<bool>,
}

pub type Shared = Arc<Mutex<Repo>>;

impl Repo {
    /// A repository with a README and a CNAME already in it, as a real one has.
    pub fn with_readme(branch: &str) -> Shared {
        let mut repo = Repo {
            branch: branch.to_owned(),
            commits: Vec::new(),
            counter: 0,
            blobs: HashMap::new(),
            trees: HashMap::new(),
            tree_of: HashMap::new(),
            loose: HashMap::new(),
            made: 0,
            branch_reads: 0,
            race: None,
            forces: Vec::new(),
        };
        let mut files = Files::new();
        files.insert("README.md".into(), b"# my site\n".to_vec());
        files.insert("CNAME".into(), b"example.test\n".to_vec());
        repo.commit_files(None, files, "first");
        Arc::new(Mutex::new(repo))
    }

    fn next_id(&mut self, kind: char) -> String {
        self.counter += 1;
        format!("{kind}{:039x}", self.counter)
    }

    fn commit_files(&mut self, parent: Option<String>, files: Files, message: &str) -> String {
        let id = self.next_id('c');
        let tree = self.next_id('d');
        let mut entries = BTreeMap::new();
        for (path, bytes) in &files {
            let sha = webcraft_publish::git::blob_id(bytes);
            self.blobs.insert(sha.clone(), bytes.clone());
            entries.insert(path.clone(), sha);
        }
        self.trees.insert(tree.clone(), entries);
        self.tree_of.insert(id.clone(), tree);
        self.commits.push(Commit { id: id.clone(), parent, message: message.to_owned(), files });
        id
    }

    pub fn head(&self) -> &Commit {
        self.commits.last().expect("a commit")
    }

    pub fn files(&self) -> Files {
        self.head().files.clone()
    }

    pub fn read(&self, path: &str) -> Option<String> {
        self.head().files.get(path).map(|b| String::from_utf8_lossy(b).into_owned())
    }

    /// Commits made through the API, in order: their messages.
    pub fn messages(&self) -> Vec<String> {
        self.commits.iter().skip(1).filter(|c| !c.message.starts_with("someone else")).map(|c| c.message.clone()).collect()
    }

    /// Someone else commits on top of the branch.
    pub fn other_push(&mut self, path: &str, bytes: &[u8]) {
        let mut files = self.files();
        files.insert(path.to_owned(), bytes.to_vec());
        let parent = Some(self.head().id.clone());
        self.commit_files(parent, files, "someone else");
    }

    fn fire(&mut self, count: usize) {
        if self.race.as_ref().is_some_and(|r| r.at == count)
            && let Some(race) = self.race.take()
        {
            self.other_push(&race.path, &race.bytes);
        }
    }
}

pub fn json_resp(status: u16, value: &Value) -> Resp {
    Resp { status, headers: vec![("Content-Type".into(), "application/json".into())], body: value.to_string().into_bytes() }
}

fn message(status: u16, text: &str) -> Resp {
    json_resp(status, &json!({"message": text}))
}

fn b64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// GitHub's API for `owner/repo`, behind the token.
pub fn github(repo: Shared, owner: &str, name: &str) -> impl Fn(&Req) -> Resp + Send + Sync + 'static {
    let root = format!("/repos/{owner}/{name}");
    move |req: &Req| {
        if req.header("authorization") != Some(format!("Bearer {TOKEN}").as_str()) {
            return message(401, "Bad credentials");
        }
        if req.header("x-github-api-version").is_none()
            || req.header("user-agent").is_none()
            || req.header("accept") != Some("application/vnd.github+json")
        {
            return message(403, "headers missing");
        }
        let Some(rest) = req.path().strip_prefix(&root) else { return message(404, "Not Found") };
        let mut repo = repo.lock().expect("lock");
        let body = || -> Value { serde_json::from_slice(&req.body).unwrap_or(Value::Null) };
        match (req.method.as_str(), rest) {
            ("GET", "") => json_resp(200, &json!({"permissions": {"admin": false, "push": true, "pull": true}, "private": true, "archived": false})),
            ("GET", r) if r.starts_with("/git/ref/heads/") => {
                if r.trim_start_matches("/git/ref/heads/") != repo.branch {
                    return message(404, "Not Found");
                }
                json_resp(200, &json!({"ref": format!("refs/heads/{}", repo.branch), "object": {"type": "commit", "sha": repo.head().id}}))
            }
            ("GET", r) if r.starts_with("/git/commits/") => {
                let id = r.trim_start_matches("/git/commits/");
                match repo.tree_of.get(id) {
                    Some(tree) => json_resp(200, &json!({"sha": id, "tree": {"sha": tree}})),
                    None => message(404, "Not Found"),
                }
            }
            ("GET", r) if r.starts_with("/git/trees/") => {
                assert_eq!(req.param("recursive").as_deref(), Some("1"));
                let id = r.trim_start_matches("/git/trees/");
                let Some(tree) = repo.trees.get(id) else { return message(404, "Not Found") };
                let mut items: Vec<Value> = Vec::new();
                let mut dirs = std::collections::BTreeSet::new();
                for (path, sha) in tree {
                    for (i, _) in path.match_indices('/') {
                        dirs.insert(path[..i].to_owned());
                    }
                    let size = repo.blobs.get(sha).map_or(0, Vec::len);
                    items.push(
                        json!({"path": path, "mode": if path == "link" { "120000" } else { "100644" }, "type": "blob", "sha": sha, "size": size}),
                    );
                }
                for dir in dirs {
                    items.push(json!({"path": dir, "mode": "040000", "type": "tree", "sha": format!("{:040x}", 7)}));
                }
                json_resp(200, &json!({"sha": id, "truncated": false, "tree": items}))
            }
            ("GET", r) if r.starts_with("/git/blobs/") => {
                let id = r.trim_start_matches("/git/blobs/");
                match repo.blobs.get(id) {
                    // GitHub breaks the base64 into lines.
                    Some(bytes) => {
                        let text = b64(bytes);
                        let lined: Vec<&str> = text.as_bytes().chunks(60).map(|c| std::str::from_utf8(c).unwrap_or("")).collect();
                        json_resp(200, &json!({"sha": id, "size": bytes.len(), "encoding": "base64", "content": lined.join("\n") + "\n"}))
                    }
                    None => message(404, "Not Found"),
                }
            }
            ("POST", "/git/blobs") => {
                let b = body();
                assert_eq!(b["encoding"], "base64");
                let Some(bytes) = b["content"].as_str().and_then(|c| base64::engine::general_purpose::STANDARD.decode(c).ok()) else {
                    return message(422, "bad content");
                };
                let sha = webcraft_publish::git::blob_id(&bytes);
                repo.blobs.insert(sha.clone(), bytes);
                json_resp(201, &json!({"sha": sha}))
            }
            ("POST", "/git/trees") => {
                let b = body();
                let Some(base) = b["base_tree"].as_str().and_then(|t| repo.trees.get(t)).cloned() else {
                    return message(422, "base_tree is needed (the unlisted files would be deleted)");
                };
                let mut tree = base;
                for item in b["tree"].as_array().cloned().unwrap_or_default() {
                    let path = item["path"].as_str().unwrap_or("").to_owned();
                    assert_eq!(item["mode"], "100644");
                    assert_eq!(item["type"], "blob");
                    match item["sha"].as_str() {
                        Some(sha) => {
                            if !repo.blobs.contains_key(sha) {
                                return message(422, "GitRPC::BadObjectState");
                            }
                            tree.insert(path, sha.to_owned());
                        }
                        None => {
                            if tree.remove(&path).is_none() {
                                return message(422, "tree.sha: the file to delete isn't there");
                            }
                        }
                    }
                }
                let id = repo.next_id('d');
                repo.trees.insert(id.clone(), tree);
                json_resp(201, &json!({"sha": id}))
            }
            ("POST", "/git/commits") => {
                let b = body();
                repo.made += 1;
                let count = repo.made;
                repo.fire(count);
                let tree_id = b["tree"].as_str().unwrap_or("").to_owned();
                let Some(tree) = repo.trees.get(&tree_id).cloned() else { return message(422, "tree missing") };
                let parents = b["parents"].as_array().cloned().unwrap_or_default();
                let parent = parents.first().and_then(Value::as_str).map(str::to_owned);
                let files: Files = tree.iter().filter_map(|(p, s)| repo.blobs.get(s).map(|bytes| (p.clone(), bytes.clone()))).collect();
                let id = repo.next_id('c');
                repo.tree_of.insert(id.clone(), tree_id);
                // Made, but no branch points at it yet.
                repo.loose.insert(id.clone(), Commit { id: id.clone(), parent, message: b["message"].as_str().unwrap_or("").to_owned(), files });
                json_resp(201, &json!({"sha": id}))
            }
            ("PATCH", r) if r.starts_with("/git/refs/heads/") => {
                let b = body();
                let force = b["force"].as_bool().unwrap_or(false);
                repo.forces.push(force);
                let sha = b["sha"].as_str().unwrap_or("").to_owned();
                let Some(commit) = repo.loose.remove(&sha) else { return message(422, "Object does not exist") };
                if !force && commit.parent.as_deref() != Some(repo.head().id.as_str()) {
                    return message(422, "Update is not a fast forward");
                }
                repo.commits.push(commit);
                json_resp(200, &json!({"object": {"type": "commit", "sha": sha}}))
            }
            _ => message(404, "Not Found"),
        }
    }
}

/// How many tree entries a page of the Forgejo stand-in holds, so a listing takes several pages.
pub const FORGEJO_PAGE: usize = 3;

/// A Forgejo or Gitea server's API (`/api/v1`) for `owner/repo`, behind the token.
pub fn forgejo(repo: Shared, owner: &str, name: &str) -> impl Fn(&Req) -> Resp + Send + Sync + 'static {
    let root = format!("/api/v1/repos/{owner}/{name}");
    move |req: &Req| {
        if req.header("authorization") != Some(format!("token {TOKEN}").as_str()) {
            return message(401, "token is required");
        }
        let Some(rest) = req.path().strip_prefix(&root) else { return message(404, "not found") };
        let mut repo = repo.lock().expect("lock");
        let body = || -> Value { serde_json::from_slice(&req.body).unwrap_or(Value::Null) };
        match (req.method.as_str(), rest) {
            ("GET", "") => json_resp(200, &json!({"permissions": {"admin": false, "push": true, "pull": true}, "private": false, "archived": false})),
            ("GET", r) if r.starts_with("/branches/") => {
                if r.trim_start_matches("/branches/") != repo.branch {
                    return message(404, "branch does not exist");
                }
                repo.branch_reads += 1;
                let count = repo.branch_reads;
                repo.fire(count);
                json_resp(200, &json!({"name": repo.branch, "commit": {"id": repo.head().id, "message": "x"}}))
            }
            ("GET", r) if r.starts_with("/git/trees/") => {
                assert_eq!(req.param("recursive").as_deref(), Some("true"));
                let id = r.trim_start_matches("/git/trees/");
                let Some(tree) = repo.tree_of.get(id).and_then(|t| repo.trees.get(t)) else { return message(404, "not found") };
                let page: usize = req.param("page").and_then(|p| p.parse().ok()).unwrap_or(1);
                let all: Vec<(&String, &String)> = tree.iter().collect();
                let from = (page - 1) * FORGEJO_PAGE;
                let items: Vec<Value> = all
                    .iter()
                    .skip(from)
                    .take(FORGEJO_PAGE)
                    .map(|(path, sha)| json!({"path": path, "mode": "100644", "type": "blob", "sha": sha, "size": repo.blobs.get(*sha).map_or(0, Vec::len)}))
                    .collect();
                json_resp(
                    200,
                    &json!({"sha": id, "tree": items, "truncated": from + FORGEJO_PAGE < all.len(), "total_count": all.len(), "page": page}),
                )
            }
            ("GET", r) if r.starts_with("/git/blobs/") => match repo.blobs.get(r.trim_start_matches("/git/blobs/")) {
                Some(bytes) => json_resp(200, &json!({"content": b64(bytes), "encoding": "base64", "size": bytes.len()})),
                None => message(404, "not found"),
            },
            ("POST", "/contents") => {
                let b = body();
                assert_eq!(b["branch"], json!(repo.branch));
                assert!(b.get("force_push").is_none() && b.get("new_branch").is_none(), "no new branch and no force");
                let mut files = repo.files();
                for op in b["files"].as_array().cloned().unwrap_or_default() {
                    let path = op["path"].as_str().unwrap_or("").to_owned();
                    let current = files.get(&path).map(|bytes| webcraft_publish::git::blob_id(bytes));
                    match op["operation"].as_str().unwrap_or("") {
                        "create" => {
                            if current.is_some() {
                                return message(422, "repository file already exists");
                            }
                            let Some(bytes) = op["content"].as_str().and_then(|c| base64::engine::general_purpose::STANDARD.decode(c).ok()) else {
                                return message(422, "content must be base64");
                            };
                            files.insert(path, bytes);
                        }
                        "update" => {
                            if current.as_deref() != op["sha"].as_str() {
                                return message(409, "sha does not match");
                            }
                            let Some(bytes) = op["content"].as_str().and_then(|c| base64::engine::general_purpose::STANDARD.decode(c).ok()) else {
                                return message(422, "content must be base64");
                            };
                            files.insert(path, bytes);
                        }
                        "delete" => {
                            if current.is_none() || current.as_deref() != op["sha"].as_str() {
                                return message(409, "sha does not match");
                            }
                            files.remove(&path);
                        }
                        other => return message(422, &format!("unknown operation {other}")),
                    }
                }
                let parent = Some(repo.head().id.clone());
                repo.made += 1;
                let id = repo.commit_files(parent, files, b["message"].as_str().unwrap_or(""));
                json_resp(201, &json!({"commit": {"sha": id}, "files": []}))
            }
            _ => message(404, "not found"),
        }
    }
}
