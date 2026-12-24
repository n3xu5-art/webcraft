//! Choosing a row, and rows that are never alike (WC-38d, `docs/design.md` §39.7), against a real server on a free port: what a choice list of
//! rows offers and sends, what a unique field refuses, and a data folder that was in use before a field became unique.

mod common;

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::{Reply, looks, request};
use webcraft_model::file::from_json;
use webcraft_serve::{Options, Running, ServeError, start};

/// Jobs, each with the person it is for and maybe a helper, chosen from the people. `UNIQUE` is where a person's mail is made unique.
const SITE: &str = r##"{"format": "webcraft", "version": 3, "site": {"name": "Jobs", "lang": "en", "breakpoints": [], "tokens": [],
"theme": {"page": "#ffffff", "text": "#1a1a1a"},
"pages": [{"slug": "job", "title": "Job", "item": "jobs", "body": [
  {"tag": {"type": "form", "value": {"action": "/save", "flow": "save"}}, "name": "", "children": [
    {"tag": {"type": "input", "value": {"kind": "hidden", "name": "job", "from": "id"}}, "name": ""},
    {"tag": {"type": "select", "value": {"name": "person", "required": true, "from": "person", "rows": {"collection": "people", "label": "name"}}}, "name": ""},
    {"tag": {"type": "select", "value": {"name": "helper", "from": "helper", "rows": {"collection": "people", "label": "name"}}}, "name": "", "children": [
      {"tag": {"type": "option", "value": {"value": ""}}, "name": "", "text": "Nobody"}]}]}]}],
"backend": {
  "collections": [
    {"name": "people", "shownTo": {"type": "anyone"}, "fields": [
      {"name": "name", "kind": {"type": "text", "max": 100}, "required": true}, {"name": "mail", "kind": {"type": "email"} UNIQUE}]},
    {"name": "jobs", "shownTo": {"type": "anyone"}, "fields": [
      {"name": "person", "kind": {"type": "ref", "collection": "people"}, "required": true}, {"name": "helper", "kind": {"type": "ref", "collection": "people"}}]}],
  "flows": [
    {"id": "save", "trigger": {"type": "form"}, "start": "check", "nodes": [
      {"id": "check", "kind": {"type": "validate", "fields": [{"name": "job", "kind": {"type": "ref", "collection": "jobs"}, "required": true}]},
        "inputs": {"job": {"node": "trigger", "output": "job"}}, "next": {"next": "change"}},
      {"id": "change", "kind": {"type": "update", "collection": "jobs"}, "next": {"next": "show"}, "inputs": {
        "id": {"node": "check", "output": "job"}, "person": {"node": "trigger", "output": "person"}, "helper": {"node": "trigger", "output": "helper"}}},
      {"id": "show", "kind": {"type": "respond", "response": {"type": "page", "page": "job", "values": {"id": {"node": "change", "output": "id"}}}}}]},
    {"id": "add", "trigger": {"type": "request", "method": "post", "path": "/people", "fields": [
      {"name": "name", "kind": {"type": "text", "max": 100}, "required": true}, {"name": "mail", "kind": {"type": "email"}}]},
      "start": "store", "nodes": [{"id": "store", "kind": {"type": "store", "collection": "people"}, "inputs": {
        "name": {"node": "trigger", "output": "name"}, "mail": {"node": "trigger", "output": "mail"}}}]},
    {"id": "mail", "trigger": {"type": "request", "method": "post", "path": "/mail", "fields": [
      {"name": "who", "kind": {"type": "ref", "collection": "people"}, "required": true}, {"name": "mail", "kind": {"type": "email"}}]},
      "start": "change", "nodes": [{"id": "change", "kind": {"type": "update", "collection": "people"}, "inputs": {
        "id": {"node": "trigger", "output": "who"}, "mail": {"node": "trigger", "output": "mail"}}}]}]}}}"##;

struct Server {
    running: Running,
    addr: SocketAddr,
    data: PathBuf,
}

fn folder(name: &str) -> PathBuf {
    let data = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("choosing-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    data
}

async fn open(data: &Path, unique: bool, most: Option<u64>) -> Result<Server, ServeError> {
    let mut file = serde_json::from_str(&SITE.replace("UNIQUE", if unique { ", \"unique\": true" } else { "" })).expect("JSON");
    looks(&mut file);
    let site = from_json(&file.to_string()).unwrap_or_else(|why| panic!("{why}"));
    let mut options = Options::new("127.0.0.1:0".parse().expect("an address"), data.to_path_buf());
    options.limits.set_posts(0, 0);
    options.limits.page_rows = most;
    options.log = Arc::new(|_: &str| {});
    let running = start(site, options).await?;
    Ok(Server { addr: running.addr(), running, data: data.to_path_buf() })
}

async fn sql(data: &Path, statement: &str) -> Vec<sqlx::sqlite::SqliteRow> {
    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", data.join("site.db").display())).await.expect("opens");
    let rows = sqlx::query(sqlx::AssertSqlSafe(statement.to_owned())).fetch_all(&pool).await.unwrap_or_else(|why| panic!("{statement}: {why}"));
    pool.close().await;
    rows
}

impl Server {
    async fn post(&self, path: &str, pairs: &[(&str, &str)]) -> Reply {
        let body = form_urlencoded::Serializer::new(String::new()).extend_pairs(pairs).finish();
        request(self.addr, "POST", path, &[("Content-Type", "application/x-www-form-urlencoded")], body.as_bytes()).await
    }

    /// The options of each choice list on the job's page, as (value, words, whether it is chosen).
    async fn lists(&self) -> Vec<Vec<(String, String, bool)>> {
        let page = request(self.addr, "GET", JOB, &[], b"").await.text();
        let option = |line: &str| {
            let (tag, words) = line.trim().strip_prefix("<option value=\"")?.strip_suffix("</option>")?.split_once('>')?;
            Some((tag.split('"').next()?.to_owned(), words.to_owned(), tag.ends_with(" selected")))
        };
        page.split("<select").skip(1).map(|list| list.split("</select>").next().unwrap_or("").lines().filter_map(option).collect()).collect()
    }
}

/// The value a browser would send for a list: the one chosen, else its first.
fn sends(list: &[(String, String, bool)]) -> &str {
    list.iter().find(|o| o.2).or(list.first()).map_or("", |o| o.0.as_str())
}

/// The job's page: its id follows `/job/`.
const JOB: &str = "/job/0000000000000000000000000000000a";
const PEOPLE: &str = "INSERT INTO people (id, name) VALUES ('z', 'Zoe'), ('b', 'bo <i>'), ('a', 'Ada')";

#[tokio::test]
async fn a_choice_list_offers_every_row_by_name_and_sends_the_one_chosen() {
    let data = folder("list");
    let s = open(&data, false, None).await.expect("starts");
    sql(&data, PEOPLE).await;
    sql(&data, &format!("INSERT INTO jobs (id, person) VALUES ('{}', 'z')", &JOB[5..])).await;

    let own = |v: &str, words: &str, chosen| (v.to_owned(), words.to_owned(), chosen);
    let lists = s.lists().await;
    // By name, capitals aside; a value is text, never markup; and nobody helps yet.
    let people = [own("a", "Ada", false), own("b", "bo &lt;i&gt;", false), own("z", "Zoe", true)];
    assert_eq!(lists[0], people);
    assert_eq!(lists[1], [own("", "Nobody", false), own("a", "Ada", false), own("b", "bo &lt;i&gt;", false), own("z", "Zoe", false)]);

    // Sent as it was opened, it changes nothing.
    let sent = s.post("/save", &[("job", &JOB[5..]), ("person", sends(&lists[0])), ("helper", sends(&lists[1]))]).await;
    assert_eq!((sent.status, sent.header("location")), (303, Some(JOB)), "{}", sent.text());
    assert_eq!(s.lists().await, lists);

    // Another is chosen, and a helper.
    assert_eq!(s.post("/save", &[("job", &JOB[5..]), ("person", "a"), ("helper", "b")]).await.status, 303);
    let lists = s.lists().await;
    assert_eq!((sends(&lists[0]), sends(&lists[1])), ("a", "b"));

    // Nobody is chosen for a job that needs someone, or someone who has gone since the page was opened: it is refused in words.
    assert_eq!(s.post("/save", &[("job", &JOB[5..]), ("person", ""), ("helper", "")]).await.status, 400);
    let gone = s.post("/save", &[("job", &JOB[5..]), ("person", "gone"), ("helper", "")]).await;
    assert!(gone.status == 400 && gone.text().contains("here any more"), "{}", gone.text());
    assert_eq!(s.lists().await, lists);
    s.running.stop().await;

    // With fewer rows read than there are, the one it holds stays chosen, so saving can't change it to another.
    let s = open(&data, false, Some(1)).await.expect("starts");
    let lists = s.lists().await;
    assert_eq!((sends(&lists[0]), sends(&lists[1])), ("a", "b"));
    s.running.stop().await;
}

#[tokio::test]
async fn a_unique_field_is_one_rows_only() {
    let data = folder("unique");
    let s = open(&data, true, None).await.expect("starts");
    let add = async |name: &str, mail: &str| s.post("/people", &[("name", name), ("mail", mail)]).await;
    assert!(add("Ada", "ada@example.org").await.status < 300);
    // The same person again, in other capitals: the field is named, and what was sent isn't.
    let again = add("A. Park", "ADA@example.org").await;
    assert!(again.status == 400 && again.text().contains("\"mail\"") && again.text().contains("already here"), "{}", again.text());
    assert!(!again.text().contains("example.org"), "{}", again.text());
    // No mail is no likeness.
    for name in ["Bo", "Cy"] {
        assert!(add(name, "").await.status < 300, "{name}");
    }
    use sqlx::Row;
    let id = async |name: &str| sql(&data, &format!("SELECT id FROM people WHERE name = '{name}'")).await[0].get::<String, _>(0);
    let (ada, bo) = (id("Ada").await, id("Bo").await);
    assert_eq!(s.post("/mail", &[("who", &bo), ("mail", "ada@example.org")]).await.status, 400);
    // A row isn't in its own way.
    assert!(s.post("/mail", &[("who", &ada), ("mail", "Ada@example.org")]).await.status < 300);
    assert!(s.post("/mail", &[("who", &bo), ("mail", "bo@example.org")]).await.status < 300);
    let mails = sql(&data, "SELECT mail FROM people ORDER BY name").await;
    let mails: Vec<Option<String>> = mails.iter().map(|r| r.get(0)).collect();
    assert_eq!(mails, [Some("Ada@example.org".to_owned()), Some("bo@example.org".to_owned()), None]);
    s.running.stop().await;
}

#[tokio::test]
async fn a_folder_in_use_takes_a_field_that_became_unique_unless_two_rows_are_alike() {
    let data = folder("later");
    let twice = [("name", "Ada"), ("mail", "ada@example.org")];
    let s = open(&data, false, None).await.expect("starts");
    s.running.stop().await;
    sql(&data, "INSERT INTO people (id, name, mail) VALUES ('one', 'Ada', 'ada@example.org'), ('two', 'Ada', 'Ada@example.org')").await;

    let why = open(&data, true, None).await.err().expect("refused").to_string();
    for piece in ["\"mail\"", "\"people\"", "one and two"] {
        assert!(why.contains(piece), "{piece} in {why}");
    }
    assert!(!why.contains("example.org"), "{why}");
    // Nothing changed, so it still starts as it was.
    let s = open(&data, false, None).await.expect("starts");
    s.running.stop().await;

    sql(&data, "DELETE FROM people WHERE id = 'two'").await;
    for _ in 0..2 {
        let s = open(&data, true, None).await.expect("starts, and again");
        assert_eq!(s.post("/people", &twice).await.status, 400);
        s.running.stop().await;
    }
    // Not unique any more: the table lets go of it.
    let s = open(&data, false, None).await.expect("starts");
    assert!(s.post("/people", &twice).await.status < 300);
    s.running.stop().await;
    assert!(s.data.exists());
}
