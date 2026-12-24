//! Zola (Tera templates). Writes:
//!
//! - `config.toml`: `base_url` (`/`), the title, the language, and Sass and the search index turned off;
//! - `templates/base.html`: the head with `{% block title %}`, the parts before the content included,
//!   `{% block content %}`, the parts after;
//! - `templates/parts/<part>.html`: one per shared part;
//! - `templates/index.html` for the page called `index` (Zola's home page), and `templates/pages/<slug>.html` for
//!   each other page: each extends the base and fills the two blocks with the page's title and its own content;
//! - `content/_index.md`, the home page's front matter, and `content/<slug>.md` per other page, front matter only
//!   (`title`, and `template` naming the page's template): the content lives in the template, so no Markdown is
//!   read;
//!   A page whose own content is plain Markdown whose links are all absolute (#185c2, `crate::markdown::plain_for_folders`) has
//!   its text in its content file instead, after the front matter, and its template holds `{{ page.content | safe }}`
//!   (`section.content` for the home page) where the Markdown was, inside any wrapper elements;
//! - `static/style.css`, and the site's other files beside it.
//!
//! Zola writes every page as a folder (`about/index.html`) and has no setting for `about.html`, so this target's
//! addresses are folders: a link to `about.html` becomes `/about/`, `index.html` becomes `/`, and every other
//! address relative to the site (an image, the stylesheet, a script) starts from the site's root (`/rule.png`),
//! since a page now sits one folder down. Addresses with a scheme, starting with `/` or `#`, or empty are kept.
//! Put the site's images and other files in `static/`, which Zola copies to the root as they are.
//!
//! Delimiters in the designer's text are neutralised by [`Syntax::Tera`]. A site with no page called `index` still
//! gets the home page Zola always builds, with the shared parts and nothing between.

use std::collections::BTreeSet;

use super::{file, framing, lines, markdown_layouts_if, markdown_text, part_stems, parts, quoted, stylesheet};
use crate::html::{self, Syntax};
use crate::ir::{Node, SiteIr};
use crate::{ExportError, OutFile};

/// The attributes that hold an address. `srcset` holds several, each followed by its size.
const ADDRESSES: [&str; 6] = ["href", "src", "action", "poster", "formaction", "srcset"];

pub fn files(ir: &SiteIr) -> Result<Vec<OutFile>, ExportError> {
    let syntax = Syntax::Tera;
    let ir = &rebased(ir);
    let stems = part_stems(ir);
    let (before, after) = framing(ir);
    let include = |stem: &str| ["{% include \"parts/", stem, ".html\" %}"].concat();
    let mut base =
        html::document_head_with(&syntax.escape(&ir.lang), "{% block title %}{% endblock title %}", &["/", crate::STYLESHEET].concat(), &ir.head);
    for line in lines(before, &stems, include) {
        base.push_str(&line);
        base.push('\n');
    }
    base.push_str("{% block content %}{% endblock content %}\n");
    for line in lines(after, &stems, include) {
        base.push_str(&line);
        base.push('\n');
    }
    base.push_str(html::DOCUMENT_END);
    let config = [
        "base_url = \"/\"\ntitle = ",
        &quoted(&ir.name),
        "\ndefault_language = ",
        &quoted(&ir.lang),
        "\ncompile_sass = false\nbuild_search_index = false\n",
    ]
    .concat();
    let mut out = vec![file("config.toml", config), file("templates/base.html", base)];
    for (stem, text) in parts(ir, syntax)? {
        out.push(file(["templates/parts/", &stem, ".html"].concat(), text));
    }
    let template = |title: &str, content: &str| {
        [
            "{% extends \"base.html\" %}\n{% block title %}",
            &syntax.escape(title),
            "{% endblock title %}\n{% block content %}\n",
            content,
            "{% endblock content %}\n",
        ]
        .concat()
    };
    let mut home = false;
    let plain = crate::markdown::plain_for_folders;
    let pages_md = markdown_layouts_if(ir, syntax, webcraft_model::IslandSyntax::Html, "{{ page.content | safe }}", plain)?;
    let home_md = markdown_layouts_if(ir, syntax, webcraft_model::IslandSyntax::Html, "{{ section.content | safe }}", plain)?;
    for (i, page) in ir.pages.iter().enumerate() {
        let index = page.slug == "index";
        let md = if index { &home_md } else { &pages_md };
        // A Markdown page: its text in its content file, and the template draws it where the element was.
        let (own, body) = match (md.pages.get(i), &page.markdown) {
            (Some(Some(layout)), Some(page_md)) => {
                let slot = if index { "{{ section.content | safe }}\n" } else { "{{ page.content | safe }}\n" };
                let around = layout.as_ref().and_then(|name| md.layouts.iter().find(|(n, _)| n == name)).map(|(_, m)| m.clone());
                (around.unwrap_or_else(|| slot.to_owned()), markdown_text(&page_md.source))
            }
            _ => (super::content(page, syntax)?, String::new()),
        };
        if index {
            home = true;
            out.push(file("templates/index.html", template(&page.title, &own)));
            out.push(file("content/_index.md", ["+++\ntitle = ", &quoted(&page.title), "\n+++\n", &body].concat()));
        } else {
            let name = ["pages/", &page.slug, ".html"].concat();
            out.push(file(["templates/", &name].concat(), template(&page.title, &own)));
            let front = ["+++\ntitle = ", &quoted(&page.title), "\ntemplate = ", &quoted(&name), "\n+++\n", &body].concat();
            out.push(file(["content/", &page.slug, ".md"].concat(), front));
        }
    }
    if !home {
        out.push(file("templates/index.html", template(&ir.name, "")));
        out.push(file("content/_index.md", ["+++\ntitle = ", &quoted(&ir.name), "\n+++\n"].concat()));
    }
    out.push(stylesheet(ir, "static/style.css"));
    out.extend(super::script_files(ir, "static/style.css"));
    Ok(out)
}

/// `ir` with every address written as Zola serves the site: a page at its folder, anything else of the site's from
/// the root ([`address`]). The head's markup is rewritten the same way.
fn rebased(ir: &SiteIr) -> SiteIr {
    rebased_with(ir.clone(), &ir.pages.iter().map(|p| p.file.clone()).collect())
}

/// `ir` with every address of the site's own written from the root and each page still at its file (`about.html` is `/about.html`), so a
/// page works at whatever address it is answered.
pub(crate) fn from_root(ir: SiteIr) -> SiteIr {
    SiteIr { stylesheet_href: "/style.css", ..rebased_with(ir, &BTreeSet::new()) }
}

/// `ir` with its addresses rewritten by [`address`], given the files of the pages that are at a folder.
fn rebased_with(mut ir: SiteIr, pages: &BTreeSet<String>) -> SiteIr {
    for page in &mut ir.pages {
        rebase_nodes(&mut page.body, pages);
    }
    for part in &mut ir.parts {
        rebase_nodes(std::slice::from_mut(&mut part.node), pages);
    }
    ir.head = rebased_markup(&ir.head, pages);
    if let Some(sitemap) = &mut ir.sitemap {
        for path in &mut sitemap.paths {
            if let Some(file) = path.strip_prefix('/').filter(|f| !f.is_empty()) {
                *path = address(file, pages);
            }
        }
    }
    ir
}

fn rebase_nodes(nodes: &mut [Node], pages: &BTreeSet<String>) {
    for node in nodes {
        if let Node::Element(el) = node {
            for (name, value) in &mut el.attrs {
                *value = rebased_value(name, value, pages);
            }
            rebase_nodes(&mut el.children, pages);
        }
    }
}

/// The value of attribute `name` rewritten by [`address`] when it holds addresses (`srcset` holds several, each
/// with its size), and as it is otherwise.
fn rebased_value(name: &str, value: &str, pages: &BTreeSet<String>) -> String {
    if name == "srcset" {
        value
            .split(',')
            .map(|candidate| {
                let candidate = candidate.trim();
                match candidate.split_once(char::is_whitespace) {
                    Some((url, size)) => [address(url, pages).as_str(), " ", size.trim()].concat(),
                    None => address(candidate, pages),
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    } else if ADDRESSES.contains(&name) {
        address(value, pages)
    } else {
        value.to_owned()
    }
}

/// `markup` with the double-quoted value of each address attribute ([`ADDRESSES`], after white space) rewritten as
/// [`rebased_value`] does. For the head, which is the export's own markup (a script's link), and for comparing a
/// real Zola build with the plain export; the elements of the site are rewritten in the IR, never as text.
pub fn rebased_markup(markup: &str, pages: &BTreeSet<String>) -> String {
    let mut out = String::with_capacity(markup.len());
    let mut rest = markup;
    loop {
        let next = ADDRESSES
            .iter()
            .flat_map(|name| [" ", "\n", "\t"].map(move |lead| (lead, *name)))
            .filter_map(|(lead, name)| {
                rest.find(&[lead, name, "=\""].concat()).map(|at| (at, lead.len().saturating_add(name.len()).saturating_add(2), name))
            })
            .min();
        let Some((at, len, name)) = next else { break };
        let start = at.saturating_add(len);
        let Some(end) = rest.get(start..).and_then(|tail| tail.find('"')).map(|e| start.saturating_add(e)) else { break };
        out.push_str(rest.get(..start).unwrap_or(""));
        out.push_str(&rebased_value(name, rest.get(start..end).unwrap_or(""), pages));
        rest = rest.get(end..).unwrap_or("");
    }
    out.push_str(rest);
    out
}

/// Where `value` points once Zola has built the site, given the files of the site's pages: `index.html` is `/`, a
/// page's file is its folder (`about.html` is `/about/`), and any other address relative to the site starts from
/// the root. An address with a scheme, starting with `/`, `#` or `?`, or empty is kept. A query or fragment stays on.
pub fn address(value: &str, pages: &BTreeSet<String>) -> String {
    let keep = value.is_empty() || value.starts_with(['/', '#', '?']) || has_scheme(value);
    if keep {
        return value.to_owned();
    }
    let cut = value.find(['?', '#']).unwrap_or(value.len());
    let (path, rest) = value.split_at(cut);
    let path = path.strip_prefix("./").unwrap_or(path);
    if path == "index.html" {
        return ["/", rest].concat();
    }
    if pages.contains(path)
        && let Some(stem) = path.strip_suffix(".html")
    {
        return ["/", stem, "/", rest].concat();
    }
    ["/", path, rest].concat()
}

/// Whether `value` starts with a URL scheme (`https:`, `mailto:`, `data:`…): letters, then digits, `+`, `-` or `.`,
/// then `:`, all before any `/`, `?` or `#`.
fn has_scheme(value: &str) -> bool {
    let Some(colon) = value.find(':') else { return false };
    let scheme = value.get(..colon).unwrap_or("");
    scheme.starts_with(|c: char| c.is_ascii_alphabetic()) && scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
}
