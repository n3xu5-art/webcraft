//! What the editor offers: which Insert items, moves and tags fit the selected element.
//!
//! There is one judge, [`webcraft_edit::Document`]: a command fits when the document accepts it,
//! so the content rules, drawings and colours are all covered and none is written out a second
//! time here. The answers for the current selection are worked out once per document generation,
//! revision, page and selection, and kept until one of them changes.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;

use webcraft_edit::{Command, Document, ElementPath};
use webcraft_model::{Element, IslandSyntax, Site, Tag};

use crate::App;
use crate::layers::{children_at, shift_command};
use crate::tags;
use crate::tr;
use crate::tree::Shift;

/// Where an inserted element goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Where {
    /// Right after the selection, at its level.
    After,
    /// Last among the selection's children.
    Inside,
    /// At the end of the page: nothing is selected.
    End,
}

/// A copy of the document to try commands on: the site, the open page and the selection, without
/// the history.
pub struct Trial {
    doc: Document,
}

impl Trial {
    pub fn new(site: &Site, page: usize, selection: Option<&ElementPath>) -> Self {
        let mut doc = Document::new(site.clone());
        // Refused only for a page or element that doesn't exist; the commands tried then say so.
        let _ = doc.set_page(page);
        if let Some(path) = selection {
            let _ = doc.select(Some(path.clone()));
        }
        Trial { doc }
    }

    /// Whether the document accepts `command`, or the sentence it refuses with. The trial is left
    /// as it was.
    pub fn accepts(&mut self, command: Command) -> Result<(), String> {
        match self.doc.apply(command) {
            Ok(()) => {
                self.doc.undo();
                Ok(())
            }
            Err(why) => Err(why.to_string()),
        }
    }

    /// Where `element` can be inserted: last inside the selection when it is a container and that fits, else right after it, else
    /// (for what is not a container) last inside it, else nowhere (the sentence of the first refusal). With nothing selected, at the
    /// end of the page.
    pub fn place(&mut self, element: &Element) -> Result<(Command, Where), String> {
        // The model lets the button be made before the provider (publishing judges it), but Insert doesn't offer it without one.
        if element.tag == webcraft_model::Tag::SignOut && self.doc.site().backend.auth.is_empty() {
            return Err(tr("Add a way to sign in first").to_owned());
        }
        // A field a person inserts is named so that no other field of the page has its name: a form sends fields by name.
        let element = &self.with_free_names(element);
        let add = |parent: ElementPath, index: usize| Command::Add { parent, index, element: element.clone() };
        let candidates: Vec<(Command, Where)> = {
            let body = self.doc.open_page().map(|page| page.body.as_slice());
            match (self.doc.selection(), body) {
                (Some(path), Some(body)) => match path.split_last() {
                    Some((last, parent)) => {
                        let inside = children_at(body, path).map_or(0, <[Element]>::len);
                        let after = (add(parent.to_vec(), last.saturating_add(1)), Where::After);
                        let last_in = (add(path.clone(), inside), Where::Inside);
                        // A container takes the new element last inside it; anything else, right after it.
                        if crate::layers::element_at(body, path).is_some_and(|e| tags::is_container(&e.tag)) {
                            vec![last_in, after]
                        } else {
                            vec![after, last_in]
                        }
                    }
                    None => Vec::new(),
                },
                (None, Some(body)) => vec![(add(Vec::new(), body.len()), Where::End)],
                // No open page: the document says so.
                (_, None) => vec![(add(Vec::new(), 0), Where::End)],
            }
        };
        let mut first = None;
        for (command, at) in candidates {
            match self.accepts(command.clone()) {
                Ok(()) => return Ok((command, at)),
                Err(why) => {
                    first.get_or_insert(why);
                }
            }
        }
        Err(first.unwrap_or_else(|| tr("Nothing is selected.").to_owned()))
    }

    /// `element` with each field's name made one the open page doesn't use yet (`field`, then `field-2`, and so on), so that
    /// inserting two of the same kind never makes the second refused.
    fn with_free_names(&self, element: &Element) -> Element {
        let mut taken: BTreeSet<String> = BTreeSet::new();
        let mut todo: Vec<&Element> = self.doc.open_page().map(|p| p.body.iter().collect()).unwrap_or_default();
        while let Some(el) = todo.pop() {
            if let Some(name) = field_name(&el.tag) {
                taken.insert(name.to_owned());
            }
            todo.extend(el.children.iter());
        }
        let mut out = element.clone();
        let mut todo: Vec<&mut Element> = vec![&mut out];
        while let Some(el) = todo.pop() {
            if let Some(name) = field_name_mut(&mut el.tag) {
                let base = name.clone();
                let mut n = 1usize;
                while taken.contains(name.as_str()) {
                    n = n.saturating_add(1);
                    *name = format!("{base}-{n}");
                }
                taken.insert(name.clone());
            }
            todo.extend(el.children.iter_mut());
        }
        out
    }

    /// Where the video `element` can go, found as [`Trial::place`] finds a place for any element (after the selection when that
    /// fits, else inside it, else at the end of the page), but as the designer's `AddThirdParty`: the confirmation has been
    /// answered, which is what the flag says. Nothing else in the window builds this command. When no place takes it, the
    /// sentence of the first refusal.
    pub(crate) fn place_video(&mut self, element: &Element) -> Result<Command, String> {
        let mut first = None;
        for command in self.video_candidates(element) {
            match self.accepts(command.clone()) {
                Ok(()) => return Ok(command),
                Err(why) => {
                    first.get_or_insert(why);
                }
            }
        }
        Err(first.unwrap_or_else(|| tr("Nothing is selected.").to_owned()))
    }

    fn video_candidates(&self, element: &Element) -> Vec<Command> {
        let add = |parent: ElementPath, index: usize| Command::AddThirdParty { parent, index, element: element.clone(), designer: true };
        let body = self.doc.open_page().map(|page| page.body.as_slice());
        match (self.doc.selection(), body) {
            (Some(path), Some(body)) => match path.split_last() {
                Some((last, parent)) => {
                    let inside = children_at(body, path).map_or(0, <[Element]>::len);
                    vec![add(parent.to_vec(), last.saturating_add(1)), add(path.clone(), inside)]
                }
                None => Vec::new(),
            },
            (None, Some(body)) => vec![add(Vec::new(), body.len())],
            (_, None) => vec![add(Vec::new(), 0)],
        }
    }

    /// The moves, as the layer tree makes them, then tried.
    fn shift(&mut self, how: Shift) -> Result<(), String> {
        let Some(path) = self.doc.selection().cloned() else { return Err(tr("Nothing is selected.").to_owned()) };
        let command = {
            let body = self.doc.open_page().map(|page| page.body.as_slice()).unwrap_or_default();
            shift_command(body, &path, how)
        };
        match command {
            Ok((command, _)) => self.accepts(command),
            Err(sentence) => Err(sentence.to_owned()),
        }
    }
}

/// The answers for one selection.
#[derive(Clone, Debug, Default)]
pub struct Answers {
    /// For each of [`tags::all`], where Insert would put it, or why nowhere.
    pub inserts: Vec<Result<Where, String>>,
    /// Where Insert → Code island… would put an island, or why nowhere. Any syntax fits wherever
    /// another does, so one is tried.
    pub island: Option<Result<Where, String>>,
    pub delete: Option<Result<(), String>>,
    pub duplicate: Option<Result<(), String>>,
    pub up: Option<Result<(), String>>,
    pub down: Option<Result<(), String>>,
    pub out: Option<Result<(), String>>,
    pub into: Option<Result<(), String>>,
    /// For each of [`tags::all`], whether the selected element can become it, or why not. Empty
    /// when nothing is selected.
    pub tags: Vec<Result<(), String>>,
}

impl Answers {
    /// Whether the Insert item at `index` of [`tags::all`] fits somewhere.
    pub fn insert_ok(&self, index: usize) -> bool {
        self.inserts.get(index).is_some_and(Result::is_ok)
    }

    /// Whether a code island fits somewhere.
    pub fn island_ok(&self) -> bool {
        matches!(self.island, Some(Ok(_)))
    }

    /// Whether the element command `id` (`commands::ELEMENT_*`) would be accepted. A command that
    /// isn't one of the six, or with nothing selected, is not.
    pub fn element_ok(&self, id: &str) -> bool {
        use crate::commands::{ELEMENT_DELETE, ELEMENT_DUPLICATE, ELEMENT_MOVE_DOWN, ELEMENT_MOVE_IN, ELEMENT_MOVE_OUT, ELEMENT_MOVE_UP};
        let answer = match id {
            ELEMENT_DELETE => &self.delete,
            ELEMENT_DUPLICATE => &self.duplicate,
            ELEMENT_MOVE_UP => &self.up,
            ELEMENT_MOVE_DOWN => &self.down,
            ELEMENT_MOVE_OUT => &self.out,
            ELEMENT_MOVE_IN => &self.into,
            _ => return false,
        };
        matches!(answer, Some(Ok(())))
    }

    /// Works out every answer for the document as it is (the site, page and selection).
    pub fn work_out(site: &Site, page: usize, selection: Option<&ElementPath>) -> Answers {
        let mut trial = Trial::new(site, page, selection);
        let slug = site.pages.get(page).map(|p| p.slug.clone()).unwrap_or_default();
        let entries = tags::all(&slug);
        let inserts = entries.iter().map(|(label, tag)| trial.place(&tags::fresh(label, tag.clone())).map(|(_, at)| at)).collect();
        let island = Element::new(Tag::Island { syntax: IslandSyntax::Jsx, source: String::new() }, tags::island_name());
        let island = Some(trial.place(&island).map(|(_, at)| at));
        let mut answers = Answers { inserts, island, ..Answers::default() };
        let Some(path) = selection else { return answers };
        answers.delete = Some(trial.accepts(Command::Delete { path: path.clone() }));
        answers.duplicate = Some(trial.accepts(Command::Duplicate { path: path.clone() }));
        answers.up = Some(trial.shift(Shift::Up));
        answers.down = Some(trial.shift(Shift::Down));
        answers.out = Some(trial.shift(Shift::Out));
        answers.into = Some(trial.shift(Shift::In));
        let current = trial.doc.open_page().and_then(|page| crate::layers::element_at(&page.body, path)).map(|e| e.tag.clone());
        answers.tags = entries
            .iter()
            .map(|(_, tag)| {
                if current.as_ref().is_some_and(|now| tags::same_kind(now, tag)) {
                    Ok(())
                } else {
                    trial.accepts(Command::SetTag { path: path.clone(), tag: tag.clone() })
                }
            })
            .collect();
        answers
    }
}

/// What the answers were worked out for.
type Key = (u64, u64, usize, Option<ElementPath>);

/// The answers as last worked out, and how many times that has been done.
#[derive(Default)]
pub struct FitsCache {
    answers: RefCell<Option<(Key, Rc<Answers>)>>,
    runs: Cell<u64>,
}

impl FitsCache {
    /// How many times the answers have been worked out.
    pub fn runs(&self) -> u64 {
        self.runs.get()
    }
}

impl App {
    /// The answers for the current selection, worked out again only when the document, its
    /// revision, the open page or the selection has changed.
    pub(crate) fn fits(&self) -> Rc<Answers> {
        let key: Key = (self.generation, self.doc.revision(), self.doc.page(), self.doc.selection().cloned());
        if let Some((seen, answers)) = &*self.fits.answers.borrow()
            && *seen == key
        {
            return answers.clone();
        }
        let answers = Rc::new(Answers::work_out(self.doc.site(), key.2, key.3.as_ref()));
        self.fits.runs.set(self.fits.runs.get().saturating_add(1));
        *self.fits.answers.borrow_mut() = Some((key, answers.clone()));
        answers
    }

    /// How many times [`App::fits`] has had to work its answers out, for tests of the cache.
    #[doc(hidden)]
    pub fn fits_runs(&self) -> u64 {
        self.fits.runs()
    }
}

/// The name a form sends a field by.
fn field_name(tag: &Tag) -> Option<&str> {
    match tag {
        Tag::Input { name, .. } | Tag::Textarea { name, .. } | Tag::Select { name, .. } => Some(name),
        _ => None,
    }
}

fn field_name_mut(tag: &mut Tag) -> Option<&mut String> {
    match tag {
        Tag::Input { name, .. } | Tag::Textarea { name, .. } | Tag::Select { name, .. } => Some(name),
        _ => None,
    }
}
