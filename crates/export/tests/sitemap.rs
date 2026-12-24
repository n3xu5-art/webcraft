//! #203e: `sitemap.xml` (`docs/design.md` §37.4). It lists every page anyone may see at the version's own public address, and
//! `webcraft-cli check` reads it back as it reads a live site's.

use webcraft_export::targets::{Target, export_report};
use webcraft_export::{OutFile, ReviewOptions, Styles, export, export_version_with_map, review};
use webcraft_model::file::from_json;
use webcraft_model::{HostRef, Mirror, Profile, Site, mirrors_ok};

const BLOG: &str = include_str!("../../../docs/examples/wc28a/blog.webcraft");

/// The blog (a home page, an item page, a page for editors and a thanks page), published to a folder whose public address is known, with
/// a mirror at its own onion address and a second mirror with none.
fn blog() -> Site {
    let mut site = from_json(BLOG).expect("opens");
    site.host = Some(HostRef::Folder {
        id: "live".into(),
        path: "/srv/blog".into(),
        gate: false,
        live_at_top: false,
        public: Some("https://blog.example.org/".into()),
    });
    site.mirrors = vec![
        Mirror { id: "onion".into(), name: None, profile: Profile::None, sign_in: None, address: Some("http://blogexample.onion".into()) },
        Mirror { id: "plain".into(), name: None, profile: Profile::None, sign_in: None, address: None },
    ];
    mirrors_ok(&site).expect("mirrors are fine");
    site
}

fn sitemap(files: &[OutFile]) -> Option<&OutFile> {
    files.iter().find(|f| f.path.rsplit('/').next() == Some("sitemap.xml"))
}

/// What check reads from the file.
fn locs(file: &OutFile) -> Vec<String> {
    let read = webcraft_check::read_sitemap(file.contents.as_bytes()).expect("check reads it");
    assert!(!read.index, "a list of pages, not an index");
    read.locs
}

#[test]
fn the_main_version_lists_every_page_anyone_may_see_at_the_hosts_address() {
    let files = export(&blog().published()).expect("exports");
    let file = sitemap(&files).expect("a sitemap");
    assert_eq!(file.path, "sitemap.xml");
    assert!(file.contents.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n"), "{}", file.contents);
    assert!(file.contents.contains("<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">"), "{}", file.contents);
    // The item page and the editors' page are left out.
    assert_eq!(locs(file), ["https://blog.example.org/", "https://blog.example.org/thanks.html"]);
    // Every page it lists is one export wrote.
    for loc in locs(file) {
        let path = loc.trim_start_matches("https://blog.example.org/");
        let path = if path.is_empty() { "index.html" } else { path };
        assert!(files.iter().any(|f| f.path == path), "{path} was written");
    }
}

#[test]
fn a_mirror_lists_its_pages_at_its_own_address_and_never_at_the_main_one() {
    let site = blog();
    let (files, _) = export_version_with_map(&site, "onion").expect("exports");
    assert_eq!(locs(sitemap(&files).expect("a sitemap")), ["http://blogexample.onion/", "http://blogexample.onion/thanks.html"]);
    let (files, _) = export_version_with_map(&site, "plain").expect("exports");
    assert!(sitemap(&files).is_none(), "a mirror with no address writes none");
}

#[test]
fn no_address_no_setting_or_a_draft_writes_none() {
    let mut site = blog();
    site.sitemap = false;
    assert!(sitemap(&export(&site.published()).expect("exports")).is_none(), "turned off");
    let mut site = blog();
    site.host = None;
    assert!(sitemap(&export(&site.published()).expect("exports")).is_none(), "no address");
    let files = review(&blog().published(), &ReviewOptions::default()).expect("a draft");
    assert!(sitemap(&files).is_none(), "a review draft is not the live site");
}

#[test]
fn every_target_writes_it_where_the_site_is_served_from_its_top() {
    let site = blog().published().into_owned();
    for target in Target::ALL {
        let (files, _) = export_report(&site, target, Styles::Plain).expect("exports");
        let file = sitemap(&files).unwrap_or_else(|| panic!("{}: a sitemap", target.id()));
        let thanks = if target == Target::Zola { "https://blog.example.org/thanks/" } else { "https://blog.example.org/thanks.html" };
        assert_eq!(locs(file), ["https://blog.example.org/", thanks], "{}", target.id());
    }
}
