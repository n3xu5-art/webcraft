//! The editor's commands: their ids, their default shortcuts and the menus that run them. A
//! command is one function in [`crate::App`] whether a menu, a shortcut or the platform's own menu
//! bar runs it.

use craft_keymap::{Binding, CommandDef, CommandRef, Keymap, Platform, Scope, Scopes};
use craft_menu::{Item, ItemRole, Menu, MenuBar, MenuRole, Node};
use craft_ui::contract::Tracked;
use craft_ui::runtime::commands::{AppCatalog, CommandState, CommandStates, Dispatch};

use webcraft_model::Tag;

use crate::fits::Answers;
use crate::regions::Region;
use crate::tags;
use crate::tr;

pub const FILE_NEW: &str = "file.new";
pub const FILE_NEW_SAMPLE: &str = "file.new_from_sample";
pub const FILE_OPEN: &str = "file.open";
pub const FILE_OPEN_FOLDER: &str = "file.open_folder";
pub const FILE_OPEN_NOTES: &str = "file.open_notes";
pub const FILE_OPEN_NOTES_FOLDER: &str = "file.open_notes_folder";
pub const FILE_SAVE: &str = "file.save";
pub const FILE_SAVE_AS: &str = "file.save_as";
pub const FILE_EXPORT: &str = "file.export";
/// File → Export List as OPML…: the selected list as an outline file (#203f).
pub const FILE_EXPORT_OUTLINE: &str = "file.export_outline";
pub const EDIT_UNDO: &str = "edit.undo";
pub const EDIT_REDO: &str = "edit.redo";
pub const EDIT_LAY_OUT: &str = "edit.lay_out";
pub const EDIT_PREFERENCES: &str = "edit.preferences";
pub const VIEW_CODE: &str = "view.code";
pub const VIEW_PROBLEMS: &str = "view.problems";
pub const VIEW_NOTES: &str = "view.notes";
pub const VIEW_SIMPLE: &str = "view.simple";
pub const VIEW_PUBLISH: &str = "view.publish";
pub const VIEW_FILES: &str = "view.files";
pub const VIEW_BACKEND: &str = "view.backend";
/// Editing text in the person's own browser (WC-20c, `docs/design.md` §33): on and off. Desktop only.
pub const VIEW_EDIT_IN_BROWSER: &str = "view.edit_in_browser";
pub const VIEW_NEXT_AREA: &str = "view.next_area";
pub const VIEW_PREVIOUS_AREA: &str = "view.previous_area";
pub const SITE_ADD_PAGE: &str = "site.add_page";
pub const SITE_RENAME_PAGE: &str = "site.rename_page";
pub const SITE_REMOVE_PAGE: &str = "site.remove_page";
pub const SITE_MOVE_PAGE_UP: &str = "site.move_page_up";
pub const SITE_MOVE_PAGE_DOWN: &str = "site.move_page_down";
pub const SITE_SETTINGS: &str = "site.settings";
pub const SITE_HAND_OVER: &str = "site.hand_over";
pub const SITE_TAKE_BACK: &str = "site.take_back";
pub const VIEW_LEFT_LARGER: &str = "view.left_larger";
pub const VIEW_LEFT_SMALLER: &str = "view.left_smaller";
pub const VIEW_RIGHT_LARGER: &str = "view.right_larger";
pub const VIEW_RIGHT_SMALLER: &str = "view.right_smaller";
pub const VIEW_BOTTOM_LARGER: &str = "view.bottom_larger";
pub const VIEW_BOTTOM_SMALLER: &str = "view.bottom_smaller";
pub const ELEMENT_DELETE: &str = "element.delete";
pub const ELEMENT_DUPLICATE: &str = "element.duplicate";
/// Paste the clipboard's text as a paragraph, whatever it looks like (#185b3). Ctrl+V on the page or the layers chooses by
/// itself; these two say which.
pub const EDIT_PASTE_TEXT: &str = "edit.paste_text";
/// Paste the clipboard's text as a Markdown element.
pub const EDIT_PASTE_MARKDOWN: &str = "edit.paste_markdown";
pub const ELEMENT_MOVE_UP: &str = "element.move_up";
pub const ELEMENT_MOVE_DOWN: &str = "element.move_down";
pub const ELEMENT_MOVE_OUT: &str = "element.move_out";
pub const ELEMENT_MOVE_IN: &str = "element.move_in";
/// `insert.0` and on: the index into [`tags::all`].
pub const INSERT: &str = "insert.";
/// Insert → Box…: a box drawn in a drawing. Not a number, so it is matched before [`INSERT`].
pub const INSERT_BOX: &str = "insert.box";
/// Insert → Code island…: asks the syntax, then adds an empty island. Not a number either.
pub const INSERT_ISLAND: &str = "insert.island";
/// Insert → Widget…: a list of the catalogue's widgets, each with its rating (WC-17b). Not a number either.
pub const INSERT_WIDGET: &str = "insert.widget";
/// Insert → Insert…: a search list of every Insert item that fits where the selection is. Not a number either.
pub const INSERT_SEARCH: &str = "insert.search";
/// Insert → Outline from OPML…: a nested list of links from an outline file (#203f). Not a number either.
pub const INSERT_OUTLINE: &str = "insert.outline";
/// Adds to the Backend area's list (a collection, a flow, a node...). The list handles the key itself while it has the
/// keyboard; the command is here so the key is written once, in the keymap, and the empty Backend area can say it.
pub const BACKEND_ADD: &str = "backend.add";
/// Shows the flow picked in the Backend area as blocks, or as nodes. Like [`BACKEND_ADD`], the key is handled where the view is drawn.
pub const BACKEND_BLOCKS: &str = "backend.blocks";
pub const BACKEND_NODES: &str = "backend.nodes";
pub const HELP_TOUR: &str = "help.tour";
pub const HELP_TOUR_SKIP: &str = "help.tour_skip";
pub const HELP_ABOUT: &str = "help.about";
pub const APP_QUIT: &str = "app.quit";
/// `file.open_recent.0` to `file.open_recent.4`: the index of the file in the recent list.
pub const OPEN_RECENT: &str = "file.open_recent.";
/// The disabled item that stands in for an empty Open Recent list.
const NO_RECENT: &str = "file.no_recent";

/// How many recent files are kept.
pub const RECENT_LIMIT: usize = 5;

/// What the menus need to know about the editor to show its items.
pub struct MenuState<'a> {
    /// What fits the selection: which Insert items and element commands the document would accept.
    pub fits: &'a Answers,
    pub can_undo: bool,
    pub can_redo: bool,
    /// An element is selected, so Delete, Duplicate and the moves have something to act on.
    pub has_selection: bool,
    /// The selection is a drawing or a box in one, so a box can be drawn there.
    pub can_draw: bool,
    /// The selection is a drawing, so it can be laid out.
    pub free_selected: bool,
    /// The selection is a list, so it can be exported as an OPML outline (#203f).
    pub list_selected: bool,
    pub show_code: bool,
    pub show_problems: bool,
    pub show_notes: bool,
    pub show_publish: bool,
    pub show_files: bool,
    pub show_backend: bool,
    /// The page is being edited in the person's own browser (WC-20c); always false where that can't be done.
    pub live_edit: bool,
    /// Simple mode is on: the designer's menus and items are left out.
    pub simple: bool,
    /// The site has been handed over, so taking the design back means something.
    pub handed_over: bool,
    /// The index of the open page and how many pages there are, for the Site menu.
    pub page: usize,
    pub pages: usize,
    /// The tour's panel is open, so Skip the tour has something to close.
    pub tour_active: bool,
    /// Full paths of the recent files, most recent first.
    pub recent: &'a [String],
}

/// Every command with its default shortcuts. Cmd is Ctrl off macOS.
pub fn catalog(platform: Platform) -> Vec<CommandDef> {
    let key = |text: &str| Binding::parse(text);
    let mut catalog = Vec::new();
    let mut add = |id: &str, label: &'static str, menu: &'static str, toggle: bool, chords: &[&str]| {
        let mut bindable = CommandDef::new(id, label, Scope::app()).with_path(vec![menu.to_owned(), label.to_owned()]);
        if toggle {
            bindable = bindable.toggle();
        }
        for chord in chords {
            if let Ok(binding) = key(chord) {
                bindable = bindable.with_default(binding);
            }
        }
        catalog.push(bindable);
    };
    add(FILE_NEW, tr("New"), tr("File"), false, &["Cmd+N"]);
    add(FILE_NEW_SAMPLE, tr("New from a Sample…"), tr("File"), false, &[]);
    add(FILE_OPEN, tr("Open…"), tr("File"), false, &["Cmd+O"]);
    add(FILE_OPEN_FOLDER, tr("Open Site Folder…"), tr("File"), false, &[]);
    add(FILE_OPEN_NOTES, tr("Open Notes…"), tr("File"), false, &[]);
    add(FILE_OPEN_NOTES_FOLDER, tr("Open Notes Folder…"), tr("File"), false, &[]);
    add(FILE_SAVE, tr("Save"), tr("File"), false, &["Cmd+S"]);
    add(FILE_SAVE_AS, tr("Save As…"), tr("File"), false, &["Cmd+Shift+S"]);
    add(FILE_EXPORT, tr("Export…"), tr("File"), false, &["Cmd+E"]);
    add(FILE_EXPORT_OUTLINE, tr("Export List as OPML…"), tr("File"), false, &[]);
    add(APP_QUIT, tr("Quit"), tr("File"), false, &["Cmd+Q"]);
    add(EDIT_UNDO, tr("Undo"), tr("Edit"), false, &["Cmd+Z"]);
    // Ctrl+Y is the other redo off macOS.
    if platform.is_mac() {
        add(EDIT_REDO, tr("Redo"), tr("Edit"), false, &["Cmd+Shift+Z"]);
    } else {
        add(EDIT_REDO, tr("Redo"), tr("Edit"), false, &["Cmd+Shift+Z", "Cmd+Y"]);
    }
    // Ctrl+L: no other command, no platform or text-field binding uses it.
    add(EDIT_LAY_OUT, tr("Lay out drawing…"), tr("Edit"), false, &["Cmd+L"]);
    // No chords: Ctrl+V is the platform's paste, which the page and the layer tree take as it comes (`App::take_paste`).
    add(EDIT_PASTE_TEXT, tr("Paste as Text"), tr("Edit"), false, &[]);
    add(EDIT_PASTE_MARKDOWN, tr("Paste as Markdown"), tr("Edit"), false, &[]);
    // No chord: Cmd+, is the platform's on macOS, which its menu bar adds for the Settings role.
    add(EDIT_PREFERENCES, tr("Preferences…"), tr("Edit"), false, &[]);
    // Ctrl+I: no other command, no platform or text-field binding uses it (Insert and `/` belong to the Backend views).
    add(INSERT_SEARCH, tr("Insert…"), tr("Insert"), false, &["Cmd+I"]);
    add(INSERT_OUTLINE, tr("Outline from OPML…"), tr("Insert"), false, &[]);
    add(VIEW_CODE, tr("Code"), tr("View"), true, &["Cmd+Shift+K"]);
    add(VIEW_PROBLEMS, tr("Problems"), tr("View"), true, &["Cmd+Shift+M"]);
    add(VIEW_NOTES, tr("Notes"), tr("View"), true, &[]);
    add(VIEW_PUBLISH, tr("Publish"), tr("View"), true, &[]);
    add(VIEW_FILES, tr("Files"), tr("View"), true, &[]);
    add(VIEW_BACKEND, tr("Backend"), tr("View"), true, &[]);
    add(VIEW_SIMPLE, tr("Simple mode"), tr("View"), true, &[]);
    #[cfg(feature = "live-edit")]
    add(VIEW_EDIT_IN_BROWSER, tr("Edit in browser"), tr("View"), true, &[]);
    add(SITE_HAND_OVER, tr("Hand over…"), tr("Site"), false, &[]);
    add(SITE_TAKE_BACK, tr("Take back the design"), tr("Site"), false, &[]);
    add(VIEW_NEXT_AREA, tr("Next Area"), tr("View"), false, &["F6"]);
    add(VIEW_PREVIOUS_AREA, tr("Previous Area"), tr("View"), false, &["Shift+F6"]);
    add(HELP_TOUR, tr("Take the tour"), tr("Help"), false, &[]);
    add(HELP_TOUR_SKIP, tr("Skip the tour"), tr("Help"), false, &[]);
    add(HELP_ABOUT, tr("About WebCraft"), tr("Help"), false, &[]);
    // The element commands work while the layer tree has the keyboard, so that Delete in another
    // area (the pages, a text field) never removes an element.
    let mut element = |id: &str, label: &'static str, chords: &[&str]| {
        let mut bindable = CommandDef::new(id, label, Scope::new(Region::Layers.name()).unwrap_or_else(Scope::app))
            .with_path(vec![tr("Edit").to_owned(), label.to_owned()]);
        for chord in chords {
            if let Ok(binding) = Binding::parse(chord) {
                bindable = bindable.with_default(binding);
            }
        }
        catalog.push(bindable);
    };
    if platform.is_mac() {
        element(ELEMENT_DELETE, tr("Delete"), &["Delete", "Backspace"]);
    } else {
        element(ELEMENT_DELETE, tr("Delete"), &["Delete"]);
    }
    element(ELEMENT_DUPLICATE, tr("Duplicate"), &["Cmd+D"]);
    element(ELEMENT_MOVE_UP, tr("Move Up"), &["Alt+Up"]);
    element(ELEMENT_MOVE_DOWN, tr("Move Down"), &["Alt+Down"]);
    element(ELEMENT_MOVE_OUT, tr("Move Out"), &["Alt+Left"]);
    element(ELEMENT_MOVE_IN, tr("Move In"), &["Alt+Right"]);
    // The Backend list takes Insert itself (`tree.rs`); this entry records the key, and its scope is never the active panel, so
    // the dispatcher never runs it a second time.
    let mut backend = CommandDef::new(BACKEND_ADD, tr("Add to the backend…"), Scope::new(Region::Backend.name()).unwrap_or_else(Scope::app))
        .with_path(vec![tr("Backend").to_owned(), tr("Add to the backend…").to_owned()]);
    if let Ok(binding) = Binding::parse("Insert") {
        backend = backend.with_default(binding);
    }
    catalog.push(backend);
    for (id, label, chord) in [(BACKEND_BLOCKS, tr("Show the flow as blocks"), "Cmd+1"), (BACKEND_NODES, tr("Show the flow as nodes"), "Cmd+2")] {
        let mut view = CommandDef::new(id, label, Scope::new(Region::Backend.name()).unwrap_or_else(Scope::app))
            .with_path(vec![tr("Backend").to_owned(), label.to_owned()]);
        if let Ok(binding) = Binding::parse(chord) {
            view = view.with_default(binding);
        }
        catalog.push(view);
    }
    catalog
}

/// The keymap of [`catalog`]. A panel's shortcuts work only while that panel has the keyboard.
pub fn keymap(platform: Platform) -> Keymap {
    Keymap::new(catalog(platform), Scopes::new().with_panel_fallthrough(false), platform)
}

/// The catalog as the Craft runtime takes it, at `generation`: it runs the app's own shortcuts and the menu bar's
/// choices and hands them back as fired commands. The Layers and Backend shortcuts are the app's to run
/// (`Dispatch::App`), because those areas are the app's own egui code and no runtime panel scope holds them: the
/// runtime only shows their keys. For the runtime they are app commands, so the menu bar offers them wherever the
/// keyboard is; whether one can run now is its state (`command_states`). `None` when the runtime refuses the catalog.
pub fn runtime_catalog(platform: Platform, generation: u64) -> Option<AppCatalog> {
    let defs = catalog(platform)
        .into_iter()
        .map(|def| {
            if def.scope == Scope::app() {
                def
            } else {
                let mut def = def.with_dispatch(Dispatch::App);
                def.scope = Scope::app();
                def
            }
        })
        .collect();
    AppCatalog::new(defs, generation).ok()
}

/// The state of every command in `keymap` for the runtime, the same states the menus show.
pub fn command_states(keymap: &Keymap, state: &MenuState) -> CommandStates {
    let mut states = CommandStates::new();
    for def in keymap.catalog() {
        let item = item_state(state, def.command.id.as_str());
        let mut command = CommandState::new().enabled(item.enabled);
        if let Some(checked) = item.checked {
            command = command.checked(checked);
        }
        states.set(def.command.clone(), command);
    }
    states
}

/// Whether choosing this Insert item asks for something first (an image's alt text).
pub fn needs_question(tag: &Tag) -> bool {
    matches!(tag, Tag::Img { .. })
}

fn item(id: &str, label: &'static str) -> Node {
    Node::Item(Item::new(id, label))
}

/// The menus, before the platform lays them out: File, Edit, Insert, Site, View and Help, with the states in
/// `state` applied and the shortcuts of `keymap`.
pub fn menu_bar(keymap: &Keymap, state: &MenuState) -> Tracked<MenuBar> {
    let recent: Vec<Node> = state
        .recent
        .iter()
        .take(RECENT_LIMIT)
        .enumerate()
        .map(|(index, path)| {
            let name = std::path::Path::new(path).file_name().map_or_else(|| path.clone(), |n| n.to_string_lossy().into_owned());
            Node::Item(Item::new(CommandRef::new(format!("{OPEN_RECENT}{index}")), name))
        })
        .collect();
    let recent = if recent.is_empty() { vec![Node::Item(Item::new(NO_RECENT, tr("No Recent Files")).enabled(false))] } else { recent };
    let file = Menu::new(
        tr("File"),
        vec![
            item(FILE_NEW, tr("New")),
            item(FILE_NEW_SAMPLE, tr("New from a Sample…")),
            item(FILE_OPEN, tr("Open…")),
            Node::submenu(tr("Open Recent"), recent),
            item(FILE_OPEN_FOLDER, tr("Open Site Folder…")),
            item(FILE_OPEN_NOTES, tr("Open Notes…")),
            item(FILE_OPEN_NOTES_FOLDER, tr("Open Notes Folder…")),
            Node::Separator,
            item(FILE_SAVE, tr("Save")),
            item(FILE_SAVE_AS, tr("Save As…")),
            Node::Separator,
            item(FILE_EXPORT, tr("Export…")),
            item(FILE_EXPORT_OUTLINE, tr("Export List as OPML…")),
            Node::Item(Item::new(APP_QUIT, tr("Quit")).role(ItemRole::Quit)),
        ]
        .into_iter()
        // Simple mode leaves out what is the designer's: opening a folder of HTML, and writing the site out as files.
        .filter(|node| {
            !state.simple
                || !matches!(node, Node::Item(i) if matches!(i.command.id.as_str(), FILE_OPEN_FOLDER | FILE_OPEN_NOTES_FOLDER | FILE_EXPORT | FILE_EXPORT_OUTLINE))
        })
        .collect(),
    )
    .role(MenuRole::File);
    let edit = Menu::new(
        tr("Edit"),
        vec![
            item(EDIT_UNDO, tr("Undo")),
            item(EDIT_REDO, tr("Redo")),
            Node::Separator,
            item(ELEMENT_DELETE, tr("Delete")),
            item(ELEMENT_DUPLICATE, tr("Duplicate")),
            item(ELEMENT_MOVE_UP, tr("Move Up")),
            item(ELEMENT_MOVE_DOWN, tr("Move Down")),
            item(ELEMENT_MOVE_OUT, tr("Move Out")),
            item(ELEMENT_MOVE_IN, tr("Move In")),
            Node::Separator,
            item(EDIT_PASTE_TEXT, tr("Paste as Text")),
            item(EDIT_PASTE_MARKDOWN, tr("Paste as Markdown")),
            Node::Separator,
            item(EDIT_LAY_OUT, tr("Lay out drawing…")),
            Node::Separator,
            Node::Item(Item::new(EDIT_PREFERENCES, tr("Preferences…")).role(ItemRole::Settings)),
        ]
        .into_iter()
        // Simple mode has no layer tree, so no element commands, and no drawings to lay out.
        .filter(|node| {
            !state.simple
                || !matches!(node, Node::Item(i) if matches!(
                    i.command.id.as_str(),
                    ELEMENT_DELETE
                        | ELEMENT_DUPLICATE
                        | ELEMENT_MOVE_UP
                        | ELEMENT_MOVE_DOWN
                        | ELEMENT_MOVE_OUT
                        | ELEMENT_MOVE_IN
                        | EDIT_LAY_OUT
                        | EDIT_PASTE_TEXT
                        | EDIT_PASTE_MARKDOWN
                ))
        })
        .collect(),
    )
    .role(MenuRole::Edit);
    // The items are grouped so the menu fits the window; each keeps its number in `tags::all`, which is its command.
    let entries = tags::all("");
    let mut inserts: Vec<Node> = vec![item(INSERT_SEARCH, tr("Insert…")), Node::Separator];
    for group in 0..5 {
        let items: Vec<Node> = entries
            .iter()
            .enumerate()
            .filter(|(_, (_, tag))| tags::group(tag) == group)
            .map(|(index, (label, _))| Node::Item(Item::new(CommandRef::new(format!("{INSERT}{index}")), *label)))
            .collect();
        inserts.push(Node::submenu(tags::group_name(group), items));
    }
    inserts.push(Node::submenu(
        tr("Parts"),
        vec![
            item(INSERT_WIDGET, tr("Widget…")),
            item(INSERT_BOX, tr("Drawn box…")),
            item(INSERT_ISLAND, tr("Code island…")),
            item(INSERT_OUTLINE, tr("Outline from OPML…")),
        ],
    ));
    let insert = Menu::new(tr("Insert"), inserts);
    let site = Menu::new(
        tr("Site"),
        vec![
            item(SITE_ADD_PAGE, tr("Add page…")),
            item(SITE_RENAME_PAGE, tr("Rename page…")),
            item(SITE_REMOVE_PAGE, tr("Remove page")),
            item(SITE_MOVE_PAGE_UP, tr("Move page up")),
            item(SITE_MOVE_PAGE_DOWN, tr("Move page down")),
            Node::Separator,
            item(SITE_SETTINGS, tr("Site settings…")),
            Node::Separator,
            item(SITE_HAND_OVER, tr("Hand over…")),
            item(SITE_TAKE_BACK, tr("Take back the design")),
        ],
    );
    let view = Menu::new(
        tr("View"),
        vec![
            item(VIEW_CODE, tr("Code")),
            item(VIEW_PROBLEMS, tr("Problems")),
            item(VIEW_NOTES, tr("Notes")),
            item(VIEW_PUBLISH, tr("Publish")),
            item(VIEW_FILES, tr("Files")),
            item(VIEW_BACKEND, tr("Backend")),
            item(VIEW_SIMPLE, tr("Simple mode")),
            #[cfg(feature = "live-edit")]
            Node::Separator,
            #[cfg(feature = "live-edit")]
            item(VIEW_EDIT_IN_BROWSER, tr("Edit in browser")),
            Node::Separator,
            item(VIEW_NEXT_AREA, tr("Next Area")),
            item(VIEW_PREVIOUS_AREA, tr("Previous Area")),
            Node::Separator,
            item(VIEW_LEFT_LARGER, tr("Left Area Larger")),
            item(VIEW_LEFT_SMALLER, tr("Left Area Smaller")),
            item(VIEW_RIGHT_LARGER, tr("Right Area Larger")),
            item(VIEW_RIGHT_SMALLER, tr("Right Area Smaller")),
            item(VIEW_BOTTOM_LARGER, tr("Bottom Area Larger")),
            item(VIEW_BOTTOM_SMALLER, tr("Bottom Area Smaller")),
        ],
    )
    .role(MenuRole::View);
    let view = if state.simple {
        // Code and Problems are not in simple mode, so the items that show them are not either.
        let mut view = view;
        view.children.retain(|n| !matches!(n, Node::Item(i) if matches!(i.command.id.as_str(), VIEW_CODE | VIEW_PROBLEMS)));
        view
    } else {
        view
    };
    let help = Menu::new(
        tr("Help"),
        vec![
            item(HELP_TOUR, tr("Take the tour")),
            item(HELP_TOUR_SKIP, tr("Skip the tour")),
            Node::Separator,
            Node::Item(Item::new(HELP_ABOUT, tr("About WebCraft")).role(ItemRole::About)),
        ],
    )
    .role(MenuRole::Help);
    // The designer's menus are left out of simple mode.
    let menus = if state.simple { vec![file, edit, view, help] } else { vec![file, edit, insert, site, view, help] };
    let mut bar = Tracked::new(MenuBar::new(menus));
    craft_menu::apply_keymap(&mut bar, keymap);
    craft_menu::apply_state(&mut bar, |command| item_state(state, command.id.as_str()));
    bar
}

/// What the menus and the runtime show for the command `id`: whether it can run and whether it is checked.
fn item_state(state: &MenuState, id: &str) -> craft_menu::ItemState {
    let mut s = craft_menu::ItemState::default();
    match id {
        EDIT_UNDO => s.enabled = state.can_undo,
        EDIT_REDO => s.enabled = state.can_redo,
        ELEMENT_DELETE | ELEMENT_DUPLICATE | ELEMENT_MOVE_UP | ELEMENT_MOVE_DOWN | ELEMENT_MOVE_OUT | ELEMENT_MOVE_IN => {
            s.enabled = state.has_selection && state.fits.element_ok(id);
        }
        INSERT_BOX => s.enabled = state.can_draw,
        INSERT_ISLAND => s.enabled = state.fits.island_ok(),
        INSERT_OUTLINE => s.enabled = tags::index_of(|t| matches!(t, webcraft_model::Tag::Ul)).is_some_and(|i| state.fits.insert_ok(i)),
        FILE_EXPORT_OUTLINE => s.enabled = state.list_selected,
        INSERT_WIDGET | INSERT_SEARCH => s.enabled = true,
        EDIT_PASTE_TEXT => s.enabled = tags::index_of(|t| matches!(t, webcraft_model::Tag::P)).is_some_and(|i| state.fits.insert_ok(i)),
        EDIT_PASTE_MARKDOWN => {
            s.enabled = tags::index_of(|t| matches!(t, webcraft_model::Tag::Markdown { .. })).is_some_and(|i| state.fits.insert_ok(i));
        }
        _ if id.starts_with(INSERT) => {
            s.enabled = id.strip_prefix(INSERT).and_then(|n| n.parse::<usize>().ok()).is_some_and(|index| state.fits.insert_ok(index));
        }
        EDIT_LAY_OUT => s.enabled = state.free_selected,
        SITE_REMOVE_PAGE => s.enabled = state.pages > 1,
        SITE_MOVE_PAGE_UP => s.enabled = state.page > 0,
        SITE_MOVE_PAGE_DOWN => s.enabled = state.page.saturating_add(1) < state.pages,
        VIEW_CODE => s.checked = Some(state.show_code),
        VIEW_PROBLEMS => s.checked = Some(state.show_problems),
        VIEW_NOTES => s.checked = Some(state.show_notes),
        VIEW_PUBLISH => s.checked = Some(state.show_publish),
        VIEW_FILES => s.checked = Some(state.show_files),
        VIEW_BACKEND => s.checked = Some(state.show_backend),
        VIEW_SIMPLE => s.checked = Some(state.simple),
        VIEW_EDIT_IN_BROWSER => s.checked = Some(state.live_edit),
        SITE_TAKE_BACK => s.enabled = state.handed_over,
        HELP_TOUR_SKIP => s.enabled = state.tour_active,
        _ => {}
    }
    s
}
