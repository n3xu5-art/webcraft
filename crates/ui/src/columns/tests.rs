//! Kept in a file of their own: the strings test reads the literals of `src/*.rs` and these are
//! test input, not words a person reads.

use super::*;

#[test]
fn reads_fr_px_and_auto() {
    assert_eq!(parse("1fr 1fr 200px auto"), Ok(vec![Track::Fr(1.0), Track::Fr(1.0), Track::Px(200.0), Track::Auto]));
    assert_eq!(parse("1fr 2fr"), Ok(vec![Track::Fr(1.0), Track::Fr(2.0)]));
    assert_eq!(parse("  0.5fr \t 12.5px\n"), Ok(vec![Track::Fr(0.5), Track::Px(12.5)]));
    assert_eq!(parse("0px"), Ok(vec![Track::Px(0.0)]));
}

#[test]
fn refuses_what_is_not_a_size() {
    for bad in ["2em", "fr", "px", "-1fr", "1.fr.", "nanfr", "inffr", "infpx", "auto2", "1 fr", "AUTO", "1FR", "10"] {
        let result = parse(bad);
        assert!(matches!(result, Err(ColumnsError::BadSize(_))), "{bad:?} gave {result:?}");
    }
    assert_eq!(parse("1fr 2em auto"), Err(ColumnsError::BadSize("2em".into())), "names the first bad word");
}

#[test]
fn needs_one_column_and_allows_twelve() {
    assert_eq!(parse(""), Err(ColumnsError::Empty));
    assert_eq!(parse("   "), Err(ColumnsError::Empty));
    assert_eq!(parse(&["1fr"; 12].join(" ")).map(|t| t.len()), Ok(12));
    assert_eq!(parse(&["1fr"; 13].join(" ")), Err(ColumnsError::TooMany));
}

#[test]
fn shows_tracks_the_way_they_are_typed() {
    let tracks = [Track::Fr(1.0), Track::Fr(1.5), Track::Px(200.0), Track::Auto];
    assert_eq!(format(&tracks), "1fr 1.5fr 200px auto");
    assert_eq!(parse(&format(&tracks)), Ok(tracks.to_vec()), "what it shows reads back the same");
    assert_eq!(format(&[]), "");
}
