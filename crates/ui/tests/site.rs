//! Managing the site: the Pages list box, the Site menu, the Problems list's keyboard, the Site
//! settings dialog and the sizes of the areas. Every test runs with the accessibility check on and
//! drives the editor from the keyboard or through AccessKit as assistive technology does.

mod common;

use common::slice::slice_site;
use common::{editor, focused_role, press, press_with};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_edit::Document;
use webcraft_model::{Element, Href, Page, Site, Tag};
use webcraft_ui::{App, AreaSizes};

/// An editor on the slice site (Home and About), nothing focused.
fn slice() -> Harness<'static, App> {
    let (mut harness, _log) = editor();
    harness.state_mut().open_document(Document::new(slice_site()), None);
    harness.run();
    harness
}

const SITE: usize = 3;
const VIEW: usize = 4;

/// Chooses `item` from the menu `menus_in` places to the right of File: opened from the keyboard
/// (F10, Right, Down), the item clicked.
fn choose(harness: &mut Harness<'_, App>, menus_in: usize, item: &str) {
    press(harness, Key::F10);
    for _ in 0..menus_in {
        press(harness, Key::ArrowRight);
    }
    press(harness, Key::ArrowDown);
    harness.get_by_role_and_label(Role::MenuItem, item).click();
    harness.run();
}

fn page(harness: &Harness<'_, App>) -> usize {
    harness.state().document().page()
}

fn slugs(harness: &Harness<'_, App>) -> Vec<String> {
    harness.state().document().site().pages.iter().map(|p| p.slug.clone()).collect()
}

/// Puts the keyboard in the field `label` and types `text` after what is there.
fn type_into(harness: &mut Harness<'_, App>, label: &str, text: &str) {
    harness.get_by_role_and_label(Role::TextInput, label).focus();
    harness.run();
    harness.event(egui::Event::Text(text.to_owned()));
    harness.run();
}

/// Puts the keyboard in the field `label`, selects what is there and types `text` over it.
fn replace_text(harness: &mut Harness<'_, App>, label: &str, text: &str) {
    harness.get_by_role_and_label(Role::TextInput, label).focus();
    harness.run();
    press(harness, Key::Home);
    press_with(harness, Modifiers::SHIFT, Key::End);
    harness.event(egui::Event::Text(text.to_owned()));
    harness.run();
}

/// The role and name of what has the keyboard, once the list's active option stands for it.
const PAGES_FOCUS: fn(&str) -> (Role, String) = |name| (Role::ListBoxOption, name.to_owned());

fn field_value(harness: &Harness<'_, App>, label: &str) -> String {
    harness.get_by_role_and_label(Role::TextInput, label).accesskit_node().value().unwrap_or_default()
}

/// Sends an AccessKit action to the node, as assistive technology does.
fn act(harness: &mut Harness<'_, App>, role: Role, label: &str, action: egui::accesskit::Action) {
    let (target_node, target_tree) = harness.get_by_role_and_label(role, label).accesskit_node().locate();
    harness.event(egui::Event::AccessKitActionRequest(egui::accesskit::ActionRequest { target_node, target_tree, action, data: None }));
    harness.run();
}

fn links_to(elements: &[Element], slug: &str) -> bool {
    elements.iter().any(|el| matches!(&el.tag, Tag::A { href: Href::Page(to) } if to == slug) || links_to(&el.children, slug))
}

// ---------------------------------------------------------------------------------------------
// The Pages list box

#[test]
fn down_in_pages_opens_the_next_page_and_the_list_is_one_widget_with_an_active_option() {
    let mut harness = slice();
    press(&mut harness, Key::F6);
    press(&mut harness, Key::Tab);
    assert_eq!(focused_role(&harness), Some(PAGES_FOCUS("Home (index)")), "Tab from the Pages heading enters the list; the open page stands for it");
    let list = harness.get_by_role_and_label(Role::ListBox, "Site pages");
    assert!(list.accesskit_node().data().active_descendant().is_some(), "the open page is the active option");
    assert_eq!(harness.get_by_role_and_label(Role::ListBoxOption, "Home (index)").accesskit_node().data().is_selected(), Some(true));

    press(&mut harness, Key::ArrowDown);
    assert_eq!(page(&harness), 1, "Down opens About");
    assert_eq!(harness.get_by_role_and_label(Role::ListBoxOption, "About (about)").accesskit_node().data().is_selected(), Some(true));
    assert_eq!(harness.get_by_role_and_label(Role::ListBoxOption, "Home (index)").accesskit_node().data().is_selected(), Some(false));
    assert_eq!(focused_role(&harness), Some(PAGES_FOCUS("About (about)")), "and the list keeps the keyboard");
    press(&mut harness, Key::ArrowDown);
    assert_eq!(page(&harness), 1, "Down stops at the last page");
    press(&mut harness, Key::Home);
    assert_eq!(page(&harness), 0);
    press(&mut harness, Key::End);
    assert_eq!(page(&harness), 1);
    press(&mut harness, Key::ArrowUp);
    assert_eq!(page(&harness), 0);
}

#[test]
fn assistive_technology_can_open_a_page_from_the_list() {
    let mut harness = slice();
    act(&mut harness, Role::ListBoxOption, "About (about)", egui::accesskit::Action::Click);
    assert_eq!(page(&harness), 1);
}

#[test]
fn alt_arrows_move_the_open_page_and_delete_removes_it() {
    let mut harness = slice();
    press(&mut harness, Key::F6);
    press(&mut harness, Key::Tab);
    press(&mut harness, Key::ArrowDown);
    press_with(&mut harness, Modifiers::ALT, Key::ArrowUp);
    assert_eq!(slugs(&harness), ["about", "index"]);
    assert_eq!(page(&harness), 0, "the open page is still About, now first");
    press_with(&mut harness, Modifiers::ALT, Key::ArrowDown);
    assert_eq!(slugs(&harness), ["index", "about"]);
    assert_eq!(page(&harness), 1);
    press_with(&mut harness, Modifiers::ALT, Key::ArrowDown);
    assert!(harness.state().status().contains("last page"), "{}", harness.state().status());
    // Delete asks to remove the open page: About is linked from Home, so it is refused.
    press(&mut harness, Key::Delete);
    assert_eq!(slugs(&harness), ["index", "about"]);
    assert!(harness.state().status().contains("links to it"), "{}", harness.state().status());
}

// ---------------------------------------------------------------------------------------------
// The Site menu

#[test]
fn add_page_suggests_a_name_from_the_title_and_opens_the_new_page_with_an_empty_main() {
    let mut harness = slice();
    choose(&mut harness, SITE, "Add page…");
    harness.get_by_role_and_label(Role::Dialog, "Add page");
    common::fits_a_phone(&mut harness);
    assert_eq!(focused_role(&harness), Some((Role::TextInput, "Title".to_owned())), "the dialog takes the keyboard");

    type_into(&mut harness, "Title", "About us");
    assert_eq!(field_value(&harness, "Page name"), "about-us", "the name follows the title");
    harness.get_by_label("File: about-us.html");

    harness.get_by_role_and_label(Role::Button, "Add").click();
    harness.run();
    assert_eq!(slugs(&harness), ["index", "about-us", "about"], "after the open page");
    assert_eq!(page(&harness), 1, "and it is open");
    let new = &harness.state().document().site().pages[1];
    assert_eq!(new.title, "About us");
    assert_eq!(new.body, vec![Element::new(Tag::Main, "")], "with an empty main");
    assert!(harness.query_by_role(Role::Dialog).is_none(), "the dialog is gone");
    assert_eq!(focused_role(&harness), Some(PAGES_FOCUS("About us (about-us)")), "and the keyboard is back in the Pages list");
}

#[test]
fn a_name_edited_by_hand_stops_following_the_title() {
    let mut harness = slice();
    choose(&mut harness, SITE, "Add page…");
    type_into(&mut harness, "Title", "News");
    assert_eq!(field_value(&harness, "Page name"), "news");
    type_into(&mut harness, "Page name", "-2");
    type_into(&mut harness, "Title", " and more");
    assert_eq!(field_value(&harness, "Page name"), "news-2");
}

#[test]
fn a_refusal_is_shown_in_the_dialog_which_stays_open() {
    let mut harness = slice();
    choose(&mut harness, SITE, "Add page…");
    type_into(&mut harness, "Title", "About");
    harness.get_by_role_and_label(Role::Button, "Add").click();
    harness.run();
    harness.get_by_role_and_label(Role::Dialog, "Add page");
    common::fits_a_phone(&mut harness);
    harness.get_by_label("Couldn't add the page: another page is already called \"about\"");
    harness.get_by_label("another page is already called \"about\"");
    assert_eq!(slugs(&harness), ["index", "about"]);
    // Esc closes it and the keyboard goes back to the list.
    press(&mut harness, Key::Escape);
    assert!(harness.query_by_role(Role::Dialog).is_none());
    assert_eq!(focused_role(&harness), Some(PAGES_FOCUS("Home (index)")));
    assert_eq!(slugs(&harness), ["index", "about"]);
}

#[test]
fn renaming_about_keeps_the_links_to_it_working() {
    let mut harness = slice();
    harness.state_mut().document_mut().set_page(1).unwrap();
    harness.run();
    choose(&mut harness, SITE, "Rename page…");
    harness.get_by_role_and_label(Role::Dialog, "Rename page");
    assert_eq!(field_value(&harness, "Title"), "About");
    assert_eq!(field_value(&harness, "Page name"), "about");
    type_into(&mut harness, "Page name", "-us");
    harness.get_by_role_and_label(Role::Button, "Rename").click();
    harness.run();
    assert_eq!(slugs(&harness), ["index", "about-us"]);
    let site = harness.state().document().site();
    assert!(links_to(&site.pages[0].body, "about-us"), "the menu's link now says about-us");
    assert!(!links_to(&site.pages[0].body, "about"));
    harness.get_by_role_and_label(Role::ListBoxOption, "About (about-us)");
}

#[test]
fn removing_a_page_that_is_linked_to_is_refused_with_the_sentence() {
    let mut harness = slice();
    harness.state_mut().document_mut().set_page(1).unwrap();
    harness.run();
    choose(&mut harness, SITE, "Remove page");
    assert_eq!(slugs(&harness), ["index", "about"]);
    assert_eq!(harness.state().status(), "Couldn't remove the page: page \"about\" can't be removed while \"Link\" on page \"index\" links to it");
}

#[test]
fn the_site_menu_removes_and_moves_pages_and_disables_what_cannot_apply() {
    let mut harness = slice();
    // Home is first: it can't move up.
    press(&mut harness, Key::F10);
    for _ in 0..SITE {
        press(&mut harness, Key::ArrowRight);
    }
    press(&mut harness, Key::ArrowDown);
    assert!(harness.get_by_role_and_label(Role::MenuItem, "Move page up").accesskit_node().is_disabled());
    assert!(!harness.get_by_role_and_label(Role::MenuItem, "Move page down").accesskit_node().is_disabled());
    harness.get_by_role_and_label(Role::MenuItem, "Move page down").click();
    harness.run();
    assert_eq!(slugs(&harness), ["about", "index"]);
    assert_eq!(page(&harness), 1);
}

// ---------------------------------------------------------------------------------------------
// The Problems list

fn site_with_an_empty_link() -> Site {
    let main = |children: Vec<Element>| Element::new(Tag::Main, "Content").with_children(children);
    let heading = || Element::new(Tag::Heading(1), "").with_text("Title");
    let clean = Page {
        slug: "index".into(),
        title: "Home".into(),
        body: vec![main(vec![heading()])],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
    let link = Element::new(Tag::A { href: Href::Url("https://example.com/".into()) }, "Link");
    let contacts = Page {
        slug: "contacts".into(),
        title: "Contacts".into(),
        body: vec![main(vec![heading(), link])],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
    let bare = Page {
        slug: "bare".into(),
        title: "Bare".into(),
        body: vec![Element::new(Tag::Heading(1), "").with_text("Bare"), Element::new(Tag::P, "")],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
    Site {
        style_island: None,
        fonts: Vec::new(),
        handover: false,
        designer: None,
        handover_note: None,
        backend: Default::default(),
        profile: Default::default(),
        canary_days: webcraft_model::DEFAULT_CANARY_DAYS,
        island_scripts: Default::default(),
        time_zone: None,
        sitemap: true,
        version_address: None,
        mirrors: Vec::new(),
        mirror: None,
        host: None,
        name: "Check".into(),
        lang: "en".into(),
        pages: vec![clean, contacts, bare],
        breakpoints: vec![],
        tokens: Vec::new(),
        theme: webcraft_model::Theme::default(),
    }
}

#[test]
fn enter_on_a_problem_opens_its_page_and_selects_its_element() {
    let (mut harness, _log) = editor();
    harness.state_mut().open_document(Document::new(site_with_an_empty_link()), None);
    harness.run();
    harness.get_by_role_and_label(Role::ListItem, "Contacts: a link has no text and no image alt text.");
    harness.get_by_role_and_label(Role::ListItem, "Bare: the page has no main element.");

    press_with(&mut harness, Modifiers::SHIFT, Key::F6);
    press(&mut harness, Key::Tab);
    let first = (Role::ListItem, "Contacts: a link has no text and no image alt text.".to_owned());
    assert_eq!(focused_role(&harness), Some(first), "Shift+F6 and Tab reach the list; its first row stands for it");
    assert_eq!(page(&harness), 0, "moving through the list opens nothing");
    press(&mut harness, Key::Enter);
    assert_eq!(page(&harness), 1, "Enter opens the first problem's page");
    assert_eq!(harness.state().document().selection(), Some(&vec![0, 1]), "and selects the empty link");

    // A page-only problem selects the page's first element.
    press(&mut harness, Key::ArrowDown);
    press(&mut harness, Key::Enter);
    assert_eq!(page(&harness), 2);
    assert_eq!(harness.state().document().selection(), Some(&vec![0]));
}

#[test]
fn a_click_on_a_problem_does_the_same() {
    let (mut harness, _log) = editor();
    harness.state_mut().open_document(Document::new(site_with_an_empty_link()), None);
    harness.run();
    act(&mut harness, Role::ListItem, "Contacts: a link has no text and no image alt text.", egui::accesskit::Action::Click);
    assert_eq!(page(&harness), 1);
    assert_eq!(harness.state().document().selection(), Some(&vec![0, 1]));
}

#[test]
fn stylesheet_code_is_reached_from_the_keyboard_and_a_refusal_is_shown_under_it() {
    let mut harness = slice();
    choose(&mut harness, SITE, "Site settings…");
    tab_to(&mut harness, Role::MultilineTextInput, "Stylesheet code");
    assert_eq!(focused_role(&harness), Some((Role::MultilineTextInput, "Stylesheet code".to_owned())));
    let node = harness.get_by_role_and_label(Role::MultilineTextInput, "Stylesheet code");
    assert!(node.accesskit_node().label().unwrap_or_default().starts_with("Stylesheet code"));

    node.focus();
    harness.run();
    harness.get_by_role_and_label(Role::MultilineTextInput, "Stylesheet code").set_text_value_accesskit("@import \"other.css\";");
    harness.run();
    harness.get_by_label("stylesheet code can't use @import; nothing is fetched");
    assert_eq!(harness.state().document().site().style_island, None);

    harness.get_by_role_and_label(Role::MultilineTextInput, "Stylesheet code").set_text_value_accesskit("a:hover { color: red; }\n");
    harness.run();
    assert!(harness.query_by_label("stylesheet code can't use @import; nothing is fetched").is_none());
    assert_eq!(harness.state().document().site().style_island.as_deref(), Some("a:hover { color: red; }\n"));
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

// ---------------------------------------------------------------------------------------------
// Site settings

#[test]
fn site_settings_renames_the_site_and_refuses_a_bad_language() {
    let mut harness = slice();
    choose(&mut harness, SITE, "Site settings…");
    harness.get_by_role_and_label(Role::Dialog, "Site settings");
    common::fits_a_phone(&mut harness);
    assert_eq!(focused_role(&harness), Some((Role::TextInput, "Site name".to_owned())));
    assert_eq!(field_value(&harness, "Site name"), "Slice");

    replace_text(&mut harness, "Site name", "Studio");
    press(&mut harness, Key::Enter);
    assert_eq!(harness.state().document().site().name, "Studio");
    assert_eq!(harness.state().title(), "Studio (edited) — WebCraft", "the title bar follows");

    replace_text(&mut harness, "Language", "english");
    press(&mut harness, Key::Enter);
    assert_eq!(harness.state().document().site().lang, "en", "the language is unchanged");
    harness.get_by_label("\"english\" isn't a language tag like en, fr-CA or zh-Hant");
    replace_text(&mut harness, "Language", "fr-CA");
    press(&mut harness, Key::Enter);
    assert_eq!(harness.state().document().site().lang, "fr-CA");
    assert!(harness.query_by_label("\"english\" isn't a language tag like en, fr-CA or zh-Hant").is_none(), "the refusal goes");

    press(&mut harness, Key::Escape);
    assert!(harness.query_by_role(Role::Dialog).is_none(), "Esc closes the dialog");
    assert_eq!(focused_role(&harness), Some(PAGES_FOCUS("Home (index)")));
}

#[test]
fn an_empty_site_name_is_refused_under_the_field() {
    let mut harness = slice();
    choose(&mut harness, SITE, "Site settings…");
    replace_text(&mut harness, "Site name", "   ");
    press(&mut harness, Key::Enter);
    harness.get_by_label("a site needs a name");
    assert_eq!(harness.state().document().site().name, "Slice");
}

#[test]
fn the_canary_age_is_a_number_field_with_or_without_the_onion_profile() {
    let mut harness = slice();
    choose(&mut harness, SITE, "Site settings…");
    harness.get_by_role_and_label(Role::TextInput, "Canary is stale after (days)");
    assert_eq!(field_value(&harness, "Canary is stale after (days)"), "14", "the default is shown");
    assert_eq!(harness.state().document().site().profile, webcraft_model::Profile::None, "and no profile is chosen");

    replace_text(&mut harness, "Canary is stale after (days)", "30");
    press(&mut harness, Key::Enter);
    assert_eq!(harness.state().document().site().canary_days, 30);
    harness.get_by_label("Changed when the canary is called stale.");

    // A refusal goes under the field and changes nothing; so does a word.
    replace_text(&mut harness, "Canary is stale after (days)", "0");
    press(&mut harness, Key::Enter);
    assert_eq!(harness.state().document().site().canary_days, 30);
    // Said under the field and, with "Couldn't change the site:" first, in the status line.
    assert_eq!(harness.query_all_by_label_contains("at least 1 day, not 0").count(), 2);
    replace_text(&mut harness, "Canary is stale after (days)", "soon");
    press(&mut harness, Key::Enter);
    assert_eq!(harness.state().document().site().canary_days, 30);
    harness.get_by_label("A whole number of days, at least 1.");

    // Under the onion profile the field is still there, beside the profile's rules.
    harness.state_mut().document_mut().apply(webcraft_edit::Command::SetProfile { profile: webcraft_model::Profile::Onion }).expect("applies");
    harness.run();
    harness.get_by_role_and_label(Role::TextInput, "Canary is stale after (days)");
    replace_text(&mut harness, "Canary is stale after (days)", "7");
    press(&mut harness, Key::Enter);
    assert_eq!(harness.state().document().site().canary_days, 7);
}

#[test]
fn adding_a_breakpoint_puts_its_mark_on_the_canvas_and_a_width_change_moves_it() {
    let mut harness = slice();
    choose(&mut harness, SITE, "Site settings…");
    type_into(&mut harness, "New breakpoint name", "tablet");
    type_into(&mut harness, "New breakpoint from (px)", "600");
    harness.get_by_role_and_label(Role::Button, "Add breakpoint").click();
    harness.run();
    let site = harness.state().document().site();
    assert!(site.breakpoints.iter().any(|b| b.id == "tablet" && b.min_width == 600.0));
    // The canvas draws the ruler's marks from the site's breakpoints, one toolbar button each.
    harness.get_by_role_and_label(Role::Button, "600 px (tablet)");
    // Smallest first: tablet (600) comes before wide (768).
    let rows: Vec<String> = harness
        .root()
        .children_recursive()
        .filter(|n| n.accesskit_node().role() == Role::TextInput)
        .filter_map(|n| n.accesskit_node().label())
        .filter(|l| l.starts_with("From ("))
        .collect();
    assert_eq!(rows, ["From (tablet)", "From (wide)"]);

    replace_text(&mut harness, "From (tablet)", "700");
    press(&mut harness, Key::Enter);
    harness.get_by_role_and_label(Role::Button, "700 px (tablet)");
    assert!(harness.query_by_role_and_label(Role::Button, "600 px (tablet)").is_none(), "the mark moved at once");
}

#[test]
fn breakpoint_refusals_are_shown_under_their_field() {
    let mut harness = slice();
    choose(&mut harness, SITE, "Site settings…");
    // A bad id.
    type_into(&mut harness, "New breakpoint name", "Tablet");
    type_into(&mut harness, "New breakpoint from (px)", "600");
    harness.get_by_role_and_label(Role::Button, "Add breakpoint").click();
    harness.run();
    harness.get_by_label("breakpoint name \"Tablet\" is empty or uses characters other than a-z, 0-9 and -");
    // An id in use.
    replace_text(&mut harness, "New breakpoint name", "wide");
    harness.get_by_role_and_label(Role::Button, "Add breakpoint").click();
    harness.run();
    harness.get_by_label("a breakpoint called \"wide\" already exists");
    // A breakpoint an element still overrides can't be removed.
    harness.get_by_role_and_label(Role::Button, "Remove wide").click();
    harness.run();
    assert!(harness.state().document().site().breakpoints.iter().any(|b| b.id == "wide"));
    // Said under the row and, with "Couldn't change the site:" first, in the status line.
    assert_eq!(harness.query_all_by_label_contains("still overrides it").count(), 2);
    // A width that isn't a number.
    replace_text(&mut harness, "From (wide)", "wide");
    press(&mut harness, Key::Enter);
    harness.get_by_label("A width is a number of pixels, like 768.");
    assert_eq!(harness.state().document().site().breakpoints[0].min_width, 768.0);
}

// ---------------------------------------------------------------------------------------------
// Area sizes

#[test]
fn view_bottom_larger_makes_the_bottom_area_40_px_taller() {
    let mut harness = slice();
    let before = harness.state().area_sizes();
    assert_eq!(before, AreaSizes::default());
    assert_eq!(before.bottom, 260.0, "the bottom area starts at 260");
    let top = |harness: &Harness<'_, App>| harness.get_by_role_and_label(Role::Heading, "Code").accesskit_node().raw_bounds().unwrap().y0;
    let heading_before = top(&harness);

    choose(&mut harness, VIEW, "Bottom Area Larger");
    harness.run_steps(3);
    let after = harness.state().area_sizes();
    assert_eq!(after.bottom, before.bottom + 40.0);
    assert_eq!((after.left, after.right), (before.left, before.right));
    assert!((heading_before - top(&harness) - 40.0).abs() < 0.5, "the area really is 40 px taller: {heading_before} then {}", top(&harness));

    choose(&mut harness, VIEW, "Bottom Area Smaller");
    harness.run_steps(3);
    assert_eq!(harness.state().area_sizes().bottom, before.bottom);
    choose(&mut harness, VIEW, "Left Area Larger");
    choose(&mut harness, VIEW, "Right Area Smaller");
    harness.run_steps(3);
    let sizes = harness.state().area_sizes();
    assert_eq!((sizes.left, sizes.right), (before.left + 40.0, before.right - 40.0));
}

#[test]
fn an_area_stops_at_its_limits_and_says_so() {
    let mut harness = slice();
    for _ in 0..30 {
        choose(&mut harness, VIEW, "Left Area Larger");
    }
    harness.run_steps(3);
    assert_eq!(harness.state().area_sizes().left, 600.0, "the left area stops at its widest");
    assert!(harness.state().status().contains("already as large as it goes"), "{}", harness.state().status());
}

#[test]
fn set_area_sizes_restores_sizes_and_falls_back_for_bad_ones() {
    let mut harness = slice();
    harness.state_mut().set_area_sizes(AreaSizes { left: 320.0, right: 300.0, bottom: 200.0 });
    harness.run_steps(3);
    assert_eq!(harness.state().area_sizes(), AreaSizes { left: 320.0, right: 300.0, bottom: 200.0 });
    harness.state_mut().set_area_sizes(AreaSizes { left: f32::NAN, right: 5000.0, bottom: -1.0 });
    harness.run_steps(3);
    assert_eq!(harness.state().area_sizes(), AreaSizes::default(), "missing or out-of-range values fall back to the defaults");
    assert_eq!(AreaSizes::from_saved(None, Some(350.0), None), AreaSizes { right: 350.0, ..AreaSizes::default() });
}

#[test]
fn the_panels_resize_handles_answer_assistive_technology() {
    let mut harness = slice();
    let before = harness.state().area_sizes();
    let handles: Vec<_> = harness.query_all_by_role_and_label(Role::Splitter, "Resize panel").map(|n| n.accesskit_node().locate()).collect();
    assert!(handles.len() >= 3, "a handle for each resizable area: {}", handles.len());
    // Increment on every handle: the three areas the View menu sizes all grow.
    for (target_node, target_tree) in handles {
        harness.event(egui::Event::AccessKitActionRequest(egui::accesskit::ActionRequest {
            target_node,
            target_tree,
            action: egui::accesskit::Action::Increment,
            data: None,
        }));
    }
    harness.run_steps(3);
    let after = harness.state().area_sizes();
    assert!(after.left > before.left && after.right > before.right && after.bottom > before.bottom, "{before:?} then {after:?}");
}
