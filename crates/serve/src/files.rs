//! The files a site is served from: its exported pages and stylesheet, and the files the pages name from the site's folder. A request is
//! answered by looking its path up in this table and nothing else, so no request can reach a file by a path: there is no path to walk.
//!
//! Most files are read into memory once, at start. Audio, video and any file over [`FROM_DISK_OVER`] are only looked at then: each request
//! opens it again from the folder, the same safe way, and sends what it asks for (`docs/design.md` §35.2), so a long video is never held.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use axum::body::Bytes;
use webcraft_export::{FileFault, MAX_ASSET_BYTES, OutFile, check_files};
use webcraft_model::Site;

/// Past this, a file of the folder is sent from disk rather than held: 8 MiB.
pub const FROM_DISK_OVER: u64 = 8 * 1024 * 1024;
/// The most one file sent from disk may be: 64 GiB. Publishing has its own, lower limits (25 MB a file); this one only keeps a number sane.
pub const MAX_DISK_FILE_BYTES: u64 = 64 * 1024 * 1024 * 1024;

/// One file to serve.
pub struct File {
    pub content_type: &'static str,
    pub held: Held,
}

/// Where a file's bytes are.
pub enum Held {
    /// In memory, read at start.
    Memory(Bytes),
    /// In the site's folder, at this relative path, opened for each request. Its length is the one seen at start; each request reads it again.
    Disk(String),
}

impl AsRef<[u8]> for Held {
    /// The bytes held in memory: a file left on disk counts for nothing against what a site may hold.
    fn as_ref(&self) -> &[u8] {
        match self {
            Held::Memory(bytes) => bytes,
            Held::Disk(_) => &[],
        }
    }
}

impl File {
    /// The bytes of a file held in memory (every page is); `None` for one sent from disk.
    pub fn bytes(&self) -> Option<&Bytes> {
        match &self.held {
            Held::Memory(bytes) => Some(bytes),
            Held::Disk(_) => None,
        }
    }
}

/// Every file of the site by its path (`index.html`, `style.css`, `images/a.png`).
pub struct Files {
    by_path: BTreeMap<String, File>,
    /// The slug of the page `/` shows: `index`, else the site's first page.
    home: Option<String>,
    /// The site's folder, for the files sent from disk.
    root: Option<PathBuf>,
}

/// Whether a file of this media type is sent from disk whatever its size: audio and video, which a browser asks for a part at a time.
fn plays(content_type: &str) -> bool {
    content_type.starts_with("audio/") || content_type.starts_with("video/")
}

/// The media type of a path, by its ending (one table, in `webcraft-export`, which publishing uses too).
pub use webcraft_export::media_type as content_type;

/// Takes one file of the site's folder: a plain file, with no link on the way. Audio, video and a large file are only opened, to see that
/// they are there and plain, and are left on disk; anything else is read, no larger than the site may carry in all.
fn take(root: &Path, relative: &str) -> Result<Held, FileFault> {
    let (_, len) = webcraft_export::open_plain(root, relative, MAX_DISK_FILE_BYTES)?;
    if plays(content_type(relative)) || len > FROM_DISK_OVER {
        return Ok(Held::Disk(relative.to_owned()));
    }
    webcraft_export::read_plain(root, relative, MAX_ASSET_BYTES).map(|b| Held::Memory(Bytes::from(b)))
}

impl Files {
    /// The table for `site`: the export's pages and files (not its backend files: the schema and migration are not for readers),
    /// and the files its pages name, read from `folder` when there is one. What couldn't be read is returned as sentences.
    pub fn new(site: &Site, exported: Vec<OutFile>, backend: &[OutFile], folder: Option<&Path>) -> (Self, Vec<String>) {
        let hidden: Vec<&str> = backend.iter().map(|f| f.path.as_str()).collect();
        // A page that shows data is drawn for each request (WC-28b), so its exported file, which has the holes empty, is never served.
        let drawn: Vec<String> = site.pages.iter().filter(|p| webcraft_model::page_has_data(p)).map(|p| format!("{}.html", p.slug)).collect();
        let mut by_path = BTreeMap::new();
        for f in exported {
            if hidden.contains(&f.path.as_str()) || drawn.contains(&f.path) {
                continue;
            }
            by_path.insert(f.path.clone(), File { content_type: content_type(&f.path), held: Held::Memory(Bytes::from(f.contents.into_bytes())) });
        }
        let mut warnings = Vec::new();
        if let Some(root) = folder {
            let generated: Vec<String> = by_path.keys().cloned().collect();
            let (read, problems) = check_files(site, &generated, |rel| take(root, rel));
            for (path, held) in read {
                by_path.insert(path.clone(), File { content_type: content_type(&path), held });
            }
            for p in problems {
                warnings.push(format!("a file a page names can't be served: {p}"));
            }
        }
        let home = if site.pages.iter().any(|p| p.slug == "index") { Some("index".to_owned()) } else { site.pages.first().map(|p| p.slug.clone()) };
        (Self { by_path, home, root: folder.map(Path::to_path_buf) }, warnings)
    }

    /// The file a request path names: `/` is the home page; anything else is the path as a file name.
    pub fn find(&self, path: &str) -> Option<&File> {
        if path == "/" {
            return self.page(self.home.as_deref()?);
        }
        self.by_path.get(path.strip_prefix('/')?)
    }

    /// The slug of the page `/` shows.
    pub fn home_slug(&self) -> Option<String> {
        self.home.clone()
    }

    /// The file name of the page `/` shows: `index.html`, or the first page's.
    pub fn home_file(&self) -> Option<String> {
        self.home.as_ref().map(|slug| format!("{slug}.html"))
    }

    /// The page with this slug.
    pub fn page(&self, slug: &str) -> Option<&File> {
        self.by_path.get(&format!("{slug}.html"))
    }

    /// The site's folder, which the files sent from disk are in.
    pub fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    /// Whether a path names a file.
    pub fn has(&self, path: &str) -> bool {
        self.find(path).is_some()
    }
}
