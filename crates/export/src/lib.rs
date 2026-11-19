//! Writes a [`Site`] as plain files: one HTML file per page and one shared `style.css`.
//!
//! What the output promises:
//! - each element is the HTML element the designer chose, with its required attributes;
//! - layout is normal flow, flexbox or grid, never absolute positions, so pages reflow;
//! - breakpoints are `@media (min-width: …)` rules, smallest first (mobile first), and each one
//!   writes only what changes from the width below it;
//! - an element gets a class only when it has rules; nothing else is added.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use craft_html::escape_dq;
use webcraft_model::{Align, Alt, Breakpoint, Direction, Element, Href, Layout, Length, Page, Scope, Site, Tag, Track};
use webcraft_style::{Display, LINE_HEIGHT, LIST_INDENT, Resolved, Size, default_font_size, effective_layout, effective_width, number, resolve};

pub mod check;
pub use check::{Problem, check};

/// The deepest element tree that is exported (defined in `webcraft_style`, shared with the preview).
pub use webcraft_style::MAX_DEPTH;

/// The name of the shared stylesheet.
pub const STYLESHEET: &str = "style.css";

/// Why a site can't be exported.
#[derive(Debug, Clone, PartialEq)]
pub enum ExportError {
    /// A page slug must be non-empty lowercase ASCII letters, digits and `-`.
    BadSlug(String),
    DuplicateSlug(String),
    /// A link to a page the site doesn't have.
    MissingPage {
        from: String,
        to: String,
    },
    /// A link whose address would run script.
    UnsafeHref(String),
    /// More than one `<main>` on a page.
    SecondMain(String),
    /// A size, gap or breakpoint that is negative or not a number.
    BadNumber(String),
    /// A breakpoint id used twice, or an override for a breakpoint the site doesn't have.
    BadBreakpoint(String),
    TooDeep(String),
}

impl std::fmt::Display for ExportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ExportError::BadSlug(s) => write!(f, "page name {s:?} must use only a-z, 0-9 and -"),
            ExportError::DuplicateSlug(s) => write!(f, "two pages are called {s:?}"),
            ExportError::MissingPage { from, to } => write!(f, "page {from:?} links to {to:?}, which doesn't exist"),
            ExportError::UnsafeHref(h) => write!(f, "link {h:?} would run script"),
            ExportError::SecondMain(p) => write!(f, "page {p:?} has more than one main element"),
            ExportError::BadNumber(what) => write!(f, "{what} must be a number of zero or more"),
            ExportError::BadBreakpoint(b) => write!(f, "breakpoint {b:?} is repeated or doesn't exist"),
            ExportError::TooDeep(p) => write!(f, "page {p:?} nests elements more than {MAX_DEPTH} deep"),
        }
    }
}

impl std::error::Error for ExportError {}

impl From<webcraft_style::StyleError> for ExportError {
    fn from(e: webcraft_style::StyleError) -> Self {
        match e {
            webcraft_style::StyleError::BadNumber(what) => ExportError::BadNumber(what),
        }
    }
}

/// One output file, by its path relative to the site folder.
#[derive(Debug, Clone, PartialEq)]
pub struct OutFile {
    pub path: String,
    pub contents: String,
}

/// Whether a link address would run code (`javascript:`, `vbscript:` or `data:`, ignoring case,
/// spaces and control characters a browser would skip). Export refuses these; the editor uses the
/// same rule to refuse them as they're typed.
pub fn runs_code(address: &str) -> bool {
    let scheme: String = address.trim_start().chars().filter(|c| !c.is_ascii_whitespace() && !c.is_control()).take(11).collect();
    let scheme = scheme.to_ascii_lowercase();
    scheme.starts_with("javascript:") || scheme.starts_with("vbscript:") || scheme.starts_with("data:")
}

/// Exports every page and the stylesheet. Pages come first, in site order; the stylesheet last.
pub fn export(site: &Site) -> Result<Vec<OutFile>, ExportError> {
    let slugs = check_pages(site)?;
    let bps = sorted_breakpoints(&site.breakpoints)?;
    let mut css = Css::default();
    let mut files = Vec::with_capacity(site.pages.len().saturating_add(1));
    for page in &site.pages {
        let mut out = PageOut { page, slugs: &slugs, bps: &bps, css: &mut css, html: String::new(), mains: 0 };
        for el in &page.body {
            out.element(el, None, 1)?;
        }
        let body = out.html;
        files.push(OutFile { path: format!("{}.html", page.slug), contents: document(site, page, &body) });
    }
    files.push(OutFile { path: STYLESHEET.to_owned(), contents: css.finish(&bps) });
    Ok(files)
}

/// Exports the site into `dir`, creating it if needed, and returns the files written.
pub fn write_to(site: &Site, dir: &Path) -> Result<Vec<OutFile>, WriteError> {
    let files = export(site).map_err(WriteError::Export)?;
    std::fs::create_dir_all(dir).map_err(WriteError::Io)?;
    for f in &files {
        std::fs::write(dir.join(&f.path), &f.contents).map_err(WriteError::Io)?;
    }
    Ok(files)
}

#[derive(Debug)]
pub enum WriteError {
    Export(ExportError),
    Io(std::io::Error),
}

impl std::fmt::Display for WriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WriteError::Export(e) => e.fmt(f),
            WriteError::Io(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for WriteError {}

fn check_pages(site: &Site) -> Result<BTreeSet<String>, ExportError> {
    let mut slugs = BTreeSet::new();
    for p in &site.pages {
        let ok = !p.slug.is_empty() && p.slug.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        if !ok {
            return Err(ExportError::BadSlug(p.slug.clone()));
        }
        if !slugs.insert(p.slug.clone()) {
            return Err(ExportError::DuplicateSlug(p.slug.clone()));
        }
    }
    Ok(slugs)
}

fn sorted_breakpoints(bps: &[Breakpoint]) -> Result<Vec<Breakpoint>, ExportError> {
    let mut seen = BTreeSet::new();
    for b in bps {
        if !seen.insert(b.id.as_str()) {
            return Err(ExportError::BadBreakpoint(b.id.clone()));
        }
        number(b.min_width, "a breakpoint's width")?;
    }
    let mut out = bps.to_vec();
    out.sort_by(|a, b| a.min_width.total_cmp(&b.min_width));
    Ok(out)
}

fn document(site: &Site, page: &Page, body: &str) -> String {
    let title = if page.title.is_empty() { &site.name } else { &page.title };
    let mut s = String::new();
    s.push_str("<!doctype html>\n");
    let _ = writeln!(s, "<html lang=\"{}\">", escape_dq(&site.lang));
    s.push_str("<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
    let _ = writeln!(s, "<title>{}</title>", escape_dq(title));
    let _ = writeln!(s, "<link rel=\"stylesheet\" href=\"{STYLESHEET}\">");
    s.push_str("</head>\n<body>\n");
    s.push_str(body);
    s.push_str("</body>\n</html>\n");
    s
}

struct PageOut<'a> {
    page: &'a Page,
    slugs: &'a BTreeSet<String>,
    bps: &'a [Breakpoint],
    css: &'a mut Css,
    html: String,
    mains: usize,
}

impl PageOut<'_> {
    fn element(&mut self, el: &Element, parent: Option<&Element>, depth: usize) -> Result<(), ExportError> {
        if depth > MAX_DEPTH {
            return Err(ExportError::TooDeep(self.page.slug.clone()));
        }
        for id in el.at.keys() {
            if !self.bps.iter().any(|b| &b.id == id) {
                return Err(ExportError::BadBreakpoint(id.clone()));
            }
        }
        let (name, attrs) = self.tag(el)?;
        let class = self.css.rules_for(el, parent, self.bps)?;
        let indent = "  ".repeat(depth.saturating_sub(1));
        let mut open = format!("<{name}");
        if let Some(c) = &class {
            let _ = write!(open, " class=\"{c}\"");
        }
        open.push_str(&attrs);
        open.push('>');
        if name == "img" {
            let _ = writeln!(self.html, "{indent}{open}");
            return Ok(());
        }
        let text = el.text.as_deref().map(escape_dq);
        if el.children.is_empty() {
            let _ = writeln!(self.html, "{indent}{open}{}</{name}>", text.unwrap_or_default());
            return Ok(());
        }
        let _ = writeln!(self.html, "{indent}{open}");
        if let Some(t) = text {
            let _ = writeln!(self.html, "{indent}  {t}");
        }
        for child in &el.children {
            self.element(child, Some(el), depth.saturating_add(1))?;
        }
        let _ = writeln!(self.html, "{indent}</{name}>");
        Ok(())
    }

    /// The element name and its attributes (each with a leading space).
    fn tag(&mut self, el: &Element) -> Result<(String, String), ExportError> {
        let name = match &el.tag {
            Tag::Header => "header",
            Tag::Nav => "nav",
            Tag::Main => {
                self.mains = self.mains.saturating_add(1);
                if self.mains > 1 {
                    return Err(ExportError::SecondMain(self.page.slug.clone()));
                }
                "main"
            }
            Tag::Section => "section",
            Tag::Article => "article",
            Tag::Aside => "aside",
            Tag::Footer => "footer",
            Tag::Div => "div",
            Tag::Heading(level) => return Ok((format!("h{}", level.clamp(&1, &6)), String::new())),
            Tag::P => "p",
            Tag::Ul => "ul",
            Tag::Ol => "ol",
            Tag::Li => "li",
            Tag::A { href } => return Ok(("a".to_owned(), format!(" href=\"{}\"", escape_dq(&self.href(href)?)))),
            Tag::Button => return Ok(("button".to_owned(), " type=\"button\"".to_owned())),
            Tag::Img { src, alt } => {
                let alt = match alt {
                    Alt::Text(t) => escape_dq(t),
                    Alt::Decorative => String::new(),
                };
                return Ok(("img".to_owned(), format!(" src=\"{}\" alt=\"{alt}\"", escape_dq(src))));
            }
            Tag::Figure => "figure",
            Tag::Figcaption => "figcaption",
            Tag::Blockquote => "blockquote",
            Tag::Table => "table",
            Tag::Caption => "caption",
            Tag::Thead => "thead",
            Tag::Tbody => "tbody",
            Tag::Tr => "tr",
            Tag::Th { scope } => {
                let scope = match scope {
                    Scope::Col => "col",
                    Scope::Row => "row",
                };
                return Ok(("th".to_owned(), format!(" scope=\"{scope}\"")));
            }
            Tag::Td => "td",
        };
        Ok((name.to_owned(), String::new()))
    }

    fn href(&self, href: &Href) -> Result<String, ExportError> {
        match href {
            Href::Page(slug) => {
                if self.slugs.contains(slug) {
                    Ok(format!("{slug}.html"))
                } else {
                    Err(ExportError::MissingPage { from: self.page.slug.clone(), to: slug.clone() })
                }
            }
            Href::Url(u) => {
                if runs_code(u) {
                    Err(ExportError::UnsafeHref(u.clone()))
                } else {
                    Ok(u.clone())
                }
            }
        }
    }
}

/// CSS declarations in a fixed order: `(property, value)`.
type Decls = Vec<(&'static str, String)>;

/// The stylesheet as it's built: base rules, then each breakpoint's rules.
#[derive(Default)]
struct Css {
    names: BTreeSet<String>,
    /// Class by name stem and rules, for elements that can share one.
    shared: BTreeMap<String, String>,
    base: String,
    at: BTreeMap<String, String>,
}

impl Css {
    /// Writes the element's rules and returns its class, or `None` when it needs no rules.
    fn rules_for(&mut self, el: &Element, parent: Option<&Element>, bps: &[Breakpoint]) -> Result<Option<String>, ExportError> {
        let base = decls(&el.layout, el.width, el.height, parent.map(|p| &p.layout))?;
        let mut base_all = base.clone();
        base_all.extend(style_decls(el)?);
        let mut prev = base;
        let mut steps: Vec<(&str, Decls)> = Vec::new();
        for (k, bp) in bps.iter().enumerate() {
            let upto = &bps[..=k];
            let layout = effective_layout(el, upto);
            let width = effective_width(el, upto);
            let parent_layout = parent.map(|p| effective_layout(p, upto));
            let now = decls(layout, width, el.height, parent_layout)?;
            let change = diff(&prev, &now);
            if !change.is_empty() {
                steps.push((bp.id.as_str(), change));
            }
            prev = now;
        }
        if base_all.is_empty() && steps.is_empty() {
            return Ok(None);
        }
        // Elements with the same name and the same rules share one class (two cards, a header
        // repeated on every page), so the stylesheet says each thing once.
        let stem = class_stem(el);
        let key = format!("{stem}\n{base_all:?}\n{steps:?}");
        if let Some(class) = self.shared.get(&key) {
            return Ok(Some(class.clone()));
        }
        let class = self.unique(&stem);
        self.shared.insert(key, class.clone());
        if !base_all.is_empty() {
            rule(&mut self.base, &class, &base_all, "");
        }
        for (id, d) in steps {
            rule(self.at.entry(id.to_owned()).or_default(), &class, &d, "  ");
        }
        Ok(Some(class))
    }

    /// `stem`, or `stem-2`, `stem-3`… if it's taken by a class with other rules.
    fn unique(&mut self, stem: &str) -> String {
        let mut name = stem.to_owned();
        let mut n: u32 = 2;
        while self.names.contains(&name) {
            name = format!("{stem}-{n}");
            n = n.saturating_add(1);
        }
        self.names.insert(name.clone());
        name
    }

    fn finish(self, bps: &[Breakpoint]) -> String {
        let mut s = String::new();
        s.push_str("*, *::before, *::after {\n  box-sizing: border-box;\n}\n\nimg {\n  max-width: 100%;\n  height: auto;\n}\n");
        // The reset: browsers' own margins, list indent, body font and heading sizes would fight the
        // designer's gaps and padding, and the preview lays out the same values (`webcraft_style`).
        let _ = write!(s, "\nbody, h1, h2, h3, h4, h5, h6, p, ul, ol, figure, blockquote {{\n  margin: 0;\n}}\n");
        let _ = write!(s, "\nul, ol {{\n  padding-left: {}px;\n}}\n", fmt_num(LIST_INDENT));
        let _ = write!(s, "\nbody {{\n  font-family: system-ui, sans-serif;\n  line-height: {};\n}}\n", fmt_num(LINE_HEIGHT));
        for level in 1..=6u8 {
            let _ = write!(s, "\nh{level} {{\n  font-size: {}rem;\n}}\n", fmt_num(default_font_size(&Tag::Heading(level)) / 16.0));
        }
        // Links take the text colour of what they're in and keep their underline, so a link on a
        // coloured background is as readable as the text around it (the browser's own link blue
        // was 1.55:1 on a dark header) and is still told apart without colour.
        s.push_str("\na {\n  color: inherit;\n}\n");
        if !self.base.is_empty() {
            s.push('\n');
            s.push_str(&self.base);
        }
        for bp in bps {
            if let Some(rules) = self.at.get(&bp.id) {
                let _ = write!(s, "\n@media (min-width: {}px) {{\n{rules}}}\n", fmt_num(bp.min_width));
            }
        }
        s
    }
}

/// A class name from the layer name: lowercase ASCII words joined by `-`, or the element's kind
/// when the name gives nothing usable.
fn class_stem(el: &Element) -> String {
    let mut stem = String::new();
    for c in el.name.chars() {
        if c.is_ascii_alphanumeric() {
            stem.push(c.to_ascii_lowercase());
        } else if !stem.ends_with('-') && !stem.is_empty() {
            stem.push('-');
        }
    }
    let stem = stem.trim_end_matches('-');
    if stem.is_empty() {
        tag_word(&el.tag).to_owned()
    } else if stem.starts_with(|c: char| c.is_ascii_digit()) {
        format!("{}-{stem}", tag_word(&el.tag))
    } else {
        stem.to_owned()
    }
}

fn tag_word(tag: &Tag) -> &'static str {
    match tag {
        Tag::Header => "header",
        Tag::Nav => "nav",
        Tag::Main => "main",
        Tag::Section => "section",
        Tag::Article => "article",
        Tag::Aside => "aside",
        Tag::Footer => "footer",
        Tag::Div => "box",
        Tag::Heading(_) => "heading",
        Tag::P => "text",
        Tag::Ul | Tag::Ol => "list",
        Tag::Li => "item",
        Tag::A { .. } => "link",
        Tag::Button => "button",
        Tag::Img { .. } => "image",
        Tag::Figure => "figure",
        Tag::Figcaption => "caption",
        Tag::Blockquote => "quote",
        Tag::Table => "table",
        Tag::Caption => "caption",
        Tag::Thead => "table-head",
        Tag::Tbody => "table-body",
        Tag::Tr => "row",
        Tag::Th { .. } => "heading-cell",
        Tag::Td => "cell",
    }
}

fn rule(out: &mut String, class: &str, d: &Decls, indent: &str) {
    if !out.is_empty() {
        out.push('\n');
    }
    let _ = writeln!(out, "{indent}.{class} {{");
    for (p, v) in d {
        let _ = writeln!(out, "{indent}  {p}: {v};");
    }
    let _ = writeln!(out, "{indent}}}");
}

/// What changed from `prev` to `now`: new or changed values, and the initial value for what's gone.
fn diff(prev: &Decls, now: &Decls) -> Decls {
    let mut out: Decls = now.iter().filter(|d| !prev.contains(d)).cloned().collect();
    for (p, _) in prev {
        if !now.iter().any(|(q, _)| q == p) {
            out.push((p, initial(p).to_owned()));
        }
    }
    out
}

/// The value a property has when nothing sets it, for undoing a value from a narrower width.
fn initial(prop: &str) -> &'static str {
    match prop {
        "flex-direction" => "row",
        "flex-wrap" => "nowrap",
        "justify-content" | "align-items" | "gap" => "normal",
        "padding" => "0",
        "grid-template-columns" | "max-width" | "max-height" => "none",
        "width" | "height" => "auto",
        "flex" => "0 1 auto",
        // `display` and anything else: back to what the browser gives the element.
        _ => "revert",
    }
}

/// Layout and size declarations for an element inside a parent with `parent` layout.
fn decls(layout: &Layout, width: Length, height: Length, parent: Option<&Layout>) -> Result<Decls, ExportError> {
    Ok(css(&resolve(layout, width, height, parent)?))
}

/// The CSS for a resolved layout and size, in the order the stylesheet has always used.
fn css(r: &Resolved) -> Decls {
    let mut d: Decls = Vec::new();
    match &r.display {
        Display::Block => {}
        Display::Flex { direction, wrap, justify, align, gap } => {
            d.push(("display", "flex".to_owned()));
            if *direction == Direction::Column {
                d.push(("flex-direction", "column".to_owned()));
            }
            if *wrap {
                d.push(("flex-wrap", "wrap".to_owned()));
            }
            if let Some(j) = justify {
                d.push(("justify-content", align_value(*j).to_owned()));
            }
            if let Some(a) = align {
                d.push(("align-items", align_value(*a).to_owned()));
            }
            gap_decl(&mut d, *gap);
        }
        Display::Grid { columns, gap } => {
            d.push(("display", "grid".to_owned()));
            if !columns.is_empty() {
                let cols: Vec<String> = columns
                    .iter()
                    .map(|t| match t {
                        Track::Fr(f) => format!("minmax(0, {}fr)", fmt_num(*f)),
                        Track::Px(p) => format!("{}px", fmt_num(*p)),
                        Track::Auto => "auto".to_owned(),
                    })
                    .collect();
                d.push(("grid-template-columns", cols.join(" ")));
            }
            gap_decl(&mut d, *gap);
        }
    }
    padding_decl(&mut d, r.padding);
    size_decl(&mut d, r.width, "width", "max-width");
    size_decl(&mut d, r.height, "height", "max-height");
    d
}

/// The CSS value for an alignment. Start and stretch never reach a justify value (`resolve` leaves
/// them out), so their words are only here to keep the match whole.
fn align_value(a: Align) -> &'static str {
    match a {
        Align::Start => "flex-start",
        Align::Center => "center",
        Align::End => "flex-end",
        Align::Stretch => "stretch",
        Align::SpaceBetween => "space-between",
    }
}

fn size_decl(d: &mut Decls, s: Size, prop: &'static str, max: &'static str) {
    match s {
        Size::Auto => {}
        Size::Grow => d.push(("flex", "1 1 0".to_owned())),
        Size::Full => d.push((prop, "100%".to_owned())),
        Size::Px(p) => d.push((prop, format!("{}px", fmt_num(p)))),
        Size::Max(p) => d.push((max, format!("{}px", fmt_num(p)))),
    }
}

fn gap_decl(d: &mut Decls, g: f64) {
    if fmt_num(g) != "0" {
        d.push(("gap", format!("{}px", fmt_num(g))));
    }
}

fn padding_decl(d: &mut Decls, p: [f64; 4]) {
    let [t, r, b, l] = p;
    if p.iter().all(|v| *v == 0.0) {
        return;
    }
    let px = |v: f64| if v == 0.0 { "0".to_owned() } else { format!("{}px", fmt_num(v)) };
    let value = if t == b && r == l && t == r {
        px(t)
    } else if t == b && r == l {
        format!("{} {}", px(t), px(r))
    } else {
        format!("{} {} {} {}", px(t), px(r), px(b), px(l))
    };
    d.push(("padding", value));
}

fn style_decls(el: &Element) -> Result<Decls, ExportError> {
    let mut d: Decls = Vec::new();
    if let Some(c) = &el.style.background {
        d.push(("background-color", css_value(c)));
    }
    if let Some(c) = &el.style.color {
        d.push(("color", css_value(c)));
    }
    if let Some(f) = el.style.font_size {
        number(f, "a font size")?;
        d.push(("font-size", format!("{}rem", fmt_num((f / 16.0 * 10_000.0).round() / 10_000.0))));
    }
    Ok(d)
}

/// A designer-entered value, kept to characters that can't end the declaration or the rule.
fn css_value(v: &str) -> String {
    v.chars().filter(|c| !matches!(c, ';' | '{' | '}' | '<' | '>' | '\\') && !c.is_control()).collect::<String>().trim().to_owned()
}

/// `16` for 16.0, `1.5` for 1.5.
fn fmt_num(v: f64) -> String {
    let s = format!("{v}");
    if s == "-0" { "0".to_owned() } else { s }
}
