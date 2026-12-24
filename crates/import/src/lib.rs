//! Reads HTML files and a stylesheet into a [`Site`], as far as the model goes, and lists what it
//! could not keep (`docs/design.md` §10).
//!
//! The bar: any site WebCraft exports reads back as the same site, but for the names export doesn't
//! write (layer names, breakpoint ids, colour names). Hand-written pages read as far as the model
//! holds them. An element or a `<script>` the model can't hold is kept as an HTML island, and the
//! [`ImportReport`] lists each one (and says the site rates X); everything else it couldn't keep is
//! listed there too, with why.
//!
//! The pages are read with `webcraft-htmlread`; layout and sizes come back through
//! `webcraft_export::read_decls` and `webcraft_style::unresolve`, the inverses of what export writes.
//! Input is hostile: nothing here panics, and no walk over a tree recurses.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod content;
mod folder;
mod forms;
mod html_island;
mod jsx;
mod limits;
mod media;
pub mod opml;
mod page;
pub mod project;
mod report;
mod sheet;
mod tailwind;
mod template;
mod typeface;
mod video;

pub use folder::{FolderError, FolderFiles, MAX_FOLDER_BYTES, MAX_FOLDER_PAGES, Skip, Skipped, read_folder};
pub use project::{MAX_PROJECT_FILE_BYTES, MAX_PROJECT_FILES, Opened, open_folder};

use std::collections::BTreeSet;

use webcraft_htmlread::{Limits, Tree, parse};
use webcraft_model::{Breakpoint, PageCode, Site, page_code_error, page_content_ok, page_forms_ok, valid_slug};

use html_island::lift_scripts;

use report::Report;

/// One thing the importer did not keep.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotKept {
    /// The file name of the page it is on; empty for the stylesheet as a whole.
    pub page: String,
    /// Where on the page: the index of each element among its siblings from the body down. Empty for
    /// the page itself, the sheet, or a place that has no element.
    pub path: Vec<usize>,
    /// What was left out, as a noun phrase.
    pub what: String,
    /// Why, as a sentence.
    pub why: String,
}

/// Everything not kept, in the order it was found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImportReport {
    pub items: Vec<NotKept>,
}

/// The id of the breakpoint the importer makes for a `min-width`: `from-768`, or `from-768-5`.
pub fn breakpoint_id(width: f64) -> String {
    format!("from-{width}").replace('.', "-")
}

/// The most widths the importer reads breakpoints for.
const MAX_BREAKPOINTS: usize = 32;

/// One page ready to be read: its tree, from HTML or from JSX.
pub(crate) struct Input {
    pub(crate) slug: String,
    /// What the report calls the page's file.
    pub(crate) file: String,
    pub(crate) tree: Tree,
    /// The code around the page's markup, from a JSX project (`project.rs`).
    pub(crate) code: Option<PageCode>,
    /// Hand-written `<script>` elements lifted out of the HTML before the tree was read, in the
    /// order the placeholders in the tree number them. Empty for a project page.
    pub(crate) html_sources: Vec<String>,
    /// A plain HTML page: an element the model can't hold becomes an HTML island. A project page
    /// is false, so the template and JSX readers keep the choice they already made.
    pub(crate) plain_html: bool,
}

/// Reads `pages` (file name and HTML) and the stylesheet `css` into a site. Never fails.
///
/// Page names come from the file names (`about.html` is `about`; a name that isn't a page name is
/// reported and its file skipped). `index` comes first, then the rest by name. The site's language is
/// the first page's `lang` and its name is `index`'s title; the caller may rename it.
pub fn import(pages: &[(String, String)], css: &str) -> (Site, ImportReport) {
    let mut report = Report::default();
    let sheet = sheet::prepare(css, &mut report, true);

    // Which files are pages.
    let mut files: Vec<(&str, &str, &str)> = Vec::new(); // (slug, file name, html)
    let mut slugs = BTreeSet::new();
    for (name, html) in pages {
        let slug = name.strip_suffix(".html").filter(|s| valid_slug(s));
        match slug {
            None => report.add(name, &[], format!("the file {name:?}"), "page files are named with a-z, 0-9 and - and end in .html".to_owned()),
            Some(slug) if !slugs.insert(slug.to_owned()) => {
                report.add(name, &[], format!("the file {name:?}"), format!("another file is already the page {slug:?}"));
            }
            Some(slug) => files.push((slug, name, html)),
        }
    }
    let inputs = files
        .into_iter()
        .map(|(slug, name, html)| {
            let (html, html_sources) = lift_scripts(html);
            Input { slug: slug.to_owned(), file: name.to_owned(), tree: parse(&html, Limits::default()), code: None, html_sources, plain_html: true }
        })
        .collect();
    assemble(sheet, report, inputs, &[], None)
}

/// The site made of `inputs` (pages already read into trees) and the stylesheet `sheet`, with what
/// wasn't kept added to `report`. `islands` is the table of the code the trees refer to; `name` the site's
/// name, when it isn't its first page's title. Shared by the HTML reader and the JSX project reader, so
/// both go through [`page::read`].
pub(crate) fn assemble(
    sheet: sheet::Prepared,
    mut report: Report,
    mut inputs: Vec<Input>,
    islands: &[page::Island],
    name: Option<String>,
) -> (Site, ImportReport) {
    let slugs: BTreeSet<String> = inputs.iter().map(|i| i.slug.clone()).collect();
    inputs.sort_by(|a, b| (a.slug != "index").cmp(&(b.slug != "index")).then(a.slug.cmp(&b.slug)));

    // Tailwind's utility classes (`tailwind.rs`): the widths their variants name are breakpoints too.
    let font_ids = sheet.fonts.list.iter().map(|f| f.id.clone()).collect();
    let utilities = tailwind::Utilities::new(&sheet.sheet, sheet.token_ids(), font_ids, sheet.breakpoints.clone(), sheet.tailwind);
    let mut widths = sheet.widths.clone();
    for input in &inputs {
        widths.extend(utilities.widths_in(&input.tree));
    }
    sheet::cap_widths(&mut widths, &mut report);
    let mut cx = page::Cx {
        sheet: &sheet.sheet,
        widths: &widths,
        tokens: sheet.token_ids(),
        fonts: sheet.fonts,
        slugs: &slugs,
        theme: None,
        utilities: &utilities,
        islands,
    };
    let mut out_pages = Vec::with_capacity(inputs.len());
    let mut lang = None;
    for input in inputs {
        let read = page::read(&mut cx, &mut report, &input.slug, &input.file, &input.tree, &input.html_sources, input.plain_html);
        if lang.is_none() {
            lang = Some(read.lang.clone());
        }
        let mut page = read.page;
        if let Some(code) = input.code {
            match page_code_error(&code) {
                None => page.code = Some(code),
                Some(why) => report.add(&input.file, &[], "the code around the page's content".to_owned(), format!("{why}; it was left out")),
            }
        }
        out_pages.push(page);
    }
    // `content::enforce` leaves every page obeying the content rules. Should one not, the page is
    // left empty and says so: what is returned always passes `content_ok`.
    for page in &mut out_pages {
        if let Err(e) = page_content_ok(page) {
            report.add(&format!("{}.html", page.slug), &[], "the whole page".to_owned(), format!("{e}; the page was left empty"));
            page.body.clear();
        }
        // The same for forms: `forms::repair` leaves every page obeying `forms_ok`.
        if let Err(e) = page_forms_ok(page) {
            report.add(&format!("{}.html", page.slug), &[], "the whole page".to_owned(), format!("{e}; the page was left empty"));
            page.body.clear();
        }
    }
    // The fonts the pages named, each with the faces of the site's own folder that are of one of its families.
    let mut fonts = std::mem::take(&mut cx.fonts.list);
    for (src, why) in typeface::attach(&mut fonts, sheet.faces) {
        report.add("", &[], format!("the `@font-face` rule for {src:?}"), format!("{why}; the face was left out"));
    }
    let site_name = name.filter(|n| !n.trim().is_empty()).or_else(|| out_pages.first().map(|p| p.title.clone())).unwrap_or_default();
    let mut site = Site {
        fonts,
        handover: false,
        designer: None,
        handover_note: None,
        backend: Default::default(),
        profile: Default::default(),
        canary_days: webcraft_model::DEFAULT_CANARY_DAYS,
        island_scripts: Default::default(),
        time_zone: None,
        sitemap: true,
        version_address: None,
        mirrors: Vec::new(),
        mirror: None,
        host: None,
        name: site_name,
        lang: lang.flatten().unwrap_or_else(|| "en".to_owned()),
        pages: out_pages,
        breakpoints: widths.iter().map(|w| Breakpoint { id: breakpoint_id(*w), min_width: *w }).collect(),
        tokens: sheet.tokens,
        theme: cx.theme.unwrap_or_default(),
        style_island: sheet.style_island,
    };
    typeface::guard(&mut site, &mut report);
    sign_out_needs_sign_in(&site, &mut report);
    (site, report.finish())
}

/// A sign-out button needs a way to sign in, and HTML names none. The site is left as read, with no provider the person never chose,
/// and the report says it needs one before it can be published (export refuses it until then).
fn sign_out_needs_sign_in(site: &Site, report: &mut Report) {
    if !site.backend.auth.is_empty() {
        return;
    }
    for page in &site.pages {
        let mut todo: Vec<(&webcraft_model::Element, Vec<usize>)> = page.body.iter().enumerate().map(|(i, e)| (e, vec![i])).collect();
        while let Some((el, path)) = todo.pop() {
            if el.tag == webcraft_model::Tag::SignOut {
                report.add(
                    &format!("{}.html", page.slug),
                    &path,
                    "the sign-out button".to_owned(),
                    "a sign-out button needs a way to sign in, and the page names none: add one under Backend, Sign-in before the site can be published".to_owned(),
                );
                return;
            }
            todo.extend(el.children.iter().enumerate().map(|(i, c)| (c, [path.clone(), vec![i]].concat())));
        }
    }
}
