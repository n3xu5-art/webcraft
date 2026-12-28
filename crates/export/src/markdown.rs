//! Markdown elements (issue #185, `docs/design.md` §34): the source an element keeps, read by craft-libs' `craft-markdown`
//! into its flow, and written here as the page's own elements, so every target writes it as it writes anything else.
//!
//! What is written: `h1`–`h6`, `p`, `ul`/`ol`/`li` (nested), `blockquote`, `pre`/`code`, `hr`, `table` with a `thead` when
//! the first row is headers, and inside text `strong`, `em`, `del`, `code`, `a` and `br`. Nothing else: the flow can carry
//! raw HTML for no construct `craft-markdown` reads (it reads only comments, `<br>` and `<a id>` from HTML), and no style
//! attribute is ever written, so a Markdown element adds nothing to a page's policy.
//!
//! Why not craft-html's flow writer: it writes whole documents for WordCraft, with inline styles, pictures as `data:`
//! addresses and `<img>` without a source for a missing picture, none of which a WebCraft page may hold. This writer is the
//! one place that turns a flow into WebCraft's page elements.
//!
//! Links go through the same rule as a link element's ([`crate::runs_code`]): a target that would run script is written
//! as its words, and [`outline`] lists it for the check. Pictures: `craft-markdown` keeps only `data:` pictures and makes any
//! other its alt text; a `data:` picture is written as its alt text here too, since a page holds no `data:` addresses. The
//! site's own pictures wait on an image hook upstream (§34.2, #185d).

use craft_flow::{Cell, FBlock, FTable, Fmt, Inline, Kind, Para};

use crate::ir::{ElementIr, Node};
use crate::runs_code;

/// The deepest list `craft-markdown` makes is level 8; anything deeper is written at 8.
const MAX_LIST_LEVEL: u8 = 8;

/// What the checks need from a Markdown element, in reading order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outline {
    /// Each heading's level, 1 to 6, in order.
    pub headings: Vec<u8>,
    /// Each link: its words, and whether its target was refused (written as words, not a link).
    pub links: Vec<MdLink>,
}

/// One link in a Markdown element.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MdLink {
    /// The link's words, as the reader hears them.
    pub text: String,
    /// The target would run script (`javascript:`, `vbscript:`, `data:`), so it was written as words.
    pub refused: bool,
    /// The address, as written.
    pub target: String,
}

/// The blocks of `source`.
fn blocks(source: &str) -> Vec<FBlock> {
    craft_markdown::parse(source).blocks
}

/// Whether `source` means the same to a site generator's own Markdown (Jekyll's kramdown, Eleventy's markdown-it) as to
/// WebCraft's, so a page of it can be read from and written to a `.md` file (#185c, `docs/design.md` §34.4). Those pass raw
/// HTML and every link through, and read more than GFM; WebCraft never does. So it is plain when it holds no `<` (raw HTML,
/// autolinks), no `{` or `}` (Liquid, Nunjucks, kramdown's attribute lists), no `$$` (kramdown's maths), no `[^` (footnotes)
/// and no link WebCraft refuses. Anything else stays a page WebCraft writes as HTML.
pub fn plain_for_generators(source: &str) -> bool {
    let marks = ['<', '{', '}'];
    // A script address another reader might take for a link even where WebCraft's doesn't (`JaVa\tScRiPt:`): none at all.
    let squeezed: String = source.chars().filter(|c| !c.is_whitespace() && !c.is_control()).flat_map(char::to_lowercase).collect();
    !source.contains(marks)
        && !source.contains("$$")
        && !source.contains("[^")
        && !squeezed.contains("script:")
        && outline(source).links.iter().all(|l| !l.refused)
}

/// [`plain_for_generators`], for a generator that serves each page as a folder (Zola: `about/`, not `about.html`): every link
/// also has a scheme (`https:`, `mailto:`) or is a fragment (`#top`). Export rewrites the addresses of a page's HTML for the
/// folders; it can't rewrite them inside Markdown, so a relative one would point to the wrong place.
pub fn plain_for_folders(source: &str) -> bool {
    let absolute = |t: &str| {
        t.starts_with('#')
            || t.split_once(':')
                .is_some_and(|(scheme, _)| !scheme.is_empty() && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c)))
    };
    plain_for_generators(source) && outline(source).links.iter().all(|l| absolute(&l.target))
}

/// What the checks look at in `source`.
// Not inlined: called from recursive walks (export's `build`, the checks), whose frames stay as small as they were.
#[inline(never)]
pub fn outline(source: &str) -> Outline {
    let mut out = Outline::default();
    for block in blocks(source) {
        outline_block(&block, &mut out);
    }
    out
}

fn outline_block(block: &FBlock, out: &mut Outline) {
    match block {
        FBlock::Para(p) => {
            if let Kind::Heading(level) = p.kind {
                out.headings.push(level.clamp(1, 6));
            }
            outline_inlines(&p.inlines, out);
        }
        FBlock::Table(t) => {
            for cell in t.rows.iter().flatten() {
                for b in &cell.blocks {
                    // A table cell holds paragraphs only; a heading in one is read as a paragraph's words.
                    if let FBlock::Para(p) = b {
                        outline_inlines(&p.inlines, out);
                    }
                }
            }
        }
    }
}

fn outline_inlines(inlines: &[Inline], out: &mut Outline) {
    // Spans of one link share its target (craft-flow's `Fmt::link`), so consecutive spans with the same target are one link.
    let mut current: Option<(&str, String)> = None;
    for inline in inlines {
        let (text, link) = match inline {
            Inline::Text(t, f) => (t.as_str(), f.link.as_deref()),
            _ => ("", None),
        };
        match (&mut current, link) {
            (Some((target, words)), Some(l)) if *target == l => words.push_str(text),
            _ => {
                if let Some((target, words)) = current.take() {
                    out.links.push(MdLink { text: words, refused: runs_code(target), target: target.to_owned() });
                }
                current = link.map(|l| (l, text.to_owned()));
            }
        }
    }
    if let Some((target, words)) = current {
        out.links.push(MdLink { text: words, refused: runs_code(target), target: target.to_owned() });
    }
}

/// The elements `source` is written as, each with `path` (the Markdown element's own), since they are all its output.
// Not inlined: called from recursive walks (export's `build`, the checks), whose frames stay as small as they were.
#[inline(never)]
pub(crate) fn children(source: &str, path: &[usize]) -> Vec<Node> {
    let w = Writer { path, visitor: None };
    w.blocks(&blocks(source))
}

/// The most characters that the addresses of a text may come to inside the reader, which keeps a copy for each link: 2 MiB.
const MAX_SPREAD: usize = 2 * 1024 * 1024;

/// The elements of `source` as a visitor wrote it (WC-48, `docs/design.md` §47), nothing when it says nothing. More is asked of it than of a
/// designer's Markdown, since anyone may have written it and nobody checked it:
///
/// - its headings go under the page's own, one of level `under`, and never skip a level ([`levels`]); one with no words is left out;
/// - a link is one only if `leads` says that it leads somewhere allowed, else its words. One to another site says that this site doesn't vouch
///   for it (`rel="nofollow ugc"`) and names that site ([`Leads::To`]), unless its words are that site's name or the whole address;
/// - the marks that turn the letters after them round are left out: they can make an address read as another.
///
/// An address can be written once and linked to from everywhere, so a small text could come to a very large one. One that could is written
/// [`as_typed`].
#[inline(never)]
pub(crate) fn written(source: &str, under: u8, path: &[usize], leads: &dyn Fn(&str) -> Leads) -> Vec<Node> {
    // An address is one word, or stands between `<` and `>` on one line.
    let address = |line: &str| {
        let words = if line.contains('<') { Some(line.len()) } else { line.split_whitespace().map(str::len).max() };
        words.unwrap_or(0)
    };
    let longest = source.lines().map(address).max().unwrap_or(0);
    if source.contains("]:") && longest.saturating_mul(source.matches('[').count()) > MAX_SPREAD {
        return as_typed(source, path);
    }
    let mut blocks = blocks(source);
    levels(&mut blocks, under);
    Writer { path, visitor: Some(leads) }.blocks(&blocks)
}

/// `source` as a paragraph with its line breaks, its marks left as they are.
pub(crate) fn as_typed(source: &str, path: &[usize]) -> Vec<Node> {
    let w = Writer { path, visitor: Some(&|_| Leads::Nowhere) };
    vec![w.el("p", Vec::new(), w.run(source.trim(), None))]
}

/// Where a link that a visitor wrote may lead.
pub(crate) enum Leads {
    /// Nowhere it may: it is written as its words.
    Nowhere,
    /// To a path on the site.
    Here,
    /// To another site, by its host as a browser reads it.
    To(String),
}

/// Gives each heading of `blocks` its level under one of level `under`: the first is one below it, a deeper one is one below the heading it
/// is under however many levels were skipped, and none is past 6.
fn levels(blocks: &mut [FBlock], under: u8) {
    let mut open: Vec<u8> = Vec::new();
    for block in blocks {
        if let FBlock::Para(p) = block
            && let Kind::Heading(level) = &mut p.kind
        {
            while open.last().is_some_and(|l| *l >= *level) {
                open.pop();
            }
            open.push(*level);
            *level = u8::try_from(open.len()).unwrap_or(6).saturating_add(under).min(6);
        }
    }
}

/// Whether `words` say where a link to `target` leads: they are the address, or the name of its `host`.
fn names(words: &str, target: &str, host: &str) -> bool {
    let bare = |t: &str| {
        let t = t.trim().to_lowercase();
        let t = t.strip_prefix("https://").or_else(|| t.strip_prefix("http://")).unwrap_or(&t).to_owned();
        t.strip_prefix("www.").unwrap_or(&t).trim_end_matches('/').to_owned()
    };
    // An address may name somebody before an `@`, and show that first.
    bare(words) == bare(host) || (bare(words) == bare(target) && bare(target).starts_with(&bare(host)))
}

/// The words of `nodes`.
fn words_of(nodes: &[Node]) -> String {
    nodes
        .iter()
        .map(|n| match n {
            Node::Text(t) => t.clone(),
            Node::Element(el) if el.tag == "br" => " ".to_owned(),
            Node::Element(el) => words_of(&el.children),
            Node::Island { .. } => String::new(),
        })
        .collect()
}

struct Writer<'a> {
    path: &'a [usize],
    /// For what a visitor wrote: where a link to an address leads.
    visitor: Option<&'a dyn Fn(&str) -> Leads>,
}

/// A list being written: its kind and start, the items so far, and the item being filled.
struct Open {
    ordered: bool,
    start: u32,
    items: Vec<Node>,
    current: Option<Vec<Node>>,
}

impl Writer<'_> {
    fn el(&self, tag: &'static str, attrs: Vec<(String, String)>, children: Vec<Node>) -> Node {
        // A block that holds text is written a run to a line, as it is (`ElementIr::inline`).
        let inline = matches!(tag, "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "li" | "td" | "th" | "pre");
        Node::Element(ElementIr { tag, attrs, children, path: self.path.to_vec(), void: false, data: None, inline })
    }

    fn void(&self, tag: &'static str) -> Node {
        Node::Element(ElementIr { tag, attrs: Vec::new(), children: Vec::new(), path: self.path.to_vec(), void: true, data: None, inline: false })
    }

    /// Blocks in order: runs of code lines become one `pre`, runs of quoted paragraphs one `blockquote`, runs of list items
    /// one list (nested by level).
    fn blocks(&self, blocks: &[FBlock]) -> Vec<Node> {
        let mut out = Vec::new();
        let mut i = 0;
        while let Some(block) = blocks.get(i) {
            match block {
                FBlock::Table(t) => {
                    out.push(self.table(t));
                    i += 1;
                }
                FBlock::Para(p) if p.list.is_some() || p.item.is_some() => {
                    let end = run_end(blocks, i, |p| p.list.is_some() || p.item.is_some());
                    out.extend(self.list(paras(&blocks[i..end])));
                    i = end;
                }
                FBlock::Para(p) if p.kind == Kind::Code => {
                    let end = run_end(blocks, i, |p| p.kind == Kind::Code && p.list.is_none());
                    let mut text = String::new();
                    for (n, line) in paras(&blocks[i..end]).iter().enumerate() {
                        if n > 0 {
                            text.push('\n');
                        }
                        text.push_str(&plain(&line.inlines));
                    }
                    out.push(self.el("pre", Vec::new(), vec![self.el("code", Vec::new(), vec![Node::Text(text)])]));
                    i = end;
                }
                FBlock::Para(p) if p.kind == Kind::Quote => {
                    let end = run_end(blocks, i, |p| p.kind == Kind::Quote && p.list.is_none());
                    let inner = paras(&blocks[i..end]).iter().map(|q| self.el("p", Vec::new(), self.inlines(&q.inlines))).collect();
                    out.push(self.el("blockquote", Vec::new(), inner));
                    i = end;
                }
                FBlock::Para(p) => {
                    out.extend(self.para(p));
                    i += 1;
                }
            }
        }
        out
    }

    /// A paragraph that isn't code, a quote or a list item: a heading, a rule, or a `p`. An empty one is left out.
    fn para(&self, p: &Para) -> Option<Node> {
        match p.kind {
            Kind::Rule => Some(self.void("hr")),
            Kind::Heading(level) => {
                let inner = self.inlines(&p.inlines);
                (self.visitor.is_none() || !words_of(&inner).trim().is_empty()).then(|| self.el(crate::heading_name(level), Vec::new(), inner))
            }
            _ => {
                let inner = self.inlines(&p.inlines);
                (!inner.is_empty()).then(|| self.el("p", Vec::new(), inner))
            }
        }
    }

    /// A run of list paragraphs as nested lists: one or more at the top, since a list of the other kind starts another. An
    /// item's further paragraph (`item`) joins the item before it with a line break, as `craft-markdown`'s own writers do.
    fn list(&self, items: Vec<&Para>) -> Vec<Node> {
        let mut top: Vec<Node> = Vec::new();
        let mut stack: Vec<Open> = Vec::new();
        for p in items {
            let Some(info) = p.list else {
                // A further paragraph of the current item.
                if let Some(cur) = stack.last_mut().and_then(|o| o.current.as_mut()) {
                    cur.push(self.void("br"));
                    cur.extend(self.inlines(&p.inlines));
                }
                continue;
            };
            let depth = usize::from(info.level.min(MAX_LIST_LEVEL)).saturating_add(1);
            // Close lists deeper than this item.
            while stack.len() > depth {
                self.close(&mut stack, &mut top);
            }
            // A list of the other kind at this level ends this one.
            if stack.len() == depth && stack.last().is_some_and(|o| o.ordered != info.ordered) {
                self.close(&mut stack, &mut top);
            }
            // Open lists down to this level; a list inside a list sits in the item before it (an empty one if there is none).
            while stack.len() < depth {
                if let Some(parent) = stack.last_mut()
                    && parent.current.is_none()
                {
                    parent.current = Some(Vec::new());
                }
                stack.push(Open { ordered: info.ordered, start: info.start, items: Vec::new(), current: None });
            }
            if let Some(open) = stack.last_mut() {
                if let Some(cur) = open.current.take() {
                    open.items.push(self.el("li", Vec::new(), cur));
                }
                open.current = Some(self.inlines(&p.inlines));
            }
        }
        while !stack.is_empty() {
            self.close(&mut stack, &mut top);
        }
        top
    }

    /// Closes the innermost open list: into the item it sits in, or onto `top`.
    fn close(&self, stack: &mut Vec<Open>, top: &mut Vec<Node>) {
        let Some(mut open) = stack.pop() else { return };
        if let Some(cur) = open.current.take() {
            open.items.push(self.el("li", Vec::new(), cur));
        }
        let attrs = if open.ordered && open.start != 1 { vec![("start".to_owned(), open.start.to_string())] } else { Vec::new() };
        let list = self.el(if open.ordered { "ol" } else { "ul" }, attrs, open.items);
        match stack.last_mut() {
            Some(parent) => parent.current.get_or_insert_with(Vec::new).push(list),
            None => top.push(list),
        }
    }

    fn table(&self, t: &FTable) -> Node {
        let mut rows = t.rows.iter();
        let mut parts = Vec::new();
        let head = t.rows.first().is_some_and(|r| !r.is_empty() && r.iter().all(|c| c.header));
        if head && let Some(first) = rows.next() {
            let cells = first.iter().map(|c| self.cell(c, true)).collect();
            parts.push(self.el("thead", Vec::new(), vec![self.el("tr", Vec::new(), cells)]));
        }
        let body: Vec<Node> = rows.map(|r| self.el("tr", Vec::new(), r.iter().map(|c| self.cell(c, c.header)).collect())).collect();
        if !body.is_empty() {
            parts.push(self.el("tbody", Vec::new(), body));
        }
        self.el("table", Vec::new(), parts)
    }

    fn cell(&self, c: &Cell, header: bool) -> Node {
        let mut inner = Vec::new();
        for (n, b) in c.blocks.iter().enumerate() {
            if let FBlock::Para(p) = b {
                if n > 0 {
                    inner.push(self.void("br"));
                }
                inner.extend(self.inlines(&p.inlines));
            }
        }
        let attrs = if header { vec![("scope".to_owned(), "col".to_owned())] } else { Vec::new() };
        self.el(if header { "th" } else { "td" }, attrs, inner)
    }

    /// Text runs with their formatting, links grouped by target. A hard break (`\n` in a run) is a `br`.
    fn inlines(&self, inlines: &[Inline]) -> Vec<Node> {
        let mut out: Vec<Node> = Vec::new();
        // The link being written: its target and its words so far.
        let mut link: Option<(String, Vec<Node>)> = None;
        for inline in inlines {
            let (text, fmt) = match inline {
                Inline::Text(t, f) => (t.as_str(), Some(f)),
                // A picture: its alt text (see the module's note).
                Inline::Image(img) => (img.alt.as_str(), None),
                Inline::Figure(alt) => (alt.as_str(), None),
                _ => continue,
            };
            let target = fmt.and_then(|f| f.link.as_deref());
            if link.as_ref().map(|(t, _)| t.as_str()) != target {
                if let Some((t, words)) = link.take() {
                    out.extend(self.link(t, words));
                }
                link = target.map(|t| (t.to_owned(), Vec::new()));
            }
            let nodes = self.run(text, fmt);
            match &mut link {
                Some((_, words)) => words.extend(nodes),
                None => out.extend(nodes),
            }
        }
        if let Some((t, words)) = link {
            out.extend(self.link(t, words));
        }
        out
    }

    /// A link, or its words alone when its target would run script or, in what a visitor wrote, isn't one a visitor may link to.
    fn link(&self, target: String, mut words: Vec<Node>) -> Vec<Node> {
        if let Some(leads) = self.visitor {
            let host = match leads(&target) {
                Leads::Nowhere => return words,
                Leads::Here => return vec![self.el("a", vec![("href".to_owned(), target)], words)],
                Leads::To(host) => host,
            };
            if !names(&words_of(&words), &target, &host) {
                words.push(Node::Text(format!(" ({host})")));
            }
            return vec![self.el("a", vec![("href".to_owned(), target), ("rel".to_owned(), "nofollow ugc".to_owned())], words)];
        }
        if runs_code(&target) { words } else { vec![self.el("a", vec![("href".to_owned(), target)], words)] }
    }

    /// One run of text: line breaks as `br`, wrapped in the formatting Markdown can say.
    fn run(&self, text: &str, fmt: Option<&Fmt>) -> Vec<Node> {
        let mut nodes = Vec::new();
        // The marks that turn letters round, as the reader hands them over: a visitor may write them as character references.
        let turns = |c: char| self.visitor.is_some() && matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}');
        let plain: String;
        let text = if text.contains(turns) {
            plain = text.replace(turns, "");
            &plain
        } else {
            text
        };
        for (n, line) in text.split('\n').enumerate() {
            if n > 0 {
                nodes.push(self.void("br"));
            }
            if !line.is_empty() {
                nodes.push(Node::Text(line.to_owned()));
            }
        }
        let Some(f) = fmt else { return nodes };
        if nodes.is_empty() {
            return nodes;
        }
        // Innermost first, so `***a***` is `<strong><em>a</em></strong>`.
        for (on, tag) in [(f.code, "code"), (f.strike, "del"), (f.italic, "em"), (f.bold, "strong")] {
            if on {
                nodes = vec![self.el(tag, Vec::new(), nodes)];
            }
        }
        nodes
    }
}

/// The index after the run of paragraphs from `start` that `keep` accepts (at least one).
fn run_end(blocks: &[FBlock], start: usize, keep: impl Fn(&Para) -> bool) -> usize {
    let mut end = start.saturating_add(1);
    while let Some(FBlock::Para(p)) = blocks.get(end) {
        if !keep(p) {
            break;
        }
        end += 1;
    }
    end
}

fn paras(blocks: &[FBlock]) -> Vec<&Para> {
    blocks.iter().filter_map(|b| if let FBlock::Para(p) = b { Some(p) } else { None }).collect()
}

/// A paragraph's words, without formatting.
fn plain(inlines: &[Inline]) -> String {
    inlines.iter().filter_map(|i| if let Inline::Text(t, _) = i { Some(t.as_str()) } else { None }).collect()
}
