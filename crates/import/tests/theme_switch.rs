//! A site WebCraft exported, including a light/dark switch, reads back with none of the switch's own
//! stylesheet rules left unread. Those selectors use attributes and `:not`, so the reader skips them;
//! they are WebCraft's, and `sheet::prepare` subtracts them the way it subtracts `base_rules()`.

use webcraft_export::export;
use webcraft_import::import;
use webcraft_model::{Colour, Element, Page, Paint, Site, Tag, Theme, Token, VideoHost, VideoLoad};

fn site() -> Site {
    let mut title = Element::new(Tag::Heading(1), "Title").with_text("Notes");
    title.style.color = Some(Paint::Token("ink".into()));
    let switch = Element::new(Tag::ModeSwitch { to_dark: "Dark".into(), to_light: "Light".into() }, "Switch");
    let video = Element::new(
        Tag::Video { host: VideoHost::YouTube, id: "YbJOTdZBX1g".into(), title: "Plain".into(), poster: None, load: VideoLoad::Player },
        "Video",
    );
    let main = Element::new(Tag::Main, "Main").with_children(vec![title, switch, video]);
    Site {
        island_scripts: Default::default(),
        time_zone: None,
        sitemap: true,
        version_address: None,
        mirror: None,
        mirrors: Vec::new(),
        style_island: None,
        name: "Notes".into(),
        lang: "en".into(),
        pages: vec![Page {
            inputs: Vec::new(),
            item: None,
            feed: None,
            slug: "index".into(),
            title: "Notes".into(),
            body: vec![main],
            code: None,
            access: Default::default(),
        }],
        breakpoints: Vec::new(),
        tokens: vec![Token {
            id: "ink".into(),
            name: "Ink".into(),
            light: Colour::rgb(0x11, 0x11, 0x11),
            dark: Some(Colour::rgb(0xee, 0xee, 0xee)),
            role: Default::default(),
        }],
        fonts: Vec::new(),
        theme: Theme { text: Paint::Token("ink".into()), ..Theme::default() },
        handover: false,
        designer: None,
        handover_note: None,
        backend: Default::default(),
        profile: Default::default(),
        canary_days: webcraft_model::DEFAULT_CANARY_DAYS,
        host: None,
    }
}

#[test]
fn an_exported_site_with_a_switch_dark_colours_and_a_video_leaves_no_stylesheet_rule_unread() {
    let site = site();
    let out = export(&site).expect("exports");
    let css = out.iter().find(|f| f.path == webcraft_export::STYLESHEET).map(|f| f.contents.clone()).unwrap_or_default();
    // The rules this test is about are actually written. A site with no switch would pass vacuously.
    assert!(css.contains(":root:not([data-theme=\"light\"])"), "{css}");
    assert!(css.contains(":root[data-theme=\"light\"]"), "{css}");
    assert!(css.contains(":root[data-theme=\"dark\"]"), "{css}");
    assert!(css.contains(":root:not([data-mode-js]) [data-mode-switch]"), "{css}");
    assert!(css.contains(":where(iframe)"), "{css}");
    let pages: Vec<_> = out.into_iter().filter(|f| f.path.ends_with(".html")).map(|f| (f.path, f.contents)).collect();
    let (back, report) = import(&pages, &css);
    // The switch's labels and `data-mode-switch` attribute stay reported: the importer does not read a
    // switch back as one yet. The stylesheet itself contributes nothing.
    let sheet: Vec<_> = report.items.iter().filter(|item| item.page.is_empty()).map(|item| item.what.clone()).collect();
    assert!(sheet.is_empty(), "WebCraft's own rules are not the designer's: {sheet:?}");
    assert_eq!(back.style_island, None, "a site WebCraft exported grows no stylesheet island");
}
