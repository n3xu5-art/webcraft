//! Opens a site folder for `webcraft-cli import` through `webcraft_import::open_folder`, the one function
//! the editor's Open Site Folder uses too (a React, Preact or Solid project from its source, or `.html`
//! files and a stylesheet); this file only reads single files and words the reasons.

use std::fs;
use std::io::Read;
use std::path::Path;

use webcraft_import::{FolderError, ImportReport, Skip, Skipped};
use webcraft_model::Site;

/// The most a file may be: `files.site_bytes` in `[limits]` (64 MiB by default, `u64::MAX` for no limit).
fn max_bytes() -> u64 {
    webcraft_model::limits::most_bytes(webcraft_model::limits::current().files.site_bytes)
}

/// A folder opened as a site.
pub struct OpenedFolder {
    pub site: Site,
    pub report: ImportReport,
    /// What was not read, as sentences.
    pub skipped: Vec<String>,
}

/// Reads one file, refusing one over [`max_bytes`] without reading more than that.
pub fn read_limited(path: &Path) -> Result<String, String> {
    let file = fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut text = String::new();
    file.take(max_bytes().saturating_add(1)).read_to_string(&mut text).map_err(|e| format!("{}: {e}", path.display()))?;
    if u64::try_from(text.len()).map_or(true, |n| n > max_bytes()) {
        return Err(format!("{}: the file is too big", path.display()));
    }
    Ok(text)
}

fn sentence(s: &Skipped) -> String {
    let why = s.why.english().map_or_else(
        || match &s.why {
            Skip::Unreadable(why) => why.clone(),
            _ => String::new(),
        },
        str::to_owned,
    );
    if s.name.is_empty() { why } else { format!("{}: {why}", s.name) }
}

/// The folder opened by `webcraft_import::open_folder` (the one function, shared with the editor), each
/// file through [`read_limited`], with what wasn't read as English sentences.
pub fn open_site_folder(dir: &Path) -> Result<OpenedFolder, String> {
    let (site, report, skipped) = webcraft_import::open_folder(dir, read_limited).map_err(|e| match e {
        FolderError::Unlisted(why) => format!("{}: {why}", dir.display()),
        FolderError::NoPages => format!("there are no .html files in {}", dir.display()),
        FolderError::NoneReadable => format!("none of the .html files could be read in {}", dir.display()),
        FolderError::NoProjectPages => format!("it is a project, but no page of it could be found or read in {}", dir.display()),
    })?;
    Ok(OpenedFolder { site, report, skipped: skipped.iter().map(sentence).collect() })
}
