//! Type in the output (`docs/design.md` §13): fonts as custom properties and `@font-face`, the text
//! declarations, the theme's body font, and the light/dark switch with its rules and script.

use webcraft_export::targets::{Target, export_target};
use webcraft_export::{ExportError, export};
use webcraft_model::{Case, Colour, Element, Font, FontFile, Generic, Page, Paint, Site, Tag, Theme, Token, file};

fn font(id: &str, families: &[&str], generic: Generic) -> Font {
    Font { id: id.into(), name: id.to_uppercase(), families: families.iter().map(|f| (*f).to_owned()).collect(), generic, files: Vec::new() }
}

fn site(fonts: Vec<Font>, theme: Theme, body: Vec<Element>) -> Site {
    Site {
        style_island: None,
        fonts,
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
        name: "Type".into(),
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
        tokens: vec![Token {
            id: "ink".into(),
            name: "Ink".into(),
            light: Colour::rgb(0x11, 0x11, 0x11),
            dark: Some(Colour::rgb(0xee, 0xee, 0xee)),
            role: Default::default(),
        }],
        theme,
    }
}

fn file_of(site: &Site, path: &str) -> String {
    let files = export(site).expect("exports");
    files.into_iter().find(|f| f.path == path).map(|f| f.contents).unwrap_or_default()
}

fn heading(font_id: Option<&str>) -> Element {
    let mut h = Element::new(Tag::Heading(1), "Title").with_text("Drawn to spec");
    h.style.font = font_id.map(str::to_owned);
    h
}

fn switch() -> Element {
    Element::new(Tag::ModeSwitch { to_dark: "Dark mode".into(), to_light: "Blueprint mode".into() }, "Mode")
}

fn ink_theme() -> Theme {
    Theme { text: Paint::Token("ink".into()), ..Theme::default() }
}

#[test]
fn a_used_font_is_written_once_in_root_and_referenced() {
    let head = font("head", &["Barlow Condensed", "Arial Narrow"], Generic::SansSerif);
    let css = file_of(&site(vec![head], Theme::default(), vec![heading(Some("head")), heading(Some("head"))]), "style.css");
    assert_eq!(css.matches("--head: \"Barlow Condensed\", \"Arial Narrow\", sans-serif;").count(), 1, "{css}");
    assert!(css.contains("font-family: var(--head);"), "{css}");
}

#[test]
fn an_unused_font_is_not_written() {
    let css = file_of(&site(vec![font("mono", &["IBM Plex Mono"], Generic::UiMonospace)], Theme::default(), vec![heading(None)]), "style.css");
    assert!(!css.contains("--mono"), "{css}");
}

#[test]
fn each_text_property_is_written() {
    let mut h = heading(Some("head"));
    h.style.weight = Some(700);
    h.style.line_height = Some(1.05);
    h.style.letter_spacing = Some(0.12);
    h.style.case = Some(Case::Upper);
    h.style.align = Some(webcraft_model::TextAlign::Center);
    let css = file_of(&site(vec![font("head", &["Barlow Condensed"], Generic::SansSerif)], Theme::default(), vec![h]), "style.css");
    for want in ["font-weight: 700;", "line-height: 1.05;", "letter-spacing: 0.12em;", "text-transform: uppercase;", "text-align: center;"] {
        assert!(css.contains(want), "{want} in {css}");
    }
}

#[test]
fn the_theme_sets_the_body_font_and_line_height() {
    let theme = Theme { font: Some("body".into()), line_height: Some(1.6), ..Theme::default() };
    let css = file_of(&site(vec![font("body", &["Barlow"], Generic::SystemUi)], theme, vec![]), "style.css");
    assert!(css.contains("--body: \"Barlow\", system-ui;"), "{css}");
    assert!(css.contains("  font-family: var(--body);\n  line-height: 1.6;\n}"), "{css}");
}

#[test]
fn font_files_become_font_face_rules_once_each() {
    let mut head = font("head", &["Barlow Condensed"], Generic::SansSerif);
    head.files = vec![
        FontFile { family: "Barlow Condensed".into(), src: "fonts/BarlowCondensed-700.woff2".into(), weight: 700, italic: false },
        FontFile { family: "Barlow Condensed".into(), src: "fonts/BarlowCondensed-600.ttf".into(), weight: 600, italic: false },
    ];
    let mut logo = font("logo", &["Saira Stencil One", "Barlow Condensed"], Generic::SansSerif);
    logo.files = vec![head.files[0].clone()];
    let mut a = heading(Some("head"));
    a.name = "A".into();
    let mut b = heading(Some("logo"));
    b.name = "B".into();
    let css = file_of(&site(vec![head, logo], Theme::default(), vec![a, b]), "style.css");
    assert_eq!(css.matches("@font-face").count(), 2, "{css}");
    assert!(css.contains("src: url(\"fonts/BarlowCondensed-700.woff2\") format(\"woff2\");\n  font-weight: 700;"), "{css}");
    assert!(css.contains("format(\"truetype\")"), "{css}");
}

#[test]
fn a_missing_font_or_a_bad_value_is_refused() {
    let err = export(&site(vec![], Theme::default(), vec![heading(Some("gone"))])).unwrap_err();
    assert!(matches!(err, ExportError::Type(_)), "{err:?}");
    let mut h = heading(None);
    h.style.weight = Some(0);
    assert!(matches!(export(&site(vec![], Theme::default(), vec![h])), Err(ExportError::Type(_))));
    let mut h = heading(None);
    h.style.letter_spacing = Some(2.0);
    assert!(matches!(export(&site(vec![], Theme::default(), vec![h])), Err(ExportError::Type(_))));
}

#[test]
fn a_site_without_a_switch_has_no_script_and_keeps_the_system_rule() {
    let s = site(vec![], ink_theme(), vec![heading(None)]);
    assert!(!file_of(&s, "index.html").contains("<script"));
    let css = file_of(&s, "style.css");
    assert!(css.contains("@media (prefers-color-scheme: dark) {\n  :root {\n    --ink: #eeeeee;"), "{css}");
    assert!(!css.contains("data-theme"), "{css}");
}

#[test]
fn a_switch_writes_both_labels_the_override_rules_and_the_script() {
    let theme = Theme { remember: Some("site:theme".into()), ..ink_theme() };
    let s = site(vec![], theme, vec![heading(None), switch()]);
    let html = file_of(&s, "index.html");
    assert!(html.contains("<button type=\"button\" data-mode-switch=\"\">"), "{html}");
    assert!(html.contains("<span data-to=\"dark\">Dark mode</span>"), "{html}");
    assert!(html.contains("<span data-to=\"light\">Blueprint mode</span>"), "{html}");
    let head_end = html.find("</head>").expect("has a head");
    let script = html.find("<script src=\"mode.js\"></script>").expect("links the script");
    assert!(script < head_end, "the script runs before the first paint");
    assert!(!html.contains("<script>"), "no script is written into the page: n3xu5's page CSP allows only scripts from the page's own origin");
    let js = file_of(&s, "mode.js");
    assert!(js.contains("var key = \"site:theme\";") && js.contains("localStorage.setItem(key, next)"), "{js}");
    let css = file_of(&s, "style.css");
    assert!(css.contains(":root:not([data-theme=\"light\"]) {\n    --ink: #eeeeee;"), "{css}");
    assert!(css.contains(":root[data-theme=\"dark\"] {\n  color-scheme: dark;\n  --ink: #eeeeee;"), "{css}");
    assert!(css.contains(":root[data-theme=\"light\"] {\n  color-scheme: light;\n}"), "{css}");
    assert!(css.contains(":root:not([data-mode-js]) [data-mode-switch] {\n  display: none;"), "{css}");
}

#[test]
fn without_a_key_the_choice_is_not_saved() {
    let js = file_of(&site(vec![], ink_theme(), vec![heading(None), switch()]), "mode.js");
    assert!(js.contains("data-mode-js") && !js.contains("localStorage"), "{js}");
}

#[test]
fn every_target_puts_the_script_in_the_head_with_no_template_delimiters() {
    let s = site(vec![], Theme { remember: Some("k".into()), ..ink_theme() }, vec![heading(None), switch()]);
    for target in Target::ALL {
        let files = export_target(&s, target).unwrap_or_else(|e| panic!("{target:?}: {e}"));
        let scripts: Vec<_> = files.iter().filter(|f| f.path == "mode.js" || f.path.ends_with("/mode.js")).collect();
        assert_eq!(scripts.len(), 1, "{target:?} writes the switch's script once, as a file");
        let js = &scripts[0].contents;
        assert!(js.contains("setAttribute(\"data-mode-js\""), "{target:?}");
        for delim in ["{{", "}}", "{%", "%}", "{#", "#}"] {
            assert!(!js.contains(delim), "{target:?} {}: {delim}", scripts[0].path);
        }
        assert!(
            files.iter().all(|f| !f.contents.contains("setAttribute(\"data-mode-js\"") || f.path.ends_with("mode.js")),
            "{target:?}: no page carries the script"
        );
        // Zola's pages are folders, so its addresses start from the site's root.
        let link = if target == Target::Zola { "src=\"/mode.js\"" } else { "src=\"mode.js\"" };
        let linking: Vec<_> = files.iter().filter(|f| f.contents.contains(link)).collect();
        assert!(!linking.is_empty(), "{target:?} links the script");
        if target == Target::Astro {
            assert!(linking.iter().all(|f| f.contents.contains("<script is:inline src=\"mode.js\">")), "Astro must not bundle it");
        }
    }
}

#[test]
fn a_site_with_fonts_and_a_switch_round_trips_through_the_file() {
    let mut h = heading(Some("head"));
    h.style.weight = Some(600);
    h.style.case = Some(Case::Capitalize);
    let s =
        site(vec![font("head", &["Barlow Condensed"], Generic::SansSerif)], Theme { remember: Some("a.b".into()), ..ink_theme() }, vec![h, switch()]);
    let text = file::to_json(&s).expect("saves");
    assert_eq!(file::from_json(&text).expect("opens"), s);
    assert!(text.contains("\"modeSwitch\"") && text.contains("\"toDark\""), "{text}");
}

#[test]
fn a_site_without_type_saves_without_the_new_keys() {
    let text = file::to_json(&site(vec![], Theme::default(), vec![heading(None)])).expect("saves");
    for key in ["\"fonts\"", "\"weight\"", "\"lineHeight\"", "\"letterSpacing\"", "\"case\"", "\"remember\"", "\"font\""] {
        assert!(!text.contains(key), "{key} in {text}");
    }
}
