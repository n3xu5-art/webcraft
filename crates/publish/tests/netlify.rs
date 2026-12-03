//! Netlify as a host of its own (WC-16f2), against a stand-in server on this machine (`std::net`, written by the test) that keeps a
//! site's deploys and speaks the file-digest deploy API as its documentation says: the draft as two unpublished deploys, only the
//! files Netlify asks for uploaded, going live by restoring a deploy, putting an earlier one back, the token only in `Authorization`,
//! and a plain sentence for each failure.

mod standin;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use sha1::{Digest as _, Sha1};
use standin::{Req, Resp, Server, serve};
use webcraft_model::HostRef;
use webcraft_publish::cloudflare::Endpoints;
use webcraft_publish::netlify::{self, Netlify};
use webcraft_publish::{Approve, DraftBuild, Host, OutFile, Secret};

const TOKEN: &str = "nfp_netlify-token-0123456789-SECRET";
const SITE_ID: &str = "11111111-2222-3333-4444-555555555555";

#[derive(Clone, Debug, Default)]
struct Deploy {
    title: String,
    state: String,
    created: String,
    published: Option<String>,
    files: BTreeMap<String, String>,
    required: Vec<String>,
    polls: usize,
}

#[derive(Default)]
struct Site {
    deploys: Vec<(String, Deploy)>,
    published: Option<String>,
    /// The file digests Netlify already has.
    known: BTreeSet<String>,
    uploaded: Vec<(String, String)>,
    next: u32,
    /// Every body of a deploy-making call.
    created: Vec<Value>,
}

type Shared = Arc<Mutex<Site>>;

fn sha1(bytes: &[u8]) -> String {
    Sha1::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn deploy_json(id: &str, d: &Deploy, site: &Site) -> Value {
    let required: Vec<&String> = if d.state == "prepared" { d.required.iter().collect() } else { Vec::new() };
    let _ = site;
    json!({"id": id, "site_id": SITE_ID, "title": d.title, "state": d.state, "created_at": d.created, "published_at": d.published,
        "deploy_ssl_url": format!("https://{id}--chair-co.netlify.app"), "required": required})
}

fn netlify_handler(site: Shared) -> impl Fn(&Req) -> Resp + Send + Sync + 'static {
    move |req: &Req| {
        if req.header("authorization") != Some(format!("Bearer {TOKEN}").as_str()) {
            return json_resp(401, &json!({"code": 401, "message": "Access Denied"}));
        }
        let Some(path) = req.path().strip_prefix("/api/v1") else { return json_resp(404, &json!({"message": "Not Found"})) };
        let mut s = site.lock().expect("lock");
        let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
        match (req.method.as_str(), parts.as_slice()) {
            ("GET", ["sites", id]) if *id == "chair-co.netlify.app" || *id == SITE_ID => json_resp(
                200,
                &json!({"id": SITE_ID, "name": "chair-co", "ssl_url": "https://chair-co.netlify.app", "url": "http://chair-co.netlify.app",
                        "published_deploy": s.published.as_ref().map(|p| json!({"id": p}))}),
            ),
            ("GET", ["sites", SITE_ID, "deploys"]) => {
                let list: Vec<Value> = s.deploys.iter().rev().map(|(id, d)| deploy_json(id, d, &s)).collect();
                json_resp(200, &Value::Array(list))
            }
            ("POST", ["sites", SITE_ID, "deploys"]) => {
                let body = req.json();
                assert_eq!(body["draft"], json!(true), "every deploy WebCraft makes is a draft");
                assert_eq!(body["async"], json!(true));
                s.created.push(body.clone());
                s.next += 1;
                let id = format!("d{:023x}", s.next);
                let files: BTreeMap<String, String> =
                    body["files"].as_object().expect("files").iter().map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_owned())).collect();
                let required: Vec<String> = files.values().filter(|d| !s.known.contains(*d)).cloned().collect::<BTreeSet<_>>().into_iter().collect();
                let title = req.param("title").map(|t| decode(&t)).unwrap_or_default();
                let n = s.next;
                s.deploys.push((
                    id.clone(),
                    Deploy { title, state: "preparing".into(), created: format!("2026-11-30T12:00:{n:02}Z"), files, required, ..Deploy::default() },
                ));
                json_resp(200, &json!({"id": id, "state": "preparing"}))
            }
            ("GET", ["sites", SITE_ID, "deploys", id]) | ("GET", ["deploys", id]) => {
                let site_state = &mut *s;
                let Some((_, d)) = site_state.deploys.iter_mut().find(|(i, _)| i == id) else {
                    return json_resp(404, &json!({"message": "Not Found"}));
                };
                d.polls += 1;
                // preparing for one look, then prepared (with what it needs), then ready once everything asked for is up.
                if d.state == "preparing" && d.polls > 1 {
                    d.state = "prepared".into();
                }
                if d.state == "prepared" && d.required.iter().all(|r| site_state.uploaded.iter().any(|(_, sha)| sha == r)) && d.polls > 3 {
                    d.state = "ready".into();
                }
                let d = d.clone();
                json_resp(200, &deploy_json(id, &d, &s))
            }
            ("PUT", ["deploys", id, "files", rest @ ..]) => {
                assert_eq!(req.header("content-type"), Some("application/octet-stream"));
                let name = format!("/{}", rest.iter().map(|p| decode(p)).collect::<Vec<_>>().join("/"));
                let sha = sha1(&req.body);
                let Some((_, d)) = s.deploys.iter().find(|(i, _)| i == id) else { return json_resp(404, &json!({"message": "Not Found"})) };
                if d.files.get(&name) != Some(&sha) || !d.required.contains(&sha) {
                    return json_resp(422, &json!({"message": "that file isn't one this deploy asked for"}));
                }
                s.known.insert(sha.clone());
                s.uploaded.push(((*id).to_owned(), sha.clone()));
                json_resp(200, &json!({"id": sha, "path": name, "sha": sha}))
            }
            ("POST", ["sites", SITE_ID, "deploys", id, "restore"]) => {
                let Some(position) = s.deploys.iter().position(|(i, _)| i == id) else { return json_resp(404, &json!({"message": "Not Found"})) };
                if s.deploys[position].1.state != "ready" && s.deploys[position].1.state != "current" {
                    return json_resp(422, &json!({"message": "deploy is not ready"}));
                }
                s.deploys[position].1.published = Some(format!("2026-11-30T13:00:{:02}Z", s.next));
                s.published = Some((*id).to_owned());
                json_resp(201, &json!({"id": id, "state": "current"}))
            }
            _ => json_resp(404, &json!({"message": "Not Found"})),
        }
    }
}

fn json_resp(status: u16, value: &Value) -> Resp {
    Resp { status, headers: vec![("Content-Type".into(), "application/json".into())], body: value.to_string().into_bytes() }
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(v) = text.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(v);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn host_ref() -> HostRef {
    HostRef::Netlify { id: "h1".into(), site: "chair-co".into(), gate: false, public: None }
}

fn host(server: &Server) -> Netlify {
    netlify::open(&host_ref(), Secret::new(TOKEN), Some(&Endpoints::stand_in(&server.base).expect("stand-in"))).expect("open")
}

fn file(path: &str, contents: &str) -> OutFile {
    OutFile { path: path.to_owned(), contents: contents.to_owned() }
}

fn build(word: &str) -> DraftBuild {
    DraftBuild {
        live: vec![file("index.html", &format!("<h1>{word}</h1>")), file("style.css", "body{}"), file("about/index.html", "<p>about</p>")],
        review: vec![
            file("index.html", &format!("<h1>{word}</h1><script>review</script>")),
            file("style.css", "body{}"),
            file("about/index.html", "<p>about</p>"),
        ],
        ..DraftBuild::default()
    }
}

fn pair() -> (Shared, Server) {
    let site: Shared = Arc::default();
    let server = serve(netlify_handler(site.clone()));
    (site, server)
}

#[test]
fn a_draft_is_two_unpublished_deploys_and_only_what_netlify_asks_for_is_uploaded() {
    let (site, server) = pair();
    let mut netlify = host(&server);
    let draft = netlify.draft(&build("one")).expect("draft");
    let s = site.lock().expect("lock");
    assert_eq!(s.deploys.len(), 2, "the review copy and the plain copy");
    assert_eq!(s.published, None, "a draft changes nothing that is live");
    let titles: Vec<&str> = s.deploys.iter().map(|(_, d)| d.title.as_str()).collect();
    assert_eq!(titles, ["WebCraft draft 1 review", "WebCraft draft 1"]);
    // The draft's id is the plain copy; its address is the review copy's own.
    assert_eq!(draft.id, s.deploys[1].0);
    assert_eq!(draft.label, "1");
    assert_eq!(draft.url, format!("https://{}--chair-co.netlify.app", s.deploys[0].0));
    // Digests are SHA-1 of the bytes, under "/path".
    let body = &s.created[1];
    assert_eq!(body["files"]["/index.html"], json!(sha1(b"<h1>one</h1>")));
    assert_eq!(body["files"]["/about/index.html"], json!(sha1(b"<p>about</p>")));
    // Each distinct file is uploaded once: style.css and about/index.html are the same in both copies.
    let mut uploaded: Vec<&String> = s.uploaded.iter().map(|(_, sha)| sha).collect();
    uploaded.sort();
    let mut wanted = [sha1(b"<h1>one</h1>"), sha1(b"<h1>one</h1><script>review</script>"), sha1(b"body{}"), sha1(b"<p>about</p>")];
    wanted.sort();
    assert_eq!(uploaded, wanted.iter().collect::<Vec<_>>());
    // A second draft of the same site uploads only what changed.
    drop(s);
    netlify.draft(&build("two")).expect("draft two");
    let s = site.lock().expect("lock");
    let second: Vec<&String> = s.uploaded.iter().skip(4).map(|(_, sha)| sha).collect();
    assert_eq!(second.len(), 2, "only the two index pages are new: {second:?}");
    assert_eq!(s.deploys[3].1.title, "WebCraft draft 2");
}

#[test]
fn the_status_page_of_a_netlify_draft_says_which_draft_it_is() {
    let (site, server) = pair();
    let mut netlify = host(&server);
    let mut with_status = build("one");
    with_status.review.push(file("review/status.html", "<p>This is a draft, made 3 December 2026.</p>"));
    netlify.draft(&with_status).expect("draft");
    netlify.draft(&with_status).expect("draft two");
    let s = site.lock().expect("lock");
    let sent: Vec<&String> = s.uploaded.iter().map(|(_, sha)| sha).collect();
    assert!(sent.contains(&&sha1(b"<p>This is draft 1, made 3 December 2026.</p>")), "{sent:?}");
    assert!(sent.contains(&&sha1(b"<p>This is draft 2, made 3 December 2026.</p>")), "{sent:?}");
    assert!(!sent.contains(&&sha1(b"<p>This is a draft, made 3 December 2026.</p>")), "the unnumbered page is never sent");
}

#[test]
fn going_live_restores_the_plain_deploy_and_putting_back_restores_an_earlier_one() {
    let (site, server) = pair();
    let mut netlify = host(&server);
    let one = netlify.draft(&build("one")).expect("draft");
    let two = netlify.draft(&build("two")).expect("draft");
    let versions = netlify.versions().expect("versions");
    assert_eq!(versions.iter().map(|v| (v.label.as_str(), v.live, v.was_live)).collect::<Vec<_>>(), [("2", false, false), ("1", false, false)]);
    netlify.promote(&one.id).expect("promote");
    assert_eq!(site.lock().expect("lock").published.as_deref(), Some(one.id.as_str()));
    netlify.promote(&two.id).expect("promote two");
    let versions = netlify.versions().expect("versions");
    assert_eq!(versions.iter().map(|v| (v.label.as_str(), v.live, v.was_live)).collect::<Vec<_>>(), [("2", true, true), ("1", false, true)]);
    netlify.restore(&one.id).expect("put back");
    assert_eq!(site.lock().expect("lock").published.as_deref(), Some(one.id.as_str()));
    assert!(netlify.versions().expect("versions").iter().any(|v| v.label == "1" && v.live));
    // The restore calls were POSTs to /restore of the plain deploys and nothing else changed what is live.
    let restores: Vec<String> =
        server.seen().iter().filter(|r| r.method == "POST" && r.path().ends_with("/restore")).map(|r| r.path().to_owned()).collect();
    assert_eq!(restores.len(), 3);
    assert!(restores[0].ends_with(&format!("/deploys/{}/restore", one.id)));
}

#[test]
fn only_a_plain_draft_can_go_live_and_only_a_deploy_that_was_live_can_be_put_back() {
    let (site, server) = pair();
    let mut netlify = host(&server);
    let draft = netlify.draft(&build("one")).expect("draft");
    let review_id = site.lock().expect("lock").deploys[0].0.clone();
    let err = netlify.promote(&review_id).expect_err("the review copy never goes live");
    assert!(err.sentence().contains("isn't a draft WebCraft made"), "{err}");
    let err = netlify.restore(&draft.id).expect_err("never live");
    assert!(err.sentence().contains("never live"), "{err}");
    for bad in ["../x", "a b", "", "x/y", &"d".repeat(70)] {
        assert!(netlify.promote(bad).is_err() && netlify.restore(bad).is_err(), "{bad:?}");
    }
    assert!(server.seen().iter().all(|r| !r.path().ends_with("/restore")), "nothing was restored");
    assert_eq!(site.lock().expect("lock").published, None);
}

#[test]
fn an_older_deploy_that_was_live_is_a_version_too() {
    let (site, server) = pair();
    {
        let mut s = site.lock().expect("lock");
        s.deploys.push((
            "old0000000000000000000001".into(),
            Deploy {
                title: "From the CLI".into(),
                state: "ready".into(),
                created: "2026-01-02T00:00:00Z".into(),
                published: Some("2026-01-02T00:01:00Z".into()),
                ..Deploy::default()
            },
        ));
        s.published = Some("old0000000000000000000001".into());
    }
    let mut netlify = host(&server);
    let versions = netlify.versions().expect("versions");
    assert_eq!(versions.len(), 1);
    assert!(versions[0].live && versions[0].was_live && versions[0].label.starts_with("Netlify deploy of 2026-01-02"));
    // And it can be put back after something else went live.
    let d = netlify.draft(&build("one")).expect("draft");
    netlify.promote(&d.id).expect("promote");
    netlify.restore("old0000000000000000000001").expect("put back");
    assert_eq!(site.lock().expect("lock").published.as_deref(), Some("old0000000000000000000001"));
}

#[test]
fn testing_reads_and_makes_no_deploy() {
    let (site, server) = pair();
    let said = host(&server).test().expect("test");
    assert!(said.contains("chair-co") && said.contains("replaces everything on the site"), "{said}");
    assert!(server.seen().iter().all(|r| r.method == "GET"));
    assert!(site.lock().expect("lock").deploys.is_empty());
    let caps = host(&server).capabilities();
    assert!(caps.draft && caps.promote && caps.versions && caps.restore && !caps.notes);
    assert!(host(&server).notes(None).expect("notes").is_empty());
    assert!(host(&server).upload("k").is_err());
}

#[test]
fn the_token_is_in_authorization_only_and_a_bare_name_gets_netlify_app() {
    let (_site, server) = pair();
    let mut netlify = host(&server);
    let d = netlify.draft(&build("one")).expect("draft");
    netlify.promote(&d.id).expect("promote");
    let seen = server.seen();
    assert!(seen.len() > 10);
    assert_eq!(seen[0].path(), "/api/v1/sites/chair-co.netlify.app");
    for req in &seen {
        assert_eq!(req.header("authorization"), Some(format!("Bearer {TOKEN}").as_str()));
        assert!(!req.everything().replace(&format!("Bearer {TOKEN}"), "").contains(TOKEN), "{} {}", req.method, req.target);
    }
}

type Case<'a> = (u16, Vec<(&'a str, &'a str)>, &'a str);

#[test]
fn each_failure_has_a_plain_sentence_and_no_secret() {
    let echo = format!("{{\"message\": \"nope {TOKEN} Bearer {TOKEN}\"}}");
    let cases: [Case; 8] = [
        (401, vec![], "didn't accept the token"),
        (403, vec![], "may not be allowed"),
        (404, vec![], "site or deploy may not exist, or the token can't see it"),
        (409, vec![], "something changed"),
        (422, vec![], "wouldn't accept what WebCraft sent"),
        (429, vec![("retry-after", "45")], "3 deploys a minute and 100 a day"),
        (429, vec![("x-ratelimit-reset", "1900000000")], "slow down"),
        (500, vec![], "problem of its own"),
    ];
    for (status, headers, wants) in cases {
        let body = echo.clone();
        let server = serve(move |_| Resp {
            status,
            headers: headers.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect(),
            body: body.clone().into_bytes(),
        });
        let err = host(&server).test().expect_err("refused");
        assert!(err.sentence().contains(wants), "{status}: {err}");
        assert!(!err.sentence().contains(TOKEN), "{status}: {err}");
    }
    // A deploy that ends in an error says what Netlify said, redacted.
    let site: Shared = Arc::default();
    let inner = netlify_handler(site);
    let failing = serve(move |req: &Req| {
        if req.method == "GET" && req.path().contains("/deploys/d") {
            return json_resp(200, &json!({"id": "d1", "state": "error", "error_message": format!("bad {TOKEN}")}));
        }
        inner(req)
    });
    let err = host(&failing).draft(&build("one")).expect_err("error state");
    assert!(err.sentence().contains("Netlify couldn't finish the deploy") && !err.sentence().contains(TOKEN), "{err}");
}

#[test]
fn files_netlify_cannot_take_and_hostile_answers_are_refused_before_or_after() {
    let (_site, server) = pair();
    let mut netlify = host(&server);
    for bad in ["a#b.html", "a?b.html", "../x.html", "a%20b.html", "/abs.html"] {
        let mut b = build("one");
        b.live.push(file(bad, "x"));
        assert!(netlify.draft(&b).is_err(), "{bad}");
    }
    assert!(server.seen().is_empty() || server.seen().iter().all(|r| r.method == "GET"), "nothing was deployed");
    // A deploy id from the server that isn't an id.
    let server = serve(|req: &Req| {
        if req.path().ends_with("/deploys") && req.method == "POST" {
            return json_resp(200, &json!({"id": "../../x"}));
        }
        if req.path().starts_with("/api/v1/sites/") && !req.path().contains("/deploys") {
            return json_resp(200, &json!({"id": SITE_ID, "name": "chair-co"}));
        }
        json_resp(200, &json!([]))
    });
    assert!(host(&server).draft(&build("one")).is_err());
    // A site id that isn't one.
    let server = serve(|_| json_resp(200, &json!({"id": "../../x"})));
    assert!(host(&server).test().is_err());
    // A redirect is not followed.
    let other = serve(|_| Resp::new(200, "elsewhere"));
    let target = format!("{}/x", other.base);
    let redirecting = serve(move |_| Resp { status: 307, headers: vec![("Location".into(), target.clone())], body: Vec::new() });
    assert!(host(&redirecting).test().is_err());
    assert!(other.seen().is_empty());
    let hosts = [
        HostRef::Netlify { id: "h".into(), site: "a b".into(), gate: false, public: None },
        HostRef::Netlify { id: "h".into(), site: "-x".into(), gate: false, public: None },
    ];
    for h in hosts {
        assert!(netlify::open(&h, Secret::new(TOKEN), None).is_err());
    }
}

/// Against a throwaway Netlify site. It needs a personal access token and Nova's go: set `WEBCRAFT_TEST_NETLIFY_SITE` (a site id or
/// name) and `WEBCRAFT_TEST_NETLIFY_TOKEN`. It makes a draft, makes it live and puts it back, so the site must be one nobody uses.
/// Not run.
#[test]
#[ignore = "needs a throwaway Netlify site, a token and Nova's go"]
fn a_real_throwaway_site() {
    let (Ok(site), Ok(token)) = (std::env::var("WEBCRAFT_TEST_NETLIFY_SITE"), std::env::var("WEBCRAFT_TEST_NETLIFY_TOKEN")) else {
        eprintln!("skipped: WEBCRAFT_TEST_NETLIFY_SITE and WEBCRAFT_TEST_NETLIFY_TOKEN are not set");
        return;
    };
    let mut netlify =
        netlify::open(&HostRef::Netlify { id: "h1".into(), site, gate: false, public: None }, Secret::new(token), None).expect("settings");
    netlify.test().expect("test");
    let one = netlify.draft(&build("one")).expect("draft");
    netlify.promote(&one.id).expect("promote");
    assert!(netlify.versions().expect("versions").iter().any(|v| v.live));
}

#[test]
fn the_site_url_netlify_reports_is_the_public_address_and_connecting_keeps_it() {
    let (_site, server) = pair();
    // The address comes from the site record the deploy API already returns: the secure one first.
    assert_eq!(host(&server).public_address().as_deref(), Some("https://chair-co.netlify.app"));
    let setup = webcraft_publish::Setup::Netlify { site: "chair-co".into(), token: Secret::new(TOKEN), gate: None };
    let store = webcraft_publish::Memory::default();
    let reply =
        webcraft_publish::perform(webcraft_publish::Request::Connect { setup }, &store, Some(Endpoints::stand_in(&server.base).expect("stand-in")));
    let webcraft_publish::Reply::Connected { host, .. } = reply else { panic!("connected") };
    assert_eq!(host.public(), Some("https://chair-co.netlify.app"));
    assert!(webcraft_model::host_ref_ok(&host).is_ok());
}

#[test]
fn an_address_netlify_reports_that_carries_a_login_is_not_used() {
    let server = serve(|req: &Req| {
        if req.header("authorization") != Some(format!("Bearer {TOKEN}").as_str()) {
            return json_resp(401, &json!({"message": "Access Denied"}));
        }
        json_resp(200, &json!({"id": SITE_ID, "name": "chair-co", "ssl_url": "https://user:pass@evil.example/", "url": "javascript:alert(1)"}))
    });
    assert_eq!(host(&server).public_address(), None);
}

#[test]
fn a_local_picture_is_in_both_deploys_and_uploaded_once_as_bytes() {
    let (site, server) = pair();
    let mut netlify = host(&server);
    let bytes = vec![0x89, b'P', 0xff, 0x00, 0x80];
    let mut with = build("one");
    with.assets = vec![webcraft_publish::Asset { path: "images/chair.png".to_owned(), bytes: bytes.clone() }];
    netlify.draft(&with).expect("draft");
    let s = site.lock().expect("lock");
    for created in &s.created {
        assert_eq!(created["files"]["/images/chair.png"], json!(sha1(&bytes)), "in the review deploy and the plain deploy");
    }
    assert_eq!(s.uploaded.iter().filter(|(_, sha)| *sha == sha1(&bytes)).count(), 1, "the same bytes are sent once");
}
