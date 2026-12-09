//! The files a site is served from: its exported pages and stylesheet, and the files the pages name from the site's folder, all
//! read into memory once, at start. A request is answered by looking its path up in this table and nothing else, so no request
//! can reach a file by a path: there is no path to walk.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;

use axum::body::Bytes;
use webcraft_export::{FileFault, MAX_ASSET_BYTES, OutFile, check_files};
use webcraft_model::Site;

/// One file to serve.
pub struct File {
    pub content_type: &'static str,
    pub bytes: Bytes,
}

/// Every file of the site by its path (`index.html`, `style.css`, `images/a.png`).
pub struct Files {
    by_path: BTreeMap<String, File>,
    /// The slug of the page `/` shows: `index`, else the site's first page.
    home: Option<String>,
}

/// The media type of a path, by its ending. Anything not named is sent as bytes to download, never guessed at.
pub fn content_type(path: &str) -> &'static str {
    let ext = path.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "html" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" | "map" => "application/json",
        "txt" => "text/plain; charset=utf-8",
        "xml" => "application/xml",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        "wav" => "audio/wav",
        "pdf" => "application/pdf",
        "vtt" => "text/vtt; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// Reads one file of the site's folder: a plain file, with no link on the way, no larger than the site may carry in all.
fn read_plain(root: &Path, relative: &str) -> Result<Vec<u8>, FileFault> {
    let mut path = root.to_path_buf();
    let parts: Vec<&str> = relative.split('/').collect();
    for (i, part) in parts.iter().enumerate() {
        path.push(part);
        let meta = std::fs::symlink_metadata(&path).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => FileFault::Missing,
            _ => FileFault::Unreadable("the file couldn't be read".to_owned()),
        })?;
        let last = i + 1 == parts.len();
        if meta.file_type().is_symlink() || (last && !meta.is_file()) || (!last && !meta.is_dir()) {
            return Err(FileFault::NotPlain);
        }
        if last && meta.len() > MAX_ASSET_BYTES {
            return Err(FileFault::TooBig);
        }
    }
    let mut bytes = Vec::new();
    std::fs::File::open(&path)
        .and_then(|f| f.take(MAX_ASSET_BYTES.saturating_add(1)).read_to_end(&mut bytes))
        .map_err(|_| FileFault::Unreadable("the file couldn't be read".to_owned()))?;
    if bytes.len() as u64 > MAX_ASSET_BYTES {
        return Err(FileFault::TooBig);
    }
    Ok(bytes)
}

impl Files {
    /// The table for `site`: the export's pages and files (not its backend files: the schema and migration are not for readers),
    /// and the files its pages name, read from `folder` when there is one. What couldn't be read is returned as sentences.
    pub fn new(site: &Site, exported: Vec<OutFile>, backend: &[OutFile], folder: Option<&Path>) -> (Self, Vec<String>) {
        let hidden: Vec<&str> = backend.iter().map(|f| f.path.as_str()).collect();
        let mut by_path = BTreeMap::new();
        for f in exported {
            if hidden.contains(&f.path.as_str()) {
                continue;
            }
            by_path.insert(f.path.clone(), File { content_type: content_type(&f.path), bytes: Bytes::from(f.contents.into_bytes()) });
        }
        let mut warnings = Vec::new();
        if let Some(root) = folder {
            let generated: Vec<String> = by_path.keys().cloned().collect();
            let (read, problems) = check_files(site, &generated, |rel| read_plain(root, rel));
            for (path, bytes) in read {
                by_path.insert(path.clone(), File { content_type: content_type(&path), bytes: Bytes::from(bytes) });
            }
            for p in problems {
                warnings.push(format!("a file a page names can't be served: {p}"));
            }
        }
        let home = if site.pages.iter().any(|p| p.slug == "index") { Some("index".to_owned()) } else { site.pages.first().map(|p| p.slug.clone()) };
        (Self { by_path, home }, warnings)
    }

    /// The file a request path names: `/` is the home page; anything else is the path as a file name.
    pub fn find(&self, path: &str) -> Option<&File> {
        if path == "/" {
            return self.page(self.home.as_deref()?);
        }
        self.by_path.get(path.strip_prefix('/')?)
    }

    /// The file name of the page `/` shows: `index.html`, or the first page's.
    pub fn home_file(&self) -> Option<String> {
        self.home.as_ref().map(|slug| format!("{slug}.html"))
    }

    /// The page with this slug.
    pub fn page(&self, slug: &str) -> Option<&File> {
        self.by_path.get(&format!("{slug}.html"))
    }

    /// Whether a path names a file.
    pub fn has(&self, path: &str) -> bool {
        self.find(path).is_some()
    }
}
