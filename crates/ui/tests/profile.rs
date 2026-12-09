//! WC-25a: the profile in the Site settings dialog and the Problems list. The choice is made by keyboard, its rules are read in
//! words under it, the links to other sites are listed, and what breaks a rule is a sentence with its rule in words. Every test
//! runs with the accessibility check on.

mod common;

use common::{editor, focused_role, has, press};
use egui::Key;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_edit::Document;
use webcraft_model::{Element, Href, IslandSyntax, Profile, Tag};
use webcraft_ui::App;

const ONION: &str = "Profile: Onion (Tor, no script)";
const NONE: &str = "Profile: None";

fn open_with_trouble() -> Harness<'static, App> {
    let (mut harness, _log) = editor();
    let mut site = webcraft_ui::blank_site();
    let link = Element::new(Tag::A { href: Href::Url("https://mirror.example/home".into()) }, "Mirror").with_text("The mirror");
    let island = Element::new(Tag::Island { syntax: IslandSyntax::Html, source: "<script>x()</script>".into() }, "Island");
    site.pages[0].body[0].children = vec![Element::new(Tag::Heading(1), "").with_text("Home"), link, island];
    harness.state_mut().open_document(Document::new(site), None);
    harness.run();
    harness
}

fn open_dialog(harness: &mut Harness<'_, App>) {
    press(harness, Key::F10);
    for _ in 0..3 {
        press(harness, Key::ArrowRight);
    }
    press(harness, Key::ArrowDown);
    harness.get_by_role_and_label(Role::MenuItem, "Site settings…").click();
    harness.run();
}

fn tab_to(harness: &mut Harness<'_, App>, role: Role, name: &str) {
    for _ in 0..60 {
        if focused_role(harness) == Some((role, name.to_owned())) {
            return;
        }
        press(harness, Key::Tab);
    }
    panic!("Tab never reached {role:?} {name:?}; the keyboard is on {:?}", focused_role(harness));
}

#[test]
fn the_profile_is_chosen_by_keyboard_and_its_rules_are_read_in_words_under_the_choice() {
    let mut harness = open_with_trouble();
    open_dialog(&mut harness);
    harness.get_by_role_and_label(Role::Dialog, "Site settings");
    harness.get_by_role_and_label(Role::RadioGroup, "Profile choice");
    assert!(harness.get_by_role_and_label(Role::RadioButton, NONE).accesskit_node().toggled().is_some());
    harness.get_by_label("No profile: the site is held to nothing beyond its own problems.");
    assert!(harness.query_by_label_contains("No script runs").is_none(), "no rules are listed with no profile");

    tab_to(&mut harness, Role::RadioButton, ONION);
    press(&mut harness, Key::Space);
    assert_eq!(harness.state().document().site().profile, Profile::Onion);
    harness.get_by_label("Changed the site's profile.");
    for rule in Profile::Onion.rules() {
        harness.get_by_label_contains(&rule.allows[..40]);
    }
    harness.get_by_label(webcraft_model::ONION_LIMIT);
    // The way back is as easy, and is one undo step too.
    tab_to(&mut harness, Role::RadioButton, NONE);
    press(&mut harness, Key::Space);
    assert_eq!(harness.state().document().site().profile, Profile::None);
}

#[test]
fn links_to_other_sites_are_listed_under_the_profile() {
    let mut harness = open_with_trouble();
    open_dialog(&mut harness);
    assert!(harness.query_by_label_contains("https://mirror.example/home").is_none(), "nothing is listed with no profile");
    tab_to(&mut harness, Role::RadioButton, ONION);
    press(&mut harness, Key::Space);
    harness.get_by_label("Links to other sites");
    harness.get_by_label("Home: https://mirror.example/home");
    // With none, the list says so.
    let mut harness = {
        let (mut harness, _log) = editor();
        let mut site = webcraft_ui::blank_site();
        site.profile = Profile::Onion;
        harness.state_mut().open_document(Document::new(site), None);
        harness.run();
        harness
    };
    open_dialog(&mut harness);
    harness.get_by_label("No links to other sites.");
}

#[test]
fn what_breaks_a_rule_is_a_problem_with_its_rule_in_words_and_only_under_the_profile() {
    let mut harness = open_with_trouble();
    assert!(harness.query_by_label_contains("onion profile").is_none(), "a site with no profile has none of them");
    harness.state_mut().document_mut().apply(webcraft_edit::Command::SetProfile { profile: Profile::Onion }).expect("applies");
    harness.run();
    let sentence = "Home: the page has an HTML island that holds a script. The onion profile's rule: no script runs (noScript).";
    assert!(has(&harness, Role::ListItem, sentence), "{}", common::tree_text(&harness));
}
