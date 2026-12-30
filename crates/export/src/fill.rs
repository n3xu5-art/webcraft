//! Filling a page that shows data (WC-28b, `docs/design.md` §24.1): the one place a stored value becomes HTML.
//!
//! **The approach.** [`crate::site_ir_fill`] builds the page's tree with holes, repeats and addresses as typed data
//! ([`crate::ir::Data`]) on the elements that carry them. The writer here is the export's own HTML writer
//! ([`crate::html`]) with hooks for those three things, so the page is written by the one writer there is, and no markup is ever
//! read to find where a value goes: a value is only ever put where the tree says a hole is.
//!
//! **Values.** Every value is text-escaped ([`craft_html::escape`], which also escapes `'`), or for an address attribute-escaped after
//! the address rule ([`path_on_site`], and for a link an address of another site that the caller's [`Judge`] accepts). A long text keeps its line
//! breaks as `<br>` and nothing else is interpreted. A value that fails the address rule draws no attribute, and is counted
//! ([`Filled::refused_addresses`]) so the caller can log one line (never the value). A hole never stands in `script`, `style` or any
//! attribute but `href`, `src` and what a form's field starts from (`value`, `checked`, `selected`): the model's content rules already see to that, and the writer refuses the page if a tree ever asked
//! otherwise ([`crate::ExportError::Fill`]). A text that the designer has shown as Markdown (WC-48) becomes elements first, by
//! [`crate::markdown::written`], and those are written by the same writer.
//!
//! **Limits.** A page is cut short past [`MAX_OUTPUT`] bytes, or what the judge says ([`Judge::most_bytes`]) (the rows left out are one "More" link away). It may have any number of
//! repeats, and a repeat any number of rows, unless the designer or the operator sets a limit.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use craft_html::escape;
use webcraft_model::{FilterBy, Literal};

use crate::ExportError;
use crate::html;
use crate::ir::{Attr, Data, ElementIr, Node, SiteIr, When};
use crate::markdown::Leads;

/// The most bytes of a filled page written before it is cut short (1 MiB).
pub const MAX_OUTPUT: usize = 1024 * 1024;
/// How many bytes of a page's most a byte of a visitor's Markdown counts as, on top of what is written for it: a text can take long to read and
/// come to nothing.
pub(crate) const MARKDOWN_COST: usize = 4;
/// The words a page ends with when it was cut short.
pub const CUT_SHORT: &str = "This page is longer than the site shows at once, so it was cut short. Use the More link to see the rest.";
/// The words of the link to the next rows.
pub const MORE: &str = "More";

/// One value to show: its text as it is stored or formatted ([`show_number`], yes or no), and whether its line breaks are kept.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shown {
    pub text: String,
    /// A long text: each line break is written as `<br>`.
    pub long: bool,
    /// A sealed message (`docs/design.md` §27.6, WC-35b): when its text is an ASCII-armoured OpenPGP message, it is offered as an
    /// `.asc` file too, a link whose address is the message itself, so it reaches only those who may read the page. A sealed picture
    /// (§47.3) is the address it is fetched at, and the link is all there is of it.
    pub sealed: bool,
    /// A day or a moment as people write it in the site's language ("January 8, 2027"): a hole shows this, in a `time` element that keeps `text`
    /// for machines. A form's field and an address take `text`.
    pub date: Option<String>,
    /// A picture a visitor sent (WC-48): how wide and how high it is, so that a page doesn't move when it comes.
    pub size: Option<(u32, u32)>,
}

impl Shown {
    /// What a person reads.
    pub fn read(&self) -> &str {
        self.date.as_deref().unwrap_or(&self.text)
    }
}

/// The first line of an ASCII-armoured OpenPGP message.
const ARMOUR: &str = "-----BEGIN PGP MESSAGE-----";

/// The words of the link that offers a sealed message as a file.
const SEALED_LINK: &str = "Sealed message (.asc)";
/// Those of the link that offers a sealed picture.
const SEALED_PICTURE_LINK: &str = "Sealed picture (.gpg)";

/// The link that offers a sealed message as a file named `file`: a `data:` address, every byte but a letter or a digit
/// percent-encoded, so nothing in it can end the attribute. `None` when the text isn't an armoured message.
///
/// [`crate::runs_code`] refuses `data:` for an address a person writes, since `data:text/html` runs. This one is never written by a
/// person: its type is always `application/pgp-encrypted`, which no browser runs, and `download` makes it a file. Serving it from a
/// path of its own would need a second gate for who may read it; this way the page's own gate is the only one.
fn sealed_link(text: &str, file: &str) -> Option<String> {
    if !text.trim_start().starts_with(ARMOUR) || !text.is_ascii() {
        return None;
    }
    let mut href = String::with_capacity(text.len() + text.len() / 4 + 40);
    href.push_str("data:application/pgp-encrypted,");
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() {
            href.push(char::from(b));
        } else {
            let _ = write!(href, "%{b:02X}");
        }
    }
    Some(format!("<a href=\"{href}\" download=\"{}\" type=\"application/pgp-encrypted\">{}</a><br>", escape(file), escape(SEALED_LINK)))
}

/// The file name a sealed value of the field `name` is offered under: `<name>-<id>.<ending>` when the row's id is plain, else `<name>.<ending>`.
fn sealed_file(name: &str, id: Option<&str>, ending: &str) -> String {
    let plain = |t: &str| !t.is_empty() && t.len() <= 64 && t.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    let name = if plain(name) { name } else { "sealed" };
    match id.filter(|i| plain(i)) {
        Some(id) => format!("{name}-{id}.{ending}"),
        None => format!("{name}.{ending}"),
    }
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
    /// A repeat grouped by month (#206e): for each row that starts a group, its index in `rows` and the group's heading, which is
    /// written before the row as a heading of [`Rows::level`]. Empty for a repeat that isn't grouped.
    pub heads: Vec<(usize, String)>,
    /// The level of the group headings, 2 to 6 (anything else is written as the nearer of the two).
    pub level: u8,
    /// The words of a repeat with no rows (WC-38e), if it has any.
    pub empty: Option<String>,
}

/// What a page is filled with.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageFill {
    /// The document's title, with its values in it. Empty for the title the export gives the page.
    pub title: String,
    /// What a hole outside every repeat reads: the page's inputs, or on an item page its row (with `id`).
    pub page: Row,
    /// The rows of each repeat, by the repeat's path in the page ([`crate::ir::ElementIr::path`]). A repeat with no entry draws no rows.
    pub repeats: BTreeMap<Vec<usize>, Rows>,
    /// The month grid of the page (#206f), by its path. A grid with no entry draws nothing.
    pub grids: BTreeMap<Vec<usize>, Grid>,
    /// What each part that `serve` draws shows (WC-36), by its path. A part with no entry draws nothing.
    pub served: BTreeMap<Vec<usize>, Vec<crate::served::Block>>,
    /// The rows each choice list offers (WC-38d), by its path: each row's id and its words, in order.
    pub options: BTreeMap<Vec<usize>, Vec<(String, String)>>,
    /// The number each total comes to (WC-38e), as text, by its path.
    pub totals: BTreeMap<Vec<usize>, String>,
    /// The id of whoever is signed in, on a page that isn't for anyone.
    pub asking: Option<String>,
}

/// The words of the link to the month before.
pub const PREVIOUS_MONTH: &str = "Previous month";
/// The words of the link to the month after.
pub const NEXT_MONTH: &str = "Next month";

/// A month as a calendar (#206f, `docs/design.md` §36.4): what `serve` worked out, which [`grid_lines`] writes as a table.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Grid {
    /// The month and year, in the site's language: the table's caption.
    pub caption: String,
    /// The month before and the month after, as year and month (1 to 12): the `?month=` links.
    pub prev: (i64, u8),
    pub next: (i64, u8),
    /// The weekdays in the order the site's language starts its week, each as (short name, full name).
    pub weekdays: Vec<(String, String)>,
    /// One row a week: seven cells, `None` for a day of the month before or after.
    pub weeks: Vec<[Option<Day>; 7]>,
}

/// One day of a [`Grid`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Day {
    /// Its number in the month, 1 to 31.
    pub number: u8,
    /// Whether it is today, in the site's time zone.
    pub today: bool,
    /// Every event on the day, in order: the address of its item page and its name.
    pub events: Vec<(String, String)>,
}

/// The weeks of a month for a [`Grid`]: `days` days (28 to 31), the first in column `lead` (0 to 6, in the site's week order), `today`
/// marked if it is in the month, and each event (its day, address and name, in the order they come) put on its day, every one of them.
/// `serve` and the rating run's fixture both lay a month out with this.
pub fn lay_out_month(lead: usize, days: u8, today: Option<u8>, events: impl IntoIterator<Item = (u8, String, String)>) -> Vec<[Option<Day>; 7]> {
    let mut cells: Vec<Day> = (1..=days).map(|number| Day { number, today: today == Some(number), events: Vec::new() }).collect();
    for (day, href, name) in events {
        if let Some(cell) = usize::from(day).checked_sub(1).and_then(|i| cells.get_mut(i)) {
            cell.events.push((href, name));
        }
    }
    let mut weeks = Vec::new();
    let mut week: [Option<Day>; 7] = Default::default();
    let mut column = lead.min(6);
    for cell in cells {
        if let Some(slot) = week.get_mut(column) {
            *slot = Some(cell);
        }
        column += 1;
        if column == 7 {
            weeks.push(std::mem::take(&mut week));
            column = 0;
        }
    }
    if column > 0 {
        weeks.push(week);
    }
    weeks
}

/// `?month=2026-11`.
fn month_href((year, month): (i64, u8)) -> String {
    format!("?month={year:04}-{:02}", month.clamp(1, 12))
}

/// The lines of a month grid, unindented: the two month links, then the table. Every text is escaped; an event's address is written only
/// if it is a path on the site ([`path_on_site`]), else the event is its name alone.
pub fn grid_lines(grid: &Grid) -> Vec<String> {
    let mut out = Vec::with_capacity(grid.weeks.len().saturating_mul(8).saturating_add(8));
    out.push(format!(
        "<p><a href=\"{}\">{}</a> <a href=\"{}\">{}</a></p>",
        month_href(grid.prev),
        escape(PREVIOUS_MONTH),
        month_href(grid.next),
        escape(NEXT_MONTH)
    ));
    out.push("<table>".to_owned());
    out.push(format!("  <caption>{}</caption>", escape(&grid.caption)));
    let heads: String = grid
        .weekdays
        .iter()
        .map(|(short, full)| format!("<th scope=\"col\"><abbr title=\"{}\">{}</abbr></th>", escape(full), escape(short)))
        .collect();
    out.push(format!("  <thead><tr>{heads}</tr></thead>"));
    out.push("  <tbody>".to_owned());
    for week in &grid.weeks {
        out.push("    <tr>".to_owned());
        for cell in week {
            let Some(day) = cell else {
                out.push("      <td></td>".to_owned());
                continue;
            };
            let current = if day.today { " aria-current=\"date\"" } else { "" };
            let mut line = format!("      <td{current}>{}", day.number);
            if !day.events.is_empty() {
                line.push_str("<ul>");
                for (href, name) in &day.events {
                    if path_on_site(href) {
                        let _ = write!(line, "<li><a href=\"{}\">{}</a></li>", escape(href), escape(name));
                    } else {
                        let _ = write!(line, "<li>{}</li>", escape(name));
                    }
                }
                line.push_str("</ul>");
            }
            line.push_str("</td>");
            out.push(line);
        }
        out.push("    </tr>".to_owned());
    }
    out.push("  </tbody>".to_owned());
    out.push("</table>".to_owned());
    out
}

/// The checks only the caller can make: an address of another site that parses, and a file the site has.
pub trait Judge {
    /// The host this value leads to as a browser reads it, if it may be a link's address, given that it is not a path on the site: an `https://`
    /// or `http://` address that parses. An onion site and many an old one have only the second.
    fn host(&self, value: &str) -> Option<String>;
    /// Whether this path on the site is a file the site serves (the source of an image).
    fn file_ok(&self, path: &str) -> bool;
    /// The most bytes of rows a page is written with before it is cut short: [`MAX_OUTPUT`] unless the server's operator says
    /// otherwise (`pages.bytes` in serve's `limits.toml`; `usize::MAX` for no limit).
    fn most_bytes(&self) -> usize {
        MAX_OUTPUT
    }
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
    if let Some(date) = &shown.date {
        return format!("<time datetime=\"{}\">{}</time>", escape(&shown.text), escape(date));
    }
    // No line of a sealed message is an ordinary word, the short last one included.
    let whole = if shown.sealed { PART } else { LONG_WORD };
    let escape = |text: &str| words(text, whole).iter().map(|part| escape(part)).collect::<Vec<_>>().join("<wbr>");
    if !shown.long {
        return escape(&shown.text);
    }
    let unified = shown.text.replace("\r\n", "\n").replace('\r', "\n");
    unified.split('\n').map(escape).collect::<Vec<_>>().join("<br>")
}

/// A word of ASCII longer than this may be broken: a web address, or a row's id. Ordinary words are shorter.
const LONG_WORD: usize = 30;
/// The longest part of one, which fits a phone beside its margins, even in wide letters.
const PART: usize = 16;

/// `text` cut where a word longer than `whole` may be broken, so that it can't push the page wider than the screen. Only ASCII is counted: other
/// scripts break by their own rules, and a cut could part a letter from its marks.
fn words(text: &str, whole: usize) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut from = 0;
    let mut end = 0;
    for word in text.split_inclusive(|c: char| !c.is_ascii_graphic()) {
        let start = end;
        end += word.len();
        let letters = word.trim_end_matches(|c: char| !c.is_ascii_graphic()).len();
        if letters > whole {
            for cut in (PART..letters).step_by(PART) {
                parts.push(&text[from..start + cut]);
                from = start + cut;
            }
        }
    }
    parts.push(&text[from..]);
    parts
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
    pub cut: bool,
    pub refused: usize,
    /// What reading Markdown has cost so far, in bytes of page: [`MARKDOWN_COST`] for each byte read.
    pub read: usize,
    /// The tag of the element being written, to refuse a hole where it may not stand.
    pub raw_text: bool,
}

impl<'a> Filling<'a> {
    pub fn new(fill: &'a PageFill, judge: &'a dyn Judge) -> Self {
        Self { fill, judge, row: None, cut: false, refused: 0, read: 0, raw_text: false }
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
        let Some(shown) = self.value(name) else { return Ok(String::new()) };
        let link = if shown.sealed {
            let id = self.value("id").map(|v| v.text.as_str());
            if path_on_site(&shown.text) {
                let file = escape(&sealed_file(name, id, "gpg"));
                return Ok(format!("<a href=\"{}\" download=\"{file}\">{}</a>", escape(&shown.text), escape(SEALED_PICTURE_LINK)));
            }
            sealed_link(&shown.text, &sealed_file(name, id, "asc")).unwrap_or_default()
        } else {
            String::new()
        };
        Ok(link + &text_html(shown))
    }

    /// What stands in place of `el` as markup, when it is a hole or a total.
    pub fn in_place(&self, el: &ElementIr) -> Option<Result<String, ExportError>> {
        match &el.data {
            Some(Data::Hole(hole)) if hole.when.is_some() => Some(Ok(String::new())),
            Some(Data::Hole(hole)) => Some(self.hole(&hole.name)),
            Some(Data::Total) => Some(Ok(self.fill.totals.get(&el.path).map(|t| escape(t)).unwrap_or_default())),
            _ => None,
        }
    }

    /// Whether `el` is left out because a hole it holds needs a value and has none, or has another than it asks for. So is an image with no picture
    /// here, and the figure it stands in.
    pub fn lacks(&self, el: &ElementIr) -> bool {
        let no_picture = |el: &ElementIr| matches!(&el.data, Some(Data::Attr(hole)) if hole.attr == Attr::Src && self.value(&hole.name).is_none_or(|v| v.text.is_empty()));
        if no_picture(el) || (el.tag == "figure" && el.children.iter().any(|c| matches!(c, Node::Element(c) if no_picture(c)))) {
            return true;
        }
        el.children.iter().any(|child| match child {
            Node::Element(ElementIr { data: Some(Data::Hole(hole)), .. }) => {
                let text = self.value(&hole.name).map_or("", |v| v.text.as_str());
                (hole.needed && text.is_empty()) || hole.when.as_ref().is_some_and(|by| !self.passes(text, by))
            }
            _ => false,
        })
    }

    /// Whether the value shown as `text` is what a hole's `when` asks for.
    fn passes(&self, text: &str, when: &When) -> bool {
        match when {
            When::Is(value) => value == text,
            When::IsNot(value) => value != text,
            When::Asking => self.fill.asking.as_deref().is_some_and(|id| id == text),
        }
    }

    /// What a text area starts with, as its content: every line break a character reference, so the page stays one line for each element, and
    /// one more first, which HTML leaves out.
    pub fn starting_text(&self, name: &str) -> String {
        let text = self.value(name).map_or("", |v| v.text.as_str()).replace("\r\n", "\n").replace('\r', "\n");
        if text.is_empty() { text } else { format!("&#10;{}", escape(&text).replace('\n', "&#10;")) }
    }

    /// `source`, a visitor's Markdown, as the elements it is written as, under a heading of level `under` ([`crate::markdown::written`]).
    pub fn markdown(&self, source: &str, under: u8, path: &[usize]) -> Vec<Node> {
        crate::markdown::written(source, under, path, &|to| self.leads(to))
    }

    /// Where a link to `value` leads: to a path on the site, or to another site whose address the judge accepts.
    fn leads(&self, value: &str) -> Leads {
        if path_on_site(value) {
            return Leads::Here;
        }
        let web = value.len() <= MAX_ADDRESS && ["https://", "http://"].iter().any(|s| value.starts_with(s));
        web.then(|| self.judge.host(value)).flatten().map_or(Leads::Nowhere, Leads::To)
    }

    /// The options of the choice list at `path`, one a line, the one that is the value of `from` chosen. A value that is no row's here (it is
    /// gone, or the operator's limit left it out) stays chosen as itself, so a form sent as it was opened never changes it to another row.
    pub fn option_lines(&self, path: &[usize], from: Option<&str>) -> Vec<String> {
        let rows = self.fill.options.get(path).map(Vec::as_slice).unwrap_or_default();
        let chosen = from.and_then(|name| self.value(name)).map(|v| v.text.as_str()).filter(|id| !id.is_empty());
        let kept = chosen.filter(|id| !rows.iter().any(|(row, _)| row == id));
        let line = |id: &str, words: &str| {
            let selected = if chosen == Some(id) { " selected" } else { "" };
            format!("<option value=\"{}\"{selected}>{}</option>", escape(id), escape(words))
        };
        kept.iter().map(|id| line(id, id)).chain(rows.iter().map(|(id, words)| line(id, words))).collect()
    }

    /// The words for an image, each name between braces its value here, escaped for an attribute.
    pub fn alt(&self, words: &str) -> String {
        let put = |part| match part {
            Ok(words) => words,
            Err(name) => self.value(name).map_or("", Shown::read),
        };
        let words: String = webcraft_model::text_parts(words).into_iter().map(put).collect();
        // Where a value is missing, what set it apart goes too, as in a page's title.
        escape(words.trim_matches([' ', ':', '-', '|', ',']))
    }

    /// The attribute `attr` of an element: its value escaped for an attribute, or `None` when the value is missing or fails the rule
    /// (counted, so the caller logs it).
    pub fn attr(&mut self, hole: &crate::ir::AttrHole) -> Option<String> {
        let shown = self.value(&hole.name)?;
        if matches!(hole.attr, Attr::Checked | Attr::Selected) {
            return (shown.text == hole.lead).then(String::new);
        }
        let value = format!("{}{}", hole.lead, shown.text);
        let value = value.as_str();
        let ok = match hole.attr {
            Attr::Href => !matches!(self.leads(value), Leads::Nowhere),
            Attr::Src => path_on_site(value) && self.judge.file_ok(value),
            _ => true,
        };
        if ok {
            Some(escape(value))
        } else {
            self.refused = self.refused.saturating_add(1);
            None
        }
    }
}

/// A hole's condition, its value written as a page shows it. The model refuses every other kind of filter.
pub(crate) fn when(by: &FilterBy) -> When {
    let text = |value: &Literal| match value {
        Literal::Text(t) => t.clone(),
        Literal::Number(n) => show_number(*n),
        Literal::Bool(b) => (if *b { "yes" } else { "no" }).to_owned(),
    };
    match by {
        FilterBy::Is(value) => When::Is(text(value)),
        FilterBy::IsNot(value) => When::IsNot(text(value)),
        _ => When::Asking,
    }
}

/// The name in [`PageFill::page`] of what a visitor typed in the search input `input` (WC-38f): no field or input of a page can have it.
pub fn typed(input: &str) -> String {
    format!("?{input}")
}

/// The `?param=id` of a "More" link, and after it what was searched for ([`typed`]), each value percent-encoded.
pub(crate) fn more_href(param: &str, id: &str, page: &Row) -> String {
    let mut out = format!("?{}=", escape(param));
    let value = |out: &mut String, text: &str| {
        for b in text.bytes() {
            if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
                out.push(char::from(b));
            } else {
                let _ = write!(out, "%{b:02X}");
            }
        }
    };
    value(&mut out, id);
    for (name, text) in page.iter().filter_map(|(name, v)| Some((name.strip_prefix('?')?, &v.text))) {
        let _ = write!(out, "&amp;{}=", escape(name));
        value(&mut out, text);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Nothing;

    impl Judge for Nothing {
        fn host(&self, _: &str) -> Option<String> {
            None
        }
        fn file_ok(&self, _: &str) -> bool {
            false
        }
    }

    const MESSAGE: &str = "-----BEGIN PGP MESSAGE-----\n\nwV4D+abc/1=\n=AbCd\n-----END PGP MESSAGE-----\n";

    #[test]
    fn the_row_a_choice_list_holds_stays_chosen_and_every_word_is_text() {
        let mut fill = page(&[("who", "b", false)]);
        let rows = |ids: &[&str]| ids.iter().map(|id| ((*id).to_owned(), format!("<{id}>"))).collect();
        fill.options.insert(vec![0], rows(&["a", "b"]));
        let lines = |fill: &PageFill, from| Filling::new(fill, &Nothing).option_lines(&[0], from);
        assert_eq!(lines(&fill, Some("who")), ["<option value=\"a\">&lt;a&gt;</option>", "<option value=\"b\" selected>&lt;b&gt;</option>"]);
        assert!(!lines(&fill, None).concat().contains("selected"));
        // Its row isn't among them: it is kept, not changed to the first.
        fill.options.insert(vec![0], rows(&["a"]));
        assert_eq!(lines(&fill, Some("who"))[0], "<option value=\"b\" selected>b</option>");
    }

    fn page(row: &[(&str, &str, bool)]) -> PageFill {
        let mut fill = PageFill::default();
        for (name, text, sealed) in row {
            fill.page.insert((*name).to_owned(), Shown { text: (*text).to_owned(), long: true, sealed: *sealed, date: None, size: None });
        }
        fill
    }

    #[test]
    fn a_sealed_message_is_offered_as_an_asc_file_named_by_its_row() {
        let fill = page(&[("tip", MESSAGE, true), ("id", "0123456789abcdef0123456789abcdef", false)]);
        let html = Filling::new(&fill, &Nothing).hole("tip").expect("a hole");
        let link = html.split("</a>").next().expect("a link");
        assert!(
            link.starts_with(
                "<a href=\"data:application/pgp-encrypted,%2D%2D%2D%2D%2DBEGIN%20PGP%20MESSAGE%2D%2D%2D%2D%2D%0A%0AwV4D%2Babc%2F1%3D%0A"
            ),
            "{html}"
        );
        assert!(link.contains("download=\"tip-0123456789abcdef0123456789abcdef.asc\""), "{html}");
        assert!(link.ends_with(">Sealed message (.asc)"), "{html}");
        // The text is still there to copy, as before.
        assert!(html.ends_with("-----BEGIN PGP MESSAGE-----<br><br>wV4D+abc/1=<br>=AbCd<br>-----END PGP MESSAGE-----<br>"), "{html}");
    }

    #[test]
    fn nothing_in_the_address_can_end_the_attribute() {
        let odd = format!("{MESSAGE}\"><script>x</script>");
        let fill = page(&[("tip", &odd, true)]);
        let html = Filling::new(&fill, &Nothing).hole("tip").expect("a hole");
        let href = html.split('"').nth(1).expect("the address");
        assert!(href.bytes().all(|b| b.is_ascii_alphanumeric() || b"%:/,-".contains(&b)), "{href}");
        assert!(!html.contains("<script>"), "{html}");
        assert!(html.contains("download=\"tip.asc\""), "no id, so the field's name alone: {html}");
    }

    #[test]
    fn a_long_word_may_be_broken_and_an_ordinary_one_may_not() {
        let shown = |text: &str| text_html(&Shown { text: text.to_owned(), ..Shown::default() });
        for whole in ["", "Donaudampfschifffahrtsgesell", "two words, each short", &"é".repeat(40), &"a ".repeat(40)] {
            assert_eq!(shown(whole), whole);
        }
        let address = format!("see https://example.org/{} soon", "a".repeat(20));
        assert_eq!(shown(&address), "see https://example.<wbr>org/aaaaaaaaaaaa<wbr>aaaaaaaa soon");
        let sealed = Shown { text: "a".repeat(28), long: true, sealed: true, date: None, size: None };
        assert_eq!(text_html(&sealed), format!("{}<wbr>{}", "a".repeat(16), "a".repeat(12)));
        // A cut never lands inside an escaped character.
        assert_eq!(shown(&"&".repeat(31)), format!("{}<wbr>{}", "&amp;".repeat(16), "&amp;".repeat(15)));
    }

    #[test]
    fn a_sealed_picture_is_a_link_to_its_file_and_nothing_else() {
        let fill = page(&[("id", "ab12", false), ("photo", "/_webcraft/pictures/00ff.gpg", true)]);
        let html = Filling::new(&fill, &Nothing).hole("photo").expect("a hole");
        assert_eq!(html, "<a href=\"/_webcraft/pictures/00ff.gpg\" download=\"photo-ab12.gpg\">Sealed picture (.gpg)</a>");
        assert_eq!(Filling::new(&page(&[("photo", "", true)]), &Nothing).hole("photo").expect("a hole"), "");
    }

    #[test]
    fn only_an_armoured_sealed_message_gets_a_link() {
        for (text, sealed) in [(MESSAGE, false), ("not sealed at all", true), ("-----BEGIN PGP MESSAGE-----\né", true)] {
            let fill = page(&[("tip", text, sealed)]);
            let html = Filling::new(&fill, &Nothing).hole("tip").expect("a hole");
            assert!(!html.contains("<a "), "{text:?} {sealed}: {html}");
        }
    }

    #[test]
    fn a_month_grid_escapes_every_text_and_links_only_to_a_path_on_the_site() {
        let day = |number, events: Vec<(&str, &str)>| {
            Some(Day { number, today: false, events: events.into_iter().map(|(h, n)| (h.to_owned(), n.to_owned())).collect() })
        };
        let mut week: [Option<Day>; 7] = Default::default();
        week[0] = day(1, vec![("/event/1", "<b>Fair</b>"), ("javascript:alert(1)", "Trap"), ("//elsewhere.example/x", "Away")]);
        week[1] = Some(Day { number: 2, today: true, events: vec![] });
        let grid = Grid {
            caption: "December <2026>".into(),
            prev: (2026, 11),
            next: (2027, 1),
            weekdays: vec![("M\"on".into(), "Mon<day>".into())],
            weeks: vec![week],
        };
        let html = grid_lines(&grid).join("\n");
        assert!(html.contains("<caption>December &lt;2026&gt;</caption>"), "{html}");
        assert!(html.contains("<abbr title=\"Mon&lt;day&gt;\">M&quot;on</abbr>"), "{html}");
        assert!(html.contains("<li><a href=\"/event/1\">&lt;b&gt;Fair&lt;/b&gt;</a></li><li>Trap</li><li>Away</li>"), "{html}");
        assert!(html.contains("<td aria-current=\"date\">2</td>"), "{html}");
        assert!(html.contains("?month=2026-11") && html.contains("?month=2027-01"), "{html}");
        assert!(!html.contains("javascript:") && !html.contains("elsewhere"), "{html}");
    }

    #[test]
    fn a_link_to_a_row_is_a_path_on_the_site_and_a_hidden_value_is_escaped() {
        use crate::ir::Attr;
        let fill = page(&[("id", "ab12", false), ("odd", "\"><b>", false), ("away", "/elsewhere.example", false)]);
        let mut f = Filling::new(&fill, &Nothing);
        let hole = |attr, lead: &str, name: &str| crate::ir::AttrHole { attr, lead: lead.to_owned(), name: name.to_owned(), alt: None };
        assert_eq!(f.attr(&hole(Attr::Href, "/contact/", "id")).as_deref(), Some("/contact/ab12"));
        assert_eq!(f.attr(&hole(Attr::Href, "/", "away")), None, "never another origin");
        assert_eq!(f.attr(&hole(Attr::Href, "/contact/", "gone")), None, "no row, no link");
        assert_eq!(f.refused, 1, "a missing value isn't a refused one");
        assert_eq!(f.attr(&hole(Attr::Value, "", "odd")).as_deref(), Some("&quot;&gt;&lt;b&gt;"));
    }

    #[test]
    fn a_file_name_takes_only_plain_names_and_ids() {
        assert_eq!(sealed_file("tip", Some("ab12"), "asc"), "tip-ab12.asc");
        assert_eq!(sealed_file("tip", Some("../x"), "asc"), "tip.asc");
        assert_eq!(sealed_file("a b", None, "gpg"), "sealed.gpg");
    }
}
