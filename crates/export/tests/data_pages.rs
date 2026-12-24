//! WC-28a: a page that shows data, in a static export and in the check. The export writes the page with its holes empty and a repeat's
//! children once, says so in its report, and the check reports the page once; only `webcraft-cli serve` fills it. To update the golden
//! folders after a deliberate change, run `WEBCRAFT_BLESS=1 cargo test -p webcraft-export --test data_pages` and read the diff.

use std::path::PathBuf;

use webcraft_export::targets::{Target, export_report, export_target};
use webcraft_export::{Problem, Styles, check, export};
use webcraft_model::file::from_json;
use webcraft_model::{Alt, Element, Href, Site, Tag};

fn blog() -> Site {
    from_json(include_str!("../../../docs/examples/wc28a/blog.webcraft")).expect("the example opens")
}

fn golden_dir(target: Target) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/data-pages").join(target.id())
}

#[test]
fn html_and_a_framework_target_match_their_golden_folders() {
    let bless = std::env::var_os("WEBCRAFT_BLESS").is_some();
    for target in [Target::Html, Target::Vue] {
        let dir = golden_dir(target);
        let files = export_target(&blog(), target).expect("exports");
        if bless {
            let _ = std::fs::remove_dir_all(&dir);
            for f in &files {
                let path = dir.join(&f.path);
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent).expect("makes the folder");
                }
                std::fs::write(&path, &f.contents).expect("writes");
            }
            continue;
        }
        for f in &files {
            let want =
                std::fs::read_to_string(dir.join(&f.path)).unwrap_or_else(|e| panic!("{}/{}: {e}; bless with WEBCRAFT_BLESS=1", target.id(), f.path));
            assert_eq!(f.contents, want, "{}/{} differs from its golden file", target.id(), f.path);
        }
    }
}

#[test]
fn holes_are_nothing_and_a_repeat_is_its_container_with_its_children_once() {
    let out = export(&blog()).expect("exports");
    let html = |name: &str| out.iter().find(|p| p.path == name).unwrap_or_else(|| panic!("{name}")).contents.clone();
    let index = html("index.html");
    // The repeat is one container, its row drawn once, the heading empty, the link without an address.
    assert_eq!(index.matches("<article").count(), 1, "{index}");
    assert!(index.contains("<a") && !index.contains("href=\"\""), "{index}");
    assert!(index.contains("Read the post"), "{index}");
    assert!(!index.contains("hole"), "{index}");
    // The text before a hole stays, the hole is nothing.
    assert!(html("thanks.html").contains("Your order code is"), "{}", html("thanks.html"));
    // An item page is written as a page, and the inbox as any private page.
    assert!(out.iter().any(|p| p.path == "post.html"));
}

#[test]
fn a_picture_whose_source_is_a_hole_is_left_out_and_names_no_file() {
    let mut site = blog();
    let img = Element::new(Tag::Img { src: "hole:path".into(), alt: Alt::Text("Cover".into()) }, "Cover");
    site.pages[1].body[0].children.push(img);
    let out = export(&site).expect("exports");
    let post = &out.iter().find(|p| p.path == "post.html").expect("the page").contents;
    assert!(!post.contains("<img") && !post.contains("hole:"), "{post}");
    assert!(webcraft_export::local_refs(&site).iter().all(|r| !r.file.contains("hole")), "a hole is no file");
}

#[test]
fn the_check_reports_each_data_page_once_and_no_other() {
    let site = blog();
    let found: Vec<String> = check(&site).into_iter().filter_map(|p| if let Problem::DataPage { page } = p { Some(page) } else { None }).collect();
    assert_eq!(found, ["index", "post", "inbox", "thanks"]);
    let why = check(&site).into_iter().find(|p| matches!(p, Problem::DataPage { .. })).expect("one").to_string();
    assert!(why.contains("page \"index\"") && why.contains("only webcraft-cli serve fills"), "{why}");
    // A page with a hole twice and a repeat is still one problem; a plain page has none.
    let mut plain = blog();
    plain.pages.retain(|p| p.slug == "index");
    plain.pages[0].body = vec![Element::new(Tag::Main, "Content").with_children(vec![Element::new(Tag::Heading(1), "").with_text("Home")])];
    assert!(!check(&plain).iter().any(|p| matches!(p, Problem::DataPage { .. })));
    let _ = Href::Hole(String::new());
}

#[test]
fn every_static_target_writes_the_pages_and_lists_them_in_its_report() {
    for target in Target::ALL {
        let (files, report) = export_report(&blog(), target, Styles::Plain).unwrap_or_else(|e| panic!("{target:?}: {e}"));
        assert!(!files.is_empty());
        let pages: Vec<&str> = report.data_pages.iter().map(|p| p.page.as_str()).collect();
        assert_eq!(pages, ["index", "post", "inbox", "thanks"], "{target:?}");
        assert!(report.data_pages[0].to_string().contains("only webcraft-cli serve fills this page"));
    }
    // A site with no data page has none listed.
    let plain = from_json(include_str!("../../../docs/examples/wc24a/members.webcraft")).expect("opens");
    let (_, report) = export_report(&plain, Target::Html, Styles::Plain).expect("exports");
    assert!(report.data_pages.is_empty());
}

#[test]
fn the_container_export_and_the_openapi_do_not_change_for_data_pages() {
    let site = blog();
    let files = webcraft_export::backend::files(&site);
    assert!(files.iter().any(|f| f.path.ends_with("openapi.json") || f.path.contains("openapi")), "the openapi is still written");
    let api = files.iter().find(|f| f.path.contains("openapi")).expect("openapi").contents.clone();
    // The thanks page is an ordinary 200 text/html answer, as any page answer was.
    assert!(api.contains("The page thanks."), "{api}");
}

/// A list inside a month grid's day has no room for the indent that lists have elsewhere: at 320 pixels it left a name one letter a line. Both
/// rules set it, so the grid's must be as strong as the other and come after it.
#[test]
fn a_month_grids_names_have_the_whole_day_to_stand_in() {
    let site = webcraft_model::file::from_json(include_str!("../../../samples/venue/venue.webcraft")).expect("opens");
    let files = export(&site).expect("exports");
    let css = &files.iter().find(|f| f.path == "style.css").expect("a stylesheet").contents;
    let indent = css.find("\nul, ol {\n  padding-left:").expect("the indent of every list");
    // Only what is outside `:where` counts: here the `ul`, as in the rule for every list.
    let grid = css.find("\n:where([data-month-grid] td) ul {\n").expect("the grid's own rule");
    assert!(indent < grid && css[grid..].split('}').next().is_some_and(|rule| rule.contains("padding-inline-start: 0;")), "{css}");
}
