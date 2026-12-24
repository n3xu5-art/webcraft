//! `sitemap.xml` (#203e, `docs/design.md` §37.4): every page anyone may see, at the version's public address, in the sitemaps.org 0.9
//! format, written with craft-xml.
//!
//! - **The address is the version's own** ([`Site::public_address`]): the host's for the main version, a mirror's for that mirror. Without
//!   one nothing is written: an address is never guessed.
//! - **Left out:** pages behind sign-in ([`Page::access`]), data item pages ([`Page::item`]), a review draft and an edit build.
//! - **Each page's address is where its target serves it:** `/` for the home page, `/about.html` for the others, and `/about/` under
//!   Zola, which rewrites the list as it rewrites every link.
//! - **`site.sitemap` off** writes none.

use webcraft_model::{Page, Site};

use crate::Build;

/// The file's name, at the top of the site.
pub const SITEMAP: &str = "sitemap.xml";
/// The namespace of the sitemaps.org 0.9 format.
pub const NAMESPACE: &str = "http://www.sitemaps.org/schemas/sitemap/0.9";
/// The most addresses one sitemap file may list (sitemaps.org).
pub const MAX_URLS: usize = 50_000;

/// What a sitemap lists: the address everything starts with, and each page's path from the top of the site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sitemap {
    /// The version's public address, without a `/` at its end.
    pub base: String,
    /// Each listed page's path, starting with `/`, in the site's page order.
    pub paths: Vec<String>,
}

/// Whether anyone may see `page` at an address of its own: not behind sign-in, and not an item page.
pub fn listed(page: &Page) -> bool {
    page.access.is_anyone() && page.item.is_none()
}

/// The sitemap of `site` (one version, as [`Site::version`] gives it), for a build of it; `None` when none is written.
pub(crate) fn of(site: &Site, build: Build) -> Option<Sitemap> {
    if build != Build::Live || !site.sitemap {
        return None;
    }
    let base = site.public_address()?.trim_end_matches('/').to_owned();
    let paths =
        site.pages.iter().filter(|p| listed(p)).map(|p| if p.slug == "index" { "/".to_owned() } else { format!("/{}.html", p.slug) }).collect();
    Some(Sitemap { base, paths })
}

impl Sitemap {
    /// The file's text: a `urlset` with one `url` and its `loc` for each page, the first [`MAX_URLS`] of them.
    pub fn xml(&self) -> String {
        let mut w = craft_xml::Writer::pretty("  ");
        w.decl(false);
        w.tag("urlset").attr("xmlns", NAMESPACE).open();
        for path in self.paths.iter().take(MAX_URLS) {
            w.open("url", &[]);
            w.leaf("loc", &[], &[self.base.as_str(), path].concat());
            w.close();
        }
        w.finish()
    }
}
