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
use webcraft_edit::notes::OpenNotes;
use webcraft_edit::{Document, ElementPath};

use crate::areas::{self, Area, AreaSizes};
use crate::canvas::{self, CanvasState};
use crate::code::CodeState;
use crate::commands::{self, MenuState, RECENT_LIMIT};
use crate::discard::DiscardDialog;
use crate::drawing::BoxDialog;
use crate::export_dialog::ExportDialog;
use crate::files::{Answer, Ask, Choice, Files};
use crate::fits::FitsCache;
use crate::handover::{HandOverDialog, TakeBackDialog};
use crate::island::{IslandDialog, RemoveCodeDialog};
use crate::layers::{ImageDialog, LayersState, element_at};
use crate::layout_dialog::{Back, LayoutDialog};
use crate::notes::NotesState;
use crate::pages::PagesState;
use crate::picture::PictureDialog;
use crate::preferences::{AgentsState, PrefsDialog};
use crate::problems::ProblemsState;
use crate::properties::PropertiesState;
use crate::regions::Region;
use crate::site::{SiteDialog, blank_site};
use crate::tr;
use crate::widgets::WidgetDialog;
use webcraft_export::ReviewOptions;
use webcraft_export::Styles;
use webcraft_export::into::Plan;
use webcraft_export::targets::Target as Format;

/// What to do once unsaved changes have been dealt with.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum After {
    Nothing,
    New,
    /// Open this file, or ask which when `None`.
    Open(Option<PathBuf>),
    /// Ask for a folder of HTML files and a stylesheet, and open it as a new site.
    OpenFolder,
    Quit,
    /// Open the tour's sample site (WC-30).
    Tour,
}

/// A question that has been asked through [`Files`] and not yet answered.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Pending {
    Open,
    OpenFolder,
    /// The files (`false`) or the folder (`true`) of a reader's notes to open.
    OpenNotes(bool),
    SaveAs(After),
    Export(Format, Styles),
    /// The folder of an existing project, to write the site into (`docs/design.md` §12.2).
    ExportInto(Format, Styles),
    /// The folder to write a review draft into, with what the draft is built with.
    ExportReview(ReviewOptions),
    Discard(After),
    /// The folder a host publishes into, for the Connect dialog (WC-16d).
    #[cfg(feature = "publish")]
    HostFolder,
    /// The picture the person chose for the Replace picture dialog (WC-16e).
    Picture,
}

/// Whether undo and redo have anything to do, as of one revision of one document.
#[derive(Clone, Copy)]
struct History {
    generation: u64,
    revision: u64,
    can_undo: bool,
    can_redo: bool,
}

/// The WebCraft editor. Draw it with [`App::ui`] once per frame.
///
/// Changes to the site go through `document_mut().apply(..)`. To start on another document use
/// [`App::open_document`], so that what is cached about the old one is dropped.
pub struct App {
    pub(crate) doc: Document,
    /// Counts the documents opened, so caches know a document was replaced.
    pub(crate) generation: u64,
    pub(crate) path: Option<PathBuf>,
    /// The name of the folder the document was imported from, until it is saved or replaced: Save
    /// suggests it as the file's name.
    folder: Option<String>,
    /// The last save wrote nothing: the document counts as edited although `Document` says it is
    /// clean (it clears that before the file is written).
    pub(crate) files: Box<dyn Files>,
    pub(crate) pending: Vec<(Ask, Pending)>,
    pub(crate) focus: Option<Region>,
    pub(crate) pending_focus: Option<Region>,
    rects: [egui::Rect; 10],
    show_code: bool,
    show_problems: bool,
    pub(crate) show_notes: bool,
    pub(crate) show_publish: bool,
    pub(crate) show_files: bool,
    pub(crate) show_backend: bool,
    pub(crate) status: String,
    recent: Vec<String>,
    history: Option<History>,
    /// The Problems area's own state: the list as last built, and its active row.
    pub(crate) problem_state: ProblemsState,
    /// The rating lines as last worked out (WC-17b).
    pub(crate) rating: crate::rating::RatingState,
    /// The reader's notes a person opened, and what they dismissed: never part of the site (WC-16c).
    pub(crate) notes: OpenNotes,
    /// The Notes area's own state: its active row, refusals, and what it lists.
    pub(crate) notes_state: NotesState,
    /// The Publish area's own state, its dialogs and the work in flight (WC-16d).
    #[cfg(feature = "publish")]
    pub(crate) publish: crate::publish::PublishState,
    keymap: Option<Keymap>,
    dispatcher: Dispatcher,
    title: String,
    native_menu: bool,
    closing: bool,
    /// The layer tree's own state: which rows are open, and what to scroll to.
    pub(crate) layers: LayersState,
    /// The Backend area's own state: its selected row, open rows and dialogs (WC-13b2).
    pub(crate) backend: crate::backend_area::BackendState,
    /// The question about a new image's alt text, while it is open.
    pub(crate) image: Option<ImageDialog>,
    /// The Pages area's own state, and the question that adds or renames a page.
    pub(crate) page_state: PagesState,
    /// The Site settings dialog, while it is open.
    pub(crate) site_dialog: Option<SiteDialog>,
    /// The Box dialog (Insert → Box…) and the Lay out dialog, while they are open.
    pub(crate) box_dialog: Option<BoxDialog>,
    pub(crate) layout_dialog: Option<LayoutDialog>,
    /// The Code island dialog (Insert → Code island…) and the question before a page's code is
    /// removed, while they are open.
    pub(crate) island_dialog: Option<IslandDialog>,
    /// Insert → Widget… (WC-17b).
    pub(crate) widget_dialog: Option<WidgetDialog>,
    /// The search list of Insert → Insert….
    pub(crate) insert_dialog: Option<crate::insert_search::InsertDialog>,
    /// The confirmation before a video from another party is added or changed (WC-17c).
    pub(crate) third_party_dialog: Option<crate::third_party::ThirdPartyDialog>,
    pub(crate) remove_code_dialog: Option<RemoveCodeDialog>,
    /// The question about unsaved changes, when `Files` has no dialog of its own to ask it with.
    pub(crate) discard_dialog: Option<DiscardDialog>,
    /// The Preferences dialog, while it is open.
    pub(crate) prefs_dialog: Option<PrefsDialog>,
    /// The Export dialog, while it is open.
    pub(crate) export_dialog: Option<ExportDialog>,
    /// The version of the site the Export dialog chose to write, until the folder is answered: none is the site itself (WC-34b).
    pub(crate) export_version: Option<String>,
    /// What the editor knows about agents: the saved settings and the switch (see `preferences`).
    pub(crate) agents: AgentsState,
    /// The language chosen in Preferences (issue #17).
    pub(crate) language: crate::preferences::LanguageState,
    /// The tour: its offer, its panel and the step being watched for (WC-30).
    pub(crate) tour: crate::tour::TourState,
    /// Simple mode (`docs/design.md` §14.6): a View setting for a person who keeps a handed-over site. Kept per
    /// computer by the desktop app, and on by itself when a handed-over site opens.
    pub(crate) simple: bool,
    /// Simple mode turned Publish on, so turning it off puts it away again.
    simple_showed_publish: bool,
    /// What the person chose with View, Simple mode, if they have: what the desktop app remembers for this computer.
    simple_choice: Option<bool>,
    /// The Hand over… dialog and the question before the design is taken back, while they are open.
    pub(crate) hand_over: Option<HandOverDialog>,
    pub(crate) take_back: Option<TakeBackDialog>,
    /// The Replace picture dialog, while it is open.
    pub(crate) picture: Option<PictureDialog>,
    /// The sizes of the three resizable areas, as of the last frame.
    areas: AreaSizes,
    /// The sizes were set from outside (a command, or `set_area_sizes`): the panels take them at
    /// the next frame.
    areas_set: bool,
    /// The properties form's own state: the width edits go to, and half-made edits.
    pub(crate) props: PropertiesState,
    /// The canvas's own state: the page width, and the page as last laid out.
    pub(crate) canvas: CanvasState,
    /// The code area's own state: the files as last written, and where it has scrolled to.
    pub(crate) code: CodeState,
    /// The selection as of the last frame, and the document it was in, to say when it changes.
    pub(crate) announced: (u64, Option<ElementPath>),
    /// What fits the selection, as last worked out.
    pub(crate) fits: FitsCache,
    /// Editing text in the person's own browser (WC-20b), while it is on.
    #[cfg(feature = "live-edit")]
    pub(crate) live: crate::live_edit::LiveState,
}

impl App {
    /// A new site (one page, `index`, titled "Home") and no file.
    pub fn new(files: Box<dyn Files>) -> App {
        App {
            doc: Document::new(blank_site()),
            generation: 0,
            path: None,
            folder: None,
            files,
            pending: Vec::new(),
            focus: None,
            pending_focus: None,
            rects: [egui::Rect::NOTHING; 10],
            show_code: true,
            show_problems: true,
            show_notes: false,
            show_publish: false,
            show_files: false,
            show_backend: false,
            status: tr("Ready.").to_owned(),
            recent: Vec::new(),
            history: None,
            problem_state: ProblemsState::default(),
            notes: OpenNotes::new(),
            notes_state: NotesState::default(),
            #[cfg(feature = "publish")]
            publish: crate::publish::PublishState::default(),
            keymap: None,
            dispatcher: Dispatcher::new(),
            title: String::new(),
            native_menu: false,
            closing: false,
            layers: LayersState::default(),
            backend: crate::backend_area::BackendState::default(),
            image: None,
            page_state: PagesState::default(),
            site_dialog: None,
            box_dialog: None,
            layout_dialog: None,
            rating: crate::rating::RatingState::default(),
            island_dialog: None,
            widget_dialog: None,
            insert_dialog: None,
            third_party_dialog: None,
            remove_code_dialog: None,
            discard_dialog: None,
            prefs_dialog: None,
            export_dialog: None,
            export_version: None,
            agents: AgentsState::default(),
            language: Default::default(),
            tour: Default::default(),
            simple: false,
            simple_showed_publish: false,
            simple_choice: None,
            hand_over: None,
            take_back: None,
            picture: None,
            areas: AreaSizes::default(),
            areas_set: false,
            props: PropertiesState::default(),
            canvas: CanvasState::default(),
            code: CodeState::default(),
            announced: (0, None),
            fits: FitsCache::default(),
            #[cfg(feature = "live-edit")]
            live: crate::live_edit::LiveState::default(),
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
        let title =
            if self.is_edited() { format!("{name} ({}) — {}", tr("edited"), tr("WebCraft")) } else { format!("{name} — {}", tr("WebCraft")) };
        if self.agents.connected { format!("{title} — {}", tr("Agents connected")) } else { title }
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
        !self.pending.is_empty()
            || self.image.is_some()
            || self.page_state.dialog.is_some()
            || self.backend.dialog_open()
            || self.site_dialog.is_some()
            || self.box_dialog.is_some()
            || self.layout_dialog.is_some()
            || self.island_dialog.is_some()
            || self.widget_dialog.is_some()
            || self.insert_dialog.is_some()
            || self.third_party_dialog.is_some()
            || self.remove_code_dialog.is_some()
            || self.discard_dialog.is_some()
            || self.prefs_dialog.is_some()
            || self.agents.question.is_some()
            || self.tour.offer
            || self.export_dialog.is_some()
            || self.hand_over.is_some()
            || self.take_back.is_some()
            || self.picture.is_some()
            || self.publish_dialog_open()
    }

    /// A number that changes whenever the menus would look different, for syncing a native menu.
    pub fn menu_state_hash(&self) -> u64 {
        let mut h = DefaultHasher::new();
        (
            self.generation,
            self.doc.revision(),
            self.is_edited(),
            self.show_code,
            self.show_problems,
            self.show_notes,
            self.show_publish,
            self.show_files,
            self.show_backend,
            self.simple,
            self.publish_busy(),
            self.dialog_open(),
        )
            .hash(&mut h);
        self.tour.active.hash(&mut h);
        self.live_editing().hash(&mut h);
        self.doc.page().hash(&mut h);
        self.doc.selection().hash(&mut h);
        (self.drawing_of().is_some(), self.free_selected()).hash(&mut h);
        self.recent.hash(&mut h);
        h.finish()
    }

    /// Whether the page is being edited in the person's own browser (WC-20c). Always false in the web build.
    pub fn live_editing(&self) -> bool {
        #[cfg(feature = "live-edit")]
        return self.live_edit_address().is_some();
        #[cfg(not(feature = "live-edit"))]
        false
    }

    /// The menus for `platform`, before it lays them out (`craft_menu::layout`).
    pub fn menu_bar(&self, platform: Platform) -> MenuBar {
        let (can_undo, can_redo) = self.history.map_or((false, false), |h| (h.can_undo, h.can_redo));
        let fits = self.fits();
        let state = MenuState {
            fits: &fits,
            can_undo,
            can_redo,
            has_selection: self.doc.selection().is_some(),
            can_draw: self.drawing_of().is_some(),
            free_selected: self.free_selected(),
            show_code: self.show_code,
            show_problems: self.show_problems,
            show_notes: self.show_notes,
            show_publish: self.show_publish,
            show_files: self.show_files,
            show_backend: self.show_backend,
            live_edit: self.live_editing(),
            simple: self.simple,
            handed_over: self.doc.site().handover,
            page: self.doc.page(),
            pages: self.doc.site().pages.len(),
            tour_active: self.tour.active,
            recent: &self.recent,
        };
        commands::menu_bar(&commands::keymap(platform), &state)
    }

    /// Where `region` was drawn in the last frame, in points (nothing for one that is not shown).
    pub fn region_rect(&self, region: Region) -> egui::Rect {
        self.rects[region.index()]
    }

    fn visible(&self, region: Region) -> bool {
        match region {
            // Simple mode shows the pages, the canvas, the words and pictures, the notes and publishing, and nothing else.
            Region::Layers | Region::Code | Region::Problems | Region::Files | Region::Backend if self.simple => false,
            Region::Code => self.show_code,
            Region::Problems => self.show_problems,
            Region::Notes => self.show_notes,
            Region::Publish => self.show_publish,
            Region::Files => self.show_files,
            Region::Backend => self.show_backend,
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
            commands::FILE_OPEN_FOLDER => self.guard(ctx, After::OpenFolder),
            commands::FILE_OPEN_NOTES => self.ask_open_notes(false),
            commands::FILE_OPEN_NOTES_FOLDER => self.ask_open_notes(true),
            commands::FILE_SAVE => self.save(ctx, After::Nothing),
            commands::FILE_SAVE_AS => self.save_as(),
            commands::FILE_EXPORT => self.open_export_dialog(),
            commands::EDIT_UNDO => self.undo(),
            commands::EDIT_REDO => self.redo(),
            commands::VIEW_CODE => self.show_code = self.toggled(Region::Code, self.show_code),
            commands::VIEW_PROBLEMS => self.show_problems = self.toggled(Region::Problems, self.show_problems),
            commands::VIEW_NOTES => self.show_notes = self.toggled(Region::Notes, self.show_notes),
            commands::VIEW_PUBLISH => self.show_publish = self.toggled(Region::Publish, self.show_publish),
            commands::VIEW_FILES => {
                self.show_files = self.toggled(Region::Files, self.show_files);
                if self.show_files {
                    self.files_opened();
                }
            }
            commands::VIEW_BACKEND => {
                self.show_backend = self.toggled(Region::Backend, self.show_backend);
                if self.show_backend {
                    self.pending_focus = Some(Region::Backend);
                    self.focus = Some(Region::Backend);
                }
            }
            commands::VIEW_SIMPLE => {
                let on = !self.simple;
                self.simple_choice = Some(on);
                self.set_simple(on);
            }
            #[cfg(feature = "live-edit")]
            commands::VIEW_EDIT_IN_BROWSER => self.toggle_live_edit(ctx),
            commands::SITE_HAND_OVER => self.open_hand_over(),
            commands::SITE_TAKE_BACK => self.open_take_back(),
            commands::INSERT_BOX => self.open_box_dialog(),
            commands::INSERT_ISLAND => self.open_island_dialog(),
            commands::INSERT_WIDGET => self.open_widget_dialog(),
            commands::INSERT_SEARCH => self.open_insert_search(),
            commands::EDIT_LAY_OUT => self.open_layout_dialog(ctx, Back::Layers),
            commands::EDIT_PREFERENCES => self.open_preferences(),
            commands::SITE_ADD_PAGE
            | commands::SITE_RENAME_PAGE
            | commands::SITE_REMOVE_PAGE
            | commands::SITE_MOVE_PAGE_UP
            | commands::SITE_MOVE_PAGE_DOWN
            | commands::SITE_SETTINGS => self.site_command(command.id.as_str()),
            commands::VIEW_LEFT_LARGER => self.resize_area(Area::Left, true),
            commands::VIEW_LEFT_SMALLER => self.resize_area(Area::Left, false),
            commands::VIEW_RIGHT_LARGER => self.resize_area(Area::Right, true),
            commands::VIEW_RIGHT_SMALLER => self.resize_area(Area::Right, false),
            commands::VIEW_BOTTOM_LARGER => self.resize_area(Area::Bottom, true),
            commands::VIEW_BOTTOM_SMALLER => self.resize_area(Area::Bottom, false),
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
            commands::BACKEND_ADD => self.backend_add(self.backend.pick.clone()),
            commands::HELP_TOUR => self.take_the_tour(ctx),
            commands::HELP_TOUR_SKIP => self.skip_the_tour(),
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
        let before = (self.doc.site().pages.len(), self.doc.page());
        self.status = if self.doc.undo() { tr("Undone.") } else { tr("Nothing to undo.") }.to_owned();
        self.after_history(before);
    }

    pub(crate) fn redo(&mut self) {
        let before = (self.doc.site().pages.len(), self.doc.page());
        self.status = if self.doc.redo() { tr("Redone.") } else { tr("Nothing to redo.") }.to_owned();
        self.after_history(before);
    }

    /// The layer tree keeps its open rows by page number, so they start again when undo or redo
    /// changed the pages or which one is open.
    fn after_history(&mut self, before: (usize, usize)) {
        if before != (self.doc.site().pages.len(), self.doc.page()) {
            self.layers.forget_rows();
        }
    }

    /// Makes an area one step larger or smaller, within its limits. The panel takes the size at the
    /// next frame.
    fn resize_area(&mut self, area: Area, larger: bool) {
        let (low, high) = area.range();
        let now = self.areas.get(area);
        let wanted = if larger { now + areas::STEP } else { now - areas::STEP };
        let next = wanted.clamp(low, high);
        self.status = if (next - now).abs() < f32::EPSILON {
            format!("{}: {}", area.name(), if larger { tr("already as large as it goes.") } else { tr("already as small as it goes.") })
        } else {
            self.areas.set(area, next);
            self.areas_set = true;
            format!("{}: {} {}", area.name(), next.round(), tr("px"))
        };
    }

    /// The sizes of the three resizable areas, as last drawn (dragging counts).
    pub fn area_sizes(&self) -> AreaSizes {
        self.areas
    }

    /// Sets the sizes of the three areas, for restoring them at start-up. A size outside an area's
    /// limits, or not a number, becomes that area's default.
    pub fn set_area_sizes(&mut self, sizes: AreaSizes) {
        self.areas = AreaSizes::from_saved(Some(sizes.left), Some(sizes.right), Some(sizes.bottom));
        self.areas_set = true;
    }

    /// Before the panels are drawn: sizes that were set go to the panels; otherwise what the panels
    /// were drawn at (a drag, or the window's own limits) is taken as the sizes.
    fn sync_areas(&mut self, ctx: &Context, root: egui::Id) {
        let set = std::mem::take(&mut self.areas_set);
        for area in Area::ALL {
            if set {
                areas::store(ctx, root, area, self.areas.get(area));
            } else if let Some(size) = areas::load(ctx, root, area) {
                self.areas.set(area, size);
            }
        }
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
    pub(crate) fn guard(&mut self, ctx: &Context, after: After) {
        if self.is_edited() {
            let name = self.doc.site().name.clone();
            let ask = self.files.confirm_discard(&name);
            self.pending.push((ask, Pending::Discard(after)));
            if self.files.discard_in_window() {
                self.discard_dialog = Some(DiscardDialog::new(ask, &name, self.focus));
            }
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
            After::OpenFolder => {
                let ask = self.files.open_site_folder();
                self.pending.push((ask, Pending::OpenFolder));
            }
            After::Tour => self.begin_tour(ctx),
            After::Quit => {
                self.closing = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }

    /// Makes `doc` the document being edited, saved at `path` if it came from a file. Nothing is
    /// asked about the document it replaces.
    pub fn open_document(&mut self, doc: Document, path: Option<PathBuf>) {
        // The browser was editing the site that is going: the server stops with it (`docs/design.md` §33.1).
        #[cfg(feature = "live-edit")]
        self.stop_live_edit();
        self.doc = doc;
        self.generation = self.generation.wrapping_add(1);
        self.path = path;
        self.folder = None;
        self.history = None;
        self.layers = LayersState::default();
        self.backend = crate::backend_area::BackendState::default();
        self.image = None;
        self.page_state = PagesState::default();
        self.site_dialog = None;
        self.box_dialog = None;
        self.layout_dialog = None;
        self.island_dialog = None;
        self.widget_dialog = None;
        self.insert_dialog = None;
        self.third_party_dialog = None;
        self.remove_code_dialog = None;
        self.export_dialog = None;
        self.hand_over = None;
        self.take_back = None;
        self.picture = None;
        self.problem_state = ProblemsState::default();
        self.notes = OpenNotes::new();
        self.notes_state = NotesState::default();
        self.reset_publish();
        self.props = PropertiesState::default();
        // The mode the page is shown in is the person's, for the session, not the document's.
        let mode = self.canvas.mode;
        self.canvas = CanvasState::default();
        self.canvas.mode = mode;
        self.code = CodeState::default();
        // A site that was handed over opens in simple mode, whoever opens it: it can be turned off (View, Simple mode).
        if self.doc.site().handover {
            self.set_simple(true);
        }
    }

    /// Turns simple mode on or off. Turning it on shows Publish, which it is for (Notes shows as it does anywhere: when notes
    /// are opened, or View, Notes), and says so.
    pub(crate) fn set_simple(&mut self, on: bool) {
        if on == self.simple {
            return;
        }
        self.simple = on;
        if on {
            self.simple_showed_publish = !self.show_publish;
            self.show_publish = true;
            // The areas that simple mode hides can't keep the keyboard.
            if matches!(self.focus, Some(Region::Layers | Region::Code | Region::Problems)) {
                self.focus = Some(Region::Canvas);
                self.pending_focus = Some(Region::Canvas);
            }
            self.status = tr("Simple mode is on. View, Simple mode turns it off.").to_owned();
        } else {
            if std::mem::take(&mut self.simple_showed_publish) && self.show_publish {
                self.show_publish = self.toggled(Region::Publish, true);
            }
            self.status = tr("Simple mode is off.").to_owned();
        }
    }

    /// What the person last chose with View, Simple mode, or `None` if they haven't this session.
    pub fn simple_choice(&self) -> Option<bool> {
        self.simple_choice
    }

    /// Whether simple mode is on.
    pub fn simple_mode(&self) -> bool {
        self.simple
    }

    /// Sets simple mode, as the desktop app does at start-up from what the person last chose on this computer.
    pub fn set_simple_mode(&mut self, on: bool) {
        self.set_simple(on);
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

    /// Reads the site folder `dir` and opens what it holds as a new, unsaved document on its first
    /// page, with what the importer left out in Problems. A folder that can't be read changes
    /// nothing.
    fn open_folder(&mut self, dir: &Path) {
        let opened = match self.files.open_site(dir) {
            Ok(opened) => opened,
            Err(why) => return self.fail(&format!("{} {}", tr("Couldn't open"), dir.display()), why),
        };
        let (mut site, report, skipped) = (opened.site, opened.report, opened.skipped);
        if site.pages.is_empty() {
            let why = report.items.first().map_or_else(|| tr("there are no pages in it").to_owned(), |item| format!("{}: {}", item.page, item.why));
            return self.fail(&format!("{} {}", tr("Couldn't open"), dir.display()), why);
        }
        let folder = dir.file_name().map_or_else(|| dir.display().to_string(), |n| n.to_string_lossy().into_owned());
        if site.name.trim().is_empty() {
            site.name.clone_from(&folder);
        }
        let pages = site.pages.len();
        let rows = crate::problems::not_kept_rows(&site, &report, &skipped);
        let count = rows.len();
        self.open_document(Document::new(site), None);
        self.folder = Some(folder.clone());
        self.problem_state.not_kept = rows;
        let pages = if pages == 1 { tr("1 page").to_owned() } else { format!("{pages} {}", tr("pages")) };
        let outcome = match count {
            0 => tr("everything was kept.").to_owned(),
            1 => tr("1 thing wasn't kept (see Problems).").to_owned(),
            n => format!("{n} {}", tr("things weren't kept (see Problems).")),
        };
        self.status = format!("{} {pages} {} \"{folder}\"; {outcome}", tr("Opened"), tr("from"));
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
        let name = self.folder.as_deref().unwrap_or(&self.doc.site().name);
        let suggested = format!("{name}.webcraft");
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

    /// Asks for the folder to write the site in, as `target`; the export happens when it is answered.
    pub(crate) fn ask_export_folder(&mut self, target: Format, styles: Styles) {
        let ask = self.files.export_folder();
        self.pending.push((ask, Pending::Export(target, styles)));
    }

    /// Asks for the folder to write a review draft in; it is written when it is answered.
    pub(crate) fn ask_export_review(&mut self, options: ReviewOptions) {
        let ask = self.files.export_folder();
        self.pending.push((ask, Pending::ExportReview(options)));
    }

    /// Asks for the folder of an existing project; the plan is made, and shown, when it is answered.
    pub(crate) fn ask_export_project(&mut self, target: Format, styles: Styles) {
        let ask = self.files.export_folder();
        self.pending.push((ask, Pending::ExportInto(target, styles)));
    }

    /// Works out what writing the site into the project in `dir` would do, writing nothing, and
    /// shows it in the Export dialog.
    fn plan_export_into(&mut self, dir: &Path, target: Format, styles: Styles) {
        let site = export_source(self.doc.site(), self.export_version.as_deref());
        match self.files.plan_into(dir, &site, target, styles) {
            Ok((plan, report)) => {
                let report = crate::export_dialog::report_sentences(&site, &report);
                self.export_dialog = Some(ExportDialog::review(target, styles, plan, report));
                self.status = tr("Check what will be written, then choose Write the files.").to_owned();
            }
            Err(why) => self.fail(tr("Couldn't export the site"), why),
        }
    }

    /// Writes a plan the person has seen, then tells what was written and what was left alone: in a
    /// message, in the status line and in Problems.
    pub(crate) fn write_export_into(&mut self, plan: &Plan, stays: &[String]) {
        match self.files.write_into(plan) {
            Ok(count) => {
                let written = written(count);
                let kept: Vec<String> = plan.entries().iter().filter_map(crate::export_dialog::kept_sentence).collect();
                let mut message = written.clone();
                if !kept.is_empty() {
                    message.push_str(". ");
                    message.push_str(tr("Left alone:"));
                    for sentence in &kept {
                        message.push_str("\n- ");
                        message.push_str(sentence);
                    }
                }
                push_stays(&mut message, stays);
                self.problem_state.export_report = kept.into_iter().map(crate::problems::NotKeptRow::about_no_page).collect();
                if !self.problem_state.export_report.is_empty() {
                    self.show_problems = true;
                }
                self.files.tell(&message);
                self.status = written;
                self.tour.exported = true;
            }
            Err(why) => self.fail(tr("Couldn't export the site"), why),
        }
    }

    fn export_review_to(&mut self, dir: &Path, options: &ReviewOptions) {
        let site = export_source(self.doc.site(), self.export_version.as_deref());
        match self.files.write_review(dir, &site, options) {
            Ok(count) => {
                let written = written(count);
                let mut message = written.clone();
                self.push_problems(&mut message);
                self.files.tell(&message);
                self.status = written;
                self.tour.exported = true;
            }
            Err(why) => self.fail(tr("Couldn't export the site"), why),
        }
    }

    /// Adds the site's problems to `message`, one a line, as the warnings an export comes with.
    fn push_problems(&self, message: &mut String) {
        let problems = self.doc.problems();
        if !problems.is_empty() {
            message.push_str(". ");
            message.push_str(tr("Warnings:"));
            for problem in problems {
                message.push_str("\n- ");
                message.push_str(&problem.to_string());
            }
        }
    }

    fn export_to(&mut self, dir: &Path, target: Format, styles: Styles) {
        let site = export_source(self.doc.site(), self.export_version.as_deref());
        match self.files.write_site(dir, &site, target, styles) {
            Ok((count, report)) => {
                let written = written(count);
                let mut message = written.clone();
                push_stays(&mut message, &crate::export_dialog::report_sentences(&site, &report));
                self.push_problems(&mut message);
                self.files.tell(&message);
                self.status = written;
                self.tour.exported = true;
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
            #[cfg(feature = "publish")]
            (Pending::HostFolder, answer) => self.host_folder_answered(answer),
            (Pending::Picture, answer) => self.picture_answered(answer),
            (Pending::Open, Answer::Path(path)) => self.open_path(&path),
            (Pending::OpenFolder, Answer::Path(dir)) => self.open_folder(&dir),
            (Pending::OpenNotes(false), Answer::Paths(files)) => self.open_notes_files(&files),
            (Pending::OpenNotes(false), Answer::Path(file)) => self.open_notes_files(&[file]),
            (Pending::OpenNotes(true), Answer::Path(dir)) => self.open_notes_folder(&dir),
            (Pending::SaveAs(after), Answer::Path(path)) => {
                if self.write_to(&path) {
                    self.finish(ctx, after);
                }
            }
            (Pending::Export(target, styles), Answer::Path(dir)) => self.export_to(&dir, target, styles),
            (Pending::ExportInto(target, styles), Answer::Path(dir)) => self.plan_export_into(&dir, target, styles),
            (Pending::ExportReview(options), Answer::Path(dir)) => self.export_review_to(&dir, &options),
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
        #[cfg(feature = "live-edit")]
        if let Some(wait) = self.live_edit_step() {
            ctx.request_repaint_after(wait);
        }
        self.sync_areas(&ctx, ui.scope_id());
        self.close_requested(&ctx);
        self.keys(&ctx);

        if !self.native_menu {
            egui::Panel::top("webcraft-menu").show(ui, |ui| self.menu(ui));
        }
        if self.simple {
            egui::Panel::top("webcraft-simple").show(ui, |ui| self.simple_line(ui));
        }
        egui::Panel::bottom("webcraft-status").show(ui, |ui| self.status_line(ui));
        if (self.show_code && !self.simple)
            || (self.show_problems && !self.simple)
            || self.show_notes
            || self.show_publish
            || (self.show_files && !self.simple)
            || (self.show_backend && !self.simple)
        {
            egui::Panel::bottom("webcraft-bottom")
                .resizable(true)
                .default_size(self.areas.bottom)
                .size_range(Area::Bottom.range().0..=Area::Bottom.range().1)
                .show(ui, |ui| self.bottom(ui));
        }
        egui::Panel::left("webcraft-left")
            .resizable(true)
            .default_size(self.areas.left)
            .size_range(Area::Left.range().0..=Area::Left.range().1)
            .show(ui, |ui| {
                if self.simple {
                    self.region(ui, Region::Pages);
                } else {
                    egui::Panel::top("webcraft-pages").resizable(true).default_size(180.0).show(ui, |ui| self.region(ui, Region::Pages));
                    egui::CentralPanel::default().show(ui, |ui| self.region(ui, Region::Layers));
                }
            });
        if self.tour.active {
            egui::Panel::right("webcraft-tour").default_size(260.0).show(ui, |ui| self.tour_panel(ui));
        }
        egui::Panel::right("webcraft-properties")
            .resizable(true)
            .default_size(self.areas.right)
            .size_range(Area::Right.range().0..=Area::Right.range().1)
            .show(ui, |ui| self.region(ui, Region::Properties));
        egui::CentralPanel::default().show(ui, |ui| self.region(ui, Region::Canvas));
        self.image_modal(&ctx);
        self.page_modal(&ctx);
        self.backend_modal(&ctx);
        self.flow_modal(&ctx);
        self.site_modal(&ctx);
        self.box_modal(&ctx);
        self.layout_modal(&ctx);
        self.island_modal(&ctx);
        self.widget_modal(&ctx);
        self.insert_modal(&ctx);
        self.third_party_modal(&ctx);
        self.remove_code_modal(&ctx);
        self.discard_modal(&ctx);
        self.preferences_modal(&ctx);
        self.agents_question_modal(&ctx);
        self.tour_offer_modal(&ctx);
        self.export_modal(&ctx);
        self.hand_over_modal(&ctx);
        self.take_back_modal(&ctx);
        self.picture_modal(&ctx);
        self.publish_modals(&ctx);
        self.publish_poll(&ctx);
        self.tour_watch(&ctx);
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
            Some(path) => match self.doc.open_page().and_then(|page| element_at(&page.body, path)) {
                Some(element) => {
                    let locked = self.simple && self.doc.site().handover && element.role == webcraft_model::Role::Locked;
                    let said = format!("{}: {}", tr("Selected"), canvas::describe(element));
                    if locked { format!("{said} ({})", tr("locked")) } else { said }
                }
                None => return,
            },
        };
    }

    /// What happens before anything is drawn: the keymap for this platform, answers that came in,
    /// the area that has the keyboard, the window title and whether undo has anything to undo.
    fn begin_frame(&mut self, ctx: &Context) {
        let platform = craft_keymap::egui::platform(ctx);
        if self.keymap.as_ref().is_none_or(|k| k.platform() != platform) {
            let keymap = commands::keymap(platform);
            crate::tips::publish_shortcuts(ctx, &keymap);
            self.keymap = Some(keymap);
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
        // Escape while an element is being dragged on the page puts it back: nothing else takes that key.
        if self.canvas.moving.is_some() && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.cancel_move();
        }
        // Escape while a size or spacing handle is in use puts its value back.
        if self.canvas.sizing.is_some() && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.cancel_sizing();
        }
        // Escape in the text editor on the page cancels that edit (the canvas takes it), not the selection.
        if self.focus == Some(Region::Canvas)
            && !typing
            && self.canvas.editing.is_none()
            && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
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
        let shown: Vec<Region> = [
            (Region::Code, self.show_code && !self.simple),
            (Region::Problems, self.show_problems && !self.simple),
            (Region::Notes, self.show_notes),
            (Region::Publish, self.show_publish),
            (Region::Files, self.show_files && !self.simple),
            (Region::Backend, self.show_backend && !self.simple),
        ]
        .into_iter()
        .filter_map(|(region, on)| on.then_some(region))
        .collect();
        match shown.as_slice() {
            [] => {}
            [only] => self.region(ui, *only),
            _ => {
                let area = ui.available_rect_before_wrap();
                let widths = column_widths(&shown, area.width(), ui.spacing().item_spacing.x);
                let mut left = area.min.x;
                for (region, width) in shown.iter().zip(widths) {
                    let rect = egui::Rect::from_min_size(egui::pos2(left, area.min.y), egui::vec2(width, area.height()));
                    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| self.region(ui, *region));
                    left += width + ui.spacing().item_spacing.x;
                }
            }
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
        // An area is as wide as its panel was asked to be, not as wide as its contents happen to be.
        ui.set_min_width(ui.available_width());
        // The Notes area says how many notes wait in its heading, as a tab would.
        let title = if region == Region::Notes { self.notes_title() } else { name.to_owned() };
        let heading = ui.add(egui::Label::new(RichText::new(title.as_str()).heading()).sense(Sense::focusable_noninteractive()));
        ui.ctx().accesskit_node_builder(heading.id, |node| {
            node.set_role(Role::Heading);
            node.set_level(2);
            node.set_label(title);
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
            Region::Notes => self.notes_panel(ui),
            Region::Publish => self.publish_panel(ui),
            Region::Files => self.files_panel(ui),
            Region::Backend => self.backend_panel(ui),
            Region::Properties => self.properties(ui),
            Region::Canvas => self.canvas(ui),
            Region::Code => self.code(ui),
        }
    }
}

/// The width of the Backend area when it shares the bottom with others, if its share would be narrower: its three columns (the
/// list, the flow, the inspector) need about this much.
const BACKEND_WIDE: f32 = 600.0;
/// The least the other areas of the bottom keep when the Backend area takes more than its share.
const BOTTOM_LEAST: f32 = 160.0;

/// The widths of the areas side by side in the bottom panel, `total` wide with `gap` between them: equal shares, except that the
/// Backend area takes up to [`BACKEND_WIDE`] when its share would be narrower, so it opens wide enough to use.
fn column_widths(shown: &[Region], total: f32, gap: f32) -> Vec<f32> {
    let count = shown.len();
    let room = (total - gap * count.saturating_sub(1) as f32).max(0.0);
    let share = room / count.max(1) as f32;
    let others = count.saturating_sub(1) as f32;
    let backend = if shown.contains(&Region::Backend) && count > 1 && share < BACKEND_WIDE {
        BACKEND_WIDE.min(room - BOTTOM_LEAST * others).max(share)
    } else {
        share
    };
    let rest = if count > 1 { (room - backend) / others } else { share };
    shown.iter().map(|r| if *r == Region::Backend && count > 1 { backend } else { rest.max(0.0) }).collect()
}

/// Adds what the export kept back to the message told after writing: a line each.
fn push_stays(message: &mut String, stays: &[String]) {
    if stays.is_empty() {
        return;
    }
    message.push_str(". ");
    message.push_str(tr("Stays behind:"));
    for sentence in stays {
        message.push_str("\n- ");
        message.push_str(sentence);
    }
}

/// "3 files written".
fn written(count: usize) -> String {
    if count == 1 { tr("1 file written").to_owned() } else { format!("{count} {}", tr("files written")) }
}

/// What an export writes: the version the Export dialog chose, as a plain site of its own, or the whole design, whose main version export
/// writes. A version the site no longer has is the whole design.
pub(crate) fn export_source<'a>(site: &'a webcraft_model::Site, version: Option<&str>) -> std::borrow::Cow<'a, webcraft_model::Site> {
    match version.and_then(|id| site.version(id)) {
        Some(version) => std::borrow::Cow::Owned(version),
        None => std::borrow::Cow::Borrowed(site),
    }
}
