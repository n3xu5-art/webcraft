//! The site as a project for a template system (`docs/design.md` §11.3): a layout made of the shared
//! parts with each page's own content in it, one partial per part, one file per page, the one
//! stylesheet, and the smallest configuration that makes the tool's build give the same pages as the
//! plain export (`about.html`, not `about/`).
//!
//! Every target renders the same [`SiteIr`] and writes elements through [`crate::html`]'s one writer,
//! given the target's [`Syntax`]; none writes an element its own way. We write templates, we don't run
//! them: no template engine is a dependency. The component targets (React, Solid, Vue, Svelte, Web
//! Components) work the same way, one component per page and per shared part.

use std::collections::BTreeSet;

use crate::html::{self, Syntax};
use crate::ir::{Node, PageIr, SiteIr};
use crate::tailwind::{self, Styles, Unmapped};
use crate::{ExportError, OutFile, Site, site_ir, stem_of};

pub mod askama;
pub mod astro;
pub mod eleventy;
pub mod hugo;
pub mod jekyll;
pub mod react;
pub mod solid;
pub mod svelte;
pub mod vite;
pub mod vue;
pub mod web_components;

/// What the site is written as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// Plain HTML and CSS files, one per page: what the plain export writes.
    Html,
    /// An Eleventy project (Nunjucks).
    Eleventy,
    /// A Hugo site.
    Hugo,
    /// A Jekyll site (Liquid).
    Jekyll,
    /// An Astro project.
    Astro,
    /// Askama templates, for a Rust site.
    Askama,
    /// React components (JSX) in a Vite project.
    React,
    /// Solid components (JSX) in a Vite project.
    Solid,
    /// Vue single-file components in a Vite project.
    Vue,
    /// Svelte components in a Vite project.
    Svelte,
    /// Standard Web Components (custom elements), with no build.
    WebComponents,
}

impl Target {
    /// Every target, the plain one first.
    pub const ALL: [Target; 11] = [
        Target::Html,
        Target::Eleventy,
        Target::Hugo,
        Target::Jekyll,
        Target::Astro,
        Target::Askama,
        Target::React,
        Target::Solid,
        Target::Vue,
        Target::Svelte,
        Target::WebComponents,
    ];

    /// The name the command line takes, and the golden folder is called.
    pub fn id(self) -> &'static str {
        match self {
            Target::Html => "html",
            Target::Eleventy => "eleventy",
            Target::Hugo => "hugo",
            Target::Jekyll => "jekyll",
            Target::Astro => "astro",
            Target::Askama => "askama",
            Target::React => "react",
            Target::Solid => "solid",
            Target::Vue => "vue",
            Target::Svelte => "svelte",
            Target::WebComponents => "web-components",
        }
    }

    /// The target an id names (ignoring case), if any.
    pub fn parse(id: &str) -> Option<Target> {
        Target::ALL.into_iter().find(|t| t.id().eq_ignore_ascii_case(id.trim()))
    }

    /// Where the stylesheet the pages link is, when Tailwind's command line builds it (`None` for the
    /// Vite targets, whose plugin builds it in place).
    pub fn built_stylesheet(self) -> Option<&'static str> {
        match self {
            Target::Html | Target::Eleventy | Target::Jekyll | Target::WebComponents => Some(crate::STYLESHEET),
            Target::Hugo | Target::Askama => Some("static/style.css"),
            Target::Astro => Some("public/style.css"),
            Target::React | Target::Solid | Target::Vue | Target::Svelte => None,
        }
    }

    /// The syntax elements are written in for this target.
    pub fn syntax(self) -> Syntax {
        match self {
            Target::Html => Syntax::Html,
            Target::Eleventy => Syntax::Nunjucks,
            Target::Hugo => Syntax::Hugo,
            Target::Jekyll => Syntax::Liquid,
            Target::Astro => Syntax::Astro,
            Target::Askama => Syntax::Askama,
            Target::React => Syntax::Jsx,
            Target::Solid => Syntax::SolidJsx,
            Target::Vue => Syntax::Vue,
            Target::Svelte => Syntax::Svelte,
            Target::WebComponents => Syntax::WebComponent,
        }
    }
}

/// The files of the site for `target`, by path relative to the folder they are written into.
pub fn export_target(site: &Site, target: Target) -> Result<Vec<OutFile>, ExportError> {
    let ir = site_ir(site)?;
    render(&ir, target)
}

/// The files for `target` with its classes written as `styles` say, and what the table of utility
/// classes had no row for (always empty for [`Styles::Plain`]). Nothing about the pages changes but the
/// `class` attributes; the stylesheet becomes Tailwind's input, and the project gains the files that
/// build it ([`tailwind`]).
pub fn export_styled(site: &Site, target: Target, styles: Styles) -> Result<(Vec<OutFile>, Vec<Unmapped>), ExportError> {
    let ir = site_ir(site)?;
    match styles {
        Styles::Plain => Ok((render(&ir, target)?, Vec::new())),
        Styles::Tailwind => {
            let (ir, unmapped) = tailwind::restyle(&ir)?;
            let mut files = render(&ir, target)?;
            if let Some(output) = target.built_stylesheet() {
                // The command line writes the stylesheet the pages link; what is written is its input.
                files.retain(|f| f.path != output);
                files.push(file(tailwind::INPUT, ir.stylesheet.clone()));
                if target == Target::Astro {
                    // Astro has its own package.json, which names the command line itself.
                } else {
                    files.push(file("package.json", tailwind::package_json(&ir, output)));
                }
            }
            Ok((files, unmapped))
        }
    }
}

/// [`export_target`] from a site IR already built.
pub fn render(ir: &SiteIr, target: Target) -> Result<Vec<OutFile>, ExportError> {
    match target {
        Target::Html => html::render(ir).map(|(files, _)| files),
        Target::Eleventy => eleventy::files(ir),
        Target::Hugo => hugo::files(ir),
        Target::Jekyll => jekyll::files(ir),
        Target::Astro => astro::files(ir),
        Target::Askama => askama::files(ir),
        Target::React => react::files(ir),
        Target::Solid => solid::files(ir),
        Target::Vue => vue::files(ir),
        Target::Svelte => svelte::files(ir),
        Target::WebComponents => web_components::files(ir),
    }
}

/// A file.
pub(crate) fn file(path: impl Into<String>, contents: String) -> OutFile {
    OutFile { path: path.into(), contents }
}

/// The stylesheet, as the plain export writes it, at `path`.
pub(crate) fn stylesheet(ir: &SiteIr, path: &str) -> OutFile {
    file(path, ir.stylesheet.clone())
}

/// `text` as a double-quoted string that YAML, TOML and JSON all read the same: `"` and `\` escaped,
/// and every control character and line separator written as `\uXXXX`. Front matter and
/// configuration hold designer-chosen text (a title, the site's name); this is the one place it is
/// quoted, so no value can end its string or start a line of its own.
pub(crate) fn quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len().saturating_add(2));
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}' | '\u{feff}') => {
                // A control character or separator is never above U+FFFF, so four digits do.
                out.push_str(&format!("\\u{:04x}", u32::from(c)));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// `stem`, or `stem-2`, `stem-3`… when it is taken, and now taken.
pub(crate) fn unique(stem: String, used: &mut BTreeSet<String>) -> String {
    let mut candidate = stem.clone();
    let mut n: usize = 1;
    while !used.insert(candidate.clone()) {
        n = n.saturating_add(1);
        candidate = format!("{stem}-{n}");
    }
    candidate
}

/// A file stem for each part of the site, in the order of `ir.parts`: from the part's name as class
/// names are made, never repeated.
pub(crate) fn part_stems(ir: &SiteIr) -> Vec<String> {
    let mut used = BTreeSet::new();
    ir.parts
        .iter()
        .map(|part| {
            let fallback = match &part.node {
                Node::Element(el) => el.tag,
                Node::Text(_) => "part",
            };
            unique(stem_of(&part.name, fallback), &mut used)
        })
        .collect()
}

/// `stem` (lowercase words joined by `-`) as `CamelCase`, put behind `prefix` when it would not start
/// a name.
pub(crate) fn camel(stem: &str, prefix: &str) -> String {
    let mut out = String::new();
    for word in stem.split('-').filter(|w| !w.is_empty()) {
        let mut chars = word.chars();
        if let Some(first) = chars.next() {
            out.push(first.to_ascii_uppercase());
            out.push_str(chars.as_str());
        }
    }
    if out.starts_with(|c: char| c.is_ascii_alphabetic()) { out } else { format!("{prefix}{out}") }
}

/// The part indices that open every page, then those that close it.
pub(crate) fn framing(ir: &SiteIr) -> (&[usize], &[usize]) {
    match &ir.layout {
        Some(layout) => (&layout.before, &layout.after),
        None => (&[], &[]),
    }
}

/// A page's own content: its body without the shared parts, written in `syntax`.
pub(crate) fn content(page: &PageIr, syntax: Syntax) -> Result<String, ExportError> {
    content_in(page, syntax, 0)
}

/// [`content`] indented `levels` more levels, for a component that holds it inside its own markup.
pub(crate) fn content_in(page: &PageIr, syntax: Syntax, levels: usize) -> Result<String, ExportError> {
    let nodes = page.body.get(page.content.clone()).unwrap_or(&[]);
    html::fragment(nodes, syntax, &page.slug, levels)
}

/// Each part of the site written in `syntax`, as its own file's text, with the file stem it is
/// written to, in the order of `ir.parts`.
pub(crate) fn parts(ir: &SiteIr, syntax: Syntax) -> Result<Vec<(String, String)>, ExportError> {
    parts_in(ir, syntax, 0)
}

/// [`parts`] indented `levels` more levels.
pub(crate) fn parts_in(ir: &SiteIr, syntax: Syntax, levels: usize) -> Result<Vec<(String, String)>, ExportError> {
    let stems = part_stems(ir);
    ir.parts
        .iter()
        .zip(stems)
        .map(|(part, stem)| html::fragment(std::slice::from_ref(&part.node), syntax, &part.name, levels).map(|text| (stem, text)))
        .collect()
}

/// `name`, or `name2`, `name3`… when it is taken, and now taken: an identifier stays one.
pub(crate) fn unique_ident(name: String, used: &mut BTreeSet<String>) -> String {
    let mut candidate = name.clone();
    let mut n: usize = 1;
    while !used.insert(candidate.clone()) {
        n = n.saturating_add(1);
        candidate = format!("{name}{n}");
    }
    candidate
}

/// The component name of each part, in the order of `ir.parts`, and of each page, in the order of
/// `ir.pages`: `CamelCase` from the file stems, never one of `reserved` (the names the project's own
/// files take, and globals a component would shadow), never repeated within parts or within pages.
pub(crate) fn component_names(ir: &SiteIr, reserved: &[&str]) -> (Vec<String>, Vec<String>) {
    let name = |stem: &str, fallback: &str, used: &mut BTreeSet<String>| {
        let name = camel(stem, fallback);
        let name = if reserved.contains(&name.as_str()) { format!("{name}{fallback}") } else { name };
        unique_ident(name, used)
    };
    let mut used = BTreeSet::new();
    let parts = part_stems(ir).iter().map(|stem| name(stem, "Part", &mut used)).collect();
    let mut used = BTreeSet::new();
    let pages = ir.pages.iter().map(|page| name(&page.slug, "Page", &mut used)).collect();
    (parts, pages)
}

/// The document head and tail of a layout: `head` up to `<body>` with the engine's own tag for the
/// title, each `before` line, then `middle`, then each `after` line, then the closing tags.
pub(crate) fn layout(lang: &str, title: &str, before: &[String], middle: &str, after: &[String]) -> String {
    let mut s = html::document_head(lang, title);
    for line in before {
        s.push_str(line);
        s.push('\n');
    }
    s.push_str(middle);
    s.push('\n');
    for line in after {
        s.push_str(line);
        s.push('\n');
    }
    s.push_str(html::DOCUMENT_END);
    s
}

/// The include line for each of `indices`, from `line(stem)`.
pub(crate) fn lines(indices: &[usize], stems: &[String], line: impl Fn(&str) -> String) -> Vec<String> {
    indices.iter().filter_map(|&i| stems.get(i)).map(|stem| line(stem)).collect()
}
