//! The editor's commands: their ids, their default shortcuts and the menus that run them. A
//! command is one function in [`crate::App`] whether a menu, a shortcut or the platform's own menu
//! bar runs it.

use craft_keymap::{Bindable, Binding, CommandRef, Keymap, Platform, Scope, Scopes};
use craft_menu::{Item, ItemRole, Menu, MenuBar, MenuRole, Node};

use crate::tr;

pub const FILE_NEW: &str = "file.new";
pub const FILE_OPEN: &str = "file.open";
pub const FILE_SAVE: &str = "file.save";
pub const FILE_SAVE_AS: &str = "file.save_as";
pub const FILE_EXPORT: &str = "file.export";
pub const EDIT_UNDO: &str = "edit.undo";
pub const EDIT_REDO: &str = "edit.redo";
pub const VIEW_CODE: &str = "view.code";
pub const VIEW_PROBLEMS: &str = "view.problems";
pub const VIEW_NEXT_AREA: &str = "view.next_area";
pub const VIEW_PREVIOUS_AREA: &str = "view.previous_area";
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
    pub can_undo: bool,
    pub can_redo: bool,
    pub show_code: bool,
    pub show_problems: bool,
    /// Full paths of the recent files, most recent first.
    pub recent: &'a [String],
}

/// Every command with its default shortcuts. Cmd is Ctrl off macOS.
pub fn keymap(platform: Platform) -> Keymap {
    let key = |text: &str| Binding::parse(text);
    let mut catalog = Vec::new();
    let mut add = |id: &str, label: &'static str, menu: &'static str, toggle: bool, chords: &[&str]| {
        let mut bindable = Bindable::new(id, label, Scope::app()).with_path(vec![menu.to_owned(), label.to_owned()]);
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
    add(FILE_OPEN, tr("Open…"), tr("File"), false, &["Cmd+O"]);
    add(FILE_SAVE, tr("Save"), tr("File"), false, &["Cmd+S"]);
    add(FILE_SAVE_AS, tr("Save As…"), tr("File"), false, &["Cmd+Shift+S"]);
    add(FILE_EXPORT, tr("Export…"), tr("File"), false, &["Cmd+E"]);
    add(APP_QUIT, tr("Quit"), tr("File"), false, &["Cmd+Q"]);
    add(EDIT_UNDO, tr("Undo"), tr("Edit"), false, &["Cmd+Z"]);
    // Ctrl+Y is the other redo off macOS.
    if platform.is_mac() {
        add(EDIT_REDO, tr("Redo"), tr("Edit"), false, &["Cmd+Shift+Z"]);
    } else {
        add(EDIT_REDO, tr("Redo"), tr("Edit"), false, &["Cmd+Shift+Z", "Cmd+Y"]);
    }
    add(VIEW_CODE, tr("Code"), tr("View"), true, &["Cmd+Shift+K"]);
    add(VIEW_PROBLEMS, tr("Problems"), tr("View"), true, &["Cmd+Shift+M"]);
    add(VIEW_NEXT_AREA, tr("Next Area"), tr("View"), false, &["F6"]);
    add(VIEW_PREVIOUS_AREA, tr("Previous Area"), tr("View"), false, &["Shift+F6"]);
    add(HELP_ABOUT, tr("About WebCraft"), tr("Help"), false, &[]);
    Keymap::new(catalog, Scopes::new(), platform)
}

fn item(id: &str, label: &'static str) -> Node {
    Node::Item(Item::new(id, label))
}

/// The menus, before the platform lays them out: File, Edit, View and Help, with the states in
/// `state` applied and the shortcuts of `keymap`.
pub fn menu_bar(keymap: &Keymap, state: &MenuState) -> MenuBar {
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
            item(FILE_OPEN, tr("Open…")),
            Node::submenu(tr("Open Recent"), recent),
            Node::Separator,
            item(FILE_SAVE, tr("Save")),
            item(FILE_SAVE_AS, tr("Save As…")),
            Node::Separator,
            item(FILE_EXPORT, tr("Export…")),
            Node::Item(Item::new(APP_QUIT, tr("Quit")).role(ItemRole::Quit)),
        ],
    )
    .role(MenuRole::File);
    let edit = Menu::new(tr("Edit"), vec![item(EDIT_UNDO, tr("Undo")), item(EDIT_REDO, tr("Redo"))]).role(MenuRole::Edit);
    let view = Menu::new(
        tr("View"),
        vec![
            item(VIEW_CODE, tr("Code")),
            item(VIEW_PROBLEMS, tr("Problems")),
            Node::Separator,
            item(VIEW_NEXT_AREA, tr("Next Area")),
            item(VIEW_PREVIOUS_AREA, tr("Previous Area")),
        ],
    )
    .role(MenuRole::View);
    let help = Menu::new(tr("Help"), vec![Node::Item(Item::new(HELP_ABOUT, tr("About WebCraft")).role(ItemRole::About))]).role(MenuRole::Help);
    let mut bar = MenuBar { menus: vec![file, edit, view, help], documents: Vec::new() };
    craft_menu::apply_keymap(&mut bar, keymap);
    craft_menu::apply_state(&mut bar, |command| {
        let mut s = craft_menu::ItemState::default();
        match command.id.as_str() {
            EDIT_UNDO => s.enabled = state.can_undo,
            EDIT_REDO => s.enabled = state.can_redo,
            VIEW_CODE => s.checked = Some(state.show_code),
            VIEW_PROBLEMS => s.checked = Some(state.show_problems),
            _ => {}
        }
        s
    });
    bar
}
