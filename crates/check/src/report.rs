//! What a check says: the report as data (it is the JSON, `docs/schema/webcraft-site-check.schema.json`) and as sentences.

use serde::Serialize;

/// The `format` member of the JSON.
pub const FORMAT: &str = "webcraft-site-check";

/// Where the pages came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// The site's `sitemap.xml` (or the one `robots.txt` names).
    Sitemap,
    /// Its own links, followed from the address given.
    Links,
}

/// What the site's `robots.txt` was.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RobotsState {
    /// Read; its rules for WebCraft were followed.
    Followed,
    /// The site has none (a 4xx answer): everything may be fetched.
    Missing,
    /// It could not be had (a server error, a timeout): nothing was fetched, as RFC 9309 says.
    Unreachable,
}

/// What WebCraft can say of the certificate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum CertificateState {
    /// The address is `http`: there is no certificate.
    NotHttps,
    /// `ureq`, the HTTP crate every host here uses, checks the certificate but does not hand it back, so its expiry cannot be read
    /// without a new crate to read certificates.
    NotAvailable,
}

#[derive(Clone, Debug, Serialize)]
pub struct Certificate {
    pub status: CertificateState,
    pub note: String,
}

/// A link or image that is not whole.
#[derive(Clone, Debug, Serialize)]
pub struct Broken {
    pub url: String,
    /// The status code, when the server answered.
    pub status: Option<u16>,
    /// In words: `404`, `timed out`, `too many redirects`.
    pub problem: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct PageReport {
    pub url: String,
    /// The final status code; `None` when nothing answered or `robots.txt` refused the page.
    pub status: Option<u16>,
    /// Why nothing answered, in words.
    pub error: Option<String>,
    /// `robots.txt` refuses this page: it was not fetched.
    pub refused_by_robots: bool,
    /// Where the page's redirects ended, when it redirected.
    pub redirected_to: Option<String>,
    pub redirects: u32,
    /// Milliseconds to the first byte of the answer, redirects included.
    pub ttfb_ms: u64,
    /// Milliseconds to the whole page, redirects included.
    pub total_ms: u64,
    /// Bytes of the page read (at most the read limit).
    pub bytes: u64,
    /// The page is longer than the limit read.
    pub truncated: bool,
    /// Whether an HTML page has a `main` landmark; `None` for anything else.
    pub has_main: Option<bool>,
    /// Whether an HTML page has a `title` with words in it; `None` for anything else.
    pub has_title: Option<bool>,
    pub broken_links: Vec<Broken>,
    pub broken_images: Vec<Broken>,
}

impl PageReport {
    /// Whether this page has anything a person should look at.
    pub fn has_problem(&self) -> bool {
        self.refused_by_robots
            || self.error.is_some()
            || self.status.is_none_or(|s| s >= 400)
            || self.has_main == Some(false)
            || self.has_title == Some(false)
            || !self.broken_links.is_empty()
            || !self.broken_images.is_empty()
    }
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Summary {
    pub pages: u32,
    pub pages_with_problems: u32,
    pub broken_links: u32,
    pub broken_images: u32,
    /// Requests made to check links and images (each address once).
    pub link_checks: u32,
    /// Links and images on another origin, not checked (`--external` checks them).
    pub other_origin_not_checked: u32,
    /// Links and images `robots.txt` refuses, not checked.
    pub refused_by_robots_not_checked: u32,
    /// Links and images left unchecked because the run had made its most link checks.
    pub over_limit_not_checked: u32,
    /// More pages were found than the 500 a run checks.
    pub page_limit_reached: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Report {
    pub format: &'static str,
    pub version: u32,
    /// The address given, as WebCraft read it.
    pub url: String,
    /// The origin whose pages were checked.
    pub origin: String,
    pub source: Source,
    pub robots: RobotsState,
    pub certificate: Certificate,
    pub pages: Vec<PageReport>,
    pub summary: Summary,
}

impl Report {
    /// Whether anything in the report needs a look.
    pub fn has_problems(&self) -> bool {
        self.robots == RobotsState::Unreachable || self.pages.iter().any(PageReport::has_problem)
    }

    /// The report as lines: one per page, its problems under it, and a closing summary.
    pub fn text(&self) -> String {
        let mut out = String::new();
        let how = match self.source {
            Source::Sitemap => "from its sitemap",
            Source::Links => "by following its links",
        };
        out.push_str(&format!("{}: {} page{} {how}\n", self.origin, self.pages.len(), plural(self.pages.len())));
        match self.robots {
            RobotsState::Followed => {}
            RobotsState::Missing => out.push_str("robots.txt: none, so every page may be fetched\n"),
            RobotsState::Unreachable => out.push_str("robots.txt: could not be read, so nothing was fetched\n"),
        }
        out.push_str(&format!("certificate: {}\n\n", self.certificate.note));
        for page in &self.pages {
            out.push_str(&page.line());
            out.push('\n');
            for problem in page.problems() {
                out.push_str("    ");
                out.push_str(&problem);
                out.push('\n');
            }
        }
        let s = &self.summary;
        out.push_str(&format!(
            "\n{} page{} checked, {} with problems; {} broken link{}, {} broken image{}; {} link check{} made.\n",
            s.pages,
            plural(s.pages as usize),
            s.pages_with_problems,
            s.broken_links,
            plural(s.broken_links as usize),
            s.broken_images,
            plural(s.broken_images as usize),
            s.link_checks,
            plural(s.link_checks as usize),
        ));
        if s.page_limit_reached {
            out.push_str(&format!("More pages were found than the {} a check reads; the rest were left out.\n", crate::max_pages()));
        }
        if s.other_origin_not_checked > 0 {
            out.push_str(&format!(
                "{} link{} to other sites not checked (--external checks them).\n",
                s.other_origin_not_checked,
                plural(s.other_origin_not_checked as usize)
            ));
        }
        if s.refused_by_robots_not_checked > 0 {
            out.push_str(&format!(
                "{} link{} not checked because robots.txt refuses them.\n",
                s.refused_by_robots_not_checked,
                plural(s.refused_by_robots_not_checked as usize)
            ));
        }
        if s.over_limit_not_checked > 0 {
            out.push_str(&format!(
                "{} link{} not checked: a run makes at most {} link checks.\n",
                s.over_limit_not_checked,
                plural(s.over_limit_not_checked as usize),
                crate::MAX_LINK_CHECKS
            ));
        }
        out
    }
}

impl PageReport {
    fn line(&self) -> String {
        if self.refused_by_robots {
            return format!("---  {}  refused by robots.txt, not fetched", self.url);
        }
        match (self.status, &self.error) {
            (Some(status), _) => format!(
                "{status}  {}  first byte {} ms, total {} ms, {}{}",
                self.url,
                self.ttfb_ms,
                self.total_ms,
                size(self.bytes),
                if self.truncated { " (cut at the limit)" } else { "" }
            ),
            (None, Some(why)) => format!("---  {}  {why}", self.url),
            (None, None) => format!("---  {}", self.url),
        }
    }

    fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(to) = &self.redirected_to {
            out.push(format!("redirects to {to}"));
        }
        if self.status.is_some_and(|s| s >= 400) {
            out.push("the page did not load".to_owned());
        }
        if self.has_main == Some(false) {
            out.push("no main landmark".to_owned());
        }
        if self.has_title == Some(false) {
            out.push("no title".to_owned());
        }
        out.extend(self.broken_links.iter().map(|b| format!("broken link: {} ({})", b.url, b.problem)));
        out.extend(self.broken_images.iter().map(|b| format!("broken image: {} ({})", b.url, b.problem)));
        out
    }
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

fn size(bytes: u64) -> String {
    if bytes < 1024 { format!("{bytes} B") } else { format!("{:.1} KiB", bytes as f64 / 1024.0) }
}
