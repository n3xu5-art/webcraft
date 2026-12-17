//! Audio and video of the site's own files (issue #196, `docs/design.md` §35): what export writes, that every target takes it, what
//! the model refuses, what the checks report, the files it names, and the file rules (version 2, where one stands).

mod common;

use webcraft_export::targets::{Target, export_target};
use webcraft_export::{MediaFault, Problem, check, export, local_refs};
use webcraft_model::file::{FileError, file_version, from_json, to_json};
use webcraft_model::{Element, Href, MediaKind, MediaTrack, Site, Tag, TrackKind, content_ok, media_ok};

fn track(src: &str, kind: TrackKind, lang: &str, default: bool) -> MediaTrack {
    MediaTrack { src: src.to_owned(), kind, lang: lang.to_owned(), label: "English".to_owned(), default }
}

fn media(kind: MediaKind, sources: &[&str]) -> Tag {
    Tag::Media {
        kind,
        sources: sources.iter().map(|s| (*s).to_owned()).collect(),
        poster: None,
        tracks: Vec::new(),
        transcript: None,
        loops: false,
        speech: true,
    }
}

/// A video with everything WCAG asks for.
fn full_video() -> Element {
    Element::new(
        Tag::Media {
            kind: MediaKind::Video,
            sources: vec!["media/talk.webm".into(), "media/talk.mp4".into()],
            poster: Some("media/talk.jpg".into()),
            tracks: vec![
                track("media/talk.en.vtt", TrackKind::Captions, "en", true),
                track("media/talk.desc.vtt", TrackKind::Descriptions, "en", false),
            ],
            transcript: Some(Href::Page("transcript".into())),
            loops: false,
            speech: true,
        },
        "Talk",
    )
    .with_text("The opening talk")
}

/// A home page with an `h1`, `main` and `el`, and the transcript page.
fn site_with(el: Element) -> Site {
    common::site(vec![
        common::page(
            "index",
            "Home",
            vec![Element::new(Tag::Main, "Main").with_children(vec![Element::new(Tag::Heading(1), "Title").with_text("Home"), el])],
        ),
        common::page(
            "transcript",
            "Transcript",
            vec![Element::new(Tag::Main, "Main").with_children(vec![Element::new(Tag::Heading(1), "Title").with_text("Transcript")])],
        ),
    ])
}

/// The home page's figure to the end of `main`, on one line.
fn written(site: &Site) -> String {
    let files = export(site).unwrap_or_else(|e| panic!("export: {e}"));
    let html = &files.iter().find(|f| f.path == "index.html").expect("index.html").contents;
    let start = html.find("<figure").expect("the figure");
    let end = html.rfind("</main>").expect("main");
    html[start..end].split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `media(kind, [one file])` changed by `f`.
fn with(kind: MediaKind, f: impl FnOnce(&mut Tag)) -> Tag {
    let mut tag = media(kind, &[if kind == MediaKind::Audio { "a.mp3" } else { "a.mp4" }]);
    f(&mut tag);
    tag
}

#[test]
fn a_video_is_the_browsers_own_player_in_a_figure_with_its_caption() {
    let html = written(&site_with(full_video()));
    for part in [
        "<video controls preload=\"metadata\" playsinline poster=\"media/talk.jpg\" aria-label=\"The opening talk\">",
        "<source src=\"media/talk.webm\" type=\"video/webm\">",
        "<source src=\"media/talk.mp4\" type=\"video/mp4\">",
        "<track kind=\"captions\" srclang=\"en\" label=\"English\" src=\"media/talk.en.vtt\" default>",
        "<track kind=\"descriptions\" srclang=\"en\" label=\"English\" src=\"media/talk.desc.vtt\">",
        "<a href=\"media/talk.webm\">Download \u{201c}The opening talk\u{201d}</a> </video>",
        "<a href=\"transcript.html\">Transcript</a> </figcaption> </figure>",
    ] {
        assert!(html.contains(part), "{part:?} not in {html}");
    }
    assert!(html.contains("<figcaption>") && html.contains("The opening talk <a href=\"transcript.html\">"), "{html}");
    assert!(!html.contains("autoplay") && !html.contains("<script"), "{html}");
}

#[test]
fn audio_has_no_picture_parts_and_loops_when_asked() {
    let tag = with(MediaKind::Audio, |t| {
        if let Tag::Media { loops, transcript, sources, .. } = t {
            *loops = true;
            *transcript = Some(Href::Url("files/ep1.txt".into()));
            *sources = vec!["sound/ep1.mp3".into()];
        }
    });
    let html = written(&site_with(Element::new(tag, "Episode").with_text("Episode 1")));
    assert!(html.contains("<audio controls preload=\"metadata\" loop aria-label=\"Episode 1\">"), "{html}");
    assert!(html.contains("<source src=\"sound/ep1.mp3\" type=\"audio/mpeg\">"), "{html}");
    assert!(html.contains("<a href=\"files/ep1.txt\">Transcript</a>"), "{html}");
    assert!(!html.contains("playsinline") && !html.contains("<track"), "{html}");
}

#[test]
fn every_target_writes_one_and_react_names_its_attributes_its_own_way() {
    let site = site_with(full_video());
    for target in Target::ALL {
        let files = export_target(&site, target).unwrap_or_else(|e| panic!("{target:?}: {e}"));
        let all: String = files.iter().map(|f| f.contents.as_str()).collect();
        assert!(all.contains("media/talk.mp4"), "{target:?} lost the source");
        assert!(all.contains("<figcaption"), "{target:?} lost the caption");
    }
    let react: String = export_target(&site, Target::React).expect("react").iter().map(|f| f.contents.clone()).collect();
    assert!(react.contains("srcLang=\"en\"") && react.contains("playsInline"), "{react}");
}

#[test]
fn the_model_takes_only_the_sites_own_files_in_formats_the_kind_plays() {
    let refused = |tag: Tag, says: &str| {
        let site = site_with(Element::new(tag, "M").with_text("M"));
        let why = media_ok(&site).expect_err(says).to_string();
        assert!(why.contains(says), "{says}: {why}");
        assert!(to_json(&site).is_err(), "{says}: saving refuses it too");
    };
    refused(media(MediaKind::Video, &[]), "plays 1 to 8 files");
    for outside in ["https://cdn.example/a.mp4", "//cdn.example/a.mp4", "../a.mp4", "/a.mp4", "a//b.mp4"] {
        refused(media(MediaKind::Video, &[outside]), "isn't a path inside the site's folder");
    }
    refused(media(MediaKind::Video, &["a b.mp4"]), "a character a path here can't have");
    refused(media(MediaKind::Video, &["a.mp3"]), "isn't a file video plays");
    refused(media(MediaKind::Audio, &["a.mp4"]), "isn't a file audio plays");
    refused(media(MediaKind::Audio, &["a.mp3", "a.mp3"]), "is given twice");
    refused(
        with(MediaKind::Audio, |t| {
            if let Tag::Media { poster, .. } = t {
                *poster = Some("a.jpg".into());
            }
        }),
        "a poster is for a video",
    );
    refused(
        with(MediaKind::Audio, |t| {
            if let Tag::Media { tracks, .. } = t {
                tracks.push(track("a.vtt", TrackKind::Captions, "en", false));
            }
        }),
        "tracks are for a video",
    );
    for (bad, says) in [
        (track("a.srt", TrackKind::Captions, "en", false), "isn't a .vtt file"),
        (track("a.vtt", TrackKind::Captions, "english language", false), "needs its language"),
        (track("https://x.example/a.vtt", TrackKind::Captions, "en", false), "isn't a path inside the site's folder"),
    ] {
        refused(
            with(MediaKind::Video, |t| {
                if let Tag::Media { tracks, .. } = t {
                    tracks.push(bad);
                }
            }),
            says,
        );
    }
    refused(
        with(MediaKind::Video, |t| {
            if let Tag::Media { tracks, .. } = t {
                tracks.push(track("a.vtt", TrackKind::Captions, "en", true));
                tracks.push(track("b.vtt", TrackKind::Captions, "fr", true));
            }
        }),
        "only one captions track is on at the start",
    );
    refused(
        with(MediaKind::Video, |t| {
            if let Tag::Media { transcript, .. } = t {
                *transcript = Some(Href::Url("https://elsewhere.example/t".into()));
            }
        }),
        "isn't a path inside the site's folder",
    );
    refused(
        with(MediaKind::Video, |t| {
            if let Tag::Media { transcript, .. } = t {
                *transcript = Some(Href::Hole("t".into()));
            }
        }),
        "not a hole",
    );
    let site = site_with(Element::new(media(MediaKind::Video, &["a.mp4"]), "M").with_text("two  spaces"));
    assert!(media_ok(&site).expect_err("title").to_string().contains("one line"));
    // A transcript page that isn't there is export's to say.
    let mut el = full_video();
    if let Tag::Media { transcript, .. } = &mut el.tag {
        *transcript = Some(Href::Page("nowhere".into()));
    }
    assert!(export(&site_with(el)).is_err());
}

#[test]
fn the_checks_ask_what_wcag_asks_of_media_with_speech() {
    let faults = |el: Element| -> Vec<MediaFault> {
        check(&site_with(el))
            .into_iter()
            .filter_map(|p| match p {
                Problem::Media { fault, .. } => Some(fault),
                _ => None,
            })
            .collect()
    };
    assert_eq!(faults(full_video()), [], "a video with captions, descriptions and an MP4 has everything");
    let bare = Element::new(media(MediaKind::Video, &["a.webm"]), "V");
    assert_eq!(faults(bare.clone()), [MediaFault::NoTitle, MediaFault::NoCaptions, MediaFault::NoDescriptions, MediaFault::NotEverywhere]);
    let mut silent = bare.with_text("Waves");
    if let Tag::Media { speech, sources, .. } = &mut silent.tag {
        *speech = false;
        sources.push("a.mp4".into());
    }
    assert_eq!(faults(silent), [], "no speech: nothing to caption, describe or transcribe");
    let transcribed = Element::new(
        with(MediaKind::Video, |t| {
            if let Tag::Media { transcript, .. } = t {
                *transcript = Some(Href::Page("transcript".into()));
            }
        }),
        "V",
    )
    .with_text("Talk");
    assert_eq!(faults(transcribed), [MediaFault::NoCaptions], "a transcript stands in for descriptions, not for captions");
    let audio = Element::new(media(MediaKind::Audio, &["a.ogg"]), "A").with_text("Episode");
    assert_eq!(faults(audio), [MediaFault::NoTranscript, MediaFault::NotEverywhere]);
}

#[test]
fn every_file_it_plays_is_one_the_site_carries() {
    let mut el = full_video();
    if let Tag::Media { transcript, .. } = &mut el.tag {
        *transcript = Some(Href::Url("files/talk.txt".into()));
    }
    let files: Vec<String> = local_refs(&site_with(el)).into_iter().map(|r| r.file).collect();
    for f in ["media/talk.webm", "media/talk.mp4", "media/talk.jpg", "media/talk.en.vtt", "media/talk.desc.vtt", "files/talk.txt"] {
        assert!(files.iter().any(|x| x == f), "{f} not in {files:?}");
    }
}

#[test]
fn a_site_with_media_is_file_version_2_and_round_trips() {
    let site = site_with(full_video());
    assert_eq!(file_version(&site), 2);
    let text = to_json(&site).expect("save");
    assert_eq!(from_json(&text).expect("open"), site);
    // A file whose media was changed by hand to another origin is refused on open.
    let changed = text.replacen("media/talk.mp4", "https://cdn.example/talk.mp4", 1);
    assert!(matches!(from_json(&changed), Err(FileError::BadMedia(_))), "{:?}", from_json(&changed).err());
}

#[test]
fn media_stands_where_a_div_may_never_in_a_link_and_holds_no_elements() {
    let one = |body: Vec<Element>| content_ok(&common::site(vec![common::page("index", "Home", body)]));
    let link = Element::new(Tag::A { href: Href::Url("https://example.com".into()) }, "Link").with_children(vec![full_video()]);
    assert!(one(vec![link]).is_err());
    assert!(one(vec![Element::new(Tag::P, "").with_children(vec![full_video()])]).is_err());
    assert!(one(vec![full_video().with_children(vec![Element::new(Tag::P, "").with_text("x")])]).is_err());
    assert!(one(vec![Element::new(Tag::Section, "").with_children(vec![full_video()])]).is_ok());
}
