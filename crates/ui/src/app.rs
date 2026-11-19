//! The editor window: the document, the six areas, the menus, the file actions and the shortcuts.

use std::collections::hash_map::DefaultHasher;
use std::fmt::Display;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use craft_keymap::egui::Dispatcher;
use craft_keymap::{Active, CommandRef, Keymap, Platform};
use craft_menu::{BarStyle, Gate, LayoutOptions, MenuBar, MenuBarUi, Target};
use egui::accesskit::{Live, Role};
use egui::{Context, Key, Modifiers, RichText, Sense, StrokeKind, Ui, ViewportCommand};
use webcraft_edit::{Document, ElementPath};

use crate::canvas::{self, CanvasState};
use crate::code::CodeState;
use crate::commands::{self, MenuState, RECENT_LIMIT};
use crate::files::{Answer, Ask, Choice, Files};
use crate::layers::{ImageDialog, LayersState, element_at};
use crate::properties::PropertiesState;
use crate::regions::Region;
use crate::site::blank_site;
use crate::tr;

/// What to do once unsaved changes have been dealt with.
#[derive(Clone, Debug, PartialEq)]
enum After {
    Nothing,
    New,
    /// Open this file, or ask which when `None`.
    Open(Option<PathBuf>),
    Quit,
}

/// A question that has been asked through [`Files`] and not yet answered.
#[derive(Clone, Debug, PartialEq)]
enum Pending {
    Open,
    SaveAs(After),
    Export,
    Discard(After),
}

/// Whether undo and redo have anything to do, as of one revision of one document.
#[derive(Clone, Copy)]
struct History {
    generation: u64,
    revision: u64,
    can_undo: bool,
    can_redo: bool,
}

/// The problems of one revision of one document, as sentences.
struct Problems {
    generation: u64,
    revision: u64,
    sentences: Vec<String>,
}

/// The WebCraft editor. Draw it with [`App::ui`] once per frame.
///
/// Changes to the site go through `document_mut().apply(..)`. To start on another document use
/// [`App::open_document`], so that what is cached about the old one is dropped.
pub struct App {
    pub(crate) doc: Document,
    /// Counts the documents opened, so caches know a document was replaced.
    pub(crate) generation: u64,
    path: Option<PathBuf>,
    /// The last save wrote nothing: the document counts as edited although `Document` says it is
    /// clean (it clears that before the file is written).
    files: Box<dyn Files>,
    pending: Vec<(Ask, Pending)>,
    pub(crate) focus: Option<Region>,
    pub(crate) pending_focus: Option<Region>,
    rects: [egui::Rect; 6],
    show_code: bool,
    show_problems: bool,
    pub(crate) status: String,
    recent: Vec<String>,
    history: Option<History>,
    problems: Option<Problems>,
    keymap: Option<Keymap>,
    dispatcher: Dispatcher,
    title: String,
    native_menu: bool,
    closing: bool,
    /// The layer tree's own state: which rows are open, and what to scroll to.
    pub(crate) layers: LayersState,
    /// The question about a new image's alt text, while it is open.
    pub(crate) image: Option<ImageDialog>,
    /// The properties form's own state: the width edits go to, and half-made edits.
    pub(crate) props: PropertiesState,
    /// The canvas's own state: the page width, and the page as last laid out.
    pub(crate) canvas: CanvasState,
    /// The code area's own state: the files as last written, and where it has scrolled to.
    pub(crate) code: CodeState,
    /// The selection as of the last frame, and the document it was in, to say when it changes.
    announced: (u64, Option<ElementPath>),
}

impl App {
    /// A new site (one page, `index`, titled "Home") and no file.
    pub fn new(files: Box<dyn Files>) -> App {
        App {
            doc: Document::new(blank_site()),
            generation: 0,
            path: None,
            files,
            pending: Vec::new(),
            focus: None,
            pending_focus: None,
            rects: [egui::Rect::NOTHING; 6],
            show_code: true,
            show_problems: true,
            status: tr("Ready.").to_owned(),
            recent: Vec::new(),
            history: None,
            problems: None,
            keymap: None,
            dispatcher: Dispatcher::new(),
            title: String::new(),
            native_menu: false,
            closing: false,
            layers: LayersState::default(),
            image: None,
            props: PropertiesState::default(),
            canvas: CanvasState::default(),
            code: CodeState::default(),
            announced: (0, None),
        }
    }

    pub fn document(&self) -> &Document {
        &self.doc
    }

    /// The document, to send it commands.
    pub fn document_mut(&mut self) -> &mut Document {
        &mut self.doc
    }

    /// The file the document was opened from or last saved to.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Whether there are changes that haven't been saved.
    pub fn is_edited(&self) -> bool {
        self.doc.is_dirty()
    }

    /// The window title: `name — WebCraft`, with `(edited)` after the name when there are unsaved
    /// changes.
    pub fn title(&self) -> String {
        let name = &self.doc.site().name;
        if self.is_edited() { format!("{name} ({}) — {}", tr("edited"), tr("WebCraft")) } else { format!("{name} — {}", tr("WebCraft")) }
    }

    /// The area that has the keyboard, once F6 or a click has put it in one.
    pub fn focused_region(&self) -> Option<Region> {
        self.focus
    }

    /// The last thing said in the status line, which is also a live region.
    pub fn status(&self) -> &str {
        &self.status
    }

    /// The recent files, most recent first (at most five). The app keeps them between runs.
    pub fn recent(&self) -> &[String] {
        &self.recent
    }

    pub fn set_recent(&mut self, recent: Vec<String>) {
        self.recent = recent;
        self.recent.truncate(RECENT_LIMIT);
    }

    /// The platform draws the menu bar (macOS): the window doesn't.
    pub fn use_native_menu(&mut self, on: bool) {
        self.native_menu = on;
    }

    /// Whether a question is waiting for an answer: menus and shortcuts wait too.
    pub fn dialog_open(&self) -> bool {
        !self.pending.is_empty() || self.image.is_some()
    }

    /// A number that changes whenever the menus would look different, for syncing a native menu.
    pub fn menu_state_hash(&self) -> u64 {
        let mut h = DefaultHasher::new();
        (self.generation, self.doc.revision(), self.is_edited(), self.show_code, self.show_problems, self.dialog_open()).hash(&mut h);
        self.doc.selection().is_some().hash(&mut h);
        self.recent.hash(&mut h);
        h.finish()
    }

    /// The menus for `platform`, before it lays them out (`craft_menu::layout`).
    pub fn menu_bar(&self, platform: Platform) -> MenuBar {
        let (can_undo, can_redo) = self.history.map_or((false, false), |h| (h.can_undo, h.can_redo));
        let state = MenuState {
            can_undo,
            can_redo,
            has_selection: self.doc.selection().is_some(),
            show_code: self.show_code,
            show_problems: self.show_problems,
            recent: &self.recent,
        };
        commands::menu_bar(&commands::keymap(platform), &state)
    }

    fn visible(&self, region: Region) -> bool {
        match region {
            Region::Code => self.show_code,
            Region::Problems => self.show_problems,
            _ => true,
        }
    }

    // ---------------------------------------------------------------------------------------
    // Commands

    /// Runs a command. Menus, shortcuts and the platform's menu bar all come here.
    pub fn run_command(&mut self, ctx: &Context, command: &CommandRef) {
        if self.dialog_open() {
            return;
        }
        match command.id.as_str() {
            commands::FILE_NEW => self.guard(ctx, After::New),
            commands::FILE_OPEN => self.guard(ctx, After::Open(None)),
            commands::FILE_SAVE => self.save(ctx, After::Nothing),
            commands::FILE_SAVE_AS => self.save_as(),
            commands::FILE_EXPORT => {
                let ask = self.files.export_folder();
                self.pending.push((ask, Pending::Export));
            }
            commands::EDIT_UNDO => self.undo(),
            commands::EDIT_REDO => self.redo(),
            commands::VIEW_CODE => self.show_code = self.toggled(Region::Code, self.show_code),
            commands::VIEW_PROBLEMS => self.show_problems = self.toggled(Region::Problems, self.show_problems),
            commands::VIEW_NEXT_AREA => self.step_focus(ctx, true),
            commands::VIEW_PREVIOUS_AREA => self.step_focus(ctx, false),
            commands::ELEMENT_DELETE
            | commands::ELEMENT_DUPLICATE
            | commands::ELEMENT_MOVE_UP
            | commands::ELEMENT_MOVE_DOWN
            | commands::ELEMENT_MOVE_OUT
            | commands::ELEMENT_MOVE_IN => {
                self.element_command(command.id.as_str());
            }
            commands::HELP_ABOUT => self.files.tell(tr("WebCraft writes plain HTML and CSS files that you own.")),
            commands::APP_QUIT => self.guard(ctx, After::Quit),
            id if id.starts_with(commands::INSERT) => {
                if let Some(index) = id.strip_prefix(commands::INSERT).and_then(|n| n.parse::<usize>().ok()) {
                    self.insert_item(index);
                }
            }
            id => {
                let recent = id.strip_prefix(commands::OPEN_RECENT).and_then(|n| n.parse::<usize>().ok()).and_then(|n| self.recent.get(n));
                if let Some(path) = recent {
                    let path = PathBuf::from(path);
                    self.guard(ctx, After::Open(Some(path)));
                }
            }
        }
    }

    /// Flips an area on or off; an area that goes while it has the keyboard hands it to the canvas.
    fn toggled(&mut self, region: Region, shown: bool) -> bool {
        if shown && self.focus == Some(region) {
            self.pending_focus = Some(Region::Canvas);
            self.focus = Some(Region::Canvas);
        }
        self.status = format!("{}: {}", region.name(), if shown { tr("hidden") } else { tr("shown") });
        !shown
    }

    pub(crate) fn undo(&mut self) {
        self.status = if self.doc.undo() { tr("Undone.") } else { tr("Nothing to undo.") }.to_owned();
    }

    pub(crate) fn redo(&mut self) {
        self.status = if self.doc.redo() { tr("Redone.") } else { tr("Nothing to redo.") }.to_owned();
    }

    fn step_focus(&mut self, ctx: &Context, forward: bool) {
        let next = Region::step(self.focus, forward, |r| self.visible(r));
        self.pending_focus = next;
        self.focus = next;
        ctx.request_repaint();
    }

    // ---------------------------------------------------------------------------------------
    // Files

    /// Does `after`, once any unsaved changes have been saved or let go.
    fn guard(&mut self, ctx: &Context, after: After) {
        if self.is_edited() {
            let name = self.doc.site().name.clone();
            let ask = self.files.confirm_discard(&name);
            self.pending.push((ask, Pending::Discard(after)));
        } else {
            self.finish(ctx, after);
        }
    }

    fn finish(&mut self, ctx: &Context, after: After) {
        match after {
            After::Nothing => {}
            After::New => {
                self.open_document(Document::new(blank_site()), None);
                self.status = tr("New site.").to_owned();
            }
            After::Open(Some(path)) => self.open_path(&path),
            After::Open(None) => {
                let ask = self.files.open();
                self.pending.push((ask, Pending::Open));
            }
            After::Quit => {
                self.closing = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }

    /// Makes `doc` the document being edited, saved at `path` if it came from a file. Nothing is
    /// asked about the document it replaces.
    pub fn open_document(&mut self, doc: Document, path: Option<PathBuf>) {
        self.doc = doc;
        self.generation = self.generation.wrapping_add(1);
        self.path = path;
        self.history = None;
        self.problems = None;
        self.layers = LayersState::default();
        self.image = None;
        self.props = PropertiesState::default();
        self.canvas = CanvasState::default();
        self.code = CodeState::default();
    }

    fn open_path(&mut self, path: &Path) {
        if let Err(why) = self.load(path) {
            self.fail(&format!("{} {}", tr("Couldn't open"), path.display()), why);
        }
    }

    /// Reads the file at `path` and makes it the document, remembering it as a recent file.
    fn load(&mut self, path: &Path) -> Result<(), String> {
        let doc = self.files.read(path).and_then(|text| Document::open_json(&text).map_err(|e| e.to_string()))?;
        self.open_document(doc, Some(path.to_owned()));
        self.remember(path);
        self.status = format!("{}: {}", tr("Opened"), self.doc.site().name);
        Ok(())
    }

    /// Opens the file at `path` as File → Open does, for a path given when the editor starts. Nothing
    /// is asked about the document it replaces. A file that can't be read leaves the document as it
    /// is, with the reason in the status line.
    pub fn open_file(&mut self, path: &Path) {
        if let Err(why) = self.load(path) {
            self.status = format!("{} {}: {why}", tr("Couldn't open"), path.display());
        }
    }

    fn save(&mut self, ctx: &Context, after: After) {
        match self.path.clone() {
            Some(path) => {
                if self.write_to(&path) {
                    self.finish(ctx, after);
                }
            }
            None => self.save_as_then(after),
        }
    }

    fn save_as(&mut self) {
        self.save_as_then(After::Nothing);
    }

    fn save_as_then(&mut self, after: After) {
        let suggested = format!("{}.webcraft", self.doc.site().name);
        let ask = self.files.save_as(&suggested);
        self.pending.push((ask, Pending::SaveAs(after)));
    }

    /// Writes the document to `path`. Returns whether it was written.
    fn write_to(&mut self, path: &Path) -> bool {
        let text = match self.doc.to_json() {
            Ok(text) => text,
            Err(why) => {
                self.fail(tr("Couldn't save the site"), why);
                return false;
            }
        };
        match self.files.write(path, &text) {
            Ok(()) => {
                self.doc.mark_saved();
                self.path = Some(path.to_owned());
                self.remember(path);
                self.status = format!("{}: {}", tr("Saved"), self.doc.site().name);
                true
            }
            Err(why) => {
                self.fail(&format!("{} {}", tr("Couldn't save"), path.display()), why);
                false
            }
        }
    }

    fn export_to(&mut self, dir: &Path) {
        match self.files.write_site(dir, self.doc.site()) {
            Ok(count) => {
                let written = written(count);
                let mut message = written.clone();
                let problems = self.doc.problems();
                if !problems.is_empty() {
                    message.push_str(". ");
                    message.push_str(tr("Warnings:"));
                    for problem in problems {
                        message.push_str("\n- ");
                        message.push_str(&problem.to_string());
                    }
                }
                self.files.tell(&message);
                self.status = written;
            }
            Err(why) => self.fail(tr("Couldn't export the site"), why),
        }
    }

    /// Tells an error as a sentence, in a message and in the status line.
    pub(crate) fn fail(&mut self, what: &str, why: impl Display) {
        let message = format!("{what}: {why}");
        self.files.tell(&message);
        self.status = message;
    }

    fn remember(&mut self, path: &Path) {
        let text = path.to_string_lossy().into_owned();
        self.recent.retain(|r| *r != text);
        self.recent.insert(0, text);
        self.recent.truncate(RECENT_LIMIT);
    }

    fn answered(&mut self, ctx: &Context, what: Pending, answer: Answer) {
        match (what, answer) {
            (_, Answer::Failed(why)) => self.fail(tr("Couldn't ask"), why),
            (Pending::Open, Answer::Path(path)) => self.open_path(&path),
            (Pending::SaveAs(after), Answer::Path(path)) => {
                if self.write_to(&path) {
                    self.finish(ctx, after);
                }
            }
            (Pending::Export, Answer::Path(dir)) => self.export_to(&dir),
            (Pending::Discard(after), Answer::Choice(Choice::Save)) => self.save(ctx, after),
            (Pending::Discard(after), Answer::Choice(Choice::DontSave)) => self.finish(ctx, after),
            _ => self.status = tr("Cancelled.").to_owned(),
        }
    }

    /// Asks about unsaved changes when the window's close button is pressed. Also called from the
    /// frame; asking twice in one frame is harmless.
    pub fn close_requested(&mut self, ctx: &Context) {
        if self.closing || !ctx.input(|i| i.viewport().close_requested()) || !self.is_edited() {
            return;
        }
        ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        if !self.pending.iter().any(|(_, p)| *p == Pending::Discard(After::Quit)) {
            self.guard(ctx, After::Quit);
        }
    }

    // ---------------------------------------------------------------------------------------
    // The frame

    /// Draws one frame: the menus, the six areas and the status line, and runs what the keyboard
    /// and menus asked for.
    pub fn ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let said = self.status.clone();
        self.begin_frame(&ctx);
        self.close_requested(&ctx);
        self.keys(&ctx);

        if !self.native_menu {
            egui::Panel::top("webcraft-menu").show(ui, |ui| self.menu(ui));
        }
        egui::Panel::bottom("webcraft-status").show(ui, |ui| self.status_line(ui));
        if self.show_code || self.show_problems {
            egui::Panel::bottom("webcraft-bottom").resizable(true).default_size(170.0).show(ui, |ui| self.bottom(ui));
        }
        egui::Panel::left("webcraft-left").resizable(true).default_size(260.0).show(ui, |ui| {
            egui::Panel::top("webcraft-pages").resizable(true).default_size(180.0).show(ui, |ui| self.region(ui, Region::Pages));
            egui::CentralPanel::default().show(ui, |ui| self.region(ui, Region::Layers));
        });
        egui::Panel::right("webcraft-properties").resizable(true).default_size(280.0).show(ui, |ui| self.region(ui, Region::Properties));
        egui::CentralPanel::default().show(ui, |ui| self.region(ui, Region::Canvas));
        self.image_modal(&ctx);
        self.announce_selection(&said);
    }

    /// Says a new selection in the status line, by role and name, whichever area made it, unless
    /// something more specific was said this frame (what a command did). The status line is a
    /// live region, so it is read out.
    fn announce_selection(&mut self, said: &str) {
        let now = (self.generation, self.doc.selection().cloned());
        let before = std::mem::replace(&mut self.announced, now.clone());
        if now.1 == before.1 || (now.1.is_none() && now.0 != before.0) || self.status != said {
            return;
        }
        self.status = match &now.1 {
            None => tr("Nothing selected.").to_owned(),
            Some(path) => {
                let slug = self.doc.open_page().map(|p| p.slug.as_str()).unwrap_or_default();
                match self.doc.open_page().and_then(|page| element_at(&page.body, path)) {
                    Some(element) => format!("{}: {}", tr("Selected"), canvas::describe(element, slug)),
                    None => return,
                }
            }
        };
    }

    /// What happens before anything is drawn: the keymap for this platform, answers that came in,
    /// the area that has the keyboard, the window title and whether undo has anything to undo.
    fn begin_frame(&mut self, ctx: &Context) {
        let platform = craft_keymap::egui::platform(ctx);
        if self.keymap.as_ref().is_none_or(|k| k.platform() != platform) {
            self.keymap = Some(commands::keymap(platform));
        }
        for (ask, answer) in self.files.answers() {
            if let Some(at) = self.pending.iter().position(|(a, _)| *a == ask) {
                let (_, what) = self.pending.remove(at);
                self.answered(ctx, what, answer);
            }
        }
        self.sync_focus(ctx);
        let title = self.title();
        if title != self.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
        }
        self.refresh_history();
    }

    /// Notes which area the focused widget is in.
    fn sync_focus(&mut self, ctx: &Context) {
        if craft_menu::bar::is_open(ctx) || craft_menu::bar::is_focused(ctx) {
            return;
        }
        let Some(id) = ctx.memory(|m| m.focused()) else { return };
        let Some(response) = ctx.read_response(id) else { return };
        // The part of the widget that shows: a tall tree's middle may be off the screen.
        let shown = if response.interact_rect.is_positive() { response.interact_rect } else { response.rect };
        let at = shown.center();
        if let Some(region) = Region::ALL.into_iter().find(|r| self.rects[r.index()].contains(at)) {
            self.focus = Some(region);
        }
    }

    /// Whether undo and redo would do anything, kept per revision for the menu.
    fn refresh_history(&mut self) {
        let key = (self.generation, self.doc.revision());
        if self.history.is_some_and(|h| (h.generation, h.revision) == key) {
            return;
        }
        let can_undo = self.doc.can_undo();
        let can_redo = self.doc.can_redo();
        self.history = Some(History { generation: key.0, revision: key.1, can_undo, can_redo });
    }

    fn problem_sentences(&mut self) -> &[String] {
        let key = (self.generation, self.doc.revision());
        if !self.problems.as_ref().is_some_and(|p| (p.generation, p.revision) == key) {
            let sentences = self.doc.problems().iter().map(ToString::to_string).collect();
            self.problems = Some(Problems { generation: key.0, revision: key.1, sentences });
        }
        self.problems.as_ref().map_or(&[], |p| p.sentences.as_slice())
    }

    /// Shortcuts, then Esc in the canvas.
    fn keys(&mut self, ctx: &Context) {
        if self.dialog_open() {
            return;
        }
        craft_menu::bar::leave_for_shortcut(ctx);
        if craft_menu::bar::is_open(ctx) || craft_menu::bar::is_focused(ctx) {
            return;
        }
        // The code panes are text fields to the keyboard but take no typing: shortcuts still work in them.
        let typing = ctx.text_edit_focused() && self.focus != Some(Region::Code);
        if typing {
            self.field_undo_keys(ctx);
        }
        let hits = match self.keymap.as_ref() {
            Some(keymap) => {
                let panel = (self.focus == Some(Region::Layers)).then(|| Region::Layers.name());
                let active = Active { panel, typing, ..Active::NONE };
                let dispatcher = &mut self.dispatcher;
                ctx.input_mut(|input| dispatcher.dispatch(input, keymap, &active))
            }
            None => Vec::new(),
        };
        for hit in hits {
            self.run_command(ctx, &hit.command);
        }
        if self.focus == Some(Region::Canvas) && !typing && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            // Clearing a selection that exists can't fail; there is nothing to say if it does.
            let _ = self.doc.select(None);
            self.pending_focus = Some(Region::Layers);
            self.focus = Some(Region::Layers);
            ctx.request_repaint();
        }
    }

    fn menu(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        // The default fonts have no "⋯", "✓" or "●": say them with glyphs they do have.
        let translate = |english: &'static str| if english == "⋯" { "…".to_owned() } else { tr(english).to_owned() };
        let style = BarStyle { check_mark: "√".to_owned(), radio_mark: "•".to_owned(), ..BarStyle::from_style(ui.style()) };
        let options = LayoutOptions { label: &translate, ..LayoutOptions::new(tr("WebCraft")) };
        let bar =
            craft_menu::layout(&self.menu_bar(self.keymap.as_ref().map_or(Platform::current(), Keymap::platform)), Target::current(), &options).bar;
        let gate =
            Gate { modal: self.dialog_open(), recording_shortcut: false, text_editing: ctx.text_edit_focused() && self.focus != Some(Region::Code) };
        for command in MenuBarUi::new(&bar).gate(gate).style(style).label(&translate).show(ui) {
            self.run_command(&ctx, &command);
        }
    }

    /// The status line is a polite live region: what it says is read out without moving focus.
    fn status_line(&self, ui: &mut Ui) {
        let response = ui.label(self.status.as_str());
        let text = self.status.clone();
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_role(Role::Status);
            node.set_label(text);
            node.set_live(Live::Polite);
        });
    }

    fn bottom(&mut self, ui: &mut Ui) {
        match (self.show_code, self.show_problems) {
            (true, true) => {
                ui.columns(2, |columns| {
                    if let [code, problems] = columns {
                        self.region(code, Region::Code);
                        self.region(problems, Region::Problems);
                    }
                });
            }
            (true, false) => self.region(ui, Region::Code),
            (false, true) => self.region(ui, Region::Problems),
            (false, false) => {}
        }
    }

    /// One area: a region for assistive technology, its heading (which F6 focuses) and its
    /// contents.
    fn region(&mut self, ui: &mut Ui, region: Region) {
        let name = region.name();
        ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
            node.set_role(Role::Region);
            node.set_label(name);
        });
        self.rects[region.index()] = ui.max_rect();
        let heading = ui.add(egui::Label::new(RichText::new(name).heading()).sense(Sense::focusable_noninteractive()));
        ui.ctx().accesskit_node_builder(heading.id, |node| {
            node.set_role(Role::Heading);
            node.set_level(2);
            node.set_label(name);
        });
        if self.pending_focus == Some(region) {
            heading.request_focus();
            self.pending_focus = None;
        }
        if heading.has_focus() {
            ui.painter().rect_stroke(heading.rect.expand(3.0), 2.0, ui.visuals().selection.stroke, StrokeKind::Outside);
        }
        match region {
            Region::Pages => self.pages(ui),
            Region::Layers => self.layers(ui),
            Region::Problems => self.problems(ui),
            Region::Properties => self.properties(ui),
            Region::Canvas => self.canvas(ui),
            Region::Code => self.code(ui),
        }
    }

    fn pages(&mut self, ui: &mut Ui) {
        let pages: Vec<String> = self.doc.site().pages.iter().map(|p| format!("{} ({})", p.title, p.slug)).collect();
        let open = self.doc.page();
        let mut chosen = None;
        ui.scope(|ui| {
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::ListBox);
                node.set_label(tr("Site pages"));
            });
            for (index, text) in pages.iter().enumerate() {
                let selected = index == open;
                let response = ui.selectable_label(selected, text.as_str());
                ui.ctx().accesskit_node_builder(response.id, |node| {
                    node.set_role(Role::ListBoxOption);
                    node.clear_toggled();
                    node.set_label(text.as_str());
                    node.set_selected(selected);
                });
                if response.clicked() {
                    chosen = Some(index);
                }
            }
        });
        if let Some(index) = chosen
            && let Err(why) = self.doc.set_page(index)
        {
            self.fail(tr("Couldn't open the page"), why);
        }
    }

    fn problems(&mut self, ui: &mut Ui) {
        let sentences: Vec<String> = self.problem_sentences().to_vec();
        if sentences.is_empty() {
            ui.label(tr("No problems found."));
            return;
        }
        ui.scope(|ui| {
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::List);
                node.set_label(tr("Problems in the site"));
            });
            for sentence in &sentences {
                let response = ui.label(sentence.as_str());
                ui.ctx().accesskit_node_builder(response.id, |node| {
                    node.set_role(Role::ListItem);
                    node.set_label(sentence.as_str());
                });
            }
        });
    }
}

/// "3 files written".
fn written(count: usize) -> String {
    if count == 1 { tr("1 file written").to_owned() } else { format!("{count} {}", tr("files written")) }
}
