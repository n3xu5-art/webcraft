//! The local files a site's pages name: pictures, a video's poster, the files of its fonts and the files its links point at.
//!
//! Export writes the pages and the stylesheet; the files they refer to stay in the site's folder. Publishing has to carry them,
//! so this module says which they are ([`local_refs`]) and turns what a reader of the folder found into Problems
//! ([`check_files`]). It reads nothing itself: the folder is read by whoever calls it, through `webcraft_ui::Files`, so the
//! bytes that reach a host never come from a path WebCraft didn't vet.

use std::collections::BTreeMap;

use webcraft_model::{Element, Href, Site, Tag};

use crate::{MAX_DEPTH, Problem};

/// The media type a file is served or uploaded with, by its ending. Anything not named is sent as bytes to download, never
/// guessed at. `webcraft-cli serve` and the Cloudflare host both use this one table.
pub fn media_type(path: &str) -> &'static str {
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
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "flac" => "audio/flac",
        "wav" => "audio/wav",
        "pdf" => "application/pdf",
        "vtt" => "text/vtt; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// The most local files a published site carries along with its pages.
pub const MAX_ASSET_FILES: usize = 500;
/// The most bytes all of them may come to.
pub const MAX_ASSET_BYTES: u64 = 100_000_000;

/// One local file a page (or the site's fonts) names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalRef {
    /// The page's slug, or empty for a font file, which belongs to the site.
    pub page: String,
    /// The element that names it, as in [`Problem`]; empty for a font file.
    pub path: Vec<usize>,
    /// The file as the site's folder knows it: no query, no `#`, no leading `./` or `/`, percent-escapes undone. It may still
    /// hold `..`: whoever reads it must refuse that.
    pub file: String,
}

/// Why a local file can't be published.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileFault {
    /// There is no such file in the site's folder.
    Missing,
    /// The path leaves the site's folder (`..`, a drive, a backslash) or isn't a plain relative path.
    Outside,
    /// It is a link, a folder or something else that isn't a plain file, or a folder on the way is a link.
    NotPlain,
    /// It is larger than a host takes.
    TooBig,
    /// The folder couldn't be read, with the reason.
    Unreadable(String),
}

/// The file an address names inside the site's folder, or `None` when it names anything else: another origin, a mail or phone
/// address, `data:`, the same page, or nothing.
pub fn local_file(address: &str) -> Option<String> {
    let text = address.trim();
    if text.is_empty() || text.starts_with(['#', '?']) || text.starts_with("//") {
        return None;
    }
    // A scheme is a `:` before the first `/`, `?` or `#`.
    let head = text.find(['/', '?', '#']).unwrap_or(text.len());
    if text.get(..head).is_some_and(|h| h.contains(':')) {
        return None;
    }
    let mut path = text.split(['?', '#']).next().unwrap_or("");
    while let Some(rest) = path.strip_prefix("./") {
        path = rest;
    }
    let path = path.strip_prefix('/').unwrap_or(path);
    if path.is_empty() || path.ends_with('/') {
        return None;
    }
    Some(unescape(path))
}

/// `%20` and the like, undone; anything that isn't valid UTF-8 afterwards is left escaped.
fn unescape(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        let hex = |at: usize| bytes.get(at).and_then(|c| char::from(*c).to_digit(16));
        if b == b'%'
            && let (Some(hi), Some(lo)) = (hex(i + 1), hex(i + 2))
        {
            out.push(u8::try_from(hi * 16 + lo).unwrap_or(b'%'));
            i += 3;
        } else {
            out.push(b);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_owned())
}

/// Whether a link's file is a page of the site or a route rather than a file: no extension, or an HTML one.
fn is_page_like(file: &str) -> bool {
    let name = file.rsplit('/').next().unwrap_or(file);
    match name.rsplit_once('.') {
        None => true,
        Some((_, ext)) => ext.is_empty() || ext.eq_ignore_ascii_case("html") || ext.eq_ignore_ascii_case("htm"),
    }
}

/// Every local file the site's pages and fonts name, each once (the first place that names it), in path order. A picture's
/// `src`, a video's poster, the files of the site's own audio and video (sources, poster, tracks, a transcript file), every font file the site declares, and a link to a file that isn't a page (`files/menu.pdf`).
/// Remote addresses are never listed, nor are the reserved files `serve` answers itself (`/canary.txt`, `/mirrors.txt`).
///
/// A site with mirrors (WC-34) gives its main version's: a file only a mirror shows is never listed, so it isn't published with the site.
pub fn local_refs(site: &Site) -> Vec<LocalRef> {
    if !site.mirrors.is_empty() {
        let mut found = local_refs(&site.published());
        for r in &mut found {
            r.path = site.path_in_all(webcraft_model::MAIN, &r.page, &r.path);
        }
        return found;
    }
    let mut found: BTreeMap<String, LocalRef> = BTreeMap::new();
    let mut add = |page: &str, path: &[usize], address: &str, link: bool| {
        if let Some(file) = local_file(address)
            && !(link && is_page_like(&file))
            // `serve` answers these itself (WC-25c), so no file of the folder is wanted for them.
            && !webcraft_model::RESERVED_FILES.contains(&file.as_str())
        {
            found.entry(file.clone()).or_insert_with(|| LocalRef { page: page.to_owned(), path: path.to_vec(), file });
        }
    };
    for font in &site.fonts {
        for file in &font.files {
            add("", &[], &file.src, false);
        }
    }
    for page in &site.pages {
        // An explicit stack, so a deep tree costs no call stack: (element, depth, path).
        let mut stack: Vec<(&Element, usize, Vec<usize>)> = page.body.iter().enumerate().rev().map(|(i, el)| (el, 1usize, vec![i])).collect();
        while let Some((el, depth, path)) = stack.pop() {
            if depth > MAX_DEPTH {
                continue;
            }
            match &el.tag {
                // An image whose source is a hole of a data page names no file.
                Tag::Img { src, .. } if webcraft_model::hole_of_src(src).is_none() => add(&page.slug, &path, src, false),
                Tag::Video { poster: Some(poster), .. } => add(&page.slug, &path, poster, false),
                // The site's own audio or video: every file it plays, its poster, its tracks, and a transcript that is a file.
                Tag::Media { sources, poster, tracks, transcript, .. } => {
                    for file in sources.iter().chain(poster).chain(tracks.iter().map(|t| &t.src)) {
                        add(&page.slug, &path, file, false);
                    }
                    if let Some(Href::Url(file)) = transcript {
                        add(&page.slug, &path, file, true);
                    }
                }
                Tag::A { href: Href::Url(url) } => add(&page.slug, &path, url, true),
                _ => {}
            }
            for (i, child) in el.children.iter().enumerate().rev() {
                let mut at = path.clone();
                at.push(i);
                stack.push((child, depth.saturating_add(1), at));
            }
        }
    }
    found.into_values().collect()
}

/// Reads every local file the site names (except those in `generated`, which export writes itself) with `read`, and says what
/// was found: the files that were read, and a Problem for each one that couldn't be, naming the page and element that point at
/// it. A path that isn't a plain relative path inside the folder is refused here, before `read` sees it; `read` refuses links
/// and too-large files itself. At most [`MAX_ASSET_FILES`] files and [`MAX_ASSET_BYTES`] bytes are taken: past that, a Problem.
pub fn check_files<T: AsRef<[u8]>>(
    site: &Site,
    generated: &[String],
    mut read: impl FnMut(&str) -> Result<T, FileFault>,
) -> (Vec<(String, T)>, Vec<Problem>) {
    let mut files = Vec::new();
    let mut problems = Vec::new();
    let mut total = 0u64;
    for r in local_refs(site) {
        if generated.contains(&r.file) {
            continue;
        }
        let fault = if !crate::assets::plain_relative(&r.file) {
            Some(FileFault::Outside)
        } else if files.len() >= MAX_ASSET_FILES {
            Some(FileFault::Unreadable(format!("a site carries at most {MAX_ASSET_FILES} files besides its pages")))
        } else {
            match read(&r.file) {
                Ok(bytes) => {
                    total = total.saturating_add(u64::try_from(bytes.as_ref().len()).unwrap_or(u64::MAX));
                    if total > MAX_ASSET_BYTES {
                        Some(FileFault::Unreadable(format!("the files a site carries come to more than {} MB", MAX_ASSET_BYTES / 1_000_000)))
                    } else {
                        files.push((r.file.clone(), bytes));
                        None
                    }
                }
                Err(fault) => Some(fault),
            }
        };
        if let Some(fault) = fault {
            problems.push(Problem::FileUnusable { page: r.page, path: r.path, file: r.file, fault });
        }
    }
    (files, problems)
}

/// A relative path of plain parts: no `..`, no `.`, no empty part, no backslash, no control character, no leading `/`.
pub(crate) fn plain_relative(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 512
        && !path.starts_with('/')
        && !path.contains('\\')
        && !path.chars().any(char::is_control)
        && path.split('/').all(|part| !part.is_empty() && part != "." && part != "..")
}
