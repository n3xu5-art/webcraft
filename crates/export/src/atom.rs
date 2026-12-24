//! Atom feeds (#203g, `docs/design.md` §37.5, RFC 4287), written with craft-xml. `serve` reads the rows and gives this module each
//! entry's words, address and date; this module only writes them.
//!
//! - **Every address is whole** (the version's public address and the path), so the feed's and each entry's `id` is an IRI that never
//!   changes while the row and the address stay: the entry's is the row's address on its item page.
//! - **The author is the site,** by name, since a row names no person; every entry so has one through the feed.
//! - **Dates are RFC 3339,** as `serve` gives them.

/// The media type of an Atom feed.
pub const MEDIA_TYPE: &str = "application/atom+xml";
/// The Atom namespace.
pub const NAMESPACE: &str = "http://www.w3.org/2005/Atom";

/// A feed, as `serve` gathered it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Feed {
    /// The feed's own address: its `id` and its `rel="self"` link.
    pub url: String,
    /// The address of the page the feed is of: its `rel="alternate"` link.
    pub page_url: String,
    /// The page's title.
    pub title: String,
    /// The site's name, the feed's author.
    pub author: String,
    /// The newest entry's date, or when the feed was read if it has none.
    pub updated: String,
    pub entries: Vec<Entry>,
}

/// One entry: a row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The row's address on its item page: the entry's `id` and its link.
    pub url: String,
    pub title: String,
    pub updated: String,
    pub summary: Option<String>,
}

impl Feed {
    /// The feed as an Atom document.
    pub fn xml(&self) -> String {
        let mut w = craft_xml::Writer::pretty("  ");
        w.decl(false);
        w.tag("feed").attr("xmlns", NAMESPACE).open();
        w.leaf("id", &[], &self.url);
        w.leaf("title", &[], &self.title);
        w.leaf("updated", &[], &self.updated);
        w.open("author", &[]);
        w.leaf("name", &[], &self.author);
        w.close();
        w.tag("link").attr("rel", "self").attr("type", MEDIA_TYPE).attr("href", &self.url).empty();
        w.tag("link").attr("rel", "alternate").attr("type", "text/html").attr("href", &self.page_url).empty();
        for entry in &self.entries {
            w.open("entry", &[]);
            w.leaf("id", &[], &entry.url);
            w.leaf("title", &[], &entry.title);
            w.leaf("updated", &[], &entry.updated);
            w.tag("link").attr("rel", "alternate").attr("type", "text/html").attr("href", &entry.url).empty();
            if let Some(summary) = &entry.summary {
                w.leaf("summary", &[], summary);
            }
            w.close();
        }
        w.finish()
    }
}
