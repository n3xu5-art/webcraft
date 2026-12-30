//! A fixture that shows data (#206f2, `docs/design.md` §36.4): an entry whose fragment holds a repeat, a hole, a month grid or a part that `serve` draws is
//! rated on a page filled the way `webcraft-cli serve` fills it, so the run measures what a visitor gets, not the empty boxes a static
//! export writes.
//!
//! - **The data** is a sample `events` collection (a title, a start, a place), shown to anyone, with an item page `event`, and five
//!   fixed events in December 2026 and January 2027. The site's time zone is UTC, and no day is today, so the page is the same on every
//!   run and the record's hash holds.
//! - **The page** is written by the export's own writer for filled pages ([`webcraft_export::fill::render_filled`]), from the tree
//!   `serve` builds ([`webcraft_export::site_ir_fill`], before its addresses start from the root), with the rows `serve` would read: the
//!   same writer, the same escaping, the same month layout ([`webcraft_export::fill::lay_out_month`]). Only the reading of rows from a
//!   database is left out.
//! - **Month and weekday names** come from craft-i18n's CLDR data for the site's language, as `serve`'s do.

use std::collections::HashMap;

use chrono::{DateTime, Datelike, NaiveDate};
use craft_i18n::{DateFormat, NameLength, Weekday};
use webcraft_export::OutFile;
use webcraft_export::accounts::{self, Sent};
use webcraft_export::canary::{Canary, canary};
use webcraft_export::fill::{self, Grid, Judge, PageFill, Row, Rows, Shown};
use webcraft_export::sealed::{Key, sealed};
use webcraft_export::served::Block;
use webcraft_model::{
    Access, Collection, Element, Field, FieldKind, Flow, Input, InputKind, Node, NodeKind, Page, Port, Provider, ProviderKind, ServedPart, SignUp,
    Site, Tag, Trigger, page_has_data, served_parts,
};

use crate::fixture::FixtureError;

/// The sample collection.
pub const EVENTS: &str = "events";
/// The slug of its item page.
pub const ITEM_PAGE: &str = "event";

/// The sample events: title, start (RFC 3339) and place. The first four are in December 2026, the month the grid shows.
const SAMPLE: [(&str, &str, &str); 5] = [
    ("Winter market", "2026-12-05T10:00:00Z", "Town square"),
    ("Carol singing", "2026-12-12T18:00:00Z", "St Mary's Church"),
    ("Book swap", "2026-12-12T19:30:00Z", "The library"),
    ("Lantern walk", "2026-12-21T16:00:00Z", "The park gates"),
    ("New Year swim", "2027-01-01T11:00:00Z", "The harbour"),
];

/// The month the grid shows.
const YEAR: i32 = 2026;
const MONTH: u32 = 12;

/// The id of the `n`th sample event: 32 lower-case hex digits, as `serve` makes them.
fn id(n: usize) -> String {
    format!("{n:032x}")
}

/// Whether `site`'s fixture page shows data.
pub fn shows_data(site: &Site) -> bool {
    site.pages.first().is_some_and(page_has_data)
}

/// Adds a form whose one field is sealed as it arrives, for the parts that say so: they are published only on a page with one. It isn't in the
/// entry's fragment, which is what Insert places.
pub fn add_sealed_form(site: &mut Site) {
    if !site.pages.first().is_some_and(|p| served_parts(p).iter().any(|(_, part)| part.is_about_sealing())) {
        return;
    }
    let mut field = Element::new(Tag::Label { control: None }, "Message label").with_text("Your message");
    field.children.push(Element::new(
        Tag::Textarea { name: "message".to_owned(), required: true, placeholder: None, id: None, value: None, from: None },
        "Message",
    ));
    let send = Element::new(Tag::Submit, "Send").with_text("Send");
    let form = Tag::Form { action: "/send".to_owned(), flow: Some("send".to_owned()) };
    let form = Element::new(form, "Sealed form").with_children(vec![field, send]);
    if let Some(page) = site.pages.first_mut() {
        page.body.push(form);
    }
    let message = Field::new("message", FieldKind::LongText { max: 10_000 }).required();
    let wire = |node: &str, output: &str| Input::Wire { node: node.to_owned(), output: output.to_owned() };
    let node = |id: &str, kind, inputs: (&str, Input), next: &[&str]| Node {
        id: id.to_owned(),
        kind,
        inputs: [(inputs.0.to_owned(), inputs.1)].into(),
        next: next.iter().map(|n| (Port::Next, (*n).to_owned())).collect(),
    };
    site.backend.collections.push(Collection {
        name: "messages".to_owned(),
        fields: vec![Field::new("sealed", FieldKind::Sealed).required()],
        shown_to: None,
    });
    site.backend.flows.push(Flow {
        id: "send".to_owned(),
        trigger: Trigger::Form,
        start: Some("seal".to_owned()),
        nodes: vec![
            node("seal", NodeKind::Seal { to: "keys".to_owned(), fields: vec![message] }, ("message", wire("trigger", "message")), &["store"]),
            node("store", NodeKind::Store { collection: "messages".to_owned() }, ("sealed", wire("seal", "sealed")), &[]),
        ],
        access: Access::Anyone,
    });
}

/// Adds what a fixture site whose page shows data is shown with: accounts of its own for a part that `serve` draws (WC-36), and the sample
/// collection and its item page for anything else.
pub fn add_sample(site: &mut Site) {
    let parts = site.pages.first().map(served_parts).unwrap_or_default();
    if !parts.is_empty() {
        site.backend.auth =
            vec![Provider { id: "here".to_owned(), kind: ProviderKind::Local { sign_up: SignUp::Invite }, label: "Sign in here".to_owned() }];
        return;
    }
    site.backend.collections.push(Collection {
        name: EVENTS.to_owned(),
        fields: vec![
            Field::new("title", FieldKind::Text { max: 200 }).required(),
            Field::new("start", FieldKind::DateTime).required(),
            Field::new("place", FieldKind::Text { max: 200 }),
        ],
        shown_to: Some(Access::Anyone),
    });
    let mut heading = Element::new(Tag::Heading(1), "Event title");
    heading.children.push(Element::new(Tag::Hole { name: "title".to_owned(), needed: false, when: None }, ""));
    let mut place = Element::new(Tag::P, "Event place");
    place.children.push(Element::new(Tag::Hole { name: "place".to_owned(), needed: false, when: None }, ""));
    let main = Element::new(Tag::Main, "Event").with_children(vec![heading, place]);
    site.pages.push(Page {
        slug: ITEM_PAGE.to_owned(),
        title: "Event".to_owned(),
        body: vec![main],
        code: None,
        access: Access::Anyone,
        inputs: Vec::new(),
        item: Some(EVENTS.to_owned()),
        feed: None,
    });
}

/// What the fixture's addresses are judged by: every path on the fixture's own server, and no other site.
struct FixtureJudge;

impl Judge for FixtureJudge {
    fn host(&self, _: &str) -> Option<String> {
        None
    }

    fn file_ok(&self, path: &str) -> bool {
        path.len() > 1
    }
}

fn text(t: &str) -> Shown {
    Shown { text: t.to_owned(), ..Shown::default() }
}

/// The sample row `n` as the page shows it.
fn row(n: usize) -> Option<Row> {
    let (title, start, place) = SAMPLE.get(n)?;
    Some(
        [("id", id(n + 1)), ("title", (*title).to_owned()), ("start", (*start).to_owned()), ("place", (*place).to_owned())]
            .into_iter()
            .map(|(k, v)| (k.to_owned(), text(&v)))
            .collect(),
    )
}

/// The weekdays in the order the language starts its week, as (weekday, short name, full name).
fn weekdays(format: &DateFormat) -> Vec<(chrono::Weekday, String, String)> {
    let first = Weekday::ALL.iter().position(|d| *d == format.first_weekday()).unwrap_or(0);
    (0..7)
        .filter_map(|i| {
            let at = (first + i) % 7;
            let day = *Weekday::ALL.get(at)?;
            let ours = chrono::Weekday::try_from(u8::try_from(at).ok()?).ok()?;
            Some((ours, format.weekday_name(day, NameLength::Abbreviated), format.weekday_name(day, NameLength::Wide)))
        })
        .collect()
}

/// The month grid of the sample: December 2026, its events on their days, linked to the item page.
fn grid(format: &DateFormat) -> Option<Grid> {
    let first = NaiveDate::from_ymd_opt(YEAR, MONTH, 1)?;
    let next = NaiveDate::from_ymd_opt(YEAR + 1, 1, 1)?;
    let days = weekdays(format);
    let lead = days.iter().position(|(d, _, _)| *d == first.weekday()).unwrap_or(0);
    let events = SAMPLE.iter().enumerate().filter_map(|(n, (title, start, _))| {
        let day = DateTime::parse_from_rfc3339(start).ok()?.date_naive();
        (day >= first && day < next).then(|| Some((u8::try_from(day.day()).ok()?, format!("/{ITEM_PAGE}/{}", id(n + 1)), (*title).to_owned())))?
    });
    Some(Grid {
        caption: format.year_month(i64::from(YEAR), 12),
        prev: (i64::from(YEAR), 11),
        next: (i64::from(YEAR) + 1, 1),
        weekdays: days.into_iter().map(|(_, s, f)| (s, f)).collect(),
        weeks: fill::lay_out_month(lead, 31, None, events),
    })
}

/// The month headings of a repeat grouped by `start`: one where the month changes.
fn heads(format: &DateFormat) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut last = None;
    for (n, (_, start, _)) in SAMPLE.iter().enumerate() {
        let Ok(at) = DateTime::parse_from_rfc3339(start) else { continue };
        let month = (at.year(), at.month());
        if last != Some(month) {
            out.push((n, format.year_month(i64::from(month.0), u8::try_from(month.1).unwrap_or(1))));
            last = Some(month);
        }
    }
    out
}

/// Every element of a tree with its path, an element before its children.
fn paths(body: &[Element]) -> Vec<(Vec<usize>, &Element)> {
    let mut out = Vec::new();
    let mut todo: Vec<(Vec<usize>, &Element)> = body.iter().enumerate().rev().map(|(i, e)| (vec![i], e)).collect();
    while let Some((path, el)) = todo.pop() {
        for (i, child) in el.children.iter().enumerate().rev() {
            let mut p = path.clone();
            p.push(i);
            todo.push((p, child));
        }
        out.push((path, el));
    }
    out
}

/// The token of the forms `serve` draws, and the cookie that goes with it, as `serve` sets it on this machine.
const TOKEN: &str = "0123456789abcdefghijklmnopqrstuvwxyzABCDEFG";

/// The cookies `serve` would set with the page of `site`.
pub fn cookies(site: &Site) -> Vec<String> {
    let any = site.pages.iter().any(|p| served_parts(p).iter().any(|(_, part)| part.is_about_signing_in()));
    any.then(|| format!("webcraft-signin={TOKEN}; Path=/; Max-Age=600; HttpOnly; SameSite=Lax")).into_iter().collect()
}

/// What `part` shows to someone who opens the page, or to someone who typed `typed` in every field and sent it.
fn served(part: ServedPart, typed: Option<&str>) -> Vec<Block> {
    let leads = |to: &str| format!("/_webcraft/auth/local/{to}?next=%2F");
    let all: HashMap<String, String> = typed.iter().flat_map(|t| ["name", "code"].map(|field| (field.to_owned(), (*t).to_owned()))).collect();
    let sent = Sent {
        token: TOKEN,
        next: "/",
        page: Some("index"),
        typed: Some(&all),
        who: (!part.is_before_sign_in()).then_some(typed.unwrap_or("ada")),
        sign_up: SignUp::Invite,
        leads: &leads,
    };
    let wrong: Vec<_> = typed.iter().flat_map(|_| ["name", "code"].map(|field| (field, "Look at this again.".to_owned()))).collect();
    match part {
        ServedPart::SignIn => accounts::sign_in(&sent, typed.map(|_| "That name and password don't match.")),
        ServedPart::SignUp => accounts::sign_up(&sent, None, &wrong),
        ServedPart::Recover => accounts::recover(&sent, None, &wrong),
        ServedPart::Password => accounts::password(&sent, None, &wrong),
        ServedPart::RecoveryCode => accounts::recovery_code(&sent, None, &wrong),
        ServedPart::Sessions => {
            let with = Some(typed.unwrap_or("n3xu5").to_owned());
            let place = |handle: Option<&str>, since: &str, used: &str| accounts::Place {
                handle: handle.map(str::to_owned),
                since: since.to_owned(),
                used: used.to_owned(),
                with: with.clone(),
            };
            let places = [
                place(None, "December 28, 2026", "December 30, 2026"),
                place(Some("one"), "November 3, 2026", "December 29, 2026"),
                place(Some("two"), "October 12, 2026", "November 1, 2026"),
            ];
            accounts::sessions(&sent, &places, true)
        }
        ServedPart::Canary => {
            let day = typed.unwrap_or("December 1, 2026").to_owned();
            canary(&Canary::Signed { day, ago: 3, most: 30, old: false }, "/canary.txt")
        }
        ServedPart::Sealed | ServedPart::SealedKeys => {
            let key = |fingerprint: &str| Key { fingerprint: fingerprint.to_owned(), ends: Some(typed.unwrap_or("December 1, 2028").to_owned()) };
            let keys = [key("0123456789ABCDEF0123456789ABCDEF01234567"), key("89ABCDEF0123456789ABCDEF0123456789ABCDEF")];
            sealed(Some(&keys), part == ServedPart::SealedKeys)
        }
    }
}

/// What the fixture page is filled with: each repeat's rows (grouped ones with their month headings), each month grid's month.
fn page_fill(page: &Page, format: &DateFormat) -> PageFill {
    let mut out = PageFill::default();
    let mut n = 0;
    for (path, el) in paths(&page.body) {
        match &el.tag {
            Tag::Repeat { limit, group, .. } => {
                let param = if n == 0 { "after".to_owned() } else { format!("after{}", n + 1) };
                n += 1;
                let take = limit.map_or(SAMPLE.len(), |l| usize::try_from(l).unwrap_or(0)).min(SAMPLE.len());
                let rows = (0..take).filter_map(|i| Some((id(i + 1), row(i)?))).collect();
                let (heads, level) = match group {
                    Some(g) => (heads(format), g.level),
                    None => (Vec::new(), 2),
                };
                out.repeats.insert(path, Rows { rows, more: false, param, heads, level, empty: None });
            }
            Tag::MonthGrid { .. } => {
                if let Some(g) = grid(format) {
                    out.grids.insert(path, g);
                }
            }
            Tag::Served { part } => {
                out.served.insert(path, served(*part, None));
            }
            _ => {}
        }
    }
    out
}

/// The fixture of `fragment` as `serve` would answer someone who sent `text` in every field of it: each field starts from what was sent, where
/// one can, and a line repeats it. `None` for a fragment with no field. A static page shows nobody what a reader typed, so this is the one way
/// it comes back.
pub fn sent_back(fragment: &[Element], text: &str) -> Result<Option<String>, FixtureError> {
    let mut twin = fragment.to_vec();
    let mut sent: Vec<Field> = Vec::new();
    let mut todo: Vec<&mut Element> = twin.iter_mut().collect();
    while let Some(el) = todo.pop() {
        let line = FieldKind::Text { max: 200 };
        let field = match &mut el.tag {
            // Nothing sent in a picture field comes back in it.
            Tag::Input { kind, name, value, from, .. } if kind.is_visible() && *kind != InputKind::Picture => {
                if !matches!(kind, InputKind::Checkbox | InputKind::Radio) {
                    (*value, *from) = (None, Some(name.clone()));
                }
                let kind = match kind {
                    InputKind::Email => FieldKind::Email,
                    InputKind::Url => FieldKind::Url,
                    InputKind::Number => FieldKind::Number { min: None, max: None, whole: false },
                    InputKind::Date => FieldKind::Date,
                    _ => line,
                };
                Some(Field::new(name.as_str(), kind))
            }
            Tag::Textarea { name, from, .. } => {
                *from = Some(name.clone());
                Some(Field::new(name.as_str(), FieldKind::LongText { max: 200 }))
            }
            Tag::Select { name, .. } => Some(Field::new(name.as_str(), line)),
            _ => None,
        };
        sent.extend(field.filter(|f| sent.iter().all(|s| s.name != f.name)));
        todo.extend(el.children.iter_mut());
    }
    let drawn = fragment.iter().any(|el| matches!(el.tag, Tag::Served { .. }));
    if sent.is_empty() && !drawn {
        return Ok(None);
    }
    twin.extend(
        sent.iter().map(|f| {
            Element::new(Tag::P, "Sent").with_children(vec![Element::new(Tag::Hole { name: f.name.clone(), needed: false, when: None }, "")])
        }),
    );
    let mut site = crate::fixture::site_of(&twin)?;
    let shown = Shown { text: text.to_owned(), ..Shown::default() };
    let parts = site.pages.first().map(served_parts).unwrap_or_default().into_iter().map(|(path, part)| (path, served(part, Some(text)))).collect();
    let filling = PageFill { served: parts, page: sent.iter().map(|f| (f.name.clone(), shown.clone())).collect(), ..PageFill::default() };
    if let Some(page) = site.pages.first_mut() {
        page.inputs = sent;
    }
    let ir = webcraft_export::site_ir_fill(&site).map_err(|e| FixtureError(format!("the answer's tree: {e}")))?;
    match fill::render_filled(&ir, 0, &filling, &FixtureJudge) {
        Some(Ok(filled)) => Ok(Some(filled.html)),
        Some(Err(e)) => Err(FixtureError(format!("the answer: {e}"))),
        None => Err(FixtureError("the answer has no page".to_owned())),
    }
}

/// Fills the pages of a fixture that shows data, in place of the empty ones export wrote: the fixture page with the sample's rows and
/// month, and the item page with the first event.
pub fn fill_pages(site: &Site, files: &mut [OutFile]) -> Result<(), FixtureError> {
    let ir = webcraft_export::site_ir_fill(site).map_err(|e| FixtureError(format!("the filled tree: {e}")))?;
    let format = DateFormat::from_tag(&site.lang);
    for (index, page) in site.pages.iter().enumerate() {
        let filling =
            if page.item.is_some() { PageFill { page: row(0).unwrap_or_default(), ..PageFill::default() } } else { page_fill(page, &format) };
        let filled = fill::render_filled(&ir, index, &filling, &FixtureJudge)
            .ok_or_else(|| FixtureError(format!("the page {:?} isn't in the filled tree", page.slug)))?
            .map_err(|e| FixtureError(format!("filling {:?}: {e}", page.slug)))?;
        let name = format!("{}.html", page.slug);
        let file = files.iter_mut().find(|f| f.path == name).ok_or_else(|| FixtureError(format!("export wrote no {name}")))?;
        file.contents = filled.html;
    }
    Ok(())
}
