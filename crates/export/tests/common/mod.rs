//! What the target tests share: the sites they build, and the helpers that run real tools.
#![allow(dead_code)]

use std::path::{Path, PathBuf};

use webcraft_export::OutFile;
use webcraft_export::targets::Target;
use webcraft_model::{Alt, Element, Href, Page, Site, Tag};

#[path = "../../../ui/tests/common/slice.rs"]
pub mod slice;

pub fn paths(files: &[OutFile]) -> Vec<&str> {
    files.iter().map(|f| f.path.as_str()).collect()
}

pub fn page(slug: &str, title: &str, body: Vec<Element>) -> Page {
    Page { slug: slug.into(), title: title.into(), body }
}

pub fn banner(tag: Tag, name: &str, text: &str) -> Element {
    Element::new(tag, name).with_children(vec![Element::new(Tag::P, "").with_text(text)])
}

pub fn site(pages: Vec<Page>) -> Site {
    Site { pages, ..slice::slice_site() }
}

pub fn hostile_site() -> Site {
    let nasty = "{{ a }} {% b %} {# c #} { } & < > \"";
    let body = |text: &str| {
        vec![
            banner(Tag::Header, "Top", nasty),
            Element::new(Tag::Main, "").with_children(vec![
                Element::new(Tag::P, "").with_text(nasty),
                Element::new(Tag::A { href: Href::Url("https://example.com/?a={{b}}&c={%d%}#{#e#}{f}".into()) }, "").with_text(text),
                Element::new(Tag::Img { src: "{{x}}.png".into(), alt: Alt::Text(nasty.into()) }, ""),
            ]),
            banner(Tag::Footer, "", nasty),
        ]
    };
    site(vec![page("index", nasty, body("one {{")), page("two", "Two", body("two {%"))])
}

/// Whether `tool` runs. A test that needs it says so and passes when it doesn't. `--version` or, as
/// Hugo has it (it has no `--version` flag), `version`.
pub fn have(tool: &str) -> bool {
    ["--version", "version"].iter().any(|arg| {
        std::process::Command::new(tool)
            .arg(arg)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    })
}

pub fn wanted() -> bool {
    std::env::var_os("WEBCRAFT_BUILD_TARGETS").is_some()
}

pub fn run(dir: &Path, program: &str, args: &[&str]) {
    let status = std::process::Command::new(program).args(args).current_dir(dir).status().unwrap_or_else(|e| panic!("{program}: {e}"));
    assert!(status.success(), "{program} {args:?} failed in {}", dir.display());
}

/// Whitespace between tags dropped, runs of it folded, the references the escapes write decoded, and
/// the doctype in one case: what two builds of one page may differ in without showing differently.
pub fn normalise(html: &str) -> String {
    // `&#34;` is how Hugo writes `"`; it is the same character as `&quot;`.
    let decoded = html.replace("&#123;", "{").replace("&#125;", "}").replace("&#34;", "&quot;");
    let folded = decoded.split_whitespace().collect::<Vec<_>>().join(" ");
    folded.replace("> <", "><").replace("> ", ">").replace(" <", "<").replace("<!DOCTYPE", "<!doctype")
}

pub fn build_sites() -> [Site; 2] {
    [slice::slice_site(), hostile_site()]
}

pub fn golden_dir(target: Target) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden").join(target.id())
}

/// Every file under `dir`, by path relative to it with `/`.
pub fn files_under(dir: &Path) -> Vec<String> {
    fn walk(dir: &Path, prefix: &str, found: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = if prefix.is_empty() { name } else { format!("{prefix}/{name}") };
            if entry.path().is_dir() {
                walk(&entry.path(), &path, found);
            } else {
                found.push(path);
            }
        }
    }
    let mut found = Vec::new();
    walk(dir, "", &mut found);
    found.sort();
    found
}
