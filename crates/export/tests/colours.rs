//! Colours in the output: the theme, tokens as custom properties, dark mode, and what is refused.

use webcraft_export::{ExportError, export};
use webcraft_model::{Colour, Element, Page, Paint, Site, Tag, Theme, Token};

fn token(id: &str, light: Colour, dark: Option<Colour>) -> Token {
    Token { id: id.into(), name: id.to_uppercase(), light, dark, role: Default::default() }
}

fn tokened(tag: Tag, name: &str, background: Option<&str>, color: Option<&str>) -> Element {
    let mut el = Element::new(tag, name).with_text("Words");
    el.style.background = background.map(|id| Paint::Token(id.into()));
    el.style.color = color.map(|id| Paint::Token(id.into()));
    el
}

fn site(tokens: Vec<Token>, theme: Theme, body: Vec<Element>) -> Site {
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
        name: "Colours".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Home".into(),
            body,
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        }],
        breakpoints: vec![],
        tokens,
        theme,
    }
}

fn sheet(site: &Site) -> String {
    let files = export(site).expect("exports");
    files.into_iter().find(|f| f.path == "style.css").map(|f| f.contents).unwrap_or_default()
}

const BRAND: Colour = Colour::rgb(0x1d, 0x2a, 0x3a);

#[test]
fn every_site_gets_color_scheme_and_a_themed_body() {
    let css = sheet(&site(vec![], Theme::default(), vec![]));
    assert!(css.contains("\n:root {\n  color-scheme: light;\n}\n\nbody {\n  background-color: #ffffff;\n  color: #1a1a1a;\n}\n"), "{css}");
    assert!(!css.contains("@media (prefers-color-scheme"));
}

#[test]
fn the_theme_comes_after_the_base_rules_and_before_the_classes() {
    let mut el = Element::new(Tag::Div, "Box");
    el.style.background = Some(Paint::Colour(BRAND));
    let css = sheet(&site(vec![], Theme::default(), vec![el]));
    let at = |needle: &str| css.find(needle).unwrap_or(usize::MAX);
    assert!(at("a {\n  color: inherit;") < at(":root {"));
    assert!(at(":root {") < at("\nbody {\n  background-color"));
    assert!(at("\nbody {\n  background-color") < at(".box {"));
    assert!(css.contains(".box {\n  background-color: #1d2a3a;\n}"), "a colour is its hex");
}

#[test]
fn a_token_an_element_uses_is_written_once_and_referenced() {
    let body = vec![tokened(Tag::Div, "Card", Some("brand"), None), tokened(Tag::Section, "Panel", Some("brand"), Some("brand"))];
    let css = sheet(&site(vec![token("brand", BRAND, None)], Theme::default(), body));
    assert_eq!(css.matches("--brand: #1d2a3a;").count(), 1, "{css}");
    assert!(css.contains(":root {\n  color-scheme: light;\n  --brand: #1d2a3a;\n}"), "{css}");
    assert!(css.contains(".card {\n  background-color: var(--brand);\n}"), "{css}");
    assert!(css.contains(".panel {\n  background-color: var(--brand);\n  color: var(--brand);\n}"), "{css}");
}

#[test]
fn a_token_nothing_uses_is_not_written() {
    let css = sheet(&site(vec![token("brand", BRAND, None), token("spare", Colour::rgb(1, 2, 3), Some(Colour::WHITE))], Theme::default(), vec![]));
    assert!(!css.contains("--brand"), "{css}");
    assert!(!css.contains("--spare"), "{css}");
    assert!(!css.contains("@media (prefers-color-scheme"), "no used token has a dark value, so there is no block");
    assert!(css.contains("color-scheme: light;\n"), "the only dark value is on a colour nothing uses, so the page stays light: {css}");
}

#[test]
fn tokens_are_written_in_the_sites_order_not_the_order_of_use() {
    let body = vec![tokened(Tag::Div, "B", Some("b"), None), tokened(Tag::Div, "A", Some("a"), None)];
    let tokens = vec![token("a", Colour::rgb(1, 1, 1), None), token("m", Colour::rgb(2, 2, 2), None), token("b", Colour::rgb(3, 3, 3), None)];
    let css = sheet(&site(tokens, Theme::default(), body));
    assert!(css.contains("  --a: #010101;\n  --b: #030303;\n"), "{css}");
    assert!(!css.contains("--m"));
}

#[test]
fn a_dark_value_gives_light_dark_and_the_media_block() {
    let body = vec![tokened(Tag::Div, "Card", Some("brand"), Some("ink"))];
    let tokens = vec![token("brand", BRAND, Some(Colour::rgb(0xaa, 0xbb, 0xcc))), token("ink", Colour::rgb(0, 0, 0), None)];
    let css = sheet(&site(tokens, Theme::default(), body));
    assert!(css.contains(":root {\n  color-scheme: light dark;\n  --brand: #1d2a3a;\n  --ink: #000000;\n}"), "{css}");
    assert!(
        css.contains("@media (prefers-color-scheme: dark) {\n  :root {\n    --brand: #aabbcc;\n  }\n}\n"),
        "only tokens with a dark value are in the block: {css}"
    );
    assert!(css.find("@media (prefers-color-scheme: dark)") < css.find("\nbody {\n  background-color"), "the block comes before the body rule");
}

#[test]
fn the_theme_may_be_tokens_and_they_are_written_too() {
    let theme = Theme { font: None, line_height: None, remember: None, page: Paint::Token("page".into()), text: Paint::Token("text".into()) };
    let tokens = vec![
        token("page", Colour::WHITE, Some(Colour::rgb(0x12, 0x12, 0x12))),
        token("text", Colour::rgb(0x1a, 0x1a, 0x1a), Some(Colour::rgb(0xe8, 0xe8, 0xe8))),
    ];
    let css = sheet(&site(tokens, theme, vec![]));
    assert!(css.contains("  --page: #ffffff;\n  --text: #1a1a1a;\n"), "{css}");
    assert!(css.contains("    --page: #121212;\n    --text: #e8e8e8;\n"), "{css}");
    assert!(css.contains("body {\n  background-color: var(--page);\n  color: var(--text);\n}"), "{css}");
}

#[test]
fn a_colour_with_alpha_is_written_with_it() {
    let mut el = Element::new(Tag::Div, "Veil");
    el.style.background = Some(Paint::Colour(Colour { r: 0, g: 0, b: 0, a: 0x80 }));
    assert!(sheet(&site(vec![], Theme::default(), vec![el])).contains("background-color: #00000080;"));
}

#[test]
fn a_paint_naming_a_token_the_site_does_not_have_is_refused() {
    let body = vec![tokened(Tag::Div, "Card", Some("gone"), None)];
    assert_eq!(export(&site(vec![], Theme::default(), body)), Err(ExportError::MissingToken("gone".into())));
    let theme = Theme { font: None, line_height: None, remember: None, page: Paint::Colour(Colour::WHITE), text: Paint::Token("gone".into()) };
    assert_eq!(export(&site(vec![], theme, vec![])), Err(ExportError::MissingToken("gone".into())));
    assert_eq!(ExportError::MissingToken("gone".into()).to_string(), "a colour is used that the site doesn't have: \"gone\"");
}

#[test]
fn a_token_id_that_could_break_the_stylesheet_is_refused() {
    for id in ["", "a b", "x;}", "Brand", "a--"] {
        let tokens = vec![token(id, BRAND, None)];
        let result = export(&site(tokens, Theme::default(), vec![]));
        if id == "a--" {
            assert!(result.is_ok(), "dashes are part of the rule");
        } else {
            assert_eq!(result, Err(ExportError::BadToken(id.into())), "{id:?}");
        }
    }
    let twice = vec![token("brand", BRAND, None), token("brand", BRAND, None)];
    assert_eq!(export(&site(twice, Theme::default(), vec![])), Err(ExportError::BadToken("brand".into())));
}
