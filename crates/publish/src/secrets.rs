//! Where a host's secrets are, and how they are kept out of everything else.
//!
//! A site has up to three secrets, each one entry in the operating system's keychain (the suite's one service, so one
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

use craft_suite_account::{Secret, TokenStore};
use webcraft_model::HostRef;

use crate::PublishError;

/// The Cloudflare API token.
pub const TOKEN: &str = "token";
/// The key the Worker's read endpoints want.
pub const READ_KEY: &str = "readkey";
/// The draft's shared word.
pub const GATE: &str = "gate";

/// The most characters of outside text an error quotes.
const MAX_QUOTED: usize = 240;

/// The keychain handle for one secret of a host.
pub fn handle(host: &HostRef, what: &str) -> String {
    format!("webcraft-host:{}:{}:{what}", host.id(), host.provider())
}

/// Says plainly when this computer has no usable keychain.
pub fn require(store: &dyn TokenStore) -> Result<(), PublishError> {
    store.available().map_err(|why| {
        PublishError::clean(
            "This computer has no keychain WebCraft can use, so it can't keep a host's password or token. WebCraft never writes one to a file. The system said: ",
            &why,
            &[],
        )
    })
}

/// Reads one secret; `Ok(None)` when it isn't there.
pub fn get(store: &dyn TokenStore, host: &HostRef, what: &str) -> Result<Option<Secret>, PublishError> {
    require(store)?;
    store.get(&handle(host, what)).map_err(|why| PublishError::clean("The keychain wouldn't give WebCraft the host's secret: ", &why, &[]))
}

/// Reads a secret that must be there.
pub fn need(store: &dyn TokenStore, host: &HostRef, what: &str) -> Result<Secret, PublishError> {
    get(store, host, what)?
        .ok_or_else(|| PublishError::new(format!("The keychain has no {} for this host. Connect the host again to give it one.", name(what))))
}

/// Keeps one secret.
pub fn put(store: &dyn TokenStore, host: &HostRef, what: &str, value: &Secret) -> Result<(), PublishError> {
    require(store)?;
    store.put(&handle(host, what), value).map_err(|why| PublishError::clean("The keychain wouldn't keep the host's secret: ", &why, &[value]))
}

/// Removes every secret of the host. Already gone is success.
pub fn forget(store: &dyn TokenStore, host: &HostRef) -> Result<(), PublishError> {
    require(store)?;
    for what in [TOKEN, READ_KEY, GATE] {
        store.remove(&handle(host, what)).map_err(|why| PublishError::clean("The keychain wouldn't remove the host's secret: ", &why, &[]))?;
    }
    Ok(())
}

fn name(what: &str) -> &'static str {
    match what {
        TOKEN => "API token",
        READ_KEY => "read key",
        GATE => "shared word",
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
