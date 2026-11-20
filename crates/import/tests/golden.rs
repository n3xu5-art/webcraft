//! The golden pages and stylesheet, read back by `webcraft-import`: the slice site, with nothing
//! left out of the report.

use std::path::PathBuf;

use webcraft_import::import;

#[path = "common/same.rs"]
mod same;
#[path = "../../ui/tests/common/slice.rs"]
mod slice;

#[test]
fn the_golden_files_import_to_the_slice_site_with_an_empty_report() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../export/tests/golden");
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).expect("golden file");
    let pages = vec![("about.html".to_owned(), read("about.html")), ("index.html".to_owned(), read("index.html"))];
    let (site, report) = import(&pages, &read("style.css"));
    assert_eq!(report.items, Vec::new());
    assert_eq!(same::normalised(&site), same::normalised(&slice::slice_site()));
    assert_eq!(site.name, "Home");
    assert_eq!(site.pages.iter().map(|p| p.slug.as_str()).collect::<Vec<_>>(), ["index", "about"]);
}
