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
    Page { slug: slug.into(), title: title.into(), body, code: None, access: Default::default(), inputs: Vec::new(), item: None, feed: None }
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
/// the doctype in one case, and without the mark on a menu's link to its own page, which only the plain export and `serve` write: what two builds of one page may differ in without showing differently.
pub fn normalise(html: &str) -> String {
    // `&#34;` is how Hugo writes `"`; it is the same character as `&quot;`.
    let decoded = html.replace("&#123;", "{").replace("&#125;", "}").replace("&#34;", "&quot;");
    let folded = decoded.split_whitespace().collect::<Vec<_>>().join(" ");
    folded.replace("> <", "><").replace("> ", ">").replace(" <", "<").replace("<!DOCTYPE", "<!doctype").replace(" aria-current=\"page\"", "")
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
        role: Default::default(),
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
    banner.style = Style { background: token_paint("brand"), color: token_paint("page"), font_size: None, ..Default::default() };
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
    accent.style = Style { background: token_paint("lg"), color: token_paint("page"), font_size: Some(18.0), ..Default::default() };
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
    let page = |slug: &str, title: &str, body: Vec<Element>| Page {
        slug: slug.into(),
        title: title.into(),
        body,
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
    let two = Element::new(Tag::Main, "")
        .with_children(vec![Element::new(Tag::Heading(1), "").with_text("Two"), Element::new(Tag::P, "").with_text("Second page.")]);
    Site {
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
        name: "Themed".into(),
        lang: "en".into(),
        pages: vec![page("index", "Themed", vec![banner.clone(), main]), page("two", "Two", vec![banner, two])],
        breakpoints: vec![
            Breakpoint { id: "wide".into(), min_width: 768.0 },
            Breakpoint { id: "hover".into(), min_width: 1024.0 },
            Breakpoint { id: "huge".into(), min_width: 1280.0 },
        ],
        tokens,
        theme: Theme { font: None, line_height: None, remember: None, page: Paint::Token("page".into()), text: Paint::Token("text".into()) },
    }
}

// ---- code islands (WC-14b1) ----

/// An island's source for each syntax: several lines, braces and delimiters, and each different from
/// the others so a test can tell which was written.
pub fn island_source(syntax: webcraft_model::IslandSyntax) -> &'static str {
    use webcraft_model::IslandSyntax::*;
    match syntax {
        Jsx => "{items.map((item) => (\n  <li key={item.id}>{item.name}</li>\n))}",
        Tsx => "{items.map((item: Item) => (\n  <li key={item.id}>{item.name as string}</li>\n))}",
        SolidJsx => "<For each={items()}>\n  {(item) => <li>{item.name}</li>}\n</For>",
        SolidTsx => "<For each={items()}>\n  {(item: Accessor<Item>) => <li>{item().name as string}</li>}\n</For>",
        Vue => "<li v-for=\"item in items\" :key=\"item.id\">\n  {{ item.name }}\n</li>",
        Svelte => "{#each items as item}\n  <li>{item.name}</li>\n{/each}",
        Astro => "{items.map((item) => <li set:html={item.html} />)}",
        Nunjucks => "{% for item in items %}\n  <li>{{ item.name | safe }}</li>\n{% endfor %}",
        Liquid => "{% for item in items %}<li>{{ item.name | escape }}</li>{% endfor %}",
        GoTemplate => "{{ range .Items }}<li>{{ .Name }}</li>{{ end }}",
        Jinja => "{% for item in items %}<li>{{ item.name|e }}</li>{% endfor %}",
        Html => "<strong>Important</strong>\n<iframe src=\"https://example.com/embed\" title=\"A demo\"></iframe>",
    }
}

/// Page code for each syntax: what a component file holds around the markup, with the marker line
/// where the page's markup goes (indented, so the writer's re-indenting shows).
pub fn page_code(syntax: webcraft_model::IslandSyntax) -> webcraft_model::PageCode {
    use webcraft_model::IslandSyntax::*;
    let source = match syntax {
        Jsx => {
            "import { useState } from \"react\";\n\nexport default function Page() {\n  const [count, setCount] = useState(5);\n  return (\n    <div>\n      <button onClick={() => setCount(count + 1)}>Count {count}</button>\n      {/* webcraft:content */}\n    </div>\n  );\n}\n"
        }
        Tsx => {
            "import { useState } from \"react\";\n\nexport default function Page() {\n  const [count, setCount] = useState<number>(5);\n  return (\n    <div>\n      <button onClick={() => setCount(count + 1)}>Count {count}</button>\n      {/* webcraft:content */}\n    </div>\n  );\n}\n"
        }
        SolidTsx => {
            "import { createSignal } from \"solid-js\";\n\nexport default function Page() {\n  const [count, setCount] = createSignal<number>(5);\n  return (\n    <div>\n      <button onClick={() => setCount(count() + 1)}>Count {count()}</button>\n      {/* webcraft:content */}\n    </div>\n  );\n}\n"
        }
        SolidJsx => {
            "import { createSignal } from \"solid-js\";\n\nexport default function Page() {\n  const [count, setCount] = createSignal(5);\n  return (\n    <div>\n      <button onClick={() => setCount(count() + 1)}>Count {count()}</button>\n      {/* webcraft:content */}\n    </div>\n  );\n}\n"
        }
        Vue => {
            "<script setup>\nimport { ref } from \"vue\";\nconst count = ref(5);\n</script>\n\n<template>\n  <div>\n    <button @click=\"count++\">Count {{ count }}</button>\n    <!-- webcraft:content -->\n  </div>\n</template>\n"
        }
        Svelte => {
            "<script>\n  let count = $state(5);\n</script>\n\n<div>\n  <button onclick={() => count++}>Count {count}</button>\n  <!-- webcraft:content -->\n</div>\n"
        }
        Astro => "---\nconst count = 5;\n---\n<div>\n  <p>Count {count}</p>\n  <!-- webcraft:content -->\n</div>\n",
        Nunjucks => "{% extends \"layouts/base.njk\" %}\n{% block content %}\n  <p>Count {{ count }}</p>\n  {# webcraft:content #}\n{% endblock %}\n",
        Liquid => "{% assign count = 5 %}\n<div>\n  <p>Count {{ count }}</p>\n  {% comment %}webcraft:content{% endcomment %}\n</div>\n",
        GoTemplate => "{{ define \"main\" }}\n  <p>Count {{ .Params.count }}</p>\n  {{/* webcraft:content */}}\n{{ end }}\n",
        Jinja => "{% extends \"base.html\" %}\n{% block content %}\n  <p>Count {{ count }}</p>\n  {# webcraft:content #}\n{% endblock %}\n",
        // HTML is not page code. This text is only here so the match stays complete.
        Html => "<!-- webcraft:content -->\n",
    };
    webcraft_model::PageCode { syntax, source: source.into() }
}

/// The nine syntaxes before the TSX ones: what [`island_site`] holds one island of, so the golden
/// folders in `tests/golden/islands` stay as they were.
pub const FIRST_SYNTAXES: [webcraft_model::IslandSyntax; 9] = {
    use webcraft_model::IslandSyntax::*;
    [Jsx, SolidJsx, Vue, Svelte, Astro, Nunjucks, Liquid, GoTemplate, Jinja]
};

/// A site with one island of each of [`FIRST_SYNTAXES`] in a list on its first page, and page code of
/// `code_syntax` on that page; a second page holds only a header, a heading and a paragraph.
pub fn island_site(code_syntax: webcraft_model::IslandSyntax) -> Site {
    let islands: Vec<Element> = FIRST_SYNTAXES
        .into_iter()
        .map(|syntax| Element::new(Tag::Island { syntax, source: island_source(syntax).into() }, format!("Code {}", syntax.name())))
        .collect();
    let main = |extra: Vec<Element>| {
        let mut kids = vec![Element::new(Tag::Heading(1), "").with_text("Island site")];
        kids.extend(extra);
        Element::new(Tag::Main, "").with_children(kids)
    };
    let header = || banner(Tag::Header, "Top", "Shared header");
    let mut index = page("index", "Home", vec![header(), main(vec![Element::new(Tag::Ul, "List").with_children(islands)])]);
    index.code = Some(page_code(code_syntax));
    let about = page("about", "About", vec![header(), main(vec![Element::new(Tag::P, "").with_text("Plain.")])]);
    site(vec![index, about])
}

/// The JSX syntax a TSX syntax writes as well: `Jsx` for `Tsx`, `SolidJsx` for `SolidTsx`.
pub fn jsx_twin(tsx: webcraft_model::IslandSyntax) -> webcraft_model::IslandSyntax {
    match tsx {
        webcraft_model::IslandSyntax::SolidTsx => webcraft_model::IslandSyntax::SolidJsx,
        _ => webcraft_model::IslandSyntax::Jsx,
    }
}

/// The source of the islands of [`tsx_site`]: the component the page code defines, used with its typed
/// prop (a TSX island), and a loop that makes list items (a JSX island).
pub fn tsx_island_sources(tsx: webcraft_model::IslandSyntax) -> (&'static str, &'static str) {
    let counter = "<Counter label=\"Clicks\" />";
    match tsx {
        webcraft_model::IslandSyntax::SolidTsx => (counter, "{[1, 2, 3].map((n) => (\n  <li>Item {n}</li>\n))}"),
        _ => (counter, "{[1, 2, 3].map((n) => (\n  <li key={n}>Item {n}</li>\n))}"),
    }
}

/// A site for a TypeScript project (`tsx` is `Tsx` or `SolidTsx`): its first page has page code of `tsx`
/// (a typed component with `useState<number>` or `createSignal<number>` and a typed prop, around the
/// markup), a TSX island using that component and, in a list, an island of the JSX twin; the second page
/// is plain.
pub fn tsx_site(tsx: webcraft_model::IslandSyntax) -> Site {
    use webcraft_model::{IslandSyntax, PageCode};
    let (counter, list) = tsx_island_sources(tsx);
    let source = if tsx == IslandSyntax::SolidTsx {
        "import { createSignal } from \"solid-js\";\n\nfunction Counter(props: { label: string }) {\n  const [count, setCount] = createSignal<number>(0);\n  return <button onClick={() => setCount(count() + 1)}>{props.label} {count()}</button>;\n}\n\nexport default function Page() {\n  return (\n    <div>\n      {/* webcraft:content */}\n    </div>\n  );\n}\n"
    } else {
        "import { useState } from \"react\";\n\nfunction Counter({ label }: { label: string }) {\n  const [count, setCount] = useState<number>(0);\n  return <button onClick={() => setCount(count + 1)}>{label} {count}</button>;\n}\n\nexport default function Page() {\n  return (\n    <div>\n      {/* webcraft:content */}\n    </div>\n  );\n}\n"
    };
    let island = |syntax, source: &str, name: &str| Element::new(Tag::Island { syntax, source: source.into() }, name);
    let items = Element::new(Tag::Ul, "List").with_children(vec![island(jsx_twin(tsx), list, "Loop")]);
    let main =
        Element::new(Tag::Main, "").with_children(vec![Element::new(Tag::Heading(1), "").with_text("Typed"), island(tsx, counter, "Counter"), items]);
    let header = || banner(Tag::Header, "Top", "Shared header");
    let mut index = page("index", "Home", vec![header(), main]);
    index.code = Some(PageCode { syntax: tsx, source: source.into() });
    let about = page("about", "About", vec![header(), Element::new(Tag::Main, "").with_children(vec![Element::new(Tag::P, "").with_text("Plain.")])]);
    site(vec![index, about])
}

/// Whether `text` holds the lines of `source` one after another, each indented as the first is (the
/// way the one writer re-indents an island): the first line may have any indent, the rest keep their own
/// relative to it.
pub fn holds_verbatim(text: &str, source: &str) -> bool {
    let want: Vec<&str> = source.lines().collect();
    let Some(first) = want.first() else { return true };
    let have: Vec<&str> = text.lines().collect();
    (0..have.len()).any(|i| {
        let Some(line) = have.get(i) else { return false };
        let Some(indent) = line.strip_suffix(first) else { return false };
        indent.chars().all(|c| c == ' ')
            && want.iter().enumerate().all(|(k, w)| {
                let expected = if w.is_empty() { String::new() } else { format!("{indent}{w}") };
                have.get(i + k).is_some_and(|got| *got == expected)
            })
    })
}
