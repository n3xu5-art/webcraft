//! #196c in the editor: Insert → Media → Audio and Video file by keyboard place a player with a title and a file in `media/`, Properties
//! edits its files, poster, tracks, transcript, loop and speech (each a `SetTag` the document judges, applied when a field is left), and
//! the canvas draws a player with its title, never playing it.

mod common;

use common::editor;
use common::slice::slice_site;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use webcraft_edit::Document;
use webcraft_model::{Element, Href, MediaKind, Tag, TrackKind};
use webcraft_ui::App;

const INTRO: [usize; 2] = [1, 1];

fn open() -> Harness<'static, App> {
    let (mut harness, _log) = editor();
    harness.state_mut().open_document(Document::new(slice_site()), None);
    harness.state_mut().document_mut().select(Some(INTRO.to_vec())).unwrap();
    harness.set_size(egui::vec2(1100.0, 2400.0));
    harness.run();
    harness
}

fn selected(harness: &Harness<'_, App>) -> Element {
    let doc = harness.state().document();
    let path = doc.selection().cloned().expect("a selection");
    let mut el = &doc.open_page().unwrap().body[path[0]];
    for i in &path[1..] {
        el = &el.children[*i];
    }
    el.clone()
}

fn html(harness: &Harness<'_, App>) -> String {
    webcraft_export::export(harness.state().document().site()).unwrap().into_iter().map(|f| f.contents).collect()
}

/// Types `text` into the field labelled `label`, replacing what it held, and leaves it with Tab so it applies.
fn type_in(harness: &mut Harness<'_, App>, role: Role, label: &str, text: &str) {
    harness.get_by_role_and_label(role, label).focus();
    harness.run();
    harness.event(egui::Event::Key { key: egui::Key::A, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND });
    harness.run();
    harness.event(egui::Event::Text(text.to_owned()));
    harness.run();
    common::press(harness, egui::Key::Tab);
}

#[test]
fn audio_and_a_video_file_are_inserted_from_the_media_menu() {
    let mut harness = open();
    common::insert_item(&mut harness, "Audio");
    let audio = selected(&harness);
    assert!(matches!(&audio.tag, Tag::Media { kind: MediaKind::Audio, sources, .. } if sources == &["media/audio.mp3"]), "{audio:?}");
    assert_eq!(audio.text.as_deref(), Some("Audio"), "titled, to be typed over");
    assert!(html(&harness).contains("<audio controls preload=\"metadata\""), "{}", html(&harness));
    common::insert_item(&mut harness, "Video file");
    let video = selected(&harness);
    assert!(matches!(&video.tag, Tag::Media { kind: MediaKind::Video, sources, .. } if sources == &["media/video.mp4"]), "{video:?}");
    // Each is named for what it is in the Tag box and the status line.
    assert!(harness.state().status().contains("Video file") || harness.query_by_label_contains("Video file").is_some());
}

#[test]
fn properties_edits_the_files_poster_transcript_loop_and_speech() {
    let mut harness = open();
    common::insert_item(&mut harness, "Video file");
    type_in(&mut harness, Role::MultilineTextInput, "Files it plays", "media/talk.webm\nmedia/talk.mp4");
    type_in(&mut harness, Role::TextInput, "Poster", "media/talk.jpg");
    type_in(&mut harness, Role::TextInput, "Transcript", "/about");
    let Tag::Media { sources, poster, transcript, .. } = selected(&harness).tag else { panic!("still media") };
    assert_eq!(sources, ["media/talk.webm", "media/talk.mp4"], "{}", harness.state().status());
    assert_eq!(poster.as_deref(), Some("media/talk.jpg"));
    assert_eq!(transcript, Some(Href::Page("about".into())));
    harness.get_by_role_and_label(Role::CheckBox, "Starts again when it ends").click();
    harness.run();
    harness.get_by_role_and_label(Role::CheckBox, "This has no speech").click();
    harness.run();
    let Tag::Media { loops, speech, .. } = selected(&harness).tag else { panic!("still media") };
    assert!(loops && !speech);
    assert!(harness.query_by_label_contains("don't ask for captions").is_some(), "the sentence says what no speech changes");
    // One step back undoes the last change only.
    assert!(harness.state_mut().document_mut().undo());
    harness.run();
    assert!(matches!(selected(&harness).tag, Tag::Media { loops: true, speech: true, .. }));
}

#[test]
fn a_path_the_model_refuses_is_said_and_the_element_is_unchanged() {
    let mut harness = open();
    common::insert_item(&mut harness, "Video file");
    let before = selected(&harness);
    type_in(&mut harness, Role::MultilineTextInput, "Files it plays", "https://cdn.example/talk.mp4");
    assert_eq!(selected(&harness), before);
    assert!(harness.state().status().contains("isn't a path inside the site's folder"), "{}", harness.state().status());
}

#[test]
fn a_captions_track_is_added_beside_the_file_and_edited() {
    let mut harness = open();
    common::insert_item(&mut harness, "Video file");
    harness.get_by_role_and_label(Role::Button, "Add a captions track").click();
    harness.run();
    let Tag::Media { tracks, .. } = selected(&harness).tag else { panic!("still media") };
    assert_eq!(tracks.len(), 1, "{}", harness.state().status());
    assert_eq!((tracks[0].src.as_str(), tracks[0].kind, tracks[0].default), ("media/video.vtt", TrackKind::Captions, true));
    type_in(&mut harness, Role::TextInput, "Label", "English captions");
    harness.get_by_role_and_label(Role::RadioButton, "Descriptions").click();
    harness.run();
    let Tag::Media { tracks, .. } = selected(&harness).tag else { panic!("still media") };
    assert_eq!((tracks[0].label.as_str(), tracks[0].kind), ("English captions", TrackKind::Descriptions));
    assert!(html(&harness).contains("<track kind=\"descriptions\""), "{}", html(&harness));
    harness.get_by_role_and_label(Role::Button, "Remove the track").click();
    harness.run();
    assert!(matches!(selected(&harness).tag, Tag::Media { ref tracks, .. } if tracks.is_empty()));
    // Audio has no poster and no tracks to give.
    common::insert_item(&mut harness, "Audio");
    assert!(harness.query_by_label("Poster").is_none() && harness.query_by_label("Add a captions track").is_none());
}

#[test]
fn the_canvas_draws_a_player_with_its_title_and_says_what_it_is() {
    let mut harness = open();
    common::insert_item(&mut harness, "Video file");
    type_in(&mut harness, Role::TextInput, "Title", "The opening talk");
    harness.run();
    // Its canvas node is a video named by its title; the painted caption is the title.
    assert!(harness.query_by_role_and_label(Role::Video, "The opening talk").is_some(), "no video node named by its title");
    let painted: Vec<String> = harness
        .output()
        .shapes
        .iter()
        .filter_map(|c| if let egui::epaint::Shape::Text(t) = &c.shape { Some(t.galley.job.text.clone()) } else { None })
        .collect();
    assert!(painted.iter().any(|t| t == "The opening talk"), "{painted:?}");
}

// ---- #196c2: files chosen by the person, copied into `media/` ----

fn open_saved() -> (Harness<'static, App>, std::rc::Rc<std::cell::RefCell<common::Log>>) {
    let (mut harness, log) = editor();
    harness.state_mut().open_document(Document::new(slice_site()), Some(std::path::PathBuf::from("/site/chairs.webcraft")));
    harness.state_mut().document_mut().select(Some(INTRO.to_vec())).unwrap();
    harness.set_size(egui::vec2(1100.0, 2400.0));
    harness.run();
    (harness, log)
}

fn click(harness: &mut Harness<'_, App>, label: &str) {
    harness.get_by_role_and_label(Role::Button, label).click();
    harness.run();
    harness.run();
}

#[test]
fn a_file_the_person_chooses_is_copied_into_media_and_added() {
    let (mut harness, log) = open_saved();
    common::insert_item(&mut harness, "Video file");
    log.borrow_mut().answer("choose_media", webcraft_ui::Answer::Path("/home/me/Talk Final.webm".into()));
    click(&mut harness, "Add a file…");
    assert_eq!(log.borrow().details.last().map(String::as_str), Some("Video"), "the picker shows video files");
    let Tag::Media { sources, .. } = selected(&harness).tag else { panic!("still media") };
    assert_eq!(sources, ["media/video.mp4", "media/talk-final.webm"], "{}", harness.state().status());
    assert!(harness.state().status().contains("media/talk-final.webm"), "{}", harness.state().status());

    log.borrow_mut().answer("choose_media", webcraft_ui::Answer::Path("/home/me/still.jpg".into()));
    click(&mut harness, "Choose a poster…");
    log.borrow_mut().answer("choose_media", webcraft_ui::Answer::Path("/home/me/talk.srt".into()));
    click(&mut harness, "Add a track from a file…");
    let Tag::Media { poster, tracks, .. } = selected(&harness).tag else { panic!("still media") };
    assert_eq!(poster.as_deref(), Some("media/still.jpg"));
    assert_eq!(tracks.len(), 1);
    assert_eq!((tracks[0].src.as_str(), tracks[0].kind, tracks[0].default), ("media/talk.vtt", TrackKind::Captions, true));
    assert_eq!(log.borrow().media.len(), 3);
    // Cancelling the picker changes nothing and copies nothing.
    let before = selected(&harness);
    log.borrow_mut().answer("choose_media", webcraft_ui::Answer::Cancelled);
    click(&mut harness, "Add a file…");
    assert_eq!(selected(&harness), before);
    assert_eq!(log.borrow().media.len(), 3);
}

#[test]
fn audio_asks_for_audio_and_a_failed_copy_is_said() {
    let (mut harness, log) = open_saved();
    common::insert_item(&mut harness, "Audio");
    log.borrow_mut().media_fails = Some("that isn't audio WebCraft can use".to_owned());
    log.borrow_mut().answer("choose_media", webcraft_ui::Answer::Path("/home/me/a.txt".into()));
    let before = selected(&harness);
    click(&mut harness, "Add a file…");
    assert_eq!(log.borrow().details.last().map(String::as_str), Some("Audio"));
    assert_eq!(selected(&harness), before);
    assert!(harness.state().status().contains("that isn't audio"), "{}", harness.state().status());
}

#[test]
fn an_unsaved_site_has_no_folder_to_copy_into() {
    let (mut harness, log) = editor();
    harness.state_mut().open_document(Document::new(slice_site()), None);
    harness.state_mut().document_mut().select(Some(INTRO.to_vec())).unwrap();
    harness.set_size(egui::vec2(1100.0, 2400.0));
    harness.run();
    common::insert_item(&mut harness, "Video file");
    let before = selected(&harness);
    log.borrow_mut().answer("choose_media", webcraft_ui::Answer::Path("/home/me/talk.webm".into()));
    click(&mut harness, "Add a file…");
    assert_eq!(selected(&harness), before);
    assert!(log.borrow().media.is_empty(), "nothing is copied");
    assert!(harness.state().status().contains("Save the site first"), "{}", harness.state().status());
}
