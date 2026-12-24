//! The local files a site's pages name (`local_refs`) and the Problem for one that can't be published (`check_files`).

use webcraft_export::{FileFault, Problem, check_files, local_file, local_refs};
use webcraft_model::{Alt, Element, Font, FontFile, Generic, Href, Page, Site, Tag, Theme, VideoHost, VideoLoad};

fn img(src: &str) -> Element {
    Element::new(Tag::Img { src: src.to_owned(), alt: Alt::Text("a picture".into()) }, "Picture")
}

fn link(url: &str) -> Element {
    Element::new(Tag::A { href: Href::Url(url.to_owned()) }, "Link").with_text("Menu")
}

fn site(body: Vec<Element>) -> Site {
    Site {
        style_island: None,
        backend: Default::default(),
        profile: Default::default(),
        canary_days: webcraft_model::DEFAULT_CANARY_DAYS,
        island_scripts: Default::default(),
        time_zone: None,
        sitemap: true,
        version_address: None,
        mirrors: Vec::new(),
        mirror: None,
        name: "Chair Co.".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Home".into(),
            body,
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        }],
        breakpoints: vec![],
        tokens: vec![],
        fonts: vec![],
        theme: Theme::default(),
        handover: false,
        designer: None,
        handover_note: None,
        host: None,
    }
}

fn files(site: &Site) -> Vec<String> {
    local_refs(site).into_iter().map(|r| r.file).collect()
}

#[test]
fn a_local_picture_is_listed_and_remote_addresses_never_are() {
    let s = site(vec![
        img("images/hero.png"),
        img("https://cdn.example.com/x.png"),
        img("//cdn.example.com/y.png"),
        img("data:image/png;base64,AAAA"),
        img(""),
        img("images/hero.png?v=2#top"),
        link("mailto:a@example.com"),
        link("tel:+15551234"),
        link("https://example.com/menu.pdf"),
        link("#top"),
        link("about.html"),
        link("contact"),
        link("files/menu.pdf"),
    ]);
    assert_eq!(files(&s), vec!["files/menu.pdf".to_owned(), "images/hero.png".to_owned()]);
}

#[test]
fn a_reference_is_read_as_a_path_in_the_folder() {
    assert_eq!(local_file("./images/a b.png"), Some("images/a b.png".to_owned()));
    assert_eq!(local_file("images/a%20b.png"), Some("images/a b.png".to_owned()));
    assert_eq!(local_file("/images/a.png"), Some("images/a.png".to_owned()));
    assert_eq!(local_file("../up.png"), Some("../up.png".to_owned()), "left for the reader of the folder to refuse");
    assert_eq!(local_file("javascript:alert(1)"), None);
    assert_eq!(local_file("images/"), None);
    assert_eq!(local_file("   "), None);
}

#[test]
fn a_poster_and_the_font_files_are_listed_too() {
    let mut video = Element::new(
        Tag::Video {
            host: VideoHost::YouTube,
            id: "dQw4w9WgXcQ".into(),
            title: "A film".into(),
            poster: Some("images/poster.jpg".into()),
            load: VideoLoad::PosterFirst,
        },
        "Film",
    );
    video.children.clear();
    let mut s = site(vec![video]);
    s.fonts.push(Font {
        id: "body".into(),
        name: "Body".into(),
        families: vec!["Barlow".into()],
        generic: Generic::SansSerif,
        files: vec![FontFile { family: "Barlow".into(), src: "fonts/Barlow-400.woff2".into(), weight: 400, italic: false }],
    });
    assert_eq!(files(&s), vec!["fonts/Barlow-400.woff2".to_owned(), "images/poster.jpg".to_owned()]);
}

#[test]
fn a_picture_deep_in_the_page_names_its_element() {
    let inner = Element::new(Tag::Section, "Inner");
    let mut inner = inner;
    inner.children.push(img("images/a.png"));
    let mut outer = Element::new(Tag::Div, "Outer");
    outer.children.push(img("images/b.png"));
    outer.children.push(inner);
    let found = local_refs(&site(vec![outer]));
    let a = found.iter().find(|r| r.file == "images/a.png").expect("a");
    assert_eq!((a.page.as_str(), a.path.as_slice()), ("index", [0usize, 1, 0].as_slice()));
}

#[test]
fn a_missing_picture_is_a_problem_naming_its_page_and_element() {
    let s = site(vec![Element::new(Tag::Main, "Main"), img("images/gone.png")]);
    let (read, problems) = check_files(&s, &[], |_| Err::<Vec<u8>, _>(FileFault::Missing));
    assert!(read.is_empty());
    assert_eq!(
        problems,
        vec![Problem::FileUnusable { page: "index".into(), path: vec![1], file: "images/gone.png".into(), fault: FileFault::Missing }]
    );
    assert_eq!(
        problems[0].to_string(),
        "page \"index\" refers to the file images/gone.png, which isn't in the site's folder; add it there, or change the reference"
    );
}

#[test]
fn a_path_out_of_the_folder_is_refused_before_anything_reads_it() {
    let s = site(vec![img("../secret.png"), img("images/..\\x.png"), img("images/ok.png")]);
    let mut asked = Vec::new();
    let (read, problems) = check_files(&s, &[], |rel| {
        asked.push(rel.to_owned());
        Ok::<_, FileFault>(vec![1u8, 2, 3])
    });
    assert_eq!(asked, vec!["images/ok.png".to_owned()], "only the plain path reached the reader");
    assert_eq!(read, vec![("images/ok.png".to_owned(), vec![1u8, 2, 3])]);
    assert_eq!(problems.len(), 2);
    assert!(problems.iter().all(|p| matches!(p, Problem::FileUnusable { fault: FileFault::Outside, .. })), "{problems:?}");
}

#[test]
fn what_export_writes_itself_is_not_read_and_a_remote_picture_is_not_fetched() {
    let s = site(vec![link("style.css"), img("https://example.com/a.png")]);
    let mut asked = 0;
    let (read, problems) = check_files(&s, &["style.css".to_owned()], |_| {
        asked += 1;
        Ok::<_, FileFault>(Vec::<u8>::new())
    });
    assert_eq!((asked, read.len(), problems.len()), (0, 0, 0));
}

#[test]
fn too_many_files_are_a_problem_not_a_pile() {
    let body: Vec<Element> = (0..webcraft_export::MAX_ASSET_FILES + 2).map(|n| img(&format!("images/{n}.png"))).collect();
    let (read, problems) = check_files(&site(body), &[], |_| Ok::<_, FileFault>(vec![0u8]));
    assert_eq!(read.len(), webcraft_export::MAX_ASSET_FILES);
    assert_eq!(problems.len(), 2);
}

#[test]
fn the_reserved_files_serve_answers_are_not_missing_files() {
    let s = site(vec![link("/canary.txt"), link("mirrors.txt"), link("files/menu.pdf")]);
    assert_eq!(local_refs(&s).iter().map(|r| r.file.as_str()).collect::<Vec<_>>(), vec!["files/menu.pdf"]);
    let (read, problems) = check_files(&s, &[], |_| Err::<Vec<u8>, _>(FileFault::Missing));
    assert!(read.is_empty());
    assert_eq!(problems.len(), 1, "only the menu is missing: {problems:?}");
}
