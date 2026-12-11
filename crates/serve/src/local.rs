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
use axum::body::{Body, to_bytes};
use axum::extract::Request;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::response::Response;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::Utc;
use sha2::{Digest, Sha256};
use sqlx::Row;
use subtle::ConstantTimeEq;
use tokio::sync::Semaphore;
use unicode_normalization::UnicodeNormalization;
use webcraft_model::{LOCAL_ISSUER, Provider, ProviderKind, SignUp};

use crate::app::{AppState, respond};
use crate::auth::{Auth, PREFIX, safe_next};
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
/// The most names whose failures are remembered; past it the oldest are forgotten.
const MAX_REMEMBERED: usize = 10_000;
/// A name: 3 to 32 of `a-z`, `0-9`, `_` and `-`.
const NAME_MIN: usize = 3;
const NAME_MAX: usize = 32;
/// A password, in characters after NFC.
pub const PASSWORD_MIN: usize = 12;
pub const PASSWORD_MAX: usize = 128;
/// How long an invite code works, in seconds.
pub const INVITE_SECONDS: i64 = 7 * 24 * 60 * 60;
/// The largest form body taken.
const MAX_FORM: usize = 8 * 1024;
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
    pub fn new(site_auth: &[Provider]) -> Result<Option<Self>, LocalFault> {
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

    /// How long `name` must still wait before it may be tried, if at all.
    fn waiting(&self, name: &str, now: Instant) -> Option<Duration> {
        let fails = self.fails.lock().ok()?;
        fails.get(name).and_then(|f| f.until).and_then(|u| u.checked_duration_since(now)).filter(|d| !d.is_zero())
    }

    fn failed(&self, name: &str, now: Instant) {
        self.failures.fetch_add(1, Ordering::Relaxed);
        let Ok(mut fails) = self.fails.lock() else { return };
        if fails.len() >= MAX_REMEMBERED && !fails.contains_key(name) {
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
    /// Made; holds the roles the code that was spent gave the account (none for an open sign-up).
    Done(Vec<String>),
    Taken,
    BadCode,
}

/// Makes an account in one transaction: the name must be free, and a code (when the kind needs one) is taken in the same step, so a
/// name that turns out to be taken doesn't spend it.
async fn account_make(db: &Db, name: &str, code: Option<&str>, need_named: bool, new: &NewAccount, now: i64) -> Result<Made, DbFault> {
    let mut tx = db.pool().begin().await.map_err(|e| fault(&e))?;
    let taken = sqlx::query("SELECT 1 FROM _webcraft_local WHERE name = ?1").bind(name).fetch_optional(&mut *tx).await.map_err(|e| fault(&e))?;
    if taken.is_some() {
        return Ok(Made::Taken);
    }
    let mut roles = Vec::new();
    if let Some(code) = code {
        let sql = if need_named {
            "DELETE FROM _webcraft_invites WHERE hash = ?1 AND expires > ?2 AND name = ?3 RETURNING roles"
        } else {
            "DELETE FROM _webcraft_invites WHERE hash = ?1 AND expires > ?2 AND (name IS NULL OR name = ?3) RETURNING roles"
        };
        let took = sqlx::query(sql).bind(hash_code(code)).bind(now).bind(name).fetch_optional(&mut *tx).await.map_err(|e| fault(&e))?;
        let Some(row) = took else {
            return Ok(Made::BadCode);
        };
        let kept: Option<String> = row.try_get(0).map_err(|e| fault(&e))?;
        roles = kept.and_then(|text| serde_json::from_str::<Vec<String>>(&text).ok()).unwrap_or_default();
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

async fn set_password(db: &Db, sub: &str, password: &str, recovery_hash: Option<&str>) -> Result<(), DbFault> {
    match recovery_hash {
        Some(r) => sqlx::query("UPDATE _webcraft_local SET password = ?2, recovery = ?3 WHERE sub = ?1").bind(sub).bind(password).bind(r),
        None => sqlx::query("UPDATE _webcraft_local SET password = ?2 WHERE sub = ?1").bind(sub).bind(password),
    }
    .execute(db.pool())
    .await
    .map_err(|e| fault(&e))?;
    Ok(())
}

// ---- pages ---------------------------------------------------------------------------------------------------------------------

/// What one of the four pages shows.
struct Form<'a> {
    title: &'a str,
    /// A sentence above the form: why the last try didn't work, or what this page is for.
    note: Option<String>,
    action: &'a str,
    fields: Vec<Field<'a>>,
    button: &'a str,
    after: String,
}

struct Field<'a> {
    name: &'a str,
    label: &'a str,
    kind: &'a str,
    autocomplete: &'a str,
}

fn page(st: &AppState, title: &str, main: &str) -> String {
    let stylesheet = if st.files.has("/style.css") { "<link rel=\"stylesheet\" href=\"/style.css\">\n" } else { "" };
    let lang = craft_html::escape(&st.site.lang);
    let title = craft_html::escape(title);
    format!(
        "<!doctype html>\n<html lang=\"{lang}\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{title}</title>\n{stylesheet}</head>\n<body>\n<main>\n<h1>{title}</h1>\n{main}</main>\n</body>\n</html>\n"
    )
}

fn answer(status: StatusCode, body: String) -> Response {
    let mut r = respond(status, "text/html; charset=utf-8", body);
    r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

fn form_html(form: &Form<'_>, token: &str, next: &str) -> String {
    let mut out = String::new();
    if let Some(note) = &form.note {
        out.push_str(&format!("<p role=\"status\">{}</p>\n", craft_html::escape(note)));
    }
    out.push_str(&format!("<form method=\"post\" action=\"{PREFIX}local/{}\">\n", form.action));
    out.push_str(&format!("<input type=\"hidden\" name=\"t\" value=\"{}\">\n", craft_html::escape(token)));
    out.push_str(&format!("<input type=\"hidden\" name=\"next\" value=\"{}\">\n", craft_html::escape(next)));
    for f in &form.fields {
        out.push_str(&format!(
            "<p><label for=\"{n}\">{l}</label><br>\n<input id=\"{n}\" name=\"{n}\" type=\"{k}\" autocomplete=\"{a}\" required></p>\n",
            n = f.name,
            l = craft_html::escape(f.label),
            k = f.kind,
            a = f.autocomplete
        ));
    }
    out.push_str(&format!("<p><button type=\"submit\">{}</button></p>\n</form>\n", craft_html::escape(form.button)));
    out.push_str(&form.after);
    out
}

/// A form page with its token: the sign-in cookie's value, set here when the browser doesn't have one yet.
fn show(st: &AppState, auth: &Auth, headers: &HeaderMap, status: StatusCode, form: &Form<'_>, next: &str) -> Response {
    let (token, fresh) = match auth.signin_token(headers) {
        Some(t) => (t, false),
        None => match crate::auth::random_token() {
            Ok(t) => (t, true),
            Err(()) => return busy(),
        },
    };
    let mut r = answer(status, page(st, form.title, &form_html(form, &token, next)));
    if fresh {
        r.headers_mut().append(header::SET_COOKIE, auth.signin_cookie_value(&token));
    }
    r
}

fn busy() -> Response {
    crate::app::error(false, StatusCode::SERVICE_UNAVAILABLE, "Try again", None, "This isn't available just now. Please try again in a moment.")
}

fn links(next: &str, sign_up: SignUp) -> String {
    let n: String = form_urlencoded::byte_serialize(next.as_bytes()).collect();
    let make = match sign_up {
        SignUp::Open => "Make an account",
        SignUp::Invite | SignUp::Closed => "Make an account with a code",
    };
    format!(
        "<ul>\n<li><a href=\"{PREFIX}local/sign-in?next={n}\">Sign in</a></li>\n<li><a href=\"{PREFIX}local/sign-up?next={n}\">{make}</a></li>\n<li><a href=\"{PREFIX}local/recover?next={n}\">I lost my password</a></li>\n<li><a href=\"/\">Back to the site</a></li>\n</ul>\n"
    )
}

fn sign_in_form<'a>(local: &Local, note: Option<String>, next: &str) -> Form<'a> {
    Form {
        title: "Sign in",
        note,
        action: "sign-in",
        fields: vec![
            Field { name: "name", label: "Name", kind: "text", autocomplete: "username" },
            Field { name: "password", label: "Password", kind: "password", autocomplete: "current-password" },
        ],
        button: "Sign in",
        after: links(next, local.sign_up),
    }
}

fn sign_up_form<'a>(local: &Local, note: Option<String>, next: &str) -> Form<'a> {
    let mut fields = vec![
        Field { name: "name", label: "Name (3 to 32 of a to z, 0 to 9, _ and -)", kind: "text", autocomplete: "username" },
        Field { name: "password", label: "Password (at least 12 characters)", kind: "password", autocomplete: "new-password" },
        Field { name: "again", label: "The password again", kind: "password", autocomplete: "new-password" },
    ];
    if local.sign_up != SignUp::Open {
        fields.push(Field { name: "code", label: "Your code", kind: "text", autocomplete: "off" });
    }
    let warning = "<p><strong>There is no email here.</strong> When the account is made you'll be shown a recovery code once. Keep it \
                   somewhere safe: if you lose both your password and that code, the account can't be got back.</p>\n";
    Form {
        title: "Make an account",
        note,
        action: "sign-up",
        fields,
        button: "Make the account",
        after: format!("{warning}{}", links(next, local.sign_up)),
    }
}

fn recover_form<'a>(local: &Local, note: Option<String>, next: &str) -> Form<'a> {
    Form {
        title: "Get your account back",
        note,
        action: "recover",
        fields: vec![
            Field { name: "name", label: "Name", kind: "text", autocomplete: "username" },
            Field { name: "code", label: "Recovery code", kind: "text", autocomplete: "off" },
            Field { name: "password", label: "A new password (at least 12 characters)", kind: "password", autocomplete: "new-password" },
            Field { name: "again", label: "The new password again", kind: "password", autocomplete: "new-password" },
        ],
        button: "Set the new password",
        after: links(next, local.sign_up),
    }
}

fn password_form<'a>(note: Option<String>) -> Form<'a> {
    Form {
        title: "Change your password",
        note,
        action: "password",
        fields: vec![
            Field { name: "current", label: "Your password now", kind: "password", autocomplete: "current-password" },
            Field { name: "password", label: "A new password (at least 12 characters)", kind: "password", autocomplete: "new-password" },
            Field { name: "again", label: "The new password again", kind: "password", autocomplete: "new-password" },
        ],
        button: "Change it",
        after: "<p><a href=\"/\">Back to the site</a></p>\n".to_owned(),
    }
}

/// The page that shows a recovery code, once.
fn code_page(st: &AppState, title: &str, code: &str, next: &str) -> String {
    let code = craft_html::escape(code);
    let next = craft_html::escape(next);
    page(
        st,
        title,
        &format!(
            "<p>Your recovery code is:</p>\n<p><strong><code>{code}</code></strong></p>\n<p>Write it down or keep it in a password manager. \
             It is shown only now. With it you can set a new password if you forget yours; without both, the account can't be got \
             back.</p>\n<p><a href=\"{next}\">I've kept it. Go on</a></p>\n"
        ),
    )
}

// ---- requests ------------------------------------------------------------------------------------------------------------------

/// The local paths: `rest` is what follows `/_webcraft/auth/local/`.
pub async fn handle(st: &Arc<AppState>, auth: &Auth, local: &Local, peer: crate::rate::Peer, req: Request, rest: &str) -> Response {
    let method = req.method().clone();
    let headers = req.headers().clone();
    let query: Vec<(String, String)> =
        form_urlencoded::parse(req.uri().query().unwrap_or("").as_bytes()).take(8).map(|(k, v)| (k.into_owned(), v.into_owned())).collect();
    let next_q = safe_next(query.iter().find(|(k, _)| k == "next").map(|(_, v)| v.as_str()));
    if method == Method::GET || method == Method::HEAD {
        return match rest {
            "sign-in" => show(st, auth, &headers, StatusCode::OK, &sign_in_form(local, None, &next_q), &next_q),
            "sign-up" => show(st, auth, &headers, StatusCode::OK, &sign_up_form(local, None, &next_q), &next_q),
            "recover" => show(st, auth, &headers, StatusCode::OK, &recover_form(local, None, &next_q), &next_q),
            "password" => match signed_in_local(st, auth, &headers).await {
                Some(_) => show(st, auth, &headers, StatusCode::OK, &password_form(None), "/"),
                None => redirect_to(&format!("{PREFIX}local/sign-in?next={}", encoded(&format!("{PREFIX}local/password")))),
            },
            _ => not_found(),
        };
    }
    if method != Method::POST || !matches!(rest, "sign-in" | "sign-up" | "recover" | "password") {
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
    let Ok(bytes) = to_bytes(req.into_body(), MAX_FORM).await else {
        return crate::app::error(false, StatusCode::PAYLOAD_TOO_LARGE, "That is too big", None, "That form is larger than it can be.");
    };
    let fields: HashMap<String, String> = form_urlencoded::parse(&bytes).take(16).map(|(k, v)| (k.into_owned(), v.into_owned())).collect();
    let get = |k: &str| fields.get(k).map(String::as_str).unwrap_or("");
    // The form's token must be this browser's sign-in cookie: a form posted from another site, or planted, has neither.
    let token_ok = auth
        .signin_token(&headers)
        .is_some_and(|cookie| bool::from(people::hash_token(&cookie).as_bytes().ct_eq(people::hash_token(get("t")).as_bytes())));
    if !token_ok {
        return crate::app::error(
            false,
            StatusCode::BAD_REQUEST,
            "That form has expired",
            None,
            "That form wasn't from this browser, or it is too old. Go back, load the page again, and send it again.",
        );
    }
    let next = safe_next(Some(get("next")));
    let Some(db) = st.db.as_ref() else { return busy() };
    match rest {
        "sign-in" => sign_in(st, auth, local, db, &headers, get("name"), get("password"), &next).await,
        "sign-up" => sign_up(st, auth, local, db, &headers, &fields, &next).await,
        "recover" => recover(st, auth, local, db, &headers, &fields, &next).await,
        _ => change_password(st, auth, local, db, &headers, &fields).await,
    }
}

fn encoded(text: &str) -> String {
    form_urlencoded::byte_serialize(text.as_bytes()).collect()
}

fn not_found() -> Response {
    crate::app::error(false, StatusCode::NOT_FOUND, "Not found", None, "There is nothing at this address.")
}

fn redirect_to(to: &str) -> Response {
    let mut r = respond(StatusCode::SEE_OTHER, "text/plain; charset=utf-8", Body::empty());
    if let Ok(v) = HeaderValue::try_from(to) {
        r.headers_mut().insert(header::LOCATION, v);
    }
    r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

/// The person signed in with this site's local account, when there is one.
async fn signed_in_local(st: &AppState, auth: &Auth, headers: &HeaderMap) -> Option<(people::Person, String)> {
    let token = auth.session_token(headers)?;
    let person = auth.person(st, headers).await.ok().flatten()?;
    Some((person, token))
}

/// Makes a session for `person` and sends them to `to` (or shows `body`), with the session cookie set and the sign-in cookie cleared.
#[allow(clippy::too_many_arguments)]
async fn start_session(st: &AppState, auth: &Auth, local: &Local, db: &Db, person: &str, name: &str, sub: &str, then: Then<'_>) -> Response {
    let now = Utc::now().timestamp();
    let Ok(session) = crate::auth::random_token() else { return busy() };
    let saved = async {
        people::person_upsert(db, person, LOCAL_ISSUER, sub, Some(name), &local.id, now).await?;
        people::session_create(db, &people::hash_token(&session), person, &local.id, now).await
    };
    if saved.await.is_err() {
        st.log("local accounts: the database couldn't keep a session");
        return busy();
    }
    let mut r = match then {
        Then::Go(to) => redirect_to(to),
        Then::Show(body) => answer(StatusCode::OK, body),
    };
    r.headers_mut().append(header::SET_COOKIE, auth.session_cookie_value(&session));
    r.headers_mut().append(header::SET_COOKIE, auth.signin_cookie_clear());
    r
}

enum Then<'a> {
    Go(&'a str),
    Show(String),
}

const NO_MATCH: &str = "That name and password don't match.";
const WAIT: &str = "Too many tries for that name. Wait a little before trying again.";

#[allow(clippy::too_many_arguments)]
async fn sign_in(
    st: &AppState,
    auth: &Auth,
    local: &Local,
    db: &Db,
    headers: &HeaderMap,
    raw_name: &str,
    raw_password: &str,
    next: &str,
) -> Response {
    let refuse = |note: &str| show(st, auth, headers, StatusCode::UNAUTHORIZED, &sign_in_form(local, Some(note.to_owned()), next), next);
    let password = normal_password(raw_password);
    let Some(name) = normal_name(raw_name) else {
        // Not a name anyone could have: still one hash, so this answer takes as long as the others.
        let _ = local.verify(password, None).await;
        local.failures.fetch_add(1, Ordering::Relaxed);
        return refuse(NO_MATCH);
    };
    if local.waiting(&name, Instant::now()).is_some() {
        return refuse(WAIT);
    }
    let found = match account(db, &name).await {
        Ok(a) => a,
        Err(_) => return busy(),
    };
    let (ok, rehash) = local.verify(password.clone(), found.as_ref().map(|a| a.password.clone())).await;
    let (true, Some(acct)) = (ok, found) else {
        local.failed(&name, Instant::now());
        return refuse(NO_MATCH);
    };
    local.succeeded(&name);
    if rehash && let Ok(new_hash) = local.hash(password).await {
        let _ = set_password(db, &acct.sub, &new_hash, None).await;
    }
    local.sign_ins.fetch_add(1, Ordering::Relaxed);
    let person = people::person_id(LOCAL_ISSUER, &acct.sub);
    start_session(st, auth, local, db, &person, &acct.name, &acct.sub, Then::Go(next)).await
}

#[allow(clippy::too_many_arguments)]
async fn sign_up(st: &AppState, auth: &Auth, local: &Local, db: &Db, headers: &HeaderMap, fields: &HashMap<String, String>, next: &str) -> Response {
    let get = |k: &str| fields.get(k).map(String::as_str).unwrap_or("");
    let refuse = |note: String| show(st, auth, headers, StatusCode::BAD_REQUEST, &sign_up_form(local, Some(note), next), next);
    let Some(name) = normal_name(get("name")) else {
        return refuse("A name is 3 to 32 of a to z, 0 to 9, _ and -.".to_owned());
    };
    let password = normal_password(get("password"));
    if let Some(why) = password_problem(&password) {
        return refuse(why);
    }
    if password != normal_password(get("again")) {
        return refuse("The two passwords aren't the same.".to_owned());
    }
    let code = match local.sign_up {
        SignUp::Open => None,
        SignUp::Invite | SignUp::Closed => match normal_code(get("code")) {
            Some(c) => Some(c),
            None => return refuse("That code isn't one this site made, or it was already used, or it is more than 7 days old.".to_owned()),
        },
    };
    let Ok(hash) = local.hash(password).await else { return busy() };
    let (Ok(recovery_code), Ok(sub)) = (new_code(), crate::auth::random_token()) else { return busy() };
    let new = NewAccount { person: people::person_id(LOCAL_ISSUER, &sub), sub, password: hash, recovery_code };
    let now = Utc::now().timestamp();
    match account_make(db, &name, code.as_deref(), local.sign_up == SignUp::Closed, &new, now).await {
        Ok(Made::Done(roles)) => {
            // The roles the code carried, those the site still declares: the person is made here so the roles can be put on them
            // before their first request (the session that follows keeps them).
            let wanted: Vec<String> = roles.into_iter().filter(|r| st.site.backend.roles.contains(r)).collect();
            if !wanted.is_empty() {
                let granted = async {
                    people::person_upsert(db, &new.person, LOCAL_ISSUER, &new.sub, Some(&name), &local.id, now).await?;
                    people::grant_all(db.pool(), &new.person, &wanted).await
                };
                if granted.await.is_err() {
                    st.log("local accounts: the database couldn't keep a new account's roles");
                    return busy();
                }
            }
        }
        Ok(Made::Taken) => return refuse("That name is taken. Choose another.".to_owned()),
        Ok(Made::BadCode) => {
            return refuse("That code isn't one this site made for this name, or it was already used, or it is more than 7 days old.".to_owned());
        }
        Err(_) => {
            st.log("local accounts: the database couldn't keep an account");
            return busy();
        }
    }
    local.sign_ups.fetch_add(1, Ordering::Relaxed);
    let body = code_page(st, "Your account is made", &new.recovery_code, next);
    start_session(st, auth, local, db, &new.person, &name, &new.sub, Then::Show(body)).await
}

#[allow(clippy::too_many_arguments)]
async fn recover(st: &AppState, auth: &Auth, local: &Local, db: &Db, headers: &HeaderMap, fields: &HashMap<String, String>, next: &str) -> Response {
    let get = |k: &str| fields.get(k).map(String::as_str).unwrap_or("");
    let refuse = |status: StatusCode, note: &str| show(st, auth, headers, status, &recover_form(local, Some(note.to_owned()), next), next);
    let no_match = "That name and code don't match.";
    let password = normal_password(get("password"));
    if let Some(why) = password_problem(&password) {
        return refuse(StatusCode::BAD_REQUEST, &why);
    }
    if password != normal_password(get("again")) {
        return refuse(StatusCode::BAD_REQUEST, "The two passwords aren't the same.");
    }
    let (Some(name), Some(code)) = (normal_name(get("name")), normal_code(get("code"))) else {
        local.failures.fetch_add(1, Ordering::Relaxed);
        return refuse(StatusCode::UNAUTHORIZED, no_match);
    };
    if local.waiting(&name, Instant::now()).is_some() {
        return refuse(StatusCode::UNAUTHORIZED, WAIT);
    }
    let found = match account(db, &name).await {
        Ok(a) => a,
        Err(_) => return busy(),
    };
    // The kept code's hash is compared in constant time; with no account, a hash of nothing is compared, so both take as long.
    let kept = found.as_ref().map_or_else(|| hash_code(""), |a| a.recovery.clone());
    let matches = bool::from(kept.as_bytes().ct_eq(hash_code(&code).as_bytes())) && found.is_some();
    let (true, Some(acct)) = (matches, found) else {
        local.failed(&name, Instant::now());
        return refuse(StatusCode::UNAUTHORIZED, no_match);
    };
    local.succeeded(&name);
    let (Ok(hash), Ok(new_code_text)) = (local.hash(password).await, new_code()) else { return busy() };
    let Some(new_normal) = normal_code(&new_code_text) else { return busy() };
    let person = people::person_id(LOCAL_ISSUER, &acct.sub);
    let done = async {
        set_password(db, &acct.sub, &hash, Some(&hash_code(&new_normal))).await?;
        people::sessions_end(db, &person, None).await
    };
    if done.await.is_err() {
        st.log("local accounts: the database couldn't keep a recovery");
        return busy();
    }
    local.recoveries.fetch_add(1, Ordering::Relaxed);
    let body = code_page(st, "Your new password is set", &new_code_text, next);
    start_session(st, auth, local, db, &person, &acct.name, &acct.sub, Then::Show(body)).await
}

async fn change_password(st: &AppState, auth: &Auth, local: &Local, db: &Db, headers: &HeaderMap, fields: &HashMap<String, String>) -> Response {
    let get = |k: &str| fields.get(k).map(String::as_str).unwrap_or("");
    let refuse = |status: StatusCode, note: &str| show(st, auth, headers, status, &password_form(Some(note.to_owned())), "/");
    let Some((person, token)) = signed_in_local(st, auth, headers).await else {
        return redirect_to(&format!("{PREFIX}local/sign-in?next={}", encoded(&format!("{PREFIX}local/password"))));
    };
    let acct = match account_by_person(db, &person.id).await {
        Ok(Some(a)) => a,
        Ok(None) => return refuse(StatusCode::BAD_REQUEST, "This account signs in somewhere else, so it has no password here."),
        Err(_) => return busy(),
    };
    let password = normal_password(get("password"));
    if let Some(why) = password_problem(&password) {
        return refuse(StatusCode::BAD_REQUEST, &why);
    }
    if password != normal_password(get("again")) {
        return refuse(StatusCode::BAD_REQUEST, "The two new passwords aren't the same.");
    }
    if local.waiting(&acct.name, Instant::now()).is_some() {
        return refuse(StatusCode::UNAUTHORIZED, WAIT);
    }
    let (ok, _) = local.verify(normal_password(get("current")), Some(acct.password.clone())).await;
    if !ok {
        local.failed(&acct.name, Instant::now());
        return refuse(StatusCode::UNAUTHORIZED, "That isn't your password now.");
    }
    local.succeeded(&acct.name);
    let Ok(hash) = local.hash(password).await else { return busy() };
    let done = async {
        set_password(db, &acct.sub, &hash, None).await?;
        // Every other session ends; this one stays.
        people::sessions_end(db, &person.id, Some(&people::hash_token(&token))).await
    };
    if done.await.is_err() {
        st.log("local accounts: the database couldn't keep a password");
        return busy();
    }
    answer(
        StatusCode::OK,
        page(
            st,
            "Your password is changed",
            "<p>Every other place you were signed in is signed out.</p>\n<p><a href=\"/\">Back to the site</a></p>\n",
        ),
    )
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
        let local =
            Local::new(&[Provider { id: "here".into(), kind: ProviderKind::Local { sign_up: SignUp::Open }, label: "Here".into() }]).ok().flatten();
        let Some(local) = local else { return };
        let t = Instant::now();
        for _ in 0..4 {
            local.failed("ada", t);
        }
        assert!(local.waiting("ada", t).is_none(), "four failures don't wait yet");
        local.failed("ada", t);
        assert_eq!(local.waiting("ada", t), Some(Duration::from_secs(1)));
        local.failed("ada", t);
        assert_eq!(local.waiting("ada", t), Some(Duration::from_secs(2)));
        for _ in 0..40 {
            local.failed("ada", t);
        }
        assert_eq!(local.waiting("ada", t), Some(MAX_WAIT), "the wait stops at fifteen minutes");
        assert!(local.waiting("bob", t).is_none(), "another name isn't slowed");
        local.succeeded("ada");
        assert!(local.waiting("ada", t).is_none());
    }
}
