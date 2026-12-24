//! Counting and adding up what a site keeps (WC-38e, `docs/design.md` §39.7), against a real server on a free port: totals, rows by a fixed
//! value, the words for no rows, and a line left out when it has no value.

mod common;

use std::path::PathBuf;
use std::sync::Arc;

use common::{looks, request};
use webcraft_model::file::from_json;
use webcraft_serve::{Options, start};

/// A page of its things: totals called by a letter, the open ones, and a list that is always empty; and a page for one thing, which counts the
/// others with its note.
const SITE: &str = r##"{"format": "webcraft", "version": 3, "site": {"name": "Things", "lang": "en", "timeZone": "America/New_York", "breakpoints": [], "tokens": [],
"theme": {"page": "#ffffff", "text": "#1a1a1a"},
"pages": [{"slug": "index", "title": "Things", "body": [
  TOTALS,
  {"tag": {"type": "repeat", "value": {"collection": "things", "filter": {"field": "state", "is": "Open"}, "order": {"field": "name"}, "empty": "None are open."}}, "name": "", "children": [
    {"tag": {"type": "p"}, "name": "", "children": [{"tag": {"type": "hole", "value": {"name": "name"}}, "name": ""}]},
    {"tag": {"type": "p"}, "name": "", "text": "Note: ", "children": [{"tag": {"type": "hole", "value": {"name": "note", "needed": true}}, "name": ""}]},
    {"tag": {"type": "p"}, "name": "", "text": "Price: ", "children": [{"tag": {"type": "hole", "value": {"name": "price"}}, "name": ""}]}]},
  {"tag": {"type": "repeat", "value": {"collection": "things", "filter": {"field": "state", "is": "Lost"}, "empty": "Nothing <is> lost."}}, "name": "", "children": [
    {"tag": {"type": "p"}, "name": "", "text": "Lost"}]}]},
 {"slug": "thing", "title": "Thing", "item": "things", "body": [
  {"tag": {"type": "p"}, "name": "", "text": "Alike: ", "children": [
    {"tag": {"type": "total", "value": {"collection": "things", "filter": {"field": "note", "value": "note"}}}, "name": ""}]}]}],
"backend": {"collections": [{"name": "things", "shownTo": {"type": "anyone"}, "fields": [
  {"name": "name", "kind": {"type": "text", "max": 100}, "required": true}, {"name": "note", "kind": {"type": "text", "max": 100}},
  {"name": "state", "kind": {"type": "choice", "options": ["Open", "Done", "Lost"]}, "required": true},
  {"name": "price", "kind": {"type": "number"}}, {"name": "sold", "kind": {"type": "bool"}}, {"name": "day", "kind": {"type": "date"}}]}]}}}"##;

/// Each total of the page, and what it comes to over the rows of the test.
const TOTALS: [(&str, &str); 13] = [
    ("", "4"),
    (r#", "sum": "price""#, "160.6"),
    (r#", "filter": {"field": "state", "is": "Open"}"#, "3"),
    (r#", "filter": {"field": "state", "is": "Open"}, "sum": "price""#, "160.3"),
    (r#", "filter": {"field": "state", "is": "Lost"}, "sum": "price""#, "0"),
    (r#", "filter": {"field": "sold", "is": true}"#, "1"),
    (r#", "filter": {"field": "price", "is": 80.1}"#, "1"),
    (
        r#", "filter": {"field": "day", "is": "2027-01-05", "and": {"field": "sold", "is": false, "and": {"field": "state", "is": "Open"}}}, "sum": "price""#,
        "80.2",
    ),
    (r#", "filter": {"field": "day", "is": "2027-01-05"}"#, "2"),
    // Anything but red is also what has no note at all.
    (r#", "filter": {"field": "note", "isNot": "red"}"#, "2"),
    // It is the 6th at 00:30 in UTC, and still the 5th for this site.
    (r#", "filter": {"field": "day", "beforeDay": 0}"#, "0"),
    (r#", "filter": {"field": "day", "fromDay": 0, "and": {"field": "day", "beforeDay": 1}}"#, "2"),
    (r#", "filter": {"field": "day", "fromDay": 1}"#, "1"),
];

#[tokio::test]
async fn totals_rows_by_a_fixed_value_words_for_no_rows_and_lines_left_out() {
    let total = |(n, (of, _)): (usize, &(&str, &str))| {
        format!(
            r#"{{"tag": {{"type": "p"}}, "name": "", "text": "T{n}: ", "children": [{{"tag": {{"type": "total", "value": {{"collection": "things"{of}}}}}, "name": ""}}]}}"#
        )
    };
    let totals: Vec<String> = TOTALS.iter().enumerate().map(total).collect();
    let mut file = serde_json::from_str(&SITE.replace("TOTALS", &totals.join(", "))).expect("JSON");
    looks(&mut file);
    let site = from_json(&file.to_string()).unwrap_or_else(|why| panic!("{why}"));
    let data = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("counting-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    let mut options = Options::new("127.0.0.1:0".parse().expect("an address"), data.clone());
    options.log = Arc::new(|_: &str| {});
    options.clock = Arc::new(|| 1_799_195_400);
    // An operator's limit on the rows drawn isn't one on what is counted.
    options.limits.page_rows = Some(2);
    let running = start(site, options).await.unwrap_or_else(|why| panic!("{why}"));
    // What a browser reads of a page, its spaces made one.
    let get = async |path: &str| {
        let html = request(running.addr(), "GET", path, &[], b"").await.text();
        html.split_whitespace().collect::<Vec<_>>().join(" ").replace(": <", ":<")
    };

    let empty = get("/").await;
    for (n, _) in TOTALS.iter().enumerate() {
        assert!(empty.contains(&format!("T{n}: 0")), "T{n} in {empty}");
    }
    assert!(empty.contains("<p>None are open.</p>") && empty.contains("<p>Nothing &lt;is&gt; lost.</p>"), "{empty}");

    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", data.join("site.db").display())).await.expect("opens");
    let id = |n: usize| format!("{n:032x}");
    for (n, (name, note, state, price, sold, day)) in [
        ("Ada", "'red'", "Open", "80.1", "1", "'2027-01-05'"),
        ("Bo", "NULL", "Open", "80.2", "0", "'2027-01-05'"),
        ("Cy", "NULL", "Open", "NULL", "NULL", "NULL"),
        ("Di", "'red'", "Done", "0.3", "NULL", "'2027-01-06'"),
    ]
    .iter()
    .enumerate()
    {
        let row = format!(
            "INSERT INTO things (id, name, note, state, price, sold, day) VALUES ('{}', '{name}', {note}, '{state}', {price}, {sold}, {day})",
            id(n)
        );
        sqlx::query(sqlx::AssertSqlSafe(row)).execute(&pool).await.expect("stores");
    }
    pool.close().await;

    let page = get("/").await;
    for (n, (_, comes_to)) in TOTALS.iter().enumerate() {
        assert!(page.contains(&format!("T{n}: {comes_to}</p>")) || page.contains(&format!("T{n}: {comes_to} </p>")), "T{n} is {comes_to} in {page}");
    }
    // The first two that are open, as the operator says; a note only where there is one, and a price's line always.
    assert!(page.contains("Ada") && page.contains("Bo") && !page.contains("Cy<") && !page.contains("Di<"), "{page}");
    assert_eq!((page.matches("Note:").count(), page.matches("Price:").count()), (1, 2), "{page}");
    assert!(!page.contains("None are open."), "{page}");

    // By a field of the page's own row; one that has no note has nothing alike, not everything.
    for (n, alike) in [(0, "Alike: 2"), (1, "Alike: 0")] {
        let page = get(&format!("/thing/{}", id(n))).await;
        assert!(page.contains(alike), "{alike} in {page}");
    }
    running.stop().await;
}

/// Counts the things whose name and note are as they were sent, and says so: the way a flow asks "has this person done it already?".
const COUNTS: &str = r##"{"format": "webcraft", "version": 3, "site": {"name": "Counts", "lang": "en", "breakpoints": [], "tokens": [],
"theme": {"page": "#ffffff", "text": "#1a1a1a"},
"pages": [{"slug": "index", "title": "Counts", "body": [{"tag": {"type": "p"}, "name": "", "text": "Nothing"}]}],
"backend": {"collections": [{"name": "things", "fields": [
  {"name": "name", "kind": {"type": "text", "max": 100}, "required": true}, {"name": "note", "kind": {"type": "text", "max": 100}},
  {"name": "alike", "kind": {"type": "number", "min": 0, "whole": true}, "required": true}]}],
"flows": [{"id": "add", "trigger": {"type": "request", "method": "post", "path": "/api/things", "fields": [
    {"name": "name", "kind": {"type": "text", "max": 100}, "required": true}, {"name": "note", "kind": {"type": "text", "max": 100}}]}, "start": "check", "nodes": [
  {"id": "check", "kind": {"type": "validate", "fields": [{"name": "name", "kind": {"type": "text", "max": 100}, "required": true},
    {"name": "note", "kind": {"type": "text", "max": 100}}]},
   "inputs": {"name": {"node": "trigger", "output": "name"}, "note": {"node": "trigger", "output": "note"}}, "next": {"next": "count"}},
  {"id": "count", "kind": {"type": "total", "collection": "things", "filter": {"field": "name", "value": "called", "and": {"field": "note", "value": "saying"}}},
   "inputs": {"called": {"node": "check", "output": "name"}, "saying": {"node": "check", "output": "note"}}, "next": {"next": "store"}},
  {"id": "store", "kind": {"type": "store", "collection": "things"}, "inputs": {"name": {"node": "check", "output": "name"},
    "note": {"node": "check", "output": "note"}, "alike": {"node": "count", "output": "total"}}, "next": {"next": "say"}},
  {"id": "say", "kind": {"type": "respond", "response": {"type": "json", "fields": [
    {"name": "alike", "kind": {"type": "number"}, "required": true}]}}, "inputs": {"alike": {"node": "count", "output": "total"}}}]}]}}}"##;

#[tokio::test]
async fn a_flow_counts_the_rows_that_match_what_it_was_given() {
    let mut file = serde_json::from_str(COUNTS).expect("JSON");
    looks(&mut file);
    let site = from_json(&file.to_string()).unwrap_or_else(|why| panic!("{why}"));
    let data = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("counts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    let mut options = Options::new("127.0.0.1:0".parse().expect("an address"), data);
    options.log = Arc::new(|_: &str| {});
    let running = start(site, options).await.unwrap_or_else(|why| panic!("{why}"));
    for (body, alike) in [
        (r#"{"name": "Ada", "note": "red"}"#, 0),
        (r#"{"name": "Ada", "note": "red"}"#, 1),
        (r#"{"name": "Ada", "note": "blue"}"#, 0),
        (r#"{"name": "Ada", "note": "red"}"#, 2),
        // With no note there is nothing to compare, and nothing is alike: not every Ada.
        (r#"{"name": "Ada"}"#, 0),
        (r#"{"name": "Ada"}"#, 0),
    ] {
        let said = request(running.addr(), "POST", "/api/things", &[("content-type", "application/json")], body.as_bytes()).await.text();
        assert!(said.contains(&format!("\"alike\":{alike}")), "{body}: {said}");
    }
    running.stop().await;
}
