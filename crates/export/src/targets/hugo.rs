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
//! - `static/style.css`.
//!
//! Delimiters in the designer's text are neutralised by [`Syntax::Hugo`]. A site with no page called
//! `index` still gets the home page Hugo always builds, with the shared parts and nothing between.

use super::{AtMarker, coded, content, file, framing, layout, lines, part_stems, parts, quoted, stylesheet};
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
    let config = [
        "title = ",
        &quoted(&ir.name),
        "\nlocale = ",
        &quoted(&ir.lang),
        "\nuglyURLs = true\ndisableHugoGeneratorInject = true\ndisableKinds = [\"404\", \"robotstxt\", \"rss\", \"section\", \"sitemap\", \"taxonomy\", \"term\"]\n\n[security]\n  allowContent = ['! ^text/org$']\n",
    ]
    .concat();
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
    for page in &ir.pages {
        let mut text = ["+++\ntitle = ", &quoted(&page.title), "\n"].concat();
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
