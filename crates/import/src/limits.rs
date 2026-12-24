//! The import's limits, as the person set them in `[limits.import]` (design §38): each the default named beside it unless they
//! changed it, and `usize::MAX` or `u64::MAX` where they set 0, no limit.

use webcraft_htmlread::css::CssLimits;
use webcraft_model::limits::{current, most, most_bytes};

/// The largest OPML outline file read (4 MiB by default).
pub(crate) fn outline_bytes() -> usize {
    most(current().import.outline_bytes)
}

/// The most pages read from a folder of HTML ([`crate::MAX_FOLDER_PAGES`] by default).
pub(crate) fn folder_pages() -> usize {
    most(current().import.folder_pages)
}

/// The most bytes read from a folder in all ([`crate::MAX_FOLDER_BYTES`] by default).
pub(crate) fn folder_bytes() -> u64 {
    most_bytes(current().import.folder_bytes)
}

/// The most files of a project read ([`crate::MAX_PROJECT_FILES`] by default).
pub(crate) fn project_files() -> usize {
    most(current().import.project_files)
}

/// The largest file of a project read ([`crate::MAX_PROJECT_FILE_BYTES`] by default).
pub(crate) fn project_file_bytes() -> u64 {
    most_bytes(current().import.project_file_bytes)
}

/// The most folder entries looked at in a project.
pub(crate) fn project_entries() -> usize {
    most(current().import.project_entries)
}

/// The largest file read as code (`jsx::MAX_PARSE_BYTES` by default).
pub(crate) fn parse_bytes() -> usize {
    most(current().import.jsx_bytes)
}

/// The steps one file's components may take to be followed.
pub(crate) fn work() -> usize {
    most(current().import.work)
}

/// The most Tailwind classes of one element read.
pub(crate) fn tailwind_classes() -> usize {
    most(current().import.tailwind_classes)
}

/// The most `@font-face` rules read from one sheet.
pub(crate) fn font_faces() -> usize {
    most(current().import.font_faces)
}

/// The sheet reader's limits, with the cascade's work and classes as the person set them.
pub(crate) fn css() -> CssLimits {
    let import = &current().import;
    CssLimits { classes: most(import.css_classes), cascade_work: most(import.css_work), ..CssLimits::DEFAULT }
}
