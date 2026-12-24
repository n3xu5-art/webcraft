//! Fonts and text properties through commands (`docs/design.md` §13): adding, renaming and removing
//! fonts, and what is refused, leaving the site as it was.

use webcraft_edit::{Command, Document, EditError};
use webcraft_model::{Colour, Element, Font, Generic, Page, Site, Style, Tag, Theme, Token};

fn site() -> Site {
    let body = vec![Element::new(Tag::Main, "Content").with_children(vec![Element::new(Tag::Heading(1), "Title").with_text("Hello")])];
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
        name: "Fonts".into(),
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
        tokens: vec![Token { id: "ink".into(), name: "Ink".into(), light: Colour::rgb(0, 0, 0), dark: None, role: Default::default() }],
        theme: Theme::default(),
    }
}

fn font(id: &str) -> Font {
    Font { id: id.into(), name: "Head".into(), families: vec!["Barlow Condensed".into()], generic: Generic::SansSerif, files: Vec::new() }
}

fn styled(font: &str) -> Style {
    Style { font: Some(font.into()), weight: Some(700), ..Default::default() }
}

fn refused(doc: &mut Document, command: Command) -> EditError {
    let before = doc.site().clone();
    let err = doc.apply(command).expect_err("the command should be refused");
    assert_eq!(doc.site(), &before, "a refused command changed the site");
    err
}

#[test]
fn a_font_is_added_used_renamed_and_removed() {
    let mut doc = Document::new(site());
    doc.apply(Command::AddFont { font: font("head") }).unwrap();
    doc.apply(Command::SetStyle { path: vec![0, 0], style: styled("head") }).unwrap();
    doc.apply(Command::SetTheme { theme: Theme { font: Some("head".into()), ..Theme::default() } }).unwrap();
    doc.apply(Command::EditFont { id: "head".into(), font: font("display") }).unwrap();
    assert_eq!(doc.site().pages[0].body[0].children[0].style.font.as_deref(), Some("display"));
    assert_eq!(doc.site().theme.font.as_deref(), Some("display"));
    assert_eq!(
        refused(&mut doc, Command::RemoveFont { id: "display".into() }),
        EditError::FontUsed { font: "display".into(), element: "the page theme".into(), page: String::new() }
    );
    doc.apply(Command::SetTheme { theme: Theme::default() }).unwrap();
    assert_eq!(
        refused(&mut doc, Command::RemoveFont { id: "display".into() }),
        EditError::FontUsed { font: "display".into(), element: "Title".into(), page: "index".into() }
    );
    doc.apply(Command::SetStyle { path: vec![0, 0], style: Style::default() }).unwrap();
    doc.apply(Command::RemoveFont { id: "display".into() }).unwrap();
    assert!(doc.site().fonts.is_empty());
    doc.undo();
    assert_eq!(doc.site().fonts.len(), 1, "one undo step brings it back");
}

#[test]
fn a_font_shares_the_colours_id_space() {
    let mut doc = Document::new(site());
    assert_eq!(refused(&mut doc, Command::AddFont { font: font("ink") }), EditError::TokenExists("ink".into()));
    doc.apply(Command::AddFont { font: font("head") }).unwrap();
    let token = Token { id: "head".into(), name: "Head".into(), light: Colour::WHITE, dark: None, role: Default::default() };
    assert_eq!(refused(&mut doc, Command::AddToken { token }), EditError::TokenExists("head".into()));
    assert_eq!(refused(&mut doc, Command::AddFont { font: font("head") }), EditError::TokenExists("head".into()));
}

#[test]
fn bad_fonts_and_values_are_refused() {
    let mut doc = Document::new(site());
    assert_eq!(refused(&mut doc, Command::AddFont { font: font("Bad Id") }), EditError::BadTokenId("Bad Id".into()));
    let mut bad = font("head");
    bad.families = vec!["Evil; } body {".into()];
    assert!(matches!(refused(&mut doc, Command::AddFont { font: bad }), EditError::BadFont(_)));
    let mut keyword = font("head");
    keyword.families = vec!["serif".into()];
    assert!(matches!(refused(&mut doc, Command::AddFont { font: keyword }), EditError::BadFont(_)));
    let mut remote = font("head");
    remote.files =
        vec![webcraft_model::FontFile { family: "Barlow Condensed".into(), src: "https://fonts.example/b.woff2".into(), weight: 400, italic: false }];
    assert!(matches!(refused(&mut doc, Command::AddFont { font: remote }), EditError::BadFont(_)));
    assert_eq!(refused(&mut doc, Command::SetStyle { path: vec![0, 0], style: styled("gone") }), EditError::NoFont("gone".into()));
    for style in [
        Style { weight: Some(1001), ..Default::default() },
        Style { line_height: Some(0.0), ..Default::default() },
        Style { line_height: Some(f64::NAN), ..Default::default() },
        Style { letter_spacing: Some(-1.5), ..Default::default() },
    ] {
        assert!(matches!(refused(&mut doc, Command::SetStyle { path: vec![0, 0], style }), EditError::BadType(_)));
    }
    let theme = Theme { remember: Some("has space".into()), ..Theme::default() };
    assert!(matches!(refused(&mut doc, Command::SetTheme { theme }), EditError::BadType(_)));
}

#[test]
fn a_mode_switch_holds_two_labels_and_nothing_else() {
    let mut doc = Document::new(site());
    let empty = Element::new(Tag::ModeSwitch { to_dark: " ".into(), to_light: "Light".into() }, "Switch");
    assert!(matches!(refused(&mut doc, Command::Add { parent: vec![0], index: 1, element: empty }), EditError::BadType(_)));
    let with_text = Element::new(Tag::ModeSwitch { to_dark: "Dark".into(), to_light: "Light".into() }, "Switch").with_text("Extra");
    assert!(matches!(refused(&mut doc, Command::Add { parent: vec![0], index: 1, element: with_text }), EditError::BadType(_)));
    let good = Element::new(Tag::ModeSwitch { to_dark: "Dark".into(), to_light: "Light".into() }, "Switch");
    doc.apply(Command::Add { parent: vec![0], index: 1, element: good }).unwrap();
}
