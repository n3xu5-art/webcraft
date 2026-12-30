//! WC-35a: sealing what a visitor sends (`docs/design.md` §27), end to end: a real server, real files, keys made here with rPGP, and real
//! GnuPG where it is installed (always in CI). The cryptography's own tests are in `src/seal_tests.rs`.

mod common;

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{open, public, secret};
use pgp::composed::ArmorOptions;
use serde_json::{Value, json};
use sqlx::Row;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use webcraft_model::Site;
use webcraft_model::file::from_json;
use webcraft_serve::{MessageSeams, Options, Running, start};

const LEDGER: &str = include_str!("../../../docs/dogfood/quiet-ledger/ledger.webcraft");
/// 2026-12-11 12:00 UTC. The GnuPG test keys are judged against it.
const NOW: i64 = 1_796_990_400;
const DAY: i64 = 86_400;
/// A word only a visitor could have sent: it must be in no file, no log line and no status.
const MARK: &str = "TIPMARKER77413";

struct Fx {
    running: Running,
    addr: SocketAddr,
    status: SocketAddr,
    clock: Arc<AtomicI64>,
    log: Arc<Mutex<Vec<String>>>,
}

impl Fx {
    fn log(&self) -> String {
        self.log.lock().map(|l| l.join("\n")).unwrap_or_default()
    }
    fn set_clock(&self, t: i64) {
        self.clock.store(t, Ordering::SeqCst);
    }
    async fn tip(&self, body: &str) -> (u16, String) {
        let body = body.replace(' ', "+");
        let head = "Host: localhost\r\nConnection: close\r\nContent-Type: application/x-www-form-urlencoded";
        http(self.addr, &format!("POST /tip HTTP/1.1\r\n{head}\r\nContent-Length: {}\r\n\r\n{body}", body.len())).await
    }
    async fn sealing(&self) -> Value {
        let ask = format!("GET {} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n", webcraft_serve::STATUS_PATH);
        let (_, body) = http(self.status, &ask).await;
        assert!(!body.contains("test.invalid") && !body.contains(MARK), "{body}");
        serde_json::from_str::<Value>(&body).expect("json")["sealing"]["tips"].clone()
    }
}

async fn http(addr: SocketAddr, raw: &str) -> (u16, String) {
    let (status, _, body) = answer(addr, raw).await;
    (status, body)
}

/// The status, the rest of the head in small letters, and the body.
async fn answer(addr: SocketAddr, raw: &str) -> (u16, String, String) {
    let mut stream = TcpStream::connect(addr).await.expect("connects");
    stream.write_all(raw.as_bytes()).await.expect("sends");
    let mut got = Vec::new();
    tokio::time::timeout(Duration::from_secs(10), stream.read_to_end(&mut got)).await.expect("in time").expect("answers");
    let text = String::from_utf8_lossy(&got).into_owned();
    let (head, body) = text.split_once("\r\n\r\n").expect("a whole head");
    (head.split(' ').nth(1).and_then(|s| s.parse().ok()).expect("a status"), head.to_ascii_lowercase(), body.to_owned())
}

fn folder(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("sealing-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn put_keys(data: &Path, text: &str) {
    std::fs::create_dir_all(data.join("seal")).expect("makes the folder");
    std::fs::write(data.join("seal/tips.pub.asc"), text).expect("writes the keys");
}

/// The Quiet Ledger's onion version, without the profile that only `--onion` serves. With `split` false it is one service.
fn ledger(split: bool) -> Site {
    let mut site = from_json(LEDGER).expect("opens").version("onion").expect("the mirror");
    site.profile = Default::default();
    if !split {
        site.backend.services.clear();
        site.backend.front = None;
    }
    site
}

async fn try_start(site: Site, data: &Path, now: i64) -> Result<Fx, String> {
    let log = Arc::new(Mutex::new(Vec::new()));
    let sink = log.clone();
    let clock = Arc::new(AtomicI64::new(now));
    let ticking = clock.clone();
    let mut options = Options::new("127.0.0.1:0".parse().expect("an address"), data);
    options.status = Some("127.0.0.1:0".parse().expect("an address"));
    options.clock = Arc::new(move || ticking.load(Ordering::SeqCst));
    options.message_seams = MessageSeams { poll: Duration::from_millis(30), ..MessageSeams::default() };
    options.log = Arc::new(move |line| {
        if let Ok(mut lines) = sink.lock() {
            lines.push(line.to_owned());
        }
    });
    let running = start(site, options).await.map_err(|e| e.to_string())?;
    let (addr, status) = (running.addr(), running.status_addr().expect("a status address"));
    Ok(Fx { running, addr, status, clock, log })
}

async fn tips(dir: &Path) -> Vec<String> {
    let url = format!("sqlite://{}?mode=ro", dir.join("site.db").display());
    let pool = sqlx::SqlitePool::connect(&url).await.expect("opens the database");
    let rows = sqlx::query("SELECT tip FROM tips ORDER BY rowid").fetch_all(&pool).await.expect("reads");
    pool.close().await;
    rows.iter().map(|r| r.get::<String, _>(0)).collect()
}

async fn until_tips(dir: &Path, wanted: usize) -> Vec<String> {
    for _ in 0..250 {
        let found = tips(dir).await;
        if found.len() == wanted {
            return found;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    panic!("gave up waiting for {wanted} tips");
}

/// Every file under `dir` that holds `needle`, by path.
fn holding(dir: &Path, needle: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(dir) = todo.pop() {
        for entry in std::fs::read_dir(&dir).expect("reads").flatten() {
            let path = entry.path();
            if path.is_dir() {
                todo.push(path);
            } else if std::fs::read(&path).is_ok_and(|b| b.windows(needle.len()).any(|w| w == needle.as_bytes())) {
                found.push(path.display().to_string());
            }
        }
    }
    found
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_tip_is_readable_nowhere_but_with_the_key() {
    for split in [true, false] {
        let data = folder(if split { "trace-split" } else { "trace-one" });
        let (key, spare) = (secret(1), secret(2));
        put_keys(&data, &format!("{}{}", public(&key), public(&spare)));
        let now = chrono::Utc::now().timestamp() + 60;
        let s = try_start(ledger(split), &data, now).await.expect("starts");
        let (status, page) = s.tip(&format!("message={MARK} is the name&contact=wren-{MARK}")).await;
        assert_eq!(status, 200, "{page}");
        assert!(page.contains("Thank you") && !page.contains(MARK));
        let dir = if split { data.join("services/tips") } else { data.clone() };
        let found = until_tips(&dir, 1).await;
        // While it runs, with the write-ahead log there, and after it stops.
        assert_eq!(holding(&data, MARK), Vec::<String>::new(), "running, split {split}");
        assert_eq!(s.sealing().await["sealed"], 1);
        // Accepted, and said: no key is post-quantum yet (Nova, 2026-12-11).
        assert_eq!(s.sealing().await["keys"][0]["post_quantum"], false);
        assert!(s.log().contains("not post-quantum"), "{}", s.log());
        let log = s.log();
        assert!(!log.contains(MARK) && !log.contains("test.invalid"), "{log}");
        s.running.stop().await;
        assert_eq!(holding(&data, MARK), Vec::<String>::new(), "stopped, split {split}");
        // And it is all there for either key.
        for key in [&key, &spare] {
            let text = open(key, &found[0]);
            assert!(text.starts_with(&format!("message:\n    {MARK} is the name\ncontact:\n    wren-{MARK}\n")), "{text}");
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_trace_test_finds_a_tip_that_isnt_sealed() {
    // The same look at the same kind of site, storing as sites did before sealing: the check above can fail.
    let shop = include_str!("../../../docs/examples/wc26a/shop.webcraft");
    let data = folder("control");
    let s = try_start(from_json(shop).expect("opens"), &data, NOW).await.expect("starts");
    let body = format!("item={MARK}&email=a%40example.org");
    let head = "Host: localhost\r\nConnection: close\r\nContent-Type: application/x-www-form-urlencoded";
    http(s.addr, &format!("POST /order HTTP/1.1\r\n{head}\r\nContent-Length: {}\r\n\r\n{body}", body.len())).await;
    tokio::time::sleep(Duration::from_millis(700)).await;
    s.running.stop().await;
    let found = holding(&data, MARK);
    assert!(found.iter().any(|f| f.ends_with("orders/site.db")), "{found:?}");
    // The sender's copy is overwritten now, though: deleted rows no longer linger (`secure_delete` and the cut log).
    assert!(!found.iter().any(|f| f.contains("/web/")), "{found:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn with_no_key_left_the_tip_is_refused_and_nothing_is_kept() {
    let data = folder("expires");
    // This key's subkey ends on 2027-01-01, 20.5 days after NOW.
    put_keys(&data, include_str!("../../seal/tests/keys/ending.asc"));
    let s = try_start(ledger(true), &data, NOW).await.expect("starts");
    assert!(s.log().contains("ends in 20 days"), "{}", s.log());
    assert!(s.log().contains("holds one key: if it is lost"), "{}", s.log());
    assert_eq!(s.tip("message=one").await.0, 200);
    until_tips(&data.join("services/tips"), 1).await;
    s.set_clock(NOW + 21 * DAY);
    let (status, page) = s.tip(&format!("message={MARK}")).await;
    assert_eq!(status, 503, "{page}");
    assert!(page.contains("nothing was saved") && !page.contains(MARK), "{page}");
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(tips(&data.join("services/tips")).await.len(), 1);
    assert_eq!(holding(&data, MARK), Vec::<String>::new());
    let mail = std::fs::read_dir(data.join("outbox")).expect("reads").count();
    assert_eq!(mail, 1, "only the first tip was told of");
    let sealing = s.sealing().await;
    assert_eq!((&sealing["sealed"], &sealing["failed"], &sealing["keys"][0]["usable"]), (&json!(1), &json!(1), &json!(false)), "{sealing}");
    assert!(s.log().contains("no key for tips can be used"), "{}", s.log());
    // A good key in the file is taken up, with no restart.
    put_keys(&data, include_str!("../../seal/tests/keys/good.asc"));
    s.set_clock(NOW + 21 * DAY + 61);
    assert_eq!(s.tip("message=three").await.0, 200);
    until_tips(&data.join("services/tips"), 2).await;
    s.running.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_changed_file_counts_at_once_and_a_broken_one_leaves_the_keys_in_use() {
    let data = folder("changes");
    put_keys(&data, &[include_str!("../../seal/tests/keys/good.asc"), include_str!("../../seal/tests/keys/rsa.asc")].concat());
    let s = try_start(ledger(true), &data, NOW).await.expect("starts");
    assert_eq!(s.sealing().await["keys"].as_array().map(Vec::len), Some(2));
    put_keys(&data, "half a key");
    s.set_clock(NOW + 61);
    let broken = s.sealing().await;
    assert_eq!(broken["keys"].as_array().map(Vec::len), Some(2));
    assert!(broken["file_fault"].as_str().is_some_and(|f| f.contains("no armoured public key")), "{broken}");
    assert_eq!(s.tip("message=still").await.0, 200);
    std::fs::remove_file(data.join("seal/tips.pub.asc")).expect("removes it");
    s.set_clock(NOW + 122);
    assert_eq!(s.sealing().await["file_fault"], "isn't there");
    assert_eq!(s.tip("message=still").await.0, 200);
    // The same key, revoked: a file that reads is believed.
    put_keys(&data, include_str!("../../seal/tests/keys/revokedprimary.asc"));
    s.set_clock(NOW + 183);
    let revoked = s.sealing().await;
    assert_eq!((&revoked["keys"][0]["usable"], &revoked["keys"][0]["reason"]), (&json!(false), &json!("it was revoked")), "{revoked}");
    assert_eq!(s.tip("message=no").await.0, 503);
    s.running.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn it_doesnt_start_unless_every_key_works() {
    let good = include_str!("../../seal/tests/keys/good.asc");
    let private = secret(3).to_armored_string(ArmorOptions::default()).expect("armours");
    let cases = [
        (None, "isn't there"),
        (Some(String::new()), "no armoured public key"),
        (Some(format!("{good}{private}")), "a SECRET key"),
        (Some(format!("{good}{}", include_str!("../../seal/tests/keys/expiredprimary.asc"))), "it has expired"),
        (Some(format!("{good}{}", include_str!("../../seal/tests/keys/revokedprimary.asc"))), "it was revoked"),
        (Some(format!("{good}{}", include_str!("../../seal/tests/keys/expiredsub.asc"))), "can be encrypted to now"),
        (Some(include_str!("../../seal/tests/keys/signonly.asc").to_owned()), "can be encrypted to now"),
        // One block that holds a good key and one that can't be read: the spare that wouldn't have been there.
        (Some(include_str!("../../seal/tests/keys/pair-one-unread.asc").to_owned()), "a part that can't be used here"),
        (Some(format!("{good}{}", include_str!("../../seal/tests/keys/brainpool.asc"))), "a part that can't be used here"),
    ];
    for (i, (keys, says)) in cases.into_iter().enumerate() {
        let data = folder(&format!("refused-{i}"));
        if let Some(keys) = keys {
            put_keys(&data, &keys);
        }
        let why = try_start(ledger(true), &data, NOW).await.err().expect(says);
        assert!(why.contains(says) && why.contains("seal/tips.pub.asc") && !why.contains("test.invalid"), "{why}");
    }
    // A link in place of the file isn't followed.
    #[cfg(unix)]
    {
        let data = folder("refused-link");
        std::fs::create_dir_all(data.join("seal")).expect("makes it");
        std::fs::write(data.join("elsewhere.asc"), good).expect("writes");
        std::os::unix::fs::symlink(data.join("elsewhere.asc"), data.join("seal/tips.pub.asc")).expect("links");
        assert!(try_start(ledger(true), &data, NOW).await.err().is_some_and(|w| w.contains("isn't a plain file")));
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_tip_too_long_to_hide_is_refused_and_a_large_one_crosses_the_services() {
    let data = folder("long");
    let key = secret(1);
    put_keys(&data, &public(&key));
    let s = try_start(ledger(true), &data, chrono::Utc::now().timestamp() + 60).await.expect("starts");
    // 10,000 line ends (the most characters the field takes) grow past 64 KiB only with the indents, which are 5 bytes a line.
    let (status, page) = s.tip(&format!("message=.{}", "%0A".repeat(9_999))).await;
    assert_eq!(status, 200, "50 KB of lines fits: {page}");
    let found = until_tips(&data.join("services/tips"), 1).await;
    assert!(found[0].len() > 64 * 1024 && open(&key, &found[0]).len() == 64 * 1024);
    s.running.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_spare_that_cant_be_encrypted_to_doesnt_stop_the_form() {
    let data = folder("bad-spare");
    let good = include_str!("../../seal/tests/keys/good.asc");
    put_keys(&data, good);
    let s = try_start(ledger(true), &data, NOW).await.expect("starts");
    // It reads, and looks as usable as any other, until something is encrypted to it.
    put_keys(&data, &format!("{good}{}", include_str!("../../seal/tests/keys/brainpool.asc")));
    s.set_clock(NOW + 61);
    let (status, page) = s.tip("message=still").await;
    assert_eq!(status, 200, "{page}");
    let sealing = s.sealing().await;
    assert!(sealing["file_fault"].as_str().is_some_and(|f| f.contains("a part that can't be used here")), "{sealing}");
    assert_eq!(sealing["keys"].as_array().map(Vec::len), Some(1), "the keys in use are the ones from before");
    s.running.stop().await;
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_key_put_in_place_with_the_same_size_and_time_is_noticed() {
    let data = folder("same-stamp");
    // Two keys of one kind, whose armour is as long.
    let (one, two) = (public(&secret(1)), public(&secret(2)));
    assert_eq!(one.len(), two.len());
    let now = chrono::Utc::now().timestamp() + 60;
    put_keys(&data, &one);
    let file = data.join("seal/tips.pub.asc");
    let modified = std::fs::metadata(&file).and_then(|m| m.modified()).expect("a time");
    let s = try_start(ledger(true), &data, now).await.expect("starts");
    let before = s.sealing().await["keys"][0]["fingerprint"].clone();
    put_keys(&data, &two);
    std::fs::File::options().write(true).open(&file).and_then(|f| f.set_modified(modified)).expect("sets the time");
    s.set_clock(now + 61);
    assert_ne!(s.sealing().await["keys"][0]["fingerprint"], before);
    s.running.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_is_too_long_to_send_on_is_refused_as_the_senders_and_nothing_is_kept() {
    // Two lists, and both sealed values in one message: a tip near the limit is too much for it.
    let mut file: Value = serde_json::from_str(LEDGER).expect("json");
    let flows = file["site"]["backend"]["flows"].as_array_mut().expect("flows");
    let sealed = json!({"name": "copy", "kind": {"type": "sealed"}});
    for flow in flows.iter_mut() {
        if flow["id"] == "take_tip" {
            flow["trigger"]["fields"].as_array_mut().expect("fields").push(sealed.clone());
        }
        if flow["id"] == "tip_form" {
            let mut also = flow["nodes"][0].clone();
            also["id"] = json!("also");
            flow["start"] = json!("also");
            also["next"] = json!({"next": "seal"});
            flow["nodes"][1]["inputs"]["copy"] = json!({"node": "also", "output": "sealed"});
            flow["nodes"].as_array_mut().expect("nodes").push(also);
        }
    }
    let mut site = from_json(&file.to_string()).expect("opens").version("onion").expect("the mirror");
    site.profile = Default::default();
    let data = folder("two-seals");
    put_keys(&data, include_str!("../../seal/tests/keys/good.asc"));
    let s = try_start(site, &data, NOW).await.expect("starts");
    assert_eq!(s.tip("message=short").await.0, 200);
    until_tips(&data.join("services/tips"), 1).await;
    let (status, page) = s.tip(&format!("message={MARK}{}", "%0A".repeat(9_000))).await;
    assert_eq!(status, 400, "{page}");
    assert!(page.contains("too long") && !page.contains(MARK), "{page}");
    assert_eq!(holding(&data, MARK), Vec::<String>::new());
    s.running.stop().await;
}

/// GnuPG itself opens what `serve` stored. In CI it must be there; elsewhere the test says it was skipped.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn real_gnupg_opens_a_stored_tip() {
    use std::process::Command;
    // Short, since GnuPG's agent makes a socket in it, and a socket's path has a limit.
    let home = std::env::temp_dir().join(format!("wcs{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).expect("makes it");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&home, std::fs::Permissions::from_mode(0o700)).expect("only ours");
    }
    let gpg = |args: &[&str]| {
        Command::new("gpg")
            .env("GNUPGHOME", &home)
            .args(["--batch", "--quiet", "--yes", "--pinentry-mode", "loopback", "--passphrase", ""])
            .args(args)
            .output()
    };
    match gpg(&["--version"]) {
        Ok(out) if out.status.success() => {}
        _ if std::env::var_os("CI").is_some() && cfg!(target_os = "linux") => panic!("GnuPG has to be there in CI"),
        _ => {
            eprintln!("skipped: GnuPG isn't installed");
            return;
        }
    }
    let made = gpg(&["--quick-gen-key", "wren@test.invalid", "default", "default", "never"]).expect("runs");
    assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
    let keys = gpg(&["--armor", "--export", "wren@test.invalid"]).expect("runs").stdout;
    let data = folder("gnupg");
    put_keys(&data, &String::from_utf8(keys).expect("armour is text"));
    let s = try_start(ledger(true), &data, chrono::Utc::now().timestamp() + 60).await.expect("starts");
    assert_eq!(s.tip(&format!("message={MARK}%0Acontact:%0A    forged&contact=")).await.0, 200);
    let found = until_tips(&data.join("services/tips"), 1).await;
    s.running.stop().await;
    let file = home.join("tip.asc");
    std::fs::write(&file, &found[0]).expect("writes");
    let opened = gpg(&["--decrypt", &file.display().to_string()]).expect("runs");
    let text = String::from_utf8_lossy(&opened.stdout).into_owned();
    let _ = Command::new("gpgconf").env("GNUPGHOME", &home).args(["--kill", "all"]).output();
    let _ = std::fs::remove_dir_all(&home);
    assert!(opened.status.success(), "{}", String::from_utf8_lossy(&opened.stderr));
    assert!(text.starts_with(&format!("message:\n    {MARK}\n    contact:\n        forged\ncontact:\n")), "{text}");
}

/// WC-37c: what `parcel make --need open-tips` reads, from the service that owns the collection: the sealed values only, newest first, each
/// one opened by the key.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_sealed_tips_are_read_for_a_parcel_from_the_service_that_keeps_them() {
    for split in [true, false] {
        let data = folder(if split { "parcel-split" } else { "parcel-one" });
        let (key, spare) = (secret(1), secret(2));
        put_keys(&data, &format!("{}{}", public(&key), public(&spare)));
        let s = try_start(ledger(split), &data, chrono::Utc::now().timestamp() + 60).await.expect("starts");
        // Newest means last stored, and messages between services aren't ordered (their flows run side by side), so each tip is waited for
        // before the next is sent: three at once could be stored in any order.
        let dir = if split { data.join("services/tips") } else { data.clone() };
        for n in 1..=3 {
            assert_eq!(s.tip(&format!("message=tip {n} {MARK}")).await.0, 200);
            until_tips(&dir, n).await;
        }
        s.running.stop().await;
        let site = ledger(split);
        let found = tokio::task::spawn_blocking({
            let (site, data) = (site.clone(), data.clone());
            move || webcraft_serve::admin::sealed_values(&site, &data, "tips", "tip", 2, None)
        })
        .await
        .expect("joins")
        .expect("read");
        assert_eq!((found.values.len(), found.left, found.skipped), (2, 1, 0), "split {split}");
        assert!(open(&key, &found.values[0].1).starts_with(&format!("message:\n    tip 3 {MARK}")), "newest first");
        assert!(open(&spare, &found.values[1].1).starts_with(&format!("message:\n    tip 2 {MARK}")));
        // And the older one, for another parcel: every tip can go in one.
        let older = tokio::task::spawn_blocking({
            let (site, data, from) = (site.clone(), data.clone(), found.values[1].0.clone());
            move || webcraft_serve::admin::sealed_values(&site, &data, "tips", "tip", 2, Some(&from))
        })
        .await
        .expect("joins")
        .expect("read");
        assert_eq!((older.values.len(), older.left, older.skipped), (1, 0, 0), "split {split}");
        assert!(open(&key, &older.values[0].1).starts_with(&format!("message:\n    tip 1 {MARK}")));
        // Only a sealed field.
        let refused = tokio::task::spawn_blocking(move || webcraft_serve::admin::sealed_values(&site, &data, "reviews", "text", 10, None))
            .await
            .expect("joins")
            .expect_err("refused");
        assert!(refused.to_string().contains("isn't sealed"), "{refused}");
    }
}

/// What the tip form's page says, with the part that shows the keys on it.
async fn page_says(s: &Fx) -> String {
    let (status, head, page) = answer(s.addr, "GET /tipline.html HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").await;
    assert_eq!(status, 200, "{page}");
    assert!(!head.contains("set-cookie"), "nothing here needs one: {head}");
    assert!(!page.contains("test.invalid"), "a key's address is on the page: {page}");
    page
}

/// The ledger with `part` before the form of its tipline.
fn telling(part: webcraft_model::ServedPart) -> Site {
    let mut site = ledger(true);
    let page = site.pages.iter_mut().find(|p| p.slug == "tipline").expect("the page");
    page.body[1].children.insert(0, webcraft_model::Element::new(webcraft_model::Tag::Served { part }, "Keys"));
    site
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_page_says_who_can_open_a_tip_and_that_the_form_is_closed_when_nobody_could() {
    let ending = include_str!("../../seal/tests/keys/ending.asc");
    let good = include_str!("../../seal/tests/keys/good.asc");
    let data = folder("says");
    put_keys(&data, &format!("{good}{ending}"));
    let s = try_start(telling(webcraft_model::ServedPart::SealedKeys), &data, NOW).await.expect("starts");
    let page = page_says(&s).await;
    assert!(s.log().contains("can be opened with the key") && !s.log().contains("test.invalid"), "{}", s.log());
    assert!(page.contains("There are 2 keys") && page.contains("Key 2: ") && page.contains("They can see that something was sent"), "{page}");
    // One has ended.
    s.set_clock(NOW + 21 * DAY);
    let page = page_says(&s).await;
    assert!(page.contains("One key opens it.") && !page.contains("Key 2: "), "{page}");
    // Only the ended one is left.
    put_keys(&data, ending);
    s.set_clock(NOW + 21 * DAY + 61);
    let page = page_says(&s).await;
    assert!(page.contains("This form is closed at the moment") && !page.contains("locked before") && !page.contains("Key 1: "), "{page}");
    assert_eq!(s.tip("message=one").await.0, 503, "and it is");
    s.running.stop().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_page_shows_no_fingerprint_unless_the_designer_chose_so_and_no_cookie_is_set() {
    let data = folder("quiet");
    put_keys(&data, include_str!("../../seal/tests/keys/ending.asc"));
    let s = try_start(telling(webcraft_model::ServedPart::Sealed), &data, NOW).await.expect("starts");
    let page = page_says(&s).await;
    // It ends as 2027 starts (UTC), so 2026 has its last day.
    assert!(page.contains("One key opens it.") && page.contains("The key can be used until ") && !page.contains("Key 1: "), "{page}");
    assert!(page.contains("2026.</p>") && !page.contains("2027.</p>"), "{page}");
    // A file that was damaged while the site runs leaves the keys as they were: the form is open, and the page says so.
    put_keys(&data, "not a key");
    s.set_clock(NOW + 61);
    let page = page_says(&s).await;
    assert!(page.contains("One key opens it."), "{page}");
    assert_eq!(s.tip("message=one").await.0, 200);
    s.running.stop().await;
}
