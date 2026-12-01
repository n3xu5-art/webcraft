//! askama, for a Rust site (n3xu5's sites, `SITES.md`). Writes:
//!
//! - `templates/base.html`: the head with `{% block title %}`, the parts before the content included,
//!   `{% block content %}`, the parts after (called `base-layout.html` instead when a page is called
//!   `base`, so a page never replaces it);
//! - `templates/parts/<part>.html`: one per shared part;
//! - `templates/<slug>.html` per page: it extends the base and fills the two blocks;
//! - `static/style.css`;
//! - `README.md`: the struct each page template needs. The Rust is the site's own: the templates hold
//!   no variables, so each struct is a unit struct.
//!
//! Delimiters in the designer's text are neutralised by [`Syntax::Askama`].

use std::collections::BTreeSet;

use super::{AtMarker, camel, coded, content, extends, file, framing, layout, lines, part_stems, parts, stylesheet, unique};
use crate::html::Syntax;
use crate::ir::SiteIr;
use crate::{ExportError, OutFile};

pub fn files(ir: &SiteIr) -> Result<Vec<OutFile>, ExportError> {
    let syntax = Syntax::Askama;
    let stems = part_stems(ir);
    let (before, after) = framing(ir);
    let include = |stem: &str| ["{% include \"parts/", stem, ".html\" %}"].concat();
    let base_html = layout(
        &syntax.escape(&ir.lang),
        "{% block title %}{% endblock %}",
        &ir.head,
        &lines(before, &stems, include),
        "{% block content %}{% endblock %}",
        &lines(after, &stems, include),
    );
    // Pages and the base are in one folder, and a slug is any of a-z, 0-9 and -: keep clear of them.
    let slugs: BTreeSet<&str> = ir.pages.iter().map(|p| p.slug.as_str()).collect();
    let mut base = "base".to_owned();
    while slugs.contains(base.as_str()) {
        base = if base == "base" { "base-layout".to_owned() } else { format!("{base}-x") };
    }
    let base_file = [&base, ".html"].concat();
    let mut out = vec![file(["templates/", &base_file].concat(), base_html)];
    for (stem, text) in parts(ir, syntax)? {
        out.push(file(["templates/parts/", &stem, ".html"].concat(), text));
    }
    let mut used = BTreeSet::new();
    let mut readme = String::from(
        "# Templates for askama\n\nThese templates were written by WebCraft for a site built with [askama](https://askama.rs). \
The Rust that renders them is the site's own; WebCraft writes none.\n\n\
Each page template holds its content as it is, with no variables, so each needs only a unit struct. \
Put the folders `templates` and `static` where askama looks for them (`templates` beside `Cargo.toml` by default), then:\n\n```rust\n",
    );
    for page in &ir.pages {
        // A page with Jinja code is that code with the page's markup at its marker: it extends and fills
        // blocks as it likes. When it extends, the base draws the shared parts and the marker holds the page's
        // own content; with no `extends` there is no layout, so the marker holds the whole body.
        let at = if page.code.as_ref().is_some_and(|c| extends(&c.source)) { AtMarker::Own } else { AtMarker::Body };
        let text = match coded(page, syntax, at)? {
            Some(code) => code,
            None => {
                let mut text =
                    ["{% extends \"", &base_file, "\" %}\n{% block title %}", &syntax.escape(&page.title), "{% endblock %}\n{% block content %}\n"]
                        .concat();
                text.push_str(&content(page, syntax)?);
                text.push_str("{% endblock %}\n");
                text
            }
        };
        out.push(file(["templates/", &page.file].concat(), text));
        let name = unique(camel(&page.slug, "Page"), &mut used);
        readme.push_str(&["#[derive(askama::Template)]\n#[template(path = \"", &page.file, "\")]\nstruct ", &name, ";\n\n"].concat());
    }
    readme.push_str(
        "```\n\nServe each page at its own name (`about.html` at `/about.html`: the links between pages use those names) \
and `static/style.css` at `/style.css`, which every page links to.\n",
    );
    if ir.styles == crate::tailwind::Styles::Tailwind {
        readme.push_str("\n`static/style.css` is built by Tailwind from `tailwind.css`: run `npm install`, then `npm run css`, before serving.\n");
    }
    out.push(stylesheet(ir, "static/style.css"));
    out.extend(super::script_files(ir, "static/style.css"));
    out.push(file("README.md", readme));
    Ok(out)
}
