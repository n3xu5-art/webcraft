//! #85c: whether island scripts may run when the site is served, in the Site settings dialog and in an island's inspector
//! (`docs/design.md` §29). The setting is a check box reached by keyboard, one undo step, greyed out under the onion profile with the
//! reason; the inspector says how many of an island's scripts will run and what won't, never quoting the code. Every test runs with the
//! accessibility check on.

mod common;

use common::{editor, focused_role, press};
use egui::Key;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_edit::Document;
use webcraft_model::{Element, IslandScripts, IslandSyntax, Profile, Site, Tag};
use webcraft_ui::App;

const SETTING: &str = "Let island scripts run when served";

fn site_with_island() -> Site {
    let mut site = webcraft_ui::blank_site();
    let island = Element::new(
        Tag::Island { syntax: IslandSyntax::Html, source: "<script>start()</script>\n<button onclick=\"go()\">Go</button>".into() },
        "Widget",
    );
    site.pages[0].body[0].children = vec![Element::new(Tag::Heading(1), "").with_text("Home"), island];
    site
}

fn open(site: Site) -> Harness<'static, App> {
    let (mut harness, _log) = editor();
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
    for _ in 0..80 {
        if focused_role(harness) == Some((role, name.to_owned())) {
            return;
        }
        press(harness, Key::Tab);
    }
    panic!("Tab never reached {role:?} {name:?}; the keyboard is on {:?}", focused_role(harness));
}

#[test]
fn the_setting_is_turned_on_and_off_by_keyboard_as_one_undo_step() {
    let mut harness = open(site_with_island());
    open_dialog(&mut harness);
    harness.get_by_label("Island scripts");
    harness.get_by_label("Each script is allowed by its exact text. A changed script is blocked until the site is served again.");
    tab_to(&mut harness, Role::CheckBox, SETTING);
    press(&mut harness, Key::Space);
    assert_eq!(harness.state().document().site().island_scripts, IslandScripts::Hashed);
    harness.get_by_label("Changed whether island scripts may run when served.");
    press(&mut harness, Key::Space);
    assert_eq!(harness.state().document().site().island_scripts, IslandScripts::Blocked);
}

#[test]
fn under_the_onion_profile_the_setting_is_greyed_out_and_says_why() {
    let mut site = site_with_island();
    site.profile = Profile::Onion;
    let mut harness = open(site);
    open_dialog(&mut harness);
    let check = harness.get_by_role_and_label(Role::CheckBox, SETTING);
    assert!(check.accesskit_node().is_disabled(), "greyed out under onion");
    harness.get_by_label("The onion profile lets no script run, so there is nothing to allow.");
    assert!(harness.query_by_label_contains("Each script is allowed").is_none());
}

#[test]
fn the_island_inspector_says_what_will_and_will_not_run() {
    let mut harness = open(site_with_island());
    harness.state_mut().document_mut().select(Some(vec![0, 1])).expect("the island");
    harness.run();
    harness.get_by_label("1 inline script here won't run when the site is served: the site setting blocks island scripts.");
    harness.get_by_label("Won't run when served: an event-handler attribute (like onclick), which the page policy doesn't let run.");
    assert!(harness.query_by_label_contains("go()").is_none(), "the code is never quoted in a line");

    let mut site = site_with_island();
    site.island_scripts = IslandScripts::Hashed;
    let mut harness = open(site);
    harness.state_mut().document_mut().select(Some(vec![0, 1])).expect("the island");
    harness.run();
    harness.get_by_label("1 inline script here will run when the site is served, allowed by its exact text.");

    // Under onion the inspector says nothing of serving: the profile's own rule already refuses the script.
    let mut site = site_with_island();
    site.profile = Profile::Onion;
    let mut harness = open(site);
    harness.state_mut().document_mut().select(Some(vec![0, 1])).expect("the island");
    harness.run();
    assert!(harness.query_by_label_contains("when the site is served").is_none());
}
