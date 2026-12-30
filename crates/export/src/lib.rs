//! Writes a [`Site`] as plain files: one HTML file per page and one shared `style.css`.
//!
//! What the output promises:
//! - each element is the HTML element the designer chose, with its required attributes;
//! - layout is normal flow, flexbox or grid, never absolute positions, so pages reflow;
//! - breakpoints are `@media (min-width: …)` rules, smallest first (mobile first), and each one
//!   writes only what changes from the width below it;
//! - an element gets a class only when it has rules; nothing else is added.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;

use webcraft_model::{
    Align, Breakpoint, Direction, Element, Href, InputKind, Layout, Length, Page, Paint, ReviewMark, Scope, Site, Tag, Track, valid_slug,
};
use webcraft_style::{
    AREA_HEIGHT, BUTTON_PADDING, Display, FIELD_HEIGHT, FIELD_PADDING, LINE_HEIGHT, LIST_INDENT, MARK_SIZE, Resolved, Size, cross_align,
    default_font_size, effective_layout, effective_width, is_replaced, main_align, number, resolve,
};

pub mod accounts;
pub mod assets;
pub mod atom;
pub mod backend;
pub mod canary;
pub mod carousel;
pub mod check;
pub mod components;
pub mod containers;
mod edit;
pub mod fill;
pub mod html;
pub mod into;
pub mod ir;
pub mod island_scripts;
pub mod markdown;
pub mod media;
pub mod podcast;
mod review;
pub mod sealed;
pub mod served;
pub mod sitemap;
mod status;
pub mod tailwind;
pub mod targets;
pub mod video;
pub use assets::{FileFault, LocalRef, MAX_ASSET_BYTES, MAX_ASSET_FILES, check_files, local_file, local_refs, media_type};
pub use check::{MarkKind, MediaFault, Problem, check};
pub use components::{ComponentFile, ComponentRef, WIT, WIT_PATH, component_refs, has_components, read_components, sha256_hex};
#[cfg(not(target_arch = "wasm32"))]
pub use components::{open_plain, read_plain, write_component_files};
pub use edit::{EDIT_CSS, EDIT_JS, edit_build};
pub use island_scripts::{IslandNotRun, IslandScript, NotRun, PageScripts, island_script_hashes, island_scripts, island_summary};
pub use review::{LAYER_CSS, LAYER_JS, ReviewOptions, review, review_with_status};
pub use status::{LiveState, STATUS_PATH, StatusFacts, number_status, status_file};
pub use tailwind::Styles;

/// The deepest element tree that is exported (defined in `webcraft_style`, shared with the preview).
pub use webcraft_style::MAX_DEPTH;

/// The name of the shared stylesheet.
pub const STYLESHEET: &str = "style.css";

/// Why a site can't be exported.
#[derive(Debug, Clone, PartialEq)]
pub enum ExportError {
    /// A page slug must be non-empty lowercase ASCII letters, digits and `-`.
    BadSlug(String),
    DuplicateSlug(String),
    /// A link to a page the site doesn't have.
    MissingPage {
        from: String,
        to: String,
    },
    /// A link whose address would run script.
    UnsafeHref(String),
    /// More than one `<main>` on a page.
    SecondMain(String),
    /// A size, gap or breakpoint that is negative or not a number.
    BadNumber(String),
    /// A breakpoint id used twice, or an override for a breakpoint the site doesn't have.
    BadBreakpoint(String),
    TooDeep(String),
    /// An element is drawn (a `Free` layout or a `drawn` rectangle) and hasn't been laid out; the
    /// first one in document order.
    NotLaidOut {
        page: String,
        element: String,
    },
    /// A paint names a colour the site doesn't have.
    MissingToken(String),
    /// A colour id that is empty, repeated, or uses anything but `a-z`, `0-9` and `-`.
    BadToken(String),
    /// An element is where HTML doesn't allow it (a `div` in a `p`); the first one in document order.
    Content(webcraft_model::ContentError),
    /// An island or a page's code breaks a rule of the model (too long, with children or text, page
    /// code without its one marker line).
    Code(webcraft_model::CodeError),
    /// A font, text property or light/dark switch breaks the model's rule (`type_ok`).
    Type(webcraft_model::TypeError),
    /// A video's id, title or poster breaks the model's rule (`video_ok`).
    Video(webcraft_model::VideoError),
    /// A Markdown element is longer than one may be (`webcraft_model::markdown_ok`); holds the sentence.
    Markdown(String),
    /// Audio or a video breaks its rule (`webcraft_model::media_ok`); holds the sentence.
    Media(String),
    /// A carousel breaks its rule (`webcraft_model::carousel_ok`); holds the sentence.
    Carousel(String),
    /// A form, label or control breaks its rule (`webcraft_model::forms_ok`).
    Form(webcraft_model::FormError),
    /// The site's backend breaks a rule of the model (`webcraft_model::backend_ok`).
    Backend(webcraft_model::BackendError),
    /// The options of a review draft are refused: an address that isn't one a draft may talk to, an
    /// uploads address with no notes address, a shared word that can't be typed. The sentence says which.
    Review(String),
    /// The site breaks a rule of its profile (WC-25a, `docs/design.md` §21): the first thing in document order. While editing, each
    /// is a [`Problem::Profile`]; export and `serve` refuse the site.
    Profile(webcraft_model::Finding),
    /// The stylesheet island breaks its rule (`style_island_ok`); holds the sentence.
    Style(String),
    /// A component file is missing, too big, or not the bytes its node pins (WC-27a, `docs/design.md` §23). The sentence says which.
    Component(String),
    /// A page that shows data would put a value where none may stand (WC-28b, `crate::fill`): inside `script` or `style`.
    Fill(String),
}

impl std::fmt::Display for ExportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ExportError::BadSlug(s) => write!(f, "page name {s:?} must use only a-z, 0-9 and -"),
            ExportError::DuplicateSlug(s) => write!(f, "two pages are called {s:?}"),
            ExportError::MissingPage { from, to } => write!(f, "page {from:?} links to {to:?}, which doesn't exist"),
            ExportError::UnsafeHref(h) => write!(f, "link {h:?} would run script"),
            ExportError::SecondMain(p) => write!(f, "page {p:?} has more than one main element"),
            ExportError::BadNumber(what) => write!(f, "{what} must be a number of zero or more"),
            ExportError::BadBreakpoint(b) => write!(f, "breakpoint {b:?} is repeated or doesn't exist"),
            ExportError::TooDeep(p) => write!(f, "page {p:?} nests elements more than {MAX_DEPTH} deep"),
            ExportError::MissingToken(id) => write!(f, "a colour is used that the site doesn't have: {id:?}"),
            ExportError::BadToken(id) => write!(f, "colour id {id:?} is repeated, empty or uses characters other than a-z, 0-9 and -"),
            ExportError::Content(err) => write!(f, "{err}"),
            ExportError::Code(err) => write!(f, "{err}"),
            ExportError::Type(err) => write!(f, "{err}"),
            ExportError::Video(err) => write!(f, "{err}"),
            ExportError::Markdown(why) => write!(f, "{why}"),
            ExportError::Media(why) => write!(f, "{why}"),
            ExportError::Carousel(why) => write!(f, "{why}"),
            ExportError::Form(err) => write!(f, "{err}"),
            ExportError::Backend(err) => write!(f, "{err}"),
            ExportError::Review(why) => write!(f, "{why}"),
            ExportError::Profile(finding) => write!(f, "the site's profile doesn't allow this: {finding}"),
            ExportError::Style(why) => write!(f, "{why}"),
            ExportError::Component(why) => f.write_str(why),
            ExportError::Fill(why) => f.write_str(why),
            ExportError::NotLaidOut { page, element } => {
                write!(f, "{element:?} on page {page:?} is drawn but not laid out yet; use Lay out on it first")
            }
        }
    }
}

impl std::error::Error for ExportError {}

impl From<webcraft_style::StyleError> for ExportError {
    fn from(e: webcraft_style::StyleError) -> Self {
        match e {
            webcraft_style::StyleError::BadNumber(what) => ExportError::BadNumber(what),
        }
    }
}

/// One output file, by its path relative to the site folder.
#[derive(Debug, Clone, PartialEq)]
pub struct OutFile {
    pub path: String,
    pub contents: String,
}

/// Whether a link address would run code (`javascript:`, `vbscript:` or `data:`, ignoring case,
/// spaces and control characters a browser would skip). Export refuses these; the editor uses the
/// same rule to refuse them as they're typed.
pub fn runs_code(address: &str) -> bool {
    let scheme: String = address.trim_start().chars().filter(|c| !c.is_ascii_whitespace() && !c.is_control()).take(11).collect();
    let scheme = scheme.to_ascii_lowercase();
    scheme.starts_with("javascript:") || scheme.starts_with("vbscript:") || scheme.starts_with("data:")
}

/// A range of lines in an output file: 1-based, both ends included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lines {
    pub first: usize,
    pub last: usize,
}

/// Where each element of one page is in its HTML file, by element path (the index of the element
/// among its siblings, from the page's body down).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageMap {
    /// The lines of each element, from its opening tag's line to its closing tag's line.
    pub html: BTreeMap<Vec<usize>, Lines>,
    /// The class of each element that has one.
    pub class: BTreeMap<Vec<usize>, String>,
}

/// Where things are in the files [`export_with_map`] writes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SiteMap {
    /// One per page, in the order of the site's pages.
    pub pages: Vec<PageMap>,
    /// The lines of each class's rules in `style.css`: the base rule first, then one per `@media`
    /// block the class appears in, in file order.
    pub css: BTreeMap<String, Vec<Lines>>,
}

/// Exports every page and the stylesheet. Pages come first, in site order; the stylesheet last.
pub fn export(site: &Site) -> Result<Vec<OutFile>, ExportError> {
    export_with_map(site).map(|(files, _)| files)
}

/// [`export`], and where each element and rule landed. The lines are counted by the HTML writer as it
/// writes, so the map is of the very text returned.
pub fn export_with_map(site: &Site) -> Result<(Vec<OutFile>, SiteMap), ExportError> {
    html::render(&site_ir(site)?)
}

/// The site as export builds it: every page's element tree, the stylesheet, and the parts the pages
/// share. Every check and refusal export makes is made here, while the model is walked once; a target
/// ([`html::render`]) only renders what this returns.
pub fn site_ir(site: &Site) -> Result<ir::SiteIr, ExportError> {
    site_ir_for(site, Build::Live, false)
}

/// [`site_ir`] for `webcraft-cli serve` (WC-28b, `docs/design.md` §24.1): a hole, a repeat and a hole in an address stay in the tree as
/// typed data ([`ir::Data`]) for [`fill::render_filled`] to fill, where every static target writes them as nothing. Nothing is parsed
/// from markup to find them. The same checks are made.
pub fn site_ir_fill(site: &Site) -> Result<ir::SiteIr, ExportError> {
    site_ir_for(site, Build::Live, true)
}

/// [`site_ir_fill`] with every address of the site's own written from the root, since `serve` answers a page deeper than its file: an item
/// page at `/night/<id>`, a flow's answer at the form's action.
pub fn site_ir_served(site: &Site) -> Result<ir::SiteIr, ExportError> {
    site_ir_fill(site).map(targets::zola::from_root)
}

/// [`export`] for `webcraft-cli serve`: the same files, with the pages of [`site_ir_served`].
pub fn export_served(site: &Site) -> Result<Vec<OutFile>, ExportError> {
    html::render(&site_ir_served(site)?).map(|(files, _)| files)
}

/// What a build of the site is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Build {
    /// The site as it is published.
    Live,
    /// A review draft (`docs/design.md` §14.4).
    Review,
    /// An edit build (WC-20a, `docs/design.md` §33): each element whose words are its own carries `data-wce-path` and `tabindex`.
    Edit,
}

/// [`site_ir`], for a live site, a review draft or an edit build ([`Build`]): a draft keeps
/// each question for the client where its mark holds it, and writes every mark as `data-review` attributes
/// (`docs/design.md` §14.4). A live site writes no mark at all.
///
/// A site with mirrors (WC-34) is written as its main version, so nothing only a mirror shows can be in it; the paths in the tree are still
/// those of `site`, which holds every version's elements.
pub(crate) fn site_ir_for(site: &Site, build: Build, fill: bool) -> Result<ir::SiteIr, ExportError> {
    version_ir(site, webcraft_model::MAIN, build, fill)
}

/// [`export_with_map`] for the version `version` of a site with mirrors (WC-34b): what that version writes, with the paths in the map those of
/// `site`, which holds every version's elements, so the editor's Code area finds the selected element. `main`, or a version the site
/// doesn't have, is the main version; a site with no mirrors is written as it is.
pub fn export_version_with_map(site: &Site, version: &str) -> Result<(Vec<OutFile>, SiteMap), ExportError> {
    html::render(&version_ir(site, version, Build::Live, false)?)
}

/// [`site_ir_for`] for one version.
fn version_ir(site: &Site, version: &str, build: Build, fill: bool) -> Result<ir::SiteIr, ExportError> {
    if site.mirrors.is_empty() {
        return plain_ir(site, build, fill);
    }
    let (id, plain) = match site.version(version) {
        Some(plain) => (version, plain),
        None => (webcraft_model::MAIN, site.published().into_owned()),
    };
    let mut ir = plain_ir(&plain, build, fill)?;
    for page in &mut ir.pages {
        let mut todo: Vec<&mut ir::Node> = page.body.iter_mut().collect();
        while let Some(node) = todo.pop() {
            match node {
                ir::Node::Element(el) => {
                    el.path = site.path_in_all(id, &page.slug, &el.path);
                    todo.extend(el.children.iter_mut());
                }
                ir::Node::Island { path, .. } => *path = site.path_in_all(id, &page.slug, path),
                ir::Node::Text(_) => {}
            }
        }
    }
    Ok(ir)
}

/// [`site_ir_for`] a site with no mirrors.
fn plain_ir(site: &Site, build: Build, fill: bool) -> Result<ir::SiteIr, ExportError> {
    let slugs = check_pages(site)?;
    let bps = sorted_breakpoints(&site.breakpoints)?;
    check_tokens(site)?;
    // What each element may hold: the one rule is the model's, so what is written is HTML that a
    // browser reads as the tree it was written from.
    webcraft_model::content_ok(site).map_err(ExportError::Content)?;
    // Island and page-code source is only ever copied; the rules for it are the model's too.
    webcraft_model::code_ok(site).map_err(ExportError::Code)?;
    webcraft_model::style_island_ok(site).map_err(ExportError::Style)?;
    // Fonts, text properties and the light/dark switch: the model's rule, so every value written is
    // one CSS reads as meant and every font named exists.
    webcraft_model::type_ok(site).map_err(ExportError::Type)?;
    // A video's id, title and poster: the model's rule, so the player's address is only ever fixed text and a checked id.
    webcraft_model::video_ok(site).map_err(ExportError::Video)?;
    // Markdown's length: the model's rule, so what `markdown` reads is bounded before it is read.
    webcraft_model::markdown_ok(site).map_err(ExportError::Markdown)?;
    // Audio and video: the model's rule, so every source, poster, track and transcript written is a path of the site's own.
    webcraft_model::media_ok(site).map_err(|e| ExportError::Media(e.to_string()))?;
    // Carousels: the model's rule, so every one written has a label and two to thirty slides.
    webcraft_model::carousel_ok(site).map_err(ExportError::Carousel)?;
    // A form's names, ids, values and the labels that point at its controls: the model's rule, so every `for` names a control.
    webcraft_model::forms_ok(site).map_err(ExportError::Form)?;
    // The backend: the model's rule, so every OpenAPI path, schema and table written comes from a backend a file would open.
    webcraft_model::backend_ok(site).map_err(ExportError::Backend)?;
    // Every form posts to a flow that is there and takes a form. Edits allow the two out of step; a published site can't.
    webcraft_model::form_flows_ok(site).map_err(ExportError::Backend)?;
    // Every message sent is taken by a flow (the same pattern: an edit may send before the flow is made, a published site can't).
    webcraft_model::messages_ok(site).map_err(ExportError::Backend)?;
    // What a flow seals is readable nowhere else (WC-35a).
    webcraft_model::sealing_ok(site).map_err(ExportError::Backend)?;
    // A sign-out button needs a way to sign in, which a site may lack while it is edited.
    webcraft_model::sign_out_ok(site).map_err(ExportError::Backend)?;
    // So does a part that serve draws (WC-36).
    webcraft_model::served_fault(site).map_err(ExportError::Backend)?;
    // A profile's rules (WC-25a): a site that breaks one is refused, naming the first thing that does.
    if let Some(finding) = webcraft_model::profile::first(site) {
        return Err(ExportError::Profile(finding));
    }
    // The onion profile writes no script, and a review draft's feedback layer is script, as an edit build's layer is.
    let layer = match build {
        Build::Live => None,
        Build::Review => Some("a review draft, whose feedback layer is script"),
        Build::Edit => Some("an edit build, whose editing layer is script"),
    };
    if let Some(what) = layer
        && onion(site)
    {
        return Err(ExportError::Profile(webcraft_model::Finding {
            rule: webcraft_model::RuleId::NoScript,
            page: String::new(),
            path: Vec::new(),
            what: what.to_owned(),
        }));
    }
    let (review, edit) = (build == Build::Review, build == Build::Edit);
    let mut css = Css::default();
    // The theme first: the tokens and font it uses are written whether or not an element uses them.
    let theme = (css.paint(site, &site.theme.page)?, css.paint(site, &site.theme.text)?);
    if let Some(id) = &site.theme.font {
        css.font(site, id)?;
    }
    let mut pages = Vec::with_capacity(site.pages.len());
    for page in &site.pages {
        let finds = webcraft_model::search_inputs(page);
        let mut build =
            PageBuild { page, site, slugs: &slugs, bps: &bps, css: &mut css, path: Vec::new(), mains: 0, finds, review, edit, fill, heading: 1 };
        let mut body = Vec::with_capacity(page.body.len());
        for (index, el) in page.body.iter().enumerate() {
            body.extend(build.node(el, None, 1, index)?);
        }
        let title = webcraft_model::page_title(site, page, |_| None);
        let content = 0..body.len();
        pages.push(ir::PageIr {
            slug: page.slug.clone(),
            title,
            file: format!("{}.html", page.slug),
            body,
            content,
            code: page.code.clone(),
            body_attrs: Vec::new(),
            markdown: None,
            feed: page
                .feed
                .as_ref()
                .filter(|_| fill && !review && !edit && site.public_address().is_some())
                .map(|f| if f.is_podcast() { (podcast::MEDIA_TYPE, f.ending()) } else { (atom::MEDIA_TYPE, f.ending()) }),
        });
    }
    let (stylesheet, css_map, rules, theming) = css.finish(site, &bps, &theme);
    let names: Vec<String> = site.pages.first().map(|p| p.body.iter().map(|el| el.name.clone()).collect()).unwrap_or_default();
    let (parts, layout) = ir::share_parts(&mut pages, &names);
    for (ir_page, page) in pages.iter_mut().zip(&site.pages) {
        ir_page.markdown = markdown_page(ir_page, page);
    }
    Ok(ir::SiteIr {
        name: site.name.clone(),
        lang: site.lang.clone(),
        pages,
        parts,
        layout,
        stylesheet,
        stylesheet_href: STYLESHEET,
        style_island: site.style_island.clone().filter(|text| !text.is_empty()).unwrap_or_default(),
        css_map,
        rules,
        theming,
        styles: Styles::Plain,
        head: head_links(site),
        mode_js: mode_script(site),
        video_js: video::script(site),
        carousel_js: carousel::script(site),
        backend_files: backend::files(site),
        sitemap: sitemap::of(site, build),
    })
}

/// Whether the site holds itself to the onion profile: no script is written and no switch is drawn.
fn onion(site: &Site) -> bool {
    site.profile == webcraft_model::Profile::Onion
}

/// The markup every page's `<head>` ends with: under the onion profile its policy first (`docs/design.md` §21.1), then a link to each
/// script the site needs, `mode.js` first.
fn head_links(site: &Site) -> String {
    let mut head = String::new();
    if onion(site) {
        let _ = writeln!(head, "<meta http-equiv=\"Content-Security-Policy\" content=\"{}\">", webcraft_model::ONION_CSP);
    }
    if !mode_script(site).is_empty() {
        let _ = writeln!(head, "<script src=\"{MODE_JS}\"></script>");
    }
    if video::has_poster_first(site) {
        let _ = writeln!(head, "<script src=\"{}\"></script>", video::VIDEO_JS);
    }
    if carousel::has_script(site) {
        let _ = writeln!(head, "<script src=\"{}\"></script>", carousel::CAROUSEL_JS);
    }
    head
}

/// The file the light/dark switch's script is written to, beside the stylesheet; every page's `<head>` ends with a
/// link to it. A page served under n3xu5's page CSP may only run scripts from its own origin, so the script is
/// a file of its own and not part of the page (`docs/design.md` §15.6, WC-17a).
pub const MODE_JS: &str = "mode.js";

/// The script every page's `<head>` links, in a file of its own, when a page of the site has a light/dark switch
/// (`docs/design.md` §13): before the first paint it applies the reader's saved choice, if the theme
/// says where to keep it, and marks the page as scripted so the switch shows; then a click on any
/// switch flips `data-theme` on the root element and saves it. One listener on the document, so
/// it works for switches a framework draws after the page loads. Its text has no `{{`, `{%`, `{#`
/// or the closing ones, so no template engine reads it as its own syntax.
fn mode_script(site: &Site) -> String {
    // Under the onion profile the switch has no button and the page follows `prefers-color-scheme` alone, so there is no script.
    if onion(site) || !webcraft_model::has_mode_switch(site) {
        return String::new();
    }
    let key = site.theme.remember.as_deref().filter(|k| webcraft_model::remember_ok(k).is_ok());
    let mut s = String::from("(function () {\n  var root = document.documentElement;\n");
    if let Some(key) = key {
        let _ = writeln!(s, "  var key = \"{key}\";");
        s.push_str("  try {\n    var saved = localStorage.getItem(key);\n    if (saved === \"light\" || saved === \"dark\") { root.setAttribute(\"data-theme\", saved); }\n  } catch (e) { }\n");
    }
    s.push_str("  root.setAttribute(\"data-mode-js\", \"\");\n");
    s.push_str("  document.addEventListener(\"click\", function (event) {\n");
    s.push_str("    var target = event.target;\n    var button = target && target.closest ? target.closest(\"[data-mode-switch]\") : null;\n    if (!button) { return; }\n");
    s.push_str(
        "    var now = root.getAttribute(\"data-theme\") || (window.matchMedia(\"(prefers-color-scheme: dark)\").matches ? \"dark\" : \"light\");\n",
    );
    s.push_str("    var next = now === \"dark\" ? \"light\" : \"dark\";\n    root.setAttribute(\"data-theme\", next);\n");
    if key.is_some() {
        s.push_str("    try { localStorage.setItem(key, next); } catch (e) { }\n");
    }
    s.push_str("  });\n})();\n");
    s
}

/// Exports the site into `dir`, creating it if needed, and returns the files written.
#[cfg(not(target_arch = "wasm32"))]
pub fn write_to(site: &Site, dir: &Path) -> Result<Vec<OutFile>, WriteError> {
    write_target_to(site, dir, targets::Target::Html)
}

/// Exports the site as a project for `target` into `dir`, creating it and the folders of the files if
/// needed, and returns the files written.
#[cfg(not(target_arch = "wasm32"))]
pub fn write_target_to(site: &Site, dir: &Path, target: targets::Target) -> Result<Vec<OutFile>, WriteError> {
    write_styled_to(site, dir, target, Styles::Plain).map(|(files, _)| files)
}

/// [`write_target_to`] with the classes written as `styles` say, and the declarations that had no
/// Tailwind utility ([`tailwind::Unmapped`]; none for plain styles) and the code the target did not
/// write ([`targets::KeptCode`]), as the export's [`targets::Report`].
#[cfg(not(target_arch = "wasm32"))]
pub fn write_styled_to(site: &Site, dir: &Path, target: targets::Target, styles: Styles) -> Result<(Vec<OutFile>, targets::Report), WriteError> {
    let (files, report) = targets::export_report(site, target, styles).map_err(WriteError::Export)?;
    write_files(dir, &files)?;
    Ok((files, report))
}

/// Exports the site as a review draft ([`review`]) into `dir`, creating it and the folders of the files
/// if needed, and returns the files written.
#[cfg(not(target_arch = "wasm32"))]
pub fn write_review_to(site: &Site, dir: &Path, options: &ReviewOptions) -> Result<Vec<OutFile>, WriteError> {
    let files = review(site, options).map_err(WriteError::Export)?;
    write_files(dir, &files)?;
    Ok(files)
}

#[cfg(not(target_arch = "wasm32"))]
fn write_files(dir: &Path, files: &[OutFile]) -> Result<(), WriteError> {
    std::fs::create_dir_all(dir).map_err(WriteError::Io)?;
    for f in files {
        let path = dir.join(&f.path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(WriteError::Io)?;
        }
        std::fs::write(path, &f.contents).map_err(WriteError::Io)?;
    }
    Ok(())
}

#[derive(Debug)]
pub enum WriteError {
    Export(ExportError),
    Io(std::io::Error),
}

impl std::fmt::Display for WriteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WriteError::Export(e) => e.fmt(f),
            WriteError::Io(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for WriteError {}

/// Whether the element is drawn and not laid out: a `Free` layout (its own, or at a breakpoint) or a
/// `drawn` rectangle. Export refuses these, and `check` reports them.
fn is_drawn(el: &Element) -> bool {
    el.layout == Layout::Free || el.drawn.is_some() || el.at.values().any(|o| o.layout == Some(Layout::Free))
}

fn check_pages(site: &Site) -> Result<BTreeSet<String>, ExportError> {
    let mut slugs = BTreeSet::new();
    for p in &site.pages {
        if !valid_slug(&p.slug) {
            return Err(ExportError::BadSlug(p.slug.clone()));
        }
        if !slugs.insert(p.slug.clone()) {
            return Err(ExportError::DuplicateSlug(p.slug.clone()));
        }
    }
    Ok(slugs)
}

/// Token ids are written into the stylesheet as `--id`, so they follow the page name rule and are
/// not repeated, however the site was made.
fn check_tokens(site: &Site) -> Result<(), ExportError> {
    let mut seen = BTreeSet::new();
    for token in &site.tokens {
        if !valid_slug(&token.id) || !seen.insert(token.id.as_str()) {
            return Err(ExportError::BadToken(token.id.clone()));
        }
    }
    Ok(())
}

fn sorted_breakpoints(bps: &[Breakpoint]) -> Result<Vec<Breakpoint>, ExportError> {
    let mut seen = BTreeSet::new();
    for b in bps {
        if !seen.insert(b.id.as_str()) {
            return Err(ExportError::BadBreakpoint(b.id.clone()));
        }
        number(b.min_width, "a breakpoint's width")?;
    }
    let mut out = bps.to_vec();
    out.sort_by(|a, b| a.min_width.total_cmp(&b.min_width));
    Ok(out)
}

/// Attribute names and raw values.
type Attrs = Vec<(String, String)>;

struct PageBuild<'a> {
    page: &'a Page,
    site: &'a Site,
    slugs: &'a BTreeSet<String>,
    bps: &'a [Breakpoint],
    css: &'a mut Css,
    /// The path of the element being built.
    path: Vec<usize>,
    mains: usize,
    /// The inputs the page is searched by (WC-38f).
    finds: BTreeSet<&'a str>,
    /// Building a review draft: questions stay and every mark is written (`docs/design.md` §14.4).
    review: bool,
    /// Building an edit build: an element whose words are its own is marked for the editing layer ([`edit::PATH_ATTR`]).
    edit: bool,
    /// Building for `serve` (WC-28b): holes and repeats stay as typed data, and an image's hole source is not written as a file name.
    fill: bool,
    /// The level of the last heading built, 1 before any: a visitor's own go under it.
    heading: u8,
}

/// Where a sign-out button posts: `webcraft-cli serve` takes the POST (`docs/design.md` §20.1).
pub const SIGN_OUT_PATH: &str = "/_webcraft/auth/sign-out";

impl PageBuild<'_> {
    /// Builds the node for the element at `index` among its siblings, and its children: an island
    /// is a node of its own, with nothing built from it but its source. A question for the client
    /// (a review mark of the kind `Ask`) is no node at all: it is not published, nor is what is inside it,
    /// and it has no rules (`docs/design.md` §14.3).
    fn node(&mut self, el: &Element, parent: Option<&Element>, depth: usize, index: usize) -> Result<Option<ir::Node>, ExportError> {
        let ask = matches!(el.review, Some(ReviewMark::Ask { .. }));
        if ask && !self.review {
            return Ok(None);
        }
        // Under the onion profile the light/dark switch has no button: it would do nothing without script.
        if matches!(el.tag, Tag::ModeSwitch { .. }) && onion(self.site) {
            return Ok(None);
        }
        // A hole is filled by `webcraft-cli serve`, and an image whose source is one has nothing to show without it: a static
        // export writes neither (`docs/design.md` §24.1), and `check` says the page needs `serve`.
        if !self.fill
            && (matches!(&el.tag, Tag::Hole { .. } | Tag::Total { .. })
                || matches!(&el.tag, Tag::Img { src, .. } if webcraft_model::hole_of_src(src).is_some()))
        {
            return Ok(None);
        }
        self.path.push(index);
        let done = match &el.tag {
            // A question in a review draft is an element of its own, whatever it was drawn as.
            _ if ask => self.build(el, parent, depth).map(ir::Node::Element),
            Tag::Island { .. } if depth > MAX_DEPTH => Err(ExportError::TooDeep(self.page.slug.clone())),
            Tag::Island { syntax, source } => Ok(ir::Node::Island { syntax: *syntax, source: source.clone(), path: self.path.clone() }),
            _ => self.build(el, parent, depth).map(ir::Node::Element),
        }
        .map(Some);
        self.path.pop();
        done
    }

    fn build(&mut self, el: &Element, parent: Option<&Element>, depth: usize) -> Result<ir::ElementIr, ExportError> {
        if depth > MAX_DEPTH {
            return Err(ExportError::TooDeep(self.page.slug.clone()));
        }
        if is_drawn(el) {
            // An element with no name is named by its tag, so the sentence never says "".
            let element = if el.name.trim().is_empty() { tag_word(&el.tag).to_owned() } else { el.name.clone() };
            return Err(ExportError::NotLaidOut { page: self.page.slug.clone(), element });
        }
        for id in el.at.keys() {
            if !self.bps.iter().any(|b| &b.id == id) {
                return Err(ExportError::BadBreakpoint(id.clone()));
            }
        }
        // A question for the client (written only in a review draft) is an element that holds the question's
        // words and nothing else, as the mark says.
        let question = match (&el.review, self.review) {
            (Some(ReviewMark::Ask { question, .. }), true) => Some(question),
            _ => None,
        };
        let (tag, own) = match question {
            Some(_) => (question_tag(&el.tag), Vec::new()),
            None => self.tag(el)?,
        };
        let class = self.css.rules_for(self.site, el, parent, self.bps)?;
        let mut attrs = Vec::with_capacity(own.len().saturating_add(1));
        if let Some(c) = class {
            attrs.push(("class".to_owned(), c));
        }
        attrs.extend(own);
        if self.review
            && let Some(mark) = &el.review
        {
            attrs.extend(review::mark_attrs(mark));
        }
        let path = self.path.clone();
        // An element whose content isn't the model's children: written by a helper, so `build`, which recurses, keeps a small frame.
        if question.is_some() || tag == "img" || tag == "input" || matches!(el.tag, Tag::Textarea { .. } | Tag::Markdown { .. } | Tag::Video { .. }) {
            return Ok(self.leaf(el, parent, question, tag, attrs, path));
        }
        if let Tag::Media { kind, sources, poster, tracks, transcript, loops, .. } = &el.tag {
            // The site's own audio or video: a figure of the browser's player and a caption (`docs/design.md` §35.2).
            let transcript = transcript.as_ref().map(|t| self.href(t)).transpose()?;
            let media =
                media::Media { kind: *kind, sources, poster: poster.as_deref(), tracks, transcript, loops: *loops, title: el.text.as_deref() };
            let children = media.children(&path);
            return Ok(ir::ElementIr { tag, attrs, children, path, void: false, data: None, inline: false });
        }
        if el.tag == Tag::Carousel {
            // A carousel's text is its label, spoken and never drawn; its children are the slides (`docs/design.md` §36.3).
            let mut slides = Vec::with_capacity(el.children.len());
            for (index, child) in el.children.iter().enumerate() {
                slides.extend(self.node(child, Some(el), depth.saturating_add(1), index)?);
            }
            let children = carousel::children(slides, el.text.as_deref().unwrap_or(""), &path);
            return Ok(ir::ElementIr { tag, attrs, children, path, void: false, data: None, inline: false });
        }
        let mut children = Vec::with_capacity(el.children.len().saturating_add(1));
        if let Some(t) = &el.text {
            children.push(ir::Node::Text(t.clone()));
            // An element whose words are its own and nothing else: the layer edits them as plain text, so one that also holds
            // elements isn't offered.
            if self.edit && el.children.is_empty() {
                // Filled with the element's path once the tree is whole, when a mirror's paths are those of the whole site.
                attrs.extend(edit::marks());
            }
        }
        if let Tag::ModeSwitch { to_dark, to_light } = &el.tag {
            children.extend(mode_switch_labels(to_dark, to_light, &path));
        }
        for (index, child) in el.children.iter().enumerate() {
            children.extend(self.node(child, Some(el), depth.saturating_add(1), index)?);
        }
        let data = self.data_of(el, parent);
        let button = ir::ElementIr { tag, attrs, children, path: path.clone(), void: false, data, inline: false };
        if el.tag == Tag::SignOut {
            return Ok(sign_out_form(button, path));
        }
        Ok(button)
    }

    /// An element whose content isn't the model's children: a question for the client in a review draft, an image or input (no
    /// content), a text area (its starting text), Markdown (its source, read) or a video (fixed markup). Not inlined, so the
    /// temporaries these make stay out of `build`'s frame, which is on the stack once for every level of a deep tree.
    #[inline(never)]
    fn leaf(
        &self,
        el: &Element,
        parent: Option<&Element>,
        question: Option<&String>,
        tag: &'static str,
        attrs: Attrs,
        path: Vec<usize>,
    ) -> ir::ElementIr {
        let (children, void, data) = if let Some(question) = question {
            (vec![ir::Node::Text(question.clone())], false, None)
        } else if tag == "img" || tag == "input" {
            // An image or input has no content: its text and children are not part of the page.
            (Vec::new(), true, self.data_of(el, parent))
        } else {
            let children = match &el.tag {
                // A text area's starting text is its content: the model gives it no text or children of its own.
                Tag::Textarea { value, .. } => value.iter().map(|v| ir::Node::Text(v.clone())).collect(),
                // Markdown is its source, read and written as the page's own elements (`docs/design.md` §34.2). The live text layer
                // doesn't offer it, since its words are Markdown, not plain text.
                Tag::Markdown { .. } => markdown::children(el.text.as_deref().unwrap_or(""), &path),
                // A video holds nothing of the model's: a player is empty, and a poster-first figure holds fixed markup.
                Tag::Video { host, id, title, poster, load: webcraft_model::VideoLoad::PosterFirst } => {
                    video::poster_first_children(*host, id, title, poster.as_deref(), &path)
                }
                _ => Vec::new(),
            };
            (children, false, self.data_of(el, parent))
        };
        ir::ElementIr { tag, attrs, children, path, void, data, inline: false }
    }

    /// What `serve` fills in on this element, when building for it: a hole, a repeat, or the hole an address, a source or a field's starting
    /// value names. A choice list's is on its options: the one whose value it is.
    fn data_of(&self, el: &Element, parent: Option<&Element>) -> Option<ir::Data> {
        if !self.fill {
            return None;
        }
        match &el.tag {
            Tag::Hole { name, needed, when } => {
                Some(ir::Data::Hole(Box::new(ir::HoleIr { name: name.clone(), needed: *needed, when: when.as_ref().map(fill::when) })))
            }
            Tag::Total { .. } => Some(ir::Data::Total),
            Tag::Repeat { .. } => Some(ir::Data::Repeat),
            Tag::MonthGrid { .. } => Some(ir::Data::MonthGrid),
            Tag::Served { .. } => Some(ir::Data::Served),
            Tag::Textarea { from, .. } => from.clone().map(ir::Data::Text),
            Tag::Markdown { from, .. } => from.clone().map(|name| ir::Data::Markdown { name, under: self.heading }),
            // What was typed in a search stays in it.
            Tag::Input { name, .. } if self.finds.contains(name.as_str()) => {
                Some(ir::Data::Attr(Box::new(ir::AttrHole { attr: ir::Attr::Value, lead: String::new(), name: fill::typed(name), alt: None })))
            }
            Tag::Select { from, rows, .. } => rows.as_ref().map(|_| ir::Data::Options(from.clone())),
            Tag::SelectOption { value } => {
                let name = webcraft_model::hole_in(parent?)?.to_owned();
                Some(ir::Data::Attr(Box::new(ir::AttrHole { attr: ir::Attr::Selected, lead: value.clone(), name, alt: None })))
            }
            tag => {
                let (attr, lead) = match tag {
                    Tag::Input { kind: webcraft_model::InputKind::Checkbox, .. } => (ir::Attr::Checked, "yes".to_owned()),
                    Tag::Input { kind: webcraft_model::InputKind::Radio, value, .. } => (ir::Attr::Checked, value.clone().unwrap_or_default()),
                    Tag::A { href: Href::Row { page, .. } } => (ir::Attr::Href, format!("/{page}/")),
                    Tag::A { .. } => (ir::Attr::Href, String::new()),
                    Tag::Img { .. } => (ir::Attr::Src, String::new()),
                    _ => (ir::Attr::Value, String::new()),
                };
                let name = if let Tag::A { href: Href::Row { row, .. } } = tag { row } else { webcraft_model::hole_in(el)? };
                let alt = if let Tag::Img { alt, .. } = tag { Some(alt.words().to_owned()) } else { None };
                Some(ir::Data::Attr(Box::new(ir::AttrHole { attr, lead, name: name.to_owned(), alt })))
            }
        }
    }

    /// The element name and its own attributes, raw.
    fn tag(&mut self, el: &Element) -> Result<(&'static str, Attrs), ExportError> {
        let name = match &el.tag {
            Tag::Header => "header",
            Tag::Nav => "nav",
            Tag::Main => {
                self.mains = self.mains.saturating_add(1);
                if self.mains > 1 {
                    return Err(ExportError::SecondMain(self.page.slug.clone()));
                }
                "main"
            }
            Tag::Section => "section",
            Tag::Article => "article",
            Tag::Aside => "aside",
            Tag::Footer => "footer",
            Tag::Div => "div",
            Tag::Heading(level) => {
                self.heading = *level;
                return Ok((heading_name(*level), Vec::new()));
            }
            Tag::P => "p",
            Tag::Ul => "ul",
            Tag::Ol => "ol",
            Tag::Li => "li",
            // A link whose address `serve` fills in has none here: an `a` with no `href` is a placeholder, not a broken link.
            Tag::A { href: Href::Hole(_) | Href::Row { .. } } => return Ok(("a", Vec::new())),
            Tag::A { href } => return Ok(("a", vec![("href".to_owned(), self.href(href)?)])),
            Tag::Button => return Ok(("button", vec![("type".to_owned(), "button".to_owned())])),
            Tag::ModeSwitch { .. } => {
                return Ok(("button", vec![("type".to_owned(), "button".to_owned()), ("data-mode-switch".to_owned(), String::new())]));
            }
            Tag::Img { src, alt } => {
                // Under `serve` an image whose source is a hole is given its source and its words when the page is filled.
                if self.fill && webcraft_model::hole_of_src(src).is_some() {
                    // There may be many, so each comes when its reader is near it.
                    return Ok(("img", vec![("loading".to_owned(), "lazy".to_owned())]));
                }
                return Ok(("img", vec![("src".to_owned(), src.clone()), ("alt".to_owned(), alt.words().to_owned())]));
            }
            Tag::Video { host, id, title, load, .. } => return Ok(video::tag_and_attrs(*host, id, title, *load)),
            Tag::Figure | Tag::Media { .. } => "figure",
            Tag::Carousel => return Ok(("section", carousel::attrs(el.text.as_deref().unwrap_or("")))),
            Tag::Figcaption => "figcaption",
            Tag::Blockquote => "blockquote",
            Tag::Table => "table",
            Tag::Caption => "caption",
            Tag::Thead => "thead",
            Tag::Tbody => "tbody",
            Tag::Tr => "tr",
            Tag::Th { scope } => {
                let scope = match scope {
                    Scope::Col => "col",
                    Scope::Row => "row",
                };
                return Ok(("th", vec![("scope".to_owned(), scope.to_owned())]));
            }
            Tag::Td => "td",
            Tag::Details => "details",
            Tag::Summary => "summary",
            // It asks for the page it is on again, with what was typed in the address, so no script and no flow are needed.
            Tag::Form { .. } if webcraft_model::is_search_form(el, &self.finds) => {
                return Ok(("form", vec![("role".to_owned(), "search".to_owned())]));
            }
            Tag::Form { action, .. } => {
                // It posts with no script. With no action it posts to the page it is on, and the check says so.
                let mut attrs = vec![("method".to_owned(), "post".to_owned())];
                if !action.is_empty() {
                    attrs.push(("action".to_owned(), action.clone()));
                }
                // The one way a form sends a file.
                if sends_picture(el) {
                    attrs.push(("enctype".to_owned(), "multipart/form-data".to_owned()));
                }
                return Ok(("form", attrs));
            }
            Tag::Label { control } => return Ok(("label", control.iter().map(|id| ("for".to_owned(), id.clone())).collect())),
            Tag::Input { kind, name, id, required, placeholder, value, min, max, .. } => {
                let mut attrs = vec![("type".to_owned(), kind.html().to_owned()), ("name".to_owned(), name.clone())];
                attrs.extend(self.control_attrs(id.as_deref(), *required));
                for (word, attr) in [("placeholder", placeholder), ("value", value), ("min", min), ("max", max)] {
                    if let Some(v) = attr {
                        attrs.push((word.to_owned(), v.clone()));
                    }
                }
                // Without it a browser takes whole numbers only and won't send 6.5, which the field's flow takes.
                if *kind == InputKind::Number {
                    attrs.push(("step".to_owned(), "any".to_owned()));
                }
                // The kinds `serve` takes. A phone that keeps its photos in another turns one into the first when it is asked for it.
                if *kind == InputKind::Picture {
                    attrs.push(("accept".to_owned(), "image/jpeg,image/png,image/webp".to_owned()));
                }
                return Ok(("input", attrs));
            }
            Tag::Textarea { name, id, required, placeholder, .. } => {
                let mut attrs = vec![("name".to_owned(), name.clone())];
                attrs.extend(self.control_attrs(id.as_deref(), *required));
                attrs.extend(placeholder.iter().map(|p| ("placeholder".to_owned(), p.clone())));
                return Ok(("textarea", attrs));
            }
            Tag::Select { name, id, required, .. } => {
                let mut attrs = vec![("name".to_owned(), name.clone())];
                attrs.extend(self.control_attrs(id.as_deref(), *required));
                return Ok(("select", attrs));
            }
            Tag::SelectOption { value } => return Ok(("option", vec![("value".to_owned(), value.clone())])),
            Tag::Submit | Tag::SignOut => return Ok(("button", vec![("type".to_owned(), "submit".to_owned())])),
            // `node` takes an island before it gets here; if one did, it is a `code` element, empty.
            // What a visitor writes may hold anything, so its box has rules of its own ([`WRITTEN_RULES`]).
            Tag::Markdown { from: Some(_), .. } => return Ok(("div", vec![("data-written".to_owned(), String::new())])),
            Tag::Markdown { .. } => "div",
            Tag::Island { .. } => "code",
            // `node` leaves a hole out; a repeat is its container, drawn once (`docs/design.md` §24.1).
            Tag::Hole { .. } | Tag::Total { .. } => "span",
            Tag::Repeat { group, .. } => {
                self.heading = group.as_ref().map_or(self.heading, |g| g.level);
                "div"
            }
            // A month grid is a box that `serve` fills with its table (#206f); a static export leaves it empty. Its hook for
            // `MONTH_GRID_RULES` is a data attribute, as the carousel's are, so a designer's own classes stay theirs.
            Tag::MonthGrid { .. } => return Ok(("div", vec![("data-month-grid".to_owned(), String::new())])),
            // So is a part that `serve` draws (`docs/design.md` §48.1).
            Tag::Served { part } => return Ok(("div", vec![("data-served".to_owned(), part.id().to_owned())])),
        };
        Ok((name, Vec::new()))
    }

    /// The `id` a label points at (written only when one does: the output has no id nothing uses) and `required`.
    fn control_attrs(&self, id: Option<&str>, required: bool) -> Attrs {
        let mut attrs = Vec::new();
        if let Some(id) = id
            && self.page.body.iter().any(|el| points_at(el, id))
        {
            attrs.push(("id".to_owned(), id.to_owned()));
        }
        if required {
            attrs.push(("required".to_owned(), String::new()));
        }
        attrs
    }

    fn href(&self, href: &Href) -> Result<String, ExportError> {
        match href {
            Href::Page(slug) => {
                if self.slugs.contains(slug) {
                    Ok(format!("{slug}.html"))
                } else {
                    Err(ExportError::MissingPage { from: self.page.slug.clone(), to: slug.clone() })
                }
            }
            Href::Url(u) => {
                if runs_code(u) {
                    Err(ExportError::UnsafeHref(u.clone()))
                } else {
                    Ok(u.clone())
                }
            }
            // Written by `tag`, which never asks for one: a hole or a row has no address in a static page.
            Href::Hole(_) | Href::Row { .. } => Ok(String::new()),
        }
    }
}

/// Whether a form has a field for a picture.
fn sends_picture(form: &Element) -> bool {
    let mut todo: Vec<&Element> = form.children.iter().collect();
    while let Some(el) = todo.pop() {
        if matches!(el.tag, Tag::Input { kind: InputKind::Picture, .. }) {
            return true;
        }
        todo.extend(&el.children);
    }
    false
}

/// The light/dark switch's two labels: both are written, and the switch's rules show the one for the mode the page is in, so its
/// name is always the visible label, whatever draws the page. Not inlined (see `PageBuild::leaf`).
#[inline(never)]
fn mode_switch_labels(to_dark: &str, to_light: &str, path: &[usize]) -> [ir::Node; 2] {
    [("dark", to_dark), ("light", to_light)].map(|(to, label)| {
        ir::Node::Element(ir::ElementIr {
            tag: "span",
            attrs: vec![("data-to".to_owned(), to.to_owned())],
            children: vec![ir::Node::Text(label.to_owned())],
            path: path.to_vec(),
            void: false,
            data: None,
            inline: false,
        })
    })
}

/// The sign-out button as its own form, so it signs the person out with no script (`docs/design.md` §20.1). The button keeps the
/// class and the words; the form has neither. Not inlined (see `PageBuild::leaf`).
#[inline(never)]
fn sign_out_form(button: ir::ElementIr, path: Vec<usize>) -> ir::ElementIr {
    let attrs = vec![("method".to_owned(), "post".to_owned()), ("action".to_owned(), SIGN_OUT_PATH.to_owned())];
    ir::ElementIr { tag: "form", attrs, children: vec![ir::Node::Element(button)], path, void: false, data: None, inline: false }
}

/// The element a question for the client is written as in a review draft: the tag it was drawn with
/// when that holds words (a paragraph, a heading, a section), and a `div` for anything else (an image,
/// a link, a table part, code).
fn question_tag(tag: &Tag) -> &'static str {
    match tag {
        Tag::Header => "header",
        Tag::Nav => "nav",
        Tag::Section => "section",
        Tag::Article => "article",
        Tag::Aside => "aside",
        Tag::Footer => "footer",
        Tag::Heading(level) => heading_name(*level),
        Tag::P => "p",
        Tag::Li => "li",
        Tag::Blockquote => "blockquote",
        Tag::Figcaption => "figcaption",
        _ => "div",
    }
}

/// The name of a heading element; levels outside 1 to 6 are the nearest.
pub(crate) fn heading_name(level: u8) -> &'static str {
    match level {
        0 | 1 => "h1",
        2 => "h2",
        3 => "h3",
        4 => "h4",
        5 => "h5",
        _ => "h6",
    }
}

/// CSS declarations in a fixed order: `(property, value)`.
type Decls = Vec<(&'static str, String)>;

/// The stylesheet as it's built: base rules, then each breakpoint's rules.
#[derive(Default)]
struct Css {
    names: BTreeSet<String>,
    /// Class by name stem and rules, for elements that can share one.
    shared: BTreeMap<String, String>,
    base: String,
    at: BTreeMap<String, String>,
    /// Each class's rule in `base`, by its lines in that text (the first line is 1).
    base_lines: BTreeMap<String, Lines>,
    /// Each breakpoint's rules, as (class, lines in that breakpoint's text, the first line being 1).
    at_lines: BTreeMap<String, Vec<(String, Lines)>>,
    /// The ids of the tokens the theme or an element uses.
    used: BTreeSet<String>,
    /// The ids of the fonts the theme or an element uses.
    fonts: BTreeSet<String>,
    /// What each class declares.
    declared: BTreeMap<String, ir::ClassRules>,
}

impl Css {
    /// Writes the element's rules and returns its class, or `None` when it needs no rules.
    fn rules_for(&mut self, site: &Site, el: &Element, parent: Option<&Element>, bps: &[Breakpoint]) -> Result<Option<String>, ExportError> {
        let base = decls(&el.layout, el.width, el.height, parent.map(|p| &p.layout), is_replaced(&el.tag))?;
        let mut base_all = base.clone();
        base_all.extend(self.style_decls(site, el)?);
        let mut prev = base;
        let mut steps: Vec<(&str, Decls)> = Vec::new();
        for (k, bp) in bps.iter().enumerate() {
            let upto = &bps[..=k];
            let layout = effective_layout(el, upto);
            let width = effective_width(el, upto);
            let parent_layout = parent.map(|p| effective_layout(p, upto));
            let now = decls(layout, width, el.height, parent_layout, is_replaced(&el.tag))?;
            let change = diff(&prev, &now);
            if !change.is_empty() {
                steps.push((bp.id.as_str(), change));
            }
            prev = now;
        }
        if base_all.is_empty() && steps.is_empty() {
            return Ok(None);
        }
        // Elements with the same rules share one class, whatever their names (two cards, a header
        // repeated on every page, three boxes drawn alike), so the stylesheet says each thing once.
        // The class is named after the first such element in document order.
        let stem = class_stem(el);
        let key = format!("{base_all:?}\n{steps:?}");
        if let Some(class) = self.shared.get(&key) {
            return Ok(Some(class.clone()));
        }
        let class = self.unique(&stem);
        self.shared.insert(key, class.clone());
        let owned = |d: &Decls| d.iter().map(|(p, v)| ((*p).to_owned(), v.clone())).collect::<ir::Declarations>();
        self.declared
            .insert(class.clone(), ir::ClassRules { base: owned(&base_all), at: steps.iter().map(|(id, d)| ((*id).to_owned(), owned(d))).collect() });
        if !base_all.is_empty() {
            let lines = rule(&mut self.base, &class, &base_all, "");
            self.base_lines.insert(class.clone(), lines);
        }
        for (id, d) in steps {
            let lines = rule(self.at.entry(id.to_owned()).or_default(), &class, &d, "  ");
            self.at_lines.entry(id.to_owned()).or_default().push((class.clone(), lines));
        }
        Ok(Some(class))
    }

    /// What a paint is in CSS: its hex, or `var(--id)` for a token of the site (which is then written
    /// in `:root`). A token the site doesn't have is refused.
    fn paint(&mut self, site: &Site, paint: &Paint) -> Result<String, ExportError> {
        match paint {
            Paint::Colour(c) => Ok(c.hex()),
            Paint::Token(id) => {
                if !site.tokens.iter().any(|t| &t.id == id) {
                    return Err(ExportError::MissingToken(id.clone()));
                }
                self.used.insert(id.clone());
                Ok(format!("var(--{id})"))
            }
        }
    }

    /// What a font is in CSS: `var(--id)`, its stack then written in `:root`. A font the site
    /// doesn't have is refused.
    fn font(&mut self, site: &Site, id: &str) -> Result<String, ExportError> {
        if !site.fonts.iter().any(|f| f.id == id) {
            return Err(ExportError::MissingToken(id.to_owned()));
        }
        self.fonts.insert(id.to_owned());
        Ok(format!("var(--{id})"))
    }

    fn style_decls(&mut self, site: &Site, el: &Element) -> Result<Decls, ExportError> {
        let mut d: Decls = Vec::new();
        if let Some(p) = &el.style.background {
            d.push(("background-color", self.paint(site, p)?));
        }
        if let Some(p) = &el.style.color {
            d.push(("color", self.paint(site, p)?));
        }
        if let Some(f) = el.style.font_size {
            number(f, "a font size")?;
            d.push(("font-size", format!("{}rem", fmt_num((f / 16.0 * 10_000.0).round() / 10_000.0))));
        }
        let st = &el.style;
        if let Some(id) = &st.font {
            d.push(("font-family", self.font(site, id)?));
        }
        if let Some(w) = st.weight {
            d.push(("font-weight", w.to_string()));
        }
        if let Some(v) = st.line_height {
            number(v, "a line height")?;
            d.push(("line-height", fmt_num(round_to(v, 1_000.0))));
        }
        if let Some(v) = st.letter_spacing {
            number(v, "letter spacing")?;
            d.push(("letter-spacing", format!("{}em", fmt_num(round_to(v, 1_000.0)))));
        }
        if let Some(c) = st.case {
            d.push(("text-transform", c.keyword().to_owned()));
        }
        if let Some(a) = st.align {
            d.push(("text-align", a.keyword().to_owned()));
        }
        Ok(d)
    }

    /// `stem`, or `stem-2`, `stem-3`… if it's taken by a class with other rules.
    fn unique(&mut self, stem: &str) -> String {
        let mut name = stem.to_owned();
        let mut n: u32 = 2;
        while self.names.contains(&name) {
            name = format!("{stem}-{n}");
            n = n.saturating_add(1);
        }
        self.names.insert(name.clone());
        name
    }

    /// The stylesheet, and the lines of each class's rules in it (base rule first, then each
    /// `@media` block's, in file order). Lines are counted from what the sheet holds when each
    /// part is added.
    fn finish(
        self,
        site: &Site,
        bps: &[Breakpoint],
        theme: &(String, String),
    ) -> (String, BTreeMap<String, Vec<Lines>>, BTreeMap<String, ir::ClassRules>, ir::Theming) {
        let mut rules: BTreeMap<String, Vec<Lines>> = BTreeMap::new();
        let mut s = base_rules();
        let fonts: Vec<_> = site.fonts.iter().filter(|f| self.fonts.contains(&f.id)).collect();
        // The faces of the fonts in use, from the site's own folder, each written once.
        let mut seen_faces = BTreeSet::new();
        let mut faces = String::new();
        for font in &fonts {
            for file in &font.files {
                if !seen_faces.insert((&file.family, &file.src, file.weight, file.italic)) {
                    continue;
                }
                let format = webcraft_model::font_format(&file.src).unwrap_or("woff2");
                let style = if file.italic { "italic" } else { "normal" };
                let _ = write!(
                    faces,
                    "\n@font-face {{\n  font-family: \"{}\";\n  src: url(\"{}\") format(\"{format}\");\n  font-weight: {};\n  font-style: {style};\n  font-display: swap;\n}}\n",
                    file.family, file.src, file.weight
                );
            }
        }
        s.push_str(&faces);
        // With no script (the onion profile) there is no switch: the system's choice stands, as for a site with no switch.
        let switch = webcraft_model::has_mode_switch(site) && !onion(site);
        // The site's colours: what the browser draws the page with, then the page itself.
        // `light dark` only when a colour the page uses changes in dark mode: a dark value on an
        // unused colour would tell the browser the page is dark-ready while its colours stay light.
        let used: Vec<_> = site.tokens.iter().filter(|t| self.used.contains(&t.id)).collect();
        let dark = used.iter().any(|t| t.dark.is_some());
        let scheme = if dark { "light dark" } else { "light" };
        let _ = write!(s, "\n:root {{\n  color-scheme: {scheme};\n");
        for t in &used {
            let _ = writeln!(s, "  --{}: {};", t.id, t.light.hex());
        }
        for f in &fonts {
            let _ = writeln!(s, "  --{}: {};", f.id, f.css());
        }
        s.push_str("}\n");
        let dark_values = |s: &mut String, indent: &str| {
            for t in &used {
                if let Some(dark) = &t.dark {
                    let _ = writeln!(s, "{indent}--{}: {};", t.id, dark.hex());
                }
            }
        };
        if switch {
            // With a light/dark switch the reader's choice, `data-theme` on the root element, wins
            // over the system's; without one, the system's choice stands. The selectors are the ones
            // [`theme_attribute_rules`] and [`mode_switch_rules`] export, so the importer can subtract them.
            if dark {
                let _ = write!(s, "\n@media (prefers-color-scheme: dark) {{\n  {ROOT_NOT_LIGHT} {{\n");
                dark_values(&mut s, "    ");
                s.push_str("  }\n}\n");
            }
            let _ = write!(s, "\n{ROOT_LIGHT} {{\n  color-scheme: light;\n}}\n");
            let _ = write!(s, "\n{ROOT_DARK} {{\n  color-scheme: dark;\n");
            dark_values(&mut s, "  ");
            s.push_str("}\n");
            s.push_str(mode_switch_rules());
        } else if dark {
            s.push_str("\n@media (prefers-color-scheme: dark) {\n  :root {\n");
            dark_values(&mut s, "    ");
            s.push_str("  }\n}\n");
        }
        let _ = write!(s, "\nbody {{\n  background-color: {};\n  color: {};\n", theme.0, theme.1);
        if let Some(id) = &site.theme.font {
            let _ = writeln!(s, "  font-family: var(--{id});");
        }
        if let Some(v) = site.theme.line_height {
            let _ = writeln!(s, "  line-height: {};", fmt_num(round_to(v, 1_000.0)));
        }
        s.push_str("}\n");
        s.push_str(&kind_rules(site));
        if !self.base.is_empty() {
            s.push('\n');
            let before = s.matches('\n').count();
            s.push_str(&self.base);
            for (class, lines) in &self.base_lines {
                rules.entry(class.clone()).or_default().push(shifted(*lines, before));
            }
        }
        for bp in bps {
            if let Some(block) = self.at.get(&bp.id) {
                let _ = write!(s, "\n@media (min-width: {}px) {{\n", fmt_num(bp.min_width));
                let before = s.matches('\n').count();
                s.push_str(block);
                s.push_str("}\n");
                for (class, lines) in self.at_lines.get(&bp.id).map_or(&[][..], Vec::as_slice) {
                    rules.entry(class.clone()).or_default().push(shifted(*lines, before));
                }
            }
        }
        // After the last min-width block, so a kept rule wins an equal-specificity tie, and so no
        // line already recorded in `rules` moves. The text is appended as it is, so a later import
        // keeps the same bytes and a second export writes the same sheet.
        if let Some(island) = site.style_island.as_deref().filter(|text| !text.is_empty()) {
            if !s.ends_with('\n') {
                s.push('\n');
            }
            s.push_str(island);
            if !s.ends_with('\n') {
                s.push('\n');
            }
        }
        let tokens = used.iter().map(|t| ir::TokenIr { id: t.id.clone(), light: t.light.hex(), dark: t.dark.as_ref().map(|d| d.hex()) }).collect();
        let theming = ir::Theming {
            tokens,
            breakpoints: bps.iter().map(|b| (b.id.clone(), b.min_width)).collect(),
            page: theme.0.clone(),
            text: theme.1.clone(),
            dark,
            fonts: fonts.iter().map(|f| ir::FontIr { id: f.id.clone(), stack: f.css() }).collect(),
            faces,
            body_font: site.theme.font.clone(),
            kind_rules: kind_rules(site),
            body_line_height: site.theme.line_height.map(|v| fmt_num(round_to(v, 1_000.0))),
        };
        (s, rules, self.declared, theming)
    }
}

/// Selectors of the light/dark switch's colour blocks. The reader skips each of them (an attribute,
/// or `:not`), so the dark colour values written inside never become rules. [`theme_attribute_rules`]
/// repeats these selectors for the importer to subtract.
const ROOT_NOT_LIGHT: &str = ":root:not([data-theme=\"light\"])";
const ROOT_LIGHT: &str = ":root[data-theme=\"light\"]";
const ROOT_DARK: &str = ":root[data-theme=\"dark\"]";

/// The rules of the light/dark switch: it is hidden until the page's script runs (without script it
/// would do nothing), and it shows the label for the other mode. The importer reads these back from
/// [`mode_switch_rules`], so a selector that is exactly one of them isn't the designer's.
const MODE_SWITCH_RULES: &str = "
:root:not([data-mode-js]) [data-mode-switch] {
  display: none;
}

[data-mode-switch] [data-to=\"light\"] {
  display: none;
}

@media (prefers-color-scheme: dark) {
  :root:not([data-theme=\"light\"]) [data-mode-switch] [data-to=\"dark\"] {
    display: none;
  }

  :root:not([data-theme=\"light\"]) [data-mode-switch] [data-to=\"light\"] {
    display: inline;
  }
}

:root[data-theme=\"dark\"] [data-mode-switch] [data-to=\"dark\"] {
  display: none;
}

:root[data-theme=\"dark\"] [data-mode-switch] [data-to=\"light\"] {
  display: inline;
}
";

/// The light/dark switch's own rules, as the stylesheet writes them. The importer subtracts these
/// the way it subtracts [`base_rules`]: every selector here uses an attribute or `:not`, so the reader
/// skips it, and a site WebCraft exported must not come back with the switch's rules left unread.
pub fn mode_switch_rules() -> &'static str {
    MODE_SWITCH_RULES
}

/// The `data-theme` blocks a light/dark switch writes, without the site's dark colour values.
///
/// Those values sit inside the selectors below. The reader skips the selectors before it reads
/// declarations, so the values are not part of what is subtracted: the importer parses this text and
/// takes out every skipped selector that matches. A site with a switch always writes the two
/// `color-scheme` blocks, and one whose colours change in the dark also writes the
/// `:root:not([data-theme="light"])` block. A site without a switch writes none of them, and
/// subtracting selectors that aren't there changes nothing.
pub fn theme_attribute_rules() -> String {
    format!(
        "\n@media (prefers-color-scheme: dark) {{\n  {ROOT_NOT_LIGHT} {{\n  }}\n}}\n\n{ROOT_LIGHT} {{\n  color-scheme: light;\n}}\n\n{ROOT_DARK} {{\n  color-scheme: dark;\n}}\n"
    )
}

/// `v` rounded to `1 / scale`.
fn round_to(v: f64, scale: f64) -> f64 {
    (v * scale).round() / scale
}

/// [`ir::PageIr::markdown`]: the page's own content is one element, each element holds only the next (no text, no other
/// child), and the last is a Markdown element with no attributes of its own whose text is plain and the page has no code.
fn markdown_page(ir_page: &ir::PageIr, page: &webcraft_model::Page) -> Option<ir::MarkdownPage> {
    if page.code.is_some() {
        return None;
    }
    let mut nodes = ir_page.body.get(ir_page.content.clone())?;
    let mut wrappers = 0usize;
    loop {
        let [ir::Node::Element(el)] = nodes else { return None };
        let model = element_at_path(&page.body, &el.path)?;
        if matches!(model.tag, Tag::Markdown { from: None, .. }) {
            let source = model.text.clone().unwrap_or_default();
            return (el.attrs.is_empty() && markdown::plain_for_generators(&source)).then_some(ir::MarkdownPage { source, wrappers });
        }
        if model.text.as_deref().is_some_and(|t| !t.is_empty()) || wrappers >= 16 {
            return None;
        }
        nodes = el.children.as_slice();
        wrappers = wrappers.saturating_add(1);
    }
}

/// The element at `path` of `body`.
fn element_at_path<'a>(body: &'a [Element], path: &[usize]) -> Option<&'a Element> {
    let (first, rest) = path.split_first()?;
    let mut el = body.get(*first)?;
    for i in rest {
        el = el.children.get(*i)?;
    }
    Some(el)
}

/// The rules every stylesheet starts with, before `:root`: the reset and the type sizes. The importer
/// reads these back from here, so a rule that is exactly one of them isn't the designer's.
pub fn base_rules() -> String {
    let mut s = String::new();
    s.push_str("*, *::before, *::after {\n  box-sizing: border-box;\n}\n\nimg {\n  max-width: 100%;\n  height: auto;\n}\n");
    // The reset: browsers' own margins, list indent, body font and heading sizes would fight the
    // designer's gaps and padding, and the preview lays out the same values (`webcraft_style`).
    let _ = write!(s, "\nbody, h1, h2, h3, h4, h5, h6, p, ul, ol, figure, blockquote {{\n  margin: 0;\n}}\n");
    let _ = write!(s, "\nul, ol {{\n  padding-left: {}px;\n}}\n", fmt_num(LIST_INDENT));
    let _ = write!(s, "\nbody {{\n  font-family: system-ui, sans-serif;\n  line-height: {};\n}}\n", fmt_num(LINE_HEIGHT));
    for level in 1..=6u8 {
        let _ = write!(s, "\nh{level} {{\n  font-size: {}rem;\n}}\n", fmt_num(default_font_size(&Tag::Heading(level)) / 16.0));
    }
    // Links take the text colour of what they're in and keep their underline, so a link on a
    // coloured background is as readable as the text around it (the browser's own link blue
    // was 1.55:1 on a dark header) and is still told apart without colour.
    s.push_str("\na {\n  color: inherit;\n}\n");
    s
}

/// A class name from the layer name: lowercase ASCII words joined by `-`, or the element's kind
/// when the name gives nothing usable.
fn class_stem(el: &Element) -> String {
    stem_of(&el.name, tag_word(&el.tag))
}

/// A file or class stem from a name: lowercase ASCII words joined by `-`; `fallback` when the name
/// gives nothing usable, and in front of it when it starts with a digit. The one rule for class names
/// and for the names of the parts a template target writes.
pub(crate) fn stem_of(name: &str, fallback: &str) -> String {
    let mut stem = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            stem.push(c.to_ascii_lowercase());
        } else if !stem.ends_with('-') && !stem.is_empty() {
            stem.push('-');
        }
    }
    let stem = stem.trim_end_matches('-');
    if stem.is_empty() {
        fallback.to_owned()
    } else if stem.starts_with(|c: char| c.is_ascii_digit()) {
        format!("{fallback}-{stem}")
    } else {
        stem.to_owned()
    }
}

/// The rules of a month grid (#206f2): seven equal columns that fit the box at any width, so a 320 px window never scrolls sideways
/// (WCAG 1.4.10); a long name wraps inside its day. Written only for a site with a month grid.
pub const MONTH_GRID_RULES: &str = "
:where([data-month-grid] table) {
  inline-size: 100%;
  table-layout: fixed;
  border-collapse: collapse;
}

:where([data-month-grid] th, [data-month-grid] td) {
  vertical-align: top;
  overflow-wrap: anywhere;
  padding: 2px;
}

:where([data-month-grid] td) ul {
  margin: 0;
  padding-inline-start: 0;
  list-style: none;
}
";

/// The rules of text that visitors format (WC-48): no word and no line of code is wider than the page, so a phone never scrolls sideways, and
/// what they quote is seen to be somebody else's words.
pub const WRITTEN_RULES: &str = "
:where([data-written]) {
  overflow-wrap: anywhere;
}

:where([data-written] pre) {
  white-space: pre-wrap;
}

:where([data-written] blockquote) {
  padding-inline-start: 16px;
  border-inline-start: 4px solid;
}
";

/// The rules of a site with a menu (WC-42): a list in a `nav` has no bullets, which say nothing beside links, and no room for them; and the link
/// of the page itself stands out for people who see it, as `aria-current` tells those who hear it. The list's selectors name the elements, since
/// the base's do. Safari still calls a list in a `nav` a list to VoiceOver without its bullets, which it doesn't elsewhere, so other lists keep theirs.
pub const NAV_RULES: &str = "
nav ul, nav ol {
  list-style: none;
  padding-left: 0px;
}

:where(nav a[aria-current=\"page\"]) {
  font-weight: 700;
}
";

/// The button in a picture's field is as easy to press as any other, and fills the field's height.
const PICTURE_RULES: &str = "
:where(input[type=\"file\"]) {
  padding: 0;
}

:where(input[type=\"file\"])::file-selector-button {
  box-sizing: border-box;
  height: 100%;
  padding: 0 16px;
  font: inherit;
}
";

/// The rules of the kinds of element that need some, each for a site that has one: written after the page's rules and before the classes.
/// Any class wins over all of them.
fn kind_rules(site: &Site) -> String {
    let has = |wanted: fn(&Tag) -> bool| {
        let mut todo: Vec<&Element> = site.pages.iter().flat_map(|p| &p.body).collect();
        while let Some(el) = todo.pop() {
            if wanted(&el.tag) {
                return true;
            }
            todo.extend(&el.children);
        }
        false
    };
    let mut rules = String::new();
    if has(is_control) {
        rules.push_str(&control_rules());
    }
    // Every player, written by the page or put in by `video.js`, is an `iframe` the browser would draw with a border.
    for (there, text) in [
        (has(|tag| *tag == Tag::Nav), NAV_RULES),
        (video::has_video(site), video::VIDEO_RULES),
        (webcraft_model::has_media(site), media::MEDIA_RULES),
        (webcraft_model::has_carousel(site), carousel::CAROUSEL_RULES),
        (has(|tag| matches!(tag, Tag::MonthGrid { .. })), MONTH_GRID_RULES),
        (has(|tag| matches!(tag, Tag::Served { .. })), served::SERVED_RULES),
        (has(|tag| matches!(tag, Tag::Markdown { from: Some(_), .. })), WRITTEN_RULES),
        (has(|tag| matches!(tag, Tag::Input { kind: InputKind::Picture, .. })), PICTURE_RULES),
    ] {
        if there {
            rules.push_str(text);
        }
    }
    rules
}

/// Whether the browser draws the element as a control, with a small font of its own.
fn is_control(tag: &Tag) -> bool {
    match tag {
        Tag::Input { kind, .. } => kind.is_visible(),
        Tag::Textarea { .. } | Tag::Select { .. } | Tag::Submit | Tag::Button | Tag::SignOut | Tag::Served { .. } => true,
        _ => false,
    }
}

/// The rules of a site with fields or buttons (WC-41): the text around them for their font, which a phone doesn't zoom in on, and room for a
/// finger. The sizes are the preview's too.
pub fn control_rules() -> String {
    let [block, inline] = BUTTON_PADDING;
    format!(
        "
:where(input, textarea, select, button:not([data-carousel-step])) {{
  font: inherit;
  max-width: 100%;
}}

:where(input, select) {{
  height: {FIELD_HEIGHT}px;
  padding: 0 {FIELD_PADDING}px;
}}

:where(textarea) {{
  height: {AREA_HEIGHT}px;
  padding: {FIELD_PADDING}px;
}}

:where(input[type=\"checkbox\"], input[type=\"radio\"]) {{
  width: {MARK_SIZE}px;
  height: {MARK_SIZE}px;
}}

:where(button:not([data-carousel-step])) {{
  padding: {block}px {inline}px;
}}
"
    )
}

fn tag_word(tag: &Tag) -> &'static str {
    match tag {
        Tag::Header => "header",
        Tag::Nav => "nav",
        Tag::Main => "main",
        Tag::Section => "section",
        Tag::Carousel => "carousel",
        Tag::Article => "article",
        Tag::Aside => "aside",
        Tag::Footer => "footer",
        Tag::Div => "box",
        Tag::Heading(_) => "heading",
        Tag::P => "text",
        Tag::Ul | Tag::Ol => "list",
        Tag::Li => "item",
        Tag::A { .. } => "link",
        Tag::Button => "button",
        Tag::ModeSwitch { .. } => "mode-switch",
        Tag::Img { .. } => "image",
        Tag::Video { .. } => "video",
        Tag::Media { kind, .. } => kind.element(),
        Tag::Figure => "figure",
        Tag::Figcaption => "caption",
        Tag::Blockquote => "quote",
        Tag::Table => "table",
        Tag::Caption => "caption",
        Tag::Thead => "table-head",
        Tag::Tbody => "table-body",
        Tag::Tr => "row",
        Tag::Th { .. } => "heading-cell",
        Tag::Td => "cell",
        Tag::Details => "details",
        Tag::Summary => "summary",
        Tag::Form { .. } => "form",
        Tag::Label { .. } => "label",
        Tag::Input { .. } => "field",
        Tag::Textarea { .. } => "text-area",
        Tag::Select { .. } => "select",
        Tag::SelectOption { .. } => "option",
        Tag::Submit => "submit",
        Tag::SignOut => "sign-out",
        Tag::Markdown { .. } => "markdown",
        Tag::Island { .. } => "code",
        Tag::Hole { .. } => "hole",
        Tag::Total { .. } => "total",
        Tag::Repeat { .. } => "repeat",
        Tag::MonthGrid { .. } => "month-grid",
        Tag::Served { .. } => "served",
    }
}

/// Whether `el` or anything under it is a label pointing at `id`. Walks with its own stack.
fn points_at(el: &Element, id: &str) -> bool {
    let mut todo = vec![el];
    while let Some(el) = todo.pop() {
        if matches!(&el.tag, Tag::Label { control: Some(c) } if c == id) {
            return true;
        }
        todo.extend(el.children.iter());
    }
    false
}

/// `lines`, in a text that has `before` lines ahead of the one it was counted in.
fn shifted(lines: Lines, before: usize) -> Lines {
    Lines { first: lines.first.saturating_add(before), last: lines.last.saturating_add(before) }
}

/// Appends a rule to `out` (after a blank line if `out` has rules) and returns its lines in `out`.
fn rule(out: &mut String, class: &str, d: &Decls, indent: &str) -> Lines {
    if !out.is_empty() {
        out.push('\n');
    }
    let first = out.matches('\n').count().saturating_add(1);
    let _ = writeln!(out, "{indent}.{class} {{");
    for (p, v) in d {
        let _ = writeln!(out, "{indent}  {p}: {v};");
    }
    let _ = writeln!(out, "{indent}}}");
    Lines { first, last: out.matches('\n').count() }
}

/// What changed from `prev` to `now`: new or changed values, and the initial value for what's gone.
fn diff(prev: &Decls, now: &Decls) -> Decls {
    let mut out: Decls = now.iter().filter(|d| !prev.contains(d)).cloned().collect();
    for (p, _) in prev {
        if !now.iter().any(|(q, _)| q == p) {
            out.push((p, initial(p).to_owned()));
        }
    }
    out
}

/// The value a property has when nothing sets it, for undoing a value from a narrower width.
fn initial(prop: &str) -> &'static str {
    match prop {
        "flex-direction" => "row",
        "flex-wrap" => "nowrap",
        "justify-content" | "align-items" | "gap" => "normal",
        "padding" => "0",
        "grid-template-columns" | "max-width" | "max-height" => "none",
        "width" | "height" => "auto",
        "flex" => "0 1 auto",
        // `display` and anything else: back to what the browser gives the element.
        _ => "revert",
    }
}

/// Layout and size declarations for an element inside a parent with `parent` layout.
fn decls(layout: &Layout, width: Length, height: Length, parent: Option<&Layout>, replaced: bool) -> Result<Decls, ExportError> {
    Ok(css(&resolve(layout, width, height, parent, replaced)?))
}

/// The CSS for a resolved layout and size, in the order the stylesheet has always used.
fn css(r: &Resolved) -> Decls {
    let mut d: Decls = Vec::new();
    match &r.display {
        // A drawing is never written: `write` refuses it before any rule is made.
        Display::Block | Display::Free => {}
        Display::Flex { direction, wrap, justify, align, gap } => {
            d.push(("display", "flex".to_owned()));
            if *direction == Direction::Column {
                d.push(("flex-direction", "column".to_owned()));
            }
            if *wrap {
                d.push(("flex-wrap", "wrap".to_owned()));
            }
            if let Some(j) = justify {
                d.push(("justify-content", align_value(*j).to_owned()));
            }
            if let Some(a) = align {
                d.push(("align-items", align_value(*a).to_owned()));
            }
            gap_decl(&mut d, *gap);
        }
        Display::Grid { columns, gap } => {
            d.push(("display", "grid".to_owned()));
            if !columns.is_empty() {
                let cols: Vec<String> = columns
                    .iter()
                    .map(|t| match t {
                        Track::Fr(f) => format!("minmax(0, {}fr)", fmt_num(*f)),
                        Track::Px(p) => format!("{}px", fmt_num(*p)),
                        Track::Auto => "auto".to_owned(),
                    })
                    .collect();
                d.push(("grid-template-columns", cols.join(" ")));
            }
            gap_decl(&mut d, *gap);
        }
    }
    padding_decl(&mut d, r.padding);
    size_decl(&mut d, r.width, "width", "max-width");
    size_decl(&mut d, r.height, "height", "max-height");
    d
}

/// The CSS value for an alignment. Start and stretch never reach a justify value (`resolve` leaves
/// them out), so their words are only here to keep the match whole.
fn align_value(a: Align) -> &'static str {
    match a {
        Align::Start => "flex-start",
        Align::Center => "center",
        Align::End => "flex-end",
        Align::Stretch => "stretch",
        Align::SpaceBetween => "space-between",
    }
}

fn size_decl(d: &mut Decls, s: Size, prop: &'static str, max: &'static str) {
    match s {
        Size::Auto => {}
        Size::Grow => d.push(("flex", "1 1 0".to_owned())),
        Size::Full => d.push((prop, "100%".to_owned())),
        Size::Px(p) => d.push((prop, format!("{}px", fmt_num(p)))),
        Size::Max(p) => d.push((max, format!("{}px", fmt_num(p)))),
        Size::RowMax(p) => d.push(("flex", format!("0 1 {}px", fmt_num(p)))),
        Size::FullMax(p) => {
            d.push((prop, "100%".to_owned()));
            d.push((max, format!("{}px", fmt_num(p))));
        }
    }
}

fn gap_decl(d: &mut Decls, g: f64) {
    if fmt_num(g) != "0" {
        d.push(("gap", format!("{}px", fmt_num(g))));
    }
}

fn padding_decl(d: &mut Decls, p: [f64; 4]) {
    let [t, r, b, l] = p;
    if p.iter().all(|v| *v == 0.0) {
        return;
    }
    let px = |v: f64| if v == 0.0 { "0".to_owned() } else { format!("{}px", fmt_num(v)) };
    let value = if t == b && r == l && t == r {
        px(t)
    } else if t == b && r == l {
        format!("{} {}", px(t), px(r))
    } else {
        format!("{} {} {} {}", px(t), px(r), px(b), px(l))
    };
    d.push(("padding", value));
}

/// `16` for 16.0, `1.5` for 1.5.
pub(crate) fn fmt_num(v: f64) -> String {
    let s = format!("{v}");
    if s == "-0" { "0".to_owned() } else { s }
}

// ---------------------------------------------------------------------------------------------
// Reading declarations back: the inverse of `css()`, kept beside it so the two are one table.

/// The properties [`read_decls`] reads: every one `css()` writes.
pub const LAYOUT_PROPERTIES: &[&str] = &[
    "display",
    "flex-direction",
    "flex-wrap",
    "gap",
    "padding",
    "justify-content",
    "align-items",
    "grid-template-columns",
    "width",
    "height",
    "max-width",
    "max-height",
    "flex",
];

/// The inverse of [`align_value`], for the words `align_value` writes.
fn align_from_value(v: &str) -> Option<Align> {
    Some(match v {
        "flex-start" => Align::Start,
        "center" => Align::Center,
        "flex-end" => Align::End,
        "stretch" => Align::Stretch,
        "space-between" => Align::SpaceBetween,
        _ => return None,
    })
}

/// A number of digits and at most one `.`, as `fmt_num` writes one.
fn read_num(s: &str) -> Option<f64> {
    let digits = s.bytes().filter(u8::is_ascii_digit).count();
    let dots = s.bytes().filter(|b| *b == b'.').count();
    if digits == 0 || dots > 1 || digits.saturating_add(dots) != s.len() {
        return None;
    }
    s.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// `0` or `Npx`.
fn read_px(s: &str) -> Result<f64, String> {
    if let Some(n) = s.strip_suffix("px") {
        return read_num(n).ok_or_else(|| format!("`{s}` isn't a number of pixels of zero or more"));
    }
    match read_num(s) {
        Some(0.0) => Ok(0.0),
        _ => Err(format!("`{s}` isn't in px; only px and 0 are read")),
    }
}

/// A font size in `rem` as pixels (16 to the `rem`), the inverse of what `style_decls` writes. `0` is 0.
pub fn read_font_size(value: &str) -> Result<f64, String> {
    let v = value.trim().to_ascii_lowercase();
    if let Some(n) = v.strip_suffix("rem") {
        return read_num(n).map(|r| r * 16.0).ok_or_else(|| format!("`{value}` isn't a number of rem of zero or more"));
    }
    match read_num(&v) {
        Some(0.0) => Ok(0.0),
        _ => Err(format!("`{value}` isn't in rem; only rem is read")),
    }
}

/// `value` split at spaces outside parentheses.
fn split_top(value: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut depth, mut start) = (0usize, None);
    for (i, c) in value.char_indices() {
        match c {
            '(' => depth = depth.saturating_add(1),
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
        if c.is_whitespace() && depth == 0 {
            if let Some(s) = start.take() {
                parts.push(value.get(s..i).unwrap_or_default());
            }
        } else if start.is_none() {
            start = Some(i);
        }
    }
    if let Some(s) = start {
        parts.push(value.get(s..).unwrap_or_default());
    }
    parts
}

fn read_track(t: &str) -> Result<Track, String> {
    if t == "auto" {
        return Ok(Track::Auto);
    }
    let fr = |s: &str| s.strip_suffix("fr").and_then(read_num).map(Track::Fr);
    if let Some(inner) = t.strip_prefix("minmax(").and_then(|r| r.strip_suffix(')')) {
        if let Some((lo, hi)) = inner.split_once(',')
            && matches!(lo.trim(), "0" | "0px")
            && let Some(track) = fr(hi.trim())
        {
            return Ok(track);
        }
        return Err(format!("`{t}` isn't minmax(0, Nfr)"));
    }
    if let Some(track) = fr(t) {
        return Ok(track);
    }
    read_px(t).map(Track::Px).map_err(|_| format!("`{t}` isn't a column of Npx, Nfr, minmax(0, Nfr) or auto"))
}

fn read_padding(v: &str) -> Result<[f64; 4], String> {
    let parts = split_top(v);
    let mut n = [0.0; 4];
    for (slot, p) in n.iter_mut().zip(&parts) {
        *slot = read_px(p)?;
    }
    match parts.len() {
        1 => Ok([n[0]; 4]),
        2 => Ok([n[0], n[1], n[0], n[1]]),
        3 => Ok([n[0], n[1], n[2], n[1]]),
        4 => Ok(n),
        _ => Err("padding takes one to four values".to_owned()),
    }
}

#[derive(Clone, Copy)]
enum FlexValue {
    Grow,
    Basis(f64),
}

/// `1 1 0` and `0 1 Npx`; `None` for `0 1 auto`, which sets nothing.
fn read_flex(v: &str) -> Result<Option<FlexValue>, String> {
    match split_top(v).as_slice() {
        ["0", "1", "auto"] | ["auto"] => Ok(None),
        ["1", "1", "0" | "0px"] => Ok(Some(FlexValue::Grow)),
        ["0", "1", basis] => read_px(basis).map(|p| Some(FlexValue::Basis(p))),
        _ => Err(format!("`{v}` isn't read; only 1 1 0 and 0 1 <size>px are")),
    }
}

/// The CSS for a resolved layout and size, read back: the inverse of [`css`] (and of `size_decl`,
/// `padding_decl`, `gap_decl` and `align_value` inside it). `decls` are `(property, value)` pairs of
/// the [`LAYOUT_PROPERTIES`] and `parent` is the layout of the element's parent at the same width,
/// which says whether `flex` is a width (in a row) or a height (in a column).
///
/// What `css()` writes, what [`initial`] writes and CSS's own defaults (`auto`, `none`, `normal`,
/// `0 1 auto`, `row`, `nowrap`, `initial`, `revert`) read as not set. Anything else is refused: the
/// error has one entry per declaration it couldn't read, as `property: why`.
pub fn read_decls(decls: &[(&str, &str)], parent: Option<&Layout>) -> Result<Resolved, Vec<String>> {
    let mut errs: Vec<String> = Vec::new();
    let mut seen: BTreeMap<&str, String> = BTreeMap::new();
    for (name, value) in decls {
        if !LAYOUT_PROPERTIES.contains(name) {
            errs.push(format!("{name}: isn't a layout property WebCraft reads"));
        }
        let v = value.trim().to_ascii_lowercase();
        if !matches!(v.as_str(), "initial" | "revert") {
            seen.insert(name, v);
        }
    }
    let get = |name: &str| seen.get(name).map(String::as_str);
    let mut fail = |name: &str, why: String| errs.push(format!("{name}: {why}"));

    let flex_only = |name: &str, set: bool, kind: &str, fail: &mut dyn FnMut(&str, String)| {
        if set && kind != "flex" {
            fail(name, "only a flex container (display: flex) has this".to_owned());
        }
    };
    let kind = match get("display") {
        None | Some("block") => "block",
        Some("flex") => "flex",
        Some("grid") => "grid",
        Some(other) => {
            fail("display", format!("`{other}` isn't read; only flex, grid and block are"));
            "block"
        }
    };
    let direction = match get("flex-direction") {
        None | Some("row") => Direction::Row,
        Some("column") => Direction::Column,
        Some(o) => {
            fail("flex-direction", format!("`{o}` isn't read; only row and column are"));
            Direction::Row
        }
    };
    flex_only("flex-direction", direction == Direction::Column, kind, &mut fail);
    let wrap = match get("flex-wrap") {
        None | Some("nowrap") => false,
        Some("wrap") => true,
        Some(o) => {
            fail("flex-wrap", format!("`{o}` isn't read; only nowrap and wrap are"));
            false
        }
    };
    flex_only("flex-wrap", wrap, kind, &mut fail);
    let mut align_of = |name: &str, f: fn(Align) -> Option<Align>| match get(name) {
        None | Some("normal") => None,
        Some(v) => match align_from_value(v) {
            Some(a) => f(a),
            None => {
                fail(name, format!("`{v}` isn't read; only flex-start, center, flex-end, stretch and space-between are"));
                None
            }
        },
    };
    let justify = align_of("justify-content", main_align);
    let align = align_of("align-items", cross_align);
    flex_only("justify-content", justify.is_some(), kind, &mut fail);
    flex_only("align-items", align.is_some(), kind, &mut fail);
    let gap = match get("gap") {
        None | Some("normal") => 0.0,
        Some(v) => read_px(v).unwrap_or_else(|why| {
            fail("gap", why);
            0.0
        }),
    };
    if gap != 0.0 && kind == "block" {
        fail("gap", "only a flex or grid container has a gap".to_owned());
    }
    let columns = match get("grid-template-columns") {
        None | Some("none") => Vec::new(),
        Some(v) => split_top(v).into_iter().map(read_track).collect::<Result<Vec<_>, _>>().unwrap_or_else(|why| {
            fail("grid-template-columns", why);
            Vec::new()
        }),
    };
    if !columns.is_empty() && kind != "grid" {
        fail("grid-template-columns", "only a grid container (display: grid) has columns".to_owned());
    }
    let padding = match get("padding") {
        None => [0.0; 4],
        Some(v) => read_padding(v).unwrap_or_else(|why| {
            fail("padding", why);
            [0.0; 4]
        }),
    };
    let in_row = matches!(parent, Some(Layout::Stack(s)) if s.direction == Direction::Row);
    let in_column = matches!(parent, Some(Layout::Stack(s)) if s.direction == Direction::Column);
    let flex = match get("flex").map(read_flex) {
        None | Some(Ok(None)) => None,
        Some(Ok(Some(f))) if in_row || in_column => Some(f),
        Some(Ok(Some(_))) => {
            fail("flex", "only an item of a row or column stack has this".to_owned());
            None
        }
        Some(Err(why)) => {
            fail("flex", why);
            None
        }
    };
    let width = read_size(get("width"), get("max-width"), flex.filter(|_| in_row), ("width", "max-width"), true, &mut fail);
    let height = read_size(get("height"), get("max-height"), flex.filter(|_| in_column), ("height", "max-height"), false, &mut fail);
    if !errs.is_empty() {
        return Err(errs);
    }
    let display = match kind {
        "flex" => Display::Flex { direction, wrap, justify, align, gap },
        "grid" => Display::Grid { columns, gap },
        _ => Display::Block,
    };
    Ok(Resolved { display, padding, width, height })
}

/// One size from its declarations: `width` (`100%` or `Npx`), the maximum, and `flex`.
fn read_size(
    size: Option<&str>,
    max: Option<&str>,
    flex: Option<FlexValue>,
    (prop, max_prop): (&str, &str),
    is_width: bool,
    fail: &mut dyn FnMut(&str, String),
) -> Size {
    enum Main {
        Full,
        Px(f64),
    }
    let main = match size {
        None | Some("auto") => None,
        Some("100%") => Some(Main::Full),
        Some(v) => match read_px(v) {
            Ok(p) => Some(Main::Px(p)),
            Err(_) => {
                fail(prop, format!("`{v}` isn't read; only px, 0, auto and 100% are"));
                None
            }
        },
    };
    let max = match max {
        None | Some("none") => None,
        Some(v) => match read_px(v) {
            Ok(p) => Some(p),
            Err(why) => {
                fail(max_prop, why);
                None
            }
        },
    };
    let flex = if flex.is_some() && (main.is_some() || max.is_some()) {
        fail("flex", format!("can't be combined with {prop} or {max_prop}"));
        None
    } else {
        flex
    };
    match (main, max, flex) {
        (None, None, None) => Size::Auto,
        (None, None, Some(FlexValue::Grow)) => Size::Grow,
        (None, None, Some(FlexValue::Basis(p))) if is_width => Size::RowMax(p),
        (None, None, Some(FlexValue::Basis(_))) => {
            fail("flex", format!("a flex basis is only read as a width, not a {prop}"));
            Size::Auto
        }
        (Some(Main::Full), None, _) => Size::Full,
        (Some(Main::Px(p)), None, _) => Size::Px(p),
        (None, Some(m), _) => Size::Max(m),
        (Some(Main::Full), Some(m), _) => Size::FullMax(m),
        (Some(Main::Px(p)), Some(_), _) => {
            fail(max_prop, format!("is only read alone or after {prop}: 100%"));
            Size::Px(p)
        }
    }
}
