//! Storage: one SQLite file in the data folder, made by the export's own `migrations/0001_init.sql`.
//!
//! Every statement here is built once, at start, from the collections of the site, and only from names the model's own check
//! ([`webcraft_model::name_ok`]) has passed; every value goes in as a bind, never into the text of a statement.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteRow, SqliteSynchronous};
use sqlx::{Row, Sqlite, SqlitePool, Transaction};
use webcraft_export::backend::{UNIQUE_SUFFIX, unique_indexes};
use webcraft_model::{Backend, Collection, FieldKind, SITE_SERVICE, name_ok};

use crate::ServeError;
use crate::pictures::Picture;
use crate::value::{Value, from_stored_list};

/// The database file's name, inside the data folder.
pub const DB_FILE: &str = "site.db";
/// The folder of the data folder the migration is written to before it is run.
pub const MIGRATIONS: &str = "migrations";
/// The migration's file name.
pub const MIGRATION_FILE: &str = "0001_init.sql";
/// The folder of the data folder that holds one folder, and one database, for each service (WC-26b).
pub const SERVICES_DIR: &str = "services";

/// The ids of the services a site runs: its own list, or the one service `site` when it lists none.
pub fn service_ids(backend: &Backend) -> Vec<String> {
    if backend.services.is_empty() {
        return vec![SITE_SERVICE.to_owned()];
    }
    backend.services.iter().map(|s| s.id.clone()).collect()
}

/// The folder the database of `service` is kept in: the data folder itself when the site lists no services (as before WC-26b), else
/// `services/<id>/` in it. A service id is a name the model's check has passed, so it is a plain folder name.
pub fn db_dir(backend: &Backend, data: &Path, service: &str) -> PathBuf {
    if backend.services.is_empty() { data.to_path_buf() } else { data.join(SERVICES_DIR).join(service) }
}

/// The service whose database holds the people and sessions of sign-in, and that answers it: `front` when the site names one, else the
/// one service that owns no collections (the one that serves pages), else the first.
pub fn front_service(backend: &Backend) -> String {
    backend.front_service()
}

/// The statements of one collection.
struct Table {
    fields: Vec<(String, FieldKind)>,
    insert: String,
    select: String,
    /// [`Table::select`] with the id first, for several ids: `IN (…)` comes after it.
    select_ids: String,
    list: String,
    list_filtered: BTreeMap<String, String>,
    delete: String,
    /// The rows that refer to one of these: each collection of this database with a field that can, and the statement for their ids.
    referrers: Vec<(String, String)>,
    /// Each unique field, and the statement that finds another row (`?2` is this one's id) with the value `?1`.
    unique: Vec<(String, String)>,
}

/// What a bound value is for SQLite.
enum Bind {
    Null,
    Text(String),
    Int(i64),
    Real(f64),
}

/// The open database and what to ask it.
pub struct Db {
    pool: SqlitePool,
    /// A second connection that can only read, for the operator's status: it never waits behind a flow's transaction for long.
    reader: SqlitePool,
    /// `SELECT COUNT(*)` of each collection, built with the other statements.
    counts: BTreeMap<String, String>,
    tables: BTreeMap<String, Table>,
    /// The fields in each collection's index of words, in the order of its columns.
    indexed: BTreeMap<String, Vec<String>>,
    /// The folder the file is in.
    dir: PathBuf,
    /// Whether the tables of messages between services (`crate::messages`) are in the file.
    messaging: bool,
}

/// What a field of a row must be: `how` is the comparison as SQL writes it, one of a few fixed words (`=`, `IS NOT`, `<`, `>=`), or
/// [`MATCH`], and then the value is what to ask the collection's index of words, and `field` is only one of those it looks in.
#[derive(Debug, Clone, PartialEq)]
pub struct Match<'a> {
    pub field: &'a str,
    pub how: &'static str,
    pub value: Value,
}

/// How a search compares (WC-38f).
const MATCH: &str = "MATCH";

/// What the names of the indexes of words (WC-38f) and of their triggers start with: no collection's can.
const FIND_PREFIX: &str = "_find_";

impl<'a> Match<'a> {
    /// The row has each word of `asked` as the start of a word in one of `fields` (WC-38f). Capitals and accents don't count, and what isn't
    /// a letter or a digit parts words. `None` when nothing is asked, which any row passes.
    pub fn finds(field: &'a str, fields: impl Iterator<Item = &'a str>, asked: &str) -> Option<Self> {
        // Each is a string of FTS5's, so none of its own words or signs is ever read as one.
        let words: Vec<String> = asked.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(|w| format!("\"{w}\"*")).collect();
        if asked.trim().is_empty() {
            return None;
        }
        // Signs alone are no word: a string of none finds nothing.
        let words = if words.is_empty() { "\"\"".to_owned() } else { words.join(" AND ") };
        let fields = fields.map(|f| format!("\"{f}\"")).collect::<Vec<_>>().join(" ");
        Some(Self { field, how: MATCH, value: Value::Text(format!("{{{fields}}} : ({words})")) })
    }

    /// The field equals the value.
    pub fn is(field: &'a str, value: Value) -> Self {
        Self { field, how: "=", value }
    }
}

/// What a repeat of a page asks of a collection (WC-28b).
///
/// - **Order:** newest first (the row stored last first), or with a search whose words were typed, the best match first; unless `order` names a field and a direction, then by that field and by when
///   each was stored, the same way, so two rows with one value always come in the same order. A cursor is a row's id.
/// - **Cursor:** with `after`, only the rows that come after that row in this order, so a row stored since the page was drawn never shifts
///   the rows after the cursor. A cursor that names no row gives none.
/// - **Filter:** the rows that pass every [`Match`]; its value is a bind.
/// - **Between** (a month grid, #206f): the rows whose field, as stored text, is at least the first value and below the second; both are
///   binds. A month grid reads [`GRID_BATCH`] rows at a time, going on from the last row read until the month is done.
pub struct RowQuery<'a> {
    pub collection: &'a str,
    pub filter: &'a [Match<'a>],
    pub between: Option<(&'a str, &'a str, &'a str)>,
    pub order: Option<(&'a str, bool)>,
    pub after: Option<&'a str>,
    /// The most rows read; `None` reads every row.
    pub limit: Option<u32>,
}

/// How many rows a month grid reads at a time. It is not a limit: the grid reads batch after batch until its month is done, so only the
/// machine bounds how many events a month shows (Nova, 2026-12-23). The batch only keeps each statement's answer a modest size.
pub const GRID_BATCH: u32 = 500;

/// How many ids one statement asks for. Not a limit: the ids are asked for batch after batch.
const ID_BATCH: usize = 500;

/// The rows a [`RowQuery`] found: at most its limit, and whether there are more after them.
pub struct RowSet {
    pub rows: Vec<(String, BTreeMap<String, Value>)>,
    pub more: bool,
}

/// A transaction of one flow: it is committed when the flow finishes and dropped (rolled back) when it fails.
pub type Tx = Transaction<'static, Sqlite>;

/// A failure of the database, as a word: never the database's own message, which can name a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DbFault {
    /// The one connection wasn't free in time.
    Busy,
    /// A check of the table refused a row.
    Constraint,
    /// The id of a row asked for isn't there.
    NotFound,
    /// Other rows refer to the row that was to go.
    Referred,
    /// The row refers to one that isn't there.
    Gone,
    /// Anything else.
    Other,
}

impl DbFault {
    /// What the one log line says.
    pub fn word(self) -> &'static str {
        match self {
            DbFault::Busy => "the database was busy",
            DbFault::Constraint => "a table refused the row",
            DbFault::NotFound => "no such row",
            DbFault::Referred => "other rows refer to the row",
            DbFault::Gone => "the row refers to one that isn't there",
            DbFault::Other => "the database failed",
        }
    }
}

pub(crate) fn fault(e: &sqlx::Error) -> DbFault {
    match e {
        sqlx::Error::PoolTimedOut => DbFault::Busy,
        // SQLite's own "locked" and "busy" (and their extended forms): another process, like `webcraft-cli people`, held the file.
        sqlx::Error::Database(db) if db.code().and_then(|c| c.parse::<i32>().ok()).is_some_and(|c| matches!(c & 0xff, 5 | 6)) => DbFault::Busy,
        sqlx::Error::Database(db) if db.is_foreign_key_violation() => DbFault::Gone,
        sqlx::Error::Database(db) if db.is_check_violation() || db.is_unique_violation() => DbFault::Constraint,
        _ => DbFault::Other,
    }
}

fn quoted(what: &str, name: &str) -> Result<String, ServeError> {
    name_ok(what, name).map_err(ServeError::new)?;
    Ok(format!("\"{name}\""))
}

impl Table {
    /// The statements of `c`, one of the collections in `all`, which are the ones this database holds.
    fn new(c: &Collection, all: &[Collection]) -> Result<Self, ServeError> {
        let table = quoted("collection name", &c.name)?;
        let mut names = vec!["\"id\"".to_owned()];
        let mut fields = Vec::new();
        for f in &c.fields {
            names.push(quoted("field name", &f.name)?);
            fields.push((f.name.clone(), f.kind.clone()));
        }
        let marks: Vec<String> = (1..=names.len()).map(|i| format!("?{i}")).collect();
        let insert = format!("INSERT INTO {table} ({}) VALUES ({})", names.join(", "), marks.join(", "));
        let select = format!("SELECT {} FROM {table} WHERE \"id\" = ?1", names.iter().skip(1).cloned().collect::<Vec<_>>().join(", "));
        let list = format!("SELECT \"id\" FROM {table} ORDER BY rowid LIMIT ?1");
        let mut list_filtered = BTreeMap::new();
        for name in names.iter().skip(1) {
            list_filtered.insert(name.trim_matches('"').to_owned(), format!("SELECT \"id\" FROM {table} WHERE {name} = ?1 ORDER BY rowid LIMIT ?2"));
        }
        let select_ids = format!("SELECT {} FROM {table} WHERE \"id\"", names.join(", "));
        let delete = format!("DELETE FROM {table} WHERE \"id\" = ?1");
        let mut referrers = Vec::new();
        for (from, f) in all.iter().flat_map(|from| from.fields.iter().map(move |f| (from, f))) {
            let (t, name) = (quoted("collection name", &from.name)?, quoted("field name", &f.name)?);
            let to_us = |kind: &FieldKind| matches!(kind, FieldKind::Ref { collection } if *collection == c.name);
            let refers = match &f.kind {
                kind if to_us(kind) => format!("{name} = ?1"),
                FieldKind::List { of } if to_us(of) => format!("EXISTS (SELECT 1 FROM json_each({t}.{name}) WHERE value = ?1)"),
                _ => continue,
            };
            referrers.push((from.name.clone(), format!("SELECT \"id\" FROM {t} WHERE {refers}")));
        }
        let unique = c.fields.iter().filter(|f| f.unique).map(|f| {
            let case = if f.kind == FieldKind::Email { " COLLATE NOCASE" } else { "" };
            Ok((f.name.clone(), format!("SELECT 1 FROM {table} WHERE {} = ?1{case} AND \"id\" <> ?2 LIMIT 1", quoted("field name", &f.name)?)))
        });
        let unique = unique.collect::<Result<_, ServeError>>()?;
        Ok(Self { fields, insert, select, select_ids, list, list_filtered, delete, referrers, unique })
    }

    /// The values of the stored row `id`, whose fields start at the column `first`; a field with no value has none.
    fn values(&self, row: &SqliteRow, first: usize, id: &str) -> BTreeMap<String, Value> {
        let fields = self.fields.iter().enumerate();
        let mut out: BTreeMap<_, _> = fields.filter_map(|(at, (name, kind))| Some((name.clone(), read_field(row, first + at, kind)?))).collect();
        out.insert("id".to_owned(), Value::Text(id.to_owned()));
        out
    }
}

/// A random id for a row or a picture: 128 bits from the operating system, as 32 hex digits.
pub(crate) fn new_id() -> Result<String, ServeError> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|_| ServeError::new("the operating system gave no random bytes"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// A value as what SQLite stores for a field of `kind`.
fn to_bind(kind: &FieldKind, value: Option<&Value>) -> Bind {
    match (kind, value) {
        (_, None) => Bind::Null,
        (_, Some(Value::Text(t))) => Bind::Text(t.clone()),
        (FieldKind::Number { whole: true, .. }, Some(Value::Number(n))) => Bind::Int(*n as i64),
        (_, Some(Value::Number(n))) => Bind::Real(*n),
        (_, Some(Value::Bool(b))) => Bind::Int(i64::from(*b)),
        (_, Some(list @ Value::List(_))) => Bind::Text(crate::value::to_json(list).to_string()),
    }
}

/// A statement with its values bound. The text of every statement kept in [`Table`] was built in [`Table::new`] from names the
/// model's check passed (`[a-z][a-z0-9_]*`, quoted) and nothing else: that is the audit sqlx asks for with `AssertSqlSafe`.
fn prepared(sql: &str, binds: Vec<Bind>) -> sqlx::query::Query<'static, Sqlite, sqlx::sqlite::SqliteArguments> {
    let mut q = sqlx::query(sqlx::AssertSqlSafe(sql.to_owned()));
    for b in binds {
        q = match b {
            Bind::Null => q.bind(None::<String>),
            Bind::Text(t) => q.bind(t),
            Bind::Int(i) => q.bind(i),
            Bind::Real(r) => q.bind(r),
        };
    }
    q
}

/// A field of a stored row as a value; `None` for NULL or for something the table's own checks would have refused.
fn read_field(row: &SqliteRow, at: usize, kind: &FieldKind) -> Option<Value> {
    match kind {
        FieldKind::Number { .. } => row.try_get_unchecked::<Option<f64>, _>(at).ok().flatten().map(Value::Number),
        FieldKind::Bool => row.try_get_unchecked::<Option<i64>, _>(at).ok().flatten().map(|n| Value::Bool(n != 0)),
        FieldKind::List { of } => row.try_get_unchecked::<Option<String>, _>(at).ok().flatten().and_then(|t| from_stored_list(of, &t)),
        _ => row.try_get_unchecked::<Option<String>, _>(at).ok().flatten().map(Value::Text),
    }
}

/// Gives the table of `c` the indexes its unique fields need (WC-38d), and takes away those of fields that aren't unique any more. They are no
/// part of the migration whose checksum must match, so a field may become unique, or stop, in a data folder that is already in use. Two rows
/// that are alike already are named by their ids, never by the value, and nothing is changed.
async fn keep_unique(pool: &SqlitePool, c: &Collection) -> Result<(), ServeError> {
    let failed = |_| ServeError::new(format!("the unique fields of {:?} couldn't be kept by its table", c.name));
    let wanted = unique_indexes(c);
    let made: Vec<(String, String)> =
        sqlx::query_as("SELECT name, sql FROM sqlite_master WHERE type = 'index' AND tbl_name = ?1 AND sql IS NOT NULL")
            .bind(c.name.clone())
            .fetch_all(pool)
            .await
            .map_err(failed)?;
    for (name, _) in made.iter().filter(|(name, sql)| name.ends_with(UNIQUE_SUFFIX) && !wanted.iter().any(|w| w.name == *name && w.sql == *sql)) {
        prepared(&format!("DROP INDEX \"{name}\""), Vec::new()).execute(pool).await.map_err(failed)?;
    }
    for index in wanted.iter().filter(|w| !made.iter().any(|(name, sql)| w.name == *name && w.sql == *sql)) {
        let Err(e) = prepared(&index.sql, Vec::new()).execute(pool).await else { continue };
        let alike = match &e {
            sqlx::Error::Database(db) if db.is_unique_violation() => {
                let (table, field) = (quoted("collection name", &c.name)?, quoted("field name", &index.field)?);
                let case = if c.field(&index.field).is_some_and(|f| f.kind == FieldKind::Email) { " COLLATE NOCASE" } else { "" };
                let sql = format!(
                    "SELECT min(\"id\"), max(\"id\") FROM {table} WHERE {field} IS NOT NULL GROUP BY {field}{case} HAVING count(*) > 1 LIMIT 1"
                );
                prepared(&sql, Vec::new()).fetch_optional(pool).await.map_err(failed)?
            }
            _ => None,
        };
        let id = |row: &SqliteRow, at: usize| row.try_get_unchecked::<String, _>(at).unwrap_or_default();
        return Err(alike.map_or_else(
            || failed(e),
            |row| {
                ServeError::new(format!(
                    "the field {:?} of {:?} is unique now, and two rows already have the same: {} and {}. Take unique off it, change or remove one of them, and make it unique again",
                    index.field,
                    c.name,
                    id(&row, 0),
                    id(&row, 1)
                ))
            },
        ));
    }
    Ok(())
}

/// One filter of a statement over `collection`, its value added to `binds`. Every name in it is one of the table's own, from names the model's
/// check passed, and quoted; every value is a bind.
fn clause(table: &Table, collection: &str, m: &Match<'_>, binds: &mut Vec<Bind>) -> Result<String, DbFault> {
    let kind = table.fields.iter().find(|(n, _)| n == m.field).map(|(_, k)| k).ok_or(DbFault::Other)?;
    let named = |what: &str, name: &str| quoted(what, name).map_err(|_| DbFault::Other);
    if m.how == MATCH {
        let Value::Text(asked) = &m.value else { return Err(DbFault::Other) };
        binds.push(Bind::Text(asked.clone()));
        named("collection name", collection)?;
        let index = format!("\"{FIND_PREFIX}{collection}\"");
        return Ok(format!("rowid IN (SELECT rowid FROM {index} WHERE {index} MATCH ?{})", binds.len()));
    }
    binds.push(to_bind(kind, Some(&m.value)));
    Ok(format!("{} {} ?{}", named("field name", m.field)?, m.how, binds.len()))
}

/// What the names of the indexes and triggers of pictures start with: no collection's can.
const PICTURE_PREFIX: &str = "_picture_";
/// How many bytes of a picture a row holds, the last of them fewer: 64 KiB.
const PICTURE_PIECE: usize = 64 * 1024;

/// Whether a value of this kind is the id of a picture, sealed or not.
pub fn names_picture(kind: &FieldKind) -> bool {
    matches!(kind, FieldKind::Picture { .. } | FieldKind::SealedPicture)
}

/// The table of pictures (WC-48), when `collections` have a field for one: a row names its picture by id, and a picture that no row names any
/// more goes with the last that did, in the same transaction. The triggers that do it are made anew at every start, so they always fit the site.
async fn keep_pictures(pool: &SqlitePool, collections: &[Collection]) -> Result<(), ServeError> {
    let failed = |_| ServeError::new("the table of pictures couldn't be made");
    let fields = collections.iter().flat_map(|c| c.fields.iter().filter(|f| names_picture(&f.kind)).map(move |f| (c, f)));
    let fields = fields.map(|(c, f)| Ok((quoted("collection name", &c.name)?, quoted("field name", &f.name)?, format!("{}.{}", c.name, f.name))));
    let fields: Vec<(String, String, String)> = fields.collect::<Result<_, ServeError>>()?;
    if fields.is_empty() {
        return Ok(());
    }
    let mut tx = pool.begin().await.map_err(failed)?;
    let old: Vec<(String,)> = sqlx::query_as("SELECT name FROM sqlite_master WHERE type = 'trigger' AND substr(name, 1, ?1) = ?2")
        .bind(i64::try_from(PICTURE_PREFIX.len()).unwrap_or(0))
        .bind(PICTURE_PREFIX)
        .fetch_all(&mut *tx)
        .await
        .map_err(failed)?;
    let mut run: Vec<String> = old.iter().map(|(name,)| format!("DROP TRIGGER \"{name}\"")).collect();
    run.push(
        "CREATE TABLE IF NOT EXISTS _pictures (id TEXT PRIMARY KEY NOT NULL, png INTEGER NOT NULL, width INTEGER NOT NULL, height INTEGER NOT NULL, size INTEGER NOT NULL)"
            .into(),
    );
    // The bytes are apart, a piece to a row, so that one can be sent without all of it being read first.
    run.push(
        "CREATE TABLE IF NOT EXISTS _picture_bytes (id TEXT NOT NULL REFERENCES _pictures (id) ON DELETE CASCADE, at INTEGER NOT NULL, bytes BLOB NOT NULL, PRIMARY KEY (id, at))"
            .into(),
    );
    run.push(format!("CREATE INDEX IF NOT EXISTS {PICTURE_PREFIX}size ON _pictures (size)"));
    let unnamed: String = fields.iter().map(|(t, f, _)| format!(" AND NOT EXISTS (SELECT 1 FROM {t} WHERE {f} = old_id)")).collect();
    for (t, f, name) in &fields {
        let named = |what: &str| format!("\"{PICTURE_PREFIX}{name}{what}\"");
        let gone = format!("DELETE FROM _pictures WHERE id = old.{f}{};", unnamed.replace("old_id", &format!("old.{f}")));
        run.push(format!("CREATE INDEX IF NOT EXISTS {} ON {t} ({f})", named("")));
        run.push(format!("CREATE TRIGGER {} AFTER DELETE ON {t} WHEN old.{f} IS NOT NULL BEGIN {gone} END", named(".gone")));
        run.push(format!("CREATE TRIGGER {} AFTER UPDATE ON {t} WHEN old.{f} IS NOT new.{f} BEGIN {gone} END", named(".changed")));
    }
    for sql in run {
        prepared(&sql, Vec::new()).execute(&mut *tx).await.map_err(failed)?;
    }
    tx.commit().await.map_err(failed)
}

/// The piece `at` of the picture `id`, `None` past its last.
pub async fn picture_piece(reader: &SqlitePool, id: &str, at: i64) -> Result<Option<Vec<u8>>, DbFault> {
    let query = sqlx::query_scalar("SELECT bytes FROM _picture_bytes WHERE id = ?1 AND at = ?2").bind(id.to_owned()).bind(at);
    query.fetch_optional(reader).await.map_err(|e| fault(&e))
}

impl Db {
    /// Whether a row here can name a picture.
    pub fn has_pictures(&self) -> bool {
        self.tables.values().any(|t| t.fields.iter().any(|(_, kind)| names_picture(kind)))
    }

    /// Keeps `picture` under `id`; false, and nothing kept, when all of them together would take more than `most` bytes.
    pub async fn keep_picture(&self, tx: &mut Tx, id: &str, picture: &Picture, most: crate::limits::Most) -> Result<bool, DbFault> {
        let size = i64::try_from(picture.bytes.len()).map_err(|_| DbFault::Other)?;
        if let Some(most) = most {
            let kept = sqlx::query("SELECT COALESCE(SUM(size), 0) FROM _pictures").fetch_one(&mut **tx).await.map_err(|e| fault(&e))?;
            let kept: i64 = kept.try_get(0).map_err(|e| fault(&e))?;
            if u64::try_from(kept.saturating_add(size)).unwrap_or(u64::MAX) > most {
                return Ok(false);
            }
        }
        let query = sqlx::query("INSERT INTO _pictures (id, png, width, height, size) VALUES (?1, ?2, ?3, ?4, ?5)");
        let query = query.bind(id.to_owned()).bind(picture.png).bind(picture.width).bind(picture.height).bind(size);
        query.execute(&mut **tx).await.map_err(|e| fault(&e))?;
        for (at, piece) in (0i64..).zip(picture.bytes.chunks(PICTURE_PIECE)) {
            let query = sqlx::query("INSERT INTO _picture_bytes (id, at, bytes) VALUES (?1, ?2, ?3)");
            query.bind(id.to_owned()).bind(at).bind(piece.to_vec()).execute(&mut **tx).await.map_err(|e| fault(&e))?;
        }
        Ok(true)
    }

    /// Whether the picture `id` is a PNG, and how many bytes it has, if it is kept here.
    pub async fn picture(&self, id: &str) -> Result<Option<(bool, u64)>, DbFault> {
        let query = sqlx::query_as("SELECT png, size FROM _pictures WHERE id = ?1").bind(id.to_owned());
        let kept: Option<(bool, i64)> = query.fetch_optional(&self.reader).await.map_err(|e| fault(&e))?;
        Ok(kept.map(|(png, size)| (png, size.unsigned_abs())))
    }

    /// The bytes of the picture `id`, `size` of them, to send as they are asked for.
    pub fn picture_bytes(&self, id: &str, size: u64) -> crate::ranges::Pieces {
        crate::ranges::kept(self.reader.clone(), id.to_owned(), size)
    }

    /// How wide and how high each of the pictures `ids` is, of those that are kept here.
    pub async fn picture_sizes(&self, ids: &BTreeSet<&str>) -> Result<BTreeMap<String, (u32, u32)>, DbFault> {
        let ids = serde_json::json!(ids).to_string();
        let query = sqlx::query("SELECT id, width, height FROM _pictures WHERE id IN (SELECT value FROM json_each(?1))").bind(ids);
        let rows = query.fetch_all(&self.reader).await.map_err(|e| fault(&e))?;
        let read = |row: &SqliteRow| Ok((row.try_get(0)?, (row.try_get(1)?, row.try_get(2)?)));
        rows.iter().map(read).collect::<Result<_, _>>().map_err(|e| fault(&e))
    }

    /// Whether the picture `id` is kept here, as `tx` sees it.
    pub async fn has_picture(&self, tx: &mut Tx, id: &str) -> Result<bool, DbFault> {
        let query = sqlx::query("SELECT 1 FROM _pictures WHERE id = ?1").bind(id.to_owned());
        Ok(query.fetch_optional(&mut **tx).await.map_err(|e| fault(&e))?.is_some())
    }

    /// Gives each collection that a page searches its index of words (WC-38f): SQLite's FTS5 over the `searched` fields, kept by triggers as rows
    /// come, change and go. They are made anew at every start, so they always fit the site and the rows, whatever was done to the file since.
    pub async fn index_words(&mut self, searched: &BTreeMap<&str, BTreeSet<&str>>) -> Result<(), ServeError> {
        let failed = |_| ServeError::new("the indexes a search needs couldn't be made");
        let mut tx = self.pool.begin().await.map_err(failed)?;
        // The index's own tables go with it, so only it is named: a virtual table, and the triggers beside it.
        let old: Vec<(String, String)> = sqlx::query_as(
            "SELECT type, name FROM sqlite_master WHERE substr(name, 1, ?1) = ?2 AND (type = 'trigger' OR sql LIKE 'CREATE VIRTUAL TABLE%')",
        )
        .bind(i64::try_from(FIND_PREFIX.len()).unwrap_or(0))
        .bind(FIND_PREFIX)
        .fetch_all(&mut *tx)
        .await
        .map_err(failed)?;
        let mut run: Vec<String> = old.iter().map(|(kind, name)| format!("DROP {kind} \"{name}\"")).collect();
        for (collection, fields) in searched.iter().filter(|(c, _)| self.tables.contains_key(**c)) {
            let table = quoted("collection name", collection)?;
            let names = fields.iter().map(|f| quoted("field name", f)).collect::<Result<Vec<_>, _>>()?;
            let columns = names.join(", ");
            let of = |row: &str| names.iter().map(|n| format!("{row}.{n}")).collect::<Vec<_>>().join(", ");
            let index = |what: &str| format!("\"{FIND_PREFIX}{collection}{what}\"");
            let all = index("");
            let gone = format!("INSERT INTO {all}({all}, rowid, {columns}) VALUES ('delete', old.rowid, {});", of("old"));
            let come = format!("INSERT INTO {all}(rowid, {columns}) VALUES (new.rowid, {});", of("new"));
            run.extend([
                format!("CREATE VIRTUAL TABLE {all} USING fts5({columns}, content={table}, tokenize='unicode61 remove_diacritics 2')"),
                // What is removed leaves the index at once, as `secure_delete` has it leave the table (WC-35a).
                format!("INSERT INTO {all}({all}, rank) VALUES ('secure-delete', 1)"),
                format!("CREATE TRIGGER {} AFTER INSERT ON {table} BEGIN {come} END", index("_come")),
                format!("CREATE TRIGGER {} AFTER DELETE ON {table} BEGIN {gone} END", index("_gone")),
                format!("CREATE TRIGGER {} AFTER UPDATE ON {table} BEGIN {gone} {come} END", index("_changed")),
                format!("INSERT INTO {all}({all}) VALUES ('rebuild')"),
            ]);
        }
        for sql in run {
            prepared(&sql, Vec::new()).execute(&mut *tx).await.map_err(failed)?;
        }
        tx.commit().await.map_err(failed)?;
        self.indexed = searched.iter().map(|(c, fields)| ((*c).to_owned(), fields.iter().map(|&f| f.to_owned()).collect())).collect();
        Ok(())
    }

    /// Opens (making it if need be) the database in `dir`, and runs the migration `sql` over it, when the site has collections.
    /// The migration is written to `dir/migrations/0001_init.sql` first and run from there, so sqlx records its checksum: a data
    /// folder made by another version of the site is refused, never changed behind the designer's back (`ALTER` migrations come
    /// later). With `sign_in`, the tables of people, sessions and pending sign-ins are made beside it (`crate::people`), under
    /// names of their own that the export never uses.
    ///
    /// With `messaging` (WC-26b), the tables of the outbox and the inbox are made too (`crate::messages`).
    pub async fn open(dir: &Path, sql: Option<&str>, collections: &[Collection], sign_in: bool, messaging: bool) -> Result<Db, ServeError> {
        let mut tables = BTreeMap::new();
        for c in collections {
            tables.insert(c.name.clone(), Table::new(c, collections)?);
        }
        let migrations = dir.join(MIGRATIONS);
        let file = migrations.join(MIGRATION_FILE);
        if let Some(sql) = sql {
            std::fs::create_dir_all(&migrations).map_err(|e| ServeError::new(format!("{}: {e}", migrations.display())))?;
            craft_atomic::atomic_write(&file, sql.as_bytes()).map_err(|e| ServeError::new(format!("{}: {e}", file.display())))?;
        }
        let options = SqliteConnectOptions::new()
            .filename(dir.join(DB_FILE))
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .foreign_keys(true)
            // What is deleted is overwritten, not just left in a free page (WC-35a).
            .pragma("secure_delete", "ON")
            .busy_timeout(Duration::from_secs(5));
        // One connection: flows run one at a time, each in a transaction, so a request is all or nothing.
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .acquire_timeout(Duration::from_secs(5))
            .connect_with(options)
            .await
            .map_err(|_| ServeError::new(format!("the database {} couldn't be opened", dir.join(DB_FILE).display())))?;
        if sql.is_some() {
            let migrator =
                Migrator::new(migrations.clone()).await.map_err(|_| ServeError::new(format!("the migration {} couldn't be read", file.display())))?;
            migrator.run(&pool).await.map_err(|_| {
                ServeError::new(format!(
                    "the data folder {} was made for a different version of this site's collections (or its database is damaged); use a new --data folder",
                    dir.display()
                ))
            })?;
        }
        for c in collections {
            keep_unique(&pool, c).await?;
        }
        keep_pictures(&pool, collections).await?;
        if sign_in {
            crate::people::create_tables(&pool)
                .await
                .map_err(|_| ServeError::new(format!("the sign-in tables couldn't be made in {}", dir.join(DB_FILE).display())))?;
        }
        if messaging {
            crate::messages::create_tables(&pool)
                .await
                .map_err(|_| ServeError::new(format!("the message tables couldn't be made in {}", dir.join(DB_FILE).display())))?;
        }
        let reader = SqlitePoolOptions::new()
            .max_connections(1)
            .acquire_timeout(Duration::from_secs(2))
            .connect_with(SqliteConnectOptions::new().filename(dir.join(DB_FILE)).read_only(true).busy_timeout(Duration::from_secs(2)))
            .await
            .map_err(|_| ServeError::new(format!("the database {} couldn't be opened for reading", dir.join(DB_FILE).display())))?;
        let mut counts = BTreeMap::new();
        for c in collections {
            counts.insert(c.name.clone(), format!("SELECT COUNT(*) FROM {}", quoted("collection name", &c.name)?));
        }
        Ok(Db { pool, reader, counts, tables, indexed: BTreeMap::new(), dir: dir.to_path_buf(), messaging })
    }

    /// The one read-write connection, for the tables `crate::people` keeps.
    pub(crate) fn pool(&self) -> &SqlitePool {
        &self.pool
    }

    /// Whether the outbox and inbox tables are in this database.
    pub(crate) fn messaging(&self) -> bool {
        self.messaging
    }

    /// The size of the database file and its write-ahead log, in bytes; 0 for what isn't there.
    pub(crate) fn bytes(&self) -> u64 {
        let size = |name: String| std::fs::metadata(self.dir.join(name)).map(|m| m.len()).unwrap_or(0);
        size(DB_FILE.to_owned()) + size(format!("{DB_FILE}-wal"))
    }

    /// The read-only connection, for the operator's status.
    pub(crate) fn reader(&self) -> &SqlitePool {
        &self.reader
    }

    /// Starts a transaction.
    pub async fn begin(&self) -> Result<Tx, DbFault> {
        self.pool.begin().await.map_err(|e| fault(&e))
    }

    /// The first unique field of `collection` whose value here is another row's already; `id` is the row the values are for, or empty for a new
    /// one. The table's own index says it too: this is asked first, so that the refusal can name the field.
    pub async fn taken(&self, tx: &mut Tx, collection: &str, id: &str, values: &BTreeMap<String, Option<Value>>) -> Result<Option<String>, DbFault> {
        let table = self.tables.get(collection).ok_or(DbFault::Other)?;
        for (name, sql) in &table.unique {
            let Some(value) = values.get(name).and_then(Option::as_ref) else { continue };
            let kind = table.fields.iter().find(|(n, _)| n == name).map(|(_, k)| k).ok_or(DbFault::Other)?;
            let binds = vec![to_bind(kind, Some(value)), Bind::Text(id.to_owned())];
            if prepared(sql, binds).fetch_optional(&mut **tx).await.map_err(|e| fault(&e))?.is_some() {
                return Ok(Some(name.clone()));
            }
        }
        Ok(None)
    }

    /// Stores a row of `collection`, one value per field (`None` for a field with none), and returns its id: `id`, or a new one.
    pub async fn insert(&self, tx: &mut Tx, collection: &str, id: Option<&str>, values: &BTreeMap<String, Option<Value>>) -> Result<String, DbFault> {
        let table = self.tables.get(collection).ok_or(DbFault::Other)?;
        let id = id.map_or_else(|| new_id().map_err(|_| DbFault::Other), |id| Ok(id.to_owned()))?;
        let mut binds = vec![Bind::Text(id.clone())];
        for (name, kind) in &table.fields {
            binds.push(to_bind(kind, values.get(name).and_then(Option::as_ref)));
        }
        prepared(&table.insert, binds).execute(&mut **tx).await.map_err(|e| fault(&e))?;
        Ok(id)
    }

    /// The fields of the row `id` of `collection`; `NotFound` when there is none.
    pub async fn get(&self, tx: &mut Tx, collection: &str, id: &str) -> Result<BTreeMap<String, Value>, DbFault> {
        let table = self.tables.get(collection).ok_or(DbFault::Other)?;
        let row = prepared(&table.select, vec![Bind::Text(id.to_owned())])
            .fetch_optional(&mut **tx)
            .await
            .map_err(|e| fault(&e))?
            .ok_or(DbFault::NotFound)?;
        Ok(table.values(&row, 0, id))
    }

    /// Changes the row `id` of `collection`: each field in `values` takes its value (`None` for none), and the others stay. `NotFound` when
    /// there is no such row.
    pub async fn update(&self, tx: &mut Tx, collection: &str, id: &str, values: &BTreeMap<String, Option<Value>>) -> Result<(), DbFault> {
        let table = self.tables.get(collection).ok_or(DbFault::Other)?;
        // The id is set to itself, so a node with nothing wired still says whether the row is there.
        let mut sets = vec!["\"id\" = ?1".to_owned()];
        let mut binds = vec![Bind::Text(id.to_owned())];
        for (name, kind) in &table.fields {
            if let Some(value) = values.get(name) {
                binds.push(to_bind(kind, value.as_ref()));
                sets.push(format!("{} = ?{}", quoted("field name", name).map_err(|_| DbFault::Other)?, binds.len()));
            }
        }
        let t = quoted("collection name", collection).map_err(|_| DbFault::Other)?;
        let sql = format!("UPDATE {t} SET {} WHERE \"id\" = ?1", sets.join(", "));
        let done = prepared(&sql, binds).execute(&mut **tx).await.map_err(|e| fault(&e))?;
        if done.rows_affected() == 0 { Err(DbFault::NotFound) } else { Ok(()) }
    }

    /// Removes the row `id` of `collection`. `NotFound` when there is none. When other rows refer to it, `Referred`, or with
    /// `with_referrers` they are removed too, and the rows that refer to them. A row of another service's database that refers to it isn't
    /// seen here: its reference then shows nothing.
    pub async fn delete(&self, tx: &mut Tx, collection: &str, id: &str, with_referrers: bool) -> Result<(), DbFault> {
        self.get(tx, collection, id).await?;
        let first = (collection.to_owned(), id.to_owned());
        let mut going = BTreeSet::from([first.clone()]);
        let mut todo = vec![first];
        while let Some((collection, id)) = todo.pop() {
            let table = self.tables.get(&collection).ok_or(DbFault::Other)?;
            for (from, sql) in &table.referrers {
                for row in prepared(sql, vec![Bind::Text(id.clone())]).fetch_all(&mut **tx).await.map_err(|e| fault(&e))? {
                    let found = (from.clone(), row.try_get_unchecked::<String, _>(0).map_err(|e| fault(&e))?);
                    if going.contains(&found) {
                        continue;
                    }
                    if !with_referrers {
                        return Err(DbFault::Referred);
                    }
                    going.insert(found.clone());
                    todo.push(found);
                }
            }
        }
        // Rows that refer to each other can go in no order of their own, so the references are judged when the transaction ends.
        sqlx::query("PRAGMA defer_foreign_keys = ON").execute(&mut **tx).await.map_err(|e| fault(&e))?;
        for (collection, id) in going {
            let table = self.tables.get(&collection).ok_or(DbFault::Other)?;
            prepared(&table.delete, vec![Bind::Text(id)]).execute(&mut **tx).await.map_err(|e| fault(&e))?;
        }
        Ok(())
    }

    /// The ids of up to `limit` rows of `collection`, oldest first; only those whose `filter` field equals `value` when a filter is set.
    pub async fn list(&self, tx: &mut Tx, collection: &str, filter: Option<(&str, &Value)>, limit: u32) -> Result<Vec<String>, DbFault> {
        let table = self.tables.get(collection).ok_or(DbFault::Other)?;
        let limit = i64::from(limit.min(webcraft_model::MAX_LIST_LIMIT));
        let rows = match filter {
            None => prepared(&table.list, vec![Bind::Int(limit)]).fetch_all(&mut **tx).await,
            Some((field, value)) => {
                let sql = table.list_filtered.get(field).ok_or(DbFault::Other)?;
                let kind = table.fields.iter().find(|(n, _)| n == field).map(|(_, k)| k).ok_or(DbFault::Other)?;
                prepared(sql, vec![to_bind(kind, Some(value)), Bind::Int(limit)]).fetch_all(&mut **tx).await
            }
        }
        .map_err(|e| fault(&e))?;
        Ok(rows.iter().filter_map(|r| r.try_get_unchecked::<String, _>(0).ok()).collect())
    }

    /// One row of `collection` for a page that shows it (WC-28b), read on the read-only connection: `None` when there is no row
    /// of this id. The row has its `id` too.
    pub async fn read_row(&self, collection: &str, id: &str) -> Result<Option<BTreeMap<String, Value>>, DbFault> {
        let table = self.tables.get(collection).ok_or(DbFault::Other)?;
        let Some(row) = prepared(&table.select, vec![Bind::Text(id.to_owned())]).fetch_optional(&self.reader).await.map_err(|e| fault(&e))? else {
            return Ok(None);
        };
        Ok(Some(table.values(&row, 0, id)))
    }

    /// The rows of `collection` with these ids, by id, read on the read-only connection a batch at a time; an id of no row isn't there.
    pub async fn read_rows_by_id(&self, collection: &str, ids: &BTreeSet<String>) -> Result<BTreeMap<String, BTreeMap<String, Value>>, DbFault> {
        let table = self.tables.get(collection).ok_or(DbFault::Other)?;
        let ids: Vec<&String> = ids.iter().collect();
        let mut out = BTreeMap::new();
        for batch in ids.chunks(ID_BATCH) {
            let marks: Vec<String> = (1..=batch.len()).map(|i| format!("?{i}")).collect();
            let sql = format!("{} IN ({})", table.select_ids, marks.join(", "));
            let binds = batch.iter().map(|id| Bind::Text((*id).clone())).collect();
            for row in prepared(&sql, binds).fetch_all(&self.reader).await.map_err(|e| fault(&e))? {
                let Some(id) = row.try_get_unchecked::<Option<String>, _>(0).ok().flatten() else { continue };
                let values = table.values(&row, 1, &id);
                out.insert(id, values);
            }
        }
        Ok(out)
    }

    /// How many rows of `collection` that pass every `filter` there are, or what their number field `sum` comes to: read in the transaction of a
    /// flow, which sees what it wrote, or without one on the read-only connection.
    pub async fn total(&self, tx: Option<&mut Tx>, collection: &str, filter: &[Match<'_>], sum: Option<&str>) -> Result<f64, DbFault> {
        let table = self.tables.get(collection).ok_or(DbFault::Other)?;
        // As in `read_rows`: a name is one of the table's own and quoted, and a value is a bind.
        let known = |name: &str| table.fields.iter().find(|(n, _)| n == name).map(|(_, k)| k).ok_or(DbFault::Other);
        let quote = |what: &str, name: &str| quoted(what, name).map_err(|_| DbFault::Other);
        let what = match sum {
            Some(field) => known(field).and_then(|_| Ok(format!("TOTAL({})", quote("field name", field)?)))?,
            None => "CAST(COUNT(*) AS REAL)".to_owned(),
        };
        let mut sql = format!("SELECT {what} FROM {}", quote("collection name", collection)?);
        let mut binds = Vec::new();
        for m in filter {
            let word = if binds.is_empty() { "WHERE" } else { "AND" };
            sql.push_str(&format!(" {word} {}", clause(table, collection, m, &mut binds)?));
        }
        let statement = prepared(&sql, binds);
        let row = match tx {
            Some(tx) => statement.fetch_one(&mut **tx).await,
            None => statement.fetch_one(&self.reader).await,
        };
        let row = row.map_err(|e| fault(&e))?;
        let total: f64 = row.try_get_unchecked(0).map_err(|e| fault(&e))?;
        // Tenths and cents have no exact number in binary, so a long sum ends in stray digits: 15 are what a number is good for.
        Ok(format!("{total:.14e}").parse().unwrap_or(total))
    }

    /// The rows a repeat of a page draws (WC-28b), read on the read-only connection: see [`RowQuery`] for the order and the cursor.
    pub async fn read_rows(&self, q: &RowQuery<'_>) -> Result<RowSet, DbFault> {
        let table = self.tables.get(q.collection).ok_or(DbFault::Other)?;
        // Every name in the statement is one of this collection's own, found in the table built at start from names the model's check
        // passed, and quoted as every other statement here is; every value is a bind.
        let known = |name: &str| table.fields.iter().find(|(n, _)| n == name).map(|(_, k)| k);
        let quote = |what: &str, name: &str| quoted(what, name).map_err(|_| DbFault::Other);
        let t = quote("collection name", q.collection)?;
        let mut columns = String::from("\"id\"");
        for (name, _) in &table.fields {
            columns.push_str(", ");
            columns.push_str(&quote("field name", name)?);
        }
        let mut binds: Vec<Bind> = Vec::new();
        let at = |b: Bind, binds: &mut Vec<Bind>| {
            binds.push(b);
            binds.len()
        };
        let mut wheres: Vec<String> = Vec::new();
        for m in q.filter {
            wheres.push(clause(table, q.collection, m, &mut binds)?);
        }
        if let Some((field, from, below)) = q.between {
            known(field).ok_or(DbFault::Other)?;
            let f = quote("field name", field)?;
            let a = at(Bind::Text(from.to_owned()), &mut binds);
            let b = at(Bind::Text(below.to_owned()), &mut binds);
            wheres.push(format!("{f} >= ?{a} AND {f} < ?{b}"));
        }
        // How well each row found matches (FTS5's bm25, less is better), a word in the field that is searched counting as eight elsewhere. It is
        // worked out once for the statement, and named as no field can be.
        let best = q.filter.iter().find(|m| m.how == MATCH).filter(|_| q.order.is_none());
        let with = match best {
            Some(m) => {
                let Value::Text(asked) = &m.value else { return Err(DbFault::Other) };
                let index = format!("\"{FIND_PREFIX}{}\"", q.collection);
                let weigh = |f: &String| if f == m.field { ", 8.0" } else { ", 1.0" };
                let weights: String = self.indexed.get(q.collection).ok_or(DbFault::Other)?.iter().map(weigh).collect();
                let k = at(Bind::Text(asked.clone()), &mut binds);
                format!("WITH _found AS MATERIALIZED (SELECT rowid AS _row, bm25({index}{weights}) AS _match FROM {index} WHERE {index} MATCH ?{k}) ")
            }
            None => String::new(),
        };
        let how_well = |row: &str| format!("(SELECT _match FROM _found WHERE _row = {row})");
        let own = how_well(&format!("{t}.rowid"));
        let order = match q.order {
            None if best.is_some() => format!("{own}, rowid DESC"),
            None => "rowid DESC".to_owned(),
            Some((field, desc)) => {
                known(field).ok_or(DbFault::Other)?;
                let f = quote("field name", field)?;
                let dir = if desc { "DESC" } else { "ASC" };
                format!("{f} {dir}, rowid {dir}")
            }
        };
        if let Some(cursor) = q.after {
            let k = at(Bind::Text(cursor.to_owned()), &mut binds);
            let stored = format!("(SELECT rowid FROM {t} WHERE \"id\" = ?{k})");
            let after = match q.order {
                // Newest first: everything stored before the cursor's row. A cursor that names no row gives no rows.
                None if best.is_some() => {
                    let last = how_well(&stored);
                    format!("({own} > {last} OR ({own} = {last} AND rowid < {stored}))")
                }
                None => format!("rowid < {stored}"),
                // By a field, the cursor's row's (field, when it was stored) is the place to resume from, and NULL sorts before every value.
                Some((field, desc)) => {
                    let f = quote("field name", field)?;
                    let cf = format!("(SELECT {f} FROM {t} WHERE \"id\" = ?{k})");
                    let found = format!("EXISTS (SELECT 1 FROM {t} WHERE \"id\" = ?{k})");
                    if desc {
                        format!(
                            "{found} AND (({cf} IS NOT NULL AND ({f} IS NULL OR {f} < {cf} OR ({f} = {cf} AND rowid < {stored}))) OR ({cf} IS NULL AND {f} IS NULL AND rowid < {stored}))"
                        )
                    } else {
                        format!(
                            "{found} AND (({cf} IS NULL AND ({f} IS NOT NULL OR rowid > {stored})) OR ({cf} IS NOT NULL AND {f} IS NOT NULL AND ({f} > {cf} OR ({f} = {cf} AND rowid > {stored}))))"
                        )
                    }
                }
            };
            wheres.push(after);
        }
        // One more row than asked for says whether there are more. No limit reads every row: only the machine bounds it.
        let limit = q.limit.map(|l| i64::from(l.max(1)));
        let tail = match limit {
            Some(l) => format!(" LIMIT ?{}", at(Bind::Int(l.saturating_add(1)), &mut binds)),
            None => String::new(),
        };
        let filter = if wheres.is_empty() { String::new() } else { format!(" WHERE {}", wheres.join(" AND ")) };
        let sql = format!("{with}SELECT {columns} FROM {t}{filter} ORDER BY {order}{tail}");
        let rows = prepared(&sql, binds).fetch_all(&self.reader).await.map_err(|e| fault(&e))?;
        let wanted = limit.and_then(|l| usize::try_from(l).ok()).unwrap_or(usize::MAX);
        let more = rows.len() > wanted;
        let mut out = Vec::with_capacity(rows.len().min(wanted));
        for row in rows.iter().take(wanted) {
            let Some(id) = row.try_get_unchecked::<Option<String>, _>(0).ok().flatten() else { continue };
            let values = table.values(row, 1, &id);
            out.push((id, values));
        }
        Ok(RowSet { rows: out, more })
    }

    /// The number of rows in each collection, on the read-only connection. Counts only: no row is read.
    pub async fn count_rows(&self) -> Result<BTreeMap<String, u64>, DbFault> {
        let mut out = BTreeMap::new();
        for (name, sql) in &self.counts {
            let n: i64 = prepared(sql, Vec::new()).fetch_one(&self.reader).await.map_err(|e| fault(&e))?.try_get(0).map_err(|e| fault(&e))?;
            out.insert(name.clone(), u64::try_from(n).unwrap_or(0));
        }
        Ok(out)
    }

    /// Closes the connections.
    /// Writes the log back into the database and cuts it to nothing, so what was deleted isn't kept in it. Not a fault when it can't: a
    /// reader was in the way, and the next time does it.
    pub async fn cut_log(&self) {
        let _ = sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)").execute(&self.pool).await;
    }

    pub async fn close(&self) {
        self.cut_log().await;
        self.reader.close().await;
        self.pool.close().await;
    }
}
