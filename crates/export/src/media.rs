//! Audio and a video of the site's own files as export writes them (issue #196, `docs/design.md` §35.2): a `figure` holding the
//! browser's own player and a caption, in every target. No script: the player's controls are the browser's.
//!
//! ```html
//! <figure>
//!   <video controls preload="metadata" playsinline aria-label="Title">
//!     <source src="talk.mp4" type="video/mp4">
//!     <track kind="captions" srclang="en" label="English" src="talk.en.vtt" default>
//!     <a href="talk.mp4">Download “Title”</a>
//!   </video>
//!   <figcaption>Title <a href="talk-transcript.html">Transcript</a></figcaption>
//! </figure>
//! ```
//!
//! Every field was judged by `webcraft_model::media_ok` before this runs: each path is a plain path of the site's folder.

use webcraft_model::{MediaFormat, MediaKind, MediaTrack};

use crate::ir::{ElementIr, Node};

/// The words of the link inside the player, for a browser that plays none of the files.
pub const DOWNLOAD_BEFORE: &str = "Download \u{201c}";
pub const DOWNLOAD_AFTER: &str = "\u{201d}";
/// The transcript link's words.
pub const TRANSCRIPT: &str = "Transcript";

/// The rules a site that holds audio or a video needs, written once after the page rules and before the classes (#196e): a browser
/// draws its player 300 pixels wide whatever the room, so on a narrow screen the page would scroll sideways (WCAG 1.4.10). A video
/// keeps its shape as it narrows. `:where` keeps them weaker than any class.
pub const MEDIA_RULES: &str = "
:where(audio, video) {
  max-width: 100%;
}

:where(video) {
  height: auto;
}
";

/// What a media element writes inside its `figure`: the player, then the caption when there is a title or a transcript.
pub(crate) struct Media<'a> {
    pub kind: MediaKind,
    pub sources: &'a [String],
    pub poster: Option<&'a str>,
    pub tracks: &'a [MediaTrack],
    /// The transcript's address, already made (a page's file or a file's path).
    pub transcript: Option<String>,
    pub loops: bool,
    pub title: Option<&'a str>,
}

impl Media<'_> {
    pub(crate) fn children(&self, path: &[usize]) -> Vec<Node> {
        let el = |tag: &'static str, attrs: Vec<(String, String)>, children: Vec<Node>, void: bool| {
            Node::Element(ElementIr { tag, attrs, children, path: path.to_vec(), void, data: None, inline: false })
        };
        let pair = |n: &str, v: &str| (n.to_owned(), v.to_owned());
        let title = self.title.map(str::trim).filter(|t| !t.is_empty());
        let mut attrs = vec![pair("controls", ""), pair("preload", "metadata")];
        if self.kind == MediaKind::Video {
            attrs.push(pair("playsinline", ""));
        }
        if self.loops {
            attrs.push(pair("loop", ""));
        }
        if let Some(poster) = self.poster {
            attrs.push(pair("poster", poster));
        }
        if let Some(t) = title {
            attrs.push(pair("aria-label", t));
        }
        let mut inside = Vec::with_capacity(self.sources.len() + self.tracks.len() + 1);
        for src in self.sources {
            let mut a = vec![pair("src", src)];
            if let Some(format) = MediaFormat::of(self.kind, src) {
                a.push(pair("type", format.media_type(self.kind)));
            }
            inside.push(el("source", a, Vec::new(), true));
        }
        for track in self.tracks {
            let mut a = vec![pair("kind", track.kind.word()), pair("srclang", &track.lang), pair("label", &track.label), pair("src", &track.src)];
            if track.default {
                a.push(pair("default", ""));
            }
            inside.push(el("track", a, Vec::new(), true));
        }
        if let Some(first) = self.sources.first() {
            let name = title.unwrap_or_else(|| first.rsplit('/').next().unwrap_or(first));
            inside.push(el("a", vec![pair("href", first)], vec![Node::Text(format!("{DOWNLOAD_BEFORE}{name}{DOWNLOAD_AFTER}"))], false));
        }
        let mut kids = vec![el(self.kind.element(), attrs, inside, false)];
        if title.is_some() || self.transcript.is_some() {
            let mut caption = Vec::with_capacity(2);
            if let Some(t) = title {
                caption.push(Node::Text(t.to_owned()));
            }
            if let Some(href) = &self.transcript {
                caption.push(el("a", vec![pair("href", href)], vec![Node::Text(TRANSCRIPT.to_owned())], false));
            }
            kids.push(el("figcaption", Vec::new(), caption, false));
        }
        kids
    }
}
