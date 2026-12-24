//! A video reads back from what export writes (WC-17c): both forms, with sizes, a hostile title, and nothing else is a
//! video: an `iframe` WebCraft didn't write is reported and not kept.

mod common;

use common::same::normalised;
use webcraft_export::export;
use webcraft_import::import;
use webcraft_model::{Element, Length, Page, Site, Tag, Theme, VideoHost, VideoLoad};

const ID: &str = "YbJOTdZBX1g";

fn video(load: VideoLoad, title: &str, poster: Option<&str>) -> Element {
    Element::new(
        Tag::Video { host: VideoHost::YouTube, id: ID.to_owned(), title: title.to_owned(), poster: poster.map(str::to_owned), load },
        "Video",
    )
}

fn site_with(videos: Vec<Element>) -> Site {
    let mut body = vec![Element::new(Tag::Main, "Main").with_children(vec![Element::new(Tag::Heading(1), "Title").with_text("Videos")])];
    if let Some(main) = body.first_mut() {
        main.children.extend(videos);
    }
    Site {
        style_island: None,
        name: "Videos".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Videos".into(),
            body,
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        }],
        breakpoints: Vec::new(),
        tokens: Vec::new(),
        fonts: Vec::new(),
        theme: Theme::default(),
        handover: false,
        designer: None,
        handover_note: None,
        backend: Default::default(),
        profile: Default::default(),
        canary_days: webcraft_model::DEFAULT_CANARY_DAYS,
        island_scripts: Default::default(),
        time_zone: None,
        sitemap: true,
        version_address: None,
        mirrors: Vec::new(),
        mirror: None,
        host: None,
    }
}

fn files(site: &Site) -> (Vec<(String, String)>, String) {
    let out = export(site).expect("exports");
    let css = out.iter().find(|f| f.path == webcraft_export::STYLESHEET).map(|f| f.contents.clone()).unwrap_or_default();
    (out.into_iter().filter(|f| f.path.ends_with(".html")).map(|f| (f.path, f.contents)).collect(), css)
}

#[test]
fn both_forms_read_back_as_the_same_site() {
    let nasty = "Tom & \"Jerry\" <b>{{ x }}</b> {% y %}";
    let mut sized = video(VideoLoad::Player, nasty, None);
    sized.width = Length::Max(640.0);
    let site = site_with(vec![
        sized,
        video(VideoLoad::PosterFirst, nasty, Some("images/poster.jpg")),
        video(VideoLoad::PosterFirst, "No poster", None),
        video(VideoLoad::Player, "Plain", None),
    ]);
    let (pages, css) = files(&site);
    let (back, report) = import(&pages, &css);
    assert_eq!(report.items, Vec::new(), "nothing is left out");
    assert_eq!(normalised(&back), normalised(&site));
}

#[test]
fn an_iframe_webcraft_did_not_write_is_not_a_video() {
    let site = site_with(vec![video(VideoLoad::Player, "Plain", None)]);
    let (pages, css) = files(&site);
    for change in [
        ("youtube-nocookie.com/embed/YbJOTdZBX1g", "youtube.com/embed/YbJOTdZBX1g"),
        ("loading=\"lazy\"", "loading=\"eager\""),
        ("<iframe", "<iframe sandbox=\"\""),
    ] {
        let altered: Vec<(String, String)> = pages.iter().map(|(p, t)| (p.clone(), t.replace(change.0, change.1))).collect();
        let (back, report) = import(&altered, &css);
        assert!(!report.items.is_empty(), "{change:?} is reported");
        assert!(back.pages.iter().flat_map(|p| p.body.iter()).all(|e| !has_video(e)), "{change:?} is not kept as a video");
    }
}

#[test]
fn a_figure_with_a_changed_link_is_not_a_video() {
    let site = site_with(vec![video(VideoLoad::PosterFirst, "Poster", Some("images/poster.jpg"))]);
    let (pages, css) = files(&site);
    let altered: Vec<(String, String)> = pages.iter().map(|(p, t)| (p.clone(), t.replace("watch?v=YbJOTdZBX1g", "watch?v=AAAAAAAAAAA"))).collect();
    let (back, _) = import(&altered, &css);
    assert!(back.pages.iter().flat_map(|p| p.body.iter()).all(|e| !has_video(e)));
}

fn has_video(el: &Element) -> bool {
    matches!(el.tag, Tag::Video { .. }) || el.children.iter().any(has_video)
}
