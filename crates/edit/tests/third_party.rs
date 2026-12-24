//! Another party comes into a site only through the designer's confirmation in the window (WC-17c): `AddThirdParty` and
//! `SetVideo` are the designer's own and the flag is never read from JSON, and `Document::apply` refuses every other command
//! whose result holds more third-party elements than the site did. Removing one is always allowed.

use serde_json::json;
use webcraft_edit::{Command, Document, EditError};
use webcraft_model::{Element, Page, Site, Tag, Theme, VideoHost, VideoLoad};

const SENTENCE: &str = "Third-party features are added in WebCraft's window";
const ID: &str = "YbJOTdZBX1g";

fn tag(load: VideoLoad) -> Tag {
    Tag::Video { host: VideoHost::YouTube, id: ID.into(), title: "A video".into(), poster: None, load }
}

fn video(load: VideoLoad) -> Element {
    Element::new(tag(load), "Video")
}

fn site(body: Vec<Element>) -> Site {
    Site {
        style_island: None,
        name: "S".into(),
        lang: "en".into(),
        pages: vec![Page {
            slug: "index".into(),
            title: "Home".into(),
            body,
            code: None,
            access: Default::default(),
            inputs: Vec::new(),
            item: None,
            feed: None,
        }],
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

fn plain() -> Document {
    Document::new(site(vec![Element::new(Tag::Main, "Main").with_children(vec![Element::new(Tag::Div, "Box")])]))
}

fn with_video() -> Document {
    Document::new(site(vec![Element::new(Tag::Main, "Main").with_children(vec![video(VideoLoad::PosterFirst)])]))
}

fn count(doc: &Document) -> usize {
    webcraft_model::third_party_count(doc.site())
}

fn refused(doc: &mut Document, command: Command) {
    let before = doc.site().clone();
    match doc.apply(command) {
        Err(EditError::ThirdParty(why)) => assert_eq!(why, SENTENCE),
        other => panic!("expected the third-party refusal, got {other:?}"),
    }
    assert_eq!(doc.site(), &before, "nothing changed");
    assert!(!doc.is_dirty());
}

fn add(designer: bool) -> Command {
    Command::AddThirdParty { parent: vec![0], index: 0, element: video(VideoLoad::Player), designer }
}

#[test]
fn the_designers_own_command_adds_one_and_it_is_one_undo_step() {
    let mut doc = plain();
    doc.apply(add(true)).expect("the designer adds a video");
    assert_eq!(count(&doc), 1);
    assert_eq!(doc.selection(), Some(&vec![0, 0]));
    assert!(doc.undo());
    assert_eq!(count(&doc), 0);
}

#[test]
fn without_the_designer_flag_it_is_refused() {
    refused(&mut plain(), add(false));
    refused(
        &mut with_video(),
        Command::SetVideo {
            path: vec![0, 0],
            host: VideoHost::YouTube,
            id: "AAAAAAAAAAA".into(),
            title: "Other".into(),
            poster: None,
            load: VideoLoad::PosterFirst,
            designer: false,
        },
    );
}

#[test]
fn the_flag_is_never_read_from_json() {
    let element = serde_json::to_value(video(VideoLoad::Player)).expect("json");
    let command: Command =
        serde_json::from_value(json!({"command": "addThirdParty", "parent": [0], "index": 0, "element": element, "designer": true})).expect("parses");
    assert!(matches!(command, Command::AddThirdParty { designer: false, .. }));
    refused(&mut plain(), command);
    let set: Command = serde_json::from_value(json!({
        "command": "setVideo", "path": [0, 0], "host": "youtube", "id": "AAAAAAAAAAA", "title": "T", "poster": null, "load": "player", "designer": true
    }))
    .expect("parses");
    assert!(matches!(set, Command::SetVideo { designer: false, .. }));
    refused(&mut with_video(), set);
}

#[test]
fn every_other_road_to_a_video_is_refused() {
    // Add, with a video anywhere in what is added.
    refused(&mut plain(), Command::Add { parent: vec![0], index: 0, element: video(VideoLoad::Player) });
    let wrapped = Element::new(Tag::Section, "Wrap").with_children(vec![video(VideoLoad::Player)]);
    refused(&mut plain(), Command::Add { parent: vec![0], index: 0, element: wrapped.clone() });
    // A paste is an Add of what was copied; a duplicate is a copy.
    refused(&mut with_video(), Command::Duplicate { path: vec![0, 0] });
    // Retagging something into a video, and a video into another video.
    refused(&mut plain(), Command::SetTag { path: vec![0, 0], tag: tag(VideoLoad::Player) });
    refused(
        &mut with_video(),
        Command::SetTag {
            path: vec![0, 0],
            tag: Tag::Video { host: VideoHost::YouTube, id: "AAAAAAAAAAA".into(), title: "X".into(), poster: None, load: VideoLoad::Player },
        },
    );
    // A page that brings one, and a move can't add (same count) but the proposal path is an Add too.
    let page = Page {
        slug: "more".into(),
        title: "More".into(),
        body: vec![Element::new(Tag::Main, "M").with_children(vec![video(VideoLoad::Player)])],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
    refused(&mut plain(), Command::AddPage { index: 1, page });
}

#[test]
fn a_command_from_json_is_judged_the_same_way() {
    // What `webcraft-cli apply` and the agent tool `apply` do: parse, then `Document::apply`.
    let element = serde_json::to_value(video(VideoLoad::Player)).expect("json");
    for command in [
        json!({"command": "add", "parent": [0], "index": 0, "element": element}),
        json!({"command": "duplicate", "path": [0, 0]}),
        json!({"command": "setTag", "path": [0, 0], "tag": {"type": "video", "value": {"host": "youtube", "id": ID, "title": "T", "load": "player"}}}),
    ] {
        let parsed: Command = serde_json::from_value(command).expect("parses");
        let mut doc = with_video();
        refused(&mut doc, parsed);
    }
}

#[test]
fn removing_one_is_always_allowed_and_so_is_moving_it() {
    let mut doc = with_video();
    doc.apply(Command::Delete { path: vec![0, 0] }).expect("removes");
    assert_eq!(count(&doc), 0);
    let mut doc = with_video();
    doc.apply(Command::SetTag { path: vec![0, 0], tag: Tag::Div }).expect("retagging a video away removes it");
    assert_eq!(count(&doc), 0);
    let mut doc = with_video();
    doc.apply(Command::Move { path: vec![0, 0], parent: vec![], index: 1 }).expect("moves");
    assert_eq!(count(&doc), 1);
}

#[test]
fn set_video_changes_the_fields_for_the_designer_and_keeps_the_rules() {
    let mut doc = with_video();
    doc.apply(Command::SetVideo {
        path: vec![0, 0],
        host: VideoHost::YouTube,
        id: "AAAAAAAAAAA".into(),
        title: "Other".into(),
        poster: Some("images/p.png".into()),
        load: VideoLoad::PosterFirst,
        designer: true,
    })
    .expect("the designer sets the fields");
    assert!(matches!(&doc.site().pages[0].body[0].children[0].tag, Tag::Video { id, .. } if id == "AAAAAAAAAAA"));
    let bad = |id: &str, title: &str, poster: Option<&str>| Command::SetVideo {
        path: vec![0, 0],
        host: VideoHost::YouTube,
        id: id.into(),
        title: title.into(),
        poster: poster.map(str::to_owned),
        load: VideoLoad::PosterFirst,
        designer: true,
    };
    for command in [bad("short", "T", None), bad(ID, "", None), bad(ID, "T", Some("../x.jpg")), bad(ID, "T", Some("https://x/y.jpg"))] {
        let before = doc.site().clone();
        assert!(matches!(doc.apply(command), Err(EditError::Video(_))));
        assert_eq!(doc.site(), &before);
    }
    let mut plain = plain();
    let on_a_box = Command::SetVideo {
        path: vec![0, 0],
        host: VideoHost::YouTube,
        id: ID.into(),
        title: "T".into(),
        poster: None,
        load: VideoLoad::Player,
        designer: true,
    };
    assert!(matches!(plain.apply(on_a_box), Err(EditError::NotAVideo(_))));
}

#[test]
fn a_designer_added_video_that_breaks_a_content_rule_is_refused() {
    let mut doc = plain();
    // Not in a paragraph, and not with children.
    doc.apply(Command::Add { parent: vec![0], index: 0, element: Element::new(Tag::P, "Text") }).expect("adds a paragraph");
    let mut inside = add(true);
    if let Command::AddThirdParty { parent, .. } = &mut inside {
        *parent = vec![0, 0];
    }
    assert!(matches!(doc.apply(inside), Err(EditError::Content(_))));
    assert_eq!(count(&doc), 0);
    let mut kids = video(VideoLoad::Player);
    kids.children.push(Element::new(Tag::Div, "x"));
    assert!(matches!(doc.apply(Command::AddThirdParty { parent: vec![0], index: 0, element: kids, designer: true }), Err(EditError::Content(_))));
    // Only a video is added this way.
    assert!(matches!(
        doc.apply(Command::AddThirdParty { parent: vec![0], index: 0, element: Element::new(Tag::Div, "d"), designer: true }),
        Err(EditError::ThirdParty(_))
    ));
}

#[test]
fn a_site_file_that_already_holds_videos_opens_as_it_is() {
    let doc = with_video();
    let text = doc.to_json().expect("saves");
    let back = Document::open_json(&text).expect("the designer's own file opens");
    assert_eq!(count(&back), 1);
    // And a file with a video the model refuses doesn't open.
    let bad = text.replace(ID, "short");
    assert!(Document::open_json(&bad).is_err());
}

#[test]
fn while_handed_over_even_the_designers_command_is_refused() {
    let mut doc = plain();
    doc.apply(Command::SetHandover { on: true, designer: true }).expect("hands over");
    match doc.apply(add(true)) {
        Err(EditError::Protected(why)) => assert!(why.contains("ask the designer")),
        other => panic!("{other:?}"),
    }
}
