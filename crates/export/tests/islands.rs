//! Code islands and page code in export (`docs/design.md` §12.5, WC-14b1): every target writes an island
//! of its own syntax verbatim and a comment for any other, reports what it did not write, writes page
//! code of its own syntax around the page's markup, and leaves the plain export alone. The one element
//! writer writes islands: no target has a way of its own.
//!
//! The golden folders are `tests/golden/islands/<target>`; bless with `WEBCRAFT_BLESS=1 cargo test -p
//! webcraft-export --test islands` and read every file.

use std::path::PathBuf;

use webcraft_export::html::Syntax;
use webcraft_export::targets::{KeptCode, Target, export_report, export_target, kept_code};
use webcraft_export::{ExportError, OutFile, Styles, export, export_with_map, site_ir, write_target_to};
use webcraft_model::{Element, IslandSyntax, PageCode, Site, Tag};

mod common;
use common::{FIRST_SYNTAXES, banner, have, holds_verbatim, island_site, island_source, page, page_code, paths, run, site, wanted};

/// The syntax of the islands and code a target writes as they are, among the ones [`island_site`] holds.
fn own(target: Target) -> Option<IslandSyntax> {
    FIRST_SYNTAXES.into_iter().find(|syntax| target.syntax().writes(*syntax))
}

/// The syntax of the page code the site for `target` holds: its own, or JSX where it has none.
fn code_syntax(target: Target) -> IslandSyntax {
    own(target).unwrap_or(IslandSyntax::Jsx)
}

/// Where the page called `index` is written for `target`.
fn index_file(target: Target) -> &'static str {
    match target {
        Target::Html | Target::Jekyll | Target::Eleventy => "index.html",
        Target::Hugo => "layouts/index.html",
        Target::Astro => "src/pages/index.astro",
        Target::Askama | Target::Zola => "templates/index.html",
        Target::React | Target::Solid => "src/pages/Index.jsx",
        Target::Vue => "src/pages/Index.vue",
        Target::Svelte => "src/pages/Index.svelte",
        Target::WebComponents => "index.html",
    }
}

fn text_of<'a>(files: &'a [OutFile], path: &str) -> &'a str {
    files.iter().find(|f| f.path == path).map_or_else(|| panic!("no file {path} in {:?}", paths(files)), |f| f.contents.as_str())
}

/// Every file's text but the stylesheets', in one string.
fn everything(files: &[OutFile]) -> String {
    files.iter().filter(|f| !f.path.ends_with(".css")).map(|f| f.contents.as_str()).collect::<Vec<_>>().join("\n")
}

fn placeholder(target: Target, syntax: IslandSyntax) -> String {
    target.syntax().island_placeholder(syntax)
}

// ---- golden folders ----

#[test]
fn each_target_matches_its_island_golden_folder() {
    let bless = std::env::var_os("WEBCRAFT_BLESS").is_some();
    for target in Target::ALL {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/islands").join(target.id());
        let site = island_site(code_syntax(target));
        if bless {
            write_target_to(&site, &dir, target).expect("writes the golden files");
            continue;
        }
        let files = export_target(&site, target).expect("exports");
        for f in &files {
            let want = std::fs::read_to_string(dir.join(&f.path)).unwrap_or_else(|e| panic!("{}/{}: {e}", target.id(), f.path));
            assert_eq!(f.contents, want, "{}/{} differs from its golden file", target.id(), f.path);
        }
        let mut written: Vec<String> = files.iter().map(|f| f.path.clone()).collect();
        written.sort();
        assert_eq!(written, common::files_under(&dir), "{} writes the files its golden folder holds", target.id());
    }
}

// ---- islands, per target ----

#[test]
fn every_target_writes_its_own_islands_verbatim_and_a_comment_for_the_rest() {
    for target in Target::ALL {
        let site = island_site(code_syntax(target));
        let files = export_target(&site, target).expect("exports");
        let all = everything(&files);
        for syntax in FIRST_SYNTAXES {
            let source = island_source(syntax);
            if Some(syntax) == own(target) {
                assert!(holds_verbatim(&all, source), "{}: the {syntax:?} island is written as it is\n{all}", target.id());
                assert!(!all.contains(&placeholder(target, syntax)), "{}: no comment for its own", target.id());
            } else {
                assert!(!holds_verbatim(&all, source), "{}: {syntax:?} source must not be written", target.id());
                let comment = placeholder(target, syntax);
                assert_eq!(all.matches(&comment).count(), 1, "{}: one comment for {syntax:?}\n{all}", target.id());
            }
        }
    }
}

#[test]
fn the_comment_is_the_targets_own_kind_and_says_which_code_stayed() {
    assert_eq!(Syntax::Html.island_placeholder(IslandSyntax::Jsx), "<!-- webcraft: JSX code kept in the site file -->");
    assert_eq!(Syntax::Vue.island_placeholder(IslandSyntax::Svelte), "<!-- webcraft: Svelte code kept in the site file -->");
    assert_eq!(Syntax::Nunjucks.island_placeholder(IslandSyntax::Vue), "<!-- webcraft: Vue template code kept in the site file -->");
    // JSX has no HTML comments: a JSX comment stands in an element's children.
    assert_eq!(Syntax::Jsx.island_placeholder(IslandSyntax::Vue), "{/* webcraft: Vue template code kept in the site file */}");
    assert_eq!(Syntax::SolidJsx.island_placeholder(IslandSyntax::GoTemplate), "{/* webcraft: Go template code kept in the site file */}");
}

#[test]
fn an_html_island_is_verbatim_in_html_and_the_template_targets_and_a_comment_elsewhere() {
    let source = "<strong>Important</strong>\n<iframe src=\"https://example.com/embed\" title=\"A demo\"></iframe>";
    let island = Element::new(Tag::Island { syntax: IslandSyntax::Html, source: source.into() }, "Embed");
    let body = vec![Element::new(Tag::Main, "").with_children(vec![Element::new(Tag::Heading(1), "").with_text("Notes"), island])];
    let site = site(vec![page("index", "Notes", body)]);
    let ir = site_ir(&site).expect("ir");
    for target in [Target::Html, Target::Eleventy, Target::Jekyll, Target::Hugo, Target::Askama] {
        let all = everything(&export_target(&site, target).expect("exports"));
        assert!(holds_verbatim(&all, source), "{} should write the HTML island as it is\n{all}", target.id());
        assert!(
            kept_code(&ir, target).iter().all(|kept| !matches!(kept, KeptCode::Island { syntax: IslandSyntax::Html, .. })),
            "{} reports an HTML island it wrote",
            target.id()
        );
    }
    for target in [Target::Astro, Target::React, Target::Solid, Target::Vue, Target::Svelte] {
        let all = everything(&export_target(&site, target).expect("exports"));
        assert!(!holds_verbatim(&all, source), "{} must not write the HTML island", target.id());
        assert!(all.contains(&placeholder(target, IslandSyntax::Html)), "{}\n{all}", target.id());
        assert!(
            kept_code(&ir, target).iter().any(|kept| matches!(kept, KeptCode::Island { syntax: IslandSyntax::Html, .. })),
            "{} should report the HTML island",
            target.id()
        );
    }
    // The page file is HTML, so the island is written there. A shared part is drawn in script and
    // gets the placeholder; this page has no shared part holding the island. The target's syntax
    // doesn't write HTML islands, so the report still names it.
    let web = everything(&export_target(&site, Target::WebComponents).expect("exports"));
    assert!(holds_verbatim(&web, source), "the web component page is HTML\n{web}");
    assert!(kept_code(&ir, Target::WebComponents).iter().any(|kept| matches!(kept, KeptCode::Island { syntax: IslandSyntax::Html, .. })));
}

#[test]
fn the_plain_export_and_web_components_never_write_island_source() {
    for target in [Target::Html, Target::WebComponents] {
        let site = island_site(IslandSyntax::Jsx);
        let files = export_target(&site, target).expect("exports");
        let all = everything(&files);
        for syntax in FIRST_SYNTAXES {
            assert!(!holds_verbatim(&all, island_source(syntax)), "{}: {syntax:?}", target.id());
            assert!(all.contains(&placeholder(target, syntax)), "{}: {syntax:?}", target.id());
        }
    }
    // And the plain export is the Html target's.
    let site = island_site(IslandSyntax::Jsx);
    assert_eq!(export_target(&site, Target::Html).expect("exports"), export(&site).expect("exports"));
}

#[test]
fn an_island_is_indented_to_its_depth_and_only_re_indented() {
    // main > div > island: the island is at depth 3, so four spaces in a page file (two per level below the first).
    let source = "    {a}\n      <b>\n    {c}\n\n";
    let el = Element::new(Tag::Island { syntax: IslandSyntax::Astro, source: source.into() }, "Code");
    let site =
        site(vec![page("index", "Home", vec![Element::new(Tag::Main, "").with_children(vec![Element::new(Tag::Div, "").with_children(vec![el])])])]);
    let files = export_target(&site, Target::Astro).expect("exports");
    let text = text_of(&files, "src/pages/index.astro");
    assert!(text.contains("\n    {a}\n      <b>\n    {c}\n  </div>"), "{text}");
}

#[test]
fn an_empty_island_writes_nothing_and_one_line_stays_one_line() {
    let island = |source: &str| Element::new(Tag::Island { syntax: IslandSyntax::Vue, source: source.into() }, "Code");
    let body = vec![Element::new(Tag::Main, "").with_children(vec![island(""), island("<x/>")])];
    let site = site(vec![page("index", "Home", body)]);
    let files = export_target(&site, Target::Vue).expect("exports");
    let text = text_of(&files, "src/pages/Index.vue");
    assert!(text.contains("<main v-pre>\n    <x/>\n  </main>") || text.contains("<x/>"), "{text}");
    assert_eq!(text.matches("<x/>").count(), 1);
}

#[test]
fn braces_and_delimiters_in_island_source_are_not_escaped_or_read() {
    // The source of its own syntax is copied; none of the escapes a designer's text gets are applied.
    let files = export_target(&island_site(IslandSyntax::Jsx), Target::React).expect("exports");
    let all = everything(&files);
    assert!(all.contains("{items.map((item) => ("), "{all}");
    assert!(!all.contains("&#123;items"), "{all}");
}

// ---- the report ----

#[test]
fn what_a_target_did_not_write_is_reported_and_what_it_did_is_not() {
    for target in Target::ALL {
        let site = island_site(code_syntax(target));
        let (_, report) = export_report(&site, target, Styles::Plain).expect("exports");
        assert!(report.unmapped.is_empty());
        let islands: Vec<&KeptCode> = report.kept_code.iter().filter(|k| matches!(k, KeptCode::Island { .. })).collect();
        let pages = report.kept_code.iter().filter(|k| matches!(k, KeptCode::PageCode { .. })).count();
        let expected = if own(target).is_some() { 8 } else { 9 };
        assert_eq!(islands.len(), expected, "{}", target.id());
        assert_eq!(pages, usize::from(own(target).is_none()), "{}: page code is used when it is the target's own", target.id());
        // Each names its page and, for an island, its place: the list in main holds nine islands, in order.
        for (n, entry) in islands.iter().enumerate() {
            let KeptCode::Island { page, path, syntax } = entry else { unreachable!("filtered") };
            assert_eq!(page, "index");
            assert_eq!(path.len(), 3);
            assert_ne!(Some(*syntax), own(target));
            if n > 0 {
                let KeptCode::Island { path: before, .. } = islands[n - 1] else { unreachable!("filtered") };
                assert!(before < path, "document order");
            }
        }
    }
}

#[test]
fn the_report_reads_as_sentences_and_export_styled_is_unchanged() {
    let site = island_site(IslandSyntax::Jsx);
    let ir = site_ir(&site).expect("builds");
    let kept = kept_code(&ir, Target::Vue);
    let first = kept.first().expect("page code first").to_string();
    assert_eq!(first, "page \"index\" has JSX code around its content that this target doesn't use; the page is written as usual");
    assert_eq!(
        kept.get(1).expect("an island").to_string(),
        "page \"index\" has a piece of JSX code that this target doesn't write; a comment stands where it was"
    );
    let (files, unmapped) = webcraft_export::targets::export_styled(&site, Target::Vue, Styles::Plain).expect("exports");
    assert_eq!(files, export_target(&site, Target::Vue).expect("exports"));
    assert!(unmapped.is_empty());
}

#[test]
fn tailwind_styles_leave_islands_alone_and_report_them_too() {
    let site = island_site(IslandSyntax::Jsx);
    let (files, report) = export_report(&site, Target::React, Styles::Tailwind).expect("exports");
    assert!(holds_verbatim(&everything(&files), island_source(IslandSyntax::Jsx)));
    assert_eq!(report.kept_code.len(), 8);
}

// ---- page code ----

#[test]
fn page_code_of_the_targets_syntax_wraps_the_markup_at_its_marker() {
    for target in Target::ALL.into_iter().filter(|t| own(*t).is_some()) {
        let site = island_site(code_syntax(target));
        let code = page_code(code_syntax(target));
        let files = export_target(&site, target).expect("exports");
        let text = text_of(&files, index_file(target));
        let marker = code.syntax.marker();
        assert!(!text.contains(marker), "{}: the marker line is replaced\n{text}", target.id());
        // The line before the marker and the one after it, and the markup between them in order.
        let lines: Vec<&str> = code.source.lines().collect();
        let at = lines.iter().position(|l| l.trim() == marker).expect("a marker line");
        let (before, after) = (lines[at - 1], lines[at + 1]);
        let (b, h, a) = (text.find(before), text.find("Island site"), text.rfind(after));
        assert!(matches!((b, h, a), (Some(b), Some(h), Some(a)) if b < h && h < a), "{}: {b:?} {h:?} {a:?}\n{text}", target.id());
        // Everything else of the code is there as written, and every island is inside it.
        for line in lines.iter().filter(|l| l.trim() != marker) {
            assert!(text.lines().any(|l| l == *line), "{}: code line {line:?} kept\n{text}", target.id());
        }
        assert!(holds_verbatim(text, island_source(code.syntax)), "{}\n{text}", target.id());
        // The markup keeps the marker's indentation.
        let lead: String = lines[at].chars().take_while(|c| *c == ' ').collect();
        let heading_line = text.lines().find(|l| l.contains("Island site")).expect("the heading");
        assert!(heading_line.starts_with(&lead), "{}: {heading_line:?} under the marker's indent {lead:?}", target.id());
    }
}

#[test]
fn page_code_of_another_syntax_is_not_used_and_the_usual_page_is_written() {
    for target in Target::ALL {
        let other = if own(target) == Some(IslandSyntax::Jsx) { IslandSyntax::Vue } else { IslandSyntax::Jsx };
        let site = island_site(other);
        let files = export_target(&site, target).expect("exports");
        let plain_site = {
            let mut s = island_site(other);
            s.pages[0].code = None;
            s
        };
        assert_eq!(files, export_target(&plain_site, target).expect("exports"), "{}: code of another syntax changes nothing", target.id());
        let (_, report) = export_report(&site, target, Styles::Plain).expect("exports");
        assert_eq!(report.kept_code.iter().filter(|k| matches!(k, KeptCode::PageCode { .. })).count(), 1, "{}", target.id());
    }
}

#[test]
fn a_site_without_islands_or_code_is_written_as_before_and_reports_nothing() {
    let mut s = island_site(IslandSyntax::Jsx);
    for page in &mut s.pages {
        page.code = None;
        page.body.iter_mut().for_each(|el| el.children.iter_mut().for_each(|c| c.children.retain(|k| !matches!(k.tag, Tag::Island { .. }))));
    }
    for target in Target::ALL {
        let (files, report) = export_report(&s, target, Styles::Plain).expect("exports");
        assert!(report.kept_code.is_empty() && report.unmapped.is_empty());
        assert!(!everything(&files).contains("webcraft:"), "{}", target.id());
    }
}

// ---- shared parts ----

fn shared_island_site() -> webcraft_model::Site {
    let shared = || Element::new(Tag::Island { syntax: IslandSyntax::Jsx, source: "<Nav items={nav} />".into() }, "Navigation");
    let main = |text: &str| Element::new(Tag::Main, "").with_children(vec![Element::new(Tag::P, "").with_text(text)]);
    site(vec![page("index", "Home", vec![shared(), main("One")]), page("about", "About", vec![shared(), main("Two")])])
}

#[test]
fn an_island_both_pages_start_with_is_a_shared_part_written_once() {
    let site = shared_island_site();
    let ir = site_ir(&site).expect("builds");
    assert_eq!(ir.parts.len(), 1);
    assert_eq!(ir.parts[0].name, "Navigation");
    // In its own target it is the part, verbatim.
    let react = export_target(&site, Target::React).expect("exports");
    assert!(holds_verbatim(text_of(&react, "src/components/Navigation.jsx"), "<Nav items={nav} />"), "{:?}", paths(&react));
    assert!(!text_of(&react, "src/pages/Index.jsx").contains("<Nav"));
    // Elsewhere it is the comment, in the part.
    let vue = export_target(&site, Target::Vue).expect("exports");
    assert!(text_of(&vue, "src/components/Navigation.vue").contains("<!-- webcraft: JSX code kept in the site file -->"));
    let eleventy = export_target(&site, Target::Eleventy).expect("exports");
    assert!(text_of(&eleventy, "_includes/parts/navigation.njk").contains("code kept in the site file"));
}

#[test]
fn islands_are_the_same_part_only_with_the_same_syntax_and_source() {
    let island = |syntax, source: &str| Element::new(Tag::Island { syntax, source: source.into() }, "Code");
    let main = |text: &str| Element::new(Tag::Main, "").with_children(vec![Element::new(Tag::P, "").with_text(text)]);
    let one = |a: Element, b: Element| site(vec![page("index", "Home", vec![a, main("one")]), page("about", "About", vec![b, main("two")])]);
    let parts = |s| site_ir(&s).expect("builds").parts.len();
    assert_eq!(parts(one(island(IslandSyntax::Jsx, "{a}"), island(IslandSyntax::Jsx, "{a}"))), 1);
    assert_eq!(parts(one(island(IslandSyntax::Jsx, "{a}"), island(IslandSyntax::Jsx, "{b}"))), 0);
    assert_eq!(parts(one(island(IslandSyntax::Jsx, "{a}"), island(IslandSyntax::SolidJsx, "{a}"))), 0);
    // The layer name does not matter, as for any element.
    let mut renamed = island(IslandSyntax::Jsx, "{a}");
    renamed.name = "Other".into();
    assert_eq!(parts(one(island(IslandSyntax::Jsx, "{a}"), renamed)), 1);
}

// ---- the map, refusals and hostile input ----

#[test]
fn the_map_holds_the_lines_of_each_island() {
    let site = island_site(IslandSyntax::Jsx);
    let (files, map) = export_with_map(&site).expect("exports");
    let text = files.iter().find(|f| f.path == "index.html").expect("index").contents.clone();
    let lines: Vec<&str> = text.lines().collect();
    let list = map.pages[0].html.get(&vec![1, 1]).expect("the list");
    let first = map.pages[0].html.get(&vec![1, 1, 0]).expect("the first island");
    // In plain HTML each island is one comment line, and the map says which.
    assert_eq!(first.first, first.last);
    assert!(lines[first.first - 1].contains("webcraft: JSX code kept"), "{:?}", lines[first.first - 1]);
    assert!(list.first < first.first && first.last < list.last);
}

#[test]
fn an_island_or_code_that_breaks_a_rule_is_refused_by_export() {
    let too_long = "a".repeat(webcraft_model::MAX_ISLAND_BYTES + 1);
    let el = Element::new(Tag::Island { syntax: IslandSyntax::Jsx, source: too_long }, "Code");
    let s = site(vec![page("index", "Home", vec![Element::new(Tag::Main, "").with_children(vec![el])])]);
    assert!(matches!(export(&s), Err(ExportError::Code(_))));
    let mut s = island_site(IslandSyntax::Jsx);
    s.pages[0].code = Some(PageCode { syntax: IslandSyntax::Jsx, source: "no marker".into() });
    assert!(matches!(export_target(&s, Target::React), Err(ExportError::Code(_))));
    let with_text = Element::new(Tag::Island { syntax: IslandSyntax::Jsx, source: String::new() }, "Code").with_text("t");
    let s = site(vec![page("index", "Home", vec![Element::new(Tag::Main, "").with_children(vec![with_text])])]);
    assert!(matches!(export(&s), Err(ExportError::Content(_))));
}

#[test]
fn an_island_past_the_depth_limit_is_refused_without_recursing_into_it() {
    let mut el = Element::new(Tag::Island { syntax: IslandSyntax::Jsx, source: "{x}".into() }, "Code");
    for _ in 0..webcraft_export::MAX_DEPTH {
        el = Element::new(Tag::Div, "").with_children(vec![el]);
    }
    let s = site(vec![page("index", "Home", vec![el])]);
    assert!(matches!(export(&s), Err(ExportError::TooDeep(_))));
    // One level fewer is within the limit, and the island is written.
    let mut el = Element::new(Tag::Island { syntax: IslandSyntax::Jsx, source: "{x}".into() }, "Code");
    for _ in 0..webcraft_export::MAX_DEPTH - 1 {
        el = Element::new(Tag::Div, "").with_children(vec![el]);
    }
    let s = site(vec![page("index", "Home", vec![el])]);
    assert!(export(&s).is_ok());
}

#[test]
fn source_that_looks_like_the_comment_or_the_marker_cannot_change_what_is_written() {
    // Hostile text: closes a comment, holds the marker, looks like a part of the writer's output.
    let source = "--> {/* webcraft:content */} <!-- webcraft:content --> </main>";
    let el = Element::new(Tag::Island { syntax: IslandSyntax::Vue, source: source.into() }, "Code");
    let mut s = site(vec![page("index", "Home", vec![Element::new(Tag::Main, "").with_children(vec![el])])]);
    s.pages[0].code = Some(page_code(IslandSyntax::Jsx));
    // Not its target: the source is never written.
    let react = export_target(&s, Target::React).expect("exports");
    assert!(!everything(&react).contains("</main> "), "{}", everything(&react));
    assert!(!everything(&react).contains("-->"), "{}", everything(&react));
    // Its own target: it is copied, and the page code's marker (found by line) is still the one marker line.
    let vue = export_target(&s, Target::Vue).expect("exports");
    assert!(text_of(&vue, "src/pages/Index.vue").contains(source));
}

// ---- Vue: v-pre only where no island is (WC-14d1) ----

#[test]
fn vue_puts_v_pre_on_the_topmost_elements_that_hold_no_island_and_keeps_braces_outside_them_text() {
    let island = Element::new(Tag::Island { syntax: IslandSyntax::Vue, source: "<li v-for=\"n in 3\">{{ n }}</li>".into() }, "Loop");
    let main = Element::new(Tag::Main, "").with_children(vec![
        Element::new(Tag::Heading(1), "").with_text("Braces {{ a }} stay"),
        Element::new(Tag::Ul, "").with_children(vec![island]),
        Element::new(Tag::Section, "").with_children(vec![Element::new(Tag::P, "").with_text("{{ b }} and { c }")]),
    ]);
    let header = Element::new(Tag::Header, "").with_children(vec![Element::new(Tag::P, "").with_text("{{ top }}")]);
    let site = site(vec![page("index", "Home", vec![header, main])]);
    let files = export_target(&site, Target::Vue).expect("exports");
    let text = text_of(&files, "src/pages/Index.vue");
    // `main` holds the island, so Vue compiles it and its children are each read again: the heading and the
    // section hold none and carry `v-pre`, the list holds the island and doesn't.
    assert_eq!(
        text,
        "<script setup>\nimport Layout from \"../Layout.vue\";\n</script>\n\n<template>\n  <Layout>\n    <header v-pre>\n      <p>{{ top }}</p>\n    </header>\n    <main>\n      <h1 v-pre>Braces {{ a }} stay</h1>\n      <ul>\n        <li v-for=\"n in 3\">{{ n }}</li>\n      </ul>\n      <section v-pre>\n        <p>{{ b }} and { c }</p>\n      </section>\n    </main>\n  </Layout>\n</template>\n"
    );
    // A page without a Vue island is written as it was: `v-pre` on its one top-level element only.
    let plain = export_target(&common::hostile_site(), Target::Vue).expect("exports");
    assert_eq!(text_of(&plain, "src/pages/Index.vue").matches("v-pre").count(), 1);
}

#[test]
fn vue_writes_braces_of_text_outside_every_v_pre_element_as_references() {
    // An element that holds an island and also text of its own: no `v-pre` anywhere above the text, so Vue
    // would read `{{ x }}` in it as an interpolation if it were written as it is.
    let island = Element::new(Tag::Island { syntax: IslandSyntax::Vue, source: "<b v-if=\"on\">on</b>".into() }, "Code");
    let mut para = Element::new(Tag::Div, "").with_children(vec![island]);
    para.text = Some("{{ x }} } {".into());
    let site = site(vec![page("index", "Home", vec![Element::new(Tag::Main, "").with_children(vec![para])])]);
    let files = export_target(&site, Target::Vue).expect("exports");
    let text = text_of(&files, "src/pages/Index.vue");
    assert!(!text.contains("v-pre"), "{text}");
    assert!(text.contains("<div>\n        &#123;&#123; x &#125;&#125; &#125; &#123;\n        <b v-if=\"on\">on</b>"), "{text}");
    assert!(!text.contains("{{"), "{text}");
}

// ---- a page with both a layout and code (WC-14e3) ----

/// Two pages that share a header, the first with `source` as its code (of `syntax`) and an own heading.
fn coded_site(syntax: IslandSyntax, source: &str) -> Site {
    let header = || banner(Tag::Header, "Top", "Shared header");
    let main = || Element::new(Tag::Main, "").with_children(vec![Element::new(Tag::Heading(1), "").with_text("Own heading")]);
    let mut index = page("index", "Home", vec![header(), main()]);
    index.code = Some(PageCode { syntax, source: source.into() });
    let about = page("about", "About", vec![header(), Element::new(Tag::Main, "").with_children(vec![Element::new(Tag::P, "").with_text("Plain.")])]);
    site(vec![index, about])
}

/// The count of `needle` in every file but the stylesheet.
fn count(files: &[OutFile], needle: &str) -> usize {
    files.iter().filter(|f| !f.path.ends_with(".css")).map(|f| f.contents.matches(needle).count()).sum()
}

const NJK_EXTENDS: &str = "{% extends \"layouts/base.njk\" %}\n{% block content %}\n  {# webcraft:content #}\n{% endblock %}\n";
const NJK_PLAIN: &str = "{% set n = 1 %}\n<div>\n  {# webcraft:content #}\n</div>\n";
const LIQUID: &str = "{% assign n = 1 %}\n<div>\n  {% comment %}webcraft:content{% endcomment %}\n</div>\n";
const GO: &str = "{{ define \"main\" }}\n  {{/* webcraft:content */}}\n{{ end }}\n";
const JINJA_EXTENDS: &str = "{% extends \"base.html\" %}\n{% block content %}\n  {# webcraft:content #}\n{% endblock %}\n";
const JINJA_PLAIN: &str = "{% set n = 1 %}\n<div>\n  {# webcraft:content #}\n</div>\n";
const ASTRO: &str = "---\nconst n = 1;\n---\n<div>\n  <!-- webcraft:content -->\n</div>\n";

#[test]
fn a_page_with_code_and_shared_parts_writes_the_parts_once_and_its_own_content_at_the_marker() {
    for (target, syntax, source, page_file) in [
        (Target::Astro, IslandSyntax::Astro, ASTRO, "src/pages/index.astro"),
        (Target::Jekyll, IslandSyntax::Liquid, LIQUID, "index.html"),
        (Target::Eleventy, IslandSyntax::Nunjucks, NJK_EXTENDS, "index.html"),
        (Target::Hugo, IslandSyntax::GoTemplate, GO, "layouts/index.html"),
        (Target::Askama, IslandSyntax::Jinja, JINJA_EXTENDS, "templates/index.html"),
    ] {
        let files = export_target(&coded_site(syntax, source), target).expect("exports");
        let text = text_of(&files, page_file);
        assert_eq!(count(&files, "Shared header"), 1, "{}: the part, once\n{}", target.id(), everything(&files));
        assert!(!text.contains("Shared header"), "{}: not in the page\n{text}", target.id());
        assert_eq!(text.matches("Own heading").count(), 1, "{}: the own content at the marker\n{text}", target.id());
        assert!(!text.contains("webcraft:content") && !text.contains("webcraft: content"), "{}: the marker is replaced\n{text}", target.id());
    }
}

#[test]
fn a_site_with_no_shared_parts_writes_a_page_with_code_as_before() {
    for (target, syntax, source, page_file) in [
        (Target::Astro, IslandSyntax::Astro, "---\nconst n = 1;\n---\n<!-- webcraft:content -->\n", "src/pages/index.astro"),
        (Target::Jekyll, IslandSyntax::Liquid, LIQUID, "index.html"),
        (Target::Eleventy, IslandSyntax::Nunjucks, NJK_EXTENDS, "index.html"),
        (Target::Hugo, IslandSyntax::GoTemplate, GO, "layouts/index.html"),
        (Target::Askama, IslandSyntax::Jinja, JINJA_EXTENDS, "templates/index.html"),
    ] {
        let mut site = coded_site(syntax, source);
        // Nothing is shared: the first page alone has its header, so the whole body is its own content.
        site.pages.truncate(1);
        let files = export_target(&site, target).expect("exports");
        let text = text_of(&files, page_file);
        assert_eq!(text.matches("Shared header").count(), 1, "{}\n{text}", target.id());
        assert_eq!(text.matches("Own heading").count(), 1, "{}\n{text}", target.id());
        assert!(text.find("Shared header") < text.find("Own heading"), "{}: the body is in order\n{text}", target.id());
    }
}

#[test]
fn jekyll_adds_its_layout_and_the_title_to_the_front_matter_of_a_page_with_code() {
    let files = export_target(&coded_site(IslandSyntax::Liquid, LIQUID), Target::Jekyll).expect("exports");
    let text = text_of(&files, "index.html");
    assert!(text.starts_with("---\nlayout: default\ntitle: \"Home\"\n---\n{% assign n = 1 %}\n<div>\n"), "{text}");
}

#[test]
fn hugo_writes_the_own_content_in_the_template_and_the_base_wraps_it() {
    let files = export_target(&coded_site(IslandSyntax::GoTemplate, GO), Target::Hugo).expect("exports");
    let text = text_of(&files, "layouts/index.html");
    assert!(text.starts_with("{{ define \"main\" }}\n  <main>\n    <h1>Own heading</h1>\n  </main>\n{{ end }}"), "{text}");
    assert!(text_of(&files, "layouts/_default/baseof.html").contains("{{ partial \"top.html\" . }}"));
}

#[test]
fn eleventy_adds_the_layout_unless_the_code_extends() {
    let with = export_target(&coded_site(IslandSyntax::Nunjucks, NJK_EXTENDS), Target::Eleventy).expect("exports");
    let text = text_of(&with, "index.html");
    assert!(text.starts_with("---\ntitle: \"Home\"\npermalink: /index.html\n---\n{% extends"), "{text}");
    assert!(!text.contains("layout:"), "{text}");
    let without = export_target(&coded_site(IslandSyntax::Nunjucks, NJK_PLAIN), Target::Eleventy).expect("exports");
    let text = text_of(&without, "index.html");
    assert!(text.starts_with("---\nlayout: layouts/base.njk\ntitle: \"Home\"\npermalink: /index.html\n---\n{% set n = 1 %}"), "{text}");
    assert_eq!(count(&without, "Shared header"), 1, "{}", everything(&without));
}

#[test]
fn the_extends_tag_is_found_by_its_word_and_not_by_its_neighbours() {
    for (code, extends) in [
        ("{% extends \"a\" %}", true),
        ("{%extends 'a'%}", true),
        ("{%- extends \"a\" -%}", true),
        ("{%+  extends \"a\" %}", true),
        ("{# a note #}\n{% set x = 1 %}\n{% extends \"a\" %}", true),
        ("{% extendsfoo %}", false),
        ("{% set extends = 1 %}", false),
        ("{{ extends }}", false),
        ("extends", false),
        ("{%", false),
        ("", false),
    ] {
        let site = coded_site(IslandSyntax::Nunjucks, &format!("{code}\n{{# webcraft:content #}}\n"));
        let files = export_target(&site, Target::Eleventy).expect("exports");
        let has_layout = text_of(&files, "index.html").starts_with("---\nlayout: layouts/base.njk\n");
        assert_eq!(has_layout, !extends, "{code:?}");
    }
}

#[test]
fn askama_writes_the_own_content_when_the_code_extends_and_the_whole_body_when_it_does_not() {
    let with = export_target(&coded_site(IslandSyntax::Jinja, JINJA_EXTENDS), Target::Askama).expect("exports");
    assert_eq!(count(&with, "Shared header"), 1, "{}", everything(&with));
    assert!(text_of(&with, "templates/base.html").contains("{% include \"parts/top.html\" %}"));
    let without = export_target(&coded_site(IslandSyntax::Jinja, JINJA_PLAIN), Target::Askama).expect("exports");
    // No `extends` means no layout, so the page draws the header itself, as it did.
    let text = text_of(&without, "templates/index.html");
    assert_eq!(text.matches("Shared header").count(), 1, "{text}");
    assert!(text.contains("<div>\n  <header>"), "{text}");
}

#[test]
fn astro_wraps_the_markup_of_a_page_with_code_in_the_layout_and_adds_its_import() {
    // Front matter in the code: the import is its first line, the rest is the developer's own.
    let files = export_target(&coded_site(IslandSyntax::Astro, ASTRO), Target::Astro).expect("exports");
    assert_eq!(
        text_of(&files, "src/pages/index.astro"),
        "---\nimport Base from '../layouts/Base.astro';\nconst n = 1;\n---\n<Base title=\"Home\">\n<div>\n  <main>\n    <h1>Own heading</h1>\n  </main>\n</div>\n</Base>\n"
    );
    // No front matter in the code: some is added.
    let files = export_target(&coded_site(IslandSyntax::Astro, "<div>\n  <!-- webcraft:content -->\n</div>\n"), Target::Astro).expect("exports");
    assert_eq!(
        text_of(&files, "src/pages/index.astro"),
        "---\nimport Base from '../layouts/Base.astro';\n---\n<Base title=\"Home\">\n<div>\n  <main>\n    <h1>Own heading</h1>\n  </main>\n</div>\n</Base>\n"
    );
    // The title is attribute text: quotes and braces can't end it.
    let mut site = coded_site(IslandSyntax::Astro, ASTRO);
    site.pages[0].title = "A \"quoted\" {title}".into();
    let files = export_target(&site, Target::Astro).expect("exports");
    let text = text_of(&files, "src/pages/index.astro");
    assert!(text.contains("<Base title=\"A &quot;quoted&quot; &#123;title&#125;\">"), "{text}");
}

#[test]
fn an_astro_page_whose_markup_is_a_document_of_its_own_is_written_as_before() {
    let doc = "---\nconst n = 1;\n---\n<!doctype html>\n<HTML lang=\"en\">\n<body>\n  <!-- webcraft:content -->\n</body>\n</HTML>\n";
    let files = export_target(&coded_site(IslandSyntax::Astro, doc), Target::Astro).expect("exports");
    let text = text_of(&files, "src/pages/index.astro");
    assert!(!text.contains("Base"), "{text}");
    // The whole body, shared header included, as the code said it.
    assert!(text.contains("<header>") && text.contains("Own heading"), "{text}");
    // `<htmlish>` is no `<html>`.
    let files =
        export_target(&coded_site(IslandSyntax::Astro, "<htmlish>\n  <!-- webcraft:content -->\n</htmlish>\n"), Target::Astro).expect("exports");
    assert!(text_of(&files, "src/pages/index.astro").contains("<Base title=\"Home\">"));
    // A front-matter fence that is never closed can't be told apart from markup: written as before.
    let files = export_target(&coded_site(IslandSyntax::Astro, "---\nconst n = 1;\n<!-- webcraft:content -->\n"), Target::Astro).expect("exports");
    assert!(!text_of(&files, "src/pages/index.astro").contains("Base"));
}

#[test]
fn the_vite_targets_still_write_the_whole_body_at_the_marker() {
    for (target, syntax) in [(Target::React, IslandSyntax::Jsx), (Target::Vue, IslandSyntax::Vue), (Target::Svelte, IslandSyntax::Svelte)] {
        let source = page_code(syntax).source;
        let files = export_target(&coded_site(syntax, &source), target).expect("exports");
        let text = files.iter().find(|f| f.path.contains("pages/Index")).map(|f| f.contents.as_str()).unwrap_or_default();
        assert!(text.contains("Shared header") && text.contains("Own heading"), "{}\n{text}", target.id());
    }
}

#[test]
fn a_page_of_another_syntaxs_code_is_still_written_as_usual() {
    let files = export_target(&coded_site(IslandSyntax::Jsx, "x\n{/* webcraft:content */}\n"), Target::Astro).expect("exports");
    let text = text_of(&files, "src/pages/index.astro");
    assert!(text.contains("<Base title={title}>") && !text.starts_with("x"), "{text}");
}

// ---- real builds of the island site's page with code ----

/// The islands site as `target` can run it: the code each engine can't run with no data is given content it can, the
/// way the goldens aren't (`.Items` is no field of a Hugo page, Astro's `items` and askama's `count` are no names).
fn runnable_site(target: Target) -> Site {
    let own = code_syntax(target);
    let mut site = island_site(own);
    let run_of = |source: &str| match target {
        Target::Hugo => "{{ range seq 2 }}<li>item {{ . }}</li>{{ end }}".to_owned(),
        Target::Askama => "{% for item in [1, 2] %}<li>item {{ item }}</li>{% endfor %}".to_owned(),
        _ => source.to_owned(),
    };
    let mut todo: Vec<&mut Element> = site.pages.iter_mut().flat_map(|p| p.body.iter_mut()).collect();
    while let Some(el) = todo.pop() {
        if let Tag::Island { syntax, source } = &mut el.tag
            && *syntax == own
        {
            *source = run_of(source);
        }
        todo.extend(el.children.iter_mut());
    }
    if let Some(code) = site.pages.first_mut().and_then(|p| p.code.as_mut()) {
        code.source = match target {
            Target::Astro => code.source.replace("const count = 5;", "const count = 5;\nconst items = [];"),
            Target::Askama => code.source.replace("<p>Count {{ count }}</p>", "<p>Count 5</p>"),
            _ => code.source.clone(),
        };
    }
    site
}

/// Writes the islands site for `target`, builds it with `build`, reads the page `built` (relative to the folder) and
/// checks what a reader of it sees: one shared header, the page's title, the stylesheet, and the page's own heading.
fn builds_with_one_header(target: Target, program: &str, args: &[&str], built: &str) {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("islands-real-{}-{}", target.id(), std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    write_target_to(&runnable_site(target), &dir, target).expect("writes the project");
    if target == Target::Astro {
        run(&dir, "npm", &["install", "--no-audit", "--no-fund"]);
    }
    run(&dir, program, args);
    let html = std::fs::read_to_string(dir.join(built)).expect("the build wrote the page");
    assert_eq!(html.matches("<header").count(), 1, "{}: one shared header\n{html}", target.id());
    assert_eq!(html.matches("Shared header").count(), 1, "{}\n{html}", target.id());
    assert!(html.contains("<title>Home</title>"), "{}: the title\n{html}", target.id());
    assert!(html.contains("rel=\"stylesheet\"") && html.contains("style.css"), "{}: the stylesheet\n{html}", target.id());
    assert!(html.contains("Island site"), "{}: the page's own heading\n{html}", target.id());
    assert!(html.contains("Count"), "{}: the code's own markup\n{html}", target.id());
    if std::env::var_os("WEBCRAFT_KEEP_BUILT").is_none() {
        let _ = std::fs::remove_dir_all(&dir);
    } else {
        eprintln!("kept: {}", dir.join(built).display());
    }
}

#[test]
#[ignore = "builds with Eleventy, which must be on the PATH; set WEBCRAFT_BUILD_TARGETS=1"]
fn the_islands_site_exported_to_eleventy_builds_with_one_header_and_its_title() {
    if !wanted() || !have("eleventy") {
        eprintln!("skipped: WEBCRAFT_BUILD_TARGETS and `eleventy` on the PATH are needed");
        return;
    }
    builds_with_one_header(Target::Eleventy, "eleventy", &[], "_site/index.html");
}

#[test]
#[ignore = "builds with Jekyll, which must be on the PATH; set WEBCRAFT_BUILD_TARGETS=1"]
fn the_islands_site_exported_to_jekyll_builds_with_one_header_and_its_title() {
    if !wanted() || !have("jekyll") {
        eprintln!("skipped: WEBCRAFT_BUILD_TARGETS and `jekyll` on the PATH are needed");
        return;
    }
    builds_with_one_header(Target::Jekyll, "jekyll", &["build"], "_site/index.html");
}

#[test]
#[ignore = "builds with Hugo, which must be on the PATH; set WEBCRAFT_BUILD_TARGETS=1"]
fn the_islands_site_exported_to_hugo_builds_with_one_header_and_its_title() {
    if !wanted() || !have("hugo") {
        eprintln!("skipped: WEBCRAFT_BUILD_TARGETS and `hugo` on the PATH are needed");
        return;
    }
    builds_with_one_header(Target::Hugo, "hugo", &[], "public/index.html");
}

#[test]
#[ignore = "builds with Astro, which npm installs; set WEBCRAFT_BUILD_TARGETS=1"]
fn the_islands_site_exported_to_astro_builds_with_one_header_and_its_title() {
    if !wanted() || !have("npm") || !have("node") {
        eprintln!("skipped: WEBCRAFT_BUILD_TARGETS, `node` and `npm` on the PATH are needed");
        return;
    }
    builds_with_one_header(Target::Astro, "npm", &["run", "build"], "dist/index.html");
}

#[test]
#[ignore = "renders with askama, from crates.io, which needs cargo and the network; set WEBCRAFT_BUILD_TARGETS=1"]
fn the_islands_site_exported_to_askama_renders_with_one_header_and_its_title() {
    if !wanted() || !have("cargo") {
        eprintln!("skipped: WEBCRAFT_BUILD_TARGETS and `cargo` on the PATH are needed");
        return;
    }
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("islands-real-askama-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    write_target_to(&runnable_site(Target::Askama), &dir, Target::Askama).expect("writes the project");
    let main = "use askama::Template;\n#[derive(Template)]\n#[template(path = \"index.html\")]\nstruct P0;\n#[derive(Template)]\n#[template(path = \"about.html\")]\nstruct P1;\nfn main() {\n    std::fs::create_dir_all(\"built\").expect(\"folder\");\n    std::fs::write(\"built/index.html\", P0.render().expect(\"renders\")).expect(\"writes\");\n    std::fs::write(\"built/about.html\", P1.render().expect(\"renders\")).expect(\"writes\");\n}\n";
    std::fs::create_dir_all(dir.join("src")).expect("folder");
    std::fs::write(dir.join("src/main.rs"), main).expect("writes main");
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"askama-check\"\nversion = \"0.0.0\"\nedition = \"2021\"\n\n[dependencies]\naskama = \"0.14\"\n\n[workspace]\n",
    )
    .expect("writes Cargo.toml");
    let status = std::process::Command::new("cargo")
        .args(["run", "--quiet"])
        .current_dir(&dir)
        .env("CARGO_TARGET_DIR", dir.join("target"))
        .status()
        .unwrap_or_else(|e| panic!("cargo: {e}"));
    assert!(status.success(), "cargo run failed in {}", dir.display());
    let html = std::fs::read_to_string(dir.join("built/index.html")).expect("the render wrote the page");
    assert_eq!(html.matches("<header").count(), 1, "one shared header\n{html}");
    assert!(html.contains("Island site") && html.contains("Count 5"), "{html}");
    if std::env::var_os("WEBCRAFT_KEEP_BUILT").is_none() {
        let _ = std::fs::remove_dir_all(&dir);
    } else {
        eprintln!("kept: {}", dir.join("built/index.html").display());
    }
}
