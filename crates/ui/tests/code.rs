//! The code view: the page's HTML and the site's CSS as export writes them, read-only, with the
//! selected element's lines highlighted. On the slice site. The highlight is read from
//! `App::code_highlight`, the lines the panes paint behind their text.

mod common;

use common::slice::slice_site;
use common::{editor, focused_role, press};
use egui::Key;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_edit::{Command, Document};
use webcraft_export::Lines;
use webcraft_model::{Element, Href, Layout, Page, Rect, Tag};
use webcraft_ui::App;

const H1: [usize; 2] = [1, 0];
const FOOTER: [usize; 1] = [2];
const HTML: &str = "HTML (index.html)";
const CSS: &str = "CSS (style.css)";
const NO_STYLES: &str = "This element has no styles of its own.";

fn lines(first: usize, last: usize) -> Lines {
    Lines { first, last }
}

fn code_view() -> Harness<'static, App> {
    let (mut harness, _log) = editor();
    harness.state_mut().open_document(Document::new(slice_site()), None);
    harness.run();
    harness
}

fn select(harness: &mut Harness<'_, App>, path: Option<&[usize]>) {
    harness.state_mut().document_mut().select(path.map(<[usize]>::to_vec)).unwrap();
    harness.run();
}

fn selection(harness: &Harness<'_, App>) -> Option<Vec<usize>> {
    harness.state().document().selection().cloned()
}

fn text_of(harness: &Harness<'_, App>, label: &str) -> String {
    harness.get_by_role_and_label(Role::MultilineTextInput, label).accesskit_node().value().unwrap_or_default()
}

#[test]
fn the_two_panes_are_read_only_multi_line_text_fields_with_their_headings_as_names() {
    let harness = code_view();
    for (label, starts) in [(HTML, "<!doctype html>"), (CSS, "*, *::before")] {
        let pane = harness.get_by_role_and_label(Role::MultilineTextInput, label);
        assert!(pane.accesskit_node().is_read_only(), "{label} is read-only");
        assert!(text_of(&harness, label).starts_with(starts), "{label} shows its file");
    }
    // The text is what export writes, line for line.
    let files = webcraft_export::export(&slice_site()).unwrap();
    assert_eq!(text_of(&harness, HTML), files[0].contents);
    assert_eq!(text_of(&harness, CSS), files[2].contents);
    // The area says nothing else: no styles note without a selection.
    assert!(harness.query_by_label(NO_STYLES).is_none());
}

#[test]
fn selecting_the_heading_highlights_its_html_line_and_its_css_rule() {
    let mut harness = code_view();
    assert_eq!(harness.state().code_highlight(), (None, vec![]));
    select(&mut harness, Some(&H1));
    assert_eq!(harness.state().code_highlight(), (Some(lines(23, 23)), vec![lines(83, 85)]));
    assert!(harness.query_by_label(NO_STYLES).is_none());
    select(&mut harness, Some(&[0]));
    assert_eq!(harness.state().code_highlight(), (Some(lines(10, 21)), vec![lines(60, 68), lines(105, 110)]), "a class in two blocks has two ranges");
    select(&mut harness, None);
    assert_eq!(harness.state().code_highlight(), (None, vec![]));
}

#[test]
fn an_element_without_a_class_says_it_has_no_styles_and_highlights_no_css() {
    let mut harness = code_view();
    select(&mut harness, Some(&FOOTER));
    let (html, css) = harness.state().code_highlight();
    assert!(html.is_some());
    assert!(css.is_empty());
    harness.get_by_label(NO_STYLES);
    select(&mut harness, Some(&H1));
    assert!(harness.query_by_label(NO_STYLES).is_none());
}

#[test]
fn the_page_pane_follows_the_open_page() {
    let mut harness = code_view();
    harness.state_mut().document_mut().set_page(1).unwrap();
    harness.run();
    assert!(text_of(&harness, "HTML (about.html)").contains("<h1>About</h1>"));
    assert!(harness.query_by_role_and_label(Role::MultilineTextInput, HTML).is_none());
}

/// The middle of the row of the HTML pane that holds `needle`.
fn row_with(harness: &Harness<'_, App>, needle: &str) -> egui::Pos2 {
    let row = harness
        .query_all_by_role(Role::TextRun)
        .find(|n| n.accesskit_node().value().is_some_and(|v| v.contains(needle)))
        .unwrap_or_else(|| panic!("no row with {needle}"));
    let b = row.accesskit_node().raw_bounds().unwrap();
    egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32)
}

#[test]
fn clicking_html_line_23_selects_the_heading_and_a_css_click_selects_nothing() {
    let mut harness = code_view();
    // Selecting the heading scrolls the pane to line 23; then drop the selection and click it.
    select(&mut harness, Some(&H1));
    select(&mut harness, None);
    assert_eq!(selection(&harness), None);
    let at = row_with(&harness, "<h1 class=\"title\">");
    harness.hover_at(at);
    harness.run();
    harness.drag_at(at);
    harness.run();
    harness.drop_at(at);
    harness.run();
    assert_eq!(selection(&harness), Some(H1.to_vec()));
    assert_eq!(harness.state().code_highlight().0, Some(lines(23, 23)));

    // A click in the CSS pane changes nothing.
    select(&mut harness, Some(&[0]));
    let at = row_with(&harness, ".site-header {");
    harness.hover_at(at);
    harness.run();
    harness.drag_at(at);
    harness.run();
    harness.drop_at(at);
    harness.run();
    assert_eq!(focused_role(&harness), Some((Role::MultilineTextInput, CSS.to_owned())), "the click landed in the CSS pane");
    assert_eq!(selection(&harness), Some(vec![0]));
}

#[test]
fn moving_the_caret_onto_another_html_line_selects_that_lines_element() {
    let mut harness = code_view();
    harness.get_by_role_and_label(Role::MultilineTextInput, HTML).focus();
    harness.run();
    assert_eq!(focused_role(&harness), Some((Role::MultilineTextInput, HTML.to_owned())));
    assert_eq!(selection(&harness), None, "focusing selects nothing");
    // Down moves a row, and a long line may wrap into two: keep going until an element is reached.
    // Lines 1 to 9 are the head of the file, which no element owns.
    let mut presses = 0;
    while selection(&harness).is_none() && presses < 40 {
        press(&mut harness, Key::ArrowDown);
        presses += 1;
    }
    assert!(presses >= 9, "the head of the file selects nothing");
    assert_eq!(selection(&harness), Some(vec![0]), "line 10 opens the header");
    assert_eq!(harness.state().code_highlight().0, Some(lines(10, 21)));
    while selection(&harness) != Some(H1.to_vec()) && presses < 80 {
        press(&mut harness, Key::ArrowDown);
        presses += 1;
    }
    assert_eq!(selection(&harness), Some(H1.to_vec()), "line 23 is the heading, inside the main element");
}

#[test]
fn tab_moves_from_the_html_pane_to_the_css_pane() {
    let mut harness = code_view();
    harness.get_by_role_and_label(Role::MultilineTextInput, HTML).focus();
    harness.run();
    press(&mut harness, Key::Tab);
    assert_eq!(focused_role(&harness), Some((Role::MultilineTextInput, CSS.to_owned())));
}

#[test]
fn a_link_to_a_missing_page_replaces_the_panes_with_the_refusal() {
    let mut harness = code_view();
    let mut site = slice_site();
    site.pages = vec![Page {
        slug: "index".into(),
        title: "Home".into(),
        body: vec![Element::new(Tag::A { href: Href::Page("gone".into()) }, "").with_text("Gone")],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    }];
    harness.state_mut().open_document(Document::new(site), None);
    harness.run();
    harness.get_by_label("The page can't be written yet: page \"index\" links to \"gone\", which doesn't exist.");
    assert!(harness.query_by_role(Role::MultilineTextInput).is_none());
    harness.get_by_role_and_label(Role::Region, "Problems");
}

#[test]
fn a_drawing_that_is_not_laid_out_replaces_the_panes_with_the_refusal() {
    let mut harness = code_view();
    let mut site = slice_site();
    let mut inner = Element::new(Tag::Div, "Inner");
    inner.drawn = Some(Rect { x: 0.0, y: 0.0, w: 50.0, h: 20.0 });
    site.pages = vec![Page {
        slug: "index".into(),
        title: "Home".into(),
        body: vec![Element::new(Tag::Section, "Hero").with_layout(Layout::Free).with_children(vec![inner])],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    }];
    harness.state_mut().open_document(Document::new(site), None);
    harness.run();
    harness.get_by_label("The page can't be written yet: \"Hero\" on page \"index\" is drawn but not laid out yet; use Lay out on it first.");
    assert!(harness.query_by_role(Role::MultilineTextInput).is_none());
}

#[test]
fn a_command_that_changes_the_site_changes_the_text() {
    let mut harness = code_view();
    assert!(!text_of(&harness, HTML).contains("A new heading"));
    harness.state_mut().document_mut().apply(Command::SetText { path: H1.to_vec(), text: Some("A new heading".into()), group: None }).unwrap();
    harness.run();
    assert!(text_of(&harness, HTML).contains("<h1 class=\"title\">A new heading</h1>"));
    harness.state_mut().document_mut().undo();
    harness.run();
    assert!(!text_of(&harness, HTML).contains("A new heading"));
}
