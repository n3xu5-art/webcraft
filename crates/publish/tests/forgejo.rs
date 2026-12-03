//! A Forgejo or Gitea server as a git branch (WC-16f2), against a stand-in server on this machine (`std::net`, written by the test)
//! that keeps a repository in memory and speaks the change-files API as its documentation says: the calls and their order, one commit
//! for a batch, a branch that moved refused (and never forced), a README and a `CNAME` kept, the token only in `Authorization`, and a
//! plain sentence for each failure.

mod gitrepo;
mod standin;

use gitrepo::{FORGEJO_PAGE, Repo, TOKEN, forgejo};
use standin::{Req, Resp, Server, serve};
use webcraft_model::HostRef;
use webcraft_publish::files::{FilesHost, Layout};
use webcraft_publish::forgejo::{self as fj, Forgejo};
use webcraft_publish::git::GitStore;
use webcraft_publish::store::Store;
use webcraft_publish::{Approve, DraftBuild, Host, OutFile, Secret};

fn host_ref(server: &Server, folder: &str) -> HostRef {
    HostRef::Forgejo {
        id: "h1".into(),
        base: server.base.clone(),
        owner: "doug".into(),
        repo: "site".into(),
        branch: "main".into(),
        folder: folder.into(),
        gate: false,
        public: None,
    }
}

fn store(server: &Server, folder: &str) -> GitStore<Forgejo> {
    fj::open(&host_ref(server, folder), Secret::new(TOKEN)).expect("open")
}

fn files_host(server: &Server, folder: &str) -> FilesHost<GitStore<Forgejo>> {
    FilesHost::open_lazily(store(server, folder), Layout::for_remote(true), "h1").expect("host")
}

fn file(path: &str, contents: &str) -> OutFile {
    OutFile { path: path.to_owned(), contents: contents.to_owned() }
}

fn build(word: &str) -> DraftBuild {
    DraftBuild {
        live: vec![file("index.html", &format!("<h1>{word}</h1>")), file("style.css", "body{}")],
        review: vec![file("index.html", &format!("<h1>{word}</h1><script>review</script>")), file("style.css", "body{}")],
        ..DraftBuild::default()
    }
}

fn calls(server: &Server) -> Vec<String> {
    server
        .seen()
        .iter()
        .map(|r| {
            let path = r.path().strip_prefix("/api/v1/repos/doug/site").unwrap_or(r.path());
            let kind = path.split('/').nth(1).unwrap_or("repo");
            format!("{} {kind}", r.method)
        })
        .collect()
}

fn pair() -> (gitrepo::Shared, Server) {
    let repo = Repo::with_readme("main");
    let server = serve(forgejo(repo.clone(), "doug", "site"));
    (repo, server)
}

#[test]
fn a_batch_is_one_commit_with_create_and_update_and_the_files_sha() {
    let (repo, server) = pair();
    let mut s = store(&server, "");
    s.note("WebCraft: draft 2");
    s.put_many(&[("a.html".into(), b"<p>a</p>".to_vec()), ("README.md".into(), b"mine now".to_vec())]).expect("put");
    // The branch, the tree (README, CNAME and CNAME's page 2 take two pages of three... here two files, one page), then the branch again
    // right before the one call that changes files.
    assert_eq!(calls(&server), ["GET branches", "GET git", "GET branches", "POST contents"]);
    let post = server.seen().into_iter().find(|r| r.method == "POST").expect("post");
    let body = post.json();
    let ops: Vec<(&str, &str)> =
        body["files"].as_array().expect("files").iter().map(|f| (f["operation"].as_str().unwrap_or(""), f["path"].as_str().unwrap_or(""))).collect();
    assert_eq!(ops, [("update", "README.md"), ("create", "a.html")]);
    let update = &body["files"][0];
    assert_eq!(update["sha"], serde_json::json!(webcraft_publish::git::blob_id(b"# my site\n")), "an update carries the file's current sha");
    assert!(body["files"][1].get("sha").is_none());
    assert_eq!(body["message"], "WebCraft: draft 2");
    let repo = repo.lock().expect("lock");
    assert_eq!(repo.messages(), ["WebCraft: draft 2"], "one commit");
    assert_eq!(repo.read("a.html").as_deref(), Some("<p>a</p>"));
}

#[test]
fn deletes_are_one_commit_and_nothing_to_do_is_no_commit() {
    let (repo, server) = pair();
    let mut s = store(&server, "");
    s.put_many(&[("a.html".into(), b"a".to_vec()), ("b.html".into(), b"b".to_vec())]).expect("put");
    s.note("WebCraft: tidy");
    s.delete_many(&["a.html".into(), "b.html".into(), "gone.html".into()]).expect("delete");
    let post = server.seen().into_iter().rfind(|r| r.method == "POST").expect("post");
    let body = post.json();
    assert!(body["files"].as_array().expect("files").iter().all(|f| f["operation"] == "delete" && f["sha"].is_string()));
    assert_eq!(repo.lock().expect("lock").messages(), ["WebCraft: update", "WebCraft: tidy"]);
    let before = server.seen().len();
    s.put_many(&[("README.md".into(), b"# my site\n".to_vec())]).expect("same");
    s.delete_many(&["gone.html".into()]).expect("nothing");
    assert!(server.seen()[before..].iter().all(|r| r.method == "GET"));
    assert_eq!(repo.lock().expect("lock").messages().len(), 2);
}

#[test]
fn a_long_listing_is_read_page_by_page() {
    let (_repo, server) = pair();
    let mut s = store(&server, "");
    let many: Vec<(String, Vec<u8>)> = (0..(FORGEJO_PAGE * 2 + 1)).map(|i| (format!("p{i}.html"), vec![b'x'; i + 1])).collect();
    s.put_many(&many).expect("put");
    let listed = s.list("").expect("list");
    assert_eq!(listed.len(), many.len() + 2);
    assert!(server.seen().iter().filter(|r| r.path().contains("/git/trees/")).count() >= 3);
    let got = s.get("p3.html").expect("get").expect("there");
    assert_eq!(got.len(), 4);
}

#[test]
fn a_branch_that_moved_is_refused_before_the_call_and_never_forced() {
    let (repo, server) = pair();
    let mut s = store(&server, "");
    // The branch is read twice in a write (before the tree and right before the change); someone else pushes between them.
    repo.lock().expect("lock").race = Some(gitrepo::Race { at: 2, path: "theirs.html".into(), bytes: b"theirs".to_vec() });
    let err = s.put("mine.html", b"mine").expect_err("moved");
    assert!(err.sentence().contains("Someone else added to the branch main") && err.sentence().contains("changed nothing"), "{err}");
    assert!(server.seen().iter().all(|r| r.method == "GET"), "the change was never sent: {:?}", calls(&server));
    {
        let repo = repo.lock().expect("lock");
        assert!(repo.read("theirs.html").is_some() && repo.read("mine.html").is_none());
    }
    // Read again, then it goes through on top of their work.
    s.put("mine.html", b"mine").expect("again");
    let repo = repo.lock().expect("lock");
    assert!(repo.read("theirs.html").is_some() && repo.read("mine.html").is_some());
    for r in server.seen() {
        assert!(!r.body_text().contains("force_push") && !r.body_text().contains("new_branch"), "no force");
    }
}

#[test]
fn a_file_that_changed_meanwhile_is_refused_by_the_server_and_said() {
    // The head didn't move between the two reads, but the file's sha WebCraft saw is not the one the server has (409).
    let repo = Repo::with_readme("main");
    let inner = forgejo(repo.clone(), "doug", "site");
    let server = serve(move |req: &Req| {
        if req.method == "POST" {
            repo.lock().expect("lock").other_push("README.md", b"changed behind our back");
        }
        inner(req)
    });
    let err = store(&server, "").put("README.md", b"mine").expect_err("conflict");
    assert!(err.sentence().contains("Someone else added to the branch main"), "{err}");
}

#[test]
fn draft_going_live_and_putting_back_keep_the_readme_and_cname_and_make_few_commits() {
    let (repo, server) = pair();
    let mut host = files_host(&server, "");
    let said = host.test().expect("test");
    assert!(said.contains("doug/site") && said.contains("can be read and written"), "{said}");
    assert!(server.seen().iter().all(|r| r.method == "GET"), "testing commits nothing");
    let one = host.draft(&build("one")).expect("draft");
    host.promote(&one.id).expect("promote");
    let two = host.draft(&build("two")).expect("draft");
    host.promote(&two.id).expect("promote");
    host.restore("1").expect("put back");
    let versions = host.versions().expect("versions");
    let repo = repo.lock().expect("lock");
    assert_eq!(repo.read("index.html").as_deref(), Some("<h1>one</h1>"));
    assert_eq!(repo.read("README.md").as_deref(), Some("# my site\n"));
    assert_eq!(repo.read("CNAME").as_deref(), Some("example.test\n"));
    assert!(repo.messages().iter().all(|m| m.starts_with("WebCraft: ")), "{:?}", repo.messages());
    assert!(repo.messages().contains(&"WebCraft: make draft 2 live".to_owned()));
    assert_eq!(versions.iter().filter(|v| v.live).count(), 1);
}

#[test]
fn a_site_in_a_folder_is_confined_to_it() {
    let (repo, server) = pair();
    let mut host = files_host(&server, "public/site");
    let d = host.draft(&build("one")).expect("draft");
    host.promote(&d.id).expect("promote");
    let repo = repo.lock().expect("lock");
    assert_eq!(repo.read("public/site/index.html").as_deref(), Some("<h1>one</h1>"));
    assert!(repo.files().keys().all(|k| k == "README.md" || k == "CNAME" || k.starts_with("public/site/")));
}

type Case<'a> = (u16, Vec<(&'a str, &'a str)>, &'a str);

#[test]
fn each_failure_has_a_plain_sentence_and_the_token_is_in_authorization_only() {
    let echo = format!("{{\"message\": \"nope {TOKEN} token {TOKEN}\"}}");
    let cases: [Case; 8] = [
        (401, vec![], "didn't accept the token"),
        (403, vec![], "may not be allowed"),
        (404, vec![], "can't see it"),
        (409, vec![], "something changed"),
        (422, vec![], "wouldn't accept what WebCraft sent"),
        (429, vec![("retry-after", "12")], "Wait 12 seconds"),
        (503, vec![], "problem of its own"),
        (308, vec![], "has moved"),
    ];
    for (status, headers, wants) in cases {
        let body = echo.clone();
        let server = serve(move |_| Resp {
            status,
            headers: headers.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect(),
            body: body.clone().into_bytes(),
        });
        let err = store(&server, "").get("a.html").expect_err("refused");
        assert!(err.sentence().contains(wants), "{status}: {err}");
        assert!(!err.sentence().contains(TOKEN), "{status}: {err}");
    }
    let (_repo, server) = pair();
    let mut host = files_host(&server, "");
    let d = host.draft(&build("one")).expect("draft");
    host.promote(&d.id).expect("promote");
    for req in server.seen() {
        assert_eq!(req.header("authorization"), Some(format!("token {TOKEN}").as_str()));
        assert!(!req.everything().replace(&format!("token {TOKEN}"), "").contains(TOKEN));
    }
    // The server that doesn't know the change-files call (older than Gitea 1.20) is said plainly.
    let old = serve({
        let inner = forgejo(Repo::with_readme("main"), "doug", "site");
        move |req: &Req| if req.method == "POST" { Resp::new(404, "{}") } else { inner(req) }
    });
    let err = store(&old, "").put("a.html", b"x").expect_err("old server");
    assert!(err.sentence().contains("1.20 or newer"), "{err}");
}

#[test]
fn a_server_address_with_http_is_only_for_this_computer() {
    for base in ["http://example.test", "https://u:p@example.test", "https://example.test/?x", "ftp://example.test"] {
        let h = HostRef::Forgejo {
            id: "h1".into(),
            base: base.into(),
            owner: "doug".into(),
            repo: "site".into(),
            branch: "main".into(),
            folder: String::new(),
            gate: false,
            public: None,
        };
        assert!(fj::open(&h, Secret::new(TOKEN)).is_err(), "{base}");
    }
}

/// Against a throwaway repository on Nova's Gitea (`git.n3xu5.art`) or on Codeberg. It needs an access token that can read and write
/// repositories and Nova's go: set `WEBCRAFT_TEST_FORGEJO_BASE` (for example `https://codeberg.org`), `WEBCRAFT_TEST_FORGEJO_REPO`
/// (`owner/repo`), `WEBCRAFT_TEST_FORGEJO_BRANCH` (default `main`) and `WEBCRAFT_TEST_FORGEJO_TOKEN`. It makes a draft and makes it
/// live, so the repository must be one nobody uses. Not run.
#[test]
#[ignore = "needs a throwaway repository on a Forgejo or Gitea server, a token and Nova's go"]
fn a_real_throwaway_repository() {
    let (Ok(base), Ok(repo), Ok(token)) =
        (std::env::var("WEBCRAFT_TEST_FORGEJO_BASE"), std::env::var("WEBCRAFT_TEST_FORGEJO_REPO"), std::env::var("WEBCRAFT_TEST_FORGEJO_TOKEN"))
    else {
        eprintln!("skipped: WEBCRAFT_TEST_FORGEJO_BASE, _REPO and _TOKEN are not set");
        return;
    };
    let (owner, name) = repo.split_once('/').expect("owner/repo");
    let host = HostRef::Forgejo {
        id: "h1".into(),
        base,
        owner: owner.into(),
        repo: name.into(),
        branch: std::env::var("WEBCRAFT_TEST_FORGEJO_BRANCH").unwrap_or_else(|_| "main".into()),
        folder: format!("webcraft-test-{}", std::process::id()),
        gate: false,
        public: None,
    };
    let mut host = FilesHost::open_lazily(fj::open(&host, Secret::new(token)).expect("settings"), Layout::for_remote(true), "h1").expect("host");
    assert!(host.test().expect("test").contains("can be read and written"));
    let one = host.draft(&build("one")).expect("draft");
    host.promote(&one.id).expect("promote");
    assert!(host.versions().expect("versions").iter().any(|v| v.live));
}
