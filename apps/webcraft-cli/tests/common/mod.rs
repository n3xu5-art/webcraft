//! Shared by the command line's tests: the saved slice site, the golden files, scratch folders under
//! `target/`, and running the built `webcraft-cli`.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use webcraft_model::{Align, Alt, Breakpoint, Direction, Element, Grid, Href, Layout, Length, Overrides, Page, Site, Stack, Style, Tag, Track};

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

pub fn site() -> Site {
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

pub fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../crates/export/tests/golden")
}

/// A folder under `target/tmp` named with this process id and the test name, created fresh. A folder of that exact name left by
/// an earlier run (CI restores `target/` from a cache, and a new runner can reuse a process id) is this test's own and is removed
/// first; nothing else is deleted.
pub fn fresh_folder(test: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("webcraft-cli-test-{}-{test}", std::process::id()));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).unwrap_or_else(|e| panic!("could not clear the leftover {}: {e}", dir.display()));
    }
    std::fs::create_dir(&dir).unwrap_or_else(|e| panic!("could not create {}: {e}", dir.display()));
    dir
}

pub fn run(args: &[&std::ffi::OsStr]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_webcraft-cli")).args(args).output().expect("runs the webcraft-cli binary")
}

pub fn run_webcraft(input: &Path, out: &Path) -> Output {
    run(&["export".as_ref(), input.as_ref(), out.as_ref()])
}
