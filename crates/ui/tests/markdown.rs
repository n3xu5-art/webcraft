//! #185b in the editor: Insert → Text → Markdown text by keyboard places an element with a line to type over, its source is
//! edited in Properties' Markdown field (one stay in the field is one undo step), and export writes what it says.

mod common;

use common::editor;
use common::slice::slice_site;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use webcraft_edit::Document;
use webcraft_model::{Element, MarkdownFlavour, Tag};
use webcraft_ui::App;

const INTRO: [usize; 2] = [1, 1];

fn open() -> Harness<'static, App> {
    let (mut harness, _log) = editor();
    harness.state_mut().open_document(Document::new(slice_site()), None);
    harness.state_mut().document_mut().select(Some(INTRO.to_vec())).unwrap();
    harness.set_size(egui::vec2(1100.0, 1600.0));
    harness.run();
    harness
}

fn selected(harness: &Harness<'_, App>) -> Element {
    let doc = harness.state().document();
    let path = doc.selection().cloned().expect("a selection");
    let mut el = &doc.open_page().unwrap().body[path[0]];
    for i in &path[1..] {
        el = &el.children[*i];
    }
    el.clone()
}

fn html(harness: &Harness<'_, App>) -> String {
    webcraft_export::export(harness.state().document().site()).unwrap().into_iter().map(|f| f.contents).collect()
}

#[test]
fn markdown_text_is_inserted_from_the_text_menu_with_a_line_to_type_over() {
    let mut harness = open();
    common::insert_item(&mut harness, "Markdown text");
    let el = selected(&harness);
    assert_eq!(el.tag, Tag::Markdown { flavour: MarkdownFlavour::Gfm, from: None }, "{}", harness.state().status());
    assert!(el.text.as_deref().is_some_and(|t| t.contains("*Markdown*")), "{:?}", el.text);
    assert!(html(&harness).contains("<em>Markdown</em>"));
    // It starts as a column with a gap, which is what spaces its blocks on the page and on the canvas alike.
    let all = html(&harness);
    assert!(
        all.contains("<div class=\"markdown-text\">") && all.contains(".markdown-text {\n  display: flex;\n  flex-direction: column;\n  gap: 12px;"),
        "{all}"
    );
}

#[test]
fn the_markdown_field_edits_the_source_as_typed_and_one_stay_is_one_undo_step() {
    let mut harness = open();
    common::insert_item(&mut harness, "Markdown text");
    let start = selected(&harness).text.unwrap();
    harness.get_by_role_and_label(Role::MultilineTextInput, "Markdown").focus();
    harness.run();
    // The cursor starts at the end of the field: a new paragraph with a list.
    for text in ["\n\n- tea", "\n- coffee"] {
        harness.event(egui::Event::Text(text.to_owned()));
        harness.run();
    }
    let typed = selected(&harness).text.unwrap();
    assert_eq!(typed, format!("{start}\n\n- tea\n- coffee"));
    assert!(html(&harness).contains("<li>coffee</li>"), "{}", html(&harness));
    // No Text field beside it: the words are the Markdown.
    assert!(harness.query_by_label("Text").is_none());
    common::press(&mut harness, egui::Key::Tab);
    assert!(harness.state_mut().document_mut().undo());
    harness.run();
    assert_eq!(selected(&harness).text.unwrap(), start, "one stay in the field is one undo step");
}

#[test]
fn the_canvas_shows_what_the_markdown_says_not_its_marks() {
    let mut harness = open();
    common::insert_item(&mut harness, "Markdown text");
    // The canvas's node for it reads the words the page shows (#185b2): no asterisks, brackets or the link's address.
    let words = "Write Markdown here: bold, links and lists.";
    assert!(harness.query_by_label(words).is_some(), "no canvas node reads {words:?}");
    assert!(harness.query_by_label_contains("**bold**").is_none(), "the source reached the canvas's label");
}

/// Every piece of text the last frame painted, with whether it was in italics and underlined.
fn painted(harness: &Harness<'_, App>) -> Vec<(String, bool, bool)> {
    let mut out = Vec::new();
    for clipped in &harness.output().shapes {
        if let egui::epaint::Shape::Text(t) = &clipped.shape {
            for section in &t.galley.job.sections {
                let text = t.galley.job.text[section.byte_range.start.0..section.byte_range.end.0].to_owned();
                out.push((text, section.format.italics, section.format.underline.width > 0.0));
            }
        }
    }
    out
}

#[test]
fn the_canvas_paints_emphasis_in_italics_and_links_underlined_without_the_marks() {
    let mut harness = open();
    common::insert_item(&mut harness, "Markdown text");
    harness.run();
    let runs = painted(&harness);
    assert!(runs.iter().any(|(t, italic, _)| t == "Markdown" && *italic), "{runs:?}");
    assert!(runs.iter().any(|(t, _, underlined)| t == "links" && *underlined), "{runs:?}");
    // The asterisks around bold are gone (egui has one weight, so it joins the plain words around it).
    assert!(runs.iter().any(|(t, _, _)| t == " here: bold, "), "{runs:?}");
}
