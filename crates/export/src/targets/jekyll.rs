//! Jekyll (Liquid). Writes:
//!
//! - `_config.yml`: the site's title;
//! - `_layouts/default.html`: the head, the parts before the content, `{{ content }}`, the parts after;
//! - `_includes/<part>.html`: one per shared part;
//! - `<slug>.html` per page: front matter (`layout: default`, `title`) and the page's own content, or the page's code with that
//!   content at its marker (a page keeps its own path, so `about.html` builds to `about.html`);
//! - `<slug>.md` instead for a page whose own content is plain Markdown (#185c): its text, with `render_with_liquid: false` so
//!   Jekyll leaves it to its Markdown; a page whose Markdown sits inside wrapper elements goes in `_layouts/markdown.html`
//!   (one per distinct wrapper), which holds them around `{{ content }}` inside `default`;
//! - `style.css`, which has no front matter and so is copied as it is.
//!
//! Delimiters in the designer's text are neutralised by [`Syntax::Liquid`].

use super::{
    AtMarker, coded, content, file, framing, layout, lines, markdown_file, markdown_layouts, markdown_text, part_stems, parts, quoted, stylesheet,
};
use crate::html::Syntax;
use crate::ir::SiteIr;
use crate::{ExportError, OutFile};

pub fn files(ir: &SiteIr) -> Result<Vec<OutFile>, ExportError> {
    let syntax = Syntax::Liquid;
    let stems = part_stems(ir);
    let (before, after) = framing(ir);
    let include = |stem: &str| ["{% include ", stem, ".html %}"].concat();
    let default = layout(
        &syntax.escape(&ir.lang),
        "{{ page.title | escape }}",
        &ir.head,
        &lines(before, &stems, include),
        "{{ content }}",
        &lines(after, &stems, include),
    );
    let mut out = vec![file("_config.yml", ["title: ", &quoted(&ir.name), "\n"].concat()), file("_layouts/default.html", default)];
    for (stem, text) in parts(ir, syntax)? {
        out.push(file(["_includes/", &stem, ".html"].concat(), text));
    }
    let md = markdown_layouts(ir, syntax, webcraft_model::IslandSyntax::Liquid, "{{ content }}")?;
    for (name, markup) in &md.layouts {
        out.push(file(["_layouts/", name, ".html"].concat(), ["---\nlayout: default\n---\n", markup].concat()));
    }
    for (page, as_md) in ir.pages.iter().zip(&md.pages) {
        if let (Some(layout), Some(page_md)) = (as_md, &page.markdown) {
            let layout = layout.as_deref().unwrap_or("default");
            let mut text = ["---\nlayout: ", layout, "\n"].concat();
            text.push_str(&["title: ", &quoted(&page.title), "\nrender_with_liquid: false\n---\n"].concat());
            text.push_str(&markdown_text(&page_md.source));
            out.push(file(markdown_file(&page.file), text));
            continue;
        }
        if let Some(code) = coded(page, syntax, AtMarker::Own)? {
            // The layout draws the shared parts; the code holds the page's own content at its marker.
            let mut text = String::from("---\nlayout: default\n");
            text.push_str(&["title: ", &quoted(&page.title), "\n---\n"].concat());
            text.push_str(&code);
            out.push(file(page.file.clone(), text));
            continue;
        }
        let mut text = String::from("---\nlayout: default\n");
        text.push_str(&["title: ", &quoted(&page.title), "\n---\n"].concat());
        text.push_str(&content(page, syntax)?);
        out.push(file(page.file.clone(), text));
    }
    out.push(stylesheet(ir, "style.css"));
    out.extend(super::script_files(ir, "style.css"));
    Ok(out)
}
