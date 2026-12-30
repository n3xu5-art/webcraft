//! The rated catalogue as the editor, the CLI and the agent tools read it (`docs/design.md` §15, WC-17b).
//!
//! `catalogue/<id>/` at the repository root holds each entry's files. This crate embeds them at build time (`build.rs`),
//! so there is nothing to find on the reader's machine, and reads them at run time through the same parsers the rating
//! run's tests use, so what is shown is exactly what was committed. It holds the entry and record types, the structural
//! signature ([`signature`]) and the rating of what is on a page ([`rate_page`], [`rate_site`]). It has no browser, no
//! network and no async code: the rating run that writes the records is `webcraft-rate`, which depends on this crate.
//!
//! A rating is computed from nothing but the committed records and the live results of `webcraft_export::check`.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::sync::OnceLock;

use webcraft_model::Element;

mod entry;
mod place;
mod rating;
mod record;
mod sees;
mod signature;
pub mod words;

pub use entry::{Entry, EntryError, Evidence, Kind, Origin, Protection, Store, element_id, id_ok, read_fragment};
pub use place::{PlaceError, place};
pub use rating::{Basis, ElementRating, PageRating, Part, PartKind, Rated, SiteRating, rate_element, rate_page, rate_site};
pub use record::{Axis, Check, Letters, Rating, Record, RecordError, StoppedBy, TOP_A, TOP_S, Verdict, weaker};
pub use sees::{Seen, Sees, element_sees, page_sees, site_sees};
pub use signature::signature;

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/embedded.rs"));
}

/// One catalogue entry as embedded: what it is, what Insert places and what the last rating found.
#[derive(Clone, Debug)]
pub struct Item {
    pub entry: Entry,
    /// What Insert places: the body of the fragment's one page.
    pub fragment: Vec<Element>,
    /// The record, when the entry has been rated (and it reads).
    pub record: Option<Record>,
    /// The structural signature of the fragment's first element: what `Element::entry`'s hash is when this entry is placed.
    pub signature: String,
}

impl Item {
    /// The rating its record holds, or `X` on both axes when it hasn't one.
    pub fn rating(&self) -> Rating {
        self.record.as_ref().map_or_else(Rating::unrated, Record::rating)
    }
}

/// The catalogue, read once: every entry that reads, sorted by id; and the sentence for each that didn't (a test holds that
/// there are none).
struct Loaded {
    items: Vec<Item>,
    errors: Vec<String>,
}

fn load() -> Loaded {
    let mut items = Vec::new();
    let mut errors = Vec::new();
    for (folder, entry, fragment, record) in embedded::EMBEDDED {
        let read = Entry::from_json(entry)
            .and_then(|e| if e.id == *folder { Ok(e) } else { Err(EntryError(format!("{folder}: the entry's id is {:?}", e.id))) });
        let (entry, fragment) = match (read, read_fragment(fragment)) {
            (Ok(entry), Ok(fragment)) => (entry, fragment),
            (Err(e), _) | (_, Err(e)) => {
                errors.push(format!("{folder}: {e}"));
                continue;
            }
        };
        let record = match record.map(Record::from_json) {
            Some(Ok(record)) => Some(record),
            Some(Err(e)) => {
                errors.push(format!("{folder}: {e}"));
                None
            }
            None => None,
        };
        let signature = fragment.first().map(signature).unwrap_or_default();
        items.push(Item { entry, fragment, record, signature });
    }
    Loaded { items, errors }
}

fn loaded() -> &'static Loaded {
    static LOADED: OnceLock<Loaded> = OnceLock::new();
    LOADED.get_or_init(load)
}

/// Every entry of the catalogue, sorted by id.
pub fn items() -> &'static [Item] {
    &loaded().items
}

/// What was wrong with the entries that didn't read. Empty unless the catalogue is broken, which its tests catch.
pub fn errors() -> &'static [String] {
    &loaded().errors
}

/// The entry with this id.
pub fn get(id: &str) -> Option<&'static Item> {
    items().iter().find(|i| i.entry.id == id)
}

/// The widgets, in id order.
pub fn widgets() -> impl Iterator<Item = &'static Item> {
    items().iter().filter(|i| i.entry.kind == Kind::Widget)
}

/// The third-party features, in id order.
pub fn third_party() -> impl Iterator<Item = &'static Item> {
    items().iter().filter(|i| i.entry.kind == Kind::ThirdParty)
}
