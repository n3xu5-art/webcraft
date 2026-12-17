//! A video from another party as export writes it (`docs/design.md` §15.6, WC-17c).
//!
//! Everything here is fixed text and the model's validated fields. The player's address is built by
//! [`webcraft_model::embed_url`] from fixed text and the checked video id, never from an address a person typed; the
//! script [`VIDEO_JS`] holds no word of the designer's (it reads the page it is on when the reader clicks, and sets what
//! it reads as properties, never as markup); and a hostile title reaches the page only through the one writer's
//! escaping, like every other text.
//!
//! - **`Player`** is one `iframe` to the player at the provider's privacy-enhanced origin.
//! - **`PosterFirst`** is a `figure` of the site's own markup: the poster (when there is one), a link to the video's own
//!   page, and a button that stays hidden unless [`VIDEO_JS`] runs. Nothing in it contacts another origin.

use webcraft_model::{Element, Site, Tag, VideoHost, VideoLoad, embed_url, watch_url};

use crate::ir::{ElementIr, Node};

/// The file the poster-first script is written to, beside the stylesheet; every page's `<head>` links it when any page
/// of the site holds a poster-first video.
pub const VIDEO_JS: &str = "video.js";

/// The catalogue entry of the plain embed.
pub const PLAYER_ENTRY: &str = "youtube-player";
/// The catalogue entry of the poster-first form.
pub const POSTER_FIRST_ENTRY: &str = "youtube-poster-first";

/// The origin the player is served from.
pub const YOUTUBE_PLAYER_ORIGIN: &str = "https://www.youtube-nocookie.com";
/// What a host's content security policy needs to let the player in, in one line.
pub const YOUTUBE_CSP: &str = "frame-src https://www.youtube-nocookie.com";

/// The player's `referrerpolicy`: the provider gets this page's origin and not its path.
pub const REFERRER_POLICY: &str = "strict-origin-when-cross-origin";
/// The player's `allow`.
pub const ALLOW: &str = "encrypted-media; picture-in-picture; fullscreen";
/// The poster-first button's words.
pub const PLAY_LABEL: &str = "Play here (loads YouTube)";
/// The words of the link before and after the title.
pub const LINK_BEFORE: &str = "Watch \u{201c}";
pub const LINK_AFTER: &str = "\u{201d} on YouTube";

/// The rules a site that holds a video needs, written once after the page rules and before the classes: without them a
/// browser draws an `iframe` with a border and 300 pixels of width. `:where` keeps them weaker than any class.
pub const VIDEO_RULES: &str = "
:where(iframe) {
  border: 0;
  width: 100%;
  max-width: 100%;
  aspect-ratio: 16 / 9;
}
";

/// The poster-first script: fixed text. It un-hides each play button; on a click it replaces the figure's poster and
/// button with the player (the same `iframe` the plain embed is), keeps the link, and moves focus to the player. One
/// listener on the document and one observer, so it works for figures a framework draws after the page loads. The
/// video's id is read from the page and checked again here before any address is made from it.
pub const VIDEO_SCRIPT: &str = "(function () {
  var ORIGIN = \"https://www.youtube-nocookie.com/embed/\";
  function show() {
    var buttons = document.querySelectorAll(\"[data-video] [data-video-play]\");
    for (var i = 0; i < buttons.length; i++) { buttons[i].hidden = false; }
  }
  show();
  if (typeof MutationObserver === \"function\") {
    new MutationObserver(show).observe(document.documentElement, { childList: true, subtree: true });
  }
  document.addEventListener(\"click\", function (event) {
    var target = event.target;
    var button = target && target.closest ? target.closest(\"[data-video-play]\") : null;
    var figure = button && button.closest ? button.closest(\"[data-video]\") : null;
    if (!figure) { return; }
    var id = figure.getAttribute(\"data-video\") || \"\";
    if (!/^[A-Za-z0-9_-]{11}$/.test(id)) { return; }
    var link = figure.querySelector(\"a\");
    var words = link ? link.textContent : \"\";
    var found = /^Watch \\u201c([\\s\\S]*)\\u201d on YouTube$/.exec(words);
    var frame = document.createElement(\"iframe\");
    frame.setAttribute(\"src\", ORIGIN + id);
    frame.setAttribute(\"title\", found ? found[1] : words);
    frame.setAttribute(\"loading\", \"lazy\");
    frame.setAttribute(\"referrerpolicy\", \"strict-origin-when-cross-origin\");
    frame.setAttribute(\"allow\", \"encrypted-media; picture-in-picture; fullscreen\");
    frame.setAttribute(\"allowfullscreen\", \"\");
    var poster = figure.querySelector(\"img\");
    if (poster && poster.parentNode === figure) { figure.replaceChild(frame, poster); } else { figure.insertBefore(frame, figure.firstChild); }
    figure.removeChild(button);
    frame.focus();
  });
})();
";

/// Whether any page of the site holds a poster-first video: the site then writes [`VIDEO_JS`].
pub fn has_poster_first(site: &Site) -> bool {
    let mut found = false;
    each_video(site, |_, _, _, load| found |= load == VideoLoad::PosterFirst);
    found
}

/// Whether any page of the site holds a video of either form: the site then writes [`VIDEO_RULES`], since the plain
/// player is an `iframe` and so is what `video.js` puts in the poster-first form's place.
pub fn has_video(site: &Site) -> bool {
    let mut found = false;
    each_video(site, |_, _, _, _| found = true);
    found
}

/// The script text, or nothing for a site with no poster-first video.
pub(crate) fn script(site: &Site) -> String {
    if has_poster_first(site) { VIDEO_SCRIPT.to_owned() } else { String::new() }
}

/// Each video of the site, page by page and in document order, with its page's slug and its place on it.
fn each_video(site: &Site, mut f: impl FnMut(&str, &[usize], VideoHost, VideoLoad)) {
    for page in &site.pages {
        let mut todo: Vec<(Vec<usize>, &Element)> = page.body.iter().enumerate().rev().map(|(i, el)| (vec![i], el)).collect();
        while let Some((path, el)) = todo.pop() {
            if let Tag::Video { host, load, .. } = &el.tag {
                f(&page.slug, &path, *host, *load);
            }
            if path.len() > crate::MAX_DEPTH {
                continue;
            }
            for (i, child) in el.children.iter().enumerate().rev() {
                let mut at = path.clone();
                at.push(i);
                todo.push((at, child));
            }
        }
    }
}

/// One video of a site, as the export's report tells it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThirdParty {
    /// The page's slug.
    pub page: String,
    /// The element's place on the page, as in `webcraft-edit`.
    pub path: Vec<usize>,
    /// The catalogue entry it was written as.
    pub entry: &'static str,
    /// The origins a host has to let the page's own markup reach: the player's.
    pub origins: Vec<String>,
    /// The content security policy additions a host needs for it, in one line.
    pub csp: String,
}

impl std::fmt::Display for ThirdParty {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let when = if self.entry == PLAYER_ENTRY { "as the page loads" } else { "only when the reader chooses to play it" };
        write!(f, "page {:?} loads {} {when}; a host needs {}", self.page, self.origins.join(", "), self.csp)
    }
}

/// The videos of the site, one entry each, in page order and, on a page, document order.
pub fn third_party(site: &Site) -> Vec<ThirdParty> {
    let mut out = Vec::new();
    each_video(site, |page, path, host, load| {
        let (origin, csp) = match host {
            VideoHost::YouTube => (YOUTUBE_PLAYER_ORIGIN, YOUTUBE_CSP),
        };
        let entry = match load {
            VideoLoad::Player => PLAYER_ENTRY,
            VideoLoad::PosterFirst => POSTER_FIRST_ENTRY,
        };
        out.push(ThirdParty { page: page.to_owned(), path: path.to_vec(), entry, origins: vec![origin.to_owned()], csp: csp.to_owned() });
    });
    out
}

/// The additions a site's videos need in one line: each directive once, in the order first needed (`frame-src a b`).
pub fn csp_line(list: &[ThirdParty]) -> String {
    let mut seen: Vec<&str> = Vec::new();
    for t in list {
        if !seen.contains(&t.csp.as_str()) {
            seen.push(t.csp.as_str());
        }
    }
    seen.join("; ")
}

/// The element's tag name and its own attributes (after `class`), for a video that validated. A refused id yields an
/// empty player address, which `video_ok` has already made unreachable.
pub(crate) fn tag_and_attrs(host: VideoHost, id: &str, title: &str, load: VideoLoad) -> (&'static str, Vec<(String, String)>) {
    match load {
        VideoLoad::Player => (
            "iframe",
            vec![
                ("src".to_owned(), embed_url(host, id).unwrap_or_default()),
                ("title".to_owned(), title.to_owned()),
                ("loading".to_owned(), "lazy".to_owned()),
                ("referrerpolicy".to_owned(), REFERRER_POLICY.to_owned()),
                ("allow".to_owned(), ALLOW.to_owned()),
                ("allowfullscreen".to_owned(), String::new()),
            ],
        ),
        VideoLoad::PosterFirst => ("figure", vec![("data-video".to_owned(), id.to_owned())]),
    }
}

/// What a poster-first figure holds: the poster, the link and the button.
pub(crate) fn poster_first_children(host: VideoHost, id: &str, title: &str, poster: Option<&str>, path: &[usize]) -> Vec<Node> {
    let leaf = |tag: &'static str, attrs: Vec<(String, String)>, text: Option<String>, void: bool| {
        Node::Element(ElementIr {
            tag,
            attrs,
            children: text.into_iter().map(Node::Text).collect(),
            path: path.to_vec(),
            void,
            data: None,
            inline: false,
        })
    };
    let mut kids = Vec::with_capacity(3);
    if let Some(src) = poster {
        kids.push(leaf("img", vec![("src".to_owned(), src.to_owned()), ("alt".to_owned(), String::new())], None, true));
    }
    kids.push(leaf(
        "a",
        vec![("href".to_owned(), watch_url(host, id).unwrap_or_default())],
        Some(format!("{LINK_BEFORE}{title}{LINK_AFTER}")),
        false,
    ));
    kids.push(leaf(
        "button",
        vec![("type".to_owned(), "button".to_owned()), ("data-video-play".to_owned(), String::new()), ("hidden".to_owned(), String::new())],
        Some(PLAY_LABEL.to_owned()),
        false,
    ));
    kids
}
