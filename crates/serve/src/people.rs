//! What sign-in keeps in `site.db` (WC-24b, `docs/design.md` §20.1): people, sessions and sign-ins in progress, in tables with
//! `_webcraft_` names that `serve` makes itself and the export never has.
//!
//! - `_webcraft_people`: the opaque id (base64url of SHA-256 over the issuer, a NUL byte and `sub`), the issuer, `sub`, the name the
//!   provider gave, the roles as a JSON list of names, and when the row was made. No email, no picture, no token.
//! - `_webcraft_sessions`: the SHA-256 of the session id (never the id), the person, the provider it came from, when it was made and
//!   when it was last used (written at most once a minute). A session ends 30 days after it was made, or 7 days after it was last used.
//! - `_webcraft_pending`: a sign-in that has been started and not finished: the SHA-256 of its state, the provider, the nonce and the
//!   PKCE verifier, and where to go afterwards. Ten minutes, at most 10,000 rows, the oldest dropped first. A state is taken (deleted)
//!   by the one statement that reads it, so it can be used once.
//!
//! - `_webcraft_owner` (WC-24c): an owner named by `serve --owner` who hasn't signed in yet: the provider's id and `sub`. At their first
//!   sign-in they are given every role of the site and the row is deleted. It holds a `sub`, so it is never printed or logged.
//!
//! Roles live only in `_webcraft_people.roles` and are read at each request (a session doesn't carry them), so a grant or a revoke,
//! from `serve --owner` or from `webcraft-cli people` ([`crate::admin`]) on the same file, takes effect on the next request.
//!
//! Everything is looked up by a hash with an equality in SQL; no secret is compared in Rust. Every value is a bind. A failure is a
//! [`DbFault`], a word that names no value.

use std::collections::BTreeMap;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};
use sqlx::{Row, SqlitePool};
use webcraft_model::Backend;

use crate::store::{Db, DbFault, fault};

/// How long a started sign-in can be finished, in seconds.
pub const PENDING_SECONDS: i64 = 10 * 60;
/// The most started sign-ins kept; past it the oldest are dropped.
pub const MAX_PENDING: i64 = 10_000;
/// A session ends this long after it was made, in seconds.
pub const SESSION_SECONDS: i64 = 30 * 24 * 60 * 60;
/// A session ends this long after it was last used, in seconds.
pub const IDLE_SECONDS: i64 = 7 * 24 * 60 * 60;
/// `last_used` is written at most this often per session, in seconds.
const TOUCH_SECONDS: i64 = 60;

const PEOPLE: &str = "CREATE TABLE IF NOT EXISTS _webcraft_people (
    id TEXT PRIMARY KEY NOT NULL,
    issuer TEXT NOT NULL,
    sub TEXT NOT NULL,
    name TEXT,
    roles TEXT NOT NULL DEFAULT '[]',
    created INTEGER NOT NULL,
    provider TEXT NOT NULL DEFAULT '',
    UNIQUE (issuer, sub)
)";
/// A data folder made before WC-24c has no `provider` column.
const PEOPLE_HAS_PROVIDER: &str = "SELECT COUNT(*) FROM pragma_table_info('_webcraft_people') WHERE name = 'provider'";
const PEOPLE_ADD_PROVIDER: &str = "ALTER TABLE _webcraft_people ADD COLUMN provider TEXT NOT NULL DEFAULT ''";
const OWNER: &str = "CREATE TABLE IF NOT EXISTS _webcraft_owner (
    provider TEXT NOT NULL,
    sub TEXT NOT NULL,
    PRIMARY KEY (provider, sub)
)";
const SESSIONS: &str = "CREATE TABLE IF NOT EXISTS _webcraft_sessions (
    hash TEXT PRIMARY KEY NOT NULL,
    person TEXT NOT NULL REFERENCES _webcraft_people (id) ON DELETE CASCADE,
    provider TEXT NOT NULL,
    created INTEGER NOT NULL,
    last_used INTEGER NOT NULL
)";
const SESSIONS_BY_PERSON: &str = "CREATE INDEX IF NOT EXISTS _webcraft_sessions_person ON _webcraft_sessions (person)";
const PENDING: &str = "CREATE TABLE IF NOT EXISTS _webcraft_pending (
    state_hash TEXT PRIMARY KEY NOT NULL,
    browser_hash TEXT NOT NULL,
    provider TEXT NOT NULL,
    nonce TEXT NOT NULL,
    verifier TEXT NOT NULL,
    next TEXT NOT NULL,
    created INTEGER NOT NULL
)";

/// Local accounts (WC-25d, `docs/design.md` §21.3): the random `sub`, the person's opaque id, the name (lower case, unique), the
/// password's Argon2id PHC string and the recovery code's SHA-256. No email.
const LOCAL: &str = "CREATE TABLE IF NOT EXISTS _webcraft_local (
    sub TEXT PRIMARY KEY NOT NULL,
    person TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL UNIQUE,
    password TEXT NOT NULL,
    recovery TEXT NOT NULL,
    created INTEGER NOT NULL
)";
/// Codes that let someone make a local account: their SHA-256, the one name they are for (or none, for any), and when they end.
const INVITES: &str = "CREATE TABLE IF NOT EXISTS _webcraft_invites (
    hash TEXT PRIMARY KEY NOT NULL,
    name TEXT,
    expires INTEGER NOT NULL,
    roles TEXT
)";
/// A table made before invites carried roles has no `roles` column: it is added (a JSON list of the roles the code grants, or none).
const INVITES_HAS_ROLES: &str = "SELECT COUNT(*) FROM pragma_table_info('_webcraft_invites') WHERE name = 'roles'";
const INVITES_ADD_ROLES: &str = "ALTER TABLE _webcraft_invites ADD COLUMN roles TEXT";

/// Makes the sign-in tables, when they aren't there.
pub async fn create_tables(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    for sql in [PEOPLE, SESSIONS, SESSIONS_BY_PERSON, PENDING, OWNER, LOCAL, INVITES] {
        sqlx::query(sql).execute(pool).await?;
    }
    let has: i64 = sqlx::query(PEOPLE_HAS_PROVIDER).fetch_one(pool).await?.try_get(0)?;
    if has == 0 {
        sqlx::query(PEOPLE_ADD_PROVIDER).execute(pool).await?;
    }
    let has: i64 = sqlx::query(INVITES_HAS_ROLES).fetch_one(pool).await?.try_get(0)?;
    if has == 0 {
        sqlx::query(INVITES_ADD_ROLES).execute(pool).await?;
    }
    Ok(())
}

/// The SHA-256 of a token (a session id or a state) as base64url: what is stored in place of the token.
pub fn hash_token(token: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(token.as_bytes()))
}

/// A person's opaque id: base64url of SHA-256 over the issuer, a NUL byte and `sub` (`docs/design.md` §20.1). Flows see this and
/// never `sub`.
pub fn person_id(issuer: &str, sub: &str) -> String {
    let mut hash = Sha256::new();
    hash.update(issuer.as_bytes());
    hash.update([0u8]);
    hash.update(sub.as_bytes());
    URL_SAFE_NO_PAD.encode(hash.finalize())
}

/// Someone who is signed in: what a flow sees of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Person {
    pub id: String,
    /// May be empty.
    pub name: String,
    pub roles: Vec<String>,
}

/// A sign-in that was started and is being finished.
pub struct Pending {
    pub nonce: String,
    pub verifier: String,
    pub next: String,
}

/// A sign-in being started: the hashes of its state and of the browser's cookie, and what the callback will need.
pub struct NewPending<'a> {
    pub state_hash: &'a str,
    pub browser_hash: &'a str,
    pub provider: &'a str,
    pub nonce: &'a str,
    pub verifier: &'a str,
    pub next: &'a str,
}

/// Keeps a started sign-in under the hash of its state, and drops what is past its ten minutes or past the 10,000th newest.
pub async fn pending_add(db: &Db, new: &NewPending<'_>, now: i64) -> Result<(), DbFault> {
    let mut tx = db.pool().begin().await.map_err(|e| fault(&e))?;
    sqlx::query(
        "INSERT INTO _webcraft_pending (state_hash, browser_hash, provider, nonce, verifier, next, created) VALUES (?1, ?7, ?2, ?3, ?4, ?5, ?6)",
    )
    .bind(new.state_hash)
    .bind(new.provider)
    .bind(new.nonce)
    .bind(new.verifier)
    .bind(new.next)
    .bind(now)
    .bind(new.browser_hash)
    .execute(&mut *tx)
    .await
    .map_err(|e| fault(&e))?;
    sqlx::query("DELETE FROM _webcraft_pending WHERE created < ?1").bind(now - PENDING_SECONDS).execute(&mut *tx).await.map_err(|e| fault(&e))?;
    sqlx::query("DELETE FROM _webcraft_pending WHERE rowid <= (SELECT rowid FROM _webcraft_pending ORDER BY rowid DESC LIMIT 1 OFFSET ?1)")
        .bind(MAX_PENDING)
        .execute(&mut *tx)
        .await
        .map_err(|e| fault(&e))?;
    tx.commit().await.map_err(|e| fault(&e))
}

/// Takes the sign-in started with the state whose hash this is: the row is deleted by the same statement that reads it, so a state
/// answers once, and only to the browser whose cookie hashes to `browser_hash`. `None` when there is none, when it was started for another provider, or when it is past its ten minutes (it is
/// gone in every case).
pub async fn pending_take(db: &Db, state_hash: &str, browser_hash: &str, provider: &str, now: i64) -> Result<Option<Pending>, DbFault> {
    let row =
        sqlx::query("DELETE FROM _webcraft_pending WHERE state_hash = ?1 AND browser_hash = ?2 RETURNING provider, nonce, verifier, next, created")
            .bind(state_hash)
            .bind(browser_hash)
            .fetch_optional(db.pool())
            .await
            .map_err(|e| fault(&e))?;
    let Some(row) = row else { return Ok(None) };
    let get = |at: usize| row.try_get::<String, _>(at).map_err(|e| fault(&e));
    let created: i64 = row.try_get(4).map_err(|e| fault(&e))?;
    if get(0)? != provider || now.saturating_sub(created) > PENDING_SECONDS {
        return Ok(None);
    }
    Ok(Some(Pending { nonce: get(1)?, verifier: get(2)?, next: get(3)? }))
}

/// Makes the person if they are new, and takes the name the provider gave when it gave one and the id of the provider they signed in
/// with last. Roles are never touched here.
pub async fn person_upsert(db: &Db, id: &str, issuer: &str, sub: &str, name: Option<&str>, provider: &str, now: i64) -> Result<(), DbFault> {
    sqlx::query(
        "INSERT INTO _webcraft_people (id, issuer, sub, name, roles, created, provider) VALUES (?1, ?2, ?3, ?4, '[]', ?5, ?6) \
         ON CONFLICT (id) DO UPDATE SET name = COALESCE(excluded.name, _webcraft_people.name), provider = excluded.provider",
    )
    .bind(id)
    .bind(issuer)
    .bind(sub)
    .bind(name)
    .bind(now)
    .bind(provider)
    .execute(db.pool())
    .await
    .map_err(|e| fault(&e))?;
    Ok(())
}

/// Keeps a person who is new, with `roles`, in the transaction that makes their account.
#[allow(clippy::too_many_arguments)]
pub async fn person_new(
    tx: &mut sqlx::SqliteConnection,
    id: &str,
    issuer: &str,
    sub: &str,
    name: &str,
    roles: &[String],
    provider: &str,
    now: i64,
) -> Result<(), DbFault> {
    sqlx::query("INSERT INTO _webcraft_people (id, issuer, sub, name, roles, created, provider) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)")
        .bind(id)
        .bind(issuer)
        .bind(sub)
        .bind(name)
        .bind(serde_json::to_string(roles).map_err(|_| DbFault::Other)?)
        .bind(now)
        .bind(provider)
        .execute(tx)
        .await
        .map_err(|e| fault(&e))?;
    Ok(())
}

/// How many times a change of roles is tried again when another writer got in between the read and the write.
const ROLE_TRIES: u32 = 8;

/// Changes the roles of person `id`: reads the list, lets `change` edit it (it says whether it did), and writes it back only if no one
/// else changed it meanwhile (the write names the text it read), trying again if someone did. `None` when there is no such person,
/// `Some(false)` when `change` had nothing to do. This is how `serve --owner` and `webcraft-cli people` can both change a file a
/// server is running on without losing each other's grants.
pub async fn change_roles(pool: &SqlitePool, id: &str, change: &(dyn Fn(&mut Vec<String>) -> bool + Sync)) -> Result<Option<bool>, DbFault> {
    for _ in 0..ROLE_TRIES {
        let Some(row) = sqlx::query("SELECT roles FROM _webcraft_people WHERE id = ?1").bind(id).fetch_optional(pool).await.map_err(|e| fault(&e))?
        else {
            return Ok(None);
        };
        let before: String = row.try_get(0).map_err(|e| fault(&e))?;
        let mut roles = serde_json::from_str::<Vec<String>>(&before).unwrap_or_default();
        if !change(&mut roles) {
            return Ok(Some(false));
        }
        let after = serde_json::to_string(&roles).map_err(|_| DbFault::Other)?;
        let done = sqlx::query("UPDATE _webcraft_people SET roles = ?2 WHERE id = ?1 AND roles = ?3")
            .bind(id)
            .bind(after)
            .bind(before)
            .execute(pool)
            .await
            .map_err(|e| fault(&e))?;
        if done.rows_affected() == 1 {
            return Ok(Some(true));
        }
    }
    Err(DbFault::Busy)
}

/// Gives person `id` every role in `all` (and keeps any they have), but for those that `site` keeps apart from another of them.
pub async fn grant_all(pool: &SqlitePool, id: &str, all: &[String], site: &Backend) -> Result<Option<bool>, DbFault> {
    change_roles(pool, id, &|roles| {
        let before = roles.clone();
        roles.extend(all.iter().filter(|r| !before.contains(r)).cloned());
        *roles = site.roles_held(roles);
        *roles != before
    })
    .await
}

/// Whether person `id` exists.
pub async fn person_exists(pool: &SqlitePool, id: &str) -> Result<bool, DbFault> {
    let row = sqlx::query("SELECT 1 FROM _webcraft_people WHERE id = ?1").bind(id).fetch_optional(pool).await.map_err(|e| fault(&e))?;
    Ok(row.is_some())
}

/// Keeps an owner who hasn't signed in yet.
pub async fn owner_add(pool: &SqlitePool, provider: &str, sub: &str) -> Result<(), DbFault> {
    sqlx::query("INSERT OR IGNORE INTO _webcraft_owner (provider, sub) VALUES (?1, ?2)")
        .bind(provider)
        .bind(sub)
        .execute(pool)
        .await
        .map_err(|e| fault(&e))?;
    Ok(())
}

/// At a sign-in: if this person is a pending owner, gives them every role of the site and forgets the pending row. The roles are
/// given before the row is deleted, so a failure in between leaves the owner pending, not lost.
pub async fn owner_apply(db: &Db, provider: &str, sub: &str, id: &str, site: &Backend) -> Result<(), DbFault> {
    let pending = sqlx::query("SELECT 1 FROM _webcraft_owner WHERE provider = ?1 AND sub = ?2")
        .bind(provider)
        .bind(sub)
        .fetch_optional(db.pool())
        .await
        .map_err(|e| fault(&e))?;
    if pending.is_none() {
        return Ok(());
    }
    grant_all(db.pool(), id, &site.roles, site).await?;
    sqlx::query("DELETE FROM _webcraft_owner WHERE provider = ?1 AND sub = ?2")
        .bind(provider)
        .bind(sub)
        .execute(db.pool())
        .await
        .map_err(|e| fault(&e))?;
    Ok(())
}

/// How many people there are and how many have each role, on the read-only connection. Counts only.
pub async fn people_counts(db: &Db) -> Result<(u64, BTreeMap<String, u64>), DbFault> {
    let total: i64 = sqlx::query("SELECT COUNT(*) FROM _webcraft_people")
        .fetch_one(db.reader())
        .await
        .map_err(|e| fault(&e))?
        .try_get(0)
        .map_err(|e| fault(&e))?;
    let rows = sqlx::query("SELECT j.value, COUNT(*) FROM _webcraft_people p, json_each(p.roles) j GROUP BY j.value")
        .fetch_all(db.reader())
        .await
        .map_err(|e| fault(&e))?;
    let mut roles = BTreeMap::new();
    for row in rows {
        let role: String = row.try_get(0).map_err(|e| fault(&e))?;
        let n: i64 = row.try_get(1).map_err(|e| fault(&e))?;
        roles.insert(role, u64::try_from(n).unwrap_or(0));
    }
    Ok((u64::try_from(total).unwrap_or(0), roles))
}

/// Makes a session for `person`, and drops the sessions that have ended.
///
/// The session `before` that the same browser had ends with it, and past `most` the person's sessions that were used longest ago.
pub async fn session_create(
    db: &Db,
    hash: &str,
    person: &str,
    provider: &str,
    before: Option<&str>,
    most: crate::limits::Most,
    now: i64,
) -> Result<(), DbFault> {
    let mut tx = db.pool().begin().await.map_err(|e| fault(&e))?;
    sqlx::query("DELETE FROM _webcraft_sessions WHERE hash = ?1").bind(before).execute(&mut *tx).await.map_err(|e| fault(&e))?;
    sqlx::query("INSERT INTO _webcraft_sessions (hash, person, provider, created, last_used) VALUES (?1, ?2, ?3, ?4, ?4)")
        .bind(hash)
        .bind(person)
        .bind(provider)
        .bind(now)
        .execute(&mut *tx)
        .await
        .map_err(|e| fault(&e))?;
    sqlx::query("DELETE FROM _webcraft_sessions WHERE created < ?1 OR last_used < ?2")
        .bind(now - SESSION_SECONDS)
        .bind(now - IDLE_SECONDS)
        .execute(&mut *tx)
        .await
        .map_err(|e| fault(&e))?;
    if let Some(most) = most {
        sqlx::query(
            "DELETE FROM _webcraft_sessions WHERE person = ?1 AND hash NOT IN \
             (SELECT hash FROM _webcraft_sessions WHERE person = ?1 ORDER BY hash = ?2 DESC, last_used DESC, created DESC LIMIT ?3)",
        )
        .bind(person)
        .bind(hash)
        .bind(i64::try_from(most).unwrap_or(i64::MAX))
        .execute(&mut *tx)
        .await
        .map_err(|e| fault(&e))?;
    }
    tx.commit().await.map_err(|e| fault(&e))
}

/// The person a session belongs to, or `None` when there is no such session or it has ended (an ended one is deleted). `last_used`
/// is written when it is a minute old.
pub async fn session_lookup(db: &Db, hash: &str, now: i64) -> Result<Option<Person>, DbFault> {
    let row = sqlx::query(
        "SELECT s.created, s.last_used, p.id, p.name, p.roles FROM _webcraft_sessions s JOIN _webcraft_people p ON p.id = s.person WHERE s.hash = ?1",
    )
    .bind(hash)
    .fetch_optional(db.pool())
    .await
    .map_err(|e| fault(&e))?;
    let Some(row) = row else { return Ok(None) };
    let created: i64 = row.try_get(0).map_err(|e| fault(&e))?;
    let last_used: i64 = row.try_get(1).map_err(|e| fault(&e))?;
    if now.saturating_sub(created) > SESSION_SECONDS || now.saturating_sub(last_used) > IDLE_SECONDS {
        session_delete(db, hash).await?;
        return Ok(None);
    }
    if now.saturating_sub(last_used) >= TOUCH_SECONDS {
        sqlx::query("UPDATE _webcraft_sessions SET last_used = ?2 WHERE hash = ?1")
            .bind(hash)
            .bind(now)
            .execute(db.pool())
            .await
            .map_err(|e| fault(&e))?;
    }
    let name: Option<String> = row.try_get(3).map_err(|e| fault(&e))?;
    let roles: String = row.try_get(4).map_err(|e| fault(&e))?;
    Ok(Some(Person {
        id: row.try_get(2).map_err(|e| fault(&e))?,
        name: name.unwrap_or_default(),
        roles: serde_json::from_str::<Vec<String>>(&roles).unwrap_or_default(),
    }))
}

/// Ends a session.
pub async fn session_delete(db: &Db, hash: &str) -> Result<(), DbFault> {
    sqlx::query("DELETE FROM _webcraft_sessions WHERE hash = ?1").bind(hash).execute(db.pool()).await.map_err(|e| fault(&e))?;
    Ok(())
}

/// Ends every session of `person`, except the one whose hash is `keep`, in the transaction of the change that asks for it.
pub async fn sessions_end(tx: &mut sqlx::SqliteConnection, person: &str, keep: Option<&str>) -> Result<(), DbFault> {
    sqlx::query("DELETE FROM _webcraft_sessions WHERE person = ?1 AND hash IS NOT ?2")
        .bind(person)
        .bind(keep)
        .execute(tx)
        .await
        .map_err(|e| fault(&e))?;
    Ok(())
}

/// A session of a person, as the list of them shows it.
pub struct Session {
    pub hash: String,
    pub provider: String,
    pub created: i64,
    pub last_used: i64,
}

/// The most sessions that a list of them holds, whatever the operator's limit is.
const LISTED: i64 = 1000;

/// The sessions of `person` that have not ended: the one with the hash `here` first, then the one last used.
pub async fn sessions_of(db: &Db, person: &str, here: &str, now: i64) -> Result<Vec<Session>, DbFault> {
    let rows = sqlx::query(
        "SELECT hash, provider, created, last_used FROM _webcraft_sessions \
         WHERE person = ?1 AND created >= ?2 AND last_used >= ?3 ORDER BY hash = ?4 DESC, last_used DESC, created DESC, hash LIMIT ?5",
    )
    .bind(person)
    .bind(now - SESSION_SECONDS)
    .bind(now - IDLE_SECONDS)
    .bind(here)
    .bind(LISTED)
    .fetch_all(db.pool())
    .await
    .map_err(|e| fault(&e))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(Session {
            hash: row.try_get(0).map_err(|e| fault(&e))?,
            provider: row.try_get(1).map_err(|e| fault(&e))?,
            created: row.try_get(2).map_err(|e| fault(&e))?,
            last_used: row.try_get(3).map_err(|e| fault(&e))?,
        });
    }
    Ok(out)
}

/// The sessions that have not ended, by provider, on the read-only connection. Counts only.
pub async fn sessions_live(db: &Db, now: i64) -> Result<BTreeMap<String, u64>, DbFault> {
    let rows = sqlx::query("SELECT provider, COUNT(*) FROM _webcraft_sessions WHERE created >= ?1 AND last_used >= ?2 GROUP BY provider")
        .bind(now - SESSION_SECONDS)
        .bind(now - IDLE_SECONDS)
        .fetch_all(db.reader())
        .await
        .map_err(|e| fault(&e))?;
    let mut out = BTreeMap::new();
    for row in rows {
        let provider: String = row.try_get(0).map_err(|e| fault(&e))?;
        let n: i64 = row.try_get(1).map_err(|e| fault(&e))?;
        out.insert(provider, u64::try_from(n).unwrap_or(0));
    }
    Ok(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_person_id_is_43_letters_and_depends_on_both_parts() {
        let id = person_id("https://idp.test", "alice");
        assert_eq!(id.len(), 43);
        assert!(id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'));
        assert_ne!(id, person_id("https://idp.test", "bob"));
        assert_ne!(id, person_id("https://idp2.test", "alice"));
        // The NUL byte keeps ("a", "bc") and ("ab", "c") apart.
        assert_ne!(person_id("a", "bc"), person_id("ab", "c"));
    }

    #[test]
    fn a_hash_is_not_the_token() {
        let token = "abc";
        let hash = hash_token(token);
        assert_ne!(hash, token);
        assert_eq!(hash.len(), 43);
        assert_eq!(hash, hash_token(token));
    }
}
