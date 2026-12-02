//! The poster-first video in a real browser, with no network but `127.0.0.1` (WC-17c): with scripts off the link is
//! reached and the play button stays hidden; with scripts on the button shows, a click puts the player in (the same
//! `iframe` the plain embed is) and focus on it, and before the click nothing but the page's own origin was asked for. The
//! browser can't resolve any other name, so nothing here reaches YouTube. Skipped (and says so) with no browser.

use webcraft_rate::catalogue::{self, catalogue_dir};
use webcraft_rate::driver::Tools;
use webcraft_rate::fixture::POSTER_PNG;
use webcraft_rate::run::{drive, prepare};
use webcraft_rate::script::Steps;

fn steps(lines: &[&str]) -> Steps {
    Steps::new(&lines.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>()).expect("steps")
}

#[test]
fn scripts_off_the_link_works_and_the_button_stays_hidden_and_on_a_click_puts_the_player_in() {
    let Ok(tools) = Tools::find() else {
        eprintln!("skipped: no browser");
        return;
    };
    let loaded = catalogue::load(&catalogue_dir().join("youtube-poster-first")).expect("the entry loads");
    let prepared = prepare(&loaded).expect("the fixture");
    let mut files: Vec<(String, Vec<u8>)> = prepared.fixture.files.iter().map(|f| (f.path.clone(), f.contents.clone().into_bytes())).collect();
    files.push(("poster.png".into(), POSTER_PNG.to_vec()));
    let link = "Watch \u{201c}A test video from YouTube's own channel\u{201d} on YouTube";
    let script = steps(&[
        "press Tab",
        &format!("expect focus \"{link}\""),
        "press Tab",
        "expect focus \"Play here (loads YouTube)\"",
        "expect no-origin",
        "click \"Play here (loads YouTube)\"",
        "expect focus \"A test video from YouTube's own channel\"",
        "scripts off",
        "press Tab",
        &format!("expect focus \"{link}\""),
        "press Tab",
        "press Tab",
        &format!("expect focus \"{link}\""),
    ]);
    let run = drive(&tools, &files, &script, false).expect("the browser ran");
    let light = run.scenario("light").expect("the scripted page");
    assert!(light.error.is_none(), "{:?}", light.error);
    assert!(light.steps.iter().all(|s| s.ok), "{:#?}", light.steps);
    // Before the click only the page's own origin; after it, the player's address was asked for (and could not be reached).
    let own = light.own.clone();
    let before_click = light.req_at.get(3).copied().unwrap_or(0);
    assert!(light.requests.iter().take(before_click).all(|u| u.contains(&own)), "asked for another origin before the click: {:?}", light.requests);
    assert!(light.requests.iter().any(|u| u == "https://www.youtube-nocookie.com/embed/YbJOTdZBX1g"), "{:?}", light.requests);
    // The frame is in the page (its load failed, since this run reaches no other origin), and has the focus, named by its title.
    assert_eq!(light.frames.len(), 1, "the player is in the page: {:?}", light.frames);

    // Scripts off: the link is a stop, and the walk past it comes round to the link again, so the button was never one.
    let off = run.scenario("noscript").expect("the page with scripts off");
    assert!(off.error.is_none(), "{:?}", off.error);
    assert!(off.steps.iter().all(|s| s.ok), "{:#?}", off.steps);
    assert!(off.requests.iter().all(|u| u.contains(&off.own)), "scripts off, nothing else was asked for: {:?}", off.requests);
    let stops = &off.tabs.get("final").map(|t| t.stops.clone()).unwrap_or_default();
    assert!(stops.iter().all(|s| s.tag != "button"), "{stops:?}");
}
