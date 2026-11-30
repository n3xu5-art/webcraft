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
/// The longest address (a WebDAV folder, an S3 endpoint).
pub const MAX_HOST_URL_CHARS: usize = 2048;
/// The longest remote path (an SFTP folder, an S3 key prefix).
pub const MAX_REMOTE_PATH_CHARS: usize = 1024;
/// The longest SFTP host name, user name, S3 region or WebDAV user name.
pub const MAX_NAME_CHARS: usize = 253;

/// The host a site publishes to, with its settings that are not secret. `id` is made once, when the host is
/// connected, and names the site's entries in the keychain.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "provider", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum HostRef {
    /// A folder (any host that syncs a folder): `drafts/`, `live/`, `versions/` and `notes/` inside it. `gate` records only
    /// whether a shared word is kept in the keychain, never the word. A folder with no shared word needs no keychain at all.
    /// `live_at_top` puts the live site at the folder itself and WebCraft's other parts under `_webcraft/` (WC-16f1).
    Folder {
        id: String,
        path: String,
        #[serde(default, skip_serializing_if = "is_false")]
        gate: bool,
        #[serde(default, skip_serializing_if = "is_false")]
        live_at_top: bool,
    },
    /// One Cloudflare Worker for the site, on the account the token can reach.
    Cloudflare { id: String, account: String, worker: String },
    /// A folder on a server reached with the computer's own `sftp` program and the person's own SSH keys and settings
    /// (WC-16f1). No secret is kept for it except an optional shared word (`gate`). `path` is the folder on the server;
    /// empty means the login folder.
    Sftp {
        id: String,
        host: String,
        user: String,
        #[serde(default = "default_ssh_port")]
        port: u16,
        #[serde(default)]
        path: String,
        #[serde(default, skip_serializing_if = "is_false")]
        gate: bool,
        #[serde(default, skip_serializing_if = "is_false")]
        live_at_top: bool,
    },
    /// A folder on a WebDAV server. The password, when there is a user name, is in the keychain.
    #[serde(rename = "webdav")]
    WebDav {
        id: String,
        url: String,
        #[serde(default)]
        user: String,
        #[serde(default, skip_serializing_if = "is_false")]
        gate: bool,
        #[serde(default, skip_serializing_if = "is_false")]
        live_at_top: bool,
    },
    /// An S3-compatible bucket. The access key id and secret are in the keychain.
    S3 {
        id: String,
        endpoint: String,
        region: String,
        bucket: String,
        #[serde(default)]
        prefix: String,
        #[serde(default, skip_serializing_if = "is_false")]
        path_style: bool,
        #[serde(default, skip_serializing_if = "is_false")]
        gate: bool,
        #[serde(default, skip_serializing_if = "is_false")]
        live_at_top: bool,
    },
}

fn default_ssh_port() -> u16 {
    22
}

fn is_false(value: &bool) -> bool {
    !*value
}

impl HostRef {
    /// The id that names this host's keychain entries.
    pub fn id(&self) -> &str {
        match self {
            HostRef::Folder { id, .. }
            | HostRef::Cloudflare { id, .. }
            | HostRef::Sftp { id, .. }
            | HostRef::WebDav { id, .. }
            | HostRef::S3 { id, .. } => id,
        }
    }

    /// Whether the live site is at the host's folder itself, with WebCraft's other parts under `_webcraft/`. A host that
    /// is not one that holds files has no such choice.
    pub fn live_at_top(&self) -> bool {
        match self {
            HostRef::Folder { live_at_top, .. }
            | HostRef::Sftp { live_at_top, .. }
            | HostRef::WebDav { live_at_top, .. }
            | HostRef::S3 { live_at_top, .. } => *live_at_top,
            HostRef::Cloudflare { .. } => false,
        }
    }

    /// Whether a shared word for drafts is kept in the keychain.
    pub fn has_gate(&self) -> bool {
        match self {
            HostRef::Folder { gate, .. } | HostRef::Sftp { gate, .. } | HostRef::WebDav { gate, .. } | HostRef::S3 { gate, .. } => *gate,
            HostRef::Cloudflare { .. } => true,
        }
    }

    /// The provider's short name, used in keychain handles.
    pub fn provider(&self) -> &'static str {
        match self {
            HostRef::Folder { .. } => "folder",
            HostRef::Cloudflare { .. } => "cloudflare",
            HostRef::Sftp { .. } => "sftp",
            HostRef::WebDav { .. } => "webdav",
            HostRef::S3 { .. } => "s3",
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

        HostRef::Sftp { host: server, user, port, path, .. } => {
            if !ssh_word_ok(server, true) {
                return Err(HostError("the SFTP host must be a name or address of letters, digits, . - _ and :, not starting with -".to_owned()));
            }
            if !ssh_word_ok(user, false) {
                return Err(HostError("the SFTP user name must be letters, digits, . - and _, not starting with -".to_owned()));
            }
            if *port == 0 {
                return Err(HostError("the SFTP port must be 1 to 65535".to_owned()));
            }
            if !remote_path_ok(path, MAX_REMOTE_PATH_CHARS, true) || path.starts_with('-') {
                return Err(HostError(
                    "the SFTP folder must be at most 1024 characters, with no control characters, no .. and not starting with -".to_owned(),
                ));
            }
        }
        HostRef::WebDav { url, user, .. } => {
            if !address_ok(url) {
                return Err(HostError(
                    "the WebDAV address must start with https:// (http:// only for this computer), with no user name, spaces, ? or #".to_owned(),
                ));
            }
            if user.chars().count() > MAX_NAME_CHARS || user.chars().any(char::is_control) {
                return Err(HostError("the WebDAV user name must be at most 253 characters with no control characters".to_owned()));
            }
        }
        HostRef::S3 { endpoint, region, bucket, prefix, .. } => {
            if !address_ok(endpoint) || endpoint.trim_end_matches('/').rsplit("://").next().unwrap_or_default().contains('/') {
                return Err(HostError("the bucket's endpoint must be an address like https://s3.example.com, with no folder after it".to_owned()));
            }
            if region.is_empty() || region.len() > 64 || !region.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') {
                return Err(HostError("the region must be 1 to 64 characters of a-z, 0-9 and -".to_owned()));
            }
            if bucket.len() < 3
                || bucket.len() > 63
                || !bucket.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'.')
                || bucket.starts_with(['-', '.'])
                || bucket.ends_with(['-', '.'])
            {
                return Err(HostError(
                    "the bucket's name must be 3 to 63 characters of a-z, 0-9, - and ., not starting or ending with - or .".to_owned(),
                ));
            }
            if !remote_path_ok(prefix, MAX_REMOTE_PATH_CHARS, true) || prefix.starts_with('/') || prefix.contains("//") || prefix.contains('\\') {
                return Err(HostError(
                    "the key prefix must be at most 1024 characters, with no control characters, no .., no // and not starting with /".to_owned(),
                ));
            }
        }
    }
    Ok(())
}

/// `text` is a plain remote path: no control characters (a newline would end a command), at most `max` characters, and
/// no `..` part. An empty path is allowed only when `empty_ok`.
fn remote_path_ok(text: &str, max: usize, empty_ok: bool) -> bool {
    (empty_ok || !text.is_empty()) && text.chars().count() <= max && !text.chars().any(char::is_control) && !text.split('/').any(|part| part == "..")
}

/// `text` is an address WebCraft may use: `https://`, or `http://` only to this computer (a local test server), with no
/// user name or password in it, no spaces or control characters, and no query or fragment.
fn address_ok(text: &str) -> bool {
    if text.is_empty() || text.chars().count() > MAX_HOST_URL_CHARS || text.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return false;
    }
    if text.contains('?') || text.contains('#') || text.contains('\\') {
        return false;
    }
    let (secure, rest) = if let Some(rest) = text.strip_prefix("https://") {
        (true, rest)
    } else if let Some(rest) = text.strip_prefix("http://") {
        (false, rest)
    } else {
        return false;
    };
    let authority = rest.split('/').next().unwrap_or_default();
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    let host = if let Some(v6) = authority.strip_prefix('[') {
        v6.split(']').next().unwrap_or_default()
    } else {
        authority.split(':').next().unwrap_or_default()
    };
    secure || matches!(host, "localhost" | "127.0.0.1" | "::1")
}

fn ssh_word_ok(text: &str, allow_colon: bool) -> bool {
    !text.is_empty()
        && text.len() <= MAX_NAME_CHARS
        && !text.starts_with('-')
        && text.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_') || (allow_colon && b == b':'))
}

/// Checks the site's host, when it has one.
pub fn site_host_ok(site: &Site) -> Result<(), HostError> {
    match &site.host {
        Some(host) => host_ref_ok(host),
        None => Ok(()),
    }
}
