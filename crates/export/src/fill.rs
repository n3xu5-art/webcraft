//! Filling a page that shows data (WC-28b, `docs/design.md` §24.1): the one place a stored value becomes HTML.
//!
//! **The approach.** [`crate::site_ir_fill`] builds the page's tree with holes, repeats and addresses as typed data
//! ([`crate::ir::Data`]) on the elements that carry them. The writer here is the export's own HTML writer
//! ([`crate::html`]) with hooks for those three things, so the page is written by the one writer there is, and no markup is ever
//! read to find where a value goes: a value is only ever put where the tree says a hole is.
//!
//! **Values.** Every value is text-escaped ([`craft_html::escape`], which also escapes `'`), or for an address attribute-escaped after
//! the address rule ([`path_on_site`], and for a link an `https://` address the caller's [`Judge`] accepts). A long text keeps its line
//! breaks as `<br>` and nothing else is interpreted. A value that fails the address rule draws no attribute, and is counted
//! ([`Filled::refused_addresses`]) so the caller can log one line (never the value). A hole never stands in `script`, `style` or any
//! attribute but `href` and `src`: the model's content rules already see to that, and the writer refuses the page if a tree ever asked
//! otherwise ([`crate::ExportError::Fill`]).
//!
//! **Limits.** A page is cut short past [`MAX_OUTPUT`] bytes (the rows left out are one "More" link away) and has at most
//! [`MAX_REPEATS`] repeats; the caller keeps each repeat to [`webcraft_model::MAX_REPEAT_LIMIT`] rows.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use craft_html::escape;

use crate::ExportError;
use crate::html;
use crate::ir::{ElementIr, SiteIr};

/// The most bytes of a filled page written before it is cut short (1 MiB).
pub const MAX_OUTPUT: usize = 1024 * 1024;
/// The most repeats of one page that are filled; later ones draw nothing.
pub const MAX_REPEATS: usize = 16;
/// The words a page ends with when it was cut short.
pub const CUT_SHORT: &str = "This page is longer than the site shows at once, so it was cut short. Use the More link to see the rest.";
/// The words of the link to the next rows.
pub const MORE: &str = "More";

/// One value to show: its text as it is stored or formatted ([`show_number`], yes or no), and whether its line breaks are kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub text: String,
    /// A long text: each line break is written as `<br>`.
    pub long: bool,
}

/// One row's values, by field name (`id` included).
pub type Row = BTreeMap<String, Shown>;

/// The rows a repeat draws, in order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rows {
    /// Each row's id (what the "More" link names) and values.
    pub rows: Vec<(String, Row)>,
    /// Whether there are rows after the last one.
    pub more: bool,
    /// The query parameter that names the cursor (`after`), so the link is `?after=<last id>`.
    pub param: String,
}

/// What a page is filled with.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageFill {
    /// What a hole outside every repeat reads: the page's inputs, or on an item page its row (with `id`).
    pub page: Row,
    /// The rows of each repeat, by the repeat's path in the page ([`crate::ir::ElementIr::path`]). A repeat with no entry draws no rows.
    pub repeats: BTreeMap<Vec<usize>, Rows>,
}

/// The checks only the caller can make: an `https://` address that parses, and a file the site has.
pub trait Judge {
    /// Whether this value may be a link's address, given that it is not a path on the site: an `https://` address that parses.
    fn url_ok(&self, value: &str) -> bool;
    /// Whether this path on the site is a file the site serves (the source of an image).
    fn file_ok(&self, path: &str) -> bool;
}

/// A filled page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filled {
    pub html: String,
    /// The page was cut short at [`MAX_OUTPUT`].
    pub cut: bool,
    /// How many addresses and sources were left out for failing the rule.
    pub refused_addresses: usize,
}

/// `16` for 16.0, `1.5` for 1.5: how a number is written, as the export writes its own numbers.
pub fn show_number(v: f64) -> String {
    crate::fmt_num(v)
}

/// The longest address a link or image may take.
pub const MAX_ADDRESS: usize = 2048;

/// Whether `value` is a path on this site: it starts with `/` and not `//`, has no backslash, nothing a browser strips or reads as another
/// character (a control character or any whitespace), and is at most [`MAX_ADDRESS`] bytes. The one rule sign-in's `next` follows too.
pub fn path_on_site(value: &str) -> bool {
    value.len() <= MAX_ADDRESS
        && value.starts_with('/')
        && !value.starts_with("//")
        && !value.contains('\\')
        && !value.chars().any(|c| c.is_control() || c.is_whitespace())
}

/// `text` as it stands in element content: escaped, and for a long text each line break written as `<br>` (a carriage return alone, or
/// before a line feed, counts as one).
fn text_html(shown: &Shown) -> String {
    if !shown.long {
        return escape(&shown.text);
    }
    let unified = shown.text.replace("\r\n", "\n").replace('\r', "\n");
    unified.split('\n').map(escape).collect::<Vec<_>>().join("<br>")
}

/// Writes the page `index` of `ir` (built by [`crate::site_ir_fill`]) with `fill`, as a whole document, never more than [`MAX_OUTPUT`]
/// bytes of rows. `None` when the page isn't there.
pub fn render_filled(ir: &SiteIr, index: usize, fill: &PageFill, judge: &dyn Judge) -> Option<Result<Filled, ExportError>> {
    let page = ir.pages.get(index)?;
    Some(html::render_page_filled(ir, page, fill, judge))
}

/// The state of a fill in progress, kept by the writer.
pub(crate) struct Filling<'a> {
    pub fill: &'a PageFill,
    pub judge: &'a dyn Judge,
    /// The row being drawn, inside a repeat.
    pub row: Option<&'a Row>,
    pub repeats_seen: usize,
    pub cut: bool,
    pub refused: usize,
    /// The tag of the element being written, to refuse a hole where it may not stand.
    pub raw_text: bool,
}

impl<'a> Filling<'a> {
    pub fn new(fill: &'a PageFill, judge: &'a dyn Judge) -> Self {
        Self { fill, judge, row: None, repeats_seen: 0, cut: false, refused: 0, raw_text: false }
    }

    /// The value a hole of this name reads here: the row being drawn, else the page.
    pub fn value(&self, name: &str) -> Option<&'a Shown> {
        match self.row {
            Some(row) => row.get(name),
            None => self.fill.page.get(name),
        }
    }

    /// The text of the hole `name`, as markup: empty for none.
    pub fn hole(&self, name: &str) -> Result<String, ExportError> {
        if self.raw_text {
            return Err(ExportError::Fill("a hole stands inside script or style".to_owned()));
        }
        Ok(self.value(name).map(text_html).unwrap_or_default())
    }

    /// The attribute `attr` of an element: its value escaped for an attribute, or `None` when the value is missing or fails the rule
    /// (counted, so the caller logs it).
    pub fn address(&mut self, attr: crate::ir::Attr, name: &str) -> Option<String> {
        let value = self.value(name)?.text.as_str();
        let ok = match attr {
            crate::ir::Attr::Href => path_on_site(value) || (value.len() <= MAX_ADDRESS && value.starts_with("https://") && self.judge.url_ok(value)),
            crate::ir::Attr::Src => path_on_site(value) && self.judge.file_ok(value),
        };
        if ok {
            Some(escape(value))
        } else {
            self.refused = self.refused.saturating_add(1);
            None
        }
    }
}

/// The `?param=id` of a "More" link, the id percent-encoded.
pub(crate) fn more_href(param: &str, id: &str) -> String {
    let mut out = format!("?{}=", escape(param));
    for b in id.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// Whether the element is a hole to fill; used by the writer's one-line form.
pub(crate) fn is_hole(el: &ElementIr) -> bool {
    matches!(el.data, Some(crate::ir::Data::Hole(_)))
}
