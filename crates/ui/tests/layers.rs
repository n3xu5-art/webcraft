//! The layer tree: its nodes, its keys, and the commands that act on the selected element.

mod common;

use common::slice::slice_site;
use common::{editor, focused_role, press, press_with};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_edit::{Command, Document};
use webcraft_model::{Alt, Element, Tag};
use webcraft_ui::App;

/// An editor on the slice site with the keyboard in the layer tree and nothing selected.
fn tree() -> Harness<'static, App> {
    let (mut harness, _log) = editor();
    harness.state_mut().open_document(Document::new(slice_site()), None);
    harness.run();
    press(&mut harness, Key::F6);
    press(&mut harness, Key::F6);
    press(&mut harness, Key::Tab);
    assert_eq!(focused_role(&harness), Some((Role::Tree, "Layer tree".to_owned())), "Tab from the Layers heading enters the tree");
    harness
}

/// What the tree shows: each row's name, level, expanded state and selected state.
fn rows(harness: &Harness<'_, App>) -> Vec<(String, usize, Option<bool>, Option<bool>)> {
    harness
        .root()
        .children_recursive()
        .filter(|n| n.accesskit_node().role() == Role::TreeItem)
        .map(|n| {
            let node = n.accesskit_node();
            let data = node.data();
            (node.label().unwrap_or_default(), data.level().unwrap_or(0), data.is_expanded(), data.is_selected())
        })
        .collect()
}

fn names(harness: &Harness<'_, App>) -> Vec<String> {
    rows(harness).into_iter().map(|r| r.0).collect()
}

fn selection(harness: &Harness<'_, App>) -> Option<Vec<usize>> {
    harness.state().document().selection().cloned()
}

fn select(harness: &mut Harness<'_, App>, path: &[usize]) {
    harness.state_mut().document_mut().select(Some(path.to_vec())).unwrap();
    harness.run();
}

fn element<'a>(harness: &'a Harness<'_, App>, path: &[usize]) -> &'a Element {
    let (last, parents) = path.split_last().unwrap();
    let mut list = &harness.state().document().open_page().unwrap().body;
    for index in parents {
        list = &list[*index].children;
    }
    &list[*last]
}

/// Opens the menu `menus_in` places to the right of File from the keyboard (F10, Right, Down).
fn open_menu(harness: &mut Harness<'_, App>, menus_in: usize) {
    press(harness, Key::F10);
    for _ in 0..menus_in {
        press(harness, Key::ArrowRight);
    }
    press(harness, Key::ArrowDown);
}

/// Chooses `item` from the menu `menus_in` places to the right of File: opened from the keyboard,
/// the item clicked.
fn choose(harness: &mut Harness<'_, App>, menus_in: usize, item: &str) {
    open_menu(harness, menus_in);
    harness.get_by_role_and_label(Role::MenuItem, item).click();
    harness.run();
}

const EDIT: usize = 1;
const INSERT: usize = 2;

#[test]
fn the_tree_publishes_a_tree_of_tree_items_that_match_the_page() {
    let mut harness = tree();
    let all = rows(&harness);
    assert_eq!(all.len(), 20, "every element of the home page is a row: new pages show everything");
    assert_eq!(all[0], ("header Site header".to_owned(), 1, Some(true), Some(false)));
    assert_eq!(all[1], ("nav".to_owned(), 2, Some(true), Some(false)));
    assert_eq!(all[2], ("ul Menu".to_owned(), 3, Some(true), Some(false)));
    assert_eq!(all[4], ("a Link \"Home\"".to_owned(), 5, None, Some(false)), "a row with no children has no expanded state");
    assert_eq!(all[5].0, "li Item");
    assert!(all.iter().any(|r| r.0 == "h1 Title \"Plain files you own\""));
    assert!(all.iter().any(|r| r.0 == "p Intro \"Draw a page, get HTML & CSS…\""));
    assert!(all.iter().any(|r| r.0 == "section Cards"));
    assert!(all.iter().any(|r| r.0 == "footer"));
    assert!(all.iter().any(|r| r.0 == "img Hero"));
    harness.get_by_role_and_label(Role::Tree, "Layer tree");

    // Positions among siblings: the header is the first of three top-level elements.
    let header = harness.get_by_role_and_label(Role::TreeItem, "header Site header");
    assert_eq!(header.accesskit_node().data().position_in_set(), Some(1));
    assert_eq!(header.accesskit_node().data().size_of_set(), Some(3));
    let footer = harness.get_by_role_and_label(Role::TreeItem, "footer");
    assert_eq!(footer.accesskit_node().data().position_in_set(), Some(3));

    // The selected row is the one the document has, and the tree's active descendant.
    select(&mut harness, &[1, 1]);
    let selected: Vec<String> = rows(&harness).into_iter().filter(|r| r.3 == Some(true)).map(|r| r.0).collect();
    assert_eq!(selected, ["p Intro \"Draw a page, get HTML & CSS…\""]);
    let tree = harness.get_by_role_and_label(Role::Tree, "Layer tree");
    assert!(tree.accesskit_node().data().active_descendant().is_some());
}

#[test]
fn down_and_up_walk_the_visible_rows_and_select_each() {
    let mut harness = tree();
    assert_eq!(selection(&harness), None);
    press(&mut harness, Key::ArrowDown);
    assert_eq!(selection(&harness), Some(vec![0]));
    press(&mut harness, Key::ArrowDown);
    assert_eq!(selection(&harness), Some(vec![0, 0]));
    press(&mut harness, Key::ArrowDown);
    assert_eq!(selection(&harness), Some(vec![0, 0, 0]));
    press(&mut harness, Key::ArrowUp);
    assert_eq!(selection(&harness), Some(vec![0, 0]));
    let selected: Vec<String> = rows(&harness).into_iter().filter(|r| r.3 == Some(true)).map(|r| r.0).collect();
    assert_eq!(selected, ["nav"], "the row that is selected is the one the document selected");
    press(&mut harness, Key::ArrowUp);
    press(&mut harness, Key::ArrowUp);
    assert_eq!(selection(&harness), Some(vec![0]), "Up stops at the first row");
}

#[test]
fn left_and_right_close_open_and_climb_the_tree() {
    let mut harness = tree();
    select(&mut harness, &[0, 0, 0]);
    let before = names(&harness).len();

    press(&mut harness, Key::ArrowLeft);
    assert_eq!(names(&harness).len(), before - 4, "closing the list hides its two items and their links");
    assert_eq!(selection(&harness), Some(vec![0, 0, 0]), "the closed row stays selected");
    assert_eq!(rows(&harness)[2], ("ul Menu".to_owned(), 3, Some(false), Some(true)));

    press(&mut harness, Key::ArrowLeft);
    assert_eq!(selection(&harness), Some(vec![0, 0]), "Left on a closed row goes to its parent");

    press(&mut harness, Key::ArrowLeft);
    assert_eq!(rows(&harness)[1].2, Some(false), "Left on an open row closes it");
    assert_eq!(names(&harness).len(), before - 5);

    press(&mut harness, Key::ArrowRight);
    assert_eq!(rows(&harness)[1].2, Some(true), "Right on a closed row opens it");
    assert_eq!(selection(&harness), Some(vec![0, 0]), "and stays on it");
    press(&mut harness, Key::ArrowRight);
    assert_eq!(selection(&harness), Some(vec![0, 0, 0]), "Right on an open row goes to its first child");
    press(&mut harness, Key::ArrowRight);
    assert_eq!(rows(&harness)[2].2, Some(true), "the list was closed: Right opened it");
    press(&mut harness, Key::ArrowRight);
    assert_eq!(selection(&harness), Some(vec![0, 0, 0, 0]), "and the next Right went to its first item");
}

#[test]
fn home_and_end_go_to_the_first_and_last_visible_rows() {
    let mut harness = tree();
    press(&mut harness, Key::End);
    assert_eq!(selection(&harness), Some(vec![2, 0]), "the last row is the footer's paragraph");
    press(&mut harness, Key::Home);
    assert_eq!(selection(&harness), Some(vec![0]));
    press(&mut harness, Key::ArrowLeft);
    press(&mut harness, Key::End);
    assert_eq!(selection(&harness), Some(vec![2, 0]));
}

#[test]
fn closing_a_row_takes_the_selection_from_a_row_inside_it() {
    let mut harness = tree();
    select(&mut harness, &[0, 0, 0, 0, 0]);
    // Click the triangle of the header: a click at the left edge of its row.
    let header = harness.get_by_role_and_label(Role::TreeItem, "header Site header");
    let bounds = header.accesskit_node().raw_bounds().unwrap();
    harness.get_by_role_and_label(Role::Tree, "Layer tree");
    let at = egui::pos2(bounds.x0 as f32 + 8.0, ((bounds.y0 + bounds.y1) / 2.0) as f32);
    harness.input_mut().events.push(egui::Event::PointerMoved(at));
    harness.input_mut().events.push(egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    });
    harness.input_mut().events.push(egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    harness.run();
    assert_eq!(rows(&harness)[0].2, Some(false), "the triangle closed the header");
    assert_eq!(selection(&harness), Some(vec![0]), "the header holds the selection now");
    assert_eq!(names(&harness).len(), 14);
}

#[test]
fn delete_removes_the_selected_element_selects_its_parent_and_undo_brings_it_back() {
    let mut harness = tree();
    let before = harness.state().document().site().clone();
    select(&mut harness, &[1, 0]);
    press(&mut harness, Key::Delete);
    assert_ne!(harness.state().document().site(), &before);
    assert_eq!(selection(&harness), Some(vec![1]), "the parent is selected");
    assert_eq!(names(&harness).len(), 19, "the sections below the heading are still open");
    assert!(!names(&harness).iter().any(|n| n.starts_with("h1 ")), "the heading is gone from the tree");
    assert_eq!(harness.state().status(), "Deleted.");

    press_with(&mut harness, Modifiers::CTRL, Key::Z);
    assert_eq!(harness.state().document().site(), &before);
    assert_eq!(selection(&harness), Some(vec![1, 0]), "the element is selected again, and visible");
    assert!(names(&harness).iter().any(|n| n.starts_with("h1 ")));
}

#[test]
fn delete_with_nothing_selected_does_nothing_and_the_menu_item_is_disabled() {
    let mut harness = tree();
    let revision = harness.state().document().revision();
    press(&mut harness, Key::Delete);
    assert_eq!(harness.state().document().revision(), revision);
    assert!(!harness.state().is_edited());

    press(&mut harness, Key::F10);
    press(&mut harness, Key::ArrowRight);
    press(&mut harness, Key::ArrowDown);
    for item in ["Delete", "Duplicate", "Move Up", "Move Down", "Move Out", "Move In"] {
        assert!(harness.get_by_role_and_label(Role::MenuItem, item).accesskit_node().is_disabled(), "{item} is disabled with nothing selected");
    }
    press(&mut harness, Key::Escape);
    press(&mut harness, Key::Escape);

    select(&mut harness, &[0]);
    press(&mut harness, Key::F10);
    press(&mut harness, Key::ArrowRight);
    press(&mut harness, Key::ArrowDown);
    // The header is first and top-level, so it can't move up or out, and nothing before it holds it
    // (WC-10b: the menu offers what the document would accept).
    for item in ["Delete", "Duplicate", "Move Down"] {
        assert!(!harness.get_by_role_and_label(Role::MenuItem, item).accesskit_node().is_disabled(), "{item} is enabled with a selection");
    }
    for item in ["Move Up", "Move Out", "Move In"] {
        assert!(
            harness.get_by_role_and_label(Role::MenuItem, item).accesskit_node().is_disabled(),
            "{item} can't happen to the first top-level element"
        );
    }
}

#[test]
fn the_edit_menu_deletes_and_duplicates() {
    let mut harness = tree();
    select(&mut harness, &[1, 1]);
    choose(&mut harness, EDIT, "Duplicate");
    assert_eq!(harness.state().document().open_page().unwrap().body[1].children.len(), 5);
    assert_eq!(selection(&harness), Some(vec![1, 2]), "the copy is selected");
    choose(&mut harness, EDIT, "Delete");
    assert_eq!(harness.state().document().open_page().unwrap().body[1].children.len(), 4);
}

#[test]
fn alt_arrows_move_the_element_within_out_of_and_into_its_siblings() {
    let mut harness = tree();
    let before = harness.state().document().site().clone();
    select(&mut harness, &[0, 0, 0, 1]);
    assert_eq!(element(&harness, &[0, 0, 0, 1]).children[0].text.as_deref(), Some("About"));

    press_with(&mut harness, Modifiers::ALT, Key::ArrowUp);
    assert_eq!(element(&harness, &[0, 0, 0, 0]).children[0].text.as_deref(), Some("About"), "the second item is the first now");
    assert_eq!(selection(&harness), Some(vec![0, 0, 0, 0]), "and still selected");
    assert_eq!(harness.state().status(), "Moved up.");

    let revision = harness.state().document().revision();
    press_with(&mut harness, Modifiers::ALT, Key::ArrowUp);
    assert_eq!(harness.state().document().revision(), revision, "the first can't go up");
    assert!(harness.state().status().contains("already the first"), "{}", harness.state().status());

    press_with(&mut harness, Modifiers::ALT, Key::ArrowDown);
    assert_eq!(harness.state().document().site(), &before, "down puts it back");
    press_with(&mut harness, Modifiers::ALT, Key::ArrowDown);
    assert!(harness.state().status().contains("already the last"), "{}", harness.state().status());

    // A list item can't go into the item before it: an item holds no item. The status line says why.
    let revision = harness.state().document().revision();
    select(&mut harness, &[0, 0, 0, 1]);
    press_with(&mut harness, Modifiers::ALT, Key::ArrowRight);
    assert_eq!(harness.state().document().revision(), revision, "refused, so nothing changed");
    assert!(
        harness.state().status().contains("can't be inside a list item: a list item goes directly inside a list"),
        "{}",
        harness.state().status()
    );

    // Into the element before it, as its last child, and back out just after it.
    select(&mut harness, &[2]);
    press_with(&mut harness, Modifiers::ALT, Key::ArrowRight);
    assert_eq!(selection(&harness), Some(vec![1, 4]), "the footer is the last child of the main area now");
    assert_eq!(element(&harness, &[1]).children.len(), 5);
    assert_eq!(harness.state().status(), "Moved in.");
    press_with(&mut harness, Modifiers::ALT, Key::ArrowLeft);
    assert_eq!(harness.state().document().site(), &before, "out puts it just after its old parent");
    assert_eq!(selection(&harness), Some(vec![2]));
}

#[test]
fn moves_that_cannot_happen_say_why() {
    let mut harness = tree();
    let revision = harness.state().document().revision();
    select(&mut harness, &[0]);
    press_with(&mut harness, Modifiers::ALT, Key::ArrowLeft);
    assert!(harness.state().status().contains("top level"), "{}", harness.state().status());
    press_with(&mut harness, Modifiers::ALT, Key::ArrowRight);
    assert!(harness.state().status().contains("no element before it"), "{}", harness.state().status());
    // The image can't take the paragraph before it... the element after the image can't go in.
    select(&mut harness, &[1, 3]);
    press_with(&mut harness, Modifiers::ALT, Key::ArrowRight);
    assert!(harness.state().status().contains("image"), "{}", harness.state().status());
    assert_eq!(harness.state().document().revision(), revision);
}

#[test]
fn insert_paragraph_adds_a_p_after_the_selected_heading_and_selects_it() {
    let mut harness = tree();
    select(&mut harness, &[1, 0]);
    choose(&mut harness, INSERT, "Paragraph");
    let new = element(&harness, &[1, 1]);
    assert_eq!(new.tag, Tag::P);
    assert_eq!(new.name, "Paragraph", "named after the menu item");
    assert_eq!(selection(&harness), Some(vec![1, 1]));
    assert_eq!(harness.state().document().open_page().unwrap().body[1].children.len(), 5);
    assert_eq!(element(&harness, &[1, 2]).name, "Intro", "what was after the heading is after the new paragraph");
    assert!(names(&harness).iter().any(|n| n == "p Paragraph"));
}

#[test]
fn insert_with_nothing_selected_goes_at_the_end_of_the_page_and_a_link_points_at_the_page() {
    let mut harness = tree();
    choose(&mut harness, INSERT, "Link");
    let body = &harness.state().document().open_page().unwrap().body;
    assert_eq!(body.len(), 4);
    assert_eq!(body[3].tag, Tag::A { href: webcraft_model::Href::Page("index".into()) });
    assert_eq!(selection(&harness), Some(vec![3]));
}

#[test]
fn the_image_item_asks_for_alt_text_and_cancel_inserts_nothing() {
    let mut harness = tree();
    select(&mut harness, &[1, 0]);
    let before = harness.state().document().site().clone();
    choose(&mut harness, INSERT, "Image");

    harness.get_by_role_and_label(Role::Dialog, "Insert an image");
    let field = harness.get_by_role_and_label(Role::TextInput, "Alt text: what the image shows");
    assert!(field.accesskit_node().is_focused(), "the alt text field has the keyboard when the dialog opens");
    let insert = harness.get_by_role_and_label(Role::Button, "Insert");
    assert!(insert.accesskit_node().is_disabled(), "Insert waits for alt text or Decorative");
    assert!(harness.state().dialog_open());

    press(&mut harness, Key::Escape);
    assert!(!harness.state().dialog_open());
    assert_eq!(harness.state().document().site(), &before, "Cancel inserts nothing");
    // The selected row carries the focus within the tree.
    assert_eq!(focused_role(&harness), Some((Role::TreeItem, "h1 Title \"Plain files you own\"".to_owned())), "the keyboard goes back to the tree");
}

#[test]
fn decorative_and_insert_inserts_a_decorative_image() {
    let mut harness = tree();
    select(&mut harness, &[1, 0]);
    choose(&mut harness, INSERT, "Image");
    harness.get_by_role_and_label(Role::CheckBox, "Decorative").click();
    harness.run();
    let insert = harness.get_by_role_and_label(Role::Button, "Insert");
    assert!(!insert.accesskit_node().is_disabled());
    insert.click();
    harness.run();
    assert!(!harness.state().dialog_open());
    let image = element(&harness, &[1, 1]);
    assert!(matches!(&image.tag, Tag::Img { alt: Alt::Decorative, .. }), "{:?}", image.tag);
    assert_eq!(selection(&harness), Some(vec![1, 1]));
}

#[test]
fn typed_alt_text_and_enter_inserts_an_image_with_that_text() {
    let mut harness = tree();
    choose(&mut harness, INSERT, "Image");
    harness.get_by_role_and_label(Role::TextInput, "Alt text: what the image shows").type_text("A cat on a sofa");
    harness.run();
    assert!(!harness.get_by_role_and_label(Role::Button, "Insert").accesskit_node().is_disabled());
    press(&mut harness, Key::Enter);
    assert!(!harness.state().dialog_open());
    let body = &harness.state().document().open_page().unwrap().body;
    assert!(matches!(&body[3].tag, Tag::Img { alt: Alt::Text(text), .. } if text == "A cat on a sofa"), "{:?}", body[3].tag);
}

#[test]
fn shortcuts_wait_while_the_image_dialog_is_open() {
    let mut harness = tree();
    select(&mut harness, &[1, 0]);
    choose(&mut harness, INSERT, "Image");
    let revision = harness.state().document().revision();
    press(&mut harness, Key::Delete);
    assert_eq!(harness.state().document().revision(), revision);
}

#[test]
fn an_empty_page_says_how_to_add_an_element() {
    let (mut harness, _log) = editor();
    harness.run();
    harness.get_by_role_and_label(Role::TreeItem, "main");
    harness.state_mut().document_mut().apply(Command::Delete { path: vec![0] }).unwrap();
    harness.run();
    assert!(harness.query_by_value("This page is empty. Use Insert to add an element.").is_some());
    assert!(harness.query_by_role(Role::Tree).is_none());
    harness.state_mut().document_mut().apply(Command::Add { parent: vec![], index: 0, element: Element::new(Tag::Main, "") }).unwrap();
    harness.run();
    assert!(harness.query_by_value("This page is empty. Use Insert to add an element.").is_none());
    harness.get_by_role_and_label(Role::TreeItem, "main");
}

#[test]
fn delete_in_another_area_does_not_remove_an_element() {
    let (mut harness, _log) = editor();
    harness.state_mut().open_document(Document::new(slice_site()), None);
    select(&mut harness, &[0]);
    press(&mut harness, Key::F6);
    let revision = harness.state().document().revision();
    press(&mut harness, Key::Delete);
    assert_eq!(harness.state().document().revision(), revision, "the Pages area has the keyboard, not the layer tree");
}

#[test]
fn open_rows_stay_with_their_elements_when_an_earlier_one_goes_or_moves() {
    let mut harness = tree();
    // Delete the heading: the sections after it move up a place and are still open.
    select(&mut harness, &[1, 0]);
    press(&mut harness, Key::Delete);
    assert_eq!(names(&harness).len(), 19);
    // Move the paragraph into the image's place... the section after it stays open too.
    select(&mut harness, &[1, 0]);
    press_with(&mut harness, Modifiers::ALT, Key::ArrowDown);
    assert_eq!(names(&harness).len(), 19, "a move within the siblings keeps every row open");
    // Duplicate the section: the copy is open as the original is.
    select(&mut harness, &[1, 2]);
    press_with(&mut harness, Modifiers::CTRL, Key::D);
    assert_eq!(names(&harness).len(), 19 + 7, "the copy of the section shows its articles");
}

#[test]
fn a_long_text_is_cut_to_whole_words_in_the_row() {
    let mut harness = tree();
    let text = "A rather long paragraph of words that will not fit in a row".to_owned();
    harness.state_mut().document_mut().apply(Command::SetText { path: vec![1, 1], text: Some(text), group: None }).unwrap();
    harness.run();
    assert!(names(&harness).iter().any(|n| n == "p Intro \"A rather long paragraph of…\""), "{:?}", names(&harness));
}

#[test]
fn tab_leaves_the_tree_and_shift_tab_comes_back() {
    let mut harness = tree();
    press(&mut harness, Key::Tab);
    assert_ne!(focused_role(&harness).map(|f| f.0), Some(Role::Tree), "Tab is not trapped by the tree");
    press_with(&mut harness, Modifiers::SHIFT, Key::Tab);
    assert_eq!(focused_role(&harness), Some((Role::Tree, "Layer tree".to_owned())));
}

#[test]
fn the_insert_menu_works_from_the_keyboard() {
    let mut harness = tree();
    select(&mut harness, &[1, 0]);
    open_menu(&mut harness, INSERT);
    // Paragraph is the fourteenth item the keyboard reaches (Main content is disabled: the page has
    // one); the first is lit once the menu opens.
    for _ in 0..13 {
        press(&mut harness, Key::ArrowDown);
    }
    press(&mut harness, Key::Enter);
    assert_eq!(element(&harness, &[1, 1]).tag, Tag::P);
    assert_eq!(selection(&harness), Some(vec![1, 1]));
}

#[test]
fn assistive_technology_can_select_open_and_close_rows() {
    let mut harness = tree();
    // A screen reader's "activate" or voice control's "click": the row is selected.
    harness.get_by_role_and_label(Role::TreeItem, "footer").click_accesskit();
    harness.run();
    assert_eq!(selection(&harness), Some(vec![2]));
    // Collapse and Expand, as a screen reader sends them.
    let header = "header Site header";
    act(&mut harness, header, egui::accesskit::Action::Collapse);
    assert!(!names(&harness).iter().any(|n| n.starts_with("nav")), "the header's children are hidden");
    act(&mut harness, header, egui::accesskit::Action::Expand);
    assert!(names(&harness).iter().any(|n| n.starts_with("nav")), "and shown again");
}

/// Sends an AccessKit action to the tree item labelled `label`, as assistive technology does.
fn act(harness: &mut Harness<'_, App>, label: &str, action: egui::accesskit::Action) {
    let (target_node, target_tree) = harness.get_by_role_and_label(Role::TreeItem, label).accesskit_node().locate();
    harness.event(egui::Event::AccessKitActionRequest(egui::accesskit::ActionRequest { target_node, target_tree, action, data: None }));
    harness.run();
}
