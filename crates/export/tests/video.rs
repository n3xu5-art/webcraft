//! A video as export writes it (WC-17c): both forms in every target through the one writer, a hostile title escaped,
//! `video.js` written and linked once, the report's origins and CSP line, and every id, title and poster rule refused.
//!
//! To update the golden folders after a deliberate change, run `WEBCRAFT_BLESS=1 cargo test -p webcraft-export --test
//! video` and read every file before committing.

use std::path::PathBuf;

use webcraft_export::targets::{Target, export_report, export_target};
use webcraft_export::video::{VIDEO_JS, VIDEO_SCRIPT, YOUTUBE_CSP};
use webcraft_export::{ExportError, OutFile, export};
use webcraft_model::{Element, Href, Page, Site, Tag, Theme, VideoHost, VideoLoad};

const ID: &str = "YbJOTdZBX1g";
const NASTY: &str = "Tom & \"Jerry\" <b>{{ x }}</b> {% y %} ${z} `q`";

fn video(load: VideoLoad, title: &str, poster: Option<&str>) -> Element {
    Element::new(Tag::Video { host: VideoHost::YouTube, id: ID.to_owned(), title: title.to_owned(), poster: poster.map(str::to_owned), load }, "Clip")
}

fn page(slug: &str, title: &str, videos: Vec<Element>) -> Page {
    let mut kids = vec![Element::new(Tag::Heading(1), "Title").with_text(title)];
    kids.extend(videos);
    Page {
        slug: slug.into(),
        title: title.into(),
        body: vec![Element::new(Tag::Main, "Main").with_children(kids)],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    }
}

fn site(pages: Vec<Page>) -> Site {
    Site {
        style_island: None,
        name: "Videos".into(),
        lang: "en".into(),
        pages,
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

fn video_site() -> Site {
    site(vec![
        page("index", "Home", vec![video(VideoLoad::Player, NASTY, None), video(VideoLoad::PosterFirst, NASTY, Some("images/poster.jpg"))]),
        page("about", "About", vec![video(VideoLoad::PosterFirst, "Plain title", None)]),
    ])
}

fn text(files: &[OutFile], path: &str) -> String {
    files.iter().find(|f| f.path == path).map(|f| f.contents.clone()).unwrap_or_default()
}

#[test]
fn the_plain_player_is_one_iframe_with_a_built_address() {
    let files = export(&site(vec![page("index", "Home", vec![video(VideoLoad::Player, "A \"quoted\" <title>", None)])])).expect("exports");
    let html = text(&files, "index.html");
    assert!(html.contains(
        "<iframe src=\"https://www.youtube-nocookie.com/embed/YbJOTdZBX1g\" title=\"A &quot;quoted&quot; &lt;title&gt;\" loading=\"lazy\" referrerpolicy=\"strict-origin-when-cross-origin\" allow=\"encrypted-media; picture-in-picture; fullscreen\" allowfullscreen></iframe>"
    ), "{html}");
    assert!(!html.contains("video.js"), "a plain player needs no script");
    assert!(files.iter().all(|f| f.path != VIDEO_JS));
    assert!(text(&files, "style.css").contains(":where(iframe)"));
}

#[test]
fn the_poster_first_form_contacts_nothing_and_has_the_link_and_a_hidden_button() {
    let files = export(&site(vec![page("index", "Home", vec![video(VideoLoad::PosterFirst, "Intro", Some("images/poster.jpg"))])])).expect("exports");
    let html = text(&files, "index.html");
    assert!(html.contains("<figure data-video=\"YbJOTdZBX1g\">"), "{html}");
    assert!(html.contains("<img src=\"images/poster.jpg\" alt=\"\">"));
    assert!(html.contains("<a href=\"https://www.youtube.com/watch?v=YbJOTdZBX1g\">Watch \u{201c}Intro\u{201d} on YouTube</a>"));
    assert!(html.contains("<button type=\"button\" data-video-play hidden>Play here (loads YouTube)</button>"));
    assert!(!html.contains("<iframe"), "no player until the reader asks");
    assert!(!html.contains("youtube-nocookie"), "nothing in the page names the player's origin");
    assert!(html.contains("<script src=\"video.js\"></script>\n</head>"));
}

#[test]
fn video_js_is_written_once_linked_on_every_page_and_holds_no_words_of_the_designers() {
    let site = video_site();
    let files = export(&site).expect("exports");
    assert_eq!(files.iter().filter(|f| f.path == VIDEO_JS).count(), 1);
    let js = text(&files, VIDEO_JS);
    assert_eq!(js, VIDEO_SCRIPT);
    for words in ["Tom", "Jerry", "Plain title", "YbJOTdZBX1g", "poster.jpg", "{{", "{%", "#}"] {
        assert!(!js.contains(words), "video.js holds {words:?}");
    }
    assert!(!js.contains("innerHTML") && !js.contains("eval(") && !js.contains("document.write"), "it makes elements, never parses markup");
    for page in ["index.html", "about.html"] {
        assert_eq!(text(&files, page).matches("video.js").count(), 1, "{page}");
    }
}

#[test]
fn a_hostile_title_is_escaped_in_every_target() {
    for target in Target::ALL {
        let files = export_target(&video_site(), target).expect("exports");
        let all: String = files.iter().filter(|f| !f.path.ends_with("video.js")).map(|f| f.contents.as_str()).collect();
        assert!(!all.contains("<b>"), "{}: markup in the title got through", target.id());
        // Plain HTML has no delimiters, and Vue's `v-pre` on the topmost element makes everything under it inert, and a Web Components site writes its pages as plain HTML (only shared parts sit in a template literal); every
        // other template and component syntax writes its delimiters as references.
        if !matches!(target, Target::Html | Target::Vue | Target::WebComponents) {
            assert!(!all.contains("{{ x }}") && !all.contains("{% y %}"), "{}: a delimiter in the title is live", target.id());
        }
        assert!(all.contains("youtube-nocookie.com/embed/YbJOTdZBX1g"), "{}: the player is written", target.id());
        assert!(all.contains("data-video"), "{}: the poster-first form is written", target.id());
        assert!(files.iter().any(|f| f.path.ends_with(VIDEO_JS)), "{}: video.js is written", target.id());
    }
}

#[test]
fn astro_links_its_script_inline_and_jsx_names_its_attributes_as_react_does() {
    let astro = export_target(&video_site(), Target::Astro).expect("exports");
    assert!(astro.iter().any(|f| f.contents.contains("<script is:inline src=\"video.js\">")));
    let react = export_target(&video_site(), Target::React).expect("exports");
    let all: String = react.iter().filter(|f| !f.path.ends_with(VIDEO_JS)).map(|f| f.contents.as_str()).collect();
    assert!(all.contains("allowFullScreen") && all.contains("referrerPolicy") && !all.contains("allowfullscreen"), "{all}");
}

#[test]
fn the_report_lists_each_video_with_its_origin_and_the_csp_line() {
    let (_, report) = export_report(&video_site(), Target::Html, webcraft_export::Styles::Plain).expect("exports");
    assert_eq!(report.third_party.len(), 3);
    assert_eq!(report.third_party[0].page, "index");
    assert_eq!(report.third_party[0].entry, "youtube-player");
    assert_eq!(report.third_party[1].entry, "youtube-poster-first");
    assert_eq!(report.third_party[2].page, "about");
    assert_eq!(report.third_party[0].origins, vec!["https://www.youtube-nocookie.com".to_owned()]);
    assert_eq!(report.csp, YOUTUBE_CSP);
    let none = export_report(&site(vec![page("index", "Home", vec![])]), Target::Html, webcraft_export::Styles::Plain).expect("exports").1;
    assert!(none.third_party.is_empty() && none.csp.is_empty());
}

#[test]
fn a_video_that_breaks_a_rule_is_refused() {
    let bad = |id: &str, title: &str, poster: Option<&str>, load: VideoLoad| {
        let tag = Tag::Video { host: VideoHost::YouTube, id: id.to_owned(), title: title.to_owned(), poster: poster.map(str::to_owned), load };
        export(&site(vec![page("index", "Home", vec![Element::new(tag, "Clip")])]))
    };
    for id in ["", "short", "YbJOTdZBX1g1", "YbJOTdZBX1/", "YbJOTdZBX1?", "../../x.js ", "Yb OTdZBX1g", "YbJOTdZBX1é"] {
        assert!(matches!(bad(id, "T", None, VideoLoad::Player), Err(ExportError::Video(_))), "id {id:?}");
    }
    for title in ["", "   ", " lead", "trail ", "two  spaces", "line\nbreak"] {
        assert!(matches!(bad(ID, title, None, VideoLoad::Player), Err(ExportError::Video(_))), "title {title:?}");
    }
    assert!(matches!(bad(ID, &"x".repeat(201), None, VideoLoad::Player), Err(ExportError::Video(_))));
    assert!(bad(ID, &"x".repeat(200), None, VideoLoad::Player).is_ok());
    for poster in [
        "https://x/a.jpg",
        "//x/a.jpg",
        "/a.jpg",
        "../a.jpg",
        "a/../b.jpg",
        "a\\b.jpg",
        "a.jpg?x=1",
        "a.gif",
        "a b.jpg",
        "a\"b.jpg",
        "javascript:x.jpg",
        "",
    ] {
        assert!(matches!(bad(ID, "T", Some(poster), VideoLoad::PosterFirst), Err(ExportError::Video(_))), "poster {poster:?}");
    }
    for poster in ["a.jpg", "images/a.JPEG", "images/a.png", "x/y/a.webp", "a.avif"] {
        assert!(bad(ID, "T", Some(poster), VideoLoad::PosterFirst).is_ok(), "poster {poster:?}");
    }
    assert!(matches!(bad(ID, "T", Some("a.jpg"), VideoLoad::Player), Err(ExportError::Video(_))), "a poster belongs to the poster-first form");
}

#[test]
fn a_video_in_a_link_or_a_paragraph_or_with_children_is_refused_with_a_sentence() {
    let v = || video(VideoLoad::Player, "T", None);
    let link = Element::new(Tag::A { href: Href::Url("https://example.org/".into()) }, "Link").with_children(vec![v()]);
    let para = Element::new(Tag::P, "Text").with_children(vec![v()]);
    let mut kids = v();
    kids.children.push(Element::new(Tag::P, "").with_text("x"));
    let mut texty = v();
    texty.text = Some("hello".into());
    for (what, el) in [("a link", link), ("a paragraph", para), ("a child", kids), ("text", texty)] {
        match export(&site(vec![page("index", "Home", vec![el])])) {
            Err(ExportError::Content(e)) => assert!(!e.why.is_empty(), "{what}"),
            other => panic!("{what}: {other:?}"),
        }
    }
}

fn golden_dir(target: Target) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/video").join(target.id())
}

#[test]
fn every_target_matches_its_golden_folder() {
    let bless = std::env::var_os("WEBCRAFT_BLESS").is_some();
    for target in Target::ALL {
        let dir = golden_dir(target);
        let files = export_target(&video_site(), target).expect("exports");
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
            let want = std::fs::read_to_string(dir.join(&f.path)).unwrap_or_else(|e| panic!("{}/{}: {e}", target.id(), f.path));
            assert_eq!(f.contents, want, "{}/{} differs from its golden file", target.id(), f.path);
        }
    }
}
