//! WC-34b: mirrors in the editor, by keyboard (`docs/design.md` §26). "Shown on" in Properties: a check box for the site and for each
//! mirror, only when the site has mirrors; every box ticked is written as no list; the last ticked box can't be cleared.

mod common;

use common::slice::slice_site;
use common::{editor, focused_role, has, press};
use egui::Key;
use egui::accesskit::{Role, Toggled};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_edit::Document;
use webcraft_model::{Mirror, Site};
use webcraft_ui::App;

fn onion() -> Mirror {
    Mirror { id: "onion".to_owned(), name: Some("Onion".to_owned()), profile: Default::default(), sign_in: None }
}

/// The slice site, with `mirrors`, and its first element selected.
fn form(mirrors: Vec<Mirror>) -> Harness<'static, App> {
    let mut site: Site = slice_site();
    site.mirrors = mirrors;
    let (mut harness, _log) = editor();
    harness.set_size(egui::vec2(1100.0, 1700.0));
    harness.state_mut().open_document(Document::new(site), None);
    harness.state_mut().set_canvas_width("240");
    harness.state_mut().document_mut().select(Some(vec![0])).unwrap();
    harness.run();
    harness
}

fn shown_on(harness: &Harness<'_, App>) -> Vec<String> {
    harness.state().document().open_page().unwrap().body[0].shown_on.clone()
}

fn ticked(harness: &Harness<'_, App>, label: &str) -> bool {
    harness.get_by_role_and_label(Role::CheckBox, label).accesskit_node().toggled() == Some(Toggled::True)
}

fn enabled(harness: &Harness<'_, App>, label: &str) -> bool {
    !harness.get_by_role_and_label(Role::CheckBox, label).accesskit_node().is_disabled()
}

/// Gives the check box the keyboard, as the accessibility tree's own Focus action does, and presses Space.
fn toggle(harness: &mut Harness<'_, App>, label: &str) {
    harness.get_by_role_and_label(Role::CheckBox, label).focus();
    harness.run();
    assert_eq!(focused_role(harness), Some((Role::CheckBox, label.to_owned())));
    press(harness, Key::Space);
    harness.run();
}

#[test]
fn a_site_without_mirrors_has_no_shown_on() {
    let harness = form(Vec::new());
    assert!(!has(&harness, Role::CheckBox, "The site"));
}

#[test]
fn shown_on_ticks_the_site_and_each_mirror_and_all_ticked_is_no_list() {
    let mut harness = form(vec![onion()]);
    assert!(ticked(&harness, "The site") && ticked(&harness, "Onion (onion)"));
    assert!(enabled(&harness, "The site") && enabled(&harness, "Onion (onion)"));

    // Off the onion site: shown on the site alone, which is then the last box and can't be cleared.
    toggle(&mut harness, "Onion (onion)");
    assert_eq!(shown_on(&harness), ["main"]);
    assert_eq!(harness.state().status(), "Changed which versions of the site show this part.");
    assert!(ticked(&harness, "The site") && !ticked(&harness, "Onion (onion)"));
    assert!(!enabled(&harness, "The site"), "the last ticked box is disabled");
    let tip = harness.get_by_role_and_label(Role::CheckBox, "The site").accesskit_node().description().unwrap_or_default();
    assert!(tip.contains("shown only here"), "{tip:?}");

    // Back on: every version shows it, which is written as no list at all.
    toggle(&mut harness, "Onion (onion)");
    assert!(shown_on(&harness).is_empty());
    assert!(enabled(&harness, "The site"));

    // Off the site itself: the onion site alone.
    toggle(&mut harness, "The site");
    assert_eq!(shown_on(&harness), ["onion"]);

    // Undo puts it back as it was.
    harness.get_by_role_and_label(Role::CheckBox, "Onion (onion)").focus();
    harness.run();
    common::press_with(&mut harness, egui::Modifiers::COMMAND, Key::Z);
    harness.run();
    assert!(shown_on(&harness).is_empty());
}

/// The paths the canvas last laid out.
fn on_canvas(harness: &Harness<'_, App>) -> Vec<Vec<usize>> {
    harness.state().canvas_colours().map(|c| c.elements.into_iter().map(|e| e.0).collect()).unwrap_or_default()
}

fn layer_rows(harness: &Harness<'_, App>) -> Vec<String> {
    harness.root().children_recursive().filter(|n| n.accesskit_node().role() == Role::TreeItem).filter_map(|n| n.accesskit_node().label()).collect()
}

fn html(harness: &Harness<'_, App>) -> String {
    harness.get_by_role_and_label(Role::MultilineTextInput, "HTML (index.html)").accesskit_node().value().unwrap_or_default()
}

/// Chooses `entry` in the Version box beside the canvas width.
fn show_version(harness: &mut Harness<'_, App>, entry: &str) {
    harness.get_by_role_and_label(Role::ComboBox, "Version").click();
    harness.run();
    harness.get_by_role_and_label(Role::Button, entry).click();
    harness.run();
    harness.run();
}

#[test]
fn the_canvas_code_and_layers_show_the_version_chosen() {
    // The intro is shown on the onion site only; the title on every version.
    let mut site: Site = slice_site();
    site.mirrors = vec![onion()];
    site.pages[0].body[1].children[1].shown_on = vec!["onion".to_owned()];
    let (mut harness, _log) = editor();
    harness.set_size(egui::vec2(1400.0, 1200.0));
    harness.state_mut().open_document(Document::new(site), None);
    harness.run();
    harness.run();
    const INTRO: &str = "Draw a page, get HTML";

    // Everything, to start with: as before WC-34b.
    let combo = harness.get_by_role_and_label(Role::ComboBox, "Version").accesskit_node().value();
    assert_eq!(combo.as_deref(), Some("Everything"));
    assert!(on_canvas(&harness).contains(&vec![1, 1]));
    assert!(!layer_rows(&harness).iter().any(|r| r.contains("not shown here")));

    // The site itself: no intro on the canvas or in the code; the hero keeps its own path; the intro's row says so in words.
    show_version(&mut harness, "The site");
    assert_eq!(harness.state().status(), "Showing the page as this version shows it: The site");
    let paths = on_canvas(&harness);
    assert!(!paths.contains(&vec![1, 1]), "{paths:?}");
    assert!(paths.contains(&vec![1, 0]) && paths.contains(&vec![1, 2]), "the paths are the whole design's: {paths:?}");
    assert!(!html(&harness).contains(INTRO));
    let rows = layer_rows(&harness);
    let intro = rows.iter().find(|r| r.contains("Intro")).expect("the intro's row stays");
    assert!(intro.ends_with("(not shown here)"), "{intro:?}");
    assert!(rows.iter().filter(|r| r.contains("not shown here")).count() == 1, "{rows:?}");

    // Selecting by the canvas still selects the element in the whole design.
    harness.state_mut().document_mut().select(Some(vec![1, 2])).unwrap();
    harness.run();
    assert_eq!(harness.state().document().selection().cloned(), Some(vec![1, 2]));

    // The onion site: the intro is there.
    show_version(&mut harness, "Onion (onion)");
    assert!(on_canvas(&harness).contains(&vec![1, 1]));
    assert!(html(&harness).contains(INTRO));
    assert!(!layer_rows(&harness).iter().any(|r| r.contains("not shown here")));

    // Back to everything.
    show_version(&mut harness, "Everything");
    assert_eq!(harness.state().status(), "Showing every version's elements together.");
    assert!(on_canvas(&harness).contains(&vec![1, 1]));
}

#[test]
fn a_site_without_mirrors_has_no_version_choice() {
    let harness = form(Vec::new());
    assert!(!has(&harness, Role::ComboBox, "Version"));
}
