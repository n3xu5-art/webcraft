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
