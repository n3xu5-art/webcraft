use std::path::{Path, PathBuf};
use webcraft_import::open_folder;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/projects").join(name)
}
fn read_file(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| e.to_string())
}
fn dump_el(e: &webcraft_model::Element, depth: usize, out: &mut String) {
    out.push_str(&format!("{}{:?} {:?} text={:?}\n", "  ".repeat(depth), e.tag, e.name, e.text));
    for k in &e.children { dump_el(k, depth+1, out); }
}
#[test]
fn dump() {
    for name in ["next-app", "preact-app", "solid-app"] {
        let (site, report, skipped) = open_folder(&fixture(name), read_file).expect("opens");
        let mut s = String::new();
        for p in &site.pages { s.push_str(&format!("PAGE {} title={:?} code={:?}\n", p.slug, p.title, p.code)); for e in &p.body { dump_el(e, 1, &mut s); } }
        println!("=== {name} {} lang={}\n{s}\n{:#?}\n{skipped:?}", site.name, site.lang, report.items.iter().map(|i| format!("{}: {} -- {}", i.page, i.what, i.why)).collect::<Vec<_>>());
    }
}
