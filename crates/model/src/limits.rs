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
