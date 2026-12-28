//! Forms (WC-13a, `docs/design.md` §11.4 and §16.2): `form`, `label`, `input` (its types), `textarea`, `select` with
//! `option`s and a submit button. What the model can make impossible it does, in [`crate::content`] (where each may
//! stand: controls and labels only inside a form, never a form inside a form, an `option` only in a `select`, one
//! control in a label), and what is left, the values and the references between elements, is judged here, once, for
//! every site that is read, edited or written:
//!
//! - **Names and ids** are 1 to [`MAX_IDENT_CHARS`] of `A-Z a-z 0-9 - _`, so they can never carry markup or a space.
//!   A control's `id` is unique on its page; its `name` is what the form sends.
//! - **A label's `for` is a reference**, not text: it names the `id` of a control (not a hidden one) of the same form,
//!   or nothing; a label that wraps its control doesn't also point at one.
//! - **Fields apply to the kinds they belong to:** a placeholder to text, email, url, tel and number; `min` and `max`
//!   to number (a number) and date (a day, `YYYY-MM-DD`, read by chrono); a radio and a hidden field have a value; a
//!   hidden field is never required.
//! - **Radios with one name form a group**, and checkboxes may; the members have different values, and a name used by
//!   a group is used by nothing else in its form.
//! - **An action** is a path on the site's own server (`/contact`), or empty for "not set", which the check reports.
//!
//! Whether a control has a label, whether a form can be sent (a submit button, an action) and whether a select has
//! options are things a designer can be part-way through, so they are [problems](../../webcraft-export), not refusals.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};

use crate::{Element, Site, Tag};

/// The longest name or id, in characters.
pub const MAX_IDENT_CHARS: usize = 64;
/// The longest placeholder, in characters.
pub const MAX_PLACEHOLDER_CHARS: usize = 200;
/// The longest value (a default, or what an option or a radio sends), in characters.
pub const MAX_VALUE_CHARS: usize = 1000;
/// The longest form action, in bytes.
pub const MAX_ACTION_BYTES: usize = 2048;

/// What an `input` is for. Each is the HTML `type` of the same name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InputKind {
    Text,
    Email,
    Url,
    Tel,
    Number,
    Date,
    Checkbox,
    Radio,
    /// A picture the reader chooses from their device or takes (WC-48, `docs/design.md` §47.2).
    Picture,
    /// A value the form sends that the reader doesn't see. It is never labelled, never required.
    Hidden,
}

impl InputKind {
    /// Every kind, in the order a person is offered them.
    pub const ALL: [InputKind; 10] = [
        InputKind::Text,
        InputKind::Email,
        InputKind::Url,
        InputKind::Tel,
        InputKind::Number,
        InputKind::Date,
        InputKind::Checkbox,
        InputKind::Radio,
        InputKind::Picture,
        InputKind::Hidden,
    ];

    /// The HTML `type` attribute.
    pub fn html(self) -> &'static str {
        match self {
            InputKind::Text => "text",
            InputKind::Email => "email",
            InputKind::Url => "url",
            InputKind::Tel => "tel",
            InputKind::Number => "number",
            InputKind::Date => "date",
            InputKind::Checkbox => "checkbox",
            InputKind::Radio => "radio",
            InputKind::Picture => "file",
            InputKind::Hidden => "hidden",
        }
    }

    /// The kind an HTML `type` names, or `None` for one the model doesn't have.
    pub fn from_html(word: &str) -> Option<InputKind> {
        InputKind::ALL.into_iter().find(|k| k.html() == word.to_ascii_lowercase())
    }

    /// Whether a reader types text into it, so it has a placeholder.
    pub fn has_placeholder(self) -> bool {
        matches!(self, InputKind::Text | InputKind::Email | InputKind::Url | InputKind::Tel | InputKind::Number)
    }

    /// Whether it has a smallest and a largest.
    pub fn has_range(self) -> bool {
        matches!(self, InputKind::Number | InputKind::Date)
    }

    /// Whether a reader can fill it in, and so it needs a label: every kind but a hidden one.
    pub fn is_visible(self) -> bool {
        self != InputKind::Hidden
    }
}

/// Whether `s` is one line of text with no control characters.
fn one_line(s: &str) -> bool {
    !s.chars().any(char::is_control)
}

/// Whether `text` can be a `name` or an `id`, or why not (a sentence).
pub fn ident_ok(what: &str, text: &str) -> Result<(), String> {
    if text.is_empty() || text.chars().count() > MAX_IDENT_CHARS {
        return Err(format!("a {what} is 1 to {MAX_IDENT_CHARS} characters"));
    }
    if !text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        return Err(format!("the {what} {text:?} can only use letters, digits, - and _"));
    }
    Ok(())
}

/// Whether `action` can be a form's action, or why not (a sentence): empty (not set), or a path on the site's own
/// server that starts with one `/`, with no scheme, no address, no query, no space and no quote.
pub fn action_ok(action: &str) -> Result<(), String> {
    if action.is_empty() {
        return Ok(());
    }
    if action.len() > MAX_ACTION_BYTES {
        return Err(format!("a form's action is at most {MAX_ACTION_BYTES} characters"));
    }
    if !action.starts_with('/') || action.starts_with("//") {
        return Err(format!("the action {action:?} isn't a path on this site's server, like /contact"));
    }
    if action.chars().any(|c| c.is_control() || c.is_whitespace() || "\"'<>\\?#`".contains(c)) {
        return Err(format!("the action {action:?} has a character a path can't have; it is a path like /contact, with no query"));
    }
    Ok(())
}

/// A day written `YYYY-MM-DD`, read through chrono, and written back the same.
fn date_ok(text: &str) -> bool {
    NaiveDate::parse_from_str(text, "%Y-%m-%d").is_ok_and(|d| d.format("%Y-%m-%d").to_string() == text)
}

/// A number HTML reads as it is written: no spaces, finite.
fn number_ok(text: &str) -> Option<f64> {
    if text.is_empty() || text.trim() != text {
        return None;
    }
    text.parse::<f64>().ok().filter(|n| n.is_finite())
}

/// A day or a number to compare, for `min` against `max`; `None` when it isn't one.
fn ordered(kind: InputKind, text: &str) -> Option<f64> {
    match kind {
        InputKind::Number => number_ok(text),
        InputKind::Date => NaiveDate::parse_from_str(text, "%Y-%m-%d").ok().map(|d| f64::from(d.num_days_from_ce())),
        _ => None,
    }
}

/// The fields of an `input` as one thing to judge.
pub struct InputFields<'a> {
    pub kind: InputKind,
    pub name: &'a str,
    pub id: Option<&'a str>,
    pub required: bool,
    pub placeholder: Option<&'a str>,
    pub value: Option<&'a str>,
    pub min: Option<&'a str>,
    pub max: Option<&'a str>,
    /// The hole the field starts from.
    pub from: Option<&'a str>,
}

/// The sentence for why an `input`'s fields can't be used, or `None`.
pub fn input_error(f: &InputFields<'_>) -> Option<String> {
    let kind = f.kind;
    if let Err(why) = ident_ok("name", f.name) {
        return Some(why);
    }
    if let Some(id) = f.id
        && let Err(why) = ident_ok("id", id)
    {
        return Some(why);
    }
    if kind == InputKind::Hidden && f.required {
        return Some("a hidden field can't be required: nobody fills it in".to_owned());
    }
    if kind == InputKind::Hidden && f.id.is_some() {
        return Some("a hidden field has no id: nothing can be labelled by pointing at it".to_owned());
    }
    if let Some(p) = f.placeholder {
        if !kind.has_placeholder() {
            return Some(format!("a {} field has no placeholder", kind.html()));
        }
        if !one_line(p) || p.chars().count() > MAX_PLACEHOLDER_CHARS {
            return Some(format!("a placeholder is one line of at most {MAX_PLACEHOLDER_CHARS} characters"));
        }
    }
    if (f.min.is_some() || f.max.is_some()) && !kind.has_range() {
        return Some(format!("a {} field has no smallest or largest", kind.html()));
    }
    for (what, bound) in [("smallest", f.min), ("largest", f.max)] {
        if let Some(b) = bound {
            let fine = if kind == InputKind::Date { date_ok(b) } else { number_ok(b).is_some() };
            if !fine {
                let shape = if kind == InputKind::Date { "a day written YYYY-MM-DD" } else { "a number" };
                return Some(format!("the {what} {b:?} isn't {shape}"));
            }
        }
    }
    if let (Some(lo), Some(hi)) = (f.min.and_then(|b| ordered(kind, b)), f.max.and_then(|b| ordered(kind, b)))
        && lo > hi
    {
        return Some("the smallest is over the largest".to_owned());
    }
    if kind == InputKind::Picture && (f.value.is_some() || f.from.is_some()) {
        return Some("a picture field starts empty: a browser lets only its reader choose a file".to_owned());
    }
    // Which names there are to take it from is the page's to say (`crate::data_pages_ok`). What a radio or checkbox sends is its own.
    if f.from.is_some() && !matches!(kind, InputKind::Radio | InputKind::Checkbox) {
        return f.value.map(|_| format!("a {} field has a value or takes one from the site's data, not both", kind.html()));
    }
    match (kind, f.value) {
        (InputKind::Radio | InputKind::Hidden, None) => {
            return Some(format!("a {} field has a value: it is what the form sends", kind.html()));
        }
        (_, Some(v)) => {
            if (kind == InputKind::Radio || kind == InputKind::Hidden || kind == InputKind::Checkbox) && v.is_empty() {
                return Some("a value is at least one character".to_owned());
            }
            if !one_line(v) || v.chars().count() > MAX_VALUE_CHARS {
                return Some(format!("a value is one line of at most {MAX_VALUE_CHARS} characters"));
            }
            let fine = match kind {
                InputKind::Number => number_ok(v).is_some(),
                InputKind::Date => date_ok(v),
                _ => true,
            };
            if !fine {
                return Some(format!("the value {v:?} doesn't fit a {} field", kind.html()));
            }
        }
        (_, None) => {}
    }
    None
}

/// The sentence for why a `textarea`'s fields can't be used, or `None`. Its value is its text, which HTML starts after a
/// first line break, so it can't start with one, and has no carriage return, which HTML reads as a line break.
pub fn textarea_error(name: &str, id: Option<&str>, placeholder: Option<&str>, value: Option<&str>) -> Option<String> {
    if let Err(why) = ident_ok("name", name) {
        return Some(why);
    }
    if let Some(id) = id
        && let Err(why) = ident_ok("id", id)
    {
        return Some(why);
    }
    if let Some(p) = placeholder
        && (!one_line(p) || p.chars().count() > MAX_PLACEHOLDER_CHARS)
    {
        return Some(format!("a placeholder is one line of at most {MAX_PLACEHOLDER_CHARS} characters"));
    }
    match value {
        Some(v) if v.chars().any(|c| c.is_control() && c != '\n') || v.starts_with('\n') || v.chars().count() > MAX_VALUE_CHARS => {
            Some(format!("a text area's starting text is at most {MAX_VALUE_CHARS} characters, with no control characters and no line break first"))
        }
        _ => None,
    }
}

/// The sentence for why a `select`'s fields can't be used, or `None`.
pub fn select_error(name: &str, id: Option<&str>) -> Option<String> {
    if let Err(why) = ident_ok("name", name) {
        return Some(why);
    }
    id.and_then(|id| ident_ok("id", id).err())
}

/// The sentence for why an `option`'s fields can't be used, or `None`: the value the form sends, and the words the reader
/// sees, which are the element's text.
pub fn option_error(value: &str, text: Option<&str>) -> Option<String> {
    if !one_line(value) || value.chars().count() > MAX_VALUE_CHARS {
        return Some(format!("an option's value is one line of at most {MAX_VALUE_CHARS} characters"));
    }
    match text {
        Some(t) if !t.trim().is_empty() && one_line(t) && t.trim() == t => None,
        _ => Some("an option needs the words a reader sees, on one line with no space at either end".to_owned()),
    }
}

/// The sentence for why a label's `for` can't be used, or `None`.
pub fn label_error(control: Option<&str>) -> Option<String> {
    control.and_then(|c| ident_ok("id a label points at", c).err())
}

/// A form that breaks its rules.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormError {
    /// The page's file name (its slug).
    pub page: String,
    /// The element's layer name, or its HTML name if it has none.
    pub element: String,
    /// A sentence.
    pub why: String,
}

impl fmt::Display for FormError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (on page {:?})", self.why, self.page)
    }
}

impl std::error::Error for FormError {}

/// What a control is, for the rules between controls.
struct Member<'a> {
    kind: Option<InputKind>,
    value: &'a str,
}

/// One form, as the walk meets it.
#[derive(Default)]
struct Scope<'a> {
    /// The ids of the controls a label can point at.
    labelable: BTreeSet<&'a str>,
    /// Labels pointing at an id: the label's element, and the id.
    points: Vec<(&'a Element, &'a str)>,
    /// Controls by name, for groups.
    names: BTreeMap<&'a str, Vec<Member<'a>>>,
}

fn word(el: &Element) -> String {
    if el.name.is_empty() { "form".to_owned() } else { el.name.clone() }
}

/// Whether the tag is a control a reader fills in (what a label can name).
fn labelable(tag: &Tag) -> bool {
    match tag {
        Tag::Input { kind, .. } => kind.is_visible(),
        Tag::Textarea { .. } | Tag::Select { .. } => true,
        _ => false,
    }
}

/// The id of a control, if it has one.
fn id_of(tag: &Tag) -> Option<&str> {
    match tag {
        Tag::Input { id, .. } | Tag::Textarea { id, .. } | Tag::Select { id, .. } => id.as_deref(),
        _ => None,
    }
}

/// The field error of one element, whatever its place.
fn field_error(el: &Element) -> Option<String> {
    match &el.tag {
        Tag::Form { action, .. } => action_ok(action).err(),
        Tag::Label { control } => label_error(control.as_deref()),
        Tag::Input { kind, name, id, required, placeholder, value, min, max, from } => input_error(&InputFields {
            kind: *kind,
            name,
            id: id.as_deref(),
            required: *required,
            placeholder: placeholder.as_deref(),
            value: value.as_deref(),
            min: min.as_deref(),
            max: max.as_deref(),
            from: from.as_deref(),
        }),
        Tag::Textarea { value: Some(_), from: Some(_), .. } => {
            Some("a text area has a starting text or takes one from the site's data, not both".to_owned())
        }
        Tag::Textarea { name, id, placeholder, value, .. } => textarea_error(name, id.as_deref(), placeholder.as_deref(), value.as_deref()),
        // A browser chooses the first option, so an empty one anywhere else would never be the start.
        Tag::Select { .. } if el.children.iter().skip(1).any(|c| matches!(&c.tag, Tag::SelectOption { value } if value.is_empty())) => {
            Some("a choice list's option with an empty value (no choice made) stands first".to_owned())
        }
        Tag::Select { name, id, .. } => select_error(name, id.as_deref()),
        Tag::SelectOption { value } => option_error(value, el.text.as_deref()),
        _ => None,
    }
}

/// Checks every form of a site; the first break is returned. `file` applies this to every site it reads or writes,
/// `edit` to every command and `export` before it writes. Walks with its own stack, so a deep tree can't overflow.
pub fn forms_ok(site: &Site) -> Result<(), FormError> {
    for page in &site.pages {
        page_forms_ok(page)?;
    }
    Ok(())
}

/// Checks the forms of one page (see [`forms_ok`]).
pub fn page_forms_ok(page: &crate::Page) -> Result<(), FormError> {
    forms_of(&page.slug, &page.body)
}

fn forms_of(page: &str, body: &[Element]) -> Result<(), FormError> {
    let fail = |el: &Element, why: String| FormError { page: page.to_owned(), element: word(el), why };
    let mut ids: BTreeSet<&str> = BTreeSet::new();
    let mut scopes: Vec<Scope<'_>> = Vec::new();
    // An element, the scope it is in (an index), and whether a label wraps it.
    let mut todo: Vec<(&Element, Option<usize>)> = body.iter().rev().map(|e| (e, None)).collect();
    while let Some((el, scope)) = todo.pop() {
        if let Some(why) = field_error(el) {
            return Err(fail(el, why));
        }
        let mut here = scope;
        if matches!(el.tag, Tag::Form { .. }) {
            scopes.push(Scope::default());
            here = Some(scopes.len().saturating_sub(1));
        }
        if let Some(id) = id_of(&el.tag)
            && !ids.insert(id)
        {
            return Err(fail(el, format!("the id {id:?} is used twice on this page: a label points at one control by its id")));
        }
        if let Some(i) = here
            && let Some(s) = scopes.get_mut(i)
        {
            if labelable(&el.tag)
                && let Some(id) = id_of(&el.tag)
            {
                s.labelable.insert(id);
            }
            if let Tag::Label { control: Some(id) } = &el.tag {
                if el.children.iter().any(|c| labelable(&c.tag)) {
                    return Err(fail(el, format!("a label wraps its control and also points at {id:?}: it does one or the other")));
                }
                s.points.push((el, id.as_str()));
            }
            let member = match &el.tag {
                Tag::Input { kind, name, value, .. } => Some((name.as_str(), Some(*kind), value.as_deref())),
                Tag::Textarea { name, .. } | Tag::Select { name, .. } => Some((name.as_str(), None, None)),
                _ => None,
            };
            if let Some((name, kind, value)) = member {
                let value = match kind {
                    Some(InputKind::Checkbox) => value.unwrap_or("on"),
                    _ => value.unwrap_or(""),
                };
                s.names.entry(name).or_default().push(Member { kind, value });
            }
        }
        for child in el.children.iter().rev() {
            todo.push((child, here));
        }
    }
    for s in &scopes {
        for (label, id) in &s.points {
            if !s.labelable.contains(id) {
                return Err(fail(
                    label,
                    format!("a label points at {id:?}, which is no control of its form: it names the id of a field, a text area or a select"),
                ));
            }
        }
        for (name, members) in &s.names {
            if members.len() < 2 {
                continue;
            }
            let groups = |k: InputKind| members.iter().all(|m| m.kind == Some(k));
            let one_kind = groups(InputKind::Radio) || groups(InputKind::Checkbox);
            let values: BTreeSet<&str> = members.iter().map(|m| m.value).collect();
            if !one_kind || values.len() != members.len() {
                return Err(FormError {
                    page: page.to_owned(),
                    element: (*name).to_owned(),
                    why: format!(
                        "the name {name:?} is used by several controls of one form; only radios, or only checkboxes, with a value each, may share one name"
                    ),
                });
            }
        }
    }
    Ok(())
}
