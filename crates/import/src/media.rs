//! Reading audio and video back (issue #196d, `docs/design.md` §35.2): an `<audio>` or `<video>` whose files are the site's own becomes a
//! `Media`, with its `<source>` and `<track>` elements, and so does the `figure` export writes around one, its caption read as the title
//! and its link as the transcript. `autoplay` is dropped, and that is said. Whatever the model would refuse (a file from another site, a
//! format the kind doesn't play, a poster on audio) is not read here, and stays an island as before.

use std::collections::BTreeSet;

use webcraft_htmlread::{Element as HtmlEl, Node as HtmlNode};
use webcraft_model::{Element, Href, MediaKind, MediaTrack, Tag, TrackKind, media_error};

/// What reading an element as audio or a video found: the tag, its title, and what to say about it.
pub(crate) struct Read {
    pub(crate) tag: Tag,
    pub(crate) title: Option<String>,
    pub(crate) notes: Vec<(String, String)>,
}

/// The attributes a player may have that need no word: export writes its own `controls`, `preload` and `playsinline`, and `muted`
/// changes nothing for a player that never starts by itself.
const QUIET: [&str; 9] = ["controls", "preload", "playsinline", "muted", "src", "poster", "loop", "aria-label", "title"];

/// `el` as audio or a video, when it is one whose files are the site's own: a bare `<audio>` or `<video>`, or the `figure` export writes
/// around one. `slugs` are the site's pages, which a transcript link may name.
pub(crate) fn read(el: &HtmlEl, slugs: &BTreeSet<String>) -> Option<Read> {
    match el.name.as_str() {
        "audio" | "video" => player(el, None),
        "figure" => figure(el, slugs),
        _ => None,
    }
}

/// The elements among `el`'s children, or `None` when it holds text that isn't white space.
fn elements(el: &HtmlEl) -> Option<Vec<&HtmlEl>> {
    let mut out = Vec::new();
    for node in &el.children {
        match node {
            HtmlNode::Element(e) => out.push(e),
            HtmlNode::Text(t) if t.trim().is_empty() => {}
            HtmlNode::Text(_) => return None,
        }
    }
    Some(out)
}

/// A path as the site's folder knows it: a leading `/` or `./` is the folder itself. `None` for an address of another site.
fn own_path(path: &str) -> Option<String> {
    let path = path.trim();
    if path.contains("://") || path.starts_with("//") || path.contains(':') {
        return None;
    }
    let path = path.strip_prefix("./").or_else(|| path.strip_prefix('/')).unwrap_or(path);
    (!path.is_empty()).then(|| path.to_owned())
}

/// The `figure` export writes: one player, then a `figcaption` of the title and a link to the transcript, when there is either.
fn figure(el: &HtmlEl, slugs: &BTreeSet<String>) -> Option<Read> {
    let kids = elements(el)?;
    let (play, caption) = match kids.as_slice() {
        [play] => (*play, None),
        [play, caption] if caption.name == "figcaption" => (*play, Some(*caption)),
        _ => return None,
    };
    if !matches!(play.name.as_str(), "audio" | "video") {
        return None;
    }
    let mut title = None;
    let mut transcript = None;
    if let Some(caption) = caption {
        let mut text = String::new();
        for node in &caption.children {
            match node {
                HtmlNode::Text(t) => text.push_str(t),
                // The transcript link export writes; anything else in the caption makes it a figure of its own.
                HtmlNode::Element(a) if a.name == "a" && transcript.is_none() => {
                    let href = a.attr("href")?;
                    transcript = Some(match href.strip_suffix(".html").filter(|s| slugs.contains(*s)) {
                        Some(slug) => Href::Page(slug.to_owned()),
                        None => Href::Url(own_path(href)?),
                    });
                }
                HtmlNode::Element(_) => return None,
            }
        }
        title = Some(text.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|t| !t.is_empty());
    }
    let mut read = player(play, transcript)?;
    if title.is_some() {
        read.title = title;
    }
    Some(read)
}

/// A bare `<audio>` or `<video>`: its files from `src` or its `<source>` elements, its tracks, poster, loop and title.
fn player(el: &HtmlEl, transcript: Option<Href>) -> Option<Read> {
    let kind = if el.name == "audio" { MediaKind::Audio } else { MediaKind::Video };
    let mut notes = Vec::new();
    let mut sources = Vec::new();
    if let Some(src) = el.attr("src") {
        sources.push(own_path(src)?);
    }
    let mut tracks = Vec::new();
    for child in elements_loose(el) {
        match child.name.as_str() {
            "source" => sources.push(own_path(child.attr("src")?)?),
            "track" => {
                let kind = match child.attr("kind").unwrap_or("subtitles") {
                    "captions" => TrackKind::Captions,
                    "subtitles" => TrackKind::Subtitles,
                    "descriptions" => TrackKind::Descriptions,
                    "chapters" => TrackKind::Chapters,
                    _ => return None,
                };
                let lang = child.attr("srclang")?.to_owned();
                let label = child.attr("label").map_or_else(|| lang.clone(), str::to_owned);
                tracks.push(MediaTrack { src: own_path(child.attr("src")?)?, kind, lang, label, default: child.attr("default").is_some() });
            }
            // The link for a browser that plays none of the files: export writes its own.
            "a" => {}
            _ => return None,
        }
    }
    let poster = el.attr("poster").map(own_path).map(|p| p.ok_or(())).transpose().ok()?;
    if el.attr("autoplay").is_some() {
        notes.push(("its `autoplay`".to_owned(), "dropped: WebCraft never starts audio or a video by itself".to_owned()));
    }
    for (name, _) in &el.attrs {
        if !QUIET.contains(&name.as_str()) && name != "autoplay" && name != "class" && name != crate::page::NAME_ATTR {
            notes.push((format!("its `{name}` attribute"), "the model doesn't hold this attribute".to_owned()));
        }
    }
    let title = el.attr("aria-label").or_else(|| el.attr("title")).map(|t| t.split_whitespace().collect::<Vec<_>>().join(" "));
    let tag = Tag::Media { kind, sources, poster, tracks, transcript, loops: el.attr("loop").is_some(), speech: true };
    // Judged as the model judges it, so what is read is never refused later; anything else stays an island.
    let probe = Element::new(tag.clone(), "media").with_text(title.clone().unwrap_or_default());
    if media_error(&probe).is_some() {
        return None;
    }
    Some(Read { tag, title: title.filter(|t| !t.is_empty()), notes })
}

/// The elements among `el`'s children, any text (a browser's fallback words) passed over.
fn elements_loose(el: &HtmlEl) -> impl Iterator<Item = &HtmlEl> {
    el.children.iter().filter_map(|n| match n {
        HtmlNode::Element(e) => Some(e),
        HtmlNode::Text(_) => None,
    })
}

/// The title an element read by [`read`] has, for the kept element's text.
pub(crate) fn title(el: &HtmlEl, slugs: &BTreeSet<String>) -> String {
    read(el, slugs).and_then(|r| r.title).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_paths_are_read_from_the_folder_and_other_sites_are_not() {
        assert_eq!(own_path("media/a.mp4").as_deref(), Some("media/a.mp4"));
        assert_eq!(own_path("/media/a.mp4").as_deref(), Some("media/a.mp4"));
        assert_eq!(own_path("./a.mp3").as_deref(), Some("a.mp3"));
        for other in ["https://cdn.example/a.mp4", "//cdn.example/a.mp4", "data:video/mp4;base64,AA", "/", ""] {
            assert_eq!(own_path(other), None, "{other}");
        }
    }
}
