//! GitHub as a git branch (WC-16f2), against a stand-in server on this machine (`std::net`, written by the test) that keeps a git
//! repository in memory and speaks the REST git data API as its documentation says: the calls and their order, one commit for a
//! batch, a refused non-fast-forward (and no force, ever), a README and a `CNAME` kept, the token only in `Authorization`, and a
//! plain sentence for each failure.

mod gitrepo;
mod standin;

use gitrepo::{Repo, TOKEN, github};
use standin::{Req, Resp, Server, serve};
use webcraft_model::HostRef;
use webcraft_publish::cloudflare::Endpoints;
use webcraft_publish::files::{FilesHost, Layout};
use webcraft_publish::git::GitStore;
use webcraft_publish::github::{self as gh, GitHub};
use webcraft_publish::store::Store;
use webcraft_publish::{Approve, DraftBuild, Host, OutFile, Secret};

fn host_ref(folder: &str) -> HostRef {
    HostRef::GitHub {
        id: "h1".into(),
        owner: "doug".into(),
        repo: "site".into(),
        branch: "main".into(),
        folder: folder.into(),
        gate: false,
        public: None,
    }
}

fn store(server: &Server, folder: &str) -> GitStore<GitHub> {
    gh::open(&host_ref(folder), Secret::new(TOKEN), Some(&Endpoints::stand_in(&server.base).expect("stand-in"))).expect("open")
}

fn files_host(server: &Server, folder: &str) -> FilesHost<GitStore<GitHub>> {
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

/// The calls a server saw, as `METHOD kind`.
fn calls(server: &Server) -> Vec<String> {
    server
        .seen()
        .iter()
        .map(|r| {
            let path = r.path().strip_prefix("/repos/doug/site").unwrap_or(r.path());
            let kind = match path.split('/').nth(2) {
                Some("ref") => "ref".to_owned(),
                Some("refs") => format!("refs/{}", path.rsplit('/').next().unwrap_or("")),
                Some(other) => other.to_owned(),
                None => "repo".to_owned(),
            };
            format!("{} {kind}", r.method)
        })
        .collect()
}

fn pair() -> (gitrepo::Shared, Server) {
    let repo = Repo::with_readme("main");
    let server = serve(github(repo.clone(), "doug", "site"));
    (repo, server)
}

#[test]
fn a_batch_is_one_commit_made_with_the_documented_calls_in_order() {
    let (repo, server) = pair();
    let mut s = store(&server, "");
    s.note("WebCraft: draft 3");
    s.put_many(&[("a.html".into(), b"<p>a</p>".to_vec()), ("b/c.html".into(), b"<p>c</p>".to_vec())]).expect("put");
    assert_eq!(calls(&server), ["GET ref", "GET commits", "GET trees", "POST blobs", "POST blobs", "POST trees", "POST commits", "PATCH refs/main"]);
    let repo = repo.lock().expect("lock");
    assert_eq!(repo.messages(), ["WebCraft: draft 3"], "one commit, with the message WebCraft wrote");
    assert_eq!(repo.read("a.html").as_deref(), Some("<p>a</p>"));
    assert_eq!(repo.read("b/c.html").as_deref(), Some("<p>c</p>"));
    assert_eq!(repo.read("README.md").as_deref(), Some("# my site\n"));
    assert_eq!(repo.forces, [false], "the branch is moved without force");
}

#[test]
fn a_batch_of_deletes_is_one_commit_and_a_batch_that_changes_nothing_is_none() {
    let (repo, server) = pair();
    let mut s = store(&server, "");
    s.put_many(&[("a.html".into(), b"a".to_vec()), ("b.html".into(), b"b".to_vec()), ("c.html".into(), b"c".to_vec())]).expect("put");
    assert_eq!(repo.lock().expect("lock").messages().len(), 1);
    s.note("WebCraft: tidy");
    s.delete_many(&["a.html".into(), "b.html".into(), "never-there.html".into()]).expect("delete");
    {
        let repo = repo.lock().expect("lock");
        assert_eq!(repo.messages(), ["WebCraft: update", "WebCraft: tidy"]);
        assert!(repo.read("a.html").is_none() && repo.read("b.html").is_none() && repo.read("c.html").is_some());
    }
    // The same bytes again, and a delete of nothing that is there: no blob, no commit.
    server.requests.lock().expect("lock").clear();
    s.put_many(&[("c.html".into(), b"c".to_vec())]).expect("same");
    s.delete_many(&["gone.html".into()]).expect("nothing");
    assert!(calls(&server).iter().all(|c| c.starts_with("GET")), "{:?}", calls(&server));
    assert_eq!(repo.lock().expect("lock").messages().len(), 2);
}

#[test]
fn reads_use_the_branch_as_it_is_now() {
    let (repo, server) = pair();
    let mut s = store(&server, "");
    s.put("x.html", b"one").expect("put");
    assert_eq!(s.get("x.html").expect("get"), Some(b"one".to_vec()));
    repo.lock().expect("lock").other_push("x.html", b"two");
    assert_eq!(s.get("x.html").expect("get"), Some(b"two".to_vec()), "someone else's change is seen at once");
    assert_eq!(s.get("nothing.html").expect("get"), None);
    let listed: Vec<String> = s.list("").expect("list").into_iter().map(|l| l.path).collect();
    assert_eq!(listed, ["CNAME", "README.md", "x.html"]);
    assert!(s.exists("x.html").expect("exists") && !s.exists("y.html").expect("exists"));
    assert_eq!(s.get_many(&["README.md".into(), "x.html".into()]).expect("many").len(), 2);
}

#[test]
fn a_branch_that_moved_is_refused_with_a_sentence_and_read_again_never_forced() {
    let (repo, server) = pair();
    let mut s = store(&server, "");
    // Someone else pushes while WebCraft is making its commit.
    repo.lock().expect("lock").race = Some(gitrepo::Race { at: 1, path: "theirs.html".into(), bytes: b"theirs".to_vec() });
    let err = s.put("mine.html", b"mine").expect_err("moved");
    assert!(err.sentence().contains("Someone else added to the branch main") && err.sentence().contains("changed nothing"), "{err}");
    {
        let repo = repo.lock().expect("lock");
        assert!(repo.read("theirs.html").is_some() && repo.read("mine.html").is_none(), "their work is there; WebCraft's was not forced over it");
        assert!(repo.forces.iter().all(|f| !f), "no force, ever: {:?}", repo.forces);
    }
    // The next attempt reads the branch again (the ref is read at once) and then goes through, on top of theirs.
    server.requests.lock().expect("lock").clear();
    s.put("mine.html", b"mine").expect("again");
    assert_eq!(calls(&server).first().map(String::as_str), Some("GET ref"));
    let repo = repo.lock().expect("lock");
    assert!(repo.read("theirs.html").is_some() && repo.read("mine.html").is_some());
    assert!(repo.forces.iter().all(|f| !f));
}

#[test]
fn a_readme_a_cname_and_other_files_are_kept_through_draft_and_going_live() {
    let (repo, server) = pair();
    repo.lock().expect("lock").other_push("docs/guide.md", b"theirs");
    let mut host = files_host(&server, "");
    let draft = host.draft(&build("one")).expect("draft");
    assert_eq!((draft.id.as_str(), draft.label.as_str()), ("1", "1"));
    assert!(draft.url.contains("doug/site") && draft.url.contains("_webcraft/drafts/1-"), "{}", draft.url);
    host.promote(&draft.id).expect("promote");
    let two = host.draft(&build("two")).expect("draft two");
    host.promote(&two.id).expect("promote two");
    host.restore("1").expect("put back");
    let repo = repo.lock().expect("lock");
    assert_eq!(repo.read("index.html").as_deref(), Some("<h1>one</h1>"), "version one is live again, the plain site");
    assert_eq!(repo.read("README.md").as_deref(), Some("# my site\n"));
    assert_eq!(repo.read("CNAME").as_deref(), Some("example.test\n"));
    assert_eq!(repo.read("docs/guide.md").as_deref(), Some("theirs"));
    let files = repo.files();
    assert!(files.contains_key("_webcraft/versions.json") && files.contains_key("_webcraft/.webcraft-host"), "{:?}", files.keys());
    assert!(files.keys().any(|k| k.starts_with("_webcraft/drafts/1-") && k.ends_with("/index.html")));
    assert!(!files.get("index.html").is_some_and(|b| String::from_utf8_lossy(b).contains("review")), "the review layer is never live");
    assert!(repo.messages().iter().all(|m| m.starts_with("WebCraft: ")), "{:?}", repo.messages());
    assert!(repo.messages().contains(&"WebCraft: make draft 1 live".to_owned()), "{:?}", repo.messages());
    assert!(repo.forces.iter().all(|f| !f));
}

#[test]
fn a_site_in_a_folder_stays_in_it_and_a_file_that_is_not_webcrafts_is_never_replaced() {
    let (repo, server) = pair();
    repo.lock().expect("lock").other_push("docs/index.html", b"someone's own page");
    let mut host = files_host(&server, "docs");
    let draft = host.draft(&build("one")).expect("draft");
    let err = host.promote(&draft.id).expect_err("their index.html");
    assert!(err.sentence().contains("didn't publish") && err.sentence().contains("index.html"), "{err}");
    assert_eq!(repo.lock().expect("lock").read("docs/index.html").as_deref(), Some("someone's own page"));
    // Without the collision it goes live inside the folder, and nothing outside it is touched.
    let (repo, server) = pair();
    let mut host = files_host(&server, "docs");
    let draft = host.draft(&build("one")).expect("draft");
    host.promote(&draft.id).expect("promote");
    let repo = repo.lock().expect("lock");
    assert_eq!(repo.read("docs/index.html").as_deref(), Some("<h1>one</h1>"));
    assert!(repo.read("index.html").is_none() && repo.files().keys().all(|k| k == "README.md" || k == "CNAME" || k.starts_with("docs/")));
}

#[test]
fn testing_reads_and_commits_nothing_and_connecting_commits_nothing_until_the_first_draft() {
    let (repo, server) = pair();
    let mut host = files_host(&server, "");
    let said = host.test().expect("test");
    assert!(said.contains("doug/site") && said.contains("main") && said.contains("can be read and written") && said.contains("0 drafts"), "{said}");
    assert!(server.seen().iter().all(|r| r.method == "GET"), "{:?}", calls(&server));
    assert_eq!(repo.lock().expect("lock").commits.len(), 1);
    // The first draft writes the marker, once.
    host.draft(&build("one")).expect("draft");
    assert!(repo.lock().expect("lock").read("_webcraft/.webcraft-host").is_some_and(|m| m.trim() == "h1"));
    // Opened again, the marker must be this host's.
    FilesHost::open_lazily(store(&server, ""), Layout::for_remote(true), "h1").expect("same host");
    let other = FilesHost::open_lazily(store(&server, ""), Layout::for_remote(true), "someone-else");
    assert!(other.is_err());
    // A repository that has a _webcraft folder of its own and no marker is not adopted.
    let (repo, server) = pair();
    repo.lock().expect("lock").other_push("_webcraft/theirs.txt", b"x");
    assert!(FilesHost::open_lazily(store(&server, ""), Layout::for_remote(true), "h1").is_err());
}

#[test]
fn a_token_with_no_write_permission_or_an_archived_repository_is_said_plainly() {
    let repo = Repo::with_readme("main");
    let inner = github(repo, "doug", "site");
    let server = serve(move |req: &Req| {
        if req.path() == "/repos/doug/site" {
            return gitrepo::json_resp(200, &serde_json::json!({"permissions": {"push": false, "pull": true}, "private": true, "archived": false}));
        }
        inner(req)
    });
    let err = files_host(&server, "").test().expect_err("read only");
    assert!(err.sentence().contains("can read doug/site but not write") && err.sentence().contains("Contents set to Read and write"), "{err}");
    let inner = github(Repo::with_readme("main"), "doug", "site");
    let server = serve(move |req: &Req| {
        if req.path() == "/repos/doug/site" {
            return gitrepo::json_resp(200, &serde_json::json!({"permissions": {"push": true}, "archived": true}));
        }
        inner(req)
    });
    assert!(files_host(&server, "").test().expect_err("archived").sentence().contains("archived"));
}

type Case<'a> = (u16, Vec<(&'a str, &'a str)>, &'a str);

fn answering(status: u16, headers: Vec<(&'static str, &'static str)>, body: String) -> Server {
    serve(move |_| Resp { status, headers: headers.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect(), body: body.clone().into_bytes() })
}

#[test]
fn each_failure_has_a_plain_sentence_and_no_secret() {
    let echo = format!("{{\"message\": \"nope {TOKEN} Bearer {TOKEN}\"}}");
    let cases: [Case; 10] = [
        (401, vec![], "didn't accept the token"),
        (403, vec![], "may not be allowed"),
        (404, vec![], "can't see it"),
        (409, vec![], "something changed"),
        (422, vec![], "wouldn't accept what WebCraft sent"),
        (429, vec![("retry-after", "30")], "Wait 30 seconds"),
        (403, vec![("x-ratelimit-remaining", "0"), ("x-ratelimit-reset", "1900000000")], "slow down"),
        (403, vec![("retry-after", "60")], "slow down"),
        (502, vec![], "problem of its own"),
        (301, vec![], "has moved"),
    ];
    for (status, headers, wants) in cases {
        let server = answering(status, headers, echo.clone());
        let err = store(&server, "").get("a.html").expect_err("refused");
        assert!(err.sentence().contains(wants), "{status}: {err}");
        assert!(!err.sentence().contains(TOKEN), "{status}: the token is not in {err}");
    }
    let err = store(&answering(401, vec![], "{}".into()), "").get("a.html").expect_err("401");
    assert!(err.sentence().contains("Contents set to Read and write") && err.sentence().contains("this one repository"), "{err}");
    let err = store(&answering(404, vec![], "{}".into()), "").get("a.html").expect_err("404");
    assert!(err.sentence().contains("repository, branch or file may not exist, or the token can't see it"), "{err}");
}

#[test]
fn the_token_is_in_authorization_only_and_a_redirect_is_not_followed() {
    let (_repo, server) = pair();
    let mut host = files_host(&server, "");
    let d = host.draft(&build("one")).expect("draft");
    host.promote(&d.id).expect("promote");
    let seen = server.seen();
    assert!(seen.len() > 20);
    for req in &seen {
        assert_eq!(req.header("authorization"), Some(format!("Bearer {TOKEN}").as_str()));
        let rest = req.everything().replace(&format!("Bearer {TOKEN}"), "");
        assert!(!rest.contains(TOKEN), "the token is somewhere besides Authorization: {}", rest.lines().next().unwrap_or(""));
        assert_eq!(req.header("x-github-api-version"), Some(webcraft_publish::github::API_VERSION));
    }
    // A redirect carries nothing anywhere else.
    let other = serve(|_| Resp::new(200, "elsewhere"));
    let target = format!("{}/x", other.base);
    let redirecting = serve(move |_| Resp { status: 307, headers: vec![("Location".into(), target.clone())], body: Vec::new() });
    assert!(store(&redirecting, "").get("a.html").is_err());
    assert!(other.seen().is_empty());
    // A server that isn't there: the sentence says so and not the token.
    let closed = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        l.local_addr().expect("addr").port()
    };
    let gone = gh::open(&host_ref(""), Secret::new(TOKEN), Some(&Endpoints::stand_in(&format!("http://127.0.0.1:{closed}")).expect("stand-in")))
        .expect("open");
    let err = {
        let mut gone = gone;
        gone.get("a.html").expect_err("refused")
    };
    assert!(err.sentence().starts_with("Couldn't reach the server while reading the branch"), "{err}");
    assert!(!err.sentence().contains(TOKEN));
}

#[test]
fn what_a_hostile_server_sends_is_refused_or_ignored() {
    let truncated = serve({
        let repo = Repo::with_readme("main");
        let inner = github(repo, "doug", "site");
        move |req: &Req| {
            if req.path().contains("/git/trees/") {
                return gitrepo::json_resp(200, &serde_json::json!({"truncated": true, "tree": []}));
            }
            inner(req)
        }
    });
    assert!(store(&truncated, "").list("").expect_err("truncated").sentence().contains("too many files"));
    // A ref that isn't a commit id, and a tree with names WebCraft could never have written.
    let bad_ref = serve(|_| gitrepo::json_resp(200, &serde_json::json!({"object": {"type": "commit", "sha": "../../etc"}})));
    assert!(store(&bad_ref, "").list("").is_err());
    let odd = serve({
        let repo = Repo::with_readme("main");
        let inner = github(repo, "doug", "site");
        move |req: &Req| {
            if req.path().contains("/git/trees/") {
                let sha = format!("{:040x}", 9);
                return gitrepo::json_resp(
                    200,
                    &serde_json::json!({"truncated": false, "tree": [
                        {"path": "../escape.html", "mode": "100644", "type": "blob", "sha": sha},
                        {"path": "a\\b.html", "mode": "100644", "type": "blob", "sha": sha},
                        {"path": "ok.html", "mode": "100644", "type": "blob", "sha": sha, "size": 3},
                        {"path": "link", "mode": "120000", "type": "blob", "sha": sha, "size": 3},
                        {"path": "sub", "mode": "160000", "type": "commit", "sha": sha},
                        {"path": "bad-sha.html", "mode": "100644", "type": "blob", "sha": "zz"}
                    ]}),
                );
            }
            inner(req)
        }
    });
    let mut s = store(&odd, "");
    let listed = s.list("").expect("list");
    let names: Vec<(&str, bool)> = listed.iter().map(|l| (l.path.as_str(), l.link)).collect();
    assert_eq!(names, [("link", true), ("ok.html", false), ("sub", true)]);
    assert!(s.get("link").expect_err("link").sentence().contains("link"));
    // A file that claims to be too large is not fetched; a blob that isn't base64 is refused.
    let big = serve({
        let repo = Repo::with_readme("main");
        let inner = github(repo, "doug", "site");
        move |req: &Req| {
            if req.path().contains("/git/blobs/") {
                return gitrepo::json_resp(200, &serde_json::json!({"encoding": "base64", "size": 999_999_999u64, "content": "AAAA"}));
            }
            inner(req)
        }
    });
    assert!(store(&big, "").get("README.md").is_err());
    let junk = serve({
        let repo = Repo::with_readme("main");
        let inner = github(repo, "doug", "site");
        move |req: &Req| {
            if req.path().contains("/git/blobs/") {
                return gitrepo::json_resp(200, &serde_json::json!({"encoding": "base64", "size": 3, "content": "!!!not base64!!!"}));
            }
            inner(req)
        }
    });
    assert!(store(&junk, "").get("README.md").is_err());
    // A path git keeps for itself, a path that isn't WebCraft's, and a huge file are refused before anything is sent.
    let (_repo, server) = pair();
    let mut s = store(&server, "");
    for bad in [".git/config", "a/.GIT/x", "../up.html", "/abs.html"] {
        assert!(s.put(bad, b"x").is_err(), "{bad}");
    }
    let huge = vec![0u8; usize::try_from(webcraft_publish::store::MAX_FILE_BYTES).unwrap_or(0) + 1];
    assert!(s.put("huge.bin", &huge).is_err());
    assert!(server.seen().is_empty());
}

/// Against a throwaway repository on GitHub. It needs a fine-grained token (Contents: Read and write on that one repository) and
/// Nova's go: set `WEBCRAFT_TEST_GITHUB_REPO` (`owner/repo`), `WEBCRAFT_TEST_GITHUB_BRANCH` (default `main`) and
/// `WEBCRAFT_TEST_GITHUB_TOKEN`. It makes a draft and makes it live, so the repository must be one nobody uses. Not run.
#[test]
#[ignore = "needs a throwaway GitHub repository, a token and Nova's go"]
fn a_real_throwaway_repository() {
    let (Ok(repo), Ok(token)) = (std::env::var("WEBCRAFT_TEST_GITHUB_REPO"), std::env::var("WEBCRAFT_TEST_GITHUB_TOKEN")) else {
        eprintln!("skipped: WEBCRAFT_TEST_GITHUB_REPO and WEBCRAFT_TEST_GITHUB_TOKEN are not set");
        return;
    };
    let (owner, name) = repo.split_once('/').expect("owner/repo");
    let host = HostRef::GitHub {
        id: "h1".into(),
        owner: owner.into(),
        repo: name.into(),
        branch: std::env::var("WEBCRAFT_TEST_GITHUB_BRANCH").unwrap_or_else(|_| "main".into()),
        folder: format!("webcraft-test-{}", std::process::id()),
        gate: false,
        public: None,
    };
    let store = gh::open(&host, Secret::new(token), None).expect("settings");
    let mut host = FilesHost::open_lazily(store, Layout::for_remote(true), "h1").expect("host");
    assert!(host.test().expect("test").contains("can be read and written"));
    let one = host.draft(&build("one")).expect("draft");
    host.promote(&one.id).expect("promote");
    assert!(host.versions().expect("versions").iter().any(|v| v.live));
}
