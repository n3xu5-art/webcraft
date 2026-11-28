//! Vue. Writes a Vite project of single-file components:
//!
//! - `package.json` (`vue`, `vite`, `@vitejs/plugin-vue`), `vite.config.js` and an HTML file per page;
//! - `src/components/<Part>.vue`: one per shared part, a `<template>` and nothing else;
//! - `src/Layout.vue`: the parts before the page, `<slot />`, the parts after (its `<script setup>` only
//!   imports the parts);
//! - `src/pages/<Page>.vue` per page: its own content inside the layout;
//! - `src/style.css`.
//!
//! The topmost elements of a template that hold no Vue island carry `v-pre` ([`Syntax::Vue`]), so Vue's
//! compiler leaves their whole subtree alone: no `{{` in a designer's text is ever read as an expression.
//! An element that holds an island has none, so Vue compiles the island, and the rule applies again to its
//! children; text outside every `v-pre` element has its braces written as references. The plugin is told
//! not to turn `src="hero.png"` into an import: an address stays the address the designer chose, as in the
//! plain export.

use super::vite::{self, Stack, component_path};
use super::{AtMarker, coded, component_names, content_in, file, framing, parts_in};
use crate::html::Syntax;
use crate::ir::SiteIr;
use crate::{ExportError, OutFile};

/// Names a component may not take: the layout's, and Vue's own built-in components.
const RESERVED: &[&str] = &["Layout", "Component", "Transition", "TransitionGroup", "KeepAlive", "Teleport", "Suspense", "Slot", "Template"];

const STACK: Stack = Stack {
    dependencies: &[("vue", "^3.5.0")],
    dev_dependencies: &[("@vitejs/plugin-vue", "^6.0.0"), ("vite", "^8.0.0")],
    plugin_import: "import vue from \"@vitejs/plugin-vue\";",
    plugin: "vue({ template: { transformAssetUrls: false } })",
    extension: "vue",
    typescript: None,
    mount: "import { createApp } from \"vue\";\nimport Page from \"{page}\";\ncreateApp(Page).mount(\"#root\");\n",
};

pub fn files(ir: &SiteIr) -> Result<Vec<OutFile>, ExportError> {
    let syntax = Syntax::Vue;
    let (part_names, page_names) = component_names(ir, RESERVED);
    let (before, after) = framing(ir);
    let mut layout = String::new();
    let used: Vec<&String> = before.iter().chain(after).filter_map(|&i| part_names.get(i)).collect();
    if !used.is_empty() {
        layout.push_str("<script setup>\n");
        for name in &used {
            layout.push_str(&["import ", name, " from \"./components/", name, ".vue\";\n"].concat());
        }
        layout.push_str("</script>\n\n");
    }
    layout.push_str("<template>\n");
    let tag = |i: &usize| part_names.get(*i).map(|n| ["  <", n, " />\n"].concat());
    layout.extend(before.iter().filter_map(tag));
    layout.push_str("  <slot />\n");
    layout.extend(after.iter().filter_map(tag));
    layout.push_str("</template>\n");
    let mut out = vec![file("src/Layout.vue", layout)];
    for ((_, text), name) in parts_in(ir, syntax, 1)?.into_iter().zip(&part_names) {
        out.push(file(component_path("src/components/", name, "vue"), ["<template>\n", &text, "</template>\n"].concat()));
    }
    for (page, name) in ir.pages.iter().zip(&page_names) {
        if let Some(text) = coded(page, syntax, AtMarker::Body)? {
            out.push(file(component_path("src/pages/", name, "vue"), text));
            continue;
        }
        let mut text = String::from("<script setup>\nimport Layout from \"../Layout.vue\";\n</script>\n\n<template>\n");
        let own = content_in(page, syntax, 2)?;
        if own.is_empty() {
            text.push_str("  <Layout />\n");
        } else {
            text.push_str("  <Layout>\n");
            text.push_str(&own);
            text.push_str("  </Layout>\n");
        }
        text.push_str("</template>\n");
        out.push(file(component_path("src/pages/", name, "vue"), text));
    }
    out.extend(vite::files(ir, &STACK, &page_names, false));
    Ok(out)
}
