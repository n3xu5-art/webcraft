//! Colours, paints, tokens and the theme: how they read, write, resolve and compare, and how a file
//! that breaks the rules is refused.

use webcraft_model::file::{FileError, from_json, to_json};
use webcraft_model::{Breakpoint, Colour, Element, Mode, Page, Paint, Site, Tag, Theme, Token, contrast, tokens_ok};

fn token(id: &str, light: Colour, dark: Option<Colour>) -> Token {
    Token { id: id.into(), name: id.to_uppercase(), light, dark, role: Default::default() }
}

fn site(tokens: Vec<Token>, body: Vec<Element>) -> Site {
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
        breakpoints: vec![Breakpoint { id: "wide".into(), min_width: 768.0 }],
        tokens,
        theme: Theme::default(),
    }
}

#[test]
fn a_colour_reads_hex_with_or_without_alpha_and_writes_it_back() {
    assert_eq!(Colour::parse("#1d2a3a"), Ok(Colour::rgb(0x1d, 0x2a, 0x3a)));
    assert_eq!(Colour::parse("#1D2A3A80"), Ok(Colour { r: 0x1d, g: 0x2a, b: 0x3a, a: 0x80 }));
    assert_eq!(Colour::parse("  #ffffff "), Ok(Colour::WHITE));
    assert_eq!(Colour::rgb(0x1d, 0x2a, 0x3a).hex(), "#1d2a3a");
    assert_eq!(Colour { r: 1, g: 2, b: 3, a: 0x80 }.hex(), "#01020380");
    assert_eq!(Colour { r: 1, g: 2, b: 3, a: 254 }.hex(), "#010203fe", "almost opaque keeps its alpha");
    for r in [0u8, 1, 127, 128, 254, 255] {
        let colour = Colour { r, g: 255 - r, b: r / 2, a: 255 - r / 3 };
        assert_eq!(Colour::parse(&colour.hex()), Ok(colour));
    }
}

#[test]
fn names_short_hex_and_other_text_are_refused_with_a_sentence() {
    for text in ["navy", "#fff", "#12345", "#1234567", "#12345678a", "#ggg000", "ffffff", "rgb(0,0,0)", "", "#", "##123456", "#+f+f+f", "#é12345"] {
        let err = Colour::parse(text).expect_err(text);
        assert_eq!(err.to_string(), format!("{text:?} isn't a colour like #1d2a3a"));
    }
}

#[test]
fn contrast_is_the_wcag_ratio() {
    let black = Colour::rgb(0, 0, 0);
    assert!((contrast(black, Colour::WHITE) - 21.0).abs() < 1e-6);
    assert!((contrast(Colour::WHITE, black) - 21.0).abs() < 1e-6, "either way round");
    assert!((contrast(Colour::WHITE, Colour::WHITE) - 1.0).abs() < 1e-9);
    // #777777 on white is the well-known 4.48:1.
    assert!((contrast(Colour::rgb(0x77, 0x77, 0x77), Colour::WHITE) - 4.48).abs() < 0.01);
}

#[test]
fn over_composites_alpha() {
    let half_black = Colour { r: 0, g: 0, b: 0, a: 128 };
    let over_white = half_black.over(Colour::WHITE);
    assert_eq!((over_white.r, over_white.a), (127, 255));
    assert_eq!(Colour::rgb(10, 20, 30).over(Colour::WHITE), Colour::rgb(10, 20, 30), "opaque stays");
    assert_eq!(Colour { r: 10, g: 20, b: 30, a: 0 }.over(Colour::rgb(1, 2, 3)), Colour::rgb(1, 2, 3), "clear shows what is below");
}

#[test]
fn a_paint_is_a_colour_or_a_token_in_a_file() {
    let colour: Paint = serde_json::from_str("\"#1d2a3a\"").unwrap();
    assert_eq!(colour, Paint::Colour(Colour::rgb(0x1d, 0x2a, 0x3a)));
    assert_eq!(serde_json::to_string(&colour).unwrap(), "\"#1d2a3a\"");
    let token: Paint = serde_json::from_str(r##"{"token":"brand"}"##).unwrap();
    assert_eq!(token, Paint::Token("brand".into()));
    assert_eq!(serde_json::to_string(&token).unwrap(), r##"{"token":"brand"}"##);
    let err = serde_json::from_str::<Paint>("\"navy\"").unwrap_err().to_string();
    assert!(err.contains("\"navy\" isn't a colour like #1d2a3a"), "{err}");
}

#[test]
fn the_site_resolves_a_paint_in_each_mode() {
    let brand = Colour::rgb(0x12, 0x34, 0x56);
    let night = Colour::rgb(0xab, 0xcd, 0xef);
    let coloured = site(vec![token("brand", brand, Some(night)), token("plain", brand, None)], vec![]);
    assert!(coloured.has_dark_mode());
    let paint = |id: &str| Paint::Token(id.into());
    assert_eq!(coloured.paint(&paint("brand"), Mode::Light), Some(brand));
    assert_eq!(coloured.paint(&paint("brand"), Mode::Dark), Some(night));
    assert_eq!(coloured.paint(&paint("plain"), Mode::Dark), Some(brand), "no dark value: the same");
    assert_eq!(coloured.paint(&paint("gone"), Mode::Light), None);
    assert_eq!(coloured.paint(&Paint::Colour(night), Mode::Dark), Some(night));
    assert!(!site(vec![token("plain", brand, None)], vec![]).has_dark_mode());
}

#[test]
fn a_site_with_colours_round_trips() {
    let mut bar = Element::new(Tag::Header, "Bar");
    bar.style.background = Some(Paint::Token("brand".into()));
    bar.style.color = Some(Paint::Colour(Colour { r: 255, g: 255, b: 255, a: 200 }));
    let mut site = site(vec![token("brand", Colour::rgb(0x1d, 0x2a, 0x3a), Some(Colour::WHITE))], vec![bar]);
    site.theme.page = Paint::Token("brand".into());
    let text = to_json(&site).expect("writes");
    assert_eq!(from_json(&text), Ok(site));
}

const OLD_FILE: &str = r##"{"format":"webcraft","version":1,"site":{"name":"Old","lang":"en","breakpoints":[],
    "pages":[{"slug":"index","title":"Home","body":[{"tag":{"type":"p"},"name":"P","text":"Hi","layout":{"type":"flow"},
    "width":{"type":"auto"},"height":{"type":"auto"},"style":{"background":"#1d2a3a","color":null,"fontSize":null},"at":{},"children":[]}]}]}}"##;

#[test]
fn a_file_without_tokens_or_theme_reads_with_the_default_theme() {
    let site = from_json(OLD_FILE).expect("an old file reads");
    assert!(site.tokens.is_empty());
    assert_eq!(site.theme, Theme::default());
    assert_eq!(site.theme.page, Paint::Colour(Colour::WHITE));
    assert_eq!(site.theme.text, Paint::Colour(Colour::rgb(0x1a, 0x1a, 0x1a)));
    assert_eq!(site.pages[0].body[0].style.background, Some(Paint::Colour(Colour::rgb(0x1d, 0x2a, 0x3a))));
}

#[test]
fn a_file_with_a_colour_name_in_it_is_refused() {
    let err = from_json(&OLD_FILE.replace("#1d2a3a", "navy")).expect_err("a name isn't a colour");
    assert!(matches!(&err, FileError::Json(why) if why.contains("\"navy\" isn't a colour like #1d2a3a")), "{err}");
}

#[test]
fn a_file_with_a_bad_or_repeated_token_id_or_a_missing_token_is_refused() {
    let with = |tokens: &str, style: &str| {
        OLD_FILE.replace("\"breakpoints\":[],", &format!("\"breakpoints\":[],\"tokens\":{tokens},")).replace("\"#1d2a3a\"", style)
    };
    let brand = r##"{"id":"brand","name":"Brand","light":"#445566","dark":null}"##;
    assert!(from_json(&with(&format!("[{brand}]"), r##"{"token":"brand"}"##)).is_ok());
    assert_eq!(
        from_json(&with(&format!("[{brand}]"), r##"{"token":"gone"}"##)),
        Err(FileError::BadColours("a colour is used that the site doesn't have: \"gone\"".into()))
    );
    assert_eq!(from_json(&with(&format!("[{brand},{brand}]"), "null")), Err(FileError::BadColours("two colours have the id \"brand\"".into())));
    let bad = brand.replace("\"brand\"", "\"Brand 1\"");
    assert!(matches!(from_json(&with(&format!("[{bad}]"), "null")), Err(FileError::BadColours(_))));
    let theme = r##","theme":{"page":{"token":"gone"},"text":"#000000"}"##;
    let text = with("[]", "null").replace("\"tokens\":[],", &format!("\"tokens\":[]{theme},"));
    assert!(matches!(from_json(&text), Err(FileError::BadColours(_))), "the theme's paint is checked too");
}

#[test]
fn the_token_rule_checks_a_site_made_in_memory_too() {
    let mut deep = Element::new(Tag::P, "Deep");
    deep.style.color = Some(Paint::Token("gone".into()));
    let mut nest = deep;
    for _ in 0..10_000 {
        nest = Element::new(Tag::Div, "Wrap").with_children(vec![nest]);
    }
    let site = site(vec![], vec![nest]);
    assert_eq!(
        tokens_ok(&site).map_err(|e| e.to_string()),
        Err("a colour is used that the site doesn't have: \"gone\"".into()),
        "found without recursion"
    );
    // A tree this deep can't be dropped recursively either; let it leak rather than overflow the stack.
    std::mem::forget(site);
}
