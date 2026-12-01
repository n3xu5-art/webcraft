//! Reading back a video (`docs/design.md` §15.6, WC-17c): exactly what export writes, in both forms, and nothing else.
//! An `iframe` or a `figure[data-video]` that differs in any way from what WebCraft writes is not a video: an `iframe`
//! stays what it is today (reported, not kept), and the figure is read as any figure is.

use webcraft_export::video::{ALLOW, LINK_AFTER, LINK_BEFORE, PLAY_LABEL, REFERRER_POLICY};
use webcraft_htmlread::{Element as HtmlEl, Node as HtmlNode};
use webcraft_model::{Tag, VideoHost, VideoLoad, poster_ok, video_id_ok, video_title_ok, watch_url};

/// The attributes the importer's own naming adds beside what export writes.
const OWN: [&str; 2] = ["class", crate::page::NAME_ATTR];

const EMBED: &str = "https://www.youtube-nocookie.com/embed/";

fn only_own_and(el: &HtmlEl, written: &[&str]) -> bool {
    el.attrs.iter().all(|(n, _)| written.contains(&n.as_str()) || OWN.contains(&n.as_str()))
}

/// The elements of `el`'s children, or `None` when it holds any text that isn't white space.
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

fn text_of(el: &HtmlEl) -> Option<String> {
    let mut s = String::new();
    for node in &el.children {
        match node {
            HtmlNode::Text(t) => s.push_str(t),
            HtmlNode::Element(_) => return None,
        }
    }
    Some(s)
}

/// The video an `iframe` is, when it is exactly the plain player export writes.
pub(crate) fn player(el: &HtmlEl) -> Option<Tag> {
    if el.name != "iframe" || !only_own_and(el, &["src", "title", "loading", "referrerpolicy", "allow", "allowfullscreen"]) {
        return None;
    }
    let id = el.attr("src")?.strip_prefix(EMBED)?;
    video_id_ok(VideoHost::YouTube, id).ok()?;
    let title = el.attr("title")?;
    video_title_ok(title).ok()?;
    let exact = el.attr("loading") == Some("lazy")
        && el.attr("referrerpolicy") == Some(REFERRER_POLICY)
        && el.attr("allow") == Some(ALLOW)
        && el.attr("allowfullscreen").is_some()
        && elements(el)?.is_empty();
    exact.then(|| Tag::Video { host: VideoHost::YouTube, id: id.to_owned(), title: title.to_owned(), poster: None, load: VideoLoad::Player })
}

/// The video a `figure` is, when it is exactly the poster-first form export writes.
pub(crate) fn poster_first(el: &HtmlEl) -> Option<Tag> {
    if el.name != "figure" || !only_own_and(el, &["data-video"]) {
        return None;
    }
    let id = el.attr("data-video")?;
    video_id_ok(VideoHost::YouTube, id).ok()?;
    let kids = elements(el)?;
    let (poster, rest) = match kids.split_first() {
        Some((img, rest)) if img.name == "img" => {
            let src = img.attr("src")?;
            poster_ok(src).ok()?;
            (img.attr("alt") == Some("") && only_own_and(img, &["src", "alt"]) && elements(img)?.is_empty()).then_some(())?;
            (Some(src.to_owned()), rest)
        }
        _ => (None, kids.as_slice()),
    };
    let [link, button] = rest else { return None };
    if link.name != "a" || !only_own_and(link, &["href"]) || link.attr("href") != watch_url(VideoHost::YouTube, id).as_deref() {
        return None;
    }
    let title = text_of(link)?.strip_prefix(LINK_BEFORE)?.strip_suffix(LINK_AFTER)?.to_owned();
    video_title_ok(&title).ok()?;
    let is_button = button.name == "button"
        && only_own_and(button, &["type", "data-video-play", "hidden"])
        && button.attr("type") == Some("button")
        && button.attr("data-video-play").is_some()
        && button.attr("hidden").is_some()
        && text_of(button).as_deref() == Some(PLAY_LABEL);
    is_button.then(|| Tag::Video { host: VideoHost::YouTube, id: id.to_owned(), title, poster, load: VideoLoad::PosterFirst })
}
