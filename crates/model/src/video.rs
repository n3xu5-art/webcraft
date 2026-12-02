//! A video from another party (`docs/design.md` §15.6, WC-17c): the one tag that can bring a request to another origin
//! into a page, and so the one whose every field is judged here, once, for every site that is read, edited or written.
//!
//! - **The id** is the host's video id, and nothing else. For YouTube it is exactly 11 of `A-Z a-z 0-9 - _`, so it can
//!   never carry a path, a query, a fragment or markup. Export builds the player's address from fixed text and this id
//!   ([`embed_url`]); it never takes an address a person typed.
//! - **The title** names the player and the link, so it is required (1 to [`MAX_VIDEO_TITLE_CHARS`] characters) and is
//!   one line of text that HTML writes back as it was typed: no control characters, no space at either end and no two
//!   spaces in a row, which HTML would fold into one.
//! - **The poster** is a picture from the site's own folder, never fetched from the host, and is for the poster-first
//!   form only (the player form has nowhere to show it, so it would not come back from the HTML).
//!
//! [`third_party_count`] counts the videos of a site, which is what `webcraft-edit` compares before and after every
//! command to keep another party out of a site unless the designer, in WebCraft's window, said so.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{Element, Site, Tag};

/// The longest video title, in characters.
pub const MAX_VIDEO_TITLE_CHARS: usize = 200;
/// The longest poster path, in bytes.
pub const MAX_POSTER_BYTES: usize = 512;
/// How long a YouTube video id is.
pub const YOUTUBE_ID_LEN: usize = 11;

/// Whose player a video is. Others (PeerTube first) follow as catalogue entries of their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VideoHost {
    YouTube,
}

/// How a video reaches the reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum VideoLoad {
    /// The host's plain embed: the page contacts the host as it loads.
    Player,
    /// A poster and a link from the site's own folder; the host is contacted only when the reader asks to play.
    PosterFirst,
}

/// Whether `id` is a video id of `host`, or why not (a sentence).
pub fn video_id_ok(host: VideoHost, id: &str) -> Result<(), String> {
    match host {
        VideoHost::YouTube => {
            let ok = id.len() == YOUTUBE_ID_LEN && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
            if ok { Ok(()) } else { Err(format!("{id:?} isn't a YouTube video id: it is exactly {YOUTUBE_ID_LEN} letters, digits, - or _")) }
        }
    }
}

/// Whether `title` can name a video, or why not (a sentence).
pub fn video_title_ok(title: &str) -> Result<(), String> {
    if title.trim().is_empty() {
        return Err("a video needs a title: it names the player for people who can't see it".to_owned());
    }
    if title.chars().count() > MAX_VIDEO_TITLE_CHARS {
        return Err(format!("a video's title can be at most {MAX_VIDEO_TITLE_CHARS} characters"));
    }
    if title.chars().any(char::is_control) {
        return Err("a video's title is one line of plain text, with no control characters".to_owned());
    }
    if title.trim() != title || title.contains("  ") {
        return Err("a video's title has no space at either end and no two spaces in a row".to_owned());
    }
    Ok(())
}

/// Whether `src` is a poster inside the site's folder, or why not (a sentence): no scheme, no `//`, no leading `/`, no
/// `..`, and a `.jpg`, `.jpeg`, `.png`, `.webp` or `.avif` file.
pub fn poster_ok(src: &str) -> Result<(), String> {
    if src.is_empty() || src.len() > MAX_POSTER_BYTES {
        return Err(format!("a poster is a path of 1 to {MAX_POSTER_BYTES} characters"));
    }
    if src.contains(':') || src.starts_with('/') || src.contains('\\') || src.split('/').any(|seg| seg == ".." || seg.is_empty()) {
        return Err(format!("the poster {src:?} isn't a path inside the site's folder, like images/poster.jpg"));
    }
    if src.chars().any(|c| c.is_control() || c.is_whitespace() || "\"'()<>{}?#".contains(c)) {
        return Err(format!("the poster {src:?} has a character a path here can't have"));
    }
    let lower = src.to_ascii_lowercase();
    if ![".jpg", ".jpeg", ".png", ".webp", ".avif"].iter().any(|ext| lower.ends_with(ext)) {
        return Err(format!("the poster {src:?} isn't a .jpg, .jpeg, .png, .webp or .avif file"));
    }
    Ok(())
}

/// The sentence for why a video's fields can't be used, or `None`.
pub fn video_error(host: VideoHost, id: &str, title: &str, poster: Option<&str>, load: VideoLoad) -> Option<String> {
    video_id_ok(host, id).err().or_else(|| video_title_ok(title).err()).or_else(|| match (poster, load) {
        (Some(_), VideoLoad::Player) => Some("a poster is for the poster-first form; the plain player has nowhere to show it".to_owned()),
        (Some(src), VideoLoad::PosterFirst) => poster_ok(src).err(),
        (None, _) => None,
    })
}

/// The id of a YouTube video in what a person typed or pasted: the bare id, or an address of the video's page or player
/// (`youtube.com/watch?v=ID`, `youtu.be/ID`, `youtube.com/embed/ID`, `/shorts/ID`, `/live/ID`, `/v/ID`, with or without
/// `www.`, `m.` or `-nocookie`, and with or without `https://`). Nothing else is read: the address is only ever searched for
/// an id, which [`video_id_ok`] judges, and never used itself, so what a person typed can't become the player's address.
pub fn video_id_in(text: &str) -> Option<String> {
    let text = text.trim();
    if video_id_ok(VideoHost::YouTube, text).is_ok() {
        return Some(text.to_owned());
    }
    let rest = text.strip_prefix("https://").or_else(|| text.strip_prefix("http://")).unwrap_or(text);
    let (host, path) = rest.split_once('/')?;
    let host = host.to_ascii_lowercase();
    let host = host.strip_prefix("www.").or_else(|| host.strip_prefix("m.")).unwrap_or(&host);
    let candidate = match host {
        "youtu.be" => path.split(['?', '#', '/']).next(),
        "youtube.com" | "youtube-nocookie.com" => {
            let (first, after) = path.split_once('/').unwrap_or((path, ""));
            if matches!(first, "embed" | "shorts" | "live" | "v") {
                after.split(['?', '#', '/']).next()
            } else if first.starts_with("watch") {
                let query = first.split_once('?').map_or_else(|| path.split_once('?').map_or("", |(_, q)| q), |(_, q)| q);
                let query = query.split('#').next().unwrap_or_default();
                query.split('&').find_map(|pair| pair.strip_prefix("v="))
            } else {
                None
            }
        }
        _ => None,
    }?;
    video_id_ok(VideoHost::YouTube, candidate).ok().map(|()| candidate.to_owned())
}

/// The player's address: fixed text and the validated `id`, never a string a person typed whole. `None` for an id
/// [`video_id_ok`] refuses.
pub fn embed_url(host: VideoHost, id: &str) -> Option<String> {
    video_id_ok(host, id).ok()?;
    match host {
        VideoHost::YouTube => Some(format!("https://www.youtube-nocookie.com/embed/{id}")),
    }
}

/// The address of the video's own page on its host (the poster-first form's link): fixed text and the validated `id`.
pub fn watch_url(host: VideoHost, id: &str) -> Option<String> {
    video_id_ok(host, id).ok()?;
    match host {
        VideoHost::YouTube => Some(format!("https://www.youtube.com/watch?v={id}")),
    }
}

/// A video that breaks its rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoError {
    /// The page's file name (its slug).
    pub page: String,
    /// The element's layer name, or `video` if it has none.
    pub element: String,
    /// A sentence.
    pub why: String,
}

impl fmt::Display for VideoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (on page {:?})", self.why, self.page)
    }
}

impl std::error::Error for VideoError {}

/// Each element of `body`, in document order, with an explicit stack so a deep tree can't overflow the call stack.
fn each<'a>(body: &'a [Element], mut f: impl FnMut(&'a Element)) {
    let mut todo: Vec<&Element> = body.iter().rev().collect();
    while let Some(el) = todo.pop() {
        f(el);
        todo.extend(el.children.iter().rev());
    }
}

/// How many videos the page holds.
pub fn page_third_party_count(body: &[Element]) -> usize {
    let mut n = 0usize;
    each(body, |el| {
        if matches!(el.tag, Tag::Video { .. }) {
            n = n.saturating_add(1);
        }
    });
    n
}

/// How many third-party elements (videos, so far) the whole site holds.
pub fn third_party_count(site: &Site) -> usize {
    site.pages.iter().fold(0usize, |n, p| n.saturating_add(page_third_party_count(&p.body)))
}

/// Checks every video of a site; the first break is returned. `file` applies this to every site it reads or writes,
/// `edit` to every command and `export` before it writes.
pub fn video_ok(site: &Site) -> Result<(), VideoError> {
    for page in &site.pages {
        let mut first: Option<VideoError> = None;
        each(&page.body, |el| {
            if first.is_none()
                && let Tag::Video { host, id, title, poster, load } = &el.tag
                && let Some(why) = video_error(*host, id, title, poster.as_deref(), *load)
            {
                let element = if el.name.is_empty() { "video".to_owned() } else { el.name.clone() };
                first = Some(VideoError { page: page.slug.clone(), element, why });
            }
        });
        if let Some(e) = first {
            return Err(e);
        }
    }
    Ok(())
}
