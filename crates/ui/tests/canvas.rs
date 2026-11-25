//! The canvas: the page at a width, the handle that is also a slider, selection by pointer and
//! keyboard, and the nodes for assistive technology. On the slice site.

mod common;

use common::slice::slice_site;
use common::{editor, press, press_with};
use egui::accesskit::Role;
use egui::{Key, Modifiers, Pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_edit::{Command, Document};
use webcraft_model::{Element, Layout, Length, Page, Stack, Tag};
use webcraft_ui::App;

const H1: [usize; 2] = [1, 0];
const INTRO: [usize; 2] = [1, 1];

/// The slice site open in the editor, at `width`.
fn canvas(width: &str) -> Harness<'static, App> {
    let (mut harness, _log) = editor();
    harness.state_mut().open_document(Document::new(slice_site()), None);
    harness.state_mut().set_canvas_width(width);
    harness.run();
    harness
}

fn select(harness: &mut Harness<'_, App>, path: &[usize]) {
    harness.state_mut().document_mut().select(Some(path.to_vec())).unwrap();
    harness.run();
}

fn selection(harness: &Harness<'_, App>) -> Option<Vec<usize>> {
    harness.state().document().selection().cloned()
}

fn slider_value(harness: &Harness<'_, App>) -> f64 {
    harness.get_by_role_and_label(Role::Slider, "Page width").accesskit_node().numeric_value().unwrap()
}

fn focus_slider(harness: &mut Harness<'_, App>) {
    harness.get_by_role_and_label(Role::Slider, "Page width").focus();
    harness.run();
}

/// A click with the pointer at `pos`.
fn click_at(harness: &mut Harness<'_, App>, pos: Pos2) {
    harness.hover_at(pos);
    harness.run();
    harness.drag_at(pos);
    harness.run();
    harness.drop_at(pos);
    harness.run();
}

fn top(harness: &Harness<'_, App>, role: Role, label: &str, nth: usize) -> f64 {
    harness.query_all_by_role_and_label(role, label).nth(nth).unwrap().accesskit_node().raw_bounds().unwrap().y0
}

/// A site of one page holding one paragraph 100 px wide, to click beside.
fn narrow_paragraph() -> Document {
    let mut site = slice_site();
    let mut p = Element::new(Tag::P, "Short").with_text("Hello");
    p.width = Length::Px(100.0);
    site.pages = vec![Page { slug: "index".into(), title: "Home".into(), body: vec![p], code: None }];
    Document::new(site)
}

#[test]
fn the_canvas_publishes_landmarks_the_heading_and_the_hero_but_not_the_decorative_image() {
    let mut harness = canvas("1024");
    for role in [Role::Banner, Role::Navigation, Role::Main, Role::ContentInfo] {
        assert!(harness.query_by_role(role).is_some(), "{role:?}");
    }
    let h1 = harness.get_by_role_and_label(Role::Heading, "Plain files you own");
    assert_eq!(h1.accesskit_node().level(), Some(1));
    harness.get_by_role_and_label(Role::Image, "A page being drawn on a canvas");
    harness.get_by_role_and_label(Role::Group, "Page at 1024 px");

    harness.state_mut().document_mut().set_page(1).unwrap();
    harness.run();
    assert!(harness.query_by_role(Role::Image).is_none(), "About's image is decorative");
    assert!(harness.query_by_label("Divider").is_none());
    harness.get_by_role_and_label(Role::Heading, "About");
}

#[test]
fn the_nodes_follow_the_tags_of_the_page() {
    let mut site = slice_site();
    site.pages[0].body = vec![
        Element::new(Tag::Section, "").with_children(vec![Element::new(Tag::Ul, "Items").with_children(vec![Element::new(Tag::Li, "One")])]),
        Element::new(Tag::Section, "Named"),
        Element::new(Tag::Button, ""),
    ];
    let (mut harness, _log) = editor();
    harness.state_mut().open_document(Document::new(site), None);
    harness.run();
    assert!(harness.query_by_role_and_label(Role::Region, "Named").is_some(), "a section with a name is a region");
    let areas = common::region_names();
    let others: Vec<String> =
        harness.query_all_by_role(Role::Region).filter_map(|n| n.accesskit_node().label()).filter(|l| !areas.contains(&l.as_str())).collect();
    assert_eq!(others, ["Named"], "the unnamed section is not a region");
    harness.get_by_role_and_label(Role::List, "Items");
    harness.get_by_role_and_label(Role::ListItem, "One");
    harness.get_by_role_and_label(Role::Button, "Button");
}

#[test]
fn at_1024_the_cards_share_a_top_edge_and_at_375_the_second_is_below_the_first() {
    let mut harness = canvas("1024");
    assert_eq!(harness.query_all_by_role_and_label(Role::Article, "Card").count(), 2);
    assert!((top(&harness, Role::Article, "Card", 0) - top(&harness, Role::Article, "Card", 1)).abs() < 0.01);
    harness.state_mut().set_canvas_width("375");
    harness.run();
    assert!(top(&harness, Role::Article, "Card", 1) > top(&harness, Role::Article, "Card", 0) + 10.0);
}

#[test]
fn a_pointer_click_selects_the_deepest_box_and_the_empty_page_clears_it() {
    let mut harness = canvas("375");
    harness.get_by_role_and_label(Role::Heading, "Plain files you own").click();
    harness.run();
    assert_eq!(selection(&harness), Some(H1.to_vec()));

    // An empty part of a page: beside a paragraph 100 px wide.
    harness.state_mut().open_document(narrow_paragraph(), None);
    harness.state_mut().set_canvas_width("375");
    harness.run();
    let page = harness.get_by_role_and_label(Role::Group, "Page at 375 px").rect();
    click_at(&mut harness, page.min + egui::vec2(5.0, 5.0));
    assert_eq!(selection(&harness), Some(vec![0]), "the paragraph");
    click_at(&mut harness, page.min + egui::vec2(page.width() - 10.0, 5.0));
    assert_eq!(selection(&harness), None, "beside it, on the page");
}

#[test]
fn accesskit_click_on_a_node_selects_it() {
    let mut harness = canvas("1024");
    harness.get_by_role_and_label(Role::Paragraph, "Draw a page, get HTML & CSS that reflows.").click_accesskit();
    harness.run();
    assert_eq!(selection(&harness), Some(INTRO.to_vec()));
    assert_eq!(
        harness.get_by_role_and_label(Role::Paragraph, "Draw a page, get HTML & CSS that reflows.").accesskit_node().is_selected(),
        Some(true)
    );
}

#[test]
fn the_handle_is_a_slider_with_a_value_a_range_and_a_step() {
    let mut harness = canvas("1024");
    let slider = harness.get_by_role_and_label(Role::Slider, "Page width");
    let node = slider.accesskit_node();
    assert_eq!(
        (node.numeric_value(), node.min_numeric_value(), node.max_numeric_value(), node.numeric_value_step()),
        (Some(1024.0), Some(240.0), Some(2560.0), Some(1.0))
    );
    focus_slider(&mut harness);
    press(&mut harness, Key::ArrowRight);
    assert_eq!(slider_value(&harness), 1025.0);
    harness.get_by_role_and_label(Role::Group, "Page at 1025 px");
    press(&mut harness, Key::PageDown);
    assert_eq!(slider_value(&harness), 1009.0);
    press(&mut harness, Key::ArrowLeft);
    assert_eq!(slider_value(&harness), 1008.0);
    press(&mut harness, Key::PageUp);
    assert_eq!(slider_value(&harness), 1024.0);
    press(&mut harness, Key::End);
    assert_eq!(slider_value(&harness), 2560.0);
    press(&mut harness, Key::ArrowRight);
    assert_eq!(slider_value(&harness), 2560.0, "not past the widest");
    press(&mut harness, Key::Home);
    assert_eq!(slider_value(&harness), 240.0);

    harness.get_by_role_and_label(Role::Slider, "Page width").increment_accesskit();
    harness.run();
    assert_eq!(slider_value(&harness), 241.0);
    harness.get_by_role_and_label(Role::Slider, "Page width").decrement_accesskit();
    harness.run();
    assert_eq!(slider_value(&harness), 240.0);
    harness.get_by_role_and_label(Role::Slider, "Page width").set_value_accesskit(900.0);
    harness.run();
    assert_eq!(slider_value(&harness), 900.0);
}

#[test]
fn dragging_the_handle_resizes_the_page_as_it_goes() {
    let mut harness = canvas("375");
    let rect = harness.get_by_role_and_label(Role::Slider, "Page width").rect();
    let start = rect.center();
    harness.hover_at(start);
    harness.run();
    harness.drag_at(start);
    harness.run();
    let mut last = 375.0;
    for step in 1..=4 {
        harness.hover_at(start - egui::vec2(20.0 * step as f32, 0.0));
        harness.run();
        let now = slider_value(&harness);
        assert!(now < last, "the page narrows while the handle is held: {now}");
        last = now;
    }
    harness.drop_at(start);
    harness.run();
    assert!(slider_value(&harness) >= 240.0);
}

#[test]
fn the_toolbar_sets_the_width_by_field_and_by_breakpoint() {
    let mut harness = canvas("1024");
    harness.get_by_role_and_label(Role::Button, "768 px (wide)").click();
    harness.run();
    assert_eq!(slider_value(&harness), 768.0);
    harness.get_by_role_and_label(Role::Button, "Smallest").click();
    harness.run();
    assert_eq!(slider_value(&harness), 240.0);
    harness.get_by_role_and_label(Role::SpinButton, "Width").click();
    harness.run();
    harness.key_press_modifiers(Modifiers::CTRL, Key::A);
    harness.run();
    for digit in ['6', '0', '0'] {
        harness.get_by_role_and_label(Role::SpinButton, "Width").type_text(&digit.to_string());
        harness.run();
    }
    press(&mut harness, Key::Enter);
    assert_eq!(slider_value(&harness), 600.0);
    assert!(harness.query_by_label_contains("%").is_some(), "the scale is in the toolbar");
}

#[test]
fn the_picker_and_the_width_are_one_thing() {
    let mut harness = canvas("800");
    select(&mut harness, &H1);
    assert_eq!(harness.get_by_role_and_label(Role::ComboBox, "Changes apply to").accesskit_node().value().as_deref(), Some("From 768 px (wide)"));
    harness.state_mut().set_canvas_width("500");
    harness.run();
    assert_eq!(harness.get_by_role_and_label(Role::ComboBox, "Changes apply to").accesskit_node().value().as_deref(), Some("All widths"));

    harness.state_mut().set_canvas_width("800");
    harness.run();
    harness.get_by_role_and_label(Role::ComboBox, "Changes apply to").click();
    harness.run();
    harness.get_by_role_and_label(Role::Button, "All widths").click();
    harness.run();
    assert_eq!(slider_value(&harness), 240.0);
    harness.get_by_role_and_label(Role::ComboBox, "Changes apply to").click();
    harness.run();
    harness.get_by_role_and_label(Role::Button, "From 768 px (wide)").click();
    harness.run();
    assert_eq!(slider_value(&harness), 768.0);
}

#[test]
fn tab_on_the_page_moves_the_selection_and_shift_tab_goes_back() {
    let mut harness = canvas("1024");
    select(&mut harness, &H1);
    harness.get_by_role_and_label(Role::Group, "Page at 1024 px").focus();
    harness.run();
    press(&mut harness, Key::Tab);
    assert_eq!(selection(&harness), Some(INTRO.to_vec()));
    press_with(&mut harness, Modifiers::SHIFT, Key::Tab);
    assert_eq!(selection(&harness), Some(H1.to_vec()));
    // It wraps: back from the first element goes to the last.
    select(&mut harness, &[0]);
    press_with(&mut harness, Modifiers::SHIFT, Key::Tab);
    assert_eq!(selection(&harness), Some(vec![2, 0]));
    press(&mut harness, Key::Tab);
    assert_eq!(selection(&harness), Some(vec![0]));
    // Enter goes to the Properties area; Esc clears the selection and goes to Layers.
    press(&mut harness, Key::Enter);
    assert_eq!(common::focused(&harness).as_deref(), Some("Properties"));
    harness.get_by_role_and_label(Role::Group, "Page at 1024 px").focus();
    harness.run();
    press(&mut harness, Key::Escape);
    assert_eq!(selection(&harness), None);
    assert_eq!(common::focused(&harness).as_deref(), Some("Layers"));
}

#[test]
fn a_command_that_changes_the_site_changes_the_canvas() {
    let mut harness = canvas("375");
    let intro = || harness.get_by_role_and_label(Role::Paragraph, "Draw a page, get HTML & CSS that reflows.").accesskit_node().raw_bounds().unwrap();
    let before = intro();
    assert!(before.x1 - before.x0 > 301.0, "as wide as its parent: {}", before.x1 - before.x0);
    harness.state_mut().document_mut().apply(Command::SetWidth { path: INTRO.to_vec(), length: Length::Px(300.0) }).unwrap();
    harness.run();
    let bounds = harness.get_by_role_and_label(Role::Paragraph, "Draw a page, get HTML & CSS that reflows.").accesskit_node().raw_bounds().unwrap();
    assert!((bounds.x1 - bounds.x0 - 300.0).abs() < 0.01, "300 px at zoom 1: {}", bounds.x1 - bounds.x0);
}

#[test]
fn a_page_wider_than_the_area_is_scaled_down_and_says_so() {
    let harness = canvas("1024");
    let page = harness.get_by_role_and_label(Role::Group, "Page at 1024 px").rect();
    assert!(page.width() < 1024.0);
    let percent = (page.width() / 1024.0 * 100.0).round();
    assert!(harness.query_by_label(&format!("{percent} %")).is_some(), "{percent} %");
}

#[test]
fn selecting_says_the_role_and_name_from_any_area() {
    let mut harness = canvas("1024");
    select(&mut harness, &H1);
    assert_eq!(harness.state().status(), "Selected: heading level 1, Title");
    assert!(harness.query_by_role_and_label(Role::Status, "Selected: heading level 1, Title").is_some());
    select(&mut harness, &[1, 2]);
    assert_eq!(harness.state().status(), "Selected: image, A page being drawn on a canvas");
    harness.state_mut().document_mut().select(None).unwrap();
    harness.run();
    assert_eq!(harness.state().status(), "Nothing selected.");
    // From the layer tree.
    harness.get_by_role_and_label(Role::TreeItem, "main Content").click();
    harness.run();
    assert_eq!(harness.state().status(), "Selected: main content, Content");
    // From the canvas.
    harness.get_by_role_and_label(Role::Heading, "Plain files you own").click_accesskit();
    harness.run();
    assert_eq!(harness.state().status(), "Selected: heading level 1, Title");
}

#[test]
fn a_command_keeps_its_own_words_in_the_status_line() {
    let mut harness = canvas("1024");
    select(&mut harness, &INTRO);
    assert!(harness.state().status().starts_with("Selected"));
    // The keyboard is in Layers (F6 twice), where Ctrl+D duplicates the element.
    press(&mut harness, Key::F6);
    press(&mut harness, Key::F6);
    press_with(&mut harness, Modifiers::CTRL, Key::D);
    assert_eq!(harness.state().status(), "Duplicated.", "the selection moved to the copy, and the command's words stay");
    assert_eq!(harness.state().document().site().pages[0].body[1].children.len(), 5, "it did duplicate");
}

#[test]
fn helper_lines_in_the_properties_are_body_size() {
    let mut harness = canvas("240");
    select(&mut harness, &H1);
    let body = harness.get_by_role(Role::Status).rect().height();
    let notes: Vec<f32> = harness.query_all_by_label("Same at every width.").map(|n| n.rect().height()).collect();
    assert!(!notes.is_empty());
    for height in notes {
        assert!((height - body).abs() < 0.5, "a helper line is {height} high, body text {body}");
    }
}

#[test]
fn a_layout_that_cannot_be_resolved_is_a_sentence_instead_of_the_page() {
    let mut site = slice_site();
    let stack = Stack { gap: f64::NAN, ..Stack::default() };
    site.pages[0].body = vec![Element::new(Tag::Div, "Broken").with_layout(Layout::Stack(stack))];
    let (mut harness, _log) = editor();
    harness.state_mut().open_document(Document::new(site), None);
    harness.run();
    assert!(harness.query_by_label_contains("The page can't be shown:").is_some());
    assert!(harness.query_by_role_and_label(Role::Group, "Page at 1024 px").is_none());
}

#[test]
fn the_width_from_the_command_line_must_be_240_to_2560() {
    let mut harness = canvas("800");
    assert_eq!(slider_value(&harness), 800.0);
    for bad in ["239", "2561", "wide", "", "NaN"] {
        harness.state_mut().set_canvas_width(bad);
        assert!(harness.state().status().starts_with("Couldn't use the width"), "{bad:?}: {}", harness.state().status());
    }
    harness.run();
    assert_eq!(slider_value(&harness), 800.0, "refused widths change nothing");
}

#[test]
fn another_document_opens_at_375_where_edits_apply_to_all_widths() {
    let mut harness = canvas("1024");
    harness.state_mut().open_document(Document::new(slice_site()), None);
    harness.run();
    assert_eq!(slider_value(&harness), 375.0);
}
