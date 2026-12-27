//! Tailwind's utility classes instead of WebCraft's (`--styles tailwind`, WC-12d): the one table both ways,
//! the pass over the IR, the files each target gains, golden folders for the test site, and builds
//! with Tailwind's own tools that compare what a browser computes for the plain export and for the
//! utility classes (ignored unless `WEBCRAFT_BUILD_TARGETS=1`; they need `node`, `npm` and a Chromium
//! at `/usr/bin/chromium`, and install `tailwindcss` and `puppeteer-core` into folders of their own).
//!
//! To update the golden folders after a deliberate change, run `WEBCRAFT_BLESS=1 cargo test -p
//! webcraft-export --test tailwind` and read every file before committing.

use std::path::{Path, PathBuf};

use proptest::prelude::*;
use proptest::sample::select;
use webcraft_export::ir::ClassRules;
use webcraft_export::tailwind::{self, Styles, declarations, fold, restyle, split_variant, utilities, variant_width};
use webcraft_export::targets::{Target, export_styled};
use webcraft_export::{OutFile, export, site_ir, write_styled_to};
use webcraft_model::{Align, Breakpoint, Case, Direction, Element, Grid, Layout, Length, Overrides, Paint, Site, Stack, Style, Tag, Track};

mod common;
use common::{build_sites, files_under, have, hostile_site, paths, run, slice, themed_site, wanted};

/// A site that sets type: two fonts (one with an id Tailwind also reads as a weight, one with a face of its own folder), a
/// theme body font and line height, and every text property in each of its forms: weights by name and 650, line heights,
/// letter spacings and each case. No negative letter spacing: the plain export refuses one (`style::number`).
fn type_site() -> Site {
    use webcraft_model::{Colour, FontFile, Theme};
    let font = |id: &str, families: &[&str], generic, files| webcraft_model::Font {
        id: id.into(),
        name: id.into(),
        families: families.iter().map(|f| (*f).to_owned()).collect(),
        generic,
        files,
    };
    let face = FontFile { family: "Barlow Condensed".into(), src: "fonts/BarlowCondensed-700.woff2".into(), weight: 700, italic: false };
    let styled = |tag, text: &str, f: &dyn Fn(&mut Style)| {
        let mut el = Element::new(tag, "").with_text(text);
        f(&mut el.style);
        el
    };
    let body = vec![
        styled(Tag::Heading(1), "Head", &|s| {
            s.font = Some("head".into());
            s.weight = Some(650);
            s.case = Some(Case::Upper);
            s.letter_spacing = Some(0.08);
            s.line_height = Some(1.05);
        }),
        styled(Tag::P, "Bold family", &|s| {
            s.font = Some("bold".into());
            s.weight = Some(300);
            s.line_height = Some(1.6);
            s.case = Some(Case::Capitalize);
        }),
        styled(Tag::P, "Lower", &|s| {
            s.weight = Some(900);
            s.case = Some(Case::Lower);
            s.letter_spacing = Some(0.02);
        }),
        styled(Tag::Heading(3), "As written", &|s| {
            s.weight = Some(400);
            s.case = Some(Case::AsWritten);
            s.letter_spacing = Some(0.0);
        }),
        styled(Tag::P, "Thin", &|s| s.weight = Some(100)),
        styled(Tag::P, "Medium", &|s| s.weight = Some(500)),
        styled(Tag::P, "Extra", &|s| {
            s.weight = Some(800);
            s.line_height = Some(1.0);
        }),
        styled(Tag::P, "Mono", &|s| s.font = Some("mono".into())),
    ];
    let mut site = common::site(vec![common::page("index", "Home", body)]);
    site.fonts = vec![
        font("head", &["Barlow Condensed", "Arial Narrow"], webcraft_model::Generic::SansSerif, vec![face]),
        font("bold", &["Georgia"], webcraft_model::Generic::Serif, Vec::new()),
        font("mono", &["IBM Plex Mono"], webcraft_model::Generic::UiMonospace, Vec::new()),
        font("body", &["Barlow"], webcraft_model::Generic::SystemUi, Vec::new()),
    ];
    site.theme = Theme { font: Some("body".into()), line_height: Some(1.4), ..Theme::default() };
    let _ = Colour::WHITE;
    site
}

fn golden_folder(target: Target) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/tailwind").join(target.id())
}

fn contents<'a>(files: &'a [OutFile], path: &str) -> &'a str {
    files.iter().find(|f| f.path == path).map_or_else(|| panic!("no file {path} in {:?}", paths(files)), |f| f.contents.as_str())
}

fn tailwind_files(site: &Site, target: Target) -> Vec<OutFile> {
    let (files, unmapped) = export_styled(site, target, Styles::Tailwind).expect("exports");
    assert_eq!(unmapped, Vec::new(), "the table has a utility for everything export writes");
    files
}

// ---- golden folders ----

#[test]
fn each_target_matches_its_tailwind_golden_folder() {
    let bless = std::env::var_os("WEBCRAFT_BLESS").is_some();
    for target in Target::ALL {
        let dir = golden_folder(target);
        if bless {
            write_styled_to(&slice::slice_site(), &dir, target, Styles::Tailwind).expect("writes the golden files");
            continue;
        }
        let files = tailwind_files(&slice::slice_site(), target);
        for f in &files {
            let want = std::fs::read_to_string(dir.join(&f.path)).unwrap_or_else(|e| panic!("{}/{}: {e}", target.id(), f.path));
            assert_eq!(f.contents, want, "tailwind/{}/{} differs from its golden file", target.id(), f.path);
        }
        let mut written: Vec<String> = files.iter().map(|f| f.path.clone()).collect();
        written.sort();
        assert_eq!(written, files_under(&dir), "{} writes the files its golden folder holds", target.id());
    }
}

// ---- the table ----

/// Declarations as export writes them, and the classes the table gives them (Tailwind 4, built to
/// check each class is the CSS it is here).
const ROWS: &[(&str, &str, &[&str])] = &[
    ("display", "flex", &["flex"]),
    ("display", "grid", &["grid"]),
    ("display", "revert", &["[display:revert]"]),
    ("flex-direction", "column", &["flex-col"]),
    ("flex-direction", "row", &["flex-row"]),
    ("flex-wrap", "wrap", &["flex-wrap"]),
    ("flex-wrap", "nowrap", &["flex-nowrap"]),
    ("justify-content", "space-between", &["justify-between"]),
    ("justify-content", "flex-start", &["justify-start"]),
    ("justify-content", "flex-end", &["justify-end"]),
    ("justify-content", "center", &["justify-center"]),
    ("justify-content", "normal", &["justify-normal"]),
    ("align-items", "center", &["items-center"]),
    ("align-items", "flex-start", &["items-start"]),
    ("align-items", "flex-end", &["items-end"]),
    ("align-items", "normal", &["[align-items:normal]"]),
    ("gap", "16px", &["gap-4"]),
    ("gap", "8px", &["gap-2"]),
    ("gap", "13px", &["gap-[13px]"]),
    ("gap", "8.5px", &["gap-[8.5px]"]),
    ("gap", "normal", &["gap-[normal]"]),
    ("padding", "0", &["p-0"]),
    ("padding", "16px", &["p-4"]),
    ("padding", "13px", &["p-[13px]"]),
    ("padding", "0 16px", &["py-0", "px-4"]),
    ("padding", "8px 12.5px", &["py-2", "px-[12.5px]"]),
    ("padding", "1px 2px 3px 4px", &["pt-[1px]", "pr-[2px]", "pb-[3px]", "pl-1"]),
    ("padding", "4px 8px 0 12px", &["pt-1", "pr-2", "pb-0", "pl-3"]),
    ("grid-template-columns", "none", &["grid-cols-none"]),
    ("grid-template-columns", "minmax(0, 1fr)", &["grid-cols-1"]),
    ("grid-template-columns", "minmax(0, 1fr) minmax(0, 1fr)", &["grid-cols-2"]),
    ("grid-template-columns", "200px minmax(0, 1fr)", &["grid-cols-[200px_minmax(0,1fr)]"]),
    ("grid-template-columns", "minmax(0, 2fr) minmax(0, 1fr)", &["grid-cols-[minmax(0,2fr)_minmax(0,1fr)]"]),
    ("grid-template-columns", "auto 100px", &["grid-cols-[auto_100px]"]),
    ("width", "100%", &["w-full"]),
    ("width", "auto", &["w-auto"]),
    ("width", "300px", &["w-[300px]"]),
    ("width", "120.5px", &["w-[120.5px]"]),
    ("max-width", "640px", &["max-w-[640px]"]),
    ("max-width", "none", &["max-w-none"]),
    ("height", "100%", &["h-full"]),
    ("height", "auto", &["h-auto"]),
    ("height", "90px", &["h-[90px]"]),
    ("max-height", "none", &["max-h-none"]),
    ("max-height", "200px", &["max-h-[200px]"]),
    ("flex", "1 1 0", &["flex-[1_1_0]"]),
    ("flex", "0 1 100px", &["flex-[0_1_100px]"]),
    ("flex", "0 1 auto", &["flex-initial"]),
    ("background-color", "#1d2a3a", &["bg-[#1d2a3a]"]),
    ("background-color", "#1d2a3a80", &["bg-[#1d2a3a80]"]),
    ("background-color", "var(--brand)", &["bg-brand"]),
    ("color", "#ffffff", &["text-[#ffffff]"]),
    ("color", "var(--brand)", &["text-brand"]),
    ("color", "var(--lg)", &["text-(color:--color-lg)"]),
    ("background-color", "var(--center)", &["bg-(color:--color-center)"]),
    ("font-size", "1.5rem", &["text-[1.5rem]"]),
    ("font-size", "2.5rem", &["text-[2.5rem]"]),
    ("font-family", "var(--head)", &["font-head"]),
    ("font-family", "var(--body-text)", &["font-body-text"]),
    // An id Tailwind also reads as a weight, a number or another `font-*` utility only means a family this way.
    ("font-family", "var(--bold)", &["font-(family-name:--font-bold)"]),
    ("font-family", "var(--thin)", &["font-(family-name:--font-thin)"]),
    ("font-family", "var(--extralight)", &["font-(family-name:--font-extralight)"]),
    ("font-family", "var(--light)", &["font-(family-name:--font-light)"]),
    ("font-family", "var(--normal)", &["font-(family-name:--font-normal)"]),
    ("font-family", "var(--medium)", &["font-(family-name:--font-medium)"]),
    ("font-family", "var(--semibold)", &["font-(family-name:--font-semibold)"]),
    ("font-family", "var(--extrabold)", &["font-(family-name:--font-extrabold)"]),
    ("font-family", "var(--black)", &["font-(family-name:--font-black)"]),
    ("font-family", "var(--7seg)", &["font-(family-name:--font-7seg)"]),
    ("font-family", "var(--stretch-wide)", &["font-(family-name:--font-stretch-wide)"]),
    // Tailwind's own `sans`, `serif` and `mono` are families, so a site font with one of those ids replaces them.
    ("font-family", "var(--mono)", &["font-mono"]),
    ("font-weight", "100", &["font-thin"]),
    ("font-weight", "200", &["font-extralight"]),
    ("font-weight", "300", &["font-light"]),
    ("font-weight", "400", &["font-normal"]),
    ("font-weight", "500", &["font-medium"]),
    ("font-weight", "600", &["font-semibold"]),
    ("font-weight", "700", &["font-bold"]),
    ("font-weight", "800", &["font-extrabold"]),
    ("font-weight", "900", &["font-black"]),
    ("font-weight", "650", &["font-[650]"]),
    ("font-weight", "1", &["font-[1]"]),
    ("font-weight", "1000", &["font-[1000]"]),
    ("line-height", "1.6", &["leading-[1.6]"]),
    ("line-height", "1", &["leading-[1]"]),
    ("line-height", "0.5", &["leading-[0.5]"]),
    ("line-height", "10", &["leading-[10]"]),
    ("letter-spacing", "0.12em", &["tracking-[0.12em]"]),
    ("letter-spacing", "-0.02em", &["tracking-[-0.02em]"]),
    ("letter-spacing", "0em", &["tracking-[0em]"]),
    ("text-transform", "uppercase", &["uppercase"]),
    ("text-transform", "lowercase", &["lowercase"]),
    ("text-transform", "capitalize", &["capitalize"]),
    ("text-transform", "none", &["normal-case"]),
    ("text-align", "start", &["text-start"]),
    ("text-align", "center", &["text-center"]),
    ("text-align", "end", &["text-end"]),
];

fn is_token(id: &str) -> bool {
    ["brand", "lg", "center", "page"].contains(&id)
}

fn is_font(id: &str) -> bool {
    [
        "head",
        "body-text",
        "bold",
        "thin",
        "extralight",
        "light",
        "normal",
        "medium",
        "semibold",
        "extrabold",
        "black",
        "7seg",
        "stretch-wide",
        "mono",
        "plex",
    ]
    .contains(&id)
}

#[test]
fn the_table_gives_each_declaration_the_classes_it_means() {
    for (property, value, classes) in ROWS {
        assert_eq!(utilities(property, value), Some(classes.iter().map(|c| (*c).to_owned()).collect()), "{property}: {value}");
    }
}

#[test]
fn what_is_not_in_the_table_has_no_utility() {
    for (property, value) in [
        ("margin", "4px"),
        ("gap", "1em"),
        ("width", "50%"),
        ("font-size", "24px"),
        ("font-family", "\"Barlow\", sans-serif"),
        ("font-family", "var(--Head)"),
        ("font-weight", "bold"),
        ("font-weight", "0"),
        ("font-weight", "1001"),
        ("font-weight", "0700"),
        ("line-height", "24px"),
        ("line-height", "150%"),
        ("line-height", "normal"),
        ("line-height", "-1"),
        ("letter-spacing", "2px"),
        ("letter-spacing", "normal"),
        ("letter-spacing", "--1em"),
        ("text-transform", "full-width"),
        ("text-align", "justify"),
        ("color", "red"),
        ("flex", "1"),
        ("justify-content", "space-around"),
        ("padding", "1em"),
        ("grid-template-columns", ""),
        ("grid-template-columns", "repeat(2, 1fr)"),
    ] {
        // Whatever the value, no row means no class: the importer and the exporter never guess.
        let found = utilities(property, value);
        assert!(found.is_none(), "{property}: {value} gave {found:?}");
    }
    // A named font size also sets the line height, so it is never what a font size is written as.
    assert!(!utilities("font-size", "1.5rem").is_some_and(|c| c.iter().any(|c| c == "text-2xl")));
}

#[test]
fn flex_one_is_not_flex_one_one_zero() {
    // `flex-1` is `flex: 1 1 0%`, which differs from `1 1 0` when the container's size isn't known: the
    // table never writes it and never reads it as `1 1 0`.
    assert_eq!(utilities("flex", "1 1 0"), Some(vec!["flex-[1_1_0]".to_owned()]));
    assert_eq!(declarations("flex-1", &is_token, &is_font), None);
    assert_eq!(declarations("flex-[1_1_0]", &is_token, &is_font), Some(vec![("flex".to_owned(), "1 1 0".to_owned())]));
}

#[test]
fn utilities_read_back_as_the_declarations_they_mean() {
    for (property, value, classes) in ROWS {
        let mut read = Vec::new();
        for class in *classes {
            read.extend(declarations(class, &is_token, &is_font).unwrap_or_else(|| panic!("{class} is not read")));
        }
        assert_eq!(fold(read), vec![((*property).to_owned(), (*value).to_owned())], "{property}: {value} through {classes:?}");
    }
}

#[test]
fn hand_written_utilities_read_as_what_they_mean() {
    let read = |class: &str| declarations(class, &is_token, &is_font);
    let one = |p: &str, v: &str| Some(vec![(p.to_owned(), v.to_owned())]);
    assert_eq!(read("gap-3"), one("gap", "12px"));
    assert_eq!(read("gap-2.5"), one("gap", "10px"));
    assert_eq!(read("p-6"), Some(["top", "right", "bottom", "left"].iter().map(|s| (format!("padding-{s}"), "24px".to_owned())).collect()));
    assert_eq!(fold(read("px-4").expect("px-4")), vec![("padding".to_owned(), "0 16px".to_owned())]);
    assert_eq!(read("grid-cols-3"), one("grid-template-columns", "minmax(0, 1fr) minmax(0, 1fr) minmax(0, 1fr)"));
    assert_eq!(read("justify-center"), one("justify-content", "center"));
    assert_eq!(read("bg-brand"), one("background-color", "var(--brand)"));
    assert_eq!(read("bg-[#ABCDEF]"), one("background-color", "#ABCDEF"));
    assert_eq!(read("font-head"), one("font-family", "var(--head)"));
    assert_eq!(read("font-mono"), one("font-family", "var(--mono)"));
    assert_eq!(read("font-(family-name:--font-bold)"), one("font-family", "var(--bold)"));
    assert_eq!(read("font-semibold"), one("font-weight", "600"));
    assert_eq!(read("font-[650]"), one("font-weight", "650"));
    assert_eq!(read("leading-[1.6]"), one("line-height", "1.6"));
    assert_eq!(read("tracking-[-0.02em]"), one("letter-spacing", "-0.02em"));
    assert_eq!(read("normal-case"), one("text-transform", "none"));
    // A site font called like a weight is only a family through the explicit form: `font-bold` is the weight.
    assert_eq!(read("font-bold"), one("font-weight", "700"));
    assert_eq!(read("font-(family-name:--font-plex)"), one("font-family", "var(--plex)"));
    assert_eq!(read("font-plex"), one("font-family", "var(--plex)"));
    // What it doesn't know: named sizes, other units, other colours, other variants' words.
    for class in [
        "text-lg",
        "text-2xl",
        "w-1/2",
        "p-[1em]",
        "bg-red-500",
        "bg-nobody",
        "gap-x-2",
        "grid-cols-101",
        "flex-1",
        "hidden",
        "m-4",
        "shadow",
        // Type: a named line height is a multiple of the spacing step, a tracking name is Tailwind's own em, and a font that
        // isn't the site's is no font of WebCraft's.
        "leading-6",
        "leading-tight",
        "leading-[24px]",
        "leading-[0.5em]",
        "tracking-wide",
        "tracking-[2px]",
        "tracking-[em]",
        "font-sans",
        "font-serif",
        "font-nobody",
        "font-[0]",
        "font-[1001]",
        "font-[0700]",
        "font-[bold]",
        "font-(family-name:--font-nobody)",
        "font-stretch-condensed",
        "font-(family-name:--other)",
        "font-[family-name:Arial]",
        "truncate",
        "italic",
        "not-italic",
    ] {
        assert_eq!(read(class), None, "{class}");
    }
}

#[test]
fn variants_split_and_mean_a_width() {
    assert_eq!(split_variant("flex"), Some((None, "flex")));
    assert_eq!(split_variant("wide:flex-row"), Some((Some("wide"), "flex-row")));
    assert_eq!(split_variant("wide:[display:revert]"), Some((Some("wide"), "[display:revert]")));
    assert_eq!(split_variant("[display:revert]"), Some((None, "[display:revert]")));
    assert_eq!(split_variant("min-[1024px]:bg-(color:--color-lg)"), Some((Some("min-[1024px]"), "bg-(color:--color-lg)")));
    assert_eq!(split_variant("md:hover:flex"), None);
    let custom = vec![("wide".to_owned(), 768.0), ("md".to_owned(), 900.0)];
    assert_eq!(variant_width("wide", &custom), Some(768.0));
    assert_eq!(variant_width("md", &custom), Some(900.0), "the site's own md replaces Tailwind's");
    assert_eq!(variant_width("md", &[]), Some(768.0));
    for (name, width) in [("sm", 640.0), ("lg", 1024.0), ("xl", 1280.0), ("2xl", 1536.0)] {
        assert_eq!(variant_width(name, &[]), Some(width), "{name}");
    }
    assert_eq!(variant_width("min-[1440.5px]", &[]), Some(1440.5));
    for other in ["hover", "dark", "max-md", "min-[0px]", "min-[1em]", "min-[]"] {
        assert_eq!(variant_width(other, &custom), None, "{other}");
    }
}

// ---- every declaration form export writes, there and back ----

fn stack_layout() -> impl Strategy<Value = Layout> {
    let padding = select(vec![
        [0.0; 4],
        [8.0; 4],
        [0.0, 16.0, 0.0, 16.0],
        [1.0, 2.0, 3.0, 4.0],
        [4.0, 8.0, 4.0, 0.0],
        [13.0, 13.0, 13.0, 13.0],
        [6.5, 4.0, 6.5, 4.0],
    ]);
    let gap = select(vec![0.0, 4.0, 8.5, 13.0, 16.0, 64.0]);
    let stack = (
        select(vec![Direction::Row, Direction::Column]),
        gap.clone(),
        any::<bool>(),
        padding.clone(),
        select(vec![Align::Start, Align::Center, Align::End, Align::SpaceBetween]),
        select(vec![Align::Start, Align::Center, Align::End, Align::Stretch]),
    )
        .prop_map(|(direction, gap, wrap, padding, main, cross)| Layout::Stack(Stack { direction, gap, wrap, padding, main, cross }));
    let track = prop_oneof![select(vec![1.0, 1.0, 2.0, 1.5]).prop_map(Track::Fr), select(vec![100.0, 240.5]).prop_map(Track::Px), Just(Track::Auto)];
    let grid = (prop::collection::vec(track, 0..4), gap, padding).prop_map(|(columns, gap, padding)| Layout::Grid(Grid { columns, gap, padding }));
    prop_oneof![3 => Just(Layout::Flow), 3 => stack, 2 => grid]
}

fn length() -> impl Strategy<Value = Length> {
    prop_oneof![
        3 => Just(Length::Auto),
        2 => Just(Length::Fill),
        2 => select(vec![0.0, 40.0, 120.5, 300.0]).prop_map(Length::Px),
        2 => select(vec![320.0, 640.5]).prop_map(Length::Max),
    ]
}

fn decorated() -> impl Strategy<Value = Element> {
    let paint = prop_oneof![
        Just(None),
        select(vec!["#1d2a3a", "#ffffff", "#12345680"]).prop_map(|h| Some(Paint::Colour(webcraft_model::Colour::parse(h).expect("a colour")))),
        select(vec!["brand", "lg", "center"]).prop_map(|id| Some(Paint::Token(id.to_owned()))),
    ];
    let text = (
        prop::option::of(select(vec!["head", "bold", "mono"])),
        prop::option::of(select(vec![100u16, 400, 650, 700, 900, 1000, 1])),
        prop::option::of(select(vec![1.0, 1.6, 0.5, 1.25])),
        prop::option::of(
            // Never negative: the plain export refuses a negative letter spacing (`style::number`), see the WC-15c commit.
            select(vec![0.12, 0.02, 0.0, 1.0]),
        ),
        prop::option::of(select(vec![Case::AsWritten, Case::Upper, Case::Lower, Case::Capitalize])),
        prop::option::of(select(webcraft_model::TextAlign::ALL.to_vec())),
    );
    let style = (paint.clone(), paint, prop::option::of(select(vec![12.0, 16.0, 18.0, 24.0, 40.0])), text).prop_map(
        |(background, color, font_size, (font, weight, line_height, letter_spacing, case, align))| Style {
            background,
            color,
            font_size,
            font: font.map(str::to_owned),
            weight,
            line_height,
            letter_spacing,
            case,
            align,
        },
    );
    (stack_layout(), length(), length(), style, prop::option::of((prop::option::of(stack_layout()), prop::option::of(length())))).prop_map(
        |(layout, width, height, style, over)| {
            let mut el = Element::new(Tag::Div, "");
            el.layout = layout;
            el.width = width;
            el.height = height;
            el.style = style;
            if let Some((layout, width)) = over {
                el.at.insert("wide".into(), Overrides { layout, width });
            }
            el
        },
    )
}

fn token_site(children: Vec<Element>) -> Site {
    let mut site =
        common::site(vec![common::page("index", "Home", vec![Element::new(Tag::Div, "Holder").with_layout(Layout::Flow).with_children(children)])]);
    site.breakpoints = vec![Breakpoint { id: "wide".into(), min_width: 768.0 }];
    for id in ["head", "bold", "mono"] {
        site.fonts.push(webcraft_model::Font {
            id: id.into(),
            name: id.into(),
            families: vec!["Barlow Condensed".into()],
            generic: webcraft_model::Generic::SansSerif,
            files: Vec::new(),
        });
    }
    for id in ["brand", "lg", "center"] {
        site.tokens.push(webcraft_model::Token {
            id: id.into(),
            name: id.into(),
            light: webcraft_model::Colour::rgb(1, 2, 3),
            dark: None,
            role: Default::default(),
        });
    }
    site
}

/// Every declaration of every class export makes, at every width, goes through the table and back.
fn identity(site: &Site) -> Result<usize, TestCaseError> {
    let ir = site_ir(site).expect("a generated site exports");
    let mut seen = 0;
    for (class, ClassRules { base, at }) in &ir.rules {
        for declarations_of in std::iter::once(base).chain(at.iter().map(|(_, d)| d)) {
            for (property, value) in declarations_of {
                let classes =
                    utilities(property, value).ok_or_else(|| TestCaseError::fail(format!("{class}: no utility for `{property}: {value}`")))?;
                let mut read = Vec::new();
                for c in &classes {
                    read.extend(declarations(c, &is_token, &is_font).ok_or_else(|| TestCaseError::fail(format!("{c} is not read")))?);
                }
                prop_assert_eq!(fold(read), vec![(property.clone(), value.clone())], "{} via {:?}", class, classes);
                seen += 1;
            }
        }
    }
    Ok(seen)
}

#[test]
fn every_declaration_form_export_writes_comes_back_unchanged() {
    let mut runner = proptest::test_runner::TestRunner::new(ProptestConfig::default());
    let seen = std::cell::Cell::new(0usize);
    let result = runner.run(&prop::collection::vec(decorated(), 1..6), |children| {
        seen.set(seen.get() + identity(&token_site(children))?);
        Ok(())
    });
    if let Err(e) = result {
        panic!("{e}");
    }
    assert!(seen.get() > 1000, "the generator makes too little: {}", seen.get());
}

#[test]
fn the_test_sites_declarations_come_back_unchanged() {
    for site in [slice::slice_site(), hostile_site(), themed_site()] {
        identity(&site).expect("the table is the identity on these sites");
    }
}

// ---- the pass over the IR ----

/// The HTML of every page with each `class="…"` taken out.
fn without_classes(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(i) = rest.find(" class=\"") {
        out.push_str(&rest[..i]);
        let after = &rest[i + 8..];
        rest = after.split_once('"').map_or("", |(_, r)| r);
    }
    out.push_str(rest);
    out
}

#[test]
fn only_the_class_attributes_change() {
    for site in [slice::slice_site(), hostile_site(), themed_site(), type_site()] {
        let plain = export(&site).expect("exports");
        let tw = tailwind_files(&site, Target::Html);
        for f in plain.iter().filter(|f| f.path.ends_with(".html")) {
            assert_eq!(without_classes(contents(&tw, &f.path)), without_classes(&f.contents), "{}", f.path);
            assert_eq!(contents(&tw, &f.path).contains("class=\""), f.contents.contains("class=\""), "{}", f.path);
        }
        let mut want: Vec<String> = plain.iter().filter(|f| f.path.ends_with(".html")).map(|f| f.path.clone()).collect();
        want.extend(["tailwind.css".to_owned(), "package.json".to_owned()]);
        assert_eq!(paths(&tw), want.iter().map(String::as_str).collect::<Vec<_>>());
    }
}

#[test]
fn the_plain_html_target_writes_its_pages_linking_style_css_and_tailwind_adds_the_build() {
    let files = tailwind_files(&slice::slice_site(), Target::Html);
    assert_eq!(paths(&files), ["index.html", "about.html", "tailwind.css", "package.json"]);
    assert!(contents(&files, "index.html").contains("<link rel=\"stylesheet\" href=\"style.css\">"));
    let package = contents(&files, "package.json");
    assert!(package.contains("\"css\": \"tailwindcss -i tailwind.css -o style.css\""), "{package}");
    assert!(package.contains("\"@tailwindcss/cli\": \"^4."), "{package}");
    assert!(package.contains("\"tailwindcss\": \"^4."), "{package}");
}

#[test]
fn the_input_has_the_theme_the_dark_values_and_the_base_rules_after_preflight() {
    let files = tailwind_files(&themed_site(), Target::Html);
    let css = contents(&files, "tailwind.css");
    assert!(css.starts_with("/* Written by WebCraft."), "{css}");
    assert!(css.contains("@import \"tailwindcss\";"));
    assert!(css.contains("@theme {\n  --breakpoint-wide: 768px;\n  --breakpoint-huge: 1280px;\n  --color-page: #ffffff;"), "{css}");
    assert!(!css.contains("--breakpoint-hover"), "a breakpoint called hover is not a variant name:\n{css}");
    assert!(css.contains("@media (prefers-color-scheme: dark) {\n  :root {\n    --color-page: #121212;"), "{css}");
    let base = css.split_once("@layer base {").expect("the base layer").1;
    assert!(base.contains("box-sizing: border-box;") && base.contains("h1 {\n    font-size: 2rem;"), "{base}");
    assert!(base.contains("color-scheme: light dark;"));
    assert!(base.contains("background-color: var(--color-page);\n    color: var(--color-text);"), "{base}");
    // Preflight comes first, because the import is first, and the base layer is the same layer.
    assert!(css.find("@import").expect("import") < css.find("@layer base").expect("layer"));
}

#[test]
fn fonts_are_in_the_theme_and_the_body_rule_and_faces_follow_the_theme() {
    let files = tailwind_files(&type_site(), Target::Html);
    let css = contents(&files, "tailwind.css");
    let theme = css.split_once("@theme {").expect("a theme").1.split_once("\n}\n").expect("closed").0;
    for want in [
        "--font-head: \"Barlow Condensed\", \"Arial Narrow\", sans-serif;",
        "--font-bold: \"Georgia\", serif;",
        "--font-mono: \"IBM Plex Mono\", ui-monospace;",
        "--font-body: \"Barlow\", system-ui;",
    ] {
        assert!(theme.contains(want), "{want} in the theme:\n{css}");
    }
    // The face is written as the plain export writes it, once, outside the theme.
    let plain = contents(&export(&type_site()).expect("exports"), "style.css").to_owned();
    let face = plain.split_once("@font-face").expect("a face").1.split_once("}\n").expect("closed").0;
    assert!(css.contains(&format!("@font-face{face}}}\n")), "{css}");
    assert_eq!(css.matches("@font-face").count(), 1, "{css}");
    assert!(css.contains("color: #1a1a1a;\n    font-family: var(--font-body);\n    line-height: 1.4;\n  }"), "{css}");
    // Nothing of type is reported: every declaration has its utility.
    let (_, unmapped) = export_styled(&type_site(), Target::Html, Styles::Tailwind).expect("exports");
    assert_eq!(unmapped, Vec::new());
    let page = contents(&files, "index.html");
    for class in [
        "font-head font-[650] leading-[1.05] tracking-[0.08em] uppercase",
        "font-(family-name:--font-bold) font-light leading-[1.6] capitalize",
        "font-black tracking-[0.02em] lowercase",
        "font-normal tracking-[0em] normal-case",
        "font-thin",
        "font-medium",
        "font-extrabold leading-[1]",
        "font-mono",
    ] {
        assert!(page.contains(&format!("class=\"{class}\"")), "{class} in\n{page}");
    }
}

#[test]
fn a_site_without_type_writes_no_fonts_into_its_input() {
    let css = contents(&tailwind_files(&themed_site(), Target::Html), "tailwind.css").to_owned();
    assert!(!css.contains("--font-") && !css.contains("@font-face"), "{css}");
}

#[test]
fn classes_are_utilities_with_the_sites_breakpoints_as_variants() {
    let files = tailwind_files(&themed_site(), Target::Html);
    let page = contents(&files, "index.html");
    assert!(page.contains("class=\"flex flex-wrap justify-between items-center gap-[13px] pt-[1px] pr-[2px] pb-[3px] pl-1 bg-brand text-page wide:flex-col wide:items-end wide:py-0 wide:px-4 wide:flex-nowrap wide:justify-normal wide:gap-[normal]\">"), "{page}");
    // `lg` is a text size too: a colour of that name is written so that it can only mean the colour.
    assert!(page.contains("bg-(color:--color-lg)"), "{page}");
    assert!(!page.contains("hover:") && page.contains("min-[1024px]:w-full"), "a breakpoint called hover is a min-[…] variant:\n{page}");
}

#[test]
fn a_declaration_without_a_utility_is_written_as_an_arbitrary_property_and_reported() {
    let mut ir = site_ir(&slice::slice_site()).expect("exports");
    ir.rules.insert("odd".into(), ClassRules { base: vec![("margin".into(), "3px".into()), ("display".into(), "flex".into())], at: Vec::new() });
    let mut page = ir.pages[0].clone();
    if let Some(webcraft_export::ir::Node::Element(el)) = page.body.get_mut(1) {
        el.attrs[0] = ("class".into(), "odd".into());
    }
    ir.pages[0] = page;
    let (done, unmapped) = restyle(&ir).expect("restyles");
    assert_eq!(unmapped.len(), 1);
    assert_eq!((unmapped[0].property.as_str(), unmapped[0].value.as_str(), unmapped[0].written), ("margin", "3px", true));
    assert_eq!(unmapped[0].page, "index");
    assert!(unmapped[0].to_string().contains("no Tailwind utility"));
    let html = webcraft_export::html::render(&done).expect("renders").0;
    assert!(html[0].contents.contains("class=\"[margin:3px] flex\""), "{}", html[0].contents);
    // A value that cannot be an arbitrary property's is reported as not written.
    ir.rules.insert("odd".into(), ClassRules { base: vec![("content".into(), "\"a]b\"".into())], at: Vec::new() });
    let (_, unmapped) = restyle(&ir).expect("restyles");
    assert_eq!(unmapped.len(), 1);
    assert!(!unmapped[0].written);
}

#[test]
fn every_target_gains_tailwinds_build() {
    for target in Target::ALL {
        let files = tailwind_files(&slice::slice_site(), target);
        let all: String = files.iter().map(|f| format!("{}\n{}", f.path, f.contents)).collect();
        assert!(all.contains("tailwindcss"), "{}", target.id());
        // No file holds the plain stylesheet's semantic rules.
        assert!(!all.contains(".site-header {"), "{}", target.id());
        match target {
            Target::React | Target::Solid | Target::Vue | Target::Svelte => {
                assert!(contents(&files, "vite.config.js").contains("import tailwindcss from \"@tailwindcss/vite\";"), "{}", target.id());
                assert!(contents(&files, "vite.config.js").contains(", tailwindcss()]"), "{}", target.id());
                assert!(contents(&files, "package.json").contains("\"@tailwindcss/vite\": \"^4."), "{}", target.id());
                assert!(contents(&files, "src/style.css").starts_with("/* Written by WebCraft."), "{}", target.id());
                assert!(!paths(&files).contains(&"tailwind.css"), "{}", target.id());
            }
            Target::Astro => {
                assert!(contents(&files, "package.json").contains("\"build\": \"npm run css && astro build\""));
                assert!(contents(&files, "package.json").contains("\"@tailwindcss/cli\": \"^4."));
                assert!(paths(&files).contains(&"tailwind.css") && !paths(&files).contains(&"public/style.css"));
            }
            other => {
                let output = other.built_stylesheet().expect("a command line target");
                assert!(contents(&files, "package.json").contains(&format!("-o {output}\"")), "{}", other.id());
                assert!(paths(&files).contains(&"tailwind.css") && !paths(&files).contains(&output), "{}", other.id());
            }
        }
    }
}

#[test]
fn plain_styles_are_what_every_target_always_wrote() {
    for target in Target::ALL {
        let site = themed_site();
        let (files, unmapped) = export_styled(&site, target, Styles::Plain).expect("exports");
        assert_eq!(files, webcraft_export::targets::export_target(&site, target).expect("exports"));
        assert!(unmapped.is_empty());
    }
    assert_eq!(Styles::parse("Tailwind"), Some(Styles::Tailwind));
    assert_eq!(Styles::parse("plain"), Some(Styles::Plain));
    assert_eq!(Styles::parse("css"), None);
    assert_eq!(Styles::default(), Styles::Plain);
    assert_eq!(tailwind::TAILWIND_RANGE, "^4.3.0");
}

#[test]
fn a_target_refuses_what_the_plain_export_refuses_with_utility_classes_too() {
    let mut s = slice::slice_site();
    s.pages[1].slug = "../etc".into();
    for target in Target::ALL {
        assert!(matches!(export_styled(&s, target, Styles::Tailwind), Err(webcraft_export::ExportError::BadSlug(_))), "{}", target.id());
    }
}

// ---- builds with Tailwind's own tools and a real browser (ignored: they install packages) ----

/// Where a build of `what` for the `n`th site happens: its own folder each time, so a second site or a
/// second run never meets the first one's output.
fn build_dir(what: &str, n: usize) -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("tailwind-build-{what}-{}-{n}", std::process::id()))
}

/// `npm` with `args` in `dir`, with no browser download.
fn npm(dir: &Path, args: &[&str]) {
    let status = std::process::Command::new("npm")
        .args(args)
        .current_dir(dir)
        .env("PUPPETEER_SKIP_DOWNLOAD", "1")
        .status()
        .unwrap_or_else(|e| panic!("npm: {e}"));
    assert!(status.success(), "npm {args:?} failed in {}", dir.display());
}

/// The sites the real checks run on: the test site, the hostile site, the hostile site with colours that
/// have dark values (its pages use none, but the page and text do), and the themed site.
fn checked_sites() -> Vec<(&'static str, Site)> {
    let themed = themed_site();
    let mut hostile_dark = hostile_site();
    hostile_dark.tokens.clone_from(&themed.tokens);
    hostile_dark.theme = themed.theme.clone();
    let [slice_site, _] = build_sites();
    vec![
        ("test site", slice_site),
        ("hostile site", hostile_site()),
        ("hostile site, dark colours", hostile_dark),
        ("themed site", themed),
        ("site with type", type_site()),
    ]
}

/// The widths a site is looked at: the narrowest, and each breakpoint and the width just under it.
fn widths(site: &Site) -> Vec<f64> {
    let mut widths = vec![320.0];
    for b in &site.breakpoints {
        widths.push(b.min_width - 1.0);
        widths.push(b.min_width);
    }
    widths.push(site.breakpoints.iter().map(|b| b.min_width).fold(0.0, f64::max) + 200.0);
    widths
}

/// The properties compared on every element: all that WebCraft writes (layout, size, colour, font
/// size, and the margins of its base rules), as the browser computes them, and what preflight changes
/// that the plain export keeps (`RESTORED`). The element's box (where it is and how big) is compared as
/// well, so any difference that moves a pixel shows.
const PROPERTIES: &[&str] = &[
    "display",
    "flex-direction",
    "flex-wrap",
    "justify-content",
    "align-items",
    "row-gap",
    "column-gap",
    "grid-template-columns",
    "padding-top",
    "padding-right",
    "padding-bottom",
    "padding-left",
    "width",
    "max-width",
    "height",
    "max-height",
    "flex-grow",
    "flex-shrink",
    "flex-basis",
    "background-color",
    "color",
    "font-size",
    "margin-top",
    "margin-right",
    "margin-bottom",
    "margin-left",
    "box-sizing",
    "line-height",
    "font-family",
    "text-transform",
];

/// What Tailwind's preflight resets and the base layer puts back, compared too.
const RESTORED: &[&str] = &[
    "font-weight",
    "text-decoration-line",
    "list-style-type",
    "list-style-position",
    "vertical-align",
    "border-top-width",
    "border-collapse",
    "border-spacing",
    "text-indent",
    "text-align",
    "font-style",
    "letter-spacing",
    "cursor",
    "opacity",
    "border-top-left-radius",
];

const COMPARE: &str = r#"import puppeteer from "puppeteer-core";
import { writeFileSync } from "node:fs";
const [plain, tailwind, out, spec] = process.argv.slice(2);
const { files, widths, properties } = JSON.parse(spec);
const browser = await puppeteer.launch({ executablePath: "/usr/bin/chromium", headless: true, args: ["--no-sandbox", "--disable-gpu"] });
const differences = [];
let compared = 0;
try {
  const look = async (dir, file, width, dark) => {
    const page = await browser.newPage();
    await page.setViewport({ width, height: 900 });
    await page.emulateMediaFeatures([{ name: "prefers-color-scheme", value: dark ? "dark" : "light" }]);
    await page.goto("file://" + dir + "/" + file, { waitUntil: "load" });
    const seen = await page.evaluate((properties) => {
      const out = [];
      const walk = (el, path) => {
        const style = getComputedStyle(el);
        const values = {};
        for (const p of properties) values[p] = style.getPropertyValue(p);
        const r = el.getBoundingClientRect();
        values["box"] = [r.x, r.y, r.width, r.height].map((n) => Math.round(n * 100) / 100).join(" ");
        out.push([path, el.tagName.toLowerCase(), values]);
        let i = 0;
        for (const child of el.children) walk(child, path + "/" + i++);
      };
      walk(document.body, "body");
      return out;
    }, properties);
    await page.close();
    return seen;
  };
  for (const file of files) {
    for (const width of widths) {
      for (const dark of [false, true]) {
        const a = await look(plain, file, width, dark);
        const b = await look(tailwind, file, width, dark);
        if (a.length !== b.length) differences.push({ file, width, dark, what: "different element counts " + a.length + " and " + b.length });
        for (let i = 0; i < Math.min(a.length, b.length); i++) {
          const [path, tag, x] = a[i];
          const y = b[i][2];
          compared += Object.keys(x).length;
          for (const p of Object.keys(x)) {
            if (x[p] !== y[p]) differences.push({ file, width, dark, path, tag, property: p, plain: x[p], tailwind: y[p] });
          }
        }
      }
    }
  }
} finally {
  await browser.close();
}
writeFileSync(out, "compared " + compared + "\n" + differences.map((d) => JSON.stringify(d)).join("\n") + "\n");
"#;

/// Compares what Chromium computes for each element of the pages in `plain` and in `tailwind`, at each
/// width and in both colour modes. `tools` holds `puppeteer-core`.
fn compare_computed(tools: &Path, plain: &Path, tailwind: &Path, files: &[String], widths: &[f64], properties: &[&str], label: &str) {
    let spec = format!("{{\"files\": {files:?}, \"widths\": {widths:?}, \"properties\": {properties:?}}}");
    let out = tools.join("differences.json");
    let _ = std::fs::remove_file(&out);
    let status = std::process::Command::new("node")
        .args(["compare.mjs", &plain.display().to_string(), &tailwind.display().to_string(), &out.display().to_string(), &spec])
        .current_dir(tools)
        .status()
        .unwrap_or_else(|e| panic!("node: {e}"));
    assert!(status.success(), "{label}: the comparison did not run");
    let text = std::fs::read_to_string(&out).unwrap_or_else(|e| panic!("{label}: {e}"));
    let mut lines = text.lines();
    let compared: u64 = lines.next().and_then(|l| l.strip_prefix("compared ")).and_then(|n| n.parse().ok()).unwrap_or(0);
    let differences: Vec<&str> = lines.filter(|l| !l.is_empty()).collect();
    assert!(compared > 1000, "{label}: only {compared} values were compared");
    assert!(
        differences.is_empty(),
        "{label}: {} computed values differ between the plain export and the utility classes; the first ones:\n{}",
        differences.len(),
        differences.iter().take(25).copied().collect::<Vec<_>>().join("\n")
    );
    eprintln!("{label}: {compared} computed values equal");
}

/// Puppeteer in a folder of its own, with the comparison script.
fn browser_tools(what: &str) -> PathBuf {
    let tools = build_dir(&format!("{what}-tools"), 0);
    std::fs::create_dir_all(&tools).expect("folder");
    std::fs::write(
        tools.join("package.json"),
        "{\n  \"private\": true,\n  \"type\": \"module\",\n  \"dependencies\": {\n    \"puppeteer-core\": \"^25.0.0\"\n  }\n}\n",
    )
    .expect("writes package.json");
    npm(&tools, &["install", "--no-audit", "--no-fund"]);
    std::fs::write(tools.join("compare.mjs"), COMPARE).expect("writes the comparison");
    tools
}

fn page_files(site: &Site) -> Vec<String> {
    export(site).expect("exports").into_iter().filter(|f| f.path.ends_with(".html")).map(|f| f.path).collect()
}

fn browser_here() -> bool {
    wanted() && have("npm") && have("node") && Path::new("/usr/bin/chromium").is_file()
}

#[test]
#[ignore = "builds with Tailwind and compares computed styles in Chromium; npm installs both; set WEBCRAFT_BUILD_TARGETS=1"]
fn tailwind_classes_compute_to_the_plain_exports_values_in_a_browser() {
    if !browser_here() {
        eprintln!("skipped: WEBCRAFT_BUILD_TARGETS, `node`, `npm` and /usr/bin/chromium are needed");
        return;
    }
    let tools = browser_tools("html");
    let mut properties: Vec<&str> = PROPERTIES.to_vec();
    properties.extend(RESTORED);
    for (n, (label, site)) in checked_sites().into_iter().enumerate() {
        let dir = build_dir("html", n + 1);
        let (plain, tw) = (dir.join("plain"), dir.join("tailwind"));
        write_styled_to(&site, &plain, Target::Html, Styles::Plain).expect("writes the plain export");
        let (_, report) = write_styled_to(&site, &tw, Target::Html, Styles::Tailwind).expect("writes the project");
        assert_eq!(report.unmapped, Vec::new());
        npm(&tw, &["install", "--no-audit", "--no-fund"]);
        npm(&tw, &["run", "css"]);
        assert!(tw.join("style.css").is_file(), "{label}: Tailwind wrote no style.css");
        compare_computed(&tools, &plain, &tw, &page_files(&site), &widths(&site), &properties, label);
    }
}

#[test]
#[ignore = "builds a template target (Eleventy) with Tailwind; set WEBCRAFT_BUILD_TARGETS=1 and have `eleventy` on the PATH"]
fn a_template_target_builds_with_tailwind_and_computes_the_same() {
    if !browser_here() || !have("eleventy") {
        eprintln!("skipped: WEBCRAFT_BUILD_TARGETS, `eleventy`, `node`, `npm` and /usr/bin/chromium are needed");
        return;
    }
    let tools = browser_tools("eleventy");
    let mut properties: Vec<&str> = PROPERTIES.to_vec();
    properties.extend(RESTORED);
    for (n, (label, site)) in checked_sites().into_iter().enumerate() {
        let dir = build_dir("eleventy", n + 1);
        let (plain, tw) = (dir.join("plain"), dir.join("tailwind"));
        write_styled_to(&site, &plain, Target::Html, Styles::Plain).expect("writes the plain export");
        write_styled_to(&site, &tw, Target::Eleventy, Styles::Tailwind).expect("writes the project");
        npm(&tw, &["install", "--no-audit", "--no-fund"]);
        npm(&tw, &["run", "css"]);
        run(&tw, "eleventy", &[]);
        assert!(tw.join("_site/style.css").is_file(), "{label}: Eleventy did not copy the built stylesheet");
        compare_computed(&tools, &plain, &tw.join("_site"), &page_files(&site), &widths(&site), &properties, label);
    }
}

#[test]
#[ignore = "builds a Vite target (React) with Tailwind's Vite plugin; set WEBCRAFT_BUILD_TARGETS=1"]
fn a_vite_target_builds_with_tailwinds_plugin() {
    if !wanted() || !have("npm") || !have("node") {
        eprintln!("skipped: WEBCRAFT_BUILD_TARGETS, `node` and `npm` are needed");
        return;
    }
    for (n, (label, site)) in checked_sites().into_iter().enumerate() {
        let dir = build_dir("react", n + 1);
        write_styled_to(&site, &dir, Target::React, Styles::Tailwind).expect("writes the project");
        npm(&dir, &["install", "--no-audit", "--no-fund"]);
        npm(&dir, &["run", "build"]);
        let assets: Vec<String> = files_under(&dir.join("dist/assets")).into_iter().filter(|f| f.ends_with(".css")).collect();
        assert_eq!(assets.len(), 1, "{label}: one stylesheet is built: {assets:?}");
        let css = std::fs::read_to_string(dir.join("dist/assets").join(&assets[0])).expect("reads the stylesheet");
        // Tailwind's own output: its preflight, WebCraft's base rules, and the utilities the components use.
        assert!(css.contains("tailwindcss v4") && css.contains("@layer") && css.contains("box-sizing"), "{label}: {}", &css[..css.len().min(400)]);
        // The utilities the components use are in it (the hostile site draws nothing that needs one).
        if label != "hostile site" && label != "hostile site, dark colours" {
            assert!(css.contains(".flex{display:flex}") && css.contains(".grid{display:grid}"), "{label}: no .flex or .grid");
        }
        assert!(!css.contains("@import \"tailwindcss\""), "{label}: the import was resolved");
        for page in page_files(&site) {
            assert!(dir.join("dist").join(&page).is_file(), "{label}: the build wrote no {page}");
        }
    }
}
