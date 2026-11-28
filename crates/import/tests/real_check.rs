//! Real checks of WC-14c2, WC-14d1 and WC-14d2 (ignored unless `WEBCRAFT_BUILD_TARGETS=1`; they need `node` and `npm`,
//! which install what the projects name): the Vite React TSX, Vue and Svelte fixtures open, export to their own
//! target, build with Vite, and render the same text as the original built with Vite, each with its framework's
//! own server renderer (React's `react-dom/server`, `vue/server-renderer`, `svelte/server`); the React one also
//! passes `tsc --noEmit`.

use std::path::{Path, PathBuf};

use webcraft_export::targets::Target;
use webcraft_import::open_folder;

#[path = "../../export/tests/common/mod.rs"]
mod export_common;
use export_common::{have, run, wanted};

/// A copy of `from` in `to` (files and folders; the fixture holds no links).
fn copy_folder(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("makes the folder");
    for entry in std::fs::read_dir(from).expect("lists the fixture") {
        let entry = entry.expect("an entry");
        let target = to.join(entry.file_name());
        if entry.file_type().expect("a type").is_dir() {
            copy_folder(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).expect("copies a file");
        }
    }
}

/// What a framework renders a page's component with, through Vite's server: the lines that import its renderer
/// and the expression that turns `Page` into HTML.
struct Renderer {
    imports: &'static str,
    render: &'static str,
}

const REACT: Renderer = Renderer {
    imports: "import { createElement } from \"react\";\nimport { renderToString } from \"react-dom/server\";",
    render: "renderToString(createElement(Page))",
};

const VUE: Renderer = Renderer {
    imports: "import { createSSRApp } from \"vue\";\nimport { renderToString } from \"vue/server-renderer\";",
    render: "await renderToString(createSSRApp(Page))",
};

// Loaded through Vite, like the component, so both use one copy of Svelte's server runtime.
const SVELTE: Renderer = Renderer { imports: "", render: "(await server.ssrLoadModule(\"svelte/server\")).render(Page).body" };

/// Renders the default export of each of `modules` with the framework's server renderer, through Vite, as a build
/// of the project would load it, into `rendered/<n>.html`.
fn render_script(renderer: &Renderer) -> String {
    format!(
        "import {{ createServer }} from \"vite\";\n{}\nimport {{ mkdirSync, writeFileSync }} from \"node:fs\";\n\
const modules = JSON.parse(process.argv[2]);\n\
const server = await createServer({{ server: {{ middlewareMode: true }}, appType: \"custom\", logLevel: \"error\" }});\n\
mkdirSync(\"rendered\", {{ recursive: true }});\n\
try {{\n  for (const [i, module] of modules.entries()) {{\n    const {{ default: Page }} = await server.ssrLoadModule(module);\n    writeFileSync(\"rendered/\" + i + \".html\", {});\n  }}\n}} finally {{\n  await server.close();\n}}\n",
        renderer.imports, renderer.render
    )
}

/// The text of rendered markup: the text nodes in order, with comments (the markers frameworks leave between
/// pieces of text) and all tags removed and each run of spaces folded.
fn text_of(html: &str) -> Vec<String> {
    let mut stripped = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(start) = rest.find("<!--") {
        stripped.push_str(rest.get(..start).unwrap_or(""));
        rest = rest.get(start..).and_then(|r| r.find("-->").and_then(|end| r.get(end + 3..))).unwrap_or("");
    }
    stripped.push_str(rest);
    let mut out = Vec::new();
    let mut text = String::new();
    let mut in_tag = false;
    for c in stripped.chars() {
        match (c, in_tag) {
            ('<', _) => {
                in_tag = true;
                push(&mut out, &mut text);
            }
            ('>', true) => in_tag = false,
            (c, false) => text.push(c),
            _ => {}
        }
    }
    push(&mut out, &mut text);
    out
}

fn push(out: &mut Vec<String>, text: &mut String) {
    let folded = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if !folded.is_empty() {
        out.push(folded);
    }
    text.clear();
}

fn build_and_render(dir: &Path, module: &str, renderer: &Renderer) -> Vec<String> {
    run(dir, "npm", &["install", "--no-audit", "--no-fund"]);
    run(dir, "npm", &["run", "build"]);
    assert!(dir.join("dist/index.html").is_file(), "the build wrote no index.html in {}", dir.display());
    std::fs::write(dir.join("render.mjs"), render_script(renderer)).expect("writes the render script");
    run(dir, "node", &["render.mjs", &format!("[{module:?}]")]);
    text_of(&std::fs::read_to_string(dir.join("rendered/0.html")).expect("rendered"))
}

#[test]
#[ignore = "opens the TSX fixture, exports it to React, builds with Vite, type-checks with tsc and renders it; npm installs them; set WEBCRAFT_BUILD_TARGETS=1"]
fn the_tsx_fixture_opens_exports_to_react_builds_type_checks_and_renders_the_same_text() {
    if !wanted() || !have("npm") || !have("node") {
        eprintln!("skipped: WEBCRAFT_BUILD_TARGETS, `node` and `npm` on the PATH are needed");
        return;
    }
    let work = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("project-real-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    // The original, built and rendered with Vite.
    let original = work.join("original");
    copy_folder(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/projects/vite-react-tsx"), &original);
    let want = build_and_render(&original, "/src/pages/index.tsx", &REACT);
    assert!(want.contains(&"Clicked 0 times".to_owned()) && want.contains(&"Inside a card.".to_owned()), "{want:?}");

    // Opened, exported to React, built, type-checked and rendered.
    let (site, _, skipped) = open_folder(&original, |p| std::fs::read_to_string(p).map_err(|e| e.to_string())).expect("opens");
    assert!(skipped.is_empty(), "{skipped:?}");
    let exported = work.join("exported");
    webcraft_export::write_target_to(&site, &exported, Target::React).expect("writes the project");
    assert!(exported.join("tsconfig.json").is_file() && exported.join("src/pages/Index.tsx").is_file());
    let got = build_and_render(&exported, "/src/pages/Index.tsx", &REACT);
    run(&exported, "npx", &["--no-install", "tsc", "--noEmit"]);
    assert_eq!(got, want, "the exported project renders other text than the original");
    let _ = std::fs::remove_dir_all(&work);
}

/// Opens `fixture`, exports it to `target`, and builds and renders the original and the export: the same text.
fn same_text_after_export(fixture: &str, original_module: &str, target: Target, exported_module: &str, renderer: &Renderer, must_show: &[&str]) {
    if !wanted() || !have("npm") || !have("node") {
        eprintln!("skipped: WEBCRAFT_BUILD_TARGETS, `node` and `npm` on the PATH are needed");
        return;
    }
    let work = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("project-real-{fixture}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    let original = work.join("original");
    copy_folder(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/projects").join(fixture), &original);
    let want = build_and_render(&original, original_module, renderer);
    for text in must_show {
        assert!(want.contains(&(*text).to_owned()), "{text:?} in {want:?}");
    }
    let (site, _, skipped) = open_folder(&original, |p| std::fs::read_to_string(p).map_err(|e| e.to_string())).expect("opens");
    assert!(skipped.is_empty(), "{skipped:?}");
    let exported = work.join("exported");
    webcraft_export::write_target_to(&site, &exported, target).expect("writes the project");
    let got = build_and_render(&exported, exported_module, renderer);
    assert_eq!(got, want, "the exported project renders other text than the original");
    let _ = std::fs::remove_dir_all(&work);
}

#[test]
#[ignore = "opens the Vue fixture, exports it to Vue, builds with Vite and renders it; npm installs them; set WEBCRAFT_BUILD_TARGETS=1"]
fn the_vue_fixture_opens_exports_to_vue_builds_and_renders_the_same_text() {
    same_text_after_export(
        "vite-vue-ts",
        "/src/pages/index.vue",
        Target::Vue,
        "/src/pages/Index.vue",
        &VUE,
        &["Clicked 0 times", "Inside a card.", "Draw", "Own", "A { brace and a } brace"],
    );
}

#[test]
#[ignore = "opens the Svelte fixture, exports it to Svelte, builds with Vite and renders it; npm installs them; set WEBCRAFT_BUILD_TARGETS=1"]
fn the_svelte_fixture_opens_exports_to_svelte_builds_and_renders_the_same_text() {
    same_text_after_export(
        "vite-svelte",
        "/src/pages/index.svelte",
        Target::Svelte,
        "/src/pages/Index.svelte",
        &SVELTE,
        &["Clicked 0 times", "Inside a card.", "Draw", "Own", "A { brace and a } brace"],
    );
}

#[test]
#[ignore = "opens the Astro fixture, exports it to Astro and builds both with Astro; npm installs it; set WEBCRAFT_BUILD_TARGETS=1"]
fn the_astro_fixture_opens_exports_to_astro_builds_and_gives_the_same_text_in_each_page() {
    if !wanted() || !have("npm") || !have("node") {
        eprintln!("skipped: WEBCRAFT_BUILD_TARGETS, `node` and `npm` on the PATH are needed");
        return;
    }
    let work = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("project-real-astro-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    let original = work.join("original");
    copy_folder(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/projects/astro-build"), &original);
    let built = |dir: &Path| -> Vec<(String, Vec<String>)> {
        run(dir, "npm", &["install", "--no-audit", "--no-fund"]);
        run(dir, "npm", &["run", "build"]);
        ["index", "about", "contact"]
            .into_iter()
            .map(|page| {
                let html = std::fs::read_to_string(dir.join(format!("dist/{page}.html"))).expect("the build wrote the page");
                // Style rules are no text, and braces are written as references in the export.
                let mut plain = String::new();
                let mut rest = html.as_str();
                while let Some(start) = rest.find("<style") {
                    plain.push_str(rest.get(..start).unwrap_or(""));
                    rest = rest.get(start..).and_then(|r| r.find("</style>").and_then(|end| r.get(end + 8..))).unwrap_or("");
                }
                plain.push_str(rest);
                let plain = plain.replace("&#123;", "{").replace("&#125;", "}");
                (page.to_owned(), text_of(&plain))
            })
            .collect()
    };
    let want = built(&original);
    let home = &want[0].1;
    for text in ["Astro app", "One", "Two", "it's 5", "{not} code"] {
        assert!(home.iter().any(|t| t.contains(text)), "{text:?} in {home:?}");
    }
    let (site, _, skipped) = open_folder(&original, |p| std::fs::read_to_string(p).map_err(|e| e.to_string())).expect("opens");
    assert!(skipped.is_empty(), "{skipped:?}");
    let exported = work.join("exported");
    webcraft_export::write_target_to(&site, &exported, Target::Astro).expect("writes the project");
    let got = built(&exported);
    assert_eq!(got, want, "the exported project builds other text than the original");
    let _ = std::fs::remove_dir_all(&work);
}

/// The files of `from` that `to` doesn't have, copied: what a developer's project holds that WebCraft doesn't write
/// (an include that takes arguments stays code, and names a file of the project's own).
fn copy_missing(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("makes the folder");
    for entry in std::fs::read_dir(from).expect("lists the folder") {
        let entry = entry.expect("an entry");
        let target = to.join(entry.file_name());
        if entry.file_type().expect("a type").is_dir() {
            copy_missing(&entry.path(), &target);
        } else if !target.exists() {
            std::fs::copy(entry.path(), target).expect("copies a file");
        }
    }
}

/// Builds the project in `dir` with `engine` (`eleventy` or `jekyll build`) into `_site`, and gives the text of each
/// of `pages` (paths under `_site`), with the braces the export writes as references decoded and style rules dropped.
fn site_text(dir: &Path, engine: &[&str], pages: &[&str]) -> Vec<(String, Vec<String>)> {
    let Some((program, args)) = engine.split_first() else { return Vec::new() };
    run(dir, program, args);
    pages
        .iter()
        .map(|page| {
            let html = std::fs::read_to_string(dir.join("_site").join(page)).unwrap_or_else(|e| panic!("the build wrote no {page}: {e}"));
            let mut plain = String::new();
            let mut rest = html.as_str();
            while let Some(start) = rest.find("<style") {
                plain.push_str(rest.get(..start).unwrap_or(""));
                rest = rest.get(start..).and_then(|r| r.find("</style>").and_then(|end| r.get(end + 8..))).unwrap_or("");
            }
            plain.push_str(rest);
            ((*page).to_owned(), text_of(&plain.replace("&#123;", "{").replace("&#125;", "}")))
        })
        .collect()
}

/// Opens `fixture`, builds the original and the export to `target` with the engine, and compares the text of each
/// page: `pages` is each page's file in the original's build, then in the export's.
fn engine_same_text(fixture: &str, engine: &[&str], program: &str, target: Target, pages: &[(&str, &str)], must_show: &[&str]) {
    if !wanted() || !have(program) {
        eprintln!("skipped: WEBCRAFT_BUILD_TARGETS and `{program}` on the PATH are needed");
        return;
    }
    let work = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("project-real-{fixture}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    let original = work.join("original");
    copy_folder(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/projects").join(fixture), &original);
    let want = site_text(&original, engine, &pages.iter().map(|(a, _)| *a).collect::<Vec<_>>());
    for text in must_show {
        assert!(want.iter().any(|(_, t)| t.iter().any(|l| l.contains(text))), "{text:?} in {want:?}");
    }
    let (site, _, skipped) = open_folder(&original, |p| std::fs::read_to_string(p).map_err(|e| e.to_string())).expect("opens");
    assert!(skipped.is_empty(), "{skipped:?}");
    let exported = work.join("exported");
    webcraft_export::write_target_to(&site, &exported, target).expect("writes the project");
    if original.join("_includes").is_dir() {
        copy_missing(&original.join("_includes"), &exported.join("_includes"));
    }
    let got = site_text(&exported, engine, &pages.iter().map(|(_, b)| *b).collect::<Vec<_>>());
    for (((page, _), (_, want)), (_, got)) in pages.iter().zip(&want).zip(&got) {
        assert_eq!(got, want, "{page:?}: the exported project builds other text than the original");
    }
    let _ = std::fs::remove_dir_all(&work);
}

#[test]
#[ignore = "opens the Eleventy fixture, exports it to Eleventy and builds both with `eleventy`; set WEBCRAFT_BUILD_TARGETS=1"]
fn the_eleventy_fixture_opens_exports_to_eleventy_builds_and_gives_the_same_text_in_each_page() {
    engine_same_text(
        "eleventy-site",
        &["eleventy"],
        "eleventy",
        Target::Eleventy,
        &[
            ("index.html", "index.html"),
            ("somewhere-else/index.html", "about.html"),
            ("blog/index.html", "blog.html"),
            ("blog/post/index.html", "blog-post.html"),
            ("legacy/index.html", "legacy.html"),
        ],
        &["Eleventy fixture", "LOUD", "Inside the pair", "{{ not code }}", "A Liquid page"],
    );
}

#[test]
#[ignore = "opens the Jekyll fixture, exports it to Jekyll and builds both with `jekyll`; set WEBCRAFT_BUILD_TARGETS=1"]
fn the_jekyll_fixture_opens_exports_to_jekyll_builds_and_gives_the_same_text_in_each_page() {
    engine_same_text(
        "jekyll-site",
        &["jekyll", "build"],
        "jekyll",
        Target::Jekyll,
        &[("index.html", "index.html"), ("about.html", "about.html"), ("docs/index.html", "docs.html")],
        &["Jekyll fixture", "Count 3", "Noted", "{{ not code }}", "puts"],
    );
}
