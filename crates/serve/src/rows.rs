//! A collection as a file any spreadsheet opens, out and in (WC-38f, `docs/design.md` §39.7): `webcraft-cli rows`.
//!
//! - **The file** is CSV (RFC 4180): a line of names, `id` and the collection's fields, then a line for each row, oldest first. It is UTF-8 and
//!   starts with the mark that tells Excel so. A list has an item on each line of its cell.
//! - **A cell a spreadsheet would run** as a formula gets a `'` before it, and loses it on the way back, so what comes in is what went out. A
//!   number is left alone: it can't be a formula.
//! - **Coming in**, a line whose `id` is a row's changes that row, in the columns the file has; any other line is a new row. Every value is judged
//!   as one a form sends is ([`from_pairs`]). A refusal names the line and the field, never the value.
//! - It is all one transaction: with a line refused nothing is written, unless the rest was asked for.
//!
//! No flow runs for what comes in: nobody is mailed.

use std::collections::BTreeMap;
use std::path::Path;

use webcraft_model::{Collection, Field, FieldKind, Site};

use crate::ServeError;
use crate::admin::{fail, runtime};
use crate::render::id_ok;
use crate::store::{DB_FILE, Db, DbFault, RowQuery, Tx, db_dir, names_picture};
use crate::value::{Refusal, Value, expect, fits, from_pairs};

/// What a cell that a spreadsheet would run starts with, in either width.
const RUNS: [char; 10] = ['=', '+', '-', '@', '\t', '\r', '＝', '＋', '－', '＠'];
/// The mark of UTF-8 at the start of a file.
const MARK: char = '\u{feff}';

/// Whether `text` would run, whatever number of `'` it has before that.
fn runs(text: &str) -> bool {
    text.trim_start_matches('\'').starts_with(RUNS)
}

/// A text as a cell that is only read.
fn safe(text: &str) -> String {
    if runs(text) { format!("'{text}") } else { text.to_owned() }
}

/// The text a cell stands for: what [`safe`] was given.
fn meant(cell: &str) -> &str {
    cell.strip_prefix('\'').filter(|rest| runs(rest)).unwrap_or(cell)
}

fn cell_of(value: &Value) -> String {
    match value {
        Value::Text(t) => safe(t),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => (if *b { "yes" } else { "no" }).to_owned(),
        Value::List(items) => items.iter().map(cell_of).collect::<Vec<_>>().join("\n"),
    }
}

fn line_of<'a>(cells: impl Iterator<Item = &'a str>) -> String {
    let quoted = |c: &str| if c.contains([',', ';', '"', '\t', '\r', '\n']) { format!("\"{}\"", c.replace('"', "\"\"")) } else { c.to_owned() };
    cells.map(quoted).collect::<Vec<_>>().join(",") + "\r\n"
}

/// The lines of a CSV file whose cells `sep` parts, each with the number of the line it starts on, the blank ones left out.
fn lines_of(text: &str, sep: char) -> Result<Vec<(usize, Vec<String>)>, String> {
    let (mut out, mut cells, mut cell) = (Vec::new(), Vec::new(), String::new());
    let (mut line, mut start, mut quoted) = (1usize, 1usize, false);
    let mut chars = text.chars().peekable();
    loop {
        let c = chars.next();
        let ends = matches!(c, Some('\n' | '\r')) && !(c == Some('\r') && chars.peek() == Some(&'\n'));
        line = line.saturating_add(usize::from(ends));
        match c {
            None if quoted => return Err(format!("line {start}: a quote is opened and never closed")),
            Some('"') if quoted && chars.next_if_eq(&'"').is_some() => cell.push('"'),
            Some('"') if quoted || cell.is_empty() => quoted = !quoted,
            Some(c) if quoted => cell.push(c),
            Some(c) if c == sep => cells.push(std::mem::take(&mut cell)),
            Some('\r') if !ends => {}
            None | Some('\n' | '\r') => {
                cells.push(std::mem::take(&mut cell));
                let whole = std::mem::take(&mut cells);
                if whole.iter().any(|c| !c.trim().is_empty()) {
                    out.push((start, whole));
                }
                if c.is_none() {
                    return Ok(out);
                }
                start = line;
            }
            Some(c) => cell.push(c),
        }
    }
}

/// The field each column of the first line is, `None` for `id`. Capitals and spaces in a name don't count.
fn columns<'a>(c: &'a Collection, names: &[String]) -> Result<Vec<Option<&'a Field>>, String> {
    let mut out: Vec<Option<&Field>> = Vec::new();
    for name in names {
        let plain = name.trim().to_lowercase().replace(' ', "_");
        let field = c.field(&plain);
        if field.is_none() && plain != "id" {
            let all: Vec<&str> = c.fields.iter().map(|f| f.name.as_str()).collect();
            return Err(format!("the first line names a column {name:?}, and {} has id, {}: rename it or take it out", c.name, all.join(", ")));
        }
        if out.iter().any(|f| f.map(|f| &f.name) == field.map(|f| &f.name)) {
            return Err(format!("the first line names the column {name:?} twice"));
        }
        out.push(field);
    }
    Ok(out)
}

/// The values of a line for `fields`, some or all of the collection's, by the rule a form's are read by. A blank cell is no value.
fn values_of(fields: &[Field], cells: &BTreeMap<&str, &str>) -> Result<BTreeMap<String, Option<Value>>, Refusal> {
    let mut pairs = Vec::new();
    let mut read_here = BTreeMap::new();
    for f in fields {
        let cell = cells.get(f.name.as_str()).copied().unwrap_or_default();
        let wrong = || Refusal::new(&f.name, format!("must be {}", expect(&f.kind)));
        match &f.kind {
            _ if cell.trim().is_empty() => {}
            // A spreadsheet writes TRUE and FALSE. A form can't say no where a yes is required, and a row can.
            FieldKind::Bool => {
                let on = match cell.trim().to_lowercase().as_str() {
                    "yes" | "true" | "1" => true,
                    "no" | "false" | "0" => false,
                    _ => return Err(wrong()),
                };
                read_here.insert(f.name.clone(), Value::Bool(on));
            }
            FieldKind::List { .. } => pairs.extend(cell.lines().map(|item| (f.name.clone(), meant(item).to_owned()))),
            // No form can carry one, but a file that was saved from here does.
            FieldKind::Sealed => {
                let value = Value::Text(meant(cell).replace("\r\n", "\n"));
                read_here.insert(f.name.clone(), Some(value).filter(|v| fits(&f.kind, v)).ok_or_else(wrong)?);
            }
            FieldKind::Picture { .. } | FieldKind::SealedPicture => {
                let value = Value::Text(cell.trim().to_owned());
                let kept = || Refusal::new(&f.name, "must be the id of a picture that is kept here");
                read_here.insert(f.name.clone(), Some(value).filter(|v| fits(&f.kind, v)).ok_or_else(kept)?);
            }
            _ => pairs.push((f.name.clone(), meant(cell).to_owned())),
        }
    }
    let sent: Vec<Field> = fields.iter().filter(|f| !read_here.contains_key(&f.name)).cloned().collect();
    let mut read = from_pairs(&sent, &pairs)?;
    read.append(&mut read_here);
    // A form leaves out a box that isn't ticked; a blank cell only says nothing.
    Ok(fields
        .iter()
        .map(|f| (f.name.clone(), read.remove(&f.name).filter(|_| cells.get(f.name.as_str()).is_some_and(|c| !c.trim().is_empty()))))
        .collect())
}

/// Opens the database that has `collection`, which must be there: a site that was never served has no rows to move.
pub(crate) async fn open<'a>(site: &'a Site, data: &Path, collection: &str) -> Result<(Db, &'a Collection), ServeError> {
    let Some(c) = site.backend.collection(collection) else {
        let all: Vec<&str> = site.backend.collections.iter().map(|c| c.name.as_str()).collect();
        return Err(ServeError::new(format!("the site has no collection {collection:?}; it has: {}", all.join(", "))));
    };
    let service = site.backend.service_of_collection(collection).unwrap_or(webcraft_model::SITE_SERVICE);
    let dir = db_dir(&site.backend, data, service);
    if !dir.join(DB_FILE).is_file() {
        return Err(ServeError::new(format!(
            "there is no {DB_FILE} in {}: it is made when the site is first served with this --data",
            dir.display()
        )));
    }
    let backend = webcraft_export::backend::files(site);
    let db = crate::open_service(site, &backend, data, service).await?;
    Ok((db.ok_or_else(|| ServeError::new("the collection has no database"))?, c))
}

/// Every row of `collection`, as the text of a CSV file.
pub fn export(site: &Site, data: &Path, collection: &str) -> Result<String, ServeError> {
    runtime()?.block_on(async {
        let (db, c) = open(site, data, collection).await?;
        let all = RowQuery { collection, filter: &[], between: None, order: None, after: None, limit: None };
        let found = db.read_rows(&all).await.map_err(fail);
        db.close().await;
        let names = || std::iter::once("id").chain(c.fields.iter().map(|f| f.name.as_str()));
        let mut out = format!("{MARK}{}", line_of(names()));
        // Newest first is how they are read; oldest first keeps their order when they come back.
        for (_, row) in found?.rows.iter().rev() {
            let cells: Vec<String> = names().map(|name| row.get(name).map(cell_of).unwrap_or_default()).collect();
            out.push_str(&line_of(cells.iter().map(String::as_str)));
        }
        Ok(out)
    })
}

/// What came of the lines of a file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Import {
    pub added: usize,
    pub changed: usize,
    /// The lines that weren't taken, in order: each one's number in the file, and why.
    pub refused: Vec<(usize, String)>,
    /// Whether it was kept.
    pub written: bool,
}

/// Why a line isn't in the collection.
enum Stop {
    /// It refers to a row that isn't there, which may be on a line after it.
    Gone,
    Said(String),
    Failed(DbFault),
}

impl From<DbFault> for Stop {
    fn from(f: DbFault) -> Self {
        match f {
            DbFault::Gone => Stop::Gone,
            DbFault::Constraint => Stop::Said("has a value the collection refuses".to_owned()),
            f => Stop::Failed(f),
        }
    }
}

/// Puts one line in: true for a row it added, false for one it changed.
async fn put(db: &Db, tx: &mut Tx, c: &Collection, columns: &[Option<&Field>], line: &[String]) -> Result<bool, Stop> {
    if line.len() != columns.len() {
        return Err(Stop::Said(format!("has {} cells, and the first line has {}", line.len(), columns.len())));
    }
    let cells: BTreeMap<&str, &str> = columns.iter().zip(line).map(|(f, cell)| (f.map_or("id", |f| f.name.as_str()), cell.as_str())).collect();
    let id = cells.get("id").map(|id| id.trim()).unwrap_or_default();
    if !id.is_empty() && !id_ok(id) {
        return Err(Stop::Said("id: must be a row's id, or blank for a new row".to_owned()));
    }
    let there = match db.get(tx, &c.name, id).await {
        Ok(_) => true,
        Err(DbFault::NotFound) => false,
        Err(f) => return Err(f.into()),
    };
    let fields: Vec<Field> = if there { columns.iter().filter_map(|f| f.cloned()).collect() } else { c.fields.clone() };
    let values = values_of(&fields, &cells).map_err(|r| Stop::Said(format!("{}: {}", r.field, r.why)))?;
    for f in c.fields.iter().filter(|f| names_picture(&f.kind)) {
        if let Some(Some(Value::Text(picture))) = values.get(&f.name)
            && !db.has_picture(tx, picture).await?
        {
            return Err(Stop::Said(format!("{}: must be the id of a picture that is kept here", f.name)));
        }
    }
    if let Some(field) = db.taken(tx, &c.name, id, &values).await? {
        return Err(Stop::Said(format!("{field}: another row has it already")));
    }
    if there {
        db.update(tx, &c.name, id, &values).await?;
    } else {
        db.insert(tx, &c.name, Some(id).filter(|id| !id.is_empty()), &values).await?;
    }
    Ok(!there)
}

/// Brings the rows of the CSV file `text` into `collection`. With a line refused nothing is kept, unless `partly`; with `only_try` nothing is.
pub fn import(site: &Site, data: &Path, collection: &str, text: &str, partly: bool, only_try: bool) -> Result<Import, ServeError> {
    let text = text.strip_prefix(MARK).unwrap_or(text);
    runtime()?.block_on(async {
        let (db, c) = open(site, data, collection).await?;
        // A spreadsheet parts the cells with what its country does: the first line says which, since its names must be known.
        let mut parted = [',', ';', '\t'].into_iter().map(|sep| {
            let mut lines = lines_of(text, sep)?.into_iter();
            let (_, names) = lines.next().ok_or_else(|| "the file is empty: its first line names the columns".to_owned())?;
            Ok((columns(c, &names)?, lines.collect::<Vec<_>>()))
        });
        let first = parted.next().unwrap_or_else(|| Err(String::new()));
        let (columns, mut todo) = first.or_else(|why: String| parted.find_map(Result::ok).ok_or(why)).map_err(ServeError::new)?;
        let mut done = Import::default();
        let mut tx = db.begin().await.map_err(fail)?;
        while !todo.is_empty() {
            let (before, mut later) = (todo.len(), Vec::new());
            for (number, line) in todo {
                match put(&db, &mut tx, c, &columns, &line).await {
                    Ok(true) => done.added += 1,
                    Ok(false) => done.changed += 1,
                    Err(Stop::Gone) => later.push((number, line)),
                    Err(Stop::Said(why)) => done.refused.push((number, why)),
                    Err(Stop::Failed(f)) => return Err(fail(f)),
                }
            }
            // A row may refer to one further down, which is there by now, unless a whole round put none in.
            if later.len() == before {
                done.refused.extend(later.drain(..).map(|(number, _)| (number, "refers to a row that isn't there".to_owned())));
            }
            todo = later;
        }
        done.refused.sort_unstable();
        done.written = !only_try && (partly || done.refused.is_empty());
        if done.written { tx.commit().await } else { tx.rollback().await }.map_err(|e| fail(crate::store::fault(&e)))?;
        db.close().await;
        Ok(done)
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_cell_that_would_run_is_only_read_and_comes_back_as_it_was() {
        for (text, cell) in [
            ("=1+1", "'=1+1"),
            ("+1 555 0100", "'+1 555 0100"),
            ("-", "'-"),
            ("@here", "'@here"),
            ("\t=1", "'\t=1"),
            ("＝1", "'＝1"),
            ("'=1", "''=1"),
            ("''-", "'''-"),
            ("'tis", "'tis"),
            ("''", "''"),
            ("a=1", "a=1"),
            ("", ""),
        ] {
            assert_eq!((safe(text).as_str(), meant(cell)), (cell, text));
        }
        assert_eq!(meant("+1 555 0100"), "+1 555 0100", "a file from elsewhere has it bare");
        assert_eq!(cell_of(&Value::Number(-1.5)), "-1.5");
    }

    #[test]
    fn lines_are_read_as_rfc_4180_has_them_with_the_number_of_the_line_they_start_on() {
        let read = |text: &str| lines_of(text, ',').unwrap();
        let line = |n: usize, cells: &[&str]| (n, cells.iter().map(|&c| c.to_owned()).collect::<Vec<_>>());
        assert_eq!(read("a,b\r\n1,2\r\n"), [line(1, &["a", "b"]), line(2, &["1", "2"])]);
        assert_eq!(read("a,\"x, \"\"y\"\"\r\nz\"\n\n,\n3,"), [line(1, &["a", "x, \"y\"\r\nz"]), line(5, &["3", ""])]);
        assert_eq!(read("a\rb"), [line(1, &["a"]), line(2, &["b"])]);
        assert_eq!(read("5\" pipe,\"\""), [line(1, &["5\" pipe", ""])]);
        assert!(read("").is_empty());
        assert_eq!(lines_of("a\n\"b\nc", ','), Err("line 2: a quote is opened and never closed".to_owned()));
        let cells = ["plain", "a,b", "say \"hi\"", "two\nlines", "1;2", ""];
        assert_eq!(read(&line_of(cells.into_iter())), [line(1, &cells)]);
    }
}
