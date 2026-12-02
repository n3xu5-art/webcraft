//! Where a host's secrets are, and how they are kept out of everything else.
//!
//! A site has a few secrets, each one entry in the operating system's keychain (the suite's one service, so one
//! place to revoke), under the handle `webcraft-host:<host id>:<provider>:<what>`:
//!
//! | what      | holds                                                      | who has it                       |
//! |-----------|------------------------------------------------------------|----------------------------------|
//! | `token`   | the Cloudflare API token                                   | only the code that sends a request |
//! | `readkey` | the random key the Worker lets notes and files be read with | made by WebCraft, sent to the Worker once per version, and in `Authorization` on reads |
//! | `gate`    | the draft's shared word (written into the draft's pages: a door, not a lock) | the draft build |
//!
//! The site file holds [`webcraft_model::HostRef`] (the id and settings that are not secret) and never a secret. A
//! value is a [`Secret`]: it has no `Display`, `Debug` says only its length, and its bytes are overwritten on drop.
//! [`redact`] blanks a secret, and any `Bearer …`, from text that came from outside before it becomes part of an error.

use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

use craft_suite_account::{Secret, TokenStore};
use webcraft_model::HostRef;

use crate::PublishError;

/// The Cloudflare API token, or a git host's or Netlify's access token.
pub const TOKEN: &str = "token";
/// When an n3xu5 token ends, as Unix seconds in text, kept beside the token (there is no refresh token).
pub const EXPIRES: &str = "expires";
/// The key the Worker's read endpoints want.
pub const READ_KEY: &str = "readkey";
/// The draft's shared word.
pub const GATE: &str = "gate";
/// A WebDAV host's password.
pub const PASSWORD: &str = "password";
/// An S3 host's access key id.
pub const ACCESS_KEY: &str = "accesskey";
/// An S3 host's secret access key.
pub const SECRET_KEY: &str = "secretkey";

/// The most characters of outside text an error quotes.
const MAX_QUOTED: usize = 240;

/// The keychain handle for one secret of a host.
pub fn handle(host: &HostRef, what: &str) -> String {
    format!("webcraft-host:{}:{}:{what}", host.id(), host.provider())
}

/// How long a keychain call may take before [`Timed`] gives up on it.
pub const KEYCHAIN_WAIT: Duration = Duration::from_secs(15);

/// What a person is told when the keychain doesn't answer in time. No secret goes in it.
pub fn unanswered(seconds: u64) -> String {
    let unit = if seconds == 1 { "second" } else { "seconds" };
    format!(
        "Your computer's keychain didn't answer within {seconds} {unit}. It may be locked: unlock it (it may be called Passwords and Keys, KWallet or Keychain Access) and try again."
    )
}

/// Whether `why` is [`Timed`]'s sentence for a keychain that didn't answer (it is shown as it is, not quoted inside another).
fn is_unanswered(why: &str) -> bool {
    why.starts_with("Your computer's keychain didn't answer within ")
}

/// A keychain's own message as an error: [`Timed`]'s sentence whole, anything else quoted after `prefix`.
fn keychain_error(prefix: &str, why: &str, secrets: &[&Secret]) -> PublishError {
    if is_unanswered(why) { PublishError::new(why.to_owned()) } else { PublishError::clean(prefix, why, secrets) }
}

/// A [`TokenStore`] whose every call has a time limit.
///
/// A locked Secret Service that shows no unlock prompt never answers, and a window that waits on it waits for ever.
/// Each call (`available`, `get`, `put`, `remove`) runs on a short-lived thread on a clone of the store, and the caller
/// waits at most [`KEYCHAIN_WAIT`] (or the limit given to [`Timed::with_limit`]). On timeout the call returns
/// [`unanswered`]'s sentence.
///
/// The thread that is still waiting is abandoned, not joined: it can't be stopped from outside, and joining it would
/// bring the hang back. That is acceptable because the call returns nothing secret to anyone: its answer goes into a
/// channel nobody reads any more, and drops there (a [`Secret`] is overwritten when dropped). The thread ends when the
/// keychain finally answers, or with the process.
#[derive(Clone, Debug)]
pub struct Timed<S> {
    inner: S,
    limit: Duration,
}

impl<S: TokenStore + Clone + Send + 'static> Timed<S> {
    /// `inner`, with calls limited to [`KEYCHAIN_WAIT`].
    pub fn new(inner: S) -> Self {
        Timed { inner, limit: KEYCHAIN_WAIT }
    }

    /// `inner`, with calls limited to `limit` (tests use a short one).
    pub fn with_limit(inner: S, limit: Duration) -> Self {
        Timed { inner, limit }
    }

    fn call<T: Send + 'static>(&self, work: impl FnOnce(S) -> Result<T, String> + Send + 'static) -> Result<T, String> {
        let (tx, rx) = mpsc::channel();
        let store = self.inner.clone();
        let spawned = std::thread::Builder::new().name("webcraft-keychain".to_owned()).spawn(move || {
            // The caller may have given up; then nobody reads this.
            let _ = tx.send(work(store));
        });
        if spawned.is_err() {
            return Err("WebCraft couldn't start a thread to ask the keychain.".to_owned());
        }
        match rx.recv_timeout(self.limit) {
            Ok(answer) => answer,
            Err(RecvTimeoutError::Timeout) => Err(unanswered(self.limit.as_secs().max(1))),
            Err(RecvTimeoutError::Disconnected) => Err("The keychain stopped without answering.".to_owned()),
        }
    }
}

impl<S: TokenStore + Clone + Send + 'static> TokenStore for Timed<S> {
    fn available(&self) -> Result<(), String> {
        self.call(|store| store.available())
    }

    fn get(&self, handle: &str) -> Result<Option<Secret>, String> {
        let handle = handle.to_owned();
        self.call(move |store| store.get(&handle))
    }

    fn put(&self, handle: &str, token: &Secret) -> Result<(), String> {
        let (handle, token) = (handle.to_owned(), token.clone());
        self.call(move |store| store.put(&handle, &token))
    }

    fn remove(&self, handle: &str) -> Result<(), String> {
        let handle = handle.to_owned();
        self.call(move |store| store.remove(&handle))
    }
}

/// Says plainly when this computer has no usable keychain.
pub fn require(store: &dyn TokenStore) -> Result<(), PublishError> {
    store.available().map_err(|why| {
        keychain_error(
            "This computer has no keychain WebCraft can use, so it can't keep a host's password or token. WebCraft never writes one to a file. The system said: ",
            &why,
            &[],
        )
    })
}

/// Reads one secret; `Ok(None)` when it isn't there.
pub fn get(store: &dyn TokenStore, host: &HostRef, what: &str) -> Result<Option<Secret>, PublishError> {
    require(store)?;
    store.get(&handle(host, what)).map_err(|why| keychain_error("The keychain wouldn't give WebCraft the host's secret: ", &why, &[]))
}

/// Reads a secret that must be there.
pub fn need(store: &dyn TokenStore, host: &HostRef, what: &str) -> Result<Secret, PublishError> {
    get(store, host, what)?
        .ok_or_else(|| PublishError::new(format!("The keychain has no {} for this host. Connect the host again to give it one.", name(what))))
}

/// Keeps one secret.
pub fn put(store: &dyn TokenStore, host: &HostRef, what: &str, value: &Secret) -> Result<(), PublishError> {
    require(store)?;
    store.put(&handle(host, what), value).map_err(|why| keychain_error("The keychain wouldn't keep the host's secret: ", &why, &[value]))
}

/// The secrets a host can have in the keychain: a Cloudflare host's three; a folder's or an SFTP host's shared word only when
/// it keeps one (an SFTP host has no other: its keys are the person's own, and WebCraft holds none); a WebDAV host's password
/// when it has a user name; an S3 host's access key id and secret. A host that can have none makes no keychain call.
pub fn kept(host: &HostRef) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    match host {
        HostRef::Folder { .. } | HostRef::Sftp { .. } => {}
        HostRef::WebDav { user, .. } => {
            if !user.is_empty() {
                out.push(PASSWORD);
            }
        }
        HostRef::S3 { .. } => out.extend([ACCESS_KEY, SECRET_KEY]),
        HostRef::Cloudflare { .. } => out.extend([TOKEN, READ_KEY, GATE]),
        HostRef::GitHub { .. } | HostRef::Forgejo { .. } | HostRef::Netlify { .. } => out.push(TOKEN),
        HostRef::N3xu5 { .. } => out.extend([TOKEN, EXPIRES]),
    }
    if host.has_gate() && !matches!(host, HostRef::Cloudflare { .. }) {
        out.push(GATE);
    }
    out
}

/// Removes every secret the host can have. Already gone is success. A host that can have none makes no keychain call.
pub fn forget(store: &dyn TokenStore, host: &HostRef) -> Result<(), PublishError> {
    let wanted = kept(host);
    if wanted.is_empty() {
        return Ok(());
    }
    require(store)?;
    for what in &wanted {
        store.remove(&handle(host, what)).map_err(|why| keychain_error("The keychain wouldn't remove the host's secret: ", &why, &[]))?;
    }
    Ok(())
}

fn name(what: &str) -> &'static str {
    match what {
        TOKEN => "API token",
        PASSWORD => "password",
        ACCESS_KEY => "access key id",
        SECRET_KEY => "secret access key",
        READ_KEY => "read key",
        GATE => "shared word",
        EXPIRES => "sign-in end time",
        _ => "secret",
    }
}

/// `text` as a short plain sentence fragment: control characters out, cut to [`MAX_QUOTED`] characters, every one of
/// `secrets` replaced by `[hidden]`, and every `Bearer` followed by anything blanked. Use it on every piece of text that
/// came from a response, the system or a request before it goes into an error, a report or a log.
pub fn redact(text: &str, secrets: &[&Secret]) -> String {
    let mut out: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    for secret in secrets {
        let value = secret.expose();
        if value.len() >= 4 {
            out = out.replace(value, "[hidden]");
        }
    }
    out = blank_bearer(&out);
    if out.chars().count() > MAX_QUOTED {
        out = out.chars().take(MAX_QUOTED).collect::<String>() + "…";
    }
    out
}

/// "Bearer abc" becomes "Bearer [hidden]", whatever the case and the spacing.
fn blank_bearer(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let mut out = String::new();
    let mut at = 0;
    while let Some(found) = lower.get(at..).and_then(|rest| rest.find("bearer")) {
        let word_end = at + found + "bearer".len();
        let after = text.get(word_end..).unwrap_or_default();
        let spaces = after.len() - after.trim_start().len();
        let value_from = word_end + spaces;
        out.push_str(text.get(at..value_from).unwrap_or_default());
        let rest = text.get(value_from..).unwrap_or_default();
        let value_len = rest.find(|c: char| c.is_whitespace() || c == '"' || c == '\'').unwrap_or(rest.len());
        if spaces > 0 && value_len > 0 {
            out.push_str("[hidden]");
            at = value_from + value_len;
        } else {
            at = value_from;
        }
    }
    out.push_str(text.get(at..).unwrap_or_default());
    out
}

/// A random read key: 32 random bytes as hex.
pub fn new_read_key() -> Result<Secret, PublishError> {
    Ok(Secret::new(crate::random_hex(32)?))
}

/// A random id for a host: lowercase hex, 16 characters.
pub fn new_host_id() -> Result<String, PublishError> {
    crate::random_hex(8)
}
