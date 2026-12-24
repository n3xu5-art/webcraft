//! Rows out to a spreadsheet's file and in from one (WC-38f, `docs/design.md` §39.7), on a data folder that a server has made and may be running
//! on: every kind of field goes out and comes back the same, and each line that can't be taken is named with its reason and changes nothing.

mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::{looks, public, secret};
use webcraft_model::Site;
use webcraft_model::file::from_json;
use webcraft_serve::rows::{Import, export, import};
use webcraft_serve::{Options, Running, start};

const SITE: &str = r##"{"format": "webcraft", "version": 3, "site": {"name": "Things", "lang": "en", "breakpoints": [], "tokens": [],
"theme": {"page": "#ffffff", "text": "#1a1a1a"},
"pages": [{"slug": "index", "title": "Things", "body": [
  {"tag": {"type": "form", "value": {"action": ""}}, "name": "", "children": [
    {"tag": {"type": "input", "value": {"kind": "text", "name": "find"}}, "name": ""}, {"tag": {"type": "submit"}, "name": "", "text": "Find"}]},
  {"tag": {"type": "p"}, "name": "", "text": "Found: ", "children": [
    {"tag": {"type": "total", "value": {"collection": "things", "filter": {"field": "name", "finds": {"input": "find"}}}}, "name": ""}]}]}],
"backend": {"collections": [{"name": "things", "shownTo": {"type": "anyone"}, "fields": [
  {"name": "name", "kind": {"type": "text", "max": 60}, "required": true}, {"name": "long_note", "kind": {"type": "longText", "max": 1000}},
  {"name": "email", "kind": {"type": "email"}, "unique": true}, {"name": "size", "kind": {"type": "choice", "options": ["Small", "Big, really"]}},
  {"name": "price", "kind": {"type": "number"}}, {"name": "many", "kind": {"type": "number", "min": 0, "max": 99, "whole": true}},
  {"name": "done", "kind": {"type": "bool"}}, {"name": "day", "kind": {"type": "date"}}, {"name": "at", "kind": {"type": "dateTime"}},
  {"name": "tags", "kind": {"type": "list", "of": {"type": "text", "max": 20}}}, {"name": "parent", "kind": {"type": "ref", "collection": "things"}},
  {"name": "who", "kind": {"type": "person"}}, {"name": "secret", "kind": {"type": "sealed"}}]}]}}}"##;

const A: &str = "0000000000000000000000000000000a";
const B: &str = "0000000000000000000000000000000b";

struct Here {
    site: Site,
    data: PathBuf,
    rt: tokio::runtime::Runtime,
    running: Option<Running>,
}

/// A site that is being served, from a new folder.
fn here(name: &str) -> Here {
    let mut file = serde_json::from_str(SITE).expect("JSON");
    looks(&mut file);
    let site = from_json(&file.to_string()).unwrap_or_else(|why| panic!("{why}"));
    let data = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("moving-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    let rt = tokio::runtime::Runtime::new().expect("a runtime");
    let mut options = Options::new("127.0.0.1:0".parse().expect("an address"), data.clone());
    options.log = Arc::new(|_: &str| {});
    let running = rt.block_on(start(site.clone(), options)).unwrap_or_else(|why| panic!("{why}"));
    Here { site, data, rt, running: Some(running) }
}

impl Here {
    fn out(&self) -> String {
        export(&self.site, &self.data, "things").unwrap_or_else(|why| panic!("{why}"))
    }

    fn bring(&self, text: &str) -> Import {
        import(&self.site, &self.data, "things", text, false, false).unwrap_or_else(|why| panic!("{why}"))
    }

    /// Why a file can't be read at all.
    fn no(&self, text: &str) -> String {
        import(&self.site, &self.data, "things", text, true, false).expect_err("refused").to_string()
    }

    fn sql(&self, statement: &str) {
        self.rt.block_on(async {
            let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", self.data.join("site.db").display())).await.expect("opens");
            sqlx::query(sqlx::AssertSqlSafe(statement.to_owned())).execute(&pool).await.unwrap_or_else(|why| panic!("{statement}: {why}"));
            pool.close().await;
        });
    }

    /// How many things the site's own page finds.
    fn found(&self, words: &str) -> String {
        let addr = self.running.as_ref().expect("running").addr();
        let page = self.rt.block_on(common::request(addr, "GET", &format!("/?find={words}"), &[], b"")).text();
        page.split("Found:").nth(1).and_then(|p| p.split('<').next()).expect("a total").trim().to_owned()
    }
}

impl Drop for Here {
    fn drop(&mut self) {
        if let Some(running) = self.running.take() {
            self.rt.block_on(running.stop());
        }
    }
}

fn said(refused: &[(usize, String)]) -> String {
    refused.iter().map(|(n, why)| format!("{n} {why}")).collect::<Vec<_>>().join("\n")
}

#[test]
fn every_kind_of_field_goes_out_and_comes_back_the_same() {
    let h = here("kinds");
    let keys = webcraft_seal::Recipients::parse(public(&secret(1)).as_bytes()).expect("a key");
    let sealed = keys.seal("hello", 1_800_000_000).expect("seals");
    let who = "A".repeat(43);
    h.sql(&format!(
        "INSERT INTO things VALUES ('{A}', '=cmd()', 'It said \"hi\", then\n- left', 'ada@example.org', 'Big, really', -0.1, 7, 1, '2027-01-05', \
         '2027-01-05T10:00:00Z', '[\"-one\",\"two, three\"]', NULL, '{who}', '{sealed}')"
    ));
    h.sql(&format!("INSERT INTO things (id, name, parent) VALUES ('{B}', '''+1 555', '{A}')"));
    let text = h.out();
    let start = "\u{feff}id,name,long_note,email,size,price,many,done,day,at,tags,parent,who,secret\r\n";
    let first = format!(
        "{A},'=cmd(),\"It said \"\"hi\"\", then\n- left\",ada@example.org,\"Big, really\",-0.1,7,yes,2027-01-05,2027-01-05T10:00:00Z,\"'-one\ntwo, three\",,{who},\"'{sealed}\"\r\n"
    );
    assert!(text.starts_with(&format!("{start}{first}")), "{text}");
    assert!(text.ends_with(&format!("\r\n{B},''+1 555,,,,,,,,,,{A},,\r\n")), "{text}");
    // Taken back into the same rows, nothing changes; into none, they are the same rows again, whichever comes first.
    assert_eq!(h.bring(&text), Import { added: 0, changed: 2, refused: vec![], written: true });
    assert_eq!(h.out(), text);
    h.sql("DELETE FROM things WHERE parent IS NOT NULL");
    h.sql("DELETE FROM things");
    assert_eq!(h.bring(&text), Import { added: 2, changed: 0, refused: vec![], written: true });
    assert_eq!(h.out(), text);
}

#[test]
fn a_file_from_elsewhere_adds_rows_that_the_running_site_finds_at_once() {
    let h = here("elsewhere");
    // Excel in a country that writes 1,5 parts cells with a semicolon, and it writes TRUE.
    let done = h.bring("Name;Long note;DONE;Tags;parent\r\nAda Park;+1 555 0100;TRUE;red;\r\n\r\nBo Quill;;FALSE;;\r\n");
    assert_eq!(done, Import { added: 2, changed: 0, refused: vec![], written: true });
    assert_eq!((h.found("quill"), h.found("")), ("1".into(), "2".into()));
    let text = h.out();
    let lines: Vec<&str> = text.lines().skip(1).map(|l| &l[33..]).collect();
    assert_eq!(lines, ["Ada Park,'+1 555 0100,,,,,yes,,,red,,,", "Bo Quill,,,,,,no,,,,,,"]);

    // Changed in the columns the file has: a blank cell takes a value away, and a column that isn't there stays.
    let ada = &text.lines().nth(1).expect("a row")[..32];
    let done = h.bring(&format!("id\tname\tlong_note\n{ada}\tAda Quill\t\n\tCy\tnew\n"));
    assert_eq!(done, Import { added: 1, changed: 1, refused: vec![], written: true });
    assert!(h.out().contains(&format!("{ada},Ada Quill,,,,,,yes,,,red,,,\r\n")), "{}", h.out());
    assert_eq!((h.found("park"), h.found("quill")), ("0".into(), "2".into()));
}

/// Lines that can't be taken, and what is said of each. None of the values is in what is said.
const REFUSED: [(&str, &str); 14] = [
    (",,,,,,no,", "name: is required"),
    (",Ada,nope-email,,,,,", "email: must be an email address"),
    (",Ada,ADA@example.org,,,,,", "email: another row has it already"),
    (",Ada,,Huge,,,,", "size: must be one of: Small, Big, really"),
    (",Ada,,,$12,,,", "price: must be a number"),
    (",Ada,,,,1.5,,", "many: must be a whole number from 0 to 99"),
    (",Ada,,,,,maybe,", "done: must be yes or no"),
    (",Ada,,,,,,1/5/2027", "day: must be a day written YYYY-MM-DD"),
    ("12,Ada,,,,,,", "id: must be a row's id, or blank for a new row"),
    ("1.23E+30,Ada,,,,,,", "id: must be a row's id, or blank for a new row"),
    (",Ada", "has 2 cells, and the first line has 8"),
    (",\"two\nlines\",,,,,,", "name: must be text of at most 60 characters on one line"),
    (",Zed,zed@example.org,,,,,", ""),
    (",Zed,Zed@example.org,,,,,", "email: another row has it already"),
];

#[test]
fn a_line_that_cant_be_taken_is_named_with_its_reason_and_the_file_changes_nothing_unless_asked() {
    let h = here("refused");
    h.sql(&format!("INSERT INTO things (id, name, email) VALUES ('{A}', 'Ada', 'ada@example.org')"));
    let before = h.out();
    let mut text = "id,name,email,size,price,many,done,day\n".to_owned();
    let mut expected = Vec::new();
    for (line, why) in REFUSED {
        if !why.is_empty() {
            expected.push((text.lines().count() + 1, why.to_owned()));
        }
        text.push_str(line);
        text.push('\n');
    }
    let done = h.bring(&text);
    assert_eq!(said(&done.refused), said(&expected));
    assert_eq!((done.added, done.written, h.out()), (1, false, before.clone()));
    // The same to see what would happen, and then with the others left out.
    let only_try = import(&h.site, &h.data, "things", "name\nCy\n", false, true).expect("reads");
    assert_eq!((only_try, h.out()), (Import { added: 1, changed: 0, refused: vec![], written: false }, before.clone()));
    let partly = import(&h.site, &h.data, "things", &text, true, false).expect("reads");
    assert_eq!((partly.added, partly.refused.len(), partly.written), (1, expected.len(), true));
    assert!(h.out().starts_with(&before) && h.out().contains(",Zed,,zed@example.org,"), "{}", h.out());

    // A row may refer to one further down the file, and not to one that isn't anywhere.
    let done = h.bring(&format!("name,id,parent\nchild,,{B}\nlost,,{}\nparent,{B},{A}\n", "f".repeat(32)));
    assert_eq!((said(&done.refused).as_str(), done.added), ("3 refers to a row that isn't there", 2));
}

#[test]
fn a_file_or_a_folder_that_isnt_one_is_refused_in_words() {
    let h = here("words");
    for (text, why) in [
        ("", "its first line names the columns"),
        ("name,colour\nAda,red\n", "a column \"colour\", and things has id, name, long_note"),
        ("name,Name\nAda,Ada\n", "the column \"Name\" twice"),
        ("name\n\"Ada\n", "line 2: a quote is opened and never closed"),
    ] {
        let said = h.no(text);
        assert!(said.contains(why), "{why}: {said}");
    }
    assert_eq!(h.bring("name\n"), Import { written: true, ..Import::default() });
    let of = |data: &Path, collection: &str| export(&h.site, data, collection).expect_err("refused").to_string();
    assert!(of(&h.data, "people").contains("the site has no collection \"people\"; it has: things"));
    let nowhere = h.data.join("nowhere");
    assert!(of(&nowhere, "things").contains("there is no site.db") && !nowhere.exists(), "a folder is made by mistake");
}
