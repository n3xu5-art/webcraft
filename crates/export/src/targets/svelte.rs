//! Svelte. Writes a Vite project of Svelte 5 components:
//!
//! - `package.json` (`svelte`, `vite`, `@sveltejs/vite-plugin-svelte`), `vite.config.js` and an HTML file
//!   per page;
//! - `src/components/<Part>.svelte`: one per shared part, markup and nothing else;
//! - `src/Layout.svelte`: the parts before the page, `{@render children?.()}` (the current way to place
//!   what a component wraps; `<slot />` is the legacy one), the parts after;
//! - `src/pages/<Page>.svelte` per page: its own content inside the layout;
//! - `src/style.css`.
//!
//! Svelte reads `{` in text and in attribute values as an expression, so [`Syntax::Svelte`] writes `{`
//! and `}` as character references, which Svelte decodes.

use super::vite::{self, Stack, component_path};
use super::{AtMarker, coded, component_names, content_in, file, framing, parts_in};
use crate::html::Syntax;
use crate::ir::SiteIr;
use crate::{ExportError, OutFile};

/// Names a component may not take: the layout's, and the globals a component would shadow.
const RESERVED: &[&str] =
    &["Layout", "Object", "Array", "String", "Number", "Boolean", "Symbol", "Promise", "Error", "Date", "Map", "Set", "JSON", "Math"];

const STACK: Stack = Stack {
    dependencies: &[("svelte", "^5.0.0")],
    dev_dependencies: &[("@sveltejs/vite-plugin-svelte", "^7.0.0"), ("vite", "^8.0.0")],
    plugin_import: "import { svelte } from \"@sveltejs/vite-plugin-svelte\";",
    plugin: "svelte()",
    extension: "svelte",
    typescript: None,
    mount: "import { mount } from \"svelte\";\nimport Page from \"{page}\";\nmount(Page, { target: document.getElementById(\"root\") });\n",
};

pub fn files(ir: &SiteIr) -> Result<Vec<OutFile>, ExportError> {
    let syntax = Syntax::Svelte;
    let (part_names, page_names) = component_names(ir, RESERVED);
    let (before, after) = framing(ir);
    let mut layout = String::from("<script>\n");
    for name in before.iter().chain(after).filter_map(|&i| part_names.get(i)) {
        layout.push_str(&["  import ", name, " from \"./components/", name, ".svelte\";\n"].concat());
    }
    layout.push_str("  let { children } = $props();\n</script>\n\n");
    let tag = |i: &usize| part_names.get(*i).map(|n| ["<", n, " />\n"].concat());
    layout.extend(before.iter().filter_map(tag));
    layout.push_str("{@render children?.()}\n");
    layout.extend(after.iter().filter_map(tag));
    let mut out = vec![file("src/Layout.svelte", layout)];
    for ((_, text), name) in parts_in(ir, syntax, 0)?.into_iter().zip(&part_names) {
        out.push(file(component_path("src/components/", name, "svelte"), text));
    }
    for (page, name) in ir.pages.iter().zip(&page_names) {
        if let Some(text) = coded(page, syntax, AtMarker::Body)? {
            out.push(file(component_path("src/pages/", name, "svelte"), text));
            continue;
        }
        let mut text = String::from("<script>\n  import Layout from \"../Layout.svelte\";\n</script>\n\n");
        let own = content_in(page, syntax, 0)?;
        if own.is_empty() {
            text.push_str("<Layout />\n");
        } else {
            text.push_str("<Layout>\n");
            text.push_str(&own);
            text.push_str("</Layout>\n");
        }
        out.push(file(component_path("src/pages/", name, "svelte"), text));
    }
    out.extend(vite::files(ir, &STACK, &page_names, false));
    Ok(out)
}
