//! What the operator does to the people of a site, with no server running (WC-24c, `docs/design.md` §20.1): `webcraft-cli people`.
//!
//! It works on the data folder's `site.db` directly. If a server is running on the file, SQLite's busy timeout makes a command wait up
//! to five seconds, and then it says the file is busy. Roles are read at each request, so a grant or a revoke is seen by the next one.
//!
//! **A person is only ever named by an id that [`list`] printed** (a prefix of 8 or more characters that names exactly one person is
//! taken too). Nothing here returns or prints a person's `sub` or the issuer's address, and no sentence echoes what was typed.
//! Every value is a bind and every table name is a constant.

use std::path::Path;
use std::time::Duration;

use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};

use crate::ServeError;
use crate::people;
use crate::store::{DB_FILE, DbFault};

/// The shortest start of an id that is taken for one.
pub const MIN_PREFIX: usize = 8;
/// How long a command waits for a server that holds the file.
const WAIT: Duration = Duration::from_secs(5);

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

fn runtime() -> Result<tokio::runtime::Runtime, ServeError> {
    tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|_| ServeError::new("couldn't start the runtime"))
}

fn fail(fault: DbFault) -> ServeError {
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
    let options = SqliteConnectOptions::new().filename(&file).create_if_missing(false).foreign_keys(true).busy_timeout(WAIT);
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

async fn change(data: &Path, site_roles: &[String], who: &str, role: &str, give: bool) -> Result<Change, ServeError> {
    if !site_roles.iter().any(|r| r == role) {
        let known =
            if site_roles.is_empty() { "this site declares no roles".to_owned() } else { format!("the site's roles are {}", site_roles.join(", ")) };
        return Err(ServeError::new(format!("that isn't one of the site's roles: {known}")));
    }
    let pool = open(data).await?;
    let outcome = async {
        let id = resolve(&entries(&pool).await?, who)?;
        let wanted = role.to_owned();
        let done = people::change_roles(&pool, &id, &|roles| {
            let has = roles.contains(&wanted);
            if give && !has {
                roles.push(wanted.clone());
            } else if !give && has {
                roles.retain(|r| r != &wanted);
            }
            give != has
        })
        .await
        .map_err(fail)?;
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

/// Gives the person `role`, which must be one of `site_roles`.
pub fn grant(data: &Path, site_roles: &[String], who: &str, role: &str) -> Result<Change, ServeError> {
    runtime()?.block_on(change(data, site_roles, who, role, true))
}

/// Takes `role` from the person.
pub fn revoke(data: &Path, site_roles: &[String], who: &str, role: &str) -> Result<Change, ServeError> {
    runtime()?.block_on(change(data, site_roles, who, role, false))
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
