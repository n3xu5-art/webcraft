//! TSX as a code syntax in export (`docs/design.md` §12.5, WC-14c1): the React and Solid targets write a
//! TypeScript project when the site holds TSX code and a JavaScript one otherwise, a TypeScript project
//! writes JSX code as it is too, and every other target keeps TSX code as a comment and reports it.
//!
//! The golden folders are `tests/golden/islands-tsx/<target>`; bless with `WEBCRAFT_BLESS=1 cargo test -p
//! webcraft-export --test tsx` and read every file.

use std::path::PathBuf;

use webcraft_export::html::Syntax;
use webcraft_export::targets::{KeptCode, Target, export_report, export_target, kept_code};
use webcraft_export::{OutFile, Styles, site_ir, write_target_to};
use webcraft_model::{Element, IslandSyntax, PageCode, Tag};

mod common;
use common::{files_under, holds_verbatim, page, paths, site, tsx_island_sources, tsx_site};

/// The two TypeScript flavours: the target, and the TSX syntax its project is written for.
const FLAVOURS: [(Target, IslandSyntax); 2] = [(Target::React, IslandSyntax::Tsx), (Target::Solid, IslandSyntax::SolidTsx)];

fn text_of<'a>(files: &'a [OutFile], path: &str) -> &'a str {
    files.iter().find(|f| f.path == path).map_or_else(|| panic!("no file {path} in {:?}", paths(files)), |f| f.contents.as_str())
}

fn everything(files: &[OutFile]) -> String {
    files.iter().filter(|f| !f.path.ends_with(".css")).map(|f| f.contents.as_str()).collect::<Vec<_>>().join("\n")
}

fn has(files: &[OutFile], path: &str) -> bool {
    files.iter().any(|f| f.path == path)
}

/// A site with one TSX island and nothing else of code.
fn one_island(syntax: IslandSyntax) -> webcraft_model::Site {
    let el = Element::new(Tag::Island { syntax, source: "<Counter />".into() }, "Counter");
    site(vec![page("index", "Home", vec![Element::new(Tag::Main, "").with_children(vec![el])])])
}

// ---- golden folders ----

#[test]
fn each_typescript_flavour_matches_its_golden_folder() {
    let bless = std::env::var_os("WEBCRAFT_BLESS").is_some();
    for (target, tsx) in FLAVOURS {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/islands-tsx").join(target.id());
        let site = tsx_site(tsx);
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
        assert_eq!(written, files_under(&dir), "{} writes the files its golden folder holds", target.id());
    }
}

// ---- the rule for what a syntax writes ----

#[test]
fn a_tsx_syntax_writes_its_jsx_twin_and_a_jsx_syntax_only_its_own() {
    assert!(Syntax::Tsx.writes(IslandSyntax::Tsx) && Syntax::Tsx.writes(IslandSyntax::Jsx));
    assert!(Syntax::Jsx.writes(IslandSyntax::Jsx) && !Syntax::Jsx.writes(IslandSyntax::Tsx));
    assert!(Syntax::SolidTsx.writes(IslandSyntax::SolidTsx) && Syntax::SolidTsx.writes(IslandSyntax::SolidJsx));
    assert!(Syntax::SolidJsx.writes(IslandSyntax::SolidJsx) && !Syntax::SolidJsx.writes(IslandSyntax::SolidTsx));
    // The two frameworks stay apart, and so does everything else.
    assert!(!Syntax::Tsx.writes(IslandSyntax::SolidTsx) && !Syntax::SolidTsx.writes(IslandSyntax::Jsx));
    assert!(!Syntax::Tsx.writes(IslandSyntax::Vue) && !Syntax::Html.writes(IslandSyntax::Tsx) && !Syntax::WebComponent.writes(IslandSyntax::Jsx));
    assert!(Syntax::Vue.writes(IslandSyntax::Vue) && Syntax::Askama.writes(IslandSyntax::Jinja) && Syntax::Hugo.writes(IslandSyntax::GoTemplate));
}

#[test]
fn a_tsx_syntax_writes_markup_exactly_as_its_jsx_twin() {
    for (jsx, tsx) in [(Syntax::Jsx, Syntax::Tsx), (Syntax::SolidJsx, Syntax::SolidTsx)] {
        for text in ["a {b} <c> \"d\" & e", "`x` ${y}", ""] {
            assert_eq!(jsx.escape(text), tsx.escape(text));
        }
        for name in ["class", "for", "tabindex", "srcset", "href"] {
            assert_eq!(jsx.attr_name(name), tsx.attr_name(name));
        }
        assert_eq!(jsx.void_end(), tsx.void_end());
        assert_eq!(jsx.root_attribute(), tsx.root_attribute());
        assert_eq!(jsx.island_placeholder(IslandSyntax::Vue), tsx.island_placeholder(IslandSyntax::Vue));
    }
    assert_eq!(Syntax::Tsx.attr_name("class"), "className");
    assert_eq!(Syntax::SolidTsx.attr_name("class"), "class");
}

// ---- the projects ----

#[test]
fn react_writes_a_typescript_project_for_tsx_code() {
    let site = tsx_site(IslandSyntax::Tsx);
    let files = export_target(&site, Target::React).expect("exports");
    for path in [
        "src/Layout.tsx",
        "src/pages/Index.tsx",
        "src/pages/About.tsx",
        "tsconfig.json",
        "package.json",
        "vite.config.js",
        "index.html",
        "about.html",
    ] {
        assert!(has(&files, path), "{path} in {:?}", paths(&files));
    }
    assert!(!files.iter().any(|f| f.path.ends_with(".jsx")), "no .jsx file: {:?}", paths(&files));
    let package = text_of(&files, "package.json");
    for name in ["\"typescript\": \"^", "\"@types/react\": \"^", "\"@types/react-dom\": \"^", "\"@vitejs/plugin-react\"", "\"vite\""] {
        assert!(package.contains(name), "{name} in {package}");
    }
    let tsconfig = text_of(&files, "tsconfig.json");
    for want in ["\"strict\": true", "\"jsx\": \"react-jsx\"", "\"noEmit\": true", "\"moduleResolution\": \"bundler\""] {
        assert!(tsconfig.contains(want), "{want} in {tsconfig}");
    }
    assert!(!tsconfig.contains("jsxImportSource"), "{tsconfig}");
    // Every import and the module script of each page's entry name .tsx.
    assert!(text_of(&files, "index.html").contains("import Page from \"/src/pages/Index.tsx\";"));
    assert!(text_of(&files, "about.html").contains("import Page from \"/src/pages/About.tsx\";"));
    assert!(!text_of(&files, "index.html").contains(".jsx"));
    // The page code is the page, the TSX island and the JSX island are written as they are.
    let page = text_of(&files, "src/pages/Index.tsx");
    let (tsx, jsx) = tsx_island_sources(IslandSyntax::Tsx);
    assert!(page.contains("useState<number>(0)") && page.contains("{ label }: { label: string }"), "{page}");
    assert!(holds_verbatim(page, tsx) && holds_verbatim(page, jsx), "{page}");
    assert!(!page.contains("webcraft:"), "{page}");
    // Nothing of the site is left behind: the report is empty.
    let (_, report) = export_report(&site, Target::React, Styles::Plain).expect("exports");
    assert!(report.kept_code.is_empty(), "{:?}", report.kept_code);
}

#[test]
fn solid_writes_a_typescript_project_for_solid_tsx_code() {
    let site = tsx_site(IslandSyntax::SolidTsx);
    let files = export_target(&site, Target::Solid).expect("exports");
    for path in ["src/Layout.tsx", "src/pages/Index.tsx", "src/pages/About.tsx", "tsconfig.json", "package.json"] {
        assert!(has(&files, path), "{path} in {:?}", paths(&files));
    }
    assert!(!files.iter().any(|f| f.path.ends_with(".jsx")), "no .jsx file: {:?}", paths(&files));
    let package = text_of(&files, "package.json");
    assert!(package.contains("\"typescript\": \"^") && package.contains("\"@solidjs/vite-plugin\""), "{package}");
    assert!(!package.contains("@types/react"), "Solid has no React types\n{package}");
    let tsconfig = text_of(&files, "tsconfig.json");
    for want in [
        "\"strict\": true",
        "\"jsx\": \"preserve\"",
        "\"jsxImportSource\": \"@solidjs/web\"",
        "\"noEmit\": true",
        "\"moduleResolution\": \"bundler\"",
    ] {
        assert!(tsconfig.contains(want), "{want} in {tsconfig}");
    }
    assert!(text_of(&files, "index.html").contains("import { render } from \"@solidjs/web\";\nimport Page from \"/src/pages/Index.tsx\";"));
    let page = text_of(&files, "src/pages/Index.tsx");
    let (tsx, jsx) = tsx_island_sources(IslandSyntax::SolidTsx);
    assert!(page.contains("createSignal<number>(0)"), "{page}");
    assert!(holds_verbatim(page, tsx) && holds_verbatim(page, jsx), "{page}");
    let (_, report) = export_report(&site, Target::Solid, Styles::Plain).expect("exports");
    assert!(report.kept_code.is_empty(), "{:?}", report.kept_code);
}

#[test]
fn a_single_tsx_island_or_page_code_makes_the_project_typescript() {
    for (target, tsx) in FLAVOURS {
        // An island alone, anywhere in the tree.
        let files = export_target(&one_island(tsx), target).expect("exports");
        assert!(has(&files, "tsconfig.json") && has(&files, "src/pages/Index.tsx"), "{}: {:?}", target.id(), paths(&files));
        // Page code alone.
        let mut only_code = tsx_site(tsx);
        only_code.pages[0].body[1].children.retain(|el| !matches!(el.tag, Tag::Island { .. }) && !matches!(el.tag, Tag::Ul));
        let files = export_target(&only_code, target).expect("exports");
        assert!(has(&files, "tsconfig.json") && has(&files, "src/pages/Index.tsx"), "{}: {:?}", target.id(), paths(&files));
        // A JSX island and JSX page code alone do not.
        let mut jsx_only = tsx_site(tsx);
        jsx_only.pages[0].code = None;
        jsx_only.pages[0].body[1].children.retain(|el| !matches!(&el.tag, Tag::Island { syntax, .. } if *syntax == tsx));
        let files = export_target(&jsx_only, target).expect("exports");
        assert!(!has(&files, "tsconfig.json") && has(&files, "src/pages/Index.jsx"), "{}: {:?}", target.id(), paths(&files));
        assert!(!text_of(&files, "package.json").contains("typescript"));
    }
}

#[test]
fn a_tsx_island_in_a_shared_part_is_a_tsx_component() {
    let shared = || Element::new(Tag::Island { syntax: IslandSyntax::Tsx, source: "<Nav items={nav as string[]} />".into() }, "Navigation");
    let main = |text: &str| Element::new(Tag::Main, "").with_children(vec![Element::new(Tag::P, "").with_text(text)]);
    let site = site(vec![page("index", "Home", vec![shared(), main("One")]), page("about", "About", vec![shared(), main("Two")])]);
    let files = export_target(&site, Target::React).expect("exports");
    assert!(has(&files, "src/components/Navigation.tsx"), "{:?}", paths(&files));
    assert!(holds_verbatim(text_of(&files, "src/components/Navigation.tsx"), "<Nav items={nav as string[]} />"));
    assert!(text_of(&files, "src/Layout.tsx").contains("import Navigation from \"./components/Navigation.tsx\";"));
}

#[test]
fn tailwind_adds_to_the_typescript_dev_dependencies() {
    let (files, _) = export_report(&tsx_site(IslandSyntax::Tsx), Target::React, Styles::Tailwind).expect("exports");
    let package = text_of(&files, "package.json");
    for name in ["\"typescript\"", "\"@types/react\"", "\"tailwindcss\"", "\"@tailwindcss/vite\""] {
        assert!(package.contains(name), "{name} in {package}");
    }
    assert!(has(&files, "tsconfig.json"));
}

#[test]
fn the_other_flavour_of_tsx_stays_a_comment_and_a_javascript_project() {
    // Solid TSX in React, and React's TSX in Solid: not theirs, so no TypeScript and a comment.
    for (target, tsx) in FLAVOURS {
        let other = if tsx == IslandSyntax::Tsx { IslandSyntax::SolidTsx } else { IslandSyntax::Tsx };
        let site = tsx_site(other);
        let files = export_target(&site, target).expect("exports");
        assert!(!has(&files, "tsconfig.json") && !files.iter().any(|f| f.path.ends_with(".tsx")), "{}: {:?}", target.id(), paths(&files));
        assert!(everything(&files).contains(&format!("webcraft: {} code kept in the site file", other.name())), "{}", target.id());
    }
}

#[test]
fn a_javascript_site_is_written_as_before() {
    for target in [Target::React, Target::Solid] {
        let mut s = tsx_site(if target == Target::React { IslandSyntax::Tsx } else { IslandSyntax::SolidTsx });
        s.pages[0].code = None;
        s.pages[0].body[1].children.retain(|el| !matches!(el.tag, Tag::Island { .. } if el.name == "Counter"));
        let files = export_target(&s, target).expect("exports");
        assert!(!has(&files, "tsconfig.json") && has(&files, "src/pages/Index.jsx") && has(&files, "src/Layout.jsx"), "{:?}", paths(&files));
        assert!(!everything(&files).contains("typescript") && !everything(&files).contains(".tsx"));
    }
}

// ---- the other targets ----

#[test]
fn every_other_target_keeps_tsx_code_as_a_comment_and_reports_it() {
    for (own, tsx) in FLAVOURS {
        let site = tsx_site(tsx);
        for target in Target::ALL.into_iter().filter(|t| *t != own) {
            let files = export_target(&site, target).expect("exports");
            let all = everything(&files);
            let (tsx_source, _) = tsx_island_sources(tsx);
            assert!(!holds_verbatim(&all, tsx_source), "{}: the {tsx:?} island is not written", target.id());
            let comment = target.syntax().island_placeholder(tsx);
            assert!(all.contains(&comment), "{}: {comment}", target.id());
            let ir = site_ir(&site).expect("builds");
            let kept = kept_code(&ir, target);
            let islands = kept.iter().filter(|k| matches!(k, KeptCode::Island { syntax, .. } if *syntax == tsx)).count();
            assert_eq!(islands, 1, "{}: {kept:?}", target.id());
            assert!(kept.iter().any(|k| matches!(k, KeptCode::PageCode { syntax, .. } if *syntax == tsx)), "{}: {kept:?}", target.id());
            // The page is the usual one.
            assert!(!all.contains("useState<number>") && !all.contains("createSignal<number>"), "{}", target.id());
        }
    }
}

#[test]
fn plain_html_writes_both_kinds_of_jsx_as_comments_and_reports_them() {
    let site = tsx_site(IslandSyntax::Tsx);
    let files = export_target(&site, Target::Html).expect("exports");
    let all = everything(&files);
    assert!(all.contains("<!-- webcraft: TSX code kept in the site file -->"), "{all}");
    assert!(all.contains("<!-- webcraft: JSX code kept in the site file -->"), "{all}");
    let (_, report) = export_report(&site, Target::Html, Styles::Plain).expect("exports");
    let sentences: Vec<String> = report.kept_code.iter().map(ToString::to_string).collect();
    assert_eq!(
        sentences,
        [
            "page \"index\" has TSX code around its content that this target doesn't use; the page is written as usual",
            "page \"index\" has a piece of TSX code that this target doesn't write; a comment stands where it was",
            "page \"index\" has a piece of JSX code that this target doesn't write; a comment stands where it was",
        ]
    );
}

#[test]
fn page_code_is_the_markers_and_the_markup_of_a_tsx_page() {
    // The marker is the JSX one for every JSX-family syntax, and the page code is checked as the rest are.
    let site = tsx_site(IslandSyntax::Tsx);
    let code = site.pages[0].code.as_ref().expect("page code");
    assert_eq!(code.marker_lines(), 1);
    let broken = PageCode { syntax: IslandSyntax::Tsx, source: "export default function Page() { return null; }".into() };
    assert!(webcraft_model::page_code_error(&broken).is_some());
}
