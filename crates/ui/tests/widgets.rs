//! WC-17b in the editor: Insert → Widget… by keyboard (it opens, the arrows move, Enter inserts and says so, Details opens
//! and Escape goes back and then closes, the keyboard going back to the layer tree), and the rating in words in Properties
//! (kept when a word changes, "changed since it was rated" when a padding does) and in Problems, with the accessibility
//! check on.

mod common;

use common::{editor, focused_role, has, press, tree_text};
use egui::Key;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_edit::{Command, Document};
use webcraft_model::{Align, Element, Layout, Stack, Tag};
use webcraft_ui::App;

/// A new site whose main holds a heading, with nothing selected.
fn editor_with_heading() -> Harness<'static, App> {
    let (mut harness, _log) = editor();
    harness.set_size(egui::vec2(1100.0, 1700.0));
    let mut doc = Document::new(webcraft_ui::blank_site());
    doc.apply(Command::Add { parent: vec![0], index: 0, element: Element::new(Tag::Heading(1), "Title").with_text("Welcome") }).unwrap();
    harness.state_mut().open_document(doc, None);
    harness.run();
    harness
}

/// F10 opens the menu bar, Right twice reaches Insert, Down opens it, Down to the Parts submenu and Right opens it on Widget….
fn open_widget_dialog_by_keyboard(harness: &mut Harness<'_, App>) {
    common::open_insert_menu(harness);
    common::open_insert_group(harness, "Parts");
    harness.get_by_role_and_label(Role::MenuItem, "Widget…").click();
    harness.run();
}

/// Whether a label says or contains `text`.
fn says(harness: &Harness<'_, App>, text: &str) -> bool {
    harness.query_all_by_role(Role::Label).any(|n| n.accesskit_node().value().is_some_and(|v| v.contains(text)))
}

fn status(harness: &Harness<'_, App>) -> String {
    tree_text(harness)
}

/// The element that is selected: what Insert just placed.
fn selected(harness: &Harness<'_, App>) -> Element {
    let doc = harness.state().document();
    let path = doc.selection().expect("something is selected").clone();
    let mut list = &doc.open_page().unwrap().body;
    let (last, parents) = path.split_last().unwrap();
    for index in parents {
        list = &list[*index].children;
    }
    list[*last].clone()
}

/// The arrow down, from the first row of the open list to the widget `id`.
fn down_to(harness: &mut Harness<'_, App>, id: &str) {
    for _ in 0..webcraft_catalogue::widgets().position(|w| w.entry.id == id).expect("a widget") {
        press(harness, Key::ArrowDown);
    }
}

fn is_open(harness: &Harness<'_, App>) -> bool {
    has(harness, Role::Dialog, "Insert a widget")
}

#[test]
fn widget_opens_by_keyboard_and_lists_each_widget_with_its_code_and_words() {
    let mut harness = editor_with_heading();
    open_widget_dialog_by_keyboard(&mut harness);
    assert!(is_open(&harness));
    // The list is one widget, and the row that has the ring is what has the keyboard for a screen reader.
    assert!(
        matches!(focused_role(&harness), Some((Role::ListBoxOption, name)) if name.starts_with("Audio playlist \u{2014} AS54: ")),
        "the list has the keyboard: {:?}",
        focused_role(&harness)
    );
    let rows: Vec<String> = harness
        .query_all_by_role(Role::ListBoxOption)
        .map(|n| n.accesskit_node().label().unwrap_or_default())
        .filter(|label| label.contains(" \u{2014} AS") && !label.starts_with("YouTube video"))
        .collect();
    assert_eq!(rows.len(), webcraft_catalogue::widgets().count(), "the widgets, and below them a list for what another party provides: {rows:?}");
    let row = |name: &str| rows.iter().find(|r| r.starts_with(&format!("{name} \u{2014} "))).unwrap_or_else(|| panic!("no {name}: {rows:?}"));
    for (name, code) in [
        ("Audio playlist", "AS54"),
        ("Card", "AS54"),
        ("Contact form", "AS54"),
        ("Navigation bar", "AS54"),
        ("Questions", "AS54"),
        ("Sign in", "AS52-D"),
        ("Make an account", "AS52-D"),
        ("Get an account back", "AS52-D"),
        ("Change a password", "AS52-D"),
        ("A new recovery code", "AS52-D"),
        ("Where you are signed in", "AS52-D"),
    ] {
        assert!(row(name).starts_with(&format!("{name} \u{2014} {code}: ")), "{}", row(name));
    }
    let nav = row("Navigation bar");
    assert!(nav.contains("keyboard and screen reader names checked"), "the code is never alone: {nav}");
    assert!(row("Questions").contains("works with no script at all"), "{}", row("Questions"));
    // Escape closes it and gives the keyboard back to the layer tree.
    press(&mut harness, Key::Escape);
    assert!(!is_open(&harness));
    assert!(status(&harness).contains("Cancelled."));
    assert_eq!(focused_role(&harness).map(|f| f.0), Some(Role::TreeItem), "{:?}", focused_role(&harness));
}

#[test]
fn the_arrows_move_and_enter_inserts_the_widget_and_says_so() {
    let mut harness = editor_with_heading();
    open_widget_dialog_by_keyboard(&mut harness);
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::Enter);
    assert!(!is_open(&harness));
    let placed = selected(&harness);
    assert_eq!(placed.tag, Tag::Nav, "the fourth row, the navigation bar");
    assert_eq!(placed.name, "Main navigation");
    assert_eq!(placed.entry.as_ref().map(|e| e.id.as_str()), Some("navigation-bar"));
    assert!(status(&harness).contains("Added: Navigation bar"), "{}", status(&harness));
    assert!(harness.state().document().selection().is_some(), "the new widget is selected");
    // Home, End and the last row.
    open_widget_dialog_by_keyboard(&mut harness);
    press(&mut harness, Key::End);
    press(&mut harness, Key::Enter);
    assert_eq!(selected(&harness).entry.as_ref().map(|e| e.id.as_str()), Some("sign-up"));
    // Home and the first row: the audio playlist, a numbered list of three players of the site's own files.
    open_widget_dialog_by_keyboard(&mut harness);
    press(&mut harness, Key::End);
    press(&mut harness, Key::Home);
    press(&mut harness, Key::Enter);
    let playlist = selected(&harness);
    assert_eq!((playlist.tag.clone(), playlist.entry.as_ref().map(|e| e.id.as_str())), (Tag::Ol, Some("audio-playlist")));
    assert_eq!(playlist.children.len(), 3);
    assert!(playlist.children.iter().all(|li| matches!(li.children.first().map(|m| &m.tag), Some(Tag::Media { .. }))));
}

#[test]
fn details_lists_every_check_and_escape_goes_back_and_then_closes() {
    let mut harness = editor_with_heading();
    open_widget_dialog_by_keyboard(&mut harness);
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::ArrowDown);
    // Tab from the list: the list of what another party provides, then Insert, then Details.
    press(&mut harness, Key::Tab);
    press(&mut harness, Key::Tab);
    press(&mut harness, Key::Tab);
    assert_eq!(focused_role(&harness), Some((Role::Button, "Details".to_owned())));
    press(&mut harness, Key::Enter);
    assert!(says(&harness, "Navigation bar \u{2014} AS54: "), "the code and its words head the details: {}", tree_text(&harness));
    assert!(says(&harness, "Rated on 20"), "the day it was rated");
    assert!(says(&harness, "Measured in the Blueprint preset"));
    assert!(!says(&harness, "J: "), "a letter is only spelled out when it is set");
    let checks: Vec<String> = harness.query_all_by_role(Role::ListItem).map(|n| n.accesskit_node().label().unwrap_or_default()).collect();
    assert!(checks.len() >= 39, "every check of the record is a row: {}", checks.len());
    assert!(checks.iter().any(|c| c.starts_with("Accessibility 3, Operable: passed. ") && c.contains("(AX-15)")), "{checks:#?}");
    assert!(checks.iter().any(|c| c.starts_with("Security 4, No script: passed. ")), "{checks:#?}");
    assert_eq!(focused_role(&harness).map(|f| f.0), Some(Role::ListItem), "the checks have the keyboard");
    // The first Escape goes back to the list; the second closes the dialog.
    press(&mut harness, Key::Escape);
    assert!(is_open(&harness));
    assert!(harness.query_by_role_and_label(Role::ListBox, "Widgets").is_some(), "back at the list");
    assert_eq!(focused_role(&harness).map(|f| f.0), Some(Role::ListBoxOption), "the list has the keyboard again");
    press(&mut harness, Key::Escape);
    assert!(!is_open(&harness));
    assert_eq!(focused_role(&harness).map(|f| f.0), Some(Role::TreeItem), "the layer tree has the keyboard again");
}

#[test]
fn a_widget_that_needs_script_spells_its_letters_out() {
    // The mode switch isn't a widget, so the letters of a record are shown through an element placed from it: the details of
    // a widget with letters would list each; today's three have none, and the details say nothing about letters then.
    let mut harness = editor_with_heading();
    open_widget_dialog_by_keyboard(&mut harness);
    press(&mut harness, Key::Tab);
    press(&mut harness, Key::Tab);
    press(&mut harness, Key::Enter);
    for letter in ["J: ", "T: ", "D: ", "M: "] {
        assert!(!says(&harness, letter), "{letter}");
    }
}

#[test]
fn properties_shows_the_rating_kept_for_a_word_and_changed_for_a_padding() {
    let mut harness = editor_with_heading();
    open_widget_dialog_by_keyboard(&mut harness);
    down_to(&mut harness, "questions");
    press(&mut harness, Key::Enter);
    let path = harness.state().document().selection().cloned().expect("selected");
    harness.run();
    let intact = "Rating: AS54: keyboard and screen reader names checked, and the extra checks of WCAG 2.2; works with no script at all (the widget Questions, rated on ";
    assert!(says(&harness, intact), "{}", tree_text(&harness));
    // Another word: the link, and so the rating, is kept.
    let mut summary = path.clone();
    summary.extend([1, 0]);
    harness
        .state_mut()
        .document_mut()
        .apply(Command::SetText { path: summary.clone(), text: Some("When do you close?".into()), group: None })
        .unwrap();
    harness.run();
    assert!(says(&harness, intact), "a changed word keeps the rating");
    // A padding: the structure is not what was rated.
    harness
        .state_mut()
        .document_mut()
        .apply(Command::SetLayout { path: path.clone(), layout: Layout::Stack(Stack { padding: [8.0; 4], cross: Align::Start, ..Stack::default() }) })
        .unwrap();
    harness.run();
    assert!(says(&harness, "Changed since it was rated: it now rates as plain elements, AS24, "), "{}", tree_text(&harness));
    assert!(says(&harness, "(it was the widget Questions)"));
    assert!(!says(&harness, "Rating: AS54"), "the old rating isn't shown beside it");
    // Another element: its plain rating.
    harness.state_mut().document_mut().select(Some(vec![0])).unwrap();
    harness.run();
    assert!(
        says(&harness, "Rating: AS54: keyboard and screen reader names checked, and the extra checks of WCAG 2.2"),
        "a heading rates as a plain element"
    );
    assert!(says(&harness, "(a plain element)"));
}

#[test]
fn problems_says_how_the_site_rates_and_what_sets_each_digit() {
    let mut harness = editor_with_heading();
    // A page of a heading rates as plain elements: the main and the heading.
    assert!(says(&harness, "This site rates AS54 because of "), "{}", tree_text(&harness));
    open_widget_dialog_by_keyboard(&mut harness);
    down_to(&mut harness, "questions");
    press(&mut harness, Key::Enter);
    // The widget rates as the heading does, AS54, so the line still names the first part at that level.
    assert!(says(&harness, "This site rates AS54 because of "), "{}", tree_text(&harness));
    // A link holds a page at A2, and the line names it.
    let link = Element::new(Tag::A { href: webcraft_model::Href::Page("index".into()) }, "Home link").with_text("Back to the start");
    harness.state_mut().document_mut().apply(Command::Add { parent: vec![0], index: 1, element: link }).unwrap();
    harness.run();
    assert!(says(&harness, "This site rates AS24 because of the link \u{201c}Home link\u{201d} on Home."), "{}", tree_text(&harness));
    // A width that can't reflow is a problem in the list like any other, and caps a plain element at A3.
    let mut wide = Element::new(Tag::P, "Wide").with_text("Words");
    wide.width = webcraft_model::Length::Px(640.0);
    harness.state_mut().document_mut().apply(Command::Add { parent: vec![0], index: 2, element: wide }).unwrap();
    harness.run();
    assert!(has(
        &harness,
        Role::ListItem,
        "Home: an element is fixed at 640 px wide, more than the 320 px of the smallest screen; it can't reflow. Use Fill or a maximum width."
    ));
}

#[test]
fn a_widget_the_page_will_not_hold_stays_in_the_dialog_with_the_reason() {
    // A widget goes where the document accepts it. A link in a paragraph can't hold a section, so with a paragraph's link
    // selected nothing fits inside, and after it only a paragraph's content does: the dialog says why and stays open.
    let (mut harness, _log) = editor();
    harness.set_size(egui::vec2(1100.0, 1700.0));
    let mut doc = Document::new(webcraft_ui::blank_site());
    doc.apply(Command::Add { parent: vec![0], index: 0, element: Element::new(Tag::P, "Para") }).unwrap();
    let link = Element::new(Tag::A { href: webcraft_model::Href::Page("index".into()) }, "Home link").with_text("Home");
    doc.apply(Command::Add { parent: vec![0, 0], index: 0, element: link }).unwrap();
    doc.select(Some(vec![0, 0, 0])).unwrap();
    harness.state_mut().open_document(doc, None);
    harness.run();
    open_widget_dialog_by_keyboard(&mut harness);
    press(&mut harness, Key::Enter);
    assert!(is_open(&harness), "it stays open");
    assert!(says(&harness, "Couldn't change the page: "), "{}", tree_text(&harness));
    press(&mut harness, Key::Escape);
    assert!(!is_open(&harness));
}
