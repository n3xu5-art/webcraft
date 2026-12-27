//! The properties form.

mod common;

use common::slice::slice_site;
use common::{editor, press, press_with};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_edit::Document;
use webcraft_model::{Align, Alt, Direction, Element, Href, Layout, Length, Paint, Scope, Tag, Track};
use webcraft_ui::App;

fn form(path: &[usize]) -> Harness<'static, App> {
    form_on(slice_site(), path)
}

/// `form` on another site (WC-10a: a few tests need an element that may become what they change it to).
fn form_on(site: webcraft_model::Site, path: &[usize]) -> Harness<'static, App> {
    let (mut harness, _log) = editor();
    // Tall, so that the whole form is on the screen and the pointer can reach every field.
    harness.set_size(egui::vec2(1100.0, 1700.0));
    harness.state_mut().open_document(Document::new(site), None);
    // The form's width is the canvas's, and a document opens at 1024 px, which is "From 768 px".
    // These tests start at the narrowest, where edits go to all widths.
    harness.state_mut().set_canvas_width("240");
    harness.state_mut().document_mut().select(Some(path.to_vec())).unwrap();
    harness.run();
    harness
}

fn element<'a>(harness: &'a Harness<'_, App>, path: &[usize]) -> &'a Element {
    let (last, parents) = path.split_last().unwrap();
    let mut list = &harness.state().document().open_page().unwrap().body;
    for index in parents {
        list = &list[*index].children;
    }
    &list[*last]
}

fn type_into(harness: &mut Harness<'_, App>, role: Role, label: &str, text: &str) {
    harness.get_by_role_and_label(role, label).click();
    harness.run();
    for letter in text.chars() {
        harness.get_by_role_and_label(role, label).type_text(&letter.to_string());
        harness.run();
    }
}

/// Puts `text` in the field in place of what is there, as assistive technology would, with the
/// keyboard in the field.
fn replace_text(harness: &mut Harness<'_, App>, role: Role, label: &str, text: &str) {
    harness.get_by_role_and_label(role, label).focus();
    harness.run();
    harness.get_by_role_and_label(role, label).set_text_value_accesskit(text);
    harness.run();
}

fn name_of(harness: &Harness<'_, App>, path: &[usize]) -> String {
    element(harness, path).name.clone()
}

/// Chooses `item` in the picker called `combo`, with the pointer.
fn pick(harness: &mut Harness<'_, App>, combo: &str, item: &str) {
    common::pick_by_pointer(harness, combo, item);
}

fn radio(harness: &mut Harness<'_, App>, group: &str, answer: &str) {
    let in_group = harness.get_by_role_and_label(Role::RadioGroup, group);
    in_group.get_by_role_and_label(Role::RadioButton, answer).click();
    harness.run();
}

/// Types `value` into the number field and leaves it with Enter.
fn set_number(harness: &mut Harness<'_, App>, label: &str, value: &str) {
    harness.get_by_role_and_label(Role::SpinButton, label).click();
    harness.run();
    harness.key_press_modifiers(Modifiers::CTRL, Key::A);
    harness.run();
    harness.get_by_role_and_label(Role::SpinButton, label).type_text(value);
    harness.run();
    press(harness, Key::Enter);
}

/// Whether a label with this text is on the screen (any number of times).
fn says(harness: &Harness<'_, App>, text: &str) -> bool {
    harness.query_all_by_value(text).next().is_some()
}

fn undo_steps(harness: &mut Harness<'_, App>) -> usize {
    let mut steps = 0;
    while harness.state_mut().document_mut().undo() {
        steps += 1;
    }
    steps
}

const H1: [usize; 2] = [1, 0];
const HEADER: [usize; 1] = [0];
const MENU: [usize; 3] = [0, 0, 0];
const CARDS: [usize; 2] = [1, 3];
const HERO: [usize; 2] = [1, 2];
const CARD_HEADING: [usize; 4] = [1, 3, 0, 0];

#[test]
fn nothing_selected_says_so_and_the_h1_shows_its_groups() {
    let (mut harness, _log) = editor();
    harness.state_mut().open_document(Document::new(slice_site()), None);
    harness.run();
    assert!(says(&harness, "Select an element in Layers to see its properties."));
    assert!(harness.query_by_role_and_label(Role::Group, "Element").is_none());

    harness.state_mut().document_mut().select(Some(H1.to_vec())).unwrap();
    harness.run();
    assert!(!says(&harness, "Select an element in Layers to see its properties."));
    for group in ["Element", "Layout", "Size", "Style"] {
        harness.get_by_role_and_label(Role::Group, group);
    }
    let tag = harness.get_by_role_and_label(Role::ComboBox, "Tag");
    assert_eq!(tag.accesskit_node().value().as_deref(), Some("Heading 1"));
    assert_eq!(harness.get_by_role_and_label(Role::TextInput, "Name").value().as_deref(), Some("Title"));
    assert_eq!(harness.get_by_role_and_label(Role::MultilineTextInput, "Text").value().as_deref(), Some("Plain files you own"));
    // Each group's fields are inside its node.
    let layout = harness.get_by_role_and_label(Role::Group, "Layout");
    layout.get_by_role_and_label(Role::RadioGroup, "Arrange children");
    harness.get_by_role_and_label(Role::Group, "Size").get_by_role_and_label(Role::ComboBox, "Width");
    harness.get_by_role_and_label(Role::Group, "Style").get_by_role_and_label(Role::ComboBox, "Background");
}

#[test]
fn typing_a_name_letter_by_letter_is_one_undo_step() {
    let mut harness = form(&CARD_HEADING);
    assert_eq!(name_of(&harness, &CARD_HEADING), "");
    type_into(&mut harness, Role::TextInput, "Name", "Feature");
    assert_eq!(name_of(&harness, &CARD_HEADING), "Feature");
    // The keyboard is still in the field: Ctrl+Z is the document's undo.
    press_with(&mut harness, Modifiers::CTRL, Key::Z);
    assert_eq!(name_of(&harness, &CARD_HEADING), "", "one Ctrl+Z takes back all seven letters");
    press_with(&mut harness, Modifiers::CTRL | Modifiers::SHIFT, Key::Z);
    assert_eq!(name_of(&harness, &CARD_HEADING), "Feature");
    assert_eq!(undo_steps(&mut harness), 1, "and it was one step");
}

#[test]
fn another_stay_in_the_field_is_another_undo_step() {
    let mut harness = form(&CARD_HEADING);
    type_into(&mut harness, Role::TextInput, "Name", "Ab");
    press(&mut harness, Key::Tab);
    type_into(&mut harness, Role::TextInput, "Name", "Cd");
    assert_eq!(name_of(&harness, &CARD_HEADING), "AbCd");
    press_with(&mut harness, Modifiers::CTRL, Key::Z);
    assert_eq!(name_of(&harness, &CARD_HEADING), "Ab");
}

#[test]
fn the_text_field_applies_as_you_type_and_empty_means_none() {
    let mut harness = form(&CARD_HEADING);
    assert_eq!(element(&harness, &CARD_HEADING).text.as_deref(), Some("Semantic"));
    replace_text(&mut harness, Role::MultilineTextInput, "Text", "");
    assert_eq!(element(&harness, &CARD_HEADING).text, None);
    assert_eq!(undo_steps(&mut harness), 1);
}

#[test]
fn tag_to_paragraph_keeps_the_text() {
    let mut harness = form(&H1);
    pick(&mut harness, "Tag", "Paragraph");
    let el = element(&harness, &H1);
    assert_eq!(el.tag, Tag::P);
    assert_eq!(el.text.as_deref(), Some("Plain files you own"));
    assert_eq!(el.name, "Title");
    assert_eq!(el.style.font_size, Some(40.0), "style stays");
    assert_eq!(harness.get_by_role_and_label(Role::ComboBox, "Tag").accesskit_node().value().as_deref(), Some("Paragraph"));
}

#[test]
fn tag_to_image_asks_for_alt_text_and_cancel_changes_nothing() {
    // An image holds no text (WC-10a), so the heading that becomes one has none.
    let mut site = slice_site();
    site.pages[0].body[1].children[0].text = None;
    let mut harness = form_on(site, &H1);
    let before = harness.state().document().site().clone();
    pick(&mut harness, "Tag", "Image");
    assert!(harness.state().dialog_open());
    harness.get_by_role_and_label(Role::Dialog, "Change to an image");
    assert_eq!(harness.state().document().site(), &before, "nothing yet");
    harness.get_by_role_and_label(Role::Button, "Cancel").click();
    harness.run();
    assert!(!harness.state().dialog_open());
    assert_eq!(harness.state().document().site(), &before);
    assert_eq!(harness.state().status(), "Cancelled.");
    assert!(
        common::focused(&harness).is_some_and(|name| name.starts_with("Tag")),
        "the keyboard is back at the Tag box: {:?}",
        common::focused(&harness)
    );

    // Answered, it becomes the image.
    pick(&mut harness, "Tag", "Image");
    harness.get_by_role_and_label(Role::TextInput, "Alt text: what the image shows").type_text("A title");
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Change").click();
    harness.run();
    let el = element(&harness, &H1);
    assert_eq!(el.tag, Tag::Img { src: String::new(), alt: Alt::Text("A title".into()) });
    assert_eq!(el.text, None);
    assert_eq!(undo_steps(&mut harness), 1);
}

#[test]
fn tag_to_link_points_at_the_open_page() {
    let mut harness = form(&H1);
    pick(&mut harness, "Tag", "Link");
    assert_eq!(element(&harness, &H1).tag, Tag::A { href: Href::Page("index".into()) });
    assert_eq!(harness.state().status(), "The link goes to this page; change it under Link.");
    harness.get_by_role_and_label(Role::RadioGroup, "Goes to");
    // Changing away drops what only a link had.
    pick(&mut harness, "Tag", "Heading 2");
    assert_eq!(element(&harness, &H1).tag, Tag::Heading(2));
    assert!(harness.query_by_role_and_label(Role::RadioGroup, "Goes to").is_none());
}

#[test]
fn tag_to_header_cell_starts_by_heading_a_column() {
    // A header cell goes in a table row (WC-10a), so the cell that becomes one is in a table.
    let mut site = slice_site();
    let cell = Element::new(Tag::Td, "Cell").with_text("Name");
    site.pages[0].body[1].children[0] = Element::new(Tag::Table, "Table").with_children(vec![Element::new(Tag::Tr, "Row").with_children(vec![cell])]);
    let cell_path = [1, 0, 0, 0];
    let mut harness = form_on(site, &cell_path);
    pick(&mut harness, "Tag", "Header cell");
    assert_eq!(element(&harness, &cell_path).tag, Tag::Th { scope: Scope::Col });
    radio(&mut harness, "Heads", "A row");
    assert_eq!(element(&harness, &cell_path).tag, Tag::Th { scope: Scope::Row });
}

#[test]
fn an_images_decorative_box_sets_decorative_and_unticking_with_no_text_refuses() {
    let mut harness = form(&HERO);
    let described = Tag::Img { src: "hero.png".into(), alt: Alt::Text("A page being drawn on a canvas".into()) };
    assert_eq!(element(&harness, &HERO).tag, described);
    harness.get_by_role_and_label(Role::CheckBox, "Decorative").click();
    harness.run();
    assert_eq!(element(&harness, &HERO).tag, Tag::Img { src: "hero.png".into(), alt: Alt::Decorative });
    assert!(harness.get_by_role_and_label(Role::TextInput, "Alt text").accesskit_node().is_disabled(), "the field is off while decorative");
    // Unticked again, the last text comes back.
    harness.get_by_role_and_label(Role::CheckBox, "Decorative").click();
    harness.run();
    assert_eq!(element(&harness, &HERO).tag, described);

    // The About page's divider has always been decorative: there is no text to put back.
    harness.state_mut().document_mut().set_page(1).unwrap();
    harness.state_mut().document_mut().select(Some(vec![1, 1])).unwrap();
    harness.run();
    let divider = Tag::Img { src: "rule.png".into(), alt: Alt::Decorative };
    assert_eq!(harness.state().document().open_page().unwrap().body[1].children[1].tag, divider);
    harness.get_by_role_and_label(Role::CheckBox, "Decorative").click();
    harness.run();
    assert_eq!(harness.state().document().open_page().unwrap().body[1].children[1].tag, divider, "refused");
    assert_eq!(harness.state().status(), "Write what the image shows, or keep it decorative.");
}

#[test]
fn alt_text_applies_when_the_field_is_left_and_not_empty() {
    let mut harness = form(&HERO);
    replace_text(&mut harness, Role::TextInput, "Alt text", "A canvas");
    assert_ne!(element(&harness, &HERO).tag, Tag::Img { src: "hero.png".into(), alt: Alt::Text("A canvas".into()) }, "not before leaving");
    press(&mut harness, Key::Enter);
    assert_eq!(element(&harness, &HERO).tag, Tag::Img { src: "hero.png".into(), alt: Alt::Text("A canvas".into()) });
    assert_eq!(undo_steps(&mut harness), 1, "one step, however long it took to type");
    // Emptied, it is refused.
    replace_text(&mut harness, Role::TextInput, "Alt text", "");
    press(&mut harness, Key::Enter);
    assert_eq!(harness.state().status(), "Write what the image shows, or keep it decorative.");
    assert!(matches!(&element(&harness, &HERO).tag, Tag::Img { alt: Alt::Text(t), .. } if !t.is_empty()));
}

/// The header's first link, as a link to an address.
fn a_link() -> Harness<'static, App> {
    form(&[0, 0, 0, 0, 0])
}

#[test]
fn a_link_to_an_address_that_runs_code_is_not_applied() {
    let link = [0, 0, 0, 0, 0];
    let mut harness = a_link();
    assert_eq!(element(&harness, &link).tag, Tag::A { href: Href::Page("index".into()) });
    harness.get_by_role_and_label(Role::RadioGroup, "Goes to").get_by_role_and_label(Role::RadioButton, "An address").click();
    harness.run();
    assert_eq!(element(&harness, &link).tag, Tag::A { href: Href::Url(String::new()) });

    type_into(&mut harness, Role::TextInput, "Address", "https://example.com/");
    press(&mut harness, Key::Enter);
    assert_eq!(element(&harness, &link).tag, Tag::A { href: Href::Url("https://example.com/".into()) });
    assert!(!says(&harness, "Export refuses links that run code."));

    replace_text(&mut harness, Role::TextInput, "Address", "javascript:alert(1)");
    assert!(says(&harness, "Export refuses links that run code."), "said as soon as it is typed");
    press(&mut harness, Key::Enter);
    assert_eq!(element(&harness, &link).tag, Tag::A { href: Href::Url("https://example.com/".into()) }, "the link is as it was");
    assert!(says(&harness, "Export refuses links that run code."), "and still said once the field is left");
    for refused in ["  JaVaScRiPt:alert(1)", "vbscript:x", "data:text/html,hi", "java\tscript:1"] {
        replace_text(&mut harness, Role::TextInput, "Address", refused);
        press(&mut harness, Key::Enter);
        assert_eq!(element(&harness, &link).tag, Tag::A { href: Href::Url("https://example.com/".into()) }, "{refused:?}");
    }
}

#[test]
fn a_link_to_a_page_can_change_page() {
    let link = [0, 0, 0, 0, 0];
    let mut harness = a_link();
    pick(&mut harness, "Page", "About");
    assert_eq!(element(&harness, &link).tag, Tag::A { href: Href::Page("about".into()) });
}

fn stack_of(harness: &Harness<'_, App>, path: &[usize]) -> webcraft_model::Stack {
    match &element(harness, path).layout {
        Layout::Stack(stack) => stack.clone(),
        other => panic!("not a stack: {other:?}"),
    }
}

#[test]
fn arrange_children_in_a_row_with_a_gap_of_24() {
    let mut harness = form(&H1);
    radio(&mut harness, "Arrange children", "In a row or column");
    assert!(matches!(element(&harness, &H1).layout, Layout::Stack(_)));
    radio(&mut harness, "Direction", "Row");
    set_number(&mut harness, "Gap", "24");
    let stack = stack_of(&harness, &H1);
    assert_eq!((stack.direction, stack.gap), (Direction::Row, 24.0));
    radio(&mut harness, "Align along", "Space between");
    radio(&mut harness, "Align across", "Centre");
    let stack = stack_of(&harness, &H1);
    assert_eq!((stack.main, stack.cross), (Align::SpaceBetween, Align::Center));
    harness.get_by_role_and_label(Role::CheckBox, "Wrap").click();
    harness.run();
    assert!(stack_of(&harness, &H1).wrap);
}

#[test]
fn switching_the_kind_keeps_the_gap_and_padding() {
    let mut harness = form(&[1]);
    assert_eq!(stack_of(&harness, &[1]).gap, 24.0);
    radio(&mut harness, "Arrange children", "In a grid");
    match &element(&harness, &[1]).layout {
        Layout::Grid(grid) => assert_eq!((grid.gap, grid.padding), (24.0, [16.0; 4]), "kept"),
        other => panic!("{other:?}"),
    }
    radio(&mut harness, "Arrange children", "In a row or column");
    let stack = stack_of(&harness, &[1]);
    assert_eq!((stack.gap, stack.padding), (24.0, [16.0; 4]));
    radio(&mut harness, "Arrange children", "In normal flow");
    assert_eq!(element(&harness, &[1]).layout, Layout::Flow);
    // Each switch is one step.
    assert_eq!(undo_steps(&mut harness), 3);
}

#[test]
fn padding_has_four_fields() {
    let mut harness = form(&[1]);
    set_number(&mut harness, "Padding left", "7");
    assert_eq!(stack_of(&harness, &[1]).padding, [16.0, 16.0, 16.0, 7.0]);
    set_number(&mut harness, "Padding top", "0");
    assert_eq!(stack_of(&harness, &[1]).padding, [0.0, 16.0, 16.0, 7.0]);
}

#[test]
fn the_width_picker_lists_widths_smallest_first_and_says_where_a_value_comes_from() {
    let mut harness = form(&MENU);
    assert!(says(&harness, "Set for all widths"));
    pick(&mut harness, "Changes apply to", "From 768 px (wide)");
    // The menu's layout is set at "wide"; its width is not.
    assert!(says(&harness, "Set from 768 px"));
    assert!(says(&harness, "From smaller widths"));
    let stack = stack_of(&harness, &MENU);
    assert_eq!(stack.direction, Direction::Column, "the base is still there");
    // The fields show the value at that width.
    assert!(
        harness.get_by_role_and_label(Role::RadioGroup, "Direction").get_by_role_and_label(Role::RadioButton, "Row").accesskit_node().toggled()
            == Some(egui::accesskit::Toggled::True)
    );
    // The choice stays when the selection moves.
    harness.state_mut().document_mut().select(Some(HEADER.to_vec())).unwrap();
    harness.run();
    assert_eq!(harness.get_by_role_and_label(Role::ComboBox, "Changes apply to").accesskit_node().value().as_deref(), Some("From 768 px (wide)"));
}

#[test]
fn at_a_breakpoint_a_layout_change_writes_the_override_and_use_smaller_widths_removes_it() {
    let mut harness = form(&MENU);
    let base = element(&harness, &MENU).layout.clone();
    pick(&mut harness, "Changes apply to", "From 768 px (wide)");
    radio(&mut harness, "Direction", "Column");
    assert_eq!(element(&harness, &MENU).layout, base, "the base layout is as it was");
    match element(&harness, &MENU).at.get("wide").and_then(|o| o.layout.as_ref()) {
        Some(Layout::Stack(stack)) => assert_eq!((stack.direction, stack.gap), (Direction::Column, 24.0)),
        other => panic!("{other:?}"),
    }
    harness.get_by_label("Use smaller widths' value (layout)").click();
    harness.run();
    assert!(element(&harness, &MENU).at.is_empty(), "both fields empty: the override is gone");
    assert_eq!(element(&harness, &MENU).layout, base);
    assert!(says(&harness, "From smaller widths"));
    assert!(harness.get_by_label("Use smaller widths' value (layout)").accesskit_node().is_disabled(), "nothing left to clear");
    // Undo brings it back.
    harness.state_mut().document_mut().undo();
    harness.run();
    assert!(element(&harness, &MENU).at.contains_key("wide"));
}

#[test]
fn an_override_keeps_its_other_field() {
    let mut harness = form(&MENU);
    pick(&mut harness, "Changes apply to", "From 768 px (wide)");
    pick(&mut harness, "Width", "Fill");
    let wide = element(&harness, &MENU).at.get("wide").cloned().unwrap();
    assert_eq!(wide.width, Some(Length::Fill));
    assert!(wide.layout.is_some(), "the layout of the override stays");
    assert_eq!(element(&harness, &MENU).width, Length::Auto, "the base width is as it was");
    harness.get_by_label("Use smaller widths' value (layout)").click();
    harness.run();
    let wide = element(&harness, &MENU).at.get("wide").cloned().unwrap();
    assert_eq!((wide.layout, wide.width), (None, Some(Length::Fill)), "the width stays");
    harness.get_by_label("Use smaller widths' value (width)").click();
    harness.run();
    assert!(element(&harness, &MENU).at.is_empty());
}

#[test]
fn columns_are_read_and_a_bad_one_is_refused_with_a_reason() {
    let mut harness = form(&CARDS);
    assert_eq!(harness.get_by_role_and_label(Role::TextInput, "Columns").value().as_deref(), Some("1fr"));
    type_into(&mut harness, Role::TextInput, "Columns", "");
    replace_text(&mut harness, Role::TextInput, "Columns", "1fr 2fr");
    press(&mut harness, Key::Enter);
    match &element(&harness, &CARDS).layout {
        Layout::Grid(grid) => assert_eq!(grid.columns, [Track::Fr(1.0), Track::Fr(2.0)]),
        other => panic!("{other:?}"),
    }
    assert_eq!(harness.get_by_role_and_label(Role::TextInput, "Columns").value().as_deref(), Some("1fr 2fr"));

    replace_text(&mut harness, Role::TextInput, "Columns", "2em");
    press(&mut harness, Key::Enter);
    assert!(says(&harness, "\u{201c}2em\u{201d} isn't a column size. Use fr, px or auto."));
    match &element(&harness, &CARDS).layout {
        Layout::Grid(grid) => assert_eq!(grid.columns, [Track::Fr(1.0), Track::Fr(2.0)], "not applied"),
        other => panic!("{other:?}"),
    }
    assert_eq!(harness.get_by_role_and_label(Role::TextInput, "Columns").value().as_deref(), Some("1fr 2fr"), "the field shows what is applied");
}

#[test]
fn columns_apply_when_focus_leaves() {
    let mut harness = form(&CARDS);
    replace_text(&mut harness, Role::TextInput, "Columns", "200px auto");
    press(&mut harness, Key::Tab);
    match &element(&harness, &CARDS).layout {
        Layout::Grid(grid) => assert_eq!(grid.columns, [Track::Px(200.0), Track::Auto]),
        other => panic!("{other:?}"),
    }
}

#[test]
fn width_fixed_300_is_300_px() {
    let mut harness = form(&H1);
    pick(&mut harness, "Width", "Fixed");
    assert_eq!(element(&harness, &H1).width, Length::Px(100.0));
    set_number(&mut harness, "Width in px", "300");
    assert_eq!(element(&harness, &H1).width, Length::Px(300.0));
    pick(&mut harness, "Width", "Fill up to");
    assert_eq!(element(&harness, &H1).width, Length::Max(300.0));
    pick(&mut harness, "Width", "Natural size");
    assert_eq!(element(&harness, &H1).width, Length::Auto);
    assert!(harness.query_by_role_and_label(Role::SpinButton, "Width in px").is_none());
}

#[test]
fn height_is_the_same_at_every_width() {
    let mut harness = form(&H1);
    pick(&mut harness, "Changes apply to", "From 768 px (wide)");
    pick(&mut harness, "Height", "Fixed");
    assert_eq!(element(&harness, &H1).height, Length::Px(100.0));
    assert!(element(&harness, &H1).at.is_empty());
}

/// Drags the number field's value by `dx` px, in steps, with the pointer down the whole time.
fn drag(harness: &mut Harness<'_, App>, label: &str, dx: f32) {
    let rect = harness.get_by_role_and_label(Role::SpinButton, label).rect();
    let start = rect.center();
    harness.hover_at(start);
    harness.run();
    harness.drag_at(start);
    harness.run();
    for step in 1..=8 {
        harness.hover_at(start + egui::vec2(dx * step as f32 / 8.0, 0.0));
        harness.run();
    }
    harness.drop_at(start + egui::vec2(dx, 0.0));
    harness.run();
}

#[test]
fn one_drag_of_a_number_is_one_undo_step() {
    let mut harness = form(&[1]);
    let before = stack_of(&harness, &[1]).gap;
    drag(&mut harness, "Gap", 40.0);
    let after = stack_of(&harness, &[1]).gap;
    assert!(after > before, "the drag moved the gap: {before} to {after}");
    assert_eq!(undo_steps(&mut harness), 1, "all the values passed on the way are one step");
    assert_eq!(stack_of(&harness, &[1]).gap, before);
}

#[test]
fn a_number_shows_the_dragged_value_and_applies_once() {
    let mut harness = form(&[1]);
    let revision = harness.state().document().revision();
    let rect = harness.get_by_role_and_label(Role::SpinButton, "Gap").rect();
    let start = rect.center();
    harness.hover_at(start);
    harness.run();
    harness.drag_at(start);
    harness.run();
    for step in 1..=8 {
        harness.hover_at(start + egui::vec2(5.0 * step as f32, 0.0));
        harness.run();
    }
    assert_eq!(harness.state().document().revision(), revision, "nothing is applied while the button is down");
    let shown = harness.get_by_role_and_label(Role::SpinButton, "Gap").accesskit_node().numeric_value();
    assert!(shown.is_some_and(|v| v > 24.0), "the field shows the value being dragged: {shown:?}");
    harness.drop_at(start + egui::vec2(40.0, 0.0));
    harness.run();
    assert_eq!(harness.state().document().revision(), revision + 1);
}

#[test]
fn arrow_keys_step_a_number_once_per_press() {
    let mut harness = form(&[1]);
    harness.get_by_role_and_label(Role::SpinButton, "Gap").click();
    harness.run();
    press(&mut harness, Key::ArrowUp);
    assert_eq!(stack_of(&harness, &[1]).gap, 25.0);
    press(&mut harness, Key::ArrowUp);
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::ArrowDown);
    assert_eq!(stack_of(&harness, &[1]).gap, 23.0);
    assert_eq!(undo_steps(&mut harness), 5, "one step per press");
}

#[test]
fn a_number_cannot_go_below_nothing() {
    let mut harness = form(&[1]);
    set_number(&mut harness, "Gap", "-5");
    assert_eq!(stack_of(&harness, &[1]).gap, 0.0);
    set_number(&mut harness, "Gap", "99999");
    assert_eq!(stack_of(&harness, &[1]).gap, 10_000.0);
    set_number(&mut harness, "Gap", "abc");
    assert_eq!(stack_of(&harness, &[1]).gap, 10_000.0, "not a number: nothing happens");
}

/// A paint as the hex a file would hold, or `None`.
fn hex(paint: &Option<Paint>) -> Option<String> {
    match paint {
        Some(Paint::Colour(c)) => Some(c.hex()),
        Some(Paint::Token(id)) => Some(format!("token {id}")),
        None => None,
    }
}

#[test]
fn style_colours_apply_when_left_and_empty_clears() {
    let mut harness = form(&HEADER);
    assert_eq!(hex(&element(&harness, &HEADER).style.background).as_deref(), Some("#1d2a3a"));
    replace_text(&mut harness, Role::TextInput, "Background hex", "#C0FFEE");
    assert_eq!(hex(&element(&harness, &HEADER).style.background).as_deref(), Some("#1d2a3a"), "not before leaving");
    press(&mut harness, Key::Enter);
    assert_eq!(hex(&element(&harness, &HEADER).style.background).as_deref(), Some("#c0ffee"));
    assert_eq!(hex(&element(&harness, &HEADER).style.color).as_deref(), Some("#ffffff"), "the other colour stays");
    replace_text(&mut harness, Role::TextInput, "Background hex", "");
    press(&mut harness, Key::Enter);
    assert_eq!(element(&harness, &HEADER).style.background, None);
}

#[test]
fn a_colour_that_is_not_hex_is_refused_with_a_sentence() {
    let mut harness = form(&HEADER);
    for text in ["rebeccapurple", "#fff", "#12345"] {
        replace_text(&mut harness, Role::TextInput, "Background hex", text);
        press(&mut harness, Key::Enter);
        assert_eq!(hex(&element(&harness, &HEADER).style.background).as_deref(), Some("#1d2a3a"), "{text:?} changes nothing");
        assert_eq!(harness.state().status(), format!("\"{text}\" isn't a colour like #1d2a3a"));
    }
}

#[test]
fn escape_leaves_a_field_without_applying_it() {
    let mut harness = form(&HEADER);
    harness.get_by_role_and_label(Role::TextInput, "Background hex").click();
    harness.run();
    harness.get_by_role_and_label(Role::TextInput, "Background hex").type_text("red");
    harness.run();
    press(&mut harness, Key::Escape);
    assert_eq!(hex(&element(&harness, &HEADER).style.background).as_deref(), Some("#1d2a3a"));
    assert_eq!(harness.get_by_role_and_label(Role::TextInput, "Background hex").value().as_deref(), Some("#1d2a3a"));
}

#[test]
fn font_size_has_a_default_box() {
    let mut harness = form(&H1);
    assert_eq!(element(&harness, &H1).style.font_size, Some(40.0));
    set_number(&mut harness, "Font size", "0");
    assert_eq!(element(&harness, &H1).style.font_size, Some(1.0), "at least 1 px");
    harness.get_by_role_and_label(Role::CheckBox, "Default").click();
    harness.run();
    assert_eq!(element(&harness, &H1).style.font_size, None);
    assert!(harness.get_by_role_and_label(Role::SpinButton, "Font size").accesskit_node().is_disabled());
    harness.get_by_role_and_label(Role::CheckBox, "Default").click();
    harness.run();
    assert_eq!(element(&harness, &H1).style.font_size, Some(16.0));
}

#[test]
fn every_field_is_named_by_its_label_and_tab_follows_the_drawing_order() {
    let mut harness = form(&CARDS);
    // A font size set, so that its field can have the keyboard.
    let style = webcraft_model::Style { font_size: Some(20.0), ..Default::default() };
    harness.state_mut().document_mut().apply(webcraft_edit::Command::SetStyle { path: CARDS.to_vec(), style }).unwrap();
    harness.run();
    let region = harness.get_by_role_and_label(Role::Region, "Properties");
    let mut named = Vec::new();
    for node in region.children_recursive() {
        let n = node.accesskit_node();
        let field = matches!(
            n.role(),
            Role::TextInput
                | Role::MultilineTextInput
                | Role::SpinButton
                | Role::ComboBox
                | Role::CheckBox
                | Role::RadioButton
                | Role::Button
                | Role::RadioGroup
                | Role::Group
        );
        if field {
            let label = n.label().unwrap_or_default();
            assert!(!label.trim().is_empty(), "{:?} has no name", n.role());
            named.push((n.role(), label));
        }
    }
    let has = |role: Role, label: &str| named.iter().any(|(r, l)| *r == role && l == label);
    for (role, label) in [
        (Role::ComboBox, "Changes apply to"),
        (Role::ComboBox, "Tag"),
        (Role::TextInput, "Name"),
        (Role::MultilineTextInput, "Text"),
        (Role::RadioGroup, "Arrange children"),
        (Role::TextInput, "Columns"),
        (Role::SpinButton, "Gap"),
        (Role::SpinButton, "Padding top"),
        (Role::SpinButton, "Padding right"),
        (Role::SpinButton, "Padding bottom"),
        (Role::SpinButton, "Padding left"),
        (Role::ComboBox, "Width"),
        (Role::ComboBox, "Height"),
        (Role::ComboBox, "Background"),
        (Role::ComboBox, "Text colour"),
        (Role::SpinButton, "Font size"),
        (Role::CheckBox, "Default"),
        (Role::Group, "Element"),
        (Role::Group, "Layout"),
        (Role::Group, "Size"),
        (Role::Group, "Style"),
        (Role::ComboBox, "Weight"),
        (Role::SpinButton, "Line height"),
        (Role::CheckBox, "Lines as around it"),
        (Role::SpinButton, "Letter spacing"),
        (Role::CheckBox, "Letters as around it"),
        (Role::ComboBox, "Capitals"),
        (Role::ComboBox, "Lines stand"),
        (Role::Group, "Text style"),
    ] {
        assert!(has(role, label), "{role:?} {label:?} in {named:?}");
    }

    // Tab goes from field to field in the order they are drawn.
    harness.get_by_role_and_label(Role::ComboBox, "Changes apply to").focus();
    harness.run();
    let mut order = Vec::new();
    for _ in 0..30 {
        press(&mut harness, Key::Tab);
        if let Some(name) = common::focused(&harness) {
            order.push(name);
        }
    }
    let at = |name: &str| order.iter().position(|n| n.starts_with(name));
    let drawn = [
        "Tag",
        "Name",
        "Text",
        "In normal flow",
        "Columns",
        "Gap",
        "Padding top",
        "Padding right",
        "Padding bottom",
        "Padding left",
        "Width",
        "Height",
        "Background",
        "Text colour",
        "Font size",
    ];
    let places: Vec<Option<usize>> = drawn.iter().map(|n| at(n)).collect();
    assert!(places.iter().all(Option::is_some), "all reachable by Tab: {order:?}");
    assert!(places.windows(2).all(|w| w[0] < w[1]), "in the order drawn: {order:?}");
}

#[test]
fn the_layers_row_is_cut_with_an_ellipsis_and_keeps_its_whole_name() {
    let (mut harness, _log) = editor();
    let long = "A layer name that is far longer than the panel that shows it could ever hold, so it must be cut";
    let mut site = slice_site();
    site.pages[0].body[1].name = long.into();
    harness.state_mut().open_document(Document::new(site), None);
    harness.run();
    let whole = format!("main {long}");
    // The accessibility label is whole.
    harness.get_by_role_and_label(Role::TreeItem, &whole);
    // The drawn text ends in an ellipsis and is shorter.
    let drawn = drawn_text(&harness);
    let cut: Vec<&String> = drawn.iter().filter(|t| t.starts_with("main A layer name")).collect();
    assert_eq!(cut.len(), 1, "{drawn:?}");
    assert!(cut[0].ends_with('\u{2026}') && cut[0].len() < whole.len(), "{:?}", cut[0]);
    // A short label is not cut.
    assert!(drawn.iter().any(|t| t == "nav"), "{drawn:?}");
}

/// The text of every galley that was drawn, one string per row of text.
fn drawn_text(harness: &Harness<'_, App>) -> Vec<String> {
    let mut out = Vec::new();
    for clipped in &harness.output().shapes {
        collect_text(&clipped.shape, &mut out);
    }
    out
}

fn collect_text(shape: &egui::epaint::Shape, out: &mut Vec<String>) {
    match shape {
        egui::epaint::Shape::Text(text) => {
            for row in &text.galley.rows {
                out.push(row.text());
            }
        }
        egui::epaint::Shape::Vec(shapes) => shapes.iter().for_each(|s| collect_text(s, out)),
        _ => {}
    }
}

/// Where the row of text `words` was drawn: its left and right edges.
fn drawn_at(harness: &Harness<'_, App>, words: &str) -> Vec<(f32, f32)> {
    let rows = harness.output().shapes.iter().filter_map(|c| if let egui::epaint::Shape::Text(t) = &c.shape { Some(t) } else { None });
    rows.filter(|t| t.galley.text() == words).map(|t| (t.pos.x + t.galley.rect.min.x, t.pos.x + t.galley.rect.max.x)).collect()
}

#[test]
fn text_stands_where_properties_puts_it_and_what_is_inside_follows() {
    use webcraft_model::TextAlign;
    let mut site = slice_site();
    let text = |tag: Tag, words: &str| Element { text: Some(words.into()), ..Element::new(tag, "") };
    let head = Element { children: vec![text(Tag::Th { scope: webcraft_model::Scope::Col }, "head cell")], ..Element::new(Tag::Tr, "") };
    let table = Element { children: vec![Element { children: vec![head], ..Element::new(Tag::Tbody, "") }], ..Element::new(Tag::Table, "") };
    let section = Element { children: vec![text(Tag::P, "inside")], ..Element::new(Tag::Section, "") };
    site.pages[0].body = vec![section, table];
    let (mut harness, _log) = editor();
    harness.state_mut().open_document(Document::new(site), None);
    harness.state_mut().document_mut().select(Some(vec![0])).unwrap();
    harness.set_size(egui::vec2(1200.0, 2400.0));
    harness.run();
    let left = |h: &Harness<'_, App>, words| drawn_at(h, words)[0];
    let start = left(&harness, "inside");
    let cell = left(&harness, "head cell");

    pick(&mut harness, "Lines stand", "At the end");
    assert_eq!(element(&harness, &[0]).style.align, Some(TextAlign::End));
    let end = left(&harness, "inside");
    pick(&mut harness, "Lines stand", "In the middle");
    let middle = left(&harness, "inside");
    assert!(start.0 < middle.0 && middle.0 < end.0, "{start:?} {middle:?} {end:?}");
    assert!((middle.0 - (start.0 + end.0) / 2.0).abs() < 1.5, "half way: {start:?} {middle:?} {end:?}");
    assert!((left(&harness, "head cell").0 - cell.0).abs() < 0.1, "a table beside it is as it was");

    pick(&mut harness, "Lines stand", "Same as around it");
    assert_eq!(element(&harness, &[0]).style.align, None);
    assert!((left(&harness, "inside").0 - start.0).abs() < 0.1);
    assert_eq!(undo_steps(&mut harness), 3);
}

#[test]
fn the_text_group_sets_each_thing_and_the_canvas_shows_it() {
    use webcraft_model::Case;
    let mut harness = form(&H1);
    harness.set_size(egui::vec2(1200.0, 2400.0));
    harness.run();
    let words = element(&harness, &H1).text.clone().unwrap();
    // The heading is the widest of them: the words are in a field of Properties too.
    let wide = |h: &Harness<'_, App>, words: &str| drawn_at(h, words).iter().map(|(l, r)| r - l).reduce(f32::max);
    let bold = wide(&harness, &words).expect("the heading is drawn");
    let times = drawn_at(&harness, &words).len();

    pick(&mut harness, "Weight", "Regular");
    assert_eq!(element(&harness, &H1).style.weight, Some(400));
    assert_eq!(drawn_at(&harness, &words).len(), times - 1, "a bold heading's letters are drawn twice");
    assert!(wide(&harness, &words).unwrap() < bold);

    pick(&mut harness, "Capitals", "All capitals");
    assert_eq!(element(&harness, &H1).style.case, Some(Case::Upper));
    assert_eq!(element(&harness, &H1).text.as_ref(), Some(&words), "the words stay as typed");
    assert_eq!(drawn_at(&harness, &words.to_uppercase()).len(), 1);

    harness.get_by_role_and_label(Role::CheckBox, "Lines as around it").click();
    harness.run();
    assert_eq!(element(&harness, &H1).style.line_height, Some(1.2), "starts from the page's own");
    set_number(&mut harness, "Line height", "2.5");
    assert_eq!(element(&harness, &H1).style.line_height, Some(2.5));
    harness.get_by_role_and_label(Role::CheckBox, "Letters as around it").click();
    harness.run();
    set_number(&mut harness, "Letter spacing", "0.25");
    assert_eq!(element(&harness, &H1).style.letter_spacing, Some(0.25));
    harness.get_by_role_and_label(Role::CheckBox, "Letters as around it").click();
    harness.run();
    assert_eq!(element(&harness, &H1).style.letter_spacing, None);
}
