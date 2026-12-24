//! Changing and removing saved rows (WC-38c, `docs/design.md` §39.7), against a real server on a free port: what an `Update` changes and
//! leaves, what stops a `Delete`, and what a form that starts from a row holds.

mod common;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use common::{Reply, looks, request};
use webcraft_model::file::from_json;
use webcraft_serve::{Options, Running, start};

/// Folders in folders, and lists that name several folders. A form's page for a folder, a flow that changes its note, one that empties it,
/// and three that remove: a folder alone, a folder with what refers to it, and a list.
const SITE: &str = r##"{"format": "webcraft", "version": 3, "site": {"name": "Folders", "lang": "en", "breakpoints": [], "tokens": [],
"theme": {"page": "#ffffff", "text": "#1a1a1a"},
"pages": [{"slug": "folder", "title": "Folder", "item": "folders", "body": [
  {"tag": {"type": "form", "value": {"action": "/save", "flow": "save"}}, "name": "", "children": [
    {"tag": {"type": "input", "value": {"kind": "hidden", "name": "folder", "from": "id"}}, "name": ""},
    {"tag": {"type": "textarea", "value": {"name": "note", "from": "note"}}, "name": ""},
    {"tag": {"type": "input", "value": {"kind": "checkbox", "name": "done", "from": "done"}}, "name": ""},
    {"tag": {"type": "input", "value": {"kind": "radio", "name": "size", "value": "Small", "from": "size"}}, "name": ""},
    {"tag": {"type": "input", "value": {"kind": "radio", "name": "size", "value": "Big", "from": "size"}}, "name": ""},
    {"tag": {"type": "select", "value": {"name": "ink", "required": true, "from": "ink"}}, "name": "", "children": [
      {"tag": {"type": "option", "value": {"value": "Black"}}, "name": "", "text": "Black"},
      {"tag": {"type": "option", "value": {"value": "Red"}}, "name": "", "text": "Red"}]}]}]}],
"backend": {
  "collections": [
    {"name": "folders", "shownTo": {"type": "anyone"}, "fields": [
      {"name": "title", "kind": {"type": "text", "max": 100}, "required": true}, {"name": "note", "kind": {"type": "longText", "max": 1000}},
      {"name": "done", "kind": {"type": "bool"}}, {"name": "size", "kind": {"type": "choice", "options": ["Small", "Big"]}},
      {"name": "ink", "kind": {"type": "choice", "options": ["Black", "Red"]}, "required": true},
      {"name": "parent", "kind": {"type": "ref", "collection": "folders"}}]},
    {"name": "lists", "fields": [{"name": "of", "kind": {"type": "list", "of": {"type": "ref", "collection": "folders"}}}]}],
  "flows": [
    {"id": "save", "trigger": {"type": "form"}, "start": "check", "nodes": [
      {"id": "check", "kind": {"type": "validate", "fields": [
        {"name": "folder", "kind": {"type": "ref", "collection": "folders"}, "required": true}, {"name": "note", "kind": {"type": "longText", "max": 1000}}]},
        "inputs": {"folder": {"node": "trigger", "output": "folder"}, "note": {"node": "trigger", "output": "note"}}, "next": {"next": "change"}},
      {"id": "change", "kind": {"type": "update", "collection": "folders"}, "next": {"next": "show"}, "inputs": {
        "id": {"node": "check", "output": "folder"}, "note": {"node": "check", "output": "note"}, "done": {"node": "trigger", "output": "done"},
        "size": {"node": "trigger", "output": "size"}, "ink": {"node": "trigger", "output": "ink"}}},
      {"id": "show", "kind": {"type": "respond", "response": {"type": "page", "page": "folder", "values": {"id": {"node": "change", "output": "id"}}}}}]},
    {"id": "clear", "trigger": {"type": "request", "method": "post", "path": "/clear",
      "fields": [{"name": "row", "required": true, "kind": {"type": "ref", "collection": "folders"}}]}, "start": "change", "nodes": [
      {"id": "change", "kind": {"type": "update", "collection": "folders"}, "inputs": {
        "id": {"node": "trigger", "output": "row"}, "note": "", "done": "", "size": "", "parent": ""}}]},
    REMOVE]}}}"##;

/// A flow that removes: its address, its collection, whether what refers to the row goes too.
const REMOVES: [(&str, &str, bool); 3] = [("alone", "folders", false), ("all", "folders", true), ("list", "lists", false)];

struct Server {
    running: Running,
    addr: SocketAddr,
    data: PathBuf,
}

async fn launch(name: &str) -> Server {
    let remove = REMOVES.map(|(id, collection, too)| {
        format!(
            r#"{{"id": "{id}", "trigger": {{"type": "request", "method": "delete", "path": "/{id}", "fields": [{{"name": "row", "required": true, "kind": {{"type": "ref", "collection": "{collection}"}}}}]}},
              "start": "remove", "nodes": [{{"id": "remove", "kind": {{"type": "delete", "collection": "{collection}", "withReferrers": {too}}}, "inputs": {{"id": {{"node": "trigger", "output": "row"}}}}}}]}}"#
        )
    });
    let mut file = serde_json::from_str(&SITE.replace("REMOVE", &remove.join(", "))).expect("JSON");
    looks(&mut file);
    let site = from_json(&file.to_string()).unwrap_or_else(|why| panic!("{why}"));
    let data = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("changing-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    let mut options = Options::new("127.0.0.1:0".parse().expect("an address"), data.clone());
    options.limits.set_posts(0, 0);
    options.log = Arc::new(|_: &str| {});
    let running = start(site, options).await.unwrap_or_else(|why| panic!("{why}"));
    let addr = running.addr();
    Server { running, addr, data }
}

impl Server {
    async fn sql(&self, statement: &str) -> Vec<sqlx::sqlite::SqliteRow> {
        let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", self.data.join("site.db").display())).await.expect("opens");
        let rows = sqlx::query(sqlx::AssertSqlSafe(statement.to_owned())).fetch_all(&pool).await.unwrap_or_else(|why| panic!("{statement}: {why}"));
        pool.close().await;
        rows
    }

    /// Stores a folder called `id` in the folder `parent`.
    async fn folder(&self, id: &str, parent: Option<&str>) {
        let parent = parent.map_or("NULL".to_owned(), |p| format!("'{p}'"));
        self.sql(&format!("INSERT INTO folders (id, title, ink, parent) VALUES ('{id}', '{id}', 'Red', {parent})")).await;
    }

    async fn ids(&self, table: &str) -> String {
        use sqlx::Row;
        let rows = self.sql(&format!("SELECT id FROM {table} ORDER BY id")).await;
        rows.iter().map(|r| r.get::<String, _>(0)).collect::<Vec<_>>().join(" ")
    }

    async fn remove(&self, how: &str, id: &str) -> Reply {
        request(self.addr, "DELETE", &format!("/{how}?row={id}"), &[], b"").await
    }

    async fn save(&self, pairs: &[(&str, &str)]) -> Reply {
        self.send("/save", pairs).await
    }

    async fn send(&self, to: &str, pairs: &[(&str, &str)]) -> Reply {
        let body = form_urlencoded::Serializer::new(String::new()).extend_pairs(pairs).finish();
        request(self.addr, "POST", to, &[("Content-Type", "application/x-www-form-urlencoded")], body.as_bytes()).await
    }
}

const A: &str = "0000000000000000000000000000000a";

#[tokio::test]
async fn a_form_starts_from_its_row_and_an_update_changes_what_is_wired_and_nothing_else() {
    let s = launch("form").await;
    s.folder("b", None).await;
    s.folder(A, Some("b")).await;
    let page = async || request(s.addr, "GET", &format!("/folder/{A}"), &[], b"").await.text();

    // Nothing in it yet: an empty text area, nothing ticked, and the ink it has.
    let empty = page().await;
    for piece in ["name=\"note\"></textarea>", "name=\"done\">", "value=\"Big\">", "<option value=\"Red\" selected>", "<option value=\"Black\">"] {
        assert!(empty.contains(piece), "{piece} in {empty}");
    }
    assert!(!empty.contains(" checked"), "{empty}");

    // What a person typed comes back as text, its first line break and its markup too.
    let note = "\n\"One\" & <two>\n</textarea><script>x</script>";
    let saved = s.save(&[("folder", A), ("note", note), ("done", "on"), ("size", "Big"), ("ink", "Black")]).await;
    assert_eq!((saved.status, saved.header("location")), (303, Some(format!("/folder/{A}").as_str())), "{}", saved.text());
    let full = page().await;
    for piece in [
        ">&#10;&#10;&quot;One&quot; &amp; &lt;two&gt;&#10;&lt;/textarea&gt;&lt;script&gt;x&lt;/script&gt;</textarea>",
        "name=\"done\" checked>",
        "value=\"Big\" checked>",
        "value=\"Small\">",
        "<option value=\"Black\" selected>",
        "<option value=\"Red\">",
    ] {
        assert!(full.contains(piece), "{piece} in {full}");
    }

    // Left empty, a field is emptied; one the flow has no wire for stays; one the row must have refuses the lot.
    assert_eq!(s.save(&[("folder", A), ("note", ""), ("ink", "Red")]).await.status, 303);
    assert_eq!(page().await, empty);
    assert_eq!(s.sql(&format!("SELECT 1 FROM folders WHERE id = '{A}' AND title = '{A}' AND parent = 'b' AND note IS NULL")).await.len(), 1);
    assert_eq!(s.save(&[("folder", A), ("note", "Kept?")]).await.status, 400);
    assert_eq!(page().await, empty);
    // A row that isn't there is not made.
    assert_eq!(s.save(&[("folder", &A.replace('a', "c")), ("note", "Hello"), ("ink", "Red")]).await.status, 404);
    assert_eq!(s.ids("folders").await, format!("{A} b"));
    s.running.stop().await;
}

#[tokio::test]
async fn an_update_empties_what_the_site_says_to_empty() {
    let s = launch("clear").await;
    s.folder("b", None).await;
    s.folder(A, Some("b")).await;
    s.sql(&format!("UPDATE folders SET note = 'Hello', done = 1, size = 'Big' WHERE id = '{A}'")).await;
    let cleared = s.send("/clear", &[("row", A)]).await;
    assert!(cleared.status < 300, "{} {}", cleared.status, cleared.text());
    let empty = "note IS NULL AND done IS NULL AND size IS NULL AND parent IS NULL";
    assert_eq!(s.sql(&format!("SELECT 1 FROM folders WHERE id = '{A}' AND title = '{A}' AND ink = 'Red' AND {empty}")).await.len(), 1);
    s.running.stop().await;
}

#[tokio::test]
async fn a_row_others_refer_to_stays_unless_they_go_too() {
    let s = launch("refers").await;
    for (id, parent) in [("a", None), ("b", Some("a")), ("c", Some("b")), ("d", None), ("e", Some("d"))] {
        s.folder(id, parent).await;
    }
    s.sql("INSERT INTO lists (id, of) VALUES ('x', '[\"d\",\"c\"]'), ('y', '[\"d\"]')").await;

    let kept = s.remove("alone", "a").await;
    assert!(kept.status == 400 && kept.text().contains("still refer to this"), "{} {}", kept.status, kept.text());
    // A list that names it refers to it as well, though the database's own rule can't see that.
    assert_eq!(s.remove("alone", "c").await.status, 400);
    assert_eq!((s.ids("folders").await.as_str(), s.ids("lists").await.as_str()), ("a b c d e", "x y"));
    assert_eq!(s.remove("list", "x").await.status, 204);
    assert_eq!(s.remove("alone", "c").await.status, 204);
    assert_eq!(s.remove("alone", "c").await.status, 404, "it is there no more");
    assert_eq!((s.ids("folders").await.as_str(), s.ids("lists").await.as_str()), ("a b d e", "y"));

    // With what refers to it: what is in it, and the list that names it. The rest stays.
    assert_eq!(s.remove("all", "d").await.status, 204);
    assert_eq!((s.ids("folders").await.as_str(), s.ids("lists").await.as_str()), ("a b", ""));

    // Rows that refer to each other, and one to itself.
    s.sql("UPDATE folders SET parent = 'b' WHERE id = 'a'").await;
    assert_eq!(s.remove("alone", "a").await.status, 400);
    assert_eq!(s.remove("all", "a").await.status, 204);
    s.folder("f", Some("f")).await;
    assert_eq!(s.remove("alone", "f").await.status, 204, "a row that only refers to itself is in nobody's way");
    assert_eq!(s.ids("folders").await, "");
    s.running.stop().await;
}
