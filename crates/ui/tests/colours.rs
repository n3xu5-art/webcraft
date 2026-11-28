//! Colours in the editor: the paint picker in Properties and Site settings, the Colours table, and
//! the canvas in light and dark mode. Every test runs with the accessibility check on and drives
//! the editor from the keyboard or through AccessKit.

mod common;

use common::{editor, press};
use egui::accesskit::{Role, Toggled};
use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_edit::{Command, Document};
use webcraft_model::{Colour, Element, Mode, Paint, Site, Tag, Token};
use webcraft_ui::{App, blank_site};

const BRAND: Colour = Colour::rgb(0x1d, 0x2a, 0x3a);
const MAIN: [usize; 1] = [0];

/// A site with a brand colour, as Site settings would add it, and a main element.
fn site_with_brand(dark: Option<Colour>) -> Site {
    let mut site = blank_site();
    site.tokens.push(Token { id: "brand".into(), name: "Brand".into(), light: BRAND, dark, role: Default::default() });
    site.pages[0].body = vec![Element::new(Tag::Main, "Main").with_text("Hello")];
    site
}

fn open(site: Site) -> Harness<'static, App> {
    let (mut harness, _log) = editor();
    harness.set_size(egui::vec2(1100.0, 1700.0));
    harness.state_mut().open_document(Document::new(site), None);
    harness.state_mut().set_canvas_width("240");
    harness.state_mut().document_mut().select(Some(MAIN.to_vec())).unwrap();
    harness.run();
    harness
}

fn style_of(harness: &Harness<'_, App>) -> (Option<Paint>, Option<Paint>) {
    let main = &harness.state().document().open_page().unwrap().body[0];
    (main.style.background.clone(), main.style.color.clone())
}

fn pick(harness: &mut Harness<'_, App>, combo: &str, item: &str) {
    harness.get_by_role_and_label(Role::ComboBox, combo).click();
    harness.run();
    harness.get_by_role_and_label(Role::Button, item).scroll_to_me();
    harness.run();
    harness.get_by_role_and_label(Role::Button, item).click();
    harness.run();
}

fn says(harness: &Harness<'_, App>, text: &str) -> bool {
    harness.query_all_by_value(text).next().is_some()
}

fn value_of(harness: &Harness<'_, App>, role: Role, label: &str) -> Option<String> {
    harness.get_by_role_and_label(role, label).accesskit_node().value()
}

/// Puts `text` in the field in place of what is there, then leaves it with Enter.
fn type_and_enter(harness: &mut Harness<'_, App>, label: &str, text: &str) {
    harness.get_by_role_and_label(Role::TextInput, label).focus();
    harness.run();
    press(harness, Key::Home);
    harness.key_press_modifiers(Modifiers::SHIFT, Key::End);
    harness.run();
    if text.is_empty() {
        press(harness, Key::Delete);
    } else {
        harness.event(egui::Event::Text(text.to_owned()));
        harness.run();
    }
    press(harness, Key::Enter);
}

fn open_site_settings(harness: &mut Harness<'_, App>) {
    press(harness, Key::F10);
    for _ in 0..3 {
        press(harness, Key::ArrowRight);
    }
    press(harness, Key::ArrowDown);
    harness.get_by_role_and_label(Role::MenuItem, "Site settings…").click();
    harness.run();
    harness.get_by_role_and_label(Role::Dialog, "Site settings");
}

fn close_site_settings(harness: &mut Harness<'_, App>) {
    harness.get_by_role_and_label(Role::Button, "Close").click();
    harness.run();
}

fn toggled(harness: &Harness<'_, App>, label: &str) -> Option<Toggled> {
    harness.get_by_role_and_label(Role::Button, label).accesskit_node().toggled()
}

#[test]
fn a_new_site_starts_with_the_page_and_text_colours_and_a_theme_that_uses_them() {
    let site = blank_site();
    let ids: Vec<&str> = site.tokens.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["page", "text"]);
    assert_eq!(site.tokens[0].light, Colour::rgb(0xff, 0xff, 0xff));
    assert_eq!(site.tokens[0].dark, Some(Colour::rgb(0x12, 0x12, 0x12)));
    assert_eq!(site.tokens[1].light, Colour::rgb(0x1a, 0x1a, 0x1a));
    assert_eq!(site.tokens[1].dark, Some(Colour::rgb(0xe8, 0xe8, 0xe8)));
    assert_eq!(site.theme.page, Paint::Token("page".into()));
    assert_eq!(site.theme.text, Paint::Token("text".into()));
    // The document accepts it, and a person opening New gets the same.
    let (harness, _log) = editor();
    assert_eq!(harness.state().document().site().tokens.len(), 2);
}

#[test]
fn choosing_a_token_for_a_background_sets_the_token_and_the_canvas_draws_its_colour() {
    let mut harness = open(site_with_brand(None));
    // No paint yet: the combo says so.
    assert_eq!(value_of(&harness, Role::ComboBox, "Background").as_deref(), Some("None"));
    pick(&mut harness, "Background", "Brand #1d2a3a");
    assert_eq!(style_of(&harness).0, Some(Paint::Token("brand".into())));
    // The value says the token's name and its hex, so colour is not the only cue.
    assert_eq!(value_of(&harness, Role::ComboBox, "Background").as_deref(), Some("Brand #1d2a3a"));
    let colours = harness.state().canvas_colours().unwrap();
    assert_eq!(colours.elements[0].1, Some(BRAND), "the canvas draws the token's colour");
    // None goes back to inheriting, in the same menu.
    pick(&mut harness, "Background", "None");
    assert_eq!(style_of(&harness).0, None);
    assert_eq!(harness.state().canvas_colours().unwrap().elements[0].1, None);
}

#[test]
fn a_token_with_a_dark_value_says_both_in_the_combo() {
    let mut harness = open(site_with_brand(Some(Colour::WHITE)));
    pick(&mut harness, "Text colour", "Brand #1d2a3a, dark #ffffff");
    assert_eq!(value_of(&harness, Role::ComboBox, "Text colour").as_deref(), Some("Brand #1d2a3a, dark #ffffff"));
    assert_eq!(style_of(&harness).1, Some(Paint::Token("brand".into())));
}

#[test]
fn custom_with_a_bad_colour_shows_the_refusal_under_the_field_and_a_good_one_applies() {
    let mut harness = open(site_with_brand(None));
    pick(&mut harness, "Background", "Custom colour");
    assert_eq!(style_of(&harness).0, None, "choosing Custom alone changes nothing");
    assert_eq!(value_of(&harness, Role::ComboBox, "Background").as_deref(), Some("Custom colour"));
    // The hex field has the keyboard.
    assert_eq!(common::focused_role(&harness), Some((Role::TextInput, "Background hex".to_owned())));
    harness.event(egui::Event::Text("#zzz".to_owned()));
    harness.run();
    press(&mut harness, Key::Enter);
    let sentence = "\"#zzz\" isn't a colour like #1d2a3a";
    let shown = |harness: &Harness<'_, App>| harness.query_all_by_value(sentence).count();
    let refused = shown(&harness);
    assert!(refused >= 2, "the refusal is under the field and in the status line");
    assert_eq!(harness.state().status(), sentence);
    assert_eq!(style_of(&harness).0, None);

    type_and_enter(&mut harness, "Background hex", "#C0FFEE");
    assert_eq!(style_of(&harness).0, Some(Paint::Colour(Colour::rgb(0xc0, 0xff, 0xee))));
    assert!(shown(&harness) < refused, "a good colour clears the refusal under the field (the status line keeps its last word)");
    assert_eq!(value_of(&harness, Role::ComboBox, "Background").as_deref(), Some("Custom colour #c0ffee"));
}

#[test]
fn the_colours_table_adds_renames_and_removes_with_the_refusals_under_the_field() {
    let mut harness = open(blank_site());
    open_site_settings(&mut harness);

    // A bad light value is refused under its field and nothing is added.
    type_and_enter(&mut harness, "New colour name", "Brand");
    type_and_enter(&mut harness, "New colour id", "brand");
    type_and_enter(&mut harness, "New colour light value", "navy");
    assert!(says(&harness, "\"navy\" isn't a colour like #1d2a3a"));
    assert_eq!(harness.state().document().site().tokens.len(), 2);
    type_and_enter(&mut harness, "New colour light value", "#1d2a3a");
    assert_eq!(harness.state().document().site().tokens.len(), 3);
    assert_eq!(
        harness.state().document().site().tokens[2],
        Token { id: "brand".into(), name: "Brand".into(), light: BRAND, dark: None, role: Default::default() }
    );
    assert!(!says(&harness, "\"navy\" isn't a colour like #1d2a3a"));

    // A taken id is refused too.
    type_and_enter(&mut harness, "New colour name", "Again");
    type_and_enter(&mut harness, "New colour id", "brand");
    type_and_enter(&mut harness, "New colour light value", "#000000");
    assert_eq!(harness.state().document().site().tokens.len(), 3);
    assert!(says(&harness, "a colour or font with the id \"brand\" already exists"));

    // A dark value is a command of its own, on Enter.
    type_and_enter(&mut harness, "Dark (brand)", "#ffffff");
    assert_eq!(harness.state().document().site().tokens[2].dark, Some(Colour::WHITE));
    type_and_enter(&mut harness, "Dark (brand)", "");
    assert_eq!(harness.state().document().site().tokens[2].dark, None, "empty is none");
    type_and_enter(&mut harness, "Light (brand)", "nope");
    assert!(says(&harness, "\"nope\" isn't a colour like #1d2a3a"));
    assert_eq!(harness.state().document().site().tokens[2].light, BRAND);
    close_site_settings(&mut harness);
}

#[test]
fn renaming_a_colours_id_keeps_the_element_using_it() {
    let mut harness = open(site_with_brand(None));
    pick(&mut harness, "Background", "Brand #1d2a3a");
    open_site_settings(&mut harness);
    type_and_enter(&mut harness, "Colour id (brand)", "brand-blue");
    close_site_settings(&mut harness);
    let site = harness.state().document().site();
    assert_eq!(site.tokens[2].id, "brand-blue");
    assert_eq!(style_of(&harness).0, Some(Paint::Token("brand-blue".into())), "the element follows the id");
    assert_eq!(harness.state().canvas_colours().unwrap().elements[0].1, Some(BRAND));
}

#[test]
fn removing_a_colour_that_is_used_is_refused_with_the_sentence_and_an_unused_one_goes() {
    let mut harness = open(site_with_brand(None));
    pick(&mut harness, "Background", "Brand #1d2a3a");
    open_site_settings(&mut harness);
    harness.get_by_role_and_label(Role::Button, "Remove colour brand").click();
    harness.run();
    assert_eq!(harness.state().document().site().tokens.len(), 3);
    assert!(says(&harness, "colour \"brand\" can't be removed: element \"Main\" on page \"index\" still uses it"));
    harness.get_by_role_and_label(Role::Button, "Remove colour page").click();
    harness.run();
    assert!(says(&harness, "colour \"page\" can't be removed: the page theme still uses it"));
    close_site_settings(&mut harness);

    // Once nothing uses it, it can go.
    pick(&mut harness, "Background", "None");
    open_site_settings(&mut harness);
    harness.get_by_role_and_label(Role::Button, "Remove colour brand").click();
    harness.run();
    assert_eq!(harness.state().document().site().tokens.len(), 2);
    close_site_settings(&mut harness);
}

#[test]
fn the_page_pickers_set_the_theme() {
    let mut harness = open(site_with_brand(None));
    open_site_settings(&mut harness);
    assert_eq!(value_of(&harness, Role::ComboBox, "Page background").as_deref(), Some("Page #ffffff, dark #121212"));
    pick(&mut harness, "Page background", "Brand #1d2a3a");
    assert_eq!(harness.state().document().site().theme.page, Paint::Token("brand".into()));
    // The theme always has a paint: there is no None.
    harness.get_by_role_and_label(Role::ComboBox, "Page text").click();
    harness.run();
    assert!(harness.query_by_role_and_label(Role::Button, "None").is_none());
    harness.get_by_role_and_label(Role::ComboBox, "Page text").click();
    harness.run();
    // A custom colour is typed in the same field as anywhere else.
    pick(&mut harness, "Page text", "Custom colour");
    harness.event(egui::Event::Text("#zzz".to_owned()));
    harness.run();
    press(&mut harness, Key::Enter);
    assert!(says(&harness, "\"#zzz\" isn't a colour like #1d2a3a"));
    type_and_enter(&mut harness, "Page text hex", "#101010");
    assert_eq!(harness.state().document().site().theme.text, Paint::Colour(Colour::rgb(0x10, 0x10, 0x10)));
}

#[test]
fn light_mode_draws_the_page_from_the_theme_not_white() {
    let mut harness = open(blank_site());
    assert_eq!(harness.state().canvas_colours().unwrap().page, Colour::WHITE);
    let mut site = harness.state().document().site().clone();
    site.tokens[0].light = Colour::rgb(0xf0, 0xe8, 0xd8);
    let token = site.tokens[0].clone();
    harness.state_mut().document_mut().apply(Command::EditToken { id: "page".into(), token }).unwrap();
    harness.run();
    assert_eq!(harness.state().canvas_colours().unwrap().page, Colour::rgb(0xf0, 0xe8, 0xd8));
}

#[test]
fn giving_text_a_dark_value_shows_light_and_dark_and_dark_draws_the_page_dark() {
    // A site whose colours have no dark values: no buttons.
    let mut site = blank_site();
    for token in &mut site.tokens {
        token.dark = None;
    }
    site.pages[0].body = vec![Element::new(Tag::Main, "Main").with_text("Hello")];
    let mut harness = open(site);
    assert!(harness.query_by_role_and_label(Role::Button, "Dark").is_none(), "no dark mode, no buttons");
    assert!(harness.query_by_role_and_label(Role::Button, "Light").is_none());

    open_site_settings(&mut harness);
    type_and_enter(&mut harness, "Dark (text)", "#e8e8e8");
    close_site_settings(&mut harness);
    // Text now has a dark value, so the site has dark mode.
    assert_eq!(toggled(&harness, "Light"), Some(Toggled::True));
    assert_eq!(toggled(&harness, "Dark"), Some(Toggled::False));
    assert_eq!(harness.state().canvas_mode(), Mode::Light);

    // Dark, from the keyboard.
    harness.get_by_role_and_label(Role::Button, "Dark").focus();
    harness.run();
    press(&mut harness, Key::Enter);
    assert_eq!(toggled(&harness, "Dark"), Some(Toggled::True));
    assert_eq!(toggled(&harness, "Light"), Some(Toggled::False));
    assert_eq!(harness.state().canvas_mode(), Mode::Dark);
    assert_eq!(harness.state().status(), "Showing the page in dark mode.");
    let colours = harness.state().canvas_colours().unwrap();
    assert_eq!(colours.mode, Mode::Dark);
    assert_eq!(colours.elements[0].2, Colour::rgb(0xe8, 0xe8, 0xe8), "the text resolves in dark mode");
    assert_eq!(colours.page, Colour::WHITE, "the page token has no dark value, so it stays");

    // Give the page a dark value too, and the page behind everything goes dark.
    open_site_settings(&mut harness);
    type_and_enter(&mut harness, "Dark (page)", "#121212");
    close_site_settings(&mut harness);
    assert_eq!(harness.state().canvas_colours().unwrap().page, Colour::rgb(0x12, 0x12, 0x12));

    // And back to Light.
    harness.get_by_role_and_label(Role::Button, "Light").focus();
    harness.run();
    press(&mut harness, Key::Space);
    assert_eq!(harness.state().canvas_mode(), Mode::Light);
    assert_eq!(harness.state().canvas_colours().unwrap().page, Colour::WHITE);
}

#[test]
fn an_element_paint_follows_the_mode_and_a_site_without_dark_mode_is_always_light() {
    let mut harness = open(site_with_brand(Some(Colour::rgb(0xaa, 0xbb, 0xcc))));
    pick(&mut harness, "Background", "Brand #1d2a3a, dark #aabbcc");
    assert_eq!(harness.state().canvas_colours().unwrap().elements[0].1, Some(BRAND));
    harness.get_by_role_and_label(Role::Button, "Dark").click();
    harness.run();
    assert_eq!(harness.state().canvas_colours().unwrap().elements[0].1, Some(Colour::rgb(0xaa, 0xbb, 0xcc)));
    // The swatch is not a node, and nothing else says "dark" by colour alone: the combo does.
    assert_eq!(value_of(&harness, Role::ComboBox, "Background").as_deref(), Some("Brand #1d2a3a, dark #aabbcc"));
}
