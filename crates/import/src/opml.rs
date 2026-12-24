//! OPML 2.0 outlines, in and out (#203f, `docs/design.md` §37.5): a podcast app's subscriptions, a blogroll, or any outline, as a
//! nested list.
//!
//! - **In ([`read_opml`]):** the `body`'s outlines become a `ul` of `li`, nested as they are. Each item holds its `text` (or its
//!   `title` when it has no text). An outline with an `htmlUrl` (or a link outline's `url`) is a link to that page, named "Page link"; one with an `xmlUrl` has a
//!   link to its feed too, named "Feed link", or is that link when it has no page. Nothing is fetched: an address is kept as a link.
//!   Any other attribute, an address that would run code (`javascript:`), and anything in the body that isn't an outline, is
//!   reported, once for each name.
//! - **Out ([`write_opml`]):** a `ul` or `ol` written back the same way, so a list read in is written out unchanged.
//! - **Limits:** `[limits.import] outline_bytes` (4 MiB unless set), then craft-xml's ([`craft_xml::Limits`]): its nesting and
//!   node count. A DOCTYPE is refused, so no entity is
//!   expanded. No walk here recurses.

use webcraft_model::{Element, Href, Tag};

/// The layer name of the link to an outline's page (`htmlUrl`).
pub const PAGE_LINK: &str = "Page link";
/// The layer name of the link to an outline's feed (`xmlUrl`).
pub const FEED_LINK: &str = "Feed link";
/// What a feed link says when the outline has a page link too.
pub const FEED_WORD: &str = "Feed";
/// The layer name of the list an outline file makes.
pub const LIST_NAME: &str = "Outline";

/// The attributes an outline's reading keeps, or that say nothing more than it keeps.
const KEPT: [&str; 6] = ["text", "title", "htmlUrl", "xmlUrl", "url", "type"];

/// Why an OPML file couldn't be read, as a sentence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpmlError(pub String);

impl std::fmt::Display for OpmlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for OpmlError {}

/// What reading an outline file gave: the list, its title (the `head`'s), and what wasn't kept, each a noun phrase and why.
#[derive(Clone, Debug, PartialEq)]
pub struct Outline {
    pub list: Element,
    pub title: Option<String>,
    pub not_kept: Vec<(String, String)>,
}

/// Reads an OPML file (any version from 1.0 to 2.0) into a nested list ([`Outline`]).
pub fn read_opml(bytes: &[u8]) -> Result<Outline, OpmlError> {
    let most = crate::limits::outline_bytes();
    if bytes.len() > most {
        return Err(OpmlError(format!("it is {} bytes, more than the {most} an outline may be ([limits.import] outline_bytes)", bytes.len())));
    }
    let mut options = craft_xml::Options { doctype: craft_xml::Doctype::Reject, ..craft_xml::Options::default() };
    options.limits.max_input = most;
    let root = options.parse(bytes).map_err(|e| OpmlError(format!("it isn't XML that can be read: {e}")))?;
    if !root.is(craft_xml::Local("opml")) {
        return Err(OpmlError(format!("it is a {:?} document, not an OPML outline", root.local())));
    }
    let Some(body) = root.child(craft_xml::Local("body")) else {
        return Err(OpmlError("it has no body, so it holds no outline".to_owned()));
    };
    let title = root
        .child(craft_xml::Local("head"))
        .and_then(|head| head.child_text(craft_xml::Local("title")))
        .map(|t| t.trim().to_owned())
        .filter(|t| !t.is_empty());
    let mut not_kept: Vec<(String, String)> = Vec::new();
    let mut note = |what: String, why: &str| {
        if !not_kept.iter().any(|(w, _)| *w == what) {
            not_kept.push((what, why.to_owned()));
        }
    };
    // Each open list, and the outline element whose children it holds. The item for an outline is finished when its own list is.
    struct Open<'a> {
        items: Vec<Element>,
        children: Vec<&'a craft_xml::El>,
        next: usize,
        /// The item this list goes into when it is done; `None` for the top list.
        owner: Option<Element>,
    }
    let mut stack = vec![Open { items: Vec::new(), children: outlines(body, &mut note), next: 0, owner: None }];
    let list = loop {
        let Some(top) = stack.last_mut() else { return Err(OpmlError("the outline couldn't be read".to_owned())) };
        if let Some(&outline) = top.children.get(top.next) {
            top.next += 1;
            for (name, _) in &outline.attrs {
                if !KEPT.contains(&name.as_str()) {
                    note(format!("the {name:?} of an outline"), "a list item keeps only an outline's words and its addresses");
                }
            }
            let item = item(outline, &mut note);
            let children = outlines(outline, &mut note);
            if children.is_empty() {
                top.items.push(item);
            } else {
                stack.push(Open { items: Vec::new(), children, next: 0, owner: Some(item) });
            }
            continue;
        }
        let Some(done) = stack.pop() else { return Err(OpmlError("the outline couldn't be read".to_owned())) };
        let list = Element::new(Tag::Ul, LIST_NAME).with_children(done.items);
        match (done.owner, stack.last_mut()) {
            (Some(mut owner), Some(parent)) => {
                owner.children.push(list);
                parent.items.push(owner);
            }
            _ => break list,
        }
    };
    Ok(Outline { list, title, not_kept })
}

/// The outlines inside `el`; anything else there is noted.
fn outlines<'a>(el: &'a craft_xml::El, note: &mut dyn FnMut(String, &str)) -> Vec<&'a craft_xml::El> {
    let mut out = Vec::new();
    for child in el.elements() {
        if child.is(craft_xml::Local("outline")) {
            out.push(child);
        } else {
            note(format!("a {:?} element", child.local()), "an outline holds only outlines");
        }
    }
    out
}

/// The list item for one outline: its words, as a link to its page when it has one, and a link to its feed.
fn item(outline: &craft_xml::El, note: &mut dyn FnMut(String, &str)) -> Element {
    let text = outline.attr("text").or_else(|| outline.attr("title")).map(str::trim).unwrap_or_default().to_owned();
    let mut address = |name: &str| {
        let address = outline.attr(name).map(str::trim).filter(|a| !a.is_empty())?;
        if webcraft_export::runs_code(address) {
            note(format!("an outline's {name} that would run code"), "a link that runs code is never kept");
            return None;
        }
        Some(address.to_owned())
    };
    let (page, feed) = (address("htmlUrl").or_else(|| address("url")), address("xmlUrl"));
    let link = |name: &str, words: &str, href: String| Element::new(Tag::A { href: Href::Url(href) }, name).with_text(words);
    let mut li = Element::new(Tag::Li, "Item");
    match (page, feed) {
        (Some(page), feed) => {
            li.children.push(link(PAGE_LINK, &text, page));
            if let Some(feed) = feed {
                li.children.push(link(FEED_LINK, FEED_WORD, feed));
            }
        }
        (None, Some(feed)) => li.children.push(link(FEED_LINK, &text, feed)),
        (None, None) => li.text = Some(text),
    }
    li
}

/// Writes a `ul` or `ol` as an OPML 2.0 file titled `title`: each item an outline with its words, `htmlUrl` from a page link and
/// `xmlUrl` (with `type="rss"`) from a feed link, and a list inside it as its outlines. `None` for an element that isn't a list.
pub fn write_opml(list: &Element, title: &str) -> Option<String> {
    if !is_list(list) {
        return None;
    }
    let mut w = craft_xml::Writer::pretty("  ");
    w.decl(false);
    w.tag("opml").attr("version", "2.0").open();
    w.open("head", &[]);
    w.leaf("title", &[], title);
    w.close();
    w.open("body", &[]);
    // Each list being written, and the next of its items. An item with a list inside stays open until that list is done.
    let mut stack: Vec<(&Element, usize)> = vec![(list, 0)];
    while let Some((at, next)) = stack.pop() {
        let items: Vec<&Element> = at.children.iter().filter(|c| matches!(c.tag, Tag::Li)).collect();
        let Some(&li) = items.get(next) else {
            if !stack.is_empty() {
                w.close();
            }
            continue;
        };
        stack.push((at, next + 1));
        let (text, page, feed) = outline_of(li);
        let tag = w.tag("outline").attr("text", &text).attr_opt("htmlUrl", page.as_deref());
        let tag = match &feed {
            Some(feed) => tag.attr("type", "rss").attr("xmlUrl", feed),
            None => tag,
        };
        match li.children.iter().find(|c| is_list(c)) {
            Some(inner) => {
                tag.open();
                stack.push((inner, 0));
            }
            None => tag.empty(),
        }
    }
    Some(w.finish())
}

fn is_list(el: &Element) -> bool {
    matches!(el.tag, Tag::Ul | Tag::Ol)
}

/// An item's outline: its words (its own text, else its first link's), its page link's address and its feed link's.
fn outline_of(li: &Element) -> (String, Option<String>, Option<String>) {
    let url = |el: &Element| match &el.tag {
        Tag::A { href: Href::Url(url) } => Some(url.clone()),
        _ => None,
    };
    let links: Vec<&Element> = li.children.iter().filter(|c| matches!(c.tag, Tag::A { .. })).collect();
    let feed = links.iter().find(|l| l.name == FEED_LINK).and_then(|l| url(l));
    let page = links.iter().find(|l| l.name != FEED_LINK).and_then(|l| url(l));
    let words = li
        .text
        .clone()
        .filter(|t| !t.trim().is_empty())
        .or_else(|| links.iter().find(|l| l.name != FEED_LINK).or(links.first()).and_then(|l| l.text.clone()))
        .unwrap_or_default();
    (words, page, feed)
}
