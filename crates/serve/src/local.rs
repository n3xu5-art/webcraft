//! Local accounts (WC-25d, `docs/design.md` §21.3): a name and a password kept by the site itself, for a site that can't send
//! readers to another origin to sign in (the onion profile, §21.1). Every page is a plain form with no script, under
//! `/_webcraft/auth/local/`: `sign-in`, `sign-up`, `recover`, `password` and `recovery-code`.
//!
//! - **Hashing** is Argon2id at OWASP's parameters ([`M_COST`] KiB, [`T_COST`] passes, one lane), at most [`HASHING`] at once, each
//!   on a blocking thread. A hash with other parameters is rehashed at the next good sign-in.
//! - **Names don't leak through time.** A sign-in for a name that doesn't exist still runs one hash against a fixed dummy, and the
//!   answer is the same sentence either way.
//! - **Guessing is slowed, never locked.** After [`FREE_TRIES`] failures for one name, each further try for it waits, from one second
//!   doubling to [`MAX_WAIT`]; the wait is in memory only, and a good sign-in clears it. Locking would let anyone lock out anyone.
//! - **Recovery without email:** a code of 120 random bits, shown once, kept as its SHA-256 (it can't be guessed, so it needs no slow
//!   hash). Using it sets a new password, ends every session and gives a new code. A form sent twice shows the same code ([`Local::derive`]).
//! - **Forms** are same-origin only, and each carries a token that must equal the short-lived sign-in cookie (§20.1's binding), so a
//!   form posted from elsewhere, or a sign-in planted in someone else's browser, fails.
//! - **Nothing typed is logged or echoed:** no password, code, hash, or a name that failed.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::{Algorithm, Argon2, Params, Version};
use axum::body::to_bytes;
use axum::extract::Request;
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::response::Response;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::Utc;
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use sqlx::Row;
use subtle::ConstantTimeEq;
use tokio::sync::Semaphore;
use unicode_normalization::UnicodeNormalization;
use webcraft_export::accounts::{self, Sent, Wrong};
use webcraft_export::served::Block;
use webcraft_model::{Backend, LOCAL_ISSUER, Provider, ProviderKind, ServedPart, SignUp};

use crate::app::AppState;
use crate::auth::{Auth, PREFIX, redirect, safe_next};
use crate::parts::{self, Said, Token, encoded};
use crate::people;
use crate::store::{Db, DbFault, fault};

/// Argon2id's memory, in KiB (19 MiB, OWASP's first choice).
pub const M_COST: u32 = 19 * 1024;
/// Argon2id's passes.
pub const T_COST: u32 = 2;
/// Argon2id's lanes.
pub const P_COST: u32 = 1;
/// The most hashes running at once: each holds [`M_COST`] KiB.
pub const HASHING: usize = 4;
/// The failures for one name before each further try waits.
pub const FREE_TRIES: u32 = 5;
/// The longest wait between tries for one name.
pub const MAX_WAIT: Duration = Duration::from_secs(15 * 60);
/// A name: 3 to 32 of `a-z`, `0-9`, `_` and `-`.
const NAME_MIN: usize = 3;
const NAME_MAX: usize = 32;
/// A password, in characters after NFC.
pub const PASSWORD_MIN: usize = 12;
pub const PASSWORD_MAX: usize = 128;
/// How long an invite code works, in seconds.
pub const INVITE_SECONDS: i64 = 7 * 24 * 60 * 60;
/// Crockford's base32 alphabet, for codes people copy by hand.
const CROCKFORD: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// Everything local accounts need, made at start.
pub struct Local {
    pub id: String,
    pub label: String,
    pub sign_up: SignUp,
    hashing: Arc<Semaphore>,
    /// A hash of nothing anyone knows, verified against when a name doesn't exist, so that answer takes as long as any other.
    dummy: String,
    fails: Mutex<HashMap<String, Fails>>,
    /// Made at start and kept nowhere: what [`Self::derive`] works from.
    key: [u8; 32],
    /// The operator's limits (`sign_in.*`, `requests.fields`).
    limits: crate::Limits,
    pub sign_ins: AtomicU64,
    pub sign_ups: AtomicU64,
    pub failures: AtomicU64,
    pub recoveries: AtomicU64,
}

#[derive(Clone, Copy)]
struct Fails {
    count: u32,
    until: Option<Instant>,
    /// How long that wait is.
    wait: Duration,
    last: Instant,
}

/// Why something couldn't be done, in a few words that name no value.
#[derive(Debug)]
pub struct LocalFault(&'static str);

impl std::fmt::Display for LocalFault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

fn argon() -> Result<Argon2<'static>, LocalFault> {
    let params = Params::new(M_COST, T_COST, P_COST, None).map_err(|_| LocalFault("the hash settings are wrong"))?;
    Ok(Argon2::new(Algorithm::Argon2id, Version::V0x13, params))
}

/// Hashes a password with a fresh salt, as a PHC string. Blocking.
fn hash_blocking(password: &str) -> Result<String, LocalFault> {
    let mut salt = [0u8; 16];
    getrandom::fill(&mut salt).map_err(|_| LocalFault("no random bytes"))?;
    let salt = SaltString::encode_b64(&salt).map_err(|_| LocalFault("the salt couldn't be written"))?;
    Ok(argon()?.hash_password(password.as_bytes(), &salt).map_err(|_| LocalFault("the password couldn't be hashed"))?.to_string())
}

/// Whether `password` matches the PHC string `stored`, and whether `stored` should be hashed again with today's settings. Blocking.
fn verify_blocking(password: &str, stored: &str) -> (bool, bool) {
    let Ok(parsed) = PasswordHash::new(stored) else { return (false, false) };
    let Ok(argon) = argon() else { return (false, false) };
    let ok = argon.verify_password(password.as_bytes(), &parsed).is_ok();
    let old = Params::try_from(&parsed).is_ok_and(|p| p.m_cost() != M_COST || p.t_cost() != T_COST || p.p_cost() != P_COST)
        || parsed.algorithm.as_str() != "argon2id";
    (ok, ok && old)
}

/// A password as it is hashed: NFC, so the same password typed on two keyboards is the same.
pub fn normal_password(raw: &str) -> String {
    raw.nfc().collect()
}

/// Why a password can't be used, or `None`. Only its length: no composition rules and no expiry (NIST SP 800-63B).
pub fn password_problem(password: &str) -> Option<String> {
    let n = password.chars().count();
    if n < PASSWORD_MIN {
        return Some(format!("A password needs at least {PASSWORD_MIN} characters."));
    }
    if n > PASSWORD_MAX {
        return Some(format!("A password can be at most {PASSWORD_MAX} characters."));
    }
    None
}

/// A name as it is kept: lower case. `None` when it isn't 3 to 32 of `a-z`, `0-9`, `_` and `-`.
pub fn normal_name(raw: &str) -> Option<String> {
    let name = raw.trim().to_ascii_lowercase();
    let ok =
        (NAME_MIN..=NAME_MAX).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-');
    ok.then_some(name)
}

/// A new code people copy by hand: 120 random bits as 24 characters of Crockford base32, in groups of four.
pub fn new_code() -> Result<String, LocalFault> {
    let mut bytes = [0u8; 15];
    getrandom::fill(&mut bytes).map_err(|_| LocalFault("no random bytes"))?;
    Ok(code_of_bytes(bytes))
}

fn code_of_bytes(bytes: [u8; 15]) -> String {
    let mut bits: u128 = 0;
    for b in bytes {
        bits = (bits << 8) | u128::from(b);
    }
    let mut out = String::with_capacity(29);
    for i in 0..24 {
        if i > 0 && i % 4 == 0 {
            out.push('-');
        }
        let shift = 5 * (23 - i);
        let index = usize::try_from((bits >> shift) & 0x1f).unwrap_or(0);
        out.push(char::from(CROCKFORD.get(index).copied().unwrap_or(b'0')));
    }
    out
}

/// A typed code as it is compared: upper case, without spaces or dashes, with Crockford's look-alikes read as it reads them (`O` is
/// `0`, `I` and `L` are `1`). `None` when it isn't 24 characters of the alphabet afterwards.
pub fn normal_code(raw: &str) -> Option<String> {
    let mut out = String::with_capacity(24);
    for c in raw.chars() {
        let c = match c.to_ascii_uppercase() {
            ' ' | '-' => continue,
            'O' => '0',
            'I' | 'L' => '1',
            c => c,
        };
        if !c.is_ascii() || !CROCKFORD.contains(&(c as u8)) {
            return None;
        }
        out.push(c);
    }
    (out.len() == 24).then_some(out)
}

/// The SHA-256 of a normal code, as base64url: what is kept in place of a recovery or invite code.
pub fn hash_code(normal: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(normal.as_bytes()))
}

impl Local {
    /// The site's local provider, when it has one, with its dummy hash made.
    pub fn new(site_auth: &[Provider], limits: &crate::Limits) -> Result<Option<Self>, LocalFault> {
        let Some(p) = site_auth.iter().find(|p| p.is_local()) else { return Ok(None) };
        let ProviderKind::Local { sign_up } = p.kind else { return Ok(None) };
        let (mut nothing, mut key) = ([0u8; 32], [0u8; 32]);
        getrandom::fill(&mut nothing).map_err(|_| LocalFault("no random bytes"))?;
        getrandom::fill(&mut key).map_err(|_| LocalFault("no random bytes"))?;
        let dummy = hash_blocking(&URL_SAFE_NO_PAD.encode(nothing))?;
        Ok(Some(Self {
            id: p.id.clone(),
            label: p.label.clone(),
            sign_up,
            hashing: Arc::new(Semaphore::new(HASHING)),
            dummy,
            fails: Mutex::new(HashMap::new()),
            key,
            limits: limits.clone(),
            sign_ins: AtomicU64::new(0),
            sign_ups: AtomicU64::new(0),
            failures: AtomicU64::new(0),
            recoveries: AtomicU64::new(0),
        }))
    }

    /// Runs `work`, which hashes, when there is room. The room is held by the work and not by the request, whose browser may go away before it ends.
    async fn at_work<T: Send + 'static>(&self, work: impl FnOnce() -> T + Send + 'static) -> Result<T, LocalFault> {
        let room = self.hashing.clone().acquire_owned().await.map_err(|_| LocalFault("hashing stopped"))?;
        let run = move || {
            let _room = room;
            work()
        };
        tokio::task::spawn_blocking(run).await.map_err(|_| LocalFault("hashing failed"))
    }

    async fn hash(&self, password: String) -> Result<String, LocalFault> {
        self.at_work(move || hash_blocking(&password)).await?
    }

    async fn verify(&self, password: String, stored: Option<String>) -> (bool, bool) {
        let real = stored.is_some();
        let against = stored.unwrap_or_else(|| self.dummy.clone());
        let (ok, rehash) = self.at_work(move || verify_blocking(&password, &against)).await.unwrap_or((false, false));
        (ok && real, rehash && real)
    }

    /// 32 bytes that nobody without this server's key can work out, and that are the same each time for the same `parts`. A form sent twice (a
    /// button pressed twice) so makes one account and one code: the browser shows the second answer, and it must show what the first one kept.
    /// `parts` hold the form's token, which is random and this browser's alone.
    fn derive(&self, what: &str, parts: &[&str]) -> Result<[u8; 32], LocalFault> {
        let mut mac = Hmac::<Sha256>::new_from_slice(&self.key).map_err(|_| LocalFault("the key is wrong"))?;
        for part in std::iter::once(&what).chain(parts) {
            mac.update(&u64::try_from(part.len()).unwrap_or(u64::MAX).to_be_bytes());
            mac.update(part.as_bytes());
        }
        Ok(mac.finalize().into_bytes().into())
    }

    /// A new code for the account `sub` that the form with `token` asks for now, and the one that it would have got a minute ago: a button pressed
    /// twice may be pressed as a minute ends. No code comes back later than that, since someone may have seen it.
    fn code_now(&self, what: &str, token: &str, sub: &str, now: i64) -> Result<[String; 2], LocalFault> {
        let code = |minute: i64| self.derive_code(what, &[token, sub, &minute.to_string()]);
        Ok([code(now / 60)?, code(now / 60 - 1)?])
    }

    fn derive_code(&self, what: &str, parts: &[&str]) -> Result<String, LocalFault> {
        let mut bytes = [0u8; 15];
        bytes.copy_from_slice(&self.derive(what, parts)?[..15]);
        Ok(code_of_bytes(bytes))
    }

    /// Whether `name` may be tried now. The try is counted as a wrong one under the same lock, before the password is looked at, so that many
    /// tries sent at once are no more than as many sent one after another; [`Self::succeeded`] takes the count away.
    fn may_try(&self, name: &str, now: Instant) -> bool {
        let Ok(mut fails) = self.fails.lock() else { return false };
        if fails.get(name).and_then(|f| f.until).is_some_and(|until| until > now) {
            return false;
        }
        if fails.len() >= crate::Limits::count(self.limits.sign_in_failures_remembered) && !fails.contains_key(name) {
            // Forget whoever has been quiet longest, so the map can't grow without end.
            if let Some(oldest) = fails.iter().min_by_key(|(_, f)| f.last).map(|(k, _)| k.clone()) {
                fails.remove(&oldest);
            }
        }
        let entry = fails.entry(name.to_owned()).or_insert(Fails { count: 0, until: None, wait: Duration::ZERO, last: now });
        entry.count = entry.count.saturating_add(1);
        entry.last = now;
        if entry.count >= FREE_TRIES {
            let doubling = (entry.count - FREE_TRIES).min(20);
            let wait = Duration::from_secs(1u64 << doubling).min(MAX_WAIT);
            (entry.until, entry.wait) = (Some(now + wait), wait);
        }
        true
    }

    /// The try for `name` was wrong. Its wait starts now, when that is known, and not when the try came: a busy server takes a while to say so.
    fn failed(&self, name: &str, now: Instant) {
        self.failures.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut fails) = self.fails.lock()
            && let Some(entry) = fails.get_mut(name)
            && entry.until.is_some()
        {
            entry.until = Some(now + entry.wait);
        }
    }

    fn succeeded(&self, name: &str) {
        if let Ok(mut fails) = self.fails.lock() {
            fails.remove(name);
        }
    }
}

/// An account as kept.
struct Account {
    sub: String,
    name: String,
    password: String,
    recovery: String,
}

async fn account(db: &Db, name: &str) -> Result<Option<Account>, DbFault> {
    let row = sqlx::query("SELECT sub, name, password, recovery FROM _webcraft_local WHERE name = ?1")
        .bind(name)
        .fetch_optional(db.pool())
        .await
        .map_err(|e| fault(&e))?;
    Ok(row.and_then(|r| {
        Some(Account { sub: r.try_get(0).ok()?, name: r.try_get(1).ok()?, password: r.try_get(2).ok()?, recovery: r.try_get(3).ok()? })
    }))
}

async fn account_by_person(db: &Db, person: &str) -> Result<Option<Account>, DbFault> {
    let row = sqlx::query("SELECT sub, name, password, recovery FROM _webcraft_local WHERE person = ?1")
        .bind(person)
        .fetch_optional(db.pool())
        .await
        .map_err(|e| fault(&e))?;
    Ok(row.and_then(|r| {
        Some(Account { sub: r.try_get(0).ok()?, name: r.try_get(1).ok()?, password: r.try_get(2).ok()?, recovery: r.try_get(3).ok()? })
    }))
}

/// Keeps an invite code made by `webcraft-cli people add` (for one `name`) or `invite` (for any), with the `roles` the new account
/// is given at sign-up (none for most). Returns the code to show once.
pub async fn invite_add(pool: &sqlx::SqlitePool, name: Option<&str>, roles: &[String], now: i64) -> Result<String, DbFault> {
    let code = new_code().map_err(|_| DbFault::Other)?;
    let normal = normal_code(&code).ok_or(DbFault::Other)?;
    sqlx::query("DELETE FROM _webcraft_invites WHERE expires <= ?1").bind(now).execute(pool).await.map_err(|e| fault(&e))?;
    let kept_roles = if roles.is_empty() { None } else { Some(serde_json::to_string(roles).map_err(|_| DbFault::Other)?) };
    sqlx::query("INSERT INTO _webcraft_invites (hash, name, expires, roles) VALUES (?1, ?2, ?3, ?4)")
        .bind(hash_code(&normal))
        .bind(name)
        .bind(now + INVITE_SECONDS)
        .bind(kept_roles)
        .execute(pool)
        .await
        .map_err(|e| fault(&e))?;
    Ok(code)
}

/// A fresh account's secrets, made before the transaction that keeps them.
struct NewAccount {
    sub: String,
    person: String,
    password: String,
    recovery_code: String,
}

enum Made {
    Done,
    Taken,
    BadCode,
}

/// The code that this person may make an account with, taken from the kept ones: `?1` is its hash, `?2` now, `?3` the name.
fn code_of(need_named: bool) -> &'static str {
    if need_named { "hash = ?1 AND expires > ?2 AND name = ?3" } else { "hash = ?1 AND expires > ?2 AND (name IS NULL OR name = ?3)" }
}

/// Whether `code` would do, without spending it: asked before the password is hashed, so that nobody without one makes the server work.
async fn code_is_kept(db: &Db, name: &str, code: &str, need_named: bool, now: i64) -> Result<bool, DbFault> {
    let sql = format!("SELECT 1 FROM _webcraft_invites WHERE {}", code_of(need_named));
    let found = sqlx::query(sqlx::AssertSqlSafe(sql)).bind(hash_code(code)).bind(now).bind(name).fetch_optional(db.reader()).await;
    Ok(found.map_err(|e| fault(&e))?.is_some())
}

/// Makes an account in one transaction: a code (when the kind needs one) is taken first, so that nobody without one learns which names there
/// are, and a name that turns out to be taken undoes that, so the code isn't spent. The roles that the code carried, those that `site` still
/// declares, are given in the same transaction.
async fn account_make(db: &Db, name: &str, code: Option<&str>, local: &Local, site: &Backend, new: &NewAccount, now: i64) -> Result<Made, DbFault> {
    let mut tx = db.pool().begin().await.map_err(|e| fault(&e))?;
    let mut roles = Vec::new();
    if let Some(code) = code {
        let sql = format!("DELETE FROM _webcraft_invites WHERE {} RETURNING roles", code_of(local.sign_up == SignUp::Closed));
        let took =
            sqlx::query(sqlx::AssertSqlSafe(sql)).bind(hash_code(code)).bind(now).bind(name).fetch_optional(&mut *tx).await.map_err(|e| fault(&e))?;
        let Some(row) = took else {
            return Ok(Made::BadCode);
        };
        let kept: Option<String> = row.try_get(0).map_err(|e| fault(&e))?;
        roles = kept.and_then(|text| serde_json::from_str::<Vec<String>>(&text).ok()).unwrap_or_default();
    }
    let taken = sqlx::query("SELECT 1 FROM _webcraft_local WHERE name = ?1").bind(name).fetch_optional(&mut *tx).await.map_err(|e| fault(&e))?;
    if taken.is_some() {
        return Ok(Made::Taken);
    }
    let recovery = normal_code(&new.recovery_code).ok_or(DbFault::Other)?;
    sqlx::query("INSERT INTO _webcraft_local (sub, person, name, password, recovery, created) VALUES (?1, ?2, ?3, ?4, ?5, ?6)")
        .bind(&new.sub)
        .bind(&new.person)
        .bind(name)
        .bind(&new.password)
        .bind(hash_code(&recovery))
        .bind(now)
        .execute(&mut *tx)
        .await
        .map_err(|e| fault(&e))?;
    roles.retain(|r| site.roles.contains(r));
    people::person_new(&mut tx, &new.person, LOCAL_ISSUER, &new.sub, name, &site.roles_held(&roles), &local.id, now).await?;
    tx.commit().await.map_err(|e| fault(&e))?;
    Ok(Made::Done)
}

/// Which sessions of a person end with a change.
enum End<'a> {
    None,
    All,
    /// All but the one with this hash.
    Others(&'a str),
}

/// Gives `was` a new `password` and, with the hash of one, a new recovery code, and ends sessions, all or nothing. `false` when the account isn't
/// as `was` any more: another request changed it first, so what this one proved (a code, a password) is no longer true.
async fn change(db: &Db, was: &Account, password: Option<&str>, recovery: Option<&str>, end: End<'_>) -> Result<bool, DbFault> {
    let mut tx = db.pool().begin().await.map_err(|e| fault(&e))?;
    let done = sqlx::query(
        "UPDATE _webcraft_local SET password = COALESCE(?4, password), recovery = COALESCE(?5, recovery) \
         WHERE sub = ?1 AND password = ?2 AND recovery = ?3",
    )
    .bind(&was.sub)
    .bind(&was.password)
    .bind(&was.recovery)
    .bind(password)
    .bind(recovery)
    .execute(&mut *tx)
    .await
    .map_err(|e| fault(&e))?;
    if done.rows_affected() != 1 {
        return Ok(false);
    }
    let keep = match end {
        End::None => return tx.commit().await.map(|()| true).map_err(|e| fault(&e)),
        End::All => None,
        End::Others(hash) => Some(hash),
    };
    people::sessions_end(&mut tx, &people::person_id(LOCAL_ISSUER, &was.sub), keep).await?;
    tx.commit().await.map_err(|e| fault(&e))?;
    Ok(true)
}

// ---- pages ---------------------------------------------------------------------------------------------------------------------

/// Where the links under a form lead: to the site's own page for each part when it has one, else to a plain page of `serve`'s own.
pub fn leads<'a>(st: &'a AppState, next: &'a str) -> impl Fn(&str) -> String + 'a {
    move |to| {
        let own = ServedPart::from_id(to).and_then(|part| st.data.places.address(part, next));
        own.unwrap_or_else(|| format!("{PREFIX}local/{to}?next={}", encoded(next)))
    }
}

/// Whether the form `which` is about the account of someone who is signed in.
fn for_signed_in(which: &str) -> bool {
    ServedPart::from_id(which).is_some_and(|part| !part.is_before_sign_in())
}

/// The title of a plain page.
fn title(which: &str) -> &'static str {
    match which {
        "sign-in" => "Sign in",
        "sign-up" => "Make an account",
        "recover" => "Get your account back",
        "recovery-code" => "A new recovery code",
        _ => "Change your password",
    }
}

fn busy() -> Response {
    crate::app::error(false, StatusCode::SERVICE_UNAVAILABLE, "Try again", None, "This isn't available just now. Please try again in a moment.")
}

// ---- requests ------------------------------------------------------------------------------------------------------------------

/// A form that was sent, with all that an answer to it needs.
struct Ask<'a> {
    st: &'a AppState,
    auth: &'a Auth,
    local: &'a Local,
    db: &'a Db,
    headers: &'a HeaderMap,
    which: &'a str,
    fields: HashMap<String, String>,
    next: String,
}

impl Ask<'_> {
    fn get(&self, field: &str) -> &str {
        self.fields.get(field).map_or("", String::as_str)
    }

    /// The same form again: `note` when no one field is at fault, and what to do about each field that is. It keeps what was typed, but no
    /// password.
    async fn again(&self, status: StatusCode, note: Option<&str>, wrong: &Wrong) -> Response {
        let Some(token) = Token::of(self.auth, self.headers) else { return busy() };
        let page = Some(self.get("page")).filter(|p| !p.is_empty());
        let leads = leads(self.st, &self.next);
        let who = if self.signed_in() { self.auth.person(self.st, self.headers).await.ok().flatten().map(|p| p.name) } else { None };
        let sent = Sent {
            token: &token.value,
            next: &self.next,
            page,
            typed: Some(&self.fields),
            who: who.as_deref(),
            sign_up: self.local.sign_up,
            leads: &leads,
        };
        let blocks = match self.which {
            "sign-in" => parts::sign_in(self.auth, &sent, note),
            "sign-up" => accounts::sign_up(&sent, note, wrong),
            "recover" => accounts::recover(&sent, note, wrong),
            "recovery-code" => accounts::recovery_code(&sent, note, wrong),
            _ => accounts::password(&sent, note, wrong),
        };
        self.show(status, title(self.which), blocks, Some(token)).await
    }

    /// Whether the form is for someone who is signed in.
    fn signed_in(&self) -> bool {
        for_signed_in(self.which)
    }

    /// What was asked is done.
    async fn done(&self, title: &str, blocks: Vec<Block>) -> Response {
        self.show(StatusCode::OK, title, blocks, None).await
    }

    /// [`Self::done`], for someone who stays signed in: the sign-in cookie ends, so the next form has a token of its own.
    async fn finished(&self, title: &str, blocks: Vec<Block>) -> Response {
        let mut r = self.done(title, blocks).await;
        r.headers_mut().append(header::SET_COOKIE, self.auth.signin_cookie_clear());
        r
    }

    async fn show(&self, status: StatusCode, title: &str, blocks: Vec<Block>, token: Option<Token>) -> Response {
        let said = Said { part: ServedPart::from_id(self.which), status, title: title.to_owned(), blocks, token };
        parts::answer(self.st, self.auth, self.headers, self.get("page"), &self.next, said).await
    }

    /// A new password, typed twice, or what is wrong with it.
    fn new_password(&self) -> Result<String, (&'static str, String)> {
        let password = normal_password(self.get("password"));
        if let Some(why) = password_problem(&password) {
            return Err(("password", why));
        }
        if password != normal_password(self.get("again")) {
            return Err(("again", "The two passwords aren't the same. Type both again.".to_owned()));
        }
        Ok(password)
    }

    /// Makes a session for `person` and adds its cookie to `answer`, clearing the sign-in cookie; the session that this browser had ends. With
    /// `anyway`, an answer that shows a code is given even when no session can be kept, since the code is shown once.
    ///
    /// `was` is the account as this request proved it. If its password was changed since, which ended every session, this one ends too: whoever
    /// still knew the old password must not come in behind the change.
    async fn start_session(&self, was: &Account, anyway: bool, answer: impl Future<Output = Response>) -> Response {
        let person = &people::person_id(LOCAL_ISSUER, &was.sub);
        let now = Utc::now().timestamp();
        let session = crate::auth::random_token().ok();
        let saved = async {
            let session = session.as_deref().ok_or(DbFault::Other)?;
            people::person_upsert(self.db, person, LOCAL_ISSUER, &was.sub, Some(&was.name), &self.local.id, now).await?;
            let hash = people::hash_token(session);
            people::session_create(self.db, &hash, person, &self.local.id, now).await?;
            if account(self.db, &was.name).await?.is_none_or(|a| a.sub != was.sub || a.password != was.password) {
                people::session_delete(self.db, &hash).await?;
                return Err(DbFault::Other);
            }
            if let Some(before) = self.auth.session_token(self.headers) {
                people::session_delete(self.db, &people::hash_token(&before)).await?;
            }
            Ok::<_, DbFault>(session)
        }
        .await;
        if saved.is_err() {
            self.st.log("local accounts: a session couldn't be kept, or the password was changed meanwhile");
            if !anyway {
                return busy();
            }
        }
        let mut r = answer.await;
        if let Ok(session) = saved {
            r.headers_mut().append(header::SET_COOKIE, self.auth.session_cookie_value(session));
        }
        r.headers_mut().append(header::SET_COOKIE, self.auth.signin_cookie_clear());
        r
    }
}

/// The local paths: `rest` is what follows `/_webcraft/auth/local/`.
pub async fn handle(st: &Arc<AppState>, auth: &Auth, local: &Local, peer: crate::rate::Peer, req: Request, rest: &str) -> Response {
    let method = req.method().clone();
    let headers = req.headers().clone();
    let query: Vec<(String, String)> = form_urlencoded::parse(req.uri().query().unwrap_or("").as_bytes())
        .take(crate::Limits::count(local.limits.request_fields))
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    let next_q = safe_next(query.iter().find(|(k, _)| k == "next").map(|(_, v)| v.as_str()), &st.limits);
    if !matches!(rest, "sign-in" | "sign-up" | "recover" | "password" | "recovery-code") {
        return not_found();
    }
    if method == Method::GET || method == Method::HEAD {
        let Some(token) = Token::of(auth, &headers) else { return busy() };
        let mut who = None;
        if for_signed_in(rest) {
            let Some((person, _)) = signed_in_local(st, auth, &headers).await else { return sign_in_first(st, rest, &next_q) };
            match keeps(st, &person).await {
                Ok(true) => who = Some(person.name),
                Ok(false) => return elsewhere(st, rest),
                Err(_) => return busy(),
            }
        }
        let leads = leads(st, &next_q);
        let sent = Sent { token: &token.value, next: &next_q, page: None, typed: None, who: who.as_deref(), sign_up: local.sign_up, leads: &leads };
        let blocks = match rest {
            "sign-in" => parts::sign_in(auth, &sent, None),
            "sign-up" => accounts::sign_up(&sent, None, &[]),
            "recover" => accounts::recover(&sent, None, &[]),
            "recovery-code" => accounts::recovery_code(&sent, None, &[]),
            _ => accounts::password(&sent, None, &[]),
        };
        return parts::plain(st, &Said { part: None, status: StatusCode::OK, title: title(rest).to_owned(), blocks, token: Some(token) });
    }
    if method != Method::POST {
        return not_found();
    }
    if !st.limiter.allow(peer, Instant::now()) {
        return crate::app::error(
            false,
            StatusCode::TOO_MANY_REQUESTS,
            "Slow down",
            None,
            "Too many requests from here. Wait a moment and try again.",
        );
    }
    if !auth.same_origin(&headers) {
        return crate::auth::cross_site(false);
    }
    let Ok(bytes) = to_bytes(req.into_body(), crate::Limits::count(local.limits.sign_in_form_bytes)).await else {
        return crate::app::error(false, StatusCode::PAYLOAD_TOO_LARGE, "That is too big", None, "That form is larger than it can be.");
    };
    let fields: HashMap<String, String> = form_urlencoded::parse(&bytes)
        .take(crate::Limits::count(local.limits.request_fields))
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    let Some(db) = st.db.as_ref() else { return busy() };
    let next = safe_next(fields.get("next").map(String::as_str), &st.limits);
    let ask = Ask { st, auth, local, db, headers: &headers, which: rest, fields, next };
    // The form's token must be this browser's sign-in cookie: a form posted from another site, or planted, has neither. An honest one that
    // was open too long comes back to be sent again, with what was typed (WCAG 2.2.1); nothing it asked for was done.
    let token_ok = auth
        .signin_token(&headers)
        .is_some_and(|cookie| bool::from(people::hash_token(&cookie).as_bytes().ct_eq(people::hash_token(ask.get("t")).as_bytes())));
    if !token_ok {
        let note = match rest {
            "sign-up" => {
                "This form was open for a long time, or was sent before. Nothing was done now. If you have made your account, sign in. If not, type \
                 the password and send this again. If this comes back, let this site keep a cookie: it needs one while you sign in."
            }
            _ => {
                "This form was open for a long time, or was sent before. Nothing was done now. Type the password and send it again. If this comes \
                 back, let this site keep a cookie: it needs one while you sign in."
            }
        };
        return ask.again(StatusCode::BAD_REQUEST, Some(note), &[]).await;
    }
    match rest {
        "sign-in" => sign_in(&ask).await,
        "sign-up" => sign_up(&ask).await,
        "recover" => recover(&ask).await,
        "recovery-code" => give_recovery_code(&ask).await,
        _ => change_password(&ask).await,
    }
}

/// To the sign-in, and then back to the form `which`.
fn sign_in_first(st: &AppState, which: &str, next: &str) -> Response {
    redirect(&crate::auth::sign_in_address(st, &leads(st, next)(which)))
}

fn not_found() -> Response {
    crate::app::error(false, StatusCode::NOT_FOUND, "Not found", None, "There is nothing at this address.")
}

/// Whether this site keeps an account with a password for `person`.
pub async fn keeps(st: &AppState, person: &people::Person) -> Result<bool, DbFault> {
    let (Some(db), Some(_)) = (st.db.as_ref(), st.auth.as_ref().and_then(|a| a.local.as_ref())) else { return Ok(false) };
    Ok(account_by_person(db, &person.id).await?.is_some())
}

/// The answer to someone who signed in with another provider and asks for a form about a password: no form, so that they don't type the password
/// of that provider here.
fn elsewhere(st: &AppState, which: &str) -> Response {
    let blocks = vec![Block::Say(accounts::ELSEWHERE.to_owned()), Block::Links(vec![("/".to_owned(), "Back to the site".to_owned())])];
    parts::plain(st, &Said { part: None, status: StatusCode::OK, title: title(which).to_owned(), blocks, token: None })
}

/// The person who is signed in, whoever says who they are.
async fn signed_in_local(st: &AppState, auth: &Auth, headers: &HeaderMap) -> Option<(people::Person, String)> {
    let token = auth.session_token(headers)?;
    let person = auth.person(st, headers).await.ok().flatten()?;
    Some((person, token))
}

const RETYPE: &str = "Type the password again: it is never kept on a page.";
const NO_MATCH: &str = "That name and password don't match. Check the name, and type the password again.";
const WAIT: &str = "Too many wrong tries. Wait a little before trying again.";

async fn sign_in(ask: &Ask<'_>) -> Response {
    let Ask { local, db, .. } = ask;
    let password = normal_password(ask.get("password"));
    let Some(name) = normal_name(ask.get("name")) else {
        // Not a name anyone could have: still one hash, so this answer takes as long as the others.
        let _ = local.verify(password, None).await;
        local.failures.fetch_add(1, Ordering::Relaxed);
        return ask.again(StatusCode::UNAUTHORIZED, Some(NO_MATCH), &[]).await;
    };
    if !local.may_try(&name, Instant::now()) {
        return ask.again(StatusCode::UNAUTHORIZED, Some(WAIT), &[]).await;
    }
    let found = match account(db, &name).await {
        Ok(a) => a,
        Err(_) => return busy(),
    };
    let (ok, rehash) = local.verify(password.clone(), found.as_ref().map(|a| a.password.clone())).await;
    let (true, Some(mut acct)) = (ok, found) else {
        local.failed(&name, Instant::now());
        return ask.again(StatusCode::UNAUTHORIZED, Some(NO_MATCH), &[]).await;
    };
    local.succeeded(&name);
    if rehash
        && let Ok(new_hash) = local.hash(password).await
        && let Ok(true) = change(db, &acct, Some(&new_hash), None, End::None).await
    {
        acct.password = new_hash;
    }
    local.sign_ins.fetch_add(1, Ordering::Relaxed);
    ask.start_session(&acct, false, async { redirect(&ask.next) }).await
}

async fn sign_up(ask: &Ask<'_>) -> Response {
    let Ask { st, local, db, .. } = ask;
    const BAD_CODE: &str = "That code isn't one this site made for this name, or it was already used, or it is more than 7 days old.";
    // Everything that is wrong is said at once, so nobody sends the form five times to find out.
    let mut wrong: Vec<(&'static str, String)> = Vec::new();
    let name = normal_name(ask.get("name"));
    if name.is_none() {
        wrong.push(("name", "A name is 3 to 32 of a to z, 0 to 9, _ and -.".to_owned()));
    }
    let password = ask.new_password().map_err(|why| wrong.push(why)).ok();
    let mut code = None;
    if local.sign_up != SignUp::Open {
        code = normal_code(ask.get("code"));
        if code.is_none() {
            wrong.push(("code", BAD_CODE.to_owned()));
        }
    }
    let (Some(name), Some(password), true) = (name, password, wrong.is_empty()) else {
        if !wrong.iter().any(|(field, _)| matches!(*field, "password" | "again")) {
            wrong.push(("password", RETYPE.to_owned()));
        }
        return ask.again(StatusCode::BAD_REQUEST, None, &wrong).await;
    };
    let form = [ask.get("t"), &name];
    let (Ok(recovery_code), Ok(sub)) = (local.derive_code("sign-up", &form), local.derive("sub", &form)) else { return busy() };
    let sub = URL_SAFE_NO_PAD.encode(sub);
    let twice = Twice { name: &name, sub: Some(&sub), code: &recovery_code, before: None, title: "Your account is made", also: None };
    let now = Utc::now().timestamp();
    let refuse = |field, why: &str| [(field, why.to_owned()), ("password", RETYPE.to_owned())];
    let named = local.sign_up == SignUp::Closed;
    if let Some(code) = &code {
        match code_is_kept(db, &name, code, named, now).await {
            Ok(true) => {}
            Ok(false) => return refuse_unless_done(ask, twice, password, None, &refuse("code", BAD_CODE)).await,
            Err(_) => return busy(),
        }
    }
    let Ok(hash) = local.hash(password.clone()).await else { return busy() };
    let new = NewAccount { person: people::person_id(LOCAL_ISSUER, &sub), sub: sub.clone(), password: hash, recovery_code: recovery_code.clone() };
    match account_make(db, &name, code.as_deref(), local, &st.site.backend, &new, now).await {
        Ok(Made::Done) => {}
        Ok(Made::Taken) => return refuse_unless_done(ask, twice, password, None, &refuse("name", "That name is taken. Choose another.")).await,
        Ok(Made::BadCode) => return refuse_unless_done(ask, twice, password, None, &refuse("code", BAD_CODE)).await,
        Err(_) => {
            st.log("local accounts: the database couldn't keep an account");
            return busy();
        }
    }
    local.sign_ups.fetch_add(1, Ordering::Relaxed);
    let made = Account { sub: new.sub, name: name.clone(), password: new.password, recovery: String::new() };
    let shown = ask.done(twice.title, twice.blocks(ask));
    ask.start_session(&made, true, shown).await
}

/// Whether `code` is the recovery code of `acct`.
fn is_code_of(acct: &Account, code: &str) -> bool {
    normal_code(code).is_some_and(|c| hash_code(&c) == acct.recovery)
}

/// What a form does, for when it is refused: it may be the second of two, sent by a button that was pressed twice.
struct Twice<'a> {
    name: &'a str,
    /// The account it makes, when it makes one.
    sub: Option<&'a str>,
    /// The recovery code it gives, which is the same for both ([`Local::derive`]).
    code: &'a str,
    /// The one it would have given a minute ago ([`Local::code_now`]).
    before: Option<&'a str>,
    title: &'a str,
    /// What else there is to say about what was done.
    also: Option<&'a str>,
}

impl Twice<'_> {
    fn blocks(&self, ask: &Ask<'_>) -> Vec<Block> {
        let mut out: Vec<_> = self.also.iter().map(|also| Block::Say((*also).to_owned())).collect();
        out.extend(accounts::code(&ask.st.site.name, self.name, self.code, &ask.next));
        out
    }
}

/// The answer to a form that is refused: `note` and `wrong`, unless the same form did its work a moment ago. The browser shows this answer and not
/// the first, so it shows the code again; only to who has the form's token and types the password that it set.
async fn refuse_unless_done(ask: &Ask<'_>, mut twice: Twice<'_>, password: String, note: Option<&str>, wrong: &Wrong) -> Response {
    let Ask { local, db, .. } = ask;
    let same = account(db, twice.name).await.ok().flatten().filter(|a| twice.sub.is_none_or(|sub| sub == a.sub));
    let same = same.filter(|a| {
        let ours = std::iter::once(twice.code).chain(twice.before).find(|code| is_code_of(a, code));
        twice.code = ours.unwrap_or(twice.code);
        ours.is_some()
    });
    if let Some(acct) = same
        && local.verify(password, Some(acct.password.clone())).await.0
    {
        local.succeeded(&acct.name);
        let blocks = twice.blocks(ask);
        if ask.signed_in() {
            return ask.finished(twice.title, blocks).await;
        }
        return ask.start_session(&acct, true, ask.done(twice.title, blocks)).await;
    }
    let status =
        if note.is_some() || wrong.iter().any(|(field, _)| *field == "current") { StatusCode::UNAUTHORIZED } else { StatusCode::BAD_REQUEST };
    ask.again(status, note, wrong).await
}

async fn recover(ask: &Ask<'_>) -> Response {
    let Ask { st, local, db, .. } = ask;
    let no_match = "That name and code don't match. Check both, and type the new password again.";
    let password = match ask.new_password() {
        Ok(p) => p,
        Err(why) => return ask.again(StatusCode::BAD_REQUEST, None, &[why]).await,
    };
    let (Some(name), Some(code)) = (normal_name(ask.get("name")), normal_code(ask.get("code"))) else {
        local.failures.fetch_add(1, Ordering::Relaxed);
        return ask.again(StatusCode::UNAUTHORIZED, Some(no_match), &[]).await;
    };
    // Never made to wait: nobody guesses 120 random bits, and whoever keeps a name waiting with wrong passwords must not close this way too.
    let found = match account(db, &name).await {
        Ok(a) => a,
        Err(_) => return busy(),
    };
    // The kept code's hash is compared in constant time; with no account, a hash of nothing is compared, so both take as long.
    let kept = found.as_ref().map_or_else(|| hash_code(""), |a| a.recovery.clone());
    let matches = bool::from(kept.as_bytes().ct_eq(hash_code(&code).as_bytes())) && found.is_some();
    let Ok(new_code) = local.derive_code("recover", &[ask.get("t"), &name, &code]) else { return busy() };
    let twice = Twice { name: &name, sub: None, code: &new_code, before: None, title: "Your new password is set", also: None };
    let (true, Some(mut acct)) = (matches, found) else {
        local.failures.fetch_add(1, Ordering::Relaxed);
        return refuse_unless_done(ask, twice, password, Some(no_match), &[]).await;
    };
    let (Ok(hash), Some(normal)) = (local.hash(password.clone()).await, normal_code(&new_code)) else { return busy() };
    match change(db, &acct, Some(&hash), Some(&hash_code(&normal)), End::All).await {
        Ok(true) => local.succeeded(&name),
        // Another request used the code first.
        Ok(false) => return refuse_unless_done(ask, twice, password, Some(no_match), &[]).await,
        Err(_) => {
            st.log("local accounts: the database couldn't keep a recovery");
            return busy();
        }
    }
    acct.password = hash;
    local.recoveries.fetch_add(1, Ordering::Relaxed);
    let shown = ask.done(twice.title, twice.blocks(ask));
    ask.start_session(&acct, true, shown).await
}

/// The account of whoever is signed in, with their session's token.
async fn own(ask: &Ask<'_>) -> Result<(Account, String), Box<Response>> {
    let Ask { st, auth, db, headers, .. } = ask;
    let Some((person, token)) = signed_in_local(st, auth, headers).await else { return Err(Box::new(sign_in_first(st, ask.which, &ask.next))) };
    match account_by_person(db, &person.id).await {
        Ok(Some(acct)) => Ok((acct, token)),
        Ok(None) => Err(Box::new(elsewhere(st, ask.which))),
        Err(_) => Err(Box::new(busy())),
    }
}

/// Whether `current` holds the password of `acct`: an open session is not enough to change what opens the account. `None` when the name must wait.
async fn proved(ask: &Ask<'_>, acct: &Account) -> Option<bool> {
    if !ask.local.may_try(&acct.name, Instant::now()) {
        return None;
    }
    let ok = ask.local.verify(normal_password(ask.get("current")), Some(acct.password.clone())).await.0;
    if ok {
        ask.local.succeeded(&acct.name);
    } else {
        ask.local.failed(&acct.name, Instant::now());
    }
    Some(ok)
}

fn not_now() -> (&'static str, String) {
    ("current", "That isn't your password now.".to_owned())
}

/// A new password, and a new recovery code with it: whoever knew the old password could have made themselves one.
async fn change_password(ask: &Ask<'_>) -> Response {
    let Ask { st, local, db, .. } = ask;
    let (acct, token) = match own(ask).await {
        Ok(both) => both,
        Err(answer) => return *answer,
    };
    let also = "Every other place you were signed in is signed out, and your old recovery code no longer works.";
    let Ok([code, before]) = local.code_now("password", ask.get("t"), &acct.sub, Utc::now().timestamp()) else { return busy() };
    let twice =
        Twice { name: &acct.name, sub: Some(&acct.sub), code: &code, before: Some(&before), title: "Your password is changed", also: Some(also) };
    let password = ask.new_password();
    let mut wrong: Vec<_> = password.as_ref().err().cloned().into_iter().collect();
    match (proved(ask, &acct).await, &password) {
        (Some(true), _) => {}
        (Some(false), _) => wrong.insert(0, not_now()),
        (None, Ok(p)) => return refuse_unless_done(ask, twice, p.clone(), Some(WAIT), &[]).await,
        (None, Err(_)) => return ask.again(StatusCode::UNAUTHORIZED, Some(WAIT), &[]).await,
    }
    let password = match password {
        Ok(p) if wrong.is_empty() => p,
        Ok(p) => return refuse_unless_done(ask, twice, p, None, &wrong).await,
        Err(_) => return ask.again(StatusCode::BAD_REQUEST, None, &wrong).await,
    };
    let (Ok(hash), Some(normal)) = (local.hash(password.clone()).await, normal_code(&code)) else { return busy() };
    // Every other session ends; this one stays.
    match change(db, &acct, Some(&hash), Some(&hash_code(&normal)), End::Others(&people::hash_token(&token))).await {
        Ok(true) => {}
        Ok(false) => {
            let note = "Something else about your account was changed at the same moment, so nothing was done now. Send this again.";
            return refuse_unless_done(ask, twice, password, Some(note), &[]).await;
        }
        Err(_) => {
            st.log("local accounts: the database couldn't keep a password");
            return busy();
        }
    }
    ask.finished(twice.title, twice.blocks(ask)).await
}

/// A new recovery code in place of the old one. A form sent twice gives the same code, so whichever answer the browser shows is right.
async fn give_recovery_code(ask: &Ask<'_>) -> Response {
    let Ask { st, local, db, .. } = ask;
    let (acct, _) = match own(ask).await {
        Ok(both) => both,
        Err(answer) => return *answer,
    };
    match proved(ask, &acct).await {
        Some(true) => {}
        Some(false) => return ask.again(StatusCode::UNAUTHORIZED, None, &[not_now()]).await,
        None => return ask.again(StatusCode::UNAUTHORIZED, Some(WAIT), &[]).await,
    }
    let Ok([mut code, before]) = local.code_now("recovery-code", ask.get("t"), &acct.sub, Utc::now().timestamp()) else { return busy() };
    let Some(hash) = normal_code(&code).map(|c| hash_code(&c)) else { return busy() };
    let kept = match change(db, &acct, None, Some(&hash), End::None).await {
        Ok(true) => true,
        // The same form was sent twice at once, and the other one was first.
        Ok(false) => {
            let now = account(db, &acct.name).await.ok().flatten();
            if now.as_ref().is_some_and(|a| is_code_of(a, &before)) {
                code = before;
            }
            now.is_some_and(|a| is_code_of(&a, &code))
        }
        Err(_) => false,
    };
    if !kept {
        st.log("local accounts: a new recovery code couldn't be kept");
        return busy();
    }
    ask.finished("Your new recovery code is made", accounts::code(&st.site.name, &acct.name, &code, &ask.next)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_is_24_crockford_characters_in_groups_and_reads_back() {
        let code = new_code().unwrap_or_default();
        assert_eq!(code.len(), 29, "{code}");
        assert_eq!(code.matches('-').count(), 5);
        let normal = normal_code(&code).unwrap_or_default();
        assert_eq!(normal.len(), 24);
        assert_eq!(normal_code(&code.to_lowercase().replace('-', " ")), Some(normal.clone()));
        assert_ne!(new_code().unwrap_or_default(), code, "two codes differ");
    }

    #[test]
    fn look_alikes_read_as_crockford_reads_them_and_other_letters_are_refused() {
        assert_eq!(normal_code("OOOO-IIII-LLLL-0000-1111-2222"), Some("000011111111000011112222".to_owned()));
        assert_eq!(normal_code("UUUU-0000-0000-0000-0000-0000"), None, "U isn't in the alphabet");
        assert_eq!(normal_code("0000"), None);
        assert_eq!(normal_code("ÄÄÄÄ-0000-0000-0000-0000-0000"), None);
    }

    #[test]
    fn names_are_three_to_32_of_the_plain_characters_in_lower_case() {
        assert_eq!(normal_name("  Ada_L-1 "), Some("ada_l-1".to_owned()));
        for bad in ["ab", &"a".repeat(33), "a b", "ädä", "a.b", "a@b", ""] {
            assert_eq!(normal_name(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_password_is_judged_by_length_alone_after_nfc() {
        assert!(password_problem("short").is_some());
        assert!(password_problem(&"x".repeat(129)).is_some());
        assert!(password_problem("correct horse battery").is_none());
        // "é" as one character and as e plus a combining accent are the same password once normalised.
        assert_eq!(normal_password("caf\u{e9}"), normal_password("cafe\u{301}"));
    }

    #[test]
    fn a_hash_verifies_its_password_and_no_other() {
        let hash = hash_blocking("correct horse battery").unwrap_or_default();
        assert!(hash.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"), "{hash}");
        assert_eq!(verify_blocking("correct horse battery", &hash), (true, false));
        assert_eq!(verify_blocking("wrong horse battery", &hash), (false, false));
        assert_eq!(verify_blocking("anything", "not a hash"), (false, false));
    }

    #[test]
    fn a_hash_with_older_settings_is_marked_for_rehashing() {
        let params = Params::new(8 * 1024, 1, 1, None).ok();
        let salt = SaltString::encode_b64(&[7u8; 16]).ok();
        let old = params
            .zip(salt)
            .and_then(|(p, s)| {
                Argon2::new(Algorithm::Argon2id, Version::V0x13, p).hash_password(b"correct horse battery", &s).ok().map(|h| h.to_string())
            })
            .unwrap_or_default();
        assert_eq!(verify_blocking("correct horse battery", &old), (true, true));
    }

    #[test]
    fn failures_wait_after_five_doubling_and_a_success_clears_them() {
        let local = Local::new(
            &[Provider { id: "here".into(), kind: ProviderKind::Local { sign_up: SignUp::Open }, label: "Here".into() }],
            &crate::Limits::default(),
        )
        .ok()
        .flatten();
        let Some(local) = local else { return };
        let mut t = Instant::now();
        for n in 1..=5 {
            assert!(local.may_try("ada", t), "try {n} doesn't wait");
        }
        // Each wait is twice the one before, and a try during it isn't looked at and doesn't make it longer.
        for wait in [1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 900, 900] {
            let wait = Duration::from_secs(wait);
            assert!(!local.may_try("ada", t) && !local.may_try("ada", t + wait - Duration::from_millis(1)), "{wait:?}");
            t += wait;
            assert!(local.may_try("ada", t), "{wait:?}");
        }
        assert_eq!(MAX_WAIT, Duration::from_secs(900));
        // The answer took ten minutes: the wait is still a whole one.
        t += Duration::from_secs(600);
        local.failed("ada", t);
        assert!(!local.may_try("ada", t + Duration::from_secs(899)) && local.may_try("ada", t + MAX_WAIT));
        assert!(local.may_try("bob", t), "another name isn't slowed");
        local.succeeded("ada");
        assert!(local.may_try("ada", t));
    }

    #[test]
    fn what_a_form_makes_is_the_same_twice_and_nobody_else_s() {
        let make = || {
            let here = Provider { id: "here".into(), kind: ProviderKind::Local { sign_up: SignUp::Open }, label: "Here".into() };
            Local::new(&[here], &crate::Limits::default()).ok().flatten()
        };
        let (Some(one), Some(other)) = (make(), make()) else { return };
        let code = |local: &Local, what: &str, parts: &[&str]| local.derive_code(what, parts).unwrap_or_default();
        let first = code(&one, "sign-up", &["form", "ada"]);
        assert!(normal_code(&first).is_some(), "{first}");
        assert_eq!(first, code(&one, "sign-up", &["form", "ada"]));
        for (what, parts) in
            [("recover", ["form", "ada"]), ("sign-up", ["form", "bea"]), ("sign-up", ["another", "ada"]), ("sign-up", ["forma", "da"])]
        {
            assert_ne!(first, code(&one, what, &parts), "{what} {parts:?}");
        }
        assert_ne!(first, code(&other, "sign-up", &["form", "ada"]), "another server, or this one started again");
        // Asked for again after a minute, it is another code, though the browser kept the token: someone may have seen the first.
        let now = |at| one.code_now("recovery-code", "form", "ada", at).unwrap_or_default();
        assert!(now(600) == now(659) && now(660)[1] == now(659)[0] && now(660)[0] != now(659)[0] && now(720)[1] != now(659)[0]);
    }
}
