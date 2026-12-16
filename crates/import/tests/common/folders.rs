//! Opening a project folder under `tests/projects/` and reading back what came of it, for the
//! tests of each kind of project (`projects.rs`, `astro_projects.rs`, `sfc_projects.rs`,
//! `hugo_askama_projects.rs`, `template_projects.rs`).

use std::path::{Path, PathBuf};

use webcraft_import::{ImportReport, Opened, open_folder};
use webcraft_model::{Element, Page, Site, Tag};

pub fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/projects").join(name)
}

pub fn read_file(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| e.to_string())
}

pub fn open(name: &str) -> Opened {
    open_folder(&fixture(name), read_file).expect("opens")
}

/// The tree of a page, one line per element: its tag (islands with their language and source), its name
/// and text, indented by depth.
pub fn outline(page: &Page) -> Vec<String> {
    fn line(el: &Element, depth: usize, out: &mut Vec<String>) {
        let tag = match &el.tag {
            Tag::Island { syntax, source } => format!("island {} {source:?}", syntax.name()),
            other => format!("{other:?}"),
        };
        let name = if el.name.is_empty() { String::new() } else { format!(" [{}]", el.name) };
        let text = el.text.as_ref().map_or(String::new(), |t| format!(" {t:?}"));
        out.push(format!("{}{tag}{name}{text}", "  ".repeat(depth)));
        for kid in &el.children {
            line(kid, depth + 1, out);
        }
    }
    let mut out = Vec::new();
    for el in &page.body {
        line(el, 0, &mut out);
    }
    out
}

pub fn page<'s>(site: &'s Site, slug: &str) -> &'s Page {
    site.pages.iter().find(|p| p.slug == slug).unwrap_or_else(|| panic!("no page {slug}"))
}

pub fn slugs(site: &Site) -> Vec<&str> {
    site.pages.iter().map(|p| p.slug.as_str()).collect()
}

pub fn whats(report: &ImportReport) -> Vec<String> {
    report.items.iter().map(|i| format!("{}: {}", i.page, i.what)).collect()
}

/// The report's lines that are not the one every island gets.
pub fn other_than_code(report: &ImportReport) -> Vec<String> {
    report.items.iter().filter(|i| !i.why.starts_with("kept as code")).map(|i| format!("{}: {} ({})", i.page, i.what, i.why)).collect()
}

/// The report's lines that are not the one every island gets or about the stylesheet, as `page: what (why)`.
pub fn notes(report: &ImportReport) -> Vec<String> {
    report
        .items
        .iter()
        .filter(|i| !i.why.starts_with("kept as code") && !i.what.contains("on the page body") && !i.what.starts_with("the layout of"))
        .map(|i| format!("{}: {} ({})", i.page, i.what, i.why))
        .collect()
}

pub fn has(report: &ImportReport, what: &str) -> bool {
    report.items.iter().any(|i| format!("{} {} {}", i.page, i.what, i.why).contains(what))
}
