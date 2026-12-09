//! Code islands and page code in the editor: the canvas box and its node, Insert → Code island…,
//! the Properties fields, the page's own code section, the words of the two problems, and the
//! export's report of what stays behind. Driven by keyboard where the brief says so, with the
//! accessibility check on.

mod common;

use std::path::PathBuf;

use common::{editor, focused_role, press, press_with};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_edit::{Command, Document};
use webcraft_export::tailwind::Unmapped;
use webcraft_model::{Alt, Element, IslandSyntax, MAX_ISLAND_BYTES, PageCode, Tag};
use webcraft_ui::{Answer, App};

const SOURCE: &str = "{items.map(item => <li key={item}>{item}</li>)}";

fn island(syntax: IslandSyntax, source: &str, name: &str) -> Element {
    Element::new(Tag::Island { syntax, source: source.to_owned() }, name)
}

/// A new site whose main holds a heading and a JSX island called "Items".
fn with_island() -> Harness<'static, App> {
    let (harness, _log) = editor_with_island();
    harness
}

fn editor_with_island() -> (Harness<'static, App>, std::rc::Rc<std::cell::RefCell<common::Log>>) {
    let (mut harness, log) = editor();
    harness.set_size(egui::vec2(1100.0, 1700.0));
    let mut doc = Document::new(webcraft_ui::blank_site());
    doc.apply(Command::Add { parent: vec![0], index: 0, element: Element::new(Tag::Heading(1), "Title").with_text("Welcome") }).unwrap();
    doc.apply(Command::Add { parent: vec![0], index: 1, element: island(IslandSyntax::Jsx, SOURCE, "Items") }).unwrap();
    harness.state_mut().open_document(doc, None);
    harness.state_mut().set_canvas_width("240");
    harness.run();
    (harness, log)
}

fn select(harness: &mut Harness<'_, App>, path: &[usize]) {
    harness.state_mut().document_mut().select(Some(path.to_vec())).unwrap();
    harness.run();
}

fn tag_at(harness: &Harness<'_, App>, path: &[usize]) -> Tag {
    let (last, parents) = path.split_last().unwrap();
    let mut list = &harness.state().document().open_page().unwrap().body;
    for index in parents {
        list = &list[*index].children;
    }
    list[*last].tag.clone()
}

fn source_at(harness: &Harness<'_, App>, path: &[usize]) -> String {
    match tag_at(harness, path) {
        Tag::Island { source, .. } => source,
        other => panic!("not an island: {other:?}"),
    }
}

fn page_code(harness: &Harness<'_, App>) -> Option<PageCode> {
    harness.state().document().open_page().unwrap().code.clone()
}

/// Presses Tab until the keyboard is on the control with this role and name.
fn tab_to(harness: &mut Harness<'_, App>, role: Role, name: &str) {
    for _ in 0..80 {
        if focused_role(harness) == Some((role, name.to_owned())) {
            return;
        }
        press(harness, Key::Tab);
    }
    panic!("Tab never reached {role:?} {name:?}; the keyboard is on {:?}", focused_role(harness));
}

/// Puts `text` in the field in place of what is there, as assistive technology would.
fn replace_text(harness: &mut Harness<'_, App>, label: &str, text: &str) {
    harness.get_by_role_and_label(Role::MultilineTextInput, label).focus();
    harness.run();
    harness.get_by_role_and_label(Role::MultilineTextInput, label).set_text_value_accesskit(text);
    harness.run();
}

fn field_value(harness: &Harness<'_, App>, label: &str) -> String {
    harness.get_by_role_and_label(Role::MultilineTextInput, label).accesskit_node().value().unwrap_or_default().to_string()
}

/// Opens Insert → Code island… from the keyboard: F10 opens the menu bar, Right twice reaches
/// Insert, Down opens it, and Up from the first item wraps to the last, which it is.
fn open_island_dialog_by_keyboard(harness: &mut Harness<'_, App>) {
    press(harness, Key::F10);
    press(harness, Key::ArrowRight);
    press(harness, Key::ArrowRight);
    press(harness, Key::ArrowDown);
    press(harness, Key::ArrowUp);
    assert_eq!(focused_role(harness), Some((Role::MenuItem, "Code island…".to_owned())));
    press(harness, Key::Enter);
}

/// Whether a label (not the status line) says exactly or starts with `text`.
fn says(harness: &Harness<'_, App>, text: &str) -> bool {
    harness.query_all_by_role(Role::Label).any(|n| n.accesskit_node().value().is_some_and(|v| v.contains(text)))
}

fn pick(harness: &mut Harness<'_, App>, combo: &str, item: &str) {
    harness.get_by_role_and_label(Role::ComboBox, combo).click();
    harness.run();
    harness.get_by_role_and_label(Role::Button, item).scroll_to_me();
    harness.run();
    harness.get_by_role_and_label(Role::Button, item).click();
    harness.run();
}

// ---- the canvas ----

#[test]
fn an_island_is_a_labelled_box_on_the_canvas_and_none_of_its_source_is_shown() {
    let mut harness = with_island();
    harness.state_mut().document_mut().select(None).unwrap();
    harness.run();
    // A node with the role a canvas element has, named by what the code is called, then its layer name.
    let node = harness.get_by_role_and_label(Role::GenericContainer, "JSX code: Items");
    assert!(node.accesskit_node().label().unwrap().starts_with("JSX code"));
    let bounds = node.accesskit_node().raw_bounds().unwrap();
    assert!(bounds.y1 - bounds.y0 >= 40.0, "a box 48 px tall by default: {bounds:?}");
    // Not selected, so Properties shows no field of it: its source is nowhere in the tree.
    assert!(harness.query_by_label_contains("items.map").is_none());
    assert!(!harness.get_all_by_role(Role::MultilineTextInput).any(|n| n.accesskit_node().value().unwrap_or_default().contains("items.map")));
}

#[test]
fn every_syntax_has_one_label_on_the_canvas() {
    let (mut harness, _log) = editor();
    let mut doc = Document::new(webcraft_ui::blank_site());
    let labels = [
        (IslandSyntax::Jsx, "JSX code"),
        (IslandSyntax::SolidJsx, "Solid JSX code"),
        (IslandSyntax::Vue, "Vue template code"),
        (IslandSyntax::Svelte, "Svelte code"),
        (IslandSyntax::Astro, "Astro code"),
        (IslandSyntax::Nunjucks, "Nunjucks code"),
        (IslandSyntax::Liquid, "Liquid code"),
        (IslandSyntax::GoTemplate, "Go template code"),
        (IslandSyntax::Jinja, "Jinja code"),
        (IslandSyntax::Html, "HTML code"),
    ];
    for (index, (syntax, _)) in labels.iter().enumerate() {
        doc.apply(Command::Add { parent: vec![0], index, element: island(*syntax, "x", "") }).unwrap();
    }
    harness.state_mut().open_document(doc, None);
    harness.run();
    for (_, label) in labels {
        harness.get_by_role_and_label(Role::GenericContainer, label);
    }
}

// ---- Insert → Code island… ----

#[test]
fn insert_a_code_island_by_keyboard_and_find_its_canvas_node_by_name() {
    let (mut harness, _log) = editor();
    harness.state_mut().document_mut().select(Some(vec![0])).unwrap();
    harness.run();
    open_island_dialog_by_keyboard(&mut harness);
    // The dialog asks the syntax, JSX by default, with the keyboard on it.
    harness.get_by_role_and_label(Role::Dialog, "Insert a code island");
    harness.get_by_role_and_label(Role::RadioGroup, "Written in:");
    assert_eq!(focused_role(&harness), Some((Role::RadioButton, "JSX".to_owned())));
    assert!(harness.state().dialog_open());
    tab_to(&mut harness, Role::RadioButton, "Vue template");
    press(&mut harness, Key::Space);
    let vue = harness.get_by_role_and_label(Role::RadioButton, "Vue template");
    assert_eq!(vue.accesskit_node().toggled(), Some(egui::accesskit::Toggled::True));
    tab_to(&mut harness, Role::Button, "Insert");
    press(&mut harness, Key::Enter);
    assert!(!harness.state().dialog_open());
    // An empty island of that syntax, where Insert puts anything (after the selected main), selected.
    assert_eq!(tag_at(&harness, &[1]), Tag::Island { syntax: IslandSyntax::Vue, source: String::new() });
    assert_eq!(harness.state().document().selection(), Some(&vec![1]));
    harness.get_by_role_and_label(Role::GenericContainer, "Vue template code: Code island");
    // The keyboard is back in the layer tree.
    assert!(matches!(focused_role(&harness).map(|(role, _)| role), Some(Role::Tree | Role::TreeItem)), "{:?}", focused_role(&harness));
}

#[test]
fn escape_closes_the_island_dialog_and_returns_the_keyboard() {
    let (mut harness, _log) = editor();
    open_island_dialog_by_keyboard(&mut harness);
    harness.get_by_role_and_label(Role::Dialog, "Insert a code island");
    press(&mut harness, Key::Escape);
    assert!(!harness.state().dialog_open());
    assert_eq!(harness.state().status(), "Cancelled.");
    assert!(matches!(focused_role(&harness).map(|(role, _)| role), Some(Role::Tree | Role::TreeItem)), "{:?}", focused_role(&harness));
    assert!(harness.state().document().open_page().unwrap().body[0].children.is_empty());
}

#[test]
fn the_dialog_starts_with_the_syntax_of_the_pages_code() {
    let (mut harness, _log) = editor();
    harness
        .state_mut()
        .document_mut()
        .apply(Command::SetPageCode {
            page: 0,
            code: Some(PageCode { syntax: IslandSyntax::Svelte, source: IslandSyntax::Svelte.marker().into() }),
            group: None,
        })
        .unwrap();
    harness.run();
    open_island_dialog_by_keyboard(&mut harness);
    assert_eq!(focused_role(&harness), Some((Role::RadioButton, "Svelte".to_owned())));
}

#[test]
fn code_island_is_never_put_inside_an_image() {
    let (mut harness, _log) = editor();
    let image = Element::new(Tag::Img { src: String::new(), alt: Alt::Decorative }, "Picture");
    harness.state_mut().document_mut().apply(Command::Add { parent: vec![0], index: 0, element: image }).unwrap();
    // The document refuses an island inside an image, which is what Insert's trial reads.
    let refusal =
        harness.state_mut().document_mut().apply(Command::Add { parent: vec![0, 0], index: 0, element: island(IslandSyntax::Jsx, "", "In image") });
    assert!(refusal.is_err(), "an image holds nothing");
    // With the image selected, Insert puts the island after it, never inside.
    harness.state_mut().document_mut().select(Some(vec![0, 0])).unwrap();
    harness.run();
    open_island_dialog_by_keyboard(&mut harness);
    tab_to(&mut harness, Role::Button, "Insert");
    press(&mut harness, Key::Enter);
    assert_eq!(tag_at(&harness, &[0, 1]), Tag::Island { syntax: IslandSyntax::Jsx, source: String::new() }, "after the image");
    assert!(harness.state().document().open_page().unwrap().body[0].children[0].children.is_empty());
}

#[test]
fn the_insert_item_is_reachable_by_keyboard_where_an_island_fits() {
    let (mut harness, _log) = editor();
    press(&mut harness, Key::F10);
    press(&mut harness, Key::ArrowRight);
    press(&mut harness, Key::ArrowRight);
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::ArrowUp);
    // Focused, so on: the keyboard skips a disabled item.
    assert_eq!(focused_role(&harness), Some((Role::MenuItem, "Code island…".to_owned())));
}

// ---- Properties ----

#[test]
fn the_tag_box_shows_code_island_and_offers_nothing_else_and_no_tag_offers_it() {
    let mut harness = with_island();
    select(&mut harness, &[0, 1]);
    let tag = harness.get_by_role_and_label(Role::ComboBox, "Tag");
    assert_eq!(tag.accesskit_node().value().as_deref(), Some("Code island"));
    harness.get_by_role_and_label(Role::ComboBox, "Tag").click();
    harness.run();
    // The list holds the island alone, so nothing turns it into anything.
    assert!(harness.query_by_role_and_label(Role::Button, "Header").is_none());
    assert!(harness.query_by_role_and_label(Role::Button, "Paragraph").is_none());
    press(&mut harness, Key::Escape);
    // A heading's list has no island entry.
    select(&mut harness, &[0, 0]);
    harness.get_by_role_and_label(Role::ComboBox, "Tag").click();
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Paragraph");
    assert!(harness.query_by_role_and_label(Role::Button, "Code island").is_none());
}

#[test]
fn an_islands_properties_name_the_syntax_and_have_a_source_field_and_no_text_or_layout() {
    let mut harness = with_island();
    select(&mut harness, &[0, 1]);
    harness.get_by_label("Syntax: JSX");
    assert_eq!(field_value(&harness, "Island source"), SOURCE);
    harness.get_by_role_and_label(Role::TextInput, "Name");
    assert!(harness.query_by_role_and_label(Role::MultilineTextInput, "Text").is_none());
    assert!(harness.query_by_role_and_label(Role::Group, "Layout").is_none());
    harness.get_by_role_and_label(Role::Group, "Size");
}

#[test]
fn editing_the_source_changes_the_island_and_undo_brings_the_old_one_back() {
    let mut harness = with_island();
    select(&mut harness, &[0, 1]);
    replace_text(&mut harness, "Island source", "<Counter />");
    assert_eq!(source_at(&harness, &[0, 1]), "<Counter />");
    assert!(harness.state().is_edited());
    // The keyboard is in the field, so Ctrl+Z is the document's undo, as in the Text field.
    press_with(&mut harness, Modifiers::CTRL, Key::Z);
    assert_eq!(source_at(&harness, &[0, 1]), SOURCE);
    assert_eq!(field_value(&harness, "Island source"), SOURCE);
}

#[test]
fn a_source_over_the_cap_is_refused_with_its_sentence_and_the_text_stays_in_the_field() {
    let mut harness = with_island();
    select(&mut harness, &[0, 1]);
    let long = "x".repeat(MAX_ISLAND_BYTES + 1);
    replace_text(&mut harness, "Island source", &long);
    assert_eq!(source_at(&harness, &[0, 1]), SOURCE, "the island is as it was");
    assert_eq!(field_value(&harness, "Island source").len(), MAX_ISLAND_BYTES + 1, "what was typed is kept");
    let sentence = format!("a piece of code holds {} bytes; the limit is {MAX_ISLAND_BYTES}", MAX_ISLAND_BYTES + 1);
    assert!(says(&harness, &sentence), "beside the field");
    assert!(harness.state().status().contains(&sentence), "{}", harness.state().status());
    // Shortened under the cap, it applies and the sentence goes.
    replace_text(&mut harness, "Island source", "<Small />");
    assert_eq!(source_at(&harness, &[0, 1]), "<Small />");
    assert!(!says(&harness, &sentence));
}

#[test]
fn the_layer_name_and_width_work_for_an_island_as_for_any_element() {
    let mut harness = with_island();
    select(&mut harness, &[0, 1]);
    harness.get_by_role_and_label(Role::TextInput, "Name").click();
    harness.run();
    harness.get_by_role_and_label(Role::TextInput, "Name").type_text("!");
    harness.run();
    let page = harness.state().document().open_page().unwrap();
    assert_eq!(page.body[0].children[1].name, "Items!");
    harness.get_by_role_and_label(Role::GenericContainer, "JSX code: Items!");
}

// ---- page code ----

#[test]
fn page_code_is_chosen_edited_refused_and_removed_after_a_question() {
    let (mut harness, _log) = editor();
    harness.set_size(egui::vec2(1100.0, 1700.0));
    harness.get_by_role_and_label(Role::Group, "Page code");
    let syntax = harness.get_by_role_and_label(Role::ComboBox, "Page code syntax");
    assert_eq!(syntax.accesskit_node().value().as_deref(), Some("None"));
    assert!(harness.query_by_role_and_label(Role::MultilineTextInput, "Page code source").is_none());

    // A syntax with no code starts the source as its marker line alone.
    pick(&mut harness, "Page code syntax", "Vue template");
    assert_eq!(page_code(&harness), Some(PageCode { syntax: IslandSyntax::Vue, source: "<!-- webcraft:content -->".into() }));
    assert_eq!(field_value(&harness, "Page code source"), "<!-- webcraft:content -->");
    assert!(harness.state().status().starts_with("Changed the code of page Home"), "{}", harness.state().status());

    // Valid code applies.
    let good = "<script setup>\nconst n = 1\n</script>\n<template>\n<!-- webcraft:content -->\n</template>";
    replace_text(&mut harness, "Page code source", good);
    assert_eq!(page_code(&harness).unwrap().source, good);

    // A doubled or missing marker is refused: the sentence shows and the text stays.
    let doubled = format!("{good}\n<!-- webcraft:content -->");
    replace_text(&mut harness, "Page code source", &doubled);
    assert_eq!(page_code(&harness).unwrap().source, good);
    assert_eq!(field_value(&harness, "Page code source"), doubled);
    assert!(says(&harness, "needs exactly one line holding only <!-- webcraft:content -->"), "beside the field");
    replace_text(&mut harness, "Page code source", "<script></script>");
    assert_eq!(page_code(&harness).unwrap().source, good);
    assert_eq!(field_value(&harness, "Page code source"), "<script></script>");

    // Another syntax keeps the code and swaps the marker.
    pick(&mut harness, "Page code syntax", "Nunjucks");
    let code = page_code(&harness).unwrap();
    assert_eq!(code.syntax, IslandSyntax::Nunjucks);
    assert_eq!(code.marker_lines(), 1);
    assert!(code.source.contains("{# webcraft:content #}") && code.source.contains("const n = 1"));

    // None asks first; Esc keeps the code and returns the keyboard to the syntax box.
    pick(&mut harness, "Page code syntax", "None");
    harness.get_by_role_and_label(Role::Dialog, "Remove the page's code");
    assert!(page_code(&harness).is_some());
    press(&mut harness, Key::Escape);
    assert!(page_code(&harness).is_some());
    harness.run();
    assert_eq!(focused_role(&harness), Some((Role::ComboBox, "Page code syntax".to_owned())));

    // Asked again and answered, it sends SetPageCode with none, which undo brings back.
    pick(&mut harness, "Page code syntax", "None");
    assert_eq!(focused_role(&harness), Some((Role::Button, "Remove the code".to_owned())));
    press(&mut harness, Key::Enter);
    assert_eq!(page_code(&harness), None);
    assert!(harness.query_by_role_and_label(Role::MultilineTextInput, "Page code source").is_none());
    harness.state_mut().document_mut().undo();
    harness.run();
    assert!(page_code(&harness).is_some());
}

#[test]
fn page_code_shows_beside_an_element_too() {
    let mut harness = with_island();
    select(&mut harness, &[0, 0]);
    harness.get_by_role_and_label(Role::Group, "Page code");
    harness.get_by_role_and_label(Role::ComboBox, "Page code syntax");
}

// ---- Problems ----

#[test]
fn the_two_problems_are_worded_for_the_editor_and_an_island_selects_its_element() {
    let mut harness = with_island();
    harness.get_by_role_and_label(Role::ListItem, "Home: holds JSX code WebCraft can't check.");
    harness.get_by_role_and_label(Role::ListItem, "This site holds 1 piece of code; it runs when an exported project is built.");
    // Another island and the page's code: three pieces, in the plural.
    let doc = harness.state_mut().document_mut();
    doc.apply(Command::Add { parent: vec![0], index: 2, element: island(IslandSyntax::Vue, "<Other />", "Other") }).unwrap();
    doc.apply(Command::SetPageCode {
        page: 0,
        code: Some(PageCode { syntax: IslandSyntax::Jsx, source: IslandSyntax::Jsx.marker().into() }),
        group: None,
    })
    .unwrap();
    doc.select(None).unwrap();
    harness.run();
    harness.get_by_role_and_label(Role::ListItem, "Home: holds Vue template code WebCraft can't check.");
    harness.get_by_role_and_label(Role::ListItem, "This site holds 3 pieces of code; they run when an exported project is built.");
    // Choosing the island's row selects the island.
    harness.get_by_role_and_label(Role::ListItem, "Home: holds Vue template code WebCraft can't check.").click();
    harness.run();
    assert_eq!(harness.state().document().selection(), Some(&vec![0, 2]));
    assert!(harness.state().status().contains("Selected: code island, Other"), "{}", harness.state().status());
}

#[test]
fn the_undo_labels_say_code() {
    let mut harness = with_island();
    select(&mut harness, &[0, 1]);
    let said = harness
        .state_mut()
        .control("apply", &serde_json::json!({"commands": [{"command": "setIsland", "path": [0, 1], "source": "<A />"}]}))
        .unwrap();
    let _ = said;
    assert!(harness.state().status().contains("Changed the code of Items"), "{}", harness.state().status());
    let _ = harness.state_mut().control("apply", &serde_json::json!({"commands": [{"command": "setPageCode", "page": 0, "code": null}]}));
    assert!(harness.state().status().contains("Changed the code of page Home"), "{}", harness.state().status());
}

// ---- the export's report ----

#[test]
fn the_export_dialog_lists_a_kept_island_and_an_unmapped_declaration() {
    let scratch = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("ui-islands-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).unwrap();
    let (mut harness, log) = editor_with_island();
    log.borrow_mut().unmapped.push(Unmapped {
        page: "index".into(),
        path: vec![0, 0],
        property: "margin".into(),
        value: "3px".into(),
        written: true,
    });
    log.borrow_mut().answer("export_folder", Answer::Path(scratch.clone()));
    press_with(&mut harness, Modifiers::CTRL, Key::E);
    harness.get_by_role_and_label(Role::RadioButton, "Vue single-file components (.vue)").click();
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Next").click();
    harness.run();
    harness.get_by_role_and_label(Role::RadioButton, "Into an existing project").click();
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Choose folder…").click();
    harness.run_steps(3);
    harness.get_by_role_and_label(Role::Dialog, "Export");
    harness.get_by_role_and_label(Role::List, "Stays behind");
    harness.get_by_role_and_label(Role::ListItem, "Home, element Items: JSX code kept in the site file");
    harness.get_by_role_and_label(Role::ListItem, "Home, element Title: margin: 3px has no utility class (written as an arbitrary property)");
    // Writing says the same lines in the message.
    press(&mut harness, Key::Enter);
    harness.run_steps(3);
    let told = log.borrow().told.clone();
    assert!(told[0].contains("Stays behind:\n- Home, element Items: JSX code kept in the site file"), "{told:?}");
    assert!(told[0].contains("- Home, element Title: margin: 3px has no utility class"), "{told:?}");
    std::fs::remove_dir_all(&scratch).unwrap();
}

#[test]
fn an_export_to_the_islands_own_target_keeps_nothing_back() {
    let scratch = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("ui-islands-own-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).unwrap();
    let (mut harness, log) = editor_with_island();
    log.borrow_mut().answer("export_folder", Answer::Path(scratch.clone()));
    press_with(&mut harness, Modifiers::CTRL, Key::E);
    harness.get_by_role_and_label(Role::RadioButton, "JSX components (.jsx)").click();
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Next").click();
    harness.run();
    harness.get_by_role_and_label(Role::RadioButton, "Into an existing project").click();
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Choose folder…").click();
    harness.run_steps(3);
    harness.get_by_role_and_label(Role::Dialog, "Export");
    assert!(harness.query_by_role_and_label(Role::List, "Stays behind").is_none());
    std::fs::remove_dir_all(&scratch).unwrap();
}

#[test]
fn a_plain_export_to_a_folder_tells_what_stayed_behind_in_its_message() {
    let (mut harness, log) = editor_with_island();
    harness
        .state_mut()
        .document_mut()
        .apply(Command::SetPageCode {
            page: 0,
            code: Some(PageCode { syntax: IslandSyntax::Jsx, source: IslandSyntax::Jsx.marker().into() }),
            group: None,
        })
        .unwrap();
    log.borrow_mut().answer("export_folder", Answer::Path(PathBuf::from("/out/plain")));
    press_with(&mut harness, Modifiers::CTRL, Key::E);
    harness.get_by_role_and_label(Role::Button, "Next").click();
    harness.run();
    harness.get_by_role_and_label(Role::Button, "Choose folder…").click();
    harness.run_steps(3);
    let told = log.borrow().told.clone();
    assert!(told[0].contains("Stays behind:\n- Home: JSX code around the page isn't used by this format; the page is written as usual"), "{told:?}");
    assert!(told[0].contains("\n- Home, element Items: JSX code kept in the site file"), "{told:?}");
    // The check's own warnings follow, as before.
    assert!(told[0].contains("Warnings:"), "{told:?}");
}
