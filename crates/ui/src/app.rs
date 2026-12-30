//! The editor window: the document, the six areas, the menus, the file actions and the shortcuts.

use std::collections::hash_map::DefaultHasher;
use std::fmt::Display;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use craft_keymap::{Active, CommandRef, KeyInput, Keymap, Layout, Matcher, Platform};
use craft_menu::{LayoutOptions, MenuBar, MenuBarUi, Target};
use craft_ui::contract::Tracked;
use craft_ui::runtime::commands::{AppCatalog, CommandInput, CommandStates, FirePhase, FireSource};
use craft_ui::runtime::env::RootEnv;
use craft_ui::runtime::frame::FrameInput;
use craft_ui::runtime::keys::{self as window_keys, Intent};
use craft_ui::shell::embed::{self, CloseDecision};
use craft_ui::{InstallError, InstallSpec};
use egui::accesskit::{Live, Role};
use egui::{Context, Event, Key, Modifiers, RichText, Sense, StrokeKind, Ui, ViewportCommand};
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
use crate::tags;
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
    /// Open a copy of this sample (WC-38h1).
    Sample(usize),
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
    /// The OPML outline the person chose to add to the page (#203f).
    Outline,
    /// The translation file to show the editor in (#17b2).
    Translation,
    /// Where to save the selected list as OPML (#203f), and the outline's text, made when it was asked.
    SaveOutline(String),
    /// A file the person chose for the audio or video at `path` of page `page` (#196c2).
    Media {
        page: usize,
        path: webcraft_edit::ElementPath,
        pick: crate::files::MediaPick,
    },
}

/// How pasted text goes in (#185b3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PasteAs {
    /// As a paragraph, whatever it looks like.
    Text,
    /// As a Markdown element.
    Markdown,
    /// Markdown when it reads as Markdown, else a paragraph: Ctrl+V.
    Either,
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
    pub(crate) rects: [egui::Rect; 10],
    /// The window is a phone's size, so one area shows at a time (`narrow`), and the tab its bar has scrolled to.
    pub(crate) narrow: bool,
    /// The height the menu bar had in the last frame.
    menu_high: f32,
    pub(crate) bar_at: Option<(Region, i32)>,
    /// The size of the window without a phone's keyboard over it (`set_whole_size`), whether one is open, and whether what scrolls must move at once.
    pub(crate) whole_size: Option<egui::Vec2>,
    pub(crate) keyboard_open: bool,
    pub(crate) still: bool,
    /// Undo (or Redo) of the narrow layout was pressed.
    pub(crate) step_back: Option<bool>,
    /// How wide those two buttons are together.
    pub(crate) steps_width: f32,
    /// The narrow layout's bar has the keyboard, and the area that drew in the last frame.
    pub(crate) on_bar: bool,
    pub(crate) drawn: Option<Region>,
    show_code: bool,
    show_problems: bool,
    pub(crate) show_notes: bool,
    pub(crate) show_publish: bool,
    pub(crate) show_files: bool,
    pub(crate) show_backend: bool,
    pub(crate) status: String,
    recent: Vec<String>,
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
    /// What the Craft runtime is given each frame: the catalog for the keymap's platform, and the command states
    /// with the menu state hash they were made for.
    runtime: RuntimeInput,
    /// The commands the runtime fired since the last frame (menu choices, and shortcuts a pass did not take), run once
    /// the bar has closed its menus; a shortcut pressed in a frame runs in it (`take_key_fired`).
    fired: Vec<CommandRef>,
    /// The widget that had the keyboard before the menu bar took it (F10, Alt): the editor's areas are its own egui
    /// widgets, which the runtime's bar does not know to give the keyboard back to, so an Escape on the bar does it.
    before_bar: Option<egui::Id>,
    /// An Escape reached the focused menu bar with its menus closed, in this frame's input.
    escape_on_bar: bool,
    /// How the next pasted text goes in, after Edit › Paste as Text or Paste as Markdown asked the window for it (#185b3).
    paste_as: Option<PasteAs>,
    /// Text `take_paste` took from this frame's input, and how it goes in: added during the frame, as a command is, so what
    /// it did is what the status line says.
    pasted: Option<(String, PasteAs)>,
    /// The frame's input has an unmodified Escape press, read before the runtime takes it.
    escape_pressed: bool,
    /// A bare Tab (`Some(true)`) or Shift+Tab (`Some(false)`) pressed while a dialog was open, until the keyboard is seen
    /// inside the dialog again (`keep_tab_in_dialog`), with the frames waited for it.
    dialog_tab: Option<bool>,
    dialog_tab_waits: u8,
    /// A menu choice is among the commands to run: the bar keeps the keyboard after one unless it goes back.
    picked: bool,
    /// The passes the menu choices in `fired` have waited for the bar to close.
    fired_waits: u8,
    /// The bar had the keyboard or an open menu in the frame before.
    bar_active: bool,
    /// The bar has the keyboard or an open menu as this frame's input arrives: the app's shortcuts wait.
    menu_holds_keys: bool,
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
    pub(crate) samples_dialog: Option<crate::samples::SamplesDialog>,
    /// What goes beside a new site from a sample when it is first saved: each path there, and the text.
    pub(crate) beside: &'static [(&'static str, &'static str)],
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
    pub(crate) areas_set: bool,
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
            narrow: false,
            menu_high: 0.0,
            whole_size: None,
            keyboard_open: false,
            still: false,
            bar_at: None,
            step_back: None,
            steps_width: 0.0,
            on_bar: false,
            drawn: None,
            show_code: true,
            show_problems: true,
            show_notes: false,
            show_publish: false,
            show_files: false,
            show_backend: false,
            status: tr("Ready.").to_owned(),
            recent: Vec::new(),
            problem_state: ProblemsState::default(),
            notes: OpenNotes::new(),
            notes_state: NotesState::default(),
            #[cfg(feature = "publish")]
            publish: crate::publish::PublishState::default(),
            keymap: None,
            runtime: RuntimeInput::default(),
            fired: Vec::new(),
            before_bar: None,
            escape_on_bar: false,
            paste_as: None,
            pasted: None,
            escape_pressed: false,
            dialog_tab: None,
            dialog_tab_waits: 0,
            picked: false,
            fired_waits: 0,
            bar_active: false,
            menu_holds_keys: false,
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
            samples_dialog: None,
            beside: &[],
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
            || self.samples_dialog.is_some()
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
    pub fn menu_bar(&self, platform: Platform) -> Tracked<MenuBar> {
        self.with_menu_state(|state| commands::menu_bar(&commands::keymap(platform), state))
    }

    /// Runs `f` with what the menus and the commands' states are made from.
    fn with_menu_state<R>(&self, f: impl FnOnce(&MenuState<'_>) -> R) -> R {
        let (can_undo, can_redo) = (self.doc.can_undo(), self.doc.can_redo());
        let fits = self.fits();
        let state = MenuState {
            fits: &fits,
            can_undo,
            can_redo,
            has_selection: self.doc.selection().is_some(),
            can_draw: self.drawing_of().is_some(),
            free_selected: self.free_selected(),
            list_selected: self.selected_list().is_some(),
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
        f(&state)
    }

    /// Where `region` was drawn in the last frame, in points (nothing for one that is not shown).
    pub fn region_rect(&self, region: Region) -> egui::Rect {
        self.rects[region.index()]
    }

    pub(crate) fn visible(&self, region: Region) -> bool {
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
            commands::FILE_NEW_SAMPLE => self.open_samples_dialog(),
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
            commands::INSERT_OUTLINE => self.ask_outline(),
            commands::FILE_EXPORT_OUTLINE => self.ask_save_outline(),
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
            commands::EDIT_PASTE_TEXT | commands::EDIT_PASTE_MARKDOWN => {
                self.paste_as = Some(if command.id.as_str() == commands::EDIT_PASTE_MARKDOWN { PasteAs::Markdown } else { PasteAs::Text });
                // The window reads the clipboard and hands it back as a paste event, which `take_paste` takes.
                ctx.send_viewport_cmd(ViewportCommand::RequestPaste);
            }
            commands::HELP_TOUR => self.take_the_tour(ctx),
            commands::HELP_TOUR_SKIP => self.skip_the_tour(),
            commands::HELP_ABOUT => {
                let what = tr("WebCraft writes plain HTML and CSS files that you own.");
                self.files.tell(&format!("WebCraft {}. {what}", env!("CARGO_PKG_VERSION")));
            }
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
        if self.narrow && !shown {
            // On a phone, what a person turns on is what they want to see.
            self.pending_focus = Some(region);
            self.focus = Some(region);
        }
        self.status = format!("{}: {}", region.name(), if shown { tr("hidden") } else { tr("shown") });
        !shown
    }

    /// Takes a paste of text meant for the page out of the frame's input, before any widget sees it: one that Edit › Paste as
    /// Text or Paste as Markdown asked for, or Ctrl+V while the page or the layer tree has the keyboard and no text field does
    /// (a field's paste stays the field's). An empty paste (nothing, or a picture) says so.
    pub fn take_paste(&mut self, ctx: &Context, raw: &mut egui::RawInput) {
        let asked = self.paste_as.is_some();
        let ours = asked
            || (!ctx.text_edit_focused()
                // Simple mode adds no elements (it has no Insert menu), so a paste there is left alone.
                && !self.simple
                && !self.dialog_open()
                && !craft_ui::menu::bar::is_open(ctx)
                && self.canvas.editing.is_none()
                && matches!(self.focus, Some(Region::Canvas | Region::Layers) | None));
        if !ours {
            return;
        }
        let mut pasted = None;
        raw.events.retain(|event| match event {
            Event::Paste(text) => {
                pasted.get_or_insert_with(|| text.clone());
                false
            }
            _ => true,
        });
        if let Some(text) = pasted {
            self.pasted = Some((text, self.paste_as.take().unwrap_or(PasteAs::Either)));
            ctx.request_repaint();
        }
    }

    /// Adds `text` where Insert would put a new element: as a Markdown element when asked, or when it reads as Markdown and
    /// nothing was asked; else as a paragraph, its words as they are.
    pub(crate) fn paste(&mut self, text: &str, how: PasteAs) {
        let text = text.trim_matches('\n');
        if text.trim().is_empty() {
            self.status = tr("The clipboard holds no text to paste.").to_owned();
            return;
        }
        let markdown = match how {
            PasteAs::Markdown => true,
            PasteAs::Text => false,
            PasteAs::Either => webcraft_preview::markdown::reads_as_markdown(text),
        };
        let (label, tag) = if markdown {
            (tr("Markdown text"), webcraft_model::Tag::Markdown { flavour: webcraft_model::MarkdownFlavour::Gfm, from: None })
        } else {
            (tr("Paragraph"), webcraft_model::Tag::P)
        };
        if markdown && text.len() > webcraft_model::MAX_MARKDOWN_BYTES {
            self.status = tr("Couldn't paste: Markdown text holds at most 256 KiB.").to_owned();
            return;
        }
        let mut element = tags::fresh(label, tag);
        element.text = Some(text.to_owned());
        self.insert_element(element, label);
        if how == PasteAs::Either && markdown && self.status.starts_with(tr("Added")) {
            self.status = format!("{} {}", self.status, tr("It read as Markdown; Edit › Paste as Text keeps the marks as typed."));
        }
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
            } else if let Some(size) = areas::load(ctx, root, area).filter(|_| !self.keyboard_open) {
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
            After::Sample(index) => self.open_sample(index),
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
        self.samples_dialog = None;
        self.beside = &[];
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
            if self.focus.is_some_and(|area| !self.visible(area)) {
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
                self.write_beside(path);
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
            (Pending::Outline, Answer::Path(file)) => self.outline_chosen(&file),
            (Pending::Translation, Answer::Path(file)) => self.try_translation(ctx, &file),
            (Pending::SaveOutline(text), Answer::Path(file)) => self.save_outline_to(&file, &text),
            (Pending::Media { page, path, pick }, answer) => self.media_answered(page, path, pick, answer),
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
    pub fn close_requested(&mut self, ctx: &Context) -> CloseDecision {
        if self.closing || !self.is_edited() {
            return CloseDecision::Close;
        }
        if !self.pending.iter().any(|(_, p)| *p == Pending::Discard(After::Quit)) {
            self.guard(ctx, After::Quit);
        }
        CloseDecision::Hold
    }

    // ---------------------------------------------------------------------------------------
    // The Craft runtime: the menu bar, the shortcuts and the window's close are the runtime's, and the app hosts it
    // (craft-libs docs/craft-framework.md, section 2.2).

    /// Puts the Craft runtime on `ctx`: once, before the first frame.
    pub fn install(ctx: &Context, spec: InstallSpec) -> Result<(), InstallError> {
        craft_ui::install(ctx, spec)
    }

    /// What the window installs the runtime with, on the desktop and in the browser: the platform it runs on and its
    /// OS services, as ArtCraft's own app driver sets them.
    pub fn window_spec() -> InstallSpec {
        let shell = craft_host::target::ShellInfo::default()
            .backend(craft_host::target::Backend::from_env())
            .double_click(craft_window::desktop::double_click());
        InstallSpec::new(shell, std::sync::Arc::new(craft_window::system::SystemWindows))
    }

    /// Before each frame, from eframe's `raw_input_hook`: takes the commands the runtime fired in the frame before
    /// (shortcuts and menu choices), to run at the start of this one, and gives the runtime the catalog and the
    /// commands' states. `raw` is the frame's input, before the runtime reads it.
    pub fn before_input(&mut self, ctx: &Context, raw: &egui::RawInput) {
        self.escape_pressed = raw
            .events
            .iter()
            .any(|event| matches!(event, Event::Key { key: Key::Escape, pressed: true, repeat: false, modifiers, .. } if modifiers.is_none()));
        let tab = raw.events.iter().find_map(|event| match event {
            Event::Key { key: Key::Tab, pressed: true, modifiers, .. } if !modifiers.ctrl && !modifiers.command && !modifiers.alt => {
                Some(!modifiers.shift)
            }
            _ => None,
        });
        if tab.is_some() && self.dialog_open() {
            self.dialog_tab = tab;
            self.dialog_tab_waits = 0;
        }
        self.escape_on_bar = craft_ui::menu::bar::is_focused(ctx)
            && !craft_ui::menu::bar::is_open(ctx)
            && raw
                .events
                .iter()
                .any(|event| matches!(event, Event::Key { key: Key::Escape | Key::F10, pressed: true, modifiers, .. } if modifiers.is_none()));
        let platform = craft_keymap::egui::platform(ctx);
        let catalog = self.runtime.catalog(platform);
        if self.runtime.states_for != Some(self.menu_state_hash()) {
            let keymap = commands::keymap(platform);
            let states = self.with_menu_state(|state| commands::command_states(&keymap, state));
            // Written in place, so the runtime's readers see one value whose revision moves.
            *self.runtime.states = states;
            self.runtime.states_for = Some(self.menu_state_hash());
        }
        let mut commands = CommandInput::new().states(&self.runtime.states);
        if let Some(catalog) = catalog {
            commands = commands.catalog(catalog);
        }
        // The menu bar and the lists draw in the runtime's own light or dark, so it is told the window's; its default is light.
        let mode = match ctx.theme() {
            egui::Theme::Dark => craft_theme::Mode::Dark,
            egui::Theme::Light => craft_theme::Mode::Light,
        };
        // Only the narrow layout uses the larger density, and there craft-ui's controls are as high as ours.
        let density = if self.narrow { craft_theme::Size::Comfortable } else { craft_theme::Size::Compact };
        let held = std::mem::replace(&mut self.menu_holds_keys, craft_ui::menu::bar::is_open(ctx) || craft_ui::menu::bar::is_focused(ctx));
        let fired = &mut self.fired;
        let picked = &mut self.picked;
        embed::before_input(ctx, |output| {
            *picked |= output.fired.iter().any(|f| f.source != FireSource::Key && f.phase == FirePhase::Press);
            // A shortcut whose command the app's own state disables still runs, as before the runtime: the command
            // says why it does nothing ("Nothing to undo.").
            let declined = output.declined.into_iter().filter(|f| f.source == FireSource::Key);
            // While the menu bar has the keyboard the app's shortcuts wait, as they did before the runtime.
            let fired_now = output.fired.into_iter().chain(declined).filter(|f| !(held && f.source == FireSource::Key));
            fired.extend(fired_now.filter(|f| f.phase == FirePhase::Press).map(|f| f.command));
            let mut root = RootEnv::default().mode(mode).density(density);
            root.sizes = std::sync::Arc::clone(&crate::narrow::MENU_SIZES);
            FrameInput::new(root).commands(commands)
        });
    }

    /// Each frame, from eframe's `logic`: the window's close path, which asks about unsaved changes.
    pub fn logic(&mut self, ctx: &Context) {
        embed::logic(ctx, || self.close_requested(ctx));
    }

    /// Each pass, from eframe's `ui` before [`App::ui`]: hands the runtime the native window where it drives it, and
    /// fits a window larger than its monitor once. Nothing in the browser, where the page owns the canvas.
    pub fn before_ui(&mut self, ctx: &Context, frame: &eframe::Frame) {
        #[cfg(not(target_arch = "wasm32"))]
        embed::before_ui(ctx, frame);
        #[cfg(target_arch = "wasm32")]
        let _ = (ctx, frame);
    }

    // ---------------------------------------------------------------------------------------
    // The frame

    /// Draws one frame: the menus, the six areas and the status line, and runs what the keyboard
    /// and menus asked for.
    pub fn ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.choose_layout(ui);
        self.look_for_the_keyboard(ui);
        crate::dialog::set_room(&ctx, crate::dialog::Room { tight: self.narrow || self.keyboard_open, still: self.still });
        let said = self.status.clone();
        self.begin_frame(&ctx);
        if let Some((text, how)) = self.pasted.take() {
            self.paste(&text, how);
        }
        #[cfg(feature = "live-edit")]
        if let Some(wait) = self.live_edit_step() {
            ctx.request_repaint_after(wait);
        }
        self.sync_areas(&ctx, ui.scope_id());
        // An Escape over a pointer drag is the runtime's cancel of the press: it reaches no widget and ends egui's drag
        // as the pass begins. A drag of an element or a handle on the page is the editor's own, so the Escape the
        // frame's input had puts it back here, before the page sees its drag end and keeps it.
        let escape = std::mem::take(&mut self.escape_pressed);
        if escape && (self.canvas.moving.is_some() || self.canvas.sizing.is_some()) {
            ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
            window_keys::with_window_intents(&ctx, false, |intents| intents.take(Intent::Cancel));
            self.escape(&ctx);
        } else if escape && self.dialog_open() && !ctx.input(|i| i.key_pressed(Key::Escape)) {
            // With nothing focused the runtime makes Escape the window's cancel and takes it from egui's input; with a
            // dialog open, it is the dialog's to close, as when a control of the dialog has the keyboard.
            let mut took = false;
            window_keys::with_window_intents(&ctx, false, |intents| {
                took = intents.take(Intent::Cancel);
                took
            });
            if took {
                ctx.input_mut(|i| {
                    i.events.push(Event::Key {
                        key: Key::Escape,
                        physical_key: Some(Key::Escape),
                        pressed: true,
                        repeat: false,
                        modifiers: Modifiers::NONE,
                    });
                });
            }
        }
        // The shortcuts pressed in this frame, which the runtime matched as the pass began.
        let held = self.menu_holds_keys;
        // A field of Properties that is being typed in takes Undo and Redo as the document's own (`field_undo_keys`), from
        // egui's input: the runtime's firing of the same keys is dropped, or the step would be undone twice.
        let field_undo = self.field_takes_undo() && ctx.text_edit_focused() && self.focus != Some(Region::Code);
        let pressed: Vec<CommandRef> = craft_ui::runtime::commands::take_key_fired(&ctx)
            .into_iter()
            .filter(|f| !held && f.phase == FirePhase::Press)
            .map(|f| f.command)
            .filter(|command| !(field_undo && matches!(command.id.as_str(), commands::EDIT_UNDO | commands::EDIT_REDO)))
            .collect();
        for command in pressed {
            self.run_command(&ctx, &command);
        }
        self.keys(&ctx);

        // A phone's keyboard leaves little room, so the bar of areas waits until it closes. On a phone on its side the menus and the status line
        // wait too.
        let room = ui.ctx().content_rect().size();
        let covered = self.narrow && self.keyboard_open;
        let bars = !(covered && crate::narrow::is_low(room));
        if !self.native_menu && bars {
            let high = egui::Panel::top("webcraft-menu").show(ui, |ui| self.menu(ui)).response.rect.height();
            // The bar is cut to the height it had in the last frame, and no other frame comes until the person acts.
            if std::mem::replace(&mut self.menu_high, high) != high {
                ctx.request_repaint();
            }
        }
        // The menu choices, run once the bar has closed its menus (a pass after the pick): the keyboard goes back from
        // the bar first, so a dialog a choice opens, or a command that moves the keyboard, takes it from there. A bar
        // that stays open past that runs them anyway.
        let open = craft_ui::menu::bar::is_open(&ctx);
        if !self.fired.is_empty() && open && self.fired_waits < 2 {
            self.fired_waits += 1;
            ctx.request_repaint();
        } else {
            self.fired_waits = 0;
            if self.picked && !open {
                self.picked = false;
                if craft_ui::menu::bar::is_focused(&ctx) {
                    self.leave_bar(&ctx);
                }
            }
            for command in std::mem::take(&mut self.fired) {
                self.run_command(&ctx, &command);
            }
        }
        if self.simple {
            egui::Panel::top("webcraft-simple").show(ui, |ui| self.simple_line(ui));
        }
        if covered {
            self.on_bar = false;
        } else if self.narrow {
            egui::Panel::bottom("webcraft-area-bar").show(ui, |ui| self.area_bar(ui));
        }
        if bars {
            egui::Panel::bottom("webcraft-status").show(ui, |ui| self.status_line(ui));
        }
        if self.narrow {
            self.narrow_area(ui);
        } else {
            (self.on_bar, self.drawn) = (false, None);
            self.wide_areas(ui);
            // Squeezed for one frame in a window that has just become a phone's (`choose_layout`): the sizes come back.
            self.areas_set |= self.has_a_phones_size(ui.ctx().content_rect().size());
        }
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
        self.samples_modal(&ctx);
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
        self.keep_tab_in_dialog(&ctx);
        self.window_escape(&ctx);
    }

    /// The desktop layout (`docs/editor.md` §4): every area that is on, side by side.
    fn wide_areas(&mut self, ui: &mut Ui) {
        // Over a tablet's keyboard there is no room for the area at the bottom and the page. The one that is typed in stays.
        let at_the_bottom = !matches!(self.focus, None | Some(Region::Canvas | Region::Pages | Region::Layers | Region::Properties));
        let room = !self.keyboard_open || at_the_bottom;
        if room
            && ((self.show_code && !self.simple)
                || (self.show_problems && !self.simple)
                || self.show_notes
                || self.show_publish
                || (self.show_files && !self.simple)
                || (self.show_backend && !self.simple))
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
    }

    /// Keeps Tab inside an open dialog. The runtime moves the keyboard over the app's widgets in order and an egui modal
    /// is no trap of its own, so Tab past a dialog's last control (or Shift+Tab before its first) lands on a widget under
    /// it, which egui refuses, and the keyboard is lost. It wraps round instead, to the dialog's first control (or last).
    fn keep_tab_in_dialog(&mut self, ctx: &Context) {
        let Some(forward) = self.dialog_tab else { return };
        let Some(modal) = ctx.memory(egui::Memory::top_modal_layer) else {
            self.dialog_tab = None;
            return;
        };
        let inside: Vec<egui::Id> = ctx
            .memory(|memory| memory.focus_candidates().iter().filter(|candidate| candidate.layer == modal).map(|candidate| candidate.id).collect());
        let focused = ctx.memory(egui::Memory::focused);
        if focused.is_some_and(|id| inside.contains(&id)) {
            // The move may land a pass after the press: wait a couple of frames before calling it kept.
            self.dialog_tab_waits += 1;
            if self.dialog_tab_waits > 2 {
                self.dialog_tab = None;
            } else {
                ctx.request_repaint();
            }
            return;
        }
        self.dialog_tab = None;
        let wrap = if forward { inside.first() } else { inside.last() };
        if let Some(&id) = wrap {
            ctx.memory_mut(|memory| memory.request_focus(id));
            ctx.request_repaint();
        }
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
    }

    /// Notes which area the focused widget is in.
    fn sync_focus(&mut self, ctx: &Context) {
        let bar = craft_ui::menu::bar::is_open(ctx) || craft_ui::menu::bar::is_focused(ctx);
        if std::mem::replace(&mut self.bar_active, bar) || bar {
            return;
        }
        // The widget the bar takes the keyboard from: noted only after a frame without the bar, because the runtime
        // moves egui's focus while the bar lets go.
        self.before_bar = ctx.memory(|memory| memory.focused());
        let Some(id) = ctx.memory(|m| m.focused()) else { return };
        let Some(response) = ctx.read_response(id) else { return };
        // The part of the widget that shows: a tall tree's middle may be off the screen.
        let shown = if response.interact_rect.is_positive() { response.interact_rect } else { response.rect };
        let at = shown.center();
        if let Some(region) = Region::ALL.into_iter().find(|r| self.rects[r.index()].contains(at)) {
            self.focus = Some(region);
        }
    }

    /// Shortcuts, then Esc in the canvas.
    fn keys(&mut self, ctx: &Context) {
        if self.dialog_open() {
            return;
        }
        if craft_ui::menu::bar::is_open(ctx) || craft_ui::menu::bar::is_focused(ctx) {
            return;
        }
        // The code panes are text fields to the keyboard but take no typing: shortcuts still work in them.
        let typing = ctx.text_edit_focused() && self.focus != Some(Region::Code);
        if typing {
            self.field_undo_keys(ctx);
        }
        // The runtime runs the app's shortcuts; the layer tree's own run here, while it has the keyboard.
        if self.focus == Some(Region::Layers)
            && !self.on_bar
            && let Some(keymap) = self.keymap.as_ref()
        {
            for command in layer_keys(ctx, keymap, typing) {
                self.run_command(ctx, &command);
            }
        }
        // An Escape that reaches egui: one of the app's own widgets has the focus. With none, the runtime hands it to
        // the window, last in the frame (`window_escape`).
        if self.wants_escape(typing) && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.escape(ctx);
        }
    }

    /// Whether an Escape now means something: putting back a dragged element or a size, or leaving the page.
    fn wants_escape(&self, typing: bool) -> bool {
        self.canvas.moving.is_some()
            || self.canvas.sizing.is_some()
            || (self.focus == Some(Region::Canvas) && !typing && self.canvas.editing.is_none())
    }

    fn escape(&mut self, ctx: &Context) {
        // Escape while an element is being dragged on the page puts it back: nothing else takes that key.
        if self.canvas.moving.is_some() {
            self.cancel_move();
        } else if self.canvas.sizing.is_some() {
            // Escape while a size or spacing handle is in use puts its value back.
            self.cancel_sizing();
        } else {
            // Escape on the page clears the selection (the text editor on the page cancels its own edit).
            // Clearing a selection that exists can't fail; there is nothing to say if it does.
            let _ = self.doc.select(None);
            self.pending_focus = Some(Region::Layers);
            self.focus = Some(Region::Layers);
            ctx.request_repaint();
        }
    }

    /// Gives the keyboard back from the menu bar to the widget the bar took it from (`before_bar`), or lets it go when
    /// nothing had it: the runtime's bar gives it back only to the runtime's own components.
    fn leave_bar(&self, ctx: &Context) {
        ctx.memory_mut(|memory| match self.before_bar {
            Some(id) => memory.request_focus(id),
            None => {
                if let Some(id) = memory.focused() {
                    memory.surrender_focus(id);
                }
            }
        });
    }

    /// Last in the frame: the Escape no widget took, which the runtime gives the window.
    fn window_escape(&mut self, ctx: &Context) {
        if self.dialog_open() {
            return;
        }
        // An Escape or F10 on the bar with its menus closed: the bar gives the keyboard back only to the runtime's own
        // components, so the widget it took it from (`before_bar`) gets it back here.
        if std::mem::take(&mut self.escape_on_bar) && craft_ui::menu::bar::is_focused(ctx) {
            self.leave_bar(ctx);
            return;
        }
        let typing = ctx.text_edit_focused() && self.focus != Some(Region::Code);
        if !self.wants_escape(typing) {
            return;
        }
        let mut took = false;
        window_keys::with_window_intents(ctx, false, |intents| {
            took = intents.take(Intent::Cancel);
            took
        });
        if took {
            self.escape(ctx);
        }
    }

    /// Lets go of everything made from words and kept, once the language has changed, so that the next frame makes it again.
    pub(crate) fn forget_words(&mut self) {
        (self.runtime.catalog, self.runtime.states_for, self.runtime.menus) = (None, None, None);
        self.problem_state.cached = None;
        self.notes_state.cached = None;
        self.canvas.laid = None;
    }

    fn menu(&mut self, ui: &mut Ui) {
        let translate = |english: &'static str| tr(english).to_owned();
        let options = LayoutOptions::new(tr("WebCraft")).label(&translate);
        let platform = self.keymap.as_ref().map_or(Platform::current(), Keymap::platform);
        let hash = self.menu_state_hash();
        if self.runtime.menus.as_ref().is_none_or(|(made_for, made_on, _)| *made_for != hash || *made_on != platform) {
            let laid = craft_menu::layout(&self.menu_bar(platform), Target::current(), &options).bar;
            match &mut self.runtime.menus {
                Some((made_for, made_on, bar)) => {
                    *made_for = hash;
                    *made_on = platform;
                    **bar = laid;
                }
                None => self.runtime.menus = Some((hash, platform, Tracked::new(laid))),
            }
        }
        let keyboard = !self.dialog_open();
        if let Some((_, _, bar)) = &self.runtime.menus {
            // A choice comes back as a fired command (`before_input`); the bar takes no keys while a dialog is open.
            let _ = MenuBarUi::new(bar).target(Target::current()).keyboard(keyboard).show(ui);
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
    pub(crate) fn region(&mut self, ui: &mut Ui, region: Region) {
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
        let heading = egui::Label::new(RichText::new(title.as_str()).heading()).sense(Sense::focusable_noninteractive());
        let heading = if self.narrow { self.narrow_heading(ui, heading) } else { ui.add(heading) };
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

/// What the app gives the Craft runtime each frame, kept between frames so the runtime reads it again only when it
/// changed.
#[derive(Default)]
struct RuntimeInput {
    /// The catalog of the platform it was made for, and how many catalogs there have been.
    catalog: Option<(Platform, AppCatalog)>,
    generation: u64,
    /// The commands' states, and the menu state hash they were made for.
    states: Tracked<CommandStates>,
    states_for: Option<u64>,
    /// The laid-out menu bar, and the menu state hash and platform it was laid out for. Kept from frame to frame, so
    /// the bar's views replay while nothing in the menus changed.
    menus: Option<(u64, Platform, Tracked<MenuBar>)>,
}

impl RuntimeInput {
    /// The catalog for `platform`, made again when the platform changed.
    fn catalog(&mut self, platform: Platform) -> Option<AppCatalog> {
        if self.catalog.as_ref().is_none_or(|(made_for, _)| *made_for != platform) {
            self.generation = self.generation.wrapping_add(1);
            self.catalog = commands::runtime_catalog(platform, self.generation).map(|catalog| (platform, catalog));
        }
        self.catalog.as_ref().map(|(_, catalog)| catalog.clone())
    }
}

/// The layer tree's shortcuts (Delete, Duplicate, the moves) in this frame's key presses, taken from egui's input.
/// The runtime runs every other shortcut; these are the app's to run (`Dispatch::App`), because the layer tree is
/// the app's own egui code and no runtime panel scope holds it.
fn layer_keys(ctx: &Context, keymap: &Keymap, typing: bool) -> Vec<CommandRef> {
    let platform = keymap.platform();
    let layers = Region::Layers.name();
    let active = Active { panel: Some(layers), typing, ..Active::NONE };
    let layout = Layout::new();
    ctx.input_mut(|input| {
        let mut hits = Vec::new();
        input.events.retain(|event| {
            if !matches!(event, Event::Key { pressed: true, repeat: false, .. }) {
                return true;
            }
            let Some(key) = KeyInput::from_egui(event, platform) else { return true };
            match Matcher::single(&layout, keymap, &key, &active, &[]) {
                Some(hit) if keymap.bindable(&hit.command).is_some_and(|def| def.scope.as_str() == layers) => {
                    hits.push(hit.command);
                    false
                }
                _ => true,
            }
        });
        hits
    })
}

/// The editor as an eframe app of its own, hosting the Craft runtime: the tests drive it this way, and an app that
/// wraps it calls the same three methods.
impl eframe::App for App {
    fn raw_input_hook(&mut self, ctx: &Context, raw_input: &mut egui::RawInput) {
        self.take_paste(ctx, raw_input);
        self.before_input(ctx, raw_input);
    }

    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        App::logic(self, ctx);
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.before_ui(&ctx, frame);
        App::ui(self, ui);
    }
}
