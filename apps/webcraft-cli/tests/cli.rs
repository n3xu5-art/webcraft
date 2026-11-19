//! Runs the built `webcraft` binary on a saved slice site and checks its output against the
//! golden files of `webcraft-export`, and checks the error line for a missing input file.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use webcraft_model::file::to_json;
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
    };
    Site {
        name: "Slice".into(),
        lang: "en".into(),
        pages: vec![home, about],
        breakpoints: vec![Breakpoint { id: "wide".into(), min_width: 768.0 }],
        tokens: Vec::new(),
        theme: webcraft_model::Theme::default(),
    }
}

fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../crates/export/tests/golden")
}

/// A folder under the system temp directory named with this process id and the test name. It is
/// created fresh, so it must not exist yet; nothing else is deleted.
fn fresh_folder(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("webcraft-cli-test-{}-{test}", std::process::id()));
    std::fs::create_dir(&dir).unwrap_or_else(|e| panic!("could not create {}: {e}", dir.display()));
    dir
}

fn run_webcraft(input: &Path, out: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_webcraft")).arg("export").arg(input).arg(out).output().expect("runs the webcraft binary")
}

#[test]
fn export_writes_the_golden_files() {
    let folder = fresh_folder("golden");
    let input = folder.join("slice.webcraft");
    let text = to_json(&site()).expect("the slice site saves");
    std::fs::write(&input, text).expect("writes the site file");
    let out = folder.join("out");

    let run = run_webcraft(&input, &out);
    assert!(run.status.success(), "stderr: {}", String::from_utf8_lossy(&run.stderr));
    assert_eq!(String::from_utf8_lossy(&run.stdout), "index.html\nabout.html\nstyle.css\n");
    assert!(run.stderr.is_empty(), "stderr: {}", String::from_utf8_lossy(&run.stderr));

    for name in ["index.html", "about.html", "style.css"] {
        let got = std::fs::read_to_string(out.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        let want = std::fs::read_to_string(golden_dir().join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(got, want, "{name} differs from its golden file");
    }
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}

#[test]
fn missing_input_exits_one_with_one_line_on_stderr() {
    let folder = fresh_folder("missing");
    let input = folder.join("missing.webcraft");
    let out = folder.join("out");

    let run = run_webcraft(&input, &out);
    assert_eq!(run.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_eq!(stderr.lines().count(), 1, "stderr: {stderr}");
    assert!(stderr.starts_with("webcraft: "), "stderr: {stderr}");
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}

#[test]
fn a_page_without_main_exports_with_a_warning() {
    let folder = fresh_folder("warning");
    let input = folder.join("lonely.webcraft");
    let lonely = Site {
        name: "Lonely".into(),
        lang: "en".into(),
        pages: vec![Page { slug: "lonely".into(), title: "Lonely".into(), body: vec![Element::new(Tag::Heading(1), "").with_text("Alone")] }],
        breakpoints: vec![],
        tokens: Vec::new(),
        theme: webcraft_model::Theme::default(),
    };
    std::fs::write(&input, to_json(&lonely).expect("the site saves")).expect("writes the site file");
    let out = folder.join("out");

    let run = run_webcraft(&input, &out);
    assert!(run.status.success(), "stderr: {}", String::from_utf8_lossy(&run.stderr));
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(stderr.contains("warning: "), "stderr: {stderr}");
    assert!(stderr.contains("\"lonely\""), "stderr: {stderr}");
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}
