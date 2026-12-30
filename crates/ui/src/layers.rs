//! The Layers area: the open page's elements as a tree you can walk, select, add to, delete from
//! and rearrange from the keyboard (`docs/editor.md` §4), and the Insert menu's actions.
//!
//! The tree is drawn by [`crate::tree`], which knows nothing of the model; this file turns the
//! page into its rows and the tree's events into commands for the document.

use std::collections::{HashMap, HashSet};

use craft_keymap::CommandRef;
use egui::accesskit::Role;
use egui::{Context, Id, Key, Modifiers, ScrollArea, TextEdit, Ui};
use webcraft_edit::{Command, ElementPath};
use webcraft_model::{Alt, Element, Tag};

use crate::App;
use crate::commands;
use crate::fits::{Trial, Where};
use crate::tags;
use crate::tips::Tip;
use crate::tr;
use crate::tree::{Event, Row, Shift, Tree};

/// How much of an element's text a row shows.
const EXCERPT: usize = 30;
const ELLIPSIS: char = '…';
const QUOTE: char = '"';
/// How many passes after a menu or dialog the tree waits before it reads keys again.
const SETTLE: u64 = 2;

/// What the layer tree remembers between frames. It is dropped when another document opens.
#[derive(Default)]
pub struct LayersState {
    generation: u64,
    /// The open rows of each page, by page index.
    expanded: HashMap<usize, HashSet<ElementPath>>,
    /// The revision the open rows were last checked against.
    seen: Option<(u64, u64)>,
    /// The selection as of the last frame, to notice one made somewhere else.
    selection: Option<ElementPath>,
    /// Scroll the selected row into view this frame.
    reveal: bool,
    /// Give the tree the keyboard this frame.
    pub(crate) focus: bool,
    /// The last pass in which a menu or dialog had the keys.
    busy: u64,
}

/// The question that comes before an image is inserted.
pub struct ImageDialog {
    alt: String,
    decorative: bool,
    /// The alt text field has not had the keyboard yet.
    fresh: bool,
    /// The element that becomes an image when the question is answered; `None` for a new image.
    target: Option<ElementPath>,
}

impl ImageDialog {
    /// The question that comes before the element at `path` becomes an image.
    pub(crate) fn for_element(path: ElementPath) -> Self {
        ImageDialog { alt: String::new(), decorative: false, fresh: true, target: Some(path) }
    }
}

impl LayersState {
    /// Forgets which rows were open on each page, so that every page shows everything again. For
    /// after pages were added, removed or moved, which renumbers them.
    pub(crate) fn forget_rows(&mut self) {
        self.expanded.clear();
        self.seen = None;
    }

    /// Brings the open rows up to date with the document: a page seen for the first time shows
    /// everything, rows whose element is gone are dropped, and a selection made elsewhere is
    /// opened up to.
    fn sync(&mut self, generation: u64, doc: &webcraft_edit::Document) {
        if self.generation != generation {
            *self = LayersState { generation, ..LayersState::default() };
        }
        let page = doc.page();
        self.expanded.entry(page).or_insert_with(|| {
            let mut all = HashSet::new();
            if let Some(open) = doc.open_page() {
                collect_open(&open.body, &mut Vec::new(), &mut all);
            }
            all
        });
        let key = (generation, doc.revision());
        if self.seen != Some(key) {
            let pages = &doc.site().pages;
            self.expanded.retain(|index, _| *index < pages.len());
            for (index, set) in &mut self.expanded {
                if let Some(page) = pages.get(*index) {
                    set.retain(|path| element_at(&page.body, path).is_some());
                }
            }
            self.seen = Some(key);
        }
        let selection = doc.selection().cloned();
        if selection != self.selection {
            if let Some(path) = &selection
                && let Some(open) = self.expanded.get_mut(&page)
            {
                for end in 1..path.len() {
                    open.insert(path[..end].to_vec());
                }
            }
            self.reveal = selection.is_some();
            self.selection = selection;
        }
    }
}

impl LayersState {
    /// Keeps the open rows with their elements after a command of ours: rows after an inserted or
    /// removed element renumber, and what was open inside a moved or copied element goes with it.
    /// (Undo and redo don't come through here; rows whose path no longer exists are dropped.)
    fn follow(&mut self, page: usize, command: &Command) {
        let Some(set) = self.expanded.get_mut(&page) else { return };
        match command {
            Command::Add { parent, index, .. } => renumber(set, parent, *index, true),
            Command::Delete { path } => {
                if let Some((index, parent)) = path.split_last() {
                    renumber(set, parent, *index, false);
                }
            }
            Command::Duplicate { path } => {
                if let Some((index, parent)) = path.split_last() {
                    let inside = take_inside(set, path, false);
                    renumber(set, parent, index + 1, true);
                    let mut copy = path.clone();
                    if let Some(last) = copy.last_mut() {
                        *last += 1;
                    }
                    set.extend(inside.into_iter().map(|rest| [copy.as_slice(), rest.as_slice()].concat()));
                }
            }
            Command::Move { path, parent, index } => {
                let Some((old_index, old_parent)) = path.split_last() else { return };
                let inside = take_inside(set, path, true);
                renumber(set, old_parent, *old_index, false);
                // `parent` is given as the page was before the element left its place.
                let mut target = parent.clone();
                if target.len() > old_parent.len() && target.starts_with(old_parent) && target[old_parent.len()] > *old_index {
                    target[old_parent.len()] -= 1;
                }
                renumber(set, &target, *index, true);
                target.push(*index);
                set.extend(inside.into_iter().map(|rest| [target.as_slice(), rest.as_slice()].concat()));
            }
            _ => {}
        }
    }
}

/// The open rows at or below `path`, as what follows `path` in each (`[]` for the row itself).
/// They leave the set when `remove` is set.
fn take_inside(set: &mut HashSet<ElementPath>, path: &[usize], remove: bool) -> Vec<Vec<usize>> {
    let inside: Vec<ElementPath> = set.iter().filter(|p| p.starts_with(path)).cloned().collect();
    if remove {
        for p in &inside {
            set.remove(p);
        }
    }
    inside.into_iter().map(|p| p[path.len()..].to_vec()).collect()
}

/// An element was inserted at `index` among the children of `parent` (`inserted`), or taken out
/// from there: the open rows at or after it move one place, and those inside a taken-out one go.
fn renumber(set: &mut HashSet<ElementPath>, parent: &[usize], index: usize, inserted: bool) {
    let at = parent.len();
    *set = set
        .drain()
        .filter_map(|mut path| {
            if path.len() > at && path.starts_with(parent) {
                if inserted {
                    if path[at] >= index {
                        path[at] += 1;
                    }
                } else if path[at] == index {
                    return None;
                } else if path[at] > index {
                    path[at] -= 1;
                }
            }
            Some(path)
        })
        .collect();
}

/// Every element with children, as an open row.
fn collect_open(list: &[Element], path: &mut Vec<usize>, out: &mut HashSet<ElementPath>) {
    for (index, element) in list.iter().enumerate() {
        path.push(index);
        if !element.children.is_empty() {
            out.insert(path.clone());
            collect_open(&element.children, path, out);
        }
        path.pop();
    }
}

pub(crate) fn element_at<'a>(body: &'a [Element], path: &[usize]) -> Option<&'a Element> {
    let (last, parents) = path.split_last()?;
    children_at(body, parents)?.get(*last)
}

/// The children of the element at `path`, or the page body for `[]`.
pub(crate) fn children_at<'a>(body: &'a [Element], path: &[usize]) -> Option<&'a [Element]> {
    let mut list = body;
    for index in path {
        list = &list.get(*index)?.children;
    }
    Some(list)
}

/// The rows of a page: its elements depth first, each named by its path. With a version of the site chosen (WC-34b), an element that
/// version doesn't show, or that is inside one, says so in its name: "not shown here", never by colour alone.
fn rows_of(body: &[Element], version: Option<&str>) -> Vec<Row<ElementPath>> {
    fn walk(list: &[Element], path: &mut Vec<usize>, hidden: bool, version: Option<&str>, out: &mut Vec<Row<ElementPath>>) {
        for (index, element) in list.iter().enumerate() {
            path.push(index);
            let hidden = hidden || version.is_some_and(|v| !element.shows_on(v));
            let label = if hidden { format!("{} ({})", label_of(element), tr("not shown here")) } else { label_of(element) };
            out.push(Row { id: path.clone(), depth: path.len() - 1, label, has_children: !element.children.is_empty(), glyph: None });
            walk(&element.children, path, hidden, version, out);
            path.pop();
        }
    }
    let mut out = Vec::new();
    walk(body, &mut Vec::new(), false, version, &mut out);
    out
}

/// The tag's HTML name, then the layer name if there is one, then the start of the text in quotes:
/// `h1 Title`, `section`, `p Intro "Draw a page, get HTML & CSS…"`.
fn label_of(element: &Element) -> String {
    let mut label = tag_name(&element.tag);
    let name = called(element);
    if !name.is_empty() {
        label.push(' ');
        label.push_str(name);
    }
    if let Some(text) = element.text.as_deref().filter(|t| !t.trim().is_empty()) {
        label.push(' ');
        label.push(QUOTE);
        label.push_str(&excerpt(text));
        label.push(QUOTE);
    }
    if element.part.is_some() {
        label = format!("{label} ({})", tr("shared"));
    }
    label
}

/// What an element is called: its name, else, for a value of the site's data, what the value is.
pub(crate) fn called(element: &Element) -> &str {
    match &element.tag {
        Tag::Hole { name, .. } if element.name.is_empty() => name,
        _ => &element.name,
    }
}

/// The first 30 characters of `text` on one line. When that cuts a word, it is cut back to the
/// last whole word, and a cut text ends in an ellipsis.
pub(crate) fn excerpt(text: &str) -> String {
    let flat: Vec<char> = text.trim().chars().map(|c| if c.is_whitespace() { ' ' } else { c }).collect();
    if flat.len() <= EXCERPT {
        return flat.into_iter().collect();
    }
    let cuts_a_word = flat.get(EXCERPT).is_some_and(|c| *c != ' ');
    let end = if cuts_a_word { flat[..EXCERPT].iter().rposition(|c| *c == ' ').filter(|at| *at > 0).unwrap_or(EXCERPT) } else { EXCERPT };
    let mut out: String = flat[..end].iter().collect();
    out.truncate(out.trim_end().len());
    out.push(ELLIPSIS);
    out
}

/// The HTML name of a tag: `h2`, `nav`, `a`.
pub(crate) fn tag_name(tag: &Tag) -> String {
    let name = match tag {
        Tag::Heading(level) => return format!("h{}", (*level).clamp(1, 6)),
        Tag::Header => "header",
        Tag::Nav => "nav",
        Tag::Main => "main",
        Tag::Section => "section",
        Tag::Article => "article",
        Tag::Aside => "aside",
        Tag::Footer => "footer",
        Tag::Div => "div",
        Tag::P => "p",
        Tag::Ul => "ul",
        Tag::Ol => "ol",
        Tag::Li => "li",
        Tag::A { .. } => "a",
        Tag::Button | Tag::ModeSwitch { .. } => "button",
        Tag::Img { .. } => "img",
        Tag::Figure => "figure",
        Tag::Figcaption => "figcaption",
        Tag::Blockquote => "blockquote",
        Tag::Table => "table",
        Tag::Caption => "caption",
        Tag::Thead => "thead",
        Tag::Tbody => "tbody",
        Tag::Tr => "tr",
        Tag::Th { .. } => "th",
        Tag::Td => "td",
        Tag::Details => "details",
        Tag::Summary => "summary",
        Tag::Form { .. } => "form",
        Tag::Label { .. } => "label",
        Tag::Input { .. } => "input",
        Tag::Textarea { .. } => "textarea",
        Tag::Select { .. } => "select",
        Tag::SelectOption { .. } => "option",
        Tag::Submit | Tag::SignOut => "button",
        Tag::Video { load: webcraft_model::VideoLoad::Player, .. } => "iframe",
        Tag::Video { load: webcraft_model::VideoLoad::PosterFirst, .. } => "figure",
        // Markdown is written as a `div` of what it says; the layers panel names it by what it is.
        Tag::Markdown { .. } => "markdown",
        Tag::Media { kind, .. } => kind.element(),
        Tag::Carousel => "section",
        Tag::Island { .. } => "code",
        // What shows the site's data is named by what it is too: a `span` or a `div` says nothing of it.
        Tag::Hole { .. } => "value",
        Tag::Total { .. } => "total",
        Tag::Repeat { .. } => "rows",
        Tag::MonthGrid { .. } => "month",
        Tag::Served { part } => part.id(),
    };
    name.to_owned()
}

/// The command for moving the element at `path` one way, and what to say when it is done; or why
/// it can't go that way at all. Whether the document accepts it is another question, which only
/// the document answers.
pub(crate) fn shift_command(body: &[Element], path: &ElementPath, how: Shift) -> Result<(Command, &'static str), &'static str> {
    let Some((&index, parent)) = path.split_last() else { return Err(tr("Nothing is selected.")) };
    let siblings = children_at(body, parent).map_or(0, <[Element]>::len);
    let parent = parent.to_vec();
    let path = path.clone();
    match how {
        Shift::Up if index == 0 => Err(tr("It can't move up: it is already the first here.")),
        Shift::Up => Ok((Command::Move { path, parent, index: index - 1 }, tr("Moved up."))),
        Shift::Down if index + 1 >= siblings => Err(tr("It can't move down: it is already the last here.")),
        Shift::Down => Ok((Command::Move { path, parent, index: index + 1 }, tr("Moved down."))),
        Shift::Out => {
            let Some((&parent_index, grandparent)) = parent.split_last() else {
                return Err(tr("It can't move out: it is already at the top level."));
            };
            Ok((Command::Move { path, parent: grandparent.to_vec(), index: parent_index + 1 }, tr("Moved out.")))
        }
        Shift::In => {
            if index == 0 {
                return Err(tr("It can't move in: there is no element before it to hold it."));
            }
            let mut before = parent;
            before.push(index - 1);
            let Some(holder) = element_at(body, &before) else { return Err(tr("It can't move in: there is no element before it to hold it.")) };
            if matches!(holder.tag, Tag::Img { .. }) {
                return Err(tr("It can't move in: an image can't hold other elements."));
            }
            Ok((Command::Move { path, parent: before, index: holder.children.len() }, tr("Moved in.")))
        }
    }
}

impl App {
    /// Whether the lists and the tree read keys: not while a menu or dialog uses the keys, nor for
    /// a few passes after, since a menu's state settles a pass or two after the key that closed it.
    pub(crate) fn lists_listening(&mut self, ctx: &Context) -> bool {
        let pass = ctx.cumulative_pass_nr();
        let busy = self.dialog_open() || craft_ui::menu::bar::is_open(ctx) || craft_ui::menu::bar::is_focused(ctx);
        if busy {
            self.layers.busy = pass;
        }
        let listening = pass > self.layers.busy.saturating_add(SETTLE);
        if !listening && !busy {
            ctx.request_repaint();
        }
        listening
    }

    /// The Layers area's contents.
    pub(crate) fn layers(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.layers.sync(self.generation, &self.doc);
        let version = self.canvas.version.as_deref().filter(|v| *v == webcraft_model::MAIN || self.doc.site().mirrors.iter().any(|m| m.id == *v));
        let rows = self.doc.open_page().map(|page| rows_of(&page.body, version)).unwrap_or_default();
        if rows.is_empty() {
            ui.label(tr("This page is empty. Use Insert to add an element."));
            return;
        }
        let selected = self.doc.selection().cloned();
        let page = self.doc.page();
        let open = self.layers.expanded.entry(page).or_default().clone();
        let reveal = std::mem::take(&mut self.layers.reveal);
        let focus = std::mem::take(&mut self.layers.focus);
        // The tree leaves the keys to a menu or dialog while one is up, and for a few passes after:
        // a menu's state settles a pass or two after the key that closed it.
        let listening = self.lists_listening(&ctx);
        let events = ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                Tree::new(tr("Layer tree"), &rows, selected.as_ref(), &open)
                    .reveal_selected(reveal)
                    .request_focus(focus)
                    .listening(listening)
                    .show(ui)
            })
            .inner;
        for event in events {
            self.layer_event(&ctx, event);
        }
    }

    /// Selects the element at `path`, child indices joined by `/` (`1/0` is the first child of the
    /// second top-level element), as `webcraft --select` asks at start-up. A path that
    /// isn't one or doesn't exist is ignored, with the reason in the status line.
    pub fn select_path(&mut self, path: &str) {
        let indices: Result<Vec<usize>, _> = path.split('/').map(|part| part.trim().parse::<usize>()).collect();
        let Ok(indices) = indices else {
            self.status = format!("{} {}: {}", tr("Couldn't select"), path, tr("a path is numbers joined by /, like 1/0."));
            return;
        };
        match self.doc.select(Some(indices)) {
            Ok(()) => self.status = format!("{}: {}", tr("Selected"), path),
            Err(why) => self.status = format!("{} {}: {}", tr("Couldn't select"), path, why),
        }
    }

    fn layer_event(&mut self, ctx: &Context, event: Event<ElementPath>) {
        let page = self.doc.page();
        match event {
            Event::Select(path) => {
                if let Err(why) = self.doc.select(Some(path)) {
                    self.status = format!("{} {why}", tr("Couldn't select that:"));
                }
            }
            Event::Expand(path) => {
                self.layers.expanded.entry(page).or_default().insert(path);
            }
            Event::Collapse(path) => {
                self.layers.expanded.entry(page).or_default().remove(&path);
                // A selection inside what just closed would be out of sight: the closed row takes it.
                let inside = self.doc.selection().is_some_and(|s| s.len() > path.len() && s.starts_with(&path));
                if inside {
                    // The row exists, so this can't be refused.
                    let _ = self.doc.select(Some(path));
                }
            }
            // Enter has nothing to open until the properties come; F2 and Insert are the Backend list's.
            Event::Activate(_) | Event::Rename(_) | Event::Insert(_) => {}
            Event::Delete(_) => self.run_command(ctx, &CommandRef::new(commands::ELEMENT_DELETE)),
            Event::Shift(_, how) => {
                let id = match how {
                    Shift::Up => commands::ELEMENT_MOVE_UP,
                    Shift::Down => commands::ELEMENT_MOVE_DOWN,
                    Shift::Out => commands::ELEMENT_MOVE_OUT,
                    Shift::In => commands::ELEMENT_MOVE_IN,
                };
                self.run_command(ctx, &CommandRef::new(id));
            }
        }
    }

    // ---------------------------------------------------------------------------------------
    // Commands on the selected element

    /// Applies a command and says what happened in the status line, or why it was refused.
    pub(crate) fn change(&mut self, command: Command, done: &str) {
        self.status = match self.apply(command) {
            Ok(()) => done.to_owned(),
            Err(why) => format!("{} {why}", tr("Couldn't change the page:")),
        };
    }

    /// Sends a command to the document and keeps the layer tree's open rows with their elements.
    pub(crate) fn apply(&mut self, command: Command) -> Result<(), webcraft_edit::EditError> {
        self.doc.apply(command.clone())?;
        self.layers.follow(self.doc.page(), &command);
        Ok(())
    }

    /// Delete, Duplicate and the four moves.
    pub(crate) fn element_command(&mut self, id: &str) {
        let Some(path) = self.doc.selection().cloned() else {
            self.status = tr("Nothing is selected.").to_owned();
            return;
        };
        match id {
            commands::ELEMENT_DELETE => self.change(Command::Delete { path }, tr("Deleted.")),
            // A copy of a video brings the other party in again: it asks the same question (`docs/design.md` §15.6).
            commands::ELEMENT_DUPLICATE
                if self.doc.open_page().and_then(|page| element_at(&page.body, &path)).is_some_and(|el| matches!(el.tag, Tag::Video { .. })) =>
            {
                self.open_third_party_for(&path, true);
            }
            commands::ELEMENT_DUPLICATE => self.change(Command::Duplicate { path }, tr("Duplicated.")),
            commands::ELEMENT_MOVE_UP => self.shift(path, Shift::Up),
            commands::ELEMENT_MOVE_DOWN => self.shift(path, Shift::Down),
            commands::ELEMENT_MOVE_OUT => self.shift(path, Shift::Out),
            commands::ELEMENT_MOVE_IN => self.shift(path, Shift::In),
            _ => {}
        }
    }

    /// Moves the element within its siblings, out to its parent's level or into the sibling before
    /// it. When it can't go that way the status line says why and nothing changes.
    pub(crate) fn shift(&mut self, path: ElementPath, how: Shift) {
        let Some(body) = self.doc.open_page().map(|p| p.body.clone()) else { return };
        match shift_command(&body, &path, how) {
            Ok((command, done)) => self.change(command, done),
            Err(sentence) => self.say(sentence),
        }
    }

    fn say(&mut self, sentence: &str) {
        self.status = sentence.to_owned();
    }

    // ---------------------------------------------------------------------------------------
    // Insert

    /// An Insert menu item: a new element last in the selection when that is a container, else right after the selection
    /// when that fits, else last in it (at the end of the page when nothing is selected), named after the
    /// item, and selected. An image asks for its alt text first, once it is known to fit.
    pub(crate) fn insert_item(&mut self, index: usize) {
        let slug = self.doc.open_page().map(|p| p.slug.clone()).unwrap_or_default();
        let Some((label, tag)) = tags::all(&slug).into_iter().nth(index) else { return };
        if let Some(Err(why)) = self.fits().inserts.get(index) {
            self.status = format!("{} {why}", tr("Couldn't change the page:"));
            return;
        }
        if commands::needs_question(&tag) {
            self.image = Some(ImageDialog { alt: String::new(), decorative: false, fresh: true, target: None });
        } else {
            self.insert_element(tags::fresh(label, tag), label);
        }
    }

    /// What a person calls the selected element: its name, else its kind of tag.
    fn selected_name(&self) -> String {
        let element = self.doc.selection().and_then(|path| self.doc.open_page().and_then(|page| element_at(&page.body, path)));
        match element {
            Some(element) if !element.name.is_empty() => element.name.clone(),
            Some(element) => tags::kind_name(&element.tag).map_or_else(|| tag_name(&element.tag), str::to_owned),
            None => String::new(),
        }
    }

    pub(crate) fn insert_element(&mut self, element: Element, label: &str) {
        let mut trial = Trial::new(self.doc.site(), self.doc.page(), self.doc.selection());
        let (command, at) = match trial.place(&element) {
            Ok(placed) => placed,
            Err(why) => {
                self.status = format!("{} {why}", tr("Couldn't change the page:"));
                return;
            }
        };
        let relation = match at {
            Where::After => Some(tr("after")),
            Where::Inside => Some(tr("last in")),
            Where::End => None,
        };
        let done = match relation {
            Some(relation) => format!("{}: {label} ({relation} {})", tr("Added"), self.selected_name()),
            None => format!("{}: {label}", tr("Added")),
        };
        self.change(command, &done);
    }

    /// After the question: the keyboard goes back to where it was asked from, the Tag box of the
    /// properties or the layer tree.
    fn give_back_keyboard(&mut self, dialog: &ImageDialog) {
        if dialog.target.is_some() {
            self.props.focus_tag();
        } else {
            self.layers.focus = true;
        }
    }

    /// The question about an image's alt text, while there is one: a modal with the alt text field
    /// focused, a "Decorative" box, Insert (only once one of the two is given) and Cancel. Esc
    /// cancels; Enter in the field inserts. Either way the keyboard goes back to the layer tree.
    pub(crate) fn image_modal(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.image.take() else { return };
        let mut answer = None;
        egui::Modal::new(Id::unique("webcraft-image-dialog")).show(ctx, |ui| {
            let changing = dialog.target.is_some();
            let name = if changing { tr("Change to an image") } else { tr("Insert an image") };
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::Dialog);
                node.set_modal();
                node.set_label(name);
            });
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                answer = Some(false);
            }
            ui.heading(name);
            ui.add_space(4.0);
            let prompt = ui.label(tr("Alt text: what the image shows"));
            let field = ui
                .add(TextEdit::singleline(&mut dialog.alt).desired_width(320.0))
                .labelled_by(prompt.id)
                .tip(tr("Words that say what the image shows, for people who cannot see it."));
            if std::mem::take(&mut dialog.fresh) {
                field.request_focus();
            }
            ui.checkbox(&mut dialog.decorative, tr("Decorative"))
                .tip(tr("Marks the image as only decoration, so screen readers skip it and it needs no alt text."));
            let ready = dialog.decorative || !dialog.alt.trim().is_empty();
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if enter {
                if ready {
                    answer = Some(true);
                } else {
                    field.request_focus();
                }
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(ready, egui::Button::new(if changing { tr("Change") } else { tr("Insert") }))
                    .tip(tr("Puts the image on the page."))
                    .clicked()
                {
                    answer = Some(true);
                }
                if ui.button(tr("Cancel")).tip(tr("Closes this window and changes nothing.")).clicked() {
                    answer = Some(false);
                }
            });
        });
        match answer {
            None => self.image = Some(dialog),
            Some(false) => {
                self.give_back_keyboard(&dialog);
                self.status = tr("Cancelled.").to_owned();
            }
            Some(true) => {
                self.give_back_keyboard(&dialog);
                let alt = if dialog.decorative { Alt::Decorative } else { Alt::Text(dialog.alt.trim().to_owned()) };
                let tag = Tag::Img { src: String::new(), alt };
                match dialog.target {
                    Some(path) => self.change(Command::SetTag { path, tag }, tr("Changed to an image.")),
                    None => {
                        let label = tr("Image");
                        self.insert_element(Element::new(tag, label), label);
                    }
                }
            }
        }
    }
}
