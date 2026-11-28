//! The bar of WC-14c2, WC-14d1 and WC-14d2: a project WebCraft writes for React, Solid, Vue, Svelte or Astro opens as a site that
//! exports again byte for byte the same. Each site the export tests build is written as a project, opened with `open_folder` and
//! exported again to the same target.

use std::path::{Path, PathBuf};

use webcraft_export::OutFile;
use webcraft_export::targets::{Target, export_target};
use webcraft_import::open_folder;
use webcraft_model::{IslandSyntax, Site, Tag};

#[path = "../../export/tests/common/mod.rs"]
mod export_common;
use export_common::{hostile_site, island_site, slice, themed_site, tsx_site};

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("project-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn read_file(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| e.to_string())
}

/// The crate an askama site belongs to: WebCraft writes the templates, and the Rust is the developer's own, which
/// is what tells a folder of templates from any other.
fn crate_of(dir: &Path, target: Target) {
    if target == Target::Askama {
        std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"site\"\nversion = \"0.0.0\"\n\n[dependencies]\naskama = \"0.14\"\n")
            .expect("writes Cargo.toml");
    }
}

/// The files `site` is exported as for `target`, written to a folder, opened, and exported again.
fn again(site: &Site, target: Target, name: &str) -> (Vec<OutFile>, Vec<OutFile>, Site, webcraft_import::ImportReport) {
    let first = export_target(site, target).expect("exports");
    let dir = scratch(name);
    webcraft_export::write_target_to(site, &dir, target).expect("writes the project");
    crate_of(&dir, target);
    let (back, report, skipped) = open_folder(&dir, read_file).expect("opens as a project");
    assert!(skipped.is_empty(), "{skipped:?}");
    let second = export_target(&back, target).expect("exports again");
    let _ = std::fs::remove_dir_all(&dir);
    (first, second, back, report)
}

fn same(first: &[OutFile], second: &[OutFile], what: &str) {
    let paths = |files: &[OutFile]| files.iter().map(|f| f.path.clone()).collect::<Vec<_>>();
    assert_eq!(paths(first), paths(second), "{what}: the same files");
    for (a, b) in first.iter().zip(second) {
        assert_eq!(a.contents, b.contents, "{what}: {} differs after opening", a.path);
    }
}

/// The islands and page code `target` writes as they are: what a project can hold and open again. (The
/// others are comments in it, which are not code to keep.)
fn only_own(mut site: Site, own: &[IslandSyntax]) -> Site {
    for page in &mut site.pages {
        let mut todo: Vec<&mut webcraft_model::Element> = page.body.iter_mut().collect();
        while let Some(el) = todo.pop() {
            el.children.retain(|k| !matches!(&k.tag, Tag::Island { syntax, .. } if !own.contains(syntax)));
            todo.extend(el.children.iter_mut());
        }
    }
    site
}

const TARGETS: [Target; 9] =
    [Target::React, Target::Solid, Target::Vue, Target::Svelte, Target::Astro, Target::Eleventy, Target::Jekyll, Target::Hugo, Target::Askama];

#[test]
fn the_test_sites_open_and_export_again_the_same() {
    for target in TARGETS {
        for (i, site) in [slice::slice_site(), hostile_site(), themed_site()].into_iter().enumerate() {
            let (first, second, _, report) = again(&site, target, &format!("plain-{}-{i}", target.id()));
            same(&first, &second, &format!("{} site {i}", target.id()));
            assert_eq!(report.items, Vec::new(), "{} site {i}", target.id());
        }
    }
}

#[test]
fn the_islands_site_without_page_code_opens_and_exports_again_the_same() {
    for (target, own) in [
        (Target::React, IslandSyntax::Jsx),
        (Target::Solid, IslandSyntax::SolidJsx),
        (Target::Vue, IslandSyntax::Vue),
        (Target::Svelte, IslandSyntax::Svelte),
        (Target::Astro, IslandSyntax::Astro),
        (Target::Eleventy, IslandSyntax::Nunjucks),
        (Target::Jekyll, IslandSyntax::Liquid),
        (Target::Hugo, IslandSyntax::GoTemplate),
        (Target::Askama, IslandSyntax::Jinja),
    ] {
        let mut site = only_own(island_site(own), &[own]);
        for page in &mut site.pages {
            page.code = None;
        }
        let (first, second, back, report) = again(&site, target, &format!("islands-{}", target.id()));
        same(&first, &second, &format!("{} islands", target.id()));
        // The one island is reported once, and nothing else is.
        assert_eq!(report.items.len(), 1, "{:?}", report.items);
        assert!(back.pages[0].code.is_none());
    }
}

#[test]
fn the_tsx_site_opens_and_exports_again() {
    for (target, tsx) in [(Target::React, IslandSyntax::Tsx), (Target::Solid, IslandSyntax::SolidTsx)] {
        let mut site = tsx_site(tsx);
        // A layer name that is not in the markup (no class) can't come back from the code of a page that holds
        // its markup inline, here the name of the shared header, which is the name of its component file.
        for page in &mut site.pages {
            for el in &mut page.body {
                el.name.clear();
            }
        }
        let (first, second, back, report) = again(&site, target, &format!("tsx-{}", target.id()));
        assert_eq!(report.items.len(), 2, "the two pieces of code: {:?}", report.items);
        same(&first, &second, &format!("{} tsx", target.id()));
        assert!(back.pages[0].code.is_some());
    }
}

/// Opens the project `files` (written to a folder) and exports it again to `target`.
fn reopen(files: &[OutFile], target: Target, name: &str) -> Vec<OutFile> {
    let dir = scratch(name);
    for f in files {
        let path = dir.join(&f.path);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("makes the folders");
        std::fs::write(path, &f.contents).expect("writes the file");
    }
    crate_of(&dir, target);
    let (back, _, skipped) = open_folder(&dir, read_file).expect("opens as a project");
    assert!(skipped.is_empty(), "{skipped:?}");
    let out = export_target(&back, target).expect("exports again");
    let _ = std::fs::remove_dir_all(&dir);
    out
}

#[test]
fn a_page_whose_code_holds_markup_of_its_own_settles_after_one_round_and_keeps_its_code() {
    // Code beside the marker (here a button with a handler) comes back as an island among the markup, which
    // the exporter then writes where it was: the page file is what it was, and from then on nothing changes.
    for (target, own, ext) in [
        (Target::React, IslandSyntax::Jsx, "jsx"),
        (Target::Solid, IslandSyntax::SolidJsx, "jsx"),
        (Target::Vue, IslandSyntax::Vue, "vue"),
        (Target::Svelte, IslandSyntax::Svelte, "svelte"),
        (Target::Astro, IslandSyntax::Astro, "astro"),
        (Target::Eleventy, IslandSyntax::Nunjucks, ""),
        (Target::Jekyll, IslandSyntax::Liquid, ""),
        (Target::Hugo, IslandSyntax::GoTemplate, ""),
        (Target::Askama, IslandSyntax::Jinja, ""),
    ] {
        let site = only_own(island_site(own), &[own]);
        let first = export_target(&site, target).expect("exports");
        let once = reopen(&first, target, &format!("settle-1-{}", target.id()));
        let twice = reopen(&once, target, &format!("settle-2-{}", target.id()));
        same(&once, &twice, &format!("{} again", target.id()));
        let page = if ext.is_empty() { "index.html".to_owned() } else { format!("src/pages/Index.{ext}") };
        let (a, b) = (first.iter().find(|f| f.path == page), once.iter().find(|f| f.path == page));
        assert_eq!(a.map(|f| &f.contents), b.map(|f| &f.contents), "{} page file", target.id());
    }
}
