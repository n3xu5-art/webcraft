//! Reads HTML files and a stylesheet into a [`Site`], as far as the model goes, and lists what it
//! could not keep (`docs/design.md` §10).
//!
//! The bar: any site WebCraft exports reads back as the same site, but for the names export doesn't
//! write (layer names, breakpoint ids, colour names). Hand-written pages read as far as the model
//! holds them, and the [`ImportReport`] says where, and why, the rest was left out.
//!
//! The pages are read with `webcraft-htmlread`; layout and sizes come back through
//! `webcraft_export::read_decls` and `webcraft_style::unresolve`, the inverses of what export writes.
//! Input is hostile: nothing here panics, and no walk over a tree recurses.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod content;
mod folder;
mod page;
mod report;
mod sheet;
mod tailwind;

pub use folder::{FolderError, FolderFiles, MAX_FOLDER_BYTES, MAX_FOLDER_PAGES, Skip, Skipped, read_folder};

use std::collections::BTreeSet;

use webcraft_htmlread::{Limits, parse};
use webcraft_model::{Breakpoint, Site, page_content_ok, valid_slug};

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

/// Reads `pages` (file name and HTML) and the stylesheet `css` into a site. Never fails.
///
/// Page names come from the file names (`about.html` is `about`; a name that isn't a page name is
/// reported and its file skipped). `index` comes first, then the rest by name. The site's language is
/// the first page's `lang` and its name is `index`'s title; the caller may rename it.
pub fn import(pages: &[(String, String)], css: &str) -> (Site, ImportReport) {
    let mut report = Report::default();
    let sheet = sheet::prepare(css, &mut report);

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
    files.sort_by(|a, b| (a.0 != "index").cmp(&(b.0 != "index")).then(a.0.cmp(b.0)));

    // Tailwind's utility classes (`tailwind.rs`): the widths their variants name are breakpoints too.
    let trees: Vec<_> = files.into_iter().map(|(slug, name, html)| (slug, name, parse(html, Limits::default()))).collect();
    let utilities = tailwind::Utilities::new(&sheet.sheet, sheet.token_ids(), sheet.breakpoints.clone(), sheet.tailwind);
    let mut widths = sheet.widths.clone();
    for (_, _, tree) in &trees {
        widths.extend(utilities.widths_in(tree));
    }
    sheet::cap_widths(&mut widths, &mut report);
    let mut cx = page::Cx { sheet: &sheet.sheet, widths: &widths, tokens: sheet.token_ids(), slugs: &slugs, theme: None, utilities: &utilities };
    let mut out_pages = Vec::with_capacity(trees.len());
    let mut lang = None;
    for (slug, name, tree) in trees {
        let read = page::read(&mut cx, &mut report, slug, name, &tree);
        if lang.is_none() {
            lang = Some(read.lang.clone());
        }
        out_pages.push(read.page);
    }
    // `content::enforce` leaves every page obeying the content rules. Should one not, the page is
    // left empty and says so: what is returned always passes `content_ok`.
    for page in &mut out_pages {
        if let Err(e) = page_content_ok(page) {
            report.add(&format!("{}.html", page.slug), &[], "the whole page".to_owned(), format!("{e}; the page was left empty"));
            page.body.clear();
        }
    }
    let site_name = out_pages.first().map(|p| p.title.clone()).unwrap_or_default();
    let site = Site {
        name: site_name,
        lang: lang.flatten().unwrap_or_else(|| "en".to_owned()),
        pages: out_pages,
        breakpoints: widths.iter().map(|w| Breakpoint { id: breakpoint_id(*w), min_width: *w }).collect(),
        tokens: sheet.tokens,
        theme: cx.theme.unwrap_or_default(),
    };
    (site, report.finish())
}
