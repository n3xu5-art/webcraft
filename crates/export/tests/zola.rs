//! The Zola target (issue 14): its golden folder for the test site, the files it writes, the addresses it rewrites
//! (Zola's pages are folders: `about/`, not `about.html`), how delimiters in the designer's text are made inert, and a
//! build with Zola itself where it is installed (ignored unless `WEBCRAFT_BUILD_TARGETS=1`).
//!
//! To update the golden folder after a deliberate change, run `WEBCRAFT_BLESS=1 cargo test -p webcraft-export
//! --test zola` and read every file before committing.

use std::collections::BTreeSet;
use std::path::PathBuf;

use webcraft_export::targets::zola::{address, rebased_markup};
use webcraft_export::targets::{Target, export_target};
use webcraft_export::{OutFile, export, write_target_to};
use webcraft_model::{Element, Tag};

mod common;
use common::{build_sites, files_under, golden_dir, have, hostile_site, normalise, page, paths, run, site, slice, wanted};

fn contents<'a>(files: &'a [OutFile], path: &str) -> &'a str {
    files.iter().find(|f| f.path == path).map_or_else(|| panic!("no file {path} in {:?}", paths(files)), |f| f.contents.as_str())
}

fn pages(files: &[&str]) -> BTreeSet<String> {
    files.iter().map(|f| (*f).to_owned()).collect()
}

#[test]
fn the_test_site_matches_its_golden_folder() {
    let dir = golden_dir(Target::Zola);
    if std::env::var_os("WEBCRAFT_BLESS").is_some() {
        let _ = std::fs::remove_dir_all(&dir);
        write_target_to(&slice::slice_site(), &dir, Target::Zola).expect("writes the golden files");
        return;
    }
    let files = export_target(&slice::slice_site(), Target::Zola).expect("exports");
    for f in &files {
        let want = std::fs::read_to_string(dir.join(&f.path)).unwrap_or_else(|e| panic!("zola/{}: {e}", f.path));
        assert_eq!(f.contents, want, "zola/{} differs from its golden file", f.path);
    }
    let mut written: Vec<String> = files.iter().map(|f| f.path.clone()).collect();
    written.sort();
    assert_eq!(written, files_under(&dir), "zola writes the files its golden folder holds");
}

#[test]
fn it_writes_a_config_a_base_parts_a_template_and_a_content_file_per_page_and_the_stylesheet() {
    let files = export_target(&slice::slice_site(), Target::Zola).expect("exports");
    let mut got = paths(&files);
    got.sort_unstable();
    assert_eq!(
        got,
        [
            "config.toml",
            "content/_index.md",
            "content/about.md",
            "static/style.css",
            "templates/base.html",
            "templates/index.html",
            "templates/pages/about.html",
            "templates/parts/site-header.html",
        ]
    );
    let base = contents(&files, "templates/base.html");
    assert!(base.contains("<title>{% block title %}{% endblock title %}</title>"), "{base}");
    assert!(base.contains("href=\"/style.css\""), "{base}");
    assert_eq!(base.matches("{% include \"parts/site-header.html\" %}").count(), 1, "{base}");
    assert!(base.contains("{% block content %}{% endblock content %}"), "{base}");
    let about = contents(&files, "templates/pages/about.html");
    assert!(about.starts_with("{% extends \"base.html\" %}\n{% block title %}About{% endblock title %}\n{% block content %}\n"), "{about}");
    assert!(about.ends_with("{% endblock content %}\n"), "{about}");
    assert!(!about.contains("<header"), "the shared header is in the base, not the page:\n{about}");
    assert_eq!(contents(&files, "content/about.md"), "+++\ntitle = \"About\"\ntemplate = \"pages/about.html\"\n+++\n");
    assert_eq!(contents(&files, "content/_index.md"), "+++\ntitle = \"Home\"\n+++\n");
    let config = contents(&files, "config.toml");
    assert!(config.starts_with("base_url = \"/\"\n"), "{config}");
    assert!(config.contains("compile_sass = false") && config.contains("build_search_index = false"), "{config}");
}

#[test]
fn links_between_pages_are_folders_and_other_files_start_from_the_root() {
    let files = export_target(&slice::slice_site(), Target::Zola).expect("exports");
    let header = contents(&files, "templates/parts/site-header.html");
    assert!(header.contains("href=\"/\"") && header.contains("href=\"/about/\""), "{header}");
    assert!(!header.contains(".html\""), "{header}");
    assert!(contents(&files, "templates/pages/about.html").contains("src=\"/rule.png\""));
    assert!(contents(&files, "templates/index.html").contains("src=\"/hero.png\""));
}

#[test]
fn an_address_is_rewritten_only_when_it_is_relative_to_the_site() {
    let site = pages(&["index.html", "about.html", "blog.html"]);
    for (from, to) in [
        ("index.html", "/"),
        ("about.html", "/about/"),
        ("./about.html", "/about/"),
        ("about.html#team", "/about/#team"),
        ("blog.html?page=2", "/blog/?page=2"),
        ("index.html#top", "/#top"),
        ("rule.png", "/rule.png"),
        ("images/a b.png", "/images/a b.png"),
        ("other.html", "/other.html"),
        ("", ""),
        ("#top", "#top"),
        ("/about/", "/about/"),
        ("//cdn.example.com/x.js", "//cdn.example.com/x.js"),
        ("https://example.com/about.html", "https://example.com/about.html"),
        ("mailto:a@example.com", "mailto:a@example.com"),
        ("tel:+15551234", "tel:+15551234"),
        ("data:image/png;base64,AAAA", "data:image/png;base64,AAAA"),
    ] {
        assert_eq!(address(from, &site), to, "{from}");
    }
}

#[test]
fn markup_has_each_address_attribute_rewritten_and_nothing_else() {
    let site = pages(&["index.html", "about.html"]);
    let markup = "<a href=\"about.html\" title=\"about.html\">x</a>\n<img src=\"a.png\" srcset=\"a.png 1x, b.png 2x\" alt=\"\">\n<form action=\"index.html\"></form>\n<video\tposter=\"p.jpg\"></video>\n<p data-src=\"a.png\">a.png</p>\n";
    assert_eq!(
        rebased_markup(markup, &site),
        "<a href=\"/about/\" title=\"about.html\">x</a>\n<img src=\"/a.png\" srcset=\"/a.png 1x, /b.png 2x\" alt=\"\">\n<form action=\"/\"></form>\n<video\tposter=\"/p.jpg\"></video>\n<p data-src=\"a.png\">a.png</p>\n"
    );
}

#[test]
fn the_designers_text_reaches_tera_as_inert_text() {
    let files = export_target(&hostile_site(), Target::Zola).expect("exports");
    let mut checked = 0;
    for f in files.iter().filter(|f| f.path.starts_with("templates/")) {
        // The template's own tags are the only delimiters: everything else in it is the designer's, made inert.
        let mut rest = f.contents.clone();
        for tag in ["{% extends \"base.html\" %}", "{% block title %}", "{% endblock title %}", "{% block content %}", "{% endblock content %}"] {
            rest = rest.replace(tag, "");
        }
        let rest = rest.lines().filter(|l| !(l.starts_with("{% include \"parts/") && l.ends_with(".html\" %}"))).collect::<Vec<_>>().join("\n");
        assert!(!rest.contains('{') && !rest.contains('}'), "{}: an unescaped brace:\n{rest}", f.path);
        checked += 1;
    }
    assert!(checked >= 4, "the base, the parts and the pages were checked");
}

#[test]
fn a_site_without_an_index_page_still_gets_zolas_home_page_with_the_shared_parts() {
    let s = site(vec![
        page("start", "Start", vec![Element::new(Tag::Header, "Top").with_text("t"), Element::new(Tag::Main, "").with_text("a")]),
        page("more", "More", vec![Element::new(Tag::Header, "Top").with_text("t"), Element::new(Tag::Main, "").with_text("b")]),
    ]);
    let files = export_target(&s, Target::Zola).expect("exports");
    let home = contents(&files, "templates/index.html");
    assert!(home.starts_with("{% extends \"base.html\" %}"), "{home}");
    assert!(home.contains("{% block content %}\n{% endblock content %}"), "nothing between the parts:\n{home}");
    assert!(contents(&files, "content/_index.md").starts_with("+++\ntitle = "));
    assert!(paths(&files).contains(&"templates/pages/start.html") && paths(&files).contains(&"content/start.md"));
}

#[test]
fn a_page_called_base_or_index_keeps_its_own_template() {
    let s = site(vec![
        page("index", "Home", vec![Element::new(Tag::Main, "").with_text("a")]),
        page("base", "Base", vec![Element::new(Tag::Main, "").with_text("b")]),
    ]);
    let files = export_target(&s, Target::Zola).expect("exports");
    assert!(contents(&files, "templates/base.html").contains("{% block content %}{% endblock content %}"));
    assert!(contents(&files, "templates/pages/base.html").starts_with("{% extends \"base.html\" %}"));
    assert_eq!(contents(&files, "content/base.md"), "+++\ntitle = \"Base\"\ntemplate = \"pages/base.html\"\n+++\n");
}

// ---- a build with Zola (ignored: Zola can't be installed in the cloud session) ----

#[test]
#[ignore = "builds with Zola, which must be on the PATH; set WEBCRAFT_BUILD_TARGETS=1"]
fn zola_builds_the_plain_pages_at_their_folders() {
    if !wanted() || !have("zola") {
        eprintln!("skipped: WEBCRAFT_BUILD_TARGETS and `zola` on the PATH are needed");
        return;
    }
    for (n, site) in build_sites().into_iter().enumerate() {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("targets-build-zola-{}-{n}", std::process::id()));
        write_target_to(&site, &dir, Target::Zola).expect("writes the project");
        run(&dir, "zola", &["build"]);
        let built = dir.join("public");
        let plain = export(&site).expect("exports");
        let html: Vec<&OutFile> = plain.iter().filter(|f| f.path.ends_with(".html")).collect();
        let files: BTreeSet<String> = html.iter().map(|f| f.path.clone()).collect();
        for f in html {
            let at = match f.path.strip_suffix(".html") {
                Some("index") => "index.html".to_owned(),
                Some(slug) => format!("{slug}/index.html"),
                None => unreachable!(),
            };
            let got = std::fs::read_to_string(built.join(&at)).unwrap_or_else(|e| panic!("zola did not build {at}: {e}"));
            let want = rebased_markup(&f.contents, &files);
            assert_eq!(normalise(&got), normalise(&want), "zola: {at} differs from the plain export at Zola's addresses");
        }
        assert!(built.join("style.css").is_file(), "zola did not copy style.css");
    }
}
