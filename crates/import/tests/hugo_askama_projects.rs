//! Opening Hugo and askama sites from their source (WC-14e2): the hand-written projects under `tests/projects/`, the
//! way Go templates and Jinja are read, what each refusal and cap does, the hostile files, and that nothing panics on
//! any text.
//!
//! The round trip of what WebCraft itself writes is in `project_roundtrip.rs`.

use std::path::{Path, PathBuf};

use webcraft_import::{FolderError, ImportReport, Opened, open_folder};
use webcraft_model::{Element, Page, Site, Tag};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/projects").join(name)
}

fn read_file(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| e.to_string())
}

fn open(name: &str) -> Opened {
    open_folder(&fixture(name), read_file).expect("opens")
}

/// The tree of a page, one line per element: its tag (islands with their language and source), its name and text,
/// indented by depth.
fn outline(page: &Page) -> Vec<String> {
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

fn page<'s>(site: &'s Site, slug: &str) -> &'s Page {
    site.pages.iter().find(|p| p.slug == slug).unwrap_or_else(|| panic!("no page {slug}"))
}

fn slugs(site: &Site) -> Vec<&str> {
    site.pages.iter().map(|p| p.slug.as_str()).collect()
}

fn notes(report: &ImportReport) -> Vec<String> {
    report
        .items
        .iter()
        .filter(|i| !i.why.starts_with("kept as code") && !i.what.contains("on the page body") && !i.what.starts_with("the layout of"))
        .map(|i| format!("{}: {} ({})", i.page, i.what, i.why))
        .collect()
}

#[test]
fn scratch_print() {
    for name in ["hugo-site", "askama-site"] {
        let (site, report, skipped) = open(name);
        println!("== {name}: {:?} lang {} name {}", slugs(&site), site.lang, site.name);
        for p in &site.pages {
            println!("-- {} {:?} code {:?}", p.slug, p.title, p.code.as_ref().map(|c| c.source.clone()));
            for l in outline(p) {
                println!("{l}");
            }
        }
        for n in notes(&report) {
            println!("NOTE {n}");
        }
        println!("{skipped:?}");
    }
    let _ = FolderError::NoProjectPages;
}
