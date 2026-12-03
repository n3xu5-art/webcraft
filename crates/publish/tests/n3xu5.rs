//! n3xu5 member sites as a host (WC-16g), against a stand-in n3xu5 on this machine (`std::net`, written by the test) that speaks
//! discovery, the token endpoint and the routes of MEMBER-SITES §5.1 as n3xu5-rs builds them (`crates/web/src/apps/sites.rs`).
//!
//! The sign-in tests act as the browser: they are handed the authorize address (and never open a real one), and answer on the
//! loopback listener the way n3xu5's redirect would.

mod n3xu5_server;
mod standin;

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use standin::{Req, Resp, Server, serve};
use webcraft_model::HostRef;
use webcraft_publish::cloudflare::Endpoints;
use webcraft_publish::{
    Approve, Decision, DraftBuild, Host, Memory, OutFile, Outcome, Reply, Request, Secret, Setup, TokenStore, n3xu5, perform, secrets,
};

use n3xu5_server::*;

fn host(server: &Server) -> n3xu5::N3xu5 {
    n3xu5::open(&host_ref(server), Secret::new(TOKEN)).expect("open")
}

fn file(path: &str, text: &str) -> OutFile {
    OutFile { path: path.to_owned(), contents: text.to_owned() }
}

fn build() -> DraftBuild {
    DraftBuild {
        live: vec![file("index.html", "<h1>Chairs</h1>"), file("style.css", "h1{}"), file("shared.png", "PNG")],
        review: vec![
            file("index.html", "<h1>Chairs</h1><p data-review>"),
            file("style.css", "h1{}"),
            file("shared.png", "PNG"),
            file("review/notes.js", "x"),
        ],
        ..DraftBuild::default()
    }
}

// ---- the sign-in --------------------------------------------------------------------------------------------------------------

/// Sends one raw request to the loopback listener, as a browser would, and gives back the status line and body.
fn browse(addr: &str, target: &str, host: &str) -> (String, String) {
    let mut stream = TcpStream::connect(addr).expect("connect");
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
    write!(stream, "GET {target} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n").expect("write");
    let mut text = String::new();
    let _ = stream.read_to_string(&mut text);
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    (head.lines().next().unwrap_or_default().to_owned(), body.to_owned())
}

type Said = Arc<Mutex<Vec<String>>>;

/// A browser that is given the authorize address and answers like n3xu5's redirect: `script` is given the callback's address
/// (`127.0.0.1:port`), the `state`, and the whole authorize address, and runs on a thread.
fn browser(script: impl Fn(&str, &str, &url::Url) + Send + Sync + 'static) -> impl Fn(&str) -> Result<(), String> + Send + Sync + 'static {
    let script = Arc::new(script);
    move |address: &str| {
        let url = url::Url::parse(address).map_err(|e| e.to_string())?;
        let q: BTreeMap<String, String> = url.query_pairs().map(|(k, v)| (k.into_owned(), v.into_owned())).collect();
        let redirect = url::Url::parse(&q["redirect_uri"]).map_err(|e| e.to_string())?;
        let addr = format!("{}:{}", redirect.host_str().unwrap_or_default(), redirect.port().unwrap_or(0));
        let (state, script) = (q["state"].clone(), script.clone());
        std::thread::spawn(move || script(&addr, &state, &url));
        Ok(())
    }
}

fn connect(server: &Server, open: impl Fn(&str) -> Result<(), String> + Send + Sync + 'static, wait: Duration, store: &Memory) -> Reply {
    let endpoints = Endpoints::stand_in(&server.base).expect("stand-in").with_browser(open).with_sign_in_wait(wait);
    perform(Request::Connect { setup: Setup::N3xu5 { issuer: server.base.clone(), api: server.base.clone() } }, store, Some(endpoints))
}

#[test]
fn signing_in_asks_for_the_picker_redeems_with_the_verifier_and_keeps_the_token_for_one_site() {
    let (w, server) = pair();
    w.lock().expect("lock").scope = "openid site:7".into();
    let seen: Said = Arc::default();
    let seen2 = seen.clone();
    let store = Memory::new();
    let open = browser(move |addr, state, url| {
        let q: BTreeMap<String, String> = url.query_pairs().map(|(k, v)| (k.into_owned(), v.into_owned())).collect();
        let mut s = seen2.lock().expect("seen");
        s.push(q["response_type"].clone());
        s.push(q["client_id"].clone());
        s.push(q["scope"].clone());
        s.push(q["code_challenge_method"].clone());
        s.push(q["code_challenge"].clone());
        s.push(q["redirect_uri"].clone());
        s.push(url.path().to_owned());
        drop(s);
        let (status, body) = browse(addr, &format!("/callback?code=the-code&state={state}"), addr);
        seen2.lock().expect("seen").push(format!("{status}|{body}"));
    });
    let reply = connect(&server, open, Duration::from_secs(20), &store);
    let Reply::Connected { host, said } = reply else { panic!("not connected") };
    let HostRef::N3xu5 { site, name, issuer, api, .. } = &host else { panic!("not n3xu5") };
    assert_eq!((*site, name.as_str(), issuer, api), (SITE, "Chair Co", &server.base, &server.base));
    assert!(said.contains("Chair Co"), "{said}");
    // The member site's own address, as n3xu5 reports it, is kept as the host's public address.
    assert_eq!(host.public(), Some("https://chair.doug.n3xu5.art/"));
    std::thread::sleep(Duration::from_millis(200));
    let s = seen.lock().expect("seen").clone();
    assert_eq!(&s[..4], ["code", "webcraft", "openid site:pick", "S256"], "{s:?}");
    assert!(s[5].starts_with("http://127.0.0.1:") && s[5].ends_with("/callback"), "the IP literal, never localhost: {}", s[5]);
    assert_eq!(s[6], "/oidc/authorize");
    assert!(s[7].starts_with("HTTP/1.1 200") && s[7].contains("You can close this tab and go back to WebCraft"), "{}", s[7]);
    // The code was redeemed with the verifier and no secret.
    let forms = w.lock().expect("lock").forms.clone();
    assert_eq!(forms.len(), 1);
    let f = &forms[0];
    assert_eq!((f["grant_type"].as_str(), f["code"].as_str(), f["client_id"].as_str()), ("authorization_code", "the-code", "webcraft"));
    assert_eq!(f["redirect_uri"], s[5]);
    assert_eq!(b64url(&Sha256::digest(f["code_verifier"].as_bytes())), s[4], "the verifier is the challenge's");
    assert!(!f.contains_key("client_secret"));
    // The token and its end are in the keychain under the handles the brief names, and nowhere in the site file's host.
    let token = store.get(&secrets::handle(&host, secrets::TOKEN)).expect("get").expect("token");
    assert_eq!(token.expose(), TOKEN);
    assert_eq!(secrets::handle(&host, secrets::TOKEN), format!("webcraft-host:{}:n3xu5:token", host.id()));
    let until: u64 = store.get(&secrets::handle(&host, secrets::EXPIRES)).expect("get").expect("expires").expose().parse().expect("number");
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).expect("clock").as_secs();
    assert!(until > now + 3000 && until <= now + 3601, "an hour from now");
    assert!(!serde_json::to_string(&host).expect("json").contains(TOKEN));
    // Later requests carry the token only in Authorization.
    for r in server.seen().iter().filter(|r| r.path().starts_with("/api/")) {
        assert_eq!(r.header("authorization"), Some(format!("Bearer {TOKEN}").as_str()));
    }
}

#[test]
fn a_wrong_state_a_wrong_path_and_a_wrong_host_are_refused_and_the_wait_goes_on() {
    let (_w, server) = pair();
    let seen: Said = Arc::default();
    let seen2 = seen.clone();
    let store = Memory::new();
    let open = browser(move |addr, state, _| {
        let mut said = seen2.lock().expect("seen");
        said.push(browse(addr, "/callback?code=evil&state=not-the-state", addr).0);
        said.push(browse(addr, &format!("/elsewhere?code=evil&state={state}"), addr).0);
        said.push(browse(addr, &format!("/callback?code=evil&state={state}"), "evil.example").0);
        said.push(browse(addr, "/callback?code=evil", addr).0);
        said.push(browse(addr, &format!("/callback?code=the-code&state={state}"), addr).0);
    });
    let reply = connect(&server, open, Duration::from_secs(20), &store);
    assert!(matches!(reply, Reply::Connected { .. }));
    let s = seen.lock().expect("seen").clone();
    assert!(s[0].contains("400") && s[1].contains("404") && s[2].contains("400") && s[3].contains("400") && s[4].contains("200"), "{s:?}");
}

#[test]
fn nothing_comes_back_in_time_and_the_sign_in_says_so_in_a_sentence() {
    let (_w, server) = pair();
    let store = Memory::new();
    let started = std::time::Instant::now();
    let Reply::Failed(e) = connect(&server, |_| Ok(()), Duration::from_millis(300), &store) else { panic!("should fail") };
    assert!(e.sentence().contains("within five minutes"), "{e}");
    assert!(started.elapsed() < Duration::from_secs(10));
    assert!(store.get("webcraft-host:x").unwrap_or(None).is_none());
}

#[test]
fn n3xu5_saying_no_and_a_refused_code_are_sentences_without_the_code() {
    let (_w, server) = pair();
    let store = Memory::new();
    let open = browser(|addr, state, _| {
        let _ = browse(addr, &format!("/callback?error=access_denied&error_description=Not+allowed&state={state}"), addr);
    });
    let Reply::Failed(e) = connect(&server, open, Duration::from_secs(20), &store) else { panic!("should fail") };
    assert!(e.sentence().contains("didn't sign you in") && e.sentence().contains("Not allowed"), "{e}");
    let open = browser(|addr, state, _| {
        let _ = browse(addr, &format!("/callback?code=bad-code&state={state}"), addr);
    });
    let Reply::Failed(e) = connect(&server, open, Duration::from_secs(20), &store) else { panic!("should fail") };
    assert!(e.sentence().contains("wouldn't finish signing you in") && !e.sentence().contains("bad-code"), "{e}");
}

#[test]
fn a_token_for_no_site_or_two_is_refused_and_a_browser_that_cannot_open_is_a_sentence() {
    let (w, server) = pair();
    let store = Memory::new();
    for scope in ["openid", "openid site:pick", "openid site:3 site:4", "openid site:0"] {
        w.lock().expect("lock").scope = scope.into();
        let open = browser(|addr, state, _| {
            let _ = browse(addr, &format!("/callback?code=c&state={state}"), addr);
        });
        let Reply::Failed(e) = connect(&server, open, Duration::from_secs(20), &store) else { panic!("{scope}") };
        assert!(e.sentence().contains("didn't say which site"), "{scope}: {e}");
    }
    let Reply::Failed(e) = connect(&server, |_| Err("WebCraft couldn't open your browser.".to_owned()), Duration::from_secs(1), &store) else {
        panic!("no browser")
    };
    assert!(e.sentence().contains("couldn't open your browser"), "{e}");
}

#[test]
fn endpoints_off_the_issuers_origin_and_unsafe_addresses_are_refused_before_anyone_is_sent_anywhere() {
    let other = serve(|_| {
        json_resp(200, &json!({"authorization_endpoint": "https://evil.example/authorize", "token_endpoint": "https://evil.example/token"}))
    });
    let store = Memory::new();
    let opened: Said = Arc::default();
    let opened2 = opened.clone();
    let endpoints = Endpoints::stand_in(&other.base).expect("stand-in").with_browser(move |u| {
        opened2.lock().expect("o").push(u.to_owned());
        Ok(())
    });
    let Reply::Failed(e) =
        perform(Request::Connect { setup: Setup::N3xu5 { issuer: other.base.clone(), api: other.base.clone() } }, &store, Some(endpoints.clone()))
    else {
        panic!("should fail")
    };
    assert!(e.sentence().contains("isn't on the sign-in server itself"), "{e}");
    assert!(opened.lock().expect("o").is_empty());
    for (issuer, api) in [
        ("http://sso.n3xu5.art", "https://n3xu5.art"),
        ("https://sso.n3xu5.art", "http://n3xu5.art"),
        ("http://localhost:1", "https://n3xu5.art"),
        ("https://sso.n3xu5.art/x", "https://n3xu5.art"),
    ] {
        let Reply::Failed(e) =
            perform(Request::Connect { setup: Setup::N3xu5 { issuer: issuer.into(), api: api.into() } }, &store, Some(endpoints.clone()))
        else {
            panic!("{issuer} {api}")
        };
        assert!(e.sentence().contains("address"), "{issuer} {api}: {e}");
    }
    assert!(opened.lock().expect("o").is_empty());
}

#[test]
fn signing_in_again_takes_a_token_for_the_same_site_only() {
    let (w, server) = pair();
    let store = Memory::new();
    let h = host_ref(&server);
    let open = || {
        browser(|addr, state, url| {
            assert!(url.query().is_some_and(|q| q.contains("site%3A7") || q.contains("site:7")), "asks for that site: {url}");
            let _ = browse(addr, &format!("/callback?code=c&state={state}"), addr);
        })
    };
    let endpoints = Endpoints::stand_in(&server.base).expect("stand-in").with_browser(open()).with_sign_in_wait(Duration::from_secs(20));
    let Reply::SignedIn(said) = perform(Request::SignIn { host: h.clone() }, &store, Some(endpoints.clone())) else { panic!("signed in") };
    assert!(said.contains("Chair Co"), "{said}");
    assert!(n3xu5::token(&store, &h).is_ok());
    w.lock().expect("lock").scope = "openid site:8".into();
    let Reply::Failed(e) = perform(Request::SignIn { host: h }, &store, Some(endpoints)) else { panic!("different site") };
    assert!(e.sentence().contains("different site"), "{e}");
}

// ---- the token, read from the keychain, never from a browser ----------------------------------------------------------------------

#[test]
fn an_ended_or_missing_sign_in_is_a_sentence_and_opens_nothing() {
    let (_w, server) = pair();
    let h = host_ref(&server);
    let store = Memory::new();
    let e = n3xu5::token(&store, &h).expect_err("no token");
    assert_eq!(e.sentence(), "Your n3xu5 sign-in has ended. Sign in again from WebCraft's window.");
    assert!(e.needs_sign_in());
    secrets::put(&store, &h, secrets::TOKEN, &Secret::new(TOKEN)).expect("put");
    assert!(n3xu5::token(&store, &h).is_err(), "a token with no end isn't used");
    secrets::put(&store, &h, secrets::EXPIRES, &Secret::new("1000")).expect("put");
    assert!(n3xu5::token(&store, &h).is_err(), "an ended token isn't used");
    let soon = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).expect("clock").as_secs() + 10;
    secrets::put(&store, &h, secrets::EXPIRES, &Secret::new(soon.to_string())).expect("put");
    assert!(n3xu5::token(&store, &h).is_err(), "one about to end isn't used");
    let later = soon + 3600;
    secrets::put(&store, &h, secrets::EXPIRES, &Secret::new(later.to_string())).expect("put");
    assert_eq!(n3xu5::token(&store, &h).expect("fine").expose(), TOKEN);
    // Opening for reading, as the command line does, with an ended token: a sentence, and no request at all.
    secrets::put(&store, &h, secrets::EXPIRES, &Secret::new("1000")).expect("put");
    let Err(e) = webcraft_publish::open_for_reading(&h, &store, None) else { panic!("should refuse") };
    assert!(e.sentence().contains("Sign in again from WebCraft's window"));
    assert!(server.seen().is_empty());
    // Disconnecting removes both.
    secrets::forget(&store, &h).expect("forget");
    assert!(store.get(&secrets::handle(&h, secrets::TOKEN)).expect("get").is_none());
    assert!(store.get(&secrets::handle(&h, secrets::EXPIRES)).expect("get").is_none());
}

// ---- the host -----------------------------------------------------------------------------------------------------------------

#[test]
fn a_draft_posts_both_layers_uploads_only_the_missing_blobs_once_and_gives_the_link() {
    let (w, server) = pair();
    // The site already holds the stylesheet.
    w.lock().expect("lock").blobs.insert(sha(b"h1{}"));
    let mut n = host(&server);
    let draft = n.draft(&build()).expect("draft");
    assert_eq!((draft.id.as_str(), draft.label.as_str()), ("41", "41"));
    assert_eq!(draft.url, "https://abcdefghijklmnopqrstuvwxyz.drafts.n3xu5.art/");
    let world = w.lock().expect("lock");
    let body = &world.drafts[0];
    let paths =
        |layer: &str| -> Vec<String> { body[layer].as_array().expect("array").iter().map(|f| f["path"].as_str().expect("p").to_owned()).collect() };
    assert_eq!(paths("files"), ["index.html", "style.css", "shared.png"]);
    assert_eq!(paths("review"), ["index.html", "style.css", "shared.png", "review/notes.js"]);
    assert_eq!(body["files"][0]["sha256"], sha(b"<h1>Chairs</h1>"));
    assert_eq!(body["files"][0]["size"], 15);
    // Missing: the two index pages, the picture (in both layers: once) and the review script; not the stylesheet.
    let mut expected = vec![sha(b"<h1>Chairs</h1>"), sha(b"<h1>Chairs</h1><p data-review>"), sha(b"PNG"), sha(b"x")];
    expected.sort();
    let mut got = world.puts.clone();
    got.sort();
    assert_eq!(got, expected);
    assert_eq!(world.finished, [41]);
    assert_eq!(world.live, None, "a draft changes nothing that is live");
    assert!(world.golive.is_empty());
    drop(world);
    for r in server.seen() {
        assert_eq!(r.header("authorization"), Some(format!("Bearer {TOKEN}").as_str()), "{}", r.target);
        assert!(!r.target.contains(TOKEN) && !r.body_text().contains(TOKEN));
    }
}

#[test]
fn the_review_layer_sends_its_notes_and_pictures_to_the_drafts_own_host() {
    let (_w, server) = pair();
    let addresses = host(&server).addresses();
    assert_eq!(addresses.notes.as_deref(), Some("/_n3xu5/notes"));
    assert_eq!(addresses.uploads.as_deref(), Some("/_n3xu5/uploads"));
    let caps = host(&server).capabilities();
    assert!(caps.draft && caps.promote && caps.versions && caps.restore && caps.notes);
    assert_eq!(webcraft_publish::capabilities_of(&host_ref(&server)), caps);
}

#[test]
fn going_live_is_asked_for_and_changes_nothing_and_the_page_is_built_from_the_connected_address() {
    let (w, server) = pair();
    let mut n = host(&server);
    let out = n.promote("41").expect("asked");
    let Outcome::Asked { approve, request } = out else { panic!("must only ask") };
    assert_eq!((approve.as_str(), request.as_str()), (format!("{}/sites/{SITE}/approve/100", server.base).as_str(), "100"));
    let world = w.lock().expect("lock");
    assert_eq!(world.golive, [(100, 41)]);
    assert_eq!(world.live, None, "nothing is live");
    assert_eq!(world.puts.len(), 0);
    drop(world);
    // Putting back asks the same way.
    assert!(matches!(n.restore("39").expect("asked"), Outcome::Asked { request, .. } if request == "101"));
    // The path n3xu5 names must be this site's approval page: anything else is refused, and the host chooses nothing.
    for named in
        ["https://evil.example/anything", "https://n3xu5.art/sites/8/approve/102", "https://n3xu5.art/sites/7/approve/999", "javascript:alert(1)", ""]
    {
        w.lock().expect("lock").approve = Some(named.to_owned());
        let e = n.promote("41").expect_err("refused");
        assert!(e.sentence().contains("doesn't recognise"), "{named}: {e}");
    }
    // A version that isn't a number never leaves WebCraft.
    for bad in ["../x", "", "4 1", "0", "-1"] {
        assert!(n.promote(bad).is_err() && n.restore(bad).is_err() && n.decision(bad).is_err(), "{bad:?}");
    }
    let posts = server.seen().iter().filter(|r| r.method == "POST" && r.path().ends_with("/golive")).count();
    assert_eq!(posts, 2 + 5, "only the good ones and the five whose answer was refused");
}

#[test]
fn the_check_reads_each_state_in_words() {
    let (w, server) = pair();
    let mut n = host(&server);
    let Outcome::Asked { request, .. } = n.promote("41").expect("asked") else { panic!("ask") };
    for (state, wanted) in [
        ("pending", Decision::Pending),
        ("approved", Decision::Approved),
        ("declined", Decision::Declined),
        ("superseded", Decision::Superseded),
        ("expired", Decision::Expired),
    ] {
        w.lock().expect("lock").states.insert(100, state.to_owned());
        assert_eq!(n.decision(&request).expect("state"), wanted, "{state}");
    }
    w.lock().expect("lock").states.insert(100, format!("weird {TOKEN}"));
    let e = n.decision(&request).expect_err("unknown");
    assert!(!e.sentence().contains(TOKEN), "{e}");
    // The check only reads.
    assert!(server.seen().iter().filter(|r| r.path().contains("/golive/")).all(|r| r.method == "GET"));
}

fn version(id: u64, kind: &str, state: &str, live_from: Option<i64>) -> Value {
    json!({"version": id, "kind": kind, "state": state, "label": format!("L{id}"), "made_by": "doug", "made_at": 1_700_000_000i64 + id as i64, "files": 3, "bytes": 30, "live_from": live_from, "live_until": null})
}

#[test]
fn versions_are_paged_and_say_what_is_live_and_what_was() {
    let (w, server) = pair();
    w.lock().expect("lock").versions = vec![
        version(9, "draft", "draft", None),
        version(8, "draft", "open", None),
        version(7, "live", "draft", Some(1_700_000_100)),
        version(6, "draft", "closed", None),
        version(5, "past", "draft", Some(1_600_000_000)),
    ];
    let list = host(&server).versions().expect("versions");
    let ids: Vec<&str> = list.iter().map(|v| v.id.as_str()).collect();
    assert_eq!(ids, ["9", "7", "5"], "unfinished and closed drafts aren't offered");
    assert!(!list[0].live && !list[0].was_live);
    assert!(list[1].live && list[1].was_live);
    assert!(!list[2].live && list[2].was_live);
    assert_eq!(list[2].when, "2020-09-13T12:26:40Z");
    let pages: Vec<String> = server.seen().iter().filter(|r| r.path().ends_with("/versions")).map(|r| r.target.clone()).collect();
    assert_eq!(pages.len(), 3, "{pages:?}");
    assert!(pages[1].ends_with("before=8") && pages[2].ends_with("before=6"), "{pages:?}");
}

#[test]
fn notes_are_paged_and_cut_by_time_and_an_upload_comes_by_its_key() {
    let (w, server) = pair();
    w.lock().expect("lock").notes = (1..=5u64)
        .map(|id| json!({"id": id, "version": 41, "received_at": 1_000 + id as i64 * 100, "done_at": null, "body": {"format": "webcraft-review-notes", "version": 1, "n": id}}))
        .collect();
    let all = host(&server).notes(None).expect("notes");
    assert_eq!(all.iter().map(|n| n.id.as_str()).collect::<Vec<_>>(), ["1", "2", "3", "4", "5"]);
    assert!(all[0].json.contains("webcraft-review-notes"));
    let later = host(&server).notes(Some("1970-01-01T00:16:40Z")).expect("since 1000");
    assert_eq!(later.len(), 5);
    let later = host(&server).notes(Some("1970-01-01T00:23:20Z")).expect("since 1400");
    assert_eq!(later.iter().map(|n| n.id.as_str()).collect::<Vec<_>>(), ["5"]);
    let sinces: Vec<String> = server.seen().iter().filter(|r| r.path().ends_with("/notes")).take(3).map(|r| r.target.clone()).collect();
    assert!(sinces[0].ends_with("since=0") && sinces[1].ends_with("since=2") && sinces[2].ends_with("since=4"), "{sinces:?}");
    assert_eq!(host(&server).upload("k1").expect("upload"), b"PICTURE");
    assert!(host(&server).upload("nope").is_err());
    for bad in ["../x", "a/b", "", "a b", &"k".repeat(200)] {
        assert!(host(&server).upload(bad).is_err(), "{bad:?}");
    }
    assert!(server.seen().iter().all(|r| !r.target.contains("..")));
}

#[test]
fn testing_says_the_name_the_address_the_role_and_the_quota_and_an_editor_what_it_may_do() {
    let (w, server) = pair();
    let said = host(&server).test().expect("test");
    assert!(
        said.contains("Chair Co") && said.contains("https://chair.doug.n3xu5.art/") && said.contains("an owner") && said.contains("500 MB"),
        "{said}"
    );
    assert!(!said.contains("ask an owner"));
    w.lock().expect("lock").role = "editor";
    let said = host(&server).test().expect("test");
    assert!(said.contains("an editor") && said.contains("You can make drafts and ask an owner to make them live."), "{said}");
    assert!(server.seen().iter().all(|r| r.method == "GET"), "testing reads");
}

type Case<'a> = (u16, Vec<(&'a str, &'a str)>, &'a str);

#[test]
fn each_failure_is_its_sentence_and_no_secret_is_in_any() {
    let echo = format!("{{\"error\": \"nope {TOKEN} Bearer {TOKEN}\"}}");
    let cases: [Case; 9] = [
        (401, vec![], "Your n3xu5 sign-in has ended. Sign in again from WebCraft's window."),
        (403, vec![], "nope [hidden]"),
        (413, vec![], "500 MB of storage is left"),
        (451, vec![], "n3xu5 is holding this site. Nothing can be changed until that's resolved."),
        (429, vec![("retry-after", "45")], "Wait 45 seconds"),
        (429, vec![], "Wait a minute"),
        (404, vec![], "isn't there"),
        (400, vec![], "wouldn't accept what WebCraft sent"),
        (500, vec![], "problem of its own"),
    ];
    for (status, headers, wants) in cases {
        let body = echo.clone();
        let (w, ok) = pair();
        let _ = w;
        // The site is read first (so the quota is known), then the next request is the one that fails.
        let calls = Arc::new(Mutex::new(0u32));
        let inner = {
            let base = Arc::new(Mutex::new(ok.base.clone()));
            handler(world(), base)
        };
        let server = serve(move |req: &Req| {
            let mut n = calls.lock().expect("calls");
            *n += 1;
            if req.method == "GET" && req.path() == format!("/api/sites/{SITE}") {
                return inner(req);
            }
            Resp { status, headers: headers.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect(), body: body.clone().into_bytes() }
        });
        let mut n = host(&server);
        n.info().expect("info first, for the quota");
        let e = n.draft(&build()).expect_err("refused");
        let sentence = e.sentence();
        assert!(sentence.contains(wants), "{status}: {sentence}");
        assert!(!sentence.contains(TOKEN), "{status}: {sentence}");
        assert_eq!(e.needs_sign_in(), status == 401);
    }
    // A 413 says the quota left even when n3xu5 only says "quota exceeded" in a 400.
    let server = serve(|req: &Req| {
        if req.method == "POST" {
            return json_resp(413, &json!({"error": "quota exceeded"}));
        }
        json_resp(200, &json!({"id": SITE, "name": "Chair Co", "role": "owner", "quota": {"left": 1500}, "limits": {}}))
    });
    let mut n = host(&server);
    let e = n.draft(&build()).expect_err("quota");
    assert!(e.sentence().contains("1.5 KB of storage is left"), "{e}");
}

#[test]
fn a_path_n3xu5_refuses_is_said_with_the_path_it_named() {
    let server = serve(|req: &Req| {
        if req.method == "POST" {
            return json_resp(400, &json!({"error": "This file type isn't allowed: notes.exe"}));
        }
        json_resp(200, &json!({"id": SITE, "name": "Chair Co", "role": "owner", "quota": {"left": 5}, "limits": {}}))
    });
    let e = host(&server).draft(&build()).expect_err("refused");
    assert!(e.sentence().contains("notes.exe"), "{e}");
}

#[test]
fn limits_are_the_lower_of_webcrafts_and_n3xu5s_and_checked_before_anything_is_sent() {
    let (w, server) = pair();
    w.lock().expect("lock").max_file_bytes = 10;
    let mut n = host(&server);
    let e = n.draft(&build()).expect_err("too large for this site");
    assert!(e.sentence().contains("index.html") && e.sentence().contains("n3xu5 takes files of at most"), "{e}");
    assert!(server.seen().iter().all(|r| r.method == "GET"), "nothing but the look at the site");
    w.lock().expect("lock").max_file_bytes = 25_000_000;
    for bad in ["../x.html", "/abs.html", "a\\b.html", "_n3xu5/notes", "_n3xu5", ""] {
        let mut b = build();
        b.live.push(file(bad, "x"));
        assert!(n.draft(&b).is_err(), "{bad:?}");
    }
    assert!(server.seen().iter().all(|r| r.method == "GET"));
    let big = vec![file("x.html", "x"); 2_001];
    let e = n.draft(&DraftBuild { live: big, review: vec![], ..DraftBuild::default() }).expect_err("too many");
    assert!(e.sentence().contains("2001 files"), "{e}");
}

#[test]
fn hostile_answers_are_refused() {
    let server = serve(|req: &Req| match (req.method.as_str(), req.path()) {
        ("GET", p) if p == format!("/api/sites/{SITE}") => json_resp(200, &json!({"id": SITE, "name": "x", "role": "owner", "limits": {}})),
        ("POST", p) if p.ends_with("/drafts") => {
            json_resp(200, &json!({"version": 3, "missing": ["../../etc/passwd", "not-a-hash", sha(b"unknown")]}))
        }
        ("POST", p) if p.ends_with("/finish") => json_resp(200, &json!({"url": "javascript:alert(1)"})),
        _ => json_resp(200, &json!({})),
    });
    let e = host(&server).draft(&build()).expect_err("bad link");
    assert!(e.sentence().contains("no link WebCraft can use"), "{e}");
    assert!(server.seen().iter().all(|r| r.method != "PUT"), "no blob WebCraft didn't list is sent");
    // An answer about another site.
    let server = serve(|_| json_resp(200, &json!({"id": 99, "name": "x"})));
    assert!(host(&server).test().is_err());
}

#[test]
fn a_draft_link_with_a_space_or_control_character_is_refused() {
    for url in ["https://a.drafts.n3xu5.art/ x", "https://a.drafts.n3xu5.art/\u{1}", "ftp://x/"] {
        let url = url.to_owned();
        let server = serve(move |req: &Req| match (req.method.as_str(), req.path()) {
            ("POST", p) if p.ends_with("/drafts") => json_resp(200, &json!({"version": 3, "missing": []})),
            ("POST", p) if p.ends_with("/finish") => json_resp(200, &json!({"url": url})),
            _ => json_resp(200, &json!({"id": SITE, "name": "x", "role": "owner", "limits": {}})),
        });
        assert!(host(&server).draft(&build()).is_err());
    }
}

#[test]
fn the_host_can_be_opened_only_for_what_it_names() {
    let h = HostRef::Folder { id: "f".into(), path: "/x".into(), gate: false, live_at_top: false, public: None };
    assert!(n3xu5::open(&h, Secret::new("t")).is_err());
    let bad = HostRef::N3xu5 {
        id: "a".into(),
        issuer: "http://n3xu5.art".into(),
        api: "https://n3xu5.art".into(),
        site: 1,
        name: String::new(),
        public: None,
    };
    assert!(n3xu5::open(&bad, Secret::new("t")).is_err());
}

#[test]
fn a_message_that_mentions_the_quota_does_not_turn_another_status_into_full_storage() {
    for (status, wants) in [
        (451, "n3xu5 is holding this site."),
        (429, "slow down"),
        (404, "isn't there"),
        (400, "wouldn't accept what WebCraft sent"),
        (409, "something changed"),
        (418, "storage is full"),
    ] {
        let server = serve(move |req: &Req| {
            if req.method == "POST" {
                return json_resp(status, &json!({"error": "your quota is mentioned here"}));
            }
            json_resp(200, &json!({"id": SITE, "name": "Chair Co", "role": "owner", "quota": {"left": 5}, "limits": {}}))
        });
        let e = host(&server).draft(&build()).expect_err("refused");
        assert!(e.sentence().contains(wants), "{status}: {e}");
        if status != 418 {
            assert!(!e.sentence().contains("storage is full"), "{status}: {e}");
        }
    }
}

#[test]
fn a_local_picture_is_listed_in_both_layers_and_its_bytes_sent_once() {
    let (w, server) = pair();
    let mut n = host(&server);
    let bytes = vec![0x89, b'P', 0xff, 0x00, 0x80];
    let mut with = build();
    with.assets = vec![webcraft_publish::Asset { path: "images/chair.png".to_owned(), bytes: bytes.clone() }];
    n.draft(&with).expect("draft");
    let world = w.lock().expect("lock");
    let body = &world.drafts[0];
    for layer in ["files", "review"] {
        let hit = body[layer].as_array().expect("array").iter().find(|f| f["path"] == "images/chair.png").expect("listed");
        assert_eq!((hit["sha256"].as_str(), hit["size"].as_u64()), (Some(sha(&bytes).as_str()), Some(5)));
    }
    assert_eq!(world.puts.iter().filter(|s| **s == sha(&bytes)).count(), 1);
}
