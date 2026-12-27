//! `layout_page` on the slice site (the same builder as `webcraft-export`'s `tests/slice.rs`), at
//! 1024 and 375 CSS pixels, with `FixedMeasure`. The expected values are worked out by hand in the
//! comments: a character is half its font size wide, and a line is 1.2 times the font size high.

use webcraft_model::Rect;
use webcraft_model::{Align, Alt, Breakpoint, Direction, Element, Grid, Href, Layout, Length, Overrides, Page, Site, Stack, Style, Tag, Track};
use webcraft_preview::{FixedMeasure, Placed, PreviewError, layout_page};

fn stack(direction: Direction, gap: f64, padding: f64) -> Layout {
    Layout::Stack(Stack { direction, gap, wrap: false, padding: [padding; 4], main: Align::Start, cross: Align::Stretch })
}

fn link(text: &str, to: &str) -> Element {
    Element::new(Tag::Li, "Item").with_children(vec![Element::new(Tag::A { href: Href::Page(to.into()) }, "Link").with_text(text)])
}

fn header() -> Element {
    let mut nav_list = Element::new(Tag::Ul, "Menu")
        .with_layout(stack(Direction::Column, 8.0, 0.0))
        .with_children(vec![link("Home", "index"), link("About", "about")]);
    nav_list.at.insert("wide".into(), Overrides { layout: Some(stack(Direction::Row, 24.0, 0.0)), width: None });
    let mut bar = Element::new(Tag::Header, "Site header")
        .with_layout(Layout::Stack(Stack {
            direction: Direction::Column,
            gap: 12.0,
            wrap: false,
            padding: [16.0; 4],
            main: Align::Start,
            cross: Align::Start,
        }))
        .with_children(vec![Element::new(Tag::Nav, "").with_children(vec![nav_list])]);
    bar.style = Style {
        background: Some(webcraft_model::Paint::Colour(webcraft_model::Colour::rgb(0x1d, 0x2a, 0x3a))),
        color: Some(webcraft_model::Paint::Colour(webcraft_model::Colour::WHITE)),
        font_size: None,
        ..Default::default()
    };
    bar.at.insert(
        "wide".into(),
        Overrides {
            layout: Some(Layout::Stack(Stack {
                direction: Direction::Row,
                gap: 12.0,
                wrap: false,
                padding: [16.0, 32.0, 16.0, 32.0],
                main: Align::SpaceBetween,
                cross: Align::Center,
            })),
            width: None,
        },
    );
    bar
}

fn site() -> Site {
    let mut title = Element::new(Tag::Heading(1), "Title").with_text("Plain files you own");
    title.style.font_size = Some(40.0);
    let mut intro = Element::new(Tag::P, "Intro").with_text("Draw a page, get HTML & CSS that reflows.");
    intro.width = Length::Max(640.0);
    let card = |h: &str, t: &str| {
        Element::new(Tag::Article, "Card")
            .with_layout(stack(Direction::Column, 8.0, 16.0))
            .with_children(vec![Element::new(Tag::Heading(2), "").with_text(h), Element::new(Tag::P, "").with_text(t)])
    };
    let mut cards = Element::new(Tag::Section, "Cards")
        .with_layout(Layout::Grid(Grid { columns: vec![Track::Fr(1.0)], gap: 16.0, padding: [0.0; 4] }))
        .with_children(vec![card("Semantic", "Real elements, not boxes."), card("Responsive", "Breakpoints from small up.")]);
    cards.at.insert(
        "wide".into(),
        Overrides { layout: Some(Layout::Grid(Grid { columns: vec![Track::Fr(1.0), Track::Fr(1.0)], gap: 16.0, padding: [0.0; 4] })), width: None },
    );
    let home = Page {
        slug: "index".into(),
        title: "Home".into(),
        body: vec![
            header(),
            Element::new(Tag::Main, "Content").with_layout(stack(Direction::Column, 24.0, 16.0)).with_children(vec![
                title,
                intro,
                Element::new(Tag::Img { src: "hero.png".into(), alt: Alt::Text("A page being drawn on a canvas".into()) }, "Hero"),
                cards,
            ]),
            Element::new(Tag::Footer, "").with_children(vec![Element::new(Tag::P, "").with_text("Made with WebCraft")]),
        ],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
    let about = Page {
        slug: "about".into(),
        title: "About".into(),
        body: vec![
            header(),
            Element::new(Tag::Main, "").with_children(vec![
                Element::new(Tag::Heading(1), "").with_text("About"),
                Element::new(Tag::Img { src: "rule.png".into(), alt: Alt::Decorative }, "Divider"),
            ]),
        ],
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
        name: "Slice".into(),
        lang: "en".into(),
        pages: vec![home, about],
        breakpoints: vec![Breakpoint { id: "wide".into(), min_width: 768.0 }],
        tokens: Vec::new(),
        theme: webcraft_model::Theme::default(),
    }
}

fn at(placed: &[Placed], path: &[usize]) -> Placed {
    placed.iter().find(|p| p.path == path).cloned().unwrap_or_else(|| panic!("no box at {path:?}"))
}

/// Paths on the index page: body `[0]` is the header, `[1]` the main, `[2]` the footer. In the header,
/// `[0,0]` is the nav and `[0,0,0]` the menu list, whose items are `[0,0,0,0]` and `[0,0,0,1]`. In
/// the main, `[1,0]` is the title, `[1,1]` the intro, `[1,3]` the cards section, `[1,3,0]` and `[1,3,1]` the cards.
#[test]
fn at_1024_the_cards_share_a_row() {
    let placed = layout_page(&site(), 0, 1024.0, &FixedMeasure).expect("lays out");
    let (a, b) = (at(&placed, &[1, 3, 0]), at(&placed, &[1, 3, 1]));
    // The main is 1024 wide with 16 padding, so the grid is 992 wide: two columns of (992 - 16) / 2.
    assert_eq!(a.w, 488.0);
    assert_eq!(a.y, b.y, "same row");
    assert_eq!(a.x, 16.0);
    assert_eq!(b.x, a.x + a.w + 16.0, "one gap of 16 between the columns");
}

#[test]
fn at_375_the_cards_stack() {
    let placed = layout_page(&site(), 0, 375.0, &FixedMeasure).expect("lays out");
    let (a, b) = (at(&placed, &[1, 3, 0]), at(&placed, &[1, 3, 1]));
    assert_eq!(a.x, b.x, "same column");
    assert_eq!(a.w, 343.0, "the main is 375 - 32 wide");
    assert_eq!(b.y, a.y + a.h + 16.0, "one row gap of 16 below the first card");
}

#[test]
fn the_header_is_the_width_of_the_page() {
    let s = site();
    assert_eq!(at(&layout_page(&s, 0, 1024.0, &FixedMeasure).expect("lays out"), &[0]).w, 1024.0);
    assert_eq!(at(&layout_page(&s, 0, 375.0, &FixedMeasure).expect("lays out"), &[0]).w, 375.0);
}

#[test]
fn the_heading_sits_at_the_mains_padding() {
    let placed = layout_page(&site(), 0, 1024.0, &FixedMeasure).expect("lays out");
    assert_eq!(at(&placed, &[1, 0]).x, 16.0);
}

#[test]
fn the_intro_is_at_most_640_wide_at_1024() {
    let placed = layout_page(&site(), 0, 1024.0, &FixedMeasure).expect("lays out");
    let intro = at(&placed, &[1, 1]);
    assert_eq!(intro.w, 640.0);
    assert!(intro.w <= 640.0);
}

/// The menu's items are `Home` and `About`, 16 px type, so 8 px a character: "Home" is 32 wide.
#[test]
fn list_items_are_indented_24_from_the_list_and_not_at_all_in_a_menu() {
    let menu = site();
    let mut list = site();
    list.pages[0].body[0].children[0].tag = Tag::Div;
    for (s, indent) in [(&list, 24.0), (&menu, 0.0)] {
        let x = |width: f64| {
            let placed = layout_page(s, 0, width, &FixedMeasure).expect("lays out");
            let from = at(&placed, &[0, 0, 0]).x;
            [at(&placed, &[0, 0, 0, 0]).x - from, at(&placed, &[0, 0, 0, 1]).x - from]
        };
        assert_eq!(x(375.0), [indent, indent], "stacked at 375: each item is indented");
        // At 1024 the list is a row with a 24 gap: the first item is indented, the second follows it.
        assert_eq!(x(1024.0), [indent, indent + 32.0 + 24.0], "the width of Home and the gap");
    }
}

#[test]
fn a_page_that_does_not_exist_is_an_error() {
    assert_eq!(layout_page(&site(), 5, 1024.0, &FixedMeasure), Err(PreviewError::NoSuchPage(5)));
}

#[test]
fn a_300_deep_tree_is_refused() {
    let mut el = Element::new(Tag::Div, "");
    for _ in 0..300 {
        el = Element::new(Tag::Div, "").with_children(vec![el]);
    }
    let mut s = site();
    s.pages[0].body = vec![el];
    assert_eq!(layout_page(&s, 0, 1024.0, &FixedMeasure), Err(PreviewError::TooDeep("index".into())));
}

#[test]
fn text_boxes_sit_inside_padding_and_the_list_indent_with_the_inherited_size() {
    let mut s = site();
    // A list outside a menu, where it is indented.
    s.pages[0].body[0].children[0].tag = Tag::Div;
    let placed = layout_page(&s, 0, 1024.0, &FixedMeasure).expect("lays out");
    // The h1 is at main's padding (16), with the 40 px font size it was drawn with.
    let h1 = at(&placed, &[1, 0]);
    assert_eq!(h1.words.size, 40.0);
    let text = h1.text.expect("the h1 has text");
    assert_eq!((text.x, text.y), (h1.x, h1.y));
    // A card's heading is inside the card's 16 px padding.
    let card = at(&placed, &[1, 3, 0]);
    let h2 = at(&placed, &[1, 3, 0, 0]).text.expect("the h2 has text");
    assert_eq!(h2.x, card.x + 16.0);
    // A link inherits 16 px and sits inside its list item, 24 px in from the list.
    let list = at(&placed, &[0, 0, 0]);
    let link = at(&placed, &[0, 0, 0, 0, 0]);
    assert_eq!(link.words.size, 16.0);
    assert_eq!(link.text.expect("the link has text").x, list.x + 24.0);
    // Elements without text have no text box.
    assert!(at(&placed, &[1, 3]).text.is_none());
}

fn drawn_box(name: &str, x: f64, y: f64, w: f64, h: f64) -> Element {
    let mut el = Element::new(Tag::Div, name);
    el.drawn = Some(Rect { x, y, w, h });
    el
}

#[test]
fn drawn_children_come_back_at_their_rectangles_and_the_parent_covers_the_lowest() {
    let canvas = Element::new(Tag::Section, "Canvas").with_layout(Layout::Free).with_children(vec![
        drawn_box("A", 10.0, 10.0, 100.0, 40.0),
        drawn_box("B", 130.0, 10.0, 100.0, 40.0),
        drawn_box("C", 10.0, 70.0, 220.0, 30.0),
    ]);
    // The canvas sits in a column stack with 20 padding, so it starts at (20, 20).
    let wrap = Element::new(Tag::Div, "Wrap").with_layout(stack(Direction::Column, 0.0, 20.0)).with_children(vec![canvas]);
    let s = Site {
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
        name: "Drawn".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Home".into(),
            body: vec![wrap],
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        }],
        breakpoints: vec![],
        tokens: Vec::new(),
        theme: webcraft_model::Theme::default(),
    };
    let placed = layout_page(&s, 0, 400.0, &FixedMeasure).expect("lays out");
    let canvas = at(&placed, &[0, 0]);
    assert_eq!((canvas.x, canvas.y, canvas.w), (20.0, 20.0, 360.0));
    assert_eq!(canvas.h, 100.0, "the lowest box ends at y 70 + 30");
    for (path, x, y, w, h) in [(0, 30.0, 30.0, 100.0, 40.0), (1, 150.0, 30.0, 100.0, 40.0), (2, 30.0, 90.0, 220.0, 30.0)] {
        let b = at(&placed, &[0, 0, path]);
        assert_eq!((b.x, b.y, b.w, b.h), (x, y, w, h), "box {path}");
    }
}

#[test]
fn a_drawing_with_a_fixed_height_keeps_it() {
    let mut canvas = Element::new(Tag::Section, "Canvas").with_layout(Layout::Free).with_children(vec![drawn_box("A", 0.0, 0.0, 50.0, 200.0)]);
    canvas.height = Length::Px(80.0);
    let s = Site {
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
        name: "Drawn".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Home".into(),
            body: vec![canvas],
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        }],
        breakpoints: vec![],
        tokens: Vec::new(),
        theme: webcraft_model::Theme::default(),
    };
    let placed = layout_page(&s, 0, 400.0, &FixedMeasure).expect("lays out");
    assert_eq!(at(&placed, &[0]).h, 80.0);
}

fn one_page(body: Vec<Element>) -> Site {
    let page =
        Page { slug: "index".into(), title: "Home".into(), body, code: None, access: Default::default(), inputs: Vec::new(), item: None, feed: None };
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
        name: "Sizes".into(),
        lang: "en".into(),
        pages: vec![page],
        breakpoints: vec![],
        tokens: Vec::new(),
        theme: webcraft_model::Theme::default(),
    }
}

fn capped(tag: Tag, max: f64) -> Element {
    let mut e = Element::new(tag, "Capped");
    e.width = Length::Max(max);
    e
}

#[test]
fn a_row_child_fills_up_to_its_cap() {
    let row = Element::new(Tag::Section, "Row")
        .with_layout(stack(Direction::Row, 0.0, 0.0))
        .with_children(vec![capped(Tag::Div, 200.0).with_layout(Layout::Flow)]);
    let site = one_page(vec![row]);
    assert_eq!(at(&layout_page(&site, 0, 600.0, &FixedMeasure).expect("lays out"), &[0, 0]).w, 200.0);
    assert_eq!(at(&layout_page(&site, 0, 150.0, &FixedMeasure).expect("lays out"), &[0, 0]).w, 150.0);
}

#[test]
fn empty_capped_boxes_in_a_row_as_wide_as_its_contents_keep_their_width() {
    // WC-07l's review: a column with items at the start holds a row (natural width) of three
    // empty boxes "filling up to" 100 px. Growing from 0 left them 0 wide; each must be 100.
    let boxes: Vec<Element> = ["A", "B", "C"]
        .iter()
        .map(|n| {
            let mut b = capped(Tag::Div, 100.0).with_layout(Layout::Flow);
            b.name = (*n).into();
            b.height = Length::Px(48.0);
            b
        })
        .collect();
    let row = Element::new(Tag::Div, "Row").with_layout(stack(Direction::Row, 20.0, 0.0)).with_children(boxes);
    let mut col = Element::new(Tag::Section, "Col");
    col.layout =
        Layout::Stack(Stack { direction: Direction::Column, gap: 0.0, wrap: false, padding: [0.0; 4], main: Align::Start, cross: Align::Start });
    let site = one_page(vec![col.with_children(vec![row])]);
    let placed = layout_page(&site, 0, 375.0, &FixedMeasure).expect("lays out");
    for i in 0..3 {
        let b = at(&placed, &[0, 0, i]);
        assert_eq!((b.w, b.h), (100.0, 48.0), "box {i}");
    }
}

#[test]
fn an_unstretched_column_child_fills_up_to_its_cap() {
    let mut col = Element::new(Tag::Section, "Col");
    col.layout =
        Layout::Stack(Stack { direction: Direction::Column, gap: 0.0, wrap: false, padding: [0.0; 4], main: Align::Start, cross: Align::Start });
    let site = one_page(vec![col.with_children(vec![capped(Tag::P, 300.0).with_text("Words")])]);
    assert_eq!(at(&layout_page(&site, 0, 600.0, &FixedMeasure).expect("lays out"), &[0, 0]).w, 300.0);
    assert_eq!(at(&layout_page(&site, 0, 200.0, &FixedMeasure).expect("lays out"), &[0, 0]).w, 200.0);
}

#[test]
fn an_image_in_flow_fills_up_to_its_cap() {
    let image = capped(Tag::Img { src: "a.png".into(), alt: Alt::Decorative }, 375.0);
    let site = one_page(vec![Element::new(Tag::Section, "Holder").with_children(vec![image])]);
    assert_eq!(at(&layout_page(&site, 0, 600.0, &FixedMeasure).expect("lays out"), &[0, 0]).w, 375.0);
    assert_eq!(at(&layout_page(&site, 0, 300.0, &FixedMeasure).expect("lays out"), &[0, 0]).w, 300.0);
}

fn island() -> Element {
    Element::new(Tag::Island { syntax: webcraft_model::IslandSyntax::Jsx, source: "{rows.map(row)}".into() }, "Rows")
}

#[test]
fn an_island_is_a_block_48_px_tall_when_its_height_is_natural() {
    let site = one_page(vec![Element::new(Tag::Main, "Main").with_children(vec![island(), Element::new(Tag::P, "After").with_text("Below")])]);
    let placed = layout_page(&site, 0, 400.0, &FixedMeasure).expect("lays out");
    let rows = at(&placed, &[0, 0]);
    assert_eq!((rows.w, rows.h), (400.0, 48.0));
    // The next block starts where the island ends.
    assert_eq!(at(&placed, &[0, 1]).y, rows.y + 48.0);
}

#[test]
fn an_island_has_the_width_and_height_it_was_given() {
    let mut sized = island();
    sized.width = Length::Px(120.0);
    sized.height = Length::Px(90.0);
    let mut capped_island = island();
    capped_island.width = Length::Max(300.0);
    let site = one_page(vec![Element::new(Tag::Main, "Main").with_children(vec![sized, capped_island])]);
    let placed = layout_page(&site, 0, 500.0, &FixedMeasure).expect("lays out");
    let first = at(&placed, &[0, 0]);
    assert_eq!((first.w, first.h), (120.0, 90.0));
    let second = at(&placed, &[0, 1]);
    assert_eq!((second.w, second.h), (300.0, 48.0));
}

#[test]
fn an_island_is_a_block_whatever_layout_it_was_given() {
    let mut odd = island();
    odd.layout = stack(Direction::Row, 40.0, 30.0);
    let site = one_page(vec![Element::new(Tag::Main, "Main").with_children(vec![odd])]);
    let placed = layout_page(&site, 0, 400.0, &FixedMeasure).expect("lays out");
    let el = at(&placed, &[0, 0]);
    assert_eq!((el.w, el.h), (400.0, 48.0));
}

fn field(kind: webcraft_model::InputKind) -> Element {
    let tag = Tag::Input { kind, name: "f".into(), id: None, required: false, placeholder: None, value: None, min: None, max: None, from: None };
    Element::new(tag, "Field")
}

/// Issue #39, WC-41: each form control has a box of its own, as big as the exported stylesheet makes it with no size set, in the font of the text
/// around it.
#[test]
fn form_controls_take_the_stylesheets_own_sizes_in_flow() {
    use webcraft_model::InputKind;
    let area = Element::new(Tag::Textarea { name: "m".into(), id: None, required: false, placeholder: None, value: None, from: None }, "Area");
    let mut short = Element::new(Tag::SelectOption { value: "a".into() }, "A");
    short.text = Some("Red".into());
    let mut long = Element::new(Tag::SelectOption { value: "b".into() }, "B");
    long.text = Some("Light green".into());
    let choice =
        Element::new(Tag::Select { name: "c".into(), id: None, required: false, from: None, rows: None }, "Choice").with_children(vec![short, long]);
    let mut send = Element::new(Tag::Submit, "Send button");
    send.text = Some("Send".into());
    let form = Element::new(Tag::Form { action: String::new(), flow: None }, "Form").with_children(vec![
        field(InputKind::Email),
        area,
        choice,
        field(InputKind::Checkbox),
        field(InputKind::Hidden),
        send,
    ]);
    let site = one_page(vec![form]);
    let placed = layout_page(&site, 0, 800.0, &FixedMeasure).expect("lays out");
    let size = |path: &[usize]| {
        let p = at(&placed, path);
        (p.w, p.h)
    };
    let font = 16.0;
    assert_eq!(size(&[0, 0]), (272.0, 44.0), "a one-line field");
    assert_eq!(size(&[0, 1]), (243.0, 140.0), "a text area");
    // FixedMeasure: each character is half the font size wide; "Light green" is the longest choice.
    let (w, h) = size(&[0, 2]);
    assert!((w - (11.0 * font / 2.0 + 42.0)).abs() < 0.01 && h == 44.0, "a list of choices: {w}x{h}");
    assert_eq!(size(&[0, 3]), (24.0, 24.0), "a checkbox");
    assert_eq!(size(&[0, 4]), (0.0, 0.0), "a hidden field draws nothing");
    let send = at(&placed, &[0, 5]);
    assert!((send.w - (4.0 * font / 2.0 + 40.0)).abs() < 0.01, "a button is as wide as its words: {}", send.w);
    assert!(send.h > 0.0 && send.words.size == font);
    // The choices are inside the list and have no box of their own.
    assert!(placed.iter().all(|p| p.path.len() < 3), "{:?}", placed.iter().map(|p| &p.path).collect::<Vec<_>>());
    // One under another, each with the room the one above takes.
    assert!(at(&placed, &[0, 1]).y >= at(&placed, &[0, 0]).y + 44.0);
}

/// In a column whose items stretch, a field is as wide as the column, as in a browser.
#[test]
fn a_field_in_a_stretching_column_is_as_wide_as_the_column() {
    use webcraft_model::InputKind;
    let mut column = Element::new(Tag::Section, "Column").with_children(vec![field(InputKind::Text)]);
    column.layout =
        Layout::Stack(Stack { direction: Direction::Column, gap: 0.0, wrap: false, padding: [0.0; 4], main: Align::Start, cross: Align::Stretch });
    let site = one_page(vec![column]);
    let placed = layout_page(&site, 0, 400.0, &FixedMeasure).expect("lays out");
    let f = at(&placed, &[0, 0]);
    assert_eq!((f.w, f.h), (400.0, 44.0));
}

#[test]
fn a_carousel_shows_its_bar_and_its_first_slide_and_never_its_label() {
    // §36.3: the label isn't drawn; the bar of buttons the script adds takes its place, and only the first slide has a box.
    let slide = |n: &str| Element::new(Tag::Div, n).with_children(vec![Element::new(Tag::P, "Text").with_text(n)]);
    let carousel = Element::new(Tag::Carousel, "Carousel").with_text("Projects").with_children(vec![slide("One"), slide("Two"), slide("Three")]);
    let placed = layout_page(&one_page(vec![carousel]), 0, 400.0, &FixedMeasure).expect("lays out");
    let c = at(&placed, &[0]);
    let bar = c.text.expect("the bar is laid out where text would be");
    assert_eq!((bar.y, bar.w), (c.y, 400.0), "the bar is first, across the carousel");
    assert!(bar.h > 20.0, "a line of buttons: {}", bar.h);
    let first = at(&placed, &[0, 0]);
    assert!(first.y >= bar.y + bar.h, "the first slide is under the bar");
    assert!(placed.iter().all(|p| p.path != [0, 1] && p.path != [0, 2]), "the other slides have no box");
}

/// "Phone: " and its value, 16 px type: a browser runs the one on from the other, and a heading's words are still a block.
#[test]
fn a_value_stands_after_its_words_and_wraps_when_there_is_no_room() {
    let hole = || Element::new(Tag::Hole { name: "phone".into(), needed: false, when: None }, "Phone").with_text("0123456789");
    let line = Element::new(Tag::P, "Line").with_text("Phone: ").with_children(vec![hole()]);
    let body = [line.clone(), Element::new(Tag::Div, "Box").with_children(vec![hole(), Element::new(Tag::P, "Note").with_text("Note")])];
    let place = |width: f64| {
        webcraft_preview::layout_body(&body, "index", &[], &webcraft_preview::Words::of_page(&Default::default()), width, &FixedMeasure)
            .expect("lays out")
    };
    let wide = place(400.0);
    assert_eq!((at(&wide, &[0, 0]).x, at(&wide, &[0, 0]).y, at(&wide, &[0, 0]).w), (56.0, 0.0, 80.0), "after seven letters of 8 px");
    let link = Element::new(Tag::A { href: webcraft_model::Href::Url("/".into()) }, "Link").with_children(vec![hole()]);
    let linked = [Element::new(Tag::P, "Line").with_text("Phone: ").with_children(vec![link])];
    let linked = webcraft_preview::layout_body(&linked, "index", &[], &webcraft_preview::Words::of_page(&Default::default()), 400.0, &FixedMeasure)
        .expect("lays out");
    assert_eq!((at(&linked, &[0, 0]).x, at(&linked, &[0, 0]).w), (56.0, 80.0), "a link that holds the value, as it does");
    let narrow = place(100.0);
    assert_eq!((at(&narrow, &[0, 0]).x, at(&narrow, &[0, 0]).y > 0.0), (0.0, true), "on the next line");
    assert!(at(&wide, &[1, 1]).y > at(&wide, &[1, 0]).y, "beside a paragraph it is a block of its own");
}

/// 16 px type: "Send" is 32 wide, with 18 px of room and a 2 px border on each side, and 12 px and 2 above and below a line.
#[test]
fn every_button_has_the_room_the_export_gives_it() {
    let line = 16.0 * webcraft_style::LINE_HEIGHT;
    for tag in [Tag::Submit, Tag::Button, Tag::SignOut] {
        let body = [Element::new(tag.clone(), "Send").with_text("Send")];
        let placed = webcraft_preview::layout_body(&body, "index", &[], &webcraft_preview::Words::of_page(&Default::default()), 400.0, &FixedMeasure)
            .expect("lays out");
        let button = at(&placed, &[0]);
        assert_eq!(button.w, 72.0, "{tag:?}");
        assert!((button.h - (line + 28.0)).abs() < 0.01, "{tag:?}: {}", button.h);
    }
}

#[test]
fn words_are_set_as_css_inherits_them_and_as_a_browser_sets_each_tag() {
    use webcraft_model::{Case, Scope, Style, TextAlign};
    let words = |tag: Tag, style: Style| Element { style, text: Some("0123456789".into()), ..Element::new(tag, "") };
    let plain = Style::default;
    let around = Style { line_height: Some(2.0), letter_spacing: Some(0.5), case: Some(Case::Upper), align: Some(TextAlign::End), ..plain() };
    let row = Element::new(Tag::Tr, "").with_children(vec![words(Tag::Th { scope: Scope::Col }, plain())]);
    let table = Element::new(Tag::Table, "").with_children(vec![Element::new(Tag::Thead, "").with_children(vec![row])]);
    let inside = vec![
        words(Tag::P, plain()),
        words(Tag::P, Style { font_size: Some(32.0), line_height: Some(1.0), align: Some(TextAlign::Center), ..plain() }),
        words(Tag::Heading(1), plain()),
        words(Tag::Button, plain()),
        table.clone(),
    ];
    let section = Element { style: around, ..Element::new(Tag::Section, "").with_children(inside) };
    let mut site = one_page(vec![section, table]);
    let placed = layout_page(&site, 0, 1000.0, &FixedMeasure).expect("lays out");
    let set = |path: &[usize]| at(&placed, path).words;

    let p = set(&[0, 0]);
    assert_eq!((p.size, p.line, p.weight, p.spacing, p.case, p.align), (16.0, 2.0, 400, 8.0, Case::Upper, TextAlign::End));
    assert_eq!(at(&placed, &[0, 0]).h, 32.0, "one line, twice its letters");
    let own = set(&[0, 1]);
    assert_eq!(
        (own.line, own.spacing, own.align),
        (1.0, 8.0, TextAlign::Center),
        "the space between letters is a length, not a share of the new size"
    );
    assert_eq!((set(&[0, 2]).weight, set(&[0, 2]).align), (700, TextAlign::End));
    let button = set(&[0, 3]);
    assert_eq!((button.line, button.spacing, button.case, button.align), (2.0, 0.0, Case::AsWritten, TextAlign::Center));
    assert_eq!((set(&[0, 4, 0, 0, 0]).weight, set(&[0, 4, 0, 0, 0]).align), (700, TextAlign::End), "a header cell takes a side from around it");
    assert_eq!(set(&[1, 0, 0, 0]).align, TextAlign::Center, "but the start is no side");

    site.theme.line_height = Some(1.5);
    let placed = layout_page(&site, 0, 1000.0, &FixedMeasure).expect("lays out");
    assert_eq!(at(&placed, &[1, 0, 0, 0]).words.line, 1.5, "the page's own line height, where nothing else says");
}

#[test]
fn a_line_with_values_in_it_stands_where_its_text_does() {
    use webcraft_model::{Style, TextAlign};
    let hole = Element::new(Tag::Hole { name: "phone".into(), needed: false, when: None }, "Phone").with_text("0123456789");
    let x = |align: Option<TextAlign>| {
        let line = Element::new(Tag::P, "Line").with_text("01234").with_children(vec![hole.clone()]);
        let line = Element { style: Style { align, ..Default::default() }, ..line };
        at(&layout_page(&one_page(vec![line]), 0, 400.0, &FixedMeasure).expect("lays out"), &[0, 0]).x
    };
    // Fifteen characters of 8 pixels are 120, so 280 are left.
    assert_eq!((x(None), x(Some(TextAlign::Center)), x(Some(TextAlign::End))), (40.0, 180.0, 320.0));
}
