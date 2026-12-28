//! What the operator does to the people of a site, with no server running (WC-24c, `docs/design.md` §20.1): `webcraft-cli people`.
//!
//! It works on the data folder's `site.db` directly. If a server is running on the file, SQLite's busy timeout makes a command wait up
//! to five seconds, and then it says the file is busy. Roles are read at each request, so a grant or a revoke is seen by the next one.
//!
//! **A person is only ever named by an id that [`list`] printed** (a prefix of 8 or more characters that names exactly one person is
//! taken too). Nothing here returns or prints a person's `sub` or the issuer's address, and no sentence echoes what was typed.
//! Every value is a bind and every table name is a constant.
//!
//! **Messages between services** (WC-26b) are looked after here too: [`dead_messages`], [`retry_message`] and [`drop_message`] work on the
//! outbox of each service's database (`services/<id>/site.db`, or `site.db` for a site with no services). A message is named by an id
//! that [`dead_messages`] printed. **`data`, which may hold what a visitor sent, is never read:** no query here selects it.
//!
//! **Sealed values** (WC-37c) are read by [`sealed_values`] for `webcraft-cli parcel make --need open-tips`, from a field whose kind is
//! sealed only: what it gives is armoured OpenPGP messages that only the keys held offline open. A value of any other shape is counted and
//! never given.

use std::path::{Path, PathBuf};
use std::time::Duration;

use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};
use webcraft_model::Backend;

use crate::ServeError;
use crate::people;
use crate::store::{self, DB_FILE, DbFault};

/// The shortest start of an id that is taken for one.
pub const MIN_PREFIX: usize = 8;
/// How long a command waits for a server that holds the file.
const WAIT: Duration = Duration::from_secs(5);

/// The folder whose `site.db` holds the people of `site`: `data` itself, or the front service's folder in it when the site has services
/// (WC-26b).
pub fn people_dir(site: &webcraft_model::Site, data: &Path) -> PathBuf {
    store::db_dir(&site.backend, data, &store::front_service(&site.backend))
}

/// One person, as the operator sees them: never `sub`, never the issuer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The opaque id.
    pub id: String,
    /// The name the provider gave, if it gave one.
    pub name: Option<String>,
    /// The id (from the site file) of the provider they signed in with last; empty for a person who signed in before WC-24c.
    pub provider: String,
    pub roles: Vec<String>,
}

/// What a grant or a revoke did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Done,
    /// There was nothing to change: the person already had the role (grant) or didn't have it (revoke).
    Nothing,
}

pub(crate) fn runtime() -> Result<tokio::runtime::Runtime, ServeError> {
    tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|_| ServeError::new("couldn't start the runtime"))
}

pub(crate) fn fail(fault: DbFault) -> ServeError {
    match fault {
        DbFault::Busy => ServeError::new("the site's database is busy (a running server is writing to it): try again in a moment"),
        _ => ServeError::new("the site's database couldn't be read or changed"),
    }
}

fn failed(e: &sqlx::Error) -> ServeError {
    fail(crate::store::fault(e))
}

async fn open(data: &Path) -> Result<SqlitePool, ServeError> {
    let file = data.join(DB_FILE);
    if !file.is_file() {
        return Err(ServeError::new(format!(
            "there is no {DB_FILE} in {}: it is made when the site is first served with this --data",
            data.display()
        )));
    }
    let options =
        SqliteConnectOptions::new().filename(&file).create_if_missing(false).foreign_keys(true).pragma("secure_delete", "ON").busy_timeout(WAIT);
    SqlitePoolOptions::new().max_connections(1).acquire_timeout(WAIT + Duration::from_secs(1)).connect_with(options).await.map_err(|e| {
        match crate::store::fault(&e) {
            DbFault::Busy => fail(DbFault::Busy),
            _ => ServeError::new(format!("the database {} couldn't be opened", file.display())),
        }
    })
}

/// Whether the file has a table of people yet (it does once a site with sign-in has been served on it).
async fn has_people(pool: &SqlitePool) -> Result<bool, ServeError> {
    let row = sqlx::query("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = '_webcraft_people'")
        .fetch_optional(pool)
        .await
        .map_err(|e| failed(&e))?;
    if row.is_none() {
        return Ok(false);
    }
    // A table made before WC-24c has no provider column; serving the site once adds it.
    let col: i64 = sqlx::query("SELECT COUNT(*) FROM pragma_table_info('_webcraft_people') WHERE name = 'provider'")
        .fetch_one(pool)
        .await
        .map_err(|e| failed(&e))?
        .try_get(0)
        .map_err(|e| failed(&e))?;
    if col == 0 {
        return Err(ServeError::new("this data folder was made by an older version: serve the site once with it, then try again"));
    }
    Ok(true)
}

async fn entries(pool: &SqlitePool) -> Result<Vec<Entry>, ServeError> {
    if !has_people(pool).await? {
        return Ok(Vec::new());
    }
    let rows =
        sqlx::query("SELECT id, name, provider, roles FROM _webcraft_people ORDER BY created, id").fetch_all(pool).await.map_err(|e| failed(&e))?;
    let mut out = Vec::new();
    for row in rows {
        let roles: String = row.try_get(3).map_err(|e| failed(&e))?;
        out.push(Entry {
            id: row.try_get(0).map_err(|e| failed(&e))?,
            name: row.try_get(1).map_err(|e| failed(&e))?,
            provider: row.try_get(2).map_err(|e| failed(&e))?,
            roles: serde_json::from_str(&roles).unwrap_or_default(),
        });
    }
    Ok(out)
}

/// The id `who` stands for: a whole id, or a prefix of at least [`MIN_PREFIX`] characters that starts exactly one person's.
fn resolve(all: &[Entry], who: &str) -> Result<String, ServeError> {
    if who.chars().count() < MIN_PREFIX {
        return Err(ServeError::new(format!("give a person's id as `people list` prints it, or at least the first {MIN_PREFIX} characters of it")));
    }
    let mut found = all.iter().filter(|e| e.id.starts_with(who)).map(|e| e.id.as_str());
    match (found.next(), found.next()) {
        (Some(id), None) => Ok(id.to_owned()),
        (None, _) => Err(ServeError::new("there is no such person: use an id that `people list` printed")),
        (Some(_), Some(_)) => Err(ServeError::new("that is the start of more than one person's id: give more of it")),
    }
}

/// Everyone, oldest first.
pub fn list(data: &Path) -> Result<Vec<Entry>, ServeError> {
    runtime()?.block_on(async {
        let pool = open(data).await?;
        let out = entries(&pool).await;
        pool.close().await;
        out
    })
}

/// Refuses a role the site doesn't declare, saying which ones it does.
fn check_role(site_roles: &[String], role: &str) -> Result<(), ServeError> {
    if site_roles.iter().any(|r| r == role) {
        return Ok(());
    }
    let known =
        if site_roles.is_empty() { "this site declares no roles".to_owned() } else { format!("the site's roles are {}", site_roles.join(", ")) };
    Err(ServeError::new(format!("that isn't one of the site's roles: {known}")))
}

/// Refuses roles that the site keeps apart, saying which two.
fn apart_ok(site: &Backend, roles: &[String]) -> Result<(), ServeError> {
    match roles.iter().find_map(|r| site.apart_from(r, roles).map(|other| (r, other))) {
        Some((role, other)) => {
            Err(ServeError::new(format!("this site lets nobody be both {role} and {other}: revoke one before you give the other")))
        }
        None => Ok(()),
    }
}

async fn change(data: &Path, site: &Backend, who: &str, role: &str, give: bool) -> Result<Change, ServeError> {
    check_role(&site.roles, role)?;
    let pool = open(data).await?;
    let outcome = async {
        let id = resolve(&entries(&pool).await?, who)?;
        let wanted = role.to_owned();
        let kept_apart = std::sync::Mutex::new(None);
        let done = people::change_roles(&pool, &id, &|roles| {
            let has = roles.contains(&wanted);
            if give && !has {
                let mut after = roles.clone();
                after.push(wanted.clone());
                if let Err(why) = apart_ok(site, &after) {
                    if let Ok(mut said) = kept_apart.lock() {
                        *said = Some(why);
                    }
                    return false;
                }
                *roles = after;
            } else if !give && has {
                roles.retain(|r| r != &wanted);
            }
            give != has
        })
        .await
        .map_err(fail)?;
        if let Ok(Some(why)) = kept_apart.into_inner() {
            return Err(why);
        }
        match done {
            Some(true) => Ok(Change::Done),
            Some(false) => Ok(Change::Nothing),
            None => Err(ServeError::new("there is no such person: use an id that `people list` printed")),
        }
    }
    .await;
    pool.close().await;
    outcome
}

/// Gives the person `role`, which must be one of the site's and not kept apart from one they have.
pub fn grant(data: &Path, site: &Backend, who: &str, role: &str) -> Result<Change, ServeError> {
    runtime()?.block_on(change(data, site, who, role, true))
}

/// Takes `role` from the person.
pub fn revoke(data: &Path, site: &Backend, who: &str, role: &str) -> Result<Change, ServeError> {
    runtime()?.block_on(change(data, site, who, role, false))
}

/// Deletes the person and their sessions. Rows they wrote keep the id, which then names no one.
pub fn forget(data: &Path, who: &str) -> Result<(), ServeError> {
    runtime()?.block_on(async {
        let pool = open(data).await?;
        let outcome = async {
            let id = resolve(&entries(&pool).await?, who)?;
            // The sessions go with the person (the table's own cascade, with foreign keys on); they are also named here so a file made
            // without the cascade can't keep one.
            sqlx::query("DELETE FROM _webcraft_sessions WHERE person = ?1").bind(&id).execute(&pool).await.map_err(|e| failed(&e))?;
            sqlx::query("DELETE FROM _webcraft_people WHERE id = ?1").bind(&id).execute(&pool).await.map_err(|e| failed(&e))?;
            Ok(())
        }
        .await;
        pool.close().await;
        outcome
    })
}

/// What [`code`] makes: a code for one name (`people add`) or for anyone (`people invite`).
pub enum CodeFor<'a> {
    Name(&'a str),
    Anyone,
}

/// Makes a code that lets someone make a local account (WC-25d, `docs/design.md` §21.3), and gives it to show once. It works once and
/// ends after 7 days; only its SHA-256 is kept. `sign_up` is the site's local provider's setting, `None` when it has none. The
/// account made with a code for a name is given `roles` at sign-up; each must be one of the site's, and one that isn't, or two that it keeps apart, are refused here.
pub fn code(
    data: &Path,
    sign_up: Option<webcraft_model::SignUp>,
    site: &Backend,
    roles: &[String],
    wanted: CodeFor<'_>,
) -> Result<String, ServeError> {
    use webcraft_model::SignUp;
    let Some(sign_up) = sign_up else {
        return Err(ServeError::new("this site has no local accounts: add a provider of the local kind first"));
    };
    for role in roles {
        check_role(&site.roles, role)?;
    }
    apart_ok(site, roles)?;
    if !roles.is_empty() && !matches!(wanted, CodeFor::Name(_)) {
        return Err(ServeError::new("roles go with a code for one name: use `people add <name> --role <role>`"));
    }
    let name = match wanted {
        CodeFor::Name(raw) => Some(crate::local::normal_name(raw).ok_or_else(|| ServeError::new("a name is 3 to 32 of a to z, 0 to 9, _ and -"))?),
        CodeFor::Anyone if sign_up == SignUp::Invite => None,
        CodeFor::Anyone if sign_up == SignUp::Open => {
            return Err(ServeError::new(
                "anyone can make an account on this site, so it needs no invite: use `people add <name>` to keep a name for someone",
            ));
        }
        CodeFor::Anyone => return Err(ServeError::new("sign-up on this site is closed: make a code for one name with `people add <name>`")),
    };
    runtime()?.block_on(async {
        let pool = open(data).await?;
        let outcome = async {
            people::create_tables(&pool).await.map_err(|e| failed(&e))?;
            if let Some(n) = &name {
                let taken =
                    sqlx::query("SELECT 1 FROM _webcraft_local WHERE name = ?1").bind(n).fetch_optional(&pool).await.map_err(|e| failed(&e))?;
                if taken.is_some() {
                    return Err(ServeError::new("that name already has an account"));
                }
            }
            crate::local::invite_add(&pool, name.as_deref(), roles, chrono::Utc::now().timestamp()).await.map_err(fail)
        }
        .await;
        pool.close().await;
        outcome
    })
}

/// A message that gave up, as the operator sees it: never its `data`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeadMessage {
    pub id: String,
    /// The service whose outbox holds it.
    pub service: String,
    /// The message's name.
    pub message: String,
    pub attempts: u32,
    pub reason: String,
}

/// Each service's folder that has a database, with the service's id. An error when none has.
fn service_dirs(site: &webcraft_model::Site, data: &Path) -> Result<Vec<(String, PathBuf)>, ServeError> {
    let found: Vec<(String, PathBuf)> = store::service_ids(&site.backend)
        .into_iter()
        .map(|id| {
            let dir = store::db_dir(&site.backend, data, &id);
            (id, dir)
        })
        .filter(|(_, dir)| dir.join(DB_FILE).is_file())
        .collect();
    if found.is_empty() {
        return Err(ServeError::new(format!(
            "there is no {DB_FILE} in {}: it is made when the site is first served with this --data",
            data.display()
        )));
    }
    Ok(found)
}

/// Whether the file has an outbox yet (it has once a site with messages, or with services, has been served on it).
async fn has_outbox(pool: &SqlitePool) -> Result<bool, ServeError> {
    let row = sqlx::query("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = '_webcraft_outbox_events'")
        .fetch_optional(pool)
        .await
        .map_err(|e| failed(&e))?;
    Ok(row.is_some())
}

async fn dead_in(site: &webcraft_model::Site, data: &Path) -> Result<Vec<DeadMessage>, ServeError> {
    let mut out = Vec::new();
    for (service, dir) in service_dirs(site, data)? {
        let pool = open(&dir).await?;
        let got = async {
            if !has_outbox(&pool).await? {
                return Ok(Vec::new());
            }
            // Never `data`: the columns are named.
            let rows = sqlx::query(
                "SELECT id, message, attempts, dead_reason FROM _webcraft_outbox_events WHERE dead_reason IS NOT NULL ORDER BY created, rowid",
            )
            .fetch_all(&pool)
            .await
            .map_err(|e| failed(&e))?;
            let mut found = Vec::new();
            for row in rows {
                let attempts: i64 = row.try_get(2).map_err(|e| failed(&e))?;
                let reason: String = row.try_get(3).map_err(|e| failed(&e))?;
                let message: String = row.try_get(1).map_err(|e| failed(&e))?;
                found.push(DeadMessage {
                    id: row.try_get(0).map_err(|e| failed(&e))?,
                    service: service.clone(),
                    message: crate::messages::plain(&message, 64),
                    attempts: u32::try_from(attempts).unwrap_or(u32::MAX),
                    reason: crate::messages::plain(&reason, 200),
                });
            }
            Ok::<_, ServeError>(found)
        }
        .await;
        pool.close().await;
        out.extend(got?);
    }
    Ok(out)
}

/// The messages that gave up, oldest first, in every service. Their `data` is not read.
pub fn dead_messages(site: &webcraft_model::Site, data: &Path) -> Result<Vec<DeadMessage>, ServeError> {
    runtime()?.block_on(dead_in(site, data))
}

/// The dead message `who` names: a whole id as [`dead_messages`] printed it, or at least [`MIN_PREFIX`] characters that start one id.
fn resolve_message<'a>(all: &'a [DeadMessage], who: &str) -> Result<&'a DeadMessage, ServeError> {
    if who.chars().count() < MIN_PREFIX {
        return Err(ServeError::new(format!(
            "give a message's id as `messages list` prints it, or at least the first {MIN_PREFIX} characters of it"
        )));
    }
    let mut found = all.iter().filter(|m| m.id.starts_with(who));
    match (found.next(), found.next()) {
        (Some(m), None) => Ok(m),
        (None, _) => Err(ServeError::new("there is no such dead message: use an id that `messages list` printed")),
        (Some(_), Some(_)) => Err(ServeError::new("that is the start of more than one message's id: give more of it")),
    }
}

/// Changes the one dead message `who` names, in the outbox it is in: `retry` puts it back to be delivered (a fresh 7 days, no
/// attempts), else it is deleted. `now` is seconds since 1970.
async fn change_message(site: &webcraft_model::Site, data: &Path, who: &str, retry: bool, now: i64) -> Result<(), ServeError> {
    let all = dead_in(site, data).await?;
    let message = resolve_message(&all, who)?;
    let dir = store::db_dir(&site.backend, data, &message.service);
    let pool = open(&dir).await?;
    let done = async {
        let done = if retry {
            sqlx::query(
                "UPDATE _webcraft_outbox_events SET dead_reason = NULL, attempts = 0, created = ?2, next_try = ?2 WHERE id = ?1 AND dead_reason IS NOT NULL",
            )
            .bind(&message.id)
            .bind(now)
            .execute(&pool)
            .await
        } else {
            sqlx::query("DELETE FROM _webcraft_outbox_events WHERE id = ?1 AND dead_reason IS NOT NULL").bind(&message.id).execute(&pool).await
        }
        .map_err(|e| failed(&e))?;
        if done.rows_affected() == 1 { Ok(()) } else { Err(ServeError::new("that message isn't dead any more: nothing was changed")) }
    }
    .await;
    pool.close().await;
    done
}

/// Puts the dead message `who` back to be delivered, with a fresh 7 days and no attempts; the running server takes it at its next look.
pub fn retry_message(site: &webcraft_model::Site, data: &Path, who: &str, now: i64) -> Result<(), ServeError> {
    runtime()?.block_on(change_message(site, data, who, true, now))
}

/// Deletes the dead message `who` names. Only a dead message can be dropped here.
pub fn drop_message(site: &webcraft_model::Site, data: &Path, who: &str) -> Result<(), ServeError> {
    runtime()?.block_on(change_message(site, data, who, false, 0))
}

/// What [`sealed_values`] found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sealed {
    /// Newest first: each row's id and its sealed value.
    pub values: Vec<(String, String)>,
    /// Rows older than the last one read that hold a value too: what another parcel can carry, from `before` the last id given.
    pub left: usize,
    /// Rows read whose value isn't a sealed message, or whose id can't name a file: counted, never given.
    pub skipped: usize,
}

/// The most rows [`sealed_values`] reads in one call, given or skipped, so a table of rows that are all skipped can't keep it reading.
const MOST_READ: usize = 50_000;

/// Up to `limit` sealed values of the sealed field `field` of `collection` (WC-37c), newest first (the last stored first: the order of the
/// rows, and messages between services aren't ordered, so a tip sent a moment after another may be stored before it), from the database of the service that owns
/// it; with `before`, only rows older than the row of that id, so every tip can go in some parcel. Refused for a field that isn't there or
/// whose kind isn't sealed, so no readable field can be put on a stick this way. A value goes only when it is a sealed message by its packets
/// ([`webcraft_seal::is_sealed_message`]) under an id that can name a file; a row that isn't is skipped and doesn't take a place.
pub fn sealed_values(
    site: &webcraft_model::Site,
    data: &Path,
    collection: &str,
    field: &str,
    limit: usize,
    before: Option<&str>,
) -> Result<Sealed, ServeError> {
    let Some(c) = site.backend.collection(collection) else {
        return Err(ServeError::new(format!("the site has no collection {collection:?}")));
    };
    match c.field(field).map(|f| &f.kind) {
        Some(webcraft_model::FieldKind::Sealed) => {}
        Some(webcraft_model::FieldKind::SealedPicture) => {
            return Err(ServeError::new(format!(
                "{collection}.{field} is a sealed picture, which a parcel doesn't carry: save its file from the page that shows it"
            )));
        }
        Some(_) => return Err(ServeError::new(format!("{collection}.{field} isn't sealed: only a sealed field's values can go on a stick"))),
        None => return Err(ServeError::new(format!("the collection {collection:?} has no field {field:?}"))),
    }
    let service = site.backend.service_of_collection(collection).ok_or_else(|| ServeError::new(format!("no service owns {collection:?}")))?;
    let dir = store::db_dir(&site.backend, data, service);
    webcraft_model::name_ok("collection name", collection).map_err(ServeError::new)?;
    webcraft_model::name_ok("field name", field).map_err(ServeError::new)?;
    // Both names passed the model's own check (`[a-z][a-z0-9_]*`) and are quoted, and every value is a bind: the audit `AssertSqlSafe` asks for.
    let page =
        format!("SELECT rowid, \"id\", \"{field}\" FROM \"{collection}\" WHERE \"{field}\" IS NOT NULL AND rowid < ?1 ORDER BY rowid DESC LIMIT 500");
    let count = format!("SELECT COUNT(*) FROM \"{collection}\" WHERE \"{field}\" IS NOT NULL AND rowid < ?1");
    let start = format!("SELECT rowid FROM \"{collection}\" WHERE \"id\" = ?1");
    let wanted = limit.clamp(1, 10_000);
    runtime()?.block_on(async {
        let pool = open(&dir).await?;
        let found = async {
            let mut cursor = match before {
                None => i64::MAX,
                Some(id) => sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(start.clone()))
                    .bind(id)
                    .fetch_optional(&pool)
                    .await
                    .map_err(|e| failed(&e))?
                    .ok_or_else(|| ServeError::new(format!("{collection} has no row {id:?} to start before")))?,
            };
            let (mut values, mut skipped, mut read) = (Vec::new(), 0, 0);
            'pages: while values.len() < wanted && read < MOST_READ {
                let rows = sqlx::query(sqlx::AssertSqlSafe(page.clone())).bind(cursor).fetch_all(&pool).await.map_err(|e| failed(&e))?;
                if rows.is_empty() {
                    break;
                }
                for row in &rows {
                    cursor = row.try_get(0).map_err(|e| failed(&e))?;
                    read += 1;
                    let id: Option<String> = row.try_get(1).ok();
                    let value: Option<String> = row.try_get(2).ok();
                    match (id, value) {
                        (Some(id), Some(value))
                            if webcraft_model::tip_id_ok(&id) && webcraft_model::sealed_ok(&value) && webcraft_seal::is_sealed_message(&value) =>
                        {
                            values.push((id, value))
                        }
                        _ => skipped += 1,
                    }
                    if values.len() == wanted || read == MOST_READ {
                        break 'pages;
                    }
                }
            }
            let left: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(count.clone())).bind(cursor).fetch_one(&pool).await.map_err(|e| failed(&e))?;
            Ok(Sealed { values, left: usize::try_from(left).unwrap_or(0), skipped })
        }
        .await;
        pool.close().await;
        found
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str) -> Entry {
        Entry { id: id.to_owned(), name: None, provider: String::new(), roles: Vec::new() }
    }

    #[test]
    fn an_id_is_whole_or_a_prefix_that_names_one_person() {
        let all = [entry("abcdefgh1111"), entry("abcdefgh2222"), entry("zyxwvuts3333")];
        assert_eq!(resolve(&all, "zyxwvuts").ok().as_deref(), Some("zyxwvuts3333"));
        assert_eq!(resolve(&all, "abcdefgh1111").ok().as_deref(), Some("abcdefgh1111"));
        assert!(resolve(&all, "abcdefgh").is_err(), "two people start with it");
        assert!(resolve(&all, "zyxwvut").is_err(), "too short");
        assert!(resolve(&all, "nobodyatall").is_err());
    }
}
