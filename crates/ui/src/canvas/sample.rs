//! What a page that shows data looks like before it has any (WC-28c, `docs/design.md` §24.4): every hole holds an example of its field's kind,
//! a repeat has three rows and a month grid a month, so the designer sees the page and not its gaps. The examples are drawn and never saved.

use std::collections::HashMap;

use webcraft_edit::ElementPath;
use webcraft_export::accounts::{self, Sent};
use webcraft_export::canary::{Canary, canary};
use webcraft_export::sealed::{Key, sealed};
use webcraft_export::served::Block;
use webcraft_model::{
    Collection, Direction, Element, Field, FieldKind, Grid, Href, Layout, Length, Page, ProviderKind, ServedPart, Site, Stack, Tag, Track, followed,
    hole_in, page_has_data,
};

use crate::i18n::tr;

/// How many rows a repeat is drawn with: enough to show the space between them.
const ROWS: usize = 3;
/// The weeks a month grid is drawn with, and the days across.
const WEEKS: usize = 5;
const DAYS: usize = 7;
/// How high a day is, as `serve`'s month is with an entry or two on most days.
const DAY_HEIGHT: f64 = 64.0;
/// A number, a count or a sum.
const EXAMPLE_NUMBER: &str = "12";

/// A page's body with examples in it, and where each of its elements comes from.
pub(super) struct Sampled {
    pub(super) body: Vec<Element>,
    from: HashMap<ElementPath, From>,
}

/// The element in the document that one in a [`Sampled`] body stands for, and whether another before it stands for it too.
struct From {
    path: ElementPath,
    again: bool,
}

impl Sampled {
    /// The path in the document of the element at `path`, and whether it is drawn as an example only: a row after the first, or a day.
    pub(super) fn original(&self, path: &[usize]) -> Option<(ElementPath, bool)> {
        self.from.get(path).map(|f| (f.path.clone(), f.again))
    }
}

/// `page` with examples for its data, or `None` for a page that shows none.
pub(super) fn sampled(site: &Site, page: &Page) -> Option<Sampled> {
    if !page_has_data(page) {
        return None;
    }
    let fields = match &page.item {
        Some(item) => collection(site, item).map(|c| c.fields.as_slice()),
        None => Some(page.inputs.as_slice()),
    };
    let mut fill = Fill { site, from: HashMap::new() };
    let body = fill.list(&page.body, fields.unwrap_or_default(), Place::default());
    Some(Sampled { body, from: fill.from })
}

fn collection<'a>(site: &'a Site, name: &str) -> Option<&'a Collection> {
    site.backend.collections.iter().find(|c| c.name == name)
}

/// Where the filling is: the path in the document and in the filled body, and which of a repeat's rows.
#[derive(Clone, Default)]
struct Place {
    path: ElementPath,
    shown: ElementPath,
    row: usize,
}

impl Place {
    fn child(&self, index: usize, shown: usize) -> Place {
        let mut at = self.clone();
        at.path.push(index);
        at.shown.push(shown);
        at
    }
}

struct Fill<'a> {
    site: &'a Site,
    from: HashMap<ElementPath, From>,
}

impl<'a> Fill<'a> {
    /// `list`, whose holes name `fields`.
    fn list(&mut self, list: &[Element], fields: &[Field], at: Place) -> Vec<Element> {
        list.iter().enumerate().map(|(i, el)| self.element(el, fields, at.child(i, i))).collect()
    }

    fn element(&mut self, el: &Element, fields: &[Field], at: Place) -> Element {
        self.from.insert(at.shown.clone(), From { path: at.path.clone(), again: at.row > 0 });
        let mut out = Element { children: Vec::new(), ..el.clone() };
        if let Tag::MonthGrid { title, .. } = &el.tag {
            return self.month(out, title, &at);
        }
        if let Tag::Served { part } = el.tag {
            return self.served(out, part, &at);
        }
        let named = hole_in(el).map(|name| self.example(name, fields, at.row));
        match &mut out.tag {
            // One that decides whether a part is shown writes nothing.
            Tag::Hole { when: Some(_), .. } => {}
            Tag::Hole { .. } | Tag::Markdown { from: Some(_), .. } => out.text = named,
            Tag::Total { .. } => out.text = Some(EXAMPLE_NUMBER.to_owned()),
            Tag::Input { value, .. } | Tag::Textarea { value, .. } if named.is_some() => *value = named,
            Tag::Repeat { collection: name, group, .. } => {
                let fields: &'a [Field] = collection(self.site, name).map_or(&[], |c| &c.fields);
                if let Some(group) = group {
                    let month = Element::new(Tag::Heading(group.level), tr("Month")).with_text(tr("May 2027"));
                    self.example_only(&mut out, month, &at);
                }
                for row in 0..ROWS {
                    for (i, child) in el.children.iter().enumerate() {
                        let place = Place { row, ..at.child(i, out.children.len()) };
                        let child = self.element(child, fields, place);
                        out.children.push(child);
                    }
                }
                return out;
            }
            _ => {}
        }
        out.children = self.list(&el.children, fields, at);
        out
    }

    /// Adds `child`, which the document doesn't have, to `out`: it stands for `out` itself, and so does what is in it.
    fn example_only(&mut self, out: &mut Element, child: Element, at: &Place) {
        let shown = at.child(0, out.children.len());
        for inner in (0..child.children.len()).map(|i| shown.child(0, i)).chain([shown.clone()]) {
            self.from.insert(inner.shown, From { path: at.path.clone(), again: true });
        }
        out.children.push(child);
    }

    /// A part that `serve` draws: its fields and its button, by their words on the page.
    fn served(&mut self, mut out: Element, part: ServedPart, at: &Place) -> Element {
        out.tag = Tag::Div;
        out.layout = Layout::Stack(Stack { direction: Direction::Column, gap: 12.0, ..Stack::default() });
        let sign_up = self.site.backend.auth.iter().find_map(|p| if let ProviderKind::Local { sign_up } = p.kind { Some(sign_up) } else { None });
        let sent =
            Sent { token: "", next: "/", page: Some(""), typed: None, who: None, sign_up: sign_up.unwrap_or_default(), leads: &|_| String::new() };
        let blocks = match part {
            ServedPart::SignIn => accounts::sign_in(&sent, None),
            ServedPart::SignUp => accounts::sign_up(&sent, None, &[]),
            ServedPart::Recover => accounts::recover(&sent, None, &[]),
            ServedPart::Password => accounts::password(&sent, None, &[]),
            ServedPart::RecoveryCode => accounts::recovery_code(&sent, None, &[]),
            ServedPart::Sessions => {
                let place = |handle: Option<&str>| accounts::Place {
                    handle: handle.map(str::to_owned),
                    since: tr("a day").to_owned(),
                    used: tr("a day").to_owned(),
                    with: None,
                };
                accounts::sessions(&sent, &[place(None), place(Some("1"))], true)
            }
            ServedPart::Canary => canary(&Canary::Signed { day: "…".to_owned(), ago: 3, most: 30, old: false }, "/canary.txt"),
            ServedPart::Sealed | ServedPart::SealedKeys => {
                let key = Key { fingerprint: "0123456789ABCDEF0123456789ABCDEF01234567".to_owned(), ends: None };
                sealed(Some(&[key.clone(), key]), part == ServedPart::SealedKeys)
            }
        };
        for block in blocks {
            match block {
                Block::Say(words) | Block::Done(words) => self.example_only(&mut out, Element::new(Tag::P, "").with_text(&words), at),
                Block::Form(form) => {
                    for field in form.fields {
                        self.example_only(&mut out, crate::tags::field_called(&field.label), at);
                    }
                    self.example_only(&mut out, Element::new(Tag::Submit, "").with_text(&form.button), at);
                }
                Block::Links(links) => {
                    for (_, words) in links {
                        self.example_only(&mut out, Element::new(Tag::A { href: Href::Url("/".to_owned()) }, "").with_text(&words), at);
                    }
                }
                Block::Each(things) => {
                    for (words, form) in things {
                        self.example_only(&mut out, Element::new(Tag::P, "").with_text(&words), at);
                        if let Some(form) = form {
                            self.example_only(&mut out, Element::new(Tag::Submit, "").with_text(&form.button), at);
                        }
                    }
                }
                Block::Code(code) => self.example_only(&mut out, crate::tags::field_called(&code.label), at),
            }
        }
        out
    }

    /// A month grid with its month's name over the days, and an entry on a day or two.
    fn month(&mut self, mut out: Element, title: &str, at: &Place) -> Element {
        out.tag = Tag::Div;
        let days = (1..=WEEKS * DAYS).map(|day| {
            let words = match day {
                12 | 20 => format!("{day} {}", said(title)),
                _ if day <= 31 => day.to_string(),
                _ => String::new(),
            };
            let mut cell = Element::new(Tag::Div, tr("Day")).with_text(&words);
            cell.height = Length::Px(DAY_HEIGHT);
            cell
        });
        let mut grid = Element::new(Tag::Div, tr("Days")).with_children(days.collect());
        grid.layout = Layout::Grid(Grid { columns: vec![Track::Fr(1.0); DAYS], gap: 0.0, padding: [0.0; 4] });
        let name = Element::new(Tag::P, tr("Month")).with_text(tr("May 2027"));
        self.example_only(&mut out, name, at);
        self.example_only(&mut out, grid, at);
        out
    }

    /// An example of what the hole `name` holds in the row `row`, among `fields`.
    fn example(&self, name: &str, fields: &[Field], row: usize) -> String {
        if name == "id" {
            return (row + 1).to_string();
        }
        let kind = |fields: &[Field], name: &str| fields.iter().find(|f| f.name == name).map(|f| f.kind.clone());
        let Some((first, rest)) = followed(name) else { return kind(fields, name).map_or_else(|| said(name), |k| of_kind(&k, name, row)) };
        // Through a reference: a field of the row it refers to.
        match kind(fields, first) {
            Some(FieldKind::Ref { collection: to }) => {
                collection(self.site, &to).and_then(|c| kind(&c.fields, rest)).map_or_else(|| said(rest), |k| of_kind(&k, rest, row))
            }
            _ => said(rest),
        }
    }
}

/// An example of a value of `kind`, in a field called `name`.
fn of_kind(kind: &FieldKind, name: &str, row: usize) -> String {
    match kind {
        FieldKind::LongText { .. } => tr("A few lines of text, as long as whoever writes them makes them.").to_owned(),
        FieldKind::Email => "name@example.org".to_owned(),
        FieldKind::Url => "https://example.org".to_owned(),
        FieldKind::Number { .. } => EXAMPLE_NUMBER.to_owned(),
        FieldKind::Bool => tr("yes").to_owned(),
        FieldKind::Date => tr("May 12, 2027").to_owned(),
        FieldKind::DateTime => tr("May 12, 2027, 14:30").to_owned(),
        FieldKind::Choice { options } if !options.is_empty() => options.iter().cycle().nth(row).cloned().unwrap_or_default(),
        FieldKind::List { of } => of_kind(of, name, row),
        FieldKind::Text { .. }
        | FieldKind::Choice { .. }
        | FieldKind::Ref { .. }
        | FieldKind::Person
        | FieldKind::Sealed
        | FieldKind::Picture { .. }
        | FieldKind::SealedPicture => said(name),
    }
}

/// A field's name as words: `first_name` and `firstName` are "First name".
pub(crate) fn said(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    for c in name.chars() {
        match c {
            _ if out.is_empty() => out.extend(c.to_uppercase()),
            '_' | '-' => out.push(' '),
            c if c.is_uppercase() => {
                out.push(' ');
                out.extend(c.to_lowercase());
            }
            c => out.push(c),
        }
    }
    out
}
