//! The site as export builds it before any target writes it: pages of plain element trees, the
//! stylesheet, and the parts that are the same on every page.
//!
//! Export walks the model once, makes every check and refusal while it does, and builds this. A target
//! (the HTML writer in [`crate::html`] today, templates and components next) only renders it. Text and
//! attribute values are raw: each target escapes for its own syntax.
//!
//! Trees are at most [`crate::MAX_DEPTH`] deep, because the build refuses anything deeper; the
//! functions here recurse over that depth and no more.

use std::collections::BTreeMap;
use std::ops::Range;

use crate::Lines;

/// The exported site: what every target renders.
#[derive(Debug, Clone, PartialEq)]
pub struct SiteIr {
    /// The site's name, raw: what a target's configuration calls the site.
    pub name: String,
    /// The document language, raw.
    pub lang: String,
    /// In the site's page order.
    pub pages: Vec<PageIr>,
    /// The top-level elements that are the same on every page, leading ones first, then trailing ones.
    pub parts: Vec<Part>,
    /// Which parts open and close every page; `None` with one page, or when nothing is shared.
    pub layout: Option<LayoutIr>,
    /// The contents of `style.css`.
    pub stylesheet: String,
    /// The lines of each class's rules in the stylesheet.
    pub css_map: BTreeMap<String, Vec<Lines>>,
}

/// One page.
#[derive(Debug, Clone, PartialEq)]
pub struct PageIr {
    pub slug: String,
    /// The title the document gets: the page's, or the site's name when the page has none. Raw.
    pub title: String,
    /// The file the page is written to, like `about.html`.
    pub file: String,
    /// All the page's top-level nodes, shared ones included.
    pub body: Vec<Node>,
    /// The part of `body` between the layout's leading and trailing runs; the whole body when there is
    /// no layout.
    pub content: Range<usize>,
}

/// A node of a page's tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    Element(ElementIr),
    /// Raw text, not escaped.
    Text(String),
}

/// An element the designer chose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElementIr {
    /// The element's name, like `header` or `h2`.
    pub tag: &'static str,
    /// Attribute names and raw values, in the order export writes them: `class` first (when the element
    /// has rules), then the tag's own.
    pub attrs: Vec<(String, String)>,
    /// The element's text first (when it has any), then its child elements.
    pub children: Vec<Node>,
    /// Where the element is in the model: the index among its siblings at each level, from the page's body.
    pub path: Vec<usize>,
    /// An element with no content and no closing tag (`img`).
    pub void: bool,
}

/// A top-level element that is the same on every page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    /// The layer name, or the element's tag when it has none.
    pub name: String,
    pub node: Node,
}

/// Which parts frame every page, as indices into [`SiteIr::parts`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutIr {
    /// The parts at the start of every page, in order.
    pub before: Vec<usize>,
    /// The parts at the end of every page, in order.
    pub after: Vec<usize>,
}

/// Whether two nodes are equal in everything they write: tag, attributes, text and children. The model
/// path is not compared.
pub fn same(a: &Node, b: &Node) -> bool {
    match (a, b) {
        (Node::Text(x), Node::Text(y)) => x == y,
        (Node::Element(x), Node::Element(y)) => {
            x.tag == y.tag
                && x.void == y.void
                && x.attrs == y.attrs
                && x.children.len() == y.children.len()
                && x.children.iter().zip(&y.children).all(|(p, q)| same(p, q))
        }
        _ => false,
    }
}

/// The parts of a site and its layout, found by comparing pages: the leading run of top-level nodes
/// that is the same on every page, and the trailing run likewise (never overlapping the leading one).
/// Sets each page's `content`. `names` are the layer names of the first page's top-level elements.
pub fn share_parts(pages: &mut [PageIr], names: &[String]) -> (Vec<Part>, Option<LayoutIr>) {
    for page in pages.iter_mut() {
        page.content = 0..page.body.len();
    }
    let Some((first, rest)) = pages.split_first() else {
        return (Vec::new(), None);
    };
    if rest.is_empty() {
        return (Vec::new(), None);
    }
    let shortest = pages.iter().map(|p| p.body.len()).min().unwrap_or(0);
    let mut lead = 0;
    while lead < shortest && rest.iter().all(|p| matches!((first.body.get(lead), p.body.get(lead)), (Some(a), Some(b)) if same(a, b))) {
        lead += 1;
    }
    let first_len = first.body.len();
    let mut trail = 0;
    while trail < shortest.saturating_sub(lead)
        && rest.iter().all(|p| matches!((from_end(&first.body, trail), from_end(&p.body, trail)), (Some(a), Some(b)) if same(a, b)))
    {
        trail += 1;
    }
    if lead == 0 && trail == 0 {
        return (Vec::new(), None);
    }
    let mut parts = Vec::with_capacity(lead.saturating_add(trail));
    let indices = (0..lead).chain(first_len.saturating_sub(trail)..first_len);
    for index in indices {
        if let Some(node) = first.body.get(index) {
            let own = names.get(index).map(|n| n.trim()).filter(|n| !n.is_empty());
            let name = match (own, node) {
                (Some(n), _) => n.to_owned(),
                (None, Node::Element(el)) => el.tag.to_owned(),
                (None, Node::Text(_)) => String::new(),
            };
            parts.push(Part { name, node: node.clone() });
        }
    }
    for page in pages.iter_mut() {
        page.content = lead..page.body.len().saturating_sub(trail);
    }
    let layout = LayoutIr { before: (0..lead).collect(), after: (lead..lead.saturating_add(trail)).collect() };
    (parts, Some(layout))
}

/// The node `n` places from the end of `body` (0 is the last).
fn from_end(body: &[Node], n: usize) -> Option<&Node> {
    body.len().checked_sub(n.saturating_add(1)).and_then(|i| body.get(i))
}
