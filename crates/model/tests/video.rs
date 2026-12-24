//! The video's rules (WC-17c): the id, the title and the poster, and reading an id out of what a person pastes.

use webcraft_model::file::{FileError, from_json, to_json};
use webcraft_model::{
    Element, Page, Site, Tag, Theme, VideoHost, VideoLoad, embed_url, poster_ok, third_party_count, video_id_in, video_id_ok, video_title_ok,
    watch_url,
};

const ID: &str = "YbJOTdZBX1g";

#[test]
fn an_id_is_eleven_safe_characters_and_the_urls_are_built_from_it_alone() {
    assert!(video_id_ok(VideoHost::YouTube, ID).is_ok());
    assert!(video_id_ok(VideoHost::YouTube, "a-_Z09a-_Z0").is_ok());
    for bad in ["", "short", "YbJOTdZBX1g1", "YbJOTdZBX1/", "Yb?OTdZBX1g", "YbJOTdZBX1 ", "../../../x1", "YbJOTdZBX1\u{e9}", "<b>YbJOTdZ1"] {
        assert!(video_id_ok(VideoHost::YouTube, bad).is_err(), "{bad:?}");
        assert_eq!(embed_url(VideoHost::YouTube, bad), None);
        assert_eq!(watch_url(VideoHost::YouTube, bad), None);
    }
    assert_eq!(embed_url(VideoHost::YouTube, ID).as_deref(), Some("https://www.youtube-nocookie.com/embed/YbJOTdZBX1g"));
    assert_eq!(watch_url(VideoHost::YouTube, ID).as_deref(), Some("https://www.youtube.com/watch?v=YbJOTdZBX1g"));
}

#[test]
fn an_id_is_read_out_of_an_address_and_nothing_else_is() {
    for text in [
        ID,
        " YbJOTdZBX1g ",
        "https://www.youtube.com/watch?v=YbJOTdZBX1g",
        "https://www.youtube.com/watch?feature=share&v=YbJOTdZBX1g&t=3s",
        "http://youtube.com/watch?v=YbJOTdZBX1g#t=1",
        "https://m.youtube.com/watch?v=YbJOTdZBX1g",
        "youtube.com/watch?v=YbJOTdZBX1g",
        "https://youtu.be/YbJOTdZBX1g?si=abc",
        "https://www.youtube.com/embed/YbJOTdZBX1g",
        "https://www.youtube-nocookie.com/embed/YbJOTdZBX1g?start=4",
        "https://www.youtube.com/shorts/YbJOTdZBX1g",
        "https://www.youtube.com/live/YbJOTdZBX1g",
    ] {
        assert_eq!(video_id_in(text).as_deref(), Some(ID), "{text:?}");
    }
    for text in [
        "",
        "https://example.com/watch?v=YbJOTdZBX1g",
        "https://youtube.com.evil.example/watch?v=YbJOTdZBX1g",
        "https://www.youtube.com/watch?v=short",
        "https://www.youtube.com/playlist?list=YbJOTdZBX1g",
        "https://www.youtube.com/watch",
        "javascript:alert(1)//youtu.be/YbJOTdZBX1g",
        "<script>YbJOTdZBX1g</script>",
    ] {
        assert_eq!(video_id_in(text), None, "{text:?}");
    }
}

#[test]
fn a_title_is_one_plain_line_of_one_to_two_hundred_characters() {
    assert!(video_title_ok("A title").is_ok());
    assert!(video_title_ok(&"x".repeat(200)).is_ok());
    for bad in ["", " ", " a", "a ", "a  b", "a\nb", "a\u{7}b", &"x".repeat(201)] {
        assert!(video_title_ok(bad).is_err(), "{bad:?}");
    }
    // Quotes, tags and braces are the writer's to escape, not the rule's to forbid.
    assert!(video_title_ok("\"><b>{{x}}</b>").is_ok());
}

#[test]
fn a_poster_is_a_picture_inside_the_sites_folder() {
    for ok in ["a.jpg", "images/a.JPEG", "a/b/c.png", "x.webp", "x.avif"] {
        assert!(poster_ok(ok).is_ok(), "{ok}");
    }
    for bad in [
        "",
        "a.gif",
        "a.svg",
        "/a.jpg",
        "../a.jpg",
        "a/../a.jpg",
        "a//b.jpg",
        "http://x/a.jpg",
        "//x/a.jpg",
        "a\\b.jpg",
        "a?b.jpg",
        "a#b.jpg",
        "a b.jpg",
        "a\"b.jpg",
        "javascript:a.jpg",
    ] {
        assert!(poster_ok(bad).is_err(), "{bad:?}");
    }
}

fn site(tag: Tag) -> Site {
    Site {
        style_island: None,
        name: "S".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "T".into(),
            body: vec![Element::new(tag, "V")],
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

#[test]
fn a_file_with_a_video_round_trips_and_one_with_a_bad_video_is_refused_with_a_sentence() {
    let good =
        site(Tag::Video { host: VideoHost::YouTube, id: ID.into(), title: "T".into(), poster: Some("a.png".into()), load: VideoLoad::PosterFirst });
    let text = to_json(&good).expect("saves");
    assert!(text.contains("\"poster\": \"a.png\"") && text.contains("\"posterFirst\"") && text.contains("\"youtube\""), "{text}");
    assert_eq!(from_json(&text).expect("opens"), good);
    assert_eq!(third_party_count(&good), 1);
    let bad = text.replace(ID, "nope");
    match from_json(&bad) {
        Err(FileError::BadVideo(why)) => assert!(why.contains("isn't a YouTube video id"), "{why}"),
        other => panic!("{other:?}"),
    }
    // A file with no video at all is as it was: nothing new in its text.
    let plain = to_json(&site(Tag::Div)).expect("saves");
    assert!(!plain.contains("video") && !plain.contains("poster"));
}
