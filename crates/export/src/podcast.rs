//! Podcast feeds (#203h, `docs/design.md` §37.5): RSS 2.0, which podcast apps and directories read, with one enclosure an episode and
//! the Podcasting 2.0 `podcast:transcript` tag, written with craft-xml. `serve` reads the rows and the files and gives this module each
//! episode's words, addresses, date, length and type; this module only writes them.
//!
//! - **Every address is whole,** at the version's public address: an episode's `guid` is its row's address on the item page, which
//!   never changes while the row and the address stay.
//! - **Dates are RFC 822** (`pubDate`, `lastBuildDate`), as RSS 2.0 asks, and `serve` gives them so.
//! - **Directories' own tags** (an image, a category, iTunes' `explicit`) aren't written: they need settings the site doesn't have yet.

/// The media type of an RSS feed.
pub const MEDIA_TYPE: &str = "application/rss+xml";
/// The Atom namespace, for the feed's `atom:link rel="self"`, which RSS 2.0 has no element of its own for.
pub const ATOM: &str = crate::atom::NAMESPACE;
/// The Podcasting 2.0 namespace, for `podcast:transcript`.
pub const PODCAST: &str = "https://podcastindex.org/namespace/1.0";

/// A podcast, as `serve` gathered it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Podcast {
    /// The feed's own address.
    pub url: String,
    /// The address of the page the feed is of: the channel's `link`.
    pub page_url: String,
    /// The page's title: the channel's title and description.
    pub title: String,
    /// The site's language, as its `lang`.
    pub lang: String,
    /// The newest episode's date, or when the feed was read if it has none.
    pub updated: String,
    pub episodes: Vec<Episode>,
}

/// One episode: a row with a file to play.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Episode {
    /// The row's address on its item page: the item's `link` and `guid`.
    pub url: String,
    pub title: String,
    pub date: String,
    pub summary: Option<String>,
    /// The audio's whole address, its length in bytes and its media type.
    pub audio: (String, u64, String),
    /// The transcript's whole address, if it has one.
    pub transcript: Option<String>,
}

impl Podcast {
    /// The podcast as an RSS 2.0 document.
    pub fn xml(&self) -> String {
        let mut w = craft_xml::Writer::pretty("  ");
        w.decl(false);
        w.tag("rss").attr("version", "2.0").attr("xmlns:atom", ATOM).attr("xmlns:podcast", PODCAST).open();
        w.open("channel", &[]);
        w.leaf("title", &[], &self.title);
        w.leaf("link", &[], &self.page_url);
        w.leaf("description", &[], &self.title);
        w.leaf("language", &[], &self.lang);
        w.leaf("lastBuildDate", &[], &self.updated);
        w.tag("atom:link").attr("href", &self.url).attr("rel", "self").attr("type", MEDIA_TYPE).empty();
        for episode in &self.episodes {
            w.open("item", &[]);
            w.leaf("title", &[], &episode.title);
            w.leaf("link", &[], &episode.url);
            w.leaf("guid", &[("isPermaLink", "true")], &episode.url);
            w.leaf("pubDate", &[], &episode.date);
            if let Some(summary) = &episode.summary {
                w.leaf("description", &[], summary);
            }
            let (url, length, kind) = &episode.audio;
            w.tag("enclosure").attr("url", url).attr("length", length).attr("type", kind).empty();
            if let Some(transcript) = &episode.transcript {
                w.tag("podcast:transcript").attr("url", transcript).attr("type", "text/vtt").empty();
            }
            w.close();
        }
        w.close();
        w.finish()
    }
}
