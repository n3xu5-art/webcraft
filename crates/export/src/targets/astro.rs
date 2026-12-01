//! Astro. Writes:
//!
//! - `package.json` naming `astro`, the one dependency, and `astro.config.mjs` with
//!   `build.format: 'file'` (so `src/pages/about.astro` builds to `about.html`);
//! - `src/layouts/Base.astro`: the head, the parts before the slot as components, `<slot />`, the parts
//!   after;
//! - `src/components/<Part>.astro`: one per shared part;
//! - `src/pages/<slug>.astro` per page: the layout around the page's own content, with the title passed
//!   as a quoted string constant of the page's front matter. A page with code of its own is its code's
//!   front matter (with the layout's import first) and its markup inside `<Base title="…">`, the page's own
//!   content at the marker; a code that holds an `<html>` element is a document of its own and is written
//!   with the whole body, as the code says;
//! - `public/style.css`.
//!
//! Astro reads `{` and `}` as an expression, so [`Syntax::Astro`] writes both as character
//! references in text and attribute values.

use std::collections::BTreeSet;

use super::{AtMarker, astro_coded, camel, coded, content, file, framing, layout, part_stems, parts, quoted, stylesheet, unique};
use crate::html::Syntax;
use crate::ir::SiteIr;
use crate::{ExportError, OutFile, stem_of};

/// Names a part's component may not take: ones this module's files already use, and globals a page
/// or layout would shadow.
const RESERVED: &[&str] =
    &["Astro", "Base", "Object", "Array", "String", "Number", "Boolean", "Symbol", "Promise", "Error", "Date", "Map", "Set", "JSON", "Math"];

pub fn files(ir: &SiteIr) -> Result<Vec<OutFile>, ExportError> {
    let syntax = Syntax::Astro;
    let stems = part_stems(ir);
    let mut used = BTreeSet::new();
    let names: Vec<String> = stems
        .iter()
        .map(|stem| {
            let name = camel(stem, "Part");
            let name = if RESERVED.contains(&name.as_str()) { format!("{name}Part") } else { name };
            unique(name, &mut used)
        })
        .collect();
    let (before, after) = framing(ir);
    let mut frontmatter = String::from("---\n");
    for name in before.iter().chain(after).filter_map(|&i| names.get(i)) {
        frontmatter.push_str(&["import ", name, " from '../components/", name, ".astro';\n"].concat());
    }
    frontmatter.push_str("const { title } = Astro.props;\n---\n");
    let tag = |name: &str| ["<", name, " />"].concat();
    let before_tags: Vec<String> = before.iter().filter_map(|&i| names.get(i)).map(|n| tag(n)).collect();
    let after_tags: Vec<String> = after.iter().filter_map(|&i| names.get(i)).map(|n| tag(n)).collect();
    let mut base = frontmatter;
    // Astro bundles a `<script>` unless it is `is:inline`; the switch's script must be linked as written, before the first paint.
    let head = ir.head.replace("<script src=", "<script is:inline src=");
    base.push_str(&layout(&syntax.escape(&ir.lang), "{title}", &head, &before_tags, "<slot />", &after_tags));
    let mut out = vec![file("package.json", package(ir)), file("astro.config.mjs", CONFIG.to_owned()), file("src/layouts/Base.astro", base)];
    for ((_, text), name) in parts(ir, syntax)?.into_iter().zip(&names) {
        out.push(file(["src/components/", name, ".astro"].concat(), text));
    }
    for page in &ir.pages {
        // A page with code and a layout: the layout wraps the code's markup, which holds the page's own content.
        // A page whose markup is a document of its own is written as the code says, with its whole body.
        if let Some(text) = astro_coded(page, syntax)? {
            out.push(file(["src/pages/", &page.slug, ".astro"].concat(), text));
            continue;
        }
        if let Some(text) = coded(page, syntax, AtMarker::Body)? {
            out.push(file(["src/pages/", &page.slug, ".astro"].concat(), text));
            continue;
        }
        let mut text = String::from("---\nimport Base from '../layouts/Base.astro';\n");
        text.push_str(&["const title = ", &quoted(&page.title), ";\n---\n<Base title={title}>\n"].concat());
        text.push_str(&content(page, syntax)?);
        text.push_str("</Base>\n");
        out.push(file(["src/pages/", &page.slug, ".astro"].concat(), text));
    }
    out.push(stylesheet(ir, "public/style.css"));
    out.extend(super::script_files(ir, "public/style.css"));
    Ok(out)
}

fn package(ir: &SiteIr) -> String {
    let name = stem_of(&ir.name, "site");
    if ir.styles == crate::tailwind::Styles::Tailwind {
        // The command line writes public/style.css first; Astro copies it.
        return [
            "{\n  \"name\": ",
            &quoted(&name),
            ",\n  \"private\": true,\n  \"type\": \"module\",\n  \"scripts\": {\n    \"css\": \"tailwindcss -i tailwind.css -o public/style.css\",\n    \"build\": \"npm run css && astro build\"\n  },\n  \"dependencies\": {\n    \"astro\": \"^7.0.0\"\n  },\n  \"devDependencies\": {\n    \"@tailwindcss/cli\": \"",
            crate::tailwind::TAILWIND_RANGE,
            "\",\n    \"tailwindcss\": \"",
            crate::tailwind::TAILWIND_RANGE,
            "\"\n  }\n}\n",
        ]
        .concat();
    }
    ["{\n  \"name\": ", &quoted(&name), ",\n  \"private\": true,\n  \"type\": \"module\",\n  \"scripts\": {\n    \"build\": \"astro build\"\n  },\n  \"dependencies\": {\n    \"astro\": \"^7.0.0\"\n  }\n}\n"].concat()
}

const CONFIG: &str = "// Written by WebCraft. Builds the same pages as its plain export: about.html, not about/index.html.
import { defineConfig } from 'astro/config';

export default defineConfig({
  build: { format: 'file' },
});
";
