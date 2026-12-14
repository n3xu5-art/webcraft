//! Island scripts under `serve`'s page policy (issue #85a, `docs/design.md` §29): which inline scripts of a site's HTML islands would
//! run with their hash allowed, hashed as the page file has them; what still won't run; the problem past the limit of one policy; and
//! `Site::island_scripts` in the file.
//!
//! The drift test exports the sites here and reads every page file back with its own reader: each hash must be the hash of a script in
//! that page's file, and every inline script that runs in that file must have come from an island.

use std::collections::BTreeSet;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use craft_html::{Lexer, Token};
use sha2::{Digest, Sha256};
use webcraft_export::{NotRun, Problem, check, export, island_script_hashes, island_scripts};
use webcraft_model::file::{from_json, to_json};
use webcraft_model::{Element, IslandScripts, IslandSyntax, MAX_ISLAND_SCRIPT_HASHES, Site, Tag};

mod common;
use common::{page, site};

fn island(name: &str, source: &str) -> Element {
    Element::new(Tag::Island { syntax: IslandSyntax::Html, source: source.into() }, name)
}

/// An island written the way a person pastes one: indented, with CR LF line ends and a blank line of spaces inside a script.
const INDENTED: &str = "        <div id=\"counter\">0</div>\r\n        <script>\r\n          let n = 0;\r\n    \r\n          document.getElementById('counter').textContent = n;\r\n        </script>\r\n";

/// A shared header with an island, so every page carries its script.
fn header() -> Element {
    Element::new(Tag::Header, "Top")
        .with_children(vec![island("Clock", "<script type=\"module\">import { tick } from '/clock.js'; tick();</script>")])
}

fn two_pages() -> Site {
    let deep = Element::new(Tag::Section, "Deep").with_children(vec![Element::new(Tag::Div, "Box").with_children(vec![island("Counter", INDENTED)])]);
    let index = vec![
        header(),
        Element::new(Tag::Main, "").with_children(vec![
            Element::new(Tag::Heading(1), "").with_text("Home"),
            deep,
            island(
                "Mixed",
                concat!(
                    "<script type=\"application/ld+json\">{\"@type\": \"Thing\"}</script>\n",
                    "<script src=\"/own.js\"></script>\n",
                    "<script src=\"https://cdn.example/x.js\"></script>\n",
                    "<button onclick=\"go()\">Go</button>\n",
                    "<a href=\" javascript:go()\">Go</a>\n",
                    "<style>/* <script>not a script</script> */</style>\n",
                    "<textarea><script>typed, not run</script></textarea>\n",
                    "<script>window.go = () => 1;</script>\n",
                ),
            ),
        ]),
    ];
    let about = vec![
        header(),
        Element::new(Tag::Main, "").with_children(vec![
            Element::new(Tag::Heading(1), "").with_text("About"),
            island("Map", "<script type=\"importmap\">{\"imports\": {\"a\": \"/a.js\"}}</script>\n<script>window.go = () => 1;</script>"),
            island("Again", "<script>window.go = () => 1;</script>"),
        ]),
    ];
    site(vec![page("index", "Home", index), page("about", "About", about)])
}

fn csp_hash(text: &str) -> String {
    format!("sha256-{}", STANDARD.encode(Sha256::digest(text.replace("\r\n", "\n").replace('\r', "\n").as_bytes())))
}

/// Every inline script a browser would run in `html`, by its hash, read with no help from the export: `src`-less scripts whose type is
/// missing, empty, JavaScript, `module` or `importmap`.
fn inline_scripts(html: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut lexer = Lexer::with(html, craft_html::Options { raw_text: &["textarea", "title"], ..Default::default() });
    while let Some(token) = lexer.next() {
        let Token::Start(tag) = token else { continue };
        match tag.name.as_str() {
            "script" => {
                let kind = tag.attr("type").map(|t| t.trim().to_ascii_lowercase()).unwrap_or_default();
                let src = tag.has("src");
                let text = lexer.raw_content("script");
                if !src && matches!(kind.as_str(), "" | "text/javascript" | "module" | "importmap") {
                    out.insert(csp_hash(text));
                }
            }
            "style" => {
                lexer.raw_content("style");
            }
            _ => {}
        }
    }
    out
}

#[test]
fn every_hash_is_a_script_in_its_page_file_and_every_inline_script_is_an_islands() {
    let site = two_pages();
    let files = export(&site).expect("exports");
    let pages = island_scripts(&site).expect("reads");
    assert_eq!(pages.len(), 2);
    for found in &pages {
        let file = files.iter().find(|f| f.path == found.file).unwrap_or_else(|| panic!("no file {}", found.file));
        let in_file = inline_scripts(&file.contents);
        let ours: BTreeSet<String> = found.hashes().into_iter().map(str::to_owned).collect();
        assert_eq!(ours, in_file, "page {}: the hashes are exactly the inline scripts of its file", found.slug);
    }
}

#[test]
fn a_script_is_hashed_as_the_page_has_it_not_as_it_was_pasted() {
    let site = two_pages();
    let pasted = INDENTED.split("<script>").nth(1).and_then(|s| s.split("</script>").next()).expect("a script");
    let hashes = island_script_hashes(&site, "index").expect("reads");
    assert!(!hashes.contains(&csp_hash(pasted)), "the writer re-indents an island, so the pasted text isn't what runs");
    assert_eq!(hashes.len(), 3, "the header's module, the counter and the mixed island's one script: {hashes:?}");
}

#[test]
fn what_runs_and_what_does_not() {
    let pages = island_scripts(&two_pages()).expect("reads");
    let index = &pages[0];
    assert_eq!(index.scripts.len(), 3, "a data block, a script file and a script in a textarea or a style are not inline scripts");
    let mixed: Vec<NotRun> = index.not_run.iter().map(|n| n.kind).collect();
    assert_eq!(mixed, vec![NotRun::Address, NotRun::Handler, NotRun::ScriptUrl], "each kind once, in one order");
    assert!(index.not_run.iter().all(|n| n.path == index.not_run[0].path), "all in the mixed island");
    for kind in mixed {
        assert!(!kind.words().is_empty());
    }
    let about = &pages[1];
    assert_eq!(about.scripts.len(), 4, "the shared header's module, the import map and the same script twice");
    assert_eq!(about.hashes().len(), 3, "the same text is one hash");
    assert!(about.not_run.is_empty());
    assert_eq!(index.scripts[0].hash, about.scripts[0].hash, "the shared header's script is the same on every page");
}

#[test]
fn a_page_past_the_limit_is_a_problem_only_when_the_setting_is_on() {
    let many = |n: usize| {
        let islands = (0..n).map(|i| island(&format!("I{i}"), &format!("<script>window.n{i} = {i};</script>"))).collect();
        let main = Element::new(Tag::Main, "").with_children(islands);
        site(vec![page("index", "Home", vec![main])])
    };
    let over = |s: &Site| check(s).into_iter().filter(|p| matches!(p, Problem::TooManyIslandScripts { .. })).collect::<Vec<_>>();
    let mut at = many(MAX_ISLAND_SCRIPT_HASHES);
    at.island_scripts = IslandScripts::Hashed;
    assert!(over(&at).is_empty(), "the limit itself is allowed");
    let mut past = many(MAX_ISLAND_SCRIPT_HASHES + 1);
    assert!(over(&past).is_empty(), "blocked scripts need no hash, so there is no limit");
    past.island_scripts = IslandScripts::Hashed;
    let found = over(&past);
    assert_eq!(found, vec![Problem::TooManyIslandScripts { page: "index".into(), count: MAX_ISLAND_SCRIPT_HASHES + 1 }]);
    let said = found[0].to_string();
    assert!(said.contains("33") && said.contains("32") && said.contains("serve"), "{said}");
    assert_eq!(found[0].place(), ("index", None));
    assert_eq!(found[0].ax(), None);
}

#[test]
fn the_setting_is_left_out_of_the_file_until_it_is_set() {
    let mut s = two_pages();
    let plain = to_json(&s).expect("writes");
    assert!(!plain.contains("islandScripts"), "blocked is the default and every file today");
    assert_eq!(from_json(&plain).expect("reads").island_scripts, IslandScripts::Blocked);
    s.island_scripts = IslandScripts::Hashed;
    let set = to_json(&s).expect("writes");
    assert!(set.contains("\"islandScripts\": \"hashed\""), "{set}");
    assert_eq!(from_json(&set).expect("reads").island_scripts, IslandScripts::Hashed);
    let bad = set.replace("\"islandScripts\": \"hashed\"", "\"islandScripts\": \"unsafe-inline\"");
    assert!(from_json(&bad).is_err(), "a setting this release doesn't know is refused");
}

#[test]
fn a_site_with_no_html_island_has_no_scripts() {
    let plain = site(vec![page(
        "index",
        "Home",
        vec![Element::new(Tag::Main, "").with_children(vec![Element::new(Tag::P, "").with_text("<script>x</script>")])],
    )]);
    assert!(island_scripts(&plain).expect("reads").iter().all(|p| p.scripts.is_empty() && p.not_run.is_empty()), "text is never a script");
    let jsx = site(vec![page(
        "index",
        "Home",
        vec![
            Element::new(Tag::Main, "")
                .with_children(vec![Element::new(Tag::Island { syntax: IslandSyntax::Jsx, source: "<script>{x}</script>".into() }, "Jsx")]),
        ],
    )]);
    assert!(island_scripts(&jsx).expect("reads").iter().all(|p| p.scripts.is_empty()), "the plain export writes a JSX island as a comment");
    assert_eq!(island_script_hashes(&two_pages(), "nowhere").expect("reads"), Vec::<String>::new());
}
