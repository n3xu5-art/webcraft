//! Pages of other sites as rows, for a search over the sites its owner chose (`docs/design.md` §39.10): the half of `webcraft-cli gather` that
//! knows the site. `webcraft-check` reads the pages, and never sees a row.
//!
//! The collection it fills has a field `site`, a reference to a collection of sites; `address`; `title`; `words`; and, if it likes, `opening`, a line
//! or two of what it is about, and `seen`, when it was last read. A site has an `address` and `listed`: only one that is listed is read, and the pages of one that isn't are removed.

use std::collections::BTreeMap;
use std::path::Path;

use webcraft_model::{Collection, FieldKind, Site};

use crate::ServeError;
use crate::admin::{fail, runtime};
use crate::rows::open;
use crate::store::{DbFault, Match, RowQuery};
use crate::value::{Value, fits};

/// A page to keep: its address, its title, what it says it is about, or how it begins, and its words.
pub struct Page<'a> {
    pub address: &'a str,
    pub title: &'a str,
    pub opening: &'a str,
    pub words: &'a str,
}

/// What came of keeping a site's pages.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Kept {
    pub added: usize,
    pub again: usize,
    /// Rows of pages that are gone, or of a site that isn't listed.
    pub removed: usize,
    /// Pages the collection has no room for: an address it refuses, or one that another of its sites has.
    pub refused: usize,
}

/// A row of a site: its id, its address, and whether it is listed.
pub type Listed = (String, String, bool);

/// The collection of sites that `pages` refers to, or why pages can't be kept in it.
fn sites_of<'a>(site: &'a Site, pages: &Collection) -> Result<&'a Collection, String> {
    let has = |c: &Collection, name: &str, ok: fn(&FieldKind) -> bool, what: &str| match c.field(name) {
        Some(f) if ok(&f.kind) => Ok(()),
        _ => Err(format!("{} needs a field {name:?} that is {what}", c.name)),
    };
    has(pages, "address", |k| matches!(k, FieldKind::Url), "a web address")?;
    has(pages, "title", |k| matches!(k, FieldKind::Text { .. }), "a text")?;
    has(pages, "words", |k| matches!(k, FieldKind::LongText { .. }), "a long text")?;
    let sites = match pages.field("site").map(|f| &f.kind) {
        Some(FieldKind::Ref { collection }) => site.backend.collection(collection),
        _ => None,
    };
    let sites = sites.ok_or_else(|| format!("{} needs a field \"site\" that refers to the collection of sites to read", pages.name))?;
    has(sites, "address", |k| matches!(k, FieldKind::Url), "a web address")?;
    has(sites, "listed", |k| matches!(k, FieldKind::Bool), "a yes or no")?;
    Ok(sites)
}

/// The sites whose pages go into the collection `pages`, oldest first.
pub fn sites(site: &Site, data: &Path, pages: &str) -> Result<Vec<Listed>, ServeError> {
    runtime()?.block_on(async {
        let (db, c) = open(site, data, pages).await?;
        let sites = sites_of(site, c).map_err(ServeError::new)?;
        let all = RowQuery { collection: &sites.name, filter: &[], between: None, order: None, after: None, limit: None };
        let found = db.read_rows(&all).await.map_err(fail);
        db.close().await;
        let read = |(id, row): (String, BTreeMap<String, Value>)| match row.get("address") {
            Some(Value::Text(address)) => Some((id, address.clone(), matches!(row.get("listed"), Some(Value::Bool(true))))),
            _ => None,
        };
        Ok(found?.rows.into_iter().rev().filter_map(read).collect())
    })
}

/// Keeps the pages `found` on the site whose row is `of`, in one transaction: a page it has is brought up to date. With `whole`, what isn't among
/// them is gone. `now` is a moment as a row keeps one.
pub fn keep(site: &Site, data: &Path, pages: &str, of: &str, found: &[Page<'_>], whole: bool, now: &str) -> Result<Kept, ServeError> {
    runtime()?.block_on(async {
        let (db, c) = open(site, data, pages).await?;
        sites_of(site, c).map_err(ServeError::new)?;
        let its = [Match { field: "site", how: "=", value: Value::Text(of.to_owned()) }];
        let rows = db.read_rows(&RowQuery { collection: pages, filter: &its, between: None, order: None, after: None, limit: None }).await;
        let address = |row: &BTreeMap<String, Value>| match row.get("address") {
            Some(Value::Text(a)) => a.clone(),
            _ => String::new(),
        };
        let mut old: BTreeMap<String, String> = rows.map_err(fail)?.rows.iter().map(|(id, row)| (address(row), id.clone())).collect();
        let mut done = Kept::default();
        let mut tx = db.begin().await.map_err(fail)?;
        for page in found {
            let mut values = BTreeMap::new();
            let texts =
                [("site", of), ("address", page.address), ("title", page.title), ("opening", page.opening), ("words", page.words), ("seen", now)];
            for (name, text) in texts {
                if let Some(field) = c.field(name) {
                    // As much of a page as there is room for.
                    let most = match field.kind {
                        FieldKind::Text { max } | FieldKind::LongText { max } => usize::try_from(max).unwrap_or(usize::MAX),
                        _ => usize::MAX,
                    };
                    let value = Value::Text(shortened(text, most));
                    values.insert(name.to_owned(), Some(value).filter(|v| fits(&field.kind, v)));
                }
            }
            let id = old.remove(page.address);
            let lacks = c.fields.iter().any(|f| f.required && !values.get(&f.name).is_some_and(Option::is_some));
            if lacks || db.taken(&mut tx, pages, id.as_deref().unwrap_or_default(), &values).await.map_err(fail)?.is_some() {
                done.refused += 1;
                continue;
            }
            match &id {
                Some(id) => db.update(&mut tx, pages, id, &values).await.map(|()| done.again += 1),
                None => db.insert(&mut tx, pages, None, &values).await.map(|_| done.added += 1),
            }
            .map_err(fail)?;
        }
        for id in old.values().filter(|_| whole) {
            match db.delete(&mut tx, pages, id, true).await {
                Ok(()) => done.removed += 1,
                Err(DbFault::NotFound) => {}
                Err(f) => return Err(fail(f)),
            }
        }
        tx.commit().await.map_err(|_| ServeError::new("the database couldn't keep them"))?;
        db.close().await;
        Ok(done)
    })
}

/// As much of `text` as `most` characters hold, cut between two words where there is one, with a sign that it goes on.
fn shortened(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_owned();
    }
    let cut: String = text.chars().take(most.saturating_sub(1)).collect();
    let whole = cut.rsplit_once(' ').map_or(cut.as_str(), |(whole, _)| whole);
    format!("{whole}…")
}
