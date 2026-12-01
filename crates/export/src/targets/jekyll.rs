//! Jekyll (Liquid). Writes:
//!
//! - `_config.yml`: the site's title;
//! - `_layouts/default.html`: the head, the parts before the content, `{{ content }}`, the parts after;
//! - `_includes/<part>.html`: one per shared part;
//! - `<slug>.html` per page: front matter (`layout: default`, `title`) and the page's own content, or the page's code with that
//!   content at its marker (a page keeps its own path, so `about.html` builds to `about.html`);
//! - `style.css`, which has no front matter and so is copied as it is.
//!
//! Delimiters in the designer's text are neutralised by [`Syntax::Liquid`].

use super::{AtMarker, coded, content, file, framing, layout, lines, part_stems, parts, quoted, stylesheet};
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
    for page in &ir.pages {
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
