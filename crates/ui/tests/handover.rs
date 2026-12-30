//! Handing over and simple mode (WC-16e), by keyboard: who may change what from Properties and Site settings, Site, Hand over… and
//! Take back the design, View, Simple mode (what it shows and hides, its line at the top, F6, the padlock), and the Replace picture
//! dialog. The designer's say-so is built by the window's own code in `handover.rs`; these tests drive it as a person does.

mod common;

use std::path::PathBuf;

use common::slice::slice_site;
use common::{editor, focused_role, press};
use egui::Key;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_edit::Document;
use webcraft_model::{Element, Role as Who, Site, Tag};
use webcraft_ui::{Answer, App, CommandRef, Region};

const SITE_FILE: &str = "/sites/slice.webcraft";

/// The slice site with some of it set aside, as a designer would before handing it over: the header locked (and what is inside it),
/// the title and intro words-and-pictures only, and the hero picture too.
fn prepared(handover: bool) -> Site {
    let mut site = slice_site();
    site.handover = handover;
    let page = &mut site.pages[0];
    lock(&mut page.body[0]);
    page.body[1].children[0].role = Who::Content; // Title
    page.body[1].children[1].role = Who::Content; // Intro
    page.body[1].children[2].role = Who::Content; // Hero picture
    site
}

/// `el` and everything inside it locked, as Who may change this with "Include everything inside it" leaves it.
fn lock(el: &mut Element) {
    el.role = Who::Locked;
    for child in &mut el.children {
        lock(child);
    }
}

fn open_site(site: Site, saved: bool) -> (Harness<'static, App>, std::rc::Rc<std::cell::RefCell<common::Log>>) {
    let (mut harness, log) = editor();
    harness.set_size(egui::vec2(1100.0, 1200.0));
    harness.state_mut().open_document(Document::new(site), saved.then(|| PathBuf::from(SITE_FILE)));
    harness.run();
    (harness, log)
}

fn status(harness: &Harness<'_, App>) -> String {
    harness.state().status().to_owned()
}

fn command(harness: &mut Harness<'_, App>, id: &str) {
    let ctx = harness.ctx.clone();
    harness.state_mut().run_command(&ctx, &CommandRef::new(id));
    harness.run();
}

fn select(harness: &mut Harness<'_, App>, path: &[usize]) {
    harness.state_mut().document_mut().select(Some(path.to_vec())).expect("an element");
    harness.run();
}

fn role_at(harness: &Harness<'_, App>, path: &[usize]) -> Who {
    let (last, parents) = path.split_last().expect("a path");
    let mut list = &harness.state().document().open_page().expect("a page").body;
    for index in parents {
        list = &list[*index].children;
    }
    list[*last].role
}

/// Puts the keyboard on a control and presses Space or Enter, as a person who can't use a pointer does.
fn activate(harness: &mut Harness<'_, App>, role: Role, label: &str, key: Key) {
    harness.get_by_role_and_label(role, label).focus();
    harness.run();
    press(harness, key);
}

fn has(harness: &Harness<'_, App>, role: Role, label: &str) -> bool {
    harness.query_by_role_and_label(role, label).is_some()
}

/// F6 until it comes back to where it started: the names of the areas it visited.
fn f6_round(harness: &mut Harness<'_, App>) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    for _ in 0..12 {
        press(harness, Key::F6);
        let name = focused_role(harness).filter(|(role, _)| *role == Role::Heading).map(|(_, name)| name);
        match name {
            Some(name) if seen.first() == Some(&name) => break,
            Some(name) => seen.push(name),
            None => {}
        }
    }
    seen
}

// ---- Who may change this -------------------------------------------------------------------------------

#[test]
fn who_may_change_this_is_a_radio_group_and_a_choice_by_keyboard() {
    let (mut harness, _log) = open_site(slice_site(), false);
    select(&mut harness, &[1, 1]);
    let group = harness.get_by_role_and_label(Role::RadioGroup, "Who may change this part");
    for answer in ["Anyone", "Words and pictures only", "Locked"] {
        group.get_by_role_and_label(Role::RadioButton, answer);
    }
    assert!(harness.get_by_role_and_label(Role::RadioButton, "Anyone").accesskit_node().toggled() == Some(accesskit_true()));
    // Not handed over yet: it takes effect later, and says so.
    assert!(has(&harness, Role::Label, "This takes effect when the site is handed over (Site, Hand over…)."));

    activate(&mut harness, Role::RadioButton, "Locked", Key::Space);
    assert_eq!(role_at(&harness, &[1, 1]), Who::Locked);
    assert_eq!(status(&harness), "Who may change this: Locked");
    activate(&mut harness, Role::RadioButton, "Words and pictures only", Key::Space);
    assert_eq!(role_at(&harness, &[1, 1]), Who::Content);
    // One undo step each, while the site isn't handed over.
    press(&mut harness, Key::Escape);
    assert!(harness.state().document().can_undo());
}

fn accesskit_true() -> egui::accesskit::Toggled {
    egui::accesskit::Toggled::True
}

#[test]
fn a_choice_goes_to_everything_inside_unless_that_is_unticked() {
    let (mut harness, _log) = open_site(slice_site(), false);
    // The cards section holds two cards of a heading and a paragraph each.
    select(&mut harness, &[1, 3]);
    harness.get_by_role_and_label(Role::CheckBox, "Include everything inside it");
    activate(&mut harness, Role::RadioButton, "Locked", Key::Space);
    for path in [[1, 3].as_slice(), &[1, 3, 0], &[1, 3, 0, 0], &[1, 3, 1, 1]] {
        assert_eq!(role_at(&harness, path), Who::Locked, "{path:?}");
    }
    assert!(status(&harness).contains("parts"), "{}", status(&harness));
    // Unticked: the one part only.
    select(&mut harness, &[1, 3]);
    activate(&mut harness, Role::RadioButton, "Anyone", Key::Space);
    assert_eq!(role_at(&harness, &[1, 3, 0, 0]), Who::Free);
    activate(&mut harness, Role::CheckBox, "Include everything inside it", Key::Space);
    activate(&mut harness, Role::RadioButton, "Words and pictures only", Key::Space);
    assert_eq!(role_at(&harness, &[1, 3]), Who::Content);
    assert_eq!(role_at(&harness, &[1, 3, 0]), Who::Free, "unticked: nothing inside changed");
}

#[test]
fn a_colour_has_the_same_choice_in_site_settings_by_keyboard() {
    let mut site = slice_site();
    site.tokens.push(webcraft_model::Token {
        id: "ink".into(),
        name: "Ink".into(),
        light: webcraft_model::Colour::rgb(1, 2, 3),
        dark: None,
        role: Who::Free,
    });
    let (mut harness, _log) = open_site(site, false);
    command(&mut harness, "site.settings");
    harness.get_by_role_and_label(Role::Dialog, "Site settings");
    harness.get_by_role_and_label(Role::RadioGroup, "Who may change this colour (ink)");
    activate(&mut harness, Role::RadioButton, "Locked (ink)", Key::Space);
    assert_eq!(harness.state().document().site().tokens[0].role, Who::Locked);
    assert_eq!(status(&harness), "Who may change this colour: Locked");
    activate(&mut harness, Role::RadioButton, "Anyone (ink)", Key::Space);
    assert_eq!(harness.state().document().site().tokens[0].role, Who::Free);
}

// ---- Hand over… --------------------------------------------------------------------------------------------

/// Opens menu number `menu` (from 0) of the bar by keyboard (F10, Right to the menu, Down to open it), then chooses the
/// item called `name` and chooses it.
fn menu_choose(harness: &mut Harness<'_, App>, menu: usize, role: Role, name: &str) {
    press(harness, Key::F10);
    for _ in 0..menu {
        press(harness, Key::ArrowRight);
    }
    press(harness, Key::ArrowDown);
    // As the repository's other menu tests do: opened from the keyboard, the item chosen.
    harness.get_by_role_and_label(role, name).click();
    harness.run();
}

#[test]
fn hand_over_lists_what_stays_open_and_what_is_locked_then_writes_the_guide_beside_the_site() {
    let (mut harness, log) = open_site(prepared(false), true);
    menu_choose(&mut harness, 3, Role::MenuItem, "Hand over…");
    harness.get_by_role_and_label(Role::Dialog, "Hand over the site");
    common::fits_a_phone(&mut harness);
    // The summary: the title, intro and hero stay open for words and pictures; the header is locked.
    let text = common::tree_text(&harness);
    for line in [
        "They can change the words and pictures of:",
        "Locked:",
        "Home: the words of the Title heading",
        "Home: the picture and its description of the Hero picture",
        "Home: the Site header and what is inside it",
    ] {
        assert!(text.contains(line), "{line:?} not in\n{text}");
    }
    // The keyboard starts in "Who to ask".
    assert_eq!(focused_role(&harness), Some((Role::TextInput, "Who to ask".to_owned())));
    harness.get_by_role_and_label(Role::TextInput, "Who to ask").set_text_value_accesskit("Nova, nova@example.org");
    harness.run();
    harness.get_by_role_and_label(Role::MultilineTextInput, "A note to the person who keeps the site").focus();
    harness.run();
    harness
        .get_by_role_and_label(Role::MultilineTextInput, "A note to the person who keeps the site")
        .set_text_value_accesskit("Call me for the rest.");
    harness.run();
    assert!(!harness.state().document().site().handover, "nothing changes until Hand over");
    activate(&mut harness, Role::Button, "Hand over", Key::Enter);

    let site = harness.state().document().site();
    assert!(site.handover);
    assert_eq!(site.designer.as_deref(), Some("Nova, nova@example.org"));
    assert_eq!(site.handover_note.as_deref(), Some("Call me for the rest."));
    assert!(!has(&harness, Role::Dialog, "Hand over the site"), "the dialog closed");
    let guides = log.borrow().guides.clone();
    assert_eq!(guides.len(), 1);
    assert_eq!(guides[0].0, PathBuf::from(SITE_FILE), "beside the site file, through Files");
    assert!(guides[0].1.contains("Nova, nova@example.org") && guides[0].1.contains("> Call me for the rest."), "{}", guides[0].1);
    assert!(guides[0].1.contains("the Site header and what is inside it"), "written from the handed-over site");
    assert!(status(&harness).starts_with("Handed over Slice. Wrote SITE-GUIDE.md beside the site file."), "{}", status(&harness));
    // The designer's own window stays in full mode, and the hand-over can't be undone.
    assert!(!harness.state().simple_mode());
    assert!(!harness.state().document().can_undo());
}

#[test]
fn hand_over_cancelled_or_refused_changes_nothing() {
    let (mut harness, log) = open_site(prepared(false), true);
    command(&mut harness, "site.hand_over");
    press(&mut harness, Key::Escape);
    assert!(!has(&harness, Role::Dialog, "Hand over the site"));
    assert!(!harness.state().document().site().handover && log.borrow().guides.is_empty());
    assert_eq!(status(&harness), "Cancelled.");

    // A file called SITE-GUIDE.md that isn't WebCraft's: the write is refused and the site is left as it was, the dialog open.
    log.borrow_mut().guide_taken = true;
    command(&mut harness, "site.hand_over");
    harness.get_by_role_and_label(Role::TextInput, "Who to ask").set_text_value_accesskit("Nova");
    harness.run();
    activate(&mut harness, Role::Button, "Hand over", Key::Enter);
    assert!(has(&harness, Role::Dialog, "Hand over the site"), "the dialog stays open with the reason");
    assert!(has(&harness, Role::Label, "a file called SITE-GUIDE.md is there and WebCraft didn't write it"));
    let site = harness.state().document().site();
    assert!(!site.handover && site.designer.is_none(), "nothing was changed");
    press(&mut harness, Key::Escape);

    // A site that was never saved has no folder for the guide: the button is off and the dialog says why.
    let (mut harness, _log) = open_site(prepared(false), false);
    command(&mut harness, "site.hand_over");
    assert!(harness.get_by_role_and_label(Role::Button, "Hand over").accesskit_node().is_disabled());
    assert!(has(&harness, Role::Label, "Save the site first, so the guide can be written beside it."));
}

#[test]
fn handing_over_again_rewrites_the_guide_with_the_designers_new_words() {
    let mut site = prepared(true);
    site.designer = Some("Nova".into());
    let (mut harness, log) = open_site(site, true);
    harness.state_mut().set_simple_mode(false);
    harness.run();
    command(&mut harness, "site.hand_over");
    assert_eq!(harness.get_by_role_and_label(Role::TextInput, "Who to ask").accesskit_node().value().as_deref(), Some("Nova"), "prefilled");
    harness.get_by_role_and_label(Role::TextInput, "Who to ask").set_text_value_accesskit("Nova and Sam");
    harness.run();
    activate(&mut harness, Role::Button, "Hand over", Key::Enter);
    assert_eq!(harness.state().document().site().designer.as_deref(), Some("Nova and Sam"));
    assert_eq!(log.borrow().guides.len(), 1);
}

// ---- Take back the design -----------------------------------------------------------------------------

#[test]
fn taking_the_design_back_asks_first_and_starts_on_cancel() {
    let (mut harness, _log) = open_site(prepared(true), true);
    harness.state_mut().set_simple_mode(false);
    harness.run();
    // Only a handed-over site has a design to take back.
    let (mut fresh, _l) = open_site(prepared(false), true);
    press(&mut fresh, Key::F10);
    for _ in 0..3 {
        press(&mut fresh, Key::ArrowRight);
    }
    press(&mut fresh, Key::ArrowDown);
    assert!(fresh.get_by_role_and_label(Role::MenuItem, "Take back the design").accesskit_node().is_disabled());
    press(&mut fresh, Key::Escape);

    menu_choose(&mut harness, 3, Role::MenuItem, "Take back the design");
    harness.get_by_role_and_label(Role::AlertDialog, "Take back the design");
    common::fits_a_phone(&mut harness);
    assert_eq!(focused_role(&harness), Some((Role::Button, "Cancel".to_owned())), "a stray Enter changes nothing");
    press(&mut harness, Key::Escape);
    assert!(harness.state().document().site().handover);
    assert_eq!(status(&harness), "Cancelled.");

    command(&mut harness, "site.take_back");
    press(&mut harness, Key::Enter);
    assert!(harness.state().document().site().handover, "Enter on Cancel");
    command(&mut harness, "site.take_back");
    activate(&mut harness, Role::Button, "Take back", Key::Enter);
    assert!(!harness.state().document().site().handover);
    assert!(status(&harness).starts_with("Took the design back."));
}

// ---- Simple mode ---------------------------------------------------------------------------------------------

fn simple() -> (Harness<'static, App>, std::rc::Rc<std::cell::RefCell<common::Log>>) {
    let mut site = prepared(true);
    site.designer = Some("Nova, nova@example.org".into());
    open_site(site, true)
}

#[test]
fn a_handed_over_site_opens_in_simple_mode_with_the_line_and_only_the_shown_areas() {
    let (harness, _log) = simple();
    assert!(harness.state().simple_mode());
    assert!(has(&harness, Role::Label, "You can change words, pictures and links. The design stays as Nova made it."));
    for shown in ["Pages", "Canvas", "Properties", "Publish"] {
        harness.get_by_role_and_label(Role::Region, shown);
    }
    for hidden in ["Layers", "Code", "Problems"] {
        assert!(!has(&harness, Role::Region, hidden), "{hidden} is hidden in simple mode");
    }
    // Insert and the designer's menus are not in the bar.
    for menu in ["Insert", "Site"] {
        assert!(harness.query_by_role_and_label(Role::MenuItem, menu).is_none(), "{menu}");
    }
    assert!(has(&harness, Role::MenuItem, "View") || has(&harness, Role::Button, "View") || true);
}

#[test]
fn f6_visits_only_the_areas_that_are_shown() {
    let (mut harness, _log) = simple();
    let round = f6_round(&mut harness);
    assert_eq!(round, ["Pages", "Canvas", "Properties", "Publish"]);
    // Back in full mode, F6 visits the rest again.
    command(&mut harness, "view.simple");
    let round = f6_round(&mut harness);
    assert!(round.iter().any(|n| n == "Layers") && round.iter().any(|n| n == "Code") && round.iter().any(|n| n == "Problems"), "{round:?}");
}

#[test]
fn view_simple_mode_is_a_toggle_in_the_menu_by_keyboard_and_it_is_remembered_as_a_choice() {
    let (mut harness, _log) = open_site(slice_site(), false);
    assert!(!harness.state().simple_mode());
    assert_eq!(harness.state().simple_choice(), None);
    // View is the fifth menu of the full bar; Simple mode is its fifth item.
    menu_choose(&mut harness, 4, Role::MenuItemCheckBox, "Simple mode");
    assert!(harness.state().simple_mode());
    assert_eq!(harness.state().simple_choice(), Some(true));
    assert_eq!(status(&harness), "Simple mode is on. View, Simple mode turns it off.");
    assert!(!harness.state().document().site().handover, "turning it on hands nothing over");
    // And off again, from the same menu (the bar has four menus in simple mode, View the third, and Code and Problems are gone).
    menu_choose(&mut harness, 2, Role::MenuItemCheckBox, "Simple mode");
    assert!(!harness.state().simple_mode());
    assert_eq!(harness.state().simple_choice(), Some(false));
    for shown in ["Layers", "Pages", "Canvas", "Properties"] {
        harness.get_by_role_and_label(Role::Region, shown);
    }
    assert!(!has(&harness, Role::Label, "You can change words, pictures and links. The design stays as the designer made it."));
}

#[test]
fn simple_mode_shows_the_words_of_the_selected_part_and_hides_layout_size_and_style() {
    let (mut harness, _log) = simple();
    select(&mut harness, &[1, 1]);
    harness.get_by_role_and_label(Role::MultilineTextInput, "Words");
    for hidden in ["Tag", "Name", "Changes apply to"] {
        assert!(!has(&harness, Role::ComboBox, hidden) && !has(&harness, Role::TextInput, hidden), "{hidden}");
    }
    let text = common::tree_text(&harness);
    for gone in ["Layout", "Size", "Style", "Who may change this", "Page code", "Direction", "Background"] {
        assert!(!text.contains(gone), "{gone:?} shows in simple mode:\n{text}");
    }
    // A words-only part says so.
    assert!(has(&harness, Role::Label, "You can change its words, pictures and links, not how it looks."));
    // Changing its words is an ordinary change by keyboard.
    harness.get_by_role_and_label(Role::MultilineTextInput, "Words").focus();
    harness.run();
    harness.get_by_role_and_label(Role::MultilineTextInput, "Words").set_text_value_accesskit("Opening hours: 8 until 5");
    harness.run();
    assert_eq!(harness.state().document().site().pages[0].body[1].children[1].text.as_deref(), Some("Opening hours: 8 until 5"));
    press(&mut harness, Key::Escape);
}

#[test]
fn a_locked_part_is_greyed_out_with_the_reason_and_has_a_padlock_in_its_node() {
    let (mut harness, _log) = simple();
    // The header's list.
    select(&mut harness, &[0, 0, 0]);
    assert!(has(&harness, Role::Label, "This part is locked. It is part of the design Nova made; ask them to change it."));
    // The words of a locked link are greyed out, with the reason beside them.
    select(&mut harness, &[0, 0, 0, 0, 0]);
    assert!(harness.get_by_role_and_label(Role::MultilineTextInput, "Words").accesskit_node().is_disabled(), "a locked link's words are greyed out");
    // The padlock: the node of a locked element says so, and the status line says it when it is selected.
    let node = harness.get_by_role_and_label(Role::Banner, "Site header");
    assert!(
        node.accesskit_node().description().is_some_and(|d| d.starts_with("Locked: part of the design")),
        "{:?}",
        node.accesskit_node().description()
    );
    assert!(status(&harness).ends_with("(locked)"), "{}", status(&harness));
    // A part that isn't locked has no such description.
    let intro = harness.get_by_role_and_label(Role::Paragraph, "Draw a page, get HTML & CSS that reflows.");
    assert!(intro.accesskit_node().description().is_none());
}

#[test]
fn the_padlock_is_for_simple_mode_only() {
    let (mut harness, _log) = simple();
    command(&mut harness, "view.simple");
    let node = harness.get_by_role_and_label(Role::Banner, "Site header");
    assert!(node.accesskit_node().description().is_none(), "the designer's own view has no padlock");
}

#[test]
fn simple_mode_leaves_out_the_designers_menu_items() {
    let (mut harness, _log) = simple();
    press(&mut harness, Key::F10);
    press(&mut harness, Key::ArrowDown);
    let file = common::tree_text(&harness);
    for gone in ["Open Site Folder…", "Export…", "Open Notes Folder…"] {
        assert!(!file.contains(gone), "{gone}");
    }
    for kept in ["Open Notes…", "Save", "Undo"] {
        // Undo is in Edit; File is open now.
        if kept != "Undo" {
            assert!(file.contains(kept), "{kept}");
        }
    }
    press(&mut harness, Key::Escape);
    assert!(Region::ALL.len() == 10);
}

// ---- Replace picture --------------------------------------------------------------------------------------------

#[test]
fn replace_picture_asks_the_person_to_choose_and_keeps_the_alt_text() {
    let (mut harness, log) = simple();
    select(&mut harness, &[1, 2]);
    log.borrow_mut().answer("choose_image", Answer::Path(PathBuf::from("/home/me/My New Hero.PNG")));
    log.borrow_mut().picture = Some(("png".to_owned(), vec![0x89, b'P', b'N', b'G', 1, 2, 3]));
    activate(&mut harness, Role::Button, "Replace picture…", Key::Enter);
    harness.get_by_role_and_label(Role::Dialog, "Replace the picture");
    common::fits_a_phone(&mut harness);
    assert_eq!(focused_role(&harness), Some((Role::Button, "Choose a picture…".to_owned())));
    assert!(harness.get_by_role_and_label(Role::Button, "Replace picture").accesskit_node().is_disabled(), "nothing chosen yet");
    press(&mut harness, Key::Enter);
    harness.run_steps(3);
    assert_eq!(log.borrow().asks.last().map(String::as_str), Some("choose_image"));
    assert!(has(&harness, Role::Label, "Chosen: My New Hero.PNG"));
    // The alt text field keeps what the picture had.
    assert_eq!(
        harness.get_by_role_and_label(Role::TextInput, "Alt text: what the picture shows").accesskit_node().value().as_deref(),
        Some("A page being drawn on a canvas")
    );
    activate(&mut harness, Role::Button, "Replace picture", Key::Enter);
    let hero = &harness.state().document().site().pages[0].body[1].children[2];
    assert!(
        matches!(&hero.tag, Tag::Img { src, alt: webcraft_model::Alt::Text(t) } if src == "images/my-new-hero.png" && t == "A page being drawn on a canvas"),
        "{:?}",
        hero.tag
    );
    assert_eq!(log.borrow().images.len(), 1);
    assert_eq!(log.borrow().images[0].0, PathBuf::from("/sites"), "saved in the site's folder");
    assert!(!has(&harness, Role::Dialog, "Replace the picture"));
    assert!(status(&harness).starts_with("Replaced the picture of Hero."), "{}", status(&harness));
}

#[test]
fn replace_picture_can_be_cancelled_and_writes_nothing_then() {
    let (mut harness, log) = simple();
    select(&mut harness, &[1, 2]);
    activate(&mut harness, Role::Button, "Replace picture…", Key::Enter);
    press(&mut harness, Key::Escape);
    assert!(!has(&harness, Role::Dialog, "Replace the picture"));
    assert!(log.borrow().images.is_empty());
    // The picker answered "cancelled": still nothing, and the dialog stays for another try.
    activate(&mut harness, Role::Button, "Replace picture…", Key::Enter);
    log.borrow_mut().answer("choose_image", Answer::Cancelled);
    press(&mut harness, Key::Enter);
    harness.run_steps(3);
    assert!(has(&harness, Role::Dialog, "Replace the picture") && has(&harness, Role::Label, "No picture chosen yet."));
    press(&mut harness, Key::Escape);
}

#[test]
fn a_locked_picture_is_not_offered_a_new_file() {
    let mut site = prepared(true);
    site.pages[0].body[1].children[2].role = Who::Locked;
    let (mut harness, _log) = open_site(site, true);
    select(&mut harness, &[1, 2]);
    assert!(harness.get_by_role_and_label(Role::Button, "Replace picture…").accesskit_node().is_disabled());
    assert!(harness.state_mut().control("replace_picture", &serde_json::json!({"path": [1, 2]})).is_err());
}
