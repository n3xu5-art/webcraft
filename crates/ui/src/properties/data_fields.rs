//! What a page that shows the site's data shows (WC-28c, `docs/design.md` §24.4), as choices: which collection's rows and which of them, which
//! value stands here, where a link to a row goes. Nothing is typed that a list can offer, and the document judges every choice.

use egui::Ui;
use webcraft_edit::ElementPath;
use webcraft_model::{
    ASKING, Access, Collection, Element, Field, FieldKind, FilterBy, Finds, GroupBy, Href, InputKind, Literal, Page, RepeatFilter, RepeatGroup,
    RepeatOrder, SelectRows, Site, Tag,
};

use super::{Edit, Facts, PropertiesState, note, text_on_leave};
use crate::canvas::said;
use crate::tips::Tip;
use crate::{tf, tr};

/// The data that can be shown where the selected element is.
#[derive(Default)]
pub(crate) struct Data {
    /// The collections a page may show.
    pub(crate) shown: Vec<Collection>,
    /// The collection whose row is here: the one of the repeat around the element, else of the item page.
    pub(crate) row_of: Option<String>,
    /// The collection the open page shows one row of.
    page_of: Option<String>,
    /// Every value that can be named here, with its kind: `name`, and through a reference `contact.name`.
    pub(crate) names: Vec<(String, FieldKind)>,
    /// The pages that show one row: slug, title and collection.
    items: Vec<(String, String, String)>,
    /// Whether whoever sees the open page is signed in.
    signed_in: bool,
    /// The one-line text fields of the forms on the page that send nowhere, which a list can be searched by.
    boxes: Vec<String>,
}

/// Works [`Data`] out for the element at `path` of `page`; with no path, for the end of the page.
pub(crate) fn data(site: &Site, page: Option<&Page>, path: &[usize]) -> Data {
    let Some(page) = page else { return Data::default() };
    let shown: Vec<Collection> = site.backend.collections.iter().filter(|c| c.shown_to.is_some()).cloned().collect();
    let around = path.split_last().map_or(&[][..], |(_, above)| above);
    let mut repeat = None;
    let mut list = &page.body;
    for index in around {
        let Some(el) = list.get(*index) else { break };
        if let Tag::Repeat { collection, .. } = &el.tag {
            repeat = Some(collection.clone());
        }
        list = &el.children;
    }
    let row_of = repeat.or_else(|| page.item.clone());
    let fields: &[Field] = match &row_of {
        Some(name) => site.backend.collection(name).map_or(&[], |c| &c.fields),
        None => &page.inputs,
    };
    let mut names = Vec::new();
    for field in fields {
        names.push((field.name.clone(), field.kind.clone()));
        if let FieldKind::Ref { collection } = &field.kind
            && let Some(to) = shown.iter().find(|c| c.name == *collection)
        {
            names.extend(to.fields.iter().filter(|f| f.kind.is_said()).map(|f| (format!("{}.{}", field.name, f.name), f.kind.clone())));
        }
    }
    let items = site.pages.iter().filter_map(|p| Some((p.slug.clone(), p.title.clone(), p.item.clone()?))).collect();
    Data { shown, row_of, page_of: page.item.clone(), names, items, signed_in: page.access != Access::Anyone, boxes: search_boxes(&page.body) }
}

/// What [`Data::boxes`] holds, for a page's `body`.
fn search_boxes(body: &[Element]) -> Vec<String> {
    let mut out = Vec::new();
    let mut todo: Vec<(&Element, bool)> = body.iter().rev().map(|el| (el, false)).collect();
    while let Some((el, inside)) = todo.pop() {
        if let Tag::Input { kind: InputKind::Text, name, .. } = &el.tag
            && inside
        {
            out.push(name.clone());
        }
        let inside = inside || matches!(&el.tag, Tag::Form { action, flow: None } if action.is_empty());
        todo.extend(el.children.iter().rev().map(|c| (c, inside)));
    }
    out
}

/// Whether a value of a kind can be read by a person as it stands.
trait IsSaid {
    fn is_said(&self) -> bool;
}

impl IsSaid for FieldKind {
    fn is_said(&self) -> bool {
        !matches!(self, FieldKind::Ref { .. } | FieldKind::Person) && self.apart().is_none()
    }
}

impl Data {
    fn collection(&self, name: &str) -> Option<&Collection> {
        self.shown.iter().find(|c| c.name == name)
    }

    /// The names a hole can have here.
    pub(crate) fn said_names(&self) -> impl Iterator<Item = &str> {
        self.names.iter().filter(|(_, kind)| kind.is_said()).map(|(name, _)| name.as_str())
    }

    /// The pictures of a row that can stand here.
    fn pictures(&self) -> impl Iterator<Item = &str> {
        self.names.iter().filter(|(_, kind)| matches!(kind, FieldKind::Picture { .. })).map(|(name, _)| name.as_str())
    }

    /// The links to one row that can stand here, with the words for each: this row, or one it refers to.
    pub(crate) fn row_links(&self) -> Vec<(String, Href)> {
        let mut out = Vec::new();
        for (page, title, collection) in &self.items {
            if self.row_of.as_ref() == Some(collection) {
                out.push((title.clone(), Href::Row { page: page.clone(), row: "id".to_owned() }));
            }
            for (name, _) in self.names.iter().filter(|(_, kind)| matches!(kind, FieldKind::Ref { collection: to } if to == collection)) {
                out.push((tf("{page}, of its {field}", &[("page", title), ("field", name)]), Href::Row { page: page.clone(), row: name.clone() }));
            }
        }
        out
    }

    /// The single conditions the rows of `collection` can be kept by, with the words for each.
    fn conditions(&self, collection: &str) -> Vec<(String, Option<RepeatFilter>)> {
        let mut out = vec![(tr("Every row").to_owned(), None)];
        let mut words =
            self.fields(collection, |f| matches!(f.kind, FieldKind::Text { .. } | FieldKind::LongText { .. } | FieldKind::Email)).into_iter();
        if let Some(field) = words.next() {
            let also: Vec<String> = words.collect();
            for input in &self.boxes {
                let by = FilterBy::Finds(Finds { input: input.clone(), also: also.clone() });
                out.push((tf("It has the words typed in {field}", &[("field", input)]), Some(RepeatFilter { field: field.clone(), by, and: None })));
            }
        }
        for field in self.collection(collection).map_or(&[][..], |c| &c.fields) {
            let name = field.name.as_str();
            let mut add = |words: String, by: FilterBy| out.push((words, Some(RepeatFilter { field: name.to_owned(), by, and: None })));
            match &field.kind {
                FieldKind::Ref { collection: to } if self.page_of.as_ref() == Some(to) => {
                    add(tf("{field} is the one this page shows", &[("field", name)]), FilterBy::Value("id".to_owned()));
                }
                FieldKind::Person if self.signed_in => {
                    add(tf("{field} is whoever is signed in", &[("field", name)]), FilterBy::Value(ASKING.to_owned()));
                }
                FieldKind::Choice { options } => {
                    for option in options {
                        let value = Literal::Text(option.clone());
                        add(tf("{field} is {value}", &[("field", name), ("value", option)]), FilterBy::Is(value.clone()));
                        add(tf("{field} is not {value}", &[("field", name), ("value", option)]), FilterBy::IsNot(value));
                    }
                }
                FieldKind::Bool => {
                    for (word, value) in [(tr("yes"), true), (tr("no"), false)] {
                        add(tf("{field} is {value}", &[("field", name), ("value", word)]), FilterBy::Is(Literal::Bool(value)));
                    }
                }
                FieldKind::Date => {
                    add(tf("{field} is before today", &[("field", name)]), FilterBy::BeforeDay(0));
                    add(tf("{field} is today or later", &[("field", name)]), FilterBy::FromDay(0));
                }
                _ => {}
            }
        }
        out
    }

    /// The condition a new list of the rows of `collection` starts with: one shown only to the people its rows name must keep to theirs.
    fn first_filter(&self, collection: &str) -> Option<RepeatFilter> {
        let Some(Access::Named { fields, .. }) = &self.collection(collection)?.shown_to else { return None };
        fields.first().map(|field| RepeatFilter { field: field.clone(), by: FilterBy::Value(ASKING.to_owned()), and: None })
    }

    /// The orders the rows of `collection` can come in, when those kept are `searched` for or not.
    fn orders(&self, collection: &str, searched: bool) -> Vec<(String, Option<RepeatOrder>)> {
        let mut out = vec![(if searched { tr("The best match first") } else { tr("Newest first") }.to_owned(), None)];
        for field in self.collection(collection).map_or(&[][..], |c| &c.fields) {
            let name = [("field", field.name.as_str())];
            let words = match field.kind {
                FieldKind::Text { .. } | FieldKind::Email | FieldKind::Url | FieldKind::Choice { .. } => {
                    [tf("{field}, A to Z", &name), tf("{field}, Z to A", &name)]
                }
                FieldKind::Number { .. } => [tf("{field}, smallest first", &name), tf("{field}, largest first", &name)],
                FieldKind::Date | FieldKind::DateTime => [tf("{field}, earliest first", &name), tf("{field}, latest first", &name)],
                _ => continue,
            };
            for (words, desc) in words.into_iter().zip([false, true]) {
                out.push((words, Some(RepeatOrder { field: field.name.clone(), desc })));
            }
        }
        out
    }

    /// The names of the fields of `collection` that `keep` picks.
    fn fields(&self, collection: &str, keep: impl Fn(&Field) -> bool) -> Vec<String> {
        self.collection(collection).map(|c| c.fields.iter().filter(|f| keep(f)).map(|f| f.name.clone()).collect()).unwrap_or_default()
    }

    fn numbers(&self, collection: &str) -> Vec<String> {
        self.fields(collection, |f| matches!(f.kind, FieldKind::Number { .. }))
    }

    /// The fields every row has a day in.
    fn days(&self, collection: &str) -> Vec<String> {
        self.fields(collection, |f| f.required && matches!(f.kind, FieldKind::Date | FieldKind::DateTime))
    }

    /// The fields that name a row.
    fn titles(&self, collection: &str) -> Vec<String> {
        self.fields(collection, |f| matches!(f.kind, FieldKind::Text { .. }))
    }

    /// What Insert… offers here besides [`crate::tags::all`], with its words.
    pub(crate) fn to_insert(&self, inside: Option<&Tag>) -> Vec<(String, Element)> {
        let mut out = Vec::new();
        // Beside words, a value stands on their line; anywhere else it gets a line of its own.
        let on_a_line = inside.is_some_and(|tag| !webcraft_model::may_hold(Some(tag), &Tag::P));
        for name in self.said_names() {
            let hole = hole(name);
            let el = if on_a_line { hole } else { Element::new(Tag::P, said(name)).with_children(vec![hole]) };
            out.push((tf("Value: {name}", &[("name", name)]), el));
        }
        for name in self.pictures() {
            // Its row's first words say what it is of, until the designer has better.
            let words = self.row_of.as_ref().and_then(|c| self.titles(c).into_iter().next());
            let alt = webcraft_model::Alt::Text(words.map_or_else(|| said(name), |title| format!("{{{title}}}")));
            out.push((tf("Picture: {name}", &[("name", name)]), Element::new(Tag::Img { src: picture_src(name), alt }, said(name))));
        }
        for c in &self.shown {
            let words = [("name", c.name.as_str())];
            let title = self.titles(&c.name).into_iter().next();
            if let Some(first) = title.clone().or_else(|| c.fields.iter().find(|f| f.kind.is_said()).map(|f| f.name.clone())) {
                out.push((tf("Rows of {name}", &words), self.rows(&c.name, &first)));
            }
            let total = Element::new(Tag::Total { collection: c.name.clone(), filter: self.first_filter(&c.name), sum: None }, tr("Total"));
            let label = tf("{name}: ", &[("name", &said(&c.name))]);
            let count = if on_a_line { total } else { Element::new(Tag::P, tr("Total")).with_text(&label).with_children(vec![total]) };
            out.push((tf("How many {name} there are", &words), count));
            if let (Some(field), Some(title)) = (self.days(&c.name).into_iter().next(), title) {
                let grid = Tag::MonthGrid { collection: c.name.clone(), field, title };
                out.push((tf("A month of {name}", &words), Element::new(grid, said(&c.name))));
            }
        }
        out
    }

    /// A list of the rows of `collection`, each with its field `first`, which is a link where a page shows one.
    fn rows(&self, collection: &str, first: &str) -> Element {
        let page = self.items.iter().find(|(_, _, of)| of == collection);
        let value = match page {
            Some((page, ..)) => {
                let link = Tag::A { href: Href::Row { page: page.clone(), row: "id".to_owned() } };
                Element::new(link, tr("Link")).with_children(vec![hole(first)])
            }
            None => hole(first),
        };
        let line = Element::new(Tag::P, said(first)).with_children(vec![value]);
        let empty = Some(tr("Nothing here yet.").to_owned());
        let repeat =
            Tag::Repeat { collection: collection.to_owned(), filter: self.first_filter(collection), order: None, limit: None, group: None, empty };
        let mut el = Element::new(repeat, said(collection)).with_children(vec![line]);
        el.layout =
            webcraft_model::Layout::Stack(webcraft_model::Stack { direction: webcraft_model::Direction::Column, gap: 12.0, ..Default::default() });
        el
    }
}

fn hole(name: &str) -> Element {
    Element::new(Tag::Hole { name: name.to_owned(), needed: false, when: None }, said(name))
}

/// A list of choices, each with what it stands for; `Some` is another one, once. What stands now is listed even when the window has no words for it.
pub(super) fn choose<T: Clone + PartialEq>(
    ui: &mut Ui,
    id: impl egui::AsIdSalt,
    label: impl Into<String>,
    tip: &'static str,
    mut from: Vec<(String, T)>,
    now: &T,
) -> Option<T> {
    let at = from.iter().position(|(_, value)| value == now).unwrap_or_else(|| {
        from.push((tr("As the site file says").to_owned(), now.clone()));
        from.len().saturating_sub(1)
    });
    let words: Vec<&str> = from.iter().map(|(words, _)| words.as_str()).collect();
    let (response, picked) = crate::pick::Pick::new(id, label, &crate::pick::entries(&words), at).show(ui);
    let _ = response.tip(tip);
    picked.and_then(|n| from.get(n)).map(|(_, value)| value.clone()).filter(|value| value != now)
}

/// What can be asked of the value `name` before the part it stands in is shown, with the words for each.
fn shows_when(name: &str, kind: &FieldKind) -> Vec<(String, FilterBy)> {
    let only = |value: &str| tf("To show this part only when {field} is {value}", &[("field", name), ("value", value)]);
    match kind {
        FieldKind::Person => vec![(only(tr("whoever is signed in")), FilterBy::Value(ASKING.to_owned()))],
        FieldKind::Bool => [(tr("yes"), true), (tr("no"), false)].map(|(word, value)| (only(word), FilterBy::Is(Literal::Bool(value)))).to_vec(),
        FieldKind::Choice { options } => {
            let not = |value: &str| tf("To show this part only when {field} is not {value}", &[("field", name), ("value", value)]);
            let each = |o: &String| [(only(o), FilterBy::Is(Literal::Text(o.clone()))), (not(o), FilterBy::IsNot(Literal::Text(o.clone())))];
            options.iter().flat_map(each).collect()
        }
        _ => Vec::new(),
    }
}

/// Each name as its own words.
fn named<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<(String, String)> {
    names.into_iter().map(|n| (n.to_owned(), n.to_owned())).collect()
}

/// `names` with a first entry for none of them.
fn or_none(none: &'static str, names: Vec<String>) -> Vec<(String, Option<String>)> {
    std::iter::once((none.to_owned(), None)).chain(names.into_iter().map(|n| (n.clone(), Some(n)))).collect()
}

fn collection_choice(ui: &mut Ui, data: &Data, label: &'static str, now: &str) -> Option<String> {
    let tip = tr("Chooses the collection. Those that no page may show are not listed: the Backend area says who may see each.");
    choose(ui, "webcraft-data-collection", label, tip, named(data.shown.iter().map(|c| c.name.as_str())), &now.to_owned())
}

/// Which rows are kept: a choice for each condition there is, and one more to add another. `Some` is the new filter.
fn filter_choice(ui: &mut Ui, data: &Data, collection: &str, now: Option<&RepeatFilter>) -> Option<Option<RepeatFilter>> {
    let alone = |f: &RepeatFilter| RepeatFilter { and: None, ..f.clone() };
    let mut all: Vec<RepeatFilter> = now.map(|f| f.each().map(alone).collect()).unwrap_or_default();
    let mut changed = None;
    for at in 0..=all.len() {
        let label = match at {
            0 => tr("Which rows").to_owned(),
            1 => tr("And of those").to_owned(),
            n => tf("And of those, {n}", &[("n", &n.to_string())]),
        };
        let tip = tr("Keeps only the rows this is true of.");
        if let Some(chosen) = choose(ui, ("webcraft-data-filter", at), label, tip, data.conditions(collection), &all.get(at).cloned()) {
            changed = Some((at, chosen));
        }
    }
    let (at, chosen) = changed?;
    match chosen {
        Some(f) if at < all.len() => all[at] = f,
        Some(f) => all.push(f),
        None => drop(all.remove(at)),
    }
    // Each one holds those after it.
    Some(all.into_iter().rev().fold(None, |after, f| Some(RepeatFilter { and: after.map(Box::new), ..f })))
}

/// The fields for the selected element, when it shows the site's data.
pub(super) fn fields(ui: &mut Ui, state: &mut PropertiesState, facts: &Facts<'_>, edits: &mut Vec<Edit>) {
    let Some(data) = facts.data else { return };
    let mut to = |tag: Tag| edits.push(Edit::Tag(tag));
    match &facts.element.tag {
        Tag::Hole { name, needed, when } => {
            let tip = tr("Chooses which value stands here.");
            let kind = |name: &str| data.names.iter().find(|(n, _)| n == name).map(|(_, kind)| kind);
            let people = data.names.iter().filter(|(_, kind)| data.signed_in && *kind == FieldKind::Person).map(|(name, _)| name.as_str());
            if let Some(name) = choose(ui, "webcraft-data-value", tr("Shows"), tip, named(data.said_names().chain(people)), name) {
                // Who someone is can't be written out, only asked about.
                let person = kind(&name) == Some(&FieldKind::Person);
                let when = person.then(|| FilterBy::Value(ASKING.to_owned()));
                return to(Tag::Hole { name, needed: *needed && !person, when });
            }
            let mut stands = Vec::new();
            if kind(name) != Some(&FieldKind::Person) {
                stands.push((tr("For its value").to_owned(), None));
            }
            stands.extend(kind(name).into_iter().flat_map(|kind| shows_when(name, kind)).map(|(words, by)| (words, Some(by))));
            if stands.len() > 1 || when.is_some() {
                let tip = tr("Shows its value, or shows nothing and leaves out the part it stands in, unless this is true.");
                if let Some(when) = choose(ui, "webcraft-data-when", tr("Stands here"), tip, stands, when) {
                    return to(Tag::Hole { name: name.clone(), needed: *needed && when.is_none(), when });
                }
            }
            if when.is_some() {
                return;
            }
            let mut on = *needed;
            let tip = tr("Leaves out the part this stands in, words and all, for a row that has no value.");
            if ui.checkbox(&mut on, tr("Leave the line out when there is no value")).tip(tip).changed() {
                to(Tag::Hole { name: name.clone(), needed: on, when: None });
            }
        }
        Tag::Total { collection, filter, sum } => {
            if let Some(collection) = collection_choice(ui, data, tr("Counts the rows of"), collection) {
                return to(Tag::Total { filter: data.first_filter(&collection), collection, sum: None });
            }
            let adds = or_none(tr("Nothing: count the rows"), data.numbers(collection));
            let tip = tr("Chooses a number to add up over the rows, or only counts them.");
            if let Some(sum) = choose(ui, "webcraft-data-sum", tr("Adds up"), tip, adds, sum) {
                to(Tag::Total { collection: collection.clone(), filter: filter.clone(), sum });
            }
            if let Some(filter) = filter_choice(ui, data, collection, filter.as_ref()) {
                to(Tag::Total { collection: collection.clone(), filter, sum: sum.clone() });
            }
        }
        Tag::Repeat { collection, filter, order, limit, group, empty } => {
            if let Some(collection) = collection_choice(ui, data, tr("Shows the rows of"), collection) {
                let filter = data.first_filter(&collection);
                return to(Tag::Repeat { collection, filter, order: None, limit: *limit, group: None, empty: empty.clone() });
            }
            let (c, l, e) = (collection.clone(), *limit, empty.clone());
            let with = |filter, order, limit, group, empty| Tag::Repeat { collection: c.clone(), filter, order, limit, group, empty };
            if let Some(filter) = filter_choice(ui, data, collection, filter.as_ref()) {
                to(with(filter, order.clone(), l, group.clone(), e.clone()));
            }
            let tip = tr("Chooses which row comes first.");
            let searched = filter.as_ref().is_some_and(|f| f.each().any(|f| matches!(f.by, FilterBy::Finds(_))));
            if let Some(order) = choose(ui, "webcraft-data-order", tr("In the order"), tip, data.orders(collection, searched), order) {
                // Months stand in the order of their day, so another order ends them.
                let group = group.clone().filter(|g| order.as_ref().is_some_and(|o| o.field == g.field));
                to(with(filter.clone(), order, l, group, e.clone()));
            }
            let days = data.days(collection);
            if !days.is_empty() || group.is_some() {
                let (now, level) = (group.as_ref().map(|g| g.field.clone()), group.as_ref().map_or(2, |g| g.level));
                let tip = tr("Puts the rows of each month under a heading with its name.");
                if let Some(day) = choose(ui, "webcraft-data-group", tr("Under a heading for each month of"), tip, or_none(tr("Nothing"), days), &now)
                {
                    let order = order.clone().filter(|o| day.as_ref().is_none_or(|d| o.field == *d));
                    to(with(filter.clone(), order, l, day.map(|field| RepeatGroup { field, by: GroupBy::Month, level }), e.clone()));
                }
            }
            let most = limit.map(|n| n.to_string()).unwrap_or_default();
            if let Some(typed) = text_on_leave(state, ui, "data-limit", tr("At most, before a link to more"), &most, true).commit {
                match typed.trim() {
                    "" => to(with(filter.clone(), order.clone(), None, group.clone(), e.clone())),
                    n => match n.parse() {
                        Ok(n) => to(with(filter.clone(), order.clone(), Some(n), group.clone(), e.clone())),
                        Err(_) => edits.push(Edit::Say(tr("Write a whole number, or nothing for every row.").to_owned())),
                    },
                }
            }
            if let Some(words) =
                text_on_leave(state, ui, "data-empty", tr("Words when there are none"), empty.as_deref().unwrap_or_default(), true).commit
            {
                let words = Some(words.trim().to_owned()).filter(|w| !w.is_empty());
                edits.push(Edit::Tag(with(filter.clone(), order.clone(), l, group.clone(), words)));
            }
            note(ui, tr("What is inside is drawn once for each row. The canvas shows three, with examples."));
        }
        Tag::MonthGrid { collection, field, title } => {
            let first = |names: Vec<String>| names.into_iter().next();
            if let Some(collection) = collection_choice(ui, data, tr("Shows the rows of"), collection) {
                match (first(data.days(&collection)), first(data.titles(&collection))) {
                    (Some(field), Some(title)) => to(Tag::MonthGrid { collection, field, title }),
                    _ => edits.push(Edit::Say(tr("Its rows have no day that is always given, or no words to name them by.").to_owned())),
                }
                return;
            }
            let tip = tr("Chooses the day each row stands on.");
            if let Some(field) =
                choose(ui, "webcraft-data-day", tr("On the day of"), tip, named(data.days(collection).iter().map(String::as_str)), field)
            {
                to(Tag::MonthGrid { collection: collection.clone(), field, title: title.clone() });
            }
            let tip = tr("Chooses the words of each row's link.");
            if let Some(title) =
                choose(ui, "webcraft-data-title", tr("Named by"), tip, named(data.titles(collection).iter().map(String::as_str)), title)
            {
                to(Tag::MonthGrid { collection: collection.clone(), field: field.clone(), title });
            }
        }
        _ => {}
    }
}

/// Which value of the site's data a form's field starts from; `Some` is the new choice.
pub(super) fn starts_from(ui: &mut Ui, facts: &Facts<'_>, now: &Option<String>) -> Option<Option<String>> {
    let names: Vec<String> = facts.data.map(|d| d.said_or_ref_names()).unwrap_or_default();
    if names.is_empty() && now.is_none() {
        return None;
    }
    let tip = tr("Starts the field with a value of the row this page shows, so that a form can change what is there.");
    choose(ui, "webcraft-data-from", tr("Starts with"), tip, or_none(tr("What is set here"), names), now)
}

/// Which text of the site's data a Markdown element shows in place of its own (WC-48); `Some` is the new choice.
pub(super) fn written_by(ui: &mut Ui, facts: &Facts<'_>, now: &Option<String>) -> Option<Option<String>> {
    let texts = facts.data.iter().flat_map(|d| &d.names).filter(|(_, kind)| matches!(kind, FieldKind::Text { .. } | FieldKind::LongText { .. }));
    let names: Vec<String> = texts.map(|(name, _)| name.clone()).collect();
    if names.is_empty() && now.is_none() {
        return None;
    }
    let tip = tr("Reads what a visitor wrote as Markdown. Their headings go under the page's own, and their pictures are written as words.");
    choose(ui, "webcraft-data-written", tr("Shows"), tip, or_none(tr("What is written here"), names), now)
}

/// The source of an image that shows the picture `name` of the site's data.
fn picture_src(name: &str) -> String {
    format!("{}{name}", webcraft_model::HOLE_SRC_PREFIX)
}

/// Which picture of the site's data an image shows in place of a file of its own (WC-48); `Some` is its new source.
pub(super) fn picture_of(ui: &mut Ui, facts: &Facts<'_>, src: &str) -> Option<String> {
    let now = webcraft_model::hole_of_src(src).map(str::to_owned);
    let names: Vec<String> = facts.data.iter().flat_map(|d| d.pictures()).map(str::to_owned).collect();
    if names.is_empty() && now.is_none() {
        return None;
    }
    let tip = tr("Shows the picture that a visitor sent. Where there is none, the image is left out.");
    let chosen = choose(ui, "webcraft-data-picture", tr("Shows"), tip, or_none(tr("A picture of its own"), names), &now)?;
    Some(chosen.map_or_else(String::new, |name| picture_src(&name)))
}

impl Data {
    /// The names a form's field can start from: a value that is said, or the row another refers to, and the row's own id.
    fn said_or_ref_names(&self) -> Vec<String> {
        let id = self.row_of.is_some().then(|| "id".to_owned());
        let own = self.names.iter().filter(|(name, kind)| kind.is_said() || (matches!(kind, FieldKind::Ref { .. }) && !name.contains('.')));
        id.into_iter().chain(own.map(|(name, _)| name.clone())).collect()
    }
}

/// Where a list of choices has them from: those written in it, or a collection's rows by one of their fields.
pub(super) fn choices_from(ui: &mut Ui, facts: &Facts<'_>, now: &Option<SelectRows>) -> Option<Option<SelectRows>> {
    let mut from = vec![(tr("Those written here").to_owned(), None)];
    if let Some(data) = facts.data {
        for c in &data.shown {
            for label in data.titles(&c.name) {
                let words = tf("The rows of {name}, by {field}", &[("name", &c.name), ("field", &label)]);
                from.push((words, Some(SelectRows { collection: c.name.clone(), label })));
            }
        }
    }
    if from.len() == 1 && now.is_none() {
        return None;
    }
    let tip = tr("Chooses whether the choices are written here or are the rows of a collection.");
    choose(ui, "webcraft-data-choices", tr("Its choices"), tip, from, now)
}

/// Where the links that the site's data fills in can go, for a link's own fields: to one row, or to an address a row holds.
pub(super) fn link_choice(ui: &mut Ui, data: &Data, href: &Href) -> Option<Href> {
    let tip = tr("Chooses where the link of each row goes.");
    match href {
        Href::Row { .. } => choose(ui, "webcraft-data-row", tr("The page of"), tip, data.row_links(), href),
        Href::Hole(_) => choose(ui, "webcraft-data-address", tr("The address in"), tip, address_links(data), href),
        Href::Page(_) | Href::Url(_) => None,
    }
}

/// The links to an address that a row holds.
pub(super) fn address_links(data: &Data) -> Vec<(String, Href)> {
    data.names.iter().filter(|(_, kind)| matches!(kind, FieldKind::Url)).map(|(name, _)| (name.clone(), Href::Hole(name.clone()))).collect()
}

impl crate::App {
    /// What Insert… offers of the site's data where the selection is, each one tried first.
    pub(crate) fn data_that_fits(&self) -> Vec<(String, Element)> {
        let path: ElementPath = self.doc.selection().cloned().unwrap_or_default();
        let page = self.doc.open_page();
        let tag = page.and_then(|p| crate::layers::element_at(&p.body, &path)).map(|el| &el.tag);
        // What goes into a repeat names its rows, so the place is a child's when the selection is one that holds things.
        let holds = tag.is_some_and(crate::tags::is_container);
        let at = if holds { [path.as_slice(), &[0]].concat() } else { path };
        let mut trial = crate::fits::Trial::new(self.doc.site(), self.doc.page(), self.doc.selection());
        data(self.doc.site(), page, &at).to_insert(tag).into_iter().filter(|(_, el)| trial.place(el).is_ok()).collect()
    }
}
