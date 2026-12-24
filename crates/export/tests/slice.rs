//! The first vertical slice: a small two-page site in auto layout, exported to HTML and CSS and
//! compared with the files under `tests/golden/`. To update them after a deliberate change, run
//! `WEBCRAFT_BLESS=1 cargo test -p webcraft-export` and read the diff before committing.

use std::collections::BTreeMap;
use std::path::PathBuf;

use webcraft_export::{ExportError, export, write_to};
use webcraft_model::{
    Align, Alt, Breakpoint, Direction, Element, Grid, Href, Layout, Length, Overrides, Page, Rect, Scope, Site, Stack, Style, Tag, Track,
};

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

fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

#[test]
fn slice_matches_golden_files() {
    let files = export(&site()).expect("exports");
    let dir = golden_dir();
    if std::env::var_os("WEBCRAFT_BLESS").is_some() {
        write_to(&site(), &dir).expect("writes golden files");
        return;
    }
    for f in &files {
        let want = std::fs::read_to_string(dir.join(&f.path)).unwrap_or_else(|e| panic!("{}: {e}", f.path));
        assert_eq!(f.contents, want, "{} differs from its golden file", f.path);
    }
    assert_eq!(files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["index.html", "about.html", "style.css"]);
}

#[test]
fn output_is_semantic_and_reflows() {
    let files = export(&site()).expect("exports");
    let all: String = files.iter().map(|f| f.contents.as_str()).collect();
    for tag in ["<header", "<nav>", "<main", "<h1", "<article", "<footer>", "<ul", "<li>", "<a href=\"about.html\">"] {
        assert!(all.contains(tag), "missing {tag}");
    }
    assert!(all.contains("alt=\"A page being drawn on a canvas\""));
    assert!(all.contains("<img src=\"rule.png\" alt=\"\">"), "decorative images get an empty alt");
    assert!(!all.contains("position"), "nothing is positioned absolutely");
    assert!(!all.contains("<div"), "no wrapper the designer didn't draw");
    assert!(all.contains("HTML &amp; CSS"), "text is escaped");
    assert!(all.contains("@media (min-width: 768px)"));
    assert!(all.contains("a {\n  color: inherit;\n}"), "links follow their container's text colour");
}

#[test]
fn elements_without_rules_get_no_class() {
    let files = export(&site()).expect("exports");
    let about = &files[1].contents;
    assert!(about.contains("<main>\n"), "{about}");
    assert!(about.contains("<h1>About</h1>"), "{about}");
}

#[test]
fn breakpoints_write_only_what_changes() {
    let css = export(&site()).expect("exports").pop().expect("stylesheet").contents;
    let media = css.split("@media").nth(1).expect("a media block");
    assert!(media.contains("grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);"));
    assert!(!media.contains("display: grid"), "unchanged values are not repeated:\n{media}");
    assert!(media.contains("flex-direction: row;"), "a column that becomes a row says so:\n{media}");
}

#[test]
fn refuses_links_to_missing_pages() {
    let mut s = site();
    s.pages.truncate(1);
    assert_eq!(export(&s), Err(ExportError::MissingPage { from: "index".into(), to: "about".into() }));
}

#[test]
fn refuses_script_links_and_bad_slugs() {
    let mut s = site();
    s.pages[1].body.push(Element::new(Tag::A { href: Href::Url(" JavaScript:alert(1)".into()) }, "x"));
    assert!(matches!(export(&s), Err(ExportError::UnsafeHref(_))));
    let mut s = site();
    s.pages[1].slug = "../etc".into();
    assert!(matches!(export(&s), Err(ExportError::BadSlug(_))));
}

#[test]
fn refuses_a_second_main_and_bad_numbers() {
    let mut s = site();
    s.pages[1].body.push(Element::new(Tag::Main, ""));
    // The content rules (one main per page) refuse it before the writer's own check is reached.
    assert!(matches!(export(&s), Err(ExportError::Content(e)) if e.page == "about" && e.why.contains("one main content")));
    let mut s = site();
    s.pages[1].body[1].width = Length::Px(f64::NAN);
    assert!(matches!(export(&s), Err(ExportError::BadNumber(_))));
}

#[test]
fn refuses_a_drawing_naming_the_first_element_that_is_not_laid_out() {
    let mut s = site();
    let mut dot = Element::new(Tag::Div, "Dot");
    dot.drawn = Some(Rect { x: 0.0, y: 0.0, w: 10.0, h: 10.0 });
    s.pages[0].body.push(Element::new(Tag::Section, "Hero").with_layout(Layout::Free).with_children(vec![dot]));
    s.pages[1].body.push(Element::new(Tag::Section, "Later").with_layout(Layout::Free));
    let err = export(&s).unwrap_err();
    assert_eq!(err, ExportError::NotLaidOut { page: "index".into(), element: "Hero".into() });
    assert_eq!(err.to_string(), "\"Hero\" on page \"index\" is drawn but not laid out yet; use Lay out on it first");
    // A drawn rectangle on its own is refused too, and a drawing at a breakpoint.
    let mut s = site();
    s.pages[0].body[0].drawn = Some(Rect { x: 0.0, y: 0.0, w: 10.0, h: 10.0 });
    assert!(matches!(export(&s), Err(ExportError::NotLaidOut { .. })));
    // An element with no name is named by its tag, never "".
    let mut s = site();
    s.pages[0].body.push(Element::new(Tag::Section, "").with_layout(Layout::Free));
    assert_eq!(export(&s).unwrap_err(), ExportError::NotLaidOut { page: "index".into(), element: "section".into() });
}

#[test]
fn refuses_overrides_for_unknown_breakpoints() {
    let mut s = site();
    s.pages[1].body[1].at = BTreeMap::from([("huge".to_owned(), Overrides::default())]);
    assert_eq!(export(&s), Err(ExportError::BadBreakpoint("huge".into())));
}

#[test]
fn deep_trees_are_refused_not_recursed() {
    let mut el = Element::new(Tag::Div, "");
    for _ in 0..300 {
        el = Element::new(Tag::Div, "").with_children(vec![el]);
    }
    let mut s = site();
    s.pages[1].body = vec![el];
    assert!(matches!(export(&s), Err(ExportError::TooDeep(_))));
}

#[test]
fn figures_and_tables_export_as_written() {
    let figure = Element::new(Tag::Figure, "Photo").with_children(vec![
        Element::new(Tag::Img { src: "tea.png".into(), alt: Alt::Text("A cup of tea".into()) }, "Tea"),
        Element::new(Tag::Figcaption, "").with_text("Tea, served hot"),
    ]);
    let cell = |tag: Tag, text: &str| Element::new(tag, "").with_text(text);
    let col_head = |text: &str| cell(Tag::Th { scope: Scope::Col }, text);
    let row_head = |text: &str| cell(Tag::Th { scope: Scope::Row }, text);
    let table = Element::new(Tag::Table, "Prices").with_children(vec![
        Element::new(Tag::Caption, "").with_text("Prices"),
        Element::new(Tag::Thead, "").with_children(vec![Element::new(Tag::Tr, "").with_children(vec![col_head("Drink"), col_head("Price")])]),
        Element::new(Tag::Tbody, "").with_children(vec![
            Element::new(Tag::Tr, "").with_children(vec![row_head("Tea"), cell(Tag::Td, "2.50")]),
            Element::new(Tag::Tr, "").with_children(vec![row_head("Coffee"), cell(Tag::Td, "3.00")]),
        ]),
    ]);
    let page = Page {
        slug: "index".into(),
        title: "Menu".into(),
        body: vec![figure, table],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
    let site = Site {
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
        name: "Menu".into(),
        lang: "en".into(),
        pages: vec![page],
        breakpoints: vec![],
        tokens: Vec::new(),
        theme: webcraft_model::Theme::default(),
    };
    let html = export(&site).expect("exports").remove(0).contents;

    let want_figure = "<figure>\n  <img src=\"tea.png\" alt=\"A cup of tea\">\n  <figcaption>Tea, served hot</figcaption>\n</figure>\n";
    assert!(html.contains(want_figure), "{html}");
    let want_table = r#"<table>
  <caption>Prices</caption>
  <thead>
    <tr>
      <th scope="col">Drink</th>
      <th scope="col">Price</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <th scope="row">Tea</th>
      <td>2.50</td>
    </tr>
    <tr>
      <th scope="row">Coffee</th>
      <td>3.00</td>
    </tr>
  </tbody>
</table>
"#;
    assert!(html.contains(want_table), "{html}");
}

#[test]
fn the_test_site_obeys_the_content_rules() {
    // WC-10a: the golden files didn't change because the site already follows the rules.
    assert_eq!(webcraft_model::content_ok(&site()), Ok(()));
}
