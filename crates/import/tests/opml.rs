//! #203f: OPML outlines in and out (`docs/design.md` §37.5). A subscription list reads as a nested list of links and writes back
//! unchanged; hostile files are refused, never followed.

use webcraft_import::opml::{FEED_LINK, FEED_WORD, PAGE_LINK, read_opml, write_opml};
use webcraft_model::{Element, Href, Tag};

const SUBSCRIPTIONS: &str = include_str!("opml/subscriptions.opml");

fn href(el: &Element) -> Option<&str> {
    match &el.tag {
        Tag::A { href: Href::Url(url) } => Some(url),
        _ => None,
    }
}

/// A link: its layer name, its words and its address.
type Link = (String, String, String);
/// An item: its words, its links, and the items of a list inside it.
type Item = (Option<String>, Vec<Link>, Vec<String>);

/// Each item of a list.
fn shape(list: &Element) -> Vec<Item> {
    list.children
        .iter()
        .map(|li| {
            assert!(matches!(li.tag, Tag::Li));
            let links =
                li.children.iter().filter_map(|c| href(c).map(|h| (c.name.clone(), c.text.clone().unwrap_or_default(), h.to_owned()))).collect();
            let inner = li.children.iter().filter(|c| matches!(c.tag, Tag::Ul)).flat_map(|ul| &ul.children).map(|li| format!("{li:?}")).collect();
            (li.text.clone(), links, inner)
        })
        .collect()
}

#[test]
fn a_subscription_list_reads_as_a_nested_list_of_links() {
    let outline = read_opml(SUBSCRIPTIONS.as_bytes()).expect("reads");
    assert_eq!(outline.title.as_deref(), Some("Podcast subscriptions"));
    assert!(matches!(outline.list.tag, Tag::Ul));
    let top = shape(&outline.list);
    assert_eq!(top.len(), 2);
    assert_eq!((top[0].0.as_deref(), top[0].2.len(), top[1].0.as_deref(), top[1].2.len()), (Some("feeds"), 3, Some("Reading"), 2));
    let feeds = &outline.list.children[0].children.iter().find(|c| matches!(c.tag, Tag::Ul)).expect("a list inside").clone();
    let link = |name: &str, words: &str, url: &str| (name.to_owned(), words.to_owned(), url.to_owned());
    assert_eq!(
        shape(feeds).into_iter().map(|(_, links, _)| links).collect::<Vec<_>>(),
        [
            vec![
                link(PAGE_LINK, "The Quiet Hour", "https://audio.example.org/quiet/"),
                link(FEED_LINK, FEED_WORD, "https://audio.example.org/quiet/feed.xml")
            ],
            vec![link(FEED_LINK, "Night Shift Radio & Friends", "https://nightshift.example.net/rss")],
            vec![
                link(PAGE_LINK, "Garden Notes", "https://garden.example.com/"),
                link(FEED_LINK, FEED_WORD, "https://garden.example.com/podcast.rss")
            ],
        ]
    );
    let reading = outline.list.children[1].children.iter().find(|c| matches!(c.tag, Tag::Ul)).expect("a list inside");
    // A link outline's `url` is its page; an outline with no address is its words.
    assert_eq!(shape(reading)[0].1, [link(PAGE_LINK, "A blog with no feed", "https://words.example.org/")]);
    assert_eq!(shape(reading)[1].0.as_deref(), Some("Just a note"));
    // What a list item can't keep is said once, by name: the category, not each `title` or `type`.
    assert_eq!(outline.not_kept.len(), 1, "{:?}", outline.not_kept);
    assert!(outline.not_kept[0].0.contains("category"), "{:?}", outline.not_kept);
}

#[test]
fn a_list_written_out_reads_back_unchanged() {
    let outline = read_opml(SUBSCRIPTIONS.as_bytes()).expect("reads");
    let written = write_opml(&outline.list, "Podcast subscriptions").expect("a list");
    assert!(written.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<opml version=\"2.0\">"), "{written}");
    assert!(written.contains("type=\"rss\" xmlUrl=\"https://nightshift.example.net/rss\""), "{written}");
    assert!(written.contains("text=\"Night Shift Radio &amp; Friends\""), "{written}");
    let again = read_opml(written.as_bytes()).expect("reads back");
    assert_eq!(again.list, outline.list);
    assert_eq!(again.title.as_deref(), Some("Podcast subscriptions"));
    assert!(again.not_kept.is_empty(), "{:?}", again.not_kept);
    // Written again, it is the same file.
    assert_eq!(write_opml(&again.list, "Podcast subscriptions"), Some(written));
}

#[test]
fn only_a_list_is_written() {
    assert_eq!(write_opml(&Element::new(Tag::P, "Words"), "x"), None);
    let empty = write_opml(&Element::new(Tag::Ol, "Steps"), "x").expect("an empty list is an empty outline");
    assert!(read_opml(empty.as_bytes()).expect("reads").list.children.is_empty());
}

#[test]
fn deep_nesting_reads_without_recursion_and_past_the_limit_is_refused() {
    let nested = |depth: usize| {
        let mut s = String::from("<opml version=\"2.0\"><body>");
        s.push_str(&"<outline text=\"a\">".repeat(depth));
        s.push_str(&"</outline>".repeat(depth));
        s.push_str("</body></opml>");
        s
    };
    // The deepest craft-xml reads: the root and body are two of its 256 levels.
    let outline = read_opml(nested(254).as_bytes()).expect("reads");
    let (mut depth, mut at) = (0, &outline.list);
    while let Some(inner) = at.children.first().and_then(|li| li.children.iter().find(|c| matches!(c.tag, Tag::Ul))) {
        depth += 1;
        at = inner;
    }
    assert_eq!(depth, 253);
    assert_eq!(read_opml(write_opml(&outline.list, "deep").expect("a list").as_bytes()).expect("reads back").list, outline.list);
    let err = read_opml(nested(300).as_bytes()).expect_err("too deep");
    assert!(err.to_string().starts_with("it isn't XML that can be read"), "{err}");
}

#[test]
fn hostile_and_wrong_files_are_refused_with_a_sentence() {
    let huge = format!("<opml><body>{}</body></opml>", "<outline text=\"spam\"/>".repeat(200_000));
    assert!(huge.len() > 4 * 1024 * 1024);
    assert!(read_opml(huge.as_bytes()).expect_err("too big").to_string().contains("outline_bytes"));
    let entities = "<?xml version=\"1.0\"?><!DOCTYPE opml [<!ENTITY a \"aaaaaaaaaa\"><!ENTITY b \"&a;&a;&a;&a;&a;\">]><opml><body><outline text=\"&b;\"/></body></opml>";
    assert!(read_opml(entities.as_bytes()).is_err(), "a DOCTYPE is refused, so no entity is expanded");
    for (file, says) in [
        ("<rss version=\"2.0\"><channel/></rss>", "not an OPML outline"),
        ("<opml version=\"2.0\"><head/></opml>", "no body"),
        ("not xml at all <", "isn't XML"),
    ] {
        let err = read_opml(file.as_bytes()).expect_err(says);
        assert!(err.to_string().contains(says), "{err}");
    }
    // An address that would run code is dropped and said; the outline keeps its words.
    let odd = read_opml(b"<opml><body><outline text=\"x\" htmlUrl=\"JavaScript:alert(1)\"/><outline text=\"y\"><p/></outline></body></opml>")
        .expect("reads");
    assert_eq!((odd.list.children[0].text.as_deref(), odd.list.children[0].children.len()), (Some("x"), 0));
    assert!(odd.not_kept.iter().any(|(what, _)| what.contains("would run code")), "{:?}", odd.not_kept);
    assert!(odd.not_kept.iter().any(|(what, _)| what.contains("\"p\"")), "{:?}", odd.not_kept);
}
