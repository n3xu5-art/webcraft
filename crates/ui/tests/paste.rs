//! #185b3, pasting text onto the page: Ctrl+V with no text field focused adds a Markdown element when the text reads as
//! Markdown and a paragraph when it doesn't, where Insert would put it; Edit › Paste as Text and Paste as Markdown say which;
//! a text field's paste stays the field's.

mod common;

use common::editor;
use common::slice::slice_site;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use webcraft_edit::Document;
use webcraft_model::{Element, MarkdownFlavour, Tag};
use webcraft_ui::{App, CommandRef};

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

fn paste(harness: &mut Harness<'_, App>, text: &str) {
    harness.event(egui::Event::Paste(text.to_owned()));
    harness.run();
}

fn count(harness: &Harness<'_, App>) -> usize {
    harness.state().document().open_page().unwrap().body[1].children.len()
}

#[test]
fn text_that_reads_as_markdown_is_pasted_as_a_markdown_element_after_the_pick() {
    let mut harness = open();
    let before = count(&harness);
    paste(&mut harness, "## Opening hours\n\n- Monday to Friday\n- **Closed** on Sunday\n");
    let el = selected(&harness);
    assert_eq!(el.tag, Tag::Markdown { flavour: MarkdownFlavour::Gfm, from: None }, "{}", harness.state().status());
    assert_eq!(el.text.as_deref(), Some("## Opening hours\n\n- Monday to Friday\n- **Closed** on Sunday"));
    assert_eq!(count(&harness), before + 1);
    assert_eq!(harness.state().document().selection().cloned(), Some(vec![1, 2]), "goes after the picked element");
    let status = harness.state().status();
    assert!(status.contains("Added: Markdown text") && status.contains("Paste as Text"), "{status}");
    // One paste is one undo step.
    assert!(harness.state_mut().document_mut().undo());
    assert_eq!(count(&harness), before);
}

#[test]
fn plain_text_is_pasted_as_a_paragraph_with_its_words_as_they_are() {
    let mut harness = open();
    paste(&mut harness, "We open at nine. Prices: 5 * 3 = 15.");
    let el = selected(&harness);
    assert_eq!(el.tag, Tag::P, "{}", harness.state().status());
    assert_eq!(el.text.as_deref(), Some("We open at nine. Prices: 5 * 3 = 15."));
    assert!(!harness.state().status().contains("Markdown"), "{}", harness.state().status());
}

#[test]
fn the_edit_menu_says_which_and_the_next_paste_follows_it() {
    let mut harness = open();
    let ctx = harness.ctx.clone();
    // Paste as Text keeps the marks as typed, in a paragraph.
    harness.state_mut().run_command(&ctx, &CommandRef::new("edit.paste_text"));
    harness.run();
    paste(&mut harness, "**not bold**");
    assert_eq!((selected(&harness).tag, selected(&harness).text.as_deref().map(str::to_owned)), (Tag::P, Some("**not bold**".to_owned())));
    // Paste as Markdown makes a Markdown element of plain words too.
    harness.state_mut().run_command(&ctx, &CommandRef::new("edit.paste_markdown"));
    harness.run();
    paste(&mut harness, "plain words");
    assert_eq!(selected(&harness).tag, Tag::Markdown { flavour: MarkdownFlavour::Gfm, from: None });
    // Both are in the Edit menu, and enabled.
    common::press(&mut harness, egui::Key::F10);
    common::press(&mut harness, egui::Key::ArrowRight);
    common::press(&mut harness, egui::Key::ArrowDown);
    let items = common::menu_items(&harness);
    for name in ["Paste as Text", "Paste as Markdown"] {
        assert!(items.iter().any(|(label, disabled)| label.starts_with(name) && !disabled), "{name} in {items:?}");
    }
}

#[test]
fn a_text_fields_paste_stays_the_fields() {
    let mut harness = open();
    let before = count(&harness);
    harness.get_by_role_and_label(Role::TextInput, "Name").focus();
    harness.run();
    paste(&mut harness, "# Not an element");
    assert_eq!(count(&harness), before, "{}", harness.state().status());
}

#[test]
fn an_empty_clipboard_says_so_and_adds_nothing() {
    let mut harness = open();
    let before = count(&harness);
    paste(&mut harness, "  \n");
    assert_eq!(count(&harness), before);
    assert!(harness.state().status().contains("no text"), "{}", harness.state().status());
}
