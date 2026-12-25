//! Finding rows by the words in them (WC-38f, `docs/design.md` §39.7), against a real server on a free port: what a search keeps, what the box
//! and the "More" link hold, and that the index follows the rows, a restart and a site that searches no more.

mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::{looks, request};
use sqlx::Row;
use webcraft_model::file::from_json;
use webcraft_serve::{Options, Running, start};

/// People with a name, a note and a code. The first page searches the names and notes, two at a time, and the second the codes.
const SITE: &str = r##"{"format": "webcraft", "version": 3, "site": {"name": "People", "lang": "en", "breakpoints": [], "tokens": [],
"theme": {"page": "#ffffff", "text": "#1a1a1a"},
"pages": [{"slug": "index", "title": "People", "body": [
  {"tag": {"type": "form", "value": {"action": ""}}, "name": "", "children": [
    {"tag": {"type": "input", "value": {"kind": "text", "name": "find"}}, "name": ""}, {"tag": {"type": "submit"}, "name": "", "text": "Find"}]},
  {"tag": {"type": "p"}, "name": "", "text": "Found: ", "children": [
    {"tag": {"type": "total", "value": {"collection": "people", "filter": {"field": "name", "finds": {"input": "find", "also": ["note"]}}}}, "name": ""}]},
  {"tag": {"type": "repeat", "value": {"collection": "people", "limit": 2, "order": {"field": "name"}, "empty": "Nobody.",
    "filter": {"field": "name", "finds": {"input": "find", "also": ["note"]}}}}, "name": "", "children": [
      {"tag": {"type": "p"}, "name": "", "children": [{"tag": {"type": "hole", "value": {"name": "name"}}, "name": ""}]}]}]},
 {"slug": "codes", "title": "Codes", "body": [
  {"tag": {"type": "form", "value": {"action": ""}}, "name": "", "children": [
    {"tag": {"type": "input", "value": {"kind": "text", "name": "code"}}, "name": ""}, {"tag": {"type": "submit"}, "name": "", "text": "Find"}]},
  {"tag": {"type": "p"}, "name": "", "text": "Found: ", "children": [{"tag": {"type": "total", "value": {"collection": "people",
    "filter": {"field": "code", "finds": {"input": "code"}, "and": {"field": "name", "isNot": "Ada Park"}}}}, "name": ""}]}]}],
"backend": {"collections": [{"name": "people", "shownTo": {"type": "anyone"}, "fields": [
  {"name": "name", "kind": {"type": "text", "max": 100}, "required": true}, {"name": "note", "kind": {"type": "longText", "max": 1000}},
  {"name": "code", "kind": {"type": "text", "max": 100}}]}]}}}"##;

const PEOPLE: [(&str, &str, &str); 5] = [
    ("Ada Park", "Runs the Lantern Café", "blue-7"),
    ("Zoë Ng", "zoe@example.org, met at Lantern", "blue-8"),
    ("Bo O'Neil", "50% off, \"by the door\"", "red-9"),
    ("山田 花子", "Kyoto OR Osaka", ""),
    ("Cy Lantern", "", "green"),
];

/// What is typed, and who has it, in the order of their names.
const FOUND: [(&str, &str); 21] = [
    ("", "Ada Park, Bo O'Neil, Cy Lantern, Zoë Ng, 山田 花子"),
    ("   ", "Ada Park, Bo O'Neil, Cy Lantern, Zoë Ng, 山田 花子"),
    ("ada", "Ada Park"),
    ("LANT", "Ada Park, Cy Lantern, Zoë Ng"),
    // Every word, in any of the fields and any order.
    ("lantern zoe", "Zoë Ng"),
    ("cafe ada", "Ada Park"),
    ("ZOË", "Zoë Ng"),
    ("antern", ""),
    ("zoe@example.org", "Zoë Ng"),
    ("o'neil", "Bo O'Neil"),
    ("山田", "山田 花子"),
    // What means something to the index is only words here.
    ("OR osaka", "山田 花子"),
    ("ada OR cy", ""),
    ("\"by the", "Bo O'Neil"),
    ("name : ada", ""),
    ("code:blue", ""),
    ("NOT ada", ""),
    ("*", ""),
    ("\") OR (\"", "Zoë Ng, 山田 花子"),
    ("50%", "Bo O'Neil"),
    // Only the fields the page names: this is a code, which the other page searches.
    ("green", ""),
];

fn folder(name: &str) -> PathBuf {
    let data = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("finding-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    data
}

async fn serve(site: &str, data: &Path) -> Running {
    let mut file = serde_json::from_str(site).expect("JSON");
    looks(&mut file);
    let site = from_json(&file.to_string()).unwrap_or_else(|why| panic!("{why}"));
    let mut options = Options::new("127.0.0.1:0".parse().expect("an address"), data.to_path_buf());
    options.log = Arc::new(|_: &str| {});
    start(site, options).await.unwrap_or_else(|why| panic!("{why}"))
}

async fn sql(data: &Path, statement: &str) -> Vec<sqlx::sqlite::SqliteRow> {
    let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", data.join("site.db").display())).await.expect("opens");
    let rows = sqlx::query(sqlx::AssertSqlSafe(statement.to_owned())).fetch_all(&pool).await.unwrap_or_else(|why| panic!("{statement}: {why}"));
    pool.close().await;
    rows
}

async fn add(data: &Path, id: usize, (name, note, code): (&str, &str, &str)) {
    let q = |text: &str| text.replace('\'', "''");
    let row = format!("INSERT INTO people (id, name, note, code) VALUES ('{id:032x}', '{}', '{}', '{}')", q(name), q(note), q(code));
    sql(data, &row).await;
}

async fn page(s: &Running, path: &str) -> String {
    let reply = request(s.addr(), "GET", path, &[], b"").await;
    assert_eq!(reply.status, 200, "{path}");
    reply.text().replace("&#39;", "'").replace("&amp;", "&")
}

fn asking(name: &str, words: &str) -> String {
    form_urlencoded::Serializer::new(String::new()).append_pair(name, words).finish()
}

/// Everyone a search finds, by going on through every "More" link, and what the page says they come to.
async fn found(s: &Running, words: &str) -> String {
    let (mut names, mut at) = (Vec::new(), format!("/?{}", asking("find", words)));
    loop {
        let page = page(s, &at).await;
        let part = |start: &str, end: &str| {
            page.split(start).skip(1).filter_map(|p| p.split_once(end)).map(|(p, _)| p.trim().to_owned()).collect::<Vec<_>>()
        };
        let lines: Vec<String> = part("<p>", "</p>");
        let shown = lines.iter().filter(|l| !l.starts_with("Found:") && *l != "Nobody.").cloned();
        names.extend(shown);
        let Some(more) = part("<a href=\"?after=", "\">More").pop() else {
            let total: usize = lines[0].trim_start_matches("Found:").trim().parse().expect("a number");
            assert_eq!(total, names.len(), "the total of {words:?}");
            assert_eq!(lines.contains(&"Nobody.".to_owned()), names.is_empty(), "{words:?}");
            return names.join(", ");
        };
        at = format!("/?after={more}");
    }
}

#[tokio::test]
async fn a_search_keeps_the_rows_with_every_word_typed_in_the_fields_it_names() {
    let data = folder("words");
    let s = serve(SITE, &data).await;
    for (id, person) in PEOPLE.into_iter().enumerate() {
        add(&data, id, person).await;
    }
    for (words, names) in FOUND {
        assert_eq!(found(&s, words).await, names, "{words:?}");
    }
    // As many words as an address can carry.
    assert_eq!(found(&s, &"lantern ".repeat(700)).await, "Ada Park, Cy Lantern, Zoë Ng");
    // A search beside another filter, and one page's words are nothing to another.
    for (query, count) in [("code=blue", "1"), ("code=", "4"), ("find=ada", "4"), ("code=red&code=blue", "1"), ("code=lantern", "0")] {
        let page = page(&s, &format!("/codes.html?{query}")).await;
        assert!(page.split_whitespace().collect::<String>().contains(&format!("Found:{count}<")), "{query}: {page}");
    }
    s.stop().await;
}

#[tokio::test]
async fn the_box_keeps_what_was_typed_as_text_and_asks_for_the_page_again() {
    let data = folder("box");
    let s = serve(SITE, &data).await;
    let words = "\"><script>alert(1)</script>&";
    let html = request(s.addr(), "GET", &format!("/?{}", asking("find", words)), &[], b"").await.text();
    assert!(html.contains("name=\"find\" value=\"&quot;&gt;&lt;script&gt;alert(1)&lt;/script&gt;&amp;\""), "{html}");
    assert!(html.contains("<form role=\"search\"") && !html.contains("method="), "{html}");
    // With more to see, the link has the words too, whatever is in them.
    for id in 0..3 {
        add(&data, id, ("Al Rt", "script 1", "")).await;
    }
    let html = request(s.addr(), "GET", &format!("/?{}", asking("find", "\"<al&rt=1 ")), &[], b"").await.text();
    assert!(html.contains(&format!("href=\"?after={:032x}&amp;find=%22%3Cal%26rt%3D1%20\"", 1)), "{html}");
    s.stop().await;
}

#[tokio::test]
async fn the_index_follows_the_rows_and_the_site_and_keeps_nothing_that_was_removed() {
    let data = folder("index");
    let s = serve(SITE, &data).await;
    for (id, person) in PEOPLE.into_iter().enumerate() {
        add(&data, id, person).await;
    }
    sql(&data, "UPDATE people SET name = 'Ada Quill', note = NULL WHERE name = 'Ada Park'").await;
    sql(&data, "PRAGMA secure_delete = ON; DELETE FROM people WHERE name = 'Cy Lantern'").await;
    for (words, names) in [("park", ""), ("quill", "Ada Quill"), ("lantern", "Zoë Ng"), ("cy", "")] {
        assert_eq!(found(&s, words).await, names, "{words:?}");
    }
    s.stop().await;
    let file = std::fs::read(data.join("site.db")).expect("reads").to_ascii_lowercase();
    let holds = |word: &str| file.windows(word.len()).any(|w| w == word.as_bytes());
    assert!(holds("quill") && !holds("green") && !holds("park"), "a removed row's words are still in the file");

    // Whatever was done to the file in between: rows added by hand, and numbered anew.
    sql(&data, "DROP TRIGGER \"_find_people_come\"").await;
    add(&data, 9, ("Di Quill", "", "blue-1")).await;
    sql(&data, "VACUUM").await;
    let s = serve(SITE, &data).await;
    for (words, names) in [("quill", "Ada Quill, Di Quill"), ("lantern", "Zoë Ng"), ("osaka", "山田 花子")] {
        assert_eq!(found(&s, words).await, names, "{words:?} after a restart");
    }
    s.stop().await;

    // A site that searches no more leaves no index, and the rows are as they were.
    let plain =
        SITE.replace(r#"{"input": "find", "also": ["note"]}"#, "0").replace(r#"{"input": "code"}"#, "0").replace("finds\": 0", "isNot\": \"x\"");
    let s = serve(&plain, &data).await;
    let left = sql(&data, "SELECT count(*) FROM sqlite_master WHERE name LIKE '\\_find%' ESCAPE '\\'").await;
    assert_eq!(left[0].get::<i64, _>(0), 0, "an index is left");
    assert_eq!(sql(&data, "SELECT id FROM people").await.len(), 5);
    s.stop().await;
}

#[tokio::test]
async fn with_no_order_of_its_own_a_search_puts_the_best_match_first_and_goes_on_from_there() {
    let data = folder("best");
    let s = serve(&SITE.replace(r#""order": {"field": "name"}, "#, ""), &data).await;
    for (id, (name, note)) in [
        ("Al", "a lamp among a great many other words that are here to make this longer than the rest of them"),
        ("Bo", "a lamp"),
        ("Cy Lamp", "nothing"),
        ("Di", "a lamp, a lamp and a lamp"),
        ("Ed", "no light"),
        // As good as Bo's: of two alike, the newer comes first.
        ("Fay", "a lamp"),
    ]
    .into_iter()
    .enumerate()
    {
        add(&data, id, (name, note, "")).await;
    }
    // Two at a time, so this also follows the links to the rest.
    assert_eq!(found(&s, "lamp").await, "Cy Lamp, Di, Fay, Bo, Al");
    assert_eq!(found(&s, "").await, "Fay, Ed, Di, Cy Lamp, Bo, Al", "newest first when nothing is asked");
    // A cursor of a row that isn't found any more goes on to nothing, not to everything.
    let html = page(&s, &format!("/?find=lamp&after={:032x}", 4)).await;
    assert!(html.contains("Nobody."), "{html}");
    s.stop().await;
}
