#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
//! An element tree built from HTML the way a browser builds one from tag soup, without any
//! document model behind it.
//!
//! [`parse`] reads a string with [`craft_html::Lexer`] and gives a [`Tree`] of [`Node`]s: elements
//! with a lower-case name, their attributes with character references decoded, and text. What the
//! elements mean is the caller's.
//!
//! The [`css`] module reads stylesheets and says which declarations each element of a tree ends up
//! with at a width and in light or dark mode, with `var()` resolved from the root's custom
//! properties; what a property means stays the caller's.
//!
//! The tree rules follow craft-html's `flow` reader:
//!
//! - Void elements (`br`, `img`, `meta` and the rest of [`is_void`]) never have children.
//! - An end tag closes everything up to the nearest open element of its name, or is ignored when
//!   none is open. It does not reach out of a table cell or table for a name inside them.
//! - A start tag implicitly closes an open `p` (for the block elements HTML lists), an open `li` for
//!   `li`, an open `dt` or `dd` for either, an open heading for a heading, cells and rows for the
//!   next cell or row, table sections for the next section, an open `option` for the next
//!   `option`, and an omitted `</head>` for any content that belongs in the body.
//! - `html`, `head` and `body` are kept when present and never invented.
//! - Whitespace-only text next to a block element (before it, after it, or at the start or end of
//!   its parent) is dropped; it has no meaning there. Other text is kept as written, and so is all
//!   text inside `pre`, `listing` and `textarea`.
//! - Comments, doctypes and `script` elements are dropped. `style` is kept as an element holding
//!   its text, undecoded. The text of `title` and `textarea` is decoded.
//! - `<div/>` is an open `div`, as in HTML; only void elements end themselves.
//!
//! Input is hostile. Nothing here panics on any string. Parsing does a bounded amount of work per
//! token (an end tag or an implicit close looks at most as far down the open elements as
//! [`Limits::depth`]), and the tree is built with an explicit stack, not recursion. [`Element`]
//! drops its children iteratively, and [`Tree::elements`] walks without recursion, so a tree as
//! deep as the limits allow can be built, walked and dropped on a small stack.
//!
//! The derived `Clone`, `Debug` and `PartialEq` of [`Node`] do recurse, one frame per level of
//! depth: they are safe for trees within [`Limits::DEFAULT`], and a caller that raises
//! [`Limits::depth`] far beyond it should not use them.
//!
//! ```
//! use webcraft_htmlread::{Limits, Node, parse};
//!
//! let tree = parse("<ul><li>One<li>Two</ul>", Limits::default());
//! let names: Vec<&str> = tree.elements().map(|e| e.name.as_str()).collect();
//! assert_eq!(names, ["ul", "li", "li"]);
//! assert!(matches!(tree.children.first(), Some(Node::Element(_))));
//! ```

pub mod css;

use craft_html::{Lexer, Options, Token, unescape, unescape_attr};

/// Caps on a parse. The first one hit stops it and sets [`Tree::truncated`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Most elements open at once: how deep the tree may be. Default 256.
    pub depth: usize,
    /// Most nodes (elements and text) in the tree. Default 1 000 000.
    pub nodes: usize,
}

impl Limits {
    pub const DEFAULT: Limits = Limits { depth: 256, nodes: 1_000_000 };
}

impl Default for Limits {
    fn default() -> Limits {
        Limits::DEFAULT
    }
}

/// The result of [`parse`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tree {
    /// The top-level nodes, in document order.
    pub children: Vec<Node>,
    /// A cap in [`Limits`] was hit: the tree holds what came before it, and the rest of the input
    /// was not read.
    pub truncated: bool,
}

/// A node of the tree.
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Element(Element),
    /// Character data with references decoded.
    Text(String),
}

/// An element.
///
/// It implements [`Drop`] so that dropping a deep tree does not recurse; a consequence is that its
/// fields can't be moved out by destructuring: clone them or [`std::mem::take`] them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Element {
    /// Lower case, never empty.
    pub name: String,
    /// Names in lower case, values with references decoded, in the order written; the first of a
    /// repeated name wins and the rest are dropped.
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Node>,
}

impl Element {
    /// The value of the attribute `name` (lower case), if there is one.
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }
}

impl Drop for Element {
    fn drop(&mut self) {
        // Hand every descendant's children to one list, so no element is dropped with children
        // of its own and the drop glue never recurses.
        let mut pending = std::mem::take(&mut self.children);
        while let Some(node) = pending.pop() {
            if let Node::Element(mut el) = node {
                pending.append(&mut el.children);
            }
        }
    }
}

impl Tree {
    /// Every element in document order (parents before children), without recursion.
    pub fn elements(&self) -> Elements<'_> {
        Elements { stack: vec![self.children.iter()] }
    }
}

/// The iterator of [`Tree::elements`].
pub struct Elements<'a> {
    stack: Vec<std::slice::Iter<'a, Node>>,
}

impl<'a> Iterator for Elements<'a> {
    type Item = &'a Element;

    fn next(&mut self) -> Option<&'a Element> {
        loop {
            let node = match self.stack.last_mut()?.next() {
                Some(node) => node,
                None => {
                    self.stack.pop();
                    continue;
                }
            };
            if let Node::Element(el) = node {
                self.stack.push(el.children.iter());
                return Some(el);
            }
        }
    }
}

/// Whether `name` is a void element: it has no content and no end tag.
pub fn is_void(name: &str) -> bool {
    matches!(name, "area" | "base" | "br" | "col" | "embed" | "hr" | "img" | "input" | "link" | "meta" | "source" | "track" | "wbr")
}

/// Reads `html` into a tree. Never fails: whatever can't be read as an element is text or is
/// skipped, and [`Tree::truncated`] says when a cap in `limits` stopped the parse early.
pub fn parse(html: &str, limits: Limits) -> Tree {
    let options = Options { drop: &["script"], raw_text: &["textarea", "title"], ..Options::default() };
    let mut lexer = Lexer::with(html, options);
    let mut builder = Builder { stack: Vec::new(), root: Vec::new(), limits, nodes: 0, truncated: false, pre: 0, open: [0; SLOTS] };
    while let Some(token) = lexer.next() {
        let go_on = match token {
            Token::Text(text) => builder.text(&unescape(text)),
            Token::End(name) => {
                builder.end(&name);
                true
            }
            Token::Start(tag) => {
                if tag.name.is_empty() {
                    true
                } else {
                    let mut attrs: Vec<(String, String)> = Vec::with_capacity(tag.attrs.len());
                    for (name, value) in &tag.attrs {
                        let name = name.to_ascii_lowercase();
                        if !attrs.iter().any(|(n, _)| *n == name) {
                            attrs.push((name, unescape_attr(value)));
                        }
                    }
                    let name = tag.name;
                    let raw_style = (name == "style").then(|| lexer.raw_content("style"));
                    builder.start(name, attrs, raw_style)
                }
            }
        };
        if !go_on {
            break;
        }
    }
    builder.finish()
}

struct Builder {
    /// The open elements, outermost first. Each owns the children read so far.
    stack: Vec<Element>,
    /// The top-level nodes.
    root: Vec<Node>,
    limits: Limits,
    nodes: usize,
    truncated: bool,
    /// How many open elements keep their whitespace (`pre`, `listing`, `textarea`).
    pre: usize,
    /// How many open elements there are of each kind an implicit close looks for (see `slot`), so
    /// that a search that can't succeed costs nothing however deep the stack is.
    open: [usize; SLOTS],
}

impl Builder {
    fn finish(mut self) -> Tree {
        self.pop_to(0);
        Tree { children: std::mem::take(&mut self.root), truncated: self.truncated }
    }

    fn siblings(&mut self) -> &mut Vec<Node> {
        match self.stack.last_mut() {
            Some(top) => &mut top.children,
            None => &mut self.root,
        }
    }

    /// Whether a node may be added; sets `truncated` and says no when `nodes` is spent.
    fn room(&mut self) -> bool {
        if self.nodes >= self.limits.nodes {
            self.truncated = true;
            return false;
        }
        true
    }

    /// Adds text. False when a cap stopped the parse.
    fn text(&mut self, text: &str) -> bool {
        if text.is_empty() {
            return true;
        }
        let blank = text.bytes().all(|b| b.is_ascii_whitespace());
        if !blank && self.stack.last().is_some_and(|top| top.name == "head") {
            // Text belongs to the body: an omitted `</head>`.
            self.close_top();
        }
        if blank && self.pre == 0 {
            let at_block_boundary = self.stack.last().is_none_or(|top| is_block(&top.name));
            let siblings = self.siblings();
            let drop = match siblings.last() {
                None => at_block_boundary,
                Some(Node::Element(prev)) => is_block(&prev.name),
                Some(Node::Text(_)) => false,
            };
            if drop {
                return true;
            }
        }
        if let Some(Node::Text(prev)) = self.siblings().last_mut() {
            prev.push_str(text);
            return true;
        }
        if !self.room() {
            return false;
        }
        self.nodes += 1;
        self.siblings().push(Node::Text(text.to_string()));
        true
    }

    /// Adds a start tag. `raw_style` is the content of a `style`, already read. False when a cap
    /// stopped the parse.
    fn start(&mut self, name: String, attrs: Vec<(String, String)>, raw_style: Option<&str>) -> bool {
        self.close_head_for_start(&name);
        self.close_implicitly(&name);
        if self.stack.len() >= self.limits.depth {
            self.truncated = true;
            return false;
        }
        if !self.room() {
            return false;
        }
        if is_block(&name) {
            self.drop_trailing_blank();
        }
        self.nodes += 1;
        let void = is_void(&name);
        let element = Element { name, attrs, children: Vec::new() };
        if void {
            self.siblings().push(Node::Element(element));
            return true;
        }
        if matches!(element.name.as_str(), "pre" | "listing" | "textarea") {
            self.pre += 1;
        }
        self.count(&element.name, true);
        self.stack.push(element);
        if let Some(css) = raw_style {
            let ok = css.is_empty() || self.room();
            if ok && !css.is_empty() {
                self.nodes += 1;
                self.siblings().push(Node::Text(css.to_string()));
            }
            self.close_top();
            return ok;
        }
        true
    }

    /// An end tag: closes up to the nearest open element of that name, or is ignored.
    fn end(&mut self, name: &str) {
        let target = match name {
            "td" | "th" => self.find_open(Some(CELL), |e| matches!(e.name.as_str(), "td" | "th"), |e| e.name == "table"),
            "tr" => self.find_open(Some(TR), |e| e.name == "tr", |e| e.name == "table"),
            "table" => self.find_open(None, |e| e.name == "table", |_| false),
            _ => self.find_open(None, |e| e.name == name, |e| matches!(e.name.as_str(), "table" | "td" | "th")),
        };
        if let Some(k) = target {
            self.pop_to(k);
        }
    }

    /// The index of the innermost open element satisfying `pred`, looking down from the top and
    /// giving up at the first element satisfying `stop`. `slot` is the counted kind `pred` looks for,
    /// if it is one: with none open the answer is no at once.
    fn find_open(&self, slot: Option<usize>, pred: impl Fn(&Element) -> bool, stop: impl Fn(&Element) -> bool) -> Option<usize> {
        if slot.is_some_and(|s| self.open.get(s) == Some(&0)) {
            return None;
        }
        for (i, e) in self.stack.iter().enumerate().rev() {
            if pred(e) {
                return Some(i);
            }
            if stop(e) {
                return None;
            }
        }
        None
    }

    /// Closes the open element at index `k` and everything inside it.
    fn pop_to(&mut self, k: usize) {
        while self.stack.len() > k {
            self.close_top();
        }
    }

    fn top_is(&self, names: &[&str]) -> bool {
        self.stack.last().is_some_and(|e| names.contains(&e.name.as_str()))
    }

    fn count(&mut self, name: &str, opened: bool) {
        for s in slots(name).into_iter().flatten() {
            if let Some(n) = self.open.get_mut(s) {
                *n = if opened { *n + 1 } else { n.saturating_sub(1) };
            }
        }
    }

    /// Closes the innermost open element, adding it to its parent.
    fn close_top(&mut self) {
        let Some(mut element) = self.stack.pop() else { return };
        self.count(&element.name, false);
        let keeps_space = self.pre > 0;
        if matches!(element.name.as_str(), "pre" | "listing" | "textarea") {
            self.pre = self.pre.saturating_sub(1);
        }
        if !keeps_space && is_block(&element.name) {
            self.nodes -= trim_blank_end(&mut element.children);
        }
        self.siblings().push(Node::Element(element));
    }

    /// Before a block element: whitespace-only text just before it is dropped.
    fn drop_trailing_blank(&mut self) {
        if self.pre == 0 {
            let removed = trim_blank_end(self.siblings());
            self.nodes -= removed;
        }
    }

    /// A body-content start tag ends an omitted `</head>`.
    fn close_head_for_start(&mut self, name: &str) {
        let in_head = matches!(
            name,
            "html" | "head" | "base" | "basefont" | "bgsound" | "link" | "meta" | "noframes" | "noscript" | "script" | "style" | "template" | "title"
        );
        if !in_head && let Some(k) = self.find_open(Some(HEAD), |e| e.name == "head", |_| false) {
            self.pop_to(k);
        }
    }

    /// The closes HTML does when `name` starts (`close_implicitly` in craft-html's `flow` reader).
    fn close_implicitly(&mut self, name: &str) {
        if closes_p(name)
            && let Some(k) = self.find_open(Some(P), |e| e.name == "p", |e| matches!(e.name.as_str(), "td" | "th" | "table" | "li" | "blockquote"))
        {
            self.pop_to(k);
        }
        if matches!(name, "h1" | "h2" | "h3" | "h4" | "h5" | "h6") && self.top_is(&["h1", "h2", "h3", "h4", "h5", "h6"]) {
            self.close_top();
        }
        if name == "li"
            && let Some(k) =
                self.find_open(Some(LI), |e| e.name == "li", |e| matches!(e.name.as_str(), "ul" | "ol" | "menu" | "dir" | "table" | "td" | "th"))
        {
            self.pop_to(k);
        }
        if matches!(name, "dt" | "dd")
            && let Some(k) =
                self.find_open(Some(DTDD), |e| matches!(e.name.as_str(), "dt" | "dd"), |e| matches!(e.name.as_str(), "table" | "td" | "th" | "dl"))
        {
            self.pop_to(k);
        }
        if matches!(name, "tbody" | "thead" | "tfoot")
            && let Some(k) = self.find_open(Some(SECTION), |e| matches!(e.name.as_str(), "tbody" | "thead" | "tfoot"), |e| e.name == "table")
        {
            self.pop_to(k);
        }
        if matches!(name, "td" | "th")
            && let Some(k) = self.find_open(Some(CELL), |e| matches!(e.name.as_str(), "td" | "th"), |e| matches!(e.name.as_str(), "table" | "tr"))
        {
            self.pop_to(k);
        }
        if name == "tr"
            && let Some(k) = self.find_open(Some(ROW_OR_CELL), |e| matches!(e.name.as_str(), "tr" | "td" | "th"), |e| e.name == "table")
        {
            let mut first = k;
            while first > 0 && self.stack.get(first - 1).is_some_and(|e| matches!(e.name.as_str(), "tr" | "td" | "th")) {
                first -= 1;
            }
            self.pop_to(first);
        }
        if name == "option" && self.top_is(&["option"]) {
            self.close_top();
        }
        if name == "optgroup" {
            if self.top_is(&["option"]) {
                self.close_top();
            }
            if self.top_is(&["optgroup"]) {
                self.close_top();
            }
        }
    }
}

const HEAD: usize = 0;
const P: usize = 1;
const LI: usize = 2;
const DTDD: usize = 3;
const SECTION: usize = 4;
const CELL: usize = 5;
const TR: usize = 6;
const ROW_OR_CELL: usize = 7;
const SLOTS: usize = 8;

/// The counted kinds an element of this name belongs to.
fn slots(name: &str) -> [Option<usize>; 2] {
    match name {
        "head" => [Some(HEAD), None],
        "p" => [Some(P), None],
        "li" => [Some(LI), None],
        "dt" | "dd" => [Some(DTDD), None],
        "tbody" | "thead" | "tfoot" => [Some(SECTION), None],
        "td" | "th" => [Some(CELL), Some(ROW_OR_CELL)],
        "tr" => [Some(TR), Some(ROW_OR_CELL)],
        _ => [None, None],
    }
}

/// Removes whitespace-only text at the end of `nodes`; how many nodes went.
fn trim_blank_end(nodes: &mut Vec<Node>) -> usize {
    if matches!(nodes.last(), Some(Node::Text(t)) if t.bytes().all(|b| b.is_ascii_whitespace())) {
        nodes.pop();
        return 1;
    }
    0
}

/// Elements whose start closes an open `p`.
fn closes_p(name: &str) -> bool {
    matches!(
        name,
        "address"
            | "article"
            | "aside"
            | "blockquote"
            | "div"
            | "dl"
            | "fieldset"
            | "footer"
            | "form"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "header"
            | "hr"
            | "main"
            | "nav"
            | "ol"
            | "p"
            | "pre"
            | "section"
            | "table"
            | "ul"
            | "figure"
            | "center"
            | "dd"
            | "dt"
            | "li"
    )
}

/// Elements laid out as blocks (or with no layout at all, like `head` and `meta`): whitespace-only
/// text next to them is not content.
fn is_block(name: &str) -> bool {
    matches!(
        name,
        "html"
            | "head"
            | "body"
            | "title"
            | "meta"
            | "link"
            | "base"
            | "style"
            | "address"
            | "article"
            | "aside"
            | "blockquote"
            | "caption"
            | "center"
            | "col"
            | "colgroup"
            | "dd"
            | "details"
            | "dialog"
            | "dir"
            | "div"
            | "dl"
            | "dt"
            | "fieldset"
            | "figcaption"
            | "figure"
            | "footer"
            | "form"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "header"
            | "hgroup"
            | "hr"
            | "legend"
            | "li"
            | "listing"
            | "main"
            | "menu"
            | "nav"
            | "ol"
            | "p"
            | "pre"
            | "section"
            | "summary"
            | "table"
            | "tbody"
            | "td"
            | "tfoot"
            | "th"
            | "thead"
            | "tr"
            | "ul"
    )
}
