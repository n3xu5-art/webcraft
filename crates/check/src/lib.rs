#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
//! `webcraft-cli check <url>`: a live site's health (`docs/design.md` §16.3, WC-22a).
//!
//! [`check`] finds a site's pages (its sitemap, else its own links, at most [`max_pages`]), fetches each one and reports its status, time to
//! first byte and in full, size, whether it has a `main` landmark and a `title`, and which of its links and images are broken. Links and
//! images on the same origin are checked; those on other origins only when [`Options::external`] is set.
//!
//! This is a separate crate so the command line stays thin and the network and the reading of a stranger's pages sit in one place. It
//! uses only crates the workspace already has: `ureq` (as `webcraft-publish` does), `webcraft-htmlread` for links and images, `craft-xml`
//! for sitemaps and `url` for resolving addresses.
//!
//! Manners: one request at a time; a `User-Agent` naming WebCraft and its version; `robots.txt` read for every origin touched and
//! obeyed, `Crawl-delay` included (up to ten seconds); a ten-second timeout on each request; at most five redirects; nothing followed
//! off the origin unless `external`. Every page is hostile: reads are capped (5 MiB of a page, 10 MiB of a sitemap), and nothing here
//! panics on what a server sends.
//!
//! The certificate's expiry is **not available**: `ureq` verifies the certificate with the operating system but does not hand it back, and
//! reading one would take a certificate parser this workspace does not have. The report says so rather than guessing.

mod fetch;
mod gather;
mod report;
mod robots;
mod status;

use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Duration;

pub use fetch::user_agent;
use fetch::{Fetcher, MAX_REDIRECTS, Method, Reply};
pub use gather::{Gather, Gathered, Kept, gather};
pub use report::{Broken, Certificate, CertificateState, FORMAT, PageReport, Report, RobotsState, Source, Summary};
pub use robots::Robots;
pub use status::{FlowCounts, MAX_ENTRIES, OUTBOX_LIMIT, STATUS_PATH, ServedStatus, StatusV1, fetch_status, outbox_limit, read_status, status_url};
use url::Url;
use webcraft_htmlread::{Limits, Node, parse};

/// The most pages one check reads.
pub const MAX_PAGES: usize = 500;

/// The most pages a check reads now: `check.pages` in `[limits]` ([`MAX_PAGES`] by default, `usize::MAX` for no limit).
pub fn max_pages() -> usize {
    webcraft_model::limits::most(webcraft_model::limits::current().check.pages)
}

/// The largest `robots.txt` read: `check.robots_bytes`.
fn robots_bytes() -> u64 {
    webcraft_model::limits::most_bytes(webcraft_model::limits::current().check.robots_bytes)
}

/// The most links and pictures followed from one page: `check.refs_per_page`.
fn refs_per_page() -> usize {
    webcraft_model::limits::most(webcraft_model::limits::current().check.refs_per_page)
}
/// The most requests one check makes to see whether a link or image is whole (each address once).
pub const MAX_LINK_CHECKS: usize = 2000;
/// The most of a page read: the rest is not looked at.
const PAGE_CAP: u64 = 5 * 1024 * 1024;
/// The most of a sitemap or `robots.txt` read.
const SITEMAP_CAP: u64 = 10 * 1024 * 1024;
/// The most sitemap files read (an index and what it names).
const MAX_SITEMAPS: usize = 20;
/// The longest address looked at.
const MAX_URL: usize = 2048;

/// What a check is asked to do.
#[derive(Clone, Copy, Debug, Default)]
pub struct Options {
    /// Also check links and images on other origins (never crawl them).
    pub external: bool,
}

/// Checks the live site at `address`. An address that is not `http` or `https`, or has a password in it, is an error sentence; a site
/// that does not answer is a report that says so.
pub fn check(address: &str, options: Options) -> Result<Report, String> {
    let start = parse_address(address)?;
    let mut run = Run::new(options, &start);
    Ok(run.run(start))
}

fn parse_address(address: &str) -> Result<Url, String> {
    if address.len() > MAX_URL {
        return Err("that address is too long".to_owned());
    }
    let mut url = Url::parse(address).map_err(|e| format!("{address:?} is not an address: {e}"))?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err(format!("{address:?} is not an http or https address"));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("leave the user name and password out of the address".to_owned());
    }
    url.set_fragment(None);
    Ok(url)
}

fn origin(url: &Url) -> String {
    url.origin().ascii_serialization()
}

/// `path?query`, what `robots.txt` rules are matched against.
fn target(url: &Url) -> String {
    match url.query() {
        Some(q) => format!("{}?{q}", url.path()),
        None => url.path().to_owned(),
    }
}

/// How an address fared.
#[derive(Clone)]
enum Link {
    Whole,
    Broken(Broken),
    OtherOrigin,
    Refused,
    OverLimit,
}

/// How a followed request ended.
enum End {
    Reply(Reply),
    Refused,
    Failed(String),
}

struct Followed {
    /// Where the redirects ended (the address asked for, when there were none).
    url: Url,
    redirects: u32,
    /// Time spent on the hops before the last one.
    before: Duration,
    end: End,
}

struct Run {
    fetcher: Fetcher,
    /// The least time between two requests, when `robots.txt` asks for no more.
    apart: Option<Duration>,
    external: bool,
    start_origin: String,
    robots: HashMap<String, Robots>,
    robots_state: Option<RobotsState>,
    links: HashMap<String, Link>,
    link_checks: usize,
    summary: Summary,
}

/// What one sitemap file says: whether it is an index of other sitemaps, and each `loc`, trimmed, as it is written. `None` when it
/// isn't XML that can be read (a DOCTYPE is refused). Nothing is fetched or resolved here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SitemapRead {
    /// A `sitemapindex`: its addresses are other sitemaps.
    pub index: bool,
    /// Every `loc`'s text, in order.
    pub locs: Vec<String>,
}

/// Reads a sitemap file's text ([`SitemapRead`]): what [`check`] reads a site's sitemap with.
pub fn read_sitemap(body: &[u8]) -> Option<SitemapRead> {
    let options = craft_xml::Options { doctype: craft_xml::Doctype::Reject, ..craft_xml::Options::default() };
    let root = options.parse(body).ok()?;
    let index = root.is(craft_xml::Local("sitemapindex"));
    let locs = root.find_all(craft_xml::Local("loc")).map(|loc| loc.text().trim().to_owned()).collect();
    Some(SitemapRead { index, locs })
}

impl Run {
    fn new(options: Options, start: &Url) -> Run {
        Run {
            fetcher: Fetcher::new(),
            apart: None,
            external: options.external,
            start_origin: origin(start),
            robots: HashMap::new(),
            robots_state: None,
            links: HashMap::new(),
            link_checks: 0,
            summary: Summary::default(),
        }
    }

    fn run(&mut self, start: Url) -> Report {
        let (list, source) = self.find_pages(&start);
        let mut pages: Vec<PageReport> = Vec::new();
        let mut queue: VecDeque<Url> = list.into();
        let mut seen: HashSet<String> = queue.iter().map(|u| u.as_str().to_owned()).collect();
        while let Some(url) = queue.pop_front() {
            if pages.len() >= max_pages() {
                self.summary.page_limit_reached = true;
                break;
            }
            let (page, found) = self.page(&url);
            if source == Source::Links {
                for next in found {
                    if seen.insert(next.as_str().to_owned()) {
                        queue.push_back(next);
                    }
                }
            }
            pages.push(page);
        }
        let https = start.scheme() == "https";
        self.summary.pages = u32::try_from(pages.len()).unwrap_or(u32::MAX);
        self.summary.pages_with_problems = u32::try_from(pages.iter().filter(|p| p.has_problem()).count()).unwrap_or(u32::MAX);
        self.summary.link_checks = u32::try_from(self.link_checks).unwrap_or(u32::MAX);
        Report {
            format: FORMAT,
            version: 1,
            url: start.as_str().to_owned(),
            origin: self.start_origin.clone(),
            source,
            robots: self.robots_state.unwrap_or(RobotsState::Missing),
            certificate: if https {
                Certificate {
                    status: CertificateState::NotAvailable,
                    note: "expiry not available: the HTTP library checks the certificate but does not hand it back".to_owned(),
                }
            } else {
                Certificate { status: CertificateState::NotHttps, note: "none, the address is http".to_owned() }
            },
            pages,
            summary: std::mem::take(&mut self.summary),
        }
    }

    /// The pages to read: the sitemap's, or else the address given (and its links, followed as they are found).
    fn find_pages(&mut self, start: &Url) -> (Vec<Url>, Source) {
        let robots = self.robots_for(start);
        let mut candidates: Vec<Url> = robots.sitemaps.iter().filter_map(|s| Url::parse(s).ok()).filter(|u| origin(u) == self.start_origin).collect();
        if candidates.is_empty()
            && let Ok(default) = start.join("/sitemap.xml")
        {
            candidates.push(default);
        }
        let mut pages: Vec<Url> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        let mut files = 0;
        let mut todo: VecDeque<Url> = candidates.into();
        while let Some(sitemap) = todo.pop_front() {
            if files >= MAX_SITEMAPS || pages.len() > max_pages() {
                break;
            }
            files += 1;
            let followed = self.follow(Method::Get, &sitemap, SITEMAP_CAP, true, false);
            let End::Reply(reply) = followed.end else { continue };
            if !(200..300).contains(&reply.status) || reply.truncated {
                continue;
            }
            let Some(read) = read_sitemap(&reply.body) else { continue };
            let index = read.index;
            for text in read.locs {
                let Some(mut url) = Url::parse(&text).ok().filter(|u| matches!(u.scheme(), "http" | "https") && origin(u) == self.start_origin)
                else {
                    continue;
                };
                url.set_fragment(None);
                if index {
                    todo.push_back(url);
                } else if seen.insert(url.as_str().to_owned()) && pages.len() < max_pages().saturating_add(1) {
                    pages.push(url);
                }
            }
        }
        if pages.is_empty() { (vec![start.clone()], Source::Links) } else { (pages, Source::Sitemap) }
    }

    /// The rules of `url`'s origin: fetched once, and obeyed. No file (4xx) lets everything through; a file that cannot be had
    /// (5xx, no answer) refuses everything, as RFC 9309 says.
    fn robots_for(&mut self, url: &Url) -> Robots {
        let key = origin(url);
        if let Some(found) = self.robots.get(&key) {
            return found.clone();
        }
        let (robots, state) = match url.join("/robots.txt") {
            Ok(address) => match self.follow(Method::Get, &address, robots_bytes(), false, true).end {
                End::Reply(reply) if (200..300).contains(&reply.status) => {
                    (Robots::parse(&String::from_utf8_lossy(&reply.body), "WebCraft"), RobotsState::Followed)
                }
                End::Reply(reply) if (400..500).contains(&reply.status) => (Robots::allow_all(), RobotsState::Missing),
                _ => (Robots::deny_all(), RobotsState::Unreachable),
            },
            Err(_) => (Robots::allow_all(), RobotsState::Missing),
        };
        if key == self.start_origin {
            self.robots_state = Some(state);
        }
        self.robots.insert(key, robots.clone());
        robots
    }

    /// One address, redirects followed by hand (at most [`MAX_REDIRECTS`], and off the origin only when `external`), and `robots.txt`
    /// asked at every step when `respect` is set.
    fn follow(&mut self, method: Method, start: &Url, cap: u64, respect: bool, leave: bool) -> Followed {
        let mut url = start.clone();
        let mut redirects = 0;
        let mut before = Duration::ZERO;
        loop {
            let mut delay = self.apart;
            if respect {
                let robots = self.robots_for(&url);
                if !robots.allowed(&target(&url)) {
                    return Followed { url, redirects, before, end: End::Refused };
                }
                delay = delay.max(robots.delay);
            }
            let reply = match self.fetcher.once(method, &url, cap, delay) {
                Ok(reply) => reply,
                Err(why) => return Followed { url, redirects, before, end: End::Failed(why) },
            };
            let next = (300..400).contains(&reply.status).then(|| reply.location.as_deref().and_then(|l| url.join(l).ok())).flatten();
            let Some(mut next) = next else { return Followed { url, redirects, before, end: End::Reply(reply) } };
            next.set_fragment(None);
            if !matches!(next.scheme(), "http" | "https") || (origin(&next) != self.start_origin && !leave) {
                // Not followed: the redirect itself is the answer.
                return Followed { url, redirects, before, end: End::Reply(reply) };
            }
            if redirects >= MAX_REDIRECTS {
                return Followed { url, redirects, before, end: End::Failed("too many redirects".to_owned()) };
            }
            before += reply.total;
            redirects += 1;
            url = next;
        }
    }

    /// Fetches one page and checks it. Returns what it found: the same-origin pages it links to.
    fn page(&mut self, url: &Url) -> (PageReport, Vec<Url>) {
        let mut page = PageReport { url: url.as_str().to_owned(), ..PageReport::default() };
        let followed = self.follow(Method::Get, url, PAGE_CAP, true, false);
        page.redirects = followed.redirects;
        if followed.url != *url {
            page.redirected_to = Some(followed.url.as_str().to_owned());
        }
        let reply = match followed.end {
            End::Refused => {
                if self.robots.get(&origin(url)).is_some_and(Robots::is_deny_all) {
                    page.error = Some("robots.txt could not be read, so the page was not fetched".to_owned());
                } else {
                    page.refused_by_robots = true;
                }
                return (page, Vec::new());
            }
            End::Failed(why) => {
                page.error = Some(why);
                return (page, Vec::new());
            }
            End::Reply(reply) => reply,
        };
        let millis = |d: Duration| u64::try_from(d.as_millis()).unwrap_or(u64::MAX);
        page.status = Some(reply.status);
        page.ttfb_ms = millis(followed.before + reply.ttfb);
        page.total_ms = millis(followed.before + reply.total);
        page.bytes = reply.body.len() as u64;
        page.truncated = reply.truncated;
        self.remember(url, reply.status);
        self.remember(&followed.url, reply.status);
        let html = reply.content_type.as_deref().is_none_or(|t| t.to_ascii_lowercase().contains("html"));
        if !html || reply.status >= 400 || (300..400).contains(&reply.status) {
            return (page, Vec::new());
        }
        let tree = parse(&String::from_utf8_lossy(&reply.body), Limits::default());
        page.has_title = Some(false);
        page.has_main = Some(false);
        let mut base = followed.url.clone();
        let mut base_taken = false;
        let (mut anchors, mut images): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
        for el in tree.elements() {
            match el.name.as_str() {
                "main" => page.has_main = Some(true),
                "title" => {
                    if el.children.iter().any(|n| matches!(n, Node::Text(t) if !t.trim().is_empty())) {
                        page.has_title = Some(true);
                    }
                }
                "base" if !base_taken => {
                    base_taken = true;
                    if let Some(joined) = el.attr("href").and_then(|h| followed.url.join(h).ok()) {
                        base = joined;
                    }
                }
                "a" | "area" => {
                    if let Some(href) = el.attr("href")
                        && anchors.len() < refs_per_page()
                    {
                        anchors.push(href.to_owned());
                    }
                }
                "img" => {
                    if let Some(src) = el.attr("src")
                        && images.len() < refs_per_page()
                    {
                        images.push(src.to_owned());
                    }
                }
                _ => {}
            }
            if el.attr("role").is_some_and(|r| r.split_whitespace().next() == Some("main")) {
                page.has_main = Some(true);
            }
        }
        let mut found = Vec::new();
        page.broken_links = self.check_refs(&base, &anchors, Some(&mut found));
        page.broken_images = self.check_refs(&base, &images, None);
        self.summary.broken_links += u32::try_from(page.broken_links.len()).unwrap_or(u32::MAX);
        self.summary.broken_images += u32::try_from(page.broken_images.len()).unwrap_or(u32::MAX);
        (page, found)
    }

    /// Each distinct address among `refs` (as written on a page at `base`), checked once; the broken ones. Same-origin pages among
    /// them are added to `found`.
    fn check_refs(&mut self, base: &Url, refs: &[String], mut found: Option<&mut Vec<Url>>) -> Vec<Broken> {
        let mut broken = Vec::new();
        let mut done: HashSet<String> = HashSet::new();
        for text in refs {
            let text = text.trim();
            if text.is_empty() || text.starts_with('#') || text.len() > MAX_URL {
                continue;
            }
            let Ok(mut url) = base.join(text) else { continue };
            if !matches!(url.scheme(), "http" | "https") {
                continue;
            }
            url.set_fragment(None);
            if !done.insert(url.as_str().to_owned()) {
                continue;
            }
            if origin(&url) == self.start_origin
                && let Some(found) = found.as_mut()
            {
                found.push(url.clone());
            }
            match self.link(&url) {
                Link::Broken(b) => broken.push(b),
                Link::OtherOrigin => self.summary.other_origin_not_checked += 1,
                Link::Refused => self.summary.refused_by_robots_not_checked += 1,
                Link::OverLimit => self.summary.over_limit_not_checked += 1,
                Link::Whole => {}
            }
        }
        broken
    }

    /// A page already fetched is known to be whole or not, and costs nothing to look up again.
    fn remember(&mut self, url: &Url, status: u16) {
        let state = if status >= 400 { Link::Broken(broken(url, Some(status), status.to_string())) } else { Link::Whole };
        self.links.insert(url.as_str().to_owned(), state);
    }

    /// Whether `url` is whole, from the cache or by asking (`HEAD`, then `GET` when the server does not know `HEAD`).
    fn link(&mut self, url: &Url) -> Link {
        if let Some(known) = self.links.get(url.as_str()) {
            return known.clone();
        }
        if origin(url) != self.start_origin && !self.external {
            return Link::OtherOrigin;
        }
        if self.link_checks >= MAX_LINK_CHECKS {
            return Link::OverLimit;
        }
        let robots = self.robots_for(url);
        if !robots.allowed(&target(url)) {
            self.links.insert(url.as_str().to_owned(), Link::Refused);
            return Link::Refused;
        }
        self.link_checks += 1;
        let mut followed = self.follow(Method::Head, url, 0, true, self.external);
        if matches!(&followed.end, End::Reply(r) if matches!(r.status, 405 | 501)) {
            followed = self.follow(Method::Get, url, 0, true, self.external);
        }
        let state = match followed.end {
            End::Reply(r) if r.status >= 400 => Link::Broken(broken(url, Some(r.status), r.status.to_string())),
            End::Reply(_) => Link::Whole,
            End::Refused => Link::Refused,
            End::Failed(why) => Link::Broken(broken(url, None, why)),
        };
        self.links.insert(url.as_str().to_owned(), state.clone());
        state
    }
}

fn broken(url: &Url, status: Option<u16>, problem: String) -> Broken {
    Broken { url: url.as_str().to_owned(), status, problem }
}
