//! Pictures that a flow seals (WC-48c, `docs/design.md` §47.3), with the tipline sample on a real server: what is on the disk, who opens a photo and
//! with what, and that nothing is kept when nothing can be sealed.

mod common;

use std::io::Cursor;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

use common::{public, request, secret};
use image::{ImageDecoder, ImageFormat, ImageReader, Rgb, RgbImage};
use pgp::composed::{Message, SignedSecretKey};
use pgp::types::Password;
use serde_json::{Value, json};
use webcraft_model::Site;
use webcraft_model::file::from_json;
use webcraft_serve::{Options, Running, start};

const TIPLINE: &str = include_str!("../../../samples/tipline/tipline.webcraft");
const EDGE: &str = "an-edge-that-is-in-no-photo";
/// Where the photo was taken, as its camera wrote it.
const PLACE: &[u8] = b"GPS 52.5163 13.3777";

struct Server {
    running: Running,
    addr: SocketAddr,
    data: PathBuf,
    clock: Arc<AtomicI64>,
    log: Arc<Mutex<Vec<String>>>,
}

/// The tipline, without the profile that only `--onion` serves, after `change` to its file.
fn tipline(change: impl FnOnce(&mut Value)) -> Site {
    let mut file: Value = serde_json::from_str(TIPLINE).expect("JSON");
    file["site"].as_object_mut().expect("a site").remove("profile");
    change(&mut file["site"]);
    from_json(&file.to_string()).unwrap_or_else(|why| panic!("{why}"))
}

/// Serves `site`, sealing to `keys`.
async fn launch(name: &str, keys: &str, now: i64, site: Site) -> Server {
    launch_within(name, keys, now, site, "").await
}

/// [`launch`], with the operator's `limits.toml`.
async fn launch_within(name: &str, keys: &str, now: i64, site: Site, limits: &str) -> Server {
    let data = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("sealed-pictures-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(data.join("seal")).expect("makes the folder");
    std::fs::write(data.join("seal/tips.pub.asc"), keys).expect("writes the keys");
    std::fs::write(data.join("limits.toml"), limits).expect("writes the limits");
    let (clock, log) = (Arc::new(AtomicI64::new(now)), Arc::new(Mutex::new(Vec::new())));
    let (ticking, sink) = (clock.clone(), log.clone());
    let mut options = Options::new("127.0.0.1:0".parse().expect("an address"), data.clone());
    options.limits.set_posts(0, 0);
    options.clock = Arc::new(move || ticking.load(Ordering::SeqCst));
    options.log = Arc::new(move |line| sink.lock().expect("the log").push(line.to_owned()));
    let running = start(site, options).await.unwrap_or_else(|why| panic!("{why}"));
    let addr = running.addr();
    Server { running, addr, data, clock, log }
}

impl Server {
    async fn tip(&self, photo: &[u8]) -> u16 {
        self.send("/tip", "", photo).await
    }

    /// Sends the tip form to `path`, with the hidden field `row` for a form that changes one.
    async fn send(&self, path: &str, row: &str, photo: &[u8]) -> u16 {
        let mut body = format!("--{EDGE}\r\nContent-Disposition: form-data; name=\"message\"\r\n\r\nLook at the ladder\r\n").into_bytes();
        if !row.is_empty() {
            body.extend(format!("--{EDGE}\r\nContent-Disposition: form-data; name=\"row\"\r\n\r\n{row}\r\n").as_bytes());
        }
        body.extend(format!("--{EDGE}\r\nContent-Disposition: form-data; name=\"photo\"; filename=\"IMG_1.jpg\"\r\n\r\n").as_bytes());
        body.extend(photo);
        body.extend(format!("\r\n--{EDGE}--\r\n").as_bytes());
        let kind = format!("multipart/form-data; boundary={EDGE}");
        request(self.addr, "POST", path, &[("Content-Type", &kind)], &body).await.status
    }

    /// Every photo in the database, as it is kept, the first sent first.
    async fn kept(&self) -> Vec<Vec<u8>> {
        let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", self.data.join("site.db").display())).await.expect("opens");
        let pieces: Vec<(String, Vec<u8>)> =
            sqlx::query_as("SELECT p.id, b.bytes FROM _pictures p JOIN _picture_bytes b ON b.id = p.id ORDER BY p.rowid, b.at")
                .fetch_all(&pool)
                .await
                .expect("reads");
        pool.close().await;
        let mut photos: Vec<(String, Vec<u8>)> = Vec::new();
        for (id, bytes) in pieces {
            match photos.last_mut() {
                Some((last, whole)) if *last == id => whole.extend(bytes),
                _ => photos.push((id, bytes)),
            }
        }
        photos.into_iter().map(|(_, whole)| whole).collect()
    }

    fn holds(&self, needle: &[u8]) -> bool {
        holds(&self.data, needle)
    }
}

/// Whether any file under `dir` holds `needle`.
fn holds(dir: &Path, needle: &[u8]) -> bool {
    std::fs::read_dir(dir).expect("reads").flatten().map(|e| e.path()).any(|path| match path.is_dir() {
        true => holds(&path, needle),
        false => std::fs::read(&path).is_ok_and(|b| b.windows(needle.len()).any(|w| w == needle)),
    })
}

/// A photo as a phone sends it: taken on its side, with where it was taken.
fn photo() -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    let image = RgbImage::from_fn(400, 200, |x, y| if x < 200 { Rgb([20, 30, (y % 40) as u8]) } else { Rgb([230, 220, (y % 40) as u8]) });
    image.write_to(&mut out, ImageFormat::Jpeg).expect("writes");
    let jpeg = out.into_inner();
    let exif = [&b"Exif\0\0MM\0\x2A\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0"[..], PLACE].concat();
    let length = u16::try_from(exif.len() + 2).expect("short").to_be_bytes();
    let sent = [&jpeg[..2], b"\xFF\xE1", &length, &exif, &jpeg[2..]].concat();
    let mut decoder = ImageReader::with_format(Cursor::new(&sent[..]), ImageFormat::Jpeg).into_decoder().expect("opens");
    assert_eq!(decoder.orientation().expect("reads").to_exif(), 6, "the camera's note is one a program reads");
    drop(decoder);
    sent
}

fn open(key: &SignedSecretKey, sealed: &[u8]) -> Vec<u8> {
    Message::from_bytes(sealed).expect("a message").decrypt(&Password::empty(), key).expect("opens").as_data_vec().expect("a file")
}

/// `opened` is the photo that was sent, the right way up and without where it was taken.
fn is_the_photo(opened: &[u8]) {
    let image = image::load_from_memory(opened).expect("a picture").to_rgb8();
    assert_eq!(image.dimensions(), (200, 400));
    assert!(image.get_pixel(100, 50).0[0] < 80 && image.get_pixel(100, 350).0[0] > 170);
    assert!(!opened.windows(PLACE.len()).any(|w| w == PLACE) && !opened.windows(4).any(|w| w == b"Exif"));
}

fn now() -> i64 {
    chrono::Utc::now().timestamp() + 60
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_photo_is_readable_nowhere_but_with_a_key() {
    let (key, spare, sent) = (secret(1), secret(2), photo());
    let s = launch("trace", &format!("{}{}", public(&key), public(&spare)), now(), tipline(|_| {})).await;
    assert_eq!(s.tip(&sent).await, 200);
    let kept = s.kept().await;
    assert_eq!(kept.len(), 1);
    let opened = open(&key, &kept[0]);
    is_the_photo(&opened);
    assert_eq!(open(&spare, &kept[0]), opened);
    // Neither what was sent nor what was made of it, whole or in part, while it runs and once it has stopped.
    let made = &opened[1000..1032];
    let traces = [&sent[1000..1032], made, PLACE, b"JFIF"];
    assert!(traces.iter().all(|t| !s.holds(t)));
    let log = s.log.lock().expect("the log").join("\n");
    assert!(!log.contains("ladder") && !log.contains("IMG_1") && !log.contains("test.invalid"), "{log}");
    let data = s.data.clone();
    s.running.stop().await;
    assert!(traces.iter().all(|t| !holds(&data, t)));

    // The same look finds one that isn't sealed, so it can fail.
    let plain = tipline(|site| {
        no_part(site);
        // An image shows it, where a sealed one is a link to a file.
        let hole = json!({"type": "hole", "value": {"name": "photo", "needed": true}});
        let image = json!({"type": "img", "value": {"src": "hole:photo", "alt": {"type": "decorative"}}});
        site["pages"] = serde_json::from_str(&site["pages"].to_string().replace(&hole.to_string(), &image.to_string())).expect("JSON");
        let backend = &mut site["backend"];
        backend["collections"][0]["fields"][1]["kind"] = json!({"type": "picture", "side": 2400});
        backend["flows"][0]["nodes"][0]["kind"]["fields"].as_array_mut().expect("fields").pop();
        backend["flows"][0]["nodes"][0]["inputs"].as_object_mut().expect("inputs").remove("photo");
        backend["flows"][0]["nodes"][1]["inputs"]["photo"] = json!({"node": "trigger", "output": "photo"});
    });
    let s = launch("control", &public(&key), now(), plain).await;
    assert_eq!(s.tip(&sent).await, 200);
    assert!(s.holds(made) && s.holds(b"JFIF") && !s.holds(PLACE));
    // And a site that seals doesn't take up a folder that has them unsealed, as if they were.
    let data = s.data.clone();
    s.running.stop().await;
    let why = start(tipline(|_| {}), Options::new("127.0.0.1:0".parse().expect("an address"), data)).await.err().expect("refused");
    assert!(why.to_string().contains("use a new --data folder"), "{why}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn with_no_key_left_a_photo_is_refused_and_nothing_of_it_is_kept() {
    // This key ends 20.5 days after 2026-12-11 12:00 UTC.
    let made = 1_796_990_400;
    let s = launch("expires", include_str!("../../seal/tests/keys/ending.asc"), made, tipline(|_| {})).await;
    assert_eq!(s.tip(&photo()).await, 200);
    s.clock.store(made + 21 * 86_400, Ordering::SeqCst);
    assert_eq!(s.tip(&photo()).await, 503);
    assert_eq!(s.kept().await.len(), 1);
    assert!(!s.holds(b"JFIF"));
    // Nor is one that is no picture, with a key or without.
    assert_eq!(s.tip(b"hello").await, 400);
    assert_eq!(s.kept().await.len(), 1);
    s.running.stop().await;
}

/// Takes away the part that says that the form is sealed: a page that also sends something else isn't served with it.
fn no_part(site: &mut Value) {
    site["pages"][1]["body"][1]["children"][0]["children"].as_array_mut().expect("the page").retain(|el| el["tag"]["type"] != "served");
}

/// The tipline with a form more, which changes a tip, and a field more that keeps a photo as it is.
fn changing() -> Site {
    tipline(|site| {
        let text = site["pages"][1].to_string();
        let page: Value = serde_json::from_str(&text).expect("JSON");
        let mut form = page.pointer("/body/1/children/0/children/3").expect("the tip form").clone();
        assert_eq!(form["name"], "Tip form");
        form["tag"]["value"] = json!({"action": "/change", "flow": "change"});
        let mut row = form["children"][1]["children"][0].clone();
        row["tag"]["value"] = json!({"kind": "text", "name": "row"});
        form["children"].as_array_mut().expect("controls").push(row);
        site["pages"][1]["body"].as_array_mut().expect("the page").push(form);
        no_part(site);
        let backend = &mut site["backend"];
        backend["collections"][0]["fields"].as_array_mut().expect("fields").push(json!({"name": "plain", "kind": {"type": "picture"}}));
        let mut seal = backend["flows"][0]["nodes"][0].clone();
        seal["next"] = json!({"next": "put"});
        let row = json!([{"name": "row", "kind": {"type": "ref", "collection": "tips"}, "required": true}]);
        let flow = json!({"id": "change", "trigger": {"type": "form"}, "start": "check", "nodes": [
            {"id": "check", "kind": {"type": "validate", "fields": row}, "inputs": {"row": {"node": "trigger", "output": "row"}}, "next": {"next": "seal"}},
            seal,
            {"id": "put", "kind": {"type": "update", "collection": "tips"}, "inputs": {"id": {"node": "check", "output": "row"},
                "tip": {"node": "seal", "output": "sealed"}, "photo": {"node": "seal", "output": "photo"}}}]});
        backend["flows"].as_array_mut().expect("flows").push(flow);
    })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_change_with_no_photo_leaves_the_sealed_one_and_the_two_kinds_never_mix() {
    let key = secret(1);
    let s = launch("change", &public(&key), now(), changing()).await;
    assert_eq!(s.tip(&photo()).await, 200);
    let url = format!("sqlite://{}", s.data.join("site.db").display());
    let pool = sqlx::SqlitePool::connect(&url).await.expect("opens");
    let ask = "SELECT id, tip, photo FROM tips";
    let (row, words, first): (String, String, String) = sqlx::query_as(ask).fetch_one(&pool).await.expect("a tip");
    let kept = s.kept().await;
    // A browser sends an empty file where none was chosen.
    assert_eq!(s.send("/change", &row, b"").await, 204);
    let (_, other_words, same): (String, String, String) = sqlx::query_as(ask).fetch_one(&pool).await.expect("a tip");
    assert!(other_words != words && same == first && s.kept().await == kept, "the words are new and the photo stays");
    assert_eq!(s.send("/change", &row, &photo()).await, 204);
    let (_, _, second): (String, String, String) = sqlx::query_as(ask).fetch_one(&pool).await.expect("a tip");
    let now_kept = s.kept().await;
    assert!(second != first && now_kept.len() == 1 && now_kept != kept, "another takes its place, and the first is gone");

    // Neither the database nor a file of rows takes the id of one kind for the other.
    let bare = second.trim_end_matches(".gpg").to_owned();
    assert_ne!(bare, second);
    for (field, id) in [("photo", &bare), ("plain", &second)] {
        let update = sqlx::query(sqlx::AssertSqlSafe(format!("UPDATE tips SET {field} = ?1"))).bind(id).execute(&pool).await;
        assert!(update.is_err_and(|e| e.to_string().contains("CHECK")), "{field}");
    }
    pool.close().await;
    let data = s.data.clone();
    s.running.stop().await;
    let import = move |field: &str, id: &str| {
        webcraft_serve::rows::import(&changing(), &data, "tips", &format!("id,{field}\n{row},{id}\n"), false, false).expect("reads").refused
    };
    let refused = tokio::task::spawn_blocking(move || {
        let never = format!("{}.gpg", "0".repeat(32));
        let wrong = [("photo", bare.as_str()), ("plain", &second), ("photo", &never)].map(|(field, id)| import(field, id));
        (wrong, import("photo", &second))
    });
    let (wrong, right) = refused.await.expect("runs");
    assert!(wrong.iter().all(|r| r.len() == 1 && r[0].1.contains("must be the id of a picture that is kept here")), "{wrong:?}");
    assert_eq!(right, []);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_flow_that_fails_after_sealing_keeps_nothing() {
    let s = launch_within("full", &public(&secret(1)), now(), tipline(|_| {}), "pictures.kept_bytes = 70000\n").await;
    assert_eq!(s.tip(&photo()).await, 200);
    assert_eq!(s.tip(&photo()).await, 507, "the first takes 64 KiB");
    assert_eq!(s.kept().await.len(), 1);
    assert!(!s.holds(b"JFIF") && !s.holds(PLACE));
    s.running.stop().await;
}

/// GnuPG itself opens a photo, into a file that shows it. In CI it must be there; elsewhere the test says it was skipped.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn real_gnupg_opens_a_photo() {
    use std::process::Command;
    // Short, since GnuPG's agent makes a socket in it, and a socket's path has a limit.
    let home = std::env::temp_dir().join(format!("wcp{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).expect("makes it");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&home, std::fs::Permissions::from_mode(0o700)).expect("only ours");
    }
    let gpg = |args: &[&str]| {
        let mut gpg = Command::new("gpg");
        gpg.env("GNUPGHOME", &home).args(["--batch", "--quiet", "--yes", "--pinentry-mode", "loopback", "--passphrase", ""]);
        gpg.args(args).output()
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
    let s = launch("gnupg", &String::from_utf8(keys).expect("armour is text"), now(), tipline(|_| {})).await;
    assert_eq!(s.tip(&photo()).await, 200);
    let (file, out) = (home.join("photo.gpg"), home.join("photo.jpg"));
    std::fs::write(&file, &s.kept().await[0]).expect("writes");
    s.running.stop().await;
    let opened = gpg(&["--output", &out.display().to_string(), "--decrypt", &file.display().to_string()]).expect("runs");
    let photo = std::fs::read(&out);
    let _ = Command::new("gpgconf").env("GNUPGHOME", &home).args(["--kill", "all"]).output();
    let _ = std::fs::remove_dir_all(&home);
    assert!(opened.status.success(), "{}", String::from_utf8_lossy(&opened.stderr));
    is_the_photo(&photo.expect("the photo"));
}
