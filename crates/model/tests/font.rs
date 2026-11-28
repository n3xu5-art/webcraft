//! The rules for fonts, text properties and the light/dark switch (`docs/design.md` §13).

use webcraft_model::{Case, Font, Generic, family_ok, font_format, font_src_ok, remember_ok};

#[test]
fn family_names_are_plain_names() {
    for good in ["Barlow", "Barlow Condensed", "IBM Plex Mono", "Saira Stencil One", "Noto Sans CJK SC"] {
        assert_eq!(family_ok(good), Ok(()), "{good}");
    }
    for bad in ["", " Barlow", "Barlow ", "a\"b", "a'b", "a;b", "a,b", "a{b", "a<b", "a\\b", "a\nb", "serif", "Sans-Serif", "inherit", "revert-layer"]
    {
        assert!(family_ok(bad).is_err(), "{bad:?}");
    }
    assert!(family_ok(&"x".repeat(65)).is_err());
}

#[test]
fn a_stack_quotes_families_and_ends_in_its_generic() {
    let font = Font {
        id: "head".into(),
        name: "Head".into(),
        families: vec!["Barlow Condensed".into(), "Arial Narrow".into()],
        generic: Generic::SansSerif,
        files: vec![],
    };
    assert_eq!(font.css(), "\"Barlow Condensed\", \"Arial Narrow\", sans-serif");
    let bare = Font { families: vec![], generic: Generic::UiMonospace, ..font };
    assert_eq!(bare.css(), "ui-monospace");
}

#[test]
fn font_files_are_paths_in_the_site_folder() {
    for good in ["fonts/Barlow-400.woff2", "Barlow.ttf", "a/b/c.otf", "x.WOFF"] {
        assert_eq!(font_src_ok(good), Ok(()), "{good}");
    }
    for bad in [
        "",
        "https://fonts.example/a.woff2",
        "//cdn/a.woff2",
        "/fonts/a.woff2",
        "../a.woff2",
        "a//b.woff2",
        "a.svg",
        "a b.woff2",
        "a\").woff2",
        "data:font/woff2;base64,AA",
    ] {
        assert!(font_src_ok(bad).is_err(), "{bad:?}");
    }
    assert_eq!(font_format("a.ttf"), Some("truetype"));
    assert_eq!(font_format("a.woff2"), Some("woff2"));
}

#[test]
fn a_remember_key_is_safe_in_a_script_string() {
    for good in ["site:theme", "a.b-c_d", "x"] {
        assert_eq!(remember_ok(good), Ok(()), "{good}");
    }
    for bad in ["", "a b", "a\"b", "a\\b", "</script>", &"k".repeat(65)] {
        assert!(remember_ok(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn case_is_applied_for_showing_only() {
    assert_eq!(Case::Upper.apply("Drawn to spec"), "DRAWN TO SPEC");
    assert_eq!(Case::Lower.apply("Drawn"), "drawn");
    assert_eq!(Case::Capitalize.apply("drawn to  spec"), "Drawn To  Spec");
    assert_eq!(Case::AsWritten.apply("dRawn"), "dRawn");
}
