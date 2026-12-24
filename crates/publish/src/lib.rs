//! Publishing a WebCraft site (`docs/design.md` §14.5): a **draft** (a private link with the review layer), a person
//! **promotes** it to live, every was_live version is kept, and any can be **restored**.
//!
//! A host is a provider behind two small traits:
//!
//! - [`Host`] is what anyone may call, a person at the command line or an agent: make a draft, list the versions, read
//!   the notes that came back.
//! - [`Approve`] is what only the editor window's confirmed button calls: go live, and put an earlier version back.
//!   Nothing outside `webcraft-ui` names it: `webcraft-cli` and `webcraft-mcp` are tested not to.
//!
//! Providers: [`cloudflare`] (one Worker for the site) and the hosts that just hold files, which share [`files::FilesHost`] over a
//! [`store::Store`]: [`folder`] (any host that syncs a folder), [`sftp`], [`webdav`] and [`s3`]. A provider says
//! what it can do ([`Can`]) and the editor offers only that.
//!
//! This crate does network and keychain work, which `export` and `edit` must never do. Secrets go through
//! `craft-suite-account`'s [`TokenStore`] and [`Secret`] and nowhere else: see [`secrets`].
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod api;
pub mod browser;
pub mod cloudflare;
pub mod files;
pub mod folder;
pub mod forgejo;
pub mod git;
pub mod github;
mod limits;
pub mod local;
pub mod n3xu5;
pub mod netlify;
pub mod notes;
pub mod oidc;
pub mod s3;
pub mod secrets;
pub mod sftp;
mod status;
pub use status::approval_words;
pub mod store;
mod web;
pub mod webdav;
mod work;

use std::fmt;

pub use craft_suite_account::{Keychain, Memory, Secret, TokenStore};
pub use local::read_site_file;
pub use secrets::Timed;
pub use webcraft_check::{CertificateState, FlowCounts, PageReport, Report, RobotsState, ServedStatus, StatusV1, outbox_limit};
pub use webcraft_export::OutFile;
pub use webcraft_model::HostRef;
pub use work::{HostFile, Reply, Request, Setup, assets_of, capabilities_of, holds_files, make_draft, open, open_for_reading, perform};

/// What a provider can do. The editor offers only these.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Can {
    /// Makes a private draft with a link.
    pub draft: bool,
    /// Makes a draft the live site.
    pub promote: bool,
    /// Lists the versions.
    pub versions: bool,
    /// Puts an earlier version back.
    pub restore: bool,
    /// Gives back the notes the review layer collected.
    pub notes: bool,
}

/// A local file of the site's folder that the pages refer to (a picture, a video's poster, a font file, a file a link points at),
/// read by the caller from the folder and so already vetted: `path` is relative to the site, with `/`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asset {
    pub path: String,
    pub bytes: Vec<u8>,
}

/// What a draft is built from: the plain site (what goes live) and the review build (what the person is shown).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DraftBuild {
    /// The plain HTML export: what the draft becomes when it is made live. Review marks are not in it.
    pub live: Vec<OutFile>,
    /// The review build (`webcraft_export::review`), with the addresses [`Host::addresses`] gave.
    pub review: Vec<OutFile>,
    /// The local files the pages refer to. A host puts each beside the pages, at the same path, in both builds, so the draft
    /// shows them and the live site keeps them.
    pub assets: Vec<Asset>,
}

/// Where WebCraft's own parts live on a host: an asset may not be put there.
const RESERVED: [&str; 4] = ["_webcraft", "_draft", "_n3xu5", ".webcraft-host"];

impl DraftBuild {
    /// Checks the assets before any host writes anything: at most [`webcraft_export::MAX_ASSET_FILES`] of them and
    /// [`webcraft_export::MAX_ASSET_BYTES`] bytes, each a plain relative path of at most 25 MB, none twice, none with the name
    /// of a page or WebCraft's own part of the host.
    pub fn check_assets(&self) -> Result<(), PublishError> {
        if self.assets.len() > webcraft_export::MAX_ASSET_FILES {
            return Err(PublishError::new(format!(
                "The site refers to {} files besides its pages; WebCraft carries at most {}.",
                self.assets.len(),
                webcraft_export::MAX_ASSET_FILES
            )));
        }
        let mut seen = std::collections::BTreeSet::new();
        let mut total = 0u64;
        for asset in &self.assets {
            store::path_ok(&asset.path)?;
            let len = u64::try_from(asset.bytes.len()).unwrap_or(u64::MAX);
            if len > store::MAX_FILE_BYTES {
                return Err(store::too_large(&asset.path, asset.bytes.len()));
            }
            total = total.saturating_add(len);
            let first = asset.path.split('/').next().unwrap_or("");
            let named = self.live.iter().chain(self.review.iter()).any(|f| f.path == asset.path);
            if RESERVED.contains(&first) || named || !seen.insert(asset.path.as_str()) {
                return Err(PublishError::new(format!(
                    "The file {} has the name of one of WebCraft's own files, so it can't be published.",
                    asset.path
                )));
            }
        }
        if total > webcraft_export::MAX_ASSET_BYTES {
            return Err(PublishError::new(format!(
                "The files the site refers to come to more than {} MB, which is more than WebCraft carries.",
                webcraft_export::MAX_ASSET_BYTES / 1_000_000
            )));
        }
        Ok(())
    }

    /// Every file of the plain build, pages and assets, as bytes.
    pub(crate) fn live_blobs(&self) -> Vec<Asset> {
        self.blobs(&self.live)
    }

    /// Every file of the review build, pages and assets, as bytes.
    pub(crate) fn review_blobs(&self) -> Vec<Asset> {
        self.blobs(&self.review)
    }

    /// The review build with its status page (if it has one) saying which draft it is, for a host that has chosen the number.
    pub(crate) fn review_numbered(&self, label: &str) -> Vec<OutFile> {
        webcraft_export::number_status(&self.review, label)
    }

    /// [`DraftBuild::review_blobs`] for a draft that has been numbered.
    pub(crate) fn review_blobs_numbered(&self, label: &str) -> Vec<Asset> {
        self.blobs(&self.review_numbered(label))
    }

    fn blobs(&self, pages: &[OutFile]) -> Vec<Asset> {
        pages.iter().map(|f| Asset { path: f.path.clone(), bytes: f.contents.clone().into_bytes() }).chain(self.assets.iter().cloned()).collect()
    }
}

/// A draft that was made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
    /// What [`Approve::promote`] takes.
    pub id: String,
    /// What a person calls it ("4" in "draft 4").
    pub label: String,
    /// The private link to open. For a folder, the path of the draft's folder; for Cloudflare, an address.
    pub url: String,
}

/// One version of the site that the host keeps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    /// What [`Approve::restore`] and [`Approve::promote`] take.
    pub id: String,
    /// What a person calls it.
    pub label: String,
    /// When it was made, as RFC 3339, or empty when the host doesn't say.
    pub when: String,
    /// It is the live site now.
    pub live: bool,
    /// It has been live. A version that has not is a draft that is waiting for approval.
    pub was_live: bool,
}

/// Where a draft's review layer sends notes and files, or `None` for a host that doesn't take them (the layer then
/// saves a notes file, which the reader emails).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Addresses {
    pub notes: Option<String>,
    pub uploads: Option<String>,
}

/// A snapshot of notes the host kept: its id and the JSON text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteFile {
    pub id: String,
    pub json: String,
}

/// Why something failed, as a plain sentence a person can act on. It never holds a secret: see [`secrets::redact`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublishError {
    sentence: String,
    no_worker: bool,
    sign_in: bool,
}

impl PublishError {
    /// An error from a sentence. Anything that might quote a request or a response goes through
    /// [`PublishError::clean`] instead.
    pub fn new(sentence: impl Into<String>) -> PublishError {
        PublishError { sentence: sentence.into(), no_worker: false, sign_in: false }
    }

    /// The Cloudflare account has no Worker of the name yet: [`Approve::set_up`] makes one.
    pub fn no_worker(sentence: impl Into<String>) -> PublishError {
        PublishError { sentence: sentence.into(), no_worker: true, sign_in: false }
    }

    /// The n3xu5 sign-in has ended or isn't there: the window offers to sign in again.
    pub(crate) fn set_needs_sign_in(&mut self) {
        self.sign_in = true;
    }

    /// Whether the person has to sign in to the host again (an n3xu5 token that ended).
    pub fn needs_sign_in(&self) -> bool {
        self.sign_in
    }

    /// Whether the host needs setting up first ([`Approve::set_up`]).
    pub fn needs_set_up(&self) -> bool {
        self.no_worker
    }

    /// An error from text that came from outside (a response, an operating system message): control characters are
    /// dropped, it is cut to a sentence's length, and every secret in `secrets` and every `Bearer …` is blanked.
    pub fn clean(prefix: &str, outside: &str, secrets: &[&Secret]) -> PublishError {
        let outside = secrets::redact(outside, secrets);
        PublishError::new(format!("{prefix}{outside}"))
    }

    /// The sentence.
    pub fn sentence(&self) -> &str {
        &self.sentence
    }
}

impl fmt::Display for PublishError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.sentence)
    }
}

impl std::error::Error for PublishError {}

/// What anyone may do with a host.
pub trait Host {
    /// What this provider can do.
    fn capabilities(&self) -> Can;
    /// "a folder", "Cloudflare, Worker chair-co": for a person to read. No secret.
    fn describe(&self) -> String;
    /// Where the review layer of a draft sends notes and files.
    fn addresses(&self) -> Addresses;
    /// Where people see the live site, when the provider itself can tell (WC-22b2): Netlify from its site, n3xu5 from the member
    /// site, Cloudflare from the account's workers.dev name. A host that only holds files can't, and says `None`. The answer is
    /// only ever a plain `https://` or `http://` address ([`webcraft_model::public_address_ok`]).
    fn public_address(&mut self) -> Option<String> {
        None
    }
    /// Checks that the host can be reached and used; says what it found, in a sentence.
    fn test(&mut self) -> Result<String, PublishError>;
    /// Puts a draft up and gives its link. Changes nothing that is live.
    fn draft(&mut self, build: &DraftBuild) -> Result<Draft, PublishError>;
    /// The versions the host keeps, newest first, with the live one marked.
    fn versions(&mut self) -> Result<Vec<Version>, PublishError>;
    /// The snapshots of notes stored after `since` (an RFC 3339 time), oldest first.
    fn notes(&mut self, since: Option<&str>) -> Result<Vec<NoteFile>, PublishError>;
    /// A file a reader added, by the key its snapshot holds.
    fn upload(&mut self, key: &str) -> Result<Vec<u8>, PublishError>;
}

/// What only a person, through the editor window's confirmed button, may do. The editor's confirmation names what goes
/// live ("Make draft 4 of Chair Co. the live site?") before it calls these. No command line and no agent tool does.
pub trait Approve: Host {
    /// Makes the draft the live site, keeping the version it replaced. A host whose own people make versions live (n3xu5) only
    /// *asks*: the answer is [`Outcome::Asked`] and nothing has changed yet.
    fn promote(&mut self, draft_id: &str) -> Result<Outcome, PublishError>;
    /// Puts an earlier version back as the live site, or asks for it, as [`Approve::promote`] does.
    fn restore(&mut self, version_id: &str) -> Result<Outcome, PublishError>;
    /// Where a request for a version to go live stands ([`Outcome::Asked`]'s `request`). Only a host that asks has one.
    fn decision(&mut self, _request: &str) -> Result<Decision, PublishError> {
        Err(PublishError::new("This host makes a version live at once; it has no request to look at."))
    }
    /// Makes what the host needs before the first draft, when [`PublishError::needs_set_up`] said so (a Cloudflare
    /// Worker that doesn't exist yet). It puts a placeholder page live, which is why it is the person's to confirm.
    fn set_up(&mut self) -> Result<(), PublishError> {
        Ok(())
    }
}

/// What [`Approve::promote`] and [`Approve::restore`] came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The version is the live site now.
    Live,
    /// The host made a request and changed nothing: a person with the right to make it live does that on the host's own page
    /// (n3xu5, MEMBER-SITES §9). The window opens `approve` in the browser and looks at the request every few seconds
    /// ([`Approve::decision`]).
    Asked {
        /// The page where an owner approves: an address on the host's own origin, built by WebCraft.
        approve: String,
        /// The request's number, for [`Approve::decision`].
        request: String,
    },
}

/// Where a request to make a version live stands on the host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    /// Nobody has decided yet.
    Pending,
    /// An owner made it live.
    Approved,
    /// An owner said not yet.
    Declined,
    /// A newer request for the same site took its place.
    Superseded,
    /// Nobody decided in time.
    Expired,
}

/// A host with everything, which only the window's confirmed button holds.
pub trait Provider: Approve {}
impl<T: Approve> Provider for T {}

/// The current time as RFC 3339, in UTC. Not a calendar: `chrono` does the conversion.
pub(crate) fn now_rfc3339() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    chrono::DateTime::from_timestamp(i64::try_from(secs).unwrap_or(0), 0)
        .map_or_else(String::new, |t| t.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
}

/// Why a path in a file list can't be written: empty, absolute, with `..`, a backslash, a NUL or a control character.
pub(crate) fn relative_path_ok(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 512
        && !path.starts_with('/')
        && !path.contains('\\')
        && !path.chars().any(char::is_control)
        && path.split('/').all(|part| !part.is_empty() && part != "." && part != "..")
}

/// A random lowercase hex string of `bytes` random bytes. An error sentence if the system has no randomness.
pub(crate) fn random_hex(bytes: usize) -> Result<String, PublishError> {
    let mut raw = vec![0u8; bytes];
    getrandom::fill(&mut raw).map_err(|_| PublishError::new("This computer couldn't give WebCraft random numbers, so it can't make a key."))?;
    Ok(raw.iter().map(|b| format!("{b:02x}")).collect())
}
