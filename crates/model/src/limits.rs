//! The limits WebCraft keeps on this machine against hostile files and hostile hosts (design §38, D2): the `[limits]` section of
//! the app's `config.toml`. The person running WebCraft is the operator here, so each limit is theirs: today's value by default,
//! 0 for no limit, so only the machine bounds that work.
//!
//! The desktop app, the web build and the command line read the section once at start and [`install`] it; the code that keeps a
//! limit asks [`current`]. A program that installs nothing keeps the defaults. One process has one settings file, so the limits are
//! the process's; `webcraft-cli serve` keeps its own, per server, in `limits.toml` (`webcraft_serve::Limits`).
//!
//! Limits that are a format's or a standard's, or that keep a promise (a key file's size, the least length of a passphrase), are
//! not here: they stay fixed where they are.

use std::sync::{Arc, RwLock};

use serde::{Deserialize, Serialize};

/// 1 MiB.
const MIB: u64 = 1024 * 1024;

/// Every limit in `[limits]`, by table.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
#[serde(default)]
pub struct AppLimits {
    /// `[limits.files]`: files read from this machine.
    pub files: FileLimits,
    /// `[limits.agents]`: what an agent sends the open window, and what the window answers.
    pub agents: AgentLimits,
    /// `[limits.import]`: sites and projects opened from folders, and the code and styles in them.
    pub import: ImportLimits,
    /// `[limits.publish]`: what hosts answer when a site is published, read back or listed.
    pub publish: PublishLimits,
    /// `[limits.check]`: checking a live site, which is someone else's server.
    pub check: CheckLimits,
    /// `[limits.notes]`: the notes readers send back from a review.
    pub notes: NotesLimits,
}

/// `[limits.publish]`. A host's own limits (the largest file Cloudflare or n3xu5 takes) are the host's, not ours, and stay fixed.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct PublishLimits {
    /// `file_bytes`: the largest file read back from a host (40,000,000).
    pub file_bytes: u64,
    /// `answer_bytes`: the largest answer a host's API gives (40 MiB; a tree of 100,000 entries is about 20 MB).
    pub answer_bytes: u64,
    /// `listing_bytes`: the largest page of a listing, from S3 or over SFTP (16 MiB).
    pub listing_bytes: u64,
    /// `listing_pages`: the most pages of a listing read, from S3 or Forgejo (200).
    pub listing_pages: u64,
    /// `listing_depth`: how many folders deep a listing goes, over SFTP or WebDAV (32).
    pub listing_depth: u64,
    /// `netlify_pages`: the most pages of a Netlify site's deploys read (5, a hundred each).
    pub netlify_pages: u64,
    /// `version_pages`: the most pages of a site's versions read from n3xu5 (50).
    pub version_pages: u64,
    /// `note_pages`: the most pages of a site's notes read from n3xu5 (100).
    pub note_pages: u64,
    /// `index_entries`: the most versions in the index kept in a folder of versions (10,000).
    pub index_entries: u64,
    /// `index_bytes`: the largest index of versions read (4,000,000).
    pub index_bytes: u64,
    /// `inlined_bytes`: the most pictures written into one page of notes (24 MiB).
    pub inlined_bytes: u64,
    /// `sign_in_answer_bytes`: the largest answer a sign-in provider gives while publishing (256 KiB).
    pub sign_in_answer_bytes: u64,
}

impl Default for PublishLimits {
    fn default() -> Self {
        Self {
            file_bytes: 40_000_000,
            answer_bytes: 40 * MIB,
            listing_bytes: 16 * MIB,
            listing_pages: 200,
            listing_depth: 32,
            netlify_pages: 5,
            version_pages: 50,
            note_pages: 100,
            index_entries: 10_000,
            index_bytes: 4_000_000,
            inlined_bytes: 24 * MIB,
            sign_in_answer_bytes: 256 * 1024,
        }
    }
}

/// `[limits.check]`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct CheckLimits {
    /// `pages`: the most pages of a live site checked (500).
    pub pages: u64,
    /// `refs_per_page`: the most links and pictures followed from one page (5000).
    pub refs_per_page: u64,
    /// `robots_bytes`: the largest `robots.txt` read (512 KiB).
    pub robots_bytes: u64,
    /// `outbox`: the messages a served site's outbox may hold, to judge how full it is (10,000, as `serve`'s default).
    pub outbox: u64,
}

impl Default for CheckLimits {
    fn default() -> Self {
        Self { pages: 500, refs_per_page: 5000, robots_bytes: 512 * 1024, outbox: 10_000 }
    }
}

/// `[limits.notes]`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct NotesLimits {
    /// `file_bytes`: the largest file of notes opened (40,000,000).
    pub file_bytes: u64,
    /// `open_bytes`: the most pictures the notes open at once may hold (200,000,000).
    pub open_bytes: u64,
}

impl Default for NotesLimits {
    fn default() -> Self {
        Self { file_bytes: 40_000_000, open_bytes: 200_000_000 }
    }
}

/// `[limits.import]`. How deep brackets, open elements and components nest stays fixed: each level costs stack, and past the
/// stack the program stops rather than slows, so those limits are the machine's already.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct ImportLimits {
    /// `folder_pages`: the most pages read from a folder of HTML (500).
    pub folder_pages: u64,
    /// `folder_bytes`: the most bytes read from a folder in all (64 MiB).
    pub folder_bytes: u64,
    /// `project_files`: the most files of a project (Next.js, Astro and the like) read (2000).
    pub project_files: u64,
    /// `project_file_bytes`: the largest file of a project read (1 MiB).
    pub project_file_bytes: u64,
    /// `project_entries`: the most folder entries looked at in a project (20,000).
    pub project_entries: u64,
    /// `jsx_bytes`: the largest file read as code (128 KiB). Its parsing thread is given stack for the deepest nesting a file this
    /// size can have, so 0 means as large as there is room for that thread.
    pub jsx_bytes: u64,
    /// `work`: the steps one file's components may take to be followed (4,000,000).
    pub work: u64,
    /// `css_work`: the steps the style cascade may take for one page (16 Mi).
    pub css_work: u64,
    /// `css_classes`: the most classes of one element the cascade looks at (32).
    pub css_classes: u64,
    /// `tailwind_classes`: the most Tailwind classes of one element read (64).
    pub tailwind_classes: u64,
    /// `font_faces`: the most `@font-face` rules read from one sheet (512).
    pub font_faces: u64,
    /// `outline_bytes`: the largest OPML outline file read (#203f, 4 MiB).
    pub outline_bytes: u64,
}

impl Default for ImportLimits {
    fn default() -> Self {
        Self {
            folder_pages: 500,
            folder_bytes: 64 * MIB,
            project_files: 2000,
            project_file_bytes: MIB,
            project_entries: 20_000,
            jsx_bytes: 128 * 1024,
            work: 4_000_000,
            css_work: 16 * MIB,
            css_classes: 32,
            tailwind_classes: 64,
            font_faces: 512,
            outline_bytes: 4 * 1024 * 1024,
        }
    }
}

/// `[limits.files]`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct FileLimits {
    /// `site_bytes`: the largest site file opened (64 MiB).
    pub site_bytes: u64,
    /// `images`: the most pictures listed from a site's `images/` folder (2000).
    pub images: u64,
    /// `image_depth`: how many folders deep `images/` is read (6).
    pub image_depth: u64,
    /// `manifest_bytes`: the largest record of an earlier export read from the folder exported into (4 MiB).
    pub manifest_bytes: u64,
    /// `hashed_bytes`: the largest file in that folder that is hashed to see whether it changed (64 MiB).
    pub hashed_bytes: u64,
    /// `catalog_bytes`: the largest string catalogue `webcraft-cli strings --compare` reads (4 MiB).
    pub catalog_bytes: u64,
}

impl Default for FileLimits {
    fn default() -> Self {
        Self { site_bytes: 64 * MIB, images: 2000, image_depth: 6, manifest_bytes: 4 * MIB, hashed_bytes: 64 * MIB, catalog_bytes: 4 * MIB }
    }
}

/// `[limits.agents]`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct AgentLimits {
    /// `line_bytes`: the longest message line between an agent and the window (4 MiB).
    pub line_bytes: u64,
    /// `path_steps`: the most steps in the path to one element (256).
    pub path_steps: u64,
    /// `text_chars`: the most characters of text an agent may set at once (20,000).
    pub text_chars: u64,
    /// `query_chars`: the longest search an agent may make (200).
    pub query_chars: u64,
    /// `walk`: the most elements one "and what is inside it" walks (5000).
    pub walk: u64,
    /// `elements`: the most elements of a page the window lists for an agent or a check (100,000).
    pub elements: u64,
}

impl Default for AgentLimits {
    fn default() -> Self {
        Self { line_bytes: 4 * MIB, path_steps: 256, text_chars: 20_000, query_chars: 200, walk: 5000, elements: 100_000 }
    }
}

/// A limit as a count to compare with: 0, no limit, is `usize::MAX`.
pub fn most(limit: u64) -> usize {
    if limit == 0 { usize::MAX } else { usize::try_from(limit).unwrap_or(usize::MAX) }
}

/// A limit as bytes to read: 0, no limit, is `u64::MAX`.
pub fn most_bytes(limit: u64) -> u64 {
    if limit == 0 { u64::MAX } else { limit }
}

static INSTALLED: RwLock<Option<Arc<AppLimits>>> = RwLock::new(None);

/// Makes `limits` the ones this process keeps, from now on.
pub fn install(limits: AppLimits) {
    let mut slot = INSTALLED.write().unwrap_or_else(std::sync::PoisonError::into_inner);
    *slot = Some(Arc::new(limits));
}

/// The limits this process keeps: what was installed, else the defaults.
pub fn current() -> Arc<AppLimits> {
    let slot = INSTALLED.read().unwrap_or_else(std::sync::PoisonError::into_inner);
    slot.clone().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_is_no_limit() {
        assert_eq!(most(0), usize::MAX);
        assert_eq!(most(5), 5);
        assert_eq!(most_bytes(0), u64::MAX);
        assert_eq!(most_bytes(7), 7);
    }

    #[test]
    fn todays_values_are_the_defaults() {
        let d = AppLimits::default();
        assert_eq!(d.files.site_bytes, 64 * MIB);
        assert_eq!(d.agents.elements, 100_000);
    }
}
