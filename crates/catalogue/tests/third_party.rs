//! Third-party features in the catalogue (WC-17c): the two YouTube entries as embedded, the age of a record in words (89 and
//! 91 days, and that other kinds don't age), a video rating as the entry of the way it loads, and that nothing here places one.

mod common;

use chrono::NaiveDate;
use common::page_with;
use webcraft_catalogue::words::{days_old, rated_ago, widget_row};
use webcraft_catalogue::{Kind, PartKind, element_id, get, place, rate_element, rate_site, third_party, widgets};
use webcraft_model::{Element, Tag, VideoHost, VideoLoad};

fn video(load: VideoLoad) -> Element {
    Element::new(
        Tag::Video { host: VideoHost::YouTube, id: "YbJOTdZBX1g".into(), poster: None, title: "A video".into(), load },
        "Clip",
    )
}

fn day(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").expect("a date")
}

#[test]
fn the_two_youtube_entries_are_embedded_listed_and_rated_from_a_run() {
    let ids: Vec<&str> = third_party().map(|i| i.entry.id.as_str()).collect();
    assert_eq!(ids, ["youtube-player", "youtube-poster-first"]);
    assert!(!widgets().any(|w| w.entry.kind == Kind::ThirdParty), "a third-party feature isn't a widget");
    for item in third_party() {
        let entry = &item.entry;
        assert_eq!(entry.provider.as_deref(), Some("YouTube"));
        assert_eq!(entry.csp, ["frame-src https://www.youtube-nocookie.com"]);
        assert!(entry.terms.as_deref().is_some_and(|t| t.starts_with("https://")));
        assert!(entry.origins.iter().any(|o| o.host == "www.youtube-nocookie.com" && o.receives.contains("IP address")));
        let record = item.record.as_ref().expect("rated by a --third-party run");
        assert!(record.letters.contains('T'), "{}: it contacts another origin", entry.id);
        for seen in &record.origins {
            assert!(entry.origins.iter().any(|o| &o.host == seen), "{}: the run saw {seen}, which the entry lists", entry.id);
        }
    }
}

#[test]
fn a_records_age_is_said_in_days_and_goes_stale_after_ninety() {
    let item = get("youtube-player").expect("the entry");
    let rated = item.record.as_ref().map(|r| r.date.clone()).expect("a record");
    let then = day(&rated);
    let on = |n: i64| then + chrono::Duration::days(n);
    assert_eq!(rated_ago(item, on(0)).as_deref(), Some("rated today"));
    assert_eq!(rated_ago(item, on(1)).as_deref(), Some("rated 1 day ago"));
    assert_eq!(rated_ago(item, on(89)).as_deref(), Some("rated 89 days ago"));
    assert_eq!(rated_ago(item, on(90)).as_deref(), Some("rated 90 days ago"));
    assert_eq!(rated_ago(item, on(91)).as_deref(), Some("rated 91 days ago; it may have changed since; re-rate it"));
    assert_eq!(days_old(&rated, then - chrono::Duration::days(3)), Some(0), "a date in the future is 0 days old");
    assert_eq!(days_old("not a date", then), None);
    // Records of other kinds don't age, however old.
    let card = get("card").expect("a widget");
    assert_eq!(rated_ago(card, on(1000)), None);
    assert!(widget_row(item).contains(" \u{2014} AS"), "{}", widget_row(item));
}

#[test]
fn a_video_rates_as_the_entry_of_the_way_it_loads_and_a_site_rating_names_it() {
    assert_eq!(element_id(&video(VideoLoad::Player).tag), Some("youtube-player"));
    assert_eq!(element_id(&video(VideoLoad::PosterFirst).tag), Some("youtube-poster-first"));
    let site = page_with(vec![video(VideoLoad::PosterFirst)]);
    let one = rate_element(&site, 0, &[0, 1]).expect("a rating");
    let entry = get("youtube-poster-first").expect("entry").rating();
    assert_eq!((one.rating.a, one.rating.s), (entry.a, entry.s));
    assert!(one.rating.letters.t, "it contacts another origin");
    let rated = rate_site(&site);
    let by = rated.rated.s_by.expect("the part that sets the security digit");
    assert!(matches!(&by.kind, PartKind::Element { id } if id == "youtube-poster-first"), "{by:?}");
    assert_eq!(by.tag, Some(video(VideoLoad::PosterFirst).tag));
}

#[test]
fn nothing_in_the_catalogue_places_a_third_party_feature() {
    let site = page_with(vec![]);
    for item in third_party() {
        let why = place(item, &site, 0).expect_err("refused").to_string();
        assert_eq!(why, "Third-party features are added in WebCraft's window");
    }
}
