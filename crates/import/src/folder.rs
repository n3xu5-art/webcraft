//! Reading a site folder: the `.html` files directly in it and its `style.css`, as text for
//! [`crate::import`]. One reader for the editor's Open Site Folder and `webcraft-cli import`; each
//! passes its own way of reading one file (with its size and UTF-8 checks) and says the reasons in
//! its own words (the editor translates [`Skip::english`]).
//!
//! Nothing from a symbolic link or a subfolder is read, at most `import.folder_pages` pages, and
//! at most `import.folder_bytes` in all (`[limits]`; [`MAX_FOLDER_PAGES`] and [`MAX_FOLDER_BYTES`] by default).

use std::fs;
use std::path::Path;

/// The most `.html` files read from one folder.
pub const MAX_FOLDER_PAGES: usize = 500;
/// The most all the files read from one folder may be together, in bytes.
pub const MAX_FOLDER_BYTES: u64 = 64 * 1024 * 1024;

/// Why a file wasn't read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Skip {
    Folder,
    SymbolicLink,
    NotAFile,
    TooManyPages,
    /// More files read from a project than the importer takes.
    TooManyFiles,
    TooBig,
    /// One file of a project over the size the importer reads.
    FileTooBig,
    /// The file couldn't be read: the reader's reason.
    Unreadable(String),
    /// The folder has no `style.css`.
    NoStylesheet,
}

impl Skip {
    /// The fixed reasons in English, also the key the editor translates; `None` for
    /// [`Skip::Unreadable`], whose reason is the reader's own text.
    pub fn english(&self) -> Option<&'static str> {
        Some(match self {
            Skip::Folder => "a folder, not read",
            Skip::SymbolicLink => "a symbolic link, not read",
            Skip::NotAFile => "not an ordinary file, not read",
            Skip::TooManyPages => "more pages than the limit, not read",
            Skip::TooManyFiles => "more files than the limit, not read",
            Skip::FileTooBig => "the file is too big, not read",
            Skip::TooBig => "the files together would be too big, not read",
            Skip::NoStylesheet => "no style.css",
            Skip::Unreadable(_) => return None,
        })
    }
}

/// A file not read, by name (empty for [`Skip::NoStylesheet`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skipped {
    pub name: String,
    pub why: Skip,
}

/// What a folder holds, as the importer takes it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FolderFiles {
    /// Each page read: its file name and text, by name.
    pub pages: Vec<(String, String)>,
    /// The text of `style.css`; empty when there is none. A folder with a `tailwind.css`, the input of
    /// a Tailwind build, gives that instead: `style.css` there is what the build wrote.
    pub css: String,
    pub skipped: Vec<Skipped>,
}

/// Why a folder gives no site.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FolderError {
    /// The folder couldn't be listed: the system's reason.
    Unlisted(String),
    /// It has no `.html` files.
    NoPages,
    /// It has `.html` files, and none could be read.
    NoneReadable,
    /// It is a project (a framework's, or a template system's site), and no page of it could be found or read: no
    /// page files where that kind of project keeps them, or only files that couldn't be read (the report of an
    /// opened site would say why; this error has no site to report on).
    NoProjectPages,
}

/// Reads the folder `dir`, each file through `read_file`.
pub fn read_folder(dir: &Path, mut read_file: impl FnMut(&Path) -> Result<String, String>) -> Result<FolderFiles, FolderError> {
    let mut names = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| FolderError::Unlisted(e.to_string()))? {
        names.push(entry.map_err(|e| FolderError::Unlisted(e.to_string()))?.file_name().to_string_lossy().into_owned());
    }
    names.sort();
    let mut found = FolderFiles::default();
    let mut html_files = 0usize;
    let mut total = 0u64;
    let mut tailwind_input: Option<String> = None;
    let skip = |found: &mut FolderFiles, name: &str, why: Skip| found.skipped.push(Skipped { name: name.to_owned(), why });
    for name in &names {
        let is_page = name.ends_with(".html");
        let is_sheet = name == "style.css" || name == "tailwind.css";
        let path = dir.join(name);
        let kind = match fs::symlink_metadata(&path) {
            Ok(meta) => meta,
            Err(why) => {
                if is_page || is_sheet {
                    skip(&mut found, name, Skip::Unreadable(why.to_string()));
                }
                continue;
            }
        };
        if kind.is_dir() {
            skip(&mut found, name, Skip::Folder);
            continue;
        }
        if !is_page && !is_sheet {
            continue;
        }
        if kind.file_type().is_symlink() {
            skip(&mut found, name, Skip::SymbolicLink);
            continue;
        }
        if !kind.is_file() {
            skip(&mut found, name, Skip::NotAFile);
            continue;
        }
        if is_page {
            html_files += 1;
            if html_files > crate::limits::folder_pages() {
                skip(&mut found, name, Skip::TooManyPages);
                continue;
            }
        }
        if total.saturating_add(kind.len()) > crate::limits::folder_bytes() {
            skip(&mut found, name, Skip::TooBig);
            continue;
        }
        match read_file(&path) {
            Ok(text) => {
                total = total.saturating_add(u64::try_from(text.len()).unwrap_or(u64::MAX));
                if is_page {
                    found.pages.push((name.clone(), text));
                } else if name == "tailwind.css" {
                    tailwind_input = Some(text);
                } else {
                    found.css = text;
                }
            }
            Err(why) => skip(&mut found, name, Skip::Unreadable(why)),
        }
    }
    if html_files == 0 {
        return Err(FolderError::NoPages);
    }
    if found.pages.is_empty() {
        return Err(FolderError::NoneReadable);
    }
    if let Some(input) = tailwind_input {
        found.css = input;
    }
    if !names.iter().any(|n| n == "style.css" || n == "tailwind.css") {
        skip(&mut found, "", Skip::NoStylesheet);
    }
    Ok(found)
}
