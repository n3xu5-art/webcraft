//! A real check of WC-14c2 (ignored unless `WEBCRAFT_BUILD_TARGETS=1`; it needs `node` and `npm`, which install
//! what the projects name): the Vite React TSX fixture opens, exports to React, builds with Vite, passes `tsc
//! --noEmit`, and renders the same text as the original built with Vite.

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

/// Renders the default export of each of `modules` with React's server renderer, through Vite, as a build of
/// the project would load it, into `rendered/<n>.html`.
const RENDER: &str = "import { createServer } from \"vite\";\nimport { createElement } from \"react\";\nimport { renderToString } from \"react-dom/server\";\nimport { mkdirSync, writeFileSync } from \"node:fs\";\n\
const modules = JSON.parse(process.argv[2]);\n\
const server = await createServer({ server: { middlewareMode: true }, appType: \"custom\", logLevel: \"error\" });\n\
mkdirSync(\"rendered\", { recursive: true });\n\
try {\n  for (const [i, module] of modules.entries()) {\n    const { default: Page } = await server.ssrLoadModule(module);\n    writeFileSync(\"rendered/\" + i + \".html\", renderToString(createElement(Page)));\n  }\n} finally {\n  await server.close();\n}\n";

/// The text of rendered markup: the text nodes in order, with React's `<!-- -->` separators and all tags
/// removed and each run of spaces folded.
fn text_of(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut text = String::new();
    let mut in_tag = false;
    for c in html.replace("<!-- -->", "").chars() {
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

fn build_and_render(dir: &Path, module: &str) -> Vec<String> {
    run(dir, "npm", &["install", "--no-audit", "--no-fund"]);
    run(dir, "npm", &["run", "build"]);
    assert!(dir.join("dist/index.html").is_file(), "the build wrote no index.html in {}", dir.display());
    std::fs::write(dir.join("render.mjs"), RENDER).expect("writes the render script");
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
    let want = build_and_render(&original, "/src/pages/index.tsx");
    assert!(want.contains(&"Clicked 0 times".to_owned()) && want.contains(&"Inside a card.".to_owned()), "{want:?}");

    // Opened, exported to React, built, type-checked and rendered.
    let (site, _, skipped) = open_folder(&original, |p| std::fs::read_to_string(p).map_err(|e| e.to_string())).expect("opens");
    assert!(skipped.is_empty(), "{skipped:?}");
    let exported = work.join("exported");
    webcraft_export::write_target_to(&site, &exported, Target::React).expect("writes the project");
    assert!(exported.join("tsconfig.json").is_file() && exported.join("src/pages/Index.tsx").is_file());
    let got = build_and_render(&exported, "/src/pages/Index.tsx");
    run(&exported, "npx", &["--no-install", "tsc", "--noEmit"]);
    assert_eq!(got, want, "the exported project renders other text than the original");
    let _ = std::fs::remove_dir_all(&work);
}
