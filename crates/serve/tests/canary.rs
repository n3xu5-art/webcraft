//! The operator's signed canary and mirrors list end to end (WC-25c): real listeners on loopback, a key and signatures made in the
//! test with rPGP (the crate craft-libs' OpenPGP crate is built on), and a test clock. No network.

mod common;

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use common::{Reply, exchange, parse};
use pgp::composed::{ArmorOptions, CleartextSignedMessage, KeyType, SecretKeyParamsBuilder, SignedPublicKey, SignedSecretKey};
use pgp::types::{KeyDetails, KeyVersion, Password, SigningKey, Timestamp};
use rand08::SeedableRng;
use rand08::rngs::StdRng;
use serde_json::{Value, json};
use webcraft_model::file::from_json;
use webcraft_model::{Profile, Site};
use webcraft_serve::{Options, Running, STATUS_PATH, start};

const CONTACT: &str = include_str!("../../../docs/examples/wc13b1/contact.webcraft");
const DAY: i64 = 86_400;

// ---- keys and signatures, made here ----------------------------------------------------------------------------------------

fn secret(seed: u64, who: &str) -> SignedSecretKey {
    let mut params = SecretKeyParamsBuilder::default();
    params.version(KeyVersion::V4).key_type(KeyType::Ed25519Legacy).can_certify(true).can_sign(true).primary_user_id(who.into());
    params.build().expect("key parameters").generate(StdRng::seed_from_u64(seed)).expect("a key")
}

fn public_armour(key: &SignedSecretKey) -> String {
    SignedPublicKey::from(key.clone()).to_armored_string(ArmorOptions::default()).expect("armoured")
}

fn fingerprint_hex(key: &SignedSecretKey) -> String {
    key.fingerprint().as_bytes().iter().map(|b| format!("{b:02X}")).collect()
}

/// `text` cleartext-signed by `key`, as `gpg --clearsign` writes it.
fn clearsign(key: &SignedSecretKey, text: &str) -> String {
    let signer: Box<&dyn SigningKey> = Box::new(&key.primary_key);
    CleartextSignedMessage::sign(StdRng::seed_from_u64(9), text, &signer, &Password::empty())
        .expect("signs")
        .to_armored_string(ArmorOptions::default())
        .expect("armoured")
}

// ---- a server and a way to ask it ------------------------------------------------------------------------------------------

async fn http(addr: SocketAddr, method: &str, path: &str) -> Reply {
    let raw = format!("{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Length: 0\r\n\r\n").into_bytes();
    parse(&exchange(addr, &raw).await, method == "HEAD")
}

async fn get(addr: SocketAddr, path: &str) -> Reply {
    http(addr, "GET", path).await
}

struct Fixture {
    running: Running,
    addr: SocketAddr,
    status: SocketAddr,
    data: PathBuf,
    log: Arc<Mutex<Vec<String>>>,
    /// The server's clock, in seconds since 1970.
    clock: Arc<AtomicI64>,
}

fn now() -> i64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn folder(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("canary-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a folder");
    dir
}

fn contact() -> Site {
    from_json(CONTACT).expect("the example opens")
}

/// Starts the contact site with `data` as its data folder, after `prepare` has put files there.
async fn launch(name: &str, site: Site, prepare: impl FnOnce(&Path)) -> Fixture {
    launch_with(name, site, prepare, |_| {}).await
}

async fn launch_with(name: &str, site: Site, prepare: impl FnOnce(&Path), change: impl FnOnce(&mut Options)) -> Fixture {
    let data = folder(name);
    prepare(&data);
    let log = Arc::new(Mutex::new(Vec::new()));
    let sink = log.clone();
    let clock = Arc::new(AtomicI64::new(now()));
    let mut options = Options::new("127.0.0.1:0".parse().expect("an address"), data.clone());
    options.status = Some("127.0.0.1:0".parse().expect("an address"));
    options.log = Arc::new(move |line| {
        if let Ok(mut lines) = sink.lock() {
            lines.push(line.to_owned());
        }
    });
    let seen = clock.clone();
    options.clock = Arc::new(move || seen.load(Ordering::Relaxed));
    change(&mut options);
    let running = start(site, options).await.expect("starts");
    let (addr, status) = (running.addr(), running.status_addr().expect("a status address"));
    Fixture { running, addr, status, data, log, clock }
}

impl Fixture {
    async fn status(&self) -> Value {
        let r = get(self.status, STATUS_PATH).await;
        assert_eq!(r.status, 200);
        r.json()
    }

    async fn canary(&self) -> Value {
        self.status().await["canary"].clone()
    }

    fn lines(&self) -> Vec<String> {
        self.log.lock().map(|l| l.clone()).unwrap_or_default()
    }

    fn advance(&self, seconds: i64) {
        self.clock.fetch_add(seconds, Ordering::Relaxed);
    }

    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.data.join(name), text).expect("written");
    }
}

fn put(dir: &Path, name: &str, text: &str) {
    std::fs::write(dir.join(name), text).expect("written");
}

/// A canary and a mirrors list signed by `key`, and its public key, in `dir`.
fn put_signed(dir: &Path, key: &SignedSecretKey) -> (String, String) {
    let canary = clearsign(key, "Canary, week 50.\nNo warrant, no seizure, no gag order.\n");
    let mirrors = clearsign(key, "http://example2222222222222222222222222222222222222222222222222222222.onion/\n");
    put(dir, "operator.pub.asc", &public_armour(key));
    put(dir, "canary.txt.asc", &canary);
    put(dir, "mirrors.txt.asc", &mirrors);
    (canary, mirrors)
}

// ---- tests -----------------------------------------------------------------------------------------------------------------

#[tokio::test]
async fn the_files_are_served_byte_for_byte_with_the_plain_text_headers() {
    let key = secret(1, "Operator <op@example.org>");
    let mut written = (String::new(), String::new());
    let s = launch("served", contact(), |d| written = put_signed(d, &key)).await;
    for (path, text) in [("/canary.txt", &written.0), ("/mirrors.txt", &written.1)] {
        let r = get(s.addr, path).await;
        assert_eq!(r.status, 200, "{path}");
        assert_eq!(r.body, text.as_bytes(), "{path}: exactly what the operator wrote");
        assert_eq!(r.header("content-type"), Some("text/plain; charset=utf-8"));
        assert_eq!(r.header("cache-control"), Some("no-store"));
        assert_eq!(r.header("x-content-type-options"), Some("nosniff"));
        let head = http(s.addr, "HEAD", path).await;
        assert_eq!(head.status, 200);
        assert!(head.body.is_empty());
        assert_eq!(head.header("content-length"), Some(text.len().to_string().as_str()));
        let post = http(s.addr, "POST", path).await;
        assert_eq!(post.status, 405);
        assert_eq!(post.header("allow"), Some("GET, HEAD"));
    }
    // The status listener has no such path.
    assert_eq!(get(s.status, "/canary.txt").await.status, 404);
    s.running.stop().await;
}

#[tokio::test]
async fn a_missing_file_is_a_404_like_any_path_the_site_doesnt_have() {
    let s = launch("missing", contact(), |_| {}).await;
    let missing = get(s.addr, "/nothing-here.txt").await;
    for path in ["/canary.txt", "/mirrors.txt"] {
        let r = get(s.addr, path).await;
        assert_eq!(r.status, 404, "{path}");
        assert_eq!(r.body, missing.body, "the same page as any other missing path");
        assert_eq!(http(s.addr, "POST", path).await.status, 404, "and a post to it is as if it weren't there");
    }
    let c = s.canary().await;
    let nothing = json!({"present": false, "verified": false, "signed": null, "age_days": null, "stale": false, "reason": null});
    assert_eq!(c, json!({"operator_key": null, "canary": nothing, "mirrors": nothing}));
    assert!(s.lines().iter().all(|l| !l.contains("operator")), "nothing is said about a key there isn't");
    // Only one of them: the other is still a 404.
    s.running.stop().await;
    let key = secret(1, "Operator <op@example.org>");
    let s = launch("only-canary", contact(), |d| {
        put(d, "operator.pub.asc", &public_armour(&key));
        put(d, "canary.txt.asc", &clearsign(&key, "Alive.\n"));
    })
    .await;
    assert_eq!(get(s.addr, "/canary.txt").await.status, 200);
    assert_eq!(get(s.addr, "/mirrors.txt").await.status, 404);
    s.running.stop().await;
}

#[tokio::test]
async fn a_good_signature_is_verified_with_its_date_and_the_key_is_printed() {
    let key = secret(1, "Operator <op@example.org>");
    let s = launch("verified", contact(), |d| {
        put_signed(d, &key);
    })
    .await;
    let c = s.canary().await;
    assert_eq!(c["operator_key"], fingerprint_hex(&key));
    for which in ["canary", "mirrors"] {
        let f = &c[which];
        assert_eq!(f["present"], true, "{which}");
        assert_eq!(f["verified"], true, "{which}: {c}");
        assert_eq!(f["reason"], Value::Null);
        assert_eq!(f["stale"], false);
        assert_eq!(f["age_days"], 0);
        let signed = chrono::DateTime::parse_from_rfc3339(f["signed"].as_str().expect("a date")).expect("RFC 3339").timestamp();
        assert!((signed - now()).abs() < 120, "signed just now, not at some other time: {signed}");
    }
    // The fingerprint is public, and printed at start; nothing else from the files is.
    let log = s.lines().join("\n");
    assert!(log.contains(&fingerprint_hex(&key)), "{log}");
    assert!(!log.contains("warrant") && !log.contains("onion") && !log.contains("BEGIN PGP"), "no text of a file is logged: {log}");
    s.running.stop().await;
}

#[tokio::test]
async fn what_doesnt_verify_is_still_served_as_written_and_says_why() {
    let operator = secret(1, "Operator <op@example.org>");
    let stranger = secret(2, "Stranger <stranger@example.org>");
    let good = clearsign(&operator, "All is well.\n");

    // Signed by another key than the one in operator.pub.asc.
    let by_stranger = clearsign(&stranger, "All is well.\n");
    // The signed words changed after signing.
    let tampered = good.replace("All is well.", "All is wel1.");
    // Words outside the signed block.
    let extra = format!("Added by someone else.\n{good}");
    // Not signed at all.
    let plain = "All is well.\n".to_owned();

    for (name, canary, reason) in [
        ("stranger", by_stranger, "another key"),
        ("tampered", tampered, "changed after it was signed"),
        ("extra", extra, "not signed"),
        ("plain", plain, "not a cleartext-signed message"),
    ] {
        let (c, op) = (canary.clone(), operator.clone());
        let s = launch(name, contact(), move |d| {
            put(d, "operator.pub.asc", &public_armour(&op));
            put(d, "canary.txt.asc", &c);
        })
        .await;
        let f = s.canary().await["canary"].clone();
        assert_eq!((f["present"].clone(), f["verified"].clone()), (json!(true), json!(false)), "{name}: {f}");
        assert_eq!(
            (f["signed"].clone(), f["age_days"].clone(), f["stale"].clone()),
            (Value::Null, Value::Null, json!(true)),
            "{name}: an unverified canary is stale"
        );
        assert!(f["reason"].as_str().is_some_and(|r| r.contains(reason)), "{name}: {f}");
        let r = get(s.addr, "/canary.txt").await;
        assert_eq!((r.status, r.body), (200, canary.into_bytes()), "{name}: served exactly as written, so a reader can check it");
        // The reason is a few words and never the text.
        let status = s.status().await.to_string();
        assert!(!status.contains("All is well") && !status.contains("BEGIN"), "{name}: {status}");
        let log = s.lines().join("\n");
        assert!(log.contains("canary.txt.asc is not verified") && !log.contains("All is well"), "{name}: {log}");
        s.running.stop().await;
    }

    // No key file: the file is served and not verified, and there is no fingerprint.
    let c = good.clone();
    let s = launch("nokey", contact(), move |d| put(d, "canary.txt.asc", &c)).await;
    let status = s.canary().await;
    assert_eq!(status["operator_key"], Value::Null);
    assert_eq!(status["canary"]["verified"], false);
    assert!(status["canary"]["reason"].as_str().is_some_and(|r| r.contains("no operator.pub.asc")), "{status}");
    assert_eq!(get(s.addr, "/canary.txt").await.body, good.as_bytes());
    s.running.stop().await;

    // A key file that is not a key, and one with two keys: no fingerprint, and the files are not verified.
    for (name, text) in [("junk", "this is not a key\n".to_owned()), ("two", format!("{}{}", public_armour(&operator), public_armour(&stranger)))] {
        let c = good.clone();
        let s = launch(name, contact(), move |d| {
            put(d, "operator.pub.asc", &text);
            put(d, "canary.txt.asc", &c);
        })
        .await;
        let status = s.canary().await;
        assert_eq!(status["operator_key"], Value::Null, "{name}");
        assert_eq!(status["canary"]["verified"], false, "{name}");
        assert!(status["canary"]["reason"].as_str().is_some_and(|r| r.contains("operator.pub.asc")), "{name}: {status}");
        s.running.stop().await;
    }
}

#[tokio::test]
async fn a_key_that_did_not_exist_yet_when_it_signed_does_not_verify() {
    // The signature is dated now, the key's creation a month later: the key was not valid at the signature's time.
    let mut params = SecretKeyParamsBuilder::default();
    params
        .version(KeyVersion::V4)
        .key_type(KeyType::Ed25519Legacy)
        .can_certify(true)
        .can_sign(true)
        .primary_user_id("Late <late@example.org>".into());
    params.created_at(Timestamp::from_secs(u32::try_from(now() + 30 * DAY).expect("a time")));
    let key = params.build().expect("key parameters").generate(StdRng::seed_from_u64(5)).expect("a key");
    let s = launch("late", contact(), |d| {
        put(d, "operator.pub.asc", &public_armour(&key));
        put(d, "canary.txt.asc", &clearsign(&key, "Alive.\n"));
    })
    .await;
    let c = s.canary().await;
    assert_eq!(c["operator_key"], fingerprint_hex(&key), "it is the operator's key, and printed");
    assert_eq!((c["canary"]["verified"].clone(), c["canary"]["signed"].clone()), (json!(false), Value::Null), "{c}");
    assert!(c["canary"]["reason"].is_string());
    assert_eq!(get(s.addr, "/canary.txt").await.status, 200, "and still served");
    s.running.stop().await;
}

#[tokio::test]
async fn a_file_over_the_size_cap_or_a_link_is_not_served() {
    let key = secret(1, "Operator <op@example.org>");
    let s = launch("big", contact(), |d| {
        put(d, "operator.pub.asc", &public_armour(&key));
        put(d, "canary.txt.asc", &"x".repeat(64 * 1024 + 1));
        std::fs::write(d.join("elsewhere.txt"), clearsign(&key, "Alive.\n")).expect("written");
        #[cfg(unix)]
        std::os::unix::fs::symlink(d.join("elsewhere.txt"), d.join("mirrors.txt.asc")).expect("a link");
    })
    .await;
    assert_eq!(get(s.addr, "/canary.txt").await.status, 404);
    #[cfg(unix)]
    assert_eq!(get(s.addr, "/mirrors.txt").await.status, 404);
    let c = s.canary().await;
    assert_eq!(c["canary"]["present"], false);
    s.running.stop().await;
}

#[tokio::test]
async fn age_and_stale_follow_the_clock_and_the_sites_number_of_days() {
    let key = secret(1, "Operator <op@example.org>");
    let mut site = contact();
    site.canary_days = 3;
    let s = launch("age", site, |d| {
        put_signed(d, &key);
    })
    .await;
    let signed = chrono::DateTime::parse_from_rfc3339(s.canary().await["canary"]["signed"].as_str().expect("a date")).expect("RFC 3339").timestamp();
    let set_clock = |at: i64| s.clock.store(at, Ordering::Relaxed);
    // Exactly the limit is not past it; a second more is. The status looks at the files again when a minute has gone by.
    set_clock(signed + 3 * DAY);
    let f = s.canary().await["canary"].clone();
    assert_eq!((f["age_days"].clone(), f["stale"].clone(), f["verified"].clone()), (json!(3), json!(false), json!(true)), "{f}");
    set_clock(signed + 3 * DAY + 1);
    let f = s.canary().await["canary"].clone();
    assert_eq!((f["age_days"].clone(), f["stale"].clone()), (json!(3), json!(true)), "{f}");
    set_clock(signed + 40 * DAY + 5);
    let c = s.canary().await;
    assert_eq!((c["canary"]["age_days"].clone(), c["canary"]["stale"].clone()), (json!(40), json!(true)));
    assert_eq!((c["mirrors"]["age_days"].clone(), c["mirrors"]["stale"].clone()), (json!(40), json!(true)), "the mirrors list ages too");
    s.running.stop().await;
}

#[tokio::test]
async fn a_stale_canary_is_logged_once_a_day() {
    let key = secret(1, "Operator <op@example.org>");
    let s = launch("log", contact(), |d| {
        put_signed(d, &key);
    })
    .await;
    let signed = chrono::DateTime::parse_from_rfc3339(s.canary().await["canary"]["signed"].as_str().expect("a date")).expect("RFC 3339").timestamp();
    let said = |s: &Fixture| s.lines().iter().filter(|l| l.contains("the canary is ") && l.contains(" days old")).count();
    assert_eq!(said(&s), 0, "a fresh canary says nothing");
    // The first moment of a day at least 15 days on: stale (14 is the default), and said once.
    let day = (signed + 15 * DAY).div_euclid(DAY) * DAY + DAY;
    s.clock.store(day, Ordering::Relaxed);
    let age = s.canary().await["canary"]["age_days"].as_i64().expect("an age");
    assert!(age >= 15);
    assert_eq!(said(&s), 1);
    assert!(s.lines().iter().any(|l| *l == format!("the canary is {age} days old")), "{:?}", s.lines());
    // The same day, however often it is looked at: no more.
    for hours in [1, 5, 9] {
        s.clock.store(day + hours * 3600, Ordering::Relaxed);
        s.canary().await;
        get(s.addr, "/canary.txt").await;
    }
    assert_eq!(said(&s), 1);
    // The next day: once more, with the new age.
    s.clock.store(day + DAY + 120, Ordering::Relaxed);
    // The new age is read back, not worked out: a canary signed in the two minutes after midnight UTC is a day older still 120
    // seconds on (the test once failed on CI that way, at 00:00:51).
    let next = s.canary().await["canary"]["age_days"].as_i64().expect("an age");
    assert!(next > age, "{next} after {age}");
    assert_eq!(said(&s), 2);
    assert!(s.lines().iter().any(|l| *l == format!("the canary is {next} days old")), "{:?}", s.lines());
    s.running.stop().await;
}

#[tokio::test]
async fn a_changed_file_is_picked_up_once_a_minute() {
    let key = secret(1, "Operator <op@example.org>");
    let s = launch("changed", contact(), |d| {
        put_signed(d, &key);
    })
    .await;
    let old = std::fs::read(s.data.join("canary.txt.asc")).expect("read");
    assert_eq!(get(s.addr, "/canary.txt").await.body, old);

    // A new canary, with a new modification time: not looked at for a minute.
    let new = clearsign(&key, "Canary, week 51.\nStill nothing to report.\n");
    s.write("canary.txt.asc", &new);
    std::fs::File::options()
        .write(true)
        .open(s.data.join("canary.txt.asc"))
        .and_then(|f| f.set_modified(SystemTime::now() + Duration::from_secs(30)))
        .expect("a later modification time");
    assert_eq!(get(s.addr, "/canary.txt").await.body, old, "within the minute the old one is served");
    s.advance(59);
    assert_eq!(get(s.addr, "/canary.txt").await.body, old, "59 seconds on, still");
    s.advance(2);
    assert_eq!(get(s.addr, "/canary.txt").await.body, new.as_bytes(), "a minute on, the new one");
    assert_eq!(s.canary().await["canary"]["verified"], true);

    // A file taken away is a 404; one added is served.
    std::fs::remove_file(s.data.join("canary.txt.asc")).expect("removed");
    s.advance(61);
    assert_eq!(get(s.addr, "/canary.txt").await.status, 404);
    assert_eq!(s.canary().await["canary"]["present"], false);
    std::fs::remove_file(s.data.join("mirrors.txt.asc")).expect("removed");
    s.advance(61);
    assert_eq!(get(s.addr, "/mirrors.txt").await.status, 404);
    s.write("mirrors.txt.asc", &clearsign(&key, "Mirror: none.\n"));
    s.advance(61);
    assert_eq!(get(s.addr, "/mirrors.txt").await.status, 200);

    // The key changed: both files are judged again, against the new key.
    s.write("operator.pub.asc", &public_armour(&secret(2, "Someone <else@example.org>")));
    s.advance(61);
    let c = s.canary().await;
    assert_eq!(c["mirrors"]["verified"], false);
    assert!(c["mirrors"]["reason"].as_str().is_some_and(|r| r.contains("another key")), "{c}");
    assert_ne!(c["operator_key"], fingerprint_hex(&key));
    assert!(s.lines().join("\n").contains(c["operator_key"].as_str().expect("a fingerprint")), "the new fingerprint is printed");
    s.running.stop().await;
}

#[tokio::test]
async fn the_status_with_a_canary_matches_its_schema() {
    // The same small checker as `status.rs` would be a copy; here the keys and kinds the schema file states are checked directly.
    let schema: Value = serde_json::from_str(include_str!("../../../docs/status.schema.json")).expect("JSON");
    let key = secret(1, "Operator <op@example.org>");
    let s = launch("schema", contact(), |d| {
        put_signed(d, &key);
    })
    .await;
    let c = s.canary().await;
    let defs = &schema["$defs"]["signedFile"];
    let allowed: Vec<&str> = defs["properties"].as_object().expect("properties").keys().map(String::as_str).collect();
    for which in ["canary", "mirrors"] {
        let keys: Vec<&str> = c[which].as_object().expect("an object").keys().map(String::as_str).collect();
        for required in defs["required"].as_array().expect("required").iter().filter_map(Value::as_str) {
            assert!(keys.contains(&required), "{which} lacks {required}");
        }
        assert!(keys.iter().all(|k| allowed.contains(k)), "{which}: {keys:?}");
    }
    assert!(schema["required"].as_array().expect("required").iter().any(|r| r == "canary"));
    s.running.stop().await;
}

#[tokio::test]
async fn an_onion_site_serves_them_too() {
    let key = secret(1, "Operator <op@example.org>");
    let mut written = (String::new(), String::new());
    let mut site = contact();
    site.profile = Profile::Onion;
    let s = launch_with("onion", site, |d| written = put_signed(d, &key), |o| o.onion = true).await;
    for (path, text) in [("/canary.txt", &written.0), ("/mirrors.txt", &written.1)] {
        let mut raw = b"PROXY TCP6 fc00:dead:beef:4dad::0:2a ::1 65535 80\r\n".to_vec();
        raw.extend(format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").into_bytes());
        let r = parse(&exchange(s.addr, &raw).await, false);
        assert_eq!(r.status, 200, "{path}");
        assert_eq!(r.body, text.as_bytes());
        assert_eq!(r.header("content-type"), Some("text/plain; charset=utf-8"));
        assert_eq!(r.header("x-frame-options"), Some("DENY"), "the onion headers are there as on any page");
    }
    // And without Tor's line, like any other request, it is closed.
    let raw = b"GET /canary.txt HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n";
    assert!(exchange(s.addr, raw).await.is_empty());
    s.running.stop().await;
}

/// The contact site with the part that says when the operator signed, and nothing for signing in.
fn telling(days: u16) -> Site {
    let mut site = contact();
    site.canary_days = days;
    // Accounts of its own, so that a part for signing in would set a cookie.
    let kind = webcraft_model::ProviderKind::Local { sign_up: webcraft_model::SignUp::Open };
    site.backend.auth.push(webcraft_model::Provider { id: "local".into(), kind, label: "Here".into() });
    let part = webcraft_model::Tag::Served { part: webcraft_model::ServedPart::Canary };
    let main = site.pages[0].body.iter_mut().find(|e| e.tag == webcraft_model::Tag::Main).expect("the page's content");
    main.children.push(webcraft_model::Element::new(part, "Canary"));
    site
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_page_says_when_the_operator_signed_and_warns_from_the_first_second_that_it_is_too_old() {
    let key = secret(1, "Op <op@test.invalid>");
    let f = launch("page", telling(2), |_| {}).await;
    let page = async || {
        let r = get(f.addr, "/").await;
        assert_eq!(r.status, 200);
        assert_eq!(r.header("set-cookie"), None, "nothing here needs one");
        let text = r.text().replace("&#39;", "'");
        assert!(!text.contains("test.invalid"), "the key's address is on the page: {text}");
        text
    };
    let none = page().await;
    assert!(none.contains("no signed statement here now") && !none.contains("Read the statement"), "{none}");

    // Its file, with no key to check it with, then with the operator's.
    f.write("canary.txt.asc", &clearsign(&key, "All is well.\n"));
    f.advance(61);
    let no_key = page().await;
    assert!(no_key.contains("doesn't have the operator's key") && no_key.contains("did not check"), "{no_key}");
    f.write("operator.pub.asc", &public_armour(&key));
    f.advance(61);
    let good = page().await;
    assert!(good.contains("The operator's key signed the statement on ") && good.contains("less than a day ago"), "{good}");
    assert!(good.contains("href=\"/canary.txt\"") && good.contains("This same site checked") && !good.contains("Don't rely"), "{good}");

    // Two days are allowed: at the last second it is recent, and a second later it is not.
    let signed =
        f.canary().await["canary"]["signed"].as_str().and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok()).expect("a time").timestamp();
    f.clock.store(signed + 2 * DAY, Ordering::Relaxed);
    let last_second = page().await;
    assert!(last_second.contains("2 days ago") && !last_second.contains("too old"), "{last_second}");
    f.advance(1);
    let old = page().await;
    assert!(old.contains("That is too old: a new one was due after 2 days. Don't rely on it."), "{old}");

    // Changed after it was signed.
    f.write("canary.txt.asc", &clearsign(&key, "All is well.\n").replace("All is well.", "All is fine."));
    f.advance(61);
    assert!(page().await.contains("doesn't show that the operator signed it"));
    // Another key's, and a key file that holds none.
    let other = secret(2, "Someone <else@test.invalid>");
    f.write("canary.txt.asc", &clearsign(&other, "All is well.\n"));
    f.advance(61);
    assert!(page().await.contains("doesn't show that the operator signed it"));
    f.write("operator.pub.asc", "not a key");
    f.advance(61);
    assert!(page().await.contains("doesn't have the operator's key"));
    // And gone again.
    std::fs::remove_file(f.data.join("canary.txt.asc")).expect("removed");
    f.advance(61);
    assert!(page().await.contains("no signed statement here now"));
    f.running.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_canary_from_a_day_that_hasn_t_come_assures_nothing_until_it_does() {
    let key = secret(1, "Op <op@test.invalid>");
    let f = launch("ahead", telling(2), |d| {
        put_signed(d, &key);
    })
    .await;
    let signed =
        f.canary().await["canary"]["signed"].as_str().and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok()).expect("a time").timestamp();
    // No file changes: only the server's clock says that it was signed 11 minutes from now.
    f.clock.store(signed - 660, Ordering::Relaxed);
    let ahead = f.canary().await["canary"].clone();
    assert_eq!((&ahead["verified"], &ahead["stale"]), (&json!(false), &json!(true)), "{ahead}");
    assert!(ahead["reason"].as_str().is_some_and(|r| r.contains("hasn't come yet")), "{ahead}");
    assert!(get(f.addr, "/").await.text().contains("t rely on it."));
    // A signer's clock may be a little ahead, and a day that has come is come.
    f.clock.store(signed - 590, Ordering::Relaxed);
    assert_eq!(f.canary().await["canary"]["verified"], json!(true));
    let said = f.lines().iter().filter(|l| l.contains("canary.txt.asc is signed by the operator's key")).count();
    assert_eq!(said, 2, "once at the start and once when it was so again, not at each look: {:?}", f.lines());
    f.running.stop().await;
}
