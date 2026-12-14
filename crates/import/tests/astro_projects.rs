//! Opening Astro projects from their source (WC-14d2): hand-written projects under `tests/projects/`, what each
//! refusal and cap does, and that nothing panics on any text.
//!
//! The round trip of what WebCraft itself writes is in `project_roundtrip.rs`.

use std::path::{Path, PathBuf};

use proptest::prelude::*;
use webcraft_import::{FolderError, ImportReport, Opened, open_folder};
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

/// The report's lines that are not the one every island gets.
fn other_than_code(report: &ImportReport) -> Vec<String> {
    report.items.iter().filter(|i| !i.why.starts_with("kept as code")).map(|i| format!("{}: {} ({})", i.page, i.what, i.why)).collect()
}

fn slugs(site: &webcraft_model::Site) -> Vec<&str> {
    site.pages.iter().map(|p| p.slug.as_str()).collect()
}

// ---- the fixture projects ----
// ---- a project made on the spot ----

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str, manifest: &str) -> Scratch {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("astro-projects-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("makes the folder");
        let scratch = Scratch(dir);
        scratch.file("package.json", manifest);
        scratch
    }

    fn astro(name: &str) -> Scratch {
        Scratch::new(name, "{ \"name\": \"scratch\", \"dependencies\": { \"astro\": \"^7.0.0\" } }")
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

const ASTRO_HOME: &str = "<main><p>Hi</p></main>\n";

const BASE: &str = concat!(
    "---\nconst { title } = Astro.props;\n---\n",
    "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<title>{title}</title>\n",
    "<link rel=\"stylesheet\" href=\"/style.css\">\n</head>\n<body>\n<slot />\n</body>\n</html>\n",
);

const PAGE_OF_BASE: &str =
    "---\nimport Base from '../layouts/Base.astro';\nconst title = \"Hello\";\n---\n<Base title={title}>\n  <main><p>Hi</p></main>\n</Base>\n";

// ---- the fixture projects ----

#[test]
fn an_astro_app_opens_with_its_layout_followed_and_its_code_kept() {
    let (site, report, skipped) = open("astro-app");
    assert_eq!(skipped, Vec::new());
    assert_eq!((site.name.as_str(), site.lang.as_str()), ("astro-app", "en"));
    // `_partial.astro` is left out silently; `[slug].astro`, the Markdown page and the endpoint are said.
    assert_eq!(slugs(&site), ["index", "about"]);
    let home = &site.pages[0];
    // The layout's `<title>{title}</title>` and the page's `const title` gave the title.
    assert_eq!(home.title, "Home");
    assert_eq!(
        outline(home),
        [
            "Header [Site header]",
            "  A { href: Url(\"/\") } \"Home\"",
            "Main [Home]",
            "  Heading(1) \"Astro app\"",
            "  Ul",
            // An expression with markup inside is one island, quotes and braces and all.
            "    island Astro \"{items.map(i => <li>{i}</li>)}\"",
            // Text mixed with code makes the whole element one island, an apostrophe in its text included.
            "  island Astro \"<p>it's {x}</p>\"",
            "  island Astro \"<Counter client:load />\"",
        ]
    );
    // The layout's import and the `const` that was only a prop are gone; what the islands use stays; the layout's
    // tag is no code (export writes it), and the tag's children are the marker.
    let code = home.code.as_ref().expect("page code");
    assert_eq!(code.syntax, IslandSyntax::Astro);
    assert_eq!(
        code.source,
        "---\nimport Counter from '../components/Counter.jsx';\nconst items = [\"One\", \"Two\"];\nconst x = 5;\n---\n  <!-- webcraft:content -->\n\n"
    );
    assert_eq!(outline(&site.pages[1]), ["Header [Site header]", "  A { href: Url(\"/\") } \"Home\"", "P \"About us.\""]);
    assert_eq!(site.pages[1].title, "About");
    assert!(site.pages[1].code.is_none());
    // The scoped style of the page is in the stylesheet, and said once.
    let rest = other_than_code(&report);
    assert_eq!(rest.iter().filter(|w| w.contains("its styles now apply to the whole site")).count(), 1, "{rest:?}");
    for said in ["src/pages/[slug].astro: the file", "src/pages/data.ts: the file", "src/pages/blog/post.md: the file"] {
        assert!(rest.iter().any(|w| w.starts_with(said)), "{said} in {rest:?}");
    }
    assert!(
        rest.iter().any(|w| w.contains("a dynamic route"))
            && rest.iter().any(|w| w.contains("an endpoint"))
            && rest.iter().any(|w| w.contains("a Markdown page"))
    );
    assert!(!rest.iter().any(|w| w.contains("_partial")), "{rest:?}");
    assert_eq!(report.items.iter().filter(|i| i.what.contains("Astro code")).count(), 3, "{:?}", whats(&report));
    assert!(webcraft_model::content_ok(&site).is_ok() && webcraft_model::code_ok(&site).is_ok());
}

#[test]
fn an_astro_project_that_also_uses_react_reads_astro_and_keeps_the_react_component_as_code() {
    let (site, report, skipped) = open("astro-react");
    assert_eq!(skipped, Vec::new());
    assert_eq!(slugs(&site), ["index"]);
    assert_eq!(outline(&site.pages[0]), ["Main", "  Heading(1) \"With React\"", "  island Astro \"<Counter client:load />\""]);
    let code = site.pages[0].code.as_ref().expect("page code");
    assert!(code.source.contains("import Counter from '../components/Counter.jsx';"), "{}", code.source);
    let rest = other_than_code(&report);
    assert_eq!(rest.len(), 1, "{rest:?}");
    assert!(
        rest[0].starts_with("package.json: the other frameworks the project uses (React)") && rest[0].contains("only Astro source is read"),
        "{rest:?}"
    );
}

#[test]
fn astro_comes_before_every_other_framework() {
    let dir = Scratch::new(
        "frameworks",
        "{ \"name\": \"mixed\", \"dependencies\": { \"react\": \"^19\", \"vue\": \"^3\", \"svelte\": \"^5\", \"astro\": \"^7\" } }",
    );
    dir.file("src/pages/index.astro", ASTRO_HOME);
    dir.file("src/pages/other.vue", "<template><main /></template>\n");
    let (site, report, _) = dir.open().expect("opens");
    assert_eq!(slugs(&site), ["index"]);
    assert!(report.items[0].what.contains("Svelte, Vue, React") && report.items[0].why.contains("only Astro source is read"), "{:?}", report.items);
    // No `src/App`: with no page there is nothing to open.
    let none = Scratch::astro("no-app");
    none.file("src/App.astro", ASTRO_HOME);
    assert_eq!(none.open().err(), Some(FolderError::NoProjectPages));
}

#[test]
fn files_that_start_with_an_underscore_are_left_out_silently_and_the_other_kinds_are_said() {
    let dir = Scratch::astro("routes");
    dir.file("src/pages/index.astro", ASTRO_HOME);
    dir.file("src/pages/_hidden.astro", ASTRO_HOME);
    dir.file("src/pages/_private/inner.astro", ASTRO_HOME);
    dir.file("src/pages/_notes.md", "# x\n");
    dir.file("src/pages/api/docs.astro", ASTRO_HOME);
    dir.file("src/pages/a.mdx", "# x\n");
    dir.file("src/pages/b.html", "<p>x</p>\n");
    dir.file("src/pages/c.js", "export const GET = () => {};\n");
    dir.file("src/pages/[...rest].astro", ASTRO_HOME);
    dir.file("src/pages/blog/[id].md", "# x\n");
    dir.file("src/pages/photo.png", "x");
    let (site, report, _) = dir.open().expect("opens");
    // Astro has no `api` folder rule: `api/docs.astro` is a page, named by its path.
    assert_eq!(slugs(&site), ["index", "api-docs"]);
    let said: Vec<&str> = report.items.iter().map(|i| i.page.as_str()).collect();
    for page in
        ["src/pages/a.mdx", "src/pages/b.html", "src/pages/c.js", "src/pages/[...rest].astro", "src/pages/blog/[id].md", "src/pages/api/docs.astro"]
    {
        assert!(said.contains(&page), "{page} in {said:?}");
    }
    for never in ["_hidden", "_private", "_notes", "photo"] {
        assert!(!said.iter().any(|p| p.contains(never)), "{never} in {said:?}");
    }
}

// ---- the reader ----

#[test]
fn expressions_with_markup_in_them_end_where_javascript_says() {
    let dir = Scratch::astro("expressions");
    dir.file(
        "src/pages/index.astro",
        concat!(
            "---\nconst a = true;\n---\n",
            "<main>\n",
            "  {a && <p>it's {a ? 'x}' : \"y\"} here</p>}\n",
            "  <p>don't {a}</p>\n",
            "  {a ? <><b>x</b></> : <br />}\n",
            "  {/* a comment */}\n",
            "  <p>{\"a } string\"}</p>\n",
            "  <p>{/}/.test('x')}</p>\n",
            "  {[1, 2].map(n => <li class={`n${n}`}>{`}${n}`}</li>)}\n",
            "</main>\n",
        ),
    );
    let (_, report, _) = dir.open().expect("opens");
    assert_eq!(whats(&report).iter().filter(|w| !w.contains("Astro code")).count(), 0, "{:?}", whats(&report));
    let page = dir.page("index");
    assert_eq!(
        outline(&page),
        [
            "Main",
            "  island Astro \"{a && <p>it's {a ? 'x}' : \\\"y\\\"} here</p>}\"",
            "  island Astro \"<p>don't {a}</p>\"",
            "  island Astro \"{a ? <><b>x</b></> : <br />}\"",
            // A string literal is text, and braces of comments only are nothing.
            "  P \"a } string\"",
            "  P",
            "    island Astro \"{/}/.test('x')}\"",
            "  island Astro \"{[1, 2].map(n => <li class={`n${n}`}>{`}${n}`}</li>)}\"",
        ]
    );
}

#[test]
fn attributes_that_are_not_text_make_the_element_an_island_and_the_rest_stay_elements() {
    let dir = Scratch::astro("kinds");
    dir.file(
        "src/pages/index.astro",
        concat!(
            "<main>\n",
            "  <a href=\"/x\" class='k' data-n=3 hidden title=\"{not code}\">static</a>\n",
            "  <p class={c}>value</p>\n",
            "  <p {...rest}>spread</p>\n",
            "  <p {id}>shorthand</p>\n",
            "  <p class:list={[a]}>list</p>\n",
            "  <p set:html={h} />\n",
            "  <p set:text=\"t\" />\n",
            "  <p define:vars={{ a }}>vars</p>\n",
            "  <p class=`a ${b}`>template</p>\n",
            "  <Comp client:visible />\n",
            "  <Comp title=\"x\" />\n",
            "  <Foo.Bar />\n",
            "  <my-element>custom</my-element>\n",
            "  <script>console.log('hi');</script>\n",
            "  <slot />\n",
            "  <slot name=\"x\" />\n",
            "</main>\n",
        ),
    );
    let lines = outline(&dir.page("index"));
    assert!(lines[1].starts_with("  A { href: Url(\"/x\") }"), "{lines:?}");
    for source in [
        "<p class={c}>value</p>",
        "<p {...rest}>spread</p>",
        "<p {id}>shorthand</p>",
        "<p class:list={[a]}>list</p>",
        "<p set:html={h} />",
        "<p set:text=\\\"t\\\" />",
        "<p define:vars={{ a }}>vars</p>",
        "<p class=`a ${b}`>template</p>",
        "<Comp client:visible />",
        "<Comp title=\\\"x\\\" />",
        "<Foo.Bar />",
        "<my-element>custom</my-element>",
        "<script>console.log('hi');</script>",
        // `<slot />` is the slot only in a component being followed.
        "<slot />",
        "<slot name=\\\"x\\\" />",
    ] {
        let want = format!("  island Astro \"{source}\"");
        assert!(lines.contains(&want), "{want} in {lines:?}");
    }
}

#[test]
fn is_raw_content_is_text_and_a_fragment_stands_for_its_children() {
    let dir = Scratch::astro("raw");
    dir.file(
        "src/pages/index.astro",
        "---\nconst a = 1;\n---\n<main>\n  <p is:raw>{a} and {b}</p>\n  <>\n    <p>in a fragment</p>\n  </>\n</main>\n",
    );
    let page = dir.page("index");
    assert_eq!(outline(&page), ["Main", "  P \"{a} and {b}\"", "  P \"in a fragment\""]);
    // Nothing in the markup is code, but the front matter is.
    assert!(page.code.as_ref().is_some_and(|c| c.source.contains("const a = 1;") && c.marker_lines() == 1));
}

#[test]
fn a_style_block_is_scoped_unless_global_and_one_that_cannot_be_read_stays_in_the_code() {
    let dir = Scratch::astro("styles");
    dir.file(
        "src/pages/index.astro",
        concat!(
            "<main class=\"a\"><p class=\"b\">x</p></main>\n",
            "<style>\n.a { display: flex; gap: 8px; }\n</style>\n",
            "<style is:global>\n.b { color: red; }\n</style>\n",
            "<style lang=\"scss\">\n.c { color: blue; }\n</style>\n",
            "<style>\n:global(body) { margin: 0; }\n</style>\n",
            "<style define:vars={{ c }}>\n.d { color: var(--c); }\n</style>\n",
            "<style is:inline>\n.e { color: green; }\n</style>\n",
        ),
    );
    let (site, report, _) = dir.open().expect("opens");
    let code = site.pages[0].code.as_ref().expect("page code");
    assert!(!code.source.contains(".a { display") && !code.source.contains(".b { color"), "{}", code.source);
    for kept in ["lang=\"scss\"", ":global(body)", "define:vars", "is:inline"] {
        assert!(code.source.contains(kept), "{kept} in {}", code.source);
    }
    assert_eq!(code.marker_lines(), 1);
    // Said once, for the scoped block only: `is:global` is no change.
    let rest = other_than_code(&report);
    assert_eq!(rest.iter().filter(|w| w.contains("now apply to the whole site")).count(), 1, "{rest:?}");
    for why in ["it is written in scss", "it uses `:global`", "`define:vars`", "`is:inline`"] {
        assert!(rest.iter().any(|w| w.contains(why) && w.contains("not read")), "{why} in {rest:?}");
    }
    assert!(matches!(&site.pages[0].body[0].layout, webcraft_model::Layout::Stack(_)));
}

// ---- layouts ----

#[test]
fn a_layout_is_followed_only_when_nothing_would_be_lost() {
    // The base: followed. Title from the prop, language and stylesheet from the head, `const` dropped.
    let dir = Scratch::astro("layout-ok");
    dir.file("src/layouts/Base.astro", BASE);
    dir.file("src/pages/index.astro", PAGE_OF_BASE);
    dir.file("public/style.css", "main { display: flex; }\n");
    let (site, report, _) = dir.open().expect("opens");
    assert_eq!(site.pages[0].title, "Hello");
    assert_eq!(outline(&site.pages[0]), ["Main", "  P \"Hi\""]);
    assert!(site.pages[0].code.is_none());
    assert!(matches!(&site.pages[0].body[0].layout, webcraft_model::Layout::Stack(_)), "stylesheet read: {:?}", report.items);
    // The `main` was drawn by the page, not named for the layout.
    assert!(site.pages[0].body[0].name.is_empty(), "{:?}", site.pages[0].body[0].name);

    // Each of these keeps the page's tag an island, the layout's import in the page's code, and loses nothing.
    let layouts: [(&str, &str); 7] = [
        ("style that can't be read", "<style lang=\"scss\">\nbody { color: red; }\n</style>\n"),
        ("code of its own", "---\nconst { title } = Astro.props;\nconst year = 2026;\n---\n"),
        ("props with a default", "---\nconst { title = \"x\" } = Astro.props;\n---\n"),
        ("script in the head", ""),
        ("class on html", ""),
        ("expression in the body", ""),
        ("prop elsewhere", ""),
    ];
    for (what, extra) in layouts {
        let dir = Scratch::astro("layout-keep");
        let base = match what {
            "style that can't be read" => format!("{BASE}{extra}"),
            "code of its own" | "props with a default" => BASE.replacen("---\nconst { title } = Astro.props;\n---\n", extra, 1),
            "script in the head" => BASE.replacen("</head>", "<script>1</script>\n</head>", 1),
            "class on html" => BASE.replacen("<html lang=\"en\">", "<html lang=\"en\" class=\"dark\">", 1),
            "expression in the body" => BASE.replacen("<slot />", "<p>{title}</p>\n<slot />", 1),
            _ => BASE.replacen("<title>{title}</title>", "<title>{title} | Site</title>", 1),
        };
        dir.file("src/layouts/Base.astro", &base);
        dir.file("src/pages/index.astro", PAGE_OF_BASE);
        let page = dir.page("index");
        assert_eq!(outline(&page), ["island Astro \"<Base title={title}>\\n  <main><p>Hi</p></main>\\n</Base>\""], "{what}");
        let code = page.code.expect("page code");
        assert!(code.source.contains("import Base from") && code.source.contains("const title = \"Hello\";"), "{what}: {}", code.source);
    }
}

#[test]
fn a_layout_that_renames_its_title_prop_is_followed() {
    // WC-33: `const { title: heading } = Astro.props;`, the title `{heading}`, the tag still says `title`.
    let base = BASE.replacen("const { title }", "const { title: heading }", 1).replacen("<title>{title}</title>", "<title>{heading}</title>", 1);
    for (what, page) in [
        ("a string", "---\nimport Base from '../layouts/Base.astro';\n---\n<Base title=\"Hello\">\n  <main><p>Hi</p></main>\n</Base>\n"),
        ("a const", PAGE_OF_BASE),
    ] {
        let dir = Scratch::astro("layout-renamed");
        dir.file("src/layouts/Base.astro", &base);
        dir.file("src/pages/index.astro", page);
        let (site, report, _) = dir.open().expect("opens");
        assert_eq!(site.pages[0].title, "Hello", "{what}");
        assert_eq!(outline(&site.pages[0]), ["Main", "  P \"Hi\""], "{what}");
        assert!(site.pages[0].code.is_none(), "{what}: {:?}", site.pages[0].code);
        assert!(!report.items.iter().any(|i| i.what == "its layout"), "{what}: {:?}", report.items);
    }

    // Two props, one renamed: the tag's name is what is matched, not the layout's own.
    let dir = Scratch::astro("layout-renamed-two");
    dir.file(
        "src/layouts/Base.astro",
        &BASE.replacen("const { title }", "const { lede, title: heading, }", 1).replacen("<title>{title}</title>", "<title>{heading}</title>", 1),
    );
    dir.file("src/pages/index.astro", "---\nimport Base from '../layouts/Base.astro';\n---\n<Base lede=\"x\" title=\"Hello\"><p>Hi</p></Base>\n");
    assert_eq!(dir.page("index").title, "Hello");

    // The tag giving the layout's own name for it gives a prop the layout doesn't take.
    let dir = Scratch::astro("layout-renamed-wrong");
    dir.file("src/layouts/Base.astro", &base);
    dir.file("src/pages/index.astro", "---\nimport Base from '../layouts/Base.astro';\n---\n<Base heading=\"Hello\"><p>Hi</p></Base>\n");
    let (site, report, _) = dir.open().expect("opens");
    assert!(outline(&site.pages[0])[0].starts_with("island Astro"), "{:?}", outline(&site.pages[0]));
    assert!(whats(&report).iter().any(|w| w.ends_with(": its layout")), "{:?}", report.items);
    assert!(report.items.iter().any(|i| i.why.contains("`heading`, a prop it doesn't take")), "{:?}", report.items);
}

#[test]
fn a_layout_that_is_not_followed_says_why() {
    // WC-33: one layout (or tag) for each reason; each keeps the page as code and says why in the report.
    let page_with = |tag: &str| format!("---\nimport Base from '../layouts/Base.astro';\nconst title = \"Hello\";\n---\n{tag}<p>Hi</p></Base>\n");
    let cases: [(&str, String, String, &str); 9] = [
        (
            "code of its own",
            BASE.replacen("const { title } = Astro.props;\n", "const { title } = Astro.props;\nconst year = 2026;\n", 1),
            page_with("<Base title={title}>"),
            "it holds code of its own",
        ),
        ("a default", BASE.replacen("const { title }", "const { title = \"x\" }", 1), page_with("<Base title={title}>"), "a default"),
        (
            "a prop beside text in the title",
            BASE.replacen("<title>{title}</title>", "<title>{title} | Site</title>", 1),
            page_with("<Base title={title}>"),
            "somewhere other than alone in its <title>",
        ),
        (
            "a prop in the body",
            BASE.replacen("<slot />", "<p>{title}</p>\n<slot />", 1),
            page_with("<Base title={title}>"),
            "somewhere other than alone in its <title>",
        ),
        ("no slot", BASE.replacen("<slot />", "<p>x</p>", 1), page_with("<Base title={title}>"), "no `<slot />`"),
        ("two slots", BASE.replacen("<slot />", "<slot />\n<slot />", 1), page_with("<Base title={title}>"), "2 places"),
        ("a directive", BASE.to_owned(), page_with("<Base title={title} client:load>"), "an attribute that is code"),
        ("a prop it doesn't take", BASE.to_owned(), page_with("<Base title={title} lede=\"x\">"), "`lede`, a prop it doesn't take"),
        ("a name the page doesn't set", BASE.to_owned(), page_with("<Base title={nowhere}>"), "isn't text the page sets"),
    ];
    for (what, layout, page, why) in cases {
        let dir = Scratch::astro("layout-why");
        dir.file("src/layouts/Base.astro", &layout);
        dir.file("src/pages/index.astro", &page);
        let (site, report, _) = dir.open().expect("opens");
        assert!(outline(&site.pages[0])[0].starts_with("island Astro \"<Base "), "{what}: {:?}", outline(&site.pages[0]));
        let lines: Vec<&str> = report.items.iter().filter(|i| i.what == "its layout").map(|i| i.why.as_str()).collect();
        assert_eq!(lines.len(), 1, "{what}: {:?}", report.items);
        assert!(lines[0].starts_with("it wasn't followed, so the page stays code: ") && lines[0].contains(why), "{what}: {lines:?}");
    }

    // A tag of a component that is no layout gets no such line.
    let dir = Scratch::astro("not-a-layout");
    dir.file("src/components/Card.astro", "<div class=\"card\"><slot /></div>\n");
    dir.file("src/pages/index.astro", "---\nimport Card from '../components/Card.astro';\n---\n<Card><p>Hi</p></Card>\n");
    let (_, report, _) = dir.open().expect("opens");
    assert!(!report.items.iter().any(|i| i.what == "its layout"), "{:?}", report.items);
}

#[test]
fn a_prop_that_is_not_text_keeps_the_layout_an_island_and_a_const_used_elsewhere_stays() {
    let dir = Scratch::astro("props");
    dir.file("src/layouts/Base.astro", BASE);
    for (name, page) in [
        ("computed", "---\nimport Base from '../layouts/Base.astro';\nconst title = \"a\" + \"b\";\n---\n<Base title={title}><p>x</p></Base>\n"),
        ("unknown", "---\nimport Base from '../layouts/Base.astro';\n---\n<Base title={nowhere}><p>x</p></Base>\n"),
        ("flag", "---\nimport Base from '../layouts/Base.astro';\n---\n<Base title><p>x</p></Base>\n"),
        ("event", "---\nimport Base from '../layouts/Base.astro';\n---\n<Base title=\"a\" client:load><p>x</p></Base>\n"),
    ] {
        dir.file(&format!("src/pages/{name}.astro"), page);
    }
    let (site, ..) = dir.open().expect("opens");
    for page in &site.pages {
        assert!(outline(page)[0].starts_with("island Astro \"<Base "), "{}: {:?}", page.slug, outline(page));
        assert!(page.code.as_ref().is_some_and(|c| c.source.contains("import Base")), "{}", page.slug);
    }

    // Used by a piece of code too: the layout is followed, the `const` stays.
    let used = Scratch::astro("props-used");
    used.file("src/layouts/Base.astro", BASE);
    used.file(
        "src/pages/index.astro",
        "---\nimport Base from '../layouts/Base.astro';\nconst title = \"Hello\";\n---\n<Base title={title}><h1>{title}</h1></Base>\n",
    );
    let page = used.page("index");
    assert_eq!(page.title, "Hello");
    assert_eq!(outline(&page), ["Heading(1)", "  island Astro \"{title}\""]);
    let code = page.code.expect("page code");
    assert_eq!(code.source, "---\nconst title = \"Hello\";\n---\n<!-- webcraft:content -->");
}

#[test]
fn a_component_whose_style_cannot_be_read_is_an_island_so_the_block_is_not_lost() {
    let dir = Scratch::astro("component-style");
    dir.file(
        "src/pages/index.astro",
        "---\nimport Plain from '../Plain.astro';\nimport Fancy from '../Fancy.astro';\nimport Live from '../Live.astro';\n---\n<main><Plain /><Fancy /><Live /></main>\n",
    );
    dir.file("src/Plain.astro", "<p class=\"p\">plain</p>\n<style>\n.p { color: red; }\n</style>\n");
    dir.file("src/Fancy.astro", "<p class=\"f\">fancy</p>\n<style lang=\"scss\">\n.f { color: blue; }\n</style>\n");
    dir.file("src/Live.astro", "---\nconst now = Date.now();\n---\n<p>live</p>\n");
    let page = dir.page("index");
    assert_eq!(outline(&page), ["Main", "  P [P] \"plain\"", "  island Astro \"<Fancy />\"", "  island Astro \"<Live />\""]);
    let code = page.code.expect("page code");
    assert!(code.source.contains("import Fancy") && code.source.contains("import Live") && !code.source.contains("import Plain"), "{}", code.source);
}

#[test]
fn a_page_that_is_a_whole_document_is_skipped_and_a_cycle_is_an_island() {
    let dir = Scratch::astro("document");
    dir.file("src/pages/index.astro", ASTRO_HOME);
    dir.file("src/pages/full.astro", "<!doctype html>\n<html><head><title>x</title></head><body><p>x</p></body></html>\n");
    dir.file("src/pages/loop.astro", "---\nimport A from '../A.astro';\n---\n<main><A /></main>\n");
    dir.file("src/A.astro", "---\nimport B from './B.astro';\n---\n<div><B /></div>\n");
    dir.file("src/B.astro", "---\nimport A from './A.astro';\n---\n<div><A /></div>\n");
    let (site, report, _) = dir.open().expect("opens");
    assert_eq!(slugs(&site), ["index", "loop"]);
    assert!(report.items.iter().any(|i| i.page == "src/pages/full.astro" && i.why.contains("whole document")), "{:?}", report.items);
    assert_eq!(outline(&site.pages[1]), ["Main", "  island Astro \"<A />\""]);
}

// ---- refusals and caps ----

#[test]
fn what_cannot_be_read_is_skipped_with_the_reason_and_the_rest_opens() {
    let dir = Scratch::astro("refusals");
    dir.file("src/pages/index.astro", ASTRO_HOME);
    for (name, text, said) in [
        ("open", "<p>{a</p>", "never closed"),
        ("string", "<p>{'a}</p>", "never closed"),
        ("expr", "<p>{a b}</p>", "can't be read"),
        ("empty", "<p>{}</p>", "can't be read"),
        ("attr", "<p class={a +}>x</p>", "can't be read"),
        ("tag", "<p>{a && <b>x</i>}</p>", "doesn't close"),
        ("inner", "<p>{a && <b>x}</p>", "doesn't close"),
        ("fence", "---\nconst a = 1;\n<p>x</p>\n", "no closing `---`"),
        ("front", "---\nconst = ;\n---\n<p>x</p>\n", "front matter can't be read"),
        ("brace", "<p>{{{{</p>", "never closed"),
    ] {
        dir.file(&format!("src/pages/{name}.astro"), text);
        let (site, report, _) = dir.open().expect("opens");
        assert_eq!(slugs(&site), ["index"], "{name}");
        let item = report.items.iter().find(|i| i.page == format!("src/pages/{name}.astro")).unwrap_or_else(|| panic!("{name}: {:?}", report.items));
        assert!(item.why.contains(said) && item.why.contains("skipped"), "{name}: {:?}", item.why);
        std::fs::remove_file(dir.0.join(format!("src/pages/{name}.astro"))).expect("removes its own file");
    }
}

#[test]
fn deep_nesting_is_refused_and_reported_not_a_crash() {
    let dir = Scratch::astro("deep");
    dir.file("src/pages/index.astro", ASTRO_HOME);
    dir.file("src/pages/elements.astro", &"<div>".repeat(20_000));
    dir.file("src/pages/braces.astro", &format!("<p>{}</p>", "{{{{".repeat(5_000)));
    dir.file("src/pages/inside.astro", &format!("<p>{{{}</p>", "a && <b>".repeat(5_000)));
    dir.file("src/pages/templates.astro", &format!("<p>{{{}</p>", "`${".repeat(5_000)));
    let (site, report, _) = dir.open().expect("opens");
    assert_eq!(slugs(&site), ["index"]);
    for page in ["elements", "braces", "inside", "templates"] {
        let file = format!("src/pages/{page}.astro");
        assert!(report.items.iter().any(|i| i.page == file && i.why.contains("skipped")), "{page}: {:?}", report.items);
    }
}

// ---- nothing panics ----

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn any_text_as_an_astro_page_opens_or_is_skipped_never_a_crash(text in "(?s).{0,400}") {
        let dir = Scratch::astro("any");
        dir.file("src/pages/index.astro", &text);
        match dir.open() {
            Ok((site, ..)) => {
                prop_assert!(webcraft_model::content_ok(&site).is_ok());
                prop_assert!(webcraft_model::code_ok(&site).is_ok());
            }
            Err(e) => prop_assert_eq!(e, FolderError::NoProjectPages),
        }
    }

    #[test]
    fn any_markup_ish_text_as_an_astro_page_gives_a_site_that_passes_the_rules(
        body in prop::collection::vec(prop::sample::select(vec![
            "<p>a</p>", "<div>", "</div>", "{x}", "{a && <b>it's</b>}", "{`${a}`}", "{'}'}", "{/* c */}", "<A />", "<A b={c} />", "<b class:list={f}>",
            "</b>", "<slot />", "<>", "</>", "<ul>", "</ul>", "<li set:html={h}>", "</li>", "<img src=\"a.png\" alt=\"\" />", "<a href=\"/x\">",
            "</a>", "<!-- c -->", "<script>", "</script>", "<style>", "</style>", "<p is:raw>", "text &amp; more", "<br>", "---\n",
        ]), 0..30)
    ) {
        let dir = Scratch::astro("ish");
        dir.file("src/pages/index.astro", &format!("{}\n", body.concat()));
        if let Ok((site, ..)) = dir.open() {
            prop_assert!(webcraft_model::content_ok(&site).is_ok());
            prop_assert!(webcraft_model::code_ok(&site).is_ok());
        }
    }
}
