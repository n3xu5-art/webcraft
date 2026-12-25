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
use webcraft_model::IslandSyntax;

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
pub mod zola;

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
    /// A Zola site (Tera templates). Its pages are folders (`about/`), as Zola writes every page.
    Zola,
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
    pub const ALL: [Target; 12] = [
        Target::Html,
        Target::Eleventy,
        Target::Hugo,
        Target::Jekyll,
        Target::Astro,
        Target::Askama,
        Target::Zola,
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
            Target::Zola => "zola",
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
            Target::Hugo | Target::Askama | Target::Zola => Some("static/style.css"),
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
            Target::Zola => Syntax::Tera,
            Target::React => Syntax::Jsx,
            Target::Solid => Syntax::SolidJsx,
            Target::Vue => Syntax::Vue,
            Target::Svelte => Syntax::Svelte,
            Target::WebComponents => Syntax::WebComponent,
        }
    }

    /// The syntax elements are written in for this target on this site: [`Target::syntax`], except
    /// that React and Solid write TypeScript (TSX) when the site holds code in it ([`typescript`]).
    pub fn syntax_for(self, ir: &SiteIr) -> Syntax {
        match (self, typescript(ir, self)) {
            (Target::React, true) => Syntax::Tsx,
            (Target::Solid, true) => Syntax::SolidTsx,
            _ => self.syntax(),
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
    export_report(site, target, styles).map(|(files, report)| (files, report.unmapped))
}

/// What an export tells the person besides its files: what the Tailwind pass had no utility for, and
/// the code the target did not write.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Report {
    pub unmapped: Vec<Unmapped>,
    pub kept_code: Vec<KeptCode>,
    /// The questions to the client that were left out of the live site, in page order and, on a page,
    /// document order.
    pub left_out: Vec<LeftOut>,
    /// The videos the site loads from another party, one each, in page order and, on a page, document order.
    pub third_party: Vec<crate::video::ThirdParty>,
    /// What a host's content security policy needs for them, in one line; empty with none.
    pub csp: String,
    /// The pages whose `access` isn't `anyone`, in page order. A static export writes each as an ordinary file, open to
    /// everyone: only `webcraft-cli serve` keeps it private (`docs/design.md` §20.1).
    pub private_pages: Vec<PrivatePage>,
    /// The pages that hold a sign-out button, in page order: a static export writes its form, and only `webcraft-cli serve`
    /// takes the POST, so there it signs no one out (WC-24d).
    pub sign_out_pages: Vec<SignOutPage>,
    /// The Tailwind input includes kept stylesheet code. Its class names are the source's, so they won't match utilities.
    pub tailwind_style: bool,
    /// The pages that show data (a hole, a repeat or an item page), in page order: a static export writes each with the holes empty and
    /// a repeat's children once, and only `webcraft-cli serve` fills them (WC-28a).
    pub data_pages: Vec<DataPage>,
    /// Why no `deploy/` folder (containers for the services) was written for a site that lists services: it has the onion profile
    /// (WC-26d). `None` otherwise.
    pub containers_skipped: Option<String>,
}

/// A page that shows data, which a static export can't fill.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataPage {
    /// The page's slug.
    pub page: String,
}

impl std::fmt::Display for DataPage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "page {:?} shows data, but a static export leaves its holes empty and draws a repeat's children once: only webcraft-cli serve fills this page",
            self.page
        )
    }
}

/// The pages of `site` that show data, in page order.
pub fn data_pages(site: &Site) -> Vec<DataPage> {
    site.pages.iter().filter(|p| webcraft_model::page_has_data(p)).map(|p| DataPage { page: p.slug.clone() }).collect()
}

/// A page with a sign-out button, which a static export can't make work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignOutPage {
    /// The page's slug.
    pub page: String,
    /// How many sign-out buttons it holds.
    pub buttons: usize,
}

impl std::fmt::Display for SignOutPage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let what = if self.buttons == 1 { "a sign-out button".to_owned() } else { format!("{} sign-out buttons", self.buttons) };
        write!(f, "page {:?} has {what}, but nobody signs in to a static export: only webcraft-cli serve signs people out", self.page)
    }
}

/// The pages of `site` that hold a sign-out button, in page order.
pub fn sign_out_pages(site: &Site) -> Vec<SignOutPage> {
    let mut out = Vec::new();
    for page in &site.pages {
        let mut buttons = 0usize;
        let mut todo: Vec<&webcraft_model::Element> = page.body.iter().collect();
        while let Some(el) = todo.pop() {
            if el.tag == webcraft_model::Tag::SignOut {
                buttons = buttons.saturating_add(1);
            }
            todo.extend(el.children.iter());
        }
        if buttons > 0 {
            out.push(SignOutPage { page: page.slug.clone(), buttons });
        }
    }
    out
}

/// A page that is for some people only, and so isn't kept private by a static export.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrivatePage {
    /// The page's slug.
    pub page: String,
    pub access: webcraft_model::Access,
}

impl std::fmt::Display for PrivatePage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let who = match &self.access {
            webcraft_model::Access::Anyone => "anyone".to_owned(),
            webcraft_model::Access::SignedIn => "signed-in people".to_owned(),
            webcraft_model::Access::Role { name } => format!("people with the role {name}"),
            webcraft_model::Access::Named { fields, .. } => format!("the people named in {}", fields.join(" and ")),
        };
        write!(f, "page {:?} is for {who}, but a static export is open to everyone: only webcraft-cli serve keeps it private", self.page)
    }
}

/// The pages of `site` that are for some people only, in page order.
pub fn private_pages(site: &Site) -> Vec<PrivatePage> {
    site.pages.iter().filter(|p| !p.access.is_anyone()).map(|p| PrivatePage { page: p.slug.clone(), access: p.access.clone() }).collect()
}

/// An element that is a question for the client (a review mark of the kind `Ask`): it stays in the site
/// file and is not written to the live site, nor is what is inside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftOut {
    /// The page's slug.
    pub page: String,
    /// The element's place on the page, as in `webcraft-edit`.
    pub path: Vec<usize>,
    /// The mark's id.
    pub id: String,
}

impl std::fmt::Display for LeftOut {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "page {:?}: a question for the client ({:?}), not published", self.page, self.id)
    }
}

/// The questions of `site` that its live export leaves out. Walks with its own stack, to the depth
/// export walks, and does not look inside a question.
pub fn left_out(site: &Site) -> Vec<LeftOut> {
    let mut out = Vec::new();
    for page in &site.pages {
        let mut todo: Vec<(Vec<usize>, &webcraft_model::Element, usize)> =
            page.body.iter().enumerate().rev().map(|(index, el)| (vec![index], el, 1)).collect();
        while let Some((path, el, depth)) = todo.pop() {
            if depth > crate::MAX_DEPTH {
                continue;
            }
            if let Some(webcraft_model::ReviewMark::Ask { id, .. }) = &el.review {
                out.push(LeftOut { page: page.slug.clone(), path, id: id.clone() });
                continue;
            }
            for (index, child) in el.children.iter().enumerate().rev() {
                let mut at = path.clone();
                at.push(index);
                todo.push((at, child, depth.saturating_add(1)));
            }
        }
    }
    out
}

/// Code of the site that the target did not write as it is: an island of another syntax (a comment
/// stands where it was) or a page's code of another syntax (the target wrote its usual page). It stays
/// in the site file; nothing is lost, and nothing is silent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeptCode {
    /// The island at `path` on `page`, written as a comment.
    Island { page: String, path: Vec<usize>, syntax: IslandSyntax },
    /// `page`'s code, not used.
    PageCode { page: String, syntax: IslandSyntax },
}

impl std::fmt::Display for KeptCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            KeptCode::Island { page, syntax, .. } => {
                write!(f, "page {page:?} has a piece of {} code that this target doesn't write; a comment stands where it was", syntax.name())
            }
            KeptCode::PageCode { page, syntax } => {
                write!(f, "page {page:?} has {} code around its content that this target doesn't use; the page is written as usual", syntax.name())
            }
        }
    }
}

/// The code of `ir` that `target` does not write as it is, in page order and, on a page, document
/// order. Walks with its own stack: a deep tree can't overflow the call stack.
pub fn kept_code(ir: &SiteIr, target: Target) -> Vec<KeptCode> {
    let syntax = target.syntax_for(ir);
    let mut out = Vec::new();
    for page in &ir.pages {
        if let Some(code) = &page.code
            && !syntax.writes(code.syntax)
        {
            out.push(KeptCode::PageCode { page: page.slug.clone(), syntax: code.syntax });
        }
        let mut todo: Vec<&Node> = page.body.iter().rev().collect();
        while let Some(node) = todo.pop() {
            match node {
                Node::Island { syntax: kept, path, .. } if !syntax.writes(*kept) => {
                    out.push(KeptCode::Island { page: page.slug.clone(), path: path.clone(), syntax: *kept });
                }
                Node::Element(el) => todo.extend(el.children.iter().rev()),
                Node::Island { .. } | Node::Text(_) => {}
            }
        }
    }
    out
}

/// Whether the project `target` writes for `ir` is TypeScript: React with any island or page code in
/// TSX, Solid with any in Solid TSX. Every other target, and every other site, is not. Walks with its
/// own stack: a deep tree can't overflow the call stack.
pub(crate) fn typescript(ir: &SiteIr, target: Target) -> bool {
    let tsx = match target {
        Target::React => IslandSyntax::Tsx,
        Target::Solid => IslandSyntax::SolidTsx,
        _ => return false,
    };
    ir.pages.iter().any(|page| {
        if page.code.as_ref().is_some_and(|code| code.syntax == tsx) {
            return true;
        }
        let mut todo: Vec<&Node> = page.body.iter().collect();
        while let Some(node) = todo.pop() {
            match node {
                Node::Island { syntax, .. } if *syntax == tsx => return true,
                Node::Element(el) => todo.extend(el.children.iter()),
                Node::Island { .. } | Node::Text(_) => {}
            }
        }
        false
    })
}

/// [`export_styled`], and what it kept out of the files as well.
pub fn export_report(site: &Site, target: Target, styles: Styles) -> Result<(Vec<OutFile>, Report), ExportError> {
    let ir = site_ir(site)?;
    // What the export says of the site is of the version it writes (WC-34).
    let design = site;
    let site = &*design.published();
    let kept_code = kept_code(&ir, target);
    let mut left_out = left_out(site);
    let mut third_party = crate::video::third_party(site);
    // Places are in the design, which the editor opens them in.
    if !design.mirrors.is_empty() {
        let places = left_out.iter_mut().map(|l| (&l.page, &mut l.path)).chain(third_party.iter_mut().map(|t| (&t.page, &mut t.path)));
        for (page, path) in places {
            *path = design.path_in_all(webcraft_model::MAIN, page, path);
        }
    }
    let csp = crate::video::csp_line(&third_party);
    let private_pages = private_pages(site);
    let sign_out_pages = sign_out_pages(site);
    let data_pages = data_pages(site);
    let containers_skipped = crate::containers::skipped(site).map(str::to_owned);
    match styles {
        Styles::Plain => Ok((
            render(&ir, target)?,
            Report {
                unmapped: Vec::new(),
                kept_code,
                left_out,
                third_party,
                csp,
                private_pages,
                sign_out_pages,
                tailwind_style: false,
                data_pages,
                containers_skipped,
            },
        )),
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
            let tailwind_style = !ir.style_island.is_empty();
            Ok((
                files,
                Report {
                    unmapped,
                    kept_code,
                    left_out,
                    third_party,
                    csp,
                    private_pages,
                    sign_out_pages,
                    tailwind_style,
                    data_pages,
                    containers_skipped,
                },
            ))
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
        Target::Zola => zola::files(ir),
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

/// The scripts the site needs (`mode.js` for a light/dark switch, `video.js` for a poster-first video, `carousel.js` for a carousel), in the folder of the
/// stylesheet at `style_path`; none when the site needs none.
pub(crate) fn script_files(ir: &SiteIr, style_path: &str) -> Vec<OutFile> {
    let dir = style_path.rsplit_once('/').map_or("", |(d, _)| d);
    let beside = |name: &str| if dir.is_empty() { name.to_owned() } else { format!("{dir}/{name}") };
    let mut out = Vec::new();
    if !ir.mode_js.is_empty() {
        out.push(file(beside(crate::MODE_JS), ir.mode_js.clone()));
    }
    if !ir.video_js.is_empty() {
        out.push(file(beside(crate::video::VIDEO_JS), ir.video_js.clone()));
    }
    if !ir.carousel_js.is_empty() {
        out.push(file(beside(crate::carousel::CAROUSEL_JS), ir.carousel_js.clone()));
    }
    if let Some(sitemap) = &ir.sitemap {
        out.push(file(beside(crate::sitemap::SITEMAP), sitemap.xml()));
    }
    // The backend's description of itself (`openapi.json`, its schemas and its migration) goes beside the stylesheet too.
    out.extend(ir.backend_files.iter().map(|f| file(beside(&f.path), f.contents.clone())));
    out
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
                Node::Island { .. } => "code",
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
/// The Markdown pages of a target that has its own (Jekyll, Eleventy; #185c, `docs/design.md` §34.4): for each page written as
/// Markdown, the name of the layout it goes in (`None`: the site's own) and, once per distinct wrapper, that layout's markup: the
/// page's wrapper elements with `slot` (the target's content tag, in `island`'s language) where the Markdown goes. Wrappers
/// written alike share a layout, named `markdown`, `markdown-2` and on, in page order.
pub(crate) struct MarkdownLayouts {
    /// Per page of the site, in order: `None` when it isn't written as Markdown, else the layout name it goes in.
    pub pages: Vec<Option<Option<String>>>,
    /// The layouts to write: name and markup.
    pub layouts: Vec<(String, String)>,
}

pub(crate) fn markdown_layouts(ir: &SiteIr, syntax: Syntax, island: IslandSyntax, slot: &str) -> Result<MarkdownLayouts, ExportError> {
    markdown_layouts_if(ir, syntax, island, slot, |_| true)
}

/// [`markdown_layouts`] for the pages whose Markdown `fits` also takes (Zola's links, `crate::markdown::plain_for_folders`).
pub(crate) fn markdown_layouts_if(
    ir: &SiteIr,
    syntax: Syntax,
    island: IslandSyntax,
    slot: &str,
    fits: impl Fn(&str) -> bool,
) -> Result<MarkdownLayouts, ExportError> {
    let mut out = MarkdownLayouts { pages: Vec::with_capacity(ir.pages.len()), layouts: Vec::new() };
    for page in &ir.pages {
        let Some(md) = page.markdown.as_ref().filter(|md| fits(&md.source)) else {
            out.pages.push(None);
            continue;
        };
        if md.wrappers == 0 {
            out.pages.push(Some(None));
            continue;
        }
        let Some(mut outer) = page.body.get(page.content.clone()).and_then(|n| n.first()).cloned() else {
            out.pages.push(None);
            continue;
        };
        // Down the wrappers to the Markdown element, which becomes the slot.
        if !put_slot(&mut outer, md.wrappers, island, slot) {
            out.pages.push(None);
            continue;
        }
        let markup = html::fragment(std::slice::from_ref(&outer), syntax, &page.slug, 0)?;
        let name = match out.layouts.iter().find(|(_, m)| *m == markup) {
            Some((name, _)) => name.clone(),
            None => {
                let name = if out.layouts.is_empty() { "markdown".to_owned() } else { format!("markdown-{}", out.layouts.len() + 1) };
                out.layouts.push((name.clone(), markup));
                name
            }
        };
        out.pages.push(Some(Some(name)));
    }
    Ok(out)
}

/// Replaces the node `depth` first children down from `node` with an island of `slot`; false when the way isn't there. The
/// depth is at most 16 ([`crate::markdown_page`]).
fn put_slot(node: &mut Node, depth: usize, island: IslandSyntax, slot: &str) -> bool {
    if depth == 0 {
        let path = match node {
            Node::Element(el) => el.path.clone(),
            _ => return false,
        };
        *node = Node::Island { syntax: island, source: slot.to_owned(), path };
        return true;
    }
    match node {
        Node::Element(el) => el.children.first_mut().is_some_and(|next| put_slot(next, depth - 1, island, slot)),
        _ => false,
    }
}

/// A page's file name with `.md` for `.html`.
pub(crate) fn markdown_file(file: &str) -> String {
    match file.strip_suffix(".html") {
        Some(stem) => [stem, ".md"].concat(),
        None => [file, ".md"].concat(),
    }
}

/// A Markdown page's text after its front matter: the source and one line break.
pub(crate) fn markdown_text(source: &str) -> String {
    [source, "\n"].concat()
}

pub(crate) fn content(page: &PageIr, syntax: Syntax) -> Result<String, ExportError> {
    content_in(page, syntax, 0)
}

/// [`content`] indented `levels` more levels, for a component that holds it inside its own markup.
pub(crate) fn content_in(page: &PageIr, syntax: Syntax, levels: usize) -> Result<String, ExportError> {
    let nodes = page.body.get(page.content.clone()).unwrap_or(&[]);
    html::fragment(nodes, syntax, &page.slug, levels)
}

/// What a page's code holds at its marker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AtMarker {
    /// The page's whole body: the page is mounted alone (the Vite targets), or the code has no layout.
    Body,
    /// The page's own content, the body without the shared parts: a layout around the page draws them
    /// (`docs/design.md` §12.5).
    Own,
}

/// A page's code written around its markup, when it is code of `syntax`'s own: the code's text with
/// the one marker line replaced by the page's markup written in `syntax` (`at`), each line of it indented as
/// the marker was. Every other line is the code's, as it is. `None` when the page has no code or has
/// another syntax's (the target writes its usual page; [`kept_code`] reports it). The code is text and
/// is never read beyond finding its marker line.
pub(crate) fn coded(page: &PageIr, syntax: Syntax, at: AtMarker) -> Result<Option<String>, ExportError> {
    let Some(code) = page.code.as_ref().filter(|code| syntax.writes(code.syntax)) else {
        return Ok(None);
    };
    let markup = at_marker(page, syntax, at)?;
    Ok(Some(splice(&code.source, code.syntax.marker(), &markup)))
}

/// The markup a page's code holds at its marker.
fn at_marker(page: &PageIr, syntax: Syntax, at: AtMarker) -> Result<String, ExportError> {
    match at {
        AtMarker::Body => html::fragment(&page.body, syntax, &page.slug, 0),
        AtMarker::Own => content_in(page, syntax, 0),
    }
}

/// `source` with its marker line replaced by `markup`, each line indented as the marker was.
fn splice(source: &str, marker: &str, markup: &str) -> String {
    let mut out = String::with_capacity(source.len().saturating_add(markup.len()));
    for line in source.lines() {
        if line.trim() == marker {
            let lead = line.get(..line.len().saturating_sub(line.trim_start().len())).unwrap_or("");
            for markup_line in markup.lines() {
                if markup_line.is_empty() {
                    out.push('\n');
                } else {
                    out.push_str(lead);
                    out.push_str(markup_line);
                    out.push('\n');
                }
            }
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// Whether `code` holds an `{% extends %}` tag: `{%`, then any of `-`, `+`, `~` and spaces, then the
/// word `extends`. Only that is looked for; the code is never read further.
pub(crate) fn extends(code: &str) -> bool {
    let mut rest = code;
    while let Some(at) = rest.find("{%") {
        let after = rest.get(at.saturating_add(2)..).unwrap_or("");
        let tag = after.trim_start_matches(|c: char| matches!(c, '-' | '+' | '~') || c.is_whitespace());
        if let Some(word) = tag.strip_prefix("extends")
            && !word.starts_with(|c: char| c.is_alphanumeric() || c == '_')
        {
            return true;
        }
        rest = after;
    }
    false
}

/// An Astro page's code split at its front matter: the lines between the `---` fences (`None` when
/// the code has none) and the rest, the page's markup. `None` altogether when a fence is opened and
/// never closed: the text can't be told apart then.
pub(crate) fn astro_parts(source: &str) -> Option<(Option<&str>, &str)> {
    let mut lines = source.split_inclusive('\n');
    let first = lines.next()?;
    if first.trim_end() != "---" {
        return Some((None, source));
    }
    let mut at = first.len();
    for line in lines {
        let next = at.saturating_add(line.len());
        if line.trim_end() == "---" {
            return Some((Some(source.get(first.len()..at)?), source.get(next..)?));
        }
        at = next;
    }
    None
}

/// Whether Astro markup holds an `<html` element's start tag: the page is a document of its own.
pub(crate) fn has_html_element(markup: &str) -> bool {
    let lower = markup.to_ascii_lowercase();
    let mut rest = lower.as_str();
    while let Some(at) = rest.find("<html") {
        let after = rest.get(at.saturating_add(5)..).unwrap_or("");
        if after.is_empty() || after.starts_with(|c: char| c.is_whitespace() || c == '>' || c == '/') {
            return true;
        }
        rest = after;
    }
    false
}

/// An Astro page with code, written inside the `Base` layout; `None` when the page is a document of its
/// own (its markup holds `<html>`) or has no usable code, and is written as before.
pub(crate) fn astro_coded(page: &PageIr, syntax: Syntax) -> Result<Option<String>, ExportError> {
    let Some(code) = page.code.as_ref().filter(|code| syntax.writes(code.syntax)) else {
        return Ok(None);
    };
    let Some((front, markup)) = astro_parts(&code.source) else {
        return Ok(None);
    };
    if has_html_element(markup) {
        return Ok(None);
    }
    let mut text = String::from("---\nimport Base from '../layouts/Base.astro';\n");
    text.push_str(front.unwrap_or(""));
    text.push_str("---\n");
    text.push_str(&["<Base title=\"", &syntax.escape(&page.title), "\">\n"].concat());
    text.push_str(&splice(markup, code.syntax.marker(), &content_in(page, syntax, 0)?));
    text.push_str("</Base>\n");
    Ok(Some(text))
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
/// title and `head` (the site's head markup), each `before` line, then `middle`, then each `after` line, then the closing tags.
pub(crate) fn layout(lang: &str, title: &str, head: &str, before: &[String], middle: &str, after: &[String]) -> String {
    let mut s = html::document_head(lang, title, head);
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
