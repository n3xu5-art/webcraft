//! The WebDAV store against a stand-in server on this machine (`std::net`, written by the test): the requests it makes, the answers
//! it reads, its limits, and that the password goes nowhere but the `Authorization` header and into no sentence.

mod standin;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use base64::Engine as _;
use standin::{Req, Resp, Server, serve};
use webcraft_model::HostRef;
use webcraft_publish::files::{FilesHost, Layout};
use webcraft_publish::store::Store;
use webcraft_publish::webdav::WebDav;
use webcraft_publish::{Approve, DraftBuild, Host, OutFile, Secret};

const USER: &str = "doug";
const PASSWORD: &str = "dav-password-0123-SECRET";

#[derive(Default)]
struct Dav {
    files: BTreeMap<String, Vec<u8>>,
    folders: BTreeSet<String>,
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(v) = u8::from_str_radix(&text[i + 1..i + 3], 16)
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

fn encode(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~/".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect()
}

fn entry(href: &str, folder: bool, size: usize) -> String {
    let kind = if folder { "<d:resourcetype><d:collection/></d:resourcetype>" } else { "<d:resourcetype/>" };
    format!(
        "<d:response><d:href>{}</d:href><d:propstat><d:prop>{kind}<d:getcontentlength>{size}</d:getcontentlength><d:getlastmodified>Mon, 30 Nov 2026 12:00:00 GMT</d:getlastmodified></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>",
        encode(href)
    )
}

/// A small WebDAV server over a base path such as `/dav/site`, behind Basic authentication.
fn dav_server(root: &str, state: Arc<Mutex<Dav>>) -> Server {
    let root = root.trim_end_matches('/').to_owned();
    let want = format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(format!("{USER}:{PASSWORD}")));
    state.lock().expect("lock").folders.insert(root.clone());
    serve(move |req: &Req| {
        if req.header("authorization") != Some(want.as_str()) {
            return Resp::new(401, "no");
        }
        let path = decode(req.path()).trim_end_matches('/').to_owned();
        let mut dav = state.lock().expect("lock");
        let parent = path.rsplit_once('/').map_or("", |(p, _)| p).to_owned();
        let is_folder = dav.folders.contains(&path);
        let has_children = |dav: &Dav| {
            dav.files.keys().any(|f| f.starts_with(&format!("{path}/"))) || dav.folders.iter().any(|f| f.starts_with(&format!("{path}/")))
        };
        match req.method.as_str() {
            "PROPFIND" => {
                if is_folder {
                    let mut body = String::from("<?xml version=\"1.0\"?><d:multistatus xmlns:d=\"DAV:\">");
                    body.push_str(&entry(&format!("{path}/"), true, 0));
                    if req.header("depth") == Some("1") {
                        for f in dav.folders.iter().filter(|f| f.rsplit_once('/').is_some_and(|(p, _)| *p == path)) {
                            body.push_str(&entry(&format!("{f}/"), true, 0));
                        }
                        for (f, bytes) in dav.files.iter().filter(|(f, _)| f.rsplit_once('/').is_some_and(|(p, _)| *p == path)) {
                            body.push_str(&entry(f, false, bytes.len()));
                        }
                    }
                    body.push_str("</d:multistatus>");
                    Resp::xml(207, &body)
                } else if let Some(bytes) = dav.files.get(&path) {
                    Resp::xml(
                        207,
                        &format!("<?xml version=\"1.0\"?><d:multistatus xmlns:d=\"DAV:\">{}</d:multistatus>", entry(&path, false, bytes.len())),
                    )
                } else {
                    Resp::new(404, "")
                }
            }
            "GET" => dav.files.get(&path).map_or_else(|| Resp::new(404, ""), |b| Resp::new(200, b.clone())),
            "PUT" => {
                if !dav.folders.contains(&parent) {
                    return Resp::new(409, "");
                }
                let existed = dav.files.insert(path, req.body.clone()).is_some();
                Resp::new(if existed { 204 } else { 201 }, "")
            }
            "MKCOL" => {
                if dav.folders.contains(&path) || dav.files.contains_key(&path) {
                    Resp::new(405, "")
                } else if !dav.folders.contains(&parent) {
                    Resp::new(409, "")
                } else {
                    dav.folders.insert(path);
                    Resp::new(201, "")
                }
            }
            "DELETE" => {
                if dav.files.remove(&path).is_some() {
                    Resp::new(204, "")
                } else if is_folder || has_children(&dav) {
                    Resp::new(403, "a folder: this stand-in refuses")
                } else {
                    Resp::new(404, "")
                }
            }
            _ => Resp::new(501, ""),
        }
    })
}

fn host(server: &Server, path: &str, top: bool) -> HostRef {
    HostRef::WebDav { id: "h1".into(), url: format!("{}{path}", server.base), user: USER.into(), gate: false, live_at_top: top, public: None }
}

fn store(server: &Server, path: &str) -> WebDav {
    WebDav::new(&host(server, path, false), Some(Secret::new(PASSWORD))).expect("settings")
}

fn file(path: &str, contents: &str) -> OutFile {
    OutFile { path: path.to_owned(), contents: contents.to_owned() }
}

fn build(word: &str) -> DraftBuild {
    DraftBuild {
        live: vec![file("index.html", &format!("<h1>{word}</h1>")), file("pages/it's here.html", "x")],
        review: vec![file("index.html", "<script src=\"r.js\"></script>"), file("r.js", "//")],
        ..DraftBuild::default()
    }
}

#[test]
fn a_site_is_published_through_propfind_get_put_delete_and_mkcol() {
    for top in [false, true] {
        let state = Arc::new(Mutex::new(Dav::default()));
        let server = dav_server("/dav/site", state.clone());
        let layout = Layout::for_remote(top);
        let mut host = FilesHost::claim_store(store(&server, "/dav/site"), layout, "h1").expect("claim");
        assert!(host.test().expect("test").starts_with("The WebDAV folder can be used."));
        let one = host.draft(&build("one")).expect("draft");
        host.promote(&one.id).expect("promote");
        let live = if top { "/dav/site" } else { "/dav/site/live" };
        assert_eq!(state.lock().expect("lock").files.get(&format!("{live}/index.html")).map(Vec::as_slice), Some(b"<h1>one</h1>".as_slice()));
        assert!(state.lock().expect("lock").files.contains_key(&format!("{live}/pages/it's here.html")), "a name with an apostrophe and a space");
        let mut next = build("two");
        next.live.retain(|f| f.path != "pages/it's here.html");
        let two = host.draft(&next).expect("draft 2");
        host.promote(&two.id).expect("promote 2");
        assert!(!state.lock().expect("lock").files.contains_key(&format!("{live}/pages/it's here.html")), "removed");
        host.restore("1").expect("restore");
        assert!(state.lock().expect("lock").files.contains_key(&format!("{live}/pages/it's here.html")), "put back");
        assert!(host.versions().expect("versions").iter().any(|v| v.id == "1" && v.live));

        let seen = server.seen();
        // Every request carried the sign-in, and the password is nowhere else in any of them.
        let basic = format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(format!("{USER}:{PASSWORD}")));
        for r in &seen {
            assert_eq!(r.header("authorization"), Some(basic.as_str()), "{} {}", r.method, r.target);
            let rest: String = r.everything().replace(&basic, "");
            assert!(!rest.contains(PASSWORD), "{} {}", r.method, r.target);
        }
        // Only the five calls, and a folder is never deleted (that would delete what is in it).
        let methods: BTreeSet<&str> = seen.iter().map(|r| r.method.as_str()).collect();
        assert!(methods.is_subset(&["PROPFIND", "GET", "PUT", "DELETE", "MKCOL"].into_iter().collect()), "{methods:?}");
        for r in seen.iter().filter(|r| r.method == "DELETE") {
            let path = decode(r.path());
            assert!(
                state.lock().expect("lock").files.contains_key(&path) || !state.lock().expect("lock").folders.contains(path.trim_end_matches('/')),
                "{path}"
            );
            assert!(!r.path().ends_with('/'), "{}", r.path());
        }
        // A folder is made before a file goes into it.
        let mkcols = seen.iter().filter(|r| r.method == "MKCOL").count();
        assert!(mkcols > 0);
    }
}

#[test]
fn a_listing_reads_every_level_and_ignores_what_is_not_under_the_folder() {
    let state = Arc::new(Mutex::new(Dav::default()));
    let server = dav_server("/dav/site", state.clone());
    {
        let mut dav = state.lock().expect("lock");
        dav.folders.insert("/dav/site/a".into());
        dav.folders.insert("/dav/site/a/b c".into());
        dav.files.insert("/dav/site/a/one.html".into(), b"1".to_vec());
        dav.files.insert("/dav/site/a/b c/two words.html".into(), b"22".to_vec());
        dav.files.insert("/dav/site/top.html".into(), b"333".to_vec());
    }
    let mut dav = store(&server, "/dav/site/");
    let listed = dav.list("").expect("list");
    let got: Vec<(&str, Option<u64>)> = listed.iter().map(|l| (l.path.as_str(), l.size)).collect();
    assert_eq!(got, vec![("a/b c/two words.html", Some(2)), ("a/one.html", Some(1)), ("top.html", Some(3))]);
    assert!(listed.iter().all(|l| l.modified.is_some()), "the server's last-modified times are read");
    assert_eq!(dav.list("a/b c").expect("sub").len(), 1);
    assert!(dav.list("nothing/here").expect("missing").is_empty());
    assert!(dav.exists("a").expect("folder") && dav.exists("top.html").expect("file") && !dav.exists("nope").expect("none"));
    assert_eq!(dav.get("a/one.html").expect("get"), Some(b"1".to_vec()));
    assert_eq!(dav.get("zzz").expect("get"), None);
}

#[test]
fn answers_are_read_as_hostile_input() {
    let hrefs = [
        "/dav/site/ok.html",
        "/elsewhere/other.html",
        "/dav/site/../../etc/passwd",
        "/dav/site/new%0Aline.html",
        "http://evil.test/dav/site/abs.html",
        "/dav/siteX/prefix-trick.html",
    ];
    let body = format!(
        "<?xml version=\"1.0\"?><d:multistatus xmlns:d=\"DAV:\">{}{}</d:multistatus>",
        entry("/dav/site/", true, 0),
        hrefs.iter().map(|h| format!("<d:response><d:href>{h}</d:href><d:propstat><d:prop><d:resourcetype/><d:getcontentlength>5</d:getcontentlength></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>")).collect::<String>()
    );
    let server = serve(move |_| Resp::xml(207, &body));
    let listed = store(&server, "/dav/site").list("").expect("list");
    let paths: Vec<&str> = listed.iter().map(|l| l.path.as_str()).collect();
    assert_eq!(paths, vec!["ok.html"], "only a file under the folder, with a name WebCraft would write, is a file");

    for bad in [
        "<?xml version=\"1.0\"?><!DOCTYPE x [<!ENTITY a \"aaaaaaaaaa\">]><d:multistatus xmlns:d=\"DAV:\">&a;</d:multistatus>",
        "<html>not dav</html>",
        "<d:multistatus xmlns:d=\"DAV:\"><d:response>",
        "\u{0}\u{1}\u{2}",
    ] {
        let body = bad.to_owned();
        let server = serve(move |_| Resp::xml(207, &body));
        let err = store(&server, "/dav/site").list("").expect_err(bad);
        assert!(err.sentence().contains("WebDAV answer WebCraft can read"), "{err}");
    }
    // A listing of deeply nested folders stops.
    let server = serve(|req| {
        Resp::xml(
            207,
            &format!(
                "<d:multistatus xmlns:d=\"DAV:\">{}{}</d:multistatus>",
                entry(req.path(), true, 0),
                entry(&format!("{}/d/", req.path().trim_end_matches('/')), true, 0)
            ),
        )
    });
    assert!(store(&server, "").list("").is_err());
}

#[test]
fn failures_are_sentences_and_never_hold_the_password() {
    let state = Arc::new(Mutex::new(Dav::default()));
    let server = dav_server("/dav/site", state);
    // The wrong password.
    let mut wrong = WebDav::new(&host(&server, "/dav/site", false), Some(Secret::new("wrong-pass-9999"))).expect("settings");
    let err = wrong.put("a.html", b"x").expect_err("401");
    assert!(err.sentence().contains("didn't accept the sign-in") && !err.sentence().contains("wrong-pass-9999"), "{err}");
    // Statuses a person can act on.
    for (status, word) in [
        (403, "refused"),
        (404, "isn't there"),
        (405, "doesn't allow"),
        (409, "folder above is missing"),
        (423, "locked"),
        (507, "full"),
        (503, "problem of its own"),
    ] {
        let server = serve(move |_| Resp::new(status, format!("the server saw {PASSWORD} and {USER}:{PASSWORD}")));
        let err = store(&server, "/dav").put("a.html", b"x").expect_err("status");
        assert!(err.sentence().contains(word), "{status}: {err}");
        assert!(!err.sentence().contains(PASSWORD) && err.sentence().chars().count() < 400, "{err}");
    }
    // A server that isn't there at all.
    let closed = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        l.local_addr().expect("addr").port()
    };
    let gone = HostRef::WebDav {
        id: "h1".into(),
        url: format!("http://127.0.0.1:{closed}/dav"),
        user: USER.into(),
        gate: false,
        live_at_top: false,
        public: None,
    };
    let err = WebDav::new(&gone, Some(Secret::new(PASSWORD))).expect("settings").get("a").expect_err("refused");
    assert!(err.sentence().starts_with("Couldn't reach the server while reading a file: "), "{err}");
    assert!(!err.sentence().contains(PASSWORD), "{err}");
    // A redirect is not followed: the password never travels to another address.
    let other = serve(|_| Resp::new(200, "elsewhere"));
    let target = format!("{}/stolen", other.base);
    let redirecting = serve(move |_| Resp { status: 302, headers: vec![("Location".into(), target.clone())], body: Vec::new() });
    let err = store(&redirecting, "/dav").get("a.html").expect_err("redirect");
    assert!(err.sentence().contains("refused") || err.sentence().contains("status"), "{err}");
    assert!(other.seen().is_empty(), "nothing was sent to where the redirect pointed");
}

#[test]
fn only_https_may_carry_a_password() {
    let ok = |url: &str| {
        webcraft_model::host_ref_ok(&HostRef::WebDav {
            id: "h1".into(),
            url: url.into(),
            user: "u".into(),
            gate: false,
            live_at_top: false,
            public: None,
        })
    };
    assert!(ok("https://dav.example.test/site").is_ok());
    assert!(ok("http://127.0.0.1:8080/site").is_ok(), "this computer is fine over http");
    assert!(ok("http://localhost/site").is_ok());
    for bad in [
        "http://dav.example.test/site",
        "ftp://dav.example.test/site",
        "https://user:pass@dav.example.test/site",
        "https://dav.example.test/site?x=1",
        "https://dav.example.test/a b",
        "https://dav.example.test/site#frag",
        "",
        "dav.example.test",
        "http://127.0.0.1.evil.test/site",
    ] {
        assert!(ok(bad).is_err(), "{bad}");
    }
}

#[test]
fn a_huge_file_is_refused_before_it_is_sent() {
    let state = Arc::new(Mutex::new(Dav::default()));
    let server = dav_server("/dav/site", state);
    let mut dav = store(&server, "/dav/site");
    let big = vec![0u8; usize::try_from(webcraft_publish::store::MAX_FILE_BYTES).unwrap_or(0) + 1];
    assert!(dav.put("big.bin", &big).is_err());
    assert!(server.seen().is_empty());
}

/// Against a WebDAV server the person runs on this computer: set `WEBCRAFT_TEST_WEBDAV_URL` to its folder address (only
/// `localhost`, `127.0.0.1` and `[::1]` are accepted) and, if it wants one, `WEBCRAFT_TEST_WEBDAV_USER` and
/// `WEBCRAFT_TEST_WEBDAV_PASSWORD`. No such server is started here: none is installed that needs no new dependency.
#[test]
#[ignore = "needs a WebDAV server on this computer and WEBCRAFT_TEST_WEBDAV_URL"]
fn a_real_local_webdav_server() {
    let Ok(url) = std::env::var("WEBCRAFT_TEST_WEBDAV_URL") else {
        eprintln!("skipped: WEBCRAFT_TEST_WEBDAV_URL is not set");
        return;
    };
    let local = ["http://localhost", "http://127.0.0.1", "http://[::1]", "https://localhost", "https://127.0.0.1", "https://[::1]"];
    assert!(local.iter().any(|p| url.starts_with(p)), "this check only talks to this computer");
    let user = std::env::var("WEBCRAFT_TEST_WEBDAV_USER").unwrap_or_default();
    let password = std::env::var("WEBCRAFT_TEST_WEBDAV_PASSWORD").ok().filter(|p| !p.is_empty()).map(Secret::new);
    let h = HostRef::WebDav { id: "h1".into(), url, user, gate: false, live_at_top: false, public: None };
    let dav = WebDav::new(&h, password).expect("settings");
    let mut host = FilesHost::claim_store(dav, Layout::for_remote(false), "h1").expect("claim");
    assert!(host.test().expect("test").contains("can be used"));
    let one = host.draft(&build("one")).expect("draft");
    host.promote(&one.id).expect("promote");
    assert!(host.versions().expect("versions").iter().any(|v| v.live));
}
