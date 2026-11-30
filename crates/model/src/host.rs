//! Where a site is published (`docs/design.md` §14.5): which provider and its settings that are not secret.
//!
//! The site file holds this and nothing else about a host. A credential (an API token, a shared word, a read
//! key) is never here: it lives in the operating system's keychain under a handle made from [`HostRef::id`].

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::Site;

/// The most characters a host's own id may have.
pub const MAX_HOST_ID_CHARS: usize = 64;
/// The longest folder path a host may name.
pub const MAX_HOST_PATH_CHARS: usize = 4096;
/// The longest Cloudflare account id.
pub const MAX_ACCOUNT_CHARS: usize = 64;
/// The longest Worker name Cloudflare accepts.
pub const MAX_WORKER_CHARS: usize = 63;

/// The host a site publishes to, with its settings that are not secret. `id` is made once, when the host is
/// connected, and names the site's entries in the keychain.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "provider", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum HostRef {
    /// A folder (any host that syncs a folder): `drafts/`, `live/`, `versions/` and `notes/` inside it. `gate` records only
    /// whether a shared word is kept in the keychain, never the word. A folder with no shared word needs no keychain at all.
    Folder {
        id: String,
        path: String,
        #[serde(default, skip_serializing_if = "is_false")]
        gate: bool,
    },
    /// One Cloudflare Worker for the site, on the account the token can reach.
    Cloudflare { id: String, account: String, worker: String },
}

fn is_false(value: &bool) -> bool {
    !*value
}

impl HostRef {
    /// The id that names this host's keychain entries.
    pub fn id(&self) -> &str {
        match self {
            HostRef::Folder { id, .. } | HostRef::Cloudflare { id, .. } => id,
        }
    }

    /// The provider's short name, used in keychain handles.
    pub fn provider(&self) -> &'static str {
        match self {
            HostRef::Folder { .. } => "folder",
            HostRef::Cloudflare { .. } => "cloudflare",
        }
    }
}

/// Why a host's settings are refused; holds a sentence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostError(pub String);

impl fmt::Display for HostError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for HostError {}

fn lower_dash(text: &str) -> bool {
    text.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// `host` when its settings can be used: an id of `a-z`, `0-9` and `-`, a folder path with no NUL, an account id
/// of letters and digits, a Worker name of `a-z`, `0-9` and `-` that doesn't start or end with `-`.
pub fn host_ref_ok(host: &HostRef) -> Result<(), HostError> {
    let id = host.id();
    if id.is_empty() || id.chars().count() > MAX_HOST_ID_CHARS || !lower_dash(id) {
        return Err(HostError(format!("the host's id must be 1 to {MAX_HOST_ID_CHARS} characters of a-z, 0-9 and -")));
    }
    match host {
        HostRef::Folder { path, .. } => {
            if path.trim().is_empty() || path.chars().count() > MAX_HOST_PATH_CHARS || path.contains('\0') {
                return Err(HostError(format!("the folder's path must be 1 to {MAX_HOST_PATH_CHARS} characters with no control characters")));
            }
        }
        HostRef::Cloudflare { account, worker, .. } => {
            if account.is_empty() || account.len() > MAX_ACCOUNT_CHARS || !account.bytes().all(|b| b.is_ascii_alphanumeric()) {
                return Err(HostError("the Cloudflare account id must be letters and digits".to_owned()));
            }
            if worker.is_empty() || worker.len() > MAX_WORKER_CHARS || !lower_dash(worker) || worker.starts_with('-') || worker.ends_with('-') {
                return Err(HostError(format!(
                    "the Worker's name must be 1 to {MAX_WORKER_CHARS} characters of a-z, 0-9 and -, not starting or ending with -"
                )));
            }
        }
    }
    Ok(())
}

/// Checks the site's host, when it has one.
pub fn site_host_ok(site: &Site) -> Result<(), HostError> {
    match &site.host {
        Some(host) => host_ref_ok(host),
        None => Ok(()),
    }
}
