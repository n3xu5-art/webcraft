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

use webcraft_model::{IslandSyntax, PageCode};

use crate::Lines;
use crate::tailwind::Styles;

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
    /// Where an HTML page finds it: beside the page, or from the root for `serve` ([`crate::site_ir_served`]).
    pub stylesheet_href: &'static str,
    /// Stylesheet rules kept as text, already written at the end of [`SiteIr::stylesheet`]. A Tailwind
    /// input is built separately and appends this again.
    pub style_island: String,
    /// The lines of each class's rules in the stylesheet.
    pub css_map: BTreeMap<String, Vec<Lines>>,
    /// What each class's rules declare, as data (the stylesheet holds them as text): a target that
    /// writes the site's styles another way (the utility classes of [`crate::tailwind`]) starts here.
    pub rules: BTreeMap<String, ClassRules>,
    /// The site's colours and breakpoints as the stylesheet uses them.
    pub theming: Theming,
    /// How the classes and the stylesheet are written.
    pub styles: Styles,
    /// Markup every page's `<head>` ends with: a link to the light/dark switch's script, or nothing.
    pub head: String,
    /// The text of that script (`mode.js`), or nothing when the site has no switch. A target writes it as a
    /// file where it keeps its static files, beside the stylesheet.
    pub mode_js: String,
    /// The text of the poster-first video script (`video.js`), or nothing when no page holds a poster-first video.
    pub video_js: String,
    /// The text of the carousel script (`carousel.js`), or nothing when no page holds a carousel or the site writes no script.
    pub carousel_js: String,
    /// The backend's files (`openapi.json`, `schemas/…`, `migrations/…`), by path from the folder of the stylesheet; none for a
    /// site without a backend (`docs/design.md` §18.5).
    pub backend_files: Vec<crate::OutFile>,
    /// What `sitemap.xml` lists (#203e, `docs/design.md` §37.4), or `None` when the site writes none. A target writes it beside the
    /// stylesheet, as it writes `mode.js`.
    pub sitemap: Option<crate::sitemap::Sitemap>,
}

/// One class's declarations: a property and a value each, in the order the stylesheet writes them.
pub type Declarations = Vec<(String, String)>;

/// What a class declares: at every width, and what changes at each breakpoint above it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClassRules {
    /// The declarations outside any `@media`.
    pub base: Declarations,
    /// Per breakpoint, smallest first, the declarations its `@media (min-width: …)` block writes.
    pub at: Vec<(String, Declarations)>,
}

/// A colour the stylesheet uses, as the stylesheet writes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenIr {
    pub id: String,
    /// `#rrggbb` or `#rrggbbaa`.
    pub light: String,
    pub dark: Option<String>,
}

/// A font the stylesheet uses: its id (`--id`) and its stack as the stylesheet writes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontIr {
    pub id: String,
    /// `"Barlow Condensed", "Arial Narrow", sans-serif`.
    pub stack: String,
}

/// The colours, fonts and breakpoints of the site.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Theming {
    /// The colours the theme or an element uses, in the site's order.
    pub tokens: Vec<TokenIr>,
    /// Every breakpoint of the site, smallest first: id and minimum width in px.
    pub breakpoints: Vec<(String, f64)>,
    /// The page's background and the text colour, each a hex or `var(--id)`.
    pub page: String,
    pub text: String,
    /// Some colour the page uses has a dark value.
    pub dark: bool,
    /// The fonts the theme or an element uses, in the site's order.
    pub fonts: Vec<FontIr>,
    /// The `@font-face` rules of those fonts, as the plain stylesheet writes them (empty, or each ending in a newline).
    pub faces: String,
    /// The theme's body font (its id) and line height as the stylesheet writes it.
    pub body_font: Option<String>,
    pub body_line_height: Option<String>,
    /// The rules of the kinds of element the site has that need some, such as its fields, as the plain stylesheet writes them.
    pub kind_rules: String,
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
    /// The page's code, when it has any (`Page::code`): what a target of its syntax writes around
    /// the page's markup. Raw, never parsed.
    pub code: Option<PageCode>,
    /// Attributes the page's `<body>` carries, raw: none, except in a review draft.
    pub body_attrs: Vec<(String, String)>,
    /// When the page's own content is one plain Markdown element, alone or inside a chain of elements that each hold only the
    /// next: a target with Markdown pages of its own writes the page as Markdown (#185c, `docs/design.md` §34.4).
    pub markdown: Option<MarkdownPage>,
    /// The page's feed, which `serve` answers (#203g, #203h): its media type and the ending of its address (`atom` or `rss`), so its head
    /// links to it. Only in the tree `serve` fills: no static build has the feed to link to.
    pub feed: Option<(&'static str, &'static str)>,
}

/// A page whose own content is Markdown ([`PageIr::markdown`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkdownPage {
    /// The element's text, exactly: plain ([`crate::markdown::plain_for_generators`]).
    pub source: String,
    /// How many elements it is inside, within the page's own content: each holds only the next, and the outermost is the whole
    /// content. 0 when the Markdown element is the content.
    pub wrappers: usize,
}

/// A node of a page's tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    Element(ElementIr),
    /// Raw text, not escaped.
    Text(String),
    /// Code WebCraft can't draw, kept as text: a target of the same syntax writes `source` as it
    /// is, any other writes a comment saying where it stayed. Never parsed.
    Island {
        syntax: IslandSyntax,
        source: String,
        /// Where the island is in the model, as [`ElementIr::path`] is.
        path: Vec<usize>,
    },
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
    /// What `webcraft-cli serve` fills in, on a page that shows data (WC-28b, `docs/design.md` §24.1). Only [`crate::site_ir_fill`]
    /// makes any; every other build has `None` everywhere, so no static target ever sees one.
    pub data: Option<Data>,
    /// Runs of text and phrasing elements among its children are written each on one line, as they are, so the whitespace
    /// between words and tags is the text's own and nothing is added (`**late**,` stays `<strong>late</strong>,`). Only
    /// Markdown's output sets it (`crate::markdown`): the model's own elements keep one child per line.
    pub inline: bool,
}

/// What a value must be, as it is shown, for what stands beside it to be there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum When {
    Is(String),
    IsNot(String),
    /// Whoever is signed in: [`crate::fill::PageFill::asking`].
    Asking,
}

/// A hole, boxed where it is kept as an [`AttrHole`] is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoleIr {
    pub name: String,
    /// The element that holds it is left out when there is no value.
    pub needed: bool,
    /// The hole writes nothing, and the element that holds it is left out unless the value passes.
    pub when: Option<When>,
}

/// What an element of a data page stands for, as typed data: the writer never reads markup to find it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Data {
    /// A hole: the element is replaced by the value of its name, as text.
    Hole(Box<HoleIr>),
    /// A total: the element is replaced by the number its path is given (see [`crate::fill::PageFill::totals`]).
    Total,
    /// A repeat: the element's children are written once for each row its path is given (see [`crate::fill::PageFill`]).
    Repeat,
    /// A month grid (#206f): the element is replaced by the table its path is given (see [`crate::fill::PageFill::grids`]).
    MonthGrid,
    /// A part that `serve` draws (WC-36): the element holds the lines its path is given (see [`crate::fill::PageFill::served`]).
    Served,
    /// An attribute of the element holds a value.
    Attr(Box<AttrHole>),
    /// A text area starts with the value of this name.
    Text(String),
    /// The element holds the value of this name, read as Markdown a visitor wrote (WC-48), its headings under one of level `under`.
    Markdown { name: String, under: u8 },
    /// A choice list's options are the rows its path is given (see [`crate::fill::PageFill::options`]), after its own; the one whose id is the
    /// value of this name, if it has one, is chosen.
    Options(Option<String>),
}

/// An attribute filled with the value of `name`, after `lead` (`/contact/`, for a link to a row): an address only if it passes the
/// address rule. For [`Attr::Checked`] and [`Attr::Selected`], `lead` is the value that ticks or chooses it. Boxed where it is kept, so an element stays small enough for the deepest tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttrHole {
    pub attr: Attr,
    pub lead: String,
    pub name: String,
    /// The words for an image, with the row's values where a name stands between braces.
    pub alt: Option<String>,
}

/// The attributes that may hold a hole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attr {
    /// A link's address: a path on the site or an `https://` address.
    Href,
    /// An image's source: a file of the site.
    Src,
    /// What a form's field starts from: any value, since it is no address.
    Value,
    /// A checkbox or radio is ticked when the value is `lead`. Written with no value of its own.
    Checked,
    /// An option is the one chosen when the value is `lead`.
    Selected,
}

impl Attr {
    /// The attribute's name.
    pub fn name(self) -> &'static str {
        match self {
            Attr::Href => "href",
            Attr::Src => "src",
            Attr::Value => "value",
            Attr::Checked => "checked",
            Attr::Selected => "selected",
        }
    }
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

/// Whether two nodes are equal in everything they write: tag, attributes, text and children (an
/// island: its syntax and source). The model path is not compared.
pub fn same(a: &Node, b: &Node) -> bool {
    match (a, b) {
        (Node::Text(x), Node::Text(y)) => x == y,
        (Node::Island { syntax: a, source: x, .. }, Node::Island { syntax: b, source: y, .. }) => a == b && x == y,
        (Node::Element(x), Node::Element(y)) => {
            x.tag == y.tag
                && x.void == y.void
                && x.attrs == y.attrs
                && x.data == y.data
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
                (None, Node::Island { .. }) => "code".to_owned(),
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
