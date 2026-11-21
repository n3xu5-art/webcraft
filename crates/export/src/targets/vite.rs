//! What the four component targets that build with Vite (React, Solid, Vue, Svelte) share: the
//! `package.json`, the `vite.config.js` that builds one HTML file per page, the one stylesheet and the
//! small HTML file per page that mounts the page's component. Each target writes its own components.
//!
//! The mounting files are the project that shows the components work; the components are the product.
//! The only element they hold that the designer didn't choose is the empty `<div id="root">` a
//! component is mounted into.

use super::{file, quoted};
use crate::html::{Syntax, document_head_with};
use crate::ir::SiteIr;
use crate::tailwind::Styles;
use crate::{OutFile, stem_of};

/// What differs between the four: the packages, the plugin, the extension and how a page is mounted.
pub(super) struct Stack {
    /// `(package, range)` for `dependencies`.
    pub dependencies: &'static [(&'static str, &'static str)],
    /// `(package, range)` for `devDependencies`: Vite and its plugin.
    pub dev_dependencies: &'static [(&'static str, &'static str)],
    /// The plugin's import line in `vite.config.js`.
    pub plugin_import: &'static str,
    /// The expression that is the plugin in `plugins: [...]`.
    pub plugin: &'static str,
    /// The extension of a page component, without the dot.
    pub extension: &'static str,
    /// The lines of the module script that mounts the page: they import the component as `Page` from `{page}`
    /// and put it into the element `#root`.
    pub mount: &'static str,
}

/// The files every Vite project has, and one HTML file per page. `names` are the page components' names,
/// in page order.
pub(super) fn files(ir: &SiteIr, stack: &Stack, names: &[String]) -> Vec<OutFile> {
    let mut out = vec![file("package.json", package(ir, stack)), file("vite.config.js", config(ir, stack))];
    for (page, name) in ir.pages.iter().zip(names) {
        out.push(file(page.file.clone(), shell(ir, stack, &page.title, name)));
    }
    out.push(file("src/style.css", ir.stylesheet.clone()));
    out
}

/// The HTML file of a page: the head, an empty element to mount into, and the script that mounts it.
fn shell(ir: &SiteIr, stack: &Stack, title: &str, name: &str) -> String {
    let mut text = document_head_with(&Syntax::Html.escape(&ir.lang), &Syntax::Html.escape(title), "/src/style.css", "");
    text.push_str("<div id=\"root\"></div>\n<script type=\"module\">\n");
    let page = ["/src/pages/", name, ".", stack.extension].concat();
    text.push_str(&stack.mount.replace("{page}", &page));
    text.push_str("</script>\n");
    text.push_str(crate::html::DOCUMENT_END);
    text
}

fn package(ir: &SiteIr, stack: &Stack) -> String {
    let list =
        |packages: &[(&str, &str)]| packages.iter().map(|(name, range)| format!("    \"{name}\": \"{range}\"")).collect::<Vec<_>>().join(",\n");
    let range = crate::tailwind::TAILWIND_RANGE;
    let tailwind = [("@tailwindcss/vite", range), ("tailwindcss", range)];
    let dev: Vec<(&str, &str)> = if ir.styles == Styles::Tailwind {
        stack.dev_dependencies.iter().chain(&tailwind).copied().collect()
    } else {
        stack.dev_dependencies.to_vec()
    };
    [
        "{\n  \"name\": ",
        &quoted(&stem_of(&ir.name, "site")),
        ",\n  \"private\": true,\n  \"type\": \"module\",\n  \"scripts\": {\n    \"dev\": \"vite\",\n    \"build\": \"vite build\"\n  },\n  \"dependencies\": {\n",
        &list(stack.dependencies),
        "\n  },\n  \"devDependencies\": {\n",
        &list(&dev),
        "\n  }\n}\n",
    ]
    .concat()
}

fn config(ir: &SiteIr, stack: &Stack) -> String {
    let mut inputs = Vec::new();
    for page in &ir.pages {
        let key = quoted(page.file.trim_end_matches(".html"));
        inputs.push(format!("        {key}: {},\n", quoted(&page.file)));
    }
    let tailwind = ir.styles == Styles::Tailwind;
    [
        "// Written by WebCraft. Builds one HTML file per page: about.html, not about/index.html.\nimport { defineConfig } from \"vite\";\n",
        if tailwind { "import tailwindcss from \"@tailwindcss/vite\";\n" } else { "" },
        stack.plugin_import,
        "\n\nexport default defineConfig({\n  plugins: [",
        stack.plugin,
        if tailwind { ", tailwindcss()" } else { "" },
        "],\n  build: {\n    rolldownOptions: {\n      input: {\n",
        &inputs.concat(),
        "      },\n    },\n  },\n});\n",
    ]
    .concat()
}

/// A part, a layout or a page component file's path.
pub(super) fn component_path(folder: &str, name: &str, extension: &str) -> String {
    [folder, name, ".", extension].concat()
}
