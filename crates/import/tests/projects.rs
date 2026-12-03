//! Opening React, Preact and Solid projects from their source (WC-14c2): hand-written projects under
//! `tests/projects/`, what each refusal and cap does, and that nothing panics on any text.
//!
//! The round trip of what WebCraft itself writes is in `project_roundtrip.rs`.

use std::path::{Path, PathBuf};

use proptest::prelude::*;
use webcraft_import::{FolderError, ImportReport, Opened, Skip, open_folder};
use webcraft_model::{Element, IslandSyntax, Page, Tag};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/projects").join(name)
}

fn read_file(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| e.to_string())
}

fn open(name: &str) -> Opened {
    open_folder(&fixture(name), read_file).expect("opens")
}

/// The tree of a page, one line per element: its tag (islands with their language and source), its name
/// and text, indented by depth.
fn outline(page: &Page) -> Vec<String> {
    fn line(el: &Element, depth: usize, out: &mut Vec<String>) {
        let tag = match &el.tag {
            Tag::Island { syntax, source } => format!("island {} {source:?}", syntax.name()),
            other => format!("{other:?}"),
        };
        let name = if el.name.is_empty() { String::new() } else { format!(" [{}]", el.name) };
        let text = el.text.as_ref().map_or(String::new(), |t| format!(" {t:?}"));
        out.push(format!("{}{tag}{name}{text}", "  ".repeat(depth)));
        for kid in &el.children {
            line(kid, depth + 1, out);
        }
    }
    let mut out = Vec::new();
    for el in &page.body {
        line(el, 0, &mut out);
    }
    out
}

fn whats(report: &ImportReport) -> Vec<String> {
    report.items.iter().map(|i| format!("{}: {}", i.page, i.what)).collect()
}

// ---- the fixture projects ----

#[test]
fn a_vite_react_tsx_app_opens_with_its_code_kept() {
    let (site, report, skipped) = open("vite-react-tsx");
    assert_eq!(skipped, Vec::new());
    // The name is the package's; the title and language are the shell's `index.html`.
    assert_eq!((site.name.as_str(), site.lang.as_str()), ("vite-react-tsx", "en"));
    assert_eq!(site.pages.len(), 1);
    let page = &site.pages[0];
    assert_eq!((page.slug.as_str(), page.title.as_str()), ("index", "Fixture app"));
    assert_eq!(
        outline(page),
        [
            "Main [Home]",
            "  Heading(1) [Title] \"Fixture app\"",
            "  P [Intro] \"A page with code in it.\"",
            // `<Card>` was followed: its section is here, holding what the tag held.
            "  Section [Card]",
            "    P \"Inside a card.\"",
            // An event handler: the element as a whole.
            "  island TSX \"<button className=\\\"counter\\\" onClick={() => setCount(count + 1)}>\\n  Clicked {count} times\\n</button>\"",
            "  Ul [Tips]",
            // An expression among the children: just it, and the list stays an element.
            "    island TSX \"{tips.map((tip) => (\\n  <li key={tip}>{tip}</li>\\n))}\"",
            "  island TSX \"{open && <p className=\\\"more\\\">More.</p>}\"",
            "  island TSX \"<button onClick={() => setOpen(!open)}>Toggle</button>\"",
        ]
    );
    // The page's own code is the file, minus the imports of what was followed and of the stylesheet, with the
    // markup replaced by the marker where it was.
    let code = page.code.as_ref().expect("page code");
    assert_eq!(code.syntax, IslandSyntax::Tsx);
    assert_eq!(
        code.source,
        "import { useState } from \"react\";\n\nconst tips = [\"Draw\", \"Export\", \"Own\"];\n\nexport default function Home() {\n  const [count, setCount] = useState<number>(0);\n  const [open, setOpen] = useState<boolean>(false);\n  return (\n    {/* webcraft:content */}\n  );\n}\n"
    );
    assert_eq!(code.marker_lines(), 1);
    // Styles come from the stylesheet the page imports (`src/style.css`), through the HTML importer.
    let home = &page.body[0];
    assert!(matches!(&home.layout, webcraft_model::Layout::Stack(s) if s.gap == 16.0 && s.padding == [24.0; 4]), "{:?}", home.layout);
    assert_eq!(home.children[0].style.font_size, Some(32.0));
    // The report names each piece of code once, and what the model can't hold of the rest.
    let what = whats(&report);
    assert_eq!(what.iter().filter(|w| w.contains("TSX code")).count(), 4, "{what:?}");
    assert!(report.items.iter().all(|i| i.page == "src/pages/index.tsx"), "{what:?}");
    assert!(webcraft_model::content_ok(&site).is_ok() && webcraft_model::code_ok(&site).is_ok());
}

#[test]
fn a_next_style_app_folder_routes_its_pages_by_their_folders() {
    let (site, report, skipped) = open("next-app");
    assert_eq!(skipped, Vec::new());
    let slugs: Vec<&str> = site.pages.iter().map(|p| p.slug.as_str()).collect();
    // `app/page.tsx` is the home page; a route group (`(marketing)`) is no part of the name; `blog/archive`
    // is flattened; the layout and `blog/[id]` are no pages.
    assert_eq!(slugs, ["index", "about", "blog-archive", "pricing"]);
    assert_eq!(
        outline(&site.pages[0]),
        ["Header [Hero]", "  Heading(1) \"Next-style app\"", "Main", "  Heading(2) \"Welcome\"", "  P \"The home page of a Next-style app.\""]
    );
    assert!(site.pages.iter().all(|p| p.code.is_none()), "a page of nothing but markup and followed components has no code");
    let what = whats(&report);
    assert_eq!(
        what,
        ["app/blog/archive/page.tsx: the route of \"app/blog/archive/page.tsx\"", "app/blog/[id]/page.tsx: the file \"app/blog/[id]/page.tsx\"",]
    );
    assert!(report.items[0].why.contains("flattened to \"blog-archive\"") && report.items[1].why.contains("dynamic route"));
}

#[test]
fn a_preact_app_reads_class_and_keeps_its_hooks() {
    let (site, report, _) = open("preact-app");
    let page = &site.pages[0];
    assert_eq!(
        outline(page),
        [
            "Main [Home]",
            "  Heading(1) \"Preact app\"",
            // Text and code in one paragraph: no place for inline code yet, so the whole paragraph is code.
            "  island JSX \"<p>Hello, {name}!</p>\"",
            "  island JSX \"<input value={name} onInput={(e) => setName(e.target.value)} />\"",
            "  A { href: Url(\"/about.html\") } [Link] \"About\"",
        ]
    );
    let code = page.code.as_ref().expect("page code");
    assert_eq!(code.syntax, IslandSyntax::Jsx);
    assert!(code.source.starts_with("import { useState } from \"preact/hooks\";") && code.source.contains("{/* webcraft:content */}"));
    assert_eq!(whats(&report).len(), 2);
}

#[test]
fn a_solid_app_is_solid_jsx_and_keeps_its_for() {
    let (site, report, _) = open("solid-app");
    let page = &site.pages[0];
    assert_eq!(page.code.as_ref().map(|c| c.syntax), Some(IslandSyntax::SolidJsx));
    let lines = outline(page);
    assert_eq!(lines[0], "Main [Home]");
    assert_eq!(lines[2], "  Ul");
    assert_eq!(lines[3], "    island Solid JSX \"<For each={items()}>{(item) => <li>{item}</li>}</For>\"");
    // `<label>` is in the model since WC-13a, but this one stands outside any form, so the importer leaves it out, as for HTML.
    assert!(whats(&report).iter().any(|w| w.contains("a label inside")), "{:?}", whats(&report));
}

#[test]
fn a_folder_that_is_no_project_is_read_as_html() {
    let golden = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../export/tests/golden");
    let pages: Vec<(String, String)> =
        ["about.html", "index.html"].iter().map(|n| ((*n).to_owned(), std::fs::read_to_string(golden.join(n)).expect("golden"))).collect();
    let css = std::fs::read_to_string(golden.join("style.css")).expect("golden");
    let (want, _) = webcraft_import::import(&pages, &css);
    let (site, report, _) = open_folder(&golden, read_file).expect("opens");
    assert_eq!(site, want);
    assert_eq!(report.items, Vec::new());
    // A `package.json` that names no framework doesn't make a project.
    let dir = Scratch::new("no-framework");
    dir.file("package.json", "{ \"name\": \"site\", \"dependencies\": { \"left-pad\": \"1\" } }");
    dir.file("index.html", "<title>Home</title><p>Hi</p>");
    assert_eq!(dir.open().expect("opens").0.pages.len(), 1);
}

// ---- a project made on the spot ----

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("projects-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("makes the folder");
        Scratch(dir)
    }

    fn react(name: &str) -> Scratch {
        let dir = Scratch::new(name);
        dir.file("package.json", "{ \"name\": \"scratch\", \"dependencies\": { \"react\": \"^19.0.0\" } }");
        dir
    }

    fn file(&self, rel: &str, text: &str) {
        let path = self.0.join(rel);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("makes the folders");
        std::fs::write(path, text).expect("writes the file");
    }

    fn open(&self) -> Result<Opened, FolderError> {
        open_folder(&self.0, read_file)
    }

    fn page(&self, name: &str) -> Page {
        let (site, ..) = self.open().expect("opens");
        site.pages.into_iter().find(|p| p.slug == name).unwrap_or_else(|| panic!("no page {name}"))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const HOME: &str = "export default function Home() {\n  return <main><p>Hi</p></main>;\n}\n";

// ---- what is a page, and what a page is ----

#[test]
fn a_file_that_cannot_be_parsed_is_skipped_with_oxcs_first_message_and_the_rest_open() {
    let dir = Scratch::react("parse-error");
    dir.file("src/pages/index.tsx", HOME);
    dir.file("src/pages/broken.tsx", "export default function Broken( { return <p>; }\n");
    let (site, report, _) = dir.open().expect("opens");
    assert_eq!(site.pages.iter().map(|p| p.slug.as_str()).collect::<Vec<_>>(), ["index"]);
    assert_eq!(report.items.len(), 1);
    assert_eq!(report.items[0].page, "src/pages/broken.tsx");
    assert!(report.items[0].why.contains("can't be read as JSX (") && report.items[0].why.contains("skipped"), "{:?}", report.items);
}

#[test]
fn twenty_thousand_levels_of_nesting_are_refused_and_reported_not_a_crash() {
    for (i, nested) in
        ["<div>".repeat(20_000), "(".repeat(20_000), "[".repeat(20_000), "{".repeat(20_000), "<>".repeat(20_000)].into_iter().enumerate()
    {
        let dir = Scratch::react(&format!("deep-{i}"));
        dir.file("src/pages/index.tsx", HOME);
        dir.file("src/pages/deep.tsx", &format!("export default function Deep() {{ return {nested}; }}\n"));
        let (site, report, _) = dir.open().expect("opens");
        assert_eq!(site.pages.iter().map(|p| p.slug.as_str()).collect::<Vec<_>>(), ["index"], "case {i}");
        assert!(
            report.items.iter().any(|it| it.page == "src/pages/deep.tsx" && it.why.contains("nests more than 256 brackets deep")),
            "{:?}",
            report.items
        );
    }
}

#[test]
fn a_page_that_returns_no_jsx_or_exports_no_function_is_skipped_and_one_with_several_returns_is_one_island() {
    let dir = Scratch::react("returns");
    dir.file("src/pages/index.tsx", HOME);
    dir.file("src/pages/legacy.js", "export default function Legacy() { return <main><p>Old</p></main>; }\n");
    dir.file("src/pages/none.tsx", "export default function None() { return null; }\n");
    dir.file("src/pages/nodefault.tsx", "export function Named() { return <p>x</p>; }\n");
    dir.file(
        "src/pages/early.tsx",
        "export default function Early({ ready }: { ready: boolean }) {\n  if (!ready) return null;\n  return <main><p>Ready</p></main>;\n}\n",
    );
    let (site, report, _) = dir.open().expect("opens");
    assert_eq!(site.pages.iter().map(|p| p.slug.as_str()).collect::<Vec<_>>(), ["index", "early", "legacy"]);
    assert_eq!(outline(site.pages.iter().find(|p| p.slug == "legacy").expect("legacy")), ["Main", "  P \"Old\""]);
    let early = site.pages.iter().find(|p| p.slug == "early").expect("early");
    assert_eq!(outline(early), ["island TSX \"<main><p>Ready</p></main>\""]);
    assert!(early.code.as_ref().is_some_and(|c| c.source.contains("if (!ready) return null;") && c.marker_lines() == 1));
    let what = whats(&report);
    assert!(what.iter().any(|w| w.starts_with("src/pages/none.tsx")) && what.iter().any(|w| w.starts_with("src/pages/nodefault.tsx")), "{what:?}");
}

#[test]
fn a_dynamic_route_is_skipped_and_reported_and_names_that_are_no_pages_say_so() {
    let dir = Scratch::react("routes");
    dir.file("src/pages/index.tsx", HOME);
    dir.file("src/pages/[id].tsx", HOME);
    dir.file("src/pages/[...all].tsx", HOME);
    dir.file("src/pages/blog/[slug].tsx", HOME);
    dir.file("src/pages/_app.tsx", HOME);
    dir.file("src/pages/api/hello.js", "export default function handler() { return 1; }\n");
    dir.file("src/pages/about/index.tsx", HOME);
    dir.file("src/pages/BlogPost.tsx", HOME);
    dir.file("src/pages/blog/post.tsx", HOME);
    dir.file("src/pages/has space.tsx", HOME);
    let (site, report, _) = dir.open().expect("opens");
    assert_eq!(site.pages.iter().map(|p| p.slug.as_str()).collect::<Vec<_>>(), ["index", "about", "blog-post"]);
    let what = whats(&report);
    for dynamic in ["src/pages/[id].tsx", "src/pages/[...all].tsx", "src/pages/blog/[slug].tsx"] {
        assert!(what.iter().any(|w| w.starts_with(&format!("{dynamic}: "))), "{dynamic} in {what:?}");
    }
    assert!(what.iter().any(|w| w.starts_with("src/pages/has space.tsx")), "{what:?}");
    // `blog/post` and `BlogPost` are both `blog-post`: the second to be read is refused.
    assert!(report.items.iter().any(|i| i.why.contains("another file is already the page \"blog-post\"")), "{:?}", report.items);
}

#[test]
fn a_project_with_no_page_files_is_an_error_of_its_own() {
    let dir = Scratch::react("empty");
    dir.file("src/main.tsx", HOME);
    assert_eq!(dir.open().err(), Some(FolderError::NoProjectPages));
}

// ---- components ----

#[test]
fn components_are_followed_from_default_and_named_exports_and_index_files() {
    let dir = Scratch::react("components");
    dir.file(
        "src/pages/index.tsx",
        "import Shell from \"../Shell\";\nimport { Note } from \"../components\";\nimport Plain from \"../components/Plain.jsx\";\n\nexport default function Home() {\n  return (\n    <Shell>\n      <Note />\n      <Plain />\n    </Shell>\n  );\n}\n",
    );
    dir.file(
        "src/Shell.tsx",
        "export default function Shell({ children }: { children: React.ReactNode }) {\n  return <main><h1>Shell</h1>{children}</main>;\n}\n",
    );
    dir.file("src/components/index.tsx", "export const Note = () => <aside><p>A note</p></aside>;\n");
    dir.file("src/components/Plain.jsx", "export default function Plain(props) { return <><p>One</p><p>Two</p></>; }\n");
    let page = dir.page("index");
    assert_eq!(outline(&page), ["Main [Shell]", "  Heading(1) \"Shell\"", "  Aside [Note]", "    P \"A note\"", "  P \"One\"", "  P \"Two\""]);
    assert!(page.code.is_none(), "every import was of a followed component: {:?}", page.code);
}

#[test]
fn a_component_that_takes_props_or_holds_code_or_comes_from_a_package_is_an_island() {
    let dir = Scratch::react("islands");
    dir.file(
        "src/pages/index.tsx",
        "import Card from \"../Card\";\nimport Live from \"../Live\";\nimport Icon from \"some-icons\";\nimport * as Ui from \"../Ui\";\n\nexport default function Home() {\n  return (\n    <main>\n      <Card title=\"x\" />\n      <Live />\n      <Icon name=\"star\" />\n      <Ui.Button>Go</Ui.Button>\n      <Missing />\n      <p>Plain</p>\n    </main>\n  );\n}\n",
    );
    dir.file("src/Card.tsx", "export default function Card() { return <section><p>Card</p></section>; }\n");
    dir.file("src/Live.tsx", "export default function Live() { return <section>{new Date().getFullYear()}</section>; }\n");
    dir.file("src/Ui.tsx", "export const Button = () => <button>b</button>;\n");
    let page = dir.page("index");
    assert_eq!(
        outline(&page),
        [
            "Main",
            "  island TSX \"<Card title=\\\"x\\\" />\"",
            "  island TSX \"<Live />\"",
            "  island TSX \"<Icon name=\\\"star\\\" />\"",
            "  island TSX \"<Ui.Button>Go</Ui.Button>\"",
            "  island TSX \"<Missing />\"",
            "  P \"Plain\"",
        ]
    );
    // The imports those islands need stay in the page's code.
    let code = page.code.expect("page code");
    for import in
        ["import Card from \"../Card\";", "import Live from \"../Live\";", "import Icon from \"some-icons\";", "import * as Ui from \"../Ui\";"]
    {
        assert!(code.source.contains(import), "{import} in {}", code.source);
    }
}

#[test]
fn a_component_cycle_is_an_island_and_so_is_one_too_deep() {
    let dir = Scratch::react("cycle");
    dir.file("src/pages/index.tsx", "import A from \"../A\";\nexport default function Home() { return <main><A /></main>; }\n");
    dir.file("src/A.tsx", "import B from \"./B\";\nexport default function A() { return <div><B /></div>; }\n");
    dir.file("src/B.tsx", "import A from \"./A\";\nexport default function B() { return <div><A /></div>; }\n");
    assert_eq!(outline(&dir.page("index")), ["Main", "  island TSX \"<A />\""]);

    // A chain of 20 components: past sixteen the chain is code, so every component above it holds code too,
    // and the tag at the top is the island.
    let deep = Scratch::react("chain");
    deep.file("src/pages/index.tsx", "import C0 from \"../C0\";\nexport default function Home() { return <main><C0 /></main>; }\n");
    for n in 0..20 {
        let inner = if n == 19 { "<p>End</p>".to_owned() } else { format!("<C{} />", n + 1) };
        let import = if n == 19 { String::new() } else { format!("import C{} from \"./C{}\";\n", n + 1, n + 1) };
        deep.file(&format!("src/C{n}.tsx"), &format!("{import}export default function C{n}() {{ return <div>{inner}</div>; }}\n"));
    }
    assert_eq!(outline(&deep.page("index")), ["Main", "  island TSX \"<C0 />\""]);
    // Fifteen levels is fine.
    let ok = Scratch::react("chain-ok");
    ok.file("src/pages/index.tsx", "import C0 from \"../C0\";\nexport default function Home() { return <main><C0 /></main>; }\n");
    for n in 0..15 {
        let inner = if n == 14 { "<p>End</p>".to_owned() } else { format!("<C{} />", n + 1) };
        let import = if n == 14 { String::new() } else { format!("import C{} from \"./C{}\";\n", n + 1, n + 1) };
        ok.file(&format!("src/C{n}.tsx"), &format!("{import}export default function C{n}() {{ return <div>{inner}</div>; }}\n"));
    }
    assert_eq!(outline(&ok.page("index")).last().map(String::as_str), Some("                                P \"End\""));
}

#[test]
fn components_that_fan_out_stop_at_the_limit_instead_of_running_for_ever() {
    // Twelve components each using the next one ten times: 10^12 elements if they were all made.
    let dir = Scratch::react("fan-out");
    dir.file("src/pages/index.tsx", "import F0 from \"../F0\";\nexport default function Home() { return <main><F0 /></main>; }\n");
    for n in 0..12 {
        let (import, inner) = if n == 11 {
            (String::new(), "<p>x</p>".to_owned())
        } else {
            (format!("import F{} from \"./F{}\";\n", n + 1, n + 1), format!("<F{} />", n + 1).repeat(10))
        };
        dir.file(&format!("src/F{n}.tsx"), &format!("{import}export default function F{n}() {{ return <div>{inner}</div>; }}\n"));
    }
    let started = std::time::Instant::now();
    let (site, report, _) = dir.open().expect("opens");
    assert!(started.elapsed() < std::time::Duration::from_secs(60), "took {:?}", started.elapsed());
    assert_eq!(site.pages.len(), 1);
    assert!(report.items.iter().any(|i| i.what == "the end of the page"), "{:?}", report.items);
    assert!(webcraft_model::content_ok(&site).is_ok());
}

#[test]
fn a_component_used_several_times_is_followed_each_time_with_the_children_it_was_given() {
    let dir = Scratch::react("slot");
    dir.file(
        "src/pages/index.tsx",
        "import Box from \"../Box\";\nexport default function Home() { return <main><Box><p>One</p></Box><Box /><Box><p>Two</p><p>Three</p></Box></main>; }\n",
    );
    dir.file("src/Box.jsx", "export default function Box(props) { return <div className=\"box\">{props.children}</div>; }\n");
    assert_eq!(
        outline(&dir.page("index")),
        ["Main", "  Div [Box]", "    P \"One\"", "  Div [Box]", "  Div [Box]", "    P \"Two\"", "    P \"Three\""]
    );
}

#[test]
fn stylesheets_are_read_in_import_order_once_each() {
    let dir = Scratch::react("styles");
    dir.file(
        "src/pages/index.tsx",
        "import \"../a.css\";\nimport \"../b.css\";\nimport Side from \"../Side\";\nexport default function Home() { return <main><Side /></main>; }\n",
    );
    dir.file(
        "src/Side.tsx",
        "import \"./b.css\";\nimport \"./c.css\";\nexport default function Side() { return <aside className=\"side\"><p>s</p></aside>; }\n",
    );
    dir.file("src/a.css", ".side { background-color: #ff0000; font-size: 1.25rem; }\n");
    dir.file("src/b.css", ".side { background-color: #00ff00; }\n");
    dir.file("src/c.css", "main { display: flex; gap: 8px; }\n");
    let page = dir.page("index");
    // `a.css`, `b.css`, then `c.css`: where `a` and `b` differ the later one wins, and each file counts once.
    let side = &page.body[0].children[0];
    assert_eq!(side.style.background, Some(webcraft_model::Paint::Colour(webcraft_model::Colour::rgb(0, 255, 0))), "{side:?}");
    assert_eq!(side.style.font_size, Some(20.0));
    assert!(matches!(page.body[0].layout, webcraft_model::Layout::Stack(_)), "c.css made main a row");
    assert!(page.code.is_none(), "stylesheet imports and followed components are no code");
}

#[test]
fn a_tailwind_project_reads_its_classes_as_the_html_importer_does() {
    let dir = Scratch::react("tailwind");
    dir.file(
        "src/pages/index.tsx",
        "import \"../index.css\";\nexport default function Home() { return <main className=\"flex flex-col gap-4 p-6 md:flex-row\"><p className=\"text-lg\">x</p></main>; }\n",
    );
    dir.file("src/index.css", "@import \"tailwindcss\";\n");
    let (site, report, _) = dir.open().expect("opens");
    let main = &site.pages[0].body[0];
    assert!(
        matches!(&main.layout, webcraft_model::Layout::Stack(s) if s.direction == webcraft_model::Direction::Column && s.gap == 16.0 && s.padding == [24.0; 4]),
        "{:?}",
        main.layout
    );
    assert!(main.at.values().any(|o| o.layout.is_some()), "the md: variant is a breakpoint: {:?}", main.at);
    assert_eq!(site.breakpoints.len(), 1);
    assert_eq!(report.items.iter().filter(|i| i.why.contains("kept as code")).count(), 0, "{:?}", report.items);
}

// ---- what is never read ----

#[test]
fn node_modules_dot_folders_and_links_are_never_read() {
    let dir = Scratch::react("never");
    dir.file(
        "src/pages/index.tsx",
        "import Hidden from \"../.hidden/Hidden\";\nimport Dep from \"../node_modules/dep/Dep\";\nimport Out from \"../../outside/Out\";\nexport default function Home() { return <main><Hidden /><Dep /><Out /></main>; }\n",
    );
    dir.file(".hidden/Hidden.tsx", "export default function Hidden() { return <p>hidden</p>; }\n");
    dir.file("node_modules/dep/Dep.tsx", "export default function Dep() { return <p>dep</p>; }\n");
    dir.file("src/pages/node_modules/inner.tsx", HOME);
    dir.file("src/pages/.dot/inner.tsx", HOME);
    #[cfg(unix)]
    {
        dir.file("real/Linked.tsx", "export default function Linked() { return <p>linked</p>; }\n");
        std::os::unix::fs::symlink(dir.0.join("real"), dir.0.join("src/linked")).expect("links a folder");
        std::os::unix::fs::symlink(dir.0.join("real/Linked.tsx"), dir.0.join("src/pages/link.tsx")).expect("links a file");
        dir.file(
            "src/pages/uses.tsx",
            "import Linked from \"../linked/Linked\";\nexport default function Uses() { return <main><Linked /></main>; }\n",
        );
    }
    let mut read = Vec::new();
    let (site, _, skipped) = open_folder(&dir.0, |p| {
        read.push(p.to_owned());
        read_file(p)
    })
    .expect("opens");
    for path in &read {
        let shown = path.display().to_string();
        assert!(
            !shown.contains("node_modules") && !shown.contains(".hidden") && !shown.contains(".dot") && !shown.contains("/real/"),
            "{shown} was read"
        );
    }
    let home = site.pages.iter().find(|p| p.slug == "index").expect("index");
    assert_eq!(outline(home), ["Main", "  island TSX \"<Hidden />\"", "  island TSX \"<Dep />\"", "  island TSX \"<Out />\""]);
    #[cfg(unix)]
    {
        assert!(skipped.iter().any(|s| s.name == "src/pages/link.tsx" && s.why == Skip::SymbolicLink), "{skipped:?}");
        assert!(skipped.iter().any(|s| s.name == "src/linked/Linked.tsx" && s.why == Skip::SymbolicLink), "{skipped:?}");
        let uses = site.pages.iter().find(|p| p.slug == "uses").expect("uses");
        assert_eq!(outline(uses), ["Main", "  island TSX \"<Linked />\""]);
    }
    #[cfg(not(unix))]
    let _ = skipped;
}

#[test]
fn a_file_over_the_limit_is_not_read() {
    let dir = Scratch::react("big");
    dir.file("src/pages/index.tsx", HOME);
    let big = format!(
        "export default function Big() {{ return <p>{}</p>; }}\n",
        "x".repeat(usize::try_from(webcraft_import::MAX_PROJECT_FILE_BYTES).unwrap_or(0))
    );
    dir.file("src/pages/big.tsx", &big);
    let (site, _, skipped) = dir.open().expect("opens");
    assert_eq!(site.pages.len(), 1);
    assert_eq!(skipped, vec![webcraft_import::Skipped { name: "src/pages/big.tsx".into(), why: Skip::FileTooBig }]);
    assert_eq!(Skip::FileTooBig.english(), Some("the file is too big, not read"));
}

#[test]
fn a_piece_of_code_over_the_limit_is_left_out_and_said() {
    let dir = Scratch::react("island-cap");
    let long = "x".repeat(webcraft_model::MAX_ISLAND_BYTES + 1);
    dir.file("src/pages/index.tsx", &format!("export default function Home() {{ return <main><p>Hi</p>{{\"{long}\".length}}</main>; }}\n"));
    let (site, report, _) = dir.open().expect("opens");
    assert_eq!(outline(&site.pages[0]), ["Main", "  P \"Hi\""]);
    assert!(report.items.iter().any(|i| i.why.contains("a piece of code may hold")), "{:?}", report.items);
    assert!(webcraft_model::code_ok(&site).is_ok());
}

// ---- nothing panics ----

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn any_text_as_a_tsx_page_opens_or_is_skipped_never_a_crash(text in "(?s).{0,400}") {
        let dir = Scratch::react("any");
        dir.file("src/pages/index.tsx", &text);
        match dir.open() {
            Ok((site, ..)) => {
                prop_assert!(webcraft_model::content_ok(&site).is_ok());
                prop_assert!(webcraft_model::code_ok(&site).is_ok());
            }
            Err(e) => prop_assert_eq!(e, FolderError::NoProjectPages),
        }
    }

    #[test]
    fn any_jsx_ish_text_as_a_page_gives_a_site_that_passes_the_rules(
        body in prop::collection::vec(prop::sample::select(vec![
            "<p>a</p>", "<div>", "</div>", "{x}", "{\" \"}", "<A />", "<b onClick={f}>", "</b>", "<>", "</>", "text &amp; more", "{y && <i/>}", "<ul>", "</ul>",
            "<li>", "</li>", "<img src=\"a.png\" alt=\"\" />", "<a href=\"/x\">", "</a>", "{...p}", "<h1 className=\"t\">", "</h1>",
        ]), 0..30)
    ) {
        let dir = Scratch::react("jsxish");
        dir.file("src/pages/index.tsx", &format!("export default function P() {{ return <main>{}</main>; }}\n", body.concat()));
        if let Ok((site, ..)) = dir.open() {
            prop_assert!(webcraft_model::content_ok(&site).is_ok());
            prop_assert!(webcraft_model::code_ok(&site).is_ok());
        }
    }
}
