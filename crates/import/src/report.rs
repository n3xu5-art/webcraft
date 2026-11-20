//! The list of what was not kept, with a cap so a hostile page can't make it huge.

use std::collections::HashSet;

use crate::{ImportReport, NotKept};

/// Most items listed; one more says the rest were left off.
const MAX_ITEMS: usize = 10_000;

#[derive(Default)]
pub(crate) struct Report {
    items: Vec<NotKept>,
    seen: HashSet<(String, String, String)>,
    full: bool,
}

impl Report {
    pub(crate) fn add(&mut self, page: &str, path: &[usize], what: String, why: String) {
        if self.full {
            return;
        }
        if self.items.len() >= MAX_ITEMS {
            self.full = true;
            self.items.push(NotKept {
                page: String::new(),
                path: Vec::new(),
                what: "more than this".to_owned(),
                why: format!("only the first {MAX_ITEMS} things not kept are listed"),
            });
            return;
        }
        self.items.push(NotKept { page: page.to_owned(), path: path.to_vec(), what, why });
    }

    /// Like [`Report::add`], but once per `(page, key, why)`: the same thing on many elements that
    /// share their rules is listed at the first.
    pub(crate) fn add_once(&mut self, page: &str, key: String, path: &[usize], what: String, why: String) {
        if self.seen.insert((page.to_owned(), key, why.clone())) {
            self.add(page, path, what, why);
        }
    }

    pub(crate) fn finish(self) -> ImportReport {
        ImportReport { items: self.items }
    }
}
