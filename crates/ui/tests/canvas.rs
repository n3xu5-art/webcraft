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
    site.pages = vec![Page {
        slug: "index".into(),
        title: "Home".into(),
        body: vec![p],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    }];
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
    common::pick_by_pointer(&mut harness, "Changes apply to", "All widths");
    assert_eq!(slider_value(&harness), 240.0);
    common::pick_by_pointer(&mut harness, "Changes apply to", "From 768 px (wide)");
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
    // The status line: the window's own live region for the runtime's announcements is a status with no name.
    let body = harness.query_all_by_role(Role::Status).find(|n| n.accesskit_node().label().is_some()).expect("the status line").rect().height();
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

// ---- WC-23a: text on the canvas, by keyboard only ----

/// Ctrl as a keyboard sends it on Linux and Windows: `command` goes with it, and a text field reads that.
const SELECT_ALL: Modifiers = Modifiers { ctrl: true, command: true, alt: false, shift: false, mac_cmd: false };

const TITLE: &str = "Plain files you own";
const INTRO_TEXT: &str = "Draw a page, get HTML & CSS that reflows.";

fn text_of(harness: &Harness<'_, App>, path: &[usize]) -> Option<String> {
    let mut element = harness.state().document().site().pages[0].body.get(path[0])?;
    for i in &path[1..] {
        element = element.children.get(*i)?;
    }
    element.text.clone()
}

/// The page focused with `path` selected, as a person who tabbed there.
fn on_page(width: &str, path: &[usize]) -> Harness<'static, App> {
    let mut harness = canvas(width);
    select(&mut harness, path);
    harness.get_by_role_and_label(Role::Group, &format!("Page at {width} px")).focus();
    harness.run();
    harness
}

/// The editor on the page: a text input named for its element. (Properties has text inputs too, "Name" and "Words".)
fn editor_node<'a>(harness: &'a Harness<'_, App>) -> Option<egui_kittest::Node<'a>> {
    harness.query_all_by_role(Role::MultilineTextInput).find(|n| n.accesskit_node().label().is_some_and(|l| l.contains(": ")))
}

fn type_in_editor(harness: &mut Harness<'_, App>, text: &str) {
    editor_node(harness).expect("the editor is open").type_text(text);
    harness.run();
}

#[test]
fn enter_opens_the_editor_typing_and_enter_make_one_set_text_and_undo_restores_it() {
    let mut harness = on_page("1024", &H1);
    let revision = harness.state().document().revision();
    press(&mut harness, Key::Enter);
    assert!(editor_node(&harness).is_some(), "Enter on a heading opens the editor");
    assert_ne!(common::focused(&harness).as_deref(), Some("Properties"));
    type_in_editor(&mut harness, "!?");
    assert_eq!(harness.state().document().revision(), revision, "nothing is written while typing");
    press(&mut harness, Key::Enter);
    assert!(editor_node(&harness).is_none(), "Enter finishes");
    assert_eq!(text_of(&harness, &H1).as_deref(), Some("Plain files you own!?"));
    assert_eq!(harness.state().document().revision(), revision + 1, "one finished edit is one command");
    // Focus is back on the page, with the heading still selected.
    assert_eq!(selection(&harness), Some(H1.to_vec()));
    press_with(&mut harness, Modifiers::CTRL, Key::Z);
    assert_eq!(text_of(&harness, &H1).as_deref(), Some(TITLE), "one undo restores it");
    harness.get_by_role_and_label(Role::Heading, TITLE);
}

#[test]
fn escape_leaves_the_text_as_it_was() {
    let mut harness = on_page("1024", &H1);
    let revision = harness.state().document().revision();
    press(&mut harness, Key::Enter);
    type_in_editor(&mut harness, " and more");
    press(&mut harness, Key::Escape);
    assert!(editor_node(&harness).is_none());
    assert_eq!(text_of(&harness, &H1).as_deref(), Some(TITLE));
    assert_eq!(harness.state().document().revision(), revision);
    assert_eq!(selection(&harness), Some(H1.to_vec()), "Escape in the editor does not clear the selection");
}

#[test]
fn finishing_with_the_text_unchanged_writes_nothing() {
    let mut harness = on_page("1024", &H1);
    let revision = harness.state().document().revision();
    press(&mut harness, Key::Enter);
    type_in_editor(&mut harness, "x");
    press(&mut harness, Key::Backspace);
    press(&mut harness, Key::Enter);
    assert_eq!(harness.state().document().revision(), revision);
    assert_eq!(text_of(&harness, &H1).as_deref(), Some(TITLE));
}

#[test]
fn an_element_without_text_does_not_open_and_enter_goes_to_properties() {
    let mut harness = on_page("1024", &[0]);
    press(&mut harness, Key::Enter);
    assert!(editor_node(&harness).is_none(), "a header holds no text of its own");
    assert_eq!(common::focused(&harness).as_deref(), Some("Properties"));
    // An image holds no text either.
    let mut harness = on_page("1024", &[1, 2]);
    press(&mut harness, Key::Enter);
    assert!(editor_node(&harness).is_none());
}

#[test]
fn the_editor_is_a_text_input_with_the_elements_name_the_text_and_the_caret() {
    let mut harness = on_page("1024", &H1);
    press(&mut harness, Key::Enter);
    let node = harness.get_by_role_and_label(Role::MultilineTextInput, "Heading 1: Title");
    assert_eq!(node.accesskit_node().value().as_deref(), Some(TITLE));
    // The caret opens at the end; shift+Home selects back to the start, and the tree says so.
    let node = editor_node(&harness).unwrap();
    let binding = node.accesskit_node();
    assert!(binding.text_selection().expect("a caret is exposed").is_degenerate(), "a caret, nothing selected");
    press_with(&mut harness, Modifiers::SHIFT, Key::Home);
    let node = editor_node(&harness).unwrap();
    let binding = node.accesskit_node();
    let selection = binding.text_selection().expect("a selection is exposed");
    assert_eq!(selection.text(), TITLE);
}

#[test]
fn select_all_and_typing_replace_the_text_and_the_layout_follows_before_it_is_finished() {
    let mut harness = on_page("375", &INTRO);
    let paragraph = |harness: &Harness<'_, App>, label: &str| {
        let b = harness.get_by_role_and_label(Role::Paragraph, label).accesskit_node().raw_bounds().unwrap();
        b.y1 - b.y0
    };
    let before = paragraph(&harness, "Draw a page, get HTML & CSS that reflows.");
    press(&mut harness, Key::Enter);
    press_with(&mut harness, SELECT_ALL, Key::A);
    let long = "word ".repeat(80);
    type_in_editor(&mut harness, long.trim());
    let after = paragraph(&harness, long.trim());
    assert!(after > before * 2.0, "the paragraph grew while typing: {before} -> {after}");
    assert_eq!(text_of(&harness, &INTRO).as_deref(), Some("Draw a page, get HTML & CSS that reflows."), "the document waits for the end");
    press(&mut harness, Key::Enter);
    assert_eq!(text_of(&harness, &INTRO).as_deref(), Some(long.trim()));
}

#[test]
fn emptying_the_text_leaves_the_element_with_none_and_shift_enter_adds_no_line_break() {
    let mut harness = on_page("1024", &H1);
    press(&mut harness, Key::Enter);
    press_with(&mut harness, SELECT_ALL, Key::A);
    press(&mut harness, Key::Backspace);
    type_in_editor(&mut harness, "Hi");
    press_with(&mut harness, Modifiers::SHIFT, Key::Enter);
    assert!(editor_node(&harness).is_some(), "Shift+Enter does not finish");
    press(&mut harness, Key::Enter);
    assert_eq!(text_of(&harness, &H1).as_deref(), Some("Hi"), "no line break in it");
    press(&mut harness, Key::Enter);
    press_with(&mut harness, SELECT_ALL, Key::A);
    press(&mut harness, Key::Backspace);
    press(&mut harness, Key::Enter);
    assert_eq!(text_of(&harness, &H1), None);
}

#[test]
fn the_layer_tree_and_properties_show_the_new_text_at_once() {
    let mut harness = on_page("1024", &H1);
    press(&mut harness, Key::Enter);
    type_in_editor(&mut harness, " now");
    press(&mut harness, Key::Enter);
    harness.get_by_role_and_label(Role::Heading, "Plain files you own now");
    assert_eq!(harness.get_by_role_and_label(Role::MultilineTextInput, "Text").accesskit_node().value().as_deref(), Some("Plain files you own now"));
}

// ---------------------------------------------------------------------------------------------
// Moving elements (WC-23b): by Alt and the arrows, and by dragging.

fn body_of(harness: &Harness<'_, App>) -> Vec<Element> {
    harness.state().document().open_page().unwrap().body.clone()
}

/// The text (or the name) of each child of the main, as a short list to compare.
fn main_order(harness: &Harness<'_, App>) -> Vec<String> {
    let body = body_of(harness);
    let Some(main) = body.iter().find(|e| e.tag == Tag::Main) else { return Vec::new() };
    main.children.iter().map(|e| e.text.clone().unwrap_or_else(|| e.name.clone())).collect()
}

fn alt(harness: &mut Harness<'_, App>, key: Key) {
    press_with(harness, Modifiers::ALT, key);
}

#[test]
fn alt_down_and_up_move_the_selected_element_past_its_sibling_and_keep_it_selected() {
    let mut harness = on_page("1024", &H1);
    let before = harness.state().document().site().clone();
    alt(&mut harness, Key::ArrowDown);
    assert_eq!(&main_order(&harness)[..2], [INTRO_TEXT, TITLE]);
    assert_eq!(selection(&harness), Some(INTRO.to_vec()), "the heading is the second now, and still selected");
    assert_eq!(harness.state().status(), "Moved down.");
    // The canvas laid the page out again: the heading is below the paragraph.
    assert!(top(&harness, Role::Heading, TITLE, 0) > top(&harness, Role::Paragraph, INTRO_TEXT, 0));
    alt(&mut harness, Key::ArrowUp);
    assert_eq!(harness.state().document().site(), &before, "up puts it back");
    assert_eq!(harness.state().status(), "Moved up.");
}

#[test]
fn a_move_by_key_is_one_undo_step() {
    let mut harness = on_page("1024", &H1);
    let before = harness.state().document().site().clone();
    alt(&mut harness, Key::ArrowDown);
    press_with(&mut harness, Modifiers::CTRL, Key::Z);
    assert_eq!(harness.state().document().site(), &before);
}

#[test]
fn alt_up_on_the_first_and_alt_down_on_the_last_say_why_and_change_nothing() {
    let mut harness = on_page("1024", &H1);
    let revision = harness.state().document().revision();
    alt(&mut harness, Key::ArrowUp);
    assert_eq!(harness.state().document().revision(), revision);
    assert!(harness.state().status().contains("already the first"), "{}", harness.state().status());
    assert_eq!(selection(&harness), Some(H1.to_vec()));

    let mut harness = on_page("1024", &[1, 3]);
    let revision = harness.state().document().revision();
    alt(&mut harness, Key::ArrowDown);
    assert_eq!(harness.state().document().revision(), revision);
    assert!(harness.state().status().contains("already the last"), "{}", harness.state().status());
}

#[test]
fn alt_left_moves_the_element_out_of_its_container_to_just_after_it() {
    let mut harness = on_page("1024", &H1);
    alt(&mut harness, Key::ArrowLeft);
    assert_eq!(harness.state().status(), "Moved out.");
    assert_eq!(selection(&harness), Some(vec![2]), "it is on the page now, just after the main");
    let body = body_of(&harness);
    assert_eq!(body[2].text.as_deref(), Some(TITLE));
    assert_eq!(body[1].children.len(), 3, "the main has one child fewer");
}

#[test]
fn alt_left_at_the_top_level_says_so() {
    let mut harness = on_page("1024", &[1]);
    let revision = harness.state().document().revision();
    alt(&mut harness, Key::ArrowLeft);
    assert_eq!(harness.state().document().revision(), revision);
    assert!(harness.state().status().contains("already at the top level"), "{}", harness.state().status());
}

#[test]
fn alt_right_moves_the_element_into_the_one_before_it_as_its_last_child() {
    // The footer goes into the main.
    let mut harness = on_page("1024", &[2]);
    alt(&mut harness, Key::ArrowRight);
    assert_eq!(harness.state().status(), "Moved in.");
    assert_eq!(selection(&harness), Some(vec![1, 4]), "the last child of the main");
    assert_eq!(body_of(&harness).len(), 2);
    // And a card goes into the card before it.
    let mut harness = on_page("1024", &[1, 3, 1]);
    alt(&mut harness, Key::ArrowRight);
    assert_eq!(selection(&harness), Some(vec![1, 3, 0, 2]));
}

#[test]
fn alt_right_into_what_cannot_hold_it_says_why_and_changes_nothing() {
    // The paragraph can't go into the heading before it: a heading holds only words.
    let mut harness = on_page("1024", &INTRO);
    let revision = harness.state().document().revision();
    alt(&mut harness, Key::ArrowRight);
    assert_eq!(harness.state().document().revision(), revision);
    assert!(harness.state().status().contains("can't"), "{}", harness.state().status());
    assert_ne!(harness.state().status(), "Moved in.");
    assert_eq!(selection(&harness), Some(INTRO.to_vec()));
    // The cards can't go into the picture before them.
    let mut harness = on_page("1024", &[1, 3]);
    alt(&mut harness, Key::ArrowRight);
    assert!(harness.state().status().contains("an image can't hold"), "{}", harness.state().status());
    // Nothing before the first child to take it.
    let mut harness = on_page("1024", &H1);
    alt(&mut harness, Key::ArrowRight);
    assert!(harness.state().status().contains("no element before it"), "{}", harness.state().status());
}

#[test]
fn the_refusal_is_in_the_status_line_a_live_region() {
    let mut harness = on_page("1024", &H1);
    alt(&mut harness, Key::ArrowUp);
    // The status line: the window's own live region for the runtime's announcements is a status with no name.
    let status = harness.query_all_by_role(Role::Status).find(|n| n.accesskit_node().label().is_some()).expect("the status line");
    assert!(status.accesskit_node().label().is_some_and(|l| l.contains("already the first")));
    assert_eq!(status.accesskit_node().live(), egui::accesskit::Live::Polite);
}

#[test]
fn nothing_is_moved_while_the_text_editor_is_open_or_without_a_selection() {
    let mut harness = on_page("1024", &H1);
    press(&mut harness, Key::Enter);
    let revision = harness.state().document().revision();
    alt(&mut harness, Key::ArrowDown);
    assert_eq!(harness.state().document().revision(), revision);
    press(&mut harness, Key::Escape);

    let mut harness = canvas("1024");
    harness.state_mut().document_mut().select(None).unwrap();
    harness.get_by_role_and_label(Role::Group, "Page at 1024 px").focus();
    harness.run();
    alt(&mut harness, Key::ArrowDown);
    assert_eq!(harness.state().document().revision(), 0);
}

/// A drag with the pointer down from `from` to `to`, in steps, with `during` run at the end before the button goes up.
fn drag(harness: &mut Harness<'_, App>, from: Pos2, to: Pos2, during: impl FnOnce(&mut Harness<'_, App>)) {
    harness.hover_at(from);
    harness.run();
    harness.drag_at(from);
    harness.run();
    for step in 1..=6 {
        harness.hover_at(from + (to - from) * (step as f32 / 6.0));
        harness.run();
    }
    during(harness);
    harness.drop_at(to);
    harness.run();
}

/// A wide window, so the page at 1024 is not scaled down.
fn big(path: &[usize]) -> Harness<'static, App> {
    let (mut harness, _log) = editor();
    harness.set_size(egui::vec2(2000.0, 1800.0));
    harness.state_mut().open_document(Document::new(slice_site()), None);
    harness.state_mut().set_canvas_width("1024");
    harness.run();
    select(&mut harness, path);
    harness
}

fn centre(harness: &Harness<'_, App>, role: Role, label: &str) -> Pos2 {
    harness.get_by_role_and_label(role, label).rect().center()
}

#[test]
fn dragging_the_selected_heading_below_the_paragraph_moves_it_there_in_one_undo_step() {
    let mut harness = big(&H1);
    let before = harness.state().document().site().clone();
    let revision = harness.state().document().revision();
    let from = centre(&harness, Role::Heading, TITLE);
    let intro = harness.get_by_role_and_label(Role::Paragraph, INTRO_TEXT).rect();
    // The lower half of the paragraph: it can't hold a heading, so the main takes it, after the paragraph.
    let to = Pos2::new(intro.center().x, intro.bottom() - 3.0);
    drag(&mut harness, from, to, |_| {});
    assert_eq!(&main_order(&harness)[..2], [INTRO_TEXT, TITLE]);
    assert_eq!(selection(&harness), Some(INTRO.to_vec()), "still selected, in its new place");
    assert_eq!(harness.state().document().revision(), revision + 1, "one command");
    assert_eq!(harness.state().status(), "Moved.");
    press_with(&mut harness, Modifiers::CTRL, Key::Z);
    assert_eq!(harness.state().document().site(), &before, "one undo takes the drag back");
}

#[test]
fn dragging_into_a_container_puts_the_element_among_its_children() {
    let mut harness = big(&H1);
    let from = centre(&harness, Role::Heading, TITLE);
    // The first card's own paragraph can't hold a heading; the card (an article) can.
    let card = harness.query_all_by_role_and_label(Role::Article, "Card").next().expect("a card").rect();
    let to = Pos2::new(card.center().x, card.bottom() - 20.0);
    drag(&mut harness, from, to, |_| {});
    // The heading left the main, so the cards moved up one.
    assert_eq!(selection(&harness), Some(vec![1, 2, 0, 2]), "the last child of the first card");
    let body = body_of(&harness);
    assert_eq!(body[1].children[2].children[0].children[2].text.as_deref(), Some(TITLE));
}

#[test]
fn escape_while_dragging_cancels_and_letting_go_afterwards_changes_nothing() {
    let mut harness = big(&H1);
    let before = harness.state().document().site().clone();
    let revision = harness.state().document().revision();
    let from = centre(&harness, Role::Heading, TITLE);
    let intro = harness.get_by_role_and_label(Role::Paragraph, INTRO_TEXT).rect();
    let to = Pos2::new(intro.center().x, intro.bottom() - 3.0);
    drag(&mut harness, from, to, |harness| {
        harness.key_press(Key::Escape);
        harness.run();
        assert_eq!(harness.state().status(), "Move cancelled.");
    });
    assert_eq!(harness.state().document().site(), &before);
    assert_eq!(harness.state().document().revision(), revision);
    assert_eq!(selection(&harness), Some(H1.to_vec()), "Escape cancels the drag, not the selection");
}

#[test]
fn a_drag_of_a_few_pixels_is_a_click_not_a_move() {
    let mut harness = big(&H1);
    let revision = harness.state().document().revision();
    let from = centre(&harness, Role::Heading, TITLE);
    drag(&mut harness, from, from + egui::vec2(5.0, 3.0), |_| {});
    assert_eq!(harness.state().document().revision(), revision, "nothing moved");
    assert_eq!(selection(&harness), Some(H1.to_vec()), "it selects what is under the pointer, the heading");
    // Past egui's own click distance but under ours: still a click.
    let from = centre(&harness, Role::Heading, TITLE);
    drag(&mut harness, from, from + egui::vec2(7.0, 0.0), |_| {});
    assert_eq!(harness.state().document().revision(), revision);
    assert_eq!(selection(&harness), Some(H1.to_vec()));
}

#[test]
fn a_press_on_an_element_that_is_not_selected_does_not_move_it() {
    let mut harness = big(&H1);
    let revision = harness.state().document().revision();
    let from = centre(&harness, Role::Paragraph, INTRO_TEXT);
    let to = from + egui::vec2(0.0, 200.0);
    drag(&mut harness, from, to, |_| {});
    assert_eq!(harness.state().document().revision(), revision);
}

#[test]
fn dropping_where_nothing_takes_it_says_why_and_changes_nothing() {
    // A list item goes only in a list; over the main, nothing on the page holds it.
    let mut harness = big(&[0, 0, 0, 0]);
    let revision = harness.state().document().revision();
    let from = harness.get_by_role_and_label(Role::Link, "Home").rect().center();
    let to = centre(&harness, Role::Heading, TITLE);
    drag(&mut harness, from, to, |_| {});
    assert_eq!(harness.state().document().revision(), revision);
    assert!(harness.state().status().contains("It can't go there"), "{}", harness.state().status());
    assert_eq!(selection(&harness), Some(vec![0, 0, 0, 0]));
}

#[test]
fn dropping_where_it_already_is_changes_nothing() {
    let mut harness = big(&H1);
    let revision = harness.state().document().revision();
    let from = centre(&harness, Role::Heading, TITLE);
    let intro = harness.get_by_role_and_label(Role::Paragraph, INTRO_TEXT).rect();
    // The upper half of the paragraph: the main, before the paragraph, which is where the heading is.
    drag(&mut harness, from, Pos2::new(intro.center().x, intro.top() + 3.0), |_| {});
    assert_eq!(harness.state().document().revision(), revision);
    assert_eq!(harness.state().status(), "It stays where it was.");
}

#[test]
fn a_locked_element_on_a_handed_over_site_says_why_at_once_and_does_not_move() {
    let mut harness = locked_title();
    let revision = harness.state().document().revision();
    alt(&mut harness, Key::ArrowDown);
    assert_eq!(harness.state().document().revision(), revision, "Alt+Down is refused before it is tried");
    assert!(harness.state().status().contains("locked") && harness.state().status().contains("ask the designer"), "{}", harness.state().status());
    assert_eq!(selection(&harness), Some(H1.to_vec()));

    let mut harness = locked_title();
    let revision = harness.state().document().revision();
    let from = centre(&harness, Role::Heading, TITLE);
    let intro = harness.get_by_role_and_label(Role::Paragraph, INTRO_TEXT).rect();
    let to = Pos2::new(intro.center().x, intro.bottom() - 3.0);
    drag(&mut harness, from, to, |harness| {
        let status = harness.state().status();
        assert!(status.contains("locked") && status.contains("ask the designer"), "the reason is said while the pointer is still down: {status}");
        assert!(!status.starts_with("Dragging"), "{status}");
    });
    assert_eq!(harness.state().document().revision(), revision, "letting go does not move it");
    assert_eq!(selection(&harness), Some(H1.to_vec()));
    assert_eq!(&main_order(&harness)[..2], [TITLE, INTRO_TEXT]);
}

/// The slice site handed over, with the title locked, on a wide canvas.
fn locked_title() -> Harness<'static, App> {
    let mut site = slice_site();
    site.handover = true;
    site.pages[0].body[1].children[0].role = webcraft_model::Role::Locked;
    let (mut harness, _log) = editor();
    harness.set_size(egui::vec2(2000.0, 1800.0));
    harness.state_mut().open_document(Document::new(site), None);
    harness.state_mut().set_canvas_width("1024");
    harness.run();
    select(&mut harness, &H1);
    harness.get_by_role_and_label(Role::Group, "Page at 1024 px").focus();
    harness.run();
    harness
}

#[test]
fn the_layer_tree_follows_a_drag() {
    let mut harness = big(&H1);
    let from = centre(&harness, Role::Heading, TITLE);
    let intro = harness.get_by_role_and_label(Role::Paragraph, INTRO_TEXT).rect();
    drag(&mut harness, from, Pos2::new(intro.center().x, intro.bottom() - 3.0), |_| {});
    let rows = harness.query_all_by_role(Role::TreeItem).count();
    assert!(rows > 0, "the tree is still there");
    assert_eq!(selection(&harness), Some(INTRO.to_vec()));
}

// Size and spacing handles (WC-23c): the width and the padding, by H and the arrows, and by dragging.

const HEADER: [usize; 1] = [0];
const MAIN: [usize; 1] = [1];

fn shift_key(harness: &mut Harness<'_, App>, key: Key) {
    press_with(harness, Modifiers::SHIFT, key);
}

fn element(harness: &Harness<'_, App>, path: &[usize]) -> Element {
    let mut element = harness.state().document().site().pages[0].body.get(path[0]).cloned().expect("an element");
    for i in &path[1..] {
        element = element.children.get(*i).cloned().expect("an element");
    }
    element
}

/// The padding of the header's layout at "wide" (an override of its own), top, right, bottom, left.
fn header_padding_wide(harness: &Harness<'_, App>) -> [f64; 4] {
    match element(harness, &HEADER).at.get("wide").and_then(|o| o.layout.clone()) {
        Some(Layout::Stack(s)) => s.padding,
        other => panic!("the header has a stack at wide, not {other:?}"),
    }
}

fn base_padding(harness: &Harness<'_, App>, path: &[usize]) -> [f64; 4] {
    match element(harness, path).layout {
        Layout::Stack(s) => s.padding,
        other => panic!("a stack, not {other:?}"),
    }
}

fn h(harness: &mut Harness<'_, App>, times: usize) {
    for _ in 0..times {
        press(harness, Key::H);
    }
}

#[test]
fn h_goes_to_the_width_handle_and_the_arrows_enter_and_undo_change_it_at_the_breakpoint_viewed() {
    let mut harness = on_page("1024", &INTRO);
    let before = harness.state().document().site().clone();
    let revision = harness.state().document().revision();
    h(&mut harness, 1);
    assert!(harness.state().status().starts_with("Width handle width: max 640 px."), "{}", harness.state().status());
    assert_eq!(harness.state().document().revision(), revision, "going to it changes nothing");
    press(&mut harness, Key::ArrowRight);
    press(&mut harness, Key::ArrowRight);
    assert_eq!(harness.state().status(), "width: max 642 px");
    shift_key(&mut harness, Key::ArrowRight);
    assert_eq!(harness.state().status(), "width: max 650 px");
    shift_key(&mut harness, Key::ArrowLeft);
    press(&mut harness, Key::ArrowLeft);
    assert_eq!(harness.state().status(), "width: max 641 px");
    // The slider node says the same.
    let node = harness.get_by_role_and_label(Role::Slider, "Width handle").accesskit_node();
    assert_eq!(node.numeric_value(), Some(641.0));
    assert_eq!(harness.state().document().revision(), revision, "nothing is written until Enter");
    press(&mut harness, Key::Enter);
    assert_eq!(harness.state().document().revision(), revision + 1, "one command");
    assert_eq!(harness.state().status(), "width: max 641 px");
    let intro = element(&harness, &INTRO);
    assert_eq!(intro.width, Length::Max(640.0), "all widths keep their value");
    assert_eq!(intro.at.get("wide").and_then(|o| o.width), Some(Length::Max(641.0)), "the breakpoint viewed has the new one");
    press_with(&mut harness, Modifiers::CTRL, Key::Z);
    assert_eq!(harness.state().document().site(), &before, "one undo");
}

#[test]
fn at_all_widths_the_width_handle_writes_the_width_itself() {
    let mut harness = on_page("375", &INTRO);
    h(&mut harness, 1);
    shift_key(&mut harness, Key::ArrowLeft);
    press(&mut harness, Key::Enter);
    let intro = element(&harness, &INTRO);
    assert_eq!(intro.width, Length::Max(632.0));
    assert!(intro.at.is_empty(), "no override");
}

#[test]
fn a_fixed_width_stays_fixed_and_a_natural_one_becomes_fill_up_to() {
    let mut harness = on_page("375", &H1);
    assert_eq!(element(&harness, &H1).width, Length::Auto);
    h(&mut harness, 1);
    press(&mut harness, Key::ArrowLeft);
    press(&mut harness, Key::Enter);
    let Length::Max(n) = element(&harness, &H1).width else { panic!("fill up to") };
    assert!(n > 0.0);
    // Properties shows it the same way.
    let mut fixed = canvas("375");
    let mut site = fixed.state().document().site().clone();
    site.pages[0].body[1].children[1].width = Length::Px(300.0);
    fixed.state_mut().open_document(Document::new(site), None);
    fixed.state_mut().set_canvas_width("375");
    fixed.run();
    select(&mut fixed, &INTRO);
    fixed.get_by_role_and_label(Role::Group, "Page at 375 px").focus();
    fixed.run();
    h(&mut fixed, 1);
    press(&mut fixed, Key::ArrowRight);
    assert_eq!(fixed.state().status(), "width: 301 px");
    press(&mut fixed, Key::Enter);
    assert_eq!(element(&fixed, &INTRO).width, Length::Px(301.0));
}

#[test]
fn escape_puts_the_value_back_and_leaves_the_handle() {
    let mut harness = on_page("1024", &INTRO);
    let before = harness.state().document().site().clone();
    let revision = harness.state().document().revision();
    h(&mut harness, 1);
    shift_key(&mut harness, Key::ArrowRight);
    press(&mut harness, Key::Escape);
    assert_eq!(harness.state().status(), "Size change cancelled.");
    assert_eq!(harness.state().document().site(), &before);
    assert_eq!(harness.state().document().revision(), revision);
    assert_eq!(selection(&harness), Some(INTRO.to_vec()), "Escape cancelled the change, not the selection");
    // The arrows no longer change anything, and Enter is the page's again.
    press(&mut harness, Key::ArrowRight);
    assert_eq!(harness.state().document().revision(), revision);
}

#[test]
fn enter_without_a_change_says_so_and_writes_nothing() {
    let mut harness = on_page("1024", &INTRO);
    let revision = harness.state().document().revision();
    h(&mut harness, 1);
    press(&mut harness, Key::Enter);
    assert_eq!(harness.state().status(), "Nothing changed.");
    assert_eq!(harness.state().document().revision(), revision);
    // Back to where it began: moved and put back is no change either.
    h(&mut harness, 1);
    press(&mut harness, Key::ArrowRight);
    press(&mut harness, Key::ArrowLeft);
    press(&mut harness, Key::Enter);
    assert_eq!(harness.state().document().revision(), revision);
}

#[test]
fn each_padding_handle_changes_its_side_at_the_breakpoint_viewed() {
    // The header has a layout of its own at "wide": padding 16, 32, 16, 32.
    let mut harness = on_page("1024", &HEADER);
    let before = harness.state().document().site().clone();
    let revision = harness.state().document().revision();
    // H, H: the top. Down makes it more.
    h(&mut harness, 2);
    assert!(harness.state().status().starts_with("Padding top handle padding-top: 16 px."), "{}", harness.state().status());
    for _ in 0..3 {
        press(&mut harness, Key::ArrowDown);
    }
    assert_eq!(harness.state().status(), "padding-top: 19 px");
    press(&mut harness, Key::Enter);
    assert_eq!(header_padding_wide(&harness), [19.0, 32.0, 16.0, 32.0]);
    // The right: Left makes it more, Shift 8.
    h(&mut harness, 3);
    assert!(harness.state().status().starts_with("Padding right handle padding-right: 32 px."), "{}", harness.state().status());
    shift_key(&mut harness, Key::ArrowLeft);
    press(&mut harness, Key::Enter);
    assert_eq!(header_padding_wide(&harness), [19.0, 40.0, 16.0, 32.0]);
    // The bottom: Up makes it more.
    h(&mut harness, 4);
    assert!(harness.state().status().starts_with("Padding bottom handle"), "{}", harness.state().status());
    press(&mut harness, Key::ArrowUp);
    press(&mut harness, Key::Enter);
    assert_eq!(header_padding_wide(&harness), [19.0, 40.0, 17.0, 32.0]);
    // The left: Right makes it more, Left less.
    h(&mut harness, 5);
    assert!(harness.state().status().starts_with("Padding left handle"), "{}", harness.state().status());
    press(&mut harness, Key::ArrowRight);
    press(&mut harness, Key::ArrowRight);
    press(&mut harness, Key::ArrowLeft);
    press(&mut harness, Key::Enter);
    assert_eq!(header_padding_wide(&harness), [19.0, 40.0, 17.0, 33.0]);
    assert_eq!(harness.state().document().revision(), revision + 4, "one command each");
    // Nothing else of the header changed: the base layout, and the other override's fields.
    let (was, now) = (element_in(&before, &HEADER), element(&harness, &HEADER));
    assert_eq!(was.layout, now.layout, "all widths are untouched");
    for _ in 0..4 {
        press_with(&mut harness, Modifiers::CTRL, Key::Z);
    }
    assert_eq!(harness.state().document().site(), &before);
}

fn element_in(site: &webcraft_model::Site, path: &[usize]) -> Element {
    let mut element = site.pages[0].body[path[0]].clone();
    for i in &path[1..] {
        element = element.children[*i].clone();
    }
    element
}

#[test]
fn at_all_widths_padding_is_set_on_the_layout_and_a_value_cannot_go_below_nothing() {
    let mut harness = on_page("375", &MAIN);
    assert_eq!(base_padding(&harness, &MAIN), [16.0; 4]);
    h(&mut harness, 2);
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::Enter);
    assert_eq!(base_padding(&harness, &MAIN), [17.0, 16.0, 16.0, 16.0]);
    assert!(element(&harness, &MAIN).at.is_empty());
    // Nothing below 0.
    h(&mut harness, 2);
    shift_key(&mut harness, Key::ArrowUp);
    shift_key(&mut harness, Key::ArrowUp);
    shift_key(&mut harness, Key::ArrowUp);
    assert_eq!(harness.state().status(), "padding-top: 0 px");
    press(&mut harness, Key::Enter);
    assert_eq!(base_padding(&harness, &MAIN)[0], 0.0);
}

#[test]
fn h_goes_on_through_the_handles_and_off_the_end_and_shift_h_goes_back() {
    let mut harness = on_page("1024", &HEADER);
    h(&mut harness, 5);
    assert!(harness.state().status().starts_with("Padding left handle"));
    h(&mut harness, 1);
    assert_eq!(harness.state().status(), "Size handles off.");
    press_with(&mut harness, Modifiers::SHIFT, Key::H);
    assert!(harness.state().status().starts_with("Padding left handle"), "back from nothing is the last");
    press_with(&mut harness, Modifiers::SHIFT, Key::H);
    assert!(harness.state().status().starts_with("Padding bottom handle"));
    assert_eq!(harness.state().document().revision(), 0);
}

#[test]
fn going_on_to_another_handle_keeps_what_was_changed() {
    let mut harness = on_page("1024", &HEADER);
    h(&mut harness, 2);
    press(&mut harness, Key::ArrowDown);
    h(&mut harness, 1);
    assert_eq!(header_padding_wide(&harness)[0], 17.0);
    assert_eq!(harness.state().document().revision(), 1);
    assert!(harness.state().status().starts_with("padding-top: 17 px. Padding right handle"), "{}", harness.state().status());
}

#[test]
fn an_element_with_no_layout_has_a_width_handle_and_no_padding_one() {
    let mut harness = on_page("1024", &INTRO);
    h(&mut harness, 1);
    assert!(harness.query_by_role_and_label(Role::Slider, "Width handle").is_some());
    assert!(harness.query_by_role_and_label(Role::Slider, "Padding top handle").is_none());
    h(&mut harness, 1);
    assert_eq!(harness.state().status(), "Size handles off.", "the next one is none");
}

#[test]
fn no_handles_without_a_selection_or_while_the_text_is_edited() {
    let mut harness = canvas("1024");
    harness.get_by_role_and_label(Role::Group, "Page at 1024 px").focus();
    harness.run();
    let said = harness.state().status().to_owned();
    h(&mut harness, 1);
    assert_eq!(harness.state().status(), said, "nothing said");
    assert!(harness.query_by_role_and_label(Role::Slider, "Width handle").is_none());
    let mut harness = on_page("1024", &H1);
    press(&mut harness, Key::Enter);
    assert!(editor_node(&harness).is_some());
    assert!(harness.query_by_role_and_label(Role::Slider, "Width handle").is_none(), "the editor has the page");
}

#[test]
fn selecting_another_element_drops_a_change_not_yet_kept() {
    let mut harness = on_page("1024", &INTRO);
    h(&mut harness, 1);
    press(&mut harness, Key::ArrowRight);
    // Another selection ends it, and what was typed is dropped.
    press(&mut harness, Key::Tab);
    assert_ne!(selection(&harness), Some(INTRO.to_vec()));
    assert_eq!(harness.state().document().revision(), 0);
    press(&mut harness, Key::ArrowRight);
    assert_eq!(harness.state().document().revision(), 0);
}

/// The grip of a handle, found in the tree where the pointer has to be aimed.
fn grip(harness: &Harness<'_, App>, label: &str) -> Pos2 {
    centre(harness, Role::Slider, label)
}

#[test]
fn dragging_the_width_handle_lays_the_page_out_as_it_goes_and_lets_go_in_one_undo_step() {
    let mut harness = big(&INTRO);
    harness.state_mut().document_mut().select(Some(INTRO.to_vec())).unwrap();
    harness.run();
    let before = harness.state().document().site().clone();
    let revision = harness.state().document().revision();
    let wide = harness.get_by_role_and_label(Role::Paragraph, INTRO_TEXT).rect().width();
    let from = grip(&harness, "Width handle");
    let to = from + egui::vec2(40.0, 0.0);
    drag(&mut harness, from, to, |harness| {
        assert_eq!(harness.state().document().revision(), revision, "nothing is written before it is let go");
        let now = harness.get_by_role_and_label(Role::Paragraph, INTRO_TEXT).rect().width();
        assert!((now - wide - 40.0).abs() < 1.5, "the page follows the pointer: {wide} then {now}");
    });
    assert_eq!(harness.state().document().revision(), revision + 1, "one command");
    assert_eq!(harness.state().status(), "width: max 680 px");
    assert_eq!(element(&harness, &INTRO).at.get("wide").and_then(|o| o.width), Some(Length::Max(680.0)), "at the breakpoint viewed");
    assert_eq!(element(&harness, &INTRO).width, Length::Max(640.0));
    assert_eq!(selection(&harness), Some(INTRO.to_vec()));
    press_with(&mut harness, Modifiers::CTRL, Key::Z);
    assert_eq!(harness.state().document().site(), &before);
}

#[test]
fn dragging_a_padding_handle_changes_that_side_and_escape_while_dragging_cancels() {
    let mut harness = big(&HEADER);
    let before = harness.state().document().site().clone();
    let revision = harness.state().document().revision();
    // The grips of the padding are shown while the pointer is over the element.
    let header = harness.get_by_role_and_label(Role::Banner, "Site header").rect();
    harness.hover_at(header.center());
    harness.run();
    let from = grip(&harness, "Padding left handle");
    drag(&mut harness, from, from + egui::vec2(10.0, 0.0), |_| {});
    assert_eq!(harness.state().document().revision(), revision + 1);
    assert_eq!(header_padding_wide(&harness), [16.0, 32.0, 16.0, 42.0]);
    assert_eq!(harness.state().status(), "padding-left: 42 px");
    press_with(&mut harness, Modifiers::CTRL, Key::Z);
    assert_eq!(harness.state().document().site(), &before);

    harness.hover_at(header.center());
    harness.run();
    let from = grip(&harness, "Padding top handle");
    drag(&mut harness, from, from + egui::vec2(0.0, 12.0), |harness| {
        harness.key_press(Key::Escape);
        harness.run();
        assert_eq!(harness.state().status(), "Size change cancelled.");
    });
    assert_eq!(harness.state().document().site(), &before);
    assert_eq!(selection(&harness), Some(HEADER.to_vec()));
}

#[test]
fn a_press_on_a_handle_that_does_not_move_changes_nothing() {
    let mut harness = big(&INTRO);
    let revision = harness.state().document().revision();
    let from = grip(&harness, "Width handle");
    drag(&mut harness, from, from, |_| {});
    assert_eq!(harness.state().document().revision(), revision);
}

#[test]
fn a_handle_is_a_slider_node_with_a_value_a_range_and_a_step() {
    let mut harness = on_page("1024", &INTRO);
    let revision = harness.state().document().revision();
    // The handle's node is in the tree whenever the element is selected, with a value, a range and a step.
    let node = harness.get_by_role_and_label(Role::Slider, "Width handle").accesskit_node();
    assert_eq!(
        (node.numeric_value(), node.min_numeric_value(), node.max_numeric_value(), node.numeric_value_step()),
        (Some(640.0), Some(0.0), Some(10_000.0), Some(1.0))
    );
    harness.get_by_role_and_label(Role::Slider, "Width handle").click_accesskit();
    harness.run();
    assert_eq!(harness.state().document().revision(), revision, "a click is no change");
}

/// A page holding a form with one of each control the canvas draws (issue #39).
fn form_controls() -> Document {
    use webcraft_model::InputKind;
    let input = |kind, name: &str| {
        let tag = Tag::Input {
            kind,
            name: name.to_lowercase(),
            id: None,
            required: false,
            placeholder: None,
            value: None,
            min: None,
            max: None,
            from: None,
        };
        Element::new(tag, name)
    };
    let mut email = input(InputKind::Email, "Email field");
    if let Tag::Input { placeholder, .. } = &mut email.tag {
        *placeholder = Some("you@example.org".into());
    }
    let area =
        Element::new(Tag::Textarea { name: "message".into(), id: None, required: false, placeholder: None, value: None, from: None }, "Message area");
    let choice = Element::new(Tag::Select { name: "colour".into(), id: None, required: false, from: None, rows: None }, "Colour choice")
        .with_children(vec![Element::new(Tag::SelectOption { value: "red".into() }, "Red").with_text("Red")]);
    let form = Element::new(Tag::Form { action: String::new(), flow: None }, "Form").with_children(vec![
        email,
        area,
        choice,
        input(InputKind::Checkbox, "Agree box"),
        input(InputKind::Radio, "Plan radio"),
        Element::new(Tag::Submit, "Send button").with_text("Send"),
    ]);
    let mut site = slice_site();
    site.pages = vec![Page {
        slug: "index".into(),
        title: "Home".into(),
        body: vec![form],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    }];
    Document::new(site)
}

#[test]
fn each_form_control_has_a_box_on_the_canvas_and_is_reached_by_keyboard() {
    let (mut harness, _log) = editor();
    harness.state_mut().open_document(form_controls(), None);
    harness.state_mut().set_canvas_width("1024");
    harness.run();
    let controls = [
        (Role::TextInput, "Email field"),
        (Role::MultilineTextInput, "Message area"),
        (Role::ComboBox, "Colour choice"),
        (Role::CheckBox, "Agree box"),
        (Role::RadioButton, "Plan radio"),
        (Role::Button, "Send"),
    ];
    for (role, label) in controls {
        let node = harness.query_all_by_role_and_label(role, label).next().unwrap_or_else(|| panic!("no {role:?} {label:?} on the canvas"));
        let b = node.accesskit_node().raw_bounds().unwrap();
        assert!(b.x1 - b.x0 > 0.0 && b.y1 - b.y0 > 0.0, "{label} has an empty box: {b:?}");
    }
    // Tab on the page goes from the form through each control in turn.
    select(&mut harness, &[0]);
    harness.get_by_role_and_label(Role::Group, "Page at 1024 px").focus();
    harness.run();
    for i in 0..controls.len() {
        press(&mut harness, Key::Tab);
        assert_eq!(selection(&harness), Some(vec![0, i]), "after {} presses of Tab", i + 1);
    }
}

/// Issue #58: assistive technology moves a size handle with the slider's own actions. Each is one command, one undo step,
/// and is said in the status line.
#[test]
fn a_handles_increment_decrement_and_set_value_actions_are_one_command_each() {
    let mut harness = on_page("1024", &INTRO);
    let wide = |harness: &Harness<'_, App>| element(harness, &INTRO).at.get("wide").and_then(|o| o.width);
    let before = harness.state().document().site().clone();
    let revision = harness.state().document().revision();

    harness.get_by_role_and_label(Role::Slider, "Width handle").increment_accesskit();
    harness.run();
    assert_eq!(harness.state().document().revision(), revision + 1, "one command");
    assert_eq!(wide(&harness), Some(Length::Max(641.0)), "one step more");
    assert_eq!(harness.state().status(), "width: max 641 px");
    press_with(&mut harness, Modifiers::CTRL, Key::Z);
    assert_eq!(harness.state().document().site(), &before, "one undo");

    harness.get_by_role_and_label(Role::Slider, "Width handle").decrement_accesskit();
    harness.run();
    assert_eq!(wide(&harness), Some(Length::Max(639.0)), "one step less");
    assert_eq!(harness.state().status(), "width: max 639 px");
    press_with(&mut harness, Modifiers::CTRL, Key::Z);
    assert_eq!(harness.state().document().site(), &before, "one undo");

    harness.get_by_role_and_label(Role::Slider, "Width handle").set_value_accesskit(700.0);
    harness.run();
    assert_eq!(wide(&harness), Some(Length::Max(700.0)), "the value named");
    assert_eq!(harness.state().status(), "width: max 700 px");
    let node = harness.get_by_role_and_label(Role::Slider, "Width handle").accesskit_node();
    assert_eq!(node.numeric_value(), Some(700.0), "the node says the new value");
    press_with(&mut harness, Modifiers::CTRL, Key::Z);
    assert_eq!(harness.state().document().site(), &before, "one undo");
    assert_eq!(harness.state().document().revision(), revision + 6, "three commands and three undos");
}

/// The same actions on a padding handle change that side only. The padding handles are offered only while the pointer
/// is near the element or a handle is in use, so the pointer rests on the header first.
#[test]
fn a_padding_handles_actions_change_its_side() {
    let mut harness = on_page("1024", &HEADER);
    let before = harness.state().document().site().clone();
    let header = harness.get_by_role_and_label(Role::Slider, "Width handle").rect().left_center() + egui::vec2(-40.0, 0.0);
    harness.hover_at(header);
    harness.run();
    harness.get_by_role_and_label(Role::Slider, "Padding top handle").increment_accesskit();
    harness.run();
    assert_eq!(header_padding_wide(&harness), [17.0, 32.0, 16.0, 32.0]);
    assert_eq!(harness.state().status(), "padding-top: 17 px");
    harness.get_by_role_and_label(Role::Slider, "Padding left handle").set_value_accesskit(0.0);
    harness.run();
    assert_eq!(header_padding_wide(&harness), [17.0, 32.0, 16.0, 0.0]);
    harness.get_by_role_and_label(Role::Slider, "Padding left handle").decrement_accesskit();
    harness.run();
    assert_eq!(header_padding_wide(&harness), [17.0, 32.0, 16.0, 0.0], "not below nothing");
    press_with(&mut harness, Modifiers::CTRL, Key::Z);
    press_with(&mut harness, Modifiers::CTRL, Key::Z);
    assert_eq!(harness.state().document().site(), &before, "two commands, two undos");
}
