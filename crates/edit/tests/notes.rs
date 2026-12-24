//! A reader's notes read back as proposals (`docs/design.md` §14.4, WC-16c): every refusal, the newest-wins rule,
//! what a file is by its first bytes, matching to the page, the proposals as commands with one undo each, and a
//! property test that reading never panics and refuses exactly what breaks a limit.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use proptest::prelude::*;
use serde_json::{Value, json};
use webcraft_edit::notes::{self, Kind, OpenNotes, Proposal, State, read_snapshot};
use webcraft_edit::{Command, Document};
use webcraft_model::{Alt, Element, Page, ReviewMark, Role, Site, Tag, Theme};

const PNG: &[u8] = b"\x89PNG\r\n\x1a\nrest of a picture";

fn data_url(mime: &str, bytes: &[u8]) -> String {
    format!("data:{mime};base64,{}", STANDARD.encode(bytes))
}

fn marked(mut el: Element, mark: ReviewMark) -> Element {
    el.review = Some(mark);
    el
}

/// One page, "index": a blank, a question, a section with a comment button, a slot on an image, a slot on a box.
fn site() -> Site {
    let main = Element::new(Tag::Main, "Page").with_children(vec![
        marked(
            Element::new(Tag::Heading(1), "Headline").with_text("Placeholder"),
            ReviewMark::Fill { id: "headline".into(), label: "Headline".into() },
        ),
        marked(Element::new(Tag::Div, "Question"), ReviewMark::Ask { id: "name".into(), question: "What do you call it?".into() }),
        marked(Element::new(Tag::Section, "Hero"), ReviewMark::Note { label: "Hero".into() }),
        marked(
            Element::new(Tag::Img { src: "old.png".into(), alt: Alt::Decorative }, "Cover"),
            ReviewMark::Slot { id: "cover".into(), label: "Cover picture".into(), ratio: None },
        ),
        marked(Element::new(Tag::Div, "Gallery"), ReviewMark::Slot { id: "gallery".into(), label: "Gallery picture".into(), ratio: None }),
    ]);
    Site {
        style_island: None,
        fonts: Vec::new(),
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
        name: "Chairs".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Home".into(),
            body: vec![main],
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        }],
        breakpoints: Vec::new(),
        tokens: Vec::new(),
        theme: Theme::default(),
    }
}

fn snapshot(sent_at: &str, name: &str) -> Value {
    json!({
        "format": "webcraft-review-notes", "version": 1, "site": "chairs", "page": "index", "sentAt": sent_at, "name": name,
        "general": "", "fills": {}, "answers": {}, "notes": {}, "uploads": []
    })
}

fn read(value: &Value) -> Result<notes::Snapshot, String> {
    read_snapshot(&value.to_string())
}

fn open(values: &[Value]) -> OpenNotes {
    let mut open = OpenNotes::new();
    for value in values {
        open.add(read(value).expect("a good snapshot")).expect("room");
    }
    open
}

#[test]
fn every_refusal_is_a_sentence() {
    let good = snapshot("2026-11-28T10:00:00Z", "Ana");
    assert!(read(&good).is_ok());
    let with = |key: &str, value: Value| {
        let mut v = good.clone();
        v[key] = value;
        v
    };
    let big = "x".repeat(notes::MAX_TEXT + 1);
    let refused: Vec<(&str, String)> = vec![
        ("not json", "this is not json".to_owned()),
        ("a number", "3".to_owned()),
        ("another format", with("format", json!("something-else")).to_string()),
        ("no format", json!({"version": 1}).to_string()),
        ("version 2", with("version", json!(2)).to_string()),
        ("version text", with("version", json!("1")).to_string()),
        ("a missing field", {
            let mut v = good.clone();
            v.as_object_mut().expect("object").remove("fills");
            v.to_string()
        }),
        ("a site with capitals", with("site", json!("Chairs")).to_string()),
        ("an empty page", with("page", json!("")).to_string()),
        ("a bad date", with("sentAt", json!("yesterday")).to_string()),
        ("a long name", with("name", json!(big.clone())).to_string()),
        ("long general words", with("general", json!(big.clone())).to_string()),
        ("a long fill", with("fills", json!({"headline": big.clone()})).to_string()),
        ("a bad fill id", with("fills", json!({"Head Line": "x"})).to_string()),
        ("an empty label", with("notes", json!({"": "x"})).to_string()),
        ("a long label", with("notes", json!({"l".repeat(notes::MAX_LABEL + 1): "x"})).to_string()),
        ("too many fills", with("fills", Value::Object((0..=notes::MAX_ENTRIES).map(|i| (format!("f{i}"), json!("x"))).collect())).to_string()),
        (
            "too many files",
            with("uploads", Value::Array((0..=notes::MAX_UPLOADS).map(|_| json!({"name": "a", "note": "", "key": "k"})).collect())).to_string(),
        ),
        ("a file with neither", with("uploads", json!([{"name": "a", "note": ""}])).to_string()),
        ("a file with both", with("uploads", json!([{"name": "a", "note": "", "key": "k", "data": "data:,"}])).to_string()),
        ("a file without a name", with("uploads", json!([{"name": "", "note": "", "key": "k"}])).to_string()),
        ("a file with a bad slot", with("uploads", json!([{"name": "a", "note": "", "key": "k", "slot": "A B"}])).to_string()),
        ("data that is no data URL", with("uploads", json!([{"name": "a", "note": "", "data": "http://x"}])).to_string()),
        ("an empty key", with("uploads", json!([{"name": "a", "note": "", "key": ""}])).to_string()),
        ("over 40 MB", "x".repeat(notes::MAX_FILE_BYTES + 1)),
    ];
    for (what, text) in refused {
        let why = read_snapshot(&text).expect_err(what);
        assert!(why.ends_with('.') && why.len() > 20, "{what}: {why}");
    }
}

#[test]
fn a_data_url_over_the_cap_is_refused() {
    let url = format!("data:image/png;base64,{}", "A".repeat(notes::MAX_DATA));
    let v = {
        let mut v = snapshot("2026-11-28T10:00:00Z", "");
        v["uploads"] = json!([{"name": "a.png", "note": "", "data": url}]);
        v
    };
    assert!(read(&v).expect_err("over the cap").contains("data URL of at most 35 MB"));
}

#[test]
fn a_file_that_cannot_be_decoded_is_listed_not_refused() {
    let mut v = snapshot("2026-11-28T10:00:00Z", "Ana");
    v["uploads"] = json!([
        {"name": "a.png", "note": "n", "slot": "cover", "data": "data:image/png;base64,!!!"},
        {"name": "b.png", "note": "n", "slot": "cover", "data": "data:image/png,plain"}
    ]);
    let items = open(&[v]).items(&site());
    assert_eq!(items.len(), 2);
    for item in items {
        assert!(matches!(item.state, State::Unplaced(_)), "{item:?}");
        assert!(item.proposal.is_none());
    }
}

#[test]
fn the_newest_snapshot_of_a_page_and_reader_wins() {
    let mut old = snapshot("2026-11-28T09:00:00Z", "Ana");
    old["fills"] = json!({"headline": "Old words"});
    let mut new = snapshot("2026-11-28T10:00:00+00:00", "Ana");
    new["fills"] = json!({"headline": "New words"});
    let other = {
        let mut v = snapshot("2026-11-28T08:00:00Z", "Ben");
        v["fills"] = json!({"headline": "Ben's words"});
        v
    };
    // In either order of opening, and with an offset that names the same moment later.
    for order in [[old.clone(), new.clone(), other.clone()], [new.clone(), old.clone(), other.clone()]] {
        let mut o = OpenNotes::new();
        let added: Vec<_> = order.iter().map(|v| o.add(read(v).expect("good")).expect("room")).collect();
        assert_eq!(o.len(), 2, "{added:?}");
        let words: Vec<String> = o.items(&site()).into_iter().map(|i| i.words).collect();
        assert_eq!(words, ["New words", "Ben's words"]);
    }
    // The same moment: the one opened later.
    let a = {
        let mut v = snapshot("2026-11-28T10:00:00Z", "Cy");
        v["fills"] = json!({"headline": "first"});
        v
    };
    let b = {
        let mut v = snapshot("2026-11-28T11:00:00+01:00", "Cy");
        v["fills"] = json!({"headline": "second"});
        v
    };
    let words: Vec<String> = open(&[a, b]).items(&site()).into_iter().map(|i| i.words).collect();
    assert_eq!(words, ["second"]);
}

#[test]
fn a_file_is_what_its_first_bytes_say() {
    use notes::FileKind;
    assert_eq!(FileKind::of(PNG), FileKind::Png);
    assert_eq!(FileKind::of(&[0xFF, 0xD8, 0xFF, 0xE0]), FileKind::Jpeg);
    assert_eq!(FileKind::of(b"GIF89a.."), FileKind::Gif);
    assert_eq!(FileKind::of(b"RIFF\0\0\0\0WEBPVP8 "), FileKind::Webp);
    assert_eq!(FileKind::of(b"\0\0\0\x1cftypavif\0\0"), FileKind::Avif);
    assert_eq!(FileKind::of(b"\0\0\0\x1cftypisom\0\0"), FileKind::Mp4);
    assert_eq!(FileKind::of(b"\0\0\0\x1cftypheic\0\0"), FileKind::Other);
    assert_eq!(FileKind::of(b"\x1a\x45\xdf\xa3\x01\0\0\0\x42\x82\x84webm"), FileKind::Webm);
    assert_eq!(FileKind::of(b"\x1a\x45\xdf\xa3\x01\0\0\0\x42\x82\x88matroska"), FileKind::Other);
    assert_eq!(FileKind::of(b"<!doctype html><title>x</title>"), FileKind::Other);
    assert_eq!(FileKind::of(b""), FileKind::Other);
    assert_eq!(FileKind::of(b"\0\0\0"), FileKind::Other);
}

#[test]
fn a_png_that_claims_to_be_a_jpeg_is_a_png_and_a_page_called_png_is_not_placed() {
    let mut v = snapshot("2026-11-28T10:00:00Z", "Ana");
    v["uploads"] = json!([
        {"name": "x.jpg", "note": "mine", "slot": "cover", "data": data_url("image/jpeg", PNG)},
        {"name": "x.png", "note": "oops", "slot": "gallery", "data": data_url("image/png", b"<html><body>hi</body></html>")}
    ]);
    let items = open(&[v]).items(&site());
    let cover = items.iter().find(|i| i.layer == "Cover").expect("cover");
    assert_eq!(cover.file.as_ref().map(|f| f.kind), Some(notes::FileKind::Png));
    let Some(Proposal::Photo { file, .. }) = &cover.proposal else { panic!("a photo proposal") };
    assert_eq!(file.extension, "png");
    let gallery = items.iter().find(|i| i.layer == "Gallery").expect("gallery");
    assert!(gallery.proposal.is_none());
    assert!(matches!(gallery.state, State::Unplaced(_)));
}

#[test]
fn each_kind_of_note_matches_its_element_and_what_is_gone_is_listed() {
    let mut v = snapshot("2026-11-28T10:00:00Z", "Ana");
    v["general"] = json!("Lovely work.");
    v["fills"] = json!({"headline": "Pages you keep", "gone-blank": "Lost words", "empty": "  "});
    v["answers"] = json!({"name": "Chairs for all", "gone-ask": "Lost answer"});
    v["notes"] = json!({"Hero": "Bigger please", "Footer": "Lost comment"});
    v["uploads"] = json!([
        {"name": "a.png", "note": "for the cover", "slot": "cover", "data": data_url("image/png", PNG)},
        {"name": "b.png", "note": "slot is gone", "slot": "nowhere", "data": data_url("image/png", PNG)},
        {"name": "c.pdf", "note": "no slot", "data": data_url("application/pdf", b"%PDF-1.7")},
        {"name": "d.png", "note": "host has it", "slot": "gallery", "key": "k/d"}
    ]);
    let items = open(&[v]).items(&site());
    let by = |kind: Kind| items.iter().filter(|i| i.kind == kind).collect::<Vec<_>>();
    // Blanks: the matched one with a proposal, the lost one listed, the empty one not.
    let blanks = by(Kind::Blank);
    assert_eq!(blanks.len(), 2);
    assert_eq!((blanks[0].layer.as_str(), blanks[0].path.clone(), &blanks[0].state), ("Headline", Some(vec![0, 0]), &State::Open));
    assert!(matches!(blanks[0].proposal, Some(Proposal::Text { .. })));
    assert_eq!((blanks[1].state.clone(), blanks[1].words.as_str(), blanks[1].proposal.is_none()), (State::Gone, "Lost words", true));
    // Answers and comments have no proposal.
    let answers = by(Kind::Answer);
    assert_eq!((answers.len(), answers[0].layer.as_str(), answers[1].state.clone()), (2, "What do you call it?", State::Gone));
    assert!(answers.iter().all(|a| a.proposal.is_none()));
    let comments = by(Kind::Comment);
    assert_eq!((comments.len(), comments[0].layer.as_str(), comments[1].layer.as_str()), (2, "Hero", "Footer"));
    // Files: the photo proposes, the lost slot is listed, the one with no slot is a file, the hosted one waits.
    let photos = by(Kind::Photo);
    assert_eq!(photos.len(), 3);
    assert!(photos.iter().any(|p| p.proposal.is_some() && p.layer == "Cover"));
    assert!(photos.iter().any(|p| p.state == State::Gone && p.layer == "nowhere"));
    assert!(photos.iter().any(|p| p.state == State::Waiting && p.words == "host has it" && p.proposal.is_none()));
    assert!(matches!(by(Kind::File)[0].state, State::Unplaced(_)));
    // The sender and the general comments are one item for the page as a whole.
    let general = by(Kind::General);
    assert_eq!((general.len(), general[0].words.as_str(), general[0].sender.as_str()), (1, "Lovely work.", "Ana"));
    // Ids are unique.
    let mut ids: Vec<&str> = items.iter().map(|i| i.id.as_str()).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), items.len());
}

#[test]
fn a_page_that_is_not_in_the_site_lists_everything_as_gone() {
    let mut v = snapshot("2026-11-28T10:00:00Z", "Ana");
    v["page"] = json!("elsewhere");
    v["fills"] = json!({"headline": "Words"});
    let items = open(&[v]).items(&site());
    assert_eq!(items.len(), 1, "the blank");
    assert!(items.iter().filter(|i| i.kind == Kind::Blank).all(|i| i.state == State::Gone && i.proposal.is_none()));
}

#[test]
fn two_sections_with_one_label_share_a_comment_on_the_first_and_say_so() {
    let mut site = site();
    site.pages[0].body[0].children.push(marked(Element::new(Tag::Section, "Hero again"), ReviewMark::Note { label: "Hero".into() }));
    let mut v = snapshot("2026-11-28T10:00:00Z", "");
    v["notes"] = json!({"Hero": "Both"});
    let items = open(&[v]).items(&site);
    assert_eq!(items.len(), 1);
    assert_eq!((items[0].layer.as_str(), items[0].path.clone()), ("Hero", Some(vec![0, 2])));
    assert!(items[0].warning.as_deref().is_some_and(|w| w.contains("2 sections share")));
}

#[test]
fn accepting_a_blank_changes_the_text_with_one_undo_and_it_is_not_listed_again() {
    let mut v = snapshot("2026-11-28T10:00:00Z", "Ana");
    v["fills"] = json!({"headline": "Pages you keep"});
    let o = open(&[v]);
    let mut doc = Document::new(site());
    let item = o.items(doc.site()).remove(0);
    let command = item.proposal.as_ref().and_then(|p| p.command("")).expect("a command");
    assert!(matches!(command, Command::SetText { .. }));
    doc.apply(command).expect("applies");
    assert_eq!(doc.site().pages[0].body[0].children[0].text.as_deref(), Some("Pages you keep"));
    assert!(o.items(doc.site()).is_empty(), "a done blank is not listed");
    assert!(doc.undo());
    assert_eq!(doc.site().pages[0].body[0].children[0].text.as_deref(), Some("Placeholder"));
    assert_eq!(o.items(doc.site()).len(), 1, "undone, it is open again");
}

fn photo_snapshot(slot: &str) -> Value {
    let mut v = snapshot("2026-11-28T10:00:00Z", "Ana");
    v["uploads"] = json!([{"name": "me.png", "note": "n", "slot": slot, "data": data_url("image/png", PNG)}]);
    v
}

#[test]
fn accepting_a_photo_on_an_image_sets_its_source_and_alt_text_in_one_step() {
    let o = open(&[photo_snapshot("cover")]);
    let mut doc = Document::new(site());
    let item = o.items(doc.site()).remove(0);
    let proposal = item.proposal.expect("a proposal");
    let file = proposal.file().expect("a file");
    assert!(file.stem.starts_with("cover-") && file.extension == "png", "{}", file.stem);
    let saved = format!("images/{}.{}", file.stem, file.extension);
    doc.apply(proposal.command(&saved).expect("a command")).expect("applies");
    let cover = &doc.site().pages[0].body[0].children[3];
    // The image was decorative, which is not alt text: the slot's label is.
    assert_eq!(cover.tag, Tag::Img { src: saved.clone(), alt: Alt::Text("Cover picture".into()) });
    assert!(o.items(doc.site()).is_empty(), "the slot shows the file, so it is done");
    // A saved name that had to be numbered is the same file.
    let numbered = format!("images/{}-2.png", file.stem);
    doc.undo();
    let item = o.items(doc.site()).remove(0);
    doc.apply(item.proposal.expect("again").command(&numbered).expect("command")).expect("applies");
    assert!(o.items(doc.site()).is_empty());
    assert!(doc.undo() && doc.site().pages[0].body[0].children[3].tag == Tag::Img { src: "old.png".into(), alt: Alt::Decorative });
}

#[test]
fn an_image_that_already_has_alt_text_keeps_it() {
    let mut s = site();
    s.pages[0].body[0].children[3].tag = Tag::Img { src: "old.png".into(), alt: Alt::Text("A red chair".into()) };
    let o = open(&[photo_snapshot("cover")]);
    let mut doc = Document::new(s);
    let proposal = o.items(doc.site()).remove(0).proposal.expect("proposal");
    doc.apply(proposal.command("images/x.png").expect("command")).expect("applies");
    assert_eq!(doc.site().pages[0].body[0].children[3].tag, Tag::Img { src: "images/x.png".into(), alt: Alt::Text("A red chair".into()) });
}

#[test]
fn accepting_a_photo_on_a_box_adds_an_image_as_its_first_child() {
    let o = open(&[photo_snapshot("gallery")]);
    let mut doc = Document::new(site());
    let proposal = o.items(doc.site()).remove(0).proposal.expect("proposal");
    let saved = format!("images/{}.png", proposal.file().expect("file").stem);
    doc.apply(proposal.command(&saved).expect("command")).expect("applies");
    let gallery = &doc.site().pages[0].body[0].children[4];
    assert_eq!(gallery.children.len(), 1);
    assert_eq!(gallery.children[0].tag, Tag::Img { src: saved, alt: Alt::Text("Gallery picture".into()) });
    assert!(o.items(doc.site()).is_empty());
    assert!(doc.undo());
    assert!(doc.site().pages[0].body[0].children[4].children.is_empty());
}

#[test]
fn a_video_proposes_only_saving_and_says_it_is_not_placed() {
    let mut v = snapshot("2026-11-28T10:00:00Z", "Ana");
    v["uploads"] = json!([{"name": "clip.mp4", "note": "n", "slot": "gallery", "data": data_url("video/mp4", b"\0\0\0\x1cftypisom\0\0\0\0")}]);
    let items = open(&[v]).items(&site());
    let Some(proposal @ Proposal::Video { file }) = &items[0].proposal else { panic!("a video proposal") };
    assert_eq!(file.extension, "mp4");
    assert!(proposal.command("images/clip.mp4").is_none(), "nothing in the site changes");
    assert!(items[0].warning.as_deref().is_some_and(|w| w.contains("no video element")));
}

#[test]
fn dismissed_notes_stay_dismissed_until_they_say_something_else() {
    let mut v = snapshot("2026-11-28T10:00:00Z", "Ana");
    v["answers"] = json!({"name": "Chairs"});
    let mut o = open(&[v.clone()]);
    let item = o.items(&site()).remove(0);
    let before = o.version();
    o.dismiss(&item);
    assert!(o.version() > before);
    assert!(o.items(&site()).is_empty());
    // The same words sent again: still dismissed, and the id is the same.
    o.add(read(&v).expect("good")).expect("room");
    assert!(o.items(&site()).is_empty());
    // New words from the same reader are a new note with the same id.
    v["sentAt"] = json!("2026-11-28T12:00:00Z");
    v["answers"] = json!({"name": "Chairs, and tables"});
    o.add(read(&v).expect("good")).expect("room");
    let again = o.items(&site());
    assert_eq!(again.len(), 1);
    assert_eq!(again[0].id, item.id);
}

#[test]
fn note_ids_are_stable_between_listings_and_between_openings() {
    let mut v = snapshot("2026-11-28T10:00:00Z", "Ana");
    v["fills"] = json!({"headline": "Words"});
    v["notes"] = json!({"Hero": "Bigger"});
    v["uploads"] = json!([{"name": "a.png", "note": "n", "slot": "cover", "data": data_url("image/png", PNG)}]);
    let ids = |o: &OpenNotes| o.items(&site()).into_iter().map(|i| i.id).collect::<Vec<_>>();
    let first = ids(&open(&[v.clone()]));
    assert_eq!(first, ids(&open(&[v.clone()])));
    assert_eq!(first.len(), 3);
    assert!(first.iter().all(|id| id.is_ascii() && !id.contains(' ')), "{first:?}");
    // Another reader's notes on the same blank are another note.
    let mut w = v.clone();
    w["name"] = json!("Ben");
    assert_eq!(ids(&open(&[v, w])).len(), 6);
}

#[test]
fn a_handed_over_site_refuses_a_fill_on_a_locked_element_with_its_sentence() {
    let mut s = site();
    s.handover = true;
    s.pages[0].body[0].children[0].role = Role::Locked;
    let mut v = snapshot("2026-11-28T10:00:00Z", "Ana");
    v["fills"] = json!({"headline": "Words"});
    let o = open(&[v]);
    let mut doc = Document::new(s);
    let proposal = o.items(doc.site()).remove(0).proposal.expect("a proposal is still offered");
    let why = doc.apply(proposal.command("").expect("command")).expect_err("refused");
    assert!(why.to_string().contains("designer"), "{why}");
    assert_eq!(doc.site().pages[0].body[0].children[0].text.as_deref(), Some("Placeholder"));
}

#[test]
fn too_many_pictures_open_at_once_is_refused() {
    let big = |name: &str| {
        let mut bytes = PNG.to_vec();
        bytes.resize(24_000_000, 7);
        let mut v = snapshot("2026-11-28T10:00:00Z", name);
        v["uploads"] = json!([{"name": "a.png", "note": "n", "slot": "cover", "data": data_url("image/png", &bytes)}]);
        read(&v).expect("good")
    };
    let mut o = OpenNotes::new();
    for i in 0..8 {
        o.add(big(&format!("reader {i}"))).expect("room");
    }
    assert!(o.add(big("one more")).expect_err("no room").contains("200 MB"));
    assert_eq!(o.len(), 8);
}

// ---------------------------------------------------------------------------------------------------------
// Property tests

fn text(max: usize) -> impl Strategy<Value = String> {
    proptest::collection::vec(prop_oneof![Just('a'), Just('é'), Just('字'), Just('\n'), Just(' '), Just('"')], 0..=max.min(40))
        .prop_map(|chars| chars.into_iter().collect())
}

fn ids() -> impl Strategy<Value = String> {
    "[a-z0-9-]{1,64}"
}

fn within_limits() -> impl Strategy<Value = Value> {
    (
        "[a-z0-9-]{1,64}",
        "[a-z0-9-]{1,255}",
        text(20_000),
        text(20_000),
        proptest::collection::btree_map(ids(), text(20_000), 0..6),
        proptest::collection::btree_map(ids(), text(20_000), 0..6),
        proptest::collection::btree_map(text(500).prop_filter("label", |l| !l.is_empty()), text(20_000), 0..6),
        proptest::collection::vec((ids(), proptest::collection::vec(any::<u8>(), 0..64)), 0..4),
    )
        .prop_map(|(site, page, name, general, fills, answers, notes, files)| {
            let uploads: Vec<Value> = files
                .into_iter()
                .enumerate()
                .map(|(i, (slot, bytes))| {
                    if i % 2 == 0 {
                        json!({"name": "f", "note": "n", "slot": slot, "data": data_url("image/png", &bytes)})
                    } else {
                        json!({"name": "f", "note": "n", "key": "k"})
                    }
                })
                .collect();
            json!({
                "format": "webcraft-review-notes", "version": 1, "site": site, "page": page, "sentAt": "2026-11-28T10:00:00.5+02:00",
                "name": name, "general": general, "fills": fills, "answers": answers, "notes": notes, "uploads": uploads
            })
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// Any snapshot within the schema's limits reads, and listing it against a page never panics.
    #[test]
    fn a_snapshot_within_the_limits_reads(v in within_limits()) {
        let snapshot = read(&v).map_err(TestCaseError::fail)?;
        let mut o = OpenNotes::new();
        o.add(snapshot).map_err(TestCaseError::fail)?;
        let _ = o.items(&site());
    }

    /// Any snapshot that breaks one limit is refused, with a sentence.
    #[test]
    fn a_snapshot_outside_the_limits_is_refused(v in within_limits(), which in 0usize..8) {
        let mut v = v;
        match which {
            0 => v["version"] = json!(2),
            1 => v["format"] = json!("other"),
            2 => v["site"] = json!("A".repeat(3)),
            3 => v["page"] = json!("a".repeat(256)),
            4 => v["general"] = json!("x".repeat(20_001)),
            5 => v["fills"] = Value::Object((0..201).map(|i| (format!("f{i}"), json!("x"))).collect()),
            6 => v["uploads"] = Value::Array((0..51).map(|_| json!({"name": "a", "note": "", "key": "k"})).collect()),
            _ => v["name"] = json!("é".repeat(20_001)),
        }
        prop_assert!(read(&v).is_err());
    }

    /// Whatever the text, reading answers without panicking.
    #[test]
    fn any_text_reads_or_is_refused(text in ".{0,300}") {
        let _ = read_snapshot(&text);
    }
}

// ---------------------------------------------------------------------------------------------------------
// The sample a reviewer tries in the editor (docs/examples/wc16c)

#[test]
fn the_sample_notes_open_on_the_sample_site() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/wc16c");
    let doc = Document::open_json(&std::fs::read_to_string(dir.join("chair-co.webcraft")).expect("the sample site")).expect("opens");
    assert!(doc.problems().is_empty(), "{:?}", doc.problems());
    let mut open = OpenNotes::new();
    // The newest of Sam's two snapshots wins, whichever is opened first.
    for file in ["sam-2026-11-28.json", "sam-2026-11-27.json"] {
        let text = std::fs::read_to_string(dir.join("notes").join(file)).expect("a sample snapshot");
        open.add(read_snapshot(&text).expect("reads")).expect("room");
    }
    assert_eq!(open.len(), 1);
    let kinds: Vec<Kind> = open.items(doc.site()).iter().map(|i| i.kind).collect();
    assert_eq!(kinds, [Kind::Blank, Kind::Blank, Kind::Answer, Kind::Comment, Kind::Photo, Kind::Photo, Kind::General]);
    assert!(open.items(doc.site()).iter().filter(|i| i.kind == Kind::Photo).all(|i| i.proposal.is_some()));
}
