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
/// The largest n3xu5 site number (it is a database row number there; this keeps it exact in JSON).
pub const MAX_N3XU5_SITE: u64 = 9_007_199_254_740_991;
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
        /// Where people see the live site (WC-22b2); `None` when not known.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        public: Option<String>,
    },
    /// One Cloudflare Worker for the site, on the account the token can reach.
    Cloudflare {
        id: String,
        account: String,
        worker: String,
        /// Where people see the live site (WC-22b2); `None` when not known.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        public: Option<String>,
    },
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
        /// Where people see the live site (WC-22b2); `None` when not known.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        public: Option<String>,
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
        /// Where people see the live site (WC-22b2); `None` when not known.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        public: Option<String>,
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
        /// Where people see the live site (WC-22b2); `None` when not known.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        public: Option<String>,
    },
    /// A branch of a GitHub repository that GitHub Pages serves (WC-16f2). The site is at the top of `folder` (empty: the
    /// repository's top; GitHub Pages serves the top or `docs`). The access token is in the keychain. Always live at the top.
    #[serde(rename = "github")]
    GitHub {
        id: String,
        owner: String,
        repo: String,
        branch: String,
        #[serde(default)]
        folder: String,
        #[serde(default, skip_serializing_if = "is_false")]
        gate: bool,
        /// Where people see the live site (WC-22b2); `None` when not known.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        public: Option<String>,
    },
    /// A branch of a repository on a Forgejo or Gitea server (Codeberg, or one's own), which its pages feature serves
    /// (WC-16f2). `base` is the server's address. The access token is in the keychain. Always live at the top.
    Forgejo {
        id: String,
        base: String,
        owner: String,
        repo: String,
        branch: String,
        #[serde(default)]
        folder: String,
        #[serde(default, skip_serializing_if = "is_false")]
        gate: bool,
        /// Where people see the live site (WC-22b2); `None` when not known.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        public: Option<String>,
    },
    /// A Netlify site (WC-16f2). `site` is its id or its name as Netlify accepts it. Netlify's deploys are its versions. The
    /// personal access token is in the keychain.
    Netlify {
        id: String,
        site: String,
        #[serde(default, skip_serializing_if = "is_false")]
        gate: bool,
        /// Where people see the live site (WC-22b2); `None` when not known.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        public: Option<String>,
    },
    /// A member site on n3xu5 (WC-16g, n3xu5-rs `docs/design/MEMBER-SITES.md`). `issuer` is the sign-in server (`https://sso.n3xu5.art`),
    /// `api` the co-op's address (`https://n3xu5.art`), `site` n3xu5's number for the site and `name` its name, for people to read.
    /// The sign-in token (one hour, for this one site) and when it ends are in the keychain. Both addresses are `https`, except for
    /// this computer and names ending `.test`, so a local n3xu5d can be tried. n3xu5 keeps no shared word for drafts.
    #[serde(rename = "n3xu5")]
    N3xu5 {
        id: String,
        issuer: String,
        api: String,
        site: u64,
        #[serde(default)]
        name: String,
        /// Where people see the live site (WC-22b2); `None` when not known.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        public: Option<String>,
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
            | HostRef::S3 { id, .. }
            | HostRef::GitHub { id, .. }
            | HostRef::Forgejo { id, .. }
            | HostRef::Netlify { id, .. }
            | HostRef::N3xu5 { id, .. } => id,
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
            HostRef::GitHub { .. } | HostRef::Forgejo { .. } => true,
            HostRef::Cloudflare { .. } | HostRef::Netlify { .. } | HostRef::N3xu5 { .. } => false,
        }
    }

    /// Whether a shared word for drafts is kept in the keychain.
    pub fn has_gate(&self) -> bool {
        match self {
            HostRef::Folder { gate, .. }
            | HostRef::Sftp { gate, .. }
            | HostRef::WebDav { gate, .. }
            | HostRef::S3 { gate, .. }
            | HostRef::GitHub { gate, .. }
            | HostRef::Forgejo { gate, .. }
            | HostRef::Netlify { gate, .. } => *gate,
            HostRef::Cloudflare { .. } => true,
            HostRef::N3xu5 { .. } => false,
        }
    }

    /// The address people see the live site at, as the site file holds it: set when the provider reported it or the person typed it.
    pub fn public(&self) -> Option<&str> {
        match self {
            HostRef::Folder { public, .. }
            | HostRef::Cloudflare { public, .. }
            | HostRef::Sftp { public, .. }
            | HostRef::WebDav { public, .. }
            | HostRef::S3 { public, .. }
            | HostRef::GitHub { public, .. }
            | HostRef::Forgejo { public, .. }
            | HostRef::Netlify { public, .. }
            | HostRef::N3xu5 { public, .. } => public.as_deref(),
        }
    }

    /// Replaces the public address (not checked here; [`host_ref_ok`] and [`public_address_ok`] check it).
    pub fn set_public(&mut self, address: Option<String>) {
        match self {
            HostRef::Folder { public, .. }
            | HostRef::Cloudflare { public, .. }
            | HostRef::Sftp { public, .. }
            | HostRef::WebDav { public, .. }
            | HostRef::S3 { public, .. }
            | HostRef::GitHub { public, .. }
            | HostRef::Forgejo { public, .. }
            | HostRef::Netlify { public, .. }
            | HostRef::N3xu5 { public, .. } => *public = address,
        }
    }

    /// The address a provider's settings alone give, with nothing asked of the network: a GitHub Pages branch is at
    /// `owner.github.io`, and a branch on Codeberg's pages at `owner.codeberg.page`. Every other provider returns `None`
    /// (Netlify, n3xu5 and Cloudflare report theirs when connected; a folder, SFTP, WebDAV or S3 can't know it).
    pub fn derived_public(&self) -> Option<String> {
        match self {
            HostRef::GitHub { owner, repo, .. } if !owner.is_empty() && !repo.is_empty() => {
                if repo.eq_ignore_ascii_case(&format!("{owner}.github.io")) {
                    Some(format!("https://{owner}.github.io/"))
                } else {
                    Some(format!("https://{owner}.github.io/{repo}/"))
                }
            }
            HostRef::Forgejo { base, owner, repo, branch, .. }
                if !owner.is_empty() && base.trim_end_matches('/').eq_ignore_ascii_case("https://codeberg.org") =>
            {
                // Codeberg Pages: a repository named `pages` is the owner's top; any other repository's `pages` branch is under its name.
                if repo == "pages" {
                    Some(format!("https://{}.codeberg.page/", owner.to_ascii_lowercase()))
                } else if branch == "pages" {
                    Some(format!("https://{}.codeberg.page/{repo}/", owner.to_ascii_lowercase()))
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    /// Where people see the live site: the stored address, else what the settings give ([`HostRef::derived_public`]), so a site file
    /// made before addresses were kept still has a GitHub Pages address.
    pub fn public_address(&self) -> Option<String> {
        self.public().map(str::to_owned).or_else(|| self.derived_public())
    }

    /// The provider's short name, used in keychain handles.
    pub fn provider(&self) -> &'static str {
        match self {
            HostRef::Folder { .. } => "folder",
            HostRef::Cloudflare { .. } => "cloudflare",
            HostRef::Sftp { .. } => "sftp",
            HostRef::WebDav { .. } => "webdav",
            HostRef::S3 { .. } => "s3",
            HostRef::GitHub { .. } => "github",
            HostRef::Forgejo { .. } => "forgejo",
            HostRef::Netlify { .. } => "netlify",
            HostRef::N3xu5 { .. } => "n3xu5",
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
    if let Some(public) = host.public()
        && !public_address_ok(public)
    {
        return Err(HostError(PUBLIC_ADDRESS_SENTENCE.to_owned()));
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
        HostRef::GitHub { owner, repo, branch, folder, .. } => {
            if !github_owner_ok(owner) {
                return Err(HostError(
                    "the GitHub owner must be 1 to 39 characters of letters, digits and -, not starting or ending with -".to_owned(),
                ));
            }
            check_repo_branch_folder(repo, branch, folder)?;
        }
        HostRef::Forgejo { base, owner, repo, branch, folder, .. } => {
            if !address_ok(base) {
                return Err(HostError(
                    "the server's address must start with https:// (http:// only for this computer), with no user name, spaces, ? or #".to_owned(),
                ));
            }
            if !forge_name_ok(owner) {
                return Err(HostError("the owner must be 1 to 100 characters of letters, digits, - . and _, not starting with - or .".to_owned()));
            }
            check_repo_branch_folder(repo, branch, folder)?;
        }
        HostRef::Netlify { site, .. } => {
            if !netlify_site_ok(site) {
                return Err(HostError(
                    "the Netlify site must be its id or name: 1 to 253 characters of letters, digits, - and ., not starting with - or .".to_owned(),
                ));
            }
        }
        HostRef::N3xu5 { issuer, api, site, name, .. } => {
            if !n3xu5_address_ok(issuer) {
                return Err(HostError(
                    "the n3xu5 sign-in address must be an origin like https://sso.n3xu5.art (http:// only for this computer and names ending .test), with no path, user name, spaces, ? or #".to_owned(),
                ));
            }
            if !n3xu5_address_ok(api) {
                return Err(HostError(
                    "the n3xu5 address must be an origin like https://n3xu5.art (http:// only for this computer and names ending .test), with no path, user name, spaces, ? or #".to_owned(),
                ));
            }
            if *site == 0 || *site > MAX_N3XU5_SITE {
                return Err(HostError("the n3xu5 site number must be a positive whole number".to_owned()));
            }
            if name.chars().count() > MAX_NAME_CHARS || name.chars().any(char::is_control) {
                return Err(HostError("the n3xu5 site's name must be at most 253 characters with no control characters".to_owned()));
            }
        }
    }
    Ok(())
}

/// Said when a public address is refused.
pub const PUBLIC_ADDRESS_SENTENCE: &str =
    "the public address must start with https:// or http://, with a name after it and no user name, password, spaces, ? or #";

/// `text` can be a site's public address: `https://` or `http://`, a host name or address, an optional port and path, and no user
/// name or password (so no `@`), spaces, control characters, query or fragment. It is only ever read, never signed in to.
pub fn public_address_ok(text: &str) -> bool {
    if text.is_empty() || text.chars().count() > MAX_HOST_URL_CHARS || text.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return false;
    }
    if text.contains(['?', '#', '\\', '@']) {
        return false;
    }
    let Some(rest) = text.strip_prefix("https://").or_else(|| text.strip_prefix("http://")) else {
        return false;
    };
    let authority = rest.split('/').next().unwrap_or_default();
    let (host, port) = if let Some(v6) = authority.strip_prefix('[') {
        let Some((inside, after)) = v6.split_once(']') else { return false };
        (inside, after.strip_prefix(':').unwrap_or(after))
    } else {
        authority.split_once(':').unwrap_or((authority, ""))
    };
    !host.is_empty()
        && host.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b':'))
        && !host.starts_with(['-', '.'])
        && port.bytes().all(|b| b.is_ascii_digit())
        && port.len() <= 5
}

fn check_repo_branch_folder(repo: &str, branch: &str, folder: &str) -> Result<(), HostError> {
    if !repo_name_ok(repo) {
        return Err(HostError("the repository's name must be 1 to 100 characters of letters, digits, - . and _, and not . or ..".to_owned()));
    }
    if !branch_ok(branch) {
        return Err(HostError(
            "the branch's name must be a name git accepts: no .., no spaces or control characters, none of ~ ^ : ? * [ \\, not starting with - or ending with .lock or /".to_owned(),
        ));
    }
    if !folder_ok(folder) {
        return Err(HostError(
            "the folder in the repository must be at most 255 characters with no control characters, no .., no // and not starting with - or /"
                .to_owned(),
        ));
    }
    Ok(())
}

/// A GitHub account name: letters, digits and single hyphens inside, at most 39.
fn github_owner_ok(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 39
        && !text.starts_with('-')
        && !text.ends_with('-')
        && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// A Forgejo or Gitea user or organisation name.
fn forge_name_ok(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 100
        && !text.starts_with(['-', '.'])
        && text.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_'))
}

/// A repository's name on any of the services: letters, digits, `-`, `.` and `_`, and not `.` or `..`.
fn repo_name_ok(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 100
        && text != "."
        && text != ".."
        && text.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_'))
}

/// A branch name as git accepts one (`git check-ref-format`), and also not starting with `-`, so it can never be read as an option.
fn branch_ok(text: &str) -> bool {
    if text.is_empty() || text.len() > 255 || text == "@" || text.starts_with(['-', '/']) || text.ends_with(['/', '.']) {
        return false;
    }
    if text.contains("..") || text.contains("//") || text.contains("@{") || text.ends_with(".lock") {
        return false;
    }
    if text.chars().any(|c| c.is_control() || c.is_whitespace() || matches!(c, '~' | '^' | ':' | '?' | '*' | '[' | '\\')) {
        return false;
    }
    text.split('/').all(|part| !part.starts_with('.') && !part.ends_with(".lock"))
}

/// The folder of a repository the site is at the top of: empty, or a relative path.
fn folder_ok(text: &str) -> bool {
    text.is_empty()
        || (text.len() <= 255
            && !text.starts_with(['-', '/'])
            && !text.ends_with('/')
            && !text.contains("//")
            && !text.contains('\\')
            && !text.chars().any(char::is_control)
            && !text.split('/').any(|part| part == ".." || part == "." || part.eq_ignore_ascii_case(".git")))
}

/// A Netlify site id (a UUID) or name or domain.
fn netlify_site_ok(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 253
        && !text.starts_with(['-', '.'])
        && text.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.'))
}

/// An n3xu5 address: an origin (scheme, host and optional port, nothing after), `https://`, or `http://` only for this computer
/// (`127.0.0.1`, `[::1]`) and names ending `.test`, which are for trying a local n3xu5d.
fn n3xu5_address_ok(text: &str) -> bool {
    if !address_ok_with(text, true) {
        return false;
    }
    let rest = text.split_once("://").map_or("", |(_, rest)| rest);
    !rest.contains('/')
}

/// `text` is a plain remote path: no control characters (a newline would end a command), at most `max` characters, and
/// no `..` part. An empty path is allowed only when `empty_ok`.
fn remote_path_ok(text: &str, max: usize, empty_ok: bool) -> bool {
    (empty_ok || !text.is_empty()) && text.chars().count() <= max && !text.chars().any(char::is_control) && !text.split('/').any(|part| part == "..")
}

/// `text` is an address WebCraft may use: `https://`, or `http://` only to this computer (a local test server), with no
/// user name or password in it, no spaces or control characters, and no query or fragment.
fn address_ok(text: &str) -> bool {
    address_ok_with(text, false)
}

/// [`address_ok`], and with `test_names` also `http://` to a name ending `.test`.
fn address_ok_with(text: &str, test_names: bool) -> bool {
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
    if test_names {
        // n3xu5: this computer by its address (never by the bare name `localhost`), a name ending `.test`, or a name ending
        // `.localhost`, which RFC 6761 keeps on this computer (a local n3xu5d's tenants and its draft hosts are such names).
        let under = |suffix: &str| host.len() > suffix.len() && host.to_ascii_lowercase().ends_with(suffix);
        secure || matches!(host, "127.0.0.1" | "::1") || under(".test") || under(".localhost")
    } else {
        secure || matches!(host, "localhost" | "127.0.0.1" | "::1")
    }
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
