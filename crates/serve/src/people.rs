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
//! Everything is looked up by a hash with an equality in SQL; no secret is compared in Rust. Every value is a bind. A failure is a
//! [`DbFault`], a word that names no value.

use std::collections::BTreeMap;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};
use sqlx::{Row, SqlitePool};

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
    UNIQUE (issuer, sub)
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

/// Makes the three tables, when they aren't there.
pub async fn create_tables(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    for sql in [PEOPLE, SESSIONS, SESSIONS_BY_PERSON, PENDING] {
        sqlx::query(sql).execute(pool).await?;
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

/// Makes the person if they are new, and takes the name the provider gave when it gave one. Roles are never touched here.
pub async fn person_upsert(db: &Db, id: &str, issuer: &str, sub: &str, name: Option<&str>, now: i64) -> Result<(), DbFault> {
    sqlx::query(
        "INSERT INTO _webcraft_people (id, issuer, sub, name, roles, created) VALUES (?1, ?2, ?3, ?4, '[]', ?5) \
         ON CONFLICT (id) DO UPDATE SET name = COALESCE(excluded.name, _webcraft_people.name)",
    )
    .bind(id)
    .bind(issuer)
    .bind(sub)
    .bind(name)
    .bind(now)
    .execute(db.pool())
    .await
    .map_err(|e| fault(&e))?;
    Ok(())
}

/// Makes a session for `person`, and drops the sessions that have ended.
pub async fn session_create(db: &Db, hash: &str, person: &str, provider: &str, now: i64) -> Result<(), DbFault> {
    let mut tx = db.pool().begin().await.map_err(|e| fault(&e))?;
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
