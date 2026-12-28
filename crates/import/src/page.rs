//! One page: its elements, then their layout, sizes and styles at each width.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use webcraft_export::{LAYOUT_PROPERTIES, read_decls, read_font_size, runs_code};
use webcraft_htmlread::css::{At, Decl, Declared, Sheet};
use webcraft_htmlread::{Element as HtmlEl, Node as HtmlNode, Tree};
use webcraft_model::{
    Alt, Colour, Element, Href, InputKind, IslandSyntax, Layout, Length, Overrides, Page, Paint, ReviewMark, Scope, Style, Tag, Theme,
    island_source_error,
};
use webcraft_style::{Display, Resolved, Size, default_font_size, unresolve};

use crate::report::Report;
use crate::sheet::TOKEN_MARK;
use crate::tailwind::{Utilities, merge};
use crate::typeface::{self, Fonts};

/// The name of the element that stands for a piece of code in a tree made from JSX: a name the HTML reader
/// can never produce. Its `index` attribute is the place of its source in [`Cx::islands`].
pub(crate) const ISLAND_TAG: &str = "#island";

/// The attribute that names an element in a tree made from JSX, as a class names one in HTML: a name HTML can
/// never give an attribute. It holds a class-like name (`site-header`), used when the element has no class
/// that names it: the name of the component the element came from.
pub(crate) const NAME_ATTR: &str = "#name";

/// The name of the element that stands for a Markdown page's text in a tree made from a site (#185c): a name the HTML
/// reader can never produce. Its `source` attribute is the text, exactly.
pub(crate) const MARKDOWN_TAG: &str = "#markdown";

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
    /// The fonts of the site: those `:root` holds, and the ones the pages' own stacks make.
    pub(crate) fonts: Fonts,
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
    /// The review mark its hooks make (`hook`).
    mark: Option<ReviewMark>,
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
fn naming_class<'e>(el: &'e HtmlEl, utilities: &Utilities, hook_class: Option<&str>) -> Option<&'e str> {
    el.attr("class").and_then(|c| crate::tailwind::classes(c).find(|class| !utilities.is_utility(class) && Some(*class) != hook_class))
}

/// The attributes that carry a review hook: this program's `data-review…` ones, and the prototype's (`data-id`,
/// `data-label`, `data-ratio`, `data-note`).
const HOOK_ATTRS: &[&str] = &[
    "data-review",
    "data-review-id",
    "data-review-label",
    "data-review-ratio",
    "data-review-note",
    "data-id",
    "data-label",
    "data-ratio",
    "data-note",
];

/// What the review hooks on an element say (`docs/design.md` §14.4): a mark, or why they are left out.
enum Hook {
    /// The element has no hook.
    None,
    /// A mark, the class that made the hook, if one did (it is not kept as a class), and what else the element
    /// asked for that was left out: an element has one mark.
    Mark(ReviewMark, Option<&'static str>, Option<&'static str>),
    /// A hook that breaks a rule of marks: the sentence.
    Refused(String),
}

/// The text of the element and everything in it, in document order, as written.
fn all_text(el: &HtmlEl) -> String {
    let mut out = String::new();
    let mut todo: Vec<&HtmlNode> = el.children.iter().rev().collect();
    while let Some(node) = todo.pop() {
        match node {
            HtmlNode::Text(t) => out.push_str(t),
            HtmlNode::Element(e) => todo.extend(e.children.iter().rev()),
        }
    }
    out
}

/// Whether the element carries a review hook of either kind: one of this program's attributes, or one of the
/// prototype's classes with its `data-id`. Only that pair counts as a hook, since a class `slot` or `fill`
/// alone is just as likely to mean something else.
fn hooked(el: &HtmlEl) -> bool {
    el.attr("data-review").is_some() || el.attr("data-review-note").is_some() || el.attr("data-note").is_some() || hook_class(el).is_some()
}

/// The prototype's class that makes an element a hook (`fill`, `ask` or `slot`), when it also has a `data-id`.
fn hook_class(el: &HtmlEl) -> Option<&'static str> {
    el.attr("data-id")?;
    let classes = el.attr("class")?;
    ["fill", "ask", "slot"].into_iter().find(|name| classes.split_ascii_whitespace().any(|c| c == *name))
}

/// Reads the review hooks of `el`. `ids` holds the ids the page has used; a mark that is read adds its own.
fn hook(el: &HtmlEl, ids: &mut BTreeSet<String>) -> Hook {
    let ours = el.attr("data-review");
    let by_class = if ours.is_none() { hook_class(el) } else { None };
    let kind = match (ours.map(str::trim), by_class) {
        (Some(k @ ("fill" | "ask" | "slot")), _) => Some(k),
        (Some(other), _) => return Hook::Refused(format!("the review hook {other:?} is not one of fill, ask and slot")),
        (None, Some(k)) => Some(k),
        (None, None) => None,
    };
    let note = el.attr("data-review-note").or_else(|| el.attr("data-note"));
    // Either kind of attribute: this program's first.
    let pick = |own: &str, proto: &str| el.attr(own).or_else(|| el.attr(proto));
    let mut extra = None;
    let mark = match kind {
        None => match note {
            Some(label) => ReviewMark::Note { label: label.to_owned() },
            None => return Hook::None,
        },
        Some(kind) => {
            let id = pick("data-review-id", "data-id").unwrap_or("").to_owned();
            let text = all_text(el);
            let words = |own: bool| if own { text.clone() } else { text.split_ascii_whitespace().collect::<Vec<_>>().join(" ") };
            let mark = match kind {
                "fill" => {
                    let label = pick("data-review-label", "data-label").map_or_else(|| words(false), str::to_owned);
                    ReviewMark::Fill { id, label }
                }
                "ask" => {
                    // This program writes the question as the element's text, exactly; another page's is
                    // read as words.
                    let question = if ours.is_some() { text } else { words(false) };
                    let question = if question.trim().is_empty() { el.attr("data-label").unwrap_or("").to_owned() } else { question };
                    ReviewMark::Ask { id, question }
                }
                _ => {
                    let label = pick("data-review-label", "data-label").unwrap_or("").to_owned();
                    let ratio = match pick("data-review-ratio", "data-ratio") {
                        None => None,
                        Some(r) => match r.split_once('/').map(|(w, h)| (w.parse::<u16>(), h.parse::<u16>())) {
                            Some((Ok(w), Ok(h))) => Some((w, h)),
                            _ => return Hook::Refused(format!("the picture shape {r:?} is not two whole numbers like 4/5")),
                        },
                    };
                    ReviewMark::Slot { id, label, ratio }
                }
            };
            extra = note.map(|_| "an element has one review mark, so its comment button was left out");
            mark
        }
    };
    if let Some(why) = mark.error() {
        return Hook::Refused(why);
    }
    if let Some(id) = mark.id()
        && !ids.insert(id.to_owned())
    {
        return Hook::Refused(format!("another review mark on this page already has the id {id:?}"));
    }
    Hook::Mark(mark, by_class, extra)
}

fn collapse(text: &str) -> Option<String> {
    let words: Vec<&str> = text.split(|c: char| c.is_ascii_whitespace()).filter(|w| !w.is_empty()).collect();
    if words.is_empty() { None } else { Some(words.join(" ")) }
}

fn excerpt(text: &str) -> String {
    collapse(text).unwrap_or_default()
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
        "details" => Tag::Details,
        "summary" => Tag::Summary,
        _ => return None,
    })
}

/// What an element becomes: a tag, the reason it is left out (its children stay in its place), or the
/// reason it is left out along with what it holds (an HTML island that is over the source limit).
enum Mapped {
    Tag(Tag),
    Unwrap(String),
    Omit(String),
}

struct Notes {
    /// What to say about the element's attributes and links, once it is kept.
    items: Vec<(String, String)>,
}

/// A `span` that is one label of a light/dark switch WebCraft wrote. Those spans are not islands:
/// the switch is a button, and its labels stay what they were (reported, their words kept on the button).
fn switch_label(el: &HtmlEl) -> bool {
    el.name == "span" && matches!(el.attr("data-to"), Some("dark" | "light"))
}

/// An element the model can't hold, as an HTML island, or omitted when its markup is over the limit.
fn html_island(el: &HtmlEl, sources: &[String], note: &mut impl FnMut(String, &str)) -> Mapped {
    let source = crate::html_island::outer_html(el, sources);
    if let Some(why) = island_source_error(&source) {
        return Mapped::Omit(format!("{why}; it was left out"));
    }
    let what = format!("the HTML code {:?}", excerpt(&source));
    note(what, crate::html_island::WHY);
    Mapped::Tag(Tag::Island { syntax: IslandSyntax::Html, source })
}

/// Whether a plain HTML page turns what it can't hold into islands, and the scripts lifted from it.
struct PlainHtml<'a> {
    sources: &'a [String],
    enabled: bool,
}

fn map_element(el: &HtmlEl, cx: &Cx<'_>, main_seen: &mut bool, notes: &mut Notes, in_form: bool, in_switch: bool, plain: PlainHtml<'_>) -> Mapped {
    let mut note = |what: String, why: &str| notes.items.push((what, why.to_owned()));
    let name = el.name.as_str();
    if name == MARKDOWN_TAG {
        return Mapped::Tag(Tag::Markdown { flavour: webcraft_model::MarkdownFlavour::Gfm, from: None });
    }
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
    // A video is only what export writes, exactly; anything else with these names is read as it was before.
    if let Some(video) = crate::video::player(el).or_else(|| crate::video::poster_first(el)) {
        return Mapped::Tag(video);
    }
    // The site's own audio or video (#196d): what the model would refuse is read as it was before.
    if let Some(read) = crate::media::read(el, cx.slugs) {
        for (what, why) in read.notes {
            note(what, &why);
        }
        return Mapped::Tag(read.tag);
    }
    if let Some(read) = crate::forms::read(el, in_form, &mut note) {
        return match read {
            Ok(tag) => Mapped::Tag(tag),
            Err(why) => Mapped::Unwrap(why),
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
        n if INLINE.contains(&n) => {
            // The switch's labels, and an inline element that carries a review hook, stay flattened:
            // the words stay with the element around them, and the hook is reported. Any other inline
            // element of a plain page is an island. A project page keeps the old flattening: its
            // reader has already decided what is code.
            if !plain.enabled || (in_switch && switch_label(el)) || hooked(el) {
                Mapped::Unwrap("inline elements aren't in the model yet".to_owned())
            } else {
                html_island(el, plain.sources, &mut note)
            }
        }
        n if !plain.enabled => Mapped::Unwrap(format!("WebCraft has no `{n}` element")),
        _ => html_island(el, plain.sources, &mut note),
    }
}

/// The attributes export writes on an element of this tag, besides `class`.
fn written_attrs(tag: &Tag) -> &'static [&'static str] {
    match tag {
        Tag::A { .. } => &["href"],
        Tag::Button => &["type"],
        Tag::Img { .. } => &["src", "alt"],
        Tag::Video { .. } => &["src", "title", "loading", "referrerpolicy", "allow", "allowfullscreen", "data-video"],
        Tag::Th { .. } => &["scope"],
        Tag::Form { .. } => &["method", "action"],
        Tag::Label { .. } => &["for"],
        Tag::Input { .. } => &["type", "name", "id", "required", "placeholder", "value", "min", "max"],
        Tag::Textarea { .. } => &["name", "id", "required", "placeholder"],
        Tag::Select { .. } => &["name", "id", "required"],
        Tag::SelectOption { .. } => &["value"],
        Tag::Submit | Tag::SignOut => &["type"],
        _ => &[],
    }
}

/// Whether `href` is the stylesheet of a feedback layer: a review draft's own, or the prototype's. It is dropped
/// without a word, as the layer is output and not part of the site.
fn is_layer_sheet(href: &str) -> bool {
    let path = href.split(['?', '#']).next().unwrap_or("");
    // The prototype's sheet is `/shared/draft.css`; a site's own `draft.css` elsewhere is its own, and is reported
    // as any other stylesheet is.
    path == "review/review.css" || path.ends_with("/review/review.css") || path == "shared/draft.css" || path.ends_with("/shared/draft.css")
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

pub(crate) fn read(cx: &mut Cx<'_>, report: &mut Report, slug: &str, file: &str, tree: &Tree, sources: &[String], plain_html: bool) -> PageRead {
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
    let mut ids: BTreeSet<String> = BTreeSet::new();
    // The buttons of sign-out forms, by address in the tree being read.
    let mut sign_outs: BTreeSet<usize> = BTreeSet::new();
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
                if sheet && el.attr("href").is_some_and(|h| h != webcraft_export::STYLESHEET && !is_layer_sheet(h)) {
                    report.add(
                        file,
                        &parent_path,
                        "a link to another stylesheet".to_owned(),
                        "only the stylesheet that was given is read".to_owned(),
                    );
                }
                continue;
            }
            // A script WebCraft wrote is dropped by the reader before it gets here. A hand-written
            // script was lifted to a placeholder and is read below, including one that stood in the head.
            "meta" | "base" | "script" | "noscript" | "template" => {
                stack.push(Frame { iter: el.children.iter(), parent, skip: true });
                continue;
            }
            _ => {}
        }
        // A lifted script in the head (or in something else that is skipped, and not already inside an
        // island) is still an island. One inside an island is part of that island's source.
        let lifted_script =
            el.name == crate::html_island::PLACEHOLDER && parent.is_none_or(|p| nodes.get(p).is_none_or(|n| !matches!(n.tag, Tag::Island { .. })));
        if skip && !lifted_script {
            stack.push(Frame { iter: el.children.iter(), parent, skip: true });
            continue;
        }
        // The form export writes around a sign-out button is not an element of the model: the button inside it is the element.
        if let Some(button) = crate::forms::sign_out_button(el) {
            sign_outs.insert(std::ptr::from_ref(button) as usize);
            stack.push(Frame { iter: el.children.iter(), parent, skip });
            continue;
        }
        let mut notes = Notes { items: Vec::new() };
        let in_form = {
            let mut up = parent;
            let mut found = false;
            while let Some(p) = up.and_then(|p| nodes.get(p)) {
                if matches!(p.tag, Tag::Form { .. }) {
                    found = true;
                    break;
                }
                up = p.parent;
            }
            found
        };
        let in_switch = {
            let mut up = parent;
            let mut found = false;
            while let Some(p) = up.and_then(|p| nodes.get(p)) {
                if p.el.name == "button" && p.el.attr("data-mode-switch").is_some() {
                    found = true;
                    break;
                }
                up = p.parent;
            }
            found
        };
        let mapped = if sign_outs.contains(&(std::ptr::from_ref(el) as usize)) {
            Mapped::Tag(Tag::SignOut)
        } else {
            map_element(el, cx, &mut main_seen, &mut notes, in_form, in_switch, PlainHtml { sources, enabled: plain_html })
        };
        match mapped {
            Mapped::Unwrap(why) => {
                let what = match parent.and_then(|p| nodes.get(p)) {
                    Some(p) => format!("the `{}` inside {}", el.name, describe(p)),
                    None => format!("the `{}` in the page body", el.name),
                };
                if hooked(el) {
                    report.add(
                        file,
                        &parent_path,
                        format!("the review hook on the `{}`", el.name),
                        "an element that isn't in the model has no mark; its words stay with the element around it".to_owned(),
                    );
                }
                report.add(file, &parent_path, what, why);
                stack.push(Frame { iter: el.children.iter(), parent, skip: false });
            }
            Mapped::Omit(why) => {
                let what = match parent.and_then(|p| nodes.get(p)) {
                    Some(p) => format!("the `{}` inside {}", el.name, describe(p)),
                    None => format!("the `{}` in the page body", el.name),
                };
                report.add(file, &parent_path, what, why);
                stack.push(Frame { iter: el.children.iter(), parent, skip: true });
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
                let (mark, hook_class, hooks) = match (&tag, hook(el, &mut ids)) {
                    (Tag::Island { .. }, _) | (_, Hook::None) => (None, None, false),
                    (_, Hook::Mark(mark, class, extra)) => {
                        if let Some(extra) = extra {
                            report.add(file, &path, "a comment button".to_owned(), extra.to_owned());
                        }
                        (Some(mark), class, true)
                    }
                    (_, Hook::Refused(why)) => {
                        report.add(file, &path, "a review hook".to_owned(), format!("{why}; it was left out"));
                        (None, None, true)
                    }
                };
                let name = naming_class(el, cx.utilities, hook_class).or_else(|| el.attr(NAME_ATTR)).map(layer_name).unwrap_or_default();
                // A submit button written as `<input type=submit value=…>` has its words in `value`.
                let text = if el.name == "input" && matches!(tag, Tag::Submit) {
                    el.attr("value").unwrap_or("Submit").to_owned()
                } else if matches!(tag, Tag::Media { .. }) {
                    // Audio or a video: its title, from its caption or its label.
                    crate::media::title(el, cx.slugs)
                } else if el.name == MARKDOWN_TAG {
                    // A Markdown page's text, exactly as the file has it.
                    el.attr("source").unwrap_or_default().to_owned()
                } else {
                    String::new()
                };
                let kept = Kept { el, tag, parent, path, pre, text, kids: 0, name, mark };
                for (what, why) in notes.items {
                    report.add(file, &kept.path, what, why);
                }
                let allowed = written_attrs(&kept.tag);
                // Audio's or a video's attributes were judged as it was read.
                let held =
                    if matches!(kept.tag, Tag::Island { .. } | Tag::Markdown { .. } | Tag::Media { .. }) { &[][..] } else { el.attrs.as_slice() };
                for (n, v) in held {
                    let fine = n == "class"
                        || n == NAME_ATTR
                        || allowed.contains(&n.as_str()) && !(n == "type" && matches!(kept.tag, Tag::Button) && v != "button")
                        || (n == "value" && matches!(kept.tag, Tag::Submit) && el.name == "input")
                        // What export writes on every number field; any other step is the designer's, and is reported.
                        || (n == "step" && v == "any" && matches!(kept.tag, Tag::Input { kind: InputKind::Number, .. }))
                        // Export writes it again on a link to the page it is on; anywhere else it is the designer's.
                        || (n == "aria-current" && v == "page" && matches!(&kept.tag, Tag::A { href: Href::Page(to) } if to == slug))
                        || hooks && HOOK_ATTRS.contains(&n.as_str());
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
                // A question holds its words and nothing else: what is inside it is not read.
                let question = matches!(kept.mark, Some(ReviewMark::Ask { .. }));
                // An island's source is all of it: what it holds is not read as elements of its own.
                let island = matches!(kept.tag, Tag::Island { .. });
                nodes.push(kept);
                let id = nodes.len().saturating_sub(1);
                // What is inside a video is what export wrote there: read as the video, not as elements of its own.
                let video = nodes.get(id).is_some_and(|k| matches!(k.tag, Tag::Video { .. } | Tag::Media { .. }));
                stack.push(Frame { iter: el.children.iter(), parent: Some(id), skip: question || video || island });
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
            let theme = is_body && matches!(d.name.as_str(), "background-color" | "color" | "font-family" | "line-height");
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
            let mut note = None;
            let outcome = match d.name.as_str() {
                "background-color" => read_paint(&d.value, &cx.tokens).map(|p| theme.page = p),
                "color" => read_paint(&d.value, &cx.tokens).map(|p| theme.text = p),
                "font-family" => cx.fonts.read(&d.value, &cx.tokens).map(|n| {
                    theme.font = Some(n.id);
                    note = n.note;
                }),
                "line-height" => typeface::line_height(&d.value).map(|v| theme.line_height = Some(v)),
                _ => continue,
            };
            let what = format!("`{}: {}` on the page body", d.name, d.value);
            if let Err(why) = outcome {
                report.add_once(file, format!("theme {} {}", d.name, d.value), &[], what, why);
            } else if let Some(note) = note {
                report.add_once(file, format!("theme {} {}", d.name, d.value), &[], what, note);
            }
        }
        cx.theme = Some(theme);
    }

    // Pass 3: each kept element's layout, size and style, parents first.
    let count = nodes.len();
    let mut layouts: Vec<Vec<Layout>> = Vec::with_capacity(count);
    let mut elements: Vec<Option<Element>> = Vec::with_capacity(count);
    let mut sizes: Vec<f64> = Vec::with_capacity(count);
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
        // The element's font size in px as it is computed: its own, a heading's, or the parent's. A pixel letter
        // spacing is a multiple of it.
        let own_size = merged(0).iter().find(|d| d.name == "font-size").and_then(|d| read_font_size(&d.value).ok());
        let size = own_size
            .or_else(|| matches!(k.tag, Tag::Heading(_)).then(|| default_font_size(&k.tag)))
            .or_else(|| k.parent.and_then(|p| sizes.get(p).copied()))
            .unwrap_or(16.0);
        sizes.push(size);
        let mut style = Style::default();
        for d in merged(0) {
            if is_layout(&d.name) || d.name.starts_with("--") {
                continue;
            }
            let mut note = None;
            let outcome = match d.name.as_str() {
                "background-color" => read_paint(&d.value, &cx.tokens).map(|p| style.background = Some(p)),
                "color" => read_paint(&d.value, &cx.tokens).map(|p| style.color = Some(p)),
                "font-size" => read_font_size(&d.value).map(|px| style.font_size = Some(px)),
                "font-family" => cx.fonts.read(&d.value, &cx.tokens).map(|n| {
                    style.font = Some(n.id);
                    note = n.note;
                }),
                "font-weight" => typeface::weight(&d.value).map(|w| style.weight = Some(w)),
                "line-height" => typeface::line_height(&d.value).map(|v| style.line_height = Some(v)),
                "letter-spacing" => typeface::letter_spacing(&d.value, size).map(|v| style.letter_spacing = Some(v)),
                "text-transform" => typeface::case(&d.value).map(|c| style.case = Some(c)),
                "text-align" => typeface::align(&d.value).map(|a| style.align = Some(a)),
                _ => Err("WebCraft doesn't hold this property yet".to_owned()),
            };
            let sig = format!("{}.{}.{}:{}", k.el.name, first_class(k.el).unwrap_or(""), d.name, d.value);
            match (outcome, note) {
                (Err(why), _) | (Ok(()), Some(why)) => {
                    report.add_once(file, sig, &k.path, format!("`{}: {}` on {}", d.name, d.value, describe(k)), why);
                }
                (Ok(()), None) => {}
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
        // A Markdown page's text is kept exactly: its line breaks and spaces are its meaning.
        let text = if matches!(k.tag, Tag::Markdown { .. }) { Some(k.text.clone()).filter(|t| !t.is_empty()) } else { collapse(&k.text) };
        // A text area's text is its starting value, kept with its line breaks; the element has no text of its own.
        let mut tag = k.tag.clone();
        if let Tag::Textarea { value, .. } = &mut tag {
            *value = crate::forms::textarea_value(&k.text);
        }
        let text = if matches!(tag, Tag::Textarea { .. } | Tag::Input { .. } | Tag::Select { .. }) { None } else { text };
        elements.push(Some(Element {
            tag,
            name: k.name.clone(),
            text: if matches!(k.tag, Tag::Img { .. }) { None } else { text },
            layout: base_layout,
            width: base_width,
            height: base_height,
            style,
            at,
            children: Vec::new(),
            drawn: None,
            part: None,
            review: k.mark.clone(),
            role: Default::default(),
            entry: None,
            shown_on: Vec::new(),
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
    let mut roots = crate::content::enforce(file, roots, report);
    // And every form where its references hold (`forms.rs`).
    crate::forms::repair(file, &mut roots, report);
    PageRead {
        page: Page {
            slug: slug.to_owned(),
            title: title.unwrap_or_default(),
            body: roots,
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        },
        lang,
    }
}
