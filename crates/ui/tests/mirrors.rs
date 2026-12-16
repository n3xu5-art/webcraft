//! WC-34b: mirrors in the editor, by keyboard (`docs/design.md` §26). "Shown on" in Properties: a check box for the site and for each
//! mirror, only when the site has mirrors; every box ticked is written as no list; the last ticked box can't be cleared.

mod common;

use common::slice::slice_site;
use common::{editor, focused_role, has, press, press_with};
use egui::accesskit::{Role, Toggled};
use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_edit::Document;
use webcraft_model::{Mirror, Profile, ProviderKind, Site};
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

/// Opens Site settings from the Site menu, by keyboard.
fn open_settings(harness: &mut Harness<'_, App>) {
    press(harness, Key::F10);
    for _ in 0..3 {
        press(harness, Key::ArrowRight);
    }
    press(harness, Key::ArrowDown);
    harness.get_by_role_and_label(Role::MenuItem, "Site settings…").click();
    harness.run();
    harness.get_by_role_and_label(Role::Dialog, "Site settings");
}

/// Gives the control the keyboard, as the accessibility tree's Focus action does, and presses Space.
fn press_on(harness: &mut Harness<'_, App>, role: Role, label: &str) {
    harness.get_by_role_and_label(role, label).focus();
    harness.run();
    assert_eq!(focused_role(harness), Some((role, label.to_owned())));
    press(harness, Key::Space);
    harness.run();
}

/// Types `text` over what the field `label` holds, then Tab, which commits it.
fn retype(harness: &mut Harness<'_, App>, label: &str, text: &str) {
    harness.get_by_role_and_label(Role::TextInput, label).focus();
    harness.run();
    press(harness, Key::Home);
    press_with(harness, Modifiers::SHIFT, Key::End);
    harness.event(egui::Event::Text(text.to_owned()));
    harness.run();
    press(harness, Key::Tab);
    harness.run();
}

fn mirrors(harness: &Harness<'_, App>) -> Vec<Mirror> {
    harness.state().document().site().mirrors.clone()
}

fn chosen(harness: &Harness<'_, App>, role: Role, label: &str) -> bool {
    harness.get_by_role_and_label(role, label).accesskit_node().toggled() == Some(Toggled::True)
}

#[test]
fn a_mirror_is_added_named_and_given_its_own_profile_and_sign_in_in_site_settings() {
    let mut harness = form(Vec::new());
    open_settings(&mut harness);
    harness.get_by_label("No mirrors: the site is published as one version.");

    press_on(&mut harness, Role::Button, "Add a mirror");
    assert_eq!(mirrors(&harness).iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["mirror"]);
    harness.get_by_label("Added a mirror.");
    harness.get_by_role_and_label(Role::RadioGroup, "Mirror choice");
    assert!(chosen(&harness, Role::RadioButton, "Mirror: mirror"));

    retype(&mut harness, "Mirror id", "onion");
    assert_eq!(mirrors(&harness)[0].id, "onion");
    harness.get_by_label("Changed the mirror's id.");
    retype(&mut harness, "Mirror name", "Over Tor");
    assert_eq!(mirrors(&harness)[0].name.as_deref(), Some("Over Tor"));
    assert!(chosen(&harness, Role::RadioButton, "Mirror: Over Tor (onion)"));

    // The mirror's profile is its own: the site keeps none.
    press_on(&mut harness, Role::RadioButton, "Mirror profile: Onion (Tor, no script)");
    assert_eq!(mirrors(&harness)[0].profile, Profile::Onion);
    assert_eq!(harness.state().document().site().profile, Profile::None);
    harness.get_by_label_contains(&Profile::Onion.rules()[0].allows[..30]);

    press_on(&mut harness, Role::RadioButton, "Sign-in: its own");
    assert_eq!(mirrors(&harness)[0].sign_in, Some(Vec::new()));
    harness.get_by_label("No way to sign in: no one can sign in on this version.");
    press_on(&mut harness, Role::Button, "Add a way to sign in");
    let sign_in = mirrors(&harness)[0].sign_in.clone().unwrap_or_default();
    assert!(matches!(sign_in.as_slice(), [p] if matches!(p.kind, ProviderKind::Local { .. })), "{sign_in:?}");
    assert!(harness.state().document().site().backend.auth.is_empty(), "the site's own sign-in is untouched");
    harness.get_by_role_and_label(Role::TextInput, "Label (accounts)");

    press_on(&mut harness, Role::RadioButton, "Sign-in: the site's");
    assert_eq!(mirrors(&harness)[0].sign_in, None);
}

#[test]
fn removing_a_mirror_says_why_when_it_is_refused() {
    let mut harness = form(vec![onion()]);
    harness.state_mut().document_mut().apply(webcraft_edit::Command::SetShownOn { path: vec![0], on: vec!["onion".to_owned()] }).unwrap();
    harness.run();
    open_settings(&mut harness);
    press_on(&mut harness, Role::Button, "Remove this mirror");
    assert_eq!(mirrors(&harness).len(), 1, "an element is shown only there, so the mirror stays");
    // Said under the button and in the status line.
    let why = harness.query_all(egui_kittest::kittest::By::new().label_contains("is shown only on the mirror \"onion\"")).count();
    assert_eq!(why, 2);

    harness.state_mut().document_mut().apply(webcraft_edit::Command::SetShownOn { path: vec![0], on: Vec::new() }).unwrap();
    harness.run();
    press_on(&mut harness, Role::Button, "Remove this mirror");
    assert!(mirrors(&harness).is_empty());
    harness.get_by_label("Removed a mirror.");
    harness.get_by_label("No mirrors: the site is published as one version.");
}

#[test]
fn the_export_dialog_writes_the_version_chosen_and_nothing_only_another_version_shows() {
    let mut site: Site = slice_site();
    site.mirrors = vec![onion()];
    let mut tor = webcraft_model::Element::new(webcraft_model::Tag::P, "Over Tor").with_text("Reach us over Tor");
    tor.shown_on = vec!["onion".to_owned()];
    site.pages[0].body.push(tor);
    let (mut harness, log) = editor();
    harness.set_size(egui::vec2(1100.0, 1700.0));
    harness.state_mut().open_document(Document::new(site), None);
    harness.run();
    log.borrow_mut().answer("export_folder", webcraft_ui::Answer::Path(std::path::PathBuf::from("/out/main")));
    log.borrow_mut().answer("export_folder", webcraft_ui::Answer::Path(std::path::PathBuf::from("/out/onion")));

    // The site itself, chosen to start with: nothing only the mirror shows.
    press_with(&mut harness, Modifiers::CTRL, Key::E);
    harness.get_by_role_and_label(Role::RadioGroup, "Write this version:");
    assert!(chosen(&harness, Role::RadioButton, "The site"));
    press_on(&mut harness, Role::Button, "Next");
    press_on(&mut harness, Role::Button, "Choose folder…");
    harness.run_steps(3);

    // The mirror, chosen by keyboard.
    press_with(&mut harness, Modifiers::CTRL, Key::E);
    press_on(&mut harness, Role::RadioButton, "Onion (onion)");
    assert!(chosen(&harness, Role::RadioButton, "Onion (onion)"));
    press_on(&mut harness, Role::Button, "Next");
    press_on(&mut harness, Role::Button, "Choose folder…");
    harness.run_steps(3);

    let exported = log.borrow().exported.clone();
    assert_eq!(exported.len(), 2, "{:?}", log.borrow().told);
    assert!(!exported[0].contains("Reach us over Tor"), "the site itself leaves out what only the mirror shows");
    assert!(exported[1].contains("Reach us over Tor"), "the mirror has it");
}

#[test]
fn a_site_without_mirrors_has_no_version_to_choose_in_the_export_dialog() {
    let mut harness = form(Vec::new());
    press_with(&mut harness, Modifiers::CTRL, Key::E);
    harness.get_by_role_and_label(Role::Dialog, "Export");
    assert!(!has(&harness, Role::RadioGroup, "Write this version:"));
}
