//! The words of a site's own pages, for a search over sites their owner chose (`docs/design.md` §39.10): `webcraft-cli gather`.
//!
//! It is [`check`](crate::check)'s reader with the same manners, and it asks for pages and nothing else. A page that says it isn't to be kept
//! (`noindex`, in the page or in `X-Robots-Tag`) isn't, and a link that says it isn't to be followed (`nofollow`) isn't.

use std::collections::{HashSet, VecDeque};
use std::time::Duration;

use url::Url;
use webcraft_htmlread::{Element, Limits, Node, Tree, parse};

use crate::fetch::{Fetcher, Method, Reply};
use crate::{End, Options, PAGE_CAP, Run, origin, parse_address};

/// How to gather.
#[derive(Clone, Debug)]
pub struct Gather {
    /// The most pages of one site asked for.
    pub most: usize,
    /// The least time between two requests. A site's `Crawl-delay` can only make it longer.
    pub apart: Duration,
    /// Where someone who runs a site reads who is asking, and how to be left out: it is in the `User-Agent`.
    pub about: Option<String>,
    /// Also reach sites on this machine and its network.
    pub near: bool,
}

/// A page, as a search keeps it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kept {
    pub address: String,
    /// Its title, else its first heading, else its address.
    pub title: String,
    /// What it says it is about (`meta name="description"`), else how its words begin.
    pub opening: String,
    /// What it says in its `main`, or in its body without what stands around that, with each run of spaces made one.
    pub words: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gathered {
    pub pages: Vec<Kept>,
    /// Pages that were there and asked not to be kept, or that `robots.txt` refuses.
    pub declined: usize,
    /// Pages that couldn't be had just now: no answer, or a server's fault.
    pub failed: usize,
    /// There were more pages than were asked for.
    pub more: bool,
}

impl Gathered {
    /// Whether it saw all there is, so that a page it doesn't have is gone.
    pub fn whole(&self) -> bool {
        self.failed == 0 && !self.more
    }
}

/// Reads the pages of the site at `address`: those its sitemap names, else those its links lead to, on the same origin and under the folder the
/// address is in.
pub fn gather(address: &str, how: &Gather) -> Result<Gathered, String> {
    let start = parse_address(address)?;
    let about = how.about.as_ref().map(|a| format!("; +{a}")).unwrap_or_default();
    let agent = format!("WebCraft/{} (webcraft-cli gather{about})", env!("CARGO_PKG_VERSION"));
    let mut run = Run { fetcher: Fetcher::gathering(agent, how.near), apart: Some(how.apart), ..Run::new(Options::default(), &start) };
    let folder = start.path().rsplit_once('/').map_or("/", |(folder, _)| folder).trim_end_matches('/').to_owned() + "/";
    let ours = |url: &Url| origin(url) == origin(&start) && url.path().starts_with(&folder);
    let (list, source) = run.find_pages(&start);
    let mut out = Gathered::default();
    if run.robots_for(&start).is_deny_all() {
        out.failed = 1;
        return Ok(out);
    }
    let mut queue: VecDeque<Url> = list.into_iter().filter(|u| ours(u)).collect();
    let mut seen: HashSet<String> = queue.iter().map(|u| u.as_str().to_owned()).collect();
    let mut had: HashSet<String> = HashSet::new();
    let mut asked = 0usize;
    while let Some(url) = queue.pop_front() {
        if asked >= how.most {
            out.more = true;
            break;
        }
        asked += 1;
        let followed = run.follow(Method::Get, &url, PAGE_CAP, true, false);
        let reply = match followed.end {
            End::Refused => {
                out.declined += 1;
                continue;
            }
            End::Failed(_) => {
                out.failed += 1;
                continue;
            }
            End::Reply(reply) => reply,
        };
        // Moved elsewhere, not there any more, or not a page: nothing to keep, and nothing went wrong.
        if reply.status >= 500 || reply.status == 429 {
            out.failed += 1;
        }
        if !(200..300).contains(&reply.status) || !is_html(&reply) || !ours(&followed.url) || !had.insert(followed.url.as_str().to_owned()) {
            continue;
        }
        let tree = parse(&String::from_utf8_lossy(&reply.body), Limits::default());
        let said = Said::of(&reply, &tree);
        if !said.nofollow && source == crate::Source::Links {
            for next in links(&tree, &followed.url).into_iter().filter(|u| ours(u)) {
                if seen.insert(next.as_str().to_owned()) {
                    queue.push_back(next);
                }
            }
        }
        if said.noindex {
            out.declined += 1;
            continue;
        }
        let named = |name: &str| tree.elements().find(|e| e.name == name).map(|e| words(&e.children)).filter(|t| !t.is_empty());
        let main = tree.elements().find(|e| e.name == "main" || e.attr("role") == Some("main"));
        let words = words(main.map_or(&tree.children, |m| &m.children));
        let about = tree.elements().find(|e| e.name == "meta" && e.attr("name").is_some_and(|n| n.eq_ignore_ascii_case("description")));
        let about = about.and_then(|e| e.attr("content")).map(|t| t.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|t| !t.is_empty());
        out.pages.push(Kept {
            title: named("title").or_else(|| named("h1")).unwrap_or_else(|| followed.url.as_str().to_owned()),
            opening: about.unwrap_or_else(|| words.clone()),
            words,
            address: followed.url.into(),
        });
    }
    Ok(out)
}

fn is_html(reply: &Reply) -> bool {
    reply.content_type.as_deref().is_none_or(|t| t.to_ascii_lowercase().contains("html"))
}

/// What a page says of being kept and followed, to everyone or to WebCraft.
#[derive(Default)]
struct Said {
    noindex: bool,
    nofollow: bool,
}

impl Said {
    fn of(reply: &Reply, tree: &Tree) -> Said {
        let mut said = Said::default();
        // `X-Robots-Tag: otherbot: noindex` is for another reader; one that names nobody is for all.
        if let Some(tag) = &reply.robots_tag {
            let (who, rules) = tag.split_once(':').unwrap_or(("webcraft", tag));
            if who.trim().eq_ignore_ascii_case("webcraft") {
                said.hear(rules);
            }
        }
        for meta in tree.elements().filter(|e| e.name == "meta") {
            if meta.attr("name").is_some_and(|n| ["robots", "webcraft"].iter().any(|r| n.trim().eq_ignore_ascii_case(r))) {
                said.hear(meta.attr("content").unwrap_or_default());
            }
        }
        said
    }

    fn hear(&mut self, rules: &str) {
        for rule in rules.split(',').map(|r| r.trim().to_ascii_lowercase()) {
            self.noindex |= matches!(rule.as_str(), "noindex" | "none");
            self.nofollow |= matches!(rule.as_str(), "nofollow" | "none");
        }
    }
}

/// Where the links of a page at `at` lead, but those that ask not to be followed.
fn links(tree: &Tree, at: &Url) -> Vec<Url> {
    let base = tree.elements().find(|e| e.name == "base").and_then(|e| at.join(e.attr("href")?).ok()).unwrap_or_else(|| at.clone());
    let follow = |e: &&Element| e.name == "a" && !e.attr("rel").is_some_and(|r| r.split_whitespace().any(|w| w.eq_ignore_ascii_case("nofollow")));
    let mut out = Vec::new();
    for href in tree.elements().filter(follow).filter_map(|e| e.attr("href")).take(crate::refs_per_page()) {
        if let Ok(mut url) = base.join(href.trim())
            && url.as_str().len() <= crate::MAX_URL
        {
            url.set_fragment(None);
            out.push(url);
        }
    }
    out
}

/// The text of `nodes` as a person reads it, less what stands around a page's own words. Two blocks that touch are two words.
fn words(nodes: &[Node]) -> String {
    let mut out = String::new();
    // `None` is where a block ends.
    let mut todo: Vec<Option<&Node>> = nodes.iter().rev().map(Some).collect();
    while let Some(node) = todo.pop() {
        match node {
            None => out.push(' '),
            Some(Node::Text(t)) => out.push_str(t),
            Some(Node::Element(e)) => match e.name.as_str() {
                "head" | "title" | "header" | "nav" | "footer" | "style" | "template" | "noscript" | "svg" | "select" => {}
                "a" | "b" | "strong" | "em" | "i" | "span" | "code" | "abbr" | "sub" | "sup" | "mark" | "time" | "wbr" => {
                    todo.extend(e.children.iter().rev().map(Some));
                }
                _ => {
                    out.push(' ');
                    todo.push(None);
                    todo.extend(e.children.iter().rev().map(Some));
                }
            },
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}
