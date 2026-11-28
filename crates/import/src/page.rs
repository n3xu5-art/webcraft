//! One page: its elements, then their layout, sizes and styles at each width.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use webcraft_export::{LAYOUT_PROPERTIES, read_decls, read_font_size, runs_code};
use webcraft_htmlread::css::{At, Decl, Declared, Sheet};
use webcraft_htmlread::{Element as HtmlEl, Node as HtmlNode, Tree};
use webcraft_model::{Alt, Colour, Element, Href, IslandSyntax, Layout, Length, Overrides, Page, Paint, Scope, Style, Tag, Theme};
use webcraft_style::{Display, Resolved, Size, unresolve};

use crate::report::Report;
use crate::sheet::TOKEN_MARK;
use crate::tailwind::{Utilities, merge};

/// The name of the element that stands for a piece of code in a tree made from JSX: a name the HTML reader
/// can never produce. Its `index` attribute is the place of its source in [`Cx::islands`].
pub(crate) const ISLAND_TAG: &str = "#island";

/// The attribute that names an element in a tree made from JSX, as a class names one in HTML: a name HTML can
/// never give an attribute. It holds a class-like name (`site-header`), used when the element has no class
/// that names it: the name of the component the element came from.
pub(crate) const NAME_ATTR: &str = "#name";

/// A piece of code a tree made from JSX holds, kept as it was written.
pub(crate) struct Island {
    pub(crate) syntax: IslandSyntax,
    pub(crate) source: String,
    /// It stood for content of its parent (an expression among the children), not for an element.
    pub(crate) expr: bool,
}

pub(crate) struct Cx<'a> {
    pub(crate) sheet: &'a Sheet,
    pub(crate) widths: &'a [f64],
    pub(crate) tokens: BTreeSet<String>,
    pub(crate) slugs: &'a BTreeSet<String>,
    /// The theme, from the first page that has a body.
    pub(crate) theme: Option<Theme>,
    /// What Tailwind's classes mean, read before the stylesheet's own rules.
    pub(crate) utilities: &'a Utilities,
    /// The code of the trees that hold [`ISLAND_TAG`] elements; empty for trees of HTML.
    pub(crate) islands: &'a [Island],
}

pub(crate) struct PageRead {
    pub(crate) page: Page,
    pub(crate) lang: Option<String>,
}

/// An element the page keeps.
struct Kept<'a> {
    el: &'a HtmlEl,
    tag: Tag,
    parent: Option<usize>,
    path: Vec<usize>,
    /// Its place among all the tree's elements (the cascade's index).
    pre: usize,
    text: String,
    kids: usize,
    name: String,
}

struct Frame<'a> {
    iter: std::slice::Iter<'a, HtmlNode>,
    parent: Option<usize>,
    skip: bool,
}

const INLINE: &[&str] = &[
    "abbr", "b", "bdi", "bdo", "br", "cite", "code", "data", "dfn", "em", "i", "kbd", "mark", "q", "s", "samp", "small", "span", "strong", "sub",
    "sup", "time", "u", "var", "wbr",
];

/// `site-header` is "Site header"; the `-2` export adds to a taken class is dropped.
fn layer_name(class: &str) -> String {
    let stem = match class.rsplit_once('-') {
        Some((head, tail)) if !head.is_empty() && !tail.is_empty() && tail.bytes().all(|b| b.is_ascii_digit()) && tail != "0" && tail != "1" => head,
        _ => class,
    };
    let mut out = String::new();
    for (i, c) in stem.chars().enumerate() {
        let c = if c == '-' || c == '_' { ' ' } else { c };
        if i == 0 { out.extend(c.to_uppercase()) } else { out.push(c) }
    }
    out
}

fn first_class(el: &HtmlEl) -> Option<&str> {
    el.attr("class").and_then(|c| c.split_ascii_whitespace().next())
}

/// The first class that names the element, not styles it: the first that isn't one of Tailwind's.
fn naming_class<'e>(el: &'e HtmlEl, utilities: &Utilities) -> Option<&'e str> {
    el.attr("class").and_then(|c| crate::tailwind::classes(c).find(|class| !utilities.is_utility(class)))
}

fn collapse(text: &str) -> Option<String> {
    let words: Vec<&str> = text.split(|c: char| c.is_ascii_whitespace()).filter(|w| !w.is_empty()).collect();
    if words.is_empty() { None } else { Some(words.join(" ")) }
}

fn excerpt(text: &str) -> String {
    let t = collapse(text).unwrap_or_default();
    if t.chars().count() > 30 { format!("{}…", t.chars().take(30).collect::<String>()) } else { t }
}

fn describe(k: &Kept<'_>) -> String {
    if k.name.is_empty() { format!("the `{}`", k.el.name) } else { format!("{:?}", k.name) }
}

fn tag_of(name: &str) -> Option<Tag> {
    Some(match name {
        "header" => Tag::Header,
        "nav" => Tag::Nav,
        "section" => Tag::Section,
        "article" => Tag::Article,
        "aside" => Tag::Aside,
        "footer" => Tag::Footer,
        "div" => Tag::Div,
        "h1" => Tag::Heading(1),
        "h2" => Tag::Heading(2),
        "h3" => Tag::Heading(3),
        "h4" => Tag::Heading(4),
        "h5" => Tag::Heading(5),
        "h6" => Tag::Heading(6),
        "p" => Tag::P,
        "ul" => Tag::Ul,
        "ol" => Tag::Ol,
        "li" => Tag::Li,
        "button" => Tag::Button,
        "figure" => Tag::Figure,
        "figcaption" => Tag::Figcaption,
        "blockquote" => Tag::Blockquote,
        "table" => Tag::Table,
        "caption" => Tag::Caption,
        "thead" => Tag::Thead,
        "tbody" => Tag::Tbody,
        "tr" => Tag::Tr,
        "td" => Tag::Td,
        _ => return None,
    })
}

/// What an element becomes: a tag, or the reason it is left out (its children stay in its place).
enum Mapped {
    Tag(Tag),
    Unwrap(String),
}

struct Notes {
    /// What to say about the element's attributes and links, once it is kept.
    items: Vec<(String, String)>,
}

fn map_element(el: &HtmlEl, cx: &Cx<'_>, main_seen: &mut bool, notes: &mut Notes) -> Mapped {
    let mut note = |what: String, why: &str| notes.items.push((what, why.to_owned()));
    let name = el.name.as_str();
    if name == ISLAND_TAG {
        let island = el.attr("index").and_then(|i| i.parse::<usize>().ok()).and_then(|i| cx.islands.get(i));
        return match island {
            Some(i) => {
                let what = format!("the {} code {:?}", i.syntax.name(), excerpt(&i.source));
                note(what, "kept as code: WebCraft can't draw it, so it is kept as it was written and written back by a target of its language");
                Mapped::Tag(Tag::Island { syntax: i.syntax, source: i.source.clone() })
            }
            None => Mapped::Unwrap("a piece of code that is not in the table".to_owned()),
        };
    }
    if let Some(tag) = tag_of(name) {
        return Mapped::Tag(tag);
    }
    match name {
        "main" => {
            if *main_seen {
                Mapped::Unwrap("a page has one main element".to_owned())
            } else {
                *main_seen = true;
                Mapped::Tag(Tag::Main)
            }
        }
        "a" => match el.attr("href") {
            None => Mapped::Unwrap("a link needs a target (`href`)".to_owned()),
            Some(h) if runs_code(h) => Mapped::Unwrap("a link that would run script is refused".to_owned()),
            Some(h) => {
                let page = h.strip_suffix(".html").filter(|s| cx.slugs.contains(*s));
                if let Some(slug) = page {
                    return Mapped::Tag(Tag::A { href: Href::Page(slug.to_owned()) });
                }
                if h.ends_with(".html") && !h.contains(':') && !h.starts_with('/') && !h.starts_with('#') && !h.contains("//") {
                    note(format!("the link to {h:?}"), "no file of that name was read; it is kept as an address");
                }
                Mapped::Tag(Tag::A { href: Href::Url(h.to_owned()) })
            }
        },
        "img" => {
            let src = match el.attr("src") {
                Some(s) => s.to_owned(),
                None => {
                    note("the image's source".to_owned(), "the image has no `src`");
                    String::new()
                }
            };
            let alt = match el.attr("alt") {
                Some("") => Alt::Decorative,
                Some(t) => Alt::Text(t.to_owned()),
                None => {
                    note("the image's text alternative".to_owned(), "the image has no `alt`; it is kept as decorative");
                    Alt::Decorative
                }
            };
            Mapped::Tag(Tag::Img { src, alt })
        }
        "th" => {
            let scope = match el.attr("scope") {
                Some("col") => Scope::Col,
                Some("row") => Scope::Row,
                other => {
                    let what = other.map_or("the header cell's scope".to_owned(), |o| format!("the scope {o:?}"));
                    note(what, "a header cell is `col` or `row`; it is kept as `col`");
                    Scope::Col
                }
            };
            Mapped::Tag(Tag::Th { scope })
        }
        n if INLINE.contains(&n) => Mapped::Unwrap("inline elements aren't in the model yet".to_owned()),
        n => Mapped::Unwrap(format!("WebCraft has no `{n}` element")),
    }
}

/// The attributes export writes on an element of this tag, besides `class`.
fn written_attrs(tag: &Tag) -> &'static [&'static str] {
    match tag {
        Tag::A { .. } => &["href"],
        Tag::Button => &["type"],
        Tag::Img { .. } => &["src", "alt"],
        Tag::Th { .. } => &["scope"],
        _ => &[],
    }
}

fn strip_style(tree: &mut Tree) {
    let mut stack: Vec<&mut Vec<HtmlNode>> = vec![&mut tree.children];
    while let Some(list) = stack.pop() {
        for node in list.iter_mut() {
            if let HtmlNode::Element(e) = node {
                e.attrs.retain(|(n, _)| n != "style");
                stack.push(&mut e.children);
            }
        }
    }
}

fn read_paint(value: &str, tokens: &BTreeSet<String>) -> Result<Paint, String> {
    if let Some(id) = value.strip_prefix(TOKEN_MARK).and_then(|r| r.strip_suffix(')')) {
        return if tokens.contains(id) { Ok(Paint::Token(id.to_owned())) } else { Err(format!("`{id}` isn't a colour of the site")) };
    }
    Colour::parse(value).map(Paint::Colour).map_err(|e| e.to_string())
}

/// An element's layout, width and height from its declarations and its parent's layout at that width.
struct Reader<'r, 'a> {
    report: &'r mut Report,
    page: &'a str,
    k: &'a Kept<'a>,
}

impl Reader<'_, '_> {
    fn once(&mut self, key: String, what: String, why: String) {
        let sig = format!("{}.{}.{key}", self.k.el.name, first_class(self.k.el).unwrap_or(""));
        self.report.add_once(self.page, sig, &self.k.path, what, why);
    }

    fn layout(&mut self, decls: &[Decl], parent: Option<&Layout>) -> (Layout, Length, Length) {
        let mut pairs: Vec<(&str, &str)> =
            decls.iter().filter(|d| LAYOUT_PROPERTIES.contains(&d.name.as_str())).map(|d| (d.name.as_str(), d.value.as_str())).collect();
        let resolved = loop {
            match read_decls(&pairs, parent) {
                Ok(r) => break r,
                Err(errs) => {
                    let mut dropped = Vec::new();
                    for e in &errs {
                        let (prop, why) = e.split_once(": ").unwrap_or((e.as_str(), ""));
                        let value = pairs.iter().find(|(n, _)| *n == prop).map_or("", |(_, v)| *v);
                        let what = format!("`{prop}: {value}` on {}", describe(self.k));
                        self.once(format!("{prop}:{value}"), what, why.to_owned());
                        dropped.push(prop.to_owned());
                    }
                    let before = pairs.len();
                    pairs.retain(|(n, _)| !dropped.iter().any(|d| d == n));
                    if pairs.len() == before {
                        break Resolved { display: Display::Block, padding: [0.0; 4], width: Size::Auto, height: Size::Auto };
                    }
                }
            }
        };
        if let Ok(all) = unresolve(&resolved, parent) {
            return all;
        }
        // Something is a place `resolve` never makes: keep what is, and name what isn't.
        let part = |display: Display, padding: [f64; 4], width: Size, height: Size| unresolve(&Resolved { display, padding, width, height }, parent);
        let layout = match part(resolved.display.clone(), resolved.padding, Size::Auto, Size::Auto) {
            Ok((l, _, _)) => l,
            Err(why) => {
                self.once(format!("layout:{why}"), format!("the layout of {}", describe(self.k)), why);
                Layout::Flow
            }
        };
        let width = match part(Display::Block, [0.0; 4], resolved.width, Size::Auto) {
            Ok((_, w, _)) => w,
            Err(why) => {
                self.once(format!("width:{why}"), format!("the width of {}", describe(self.k)), why);
                Length::Auto
            }
        };
        let height = match part(Display::Block, [0.0; 4], Size::Auto, resolved.height) {
            Ok((_, _, h)) => h,
            Err(why) => {
                self.once(format!("height:{why}"), format!("the height of {}", describe(self.k)), why);
                Length::Auto
            }
        };
        (layout, width, height)
    }
}

fn is_layout(name: &str) -> bool {
    LAYOUT_PROPERTIES.contains(&name)
}

pub(crate) fn read(cx: &mut Cx<'_>, report: &mut Report, slug: &str, file: &str, tree: &Tree) -> PageRead {
    if tree.truncated {
        report.add(
            file,
            &[],
            "the end of the page".to_owned(),
            "the page is over the reader's limits (depth or size), so the rest wasn't read".to_owned(),
        );
    }

    // Pass 1: the elements the page keeps, and what is said about the rest.
    let mut nodes: Vec<Kept<'_>> = Vec::new();
    let mut counter = 0usize;
    let (mut title, mut lang, mut body_pre) = (None::<String>, None::<String>, None::<usize>);
    let mut html_pre = None;
    let (mut main_seen, mut root_kids) = (false, 0usize);
    let mut stack = vec![Frame { iter: tree.children.iter(), parent: None, skip: false }];
    while let Some(frame) = stack.last_mut() {
        let Some(node) = frame.iter.next() else {
            stack.pop();
            continue;
        };
        let (parent, skip) = (frame.parent, frame.skip);
        let parent_path: Vec<usize> = parent.and_then(|p| nodes.get(p)).map(|p| p.path.clone()).unwrap_or_default();
        let el = match node {
            HtmlNode::Text(t) => {
                if !skip {
                    match parent.and_then(|p| nodes.get_mut(p)) {
                        Some(p) if p.kids == 0 => p.text.push_str(t),
                        Some(p) => {
                            if collapse(t).is_some() {
                                let what = format!("the text {:?} after a child of {}", excerpt(t), describe(p));
                                let path = p.path.clone();
                                report.add(
                                    file,
                                    &path,
                                    what,
                                    "an element's text comes before its children; text after or between them isn't in the model yet".to_owned(),
                                );
                            }
                        }
                        None => {
                            if collapse(t).is_some() {
                                report.add(
                                    file,
                                    &[],
                                    format!("the text {:?} outside any element", excerpt(t)),
                                    "the page's text belongs in elements".to_owned(),
                                );
                            }
                        }
                    }
                }
                continue;
            }
            HtmlNode::Element(el) => el,
        };
        let pre = counter;
        counter = counter.saturating_add(1);
        match el.name.as_str() {
            "html" => {
                html_pre.get_or_insert(pre);
                if lang.is_none() {
                    lang = el.attr("lang").map(str::to_owned);
                }
                stack.push(Frame { iter: el.children.iter(), parent, skip });
                continue;
            }
            "body" => {
                body_pre.get_or_insert(pre);
                stack.push(Frame { iter: el.children.iter(), parent, skip });
                continue;
            }
            "head" => {
                stack.push(Frame { iter: el.children.iter(), parent, skip: true });
                continue;
            }
            "title" => {
                if title.is_none() {
                    let text: String = el.children.iter().filter_map(|n| if let HtmlNode::Text(t) = n { Some(t.as_str()) } else { None }).collect();
                    title = Some(collapse(&text).unwrap_or_default());
                }
                stack.push(Frame { iter: el.children.iter(), parent, skip: true });
                continue;
            }
            "style" => {
                if el.children.iter().any(|n| matches!(n, HtmlNode::Text(t) if collapse(t).is_some())) {
                    report.add(file, &parent_path, "a `style` element".to_owned(), "only the stylesheet that was given is read".to_owned());
                }
                stack.push(Frame { iter: el.children.iter(), parent, skip: true });
                continue;
            }
            "link" => {
                let sheet = el.attr("rel").is_some_and(|r| r.split_ascii_whitespace().any(|t| t.eq_ignore_ascii_case("stylesheet")));
                if sheet && el.attr("href").is_some_and(|h| h != webcraft_export::STYLESHEET) {
                    report.add(
                        file,
                        &parent_path,
                        "a link to another stylesheet".to_owned(),
                        "only the stylesheet that was given is read".to_owned(),
                    );
                }
                continue;
            }
            "meta" | "base" | "script" | "noscript" | "template" => {
                stack.push(Frame { iter: el.children.iter(), parent, skip: true });
                continue;
            }
            _ => {}
        }
        if skip {
            stack.push(Frame { iter: el.children.iter(), parent, skip: true });
            continue;
        }
        let mut notes = Notes { items: Vec::new() };
        match map_element(el, cx, &mut main_seen, &mut notes) {
            Mapped::Unwrap(why) => {
                let what = match parent.and_then(|p| nodes.get(p)) {
                    Some(p) => format!("the `{}` inside {}", el.name, describe(p)),
                    None => format!("the `{}` in the page body", el.name),
                };
                report.add(file, &parent_path, what, why);
                stack.push(Frame { iter: el.children.iter(), parent, skip: false });
            }
            Mapped::Tag(tag) => {
                let index = match parent.and_then(|p| nodes.get_mut(p)) {
                    Some(p) => {
                        let i = p.kids;
                        p.kids = p.kids.saturating_add(1);
                        i
                    }
                    None => {
                        let i = root_kids;
                        root_kids = root_kids.saturating_add(1);
                        i
                    }
                };
                let mut path = parent_path;
                path.push(index);
                let name = naming_class(el, cx.utilities).or_else(|| el.attr(NAME_ATTR)).map(layer_name).unwrap_or_default();
                let kept = Kept { el, tag, parent, path, pre, text: String::new(), kids: 0, name };
                for (what, why) in notes.items {
                    report.add(file, &kept.path, what, why);
                }
                let allowed = written_attrs(&kept.tag);
                let held = if matches!(kept.tag, Tag::Island { .. }) { &[][..] } else { el.attrs.as_slice() };
                for (n, v) in held {
                    let fine = n == "class" || n == NAME_ATTR || allowed.contains(&n.as_str()) && !(n == "type" && v != "button");
                    if n == "style" {
                        report.add(
                            file,
                            &kept.path,
                            format!("the `style` attribute of {}", describe(&kept)),
                            "inline styles aren't in the model yet".to_owned(),
                        );
                    } else if !fine {
                        report.add(
                            file,
                            &kept.path,
                            format!("the `{n}` attribute of {}", describe(&kept)),
                            "the model doesn't hold this attribute".to_owned(),
                        );
                    }
                }
                nodes.push(kept);
                let id = nodes.len().saturating_sub(1);
                stack.push(Frame { iter: el.children.iter(), parent: Some(id), skip: false });
            }
        }
    }

    // Pass 2: the cascade at the base width and at each breakpoint, without inline styles.
    let mut clean = tree.clone();
    strip_style(&mut clean);
    let mut by_pre: HashMap<usize, usize> = HashMap::new();
    for (i, n) in nodes.iter().enumerate() {
        by_pre.insert(n.pre, i);
    }
    let mut widths: Vec<f64> = vec![0.0];
    widths.extend_from_slice(cx.widths);
    let mut declared: Vec<Vec<Declared>> = Vec::with_capacity(widths.len());
    let mut seen_unresolved = BTreeSet::new();
    for w in &widths {
        let (d, unresolved) = cx.sheet.cascade(&clean, At { width: *w, dark: false });
        for u in unresolved {
            if seen_unresolved.insert((u.element, u.property.clone(), u.reason.clone())) {
                let path = by_pre.get(&u.element).and_then(|i| nodes.get(*i)).map(|k| k.path.clone()).unwrap_or_default();
                let what = if u.property.is_empty() { "the rest of the page's styles".to_owned() } else { format!("the property `{}`", u.property) };
                report.add(file, &path, what, u.reason);
            }
        }
        declared.push(d);
    }
    let no_decls: Vec<Decl> = Vec::new();
    let decls_of =
        |wi: usize, pre: usize| -> &[Decl] { declared.get(wi).and_then(|d| d.get(pre)).map_or(no_decls.as_slice(), |d| d.decls.as_slice()) };

    // The page's own colours, from the body; the `html` and `body` rules' other properties aren't kept.
    for (what, pre, is_body) in [("the `html` element", html_pre, false), ("the page body", body_pre, true)] {
        let Some(pre) = pre else { continue };
        for d in decls_of(0, pre) {
            let theme = is_body && matches!(d.name.as_str(), "background-color" | "color");
            if d.name.starts_with("--") || (!is_body && d.name == "color-scheme") || theme {
                continue;
            }
            report.add_once(
                file,
                format!("{what}{}{}", d.name, d.value),
                &[],
                format!("`{}: {}` on {what}", d.name, d.value),
                "WebCraft doesn't hold this property yet".to_owned(),
            );
        }
    }
    if cx.theme.is_none()
        && let Some(pre) = body_pre
    {
        let mut theme = Theme::default();
        for d in decls_of(0, pre) {
            let slot = match d.name.as_str() {
                "background-color" => &mut theme.page,
                "color" => &mut theme.text,
                _ => continue,
            };
            match read_paint(&d.value, &cx.tokens) {
                Ok(p) => *slot = p,
                Err(why) => {
                    report.add_once(file, format!("theme {} {}", d.name, d.value), &[], format!("`{}: {}` on the page body", d.name, d.value), why)
                }
            }
        }
        cx.theme = Some(theme);
    }

    // Pass 3: each kept element's layout, size and style, parents first.
    let count = nodes.len();
    let mut layouts: Vec<Vec<Layout>> = Vec::with_capacity(count);
    let mut elements: Vec<Option<Element>> = Vec::with_capacity(count);
    for id in 0..count {
        let Some(k) = nodes.get(id) else { break };
        // The element's declarations at each width: its Tailwind classes first, then the stylesheet's.
        let attr = k.el.attr("class").unwrap_or_default();
        for (class, why) in cx.utilities.unknown(attr) {
            report.add_once(
                file,
                format!("class {class}"),
                &k.path,
                format!("the class `{class}` of {}", describe(k)),
                format!("{why}; it was left out"),
            );
        }
        let decls: Vec<Cow<'_, [Decl]>> = widths
            .iter()
            .enumerate()
            .map(|(wi, w)| merge(if attr.is_empty() { Vec::new() } else { cx.utilities.at(attr, *w) }, decls_of(wi, k.pre)))
            .collect();
        let no_merged: &[Decl] = &[];
        let merged = |wi: usize| -> &[Decl] { decls.get(wi).map_or(no_merged, |d| d.as_ref()) };
        let mut per: Vec<(Layout, Length, Length)> = Vec::with_capacity(widths.len());
        for wi in 0..widths.len() {
            let parent_layout = k.parent.and_then(|p| layouts.get(p)).and_then(|l| l.get(wi));
            let mut reader = Reader { report, page: file, k };
            per.push(reader.layout(merged(wi), parent_layout));
        }
        let (base_layout, base_width, base_height) = per.first().cloned().unwrap_or((Layout::Flow, Length::Auto, Length::Auto));
        let mut style = Style::default();
        for d in merged(0) {
            if is_layout(&d.name) || d.name.starts_with("--") {
                continue;
            }
            let outcome = match d.name.as_str() {
                "background-color" => read_paint(&d.value, &cx.tokens).map(|p| style.background = Some(p)),
                "color" => read_paint(&d.value, &cx.tokens).map(|p| style.color = Some(p)),
                "font-size" => read_font_size(&d.value).map(|px| style.font_size = Some(px)),
                _ => Err("WebCraft doesn't hold this property yet".to_owned()),
            };
            if let Err(why) = outcome {
                let sig = format!("{}.{}.{}:{}", k.el.name, first_class(k.el).unwrap_or(""), d.name, d.value);
                report.add_once(file, sig, &k.path, format!("`{}: {}` on {}", d.name, d.value, describe(k)), why);
            }
        }
        let mut at = BTreeMap::new();
        for wi in 1..widths.len() {
            let (Some(now), Some(below), Some(w)) = (per.get(wi), per.get(wi - 1), widths.get(wi)) else { continue };
            let mut o = Overrides::default();
            if now.0 != below.0 {
                o.layout = Some(now.0.clone());
            }
            if now.1 != below.1 {
                o.width = Some(now.1);
            }
            if o != Overrides::default() {
                at.insert(crate::breakpoint_id(*w), o);
            }
            let mut other = |what: String| {
                let sig = format!("{}.{}.{what}.{w}", k.el.name, first_class(k.el).unwrap_or(""));
                report.add_once(
                    file,
                    sig,
                    &k.path,
                    format!("{what} of {} from {w}px up", describe(k)),
                    "breakpoints only change layout and width".to_owned(),
                );
            };
            if now.2 != below.2 {
                other("the height".to_owned());
            }
            let (a, b) = (merged(wi), merged(wi - 1));
            for d in a.iter().filter(|d| !is_layout(&d.name) && !d.name.starts_with("--")) {
                if b.iter().find(|x| x.name == d.name).is_none_or(|x| x.value != d.value) {
                    other(format!("`{}`", d.name));
                }
            }
        }
        layouts.push(per.into_iter().map(|p| p.0).collect());
        let text = collapse(&k.text);
        elements.push(Some(Element {
            tag: k.tag.clone(),
            name: k.name.clone(),
            text: if matches!(k.tag, Tag::Img { .. }) { None } else { text },
            layout: base_layout,
            width: base_width,
            height: base_height,
            style,
            at,
            children: Vec::new(),
            drawn: None,
            review: None,
            role: Default::default(),
        }));
    }

    // Pass 4: the tree, children into parents from the last element back, so nothing recurses.
    let mut kids: Vec<Vec<Element>> = (0..count).map(|_| Vec::new()).collect();
    let mut roots: Vec<Element> = Vec::new();
    for id in (0..count).rev() {
        let Some(mut el) = elements.get_mut(id).and_then(Option::take) else { continue };
        if let Some(mut own) = kids.get_mut(id).map(std::mem::take) {
            own.reverse();
            el.children = own;
        }
        match nodes.get(id).and_then(|k| k.parent).and_then(|p| kids.get_mut(p)) {
            Some(list) => list.push(el),
            None => roots.push(el),
        }
    }
    roots.reverse();
    // Pass 5: every element where it may be (`content.rs`).
    let roots = crate::content::enforce(file, roots, report);
    PageRead { page: Page { slug: slug.to_owned(), title: title.unwrap_or_default(), body: roots, code: None }, lang }
}
