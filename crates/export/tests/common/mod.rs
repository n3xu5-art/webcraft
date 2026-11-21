//! What the target tests share: the sites they build, and the helpers that run real tools.
#![allow(dead_code)]

use std::path::{Path, PathBuf};

use webcraft_export::OutFile;
use webcraft_export::targets::Target;
use webcraft_model::{Alt, Element, Href, Page, Site, Tag};

#[path = "../../../ui/tests/common/slice.rs"]
pub mod slice;

pub fn paths(files: &[OutFile]) -> Vec<&str> {
    files.iter().map(|f| f.path.as_str()).collect()
}

pub fn page(slug: &str, title: &str, body: Vec<Element>) -> Page {
    Page { slug: slug.into(), title: title.into(), body }
}

pub fn banner(tag: Tag, name: &str, text: &str) -> Element {
    Element::new(tag, name).with_children(vec![Element::new(Tag::P, "").with_text(text)])
}

pub fn site(pages: Vec<Page>) -> Site {
    Site { pages, ..slice::slice_site() }
}

pub fn hostile_site() -> Site {
    let nasty = "{{ a }} {% b %} {# c #} { } & < > \"";
    let body = |text: &str| {
        vec![
            banner(Tag::Header, "Top", nasty),
            Element::new(Tag::Main, "").with_children(vec![
                Element::new(Tag::P, "").with_text(nasty),
                Element::new(Tag::A { href: Href::Url("https://example.com/?a={{b}}&c={%d%}#{#e#}{f}".into()) }, "").with_text(text),
                Element::new(Tag::Img { src: "{{x}}.png".into(), alt: Alt::Text(nasty.into()) }, ""),
            ]),
            banner(Tag::Footer, "", nasty),
        ]
    };
    site(vec![page("index", nasty, body("one {{")), page("two", "Two", body("two {%"))])
}

/// Whether `tool` runs. A test that needs it says so and passes when it doesn't. `--version` or, as
/// Hugo has it (it has no `--version` flag), `version`.
pub fn have(tool: &str) -> bool {
    ["--version", "version"].iter().any(|arg| {
        std::process::Command::new(tool)
            .arg(arg)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    })
}

pub fn wanted() -> bool {
    std::env::var_os("WEBCRAFT_BUILD_TARGETS").is_some()
}

pub fn run(dir: &Path, program: &str, args: &[&str]) {
    let status = std::process::Command::new(program).args(args).current_dir(dir).status().unwrap_or_else(|e| panic!("{program}: {e}"));
    assert!(status.success(), "{program} {args:?} failed in {}", dir.display());
}

/// Whitespace between tags dropped, runs of it folded, the references the escapes write decoded, and
/// the doctype in one case: what two builds of one page may differ in without showing differently.
pub fn normalise(html: &str) -> String {
    // `&#34;` is how Hugo writes `"`; it is the same character as `&quot;`.
    let decoded = html.replace("&#123;", "{").replace("&#125;", "}").replace("&#34;", "&quot;");
    let folded = decoded.split_whitespace().collect::<Vec<_>>().join(" ");
    folded.replace("> <", "><").replace("> ", ">").replace(" <", "<").replace("<!DOCTYPE", "<!doctype")
}

pub fn build_sites() -> [Site; 2] {
    [slice::slice_site(), hostile_site()]
}

pub fn golden_dir(target: Target) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden").join(target.id())
}

/// Every file under `dir`, by path relative to it with `/`.
pub fn files_under(dir: &Path) -> Vec<String> {
    fn walk(dir: &Path, prefix: &str, found: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = if prefix.is_empty() { name } else { format!("{prefix}/{name}") };
            if entry.path().is_dir() {
                walk(&entry.path(), &path, found);
            } else {
                found.push(path);
            }
        }
    }
    let mut found = Vec::new();
    walk(dir, "", &mut found);
    found.sort();
    found
}

/// A site made to find where Tailwind's styles and the plain ones disagree: colours with dark values
/// (one named `lg`, which Tailwind also uses for a text size), a breakpoint called `hover` (a Tailwind
/// variant), every layout and size form, the elements preflight restyles (headings, lists, links,
/// images, tables, buttons) and padding of every shape. The test site and the hostile site have no
/// colours of their own, so this is the one that runs dark mode.
pub fn themed_site() -> Site {
    use webcraft_model::{Align, Breakpoint, Colour, Direction, Grid, Layout, Length, Overrides, Paint, Scope, Stack, Style, Theme, Token, Track};
    let stack = |direction, gap, wrap, padding: [f64; 4], main, cross| Layout::Stack(Stack { direction, gap, wrap, padding, main, cross });
    let token = |id: &str, light: (u8, u8, u8), dark: Option<(u8, u8, u8)>| Token {
        id: id.into(),
        name: id.into(),
        light: Colour::rgb(light.0, light.1, light.2),
        dark: dark.map(|d| Colour::rgb(d.0, d.1, d.2)),
    };
    let tokens = vec![
        token("page", (255, 255, 255), Some((0x12, 0x12, 0x12))),
        token("text", (0x1a, 0x1a, 0x1a), Some((0xe8, 0xe8, 0xe8))),
        token("brand", (0x1d, 0x2a, 0x3a), Some((0xc8, 0xd8, 0xe8))),
        token("lg", (0x88, 0x11, 0x11), Some((0xff, 0xaa, 0xaa))),
    ];
    let sized = |mut el: Element, width| {
        el.width = width;
        el
    };
    let token_paint = |id: &str| Some(Paint::Token(id.into()));
    let mut banner = Element::new(Tag::Header, "Top banner")
        .with_layout(stack(Direction::Row, 13.0, true, [1.0, 2.0, 3.0, 4.0], Align::SpaceBetween, Align::Center))
        .with_children(vec![
            Element::new(Tag::Heading(1), "").with_text("Themed"),
            Element::new(Tag::Nav, "").with_children(vec![
                Element::new(Tag::A { href: Href::Page("two".into()) }, "").with_text("Two"),
                Element::new(Tag::A { href: Href::Url("https://example.com/".into()) }, "").with_text("Out"),
            ]),
        ]);
    banner.style = Style { background: token_paint("brand"), color: token_paint("page"), font_size: None };
    banner.at.insert(
        "wide".into(),
        Overrides { layout: Some(stack(Direction::Column, 0.0, false, [0.0, 16.0, 0.0, 16.0], Align::Start, Align::End)), width: None },
    );
    let mut accent = Element::new(Tag::Section, "Accent")
        .with_layout(stack(Direction::Column, 8.0, false, [16.0; 4], Align::Center, Align::Center))
        .with_children(vec![
            Element::new(Tag::Heading(2), "").with_text("Accent colour"),
            Element::new(Tag::P, "").with_text("Text on the colour named lg."),
            Element::new(Tag::Button, "").with_text("A button"),
        ]);
    accent.style = Style { background: token_paint("lg"), color: token_paint("page"), font_size: Some(18.0) };
    accent.width = Length::Max(480.0);
    accent.at.insert("hover".into(), Overrides { layout: None, width: Some(Length::Fill) });
    let grid = Element::new(Tag::Div, "Grid")
        .with_layout(Layout::Grid(Grid { columns: vec![Track::Px(200.0), Track::Fr(2.0), Track::Auto], gap: 12.0, padding: [4.0, 8.0, 4.0, 8.0] }))
        .with_children(vec![
            Element::new(Tag::P, "").with_text("one"),
            Element::new(Tag::P, "").with_text("two"),
            Element::new(Tag::P, "").with_text("three"),
        ]);
    let mut row =
        Element::new(Tag::Div, "Row").with_layout(stack(Direction::Row, 16.0, false, [0.0; 4], Align::Start, Align::Stretch)).with_children(vec![
            sized(Element::new(Tag::Div, "Grows"), Length::Fill).with_children(vec![Element::new(Tag::P, "").with_text("grows")]),
            sized(Element::new(Tag::Div, "Fixed"), Length::Px(120.5)).with_children(vec![Element::new(Tag::P, "").with_text("fixed")]),
            sized(Element::new(Tag::Div, "Capped"), Length::Max(200.0)).with_children(vec![Element::new(Tag::P, "").with_text("capped")]),
        ]);
    row.height = Length::Px(90.0);
    let list = Element::new(Tag::Ul, "Things")
        .with_children(vec![Element::new(Tag::Li, "").with_text("first"), Element::new(Tag::Li, "").with_text("second")]);
    let ordered =
        Element::new(Tag::Ol, "Steps").with_children(vec![Element::new(Tag::Li, "").with_text("one"), Element::new(Tag::Li, "").with_text("two")]);
    let table = Element::new(Tag::Table, "Facts").with_children(vec![
        Element::new(Tag::Thead, "").with_children(vec![Element::new(Tag::Tr, "").with_children(vec![
            Element::new(Tag::Th { scope: Scope::Col }, "").with_text("Name"),
            Element::new(Tag::Th { scope: Scope::Col }, "").with_text("Value"),
        ])]),
        Element::new(Tag::Tbody, "").with_children(vec![
            Element::new(Tag::Tr, "").with_children(vec![Element::new(Tag::Td, "").with_text("a"), Element::new(Tag::Td, "").with_text("b")]),
        ]),
    ]);
    let figure = Element::new(Tag::Figure, "Figure").with_children(vec![
        Element::new(Tag::Img { src: "x.png".into(), alt: Alt::Text("An image".into()) }, ""),
        Element::new(Tag::Figcaption, "").with_text("Caption"),
    ]);
    let quote = Element::new(Tag::Blockquote, "Quote").with_text("Said.");
    let main = Element::new(Tag::Main, "")
        .with_layout(stack(Direction::Column, 24.0, false, [0.0, 16.0, 0.0, 16.0], Align::Start, Align::Stretch))
        .with_children(vec![accent, grid, row, list, ordered, table, figure, quote]);
    let page = |slug: &str, title: &str, body: Vec<Element>| Page { slug: slug.into(), title: title.into(), body };
    let two = Element::new(Tag::Main, "")
        .with_children(vec![Element::new(Tag::Heading(1), "").with_text("Two"), Element::new(Tag::P, "").with_text("Second page.")]);
    Site {
        name: "Themed".into(),
        lang: "en".into(),
        pages: vec![page("index", "Themed", vec![banner.clone(), main]), page("two", "Two", vec![banner, two])],
        breakpoints: vec![
            Breakpoint { id: "wide".into(), min_width: 768.0 },
            Breakpoint { id: "hover".into(), min_width: 1024.0 },
            Breakpoint { id: "huge".into(), min_width: 1280.0 },
        ],
        tokens,
        theme: Theme { page: Paint::Token("page".into()), text: Paint::Token("text".into()) },
    }
}
