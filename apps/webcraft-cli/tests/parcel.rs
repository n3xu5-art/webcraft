//! `webcraft-cli parcel make --need open-tips` (WC-37c, `docs/design.md` §28.3): the newest sealed values of a sealed field go into a parcel,
//! and nothing else does. The values here have a sealed message's shape only: opening them is `webcraft-offline`'s, tested there.

mod common;

use std::path::{Path, PathBuf};
use std::process::Output;

use common::{fresh_folder, run};
use webcraft_model::file::{from_json, to_json};

const LEDGER: &str = include_str!("../../../docs/dogfood/quiet-ledger/ledger.webcraft");
const SEALED: &str = "-----BEGIN PGP MESSAGE-----\n\nwV4D+abc/1=\n=AbCd\n-----END PGP MESSAGE-----\n";

/// The Quiet Ledger as one service, so its tips are in the data folder's own `site.db`.
fn site_file(folder: &Path) -> PathBuf {
    let mut site = from_json(LEDGER).expect("the dogfood site opens");
    site.backend.services.clear();
    site.backend.front = None;
    let path = folder.join("site.webcraft");
    std::fs::write(&path, to_json(&site).expect("saves")).expect("writes the site");
    path
}

/// A data folder holding what `serve` stores for the tips form: rows of `tips`, each a sealed value. One row isn't sealed (a file changed
/// by hand, say), and one has an id no file can have.
fn seed(folder: &Path) -> PathBuf {
    let data = folder.join("data");
    std::fs::create_dir(&data).expect("makes the data folder");
    tokio::runtime::Builder::new_current_thread().enable_all().build().expect("a runtime").block_on(async {
        let url = format!("sqlite://{}?mode=rwc", data.join("site.db").display());
        let pool = sqlx::SqlitePool::connect(&url).await.expect("opens the database");
        sqlx::query("CREATE TABLE tips (id TEXT PRIMARY KEY NOT NULL, tip TEXT)").execute(&pool).await.expect("makes the table");
        for (id, tip) in [("t1", SEALED), ("plain", "a tip in plain words"), ("t2", SEALED), ("../up", SEALED), ("t3", SEALED)] {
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

#[test]
fn the_newest_sealed_tips_go_into_a_parcel_and_nothing_readable_does() {
    let folder = fresh_folder("parcel-open-tips");
    let (site, data) = (site_file(&folder), seed(&folder));
    let out = folder.join("tips.parcel");
    let done = make(&site, &data, "open-tips=tips:tips.tip", &out);
    assert!(done.status.success(), "{}", text(&done.stderr));
    let said = text(&done.stdout);
    assert!(said.contains("2 rows of tips.tip aren't sealed messages, or have an id no file can have; left out"), "{said}");
    let manifest: serde_json::Value = serde_json::from_slice(&std::fs::read(out.join("parcel.json")).expect("reads")).expect("json");
    assert_eq!(manifest["needs"], serde_json::json!([{"kind": "openTips", "list": "tips", "tips": ["t3", "t2", "t1"]}]), "newest first");
    for id in ["t1", "t2", "t3"] {
        assert_eq!(std::fs::read_to_string(out.join(format!("in/tips.tip.{id}.asc"))).expect("brought"), SEALED);
    }
    assert_eq!(std::fs::read_dir(out.join("in")).expect("reads").count(), 3, "nothing else is brought");
    assert!(!text(&std::fs::read(out.join("parcel.json")).expect("reads")).contains("plain words"));
}

#[test]
fn open_tips_says_what_it_needs_and_takes_only_a_sealed_field() {
    let folder = fresh_folder("parcel-open-tips-refused");
    let (site, data) = (site_file(&folder), seed(&folder));
    for (need, says) in [
        ("open-tips=tips", "isn't LIST:COLLECTION.FIELD"),
        ("open-tips=nobody:tips.tip", "no seal node of the site seals to \"nobody\""),
        ("open-tips=tips:reviews.text", "reviews.text isn't sealed"),
        ("open-tips=tips:tips.nothing", "has no field \"nothing\""),
        ("open-tips=tips:nothing.tip", "has no collection \"nothing\""),
    ] {
        let out = folder.join(format!("{}.parcel", need.len()));
        let done = make(&site, &data, need, &out);
        assert!(!done.status.success(), "{need}");
        assert!(text(&done.stderr).contains(says), "{need}: {}", text(&done.stderr));
        assert!(!out.exists(), "{need}: nothing was made");
    }
}
