//! Local accounts (WC-25d, `docs/design.md` §21.3): a name and a password kept by the site itself, for a site that can't send
//! readers to another origin to sign in (the onion profile, §21.1). Every page is a plain form with no script, under
//! `/_webcraft/auth/local/`: `sign-in`, `sign-up`, `recover` and `password`.
//!
//! - **Hashing** is Argon2id at OWASP's parameters ([`M_COST`] KiB, [`T_COST`] passes, one lane), at most [`HASHING`] at once, each
//!   on a blocking thread. A hash with other parameters is rehashed at the next good sign-in.
//! - **Names don't leak through time.** A sign-in for a name that doesn't exist still runs one hash against a fixed dummy, and the
//!   answer is the same sentence either way.
//! - **Guessing is slowed, never locked.** After [`FREE_TRIES`] failures for one name, each further try for it waits, from one second
//!   doubling to [`MAX_WAIT`]; the wait is in memory only, and a good sign-in clears it. Locking would let anyone lock out anyone.
//! - **Recovery without email:** a code of 120 random bits, shown once, kept as its SHA-256 (it can't be guessed, so it needs no slow
//!   hash). Using it sets a new password, ends every session and gives a new code.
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
use sha2::{Digest, Sha256};
use sqlx::Row;
use subtle::ConstantTimeEq;
use tokio::sync::Semaphore;
use unicode_normalization::UnicodeNormalization;
use webcraft_export::accounts::{self, Sent, Wrong};
use webcraft_export::served::Block;
use webcraft_model::{LOCAL_ISSUER, Provider, ProviderKind, ServedPart, SignUp};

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
/// How long a sign-up form that was sent is remembered, for a button that is pressed twice.
const MADE_FOR: Duration = Duration::from_secs(60);
/// Crockford's base32 alphabet, for codes people copy by hand.
const CROCKFORD: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// Everything local accounts need, made at start.
pub struct Local {
    pub id: String,
    pub label: String,
    pub sign_up: SignUp,
    hashing: Semaphore,
    /// A hash of nothing anyone knows, verified against when a name doesn't exist, so that answer takes as long as any other.
    dummy: String,
    fails: Mutex<HashMap<String, Fails>>,
    /// The account that each sign-up form of the last minute makes, by the hash of the form's token: a button pressed twice sends the form twice,
    /// and the browser shows the second answer.
    made: Mutex<HashMap<String, (Instant, String)>>,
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
    Ok(out)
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
        let mut nothing = [0u8; 32];
        getrandom::fill(&mut nothing).map_err(|_| LocalFault("no random bytes"))?;
        let dummy = hash_blocking(&URL_SAFE_NO_PAD.encode(nothing))?;
        Ok(Some(Self {
            id: p.id.clone(),
            label: p.label.clone(),
            sign_up,
            hashing: Semaphore::new(HASHING),
            dummy,
            fails: Mutex::new(HashMap::new()),
            made: Mutex::new(HashMap::new()),
            limits: limits.clone(),
            sign_ins: AtomicU64::new(0),
            sign_ups: AtomicU64::new(0),
            failures: AtomicU64::new(0),
            recoveries: AtomicU64::new(0),
        }))
    }

    async fn hash(&self, password: String) -> Result<String, LocalFault> {
        let _permit = self.hashing.acquire().await.map_err(|_| LocalFault("hashing stopped"))?;
        tokio::task::spawn_blocking(move || hash_blocking(&password)).await.map_err(|_| LocalFault("hashing failed"))?
    }

    async fn verify(&self, password: String, stored: Option<String>) -> (bool, bool) {
        let Ok(_permit) = self.hashing.acquire().await else { return (false, false) };
        let real = stored.is_some();
        let against = stored.unwrap_or_else(|| self.dummy.clone());
        let (ok, rehash) = tokio::task::spawn_blocking(move || verify_blocking(&password, &against)).await.unwrap_or((false, false));
        (ok && real, rehash && real)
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
        let entry = fails.entry(name.to_owned()).or_insert(Fails { count: 0, until: None, last: now });
        entry.count = entry.count.saturating_add(1);
        entry.last = now;
        if entry.count >= FREE_TRIES {
            let doubling = (entry.count - FREE_TRIES).min(20);
            let wait = Duration::from_secs(1u64 << doubling).min(MAX_WAIT);
            entry.until = Some(now + wait);
        }
        true
    }

    fn failed(&self) {
        self.failures.fetch_add(1, Ordering::Relaxed);
    }

    fn succeeded(&self, name: &str) {
        if let Ok(mut fails) = self.fails.lock() {
            fails.remove(name);
        }
    }

    /// The `sub` of the account that the form with this token makes: this one, unless the same form was just sent with another.
    fn making(&self, token: &str, sub: String, now: Instant) -> String {
        let Ok(mut made) = self.made.lock() else { return sub };
        made.retain(|_, (at, _)| now.saturating_duration_since(*at) < MADE_FOR);
        made.entry(people::hash_token(token)).or_insert((now, sub)).1.clone()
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
    /// Made; holds the roles the code that was spent gave the account (none for an open sign-up).
    Done(Vec<String>),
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
/// are, and a name that turns out to be taken undoes that, so the code isn't spent.
async fn account_make(db: &Db, name: &str, code: Option<&str>, need_named: bool, new: &NewAccount, now: i64) -> Result<Made, DbFault> {
    let mut tx = db.pool().begin().await.map_err(|e| fault(&e))?;
    let mut roles = Vec::new();
    if let Some(code) = code {
        let sql = format!("DELETE FROM _webcraft_invites WHERE {} RETURNING roles", code_of(need_named));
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
    tx.commit().await.map_err(|e| fault(&e))?;
    Ok(Made::Done(roles))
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

/// The title of a plain page.
fn title(which: &str) -> &'static str {
    match which {
        "sign-in" => "Sign in",
        "sign-up" => "Make an account",
        "recover" => "Get your account back",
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
        let sent = Sent { token: &token.value, next: &self.next, page, typed: Some(&self.fields), sign_up: self.local.sign_up, leads: &leads };
        let blocks = match self.which {
            "sign-in" => parts::sign_in(self.auth, &sent, note),
            "sign-up" => accounts::sign_up(&sent, note, wrong),
            "recover" => accounts::recover(&sent, note, wrong),
            _ => accounts::password(&sent, note, wrong),
        };
        self.show(status, title(self.which), blocks, Some(token)).await
    }

    /// What was asked is done.
    async fn done(&self, title: &str, blocks: Vec<Block>) -> Response {
        self.show(StatusCode::OK, title, blocks, None).await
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
    async fn start_session(&self, person: &str, name: &str, sub: &str, anyway: bool, answer: impl Future<Output = Response>) -> Response {
        let now = Utc::now().timestamp();
        let session = crate::auth::random_token().ok();
        let saved = async {
            let session = session.as_deref().ok_or(DbFault::Other)?;
            people::person_upsert(self.db, person, LOCAL_ISSUER, sub, Some(name), &self.local.id, now).await?;
            people::session_create(self.db, &people::hash_token(session), person, &self.local.id, now).await?;
            if let Some(before) = self.auth.session_token(self.headers) {
                people::session_delete(self.db, &people::hash_token(&before)).await?;
            }
            Ok::<_, DbFault>(session)
        }
        .await;
        if saved.is_err() {
            self.st.log("local accounts: the database couldn't keep a session");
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
    if !matches!(rest, "sign-in" | "sign-up" | "recover" | "password") {
        return not_found();
    }
    if method == Method::GET || method == Method::HEAD {
        let Some(token) = Token::of(auth, &headers) else { return busy() };
        let next = if rest == "password" { "/" } else { &next_q };
        let leads = leads(st, next);
        let sent = Sent { token: &token.value, next, page: None, typed: None, sign_up: local.sign_up, leads: &leads };
        let blocks = match rest {
            "sign-in" => parts::sign_in(auth, &sent, None),
            "sign-up" => accounts::sign_up(&sent, None, &[]),
            "recover" => accounts::recover(&sent, None, &[]),
            _ if signed_in_local(st, auth, &headers).await.is_none() => return sign_in_first(st),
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
        _ => change_password(&ask).await,
    }
}

fn sign_in_first(st: &AppState) -> Response {
    redirect(&crate::auth::sign_in_address(st, &format!("{PREFIX}local/password")))
}

fn not_found() -> Response {
    crate::app::error(false, StatusCode::NOT_FOUND, "Not found", None, "There is nothing at this address.")
}

/// The person signed in with this site's local account, when there is one.
async fn signed_in_local(st: &AppState, auth: &Auth, headers: &HeaderMap) -> Option<(people::Person, String)> {
    let token = auth.session_token(headers)?;
    let person = auth.person(st, headers).await.ok().flatten()?;
    Some((person, token))
}

const RETYPE: &str = "Type the password again: it is never kept on a page.";
const NO_MATCH: &str = "That name and password don't match. Check the name, and type the password again.";
const WAIT: &str = "Too many tries for that name. Wait a little before trying again.";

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
    let (true, Some(acct)) = (ok, found) else {
        local.failed();
        return ask.again(StatusCode::UNAUTHORIZED, Some(NO_MATCH), &[]).await;
    };
    local.succeeded(&name);
    if rehash && let Ok(new_hash) = local.hash(password).await {
        let _ = change(db, &acct, Some(&new_hash), None, End::None).await;
    }
    local.sign_ins.fetch_add(1, Ordering::Relaxed);
    let person = people::person_id(LOCAL_ISSUER, &acct.sub);
    ask.start_session(&person, &acct.name, &acct.sub, false, async { redirect(&ask.next) }).await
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
    let (Ok(recovery_code), Ok(sub)) = (new_code(), crate::auth::random_token()) else { return busy() };
    let sub = local.making(ask.get("t"), sub, Instant::now());
    let now = Utc::now().timestamp();
    let refuse = |field, why: &str| [(field, why.to_owned()), ("password", RETYPE.to_owned())];
    let named = local.sign_up == SignUp::Closed;
    if let Some(code) = &code {
        match code_is_kept(db, &name, code, named, now).await {
            Ok(true) => {}
            Ok(false) => return made_before(ask, &name, password, &sub, &refuse("code", BAD_CODE)).await,
            Err(_) => return busy(),
        }
    }
    let Ok(hash) = local.hash(password.clone()).await else { return busy() };
    let new = NewAccount { person: people::person_id(LOCAL_ISSUER, &sub), sub, password: hash, recovery_code };
    match account_make(db, &name, code.as_deref(), named, &new, now).await {
        Ok(Made::Done(roles)) => {
            // The roles the code carried, those the site still declares: the person is made here so the roles can be put on them
            // before their first request (the session that follows keeps them).
            let wanted: Vec<String> = roles.into_iter().filter(|r| st.site.backend.roles.contains(r)).collect();
            if !wanted.is_empty() {
                let granted = async {
                    people::person_upsert(db, &new.person, LOCAL_ISSUER, &new.sub, Some(&name), &local.id, now).await?;
                    people::grant_all(db.pool(), &new.person, &wanted, &st.site.backend).await
                };
                if granted.await.is_err() {
                    // The account is there, so its code is shown all the same.
                    st.log("local accounts: the database couldn't keep a new account's roles");
                }
            }
        }
        Ok(Made::Taken) => return made_before(ask, &name, password, &new.sub, &refuse("name", "That name is taken. Choose another.")).await,
        Ok(Made::BadCode) => return made_before(ask, &name, password, &new.sub, &refuse("code", BAD_CODE)).await,
        Err(_) => {
            st.log("local accounts: the database couldn't keep an account");
            return busy();
        }
    }
    local.sign_ups.fetch_add(1, Ordering::Relaxed);
    let shown = ask.done("Your account is made", accounts::code(&st.site.name, &new.recovery_code, &ask.next));
    ask.start_session(&new.person, &name, &new.sub, true, shown).await
}

/// The answer to a sign-up that is refused: `wrong`, unless this very form made the account a moment ago (the button was pressed twice). The browser
/// shows this answer and not the first, so it brings a new recovery code in place of the one that nobody saw.
async fn made_before(ask: &Ask<'_>, name: &str, password: String, sub: &str, wrong: &Wrong) -> Response {
    let Ask { st, local, db, .. } = ask;
    let same = account(db, name).await.ok().flatten().filter(|a| a.sub == sub);
    if let Some(acct) = same
        && local.verify(password, Some(acct.password.clone())).await.0
        && let Ok(code) = new_code()
        && let Some(normal) = normal_code(&code)
        && let Ok(true) = change(db, &acct, None, Some(&hash_code(&normal)), End::None).await
    {
        let shown = ask.done("Your account is made", accounts::code(&st.site.name, &code, &ask.next));
        return ask.start_session(&people::person_id(LOCAL_ISSUER, sub), name, sub, true, shown).await;
    }
    ask.again(StatusCode::BAD_REQUEST, None, wrong).await
}

async fn recover(ask: &Ask<'_>) -> Response {
    let Ask { st, local, db, .. } = ask;
    let no_match = "That name and code don't match. Check both, and type the new password again.";
    let password = match ask.new_password() {
        Ok(p) => p,
        Err(why) => return ask.again(StatusCode::BAD_REQUEST, None, &[why]).await,
    };
    let (Some(name), Some(code)) = (normal_name(ask.get("name")), normal_code(ask.get("code"))) else {
        local.failed();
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
    let (true, Some(acct)) = (matches, found) else {
        local.failed();
        return ask.again(StatusCode::UNAUTHORIZED, Some(no_match), &[]).await;
    };
    let (Ok(hash), Ok(new_code_text)) = (local.hash(password).await, new_code()) else { return busy() };
    let Some(new_normal) = normal_code(&new_code_text) else { return busy() };
    match change(db, &acct, Some(&hash), Some(&hash_code(&new_normal)), End::All).await {
        Ok(true) => local.succeeded(&name),
        // Another request used the code first.
        Ok(false) => return ask.again(StatusCode::UNAUTHORIZED, Some(no_match), &[]).await,
        Err(_) => {
            st.log("local accounts: the database couldn't keep a recovery");
            return busy();
        }
    }
    let person = people::person_id(LOCAL_ISSUER, &acct.sub);
    local.recoveries.fetch_add(1, Ordering::Relaxed);
    let shown = ask.done("Your new password is set", accounts::code(&st.site.name, &new_code_text, &ask.next));
    ask.start_session(&person, &acct.name, &acct.sub, true, shown).await
}

async fn change_password(ask: &Ask<'_>) -> Response {
    let Ask { st, auth, local, db, headers, .. } = ask;
    let Some((person, token)) = signed_in_local(st, auth, headers).await else { return sign_in_first(st) };
    let acct = match account_by_person(db, &person.id).await {
        Ok(Some(a)) => a,
        Ok(None) => {
            return ask.again(StatusCode::BAD_REQUEST, Some("This account signs in somewhere else, so it has no password here."), &[]).await;
        }
        Err(_) => return busy(),
    };
    let password = match ask.new_password() {
        Ok(p) => p,
        Err(why) => return ask.again(StatusCode::BAD_REQUEST, None, &[why]).await,
    };
    if !local.may_try(&acct.name, Instant::now()) {
        return ask.again(StatusCode::UNAUTHORIZED, Some(WAIT), &[]).await;
    }
    let (ok, _) = local.verify(normal_password(ask.get("current")), Some(acct.password.clone())).await;
    let not_now = [("current", "That isn't your password now.".to_owned())];
    if !ok {
        local.failed();
        return ask.again(StatusCode::UNAUTHORIZED, None, &not_now).await;
    }
    local.succeeded(&acct.name);
    let Ok(hash) = local.hash(password).await else { return busy() };
    // Every other session ends; this one stays.
    match change(db, &acct, Some(&hash), None, End::Others(&people::hash_token(&token))).await {
        Ok(true) => {}
        Ok(false) => return ask.again(StatusCode::UNAUTHORIZED, None, &not_now).await,
        Err(_) => {
            st.log("local accounts: the database couldn't keep a password");
            return busy();
        }
    }
    let blocks = vec![
        Block::Say("Every other place you were signed in is signed out.".to_owned()),
        Block::Links(vec![("/".to_owned(), "Back to the site".to_owned())]),
    ];
    ask.done("Your password is changed", blocks).await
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
        assert!(local.may_try("bob", t), "another name isn't slowed");
        local.succeeded("ada");
        assert!(local.may_try("ada", t));
    }

    #[test]
    fn a_form_sent_twice_is_one_account_for_a_minute() {
        let local = Local::new(
            &[Provider { id: "here".into(), kind: ProviderKind::Local { sign_up: SignUp::Open }, label: "Here".into() }],
            &crate::Limits::default(),
        )
        .ok()
        .flatten();
        let Some(local) = local else { return };
        let t = Instant::now();
        assert_eq!(local.making("form", "one".into(), t), "one");
        assert_eq!(local.making("form", "two".into(), t), "one");
        assert_eq!(local.making("another", "two".into(), t), "two");
        assert_eq!(local.making("form", "three".into(), t + MADE_FOR), "three");
        assert_eq!(local.made.lock().map(|m| m.len()).unwrap_or_default(), 1, "and no more is kept");
    }
}
