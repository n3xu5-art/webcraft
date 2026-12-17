//! `webcraft-cli parcel make --need open-tips` (WC-37c, `docs/design.md` §28.3): sealed values of a sealed field go into a parcel, newest first,
//! 256 at a time with `:before=ID` for the older ones, and only tips sealed to the list's own keys. Opening them is `webcraft-offline`'s,
//! tested there.

mod common;

use std::path::{Path, PathBuf};
use std::process::Output;

use common::{fresh_folder, run};
use webcraft_model::file::{from_json, to_json};
use webcraft_seal::Recipients;

const LEDGER: &str = include_str!("../../../docs/dogfood/quiet-ledger/ledger.webcraft");

fn key_file(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/seal/tests/keys").join(name)
}

fn sealed_to(name: &str, text: &str) -> String {
    let keys = Recipients::parse(&std::fs::read(key_file(name)).expect("the test key")).expect("reads");
    keys.seal(text, chrono::Utc::now().timestamp()).expect("sealed")
}

/// The Quiet Ledger as one service, so its tips are in the data folder's own `site.db`.
fn site_file(folder: &Path) -> PathBuf {
    let mut site = from_json(LEDGER).expect("the dogfood site opens");
    site.backend.services.clear();
    site.backend.front = None;
    let path = folder.join("site.webcraft");
    std::fs::write(&path, to_json(&site).expect("saves")).expect("writes the site");
    path
}

/// A data folder holding what `serve` stores for the tips form, oldest row first: sealed tips, one value that isn't sealed (a file changed
/// by hand, say), one id no file can have, and one tip sealed to a key that isn't the list's.
fn seed(folder: &Path) -> PathBuf {
    let data = folder.join("data");
    std::fs::create_dir_all(data.join("seal")).expect("makes the data folder");
    std::fs::copy(key_file("good.asc"), data.join("seal/tips.pub.asc")).expect("puts the keys in place");
    let ours = |n: u32| sealed_to("good.asc", &format!("message:\n    tip {n}\n"));
    let rows = [
        ("t1".to_owned(), ours(1)),
        ("plain".to_owned(), "a tip in plain words".to_owned()),
        ("t2".to_owned(), ours(2)),
        ("../up".to_owned(), ours(9)),
        ("stranger".to_owned(), sealed_to("rsa.asc", "message:\n    not ours\n")),
        ("t3".to_owned(), ours(3)),
    ];
    tokio::runtime::Builder::new_current_thread().enable_all().build().expect("a runtime").block_on(async {
        let url = format!("sqlite://{}?mode=rwc", data.join("site.db").display());
        let pool = sqlx::SqlitePool::connect(&url).await.expect("opens the database");
        sqlx::query("CREATE TABLE tips (id TEXT PRIMARY KEY NOT NULL, tip TEXT)").execute(&pool).await.expect("makes the table");
        for (id, tip) in &rows {
            sqlx::query("INSERT INTO tips (id, tip) VALUES (?1, ?2)").bind(id).bind(tip).execute(&pool).await.expect("adds a row");
        }
        pool.close().await;
    });
    data
}

fn make(site: &Path, data: &Path, need: &str, out: &Path) -> Output {
    run(&[
        "parcel".as_ref(),
        "make".as_ref(),
        site.as_os_str(),
        "--data".as_ref(),
        data.as_os_str(),
        "--need".as_ref(),
        need.as_ref(),
        out.as_os_str(),
    ])
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn carried(parcel: &Path) -> serde_json::Value {
    let manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(parcel.join("parcel.json")).expect("reads")).expect("json");
    manifest["needs"][0]["tips"].clone()
}

#[test]
fn only_tips_sealed_to_the_list_go_into_a_parcel_newest_first() {
    let folder = fresh_folder("parcel-open-tips");
    let (site, data) = (site_file(&folder), seed(&folder));
    let out = folder.join("tips.parcel");
    let done = make(&site, &data, "open-tips=tips:tips.tip", &out);
    assert!(done.status.success(), "{}", text(&done.stderr));
    let said = text(&done.stdout);
    assert!(said.contains("2 rows of tips.tip aren't sealed messages, or have an id no file can have; left out"), "{said}");
    assert!(said.contains("1 tip of tips.tip is sealed to no key in"), "{said}");
    assert!(!said.contains("older rows wait"), "nothing older is left: {said}");
    assert_eq!(carried(&out), serde_json::json!(["t3", "t2", "t1"]), "newest first");
    for id in ["t1", "t2", "t3"] {
        assert!(std::fs::read_to_string(out.join(format!("in/tips.tip.{id}.asc"))).expect("brought").starts_with("-----BEGIN PGP MESSAGE-----"));
    }
    assert_eq!(std::fs::read_dir(out.join("in")).expect("reads").count(), 3, "nothing else is brought");
    assert!(!text(&std::fs::read(out.join("parcel.json")).expect("reads")).contains("plain words"));
}

#[test]
fn older_tips_go_in_another_parcel_from_before_the_oldest_carried() {
    let folder = fresh_folder("parcel-open-tips-before");
    let (site, data) = (site_file(&folder), seed(&folder));
    let first = folder.join("first.parcel");
    let done = make(&site, &data, "open-tips=tips:tips.tip:before=t3", &first);
    assert!(done.status.success(), "{}", text(&done.stderr));
    assert_eq!(carried(&first), serde_json::json!(["t2", "t1"]));
    let none = make(&site, &data, "open-tips=tips:tips.tip:before=t1", &folder.join("none.parcel"));
    assert!(!none.status.success());
    assert!(text(&none.stderr).contains("has no tips sealed to tips to open"), "{}", text(&none.stderr));
}

#[test]
fn open_tips_says_what_it_needs_and_takes_only_a_sealed_field() {
    let folder = fresh_folder("parcel-open-tips-refused");
    let (site, data) = (site_file(&folder), seed(&folder));
    for (n, (need, says)) in [
        ("open-tips=tips", "isn't LIST:COLLECTION.FIELD"),
        ("open-tips=tips:tips.tip:after=t1", "isn't LIST:COLLECTION.FIELD"),
        ("open-tips=tips:tips.tip:before=../x", "isn't LIST:COLLECTION.FIELD"),
        ("open-tips=tips:tips.tip:before=nobody", "no row \"nobody\" to start before"),
        ("open-tips=nobody:tips.tip", "no seal node of the site seals to \"nobody\""),
        ("open-tips=tips:reviews.text", "reviews.text isn't sealed"),
        ("open-tips=tips:tips.nothing", "has no field \"nothing\""),
        ("open-tips=tips:nothing.tip", "has no collection \"nothing\""),
    ]
    .into_iter()
    .enumerate()
    {
        let out = folder.join(format!("refused-{n}.parcel"));
        let done = make(&site, &data, need, &out);
        assert!(!done.status.success(), "{need}");
        assert!(text(&done.stderr).contains(says), "{need}: {}", text(&done.stderr));
        assert!(!out.exists(), "{need}: nothing was made");
    }
}
