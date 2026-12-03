//! The S3 store: its signing against AWS's published Signature Version 4 example, and its requests against a stand-in server on
//! this machine (`std::net`, written by the test) that checks each signature again and keeps the objects.

mod standin;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rusty_s3::actions::S3Action;
use rusty_s3::{Bucket, Credentials, UrlStyle};
use standin::{Req, Resp, Server, serve};
use webcraft_model::HostRef;
use webcraft_publish::files::{FilesHost, Layout};
use webcraft_publish::s3::S3;
use webcraft_publish::store::Store;
use webcraft_publish::{Approve, DraftBuild, Host, OutFile, Secret};

const KEY_ID: &str = "AKIATESTKEY0123456";
const SECRET: &str = "s3cr3t/ACCESS+key/0123456789abcdefSECRET";
const BUCKET: &str = "site-bucket";
const REGION: &str = "eu-test-1";

fn timestamp(compact: &str) -> jiff::Timestamp {
    let naive = chrono::NaiveDateTime::parse_from_str(compact.trim_end_matches('Z'), "%Y%m%dT%H%M%S").expect("a date");
    jiff::Timestamp::from_second(naive.and_utc().timestamp()).expect("a time")
}

/// AWS's own worked example ("Authenticating Requests: Using Query Parameters (AWS Signature Version 4)", a presigned GET of
/// test.txt in examplebucket). The signature below is that example's. The same value was derived independently, from the
/// algorithm's steps, with a few lines of Python while this test was written.
#[test]
fn the_signer_gives_the_signature_aws_publishes() {
    let bucket = Bucket::new("https://s3.amazonaws.com".parse().expect("url"), UrlStyle::VirtualHost, "examplebucket", "us-east-1").expect("bucket");
    let credentials = Credentials::new("AKIAIOSFODNN7EXAMPLE", "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY");
    let url = bucket.get_object(Some(&credentials), "test.txt").sign_with_time(Duration::from_secs(86_400), &timestamp("20130524T000000Z"));
    let query: BTreeMap<String, String> = url.query_pairs().map(|(k, v)| (k.into_owned(), v.into_owned())).collect();
    assert_eq!(url.host_str(), Some("examplebucket.s3.amazonaws.com"));
    assert_eq!(url.path(), "/test.txt");
    assert_eq!(query["X-Amz-Algorithm"], "AWS4-HMAC-SHA256");
    assert_eq!(query["X-Amz-Credential"], "AKIAIOSFODNN7EXAMPLE/20130524/us-east-1/s3/aws4_request");
    assert_eq!(query["X-Amz-Date"], "20130524T000000Z");
    assert_eq!(query["X-Amz-Expires"], "86400");
    assert_eq!(query["X-Amz-SignedHeaders"], "host");
    assert_eq!(query["X-Amz-Signature"], "aeeed9bbccd4d02ee5c0109b86d86835f995330da4c265957d157751f604d404");
}

#[derive(Default)]
struct Objects {
    keys: BTreeMap<String, Vec<u8>>,
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len() + 1
            && let Some(v) = text.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(v);
            i += 3;
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn error_xml(code: &str) -> Resp {
    Resp::xml(403, &format!("<?xml version=\"1.0\"?><Error><Code>{code}</Code><Message>no</Message></Error>"))
}

/// A path-style S3: `/site-bucket/<key>`. It checks the signature of every object call by signing the same request again with
/// the same keys, and pages its listings three keys at a time.
fn s3_server(state: Arc<Mutex<Objects>>) -> Server {
    let credentials = Credentials::new(KEY_ID, SECRET);
    serve(move |req: &Req| {
        if req.header("authorization").is_some() {
            return Resp::new(400, "this store signs in the query, not in a header");
        }
        let (Some(date), Some(sig), Some(cred)) = (req.param("X-Amz-Date"), req.param("X-Amz-Signature"), req.param("X-Amz-Credential")) else {
            return error_xml("AccessDenied");
        };
        if !decode(&cred).starts_with(&format!("{KEY_ID}/")) {
            return error_xml("InvalidAccessKeyId");
        }
        if req.param("X-Amz-Algorithm").as_deref() != Some("AWS4-HMAC-SHA256") || req.param("X-Amz-SignedHeaders").as_deref() != Some("host") {
            return error_xml("AuthorizationQueryParametersError");
        }
        // The host the request was sent to is what it signed.
        let origin = format!("http://{}", req.header("host").unwrap_or_default());
        let Ok(bucket) = Bucket::new(origin.parse().expect("url"), UrlStyle::Path, BUCKET, REGION) else { return Resp::new(400, "") };
        let at = timestamp(&date);
        let path = decode(req.path());
        let Some(key) = path.strip_prefix(&format!("/{BUCKET}")).map(|k| k.trim_start_matches('/').to_owned()) else {
            return Resp::new(404, "");
        };
        let expected = if req.method == "GET" && req.param("list-type").is_some() {
            // Signed again from the request's own list parameters.
            let prefix = decode(&req.param("prefix").unwrap_or_default());
            let token = req.param("continuation-token").map(|t| decode(&t));
            let max = req.param("max-keys").unwrap_or_default();
            let mut query: Vec<(&str, &str)> = vec![("list-type", "2"), ("max-keys", max.as_str()), ("prefix", prefix.as_str())];
            if let Some(t) = token.as_deref() {
                query.insert(0, ("continuation-token", t));
            }
            rusty_s3::signing::sign(
                &at,
                rusty_s3::Method::Get,
                bucket.base_url().clone(),
                KEY_ID,
                SECRET,
                None,
                REGION,
                300,
                query.into_iter(),
                std::iter::empty(),
            )
        } else {
            match req.method.as_str() {
                "GET" => bucket.get_object(Some(&credentials), &key).sign_with_time(Duration::from_secs(300), &at),
                "PUT" => bucket.put_object(Some(&credentials), &key).sign_with_time(Duration::from_secs(300), &at),
                "DELETE" => bucket.delete_object(Some(&credentials), &key).sign_with_time(Duration::from_secs(300), &at),
                "HEAD" => bucket.head_object(Some(&credentials), &key).sign_with_time(Duration::from_secs(300), &at),
                _ => return Resp::new(405, ""),
            }
        };
        let want: String = expected.query_pairs().find(|(k, _)| k == "X-Amz-Signature").map(|(_, v)| v.into_owned()).unwrap_or_default();
        if want != sig {
            return error_xml("SignatureDoesNotMatch");
        }
        let mut objects = state.lock().expect("lock");
        if req.method == "GET" && req.param("list-type").is_some() {
            let prefix = decode(&req.param("prefix").unwrap_or_default());
            let max: usize = req.param("max-keys").and_then(|m| m.parse().ok()).unwrap_or(1000).min(3);
            let start: usize =
                req.param("continuation-token").and_then(|t| decode(&t).strip_prefix("page-").and_then(|n| n.parse().ok())).unwrap_or(0);
            let all: Vec<(&String, &Vec<u8>)> = objects.keys.iter().filter(|(k, _)| k.starts_with(&prefix)).collect();
            let page: Vec<_> = all.iter().skip(start).take(max).collect();
            let more = start + max < all.len();
            let mut body =
                String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?><ListBucketResult xmlns=\"http://s3.amazonaws.com/doc/2006-03-01/\">");
            body.push_str(&format!("<Name>{BUCKET}</Name><Prefix>{}</Prefix><IsTruncated>{more}</IsTruncated>", xml_escape(&prefix)));
            if more {
                body.push_str(&format!("<NextContinuationToken>page-{}</NextContinuationToken>", start + max));
            }
            for (k, v) in page {
                body.push_str(&format!(
                    "<Contents><Key>{}</Key><LastModified>2026-11-30T12:00:00.000Z</LastModified><Size>{}</Size></Contents>",
                    xml_escape(k),
                    v.len()
                ));
            }
            body.push_str("</ListBucketResult>");
            return Resp::xml(200, &body);
        }
        match req.method.as_str() {
            "GET" => objects.keys.get(&key).map_or_else(|| Resp::xml(404, "<Error><Code>NoSuchKey</Code></Error>"), |b| Resp::new(200, b.clone())),
            "HEAD" => Resp::new(if objects.keys.contains_key(&key) { 200 } else { 404 }, ""),
            "PUT" => {
                objects.keys.insert(key, req.body.clone());
                Resp::new(200, "")
            }
            _ => {
                objects.keys.remove(&key);
                Resp::new(204, "")
            }
        }
    })
}

fn host(server: &Server, prefix: &str, top: bool) -> HostRef {
    HostRef::S3 {
        id: "h1".into(),
        endpoint: server.base.clone(),
        region: REGION.into(),
        bucket: BUCKET.into(),
        prefix: prefix.into(),
        path_style: true,
        gate: false,
        live_at_top: top,
        public: None,
    }
}

fn store(server: &Server, prefix: &str) -> S3 {
    S3::new(&host(server, prefix, false), &Secret::new(KEY_ID), &Secret::new(SECRET)).expect("settings")
}

fn file(path: &str, contents: &str) -> OutFile {
    OutFile { path: path.to_owned(), contents: contents.to_owned() }
}

fn build(word: &str) -> DraftBuild {
    DraftBuild {
        live: vec![file("index.html", &format!("<h1>{word}</h1>")), file("pages/it's here & there.html", "x"), file("über.html", "u")],
        review: vec![file("index.html", "<script src=\"r.js\"></script>"), file("r.js", "//")],
        ..DraftBuild::default()
    }
}

#[test]
fn a_site_is_published_with_signed_requests_and_the_secret_goes_nowhere() {
    for top in [false, true] {
        let state = Arc::new(Mutex::new(Objects::default()));
        let server = s3_server(state.clone());
        let mut host = FilesHost::claim_store(store(&server, "sites/doug"), Layout::for_remote(top), "h1").expect("claim");
        assert!(host.test().expect("test").starts_with("The bucket can be used."));
        let one = host.draft(&build("one")).expect("draft");
        host.promote(&one.id).expect("promote");
        let live = if top { "sites/doug/" } else { "sites/doug/live/" };
        {
            let objects = state.lock().expect("lock");
            assert_eq!(objects.keys.get(&format!("{live}index.html")).map(Vec::as_slice), Some(b"<h1>one</h1>".as_slice()));
            assert!(
                objects.keys.contains_key(&format!("{live}pages/it's here & there.html")) && objects.keys.contains_key(&format!("{live}über.html"))
            );
            assert!(
                objects.keys.keys().all(|k| k.starts_with("sites/doug/")),
                "every key is under the prefix: {:?}",
                objects.keys.keys().collect::<Vec<_>>()
            );
        }
        let mut next = build("two");
        next.live.retain(|f| f.path != "über.html");
        let two = host.draft(&next).expect("draft 2");
        host.promote(&two.id).expect("promote 2");
        assert!(!state.lock().expect("lock").keys.contains_key(&format!("{live}über.html")));
        host.restore("1").expect("restore");
        assert!(state.lock().expect("lock").keys.contains_key(&format!("{live}über.html")));
        assert!(host.versions().expect("versions").iter().any(|v| v.id == "1" && v.live));

        let seen = server.seen();
        assert!(seen.len() > 20);
        for r in &seen {
            let all = r.everything();
            assert!(!all.contains(SECRET), "the secret key is never sent: {} {}", r.method, r.target);
            assert!(!all.contains("%2B") || !all.contains("ACCESS"), "nor a form of it");
            assert!(r.param("X-Amz-Signature").is_some_and(|s| s.len() == 64), "{}", r.target);
            assert_eq!(r.param("X-Amz-Expires").as_deref(), Some("300"));
        }
        // Only the S3 calls a store needs: object GET, PUT, DELETE and HEAD, and the list.
        let methods: std::collections::BTreeSet<&str> = seen.iter().map(|r| r.method.as_str()).collect();
        assert!(methods.is_subset(&["GET", "PUT", "DELETE", "HEAD"].into_iter().collect()), "{methods:?}");
    }
}

#[test]
fn listings_are_paged_and_only_keys_under_the_prefix_are_files() {
    let state = Arc::new(Mutex::new(Objects::default()));
    let server = s3_server(state.clone());
    {
        let mut o = state.lock().expect("lock");
        for i in 0..8 {
            o.keys.insert(format!("p/f{i}.html"), vec![b'x'; i + 1]);
        }
        o.keys.insert("p/folder/".into(), Vec::new());
        o.keys.insert("p/../escape".into(), b"x".to_vec());
        o.keys.insert("other/x.html".into(), b"x".to_vec());
        o.keys.insert("pp/x.html".into(), b"x".to_vec());
    }
    let mut s3 = store(&server, "p");
    let listed = s3.list("").expect("list");
    let got: Vec<&str> = listed.iter().map(|l| l.path.as_str()).collect();
    assert_eq!(got, ["f0.html", "f1.html", "f2.html", "f3.html", "f4.html", "f5.html", "f6.html", "f7.html"]);
    assert_eq!(listed[3].size, Some(4));
    assert!(listed.iter().all(|l| l.modified.is_some()));
    assert!(server.seen().len() >= 3, "three keys a page, so several pages");
    assert!(s3.exists("f3.html").expect("file"));
    assert!(!s3.exists("nope.html").expect("none"));
    state.lock().expect("lock").keys.insert("p/sub/deep.html".into(), b"d".to_vec());
    assert!(s3.exists("sub").expect("a folder is a prefix with something under it"));
    assert_eq!(s3.get("f1.html").expect("get"), Some(b"x".repeat(2)));
    assert_eq!(s3.get("missing.html").expect("get"), None);
    s3.delete("f1.html").expect("delete");
    s3.delete("f1.html").expect("deleting again is fine");
    assert_eq!(s3.get("f1.html").expect("get"), None);
}

#[test]
fn what_the_service_says_becomes_a_sentence_without_secrets() {
    let hints = [
        ("SignatureDoesNotMatch", "secret key or the region may be wrong"),
        ("InvalidAccessKeyId", "access key id isn't known"),
        ("RequestTimeTooSkewed", "clock"),
        ("NoSuchBucket", "check its name"),
        ("AccessDenied", "isn't allowed"),
    ];
    for (code, hint) in hints {
        let server = serve(move |_| error_xml(code));
        let err = store(&server, "").put("a.html", b"x").expect_err(code);
        assert!(err.sentence().contains(hint), "{code}: {err}");
        assert!(!err.sentence().contains(SECRET) && !err.sentence().contains(KEY_ID), "{err}");
    }
    // The body of an answer is never quoted: a server that echoes the keys back doesn't get them into a sentence.
    let server = serve(|req: &Req| Resp::new(500, format!("{} {}", req.target, SECRET)));
    let err = store(&server, "").get("a.html").expect_err("500");
    assert!(err.sentence().contains("problem of its own") && !err.sentence().contains(SECRET) && !err.sentence().contains("Signature"), "{err}");
    // A server that isn't there: the signed address is blanked, with the keys.
    let closed = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        l.local_addr().expect("addr").port()
    };
    let gone = HostRef::S3 {
        id: "h1".into(),
        endpoint: format!("http://127.0.0.1:{closed}"),
        region: REGION.into(),
        bucket: BUCKET.into(),
        prefix: String::new(),
        path_style: true,
        gate: false,
        live_at_top: false,
        public: None,
    };
    let err = S3::new(&gone, &Secret::new(KEY_ID), &Secret::new(SECRET)).expect("settings").get("a.html").expect_err("refused");
    let text = err.sentence();
    assert!(text.starts_with("Couldn't reach the server while reading a file: "), "{text}");
    for secret in [SECRET, KEY_ID, "X-Amz-Signature", "X-Amz-Credential"] {
        assert!(!text.contains(secret), "{secret} in {text}");
    }
    // Something that answers 200 to a listing but isn't a listing.
    let server = serve(|_| Resp::xml(200, "<html>hello</html>"));
    assert!(store(&server, "").list("").is_err());
    let server = serve(|_| Resp::xml(200, "<!DOCTYPE x [<!ENTITY a \"b\">]><ListBucketResult>&a;</ListBucketResult>"));
    assert!(store(&server, "").list("").is_err());
}

#[test]
fn settings_are_checked_and_a_redirect_is_not_followed() {
    let make = |endpoint: &str, region: &str, bucket: &str, prefix: &str| {
        webcraft_model::host_ref_ok(&HostRef::S3 {
            id: "h1".into(),
            endpoint: endpoint.into(),
            region: region.into(),
            bucket: bucket.into(),
            prefix: prefix.into(),
            path_style: false,
            gate: false,
            live_at_top: false,
            public: None,
        })
    };
    assert!(make("https://s3.example.test", "auto", "my-bucket", "").is_ok());
    assert!(make("https://s3.example.test", "us-east-1", "my.bucket-1", "sites/doug").is_ok());
    assert!(make("http://127.0.0.1:9000", "us-east-1", "my-bucket", "").is_ok(), "MinIO on this computer");
    for (endpoint, region, bucket, prefix) in [
        ("http://s3.example.test", "r", "my-bucket", ""),
        ("https://s3.example.test/folder", "r", "my-bucket", ""),
        ("https://u:p@s3.example.test", "r", "my-bucket", ""),
        ("https://s3.example.test", "US East", "my-bucket", ""),
        ("https://s3.example.test", "r", "UPPER", ""),
        ("https://s3.example.test", "r", "ab", ""),
        ("https://s3.example.test", "r", "-bad-", ""),
        ("https://s3.example.test", "r", "my-bucket", "../up"),
        ("https://s3.example.test", "r", "my-bucket", "/abs"),
        ("https://s3.example.test", "r", "my-bucket", "a//b"),
        ("https://s3.example.test", "r", "my-bucket", "a\nb"),
    ] {
        assert!(make(endpoint, region, bucket, prefix).is_err(), "{endpoint} {region} {bucket} {prefix:?}");
    }
    let other = serve(|_| Resp::new(200, "elsewhere"));
    let target = format!("{}/x", other.base);
    let redirecting = serve(move |_| Resp { status: 307, headers: vec![("Location".into(), target.clone())], body: Vec::new() });
    assert!(store(&redirecting, "").put("a.html", b"x").is_err());
    assert!(other.seen().is_empty(), "the signed address is not sent on to where a redirect points");
}

#[test]
fn a_huge_file_is_refused_before_it_is_sent() {
    let server = serve(|_| Resp::new(200, ""));
    let big = vec![0u8; usize::try_from(webcraft_publish::store::MAX_FILE_BYTES).unwrap_or(0) + 1];
    assert!(store(&server, "").put("big.bin", &big).is_err());
    assert!(server.seen().is_empty());
}

/// Against MinIO (or anything S3-shaped) on this computer: set `WEBCRAFT_TEST_S3_ENDPOINT` (a `localhost`, `127.0.0.1` or `[::1]`
/// address only), `WEBCRAFT_TEST_S3_BUCKET` (it must exist), `WEBCRAFT_TEST_S3_KEY` and `WEBCRAFT_TEST_S3_SECRET`. MinIO isn't
/// installed on the machine this was written on, so this has not been run.
#[test]
#[ignore = "needs MinIO on this computer and WEBCRAFT_TEST_S3_* set"]
fn a_real_local_minio() {
    let (Ok(endpoint), Ok(bucket), Ok(key), Ok(secret)) = (
        std::env::var("WEBCRAFT_TEST_S3_ENDPOINT"),
        std::env::var("WEBCRAFT_TEST_S3_BUCKET"),
        std::env::var("WEBCRAFT_TEST_S3_KEY"),
        std::env::var("WEBCRAFT_TEST_S3_SECRET"),
    ) else {
        eprintln!("skipped: WEBCRAFT_TEST_S3_* is not set");
        return;
    };
    assert!(
        ["http://localhost", "http://127.0.0.1", "http://[::1]"].iter().any(|p| endpoint.starts_with(p)),
        "this check only talks to this computer"
    );
    let h = HostRef::S3 {
        id: "h1".into(),
        endpoint,
        region: std::env::var("WEBCRAFT_TEST_S3_REGION").unwrap_or_else(|_| "us-east-1".into()),
        bucket,
        prefix: format!("webcraft-test-{}", std::process::id()),
        path_style: true,
        gate: false,
        live_at_top: false,
        public: None,
    };
    let s3 = S3::new(&h, &Secret::new(key), &Secret::new(secret)).expect("settings");
    let mut host = FilesHost::claim_store(s3, Layout::for_remote(false), "h1").expect("claim");
    assert!(host.test().expect("test").contains("can be used"));
    let one = host.draft(&build("one")).expect("draft");
    host.promote(&one.id).expect("promote");
    assert!(host.versions().expect("versions").iter().any(|v| v.live));
}
