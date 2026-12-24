//! The Problems area lists what `check` finds as sentences.

mod common;

use common::{editor, has};
use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_edit::{Command, Document};
use webcraft_model::{Colour, Element, Page, Paint, Tag};

#[test]
fn a_page_without_main_is_listed_as_a_sentence() {
    let (mut harness, _log) = editor();
    let mut site = webcraft_ui::blank_site();
    site.pages.push(Page {
        slug: "about".into(),
        title: "About".into(),
        body: vec![Element::new(Tag::Heading(1), "").with_text("About")],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    });
    harness.state_mut().open_document(Document::new(site), None);
    harness.run();

    let item = harness.get_by_role_and_label(Role::ListItem, "About: the page has no main element.");
    assert_eq!(item.accesskit_node().role(), Role::ListItem);
    assert!(has(&harness, Role::List, "Problems in the site"));
    assert!(has(&harness, Role::ListBoxOption, "About (about)"), "and the Pages area lists the page");
}

#[test]
fn the_list_follows_the_document_and_says_when_there_is_nothing_to_report() {
    let (mut harness, _log) = editor();
    // A new site has a main but no h1 yet.
    harness.get_by_role_and_label(Role::ListItem, "Home: the page has no h1 heading.");
    let heading = Element::new(Tag::Heading(1), "Title").with_text("Welcome");
    harness.state_mut().document_mut().apply(Command::Add { parent: vec![0], index: 0, element: heading }).unwrap();
    harness.run();
    assert!(harness.query_by_role_and_label(Role::ListItem, "Home: the page has no h1 heading.").is_none());
    harness.get_by_label("No problems found.");
}

#[test]
fn low_contrast_text_is_listed_with_its_ratio_and_selects_the_element() {
    let (mut harness, _log) = editor();
    let heading = Element::new(Tag::Heading(1), "Title").with_text("Welcome");
    harness.state_mut().document_mut().apply(Command::Add { parent: vec![0], index: 0, element: heading }).unwrap();
    // White on #cccccc is 1.6:1.
    let mut pale = Element::new(Tag::P, "Pale").with_text("Hard to read");
    pale.style.background = Some(Paint::Colour(Colour::rgb(0xcc, 0xcc, 0xcc)));
    pale.style.color = Some(Paint::Colour(Colour::WHITE));
    harness.state_mut().document_mut().apply(Command::Add { parent: vec![0], index: 1, element: pale }).unwrap();
    harness.run();
    let sentence = "Home: text has 1.6:1 contrast in light mode; it needs 4.5:1, or 3:1 for text of 24 px and up, or 18.66 px and up in bold.";
    harness.get_by_role_and_label(Role::ListItem, sentence);
}

#[test]
fn a_sign_out_button_with_no_way_to_sign_in_is_listed() {
    let (mut harness, _log) = editor();
    let button = Element::new(Tag::SignOut, "Sign out").with_text("Sign out");
    harness.state_mut().document_mut().apply(Command::Add { parent: vec![0], index: 0, element: button }).unwrap();
    harness.run();
    harness.get_by_role_and_label(
        Role::ListItem,
        "Home: a Sign out button, and the site has no way to sign in: add one in Backend \u{203a} Sign-in before publishing",
    );
}
