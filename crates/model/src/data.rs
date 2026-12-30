//! Pages that show data, in the model (WC-28a, `docs/design.md` §24): a page with holes, which `webcraft-cli serve` fills (WC-28b).
//!
//! - **A hole** ([`Tag::Hole`]) is an inline element that stands for one value as text. Holes also stand in a link's address
//!   ([`Href::Hole`]) and an image's source (`src` written `hole:<name>`, see [`hole_of_src`]); the model only checks that the name
//!   resolves, since the value is known when the page is drawn, and `serve` checks the address then.
//! - **A repeat** ([`Tag::Repeat`]) is a container drawn once for each row of a collection, optionally filtered by a page input
//!   and ordered by a field, every row unless the designer sets a limit.
//! - **Page inputs** ([`Page::inputs`], at most [`MAX_PAGE_INPUTS`]) are filled by a flow's answer ([`crate::Response::Page`]'s
//!   `values`). **An item page** ([`Page::item`]) is reached at `/<slug>/<id>` and shows one row of its collection.
//!
//! [`data_pages_ok`], run by [`crate::backend_ok`], judges what the types can't say:
//!
//! - **What a hole names, by place:** inside a repeat, a field of that repeat's collection or `id`; on an item page, a field of the
//!   item collection or `id`; elsewhere, an input of the page. A hole that names none of these is refused, saying where it is.
//!   A name with a dot follows one reference (WC-38b): `contact.name` is the `name` of the row that `contact` refers to.
//! - **A form's field** may start from a hole (`from` of [`Tag::Input`], [`Tag::Textarea`] and [`Tag::Select`]), by the same names, when it
//!   can hold every value the hole may have ([`starts_ok`]): a hidden field one short value, a day a day, a choice list a choice whose
//!   options it has. So a form that is opened and sent as it is changes nothing.
//! - **A link to a row** ([`Href::Row`]) goes to an item page of the row's own collection, which everyone who sees the link may open.
//! - **Repeats:** the collection exists; a filter names a field of it and an input of the page (on an item page, a field of its row, or
//!   `id`: the rows that refer to it), of a kind that fits the field; an order names a field; a limit, when set, is at least 1; no repeat stands inside another. A group ([`RepeatGroup`], #206e) is
//!   by a required date or date-and-time field, the order (if any) is by that field, and the heading level is 2 to 6.
//! - **The site's time zone** ([`crate::Site::time_zone`]) is shaped like an IANA name ([`time_zone_ok`]).
//! - **Who may see it:** every collection a value comes from ([`collections_shown`]) has a `shown_to` ([`crate::Collection::shown_to`]), and the
//!   page's `access` is at least as strict: `anyone` is less strict than `signedIn`, which is less strict than any role, and a role
//!   is only as strict as itself.
//! - **Answers:** a `Respond` page's `values` name only the page's inputs and every required one. An item page has no inputs: a flow
//!   that answers with one gives it `id`, a row of its collection, and the visitor is sent to that row's address.
//! - `shown_to` names a role that exists, and needs a provider, like any other [`Access`].

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::auth::access_ok;
use crate::backend::{BackendError, fields_ok, literal_ok, name_ok, no_pictures};
use crate::{
    Access, Alt, Backend, Collection, Element, Field, FieldKind, Href, InputKind, Literal, NodeKind, Page, Response, SelectRows, Site, Tag,
    assignable, inputs_of, kind_word, text_parts,
};

/// The most inputs a page declares.
pub const MAX_PAGE_INPUTS: usize = 16;
/// What an image's `src` starts with when it names a hole: `hole:title`.
pub const HOLE_SRC_PREFIX: &str = "hole:";

/// The value of a [`RepeatFilter`] that is whoever is signed in (WC-38g), called as a flow calls them.
pub const ASKING: &str = "person.id";

/// The rows a repeat draws or a total counts: those whose `field` equals this.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepeatFilter {
    /// A field of the repeat's collection.
    pub field: String,
    #[serde(flatten)]
    pub by: FilterBy,
    /// Another the rows must pass too (WC-38g): mine, and open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub and: Option<Box<RepeatFilter>>,
}

impl RepeatFilter {
    /// This and each one after it: a row passes them all.
    pub fn each(&self) -> impl Iterator<Item = &RepeatFilter> {
        std::iter::successors(Some(self), |f| f.and.as_deref())
    }

    /// The input this searches by and the fields it looks in, when it is a search.
    pub fn finds(&self) -> Option<(&str, impl Iterator<Item = &str>)> {
        let FilterBy::Finds(Finds { input, also }) = &self.by else { return None };
        Some((input, std::iter::once(&self.field).chain(also).map(String::as_str)))
    }
}

/// What a [`RepeatFilter`]'s field must equal: `"value": "wanted"` or `"is": "Quoted"` beside its `field`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FilterBy {
    /// An input of the page; on an item page, a field of its row, or `id`; on a page that isn't for anyone, [`ASKING`]. In a flow's total, an input
    /// of the node.
    Value(String),
    /// This value, whatever the page (WC-38e).
    Is(Literal),
    /// Anything but this value, no value included (WC-38g).
    IsNot(Literal),
    /// A day before the one this many days from today, in the site's time zone (WC-38g): 0 is before today, which is late, and 8 is within a week.
    /// A row with no day is neither before nor from any.
    BeforeDay(i32),
    /// The day this many days from today, or later.
    FromDay(i32),
    /// The words a visitor typed in a search form of the page (WC-38f), each one the start of a word in one of the fields.
    Finds(Finds),
}

/// A search: `"field": "name", "finds": {"input": "find", "also": ["company"]}`. With nothing typed, every row passes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Finds {
    /// The name of a text input of the page. The form it stands in sends to nothing else, so it is a search form: it asks for the page again.
    pub input: String,
    /// The fields looked in beside the filter's own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<String>,
}

/// The feed of a page that shows data (#203g, `docs/design.md` §37.5): an entry for each row of `collection`, newest first by `date`,
/// linked to the row on the collection's item page. The page and the collection are for anyone, and the page repeats the collection;
/// [`data_pages_ok`] judges the rest. With `audio` it is a podcast (#203h), written as RSS 2.0 at `/<slug>.rss`; without, Atom at
/// `/<slug>.atom`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageFeed {
    /// The collection whose rows are the entries.
    pub collection: String,
    /// The text field that is an entry's title.
    pub title: String,
    /// The date or date-and-time field that dates an entry, and orders the feed.
    pub date: String,
    /// The text field that is an entry's summary, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// For a podcast (#203h): the text field that names each episode's audio, a file of the site's `media/` folder (`media/one.mp3`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio: Option<String>,
    /// For a podcast: the text field that names each episode's transcript, a WebVTT file of the site's `media/` folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transcript: Option<String>,
}

impl PageFeed {
    /// Whether the feed is a podcast: RSS 2.0 with an enclosure an episode, not Atom.
    pub fn is_podcast(&self) -> bool {
        self.audio.is_some()
    }

    /// The ending of the feed's address: `rss` for a podcast, `atom` for any other.
    pub fn ending(&self) -> &'static str {
        if self.is_podcast() { "rss" } else { "atom" }
    }
}

/// How a repeat orders its rows: newest first unless this says otherwise.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepeatOrder {
    /// A field of the repeat's collection.
    pub field: String,
    /// Largest first.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub desc: bool,
}

/// How a repeat groups its rows: by the month of `field`, a required date or date-and-time field of its collection, each group under
/// a heading of `level` with the month and year in the site's language ("December 2026"). The rows come in the field's order, earliest
/// first unless the repeat's `order` names the same field with `desc`. A date and time falls in the month it is in the site's time zone
/// ([`crate::Site::time_zone`]); a date has no zone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepeatGroup {
    /// A required `Date` or `DateTime` field of the repeat's collection.
    pub field: String,
    /// What the rows are grouped by.
    pub by: GroupBy,
    /// The level of each group's heading, 2 to 6: 2 unless set, and then left out of the file.
    #[serde(default = "default_level", skip_serializing_if = "is_default_level")]
    pub level: u8,
}

/// What a repeat's rows are grouped by. One way for now; a week or a year would be another word here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GroupBy {
    Month,
}

fn default_level() -> u8 {
    2
}

fn is_default_level(level: &u8) -> bool {
    *level == 2
}

/// The longest time zone name a site may give.
pub const MAX_TIME_ZONE_CHARS: usize = 64;

/// Whether `name` is shaped like an IANA time zone name (`UTC`, `America/New_York`, `Etc/GMT+5`): 1 to [`MAX_TIME_ZONE_CHARS`]
/// ASCII letters, digits, `_`, `-` and `+`, in parts split by `/`, none of them empty or `.`-led. Whether the zone exists is `serve`'s
/// question, asked of its time-zone database at start.
pub fn time_zone_ok(name: &str) -> bool {
    name.len() <= MAX_TIME_ZONE_CHARS
        && name.split('/').all(|part| {
            !part.is_empty()
                && part.bytes().next().is_some_and(|b| b.is_ascii_alphabetic())
                && part.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'+'))
        })
}

/// The hole an image's `src` names (`hole:title` names `title`), or `None` for any other source.
pub fn hole_of_src(src: &str) -> Option<&str> {
    src.strip_prefix(HOLE_SRC_PREFIX)
}

/// Whether the element is itself a hole, a repeat, or has a hole in its address or source: what makes a page need `serve`.
fn is_data_element(el: &Element) -> bool {
    match &el.tag {
        Tag::Repeat { .. }
        | Tag::MonthGrid { .. }
        | Tag::Total { .. }
        | Tag::Served { .. }
        | Tag::A { href: Href::Row { .. } }
        | Tag::Select { rows: Some(_), .. } => true,
        _ => hole_in(el).is_some(),
    }
}

/// The name an element reads a value by, when it does: a hole's own, or the one its address, source or starting value comes from.
pub fn hole_in(el: &Element) -> Option<&str> {
    match &el.tag {
        Tag::Hole { name, .. } | Tag::A { href: Href::Hole(name) } | Tag::Input { from: Some(name), .. } => Some(name),
        Tag::Textarea { from: Some(name), .. } | Tag::Select { from: Some(name), .. } | Tag::Markdown { from: Some(name), .. } => Some(name),
        Tag::Img { src, .. } => hole_of_src(src),
        _ => None,
    }
}

/// A name that follows a reference, split: `contact.name` is the field `name` of the row that `contact` refers to.
pub fn followed(name: &str) -> Option<(&str, &str)> {
    name.split_once('.')
}

/// Whether `page` shows data, so that only `serve` can fill it: it has an element that is a hole, a repeat or has a hole in an
/// address or source, or it is an item page. (A page with only inputs shows nothing; a flow's answer can still carry them.)
pub fn page_has_data(page: &Page) -> bool {
    page.item.is_some() || walk(&page.body).any(is_data_element)
}

/// The title of `page`'s document: its own words, or the site's name when it has none. A name between braces, as in `{title}: Second Kettle`,
/// is what a hole of that name shows outside every repeat, from `value`; a brace round anything else is a brace. Where a value is missing (in a
/// static export they all are), what set it apart goes too: a `:`, `-` or `|` at either end.
pub fn page_title(site: &Site, page: &Page, value: impl Fn(&str) -> Option<String>) -> String {
    let fields = match &page.item {
        Some(c) => site.backend.collection(c).map_or(&[][..], |c| &c.fields),
        None => &page.inputs,
    };
    let known = |name: &str| fields.iter().any(|f| f.name == name && f.kind.apart().is_none());
    let parts = text_parts(&page.title);
    let mut title = page.title.clone();
    if parts.iter().any(|p| p.is_err_and(known)) {
        let put = |part| match part {
            Err(name) if known(name) => value(name).unwrap_or_default(),
            Err(name) => format!("{{{name}}}"),
            Ok(words) => String::from(words),
        };
        let words: String = parts.into_iter().map(put).collect();
        title = words.split_whitespace().collect::<Vec<_>>().join(" ").trim_matches([' ', ':', '-', '|']).to_owned();
    }
    if title.is_empty() { site.name.clone() } else { title }
}

/// Whether the file for `site` needs version 2: it uses anything of this module. An older build ignores `shown_to`, `inputs`, `item`
/// and `values` and reads an image's `hole:` source as a file name, so it must refuse the file instead.
pub fn site_has_data(site: &Site) -> bool {
    site.backend.collections.iter().any(|c| c.shown_to.is_some())
        || site
            .backend
            .flows
            .iter()
            .flat_map(|f| &f.nodes)
            .any(|n| matches!(&n.kind, NodeKind::Respond { response: Response::Page { values, .. } } if !values.is_empty()))
        || site.pages.iter().any(|p| !p.inputs.is_empty() || page_has_data(p))
}

/// Whether a field that a person fills in starts from a hole (WC-38c), a choice list offers rows or a collection's field is unique (WC-38d), or
/// a repeat has words for no rows or a hole is needed (WC-38e), a filter has a second one (WC-38g), a text is told what to look like (WC-45) or
/// says which side it stands against (WC-47).
/// An older build would open such a site and drop that, so the file says it needs version 3 ([`crate::file::file_version`]).
pub fn site_needs_version_3(site: &Site) -> bool {
    let new = |el: &Element| match &el.tag {
        _ if el.part.is_some() || el.style.align.is_some() => true,
        Tag::Input { kind, from, .. } => from.is_some() && kind.is_visible(),
        Tag::Textarea { from, .. } => from.is_some(),
        Tag::Repeat { empty: Some(_), .. } => true,
        Tag::Repeat { filter: Some(f), .. } | Tag::Total { filter: Some(f), .. } => f.and.is_some(),
        Tag::Hole { needed, when, .. } => *needed || when.is_some(),
        Tag::Select { from, rows, .. } => from.is_some() || rows.is_some(),
        _ => false,
    };
    let looks = |n: &crate::Node| matches!(&n.kind, NodeKind::Validate { fields } if fields.iter().any(|f| f.looks.is_some()));
    !site.backend.roles_apart.is_empty()
        || site.backend.collections.iter().flat_map(|c| &c.fields).any(|f| f.unique)
        || site.backend.flows.iter().flat_map(|f| &f.nodes).any(looks)
        || site.pages.iter().any(|p| walk(&p.body).any(new))
}

/// Whether visitors' words are shown as Markdown or they send pictures, sealed or not (WC-48). A build that reads version 3 would open the first and lose where
/// the words come from, and doesn't know the second, so the file says it needs version 4.
pub fn site_needs_version_4(site: &Site) -> bool {
    let new = |el: &Element| match &el.tag {
        Tag::Markdown { from, .. } => from.is_some(),
        Tag::Input { kind, .. } => *kind == InputKind::Picture,
        Tag::Img { src, alt: Alt::Text(words) } => hole_of_src(src).is_some() && text_parts(words).iter().any(Result::is_err),
        _ => false,
    };
    site.backend.collections.iter().flat_map(|c| &c.fields).any(|f| matches!(f.kind, FieldKind::Picture { .. } | FieldKind::SealedPicture))
        || site.pages.iter().any(|p| walk(&p.body).any(new))
}

/// Every element of a tree, an element before its children, with an explicit stack.
fn walk(body: &[Element]) -> impl Iterator<Item = &Element> {
    let mut todo: Vec<&Element> = body.iter().rev().collect();
    std::iter::from_fn(move || {
        let el = todo.pop()?;
        todo.extend(el.children.iter().rev());
        Some(el)
    })
}

fn fail<T>(place: impl Into<String>, why: impl Into<String>) -> Result<T, BackendError> {
    Err(BackendError { place: place.into(), why: why.into() })
}

/// How strict an access is: `anyone` 0, `signedIn` 1, a role 2.
fn strictness(access: &Access) -> u8 {
    match access {
        Access::Anyone => 0,
        Access::SignedIn | Access::Named { .. } => 1,
        Access::Role { .. } => 2,
    }
}

/// Whether a page with `page` access is at least as strict as `shown_to`. `serve` asks it again when a page is drawn (WC-28b).
pub fn at_least_as_strict(page: &Access, shown_to: &Access) -> bool {
    match (page, shown_to) {
        (Access::Role { name: a }, Access::Role { name: b }) => a == b,
        _ => strictness(page) >= strictness(shown_to),
    }
}

/// Who an access is, in words, for sentences.
fn who(access: &Access) -> String {
    match access {
        Access::Anyone => "anyone".to_owned(),
        Access::SignedIn => "signed-in people".to_owned(),
        Access::Role { name } => format!("people with the role {name:?}"),
        Access::Named { fields, .. } => format!("the people each row names in {}", fields.join(" and ")),
    }
}

/// Every filter of a page's repeats and totals, with the collection it is of.
fn filters_of(page: &Page) -> impl Iterator<Item = (&str, &RepeatFilter)> {
    walk(&page.body)
        .filter_map(|el| match &el.tag {
            Tag::Repeat { collection, filter: Some(f), .. } | Tag::Total { collection, filter: Some(f), .. } => Some((collection.as_str(), f)),
            _ => None,
        })
        .flat_map(|(collection, f)| f.each().map(move |f| (collection, f)))
}

/// The names of the inputs a page is searched by (WC-38f).
pub fn search_inputs(page: &Page) -> BTreeSet<&str> {
    filters_of(page).filter_map(|(_, f)| Some(f.finds()?.0)).collect()
}

/// The fields searched of each collection that a page of the site searches.
pub fn searched(site: &Site) -> BTreeMap<&str, BTreeSet<&str>> {
    let mut out: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (collection, f) in site.pages.iter().flat_map(filters_of) {
        if let Some((_, fields)) = f.finds() {
            out.entry(collection).or_default().extend(fields);
        }
    }
    out
}

/// Whether `form` is a search form: it sends to nothing, and holds one of the page's `inputs` ([`search_inputs`]).
pub fn is_search_form(form: &Element, inputs: &BTreeSet<&str>) -> bool {
    matches!(&form.tag, Tag::Form { action, flow: None } if action.is_empty())
        && walk(&form.children).any(|el| matches!(&el.tag, Tag::Input { name, .. } if inputs.contains(name.as_str())))
}

/// What a hole may name where it stands.
enum Scope<'a> {
    /// Inside a repeat of this collection.
    Repeat(&'a Collection),
    /// On an item page of this collection, outside any repeat.
    Item(&'a Collection),
    /// Elsewhere: an input of the page.
    Page(&'a [Field]),
}

/// What `name` stands for here, with no reference followed, as a field. `id` is a reference to the row itself.
fn direct(scope: &Scope<'_>, name: &str) -> Result<Field, String> {
    let field_of = |c: &Collection, place: &str| match c.field(name) {
        Some(f) => Ok(f.clone()),
        None if name == "id" => Ok(Field::new(name, FieldKind::Ref { collection: c.name.clone() }).required()),
        None => Err(format!("names no field of {:?}, and isn't id: {place} a hole is a field of the collection", c.name)),
    };
    match scope {
        Scope::Repeat(c) => field_of(c, "inside a repeat"),
        Scope::Item(c) => field_of(c, "on an item page"),
        Scope::Page(inputs) => inputs.iter().find(|f| f.name == name).cloned().ok_or_else(|| {
            "names no input of the page: outside a repeat and an item page a hole is an input of the page, so declare it first".to_owned()
        }),
    }
}

/// What `name` stands for here, as a field, and the collection it is read from when it follows a reference. A row that is referred to may be
/// gone, so nothing read from one is sure to be there.
fn resolve<'a>(backend: &'a Backend, scope: &Scope<'_>, name: &str) -> Result<(Field, Option<&'a Collection>), String> {
    let Some((by, field)) = followed(name) else { return direct(scope, name).map(|f| (f, None)) };
    let FieldKind::Ref { collection } = direct(scope, by)?.kind else {
        return Err(format!("follows {by:?}, which isn't a reference to a row"));
    };
    let c = backend.collection(&collection).filter(|_| by != "id").ok_or_else(|| format!("follows {by:?}, which refers to no other row"))?;
    let found = c.field(field).map(|f| Field { required: false, ..f.clone() });
    found.map(|f| (f, Some(c))).ok_or_else(|| format!("names no field of {collection:?}, which {by:?} refers to"))
}

/// Every element of a page with what a name stands for there, in document order. An element whose repeat or item page names no
/// collection of the site is taken as the page's own: [`page_data_ok`] refuses such a site.
fn scoped<'a>(backend: &'a Backend, page: &'a Page) -> impl Iterator<Item = (&'a Element, Scope<'a>, bool)> {
    let item = page.item.as_deref().and_then(|name| backend.collection(name));
    let mut todo: Vec<(&Element, Option<&Collection>)> = page.body.iter().rev().map(|e| (e, None)).collect();
    std::iter::from_fn(move || {
        let (el, in_repeat) = todo.pop()?;
        let inner = match &el.tag {
            Tag::Repeat { collection, .. } => backend.collection(collection),
            _ => in_repeat,
        };
        todo.extend(el.children.iter().rev().map(|e| (e, inner)));
        let scope = match (in_repeat, item) {
            (Some(c), _) => Scope::Repeat(c),
            (None, Some(c)) => Scope::Item(c),
            (None, None) => Scope::Page(&page.inputs),
        };
        Some((el, scope, in_repeat.is_some()))
    })
}

/// The collections a page shows values of: an item page's, each repeat's, total's, month grid's and choice list's, and each a hole reaches by a reference. A
/// name may come more than once. The page is at least as strict as every one's `shown_to`; `serve` asks it again when it draws a page.
pub fn collections_shown<'a>(site: &'a Site, page: &'a Page) -> Vec<&'a str> {
    let mut shown: Vec<&str> = page.item.iter().map(String::as_str).collect();
    for (el, scope, _) in scoped(&site.backend, page) {
        if let Tag::Select { rows: Some(rows), .. } = &el.tag {
            shown.push(&rows.collection);
        }
        match &el.tag {
            Tag::Repeat { collection, .. } | Tag::MonthGrid { collection, .. } | Tag::Total { collection, .. } => shown.push(collection),
            _ => {
                let far = hole_in(el).and_then(|name| resolve(&site.backend, &scope, name).ok()?.1);
                shown.extend(far.map(|c| c.name.as_str()));
            }
        }
    }
    shown
}

/// Judges the data pages of a site (see the module's list); the first break is returned. Run by [`crate::backend_ok`], after the
/// flows are judged. Walks with its own stack, so a deep tree can't overflow.
pub fn data_pages_ok(site: &Site) -> Result<(), BackendError> {
    let backend = &site.backend;
    if let Some(zone) = &site.time_zone
        && !time_zone_ok(zone)
    {
        return fail(
            "the site",
            format!("its time zone {zone:?} isn't shaped like an IANA name: give one such as America/New_York, or leave it out for UTC"),
        );
    }
    for c in &backend.collections {
        if let Some(access) = &c.shown_to {
            access_ok(site, access, &format!("collection {}", c.name))?;
            if let Access::Named { fields, .. } = access
                && (fields.is_empty() || !fields.iter().all(|f| c.field(f).is_some_and(|f| f.kind == FieldKind::Person)))
            {
                return fail(
                    format!("collection {}", c.name),
                    "it is shown to the people its rows name, so it says which of its fields hold a person",
                );
            }
        }
    }
    for page in &site.pages {
        page_data_ok(site, page)?;
    }
    for flow in &backend.flows {
        for node in &flow.nodes {
            let NodeKind::Respond { response: Response::Page { page, values } } = &node.kind else { continue };
            let place = format!("flow {}, node {}", flow.id, node.id);
            let Some(target) = site.pages.iter().find(|p| p.slug == *page) else { continue };
            let inputs = inputs_of(&node.kind, site).or_else(|why| fail(place.clone(), why))?;
            for name in values.keys() {
                if !inputs.iter().any(|i| i.name == *name) {
                    return fail(place, format!("the answer gives {name:?}, and the page {page:?} has no such input"));
                }
            }
            if let Some(input) = inputs.iter().find(|i| i.required && !values.contains_key(&i.name)) {
                let what = if target.item.is_some() { "shows one row, so it needs its" } else { "needs the input" };
                return fail(place, format!("the page {page:?} {what} {:?}, and the answer doesn't give it", input.name));
            }
        }
    }
    Ok(())
}

fn page_data_ok(site: &Site, page: &Page) -> Result<(), BackendError> {
    let backend = &site.backend;
    let place = format!("page {:?}", page.slug);
    if page.inputs.len() > MAX_PAGE_INPUTS {
        return fail(place, format!("a page has at most {MAX_PAGE_INPUTS} inputs, not {}", page.inputs.len()));
    }
    let inputs = fields_ok(&page.inputs, backend).and_then(|()| no_pictures(&page.inputs, "a page isn't given"));
    inputs.or_else(|why| fail(place.clone(), format!("the page's inputs: {why}")))?;
    if let Some(name) = &page.item {
        let Some(c) = backend.collection(name) else {
            return fail(place, format!("the page shows one row of the collection {name:?}, which the site doesn't have"));
        };
        if !page.inputs.is_empty() {
            return fail(place, "an item page is filled from its row, so it has no inputs: nobody could give it values");
        }
        shown_to_page(&place, page, c, &Shows::Item)?;
    }
    let mut grids = 0usize;
    for (el, scope, in_repeat) in scoped(backend, page) {
        if let Some(name) = hole_in(el) {
            let (found, far) = resolve(backend, &scope, name).or_else(|why| fail(place.clone(), format!("the hole {name:?} {why}")))?;
            if let Some(c) = far {
                shown_to_page(&place, page, c, &Shows::Other)?;
            }
            if let Tag::Hole { when: Some(by), .. } = &el.tag {
                when_ok(page, &found, by)
                    .or_else(|why| fail(place.clone(), format!("what stands beside the hole {name:?} shows only when {why}")))?;
            }
            if let (Tag::Hole { .. }, FieldKind::Picture { .. }) = (&el.tag, &found.kind) {
                return fail(place, format!("the hole {name:?} is a picture: an image shows one, with the picture as its source"));
            }
            if matches!(el.tag, Tag::Img { .. }) && found.kind.is_sealed() {
                return fail(
                    place,
                    format!("the image shows {name:?}, which is sealed: nothing here can open it, so put a hole there, which offers the file"),
                );
            }
            if let Tag::Img { alt: Alt::Text(words), .. } = &el.tag {
                alt_ok(&scope, words).or_else(|why| fail(place.clone(), format!("the words for the picture {name:?} {why}")))?;
            }
            let what = if matches!(el.tag, Tag::Markdown { .. }) { "Markdown is" } else { "a field takes its value" };
            starts_ok(el, &found).or_else(|why| fail(place.clone(), format!("{what} from {name:?}, {why}")))?;
        }
        if let Tag::A { href: Href::Row { page: to, row } } = &el.tag {
            row_link_ok(site, page, &scope, to, row).or_else(|why| fail(place.clone(), why))?;
        }
        if let Tag::Select { rows: Some(rows), .. } = &el.tag {
            select_rows_ok(site, page, &place, el, rows)?;
        }
        if let Tag::MonthGrid { collection, field, title } = &el.tag {
            grids = grids.saturating_add(1);
            month_grid_ok(site, page, &place, (collection, field, title), in_repeat, grids)?;
        }
        if let Tag::Total { collection, filter, sum } = &el.tag {
            if in_repeat {
                return fail(place, "a total stands inside a repeat, and it is worked out once for the page: put it before or after the rows");
            }
            total_ok(page, &place, &scope, backend.collection(collection), collection, filter.as_ref(), sum.as_deref())?;
        }
        if let Some(child) = el.children.iter().find(|c| matches!(c.tag, Tag::Hole { needed: true, .. } | Tag::Hole { when: Some(_), .. })) {
            // Left out, each of these would take more with it than one line, or break what it is a part of.
            if matches!(el.tag, Tag::Repeat { .. } | Tag::Main | Tag::Td | Tag::Th { .. } | Tag::Summary | Tag::Label { .. }) {
                let name = hole_in(child).unwrap_or_default();
                return fail(place, format!("the hole {name:?} leaves out what holds it, so it stands in a line of its own, such as a paragraph"));
            }
        }
        if let Tag::Repeat { collection, filter, order, limit, group, empty } = &el.tag {
            if in_repeat {
                return fail(place, "a repeat stands inside another repeat; in this release a repeat holds no repeat");
            }
            let Some(c) = backend.collection(collection) else {
                return fail(place, format!("the repeat shows rows of the collection {collection:?}, which the site doesn't have"));
            };
            if *limit == Some(0) {
                return fail(place, "a repeat's limit is at least 1 row; leave it out to draw every row");
            }
            if let Some(words) = empty
                && (words.trim().is_empty() || words.trim() != words || words.chars().any(char::is_control))
            {
                return fail(place, format!("the words of the repeat of {collection:?} for no rows are one line with no space at either end"));
            }
            if let Some(f) = filter {
                f.each().try_for_each(|f| filter_ok(Some((page, &scope)), &place, c, f, "repeat"))?;
            }
            let by = filter.iter().map(|f| &f.field).chain(order.iter().map(|o| &o.field));
            if let Some((name, what)) = by.into_iter().find_map(|n| Some((n, c.field(n)?.kind.apart()?))) {
                return fail(place, format!("the field {name:?} of {collection:?} is {what}, so the repeat can't find or order rows by it"));
            }
            if let Some(o) = order
                && c.field(&o.field).is_none()
            {
                return fail(place, format!("the repeat of {collection:?} is ordered by {:?}, which isn't a field of it", o.field));
            }
            if let Some(g) = group {
                group_ok(&place, c, g, order.as_ref())?;
            }
            shown_to_page(&place, page, c, &Shows::Rows(filter.as_ref()))?;
        }
    }
    if let Some(feed) = &page.feed {
        feed_ok(site, page, &place, feed)?;
    }
    Ok(())
}

/// Whether a form's field that starts from `found` can hold every value it may have, so that a form sent as it was opened changes nothing.
/// The sentence goes on from the name.
fn starts_ok(el: &Element, found: &Field) -> Result<(), String> {
    use FieldKind as K;
    let kind = &found.kind;
    let has = |options: &[String], rows: Option<&SelectRows>| {
        match (kind, rows) {
            (K::Ref { collection }, Some(rows)) if *collection == rows.collection => {}
            (_, Some(rows)) => return Err(format!("which is {}: this choice list starts from a row of {:?}", kind_word(kind), rows.collection)),
            (K::Choice { options: wanted }, None) => {
                if let Some(w) = wanted.iter().find(|w| !options.contains(w)) {
                    return Err(format!("which may be {w:?}, and that isn't one of the choices"));
                }
            }
            _ => return Err(format!("which is {}: a list of choices starts from a choice", kind_word(kind))),
        }
        // A browser chooses the first option when none is chosen, so a value left out would become that one.
        if found.required || options.iter().any(String::is_empty) {
            Ok(())
        } else {
            Err("which may be empty: a choice list always has one chosen, so give it a first option with an empty value, or make the field required"
                .to_owned())
        }
    };
    let (fits, holds) = match &el.tag {
        Tag::Input { kind: InputKind::Hidden, .. } => {
            (!matches!(kind, K::LongText { .. } | K::Bool | K::List { .. }) && kind.apart().is_none(), "a hidden field holds one short value")
        }
        Tag::Input { kind: InputKind::Email, .. } => (*kind == K::Email, "an email field holds an email"),
        Tag::Input { kind: InputKind::Url, .. } => (*kind == K::Url, "a url field holds a web address"),
        Tag::Input { kind: InputKind::Number, .. } => (matches!(kind, K::Number { .. }), "a number field holds a number"),
        Tag::Input { kind: InputKind::Date, .. } => (*kind == K::Date, "a date field holds a day"),
        Tag::Input { kind: InputKind::Checkbox, .. } => (*kind == K::Bool, "a checkbox is a yes or no"),
        Tag::Input { kind: InputKind::Radio, .. } => (matches!(kind, K::Choice { .. }), "radio buttons start from a choice"),
        Tag::Input { .. } => (matches!(kind, K::Text { .. } | K::Email | K::Url), "a text field holds one line of text"),
        Tag::Textarea { .. } => (matches!(kind, K::Text { .. } | K::LongText { .. }), "a text area holds text"),
        Tag::Markdown { .. } => (matches!(kind, K::Text { .. } | K::LongText { .. }), "Markdown is read from a text"),
        Tag::Select { rows, .. } => {
            let options: Vec<String> = el
                .children
                .iter()
                .filter_map(|c| match &c.tag {
                    Tag::SelectOption { value } => Some(value.clone()),
                    _ => None,
                })
                .collect();
            has(&options, rows.as_ref())?;
            (true, "")
        }
        _ => return Ok(()),
    };
    if fits { Ok(()) } else { Err(format!("which is {}: {holds}", kind_word(kind))) }
}

/// The words for a picture of the site's data (WC-48): a name between braces is a value of the same row, or of the page outside every repeat, which
/// must be words. The sentence goes on from the picture.
fn alt_ok(scope: &Scope<'_>, words: &str) -> Result<(), String> {
    text_parts(words).into_iter().filter_map(Result::err).try_for_each(|name| match direct(scope, name) {
        Ok(f) if f.kind.apart().is_none() => Ok(()),
        Ok(f) => Err(format!("use {name:?}, which is {}", kind_word(&f.kind))),
        Err(why) => Err(format!("use {name:?}: it {why}")),
    })
}

/// The condition of a hole that shows what holds it (`when`), of the value `found`. The sentence goes on from "only when".
fn when_ok(page: &Page, found: &Field, by: &FilterBy) -> Result<(), String> {
    match by {
        FilterBy::Is(value) | FilterBy::IsNot(value) => literal_ok(&found.kind, value).map_err(|why| format!("it is a value it can't have: {why}")),
        FilterBy::Value(name) if name == ASKING && page.access.is_anyone() => {
            Err("it is whoever is signed in, and the page is for anyone: say who it is for".to_owned())
        }
        FilterBy::Value(name) if name == ASKING && found.kind == FieldKind::Person => Ok(()),
        FilterBy::Value(name) if name == ASKING => Err(format!("it is whoever is signed in, and it is {} and not a person", kind_word(&found.kind))),
        _ => Err(format!("its condition holds, which is one of is, isNot and the value {ASKING}")),
    }
}

/// The filter of a repeat or total (`what`) of `c`: a field of it, and something it can be compared with. `at` is the page it stands on and what
/// a name means there; a flow's has none.
fn filter_ok(at: Option<(&Page, &Scope<'_>)>, place: &str, c: &Collection, f: &RepeatFilter, what: &str) -> Result<(), BackendError> {
    let of = format!("the {what} of {:?}", c.name);
    let Some(field) = c.field(&f.field) else {
        return fail(place, format!("{of} filters by {:?}, which isn't a field of it", f.field));
    };
    if let Some(apart) = field.kind.apart() {
        return fail(place, format!("the field {:?} of {:?} is {apart}, so the {what} can't find or order rows by it", f.field, c.name));
    }
    let value = match &f.by {
        FilterBy::BeforeDay(_) | FilterBy::FromDay(_) if field.kind == FieldKind::Date => return Ok(()),
        FilterBy::BeforeDay(_) | FilterBy::FromDay(_) => {
            return fail(place, format!("{of} compares {:?} with a day, and it is {}", f.field, kind_word(&field.kind)));
        }
        FilterBy::Is(value) | FilterBy::IsNot(value) => {
            return literal_ok(&field.kind, value)
                .or_else(|why| fail(place, format!("{of} keeps the rows whose {:?} is a value it can't have: {why}", f.field)));
        }
        FilterBy::Finds(finds) => {
            return match at {
                Some((page, _)) => finds_ok(page, c, f, finds).or_else(|why| fail(place, format!("{of} {why}"))),
                None => fail(place, format!("{of} looks for what a visitor typed on a page, and a flow has none")),
            };
        }
        FilterBy::Value(value) => value,
    };
    let Some((page, scope)) = at else {
        // In a flow it names an input of the node, whose kind is judged where it is wired ([`filter_inputs`]).
        return match name_ok("input name", value) {
            Err(why) => fail(place, format!("{of} filters by {value:?}, an input of the node: {why}. Wire a value such as person.id into it")),
            Ok(()) if matches!(field.kind, FieldKind::List { .. }) => fail(place, format!("{of} can't filter by {:?}, a list", f.field)),
            Ok(()) => Ok(()),
        };
    };
    if value == ASKING {
        if page.access.is_anyone() {
            return fail(place, format!("{of} keeps the rows of whoever is signed in, and the page is for anyone: say who it is for"));
        }
        if field.kind != FieldKind::Person {
            return fail(
                place,
                format!("{of} keeps the rows of whoever is signed in by {:?}, which is {} and not a person", f.field, kind_word(&field.kind)),
            );
        }
        return Ok(());
    }
    let (by, given) = match &page.item {
        Some(item) => (format!("its row's {value:?}"), format!("which isn't id or a field of {item:?}")),
        None => (format!("the page input {value:?}"), "which the page doesn't declare".to_owned()),
    };
    let Ok(Field { kind, .. }) = direct(scope, value) else {
        return fail(place, format!("{of} filters by {by}, {given}"));
    };
    if !assignable(&kind, &field.kind) {
        return fail(place, format!("{of} filters {} {:?} by {by}, which is {}", kind_word(&field.kind), f.field, kind_word(&kind)));
    }
    Ok(())
}

/// The inputs of a flow's total of `c`: each value its filters name, with the field it is compared with. A name given twice is the first's.
pub(crate) fn filter_inputs<'a>(c: &'a Collection, filter: Option<&'a RepeatFilter>) -> Vec<(&'a str, &'a Field)> {
    let mut inputs: Vec<(&str, &Field)> = Vec::new();
    for f in filter.into_iter().flat_map(RepeatFilter::each) {
        if let (FilterBy::Value(name), Some(field)) = (&f.by, c.field(&f.field))
            && !inputs.iter().any(|(n, _)| n == name)
        {
            inputs.push((name, field));
        }
    }
    inputs
}

/// A total (WC-38e): of a collection the page may show, over rows its filter can find, of a number.
fn total_ok(
    page: &Page,
    place: &str,
    scope: &Scope<'_>,
    c: Option<&Collection>,
    name: &str,
    filter: Option<&RepeatFilter>,
    sum: Option<&str>,
) -> Result<(), BackendError> {
    let Some(c) = c else {
        return fail(place, format!("a total is of the collection {name:?}, which the site doesn't have"));
    };
    if let Some(f) = filter {
        f.each().try_for_each(|f| filter_ok(Some((page, scope)), place, c, f, "total"))?;
    }
    sum_ok(place, c, sum)?;
    shown_to_page(place, page, c, &Shows::Rows(filter))
}

/// A search of `c` (WC-38f): the fields are text, and the input is a text field of its own, alone in its name, in a form that sends to nothing.
/// The sentence goes on from what is searched.
fn finds_ok(page: &Page, c: &Collection, f: &RepeatFilter, finds: &Finds) -> Result<(), String> {
    use FieldKind as K;
    let input = &finds.input;
    for name in std::iter::once(&f.field).chain(&finds.also) {
        match c.field(name).map(|f| &f.kind) {
            Some(K::Text { .. } | K::LongText { .. } | K::Email | K::Url | K::Choice { .. }) => {}
            Some(kind) => return Err(format!("looks for words in {name:?}, which is {}", kind_word(kind))),
            None => return Err(format!("looks for words in {name:?}, which isn't a field of it")),
        }
    }
    // The page's own addresses have these: the rows after one, and the month of a calendar.
    if input == "month" || input.starts_with("after") {
        return Err(format!("is searched by {input:?}, a name the page's own links use: call the input something else, such as find"));
    }
    let named = |body: &[Element]| {
        let same = |el: &&Element| match &el.tag {
            Tag::Input { name, .. } | Tag::Textarea { name, .. } | Tag::Select { name, .. } => name == input,
            _ => false,
        };
        walk(body).filter(same).count()
    };
    let text = |el: &Element| matches!(&el.tag, Tag::Input { kind: InputKind::Text, name, value: None, from: None, .. } if name == input);
    let names = BTreeSet::from([input.as_str()]);
    let forms = walk(&page.body).filter(|el| is_search_form(el, &names) && walk(&el.children).any(text)).count();
    match (named(&page.body), forms) {
        (1, 1) => Ok(()),
        (0, _) => Err(format!("is searched by the input {input:?}, which the page doesn't have")),
        (1, _) => Err(format!(
            "is searched by the input {input:?}, which must be a text input that starts empty, in a form with no action and no flow: it asks for the page again"
        )),
        _ => Err(format!("is searched by the input {input:?}, and the page has more than one: give one of them another name")),
    }
}

/// What a total adds up, if it does: a number field.
fn sum_ok(place: &str, c: &Collection, sum: Option<&str>) -> Result<(), BackendError> {
    match sum {
        Some(sum) if !c.field(sum).is_some_and(|f| matches!(f.kind, FieldKind::Number { .. })) => {
            fail(place, format!("the total of {:?} adds up {sum:?}, which isn't a number field of it", c.name))
        }
        _ => Ok(()),
    }
}

/// The settings of a total in a flow (WC-38g): as one on a page, but for what only a page has.
pub(crate) fn flow_total_ok(c: &Collection, filter: Option<&RepeatFilter>, sum: Option<&str>) -> Result<(), String> {
    let judged = filter.into_iter().flat_map(RepeatFilter::each).try_for_each(|f| filter_ok(None, "", c, f, "total"));
    judged.and_then(|()| sum_ok("", c, sum)).map_err(|e| e.why)
}

/// A choice list of rows (WC-38d): the collection is one the page may show, each option gets words from a field that every row fills in, and
/// the list's own options are at most the empty one, since any other value names no row.
fn select_rows_ok(site: &Site, page: &Page, place: &str, el: &Element, rows: &SelectRows) -> Result<(), BackendError> {
    use FieldKind as K;
    let SelectRows { collection, label } = rows;
    let Some(c) = site.backend.collection(collection) else {
        return fail(place, format!("a choice list offers rows of the collection {collection:?}, which the site doesn't have"));
    };
    let Some(field) = c.field(label) else {
        return fail(place, format!("a choice list names the rows of {collection:?} by {label:?}, which isn't a field of it"));
    };
    if !field.required || !matches!(field.kind, K::Text { .. } | K::Email | K::Url | K::Choice { .. } | K::Date | K::DateTime) {
        return fail(place, format!("a choice list names the rows of {collection:?} by {label:?}, which must be required and one short value"));
    }
    if el.children.iter().any(|c| !matches!(&c.tag, Tag::SelectOption { value } if value.is_empty())) {
        return fail(place, format!("a choice list offers rows of {collection:?}, so its only other option is one with an empty value"));
    }
    shown_to_page(place, page, c, &Shows::Other)
}

/// A link to a row (WC-38b): `to` is an item page of the collection `row` is a row of, and whoever sees the link may open it, once they have
/// signed in if that is all it asks: `serve` brings them back to the row.
fn row_link_ok(site: &Site, page: &Page, scope: &Scope<'_>, to: &str, row: &str) -> Result<(), String> {
    let link = format!("the link to the page {to:?}");
    let kind = direct(scope, row).map_err(|why| format!("{link}, for the row {row:?}: it {why}"))?.kind;
    let FieldKind::Ref { collection } = &kind else {
        return Err(format!("{link} is for {row:?}, which is {}: it takes id or a reference to a row", kind_word(&kind)));
    };
    let Some(target) = site.pages.iter().find(|p| p.slug == to && p.item.as_ref() == Some(collection)) else {
        return Err(format!("{link} is for a row of {collection:?}, and no page {to:?} shows one row of it"));
    };
    let after_sign_in = page.access.is_anyone() && target.access == Access::SignedIn;
    if !after_sign_in && !at_least_as_strict(&page.access, &target.access) {
        return Err(format!("{link} is seen by {}, and that page is only for {}", who(&page.access), who(&target.access)));
    }
    Ok(())
}

/// A page's feed (#203g): what [`PageFeed`] says it needs.
fn feed_ok(site: &Site, page: &Page, place: &str, feed: &PageFeed) -> Result<(), BackendError> {
    let name = &feed.collection;
    let Some(c) = site.backend.collection(name) else {
        return fail(place, format!("the feed's entries are rows of {name:?}, which the site doesn't have"));
    };
    if page.item.is_some() {
        return fail(place, "an item page shows one row, so it has no feed; give the feed to the page that lists the rows");
    }
    if !page.access.is_anyone() || c.shown_to != Some(Access::Anyone) {
        return fail(place, format!("a feed is for anyone, so the page and {name:?} must both be shown to anyone"));
    }
    let repeats = walk(&page.body).any(|el| matches!(&el.tag, Tag::Repeat { collection, .. } if collection == name));
    if !repeats {
        return fail(place, format!("the page has a feed of {name:?}, and no repeat of it: the feed is what the page lists"));
    }
    match site.pages.iter().find(|p| p.item.as_deref() == Some(name.as_str())) {
        Some(item) if item.access.is_anyone() => {}
        Some(item) => return fail(place, format!("the feed's entries link to {:?}, which isn't for anyone", item.slug)),
        None => return fail(place, format!("the feed's entries link to the item page of {name:?}, and the site has none")),
    }
    let text = |field: &str, what: &str| match c.field(field).map(|f| &f.kind) {
        Some(crate::FieldKind::Text { .. } | crate::FieldKind::LongText { .. }) => Ok(()),
        Some(kind) => fail(place, format!("the feed's {what} is {field:?}, which is {}, not text", kind_word(kind))),
        None => fail(place, format!("the feed's {what} is {field:?}, which isn't a field of {name:?}")),
    };
    text(&feed.title, "title")?;
    if let Some(summary) = &feed.summary {
        text(summary, "summary")?;
    }
    if let Some(audio) = &feed.audio {
        text(audio, "audio")?;
    }
    match (&feed.transcript, &feed.audio) {
        (Some(transcript), Some(_)) => text(transcript, "transcript")?,
        (Some(_), None) => return fail(place, "a transcript is an episode's: give the feed its audio field first"),
        (None, _) => {}
    }
    match c.field(&feed.date) {
        Some(f) if matches!(f.kind, crate::FieldKind::Date | crate::FieldKind::DateTime) => Ok(()),
        Some(f) => fail(place, format!("the feed's date is {:?}, which is {}, not a date", feed.date, kind_word(&f.kind))),
        None => fail(place, format!("the feed's date is {:?}, which isn't a field of {name:?}", feed.date)),
    }
}

/// A month grid on `page` (the `count`th): outside every repeat, the only one of its page, of a collection the site has and an item
/// page shows, by a required date field, its links named by a field of the collection.
fn month_grid_ok(
    site: &Site,
    page: &Page,
    place: &str,
    (collection, field, title): (&str, &str, &str),
    in_repeat: bool,
    count: usize,
) -> Result<(), BackendError> {
    if in_repeat {
        return fail(place, "a month grid stands inside a repeat; it shows a whole month of rows itself, so it stands outside every repeat");
    }
    if count > 1 {
        return fail(place, "the page has two month grids; a page has at most one, since ?month= says which month it shows");
    }
    let Some(c) = site.backend.collection(collection) else {
        return fail(place, format!("the month grid shows rows of the collection {collection:?}, which the site doesn't have"));
    };
    let Some(f) = c.field(field) else {
        return fail(place, format!("the month grid of {collection:?} puts rows on the days of {field:?}, which isn't a field of it"));
    };
    if !matches!(f.kind, crate::FieldKind::Date | crate::FieldKind::DateTime) {
        return fail(
            place,
            format!(
                "the month grid of {collection:?} puts rows on the days of {field:?}, which is {}: use a date or a date and time",
                kind_word(&f.kind)
            ),
        );
    }
    if !f.required {
        return fail(place, format!("the month grid of {collection:?} uses {field:?}, which isn't required: a row without it would be on no day"));
    }
    match c.field(title) {
        None if title != "id" => {
            return fail(place, format!("the month grid of {collection:?} names its links by {title:?}, which isn't a field of it"));
        }
        Some(t) => {
            if let Some(what) = t.kind.apart() {
                return fail(place, format!("the field {title:?} of {collection:?} is {what}, so a month grid can't name a link by it"));
            }
        }
        None => {}
    }
    if !site.pages.iter().any(|p| p.item.as_deref() == Some(collection)) {
        return fail(
            place,
            format!("the month grid links each row of {collection:?} to its item page, and the site has none: add a page that shows one row of it"),
        );
    }
    shown_to_page(place, page, c, &Shows::Other)
}

/// A repeat of `c` grouped by `g`: by a required date field of `c`, ordered by that field if at all, under a heading of level 2 to 6.
fn group_ok(place: &str, c: &Collection, g: &RepeatGroup, order: Option<&RepeatOrder>) -> Result<(), BackendError> {
    let name = &c.name;
    let Some(field) = c.field(&g.field) else {
        return fail(place, format!("the repeat of {name:?} is grouped by {:?}, which isn't a field of it", g.field));
    };
    if !matches!(field.kind, crate::FieldKind::Date | crate::FieldKind::DateTime) {
        return fail(
            place,
            format!(
                "the repeat of {name:?} is grouped by month of {:?}, which is {}: group by a date or a date and time",
                g.field,
                kind_word(&field.kind)
            ),
        );
    }
    if !field.required {
        return fail(
            place,
            format!(
                "the repeat of {name:?} is grouped by {:?}, which isn't required: a row without it would belong to no month, so make it required",
                g.field
            ),
        );
    }
    if let Some(o) = order
        && o.field != g.field
    {
        return fail(
            place,
            format!(
                "the repeat of {name:?} is grouped by {:?} and ordered by {:?}: a grouped repeat is ordered by the field it groups by",
                g.field, o.field
            ),
        );
    }
    if !(2..=6).contains(&g.level) {
        return fail(place, format!("a group's heading is level 2 to 6, not {}", g.level));
    }
    Ok(())
}

/// What a page shows of a collection: one row, the rows of a filter, or a value of any row.
enum Shows<'a> {
    Item,
    Rows(Option<&'a RepeatFilter>),
    Other,
}

/// A page that shows rows of `c` is at least as strict as `c.shown_to`, which must be set.
fn shown_to_page(place: &str, page: &Page, c: &Collection, shows: &Shows<'_>) -> Result<(), BackendError> {
    let Some(shown_to) = &c.shown_to else {
        return fail(
            place,
            format!("the page shows rows of {0:?}, and {0:?} isn't shown to anyone: choose who may see it first (a designer's choice)", c.name),
        );
    };
    if !at_least_as_strict(&page.access, shown_to) {
        return fail(
            place,
            format!(
                "the page is for {}, and it shows rows of {:?}, which are shown only to {}: make the page at least as strict",
                who(&page.access),
                c.name,
                who(shown_to)
            ),
        );
    }
    let Access::Named { fields, role } = shown_to else { return Ok(()) };
    let all = matches!(&page.access, Access::Role { name } if Some(name) == role.as_ref());
    let mine = |f: &RepeatFilter| matches!(&f.by, FilterBy::Value(v) if v == ASKING) && fields.contains(&f.field);
    match shows {
        _ if all => Ok(()),
        // `serve` judges the row when it is asked for.
        Shows::Item => Ok(()),
        Shows::Rows(Some(f)) if f.each().any(mine) => Ok(()),
        _ => fail(place, format!("the rows of {:?} are shown only to {}: keep the ones where one of those is {ASKING}", c.name, who(shown_to))),
    }
}
