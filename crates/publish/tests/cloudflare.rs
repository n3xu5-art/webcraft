//! The Cloudflare provider against the stand-in server: the calls and bodies it sends, only missing files uploaded on a second
//! draft, errors as sentences, and no secret anywhere it shouldn't be. Nothing here reaches Cloudflare.

mod common;

use common::{ACCOUNT, DONE_JWT, Recorded, StandIn, TOKEN, UPLOAD_JWT, WORKER};
use webcraft_publish::cloudflare::{Cloudflare, Connection, Endpoints, connect};
use webcraft_publish::secrets;
use webcraft_publish::{Approve, DraftBuild, Host, HostRef, Memory, OutFile, Secret, TokenStore};

fn file(path: &str, contents: &str) -> OutFile {
    OutFile { path: path.to_owned(), contents: contents.to_owned() }
}

fn build(word: &str) -> DraftBuild {
    DraftBuild {
        live: vec![file("index.html", &format!("<h1>{word}</h1>")), file("style.css", "h1{color:red}")],
        review: vec![
            file("index.html", &format!("<h1>{word}</h1><script src=\"review/review.js\">")),
            file("review/review.js", "// layer"),
            file("style.css", "h1{color:red}"),
        ],
        ..DraftBuild::default()
    }
}

fn connected(server: &StandIn) -> (Memory, HostRef, Cloudflare) {
    let store = Memory::new();
    let host = connect(
        &store,
        Connection { account: ACCOUNT.into(), worker: WORKER.into(), token: Secret::new(TOKEN), gate: Some(Secret::new("blue-door")) },
    )
    .expect("connect");
    let cf = Cloudflare::open(&host, &store, Endpoints::stand_in(&server.base).expect("stand-in")).expect("open");
    (store, host, cf)
}

fn read_key(store: &Memory, host: &HostRef) -> String {
    store.get(&secrets::handle(host, secrets::READ_KEY)).expect("get").expect("there").expose().to_owned()
}

fn find<'a>(all: &'a [Recorded], method: &str, ends: &str) -> Vec<&'a Recorded> {
    all.iter().filter(|r| r.method == method && r.path().ends_with(ends)).collect()
}

#[test]
fn a_draft_makes_these_calls_in_this_order_and_deploys_nothing() {
    let server = StandIn::start();
    let (store, host, mut cf) = connected(&server);
    let draft = cf.draft(&build("one")).expect("draft");
    let all = server.requests();
    let calls: Vec<String> =
        all.iter().map(|r| format!("{} {}", r.method, r.path().replace(&format!("/client/v4/accounts/{ACCOUNT}"), ""))).collect();
    assert_eq!(
        calls,
        vec![
            "POST /r2/buckets".to_owned(),
            format!("POST /workers/scripts/{WORKER}/assets-upload-session"),
            "POST /workers/assets/upload".to_owned(),
            format!("POST /workers/scripts/{WORKER}/versions"),
            format!("POST /workers/scripts/{WORKER}/subdomain"),
        ],
        "a draft makes no deployment"
    );
    assert!(find(&all, "POST", "/deployments").is_empty());
    assert_eq!(draft.label, "1");
    assert!(draft.url.ends_with("/_draft/"), "{}", draft.url);

    // The bucket body.
    assert_eq!(all[0].json()["name"], "webcraft-chair-co");

    // The manifest: the plain site at /, the review build under /_draft/, each file with a 32-hex hash and its size.
    let manifest = all[1].json()["manifest"].clone();
    let mut paths: Vec<&str> = manifest.as_object().expect("manifest").keys().map(String::as_str).collect();
    paths.sort_unstable();
    assert_eq!(paths, vec!["/_draft/index.html", "/_draft/review/review.js", "/_draft/style.css", "/index.html", "/style.css"]);
    for entry in manifest.as_object().expect("manifest").values() {
        let hash = entry["hash"].as_str().expect("hash");
        assert!(hash.len() == 32 && hash.bytes().all(|b| b.is_ascii_hexdigit()), "{hash}");
        assert!(entry["size"].as_u64().is_some());
    }
    // The files are sent base64 encoded, to the upload address, with the upload token (not the account token).
    assert_eq!(all[2].target, format!("/client/v4/accounts/{ACCOUNT}/workers/assets/upload?base64=true"));
    assert_eq!(all[2].header("authorization"), Some(format!("Bearer {UPLOAD_JWT}").as_str()));
    assert!(all[2].header("content-type").is_some_and(|c| c.starts_with("multipart/form-data; boundary=")));

    // The version: metadata with the completion token and the bindings, and the Worker's module.
    let body = all[3].body_text();
    assert!(all[3].header("content-type").is_some_and(|c| c.starts_with("multipart/form-data")));
    for needle in [
        "name=\"metadata\"",
        "name=\"worker.js\"; filename=\"worker.js\"",
        "\"main_module\":\"worker.js\"",
        &format!("\"jwt\":\"{DONE_JWT}\""),
        "\"html_handling\":\"auto-trailing-slash\"",
        "\"run_worker_first\":[\"/_draft/*\",\"/_webcraft/*\"]",
        "\"type\":\"assets\"",
        "\"bucket_name\":\"webcraft-chair-co\"",
        "\"type\":\"r2_bucket\"",
        "\"type\":\"secret_text\"",
        "\"type\":\"plain_text\"",
        "export default",
    ] {
        assert!(body.contains(needle), "the version upload lacks {needle}");
    }
    assert_eq!(all[4].json(), serde_json::json!({"enabled": true, "previews_enabled": true}));

    // The read key is in the version's secret binding, and nowhere else in this draft.
    let key = read_key(&store, &host);
    assert!(body.contains(&format!("\"text\":\"{key}\"")));
    for r in all.iter().filter(|r| !r.path().ends_with("/versions")) {
        assert!(!r.all_but_authorization().contains(&key), "the read key left in {}", r.target);
        assert_ne!(r.header("authorization"), Some(format!("Bearer {key}").as_str()));
    }
}

#[test]
fn only_missing_files_are_uploaded_on_a_second_draft() {
    let server = StandIn::start();
    let (_store, _host, mut cf) = connected(&server);
    cf.draft(&build("one")).expect("first");
    server.clear();
    cf.draft(&build("one")).expect("same again");
    let all = server.requests();
    assert!(find(&all, "POST", "/assets/upload").is_empty(), "nothing changed, so no file is sent");
    assert_eq!(find(&all, "POST", "/versions").len(), 1);

    server.clear();
    let mut changed = build("two");
    changed.live[1] = file("style.css", "h1{color:red}"); // the same stylesheet
    changed.review[2] = file("style.css", "h1{color:red}");
    cf.draft(&changed).expect("changed");
    let all = server.requests();
    let uploads = find(&all, "POST", "/assets/upload");
    assert_eq!(uploads.len(), 1);
    let text = uploads[0].body_text();
    // Two files changed (index.html at both places); the stylesheet and the script are not sent again.
    assert_eq!(text.matches("Content-Disposition: form-data").count(), 2, "{text}");
}

#[test]
fn promote_and_restore_deploy_a_version_at_one_hundred_percent() {
    let server = StandIn::start();
    let (_store, _host, mut cf) = connected(&server);
    let one = cf.draft(&build("one")).expect("one");
    let two = cf.draft(&build("two")).expect("two");
    assert!(cf.versions().expect("versions").iter().all(|v| !v.live && !v.was_live));
    server.clear();
    cf.promote(&one.id).expect("promote");
    let all = server.requests();
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].path(), format!("/client/v4/accounts/{ACCOUNT}/workers/scripts/{WORKER}/deployments"));
    let body = all[0].json();
    assert_eq!(body["strategy"], "percentage");
    assert_eq!(body["versions"][0]["percentage"], 100);
    assert_eq!(body["versions"][0]["version_id"], one.id.as_str());
    assert!(body["annotations"]["workers/message"].as_str().is_some());

    cf.promote(&two.id).expect("promote two");
    cf.restore(&one.id).expect("restore one");
    let list = cf.versions().expect("versions");
    assert_eq!(list.iter().map(|v| (v.label.as_str(), v.live, v.was_live)).collect::<Vec<_>>(), vec![("2", false, true), ("1", true, true)]);
    assert!(cf.promote("not-a-version").is_err());
    assert!(cf.restore("").is_err());
}

#[test]
fn notes_and_files_are_read_with_the_read_key() {
    let server = StandIn::start();
    let (store, host, mut cf) = connected(&server);
    cf.draft(&build("one")).expect("draft");
    let key = read_key(&store, &host);
    let file_key = "0123456789abcdef0123456789abcdef";
    {
        let mut s = server.state.lock().expect("lock");
        s.notes.push(serde_json::json!({"id": "20261128-aa", "uploaded": "2026-11-28T10:00:00Z", "snapshot": {"format": "webcraft-review-notes"}}));
        s.files.insert(file_key.to_owned(), vec![1, 2, 3]);
    }
    server.clear();
    let notes = cf.notes(Some("2026-11-27T00:00:00Z")).expect("notes");
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].id, "20261128-aa");
    assert_eq!(cf.upload(file_key).expect("file"), vec![1, 2, 3]);
    let all = server.requests();
    let reads: Vec<&Recorded> = all.iter().filter(|r| r.path().starts_with("/_webcraft/")).collect();
    assert_eq!(reads.len(), 2);
    for r in &reads {
        assert_eq!(r.header("authorization"), Some(format!("Bearer {key}").as_str()));
    }
    assert!(reads[0].target.contains("since=2026-11-27T00:00:00Z"));
    // The account token never goes to the Worker's address.
    for r in &reads {
        assert!(!r.all_but_authorization().contains(TOKEN));
        assert_ne!(r.header("authorization"), Some(format!("Bearer {TOKEN}").as_str()));
    }
    // A key that isn't one the Worker gives is refused before any request.
    server.clear();
    assert!(cf.upload("../../etc/passwd").is_err());
    assert!(cf.upload("ABCDEF0123456789abcdef0123456789").is_err());
    assert!(server.requests().is_empty());
    assert!(cf.notes(Some("yesterday; DROP")).is_err());
}

#[test]
fn the_token_is_only_ever_in_authorization_and_never_in_an_error() {
    let server = StandIn::start();
    let (store, host, mut cf) = connected(&server);
    cf.draft(&build("one")).expect("draft");
    let one = cf.versions().expect("v")[0].id.clone();
    cf.promote(&one).expect("promote");
    cf.test().expect("test");
    let key = read_key(&store, &host);
    for r in server.requests() {
        let rest = r.all_but_authorization();
        assert!(!rest.contains(TOKEN), "the token is in {} {}", r.method, r.target);
        assert!(!rest.contains(UPLOAD_JWT) && !rest.contains(DONE_JWT) || r.path().ends_with("/versions"), "a jwt outside the version upload");
        let auth = r.header("authorization").unwrap_or("");
        assert!(auth.is_empty() || auth.starts_with("Bearer "));
        if !r.path().ends_with("/versions") {
            assert!(!rest.contains(&key));
        }
    }

    // A response that echoes the token and the Authorization header back.
    let echo = format!("{{\"success\":false,\"errors\":[{{\"code\":9109,\"message\":\"bad Authorization: Bearer {TOKEN} for {TOKEN}\"}}]}}");
    server.state.lock().expect("lock").force = Some((403, echo));
    let errors = [
        cf.test().expect_err("403").to_string(),
        cf.draft(&build("two")).expect_err("403").to_string(),
        cf.versions().expect_err("403").to_string(),
        cf.promote(&one).expect_err("403").to_string(),
        cf.notes(None).expect_err("403").to_string(),
    ];
    for e in &errors {
        assert!(!e.contains(TOKEN) && !e.contains(&key) && !e.contains("Bearer cf"), "{e}");
        assert!(e.contains("token") || e.contains("Cloudflare"), "{e}");
    }
    assert!(errors[0].contains("Workers Scripts"), "the sentence says what the token needs: {}", errors[0]);
}

#[test]
fn api_errors_become_sentences() {
    let server = StandIn::start();
    let (_store, _host, mut cf) = connected(&server);
    for (status, body, needle) in [
        (429, "{}", "slow down"),
        (500, "<html>boom</html>", "problem of its own"),
        (404, "{\"success\":false,\"errors\":[{\"code\":7003,\"message\":\"Could not route\"}]}", "account id"),
        (418, "not json at all", "refused"),
        (200, "{\"success\":false,\"errors\":[{\"code\":1,\"message\":\"nope\"}]}", "nope"),
    ] {
        server.state.lock().expect("lock").force = Some((status, body.to_owned()));
        let e = cf.versions().expect_err("fails").to_string();
        assert!(e.contains(needle), "{status}: {e}");
        assert!(!e.contains('\n') && e.chars().count() < 700, "{e}");
    }
    // A server that is not there.
    let dead = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        format!("http://127.0.0.1:{}", l.local_addr().expect("addr").port())
    };
    let store = Memory::new();
    let host =
        connect(&store, Connection { account: ACCOUNT.into(), worker: WORKER.into(), token: Secret::new(TOKEN), gate: None }).expect("connect");
    let mut gone = Cloudflare::open(&host, &store, Endpoints::stand_in(&dead).expect("stand-in")).expect("open");
    let e = gone.test().expect_err("no server").to_string();
    assert!(e.starts_with("Couldn't reach Cloudflare"), "{e}");
    assert!(!e.contains(TOKEN));
}

#[test]
fn a_hostile_answer_cannot_steer_the_provider() {
    let server = StandIn::start();
    let (_store, _host, mut cf) = connected(&server);
    // A subdomain that would change the address, a version id that isn't one.
    server.state.lock().expect("lock").force = Some((
        200,
        "{\"success\":true,\"result\":{\"subdomain\":\"evil.example.com/x\",\"items\":[{\"id\":\"../../x\",\"number\":1}],\"deployments\":[]}}"
            .to_owned(),
    ));
    // With the stand-in the address is the stand-in's, but the subdomain is still checked by `test`.
    assert!(cf.test().is_err());
    let versions = cf.versions().expect("versions");
    assert!(versions.is_empty(), "an id that isn't a UUID is dropped");
}

#[test]
fn a_worker_that_does_not_exist_asks_to_be_set_up_and_set_up_makes_a_placeholder() {
    let server = StandIn::start();
    let (_store, _host, mut cf) = connected(&server);
    server.state.lock().expect("lock").worker_exists = false;
    let e = cf.draft(&build("one")).expect_err("no worker");
    assert!(e.needs_set_up(), "{e}");
    assert!(cf.test().expect("test").contains("doesn't exist yet"));
    server.clear();
    cf.set_up().expect("set up");
    let all = server.requests();
    let put = find(&all, "PUT", &format!("/scripts/{WORKER}"));
    assert_eq!(put.len(), 1);
    assert!(put[0].body_text().contains("This site is not published yet."));
    assert!(!put[0].body_text().contains("\"type\":\"assets\""));
    cf.draft(&build("one")).expect("now it works");
}

#[test]
fn the_stand_in_refuses_real_addresses() {
    assert!(Endpoints::stand_in("https://api.cloudflare.com").is_err());
    assert!(Endpoints::stand_in("http://example.com:80").is_err());
    assert!(Endpoints::stand_in("http://127.0.0.1:80/").is_err());
    assert!(Endpoints::stand_in("http://127.0.0.1:8080").is_ok());
}

/// The one check against the real Cloudflare. It needs `WEBCRAFT_CF_ACCOUNT` and `WEBCRAFT_CF_TOKEN` for a throwaway Worker
/// name and Nova's go; nobody runs it without her. It makes a draft and reads the versions, and never makes anything live.
#[test]
#[ignore = "talks to the real Cloudflare: needs WEBCRAFT_CF_ACCOUNT, WEBCRAFT_CF_TOKEN and Nova's go"]
fn real_cloudflare_draft_and_versions() {
    let (Ok(account), Ok(token)) = (std::env::var("WEBCRAFT_CF_ACCOUNT"), std::env::var("WEBCRAFT_CF_TOKEN")) else {
        eprintln!("WEBCRAFT_CF_ACCOUNT and WEBCRAFT_CF_TOKEN are not set");
        return;
    };
    let store = Memory::new();
    let host =
        connect(&store, Connection { account, worker: "webcraft-throwaway-check".into(), token: Secret::new(token), gate: None }).expect("connect");
    let mut cf = Cloudflare::open(&host, &store, Endpoints::cloudflare()).expect("open");
    eprintln!("{}", cf.test().expect("test"));
    let draft = cf.draft(&build("real check")).expect("draft");
    eprintln!("draft {} at {}", draft.label, draft.url);
    eprintln!("{} versions", cf.versions().expect("versions").len());
}

#[test]
fn the_workers_dev_address_is_the_public_address_and_a_hostile_subdomain_gives_none() {
    let server = StandIn::start();
    let (_store, _host, mut cf) = connected(&server);
    let (_other_store, _other_host, mut other) = connected(&server);
    assert_eq!(cf.public_address(), Some(format!("https://{WORKER}.sam.workers.dev/")));
    server.state.lock().expect("lock").force = Some((200, "{\"success\":true,\"result\":{\"subdomain\":\"evil.example.com/x\"}}".to_owned()));
    assert_eq!(other.public_address(), None);
}

#[test]
fn a_local_picture_is_uploaded_with_the_site_and_the_review_copy() {
    let server = StandIn::start();
    let (_store, _host, mut cf) = connected(&server);
    let mut with = build("one");
    with.assets = vec![webcraft_publish::Asset { path: "images/chair.png".to_owned(), bytes: vec![0x89, b'P', 0xff, 0x00] }];
    cf.draft(&with).expect("draft");
    let all = server.requests();
    let session = find(&all, "POST", "/assets-upload-session");
    let body = session[0].body_text();
    assert!(body.contains("\"/images/chair.png\"") && body.contains("\"/_draft/images/chair.png\""), "{body}");
}
