//! Drawing and Lay out in the editor: making an element a drawing, drawing, moving and resizing
//! boxes by the pointer, the keys and the fields, and the Lay out dialog. Every test runs with
//! the accessibility check on and drives the editor as a person would, on the slice site or on a
//! small drawing made from it.

mod common;

use common::slice::slice_site;
use common::{editor, focused_role, press, press_with};
use egui::accesskit::Role;
use egui::{Key, Modifiers, Pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_edit::{Command, Document};
use webcraft_model::{Element, Layout, Length, Page, Rect, Tag};
use webcraft_ui::App;

const AREA: [usize; 2] = [0, 0];

fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect { x, y, w, h }
}

/// A page with a `main` holding one div, "Area", 400 px wide, drawn: a box at each rectangle, each
/// with some text so that it has a size when it is laid out. The drawing is selected.
fn drawing_document(rects: &[Rect]) -> Document {
    let mut site = slice_site();
    let mut area = Element::new(Tag::Div, "Area");
    area.width = Length::Px(400.0);
    site.pages = vec![Page {
        slug: "index".into(),
        title: "Home".into(),
        body: vec![Element::new(Tag::Main, "Content").with_children(vec![area])],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    }];
    let mut doc = Document::new(site);
    doc.apply(Command::Unlayout { path: AREA.to_vec(), rects: Vec::new() }).unwrap();
    for (index, r) in rects.iter().enumerate() {
        doc.apply(Command::Draw { parent: AREA.to_vec(), rect: r.clone() }).unwrap();
        let mut path = AREA.to_vec();
        path.push(index);
        doc.apply(Command::SetText { path, text: Some(format!("Text {}", index + 1)), group: None }).unwrap();
    }
    doc.select(Some(AREA.to_vec())).unwrap();
    doc
}

/// An editor on `doc`, wide enough to show the page at 600 px, tall enough to show the whole form.
fn open(doc: Document) -> Harness<'static, App> {
    let (mut harness, _log) = editor();
    harness.set_size(egui::vec2(1500.0, 1700.0));
    harness.state_mut().open_document(doc, None);
    harness.state_mut().set_canvas_width("600");
    harness.run();
    harness
}

fn drawing(rects: &[Rect]) -> Harness<'static, App> {
    open(drawing_document(rects))
}

/// Three boxes in a row, 20 px apart, in the 400 px drawing.
fn row() -> Harness<'static, App> {
    let mut doc = drawing_document(&[rect(20.0, 20.0, 80.0, 24.0), rect(120.0, 20.0, 80.0, 24.0), rect(220.0, 20.0, 80.0, 24.0)]);
    // 64 px high: 20 px above and below the boxes is padding, as it is on the sides.
    doc.apply(Command::SetHeight { path: AREA.to_vec(), length: Length::Px(64.0) }).unwrap();
    open(doc)
}

fn doc<'a>(harness: &'a Harness<'_, App>) -> &'a Document {
    harness.state().document()
}

fn area(harness: &Harness<'_, App>) -> Element {
    doc(harness).site().pages[0].body[0].children[0].clone()
}

fn drawn(harness: &Harness<'_, App>) -> Vec<Option<Rect>> {
    area(harness).children.iter().map(|c| c.drawn.clone()).collect()
}

fn select(harness: &mut Harness<'_, App>, path: &[usize]) {
    harness.state_mut().document_mut().select(Some(path.to_vec())).unwrap();
    harness.run();
}

fn selection(harness: &Harness<'_, App>) -> Option<Vec<usize>> {
    doc(harness).selection().cloned()
}

fn scale(harness: &Harness<'_, App>) -> f32 {
    harness.get_by_role_and_label(Role::Group, "Page at 600 px").rect().width() / 600.0
}

/// Where a point of the drawing is on the screen, given in CSS px from its top-left corner.
fn on_screen(harness: &Harness<'_, App>, x: f32, y: f32) -> Pos2 {
    let origin = harness.get_by_role_and_label(Role::GenericContainer, "Area").rect().min;
    let scale = scale(harness);
    origin + egui::vec2(x * scale, y * scale)
}

/// A drag with the pointer down from `from` to `to`, in steps.
fn drag(harness: &mut Harness<'_, App>, from: Pos2, to: Pos2) {
    harness.hover_at(from);
    harness.run();
    harness.drag_at(from);
    harness.run();
    for step in 1..=6 {
        harness.hover_at(from + (to - from) * (step as f32 / 6.0));
        harness.run();
    }
    harness.drop_at(to);
    harness.run();
}

fn undo(harness: &mut Harness<'_, App>) {
    press_with(harness, Modifiers::CTRL, Key::Z);
}

fn focus_page(harness: &mut Harness<'_, App>) {
    harness.get_by_role_and_label(Role::Group, "Page at 600 px").focus();
    harness.run();
}

fn dialog_says(harness: &Harness<'_, App>, text: &str) -> bool {
    harness.query_all_by_label_contains(text).next().is_some()
}

fn replace_text(harness: &mut Harness<'_, App>, role: Role, label: &str, text: &str) {
    harness.get_by_role_and_label(role, label).focus();
    harness.run();
    harness.get_by_role_and_label(role, label).set_text_value_accesskit(text);
    harness.run();
}

/// Chooses Insert → Box… from the menu bar, opened from the keyboard.
fn insert_box(harness: &mut Harness<'_, App>) {
    common::open_insert_menu(harness);
    common::open_insert_group(harness, "Parts");
    harness.get_by_role_and_label(Role::MenuItem, "Drawn box…").click();
    harness.run();
}

// ---------------------------------------------------------------------------------------------
// Making a drawing, seeing it, drawing in it

#[test]
fn choosing_drawn_gives_each_child_a_rectangle_equal_to_its_box_and_the_canvas_does_not_move() {
    let (mut harness, _log) = editor();
    harness.set_size(egui::vec2(1500.0, 1700.0));
    harness.state_mut().open_document(Document::new(slice_site()), None);
    harness.state_mut().document_mut().set_page(1).unwrap();
    harness.state_mut().document_mut().select(Some(vec![1])).unwrap();
    harness.run();
    let bounds = |harness: &Harness<'_, App>| (harness.get_by_role(Role::Main).rect(), harness.get_by_role_and_label(Role::Heading, "About").rect());
    let (main_before, h1_before) = bounds(&harness);
    let scale = harness.get_by_role_and_label(Role::Group, "Page at 375 px").rect().width() / 375.0;

    harness.get_by_role_and_label(Role::RadioGroup, "Arrange children").get_by_role_and_label(Role::RadioButton, "Drawn (not laid out)").click();
    harness.run();

    let main = &doc(&harness).site().pages[1].body[1];
    assert_eq!(main.layout, Layout::Free);
    assert_eq!(main.children.len(), 2);
    let h1 = main.children[0].drawn.clone().expect("the heading is drawn");
    let expected = (
        (h1_before.min.x - main_before.min.x) / scale,
        (h1_before.min.y - main_before.min.y) / scale,
        h1_before.width() / scale,
        h1_before.height() / scale,
    );
    for (got, want) in [(h1.x, expected.0), (h1.y, expected.1), (h1.w, expected.2), (h1.h, expected.3)] {
        assert!((got as f32 - want).abs() < 0.05, "the heading's rectangle {h1:?} is its box {expected:?}");
    }
    assert!(main.children[1].drawn.is_some(), "so is the image, which has no node of its own");
    let (main_after, h1_after) = bounds(&harness);
    assert!((h1_after.min - h1_before.min).length() < 0.2, "the heading did not move: {h1_before:?} {h1_after:?}");
    assert!((h1_after.size() - h1_before.size()).length() < 0.2);
    assert!((main_after.min - main_before.min).length() < 0.2);
    assert_eq!(harness.state().status(), "Made a drawing. Its boxes stay where they are.");

    undo(&mut harness);
    assert_eq!(doc(&harness).site().pages[1].body[1].layout, Layout::Flow, "one Undo takes the whole change back");
}

#[test]
fn a_drawing_is_offered_only_under_all_widths() {
    let mut harness = open(Document::new(slice_site()));
    harness.state_mut().document_mut().select(Some(vec![1])).unwrap();
    harness.state_mut().set_canvas_width("800");
    harness.run();
    let group = harness.get_by_role_and_label(Role::RadioGroup, "Arrange children");
    assert!(group.query_by_role_and_label(Role::RadioButton, "Drawn (not laid out)").is_none(), "at 800 px edits go to a breakpoint");
    harness.state_mut().set_canvas_width("500");
    harness.run();
    let group = harness.get_by_role_and_label(Role::RadioGroup, "Arrange children");
    assert!(group.query_by_role_and_label(Role::RadioButton, "Drawn (not laid out)").is_some());
}

#[test]
fn leaving_a_drawing_by_another_radio_says_so_and_drops_the_drawing() {
    let mut harness = row();
    harness.get_by_role_and_label(Role::RadioGroup, "Arrange children").get_by_role_and_label(Role::RadioButton, "In a row or column").click();
    harness.run();
    assert_eq!(harness.state().status(), "The drawing was replaced by a column.");
    assert_eq!(drawn(&harness), vec![None, None, None]);
    undo(&mut harness);
    assert_eq!(area(&harness).layout, Layout::Free);
    assert!(drawn(&harness).iter().all(Option::is_some));
}

#[test]
fn a_drawing_says_it_is_not_laid_out_and_each_box_where_it_is() {
    let harness = row();
    let node = harness.get_by_role_and_label(Role::GenericContainer, "Area");
    assert_eq!(node.accesskit_node().data().description(), Some("Not laid out yet"));
    let node = harness.get_by_role_and_label(Role::GenericContainer, "Text 1");
    assert_eq!(node.accesskit_node().data().description(), Some("Drawn at 20, 20, 80 × 24 px"));
}

#[test]
fn a_drag_inside_the_drawing_where_no_box_is_draws_a_box_at_the_dragged_rectangle() {
    let mut harness = drawing(&[rect(20.0, 20.0, 80.0, 24.0)]);
    let (from, to) = (on_screen(&harness, 150.0, 5.0), on_screen(&harness, 250.0, 40.0));
    drag(&mut harness, from, to);
    let boxes = drawn(&harness);
    assert_eq!(boxes.len(), 2, "one box was added");
    assert_eq!(boxes[1], Some(rect(150.0, 5.0, 100.0, 35.0)));
    assert_eq!(area(&harness).children[1].name, "Box 2", "Box is taken by the first");
    assert_eq!(selection(&harness), Some(vec![0, 0, 1]), "the new box is selected");
    undo(&mut harness);
    assert_eq!(drawn(&harness).len(), 1, "one Undo takes it back");
}

#[test]
fn a_drag_under_8_px_is_a_click_and_selects() {
    let mut harness = drawing(&[rect(20.0, 20.0, 80.0, 24.0)]);
    let from = on_screen(&harness, 150.0, 5.0);
    drag(&mut harness, from, from + egui::vec2(5.0, 3.0));
    assert_eq!(drawn(&harness).len(), 1, "nothing was drawn");
    assert_eq!(selection(&harness), Some(AREA.to_vec()), "the drawing under the pointer is what it selects");
}

#[test]
fn a_drag_does_not_draw_over_a_box() {
    let mut harness = drawing(&[rect(20.0, 20.0, 80.0, 24.0)]);
    let (from, to) = (on_screen(&harness, 40.0, 30.0), on_screen(&harness, 140.0, 40.0));
    drag(&mut harness, from, to);
    assert_eq!(drawn(&harness).len(), 1, "the press was on a box, which is not selected: nothing happens");
}

// ---------------------------------------------------------------------------------------------
// Insert → Box…

#[test]
fn insert_box_proposes_the_place_next_drawn_rect_gives_and_draws_where_the_fields_say() {
    let mut harness = drawing(&[rect(20.0, 20.0, 80.0, 24.0)]);
    insert_box(&mut harness);
    harness.get_by_role_and_label(Role::Dialog, "Draw a box");
    common::fits_a_phone(&mut harness);
    assert_eq!(common::focused(&harness).as_deref(), Some("X"), "the dialog takes the keyboard");
    let value =
        |harness: &Harness<'_, App>, label: &str| harness.get_by_role_and_label(Role::TextInput, label).accesskit_node().value().unwrap_or_default();
    // 16 px below the lowest box (20 + 24), at the left, 160 by 48.
    assert_eq!([value(&harness, "X"), value(&harness, "Y"), value(&harness, "Width"), value(&harness, "Height")], ["0", "60", "160", "48"]);

    replace_text(&mut harness, Role::TextInput, "Width", "0");
    press(&mut harness, Key::Enter);
    assert!(dialog_says(&harness, "The width must be more than 0."), "the refusal is under the field");
    harness.get_by_role_and_label(Role::Dialog, "Draw a box");
    assert_eq!(drawn(&harness).len(), 1, "nothing was drawn");

    replace_text(&mut harness, Role::TextInput, "Width", "120");
    replace_text(&mut harness, Role::TextInput, "X", "30");
    replace_text(&mut harness, Role::TextInput, "Y", "100");
    harness.get_by_role_and_label(Role::Button, "Add box").click();
    harness.run();
    assert!(harness.query_by_role_and_label(Role::Dialog, "Draw a box").is_none());
    assert_eq!(drawn(&harness)[1], Some(rect(30.0, 100.0, 120.0, 48.0)));
    assert_eq!(common::focused(&harness).as_deref(), Some("div Box 2"), "the keyboard is back in the layer tree, on the new box");
}

#[test]
fn the_box_dialog_refuses_what_is_not_a_number_under_its_field_and_esc_closes_it() {
    let mut harness = drawing(&[]);
    insert_box(&mut harness);
    replace_text(&mut harness, Role::TextInput, "Height", "tall");
    press(&mut harness, Key::Enter);
    assert!(dialog_says(&harness, "A number of pixels, like 16."));
    press(&mut harness, Key::Escape);
    assert!(harness.query_by_role_and_label(Role::Dialog, "Draw a box").is_none());
    assert!(drawn(&harness).is_empty());
    assert_eq!(harness.state().status(), "Cancelled.");
}

#[test]
fn insert_box_is_disabled_unless_a_drawing_or_a_box_in_one_is_selected() {
    let mut harness = row();
    select(&mut harness, &[0]);
    common::open_insert_menu(&mut harness);
    common::open_insert_group(&mut harness, "Parts");
    assert!(harness.get_by_role_and_label(Role::MenuItem, "Drawn box…").accesskit_node().is_disabled(), "main is not a drawing");
    for _ in 0..3 {
        press(&mut harness, Key::Escape);
    }
    select(&mut harness, &[0, 0, 1]);
    common::open_insert_menu(&mut harness);
    common::open_insert_group(&mut harness, "Parts");
    assert!(!harness.get_by_role_and_label(Role::MenuItem, "Drawn box…").accesskit_node().is_disabled(), "a box in a drawing will do");
}

// ---------------------------------------------------------------------------------------------
// Moving and resizing

#[test]
fn the_arrow_keys_move_and_resize_the_selected_box_and_one_undo_takes_a_run_back() {
    let mut harness = row();
    select(&mut harness, &[0, 0, 1]);
    focus_page(&mut harness);
    press(&mut harness, Key::ArrowRight);
    assert_eq!(drawn(&harness)[1], Some(rect(121.0, 20.0, 80.0, 24.0)), "Right moves it 1 px");
    assert_eq!(harness.state().status(), "Box 2: 121, 20, 80 × 24 px");
    press_with(&mut harness, Modifiers::SHIFT, Key::ArrowRight);
    assert_eq!(drawn(&harness)[1], Some(rect(131.0, 20.0, 80.0, 24.0)), "Shift+Right 10 px");
    press_with(&mut harness, Modifiers::ALT, Key::ArrowDown);
    assert_eq!(drawn(&harness)[1], Some(rect(131.0, 20.0, 80.0, 25.0)), "Alt+Down makes it 1 px taller");
    press_with(&mut harness, Modifiers::ALT, Key::ArrowLeft);
    assert_eq!(drawn(&harness)[1], Some(rect(131.0, 20.0, 79.0, 25.0)), "Alt+Left makes it 1 px narrower");
    press(&mut harness, Key::ArrowUp);
    assert_eq!(drawn(&harness)[1], Some(rect(131.0, 19.0, 79.0, 25.0)));
    assert_eq!(selection(&harness), Some(vec![0, 0, 1]), "the box stays selected");

    undo(&mut harness);
    assert_eq!(drawn(&harness)[1], Some(rect(120.0, 20.0, 80.0, 24.0)), "one Undo takes the whole run back");
}

#[test]
fn a_click_on_a_box_gives_the_page_the_keyboard_so_the_arrows_move_that_box() {
    let mut harness = row();
    select(&mut harness, &[0, 0, 0]);
    // The keyboard is elsewhere (on the Layers tree) when the box is clicked.
    let at = on_screen(&harness, 160.0, 32.0);
    harness.hover_at(at);
    harness.run();
    harness.drag_at(at);
    harness.run();
    harness.drop_at(at);
    harness.run();
    assert_eq!(selection(&harness), Some(vec![0, 0, 1]), "the click selects the box");
    press(&mut harness, Key::ArrowRight);
    assert_eq!(drawn(&harness)[1], Some(rect(121.0, 20.0, 80.0, 24.0)), "Right moves the clicked box");
}

#[test]
fn a_key_on_another_box_or_after_another_command_starts_a_new_undo_step() {
    let mut harness = row();
    select(&mut harness, &[0, 0, 1]);
    focus_page(&mut harness);
    press(&mut harness, Key::ArrowRight);
    press(&mut harness, Key::ArrowRight);
    select(&mut harness, &[0, 0, 2]);
    focus_page(&mut harness);
    press(&mut harness, Key::ArrowDown);
    undo(&mut harness);
    assert_eq!(drawn(&harness)[2], Some(rect(220.0, 20.0, 80.0, 24.0)));
    assert_eq!(drawn(&harness)[1], Some(rect(122.0, 20.0, 80.0, 24.0)), "the first box's run is its own step");
    undo(&mut harness);
    assert_eq!(drawn(&harness)[1], Some(rect(120.0, 20.0, 80.0, 24.0)));
}

#[test]
fn dragging_inside_the_selected_box_moves_it_and_one_undo_takes_the_drag_back() {
    let mut harness = row();
    select(&mut harness, &[0, 0, 0]);
    let (from, to) = (on_screen(&harness, 40.0, 30.0), on_screen(&harness, 70.0, 50.0));
    drag(&mut harness, from, to);
    assert_eq!(drawn(&harness)[0], Some(rect(50.0, 40.0, 80.0, 24.0)));
    undo(&mut harness);
    assert_eq!(drawn(&harness)[0], Some(rect(20.0, 20.0, 80.0, 24.0)), "the whole drag is one step");
}

#[test]
fn dragging_the_bottom_right_handle_resizes_the_selected_box() {
    let mut harness = row();
    select(&mut harness, &[0, 0, 0]);
    let (from, to) = (on_screen(&harness, 97.0, 41.0), on_screen(&harness, 117.0, 61.0));
    drag(&mut harness, from, to);
    assert_eq!(drawn(&harness)[0], Some(rect(20.0, 20.0, 100.0, 44.0)));
    undo(&mut harness);
    assert_eq!(drawn(&harness)[0], Some(rect(20.0, 20.0, 80.0, 24.0)));
}

#[test]
fn the_drawn_at_fields_place_the_box_and_a_stay_in_a_field_is_one_undo_step() {
    let mut harness = row();
    select(&mut harness, &[0, 0, 0]);
    harness.get_by_role_and_label(Role::SpinButton, "Drawn X").click();
    harness.run();
    harness.key_press_modifiers(Modifiers::CTRL, Key::A);
    harness.run();
    harness.get_by_role_and_label(Role::SpinButton, "Drawn X").type_text("50");
    harness.run();
    press(&mut harness, Key::Enter);
    assert_eq!(drawn(&harness)[0], Some(rect(50.0, 20.0, 80.0, 24.0)));
    harness.get_by_role_and_label(Role::SpinButton, "Drawn width").click();
    harness.run();
    press(&mut harness, Key::ArrowUp);
    press(&mut harness, Key::ArrowUp);
    assert_eq!(drawn(&harness)[0], Some(rect(50.0, 20.0, 82.0, 24.0)));
    // (Ctrl+Z in a field is the field's own undo, so the document's is asked directly.)
    assert!(harness.state_mut().document_mut().undo());
    assert_eq!(drawn(&harness)[0], Some(rect(50.0, 20.0, 80.0, 24.0)), "the two steps in one field are one undo step");
    assert!(harness.state_mut().document_mut().undo());
    assert_eq!(drawn(&harness)[0], Some(rect(20.0, 20.0, 80.0, 24.0)));
}

// ---------------------------------------------------------------------------------------------
// Lay out

fn open_lay_out(harness: &mut Harness<'_, App>) {
    harness.get_by_role_and_label(Role::Button, "Lay out…").click();
    harness.run();
    harness.get_by_role_and_label(Role::Dialog, "Lay out drawing");
    common::fits_a_phone(harness);
}

#[test]
fn lay_out_on_a_row_of_boxes_says_a_row_and_accept_makes_a_stack_that_one_undo_takes_back() {
    let mut harness = row();
    open_lay_out(&mut harness);
    assert!(dialog_says(&harness, "A row, 20 px apart, 20 px padding, items at the start."));
    assert_eq!(focused_role(&harness), Some((Role::Button, "Accept".to_owned())), "the dialog takes the keyboard");
    press(&mut harness, Key::Enter);
    assert!(harness.query_by_role_and_label(Role::Dialog, "Lay out drawing").is_none());
    let after = area(&harness);
    assert!(matches!(&after.layout, Layout::Stack(s) if s.direction == webcraft_model::Direction::Row && s.gap == 20.0), "{:?}", after.layout);
    assert!(after.children.iter().all(|c| c.drawn.is_none()), "drawn is cleared");
    assert!(harness.state().status().starts_with("Laid out Area: A row"), "{}", harness.state().status());

    undo(&mut harness);
    assert_eq!(area(&harness).layout, Layout::Free);
    assert_eq!(drawn(&harness)[1], Some(rect(120.0, 20.0, 80.0, 24.0)), "one Undo brings the drawing back");
}

#[test]
fn ctrl_l_and_the_edit_menu_lay_out_a_drawing() {
    let mut harness = row();
    press_with(&mut harness, Modifiers::CTRL, Key::L);
    harness.get_by_role_and_label(Role::Dialog, "Lay out drawing");
    assert_eq!(focused_role(&harness), Some((Role::Button, "Accept".to_owned())));
    press(&mut harness, Key::Escape);
    assert!(harness.query_by_role_and_label(Role::Dialog, "Lay out drawing").is_none());
    assert_eq!(
        common::focused(&harness).as_deref(),
        Some("div Area"),
        "opened from the keyboard shortcut, the keyboard goes back to the tree, on the selected row"
    );

    select(&mut harness, &[0]);
    press_with(&mut harness, Modifiers::CTRL, Key::L);
    assert!(harness.query_by_role_and_label(Role::Dialog, "Lay out drawing").is_none(), "main is not a drawing");
    assert_eq!(harness.state().status(), "Select a drawing to lay out.");
}

#[test]
fn cancel_and_esc_change_nothing_and_give_the_keyboard_back_to_the_button() {
    let mut harness = row();
    let before = doc(&harness).site().clone();
    let revision = doc(&harness).revision();
    open_lay_out(&mut harness);
    harness.get_by_role_and_label(Role::Button, "Cancel").click();
    harness.run();
    assert!(harness.query_by_role_and_label(Role::Dialog, "Lay out drawing").is_none());
    assert_eq!(doc(&harness).site(), &before);
    assert_eq!(doc(&harness).revision(), revision);
    assert_eq!(harness.state().status(), "Cancelled.");
    assert_eq!(focused_role(&harness), Some((Role::Button, "Lay out…".to_owned())));

    open_lay_out(&mut harness);
    press(&mut harness, Key::Escape);
    assert_eq!(doc(&harness).site(), &before);
    assert_eq!(focused_role(&harness), Some((Role::Button, "Lay out…".to_owned())), "Esc returns the keyboard to where it was");
}

#[test]
fn behind_the_dialog_the_canvas_shows_the_page_as_accept_would_leave_it() {
    // The fourth box is drawn 36 px from the third, not 20: laid out as a row it moves left.
    let mut harness =
        drawing(&[rect(20.0, 20.0, 80.0, 24.0), rect(120.0, 20.0, 80.0, 24.0), rect(220.0, 20.0, 80.0, 24.0), rect(336.0, 20.0, 80.0, 24.0)]);
    let x_of = |harness: &Harness<'_, App>| harness.get_by_role_and_label(Role::GenericContainer, "Text 4").rect().min.x;
    let before = x_of(&harness);
    open_lay_out(&mut harness);
    assert!(dialog_says(&harness, "The gaps were uneven: 20, 20 and 36 px. They'll all be 20 px."));
    assert_ne!(x_of(&harness), before, "the preview is the laid-out page");
    harness.get_by_role_and_label(Role::Button, "Cancel").click();
    harness.run();
    assert_eq!(x_of(&harness), before, "Cancel puts the page back");
    assert_eq!(drawn(&harness)[3], Some(rect(336.0, 20.0, 80.0, 24.0)));
}

#[test]
fn two_overlapping_boxes_cant_be_laid_out_and_select_selects_the_first() {
    let mut harness = drawing(&[rect(20.0, 20.0, 100.0, 50.0), rect(60.0, 40.0, 100.0, 50.0)]);
    open_lay_out(&mut harness);
    assert!(dialog_says(&harness, "Box and Box 2 overlap. Move them apart and lay out again."));
    assert!(harness.query_by_role_and_label(Role::Button, "Accept").is_none(), "there is nothing to accept");
    harness.get_by_role_and_label(Role::Button, "Select").click();
    harness.run();
    assert!(harness.query_by_role_and_label(Role::Dialog, "Lay out drawing").is_none());
    assert_eq!(selection(&harness), Some(vec![0, 0, 0]), "the first of the pair");
    assert!(drawn(&harness).iter().all(Option::is_some), "nothing changed");
}

#[test]
fn a_drawing_with_no_boxes_says_so() {
    let mut harness = drawing(&[]);
    open_lay_out(&mut harness);
    assert!(dialog_says(&harness, "There are no boxes in this drawing to lay out."));
    press(&mut harness, Key::Escape);
    assert_eq!(harness.state().status(), "Closed.");
}

#[test]
fn boxes_that_interlock_say_so_and_name_no_box() {
    // A pinwheel (docs/reflow.md example 14), in a drawing 400 px wide.
    let mut harness =
        drawing(&[rect(0.0, 0.0, 200.0, 100.0), rect(200.0, 0.0, 100.0, 200.0), rect(100.0, 200.0, 200.0, 100.0), rect(0.0, 100.0, 100.0, 200.0)]);
    open_lay_out(&mut harness);
    assert!(dialog_says(&harness, "These boxes interlock, so they aren't a row, a column or a grid."));
    assert!(harness.query_by_role_and_label(Role::Button, "Select").is_none(), "it names no box");
    assert_eq!(focused_role(&harness), Some((Role::Button, "Close".to_owned())));
}

#[test]
fn a_hero_above_cards_makes_named_groups_and_accept_builds_them() {
    // Docs example 6: the cut makes groups, which the dialog names.
    let mut harness = drawing(&[
        rect(40.0, 40.0, 440.0, 60.0),
        rect(40.0, 120.0, 440.0, 80.0),
        rect(520.0, 40.0, 440.0, 300.0),
        rect(40.0, 400.0, 293.0, 160.0),
        rect(353.0, 400.0, 293.0, 160.0),
        rect(667.0, 400.0, 293.0, 160.0),
    ]);
    // The drawing is 400 px wide in the helper; make it the 1000 the example is.
    harness.state_mut().document_mut().apply(Command::SetWidth { path: AREA.to_vec(), length: Length::Px(1000.0) }).unwrap();
    harness.run();
    open_lay_out(&mut harness);
    assert!(dialog_says(&harness, "New groups: Row 1, Column 1, Row 2."), "the groups are named");
    press(&mut harness, Key::Enter);
    let laid = area(&harness);
    assert_eq!(laid.children.len(), 2, "a column of two groups");
    assert_eq!(laid.children[0].name, "Row 1");
    assert_eq!(laid.children[1].name, "Row 2");
}

/// The review example of WC-07k: a 375 px drawing with an image drawn across it and three boxes in
/// a row below. After Lay out and Accept, the preview at 375 px keeps each at its drawn size.
#[test]
fn an_image_and_three_boxes_keep_their_drawn_sizes_after_lay_out_and_accept() {
    use webcraft_model::Alt;
    use webcraft_preview::{FixedMeasure, layout_page};
    let image = Element::new(Tag::Img { src: "a.png".into(), alt: Alt::Decorative }, "Pic");
    let boxes = ["A", "B", "C"].map(|n| Element::new(Tag::Div, n));
    let mut kids = vec![image];
    kids.extend(boxes);
    let area = Element::new(Tag::Div, "Area").with_children(kids);
    let page = Page {
        slug: "index".into(),
        title: "Home".into(),
        body: vec![area],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
    let mut site = slice_site();
    site.pages = vec![page];
    site.breakpoints = vec![];
    let mut doc = Document::new(site);
    let rects = vec![rect(0.0, 38.0, 375.0, 100.0), rect(0.0, 154.0, 100.0, 48.0), rect(138.0, 154.0, 100.0, 48.0), rect(275.0, 154.0, 100.0, 48.0)];
    doc.apply(Command::Unlayout { path: vec![0], rects: rects.clone() }).unwrap();
    let proposal = webcraft_reflow::propose((375.0, 202.0), &rects).expect("a proposal");
    doc.apply(Command::ApplyProposal { path: vec![0], proposal }).unwrap();

    let placed = layout_page(doc.site(), 0, 375.0, &FixedMeasure).expect("lays out");
    let at = |path: &[usize]| placed.iter().find(|p| p.path == path).cloned();
    let area = &doc.site().pages[0].body[0];
    let image_path = [0, area.children.iter().position(|c| matches!(c.tag, Tag::Img { .. })).expect("the image is still there")];
    assert_eq!(at(&image_path).expect("image placed").w, 375.0, "the image is as wide as it was drawn");
    let mut found = 0;
    for (i, c) in area.children.iter().enumerate() {
        let group = if c.tag == Tag::Div { Some(c) } else { None };
        let boxes: Vec<(Vec<usize>, &Element)> = match group {
            Some(g) if g.name != "A" && g.name != "B" && g.name != "C" => g.children.iter().enumerate().map(|(j, b)| (vec![0, i, j], b)).collect(),
            Some(g) => vec![(vec![0, i], g)],
            None => Vec::new(),
        };
        for (path, b) in boxes {
            if ["A", "B", "C"].contains(&b.name.as_str()) {
                assert_eq!(at(&path).expect("box placed").h, 48.0, "box {} is as tall as it was drawn", b.name);
                assert_eq!(at(&path).expect("box placed").w, 100.0, "box {} is as wide as it was drawn", b.name);
                found += 1;
            }
        }
    }
    assert_eq!(found, 3);
}
