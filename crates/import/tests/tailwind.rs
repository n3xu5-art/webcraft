//! Tailwind's utility classes read as declarations (WC-12d): a site exported with `--styles tailwind` reads
//! back as the same site but for names (the property test of WC-08c, over utility classes), the
//! pages and the input stylesheet that Tailwind projects hold, hand-written pages with Tailwind's own
//! breakpoints, and what is reported.

mod common;

use common::same::{TypeCount, normalised};
use common::sites::site;
use proptest::prelude::*;
use proptest::test_runner::TestRunner;
use webcraft_export::Styles;
use webcraft_export::targets::{Target, export_styled};
use webcraft_import::{ImportReport, import};
use webcraft_model::{Align, Colour, Direction, Element, Layout, Length, Paint, Site, Tag, Token};

/// The pages and the input stylesheet of the Tailwind export of `site`, as a folder holds them.
fn tailwind_files(site: &Site) -> (Vec<(String, String)>, String) {
    let (files, unmapped) = export_styled(site, Target::Html, Styles::Tailwind).expect("a generated site exports");
    assert_eq!(unmapped, Vec::new());
    let mut pages = Vec::new();
    let mut css = String::new();
    for f in files {
        if f.path == "tailwind.css" {
            css = f.contents;
        } else if f.path.ends_with(".html") {
            pages.push((f.path, f.contents));
        }
    }
    (pages, css)
}

fn on_big_stack(f: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new().stack_size(256 << 20).spawn(f).expect("spawns").join().expect("the property holds");
}

#[test]
fn a_site_exported_with_utility_classes_reads_back_as_the_same_site() {
    on_big_stack(|| {
        let mut runner = TestRunner::new(ProptestConfig::default());
        let (elements, classes, tokens) = (std::cell::Cell::new(0usize), std::cell::Cell::new(0usize), std::cell::Cell::new(0usize));
        let counted = std::cell::RefCell::new(TypeCount::default());
        let result = runner.run(&site(), |site| {
            counted.borrow_mut().add(&site);
            let (pages, css) = tailwind_files(&site);
            tokens.set(tokens.get() + site.tokens.len());
            classes.set(classes.get() + pages.iter().map(|(_, html)| html.matches(" class=\"").count()).sum::<usize>());
            elements.set(elements.get() + 1);
            let (back, report) = import(&pages, &css);
            prop_assert_eq!(&report.items, &Vec::new());
            prop_assert_eq!(normalised(&back), normalised(&site));
            Ok(())
        });
        if let Err(e) = result {
            panic!("{e}");
        }
        eprintln!("{} cases: {} classed elements, {} tokens", elements.get(), classes.get(), tokens.get());
        assert!(classes.get() > 1000 && tokens.get() > 100, "the generator makes too little");
        counted.borrow().assert_enough();
    });
}

fn read(html: &str, css: &str) -> (Site, ImportReport) {
    import(&[("index.html".to_owned(), html.to_owned())], css)
}

fn mentions(report: &ImportReport, what: &str, why: &str) -> bool {
    report.items.iter().any(|i| i.what.contains(what) && i.why.contains(why))
}

#[test]
fn hand_written_classes_read_with_tailwinds_default_breakpoints() {
    let (site, report) = read(
        "<div class=\"flex flex-col gap-4 p-6 md:flex-row md:gap-8 bg-[#112233] text-[#ffffff] text-[1.5rem] w-full max-w-[640px]\">x</div>",
        "",
    );
    assert_eq!(report.items, Vec::new());
    assert_eq!(site.breakpoints.iter().map(|b| b.min_width).collect::<Vec<_>>(), [768.0], "md is 48rem");
    let el = &site.pages[0].body[0];
    let Layout::Stack(base) = &el.layout else { panic!("a stack, not {:?}", el.layout) };
    assert_eq!((base.direction, base.gap, base.padding), (Direction::Column, 16.0, [24.0; 4]));
    let Some(Layout::Stack(wide)) = el.at.values().next().and_then(|o| o.layout.as_ref()) else { panic!("a stack at md: {:?}", el.at) };
    assert_eq!((wide.direction, wide.gap, wide.padding), (Direction::Row, 32.0, [24.0; 4]));
    assert_eq!(el.width, Length::Max(640.0));
    assert_eq!(el.style.font_size, Some(24.0));
    assert_eq!(el.style.background, Some(Paint::Colour(Colour::rgb(0x11, 0x22, 0x33))));
    assert_eq!(el.style.color, Some(Paint::Colour(Colour::WHITE)));
    assert_eq!(el.name, "", "a utility class is not a name");
}

#[test]
fn every_default_breakpoint_is_a_width_and_a_page_uses_only_the_ones_it_names() {
    let (site, report) = read("<div class=\"grid sm:grid-cols-2 xl:grid-cols-4 2xl:gap-8\"><div class=\"flex lg:p-4\">y</div></div>", "");
    assert_eq!(report.items, Vec::new());
    assert_eq!(site.breakpoints.iter().map(|b| b.min_width).collect::<Vec<_>>(), [640.0, 1024.0, 1280.0, 1536.0]);
    let grid = &site.pages[0].body[0];
    assert_eq!(grid.at.len(), 3);
}

#[test]
fn utilities_it_does_not_know_are_reported_and_the_rest_are_read() {
    let (site, report) = read("<div class=\"flex text-lg hover:flex-col shadow-md gap-2 dark:flex-row bg-red-500 card\">x</div>", "");
    let el = &site.pages[0].body[0];
    let Layout::Stack(s) = &el.layout else { panic!("a stack") };
    assert_eq!((s.direction, s.gap), (Direction::Row, 8.0));
    for class in ["text-lg", "hover:flex-col", "shadow-md", "dark:flex-row", "bg-red-500"] {
        assert!(mentions(&report, &format!("`{class}`"), "left out"), "{class}: {:?}", report.items);
    }
    assert!(mentions(&report, "`hover:flex-col`", "variant"), "{:?}", report.items);
    assert!(!report.items.iter().any(|i| i.what.contains("`card`") || i.what.contains("`flex`") || i.what.contains("`gap-2`")), "{:?}", report.items);
    assert_eq!(el.name, "Card", "the page's own class names the element");
}

#[test]
fn a_class_the_stylesheet_has_a_rule_for_is_the_stylesheets() {
    // A layer someone called "Flex" in a plain export has the class `flex`, and its rule is the rule.
    let (site, report) = read("<div class=\"flex\">x</div>", ".flex { font-size: 1.5rem }");
    let el = &site.pages[0].body[0];
    assert_eq!(el.layout, Layout::Flow, "not a flex container");
    assert_eq!(el.style.font_size, Some(24.0));
    assert_eq!(el.name, "Flex");
    assert_eq!(report.items, Vec::new());
}

#[test]
fn the_stylesheets_rule_wins_over_the_utilities_before_it() {
    let (site, _) = read("<div class=\"box gap-2 flex\">x</div>", ".box { display: flex; gap: 20px }");
    let Layout::Stack(s) = &site.pages[0].body[0].layout else { panic!("a stack") };
    assert_eq!(s.gap, 20.0);
}

#[test]
fn the_conflicting_classes_resolve_as_tailwind_orders_them() {
    // `pt-` after `px-` after `p-` whatever the order written; a wider variant after a narrower.
    let (site, report) = read("<div class=\"pt-2 lg:p-0 px-4 p-1 sm:p-8 flex\">x</div>", "");
    assert_eq!(report.items, Vec::new());
    let el = &site.pages[0].body[0];
    let Layout::Stack(base) = &el.layout else { panic!("a stack") };
    assert_eq!(base.padding, [8.0, 16.0, 4.0, 16.0]);
    let at = |id: &str| match el.at.get(id).and_then(|o| o.layout.as_ref()) {
        Some(Layout::Stack(s)) => Some(s.padding),
        _ => None,
    };
    assert_eq!((at("from-640"), at("from-1024")), (Some([32.0; 4]), Some([0.0; 4])));
}

#[test]
fn a_tailwind_input_gives_colours_breakpoints_and_dark_values() {
    let css = "@import \"tailwindcss\";\n\n@theme {\n  --breakpoint-tablet: 48rem;\n  --color-brand: #1d2a3a;\n  --color-lg: #880000;\n  --font-sans: x;\n}\n\n@media (prefers-color-scheme: dark) {\n  :root {\n    --color-brand: #c8d8e8;\n  }\n}\n\n@layer base {\n  body {\n    background-color: var(--color-brand);\n    color: #ffffff;\n  }\n}\n";
    let html = "<html><body><div class=\"bg-brand text-(color:--color-lg) tablet:flex min-[1000px]:grid\">x</div></body></html>";
    let (site, report) = read(html, css);
    assert_eq!(site.breakpoints.iter().map(|b| b.min_width).collect::<Vec<_>>(), [768.0, 1000.0]);
    let brand = site.tokens.iter().find(|t| t.id == "brand").expect("a colour called brand");
    assert_eq!((brand.light, brand.dark), (Colour::rgb(0x1d, 0x2a, 0x3a), Some(Colour::rgb(0xc8, 0xd8, 0xe8))));
    assert_eq!(site.theme.page, Paint::Token("brand".into()));
    let el = &site.pages[0].body[0];
    assert_eq!(el.style.background, Some(Paint::Token("brand".into())));
    assert_eq!(el.style.color, Some(Paint::Token("lg".into())));
    assert_eq!(el.at.len(), 2);
    // What the input has that WebCraft doesn't read is said, once.
    assert!(mentions(&report, "`--font-sans: x` in the theme", "ends in a generic family"), "{:?}", report.items);
    assert_eq!(report.items.len(), 1, "{:?}", report.items);
}

#[test]
fn an_exported_site_with_awkward_names_reads_back() {
    // A colour called `lg` (a text size too) and a breakpoint called `hover` (a variant too) are written
    // in forms that mean what they say, and read back the same.
    let mut a = Element::new(Tag::Div, "A");
    a.layout = Layout::Stack(webcraft_model::Stack {
        direction: Direction::Row,
        gap: 13.0,
        wrap: false,
        padding: [1.0, 2.0, 3.0, 4.0],
        main: Align::Center,
        cross: Align::Start,
    });
    a.style.background = Some(Paint::Token("lg".into()));
    a.style.color = Some(Paint::Token("center".into()));
    a.at.insert(
        "hover".into(),
        webcraft_model::Overrides {
            layout: Some(Layout::Stack(webcraft_model::Stack {
                direction: Direction::Column,
                gap: 0.0,
                wrap: true,
                padding: [0.0; 4],
                main: Align::Start,
                cross: Align::Stretch,
            })),
            width: None,
        },
    );
    let tokens = ["lg", "center"]
        .iter()
        .map(|id| Token {
            id: (*id).into(),
            name: (*id).into(),
            light: Colour::rgb(1, 2, 3),
            dark: Some(Colour::rgb(4, 5, 6)),
            role: Default::default(),
        })
        .collect();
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
        name: String::new(),
        lang: "en".into(),
        pages: vec![webcraft_model::Page {
            slug: "index".into(),
            title: "T".into(),
            body: vec![a],
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        }],
        breakpoints: vec![webcraft_model::Breakpoint { id: "hover".into(), min_width: 900.0 }],
        tokens,
        theme: webcraft_model::Theme::default(),
    };
    let (pages, css) = tailwind_files(&site);
    assert!(
        pages[0].1.contains("bg-(color:--color-lg)")
            && pages[0].1.contains("text-(color:--color-center)")
            && pages[0].1.contains("min-[900px]:flex-col"),
        "{}",
        pages[0].1
    );
    let (back, report) = import(&pages, &css);
    assert_eq!(report.items, Vec::new());
    assert_eq!(normalised(&back), normalised(&site));
}

#[test]
fn a_folder_with_a_tailwind_input_is_read_through_it_and_not_through_the_built_stylesheet() {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("import-tailwind-folder-{}", std::process::id()));
    let mut themed = common::sites::site_with_colours();
    themed.name = "Folder".into();
    webcraft_export::write_styled_to(&themed, &dir, Target::Html, Styles::Tailwind).expect("writes the project");
    // What `npm run css` would have written: not the input, and not something this reads.
    std::fs::write(dir.join("style.css"), "@layer theme, base;\n@layer utilities { .flex { display: flex } }\n").expect("writes style.css");
    let found = webcraft_import::read_folder(&dir, |p| std::fs::read_to_string(p).map_err(|e| e.to_string())).expect("reads the folder");
    assert!(found.css.starts_with("/* Written by WebCraft"), "{}", found.css);
    assert!(found.skipped.is_empty(), "{:?}", found.skipped);
    let (back, report) = import(&found.pages, &found.css);
    assert_eq!(report.items, Vec::new());
    assert_eq!(normalised(&back), normalised(&themed));
}

#[test]
fn an_element_with_a_huge_number_of_classes_reads_quickly_and_only_the_first_are_looked_at() {
    let classes: String = (0..200_000).map(|i| format!("p-{} ", i % 7)).collect();
    let started = std::time::Instant::now();
    let (site, _) = read(&format!("<div class=\"flex gap-2 {classes}\">x</div>"), "");
    assert!(started.elapsed() < std::time::Duration::from_secs(5), "took {:?}", started.elapsed());
    assert!(matches!(site.pages[0].body[0].layout, Layout::Stack(_)));
}
