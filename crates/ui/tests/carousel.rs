//! #206d in the editor: Insert → Media → Carousel places a carousel with its label and three slides, Properties edits the label (which
//! the page doesn't show), the canvas draws the bar the script adds and the first slide only, and the layers list has every slide.

mod common;

use common::editor;
use common::slice::slice_site;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use webcraft_edit::Document;
use webcraft_model::{Element, Tag};
use webcraft_ui::App;

const INTRO: [usize; 2] = [1, 1];

fn open() -> Harness<'static, App> {
    let (mut harness, _log) = editor();
    harness.state_mut().open_document(Document::new(slice_site()), None);
    harness.state_mut().document_mut().select(Some(INTRO.to_vec())).unwrap();
    harness.set_size(egui::vec2(1100.0, 2400.0));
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

fn painted(harness: &Harness<'_, App>) -> Vec<String> {
    harness
        .output()
        .shapes
        .iter()
        .filter_map(|c| if let egui::epaint::Shape::Text(t) = &c.shape { Some(t.galley.job.text.clone()) } else { None })
        .collect()
}

#[test]
fn a_carousel_is_inserted_with_its_label_and_three_slides_and_exported() {
    let mut harness = open();
    common::insert_item(&mut harness, "Carousel");
    let carousel = selected(&harness);
    assert_eq!(carousel.tag, Tag::Carousel, "{}", harness.state().status());
    assert_eq!(carousel.text.as_deref(), Some("Slides"), "labelled, to be typed over");
    assert_eq!(carousel.children.len(), 3);
    let out = html(&harness);
    assert!(out.contains("aria-roledescription=\"carousel\" aria-label=\"Slides\""), "{out}");
    assert!(out.contains("aria-label=\"3 of 3\""), "{out}");
}

#[test]
fn properties_edits_the_label_and_the_page_is_named_by_it() {
    let mut harness = open();
    common::insert_item(&mut harness, "Carousel");
    // No Text field: the carousel's text is its label, given under its own name.
    assert!(harness.query_by_role_and_label(Role::MultilineTextInput, "Text").is_none());
    harness.get_by_role_and_label(Role::TextInput, "Label").focus();
    harness.run();
    harness.event(egui::Event::Key { key: egui::Key::A, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND });
    harness.run();
    harness.event(egui::Event::Text("Projects".to_owned()));
    harness.run();
    common::press(&mut harness, egui::Key::Tab);
    assert_eq!(selected(&harness).text.as_deref(), Some("Projects"), "{}", harness.state().status());
    assert!(harness.query_by_label_contains("doesn't show it").is_some(), "the sentence says the label isn't shown");
    assert!(html(&harness).contains("aria-label=\"Projects, slides\""));
}

#[test]
fn the_canvas_draws_the_buttons_and_the_first_slide_and_the_layers_have_every_slide() {
    let mut harness = open();
    common::insert_item(&mut harness, "Carousel");
    harness.run();
    let words = painted(&harness);
    for want in ["Previous slide", "Next slide", "1 of 3", "Slide 1"] {
        assert!(words.iter().any(|t| t == want), "{want:?} isn't drawn: {words:?}");
    }
    assert!(!words.iter().any(|t| t == "Slide 2" || t == "Slide 3"), "only the first slide is drawn: {words:?}");
    // On the canvas it is a region named by its label.
    assert!(harness.query_by_role_and_label(Role::Region, "Slides").is_some(), "no region named by the label");
    // The layers list has every slide, so the ones the canvas doesn't draw can be chosen: choosing the last opens the carousel's row.
    let mut last = harness.state().document().selection().cloned().expect("the carousel");
    last.push(2);
    harness.state_mut().document_mut().select(Some(last)).unwrap();
    harness.run();
    for n in 1..=3 {
        assert!(harness.query_by_label(&format!("div Slide {n}")).is_some(), "the layers list lacks slide {n}");
    }
}
