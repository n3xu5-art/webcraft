//! Who may change what once a site is handed over (`docs/design.md` §14.6), and review marks through
//! commands (§14.3): each command refused or allowed by role, in plain sentences, with the site left as
//! it was; the designer's flag; the history barrier; and a property test that a handed-over site never
//! changes what the designer protected, whatever is applied.

use proptest::prelude::*;
use webcraft_edit::{Command, Document, EditError};
use webcraft_model::{
    Alt, Breakpoint, Colour, Element, Font, Generic, Href, Layout, Length, Page, Paint, Rect, ReviewMark, Role, Site, Style, Tag, Theme, Token,
};

fn token(id: &str, name: &str, role: Role) -> Token {
    Token { id: id.into(), name: name.into(), light: Colour::rgb(1, 2, 3), dark: None, role }
}

fn with_role(mut el: Element, role: Role) -> Element {
    el.role = role;
    el
}

fn styled(mut el: Element, colour: &str) -> Element {
    el.style = Style { background: Some(Paint::Token(colour.into())), ..Style::default() };
    el
}

/// Two pages. On "index": a locked banner holding a content title; main (free) holding a content heading,
/// a content paragraph, a content image, a content link, a free section holding free text, and a locked
/// box coloured with the locked colour "brand". The locked banner links to "about".
fn site(handover: bool) -> Site {
    let banner = with_role(
        Element::new(Tag::Header, "Banner").with_children(vec![
            with_role(Element::new(Tag::Heading(1), "Title").with_text("Welcome"), Role::Content),
            with_role(Element::new(Tag::A { href: Href::Page("about".into()) }, "About link").with_text("About"), Role::Locked),
        ]),
        Role::Locked,
    );
    let main = Element::new(Tag::Main, "Page").with_children(vec![
        with_role(Element::new(Tag::Heading(2), "Heading").with_text("Hello"), Role::Content),
        with_role(Element::new(Tag::P, "Intro").with_text("We make chairs."), Role::Content),
        with_role(Element::new(Tag::Img { src: "a.png".into(), alt: Alt::Text("A chair".into()) }, "Photo"), Role::Content),
        with_role(Element::new(Tag::A { href: Href::Url("https://example.com".into()) }, "Shop").with_text("Shop"), Role::Content),
        Element::new(Tag::Section, "Free box").with_children(vec![Element::new(Tag::P, "Free text").with_text("Anyone can change this")]),
        with_role(styled(Element::new(Tag::Div, "Locked box"), "brand"), Role::Locked),
    ]);
    let about = Page {
        slug: "about".into(),
        title: "About".into(),
        body: vec![Element::new(Tag::Main, "About main").with_text("About us")],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
    Site {
        style_island: None,
        fonts: vec![Font { id: "head".into(), name: "Head".into(), families: vec!["Barlow".into()], generic: Generic::SansSerif, files: Vec::new() }],
        handover,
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
        name: "Chairs".into(),
        lang: "en".into(),
        pages: vec![
            Page {
                slug: "index".into(),
                title: "Home".into(),
                body: vec![banner, main],
                code: None,
                access: Default::default(),
                inputs: Vec::new(),
                item: None,
                feed: None,
            },
            about,
        ],
        breakpoints: vec![Breakpoint { id: "wide".into(), min_width: 768.0 }],
        tokens: vec![
            token("brand", "Brand", Role::Locked),
            token("ink", "Ink", Role::Free),
            token("pale", "Pale", Role::Free),
            token("gold", "Gold", Role::Locked),
        ],
        theme: Theme::default(),
    }
}

const BANNER: [usize; 1] = [0];
const BANNER_TITLE: [usize; 2] = [0, 0];
const MAIN: [usize; 1] = [1];
const HEADING: [usize; 2] = [1, 0];
const INTRO: [usize; 2] = [1, 1];
const PHOTO: [usize; 2] = [1, 2];
const SHOP: [usize; 2] = [1, 3];
const FREE_BOX: [usize; 2] = [1, 4];
const FREE_TEXT: [usize; 3] = [1, 4, 0];
const LOCKED_BOX: [usize; 2] = [1, 5];

fn handed_over() -> Document {
    Document::new(site(true))
}

fn applied(doc: &mut Document, command: Command) {
    doc.apply(command.clone()).unwrap_or_else(|why| panic!("{command:?} should be allowed: {why}"));
}

/// The refusal's sentence, with the site checked to be as it was.
fn refused(doc: &mut Document, command: Command) -> String {
    let before = doc.site().clone();
    let err = doc.apply(command.clone()).expect_err(&format!("{command:?} should be refused"));
    assert_eq!(doc.site(), &before, "{command:?} was refused but changed the site");
    let EditError::Protected(sentence) = err else { panic!("{command:?} was refused for another reason: {err}") };
    // Plain words, naming the one to ask: no word a person who has never seen a page's source wouldn't know.
    assert!(sentence.contains("designer"), "{sentence}");
    for jargon in ["element", "token", "tag", "path", "html", "css", "slug", "command", "role", "index", "{", "}", "[", "]"] {
        assert!(!sentence.to_lowercase().contains(jargon), "{sentence:?} says {jargon:?}");
    }
    assert!(sentence.ends_with('.'), "{sentence}");
    sentence
}

fn path(p: &[usize]) -> Vec<usize> {
    p.to_vec()
}

fn set_style(p: &[usize]) -> Command {
    Command::SetStyle { path: path(p), style: Style { font_size: Some(30.0), ..Style::default() } }
}

#[test]
fn with_the_handover_off_roles_change_nothing() {
    let mut doc = Document::new(site(false));
    applied(&mut doc, set_style(&BANNER));
    applied(&mut doc, Command::SetName { path: path(&LOCKED_BOX), name: "Renamed".into(), group: None });
    applied(&mut doc, Command::SetTag { path: path(&HEADING), tag: Tag::Heading(3) });
    applied(&mut doc, Command::Delete { path: path(&LOCKED_BOX) });
    applied(&mut doc, Command::EditToken { id: "brand".into(), token: token("brand", "Brand", Role::Free) });
    applied(&mut doc, Command::RemoveToken { id: "brand".into() });
    applied(&mut doc, Command::SetRole { path: path(&INTRO), role: Role::Locked, designer: true });
    applied(&mut doc, Command::SetTokenRole { id: "ink".into(), role: Role::Locked, designer: true });
    applied(&mut doc, Command::SetHandover { on: true, designer: true });
    assert!(doc.site().handover);
}

#[test]
fn a_locked_element_is_changed_in_no_way() {
    let mut doc = handed_over();
    let box_ = path(&LOCKED_BOX);
    let commands = vec![
        Command::SetText { path: box_.clone(), text: Some("x".into()), group: None },
        Command::SetName { path: box_.clone(), name: "x".into(), group: None },
        Command::SetTag { path: box_.clone(), tag: Tag::P },
        Command::SetLayout { path: box_.clone(), layout: Layout::Flow },
        Command::SetWidth { path: box_.clone(), length: Length::Fill },
        Command::SetHeight { path: box_.clone(), length: Length::Fill },
        set_style(&LOCKED_BOX),
        Command::SetOverride { path: box_.clone(), breakpoint: "wide".into(), overrides: None },
        Command::Delete { path: box_.clone() },
        Command::Duplicate { path: box_.clone() },
        Command::Move { path: box_.clone(), parent: vec![], index: 0 },
        Command::Add { parent: box_.clone(), index: 0, element: Element::new(Tag::P, "New") },
    ];
    for command in commands {
        refused(&mut doc, command);
    }
    // Inside a locked element: nothing added, taken out or moved in it.
    let banner_children = [
        Command::Add { parent: path(&BANNER), index: 0, element: Element::new(Tag::P, "New") },
        Command::Delete { path: path(&BANNER_TITLE) },
        Command::Duplicate { path: path(&BANNER_TITLE) },
        Command::Move { path: path(&BANNER_TITLE), parent: path(&MAIN), index: 0 },
        Command::Move { path: path(&HEADING), parent: path(&BANNER), index: 0 },
    ];
    for command in banner_children {
        refused(&mut doc, command);
    }
    let first = refused(&mut doc, set_style(&LOCKED_BOX));
    assert_eq!(first, "\u{201c}Locked box\u{201d} is part of the design and is locked; ask the designer to change it.");
}

#[test]
fn a_content_element_changes_its_words_pictures_and_links_and_nothing_else() {
    let mut doc = handed_over();
    applied(&mut doc, Command::SetText { path: path(&INTRO), text: Some("We make tables.".into()), group: None });
    applied(&mut doc, Command::SetText { path: path(&HEADING), text: None, group: None });
    applied(&mut doc, Command::SetTag { path: path(&PHOTO), tag: Tag::Img { src: "b.png".into(), alt: Alt::Text("A table".into()) } });
    applied(&mut doc, Command::SetTag { path: path(&PHOTO), tag: Tag::Img { src: "b.png".into(), alt: Alt::Decorative } });
    applied(&mut doc, Command::SetTag { path: path(&SHOP), tag: Tag::A { href: Href::Page("about".into()) } });
    applied(&mut doc, Command::SetTag { path: path(&INTRO), tag: Tag::P });

    let sentence = refused(&mut doc, set_style(&INTRO));
    assert_eq!(
        sentence,
        "You can change the words, pictures and links of \u{201c}Intro\u{201d}, but how it looks and is laid out are part of the design; ask the designer to change those."
    );
    for command in [
        Command::SetTag { path: path(&INTRO), tag: Tag::Heading(2) },
        Command::SetTag { path: path(&PHOTO), tag: Tag::Div },
        Command::SetTag { path: path(&SHOP), tag: Tag::Button },
        Command::SetName { path: path(&INTRO), name: "x".into(), group: None },
        Command::SetLayout { path: path(&INTRO), layout: Layout::Flow },
        Command::SetWidth { path: path(&INTRO), length: Length::Fill },
        Command::SetHeight { path: path(&INTRO), length: Length::Fill },
        Command::SetOverride { path: path(&INTRO), breakpoint: "wide".into(), overrides: None },
        Command::Delete { path: path(&INTRO) },
        Command::Duplicate { path: path(&INTRO) },
        Command::Move { path: path(&INTRO), parent: path(&FREE_BOX), index: 0 },
        Command::Add { parent: path(&INTRO), index: 0, element: Element::new(Tag::P, "New") },
    ] {
        refused(&mut doc, command);
    }
}

#[test]
fn what_nobody_protected_is_free_to_change() {
    let mut doc = handed_over();
    applied(&mut doc, set_style(&FREE_BOX));
    applied(&mut doc, Command::SetName { path: path(&FREE_TEXT), name: "Renamed".into(), group: None });
    applied(&mut doc, Command::Add { parent: path(&FREE_BOX), index: 1, element: Element::new(Tag::P, "More").with_text("More") });
    applied(&mut doc, Command::Duplicate { path: path(&FREE_TEXT) });
    applied(&mut doc, Command::Move { path: vec![1, 4, 1], parent: path(&FREE_BOX), index: 0 });
    applied(&mut doc, Command::Delete { path: vec![1, 4, 2] });
    // The top of the page has no role of its own: sections may be added there.
    applied(&mut doc, Command::Add { parent: vec![], index: 2, element: Element::new(Tag::Section, "New section") });
    applied(&mut doc, Command::Delete { path: vec![2] });
    applied(&mut doc, Command::SetReviewMark { path: path(&FREE_TEXT), mark: Some(ReviewMark::Fill { id: "a".into(), label: "Confirm".into() }) });
    applied(&mut doc, Command::EditSite { name: "Renamed".into(), lang: "fr".into() });
    applied(&mut doc, Command::MovePage { from: 0, to: 1 });
    // Marks are review, not design: even a locked element may carry one.
    applied(&mut doc, Command::SetReviewMark { path: path(&LOCKED_BOX), mark: Some(ReviewMark::Note { label: "Comment".into() }) });
}

fn island() -> Element {
    Element::new(Tag::Island { syntax: webcraft_model::IslandSyntax::Jsx, source: "<A/>".into() }, "Code")
}

#[test]
fn the_sites_colours_type_breakpoints_and_code_are_the_designers_while_handed_over() {
    let wide = Breakpoint { id: "huge".into(), min_width: 1200.0 };
    let code = webcraft_model::PageCode { syntax: webcraft_model::IslandSyntax::Jsx, source: "{/* webcraft:content */}".into() };
    let commands = vec![
        Command::SetTheme { theme: Theme::default() },
        Command::AddFont { font: Font { id: "new".into(), name: "New".into(), families: Vec::new(), generic: Generic::Serif, files: Vec::new() } },
        Command::RemoveFont { id: "head".into() },
        Command::AddBreakpoint { breakpoint: wide },
        Command::EditBreakpoint { id: "wide".into(), min_width: 900.0 },
        Command::RemoveBreakpoint { id: "wide".into() },
        Command::SetPageCode { page: 0, code: Some(code), group: None },
        Command::Add { parent: path(&FREE_BOX), index: 0, element: island() },
        Command::Add { parent: path(&FREE_BOX), index: 0, element: Element::new(Tag::Div, "Wrap").with_children(vec![island()]) },
    ];
    let mut handed = handed_over();
    for command in &commands {
        let sentence = refused(&mut handed, command.clone());
        assert!(sentence.contains("part of the design") || sentence.starts_with("Code"), "{sentence}");
    }
    // A piece of code that is already there can't have its source changed either.
    let mut with_code = site(true);
    with_code.pages[0].body[1].children[4].children.push(island());
    let mut doc = Document::new(with_code);
    refused(&mut doc, Command::SetIsland { path: vec![1, 4, 1], source: "<B/>".into(), group: None });
    // Not handed over, every one is allowed.
    for command in commands {
        let mut open = Document::new(site(false));
        applied(&mut open, command);
    }
    let mut open = Document::new(site(false));
    open.apply(Command::Add { parent: path(&FREE_BOX), index: 0, element: island() }).unwrap();
    applied(&mut open, Command::SetIsland { path: vec![1, 4, 0], source: "<B/>".into(), group: None });
}

#[test]
fn a_new_page_or_a_copy_may_not_bring_code_in_while_handed_over() {
    let code = webcraft_model::PageCode { syntax: webcraft_model::IslandSyntax::Jsx, source: "{/* webcraft:content */}".into() };
    let with_code = Page {
        slug: "coded".into(),
        title: "Coded".into(),
        body: vec![Element::new(Tag::Main, "Coded main")],
        code: Some(code),
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
    let with_island = Page {
        slug: "island".into(),
        title: "Island".into(),
        body: vec![Element::new(Tag::Main, "Island main").with_children(vec![island()])],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
    let plain = Page {
        slug: "plain".into(),
        title: "Plain".into(),
        body: vec![Element::new(Tag::Main, "Plain main").with_text("Hello")],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
    let mut handed = handed_over();
    for page in [with_code.clone(), with_island.clone()] {
        let sentence = refused(&mut handed, Command::AddPage { index: 0, page });
        assert!(sentence.starts_with("Code"), "{sentence}");
    }
    applied(&mut handed, Command::AddPage { index: 0, page: plain });
    // Copying a piece of code that is already there makes more code.
    let mut with_code_site = site(true);
    with_code_site.pages[0].body[1].children[4].children.push(island());
    let mut doc = Document::new(with_code_site);
    let sentence = refused(&mut doc, Command::Duplicate { path: vec![1, 4, 1] });
    assert!(sentence.starts_with("Code"), "{sentence}");
    // Not handed over, each is allowed.
    let mut open = Document::new(site(false));
    applied(&mut open, Command::AddPage { index: 0, page: with_code });
    applied(&mut open, Command::AddPage { index: 0, page: with_island });
}

#[test]
fn removing_moving_or_copying_what_holds_a_protected_part_is_refused() {
    let mut doc = handed_over();
    for command in [
        Command::Delete { path: path(&MAIN) },
        Command::Duplicate { path: path(&MAIN) },
        Command::Move { path: path(&MAIN), parent: vec![], index: 0 },
        Command::Delete { path: path(&BANNER) },
    ] {
        refused(&mut doc, command);
    }
    // Something new may not come with a role of its own.
    let mut locked = Element::new(Tag::Div, "New");
    locked.role = Role::Locked;
    refused(&mut doc, Command::Add { parent: path(&FREE_BOX), index: 0, element: locked.clone() });
    refused(
        &mut doc,
        Command::AddPage {
            index: 2,
            page: Page {
                slug: "new".into(),
                title: "New".into(),
                body: vec![locked],
                code: None,
                access: Default::default(),
                inputs: Vec::new(),
                item: None,
                feed: None,
            },
        },
    );
    applied(
        &mut doc,
        Command::AddPage {
            index: 2,
            page: Page {
                slug: "new".into(),
                title: "New".into(),
                body: vec![Element::new(Tag::Main, "Main")],
                code: None,
                access: Default::default(),
                inputs: Vec::new(),
                item: None,
                feed: None,
            },
        },
    );
    applied(&mut doc, Command::RemovePage { index: 2 });
}

#[test]
fn a_redrawn_layout_may_not_touch_protected_children() {
    let rect = |y: f64| Rect { x: 0.0, y, w: 100.0, h: 20.0 };
    // A free drawing of free children can be laid out; one holding a locked child can't be redrawn.
    let mut site = site(true);
    let mut drawing = Element::new(Tag::Div, "Drawing")
        .with_children(vec![Element::new(Tag::P, "A").with_text("a"), with_role(Element::new(Tag::P, "B").with_text("b"), Role::Locked)]);
    drawing.layout = Layout::Free;
    drawing.children[0].drawn = Some(rect(0.0));
    drawing.children[1].drawn = Some(rect(30.0));
    site.pages[1].body = vec![drawing];
    let mut doc = Document::new(site);
    doc.set_page(1).unwrap();
    refused(&mut doc, Command::Unlayout { path: vec![0], rects: vec![rect(0.0), rect(40.0)] });
    refused(&mut doc, Command::SetDrawn { path: vec![0, 1], rect: rect(50.0), group: None });
    applied(&mut doc, Command::SetDrawn { path: vec![0, 0], rect: rect(50.0), group: None });
    refused(&mut doc, Command::SetLayout { path: vec![0], layout: Layout::Flow });
}

#[test]
fn a_protected_colour_is_not_changed_removed_or_renamed() {
    let mut doc = handed_over();
    let sentence = refused(&mut doc, Command::EditToken { id: "brand".into(), token: token("brand", "Brand", Role::Locked) });
    assert_eq!(sentence, "The colour \u{201c}Brand\u{201d} is part of the design; ask the designer to change it.");
    refused(&mut doc, Command::RemoveToken { id: "gold".into() });
    refused(&mut doc, Command::EditToken { id: "brand".into(), token: token("brand", "Brand", Role::Free) });
    // A content colour has no words, so it is as locked as a locked one.
    applied(&mut Document::new(site(false)), Command::SetTokenRole { id: "pale".into(), role: Role::Content, designer: true });
    let mut with_content = site(true);
    with_content.tokens[2].role = Role::Content; // pale
    let mut doc = Document::new(with_content);
    refused(&mut doc, Command::EditToken { id: "pale".into(), token: token("pale", "Pale", Role::Content) });
    // A free colour may be edited, but not given a role, and not renamed while a protected part uses it.
    applied(&mut doc, Command::EditToken { id: "ink".into(), token: Token { light: Colour::rgb(9, 9, 9), ..token("ink", "Ink", Role::Free) } });
    refused(&mut doc, Command::EditToken { id: "ink".into(), token: token("ink", "Ink", Role::Locked) });
    refused(&mut doc, Command::AddToken { token: token("new", "New", Role::Locked) });
    applied(&mut doc, Command::AddToken { token: token("new", "New", Role::Free) });
    applied(&mut doc, Command::EditToken { id: "new".into(), token: token("newer", "Newer", Role::Free) });

    let mut site = site(true);
    site.pages[0].body[1].children[5].style.color = Some(Paint::Token("ink".into()));
    let mut doc = Document::new(site);
    let sentence = refused(&mut doc, Command::EditToken { id: "ink".into(), token: token("ink2", "Ink", Role::Free) });
    assert!(sentence.contains("can't be renamed"), "{sentence}");
    applied(&mut doc, Command::EditToken { id: "pale".into(), token: token("paler", "Pale", Role::Free) });
}

#[test]
fn renaming_a_page_or_font_that_protected_parts_use_is_refused() {
    let mut doc = handed_over();
    // The locked banner links to "about".
    let sentence = refused(&mut doc, Command::EditPage { index: 1, slug: "who".into(), title: "About".into() });
    assert!(sentence.contains("link"), "{sentence}");
    applied(&mut doc, Command::EditPage { index: 1, slug: "about".into(), title: "About us".into() });
    refused(&mut doc, Command::RemovePage { index: 0 });
    // The locked box uses the font; the free parts don't.
    let mut site = site(true);
    site.pages[0].body[1].children[5].style.font = Some("head".into());
    let mut doc = Document::new(site);
    let font =
        |id: &str| Font { id: id.into(), name: "Head".into(), families: vec!["Barlow".into()], generic: Generic::SansSerif, files: Vec::new() };
    let sentence = refused(&mut doc, Command::EditFont { id: "head".into(), font: font("title") });
    assert!(sentence.contains("can't be renamed"), "{sentence}");
    applied(&mut doc, Command::EditFont { id: "head".into(), font: font("head") });
}

#[test]
fn roles_and_the_handover_are_the_designers_to_set() {
    let mut doc = handed_over();
    for command in [
        Command::SetRole { path: path(&FREE_BOX), role: Role::Locked, designer: false },
        Command::SetRole { path: path(&LOCKED_BOX), role: Role::Free, designer: false },
        Command::SetTokenRole { id: "brand".into(), role: Role::Free, designer: false },
        Command::SetTokenRole { id: "ink".into(), role: Role::Locked, designer: false },
        Command::SetHandover { on: false, designer: false },
        Command::SetHandover { on: true, designer: false },
    ] {
        refused(&mut doc, command);
    }
    assert!(doc.site().handover);

    // With the designer's say-so (only code that builds the command itself can give it) they go through.
    applied(&mut doc, Command::SetRole { path: path(&LOCKED_BOX), role: Role::Free, designer: true });
    assert_eq!(doc.site().pages[0].body[1].children[5].role, Role::Free);
    applied(&mut doc, Command::SetTokenRole { id: "brand".into(), role: Role::Free, designer: true });
    applied(&mut doc, set_style(&LOCKED_BOX));
    applied(&mut doc, Command::SetHandover { on: false, designer: true });
    assert!(!doc.site().handover);
    // Handing a site over is the designer's too (WC-16e): nobody else can turn it on either.
    refused(&mut doc, Command::SetHandover { on: true, designer: false });
    assert!(!doc.site().handover);
    applied(&mut doc, Command::SetHandover { on: true, designer: true });
    assert!(doc.site().handover);
}

#[test]
fn nobody_can_undo_the_handover_or_a_role() {
    let mut doc = Document::new(site(false));
    applied(&mut doc, Command::SetText { path: path(&INTRO), text: Some("Before".into()), group: None });
    assert!(doc.can_undo());
    applied(&mut doc, Command::SetHandover { on: true, designer: true });
    assert!(!doc.can_undo(), "undo must not reach back past the handover");
    applied(&mut doc, Command::SetText { path: path(&INTRO), text: Some("After".into()), group: None });
    assert!(doc.undo());
    assert_eq!(doc.site().pages[0].body[1].children[1].text.as_deref(), Some("Before"));
    assert!(doc.site().handover);
    assert!(!doc.undo(), "nothing before the handover is on the history");
    assert!(doc.site().handover);

    // A role the designer sets while handed over is a barrier too, and so is taking the site back.
    applied(&mut doc, Command::SetText { path: path(&INTRO), text: Some("Again".into()), group: None });
    applied(&mut doc, Command::SetRole { path: path(&FREE_BOX), role: Role::Locked, designer: true });
    assert!(!doc.can_undo() && !doc.can_redo());
    assert_eq!(doc.site().pages[0].body[1].children[4].role, Role::Locked);
    applied(&mut doc, Command::SetHandover { on: false, designer: true });
    assert!(!doc.can_undo());
}

#[test]
fn a_command_read_from_json_never_carries_the_designers_say_so() {
    let command = Command::SetHandover { on: false, designer: true };
    let value = serde_json::to_value(&command).unwrap();
    assert!(value.get("designer").is_none(), "{value}");
    assert_eq!(value, serde_json::json!({"command": "setHandover", "on": false}));
    // Whatever a file or an agent writes, the flag is false when it is read.
    for json in [
        serde_json::json!({"command": "setHandover", "on": false, "designer": true}),
        serde_json::json!({"command": "setRole", "path": [1, 5], "role": "free", "designer": true}),
        serde_json::json!({"command": "setTokenRole", "id": "brand", "role": "free", "designer": true}),
    ] {
        let read: Command = serde_json::from_value(json.clone()).expect("reads");
        match read {
            Command::SetHandover { designer, .. } | Command::SetRole { designer, .. } | Command::SetTokenRole { designer, .. } => {
                assert!(!designer, "{json} gave the flag")
            }
            other => panic!("read as {other:?}"),
        }
        let mut doc = handed_over();
        let err = doc.apply(serde_json::from_value(json).unwrap()).expect_err("refused");
        assert!(matches!(err, EditError::Protected(_)), "{err}");
    }
}

#[test]
fn review_marks_are_set_cleared_and_refused_when_they_break_a_rule() {
    let mut doc = Document::new(site(false));
    let mark = ReviewMark::Fill { id: "phone".into(), label: "Your phone number".into() };
    applied(&mut doc, Command::SetReviewMark { path: path(&INTRO), mark: Some(mark.clone()) });
    assert_eq!(doc.site().pages[0].body[1].children[1].review, Some(mark.clone()));
    // The same id twice on a page is refused whole.
    let again =
        Command::SetReviewMark { path: path(&HEADING), mark: Some(ReviewMark::Slot { id: "phone".into(), label: "A photo".into(), ratio: None }) };
    let before = doc.site().clone();
    let err = doc.apply(again).expect_err("a repeated id");
    assert!(matches!(err, EditError::Review(_)), "{err}");
    assert!(err.to_string().contains("already"), "{err}");
    assert_eq!(doc.site(), &before);
    // The same id on the other page is another id.
    doc.set_page(1).unwrap();
    applied(&mut doc, Command::SetReviewMark { path: vec![0], mark: Some(mark.clone()) });
    doc.set_page(0).unwrap();
    // Bad ids and words are refused before anything changes.
    let before = doc.site().clone();
    for bad in [
        ReviewMark::Fill { id: "Bad Id".into(), label: "x".into() },
        ReviewMark::Fill { id: "ok".into(), label: " ".into() },
        ReviewMark::Ask { id: "ok".into(), question: "x".repeat(501) },
        ReviewMark::Slot { id: "ok".into(), label: "x".into(), ratio: Some((0, 3)) },
    ] {
        let err = doc.apply(Command::SetReviewMark { path: path(&HEADING), mark: Some(bad.clone()) }).expect_err("refused");
        assert!(matches!(err, EditError::Review(_)), "{bad:?}: {err}");
        assert_eq!(doc.site(), &before, "{bad:?} changed the site");
    }
    // A mark can be cleared, and one undo step takes it back.
    applied(&mut doc, Command::SetReviewMark { path: path(&INTRO), mark: None });
    assert_eq!(doc.site().pages[0].body[1].children[1].review, None);
    assert!(doc.undo());
    assert_eq!(doc.site().pages[0].body[1].children[1].review, Some(mark));
    // A mark belongs to its element: no element, no mark.
    assert!(matches!(doc.apply(Command::SetReviewMark { path: vec![9], mark: None }), Err(EditError::NoElement(_))));
}

// ---- The property: a handed-over site never changes what the designer protected. ----

/// What the designer protected, as text, in no order: each locked element as it is with only the kinds of
/// its children kept (their roles and how many), each content element as it is except its words, picture
/// and link, and each protected colour. Equal before and after means nothing protected changed, moved to
/// another parent, appeared or went.
fn protected(site: &Site) -> Vec<String> {
    let mut out = vec![format!("handover={}", site.handover)];
    for token in site.tokens.iter().filter(|t| !t.role.is_free()) {
        out.push(format!("token {token:?}"));
    }
    for page in &site.pages {
        let mut stack: Vec<(&Element, String)> = page.body.iter().map(|el| (el, "the page".to_owned())).collect();
        while let Some((el, parent)) = stack.pop() {
            if !el.role.is_free() {
                let mut own = el.clone();
                own.children = Vec::new();
                own.review = None; // marks are review, not design
                if el.role == Role::Content {
                    own.text = None;
                    own.tag = match &el.tag {
                        Tag::Img { .. } => Tag::Img { src: String::new(), alt: Alt::Decorative },
                        Tag::A { .. } => Tag::A { href: Href::Url(String::new()) },
                        other => other.clone(),
                    };
                }
                let kids: Vec<Role> = el.children.iter().map(|c| c.role).collect();
                out.push(format!("{own:?} in {parent} with {kids:?}"));
            }
            stack.extend(el.children.iter().map(|c| (c, format!("{:?}", el.role))));
        }
    }
    out.sort();
    out
}

/// Mostly places that exist in the site (so most commands reach something), sometimes any.
fn small_path() -> impl Strategy<Value = Vec<usize>> {
    let known: Vec<Vec<usize>> =
        vec![vec![], vec![0], vec![1], vec![0, 0], vec![0, 1], vec![1, 0], vec![1, 1], vec![1, 2], vec![1, 3], vec![1, 4], vec![1, 5], vec![1, 4, 0]];
    prop_oneof![5 => prop::sample::select(known), 1 => prop::collection::vec(0..6usize, 0..4)]
}

fn some_role() -> impl Strategy<Value = Role> {
    prop::sample::select(vec![Role::Free, Role::Content, Role::Locked])
}

fn some_element() -> impl Strategy<Value = Element> {
    (prop::sample::select(vec![Tag::Div, Tag::P, Tag::Section]), some_role(), prop::option::of("[a-z]{0,5}")).prop_map(|(tag, role, text)| Element {
        text,
        role,
        ..Element::new(tag, "Made")
    })
}

fn some_command() -> impl Strategy<Value = Command> {
    let colour = prop::sample::select(vec!["brand", "ink", "pale", "none"]);
    prop_oneof![
        (small_path(), 0..6usize, some_element()).prop_map(|(parent, index, element)| Command::Add { parent, index, element }),
        small_path().prop_map(|path| Command::Delete { path }),
        small_path().prop_map(|path| Command::Duplicate { path }),
        (small_path(), small_path(), 0..6usize).prop_map(|(path, parent, index)| Command::Move { path, parent, index }),
        (
            small_path(),
            prop::sample::select(vec![
                Tag::P,
                Tag::Div,
                Tag::Heading(2),
                Tag::Img { src: "z.png".into(), alt: Alt::Decorative },
                Tag::A { href: Href::Url("https://z".into()) }
            ])
        )
            .prop_map(|(path, tag)| Command::SetTag { path, tag }),
        (small_path(), "[a-z]{0,4}").prop_map(|(path, name)| Command::SetName { path, name, group: None }),
        (small_path(), prop::option::of("[a-z]{0,4}")).prop_map(|(path, text)| Command::SetText { path, text, group: None }),
        (small_path(), prop::sample::select(vec![Layout::Flow, Layout::Stack(Default::default())]))
            .prop_map(|(path, layout)| Command::SetLayout { path, layout }),
        small_path().prop_map(|path| Command::SetWidth { path, length: Length::Fill }),
        (small_path(), colour.clone()).prop_map(|(path, c)| Command::SetStyle {
            path,
            style: Style { background: Some(Paint::Token(c.to_owned())), font: Some("head".into()), ..Style::default() }
        }),
        (small_path(), prop::option::of(Just(ReviewMark::Note { label: "Comment".into() })))
            .prop_map(|(path, mark)| Command::SetReviewMark { path, mark }),
        (small_path(), some_role(), any::<bool>()).prop_map(|(path, role, _)| Command::SetRole { path, role, designer: false }),
        (colour.clone(), some_role()).prop_map(|(id, role)| Command::SetTokenRole { id: id.to_owned(), role, designer: false }),
        any::<bool>().prop_map(|on| Command::SetHandover { on, designer: false }),
        (colour.clone(), colour.clone(), some_role())
            .prop_map(|(id, new, role)| Command::EditToken { id: id.to_owned(), token: token(new, "Edited", role) }),
        colour.clone().prop_map(|id| Command::RemoveToken { id: id.to_owned() }),
        (colour.clone(), some_role()).prop_map(|(id, role)| Command::AddToken { token: token(id, "Added", role) }),
        prop::sample::select(vec!["head", "serif"]).prop_map(|id| Command::EditFont {
            id: "head".into(),
            font: Font { id: id.into(), name: "Head".into(), families: Vec::new(), generic: Generic::Serif, files: Vec::new() }
        }),
        (0..3usize, prop::sample::select(vec!["about", "who", "index"])).prop_map(|(index, slug)| Command::EditPage {
            index,
            slug: slug.into(),
            title: "T".into()
        }),
        (0..3usize).prop_map(|index| Command::RemovePage { index }),
        (0..3usize, 0..3usize).prop_map(|(from, to)| Command::MovePage { from, to }),
        (0..3usize, some_element()).prop_map(|(index, el)| Command::AddPage {
            index,
            page: Page {
                slug: format!("p{index}"),
                title: "P".into(),
                body: vec![el],
                code: None,
                access: Default::default(),
                inputs: Vec::new(),
                item: None,
                feed: None
            }
        }),
        (small_path(), prop::collection::vec(Just(Rect { x: 0.0, y: 0.0, w: 5.0, h: 5.0 }), 0..4))
            .prop_map(|(path, rects)| Command::Unlayout { path, rects }),
        small_path().prop_map(|path| Command::SetDrawn { path, rect: Rect { x: 1.0, y: 1.0, w: 5.0, h: 5.0 }, group: None }),
        small_path().prop_map(|parent| Command::Draw { parent, rect: Rect { x: 0.0, y: 0.0, w: 5.0, h: 5.0 } }),
    ]
}

#[derive(Clone, Debug)]
enum Op {
    Apply(Box<Command>),
    Undo,
    Redo,
    Page(usize),
}

fn some_op() -> impl Strategy<Value = Op> {
    prop_oneof![8 => some_command().prop_map(|c| Op::Apply(Box::new(c))), 1 => Just(Op::Undo), 1 => Just(Op::Redo), 1 => (0..3usize).prop_map(Op::Page)]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 400, ..ProptestConfig::default() })]

    /// With the handover on, whatever is applied, undone or redone without the designer's flag, nothing
    /// the designer protected changes, moves, appears or goes, and the site stays handed over.
    #[test]
    fn a_handed_over_site_never_changes_what_is_protected(ops in prop::collection::vec(some_op(), 1..24)) {
        let mut doc = handed_over();
        let held = protected(doc.site());
        for op in ops {
            match op {
                Op::Apply(command) => {
                    let _ = doc.apply(*command);
                }
                Op::Undo => { doc.undo(); }
                Op::Redo => { doc.redo(); }
                Op::Page(index) => { let _ = doc.set_page(index); }
            }
            prop_assert_eq!(protected(doc.site()), held.clone());
        }
    }
}

// ---- WC-16e: the designer's line and note, and the commands only the window can build. ----

#[test]
fn the_designers_line_and_note_are_set_with_the_flag_and_refused_without_it() {
    for handover in [false, true] {
        let mut doc = Document::new(site(handover));
        let who = Command::SetDesigner { who: Some("Nova, nova@example.org".into()), designer: false };
        let note = Command::SetHandoverNote { note: Some("Call me.".into()), designer: false };
        assert!(refused(&mut doc, who).contains("designer"));
        assert!(refused(&mut doc, note).contains("designer"));
        assert_eq!((doc.site().designer.clone(), doc.site().handover_note.clone()), (None, None));

        applied(&mut doc, Command::SetDesigner { who: Some("Nova, nova@example.org".into()), designer: true });
        applied(&mut doc, Command::SetHandoverNote { note: Some("Call me.".into()), designer: true });
        assert_eq!(doc.site().designer.as_deref(), Some("Nova, nova@example.org"));
        assert_eq!(doc.site().handover_note.as_deref(), Some("Call me."));
        applied(&mut doc, Command::SetDesigner { who: None, designer: true });
        applied(&mut doc, Command::SetHandoverNote { note: None, designer: true });
        assert_eq!((doc.site().designer.clone(), doc.site().handover_note.clone()), (None, None));
    }
}

#[test]
fn the_designers_line_and_note_obey_their_limits() {
    let mut doc = Document::new(site(false));
    for command in [
        Command::SetDesigner { who: Some("   ".into()), designer: true },
        Command::SetDesigner { who: Some("two\nlines".into()), designer: true },
        Command::SetDesigner { who: Some("x".repeat(webcraft_model::MAX_DESIGNER_CHARS + 1)), designer: true },
        Command::SetHandoverNote { note: Some(String::new()), designer: true },
        Command::SetHandoverNote { note: Some("x".repeat(webcraft_model::MAX_HANDOVER_NOTE_CHARS + 1)), designer: true },
        Command::SetHandoverNote { note: Some("bell\u{7}".into()), designer: true },
    ] {
        let err = doc.apply(command.clone()).expect_err("refused");
        assert!(matches!(err, EditError::Handover(_)), "{command:?}: {err}");
    }
    assert!(doc.site().designer.is_none() && doc.site().handover_note.is_none());
}

#[test]
fn the_new_commands_never_carry_the_flag_out_of_json_and_are_a_barrier_while_handed_over() {
    for json in [
        serde_json::json!({"command": "setDesigner", "who": "Eve", "designer": true}),
        serde_json::json!({"command": "setHandoverNote", "note": "Eve", "designer": true}),
    ] {
        let read: Command = serde_json::from_value(json.clone()).expect("reads");
        assert!(matches!(read, Command::SetDesigner { designer: false, .. } | Command::SetHandoverNote { designer: false, .. }), "{json}");
        let mut doc = Document::new(site(false));
        assert!(matches!(doc.apply(read), Err(EditError::Protected(_))));
    }
    // What the designer wrote can't be undone by anyone once the site is handed over.
    let mut doc = Document::new(site(true));
    applied(&mut doc, Command::SetText { path: path(&INTRO), text: Some("Words".into()), group: None });
    assert!(doc.can_undo());
    applied(&mut doc, Command::SetDesigner { who: Some("Nova".into()), designer: true });
    assert!(!doc.can_undo() && !doc.can_redo());
}
