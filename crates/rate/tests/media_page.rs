//! The browser's own audio player in a real browser (#196e): the audio playlist widget is served with a playable file for each
//! player, Tab reaches every player and leaves the page (a player's own buttons keep focus on it for a few presses, which is no
//! trap), the page doesn't scroll sideways at 320 px, and the player counts as working with scripts off. Skipped (and says so)
//! with no browser.

use webcraft_rate::catalogue::{self, catalogue_dir};
use webcraft_rate::checks::Verdict;
use webcraft_rate::driver::Tools;
use webcraft_rate::fixture::SILENCE_MP3;
use webcraft_rate::run::{files_of, prepare, rate_entry};

#[test]
fn every_player_has_a_file_to_play() {
    let loaded = catalogue::load(&catalogue_dir().join("audio-playlist")).expect("the entry loads");
    let prepared = prepare(&loaded).expect("the fixture");
    let files = files_of(&prepared.fixture);
    for n in 1..=3 {
        let path = format!("media/track-{n}.mp3");
        let served = files.iter().find(|(p, _)| *p == path).unwrap_or_else(|| panic!("{path} is served"));
        assert_eq!(served.1, SILENCE_MP3);
    }
    let css = prepared.fixture.files.iter().find(|f| f.path == "style.css").expect("a stylesheet");
    assert!(css.contents.contains(webcraft_export::media::MEDIA_RULES), "a site with audio shrinks its players to fit");
}

#[test]
fn the_playlist_is_reached_by_tab_fits_a_narrow_screen_and_needs_no_script() {
    let tools = match Tools::find() {
        Ok(t) => t,
        Err(why) => {
            eprintln!("skipped: {why}");
            return;
        }
    };
    let loaded = catalogue::load(&catalogue_dir().join("audio-playlist")).expect("the entry loads");
    let rated = rate_entry(&tools, &loaded, "test", "2026-12-23", false).expect("it rates");
    for id in ["a3-reachable", "a3-no-trap", "a4-reflow", "a3-no-script", "s4-works-without-script"] {
        let check = rated.checks.iter().find(|c| c.id == id).unwrap_or_else(|| panic!("{id} ran"));
        assert_eq!(check.verdict, Verdict::Pass, "{id}: {}", check.sentence);
    }
    assert_eq!(rated.code, "AS54");
}

#[test]
fn audio_and_a_video_are_rated_as_themselves_with_their_files_served() {
    use webcraft_model::{MediaKind, Tag};
    let audio = Tag::Media {
        kind: MediaKind::Audio,
        sources: vec!["a.mp3".into()],
        poster: None,
        tracks: Vec::new(),
        transcript: None,
        loops: false,
        speech: true,
    };
    let video = Tag::Media {
        kind: MediaKind::Video,
        sources: vec!["a.mp4".into()],
        poster: None,
        tracks: Vec::new(),
        transcript: None,
        loops: false,
        speech: true,
    };
    assert_eq!(webcraft_catalogue::element_id(&audio), Some("audio"));
    assert_eq!(webcraft_catalogue::element_id(&video), Some("video-file"));
    let loaded = catalogue::load(&catalogue_dir().join("video-file")).expect("the entry loads");
    let files = files_of(&prepare(&loaded).expect("the fixture").fixture);
    let served = |path: &str| files.iter().find(|(p, _)| p == path).map(|(_, b)| b.clone()).unwrap_or_else(|| panic!("{path} is served"));
    assert_eq!(served("media/film.mp4"), webcraft_rate::fixture::BLANK_MP4);
    assert!(served("media/film.vtt").starts_with(b"WEBVTT"));
    assert!(!served("media/film.txt").is_empty());
}

#[test]
fn audio_and_a_video_rate_as54_in_a_real_browser() {
    let Ok(tools) = Tools::find() else {
        eprintln!("skipped: no browser");
        return;
    };
    for id in ["audio", "video-file"] {
        let loaded = catalogue::load(&catalogue_dir().join(id)).expect("the entry loads");
        let rated = rate_entry(&tools, &loaded, "test", "2026-12-23", false).expect("it rates");
        let not_passed: Vec<String> =
            rated.checks.iter().filter(|c| c.verdict != Verdict::Pass).map(|c| format!("{}: {}", c.id, c.sentence)).collect();
        assert_eq!(rated.code, "AS54", "{id}: {not_passed:?}");
    }
}
