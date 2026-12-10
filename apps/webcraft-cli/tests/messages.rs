//! `webcraft-cli messages` (WC-26b) on a data folder with no server running: list, retry and drop the dead rows of each service's outbox,
//! each refusal with its sentence. Nothing it prints holds a message's data.

mod common;

use std::path::{Path, PathBuf};
use std::process::Output;

use common::{fresh_folder, run};
use sqlx::Row;

const SHOP: &str = include_str!("../../../docs/examples/wc26a/shop.webcraft");
/// What only a visitor could have sent; it is in the `data` of every row and must never be printed.
const MARKER: &str = "SECRET-MARKER-5120";

const OUTBOX: &str = "CREATE TABLE _webcraft_outbox_events (id TEXT PRIMARY KEY NOT NULL, message TEXT NOT NULL, data TEXT NOT NULL, created INTEGER NOT NULL, attempts INTEGER NOT NULL DEFAULT 0, next_try INTEGER NOT NULL, dead_reason TEXT)";

const FIRST: &str = "AAAAAAAAaaaaaaaaaaaaaa";
const SECOND: &str = "BBBBBBBBbbbbbbbbbbbbbb";
const THIRD: &str = "AAAAAAAAcccccccccccccc";
const WAITING: &str = "WWWWWWWWwwwwwwwwwwwwww";

fn block<T>(work: impl std::future::Future<Output = T>) -> T {
    tokio::runtime::Builder::new_current_thread().enable_all().build().expect("a runtime").block_on(work)
}

async fn pool(dir: &Path) -> sqlx::SqlitePool {
    sqlx::SqlitePool::connect(&format!("sqlite://{}?mode=rwc", dir.join("site.db").display())).await.expect("opens the database")
}

/// A data folder as the shop leaves it: `web` has two dead rows and one waiting, `orders` one dead row.
fn seed(folder: &Path) -> PathBuf {
    let data = folder.join("data");
    block(async {
        for (service, rows) in [
            (
                "web",
                vec![
                    (FIRST, "order_placed", 3, Some("email must be an email address")),
                    (SECOND, "order_placed", 9, Some("the flow refused it: item is required")),
                    (WAITING, "order_placed", 0, None),
                ],
            ),
            ("orders", vec![(THIRD, "order_stored", 1, Some("no flow takes it"))]),
        ] {
            let dir = data.join("services").join(service);
            std::fs::create_dir_all(&dir).expect("makes the folder");
            let pool = pool(&dir).await;
            sqlx::query(OUTBOX).execute(&pool).await.expect("makes the outbox");
            for (n, (id, message, attempts, reason)) in rows.into_iter().enumerate() {
                sqlx::query("INSERT INTO _webcraft_outbox_events (id, message, data, created, attempts, next_try, dead_reason) VALUES (?1, ?2, ?3, ?4, ?5, ?4, ?6)")
                    .bind(id)
                    .bind(message)
                    .bind(format!(r#"{{"item":"{MARKER}"}}"#))
                    .bind(n as i64 + 100)
                    .bind(attempts)
                    .bind(reason)
                    .execute(&pool)
                    .await
                    .expect("adds a row");
            }
            pool.close().await;
        }
    });
    data
}

fn messages(site: &Path, data: &Path, rest: &[&str]) -> Output {
    let mut args: Vec<&std::ffi::OsStr> = vec!["messages".as_ref(), site.as_ref(), "--data".as_ref(), data.as_ref()];
    args.extend(rest.iter().map(std::ffi::OsStr::new));
    run(&args)
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn rows(data: &Path, service: &str) -> Vec<(String, Option<String>, i64)> {
    block(async {
        let pool = pool(&data.join("services").join(service)).await;
        let rows = sqlx::query("SELECT id, dead_reason, attempts FROM _webcraft_outbox_events ORDER BY id").fetch_all(&pool).await.expect("reads");
        let out = rows.iter().map(|r| (r.get::<String, _>(0), r.get::<Option<String>, _>(1), r.get::<i64, _>(2))).collect();
        pool.close().await;
        out
    })
}

fn setup(name: &str) -> (PathBuf, PathBuf) {
    let folder = fresh_folder(name);
    let site = folder.join("shop.webcraft");
    std::fs::write(&site, SHOP).expect("writes the site");
    let data = seed(&folder);
    (site, data)
}

fn refused(o: &Output, sentence: &str) {
    assert_eq!(o.status.code(), Some(1), "stdout: {} stderr: {}", out(o), err(o));
    assert!(out(o).is_empty(), "{}", out(o));
    let e = err(o);
    assert_eq!(e.lines().count(), 1, "{e}");
    assert!(e.starts_with("webcraft-cli: ") && e.contains(sentence), "wanted {sentence:?} in {e}");
    assert!(!e.contains(MARKER), "{e}");
}

#[test]
fn list_shows_the_dead_rows_of_every_service_and_never_their_data() {
    let (site, data) = setup("messages-list");
    let text = messages(&site, &data, &["list"]);
    assert!(text.status.success(), "{}", err(&text));
    let lines: Vec<String> = out(&text).lines().map(str::to_owned).collect();
    // Service by service in the order the site lists them (web, orders, mail), each oldest first; the waiting row isn't listed.
    assert_eq!(
        lines,
        [
            format!("{FIRST}  web  order_placed  3  email must be an email address"),
            format!("{SECOND}  web  order_placed  9  the flow refused it: item is required"),
            format!("{THIRD}  orders  order_stored  1  no flow takes it"),
        ]
    );
    assert!(!out(&text).contains(MARKER) && !out(&text).contains(WAITING));

    let json = messages(&site, &data, &["list", "--json"]);
    assert!(json.status.success(), "{}", err(&json));
    let rows: serde_json::Value = serde_json::from_str(&out(&json)).expect("JSON");
    assert_eq!(
        rows[0],
        serde_json::json!({"id": FIRST, "service": "web", "message": "order_placed", "attempts": 3, "reason": "email must be an email address"})
    );
    assert_eq!(rows.as_array().map(Vec::len), Some(3));
    assert!(!out(&json).contains(MARKER));
}

#[test]
fn retry_puts_a_dead_row_back_and_drop_deletes_one() {
    let (site, data) = setup("messages-change");

    // An id is a whole one or at least 8 characters that start exactly one row's (two start with AAAAAAAA).
    refused(&messages(&site, &data, &["retry", "AAAA"]), "at least the first 8 characters");
    refused(&messages(&site, &data, &["retry", "AAAAAAAA"]), "more than one message");
    refused(&messages(&site, &data, &["drop", "ZZZZZZZZZZ"]), "no such dead message");
    // A row that is waiting is not dead: neither command touches it.
    refused(&messages(&site, &data, &["drop", WAITING]), "no such dead message");

    let o = messages(&site, &data, &["retry", FIRST]);
    assert!(o.status.success(), "{}", err(&o));
    assert!(out(&o).starts_with("retried:"), "{}", out(&o));
    let web = rows(&data, "web");
    assert_eq!(web[0], (FIRST.to_owned(), None, 0), "waiting again, with no tries");
    assert_eq!(web[1].1.as_deref(), Some("the flow refused it: item is required"), "the other is still dead");

    let o = messages(&site, &data, &["drop", "BBBBBBBB"]);
    assert!(o.status.success(), "{}", err(&o));
    assert_eq!(rows(&data, "web").iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), [FIRST, WAITING]);
    assert_eq!(rows(&data, "orders").len(), 1, "another service's row is where it was");
    let o = messages(&site, &data, &["list"]);
    assert_eq!(out(&o).lines().count(), 1, "{}", out(&o));
}

#[test]
fn a_data_folder_with_no_database_is_refused_with_a_sentence() {
    let folder = fresh_folder("messages-none");
    let site = folder.join("shop.webcraft");
    std::fs::write(&site, SHOP).expect("writes the site");
    refused(&messages(&site, &folder.join("nothing"), &["list"]), "it is made when the site is first served");
}

#[test]
fn people_finds_the_front_services_database() {
    // With services the people are in the front service's folder (`web` in the shop), so `people` looks there and not in the data folder.
    let (site, data) = setup("messages-people");
    let o = run(&["people".as_ref(), site.as_ref(), "--data".as_ref(), data.as_ref(), "list".as_ref()]);
    assert!(o.status.success(), "{}", err(&o));
    assert!(out(&o).is_empty(), "{}", out(&o));
}
