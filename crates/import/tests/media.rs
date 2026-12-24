//! Audio and video read back (#196d, `docs/design.md` §35.2): what export writes comes back as the same site, a page's own `<audio>`
//! and `<video>` are read when their files are the site's own, `autoplay` is dropped and said, and a player of another site's files
//! is not media.

mod common;

use common::same::normalised;
use webcraft_export::export;
use webcraft_import::import;
use webcraft_model::{Element, Href, MediaKind, MediaTrack, Page, Site, Tag, Theme, TrackKind};

fn media(kind: MediaKind, sources: &[&str], title: Option<&str>) -> Element {
    let tag = Tag::Media {
        kind,
        sources: sources.iter().map(|s| (*s).to_owned()).collect(),
        poster: None,
        tracks: Vec::new(),
        transcript: None,
        loops: false,
        speech: true,
    };
    let el = Element::new(tag, "Media");
    match title {
        Some(t) => el.with_text(t),
        None => el,
    }
}

fn site_with(players: Vec<Element>) -> Site {
    let mut main = Element::new(Tag::Main, "Main").with_children(vec![Element::new(Tag::Heading(1), "Title").with_text("Talks")]);
    main.children.extend(players);
    let page = |slug: &str, body| Page {
        slug: slug.into(),
        title: "Talks".into(),
        body,
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
    Site {
        style_island: None,
        name: "Talks".into(),
        lang: "en".into(),
        pages: vec![page("index", vec![main]), page("transcript", vec![Element::new(Tag::P, "Words").with_text("What was said.")])],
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

fn all_media(el: &Element, out: &mut Vec<Tag>) {
    if matches!(el.tag, Tag::Media { .. }) {
        out.push(el.tag.clone());
    }
    for child in &el.children {
        all_media(child, out);
    }
}

fn media_of(site: &Site) -> Vec<Tag> {
    let mut out = Vec::new();
    for el in site.pages.iter().flat_map(|p| p.body.iter()) {
        all_media(el, &mut out);
    }
    out
}

/// One page of hand-written HTML, read.
fn read_page(body: &str) -> (Site, webcraft_import::ImportReport) {
    let html = format!("<!doctype html><html lang=\"en\"><head><title>T</title></head><body><main>{body}</main></body></html>");
    import(&[("index.html".to_owned(), html)], "")
}

#[test]
fn what_export_writes_reads_back_as_the_same_site() {
    let mut video = media(MediaKind::Video, &["media/talk.mp4", "media/talk.webm"], Some("Tom & \"Jerry\" <b>{{ x }}</b>"));
    if let Tag::Media { poster, tracks, transcript, loops, .. } = &mut video.tag {
        *poster = Some("media/talk.jpg".into());
        tracks.push(MediaTrack {
            src: "media/talk.vtt".into(),
            kind: TrackKind::Captions,
            lang: "en".into(),
            label: "English".into(),
            default: true,
        });
        tracks.push(MediaTrack {
            src: "media/talk.pt.vtt".into(),
            kind: TrackKind::Subtitles,
            lang: "pt-BR".into(),
            label: "Português".into(),
            default: false,
        });
        *transcript = Some(Href::Page("transcript".into()));
        *loops = true;
    }
    let mut audio = media(MediaKind::Audio, &["media/song.mp3"], Some("A song"));
    if let Tag::Media { transcript, .. } = &mut audio.tag {
        *transcript = Some(Href::Url("media/song.txt".into()));
    }
    let site = site_with(vec![video, audio, media(MediaKind::Video, &["media/plain.mp4"], None)]);
    let (pages, css) = files(&site);
    let (back, report) = import(&pages, &css);
    assert_eq!(report.items, Vec::new(), "nothing is left out");
    assert_eq!(normalised(&back), normalised(&site));
}

#[test]
fn a_pages_own_player_is_read_and_autoplay_is_dropped_and_said() {
    let (site, report) = read_page(
        "<video src=\"/media/a.mp4\" autoplay muted controls poster=\"media/a.jpg\" aria-label=\"A talk\">\
           <track kind=\"captions\" srclang=\"en\" src=\"media/a.vtt\" default>Your browser can't play this.</video>\
         <audio controls><source src=\"./media/b.ogg\" type=\"audio/ogg\"><source src=\"media/b.mp3\"></audio>",
    );
    let found = media_of(&site);
    assert_eq!(found.len(), 2, "{found:?}");
    let Tag::Media { kind, sources, poster, tracks, .. } = &found[0] else { unreachable!() };
    assert_eq!((*kind, sources.as_slice(), poster.as_deref()), (MediaKind::Video, &["media/a.mp4".to_owned()][..], Some("media/a.jpg")));
    assert_eq!((tracks[0].kind, tracks[0].label.as_str(), tracks[0].default), (TrackKind::Captions, "en", true), "no label: named by its language");
    let Tag::Media { kind, sources, .. } = &found[1] else { unreachable!() };
    assert_eq!((*kind, sources.as_slice()), (MediaKind::Audio, &["media/b.ogg".to_owned(), "media/b.mp3".to_owned()][..]));
    let said: Vec<String> = report.items.iter().map(|i| format!("{i:?}")).collect();
    assert!(said.iter().any(|s| s.contains("autoplay")), "{said:?}");
    assert!(!said.iter().any(|s| s.contains("`muted`") || s.contains("`controls`")), "quiet attributes aren't reported: {said:?}");
    let title = site.pages[0].body.iter().find_map(|e| e.children.iter().find(|c| matches!(c.tag, Tag::Media { .. }))).and_then(|e| e.text.clone());
    assert_eq!(title.as_deref(), Some("A talk"));
}

#[test]
fn a_player_of_another_sites_files_or_a_format_it_cant_play_is_not_media() {
    for body in [
        "<video src=\"https://cdn.example/a.mp4\" controls></video>",
        "<video controls><source src=\"media/a.mp4\"><source src=\"//cdn.example/a.webm\"></video>",
        "<video src=\"media/a.mov\" controls></video>",
        "<audio src=\"media/a.mp3\" poster=\"media/a.jpg\" controls></audio>",
        "<video src=\"media/a.mp4\" controls><track src=\"media/a.srt\" srclang=\"en\"></video>",
        "<video src=\"media/a.mp4\" controls><p>Fallback with an <b>element</b></p></video>",
    ] {
        let (site, report) = read_page(body);
        assert!(media_of(&site).is_empty(), "{body} is not media");
        assert!(!report.items.is_empty(), "{body} is reported");
    }
}
