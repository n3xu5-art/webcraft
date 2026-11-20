//! Reads a site folder for `webcraft-cli import` through `webcraft_import::read_folder`, the one
//! reader the editor's Open Site Folder uses too; this file only reads single files and words the
//! reasons.

use std::fs;
use std::io::Read;
use std::path::Path;

/// The most a file may be, and the most all of them may be together.
pub const MAX_BYTES: u64 = 64 * 1024 * 1024;

/// The files of a folder as the importer takes them.
#[derive(Debug, Default)]
pub struct SiteFiles {
    /// Each `.html` file: its name and its text.
    pub pages: Vec<(String, String)>,
    /// The text of `style.css`; empty when there is none.
    pub css: String,
    /// What was not read, as sentences.
    pub skipped: Vec<String>,
}

/// Reads one file, refusing one over [`MAX_BYTES`] without reading more than that.
pub fn read_limited(path: &Path) -> Result<String, String> {
    let file = fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut text = String::new();
    file.take(MAX_BYTES.saturating_add(1)).read_to_string(&mut text).map_err(|e| format!("{}: {e}", path.display()))?;
    if u64::try_from(text.len()).map_or(true, |n| n > MAX_BYTES) {
        return Err(format!("{}: the file is too big", path.display()));
    }
    Ok(text)
}

/// The folder read by `webcraft_import::read_folder` (the one reader, shared with the editor),
/// each file through [`read_limited`], with what wasn't read as English sentences.
pub fn read_site_folder(dir: &Path) -> Result<SiteFiles, String> {
    let files = webcraft_import::read_folder(dir, read_limited).map_err(|e| match e {
        webcraft_import::FolderError::Unlisted(why) => format!("{}: {why}", dir.display()),
        webcraft_import::FolderError::NoPages => format!("there are no .html files in {}", dir.display()),
        webcraft_import::FolderError::NoneReadable => format!("none of the .html files could be read in {}", dir.display()),
    })?;
    let skipped = files
        .skipped
        .iter()
        .map(|s| {
            let why = s.why.english().map_or_else(
                || match &s.why {
                    webcraft_import::Skip::Unreadable(why) => why.clone(),
                    _ => String::new(),
                },
                str::to_owned,
            );
            if s.name.is_empty() { why } else { format!("{}: {why}", s.name) }
        })
        .collect();
    Ok(SiteFiles { pages: files.pages, css: files.css, skipped })
}
