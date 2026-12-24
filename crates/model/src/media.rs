//! Audio and video from the site's own files (issue #196, `docs/design.md` §35): [`Tag::Media`], played by the browser's own
//! player. Every field is judged here, once, for every site that is read, edited or written ([`media_ok`]).
//!
//! - **Sources** are files of the site's own folder, 1 to [`MAX_MEDIA_SOURCES`], each once, in the order the browser tries them, and
//!   of a format the kind plays ([`MediaFormat`]): never an address of another origin, so a page with media brings no other party in.
//! - **The poster** is a picture of the site's folder, for a video only.
//! - **Tracks** are WebVTT files of the site's folder, for a video only (browsers show no track of audio; audio has its
//!   transcript), each with its kind, language and label, at most one default of each kind.
//! - **The transcript** is a page of the site ([`Href::Page`]) or a file of its folder (`files/episode-1.txt`): never another origin.
//! - **The title** is the element's text: one line, at most [`MAX_MEDIA_TITLE_CHARS`] characters. A missing one isn't refused here, so
//!   an element can be placed before it is named; export's checks report it.
//!
//! Whether the files are there, and what is in them, is for export, which reads the folder (`webcraft-export`'s `assets`).

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{Element, Href, Site, Tag};

/// The most sources one element offers.
pub const MAX_MEDIA_SOURCES: usize = 8;
/// The most tracks one video has.
pub const MAX_MEDIA_TRACKS: usize = 16;
/// The longest title, in characters.
pub const MAX_MEDIA_TITLE_CHARS: usize = 200;
/// The longest track label, in characters.
pub const MAX_TRACK_LABEL_CHARS: usize = 100;
/// The longest path, in bytes.
pub const MAX_MEDIA_PATH_BYTES: usize = 512;

/// Whether an element plays sound alone or pictures and sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MediaKind {
    Audio,
    Video,
}

impl MediaKind {
    /// The HTML element that plays it.
    pub fn element(self) -> &'static str {
        match self {
            MediaKind::Audio => "audio",
            MediaKind::Video => "video",
        }
    }
}

/// What a [`MediaTrack`] holds, as HTML's `<track kind>` names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TrackKind {
    /// What is said and heard, in the language spoken, for people who can't hear it.
    Captions,
    /// What is said, in another language.
    Subtitles,
    /// What is seen, as text a screen reader speaks, for people who can't see it.
    Descriptions,
    /// The video's parts, by their titles.
    Chapters,
}

impl TrackKind {
    pub fn word(self) -> &'static str {
        match self {
            TrackKind::Captions => "captions",
            TrackKind::Subtitles => "subtitles",
            TrackKind::Descriptions => "descriptions",
            TrackKind::Chapters => "chapters",
        }
    }
}

/// A WebVTT file a video shows or speaks beside its pictures.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaTrack {
    /// A `.vtt` file of the site's folder.
    pub src: String,
    pub kind: TrackKind,
    /// The language it is in, as a language tag (`en`, `pt-BR`).
    pub lang: String,
    /// Its name in the player's menu.
    pub label: String,
    /// Whether it is on when the video starts; at most one of each kind is.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub default: bool,
}

/// A format the browser's player reads, told by the file's ending here and by its first bytes when the folder is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaFormat {
    Mp4,
    WebM,
    Mp3,
    M4a,
    Ogg,
    Flac,
    Wav,
}

impl MediaFormat {
    /// The format a path's ending names, for `kind`; `None` when that kind doesn't play it.
    pub fn of(kind: MediaKind, path: &str) -> Option<Self> {
        let ext = path.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase())?;
        match (kind, ext.as_str()) {
            (MediaKind::Video, "mp4" | "m4v") => Some(MediaFormat::Mp4),
            (_, "webm") => Some(MediaFormat::WebM),
            (MediaKind::Audio, "mp3") => Some(MediaFormat::Mp3),
            (MediaKind::Audio, "m4a") => Some(MediaFormat::M4a),
            (MediaKind::Audio, "ogg" | "oga" | "opus") => Some(MediaFormat::Ogg),
            (MediaKind::Audio, "flac") => Some(MediaFormat::Flac),
            (MediaKind::Audio, "wav") => Some(MediaFormat::Wav),
            _ => None,
        }
    }

    /// The media type a `<source type>` names, for `kind`.
    pub fn media_type(self, kind: MediaKind) -> &'static str {
        match (self, kind) {
            (MediaFormat::Mp4, _) => "video/mp4",
            (MediaFormat::WebM, MediaKind::Video) => "video/webm",
            (MediaFormat::WebM, MediaKind::Audio) => "audio/webm",
            (MediaFormat::Mp3, _) => "audio/mpeg",
            (MediaFormat::M4a, _) => "audio/mp4",
            (MediaFormat::Ogg, _) => "audio/ogg",
            (MediaFormat::Flac, _) => "audio/flac",
            (MediaFormat::Wav, _) => "audio/wav",
        }
    }

    /// Whether every current browser plays it: the one default WebCraft names (`docs/design.md` §35.2).
    pub fn plays_everywhere(self) -> bool {
        matches!(self, MediaFormat::Mp4 | MediaFormat::Mp3 | MediaFormat::M4a)
    }
}

/// The endings each kind takes, for a sentence.
fn endings(kind: MediaKind) -> &'static str {
    match kind {
        MediaKind::Video => ".mp4, .m4v or .webm",
        MediaKind::Audio => ".mp3, .m4a, .ogg, .oga, .opus, .webm, .flac or .wav",
    }
}

/// Whether `path` is a file inside the site's folder, or why not: no scheme, no `//`, no leading `/`, no `..`, no character a path
/// here can't have.
fn in_folder(what: &str, path: &str) -> Result<(), String> {
    if path.is_empty() || path.len() > MAX_MEDIA_PATH_BYTES {
        return Err(format!("{what} is a path of 1 to {MAX_MEDIA_PATH_BYTES} characters"));
    }
    if path.contains(':') || path.starts_with('/') || path.contains('\\') || path.split('/').any(|seg| seg == ".." || seg == "." || seg.is_empty()) {
        return Err(format!("{what} {path:?} isn't a path inside the site's folder, like media/talk.mp4"));
    }
    if path.chars().any(|c| c.is_control() || c.is_whitespace() || "\"'()<>{}?#%".contains(c)) {
        return Err(format!("{what} {path:?} has a character a path here can't have"));
    }
    Ok(())
}

/// Whether `text` is one line of text HTML writes back as it was typed, of at most `most` characters, or why not.
fn one_line(what: &str, text: &str, most: usize) -> Result<(), String> {
    if text.chars().count() > most {
        return Err(format!("{what} can be at most {most} characters"));
    }
    if text.chars().any(char::is_control) || text.trim() != text || text.contains("  ") {
        return Err(format!("{what} is one line, with no space at either end and no two spaces in a row"));
    }
    Ok(())
}

/// Whether `lang` is a language tag: letters, digits and `-`, starting with 2 or 3 letters, at most 35 characters.
fn lang_ok(lang: &str) -> bool {
    let first = lang.split('-').next().unwrap_or("");
    lang.len() <= 35
        && (2..=3).contains(&first.len())
        && first.bytes().all(|b| b.is_ascii_alphabetic())
        && lang.split('-').all(|part| !part.is_empty() && part.len() <= 8 && part.bytes().all(|b| b.is_ascii_alphanumeric()))
}

/// Whether `transcript` is a page of the site or a file of its folder, or why not. Whether the page is there is export's to say.
pub fn transcript_ok(transcript: &Href) -> Result<(), String> {
    match transcript {
        Href::Page(slug) if !slug.trim().is_empty() => Ok(()),
        Href::Page(_) => Err("the transcript names no page".to_owned()),
        Href::Url(path) => in_folder("the transcript", path),
        Href::Hole(_) | Href::Row { .. } => Err("a transcript is a page or a file of the site, not a hole a server fills in".to_owned()),
    }
}

/// The sentence for why a media element's fields can't be used, or `None`.
pub fn media_error(el: &Element) -> Option<String> {
    let Tag::Media { kind, sources, poster, tracks, transcript, .. } = &el.tag else { return None };
    let kind = *kind;
    let error = || -> Result<(), String> {
        if let Some(title) = el.text.as_deref() {
            one_line("its title", title, MAX_MEDIA_TITLE_CHARS)?;
        }
        if sources.is_empty() || sources.len() > MAX_MEDIA_SOURCES {
            return Err(format!("{} plays 1 to {MAX_MEDIA_SOURCES} files", if kind == MediaKind::Audio { "audio" } else { "a video" }));
        }
        for (i, src) in sources.iter().enumerate() {
            in_folder("a source", src)?;
            if MediaFormat::of(kind, src).is_none() {
                return Err(format!("{src:?} isn't a file {} plays: it is {}", kind.element(), endings(kind)));
            }
            if sources.iter().take(i).any(|s| s == src) {
                return Err(format!("{src:?} is given twice"));
            }
        }
        match (kind, poster) {
            (MediaKind::Audio, Some(_)) => return Err("a poster is for a video; audio has nowhere to show it".to_owned()),
            (MediaKind::Video, Some(src)) => crate::poster_ok(src)?,
            (_, None) => {}
        }
        if kind == MediaKind::Audio && !tracks.is_empty() {
            return Err("tracks are for a video: browsers show none of audio, so audio has its transcript instead".to_owned());
        }
        if tracks.len() > MAX_MEDIA_TRACKS {
            return Err(format!("a video has at most {MAX_MEDIA_TRACKS} tracks"));
        }
        for (i, track) in tracks.iter().enumerate() {
            in_folder("a track", &track.src)?;
            if !track.src.to_ascii_lowercase().ends_with(".vtt") {
                return Err(format!("the track {:?} isn't a .vtt file: tracks are WebVTT", track.src));
            }
            if !lang_ok(&track.lang) {
                return Err(format!("the track {:?} needs its language, as a tag like en or pt-BR", track.src));
            }
            if track.label.trim().is_empty() {
                return Err(format!("the track {:?} needs a label: it names it in the player's menu", track.src));
            }
            one_line("a track's label", &track.label, MAX_TRACK_LABEL_CHARS)?;
            if track.default && tracks.iter().take(i).any(|t| t.default && t.kind == track.kind) {
                return Err(format!("only one {} track is on at the start", track.kind.word()));
            }
        }
        if let Some(t) = transcript {
            transcript_ok(t)?;
        }
        Ok(())
    };
    error().err()
}

/// A media element that breaks its rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaError {
    /// The page's file name (its slug).
    pub page: String,
    /// The element's layer name, or `audio` or `video` if it has none.
    pub element: String,
    /// A sentence.
    pub why: String,
}

impl fmt::Display for MediaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (on page {:?})", self.why, self.page)
    }
}

impl std::error::Error for MediaError {}

/// Whether `site` has a media element anywhere: such a file is written as version 2 ([`crate::file::file_version`]).
pub fn has_media(site: &Site) -> bool {
    site.pages.iter().any(|p| {
        let mut found = false;
        each(&p.body, |el| found |= matches!(el.tag, Tag::Media { .. }));
        found
    })
}

/// Checks every media element of a site; the first break is returned. `file` applies this to every site it reads or writes, `edit`
/// to every command and `export` before it writes.
pub fn media_ok(site: &Site) -> Result<(), MediaError> {
    for page in &site.pages {
        let mut first: Option<MediaError> = None;
        each(&page.body, |el| {
            if first.is_none()
                && let Tag::Media { kind, .. } = &el.tag
                && let Some(why) = media_error(el)
            {
                let element = if el.name.is_empty() { kind.element().to_owned() } else { el.name.clone() };
                first = Some(MediaError { page: page.slug.clone(), element, why });
            }
        });
        if let Some(e) = first {
            return Err(e);
        }
    }
    Ok(())
}

/// Each element of `body`, in document order, with an explicit stack so a deep tree can't overflow the call stack.
fn each<'a>(body: &'a [Element], mut f: impl FnMut(&'a Element)) {
    let mut todo: Vec<&Element> = body.iter().rev().collect();
    while let Some(el) = todo.pop() {
        f(el);
        todo.extend(el.children.iter().rev());
    }
}
