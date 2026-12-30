//! The rating of what is on a page (`docs/design.md` §15.4, amended 12-01):
//!
//! - an element with an **intact `entry`** (its structural signature still is the catalogue's) rates as the widget its record
//!   says, for its whole subtree;
//! - any other element rates as a **plain element**: its tag's element entry, lowered by what `webcraft_export::check` finds
//!   on it live: `A0` for a level-1 problem, at most `A1` for low contrast, at most `A3` for a width that can't reflow
//!   ([`Problem::TooWide`]), and at most `A2` when it is operable (a link, a button, the light/dark switch, a summary);
//! - a code island and a page's own code are `X` on both axes, and so is each component node of the backend (WC-27a), which makes the
//!   site's rating `X`: a component is code WebCraft can't see inside, and the rating doesn't pretend it is better than that;
//! - a page is the weakest of its parts per axis, with every part's letters joined, and a site is its weakest page. Each digit
//!   carries the part that set it, so Problems can say why.
//!
//! An intact widget is also lowered by the live problems inside it, by the same rules: the record is of the widget as it was
//! rated, and a word changed to nothing or a colour changed to one that can't be read is a fact about this site, which the
//! record can't have. (Changing words and token colours keeps the link; it doesn't promise the new words are fine.)
//!
//! What no rule here looks at: a problem of a whole page (no `main`, no `h1`, no language, no title) belongs to no element,
//! so it lowers no rating; Problems lists it as it always has. Nothing here recurses; a deep tree costs no call stack.

use std::collections::HashMap;

use webcraft_export::{MediaFault, Problem, check};
use webcraft_model::{Element, Page, Site, Tag};

use crate::record::{Letters, Rating, TOP_A, TOP_S, weaker};
use crate::{Item, Kind, element_id, get, signature};

/// What a part is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PartKind {
    /// A placed widget whose link to the catalogue is intact.
    Widget { id: String, name: String },
    /// One element, rated as a plain element: its tag's entry.
    Element { id: String },
    /// A code island.
    Island,
    /// A page's own code (`Page::code`).
    PageCode,
    /// Stylesheet code kept for the whole site. It sets the site's accessibility digit to X.
    StyleIsland,
    /// A component node of the backend (WC-27a): WebAssembly WebCraft can't look inside, `X` on both axes like any code it can't see. It
    /// belongs to no page: `Part::page` is empty and `Part::name` is the node's id.
    Component { flow: String, node: String },
    /// A way to sign in that another party runs. It sets no digit: only who sees a visitor's data ([`crate::site_sees`]).
    SignIn { id: String },
}

/// The part of a page that set a digit.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// The page's slug.
    pub page: String,
    /// The element's path on the page; empty for a page's code.
    pub path: Vec<usize>,
    pub kind: PartKind,
    /// The element's layer name, or an excerpt of its words when it has none, for a sentence to quote.
    pub name: String,
    /// The element's tag; `None` for a page's code.
    pub tag: Option<Tag>,
}

/// A rating and the parts that set its digits.
#[derive(Clone, Debug, PartialEq)]
pub struct Rated {
    pub rating: Rating,
    /// What set the accessibility digit; `None` when nothing was rated.
    pub a_by: Option<Part>,
    /// What set the security digit.
    pub s_by: Option<Part>,
}

/// One page's rating.
#[derive(Clone, Debug, PartialEq)]
pub struct PageRating {
    pub page: String,
    /// How many parts it has: widgets count once, and plain elements one each. Nothing to rate: 0, and the best rating.
    pub parts: usize,
    pub rated: Rated,
}

/// The site's rating: its weakest page's.
#[derive(Clone, Debug, PartialEq)]
pub struct SiteRating {
    pub parts: usize,
    pub rated: Rated,
    pub pages: Vec<PageRating>,
}

/// What an element's rating rests on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Basis {
    /// It is inside (or is) a placed widget that is intact; the rating is the widget's.
    Widget { id: String, name: String, root: Vec<usize> },
    /// It is inside (or is) a placed widget that no longer matches what was rated: the rating is of the widget's elements
    /// as plain elements.
    Changed { id: String, name: String, root: Vec<usize> },
    /// An element drawn on the page: its tag's entry.
    Plain,
    /// A code island: `X`.
    Island,
}

/// The rating of one element, as Properties shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct ElementRating {
    pub rating: Rating,
    pub basis: Basis,
}

// ---- what a problem does to a rating ----

#[derive(Clone, Copy, Debug, Default)]
struct Caps {
    /// A level-1 problem.
    zero: bool,
    /// Low contrast.
    contrast: bool,
    /// A width that can't reflow.
    wide: bool,
}

impl Caps {
    fn join(self, other: Caps) -> Caps {
        Caps { zero: self.zero || other.zero, contrast: self.contrast || other.contrast, wide: self.wide || other.wide }
    }

    fn is_none(self) -> bool {
        !(self.zero || self.contrast || self.wide)
    }
}

/// Which of the three a problem is. The match has no wildcard: a new problem fails to compile here until someone has said
/// what it does to a rating.
fn caps_of(problem: &Problem) -> (Caps, Option<(&str, &[usize])>) {
    let zero = Caps { zero: true, ..Caps::default() };
    match problem {
        Problem::SeveralH1 { page, path }
        | Problem::SkippedHeading { page, path, .. }
        | Problem::EmptyLink { page, path }
        | Problem::EmptyButton { page, path }
        | Problem::BlankAlt { page, path }
        | Problem::VagueLink { page, path }
        | Problem::EmptySummary { page, path }
        // A form that can't be filled in or sent, or a field no one can name, fails the reader at the first level.
        | Problem::UnlabelledControl { page, path }
        | Problem::EmptyLabel { page, path }
        | Problem::EmptySelect { page, path }
        | Problem::FormNoAction { page, path }
        | Problem::FormNoSubmit { page, path } => (zero, Some((page, path))),
        // Audio or a video that some readers can't follow (no name, no captions, transcript or descriptions) fails them at the
        // first level, as an image with no alt text does. A format not every browser plays is advice.
        Problem::Media { fault: MediaFault::NotEverywhere, .. } => (Caps::default(), None),
        // An empty slide is a gap in the design, not a barrier: the carousel still works and says how many slides it has.
        Problem::EmptySlide { .. } => (Caps::default(), None),
        Problem::Media { page, path, .. } => (zero, Some((page, path))),
        Problem::LowContrast { page, path, .. } => (Caps { contrast: true, ..Caps::default() }, Some((page, path))),
        Problem::TooWide { page, path, .. } => (Caps { wide: true, ..Caps::default() }, Some((page, path))),
        // Whole-page facts, code (rated `X` by what it is), review marks (not part of the live site) and a drawing that
        // export refuses, and a form sent to a flow that isn't ready (export refuses that too), and a message sent that no flow takes (the same): none of them is a fact about how an element works for a reader.
        Problem::NoMain { .. }
        | Problem::NoH1 { .. }
        | Problem::NoLang { .. }
        | Problem::NoTitle { .. }
        | Problem::Island { .. }
        | Problem::CodeRuns { .. }
        | Problem::MarkMisplaced { .. }
        | Problem::NoteLabelRepeated { .. }
        | Problem::NotLaidOut { .. }
        | Problem::FormFlow { .. }
        | Problem::SignOutNoProvider { .. }
        | Problem::ServedIdle { .. }
        | Problem::MessageNotTaken { .. }
        | Problem::DataPage { .. }
        | Problem::TooManyIslandScripts { .. }
        | Problem::Profile { .. }
        | Problem::FileUnusable { .. }
        // A Markdown link refused for running script is written as plain words, which work for a reader as words do.
        | Problem::MarkdownLinkRefused { .. }
        // Stylesheet code is rated X for the site, by what it is, the way an island is. A class it
        // names is a problem for the designer and does not lower a digit on its own.
        | Problem::StyleIsland
        | Problem::StyleIslandClass { .. } => (Caps::default(), None),
        // A component is code, rated `X` by what it is (`rate_site` counts each), and is on no page.
        Problem::Component { .. } => (Caps::default(), None),
        // A rating is of the whole design, so what is wrong on one mirror counts (WC-34).
        Problem::Mirror { problem, .. } => caps_of(problem),
        Problem::MirrorRefused { .. } | Problem::Unsealed(_) => (Caps::default(), None),
    }
}

/// The live problems of a site that bear on a rating, by page and element path.
struct Live(HashMap<(String, Vec<usize>), Caps>);

impl Live {
    fn of(site: &Site) -> Live {
        let mut map: HashMap<(String, Vec<usize>), Caps> = HashMap::new();
        for problem in check(site) {
            if let (caps, Some((page, path))) = caps_of(&problem)
                && !caps.is_none()
            {
                let slot = map.entry((page.to_owned(), path.to_vec())).or_default();
                *slot = slot.join(caps);
            }
        }
        Live(map)
    }

    fn at(&self, page: &str, path: &[usize]) -> Caps {
        self.0.get(&(page.to_owned(), path.to_vec())).copied().unwrap_or_default()
    }

    /// The problems anywhere in the subtree at `path`, `el` being the element there.
    fn within(&self, page: &str, el: &Element, path: &[usize]) -> Caps {
        if self.0.is_empty() {
            return Caps::default();
        }
        let mut caps = Caps::default();
        let mut stack: Vec<(&Element, Vec<usize>)> = vec![(el, path.to_vec())];
        while let Some((el, path)) = stack.pop() {
            caps = caps.join(self.at(page, &path));
            for (i, child) in el.children.iter().enumerate() {
                let mut p = path.clone();
                p.push(i);
                stack.push((child, p));
            }
        }
        caps
    }
}

fn lower(digit: Option<u8>, caps: Caps, operable: bool) -> Option<u8> {
    digit.map(|mut a| {
        if caps.zero {
            a = 0;
        }
        if caps.contrast {
            a = a.min(1);
        }
        if caps.wide {
            a = a.min(3);
        }
        if operable {
            a = a.min(2);
        }
        a
    })
}

/// An element a reader operates: a link, a button, the light/dark switch, the label of a disclosure.
fn operable(tag: &Tag) -> bool {
    matches!(tag, Tag::A { .. } | Tag::Button | Tag::SignOut | Tag::ModeSwitch { .. } | Tag::Summary)
}

/// What an element's link to the catalogue is worth: the widget it names, when the element is still that widget's structure.
fn intact(el: &Element) -> Option<&'static Item> {
    let link = el.entry.as_ref()?;
    let item = get(&link.id).filter(|i| i.entry.kind != Kind::Element)?;
    (!item.signature.is_empty() && item.signature == link.hash && signature(el) == link.hash).then_some(item)
}

fn name_of(el: &Element) -> String {
    let own = el.name.trim();
    if !own.is_empty() {
        return own.to_owned();
    }
    el.text.as_deref().unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The rating of one element as a plain element.
fn plain(el: &Element, caps: Caps) -> Rating {
    let base = element_id(&el.tag).and_then(get).map_or_else(Rating::unrated, Item::rating);
    Rating { a: lower(base.a, caps, operable(&el.tag)), s: base.s, letters: base.letters }
}

// ---- the weakest of many ----

struct Accum {
    parts: usize,
    a: Option<u8>,
    s: Option<u8>,
    letters: Letters,
    a_by: Option<Part>,
    s_by: Option<Part>,
}

/// `X` is below every digit.
fn rank(digit: Option<u8>) -> i16 {
    digit.map_or(-1, i16::from)
}

impl Accum {
    fn new() -> Accum {
        Accum { parts: 0, a: Some(TOP_A), s: Some(TOP_S), letters: Letters::default(), a_by: None, s_by: None }
    }

    fn add(&mut self, rating: &Rating, part: Part) {
        self.parts = self.parts.saturating_add(1);
        self.letters = self.letters.join(rating.letters);
        // The first part at the lowest level sets a digit; a later one that only ties doesn't take it over.
        let sets_a = self.a_by.is_none() || rank(rating.a) < rank(self.a);
        let sets_s = self.s_by.is_none() || rank(rating.s) < rank(self.s);
        self.a = weaker(self.a, rating.a);
        self.s = weaker(self.s, rating.s);
        if sets_a {
            self.a_by = Some(part.clone());
        }
        if sets_s {
            self.s_by = Some(part.clone());
        }
        // A part that sets one digit and is also at the lowest level of the other is the better answer for both, so a
        // sentence names it once instead of naming two parts for what one thing does.
        if sets_a && rank(rating.s) == rank(self.s) {
            self.s_by = Some(part.clone());
        }
        if sets_s && rank(rating.a) == rank(self.a) {
            self.a_by = Some(part);
        }
    }

    fn finish(self) -> (usize, Rated) {
        let rated = if self.parts == 0 {
            Rated { rating: Rating::top(), a_by: None, s_by: None }
        } else {
            Rated { rating: Rating { a: self.a, s: self.s, letters: self.letters }, a_by: self.a_by, s_by: self.s_by }
        };
        (self.parts, rated)
    }
}

pub(crate) fn part(page: &str, path: &[usize], el: &Element, kind: PartKind) -> Part {
    Part { page: page.to_owned(), path: path.to_vec(), kind, name: name_of(el), tag: Some(el.tag.clone()) }
}

/// Adds the parts of `roots` (siblings under the path `base`, the first at index `first`) to `acc`. With `widgets` off, an `entry` is ignored: every element is
/// rated as a plain one.
fn walk(page: &str, roots: &[Element], base: &[usize], first: usize, live: &Live, widgets: bool, acc: &mut Accum) {
    let mut stack: Vec<(&Element, Vec<usize>)> = Vec::new();
    for (i, el) in roots.iter().enumerate().rev() {
        let mut p = base.to_vec();
        p.push(first.saturating_add(i));
        stack.push((el, p));
    }
    while let Some((el, path)) = stack.pop() {
        if widgets && let Some(item) = intact(el) {
            let mut rating = item.rating();
            rating.a = lower(rating.a, live.within(page, el, &path), false);
            acc.add(&rating, part(page, &path, el, PartKind::Widget { id: item.entry.id.clone(), name: item.entry.name.clone() }));
            continue;
        }
        if matches!(el.tag, Tag::Island { .. }) {
            acc.add(&Rating::unrated(), part(page, &path, el, PartKind::Island));
        } else {
            let id = element_id(&el.tag).unwrap_or_default().to_owned();
            acc.add(&plain(el, live.at(page, &path)), part(page, &path, el, PartKind::Element { id }));
        }
        for (i, child) in el.children.iter().enumerate().rev() {
            let mut p = path.clone();
            p.push(i);
            stack.push((child, p));
        }
    }
}

fn page_rating(page: &Page, live: &Live) -> PageRating {
    let mut acc = Accum::new();
    if page.code.is_some() {
        acc.add(&Rating::unrated(), Part { page: page.slug.clone(), path: Vec::new(), kind: PartKind::PageCode, name: String::new(), tag: None });
    }
    walk(&page.slug, &page.body, &[], 0, live, true, &mut acc);
    let (parts, rated) = acc.finish();
    PageRating { page: page.slug.clone(), parts, rated }
}

/// The rating of the page at index `page` of the site; `None` when there is no such page.
pub fn rate_page(site: &Site, page: usize) -> Option<PageRating> {
    let page = site.pages.get(page)?;
    Some(page_rating(page, &Live::of(site)))
}

/// The rating of the site: its weakest page's, with every page's.
pub fn rate_site(site: &Site) -> SiteRating {
    let live = Live::of(site);
    let pages: Vec<PageRating> = site.pages.iter().map(|p| page_rating(p, &live)).collect();
    let mut acc = Accum::new();
    for p in pages.iter().filter(|p| p.parts > 0) {
        acc.parts = acc.parts.saturating_add(p.parts);
        acc.letters = acc.letters.join(p.rated.rating.letters);
        if let Some(by) = &p.rated.a_by
            && (acc.a_by.is_none() || rank(p.rated.rating.a) < rank(acc.a))
        {
            acc.a_by = Some(by.clone());
        }
        if let Some(by) = &p.rated.s_by
            && (acc.s_by.is_none() || rank(p.rated.rating.s) < rank(acc.s))
        {
            acc.s_by = Some(by.clone());
        }
        acc.a = weaker(acc.a, p.rated.rating.a);
        acc.s = weaker(acc.s, p.rated.rating.s);
    }
    // Stylesheet code can change contrast, hide things or take away a focus ring, and check can't see
    // it. The accessibility digit is X while it is set. The security digit is left as the pages set it:
    // a url() in the code can only name a file of the site, so it can't make a request.
    if site.style_island.as_ref().is_some_and(|text| !text.is_empty()) {
        acc.parts = acc.parts.saturating_add(1);
        acc.a = None;
        acc.a_by = Some(Part { page: String::new(), path: Vec::new(), kind: PartKind::StyleIsland, name: String::new(), tag: None });
    }
    // A component node is code WebCraft can't see inside: `X` on both axes, for the site (it is on no page).
    for flow in &site.backend.flows {
        for node in &flow.nodes {
            if matches!(node.kind, webcraft_model::NodeKind::Component { .. }) {
                let part = Part {
                    page: String::new(),
                    path: Vec::new(),
                    kind: PartKind::Component { flow: flow.id.clone(), node: node.id.clone() },
                    name: node.id.clone(),
                    tag: None,
                };
                acc.add(&Rating::unrated(), part);
            }
        }
    }
    // As for parts: a page's part that sets one digit and is as low on the other names both.
    let page_of = |part: &Part| pages.iter().find(|p| p.page == part.page).map(|p| p.rated.rating.clone());
    if let Some(by) = acc.a_by.clone()
        && page_of(&by).is_some_and(|r| rank(r.s) == rank(acc.s))
    {
        acc.s_by = Some(by);
    } else if let Some(by) = acc.s_by.clone()
        && page_of(&by).is_some_and(|r| rank(r.a) == rank(acc.a))
    {
        acc.a_by = Some(by);
    }
    let (parts, rated) = acc.finish();
    SiteRating { parts, rated, pages }
}

/// The rating of the element at `path` of page `page`, as Properties shows it; `None` when there is no such element.
///
/// Inside a placed widget (the nearest ancestor, or the element itself, that has an `entry`) it is the widget's rating, or,
/// when the widget no longer matches what was rated, the weakest of the widget's elements rated as plain ones. Anywhere else
/// it is the element's own plain rating.
pub fn rate_element(site: &Site, page: usize, path: &[usize]) -> Option<ElementRating> {
    let slug = site.pages.get(page)?.slug.clone();
    let body = &site.pages.get(page)?.body;
    let live = Live::of(site);
    // Walk down the path, remembering the nearest element with a link to the catalogue.
    let mut level: &[Element] = body;
    let mut target: Option<&Element> = None;
    let mut linked: Option<(&Element, usize)> = None;
    for (depth, index) in path.iter().enumerate() {
        let el = level.get(*index)?;
        if el.entry.is_some() {
            linked = Some((el, depth.saturating_add(1)));
        }
        level = &el.children;
        target = Some(el);
    }
    let target = target?;
    if let Some((root, len)) = linked {
        let root_path = path.get(..len)?.to_vec();
        let id = root.entry.as_ref().map(|e| e.id.clone()).unwrap_or_default();
        if let Some(item) = intact(root) {
            let mut rating = item.rating();
            rating.a = lower(rating.a, live.within(&slug, root, &root_path), false);
            return Some(ElementRating { rating, basis: Basis::Widget { id, name: item.entry.name.clone(), root: root_path } });
        }
        let name = get(&id).map_or_else(|| id.clone(), |i| i.entry.name.clone());
        let mut acc = Accum::new();
        let parent_path = root_path.get(..root_path.len().saturating_sub(1)).unwrap_or_default();
        let at = root_path.last().copied().unwrap_or_default();
        walk(&slug, std::slice::from_ref(root), parent_path, at, &live, false, &mut acc);
        let (_, rated) = acc.finish();
        return Some(ElementRating { rating: rated.rating, basis: Basis::Changed { id, name, root: root_path } });
    }
    if matches!(target.tag, Tag::Island { .. }) {
        return Some(ElementRating { rating: Rating::unrated(), basis: Basis::Island });
    }
    Some(ElementRating { rating: plain(target, live.at(&slug, path)), basis: Basis::Plain })
}
