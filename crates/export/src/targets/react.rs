//! React. Writes a Vite project:
//!
//! - `package.json` (`react`, `react-dom`, `vite`, `@vitejs/plugin-react`), `vite.config.js` building
//!   one HTML file per page, and an HTML file per page that mounts the page's component;
//! - `src/components/<Part>.jsx`: one per shared part;
//! - `src/Layout.jsx`: the parts before the page, `{children}`, the parts after;
//! - `src/pages/<Page>.jsx` per page: its own content inside the layout;
//! - `src/style.css`.
//!
//! When the site holds TSX code (an island or a page's code), the project is TypeScript: every `.jsx` file is
//! `.tsx`, and it has a `tsconfig.json` and `typescript` and the React type packages among its dev
//! dependencies ([`Syntax::Tsx`] writes JSX code as it is too). Otherwise it is JavaScript.
//!
//! A page with JSX code (`Page::code`) is written as that code with the page's markup at its marker; an
//! island of JSX is written as it is.
//!
//! The markup is JSX in [`Syntax::Jsx`]: `class` is `className`, a void element ends `/>`, and `{`, `}`
//! are character references, which JSX decodes in text and in attribute strings.

use super::vite::{self, Stack, TypeScript, component_path};
use super::{AtMarker, Target, coded, component_names, content_in, file, framing, parts_in, typescript};
use crate::html::Syntax;
use crate::ir::SiteIr;
use crate::{ExportError, OutFile};

/// Names a component may not take: the layout's, and the globals a component would shadow.
pub(super) const RESERVED: &[&str] =
    &["Layout", "Object", "Array", "String", "Number", "Boolean", "Symbol", "Promise", "Error", "Date", "Map", "Set", "JSON", "Math"];

const STACK: Stack = Stack {
    dependencies: &[("react", "^19.0.0"), ("react-dom", "^19.0.0")],
    dev_dependencies: &[("@vitejs/plugin-react", "^6.0.0"), ("vite", "^8.0.0")],
    plugin_import: "import react from \"@vitejs/plugin-react\";",
    plugin: "react()",
    extension: "jsx",
    typescript: Some(TypeScript {
        extension: "tsx",
        dev_dependencies: &[("@types/react", "^19.0.0"), ("@types/react-dom", "^19.0.0")],
        jsx_options: "    \"jsx\": \"react-jsx\",\n",
        children_import: "import type { ReactNode } from \"react\";\n",
        children_type: "{ children?: ReactNode }",
    }),
    mount: "import { createElement } from \"react\";\nimport { createRoot } from \"react-dom/client\";\nimport Page from \"{page}\";\ncreateRoot(document.getElementById(\"root\")).render(createElement(Page));\n",
};

pub fn files(ir: &SiteIr) -> Result<Vec<OutFile>, ExportError> {
    let ts = typescript(ir, Target::React);
    jsx_files(ir, if ts { Syntax::Tsx } else { Syntax::Jsx }, &STACK, "children", ts)
}

/// The files of a JSX project, or a TSX one (`ts`: every component file is `.tsx`, and the project has
/// a `tsconfig.json`); `children` is how the layout reaches what it wraps.
pub(super) fn jsx_files(ir: &SiteIr, syntax: Syntax, stack: &Stack, children: &str, ts: bool) -> Result<Vec<OutFile>, ExportError> {
    let (part_names, page_names) = component_names(ir, RESERVED);
    let ext = stack.extension(ts);
    let (before, after) = framing(ir);
    let typescript = stack.typescript.as_ref().filter(|_| ts);
    let mut imports = typescript.map_or_else(String::new, |t| t.children_import.to_owned());
    for name in before.iter().chain(after).filter_map(|&i| part_names.get(i)) {
        imports.push_str(&["import ", name, " from \"./components/", name, ".", ext, "\";\n"].concat());
    }
    let tag = |i: &usize| part_names.get(*i).map(|n| ["      <", n, " />\n"].concat());
    let mut layout = imports;
    if !layout.is_empty() {
        layout.push('\n');
    }
    let untyped = if children == "children" { "{ children }" } else { "props" };
    let signature = typescript.map_or_else(|| untyped.to_owned(), |t| [untyped, ": ", t.children_type].concat());
    let inner = if children == "children" { "children" } else { "props.children" };
    layout.push_str(&["export default function Layout(", &signature, ") {\n  return (\n    <>\n"].concat());
    layout.extend(before.iter().filter_map(tag));
    layout.push_str(&["      {", inner, "}\n"].concat());
    layout.extend(after.iter().filter_map(tag));
    layout.push_str("    </>\n  );\n}\n");
    let mut out = vec![file(["src/Layout.", ext].concat(), layout)];
    for ((_, text), name) in parts_in(ir, syntax, 2)?.into_iter().zip(&part_names) {
        let body = ["export default function ", name, "() {\n  return (\n", &text, "  );\n}\n"].concat();
        out.push(file(component_path("src/components/", name, ext), body));
    }
    for (page, name) in ir.pages.iter().zip(&page_names) {
        if let Some(text) = coded(page, syntax, AtMarker::Body)? {
            // The page's own code is the whole component; it brings its own layout, if any.
            out.push(file(component_path("src/pages/", name, ext), text));
            continue;
        }
        let mut text = ["import Layout from \"../Layout.", ext, "\";\n\nexport default function ", name, "() {\n  return (\n"].concat();
        let own = content_in(page, syntax, 3)?;
        if own.is_empty() {
            text.push_str("    <Layout />\n");
        } else {
            text.push_str("    <Layout>\n");
            text.push_str(&own);
            text.push_str("    </Layout>\n");
        }
        text.push_str("  );\n}\n");
        out.push(file(component_path("src/pages/", name, ext), text));
    }
    out.extend(vite::files(ir, stack, &page_names, ts));
    Ok(out)
}
