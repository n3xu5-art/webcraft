//! A hand-written page keeps what the model can't hold as HTML islands, and a page this program
//! wrote comes back with none.

mod common;

use common::same::normalised;
use webcraft_export::{Problem, export};
use webcraft_import::import;
use webcraft_model::{Alt, Element, Href, IslandSyntax, Page, Site, Tag, Theme, VideoHost, VideoLoad};

const SCRIPT: &str = "<script>console.log(\"kept\");</script>";
const STRONG: &str = "<strong>Important</strong>";
const IFRAME: &str = "<iframe src=\"https://example.com/embed\" title=\"A demo\"></iframe>";

fn read(html: &str, css: &str) -> (Site, webcraft_import::ImportReport) {
    import(&[("index.html".to_owned(), html.to_owned())], css)
}

fn islands(site: &Site) -> Vec<&Element> {
    let mut out = Vec::new();
    for page in &site.pages {
        let mut stack: Vec<&Element> = page.body.iter().rev().collect();
        while let Some(el) = stack.pop() {
            if matches!(el.tag, Tag::Island { .. }) {
                out.push(el);
            }
            stack.extend(el.children.iter().rev());
        }
    }
    out
}

fn source_of(el: &Element) -> &str {
    match &el.tag {
        Tag::Island { source, .. } => source,
        _ => "",
    }
}

#[test]
fn a_hand_written_page_keeps_a_script_an_inline_element_and_an_iframe() {
    let html = format!("<main><h1>Notes</h1>{STRONG}{SCRIPT}{IFRAME}</main>");
    let (site, report) = read(&html, "iframe { width: 1rem }");
    let found: Vec<&str> = islands(&site).iter().map(|el| source_of(el)).collect();
    assert_eq!(found, vec![STRONG, SCRIPT, IFRAME], "each piece is kept, unchanged");
    assert!(islands(&site).iter().all(|el| matches!(el.tag, Tag::Island { syntax: IslandSyntax::Html, .. })));
    let listed: Vec<_> = report.items.iter().filter(|item| item.why.contains("rates X")).map(|item| item.what.as_str()).collect();
    assert_eq!(listed.len(), 3, "the report lists each island: {listed:?}");
    assert!(report.items.iter().any(|item| item.what.contains("1rem")), "a stylesheet rule is still reported, not kept: {:?}", report.items);
    assert!(islands(&site).iter().all(|el| !source_of(el).contains("1rem")));

    let files = export(&site).expect("exports");
    let page = files.iter().find(|f| f.path.ends_with(".html")).map(|f| f.contents.as_str()).unwrap_or("");
    assert!(page.contains(STRONG) && page.contains(SCRIPT) && page.contains(IFRAME), "{page}");

    let problems = webcraft_export::check(&site);
    assert!(problems.iter().any(|p| matches!(p, Problem::Island { syntax: IslandSyntax::Html, .. })), "{problems:?}");
    assert!(problems.iter().any(|p| matches!(p, Problem::CodeRuns { .. })), "{problems:?}");
}

#[test]
fn a_script_in_the_head_is_an_island_on_the_page() {
    let (site, report) = read("<head><script>console.log(\"head\");</script></head><p>Hi</p>", "");
    let found: Vec<&str> = islands(&site).iter().map(|el| source_of(el)).collect();
    assert_eq!(found, vec!["<script>console.log(\"head\");</script>"]);
    assert!(report.items.iter().any(|item| item.why.contains("rates X")));
    let page = &site.pages[0].body;
    assert!(page.iter().any(|el| matches!(el.tag, Tag::P)), "the paragraph is still an element");
}

#[test]
fn a_site_this_program_exported_reads_back_with_no_html_island() {
    let video = Element::new(
        Tag::Video { host: VideoHost::YouTube, id: "YbJOTdZBX1g".into(), title: "Plain".into(), poster: None, load: VideoLoad::Player },
        "Video",
    );
    let main = Element::new(Tag::Main, "Main").with_children(vec![
        Element::new(Tag::Heading(1), "Title").with_text("Notes"),
        Element::new(Tag::P, "").with_text("Hello"),
        Element::new(Tag::A { href: Href::Url("https://example.com/".into()) }, "").with_text("Example"),
        Element::new(Tag::Img { src: "a.png".into(), alt: Alt::Text("A cat".into()) }, ""),
        Element::new(Tag::Ul, "").with_children(vec![Element::new(Tag::Li, "").with_text("One")]),
        video,
    ]);
    let site = Site {
        style_island: None,
        name: "Notes".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Notes".into(),
            body: vec![main],
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        }],
        breakpoints: Vec::new(),
        tokens: Vec::new(),
        fonts: Vec::new(),
        theme: Theme::default(),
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
    };
    let out = export(&site).expect("exports");
    let css = out.iter().find(|f| f.path == webcraft_export::STYLESHEET).map(|f| f.contents.clone()).unwrap_or_default();
    let pages: Vec<_> = out.into_iter().filter(|f| f.path.ends_with(".html")).map(|f| (f.path, f.contents)).collect();
    let (back, report) = import(&pages, &css);
    assert!(report.items.is_empty(), "{:?}", report.items);
    assert!(islands(&back).is_empty(), "a plain HTML island must never appear where an element would do");
    assert_eq!(normalised(&back), normalised(&site));
}

#[test]
fn a_mode_switch_and_its_script_are_not_html_islands() {
    let switch = Element::new(Tag::ModeSwitch { to_dark: "Dark".into(), to_light: "Light".into() }, "Switch");
    let main = Element::new(Tag::Main, "Main").with_children(vec![Element::new(Tag::Heading(1), "").with_text("Notes"), switch]);
    let mut site = Site {
        style_island: None,
        name: "Notes".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Notes".into(),
            body: vec![main],
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        }],
        breakpoints: Vec::new(),
        tokens: Vec::new(),
        fonts: Vec::new(),
        theme: Theme::default(),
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
    };
    site.theme.remember = Some("theme".into());
    let out = export(&site).expect("exports");
    assert!(out.iter().any(|f| f.contents.contains("<script src=\"mode.js\"></script>")), "the switch's script is in the head");
    let css = out.iter().find(|f| f.path == webcraft_export::STYLESHEET).map(|f| f.contents.clone()).unwrap_or_default();
    let pages: Vec<_> = out.into_iter().filter(|f| f.path.ends_with(".html")).map(|f| (f.path, f.contents)).collect();
    let (back, report) = import(&pages, &css);
    assert!(islands(&back).is_empty(), "{:?}", islands(&back).iter().map(|el| source_of(el)).collect::<Vec<_>>());
    assert!(report.items.iter().any(|item| item.what.contains("`span`")), "the switch's labels stay reported, not islands: {:?}", report.items);
}
