//! Hugo (Go templates). Writes:
//!
//! - `hugo.toml`: the title, the language (`locale`: Hugo 0.158 deprecated `languageCode`), `disableHugoGeneratorInject` (Hugo adds a generator
//!   `meta` otherwise: found by a real build; every element is the designer's), `uglyURLs = true` (so `content/about.html` builds to
//!   `about.html`), the page kinds a plain site has none of turned off, and the permission to read
//!   HTML content, which Hugo denies by default;
//! - `layouts/_default/baseof.html`: the head, the parts before the content as partials,
//!   `{{ block "main" . }}`, the parts after;
//! - `layouts/partials/<part>.html`: one per shared part;
//! - `layouts/_default/single.html` and `layouts/index.html`: `main` is `{{ .Content }}`;
//! - `content/_index.html` for the page called `index`, `content/<slug>.html` for the others, each with
//!   TOML front matter (`title`) and the page's own content;
//! - `content/_index.md` or `content/<slug>.md` instead for a page whose own content is plain Markdown (#185c2): its text, rendered
//!   by Hugo's Markdown; wrapper elements around it go in `layouts/_default/markdown.html` (one per distinct wrapper, named in the
//!   front matter's `layout`). A site with such a page turns off Goldmark's typographer and linkify, which WebCraft's Markdown
//!   doesn't do;
//! - `static/style.css`.
//!
//! Delimiters in the designer's text are neutralised by [`Syntax::Hugo`]. A site with no page called
//! `index` still gets the home page Hugo always builds, with the shared parts and nothing between.

use super::{AtMarker, coded, content, file, framing, layout, lines, markdown_layouts, markdown_text, part_stems, parts, quoted, stylesheet};
use crate::html::Syntax;
use crate::ir::SiteIr;
use crate::{ExportError, OutFile};

pub fn files(ir: &SiteIr) -> Result<Vec<OutFile>, ExportError> {
    let syntax = Syntax::Hugo;
    let stems = part_stems(ir);
    let (before, after) = framing(ir);
    let partial = |stem: &str| ["{{ partial \"", stem, ".html\" . }}"].concat();
    let baseof = layout(
        &syntax.escape(&ir.lang),
        "{{ .Title }}",
        &ir.head,
        &lines(before, &stems, partial),
        "{{ block \"main\" . }}{{ end }}",
        &lines(after, &stems, partial),
    );
    let md = markdown_layouts(ir, syntax, webcraft_model::IslandSyntax::GoTemplate, "{{ .Content }}")?;
    let mut config = [
        "title = ",
        &quoted(&ir.name),
        "\nlocale = ",
        &quoted(&ir.lang),
        "\nuglyURLs = true\ndisableHugoGeneratorInject = true\ndisableKinds = [\"404\", \"robotstxt\", \"rss\", \"section\", \"sitemap\", \"taxonomy\", \"term\"]\n\n[security]\n  allowContent = ['! ^text/org$']\n",
    ]
    .concat();
    if md.pages.iter().any(Option::is_some) {
        // Goldmark's typographer (curly quotes, dashes) and linkify (bare addresses as links) are on by default; WebCraft's
        // Markdown does neither, so the page would say something else.
        config.push_str("\n[markup.goldmark.extensions]\n  linkify = false\n  [markup.goldmark.extensions.typographer]\n    disable = true\n");
    }
    let main = "{{ define \"main\" }}{{ .Content }}{{ end }}\n";
    let mut out = vec![
        file("hugo.toml", config),
        file("layouts/_default/baseof.html", baseof),
        file("layouts/_default/single.html", main.to_owned()),
        file("layouts/index.html", main.to_owned()),
    ];
    for (stem, text) in parts(ir, syntax)? {
        out.push(file(["layouts/partials/", &stem, ".html"].concat(), text));
    }
    for (name, markup) in &md.layouts {
        out.push(file(["layouts/_default/", name, ".html"].concat(), ["{{ define \"main\" }}", markup.trim_end(), "{{ end }}\n"].concat()));
    }
    for (page, as_md) in ir.pages.iter().zip(&md.pages) {
        let mut text = ["+++\ntitle = ", &quoted(&page.title), "\n"].concat();
        if let (Some(layout), Some(page_md)) = (as_md, &page.markdown) {
            if let Some(layout) = layout {
                text.push_str(&["layout = ", &quoted(layout), "\n"].concat());
            }
            text.push_str("+++\n");
            text.push_str(&markdown_text(&page_md.source));
            let path = if page.slug == "index" { "content/_index.md".to_owned() } else { ["content/", &page.slug, ".md"].concat() };
            out.push(file(path, text));
            continue;
        }
        if let Some(code) = coded(page, syntax, AtMarker::Own)? {
            // Hugo renders templates from `layouts/`, not from content: the page's code is its own
            // template, chosen by the front matter's `layout` (the home page's is `layouts/index.html`). The
            // base wraps it, so the page's own content stands at its marker.
            let layout = ["page-", &page.slug].concat();
            if page.slug == "index" {
                out.retain(|f| f.path != "layouts/index.html");
                out.push(file("layouts/index.html", code));
            } else {
                text.push_str(&["layout = ", &quoted(&layout), "\n"].concat());
                out.push(file(["layouts/_default/", &layout, ".html"].concat(), code));
            }
            text.push_str("+++\n");
            let path = if page.slug == "index" { "content/_index.html".to_owned() } else { ["content/", &page.file].concat() };
            out.push(file(path, text));
            continue;
        }
        text.push_str("+++\n");
        text.push_str(&content(page, syntax)?);
        let path = if page.slug == "index" { "content/_index.html".to_owned() } else { ["content/", &page.file].concat() };
        out.push(file(path, text));
    }
    out.push(stylesheet(ir, "static/style.css"));
    out.extend(super::script_files(ir, "static/style.css"));
    Ok(out)
}
