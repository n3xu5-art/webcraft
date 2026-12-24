//! The Properties of audio or a video of the site's own files (issue #196c, `docs/design.md` §35.2): its title, the files it plays, a
//! video's poster and tracks, the transcript, whether it loops, and whether it has speech. Every change is a `SetTag` with the tag
//! changed, so the document judges it (`webcraft_model::media_ok`) and it undoes; the path fields apply when they are left, so a
//! half-typed path is never a refusal, and a refused one is said on the status line.

use egui::Ui;
use webcraft_model::{Element, Href, MAX_MEDIA_SOURCES, MAX_MEDIA_TRACKS, MediaKind, MediaTrack, Tag, TrackKind};

use crate::files::MediaPick;

use super::{Edit, PropertiesState, lines_on_leave, note, radios, text_as_typed, text_on_leave};
use crate::tips::Tip;
use crate::tr;

/// Pushes a `SetTag` of the element's tag changed by the function given.
type Set<'a> = dyn Fn(&mut Vec<Edit>, &dyn Fn(&mut Tag)) + 'a;

/// How many lines the list of files shows.
const FILE_ROWS: usize = 3;
// A field's key names its place in the panel, so each track's fields have their own.
const TRACK_FILE: [&str; MAX_MEDIA_TRACKS] = [
    "track-file-0",
    "track-file-1",
    "track-file-2",
    "track-file-3",
    "track-file-4",
    "track-file-5",
    "track-file-6",
    "track-file-7",
    "track-file-8",
    "track-file-9",
    "track-file-10",
    "track-file-11",
    "track-file-12",
    "track-file-13",
    "track-file-14",
    "track-file-15",
];
const TRACK_LANG: [&str; MAX_MEDIA_TRACKS] = [
    "track-lang-0",
    "track-lang-1",
    "track-lang-2",
    "track-lang-3",
    "track-lang-4",
    "track-lang-5",
    "track-lang-6",
    "track-lang-7",
    "track-lang-8",
    "track-lang-9",
    "track-lang-10",
    "track-lang-11",
    "track-lang-12",
    "track-lang-13",
    "track-lang-14",
    "track-lang-15",
];
const TRACK_LABEL: [&str; MAX_MEDIA_TRACKS] = [
    "track-label-0",
    "track-label-1",
    "track-label-2",
    "track-label-3",
    "track-label-4",
    "track-label-5",
    "track-label-6",
    "track-label-7",
    "track-label-8",
    "track-label-9",
    "track-label-10",
    "track-label-11",
    "track-label-12",
    "track-label-13",
    "track-label-14",
    "track-label-15",
];

/// The kinds of track, in the order the panel offers them.
const KINDS: [TrackKind; 4] = [TrackKind::Captions, TrackKind::Subtitles, TrackKind::Descriptions, TrackKind::Chapters];

/// What a kind of track is called.
pub(crate) fn kind_name(kind: TrackKind) -> &'static str {
    match kind {
        TrackKind::Captions => tr("Captions"),
        TrackKind::Subtitles => tr("Subtitles"),
        TrackKind::Descriptions => tr("Descriptions"),
        TrackKind::Chapters => tr("Chapters"),
    }
}

/// The transcript as the field shows it: a page as `/slug`, a file as its path.
pub(crate) fn transcript_text(transcript: Option<&Href>) -> String {
    match transcript {
        Some(Href::Page(slug) | Href::Row { page: slug, .. }) => format!("/{slug}"),
        Some(Href::Url(path) | Href::Hole(path)) => path.clone(),
        None => String::new(),
    }
}

/// What was typed in the transcript field, as the model keeps it: `/slug` is a page, anything else a file of the folder, nothing none.
pub(crate) fn transcript_of(typed: &str) -> Option<Href> {
    let typed = typed.trim();
    match typed.strip_prefix('/') {
        _ if typed.is_empty() => None,
        Some(slug) => Some(Href::Page(slug.to_owned())),
        None => Some(Href::Url(typed.to_owned())),
    }
}

/// The files typed one to a line, blank lines left out.
pub(crate) fn files_of(typed: &str) -> Vec<String> {
    typed.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_owned).collect()
}

/// A new track for `sources`: captions in `lang`, beside the first file, with the same name and `.vtt` (`media/talk.mp4` gives
/// `media/talk.vtt`). The file needn't be there yet: the checks say so until it is.
pub(crate) fn new_track(sources: &[String], tracks: &[MediaTrack], lang: &str) -> MediaTrack {
    let first = sources.first().map_or("media/video.mp4", String::as_str);
    let stem = first.rsplit_once('.').map_or(first, |(stem, _)| stem);
    let mut src = format!("{stem}.vtt");
    let mut n = 2;
    while tracks.iter().any(|t| t.src == src) {
        src = format!("{stem}-{n}.vtt");
        n += 1;
    }
    let lang = if lang.trim().is_empty() { "en" } else { lang.trim() };
    let default = !tracks.iter().any(|t| t.kind == TrackKind::Captions && t.default);
    MediaTrack { src, kind: TrackKind::Captions, lang: lang.to_owned(), label: lang.to_owned(), default }
}

/// The fields of the selected audio or video. `lang` is the site's language, which a new track starts in.
pub(super) fn fields(ui: &mut Ui, state: &mut PropertiesState, element: &Element, lang: &str, edits: &mut Vec<Edit>) {
    let Tag::Media { kind, sources, poster, tracks, transcript, loops, speech } = &element.tag else { return };
    let set = |edits: &mut Vec<Edit>, change: &dyn Fn(&mut Tag)| {
        let mut tag = element.tag.clone();
        change(&mut tag);
        edits.push(Edit::Tag(tag));
    };
    if let Some(title) = text_as_typed(state, ui, "media-title", tr("Title"), element.text.as_deref().unwrap_or_default(), 1) {
        let title = title.trim().to_owned();
        edits.push(Edit::Text((!title.is_empty()).then_some(title), state.group));
    }
    let typed = lines_on_leave(state, ui, "media-files", tr("Files it plays"), &sources.join("\n"), true, FILE_ROWS);
    note(ui, tr("One path in the site's folder to a line, in the order the browser tries them."));
    let pick = if *kind == MediaKind::Audio { MediaPick::Audio } else { MediaPick::Video };
    if sources.len() < MAX_MEDIA_SOURCES
        && ui.button(tr("Add a file…")).tip(tr("Asks you for a file, copies it into the site's media folder, and adds it to the list.")).clicked()
    {
        edits.push(Edit::ChooseMedia(pick));
    }
    if let Some(typed) = typed.commit {
        let files = files_of(&typed);
        set(edits, &|t| {
            if let Tag::Media { sources, .. } = t {
                sources.clone_from(&files);
            }
        });
    }
    if *kind == MediaKind::Video {
        if let Some(typed) = text_on_leave(state, ui, "media-poster", tr("Poster"), poster.as_deref().unwrap_or_default(), true).commit {
            let typed = typed.trim().to_owned();
            set(edits, &|t| {
                if let Tag::Media { poster, .. } = t {
                    *poster = (!typed.is_empty()).then(|| typed.clone());
                }
            });
        }
        if ui.button(tr("Choose a poster…")).tip(tr("Asks you for a picture and copies it into the site's media folder as the poster.")).clicked() {
            edits.push(Edit::ChooseMedia(MediaPick::Poster));
        }
        track_fields(ui, state, sources, tracks, lang, &set, edits);
    }
    if let Some(typed) = text_on_leave(state, ui, "media-transcript", tr("Transcript"), &transcript_text(transcript.as_ref()), true).commit {
        let to = transcript_of(&typed);
        set(edits, &|t| {
            if let Tag::Media { transcript, .. } = t {
                transcript.clone_from(&to);
            }
        });
    }
    note(ui, tr("A page of this site, like /talk-transcript, or a file in its folder."));
    let mut again = *loops;
    if ui.checkbox(&mut again, tr("Starts again when it ends")).tip(tr("Plays it over and over until the reader stops it.")).changed() {
        set(edits, &|t| {
            if let Tag::Media { loops, .. } = t {
                *loops = again;
            }
        });
    }
    let mut silent = !*speech;
    if ui.checkbox(&mut silent, tr("This has no speech")).tip(tr("Says that nothing in it is spoken, such as music or a silent clip.")).changed() {
        set(edits, &|t| {
            if let Tag::Media { speech, .. } = t {
                *speech = !silent;
            }
        });
    }
    note(
        ui,
        if *speech {
            tr("With speech, the checks ask for captions and a transcript, so people who can't hear it can follow it.")
        } else {
            tr("With no speech, the checks don't ask for captions or a transcript.")
        },
    );
}

/// A video's tracks, each with its kind, language, label, file and whether it is on at the start, and a button to add one.
fn track_fields(
    ui: &mut Ui,
    state: &mut PropertiesState,
    sources: &[String],
    tracks: &[MediaTrack],
    lang: &str,
    set: &Set<'_>,
    edits: &mut Vec<Edit>,
) {
    let change = |edits: &mut Vec<Edit>, i: usize, f: &dyn Fn(&mut MediaTrack)| {
        set(edits, &|t| {
            if let Tag::Media { tracks, .. } = t
                && let Some(track) = tracks.get_mut(i)
            {
                f(track);
            }
        });
    };
    for (i, track) in tracks.iter().enumerate().take(MAX_MEDIA_TRACKS) {
        ui.push_id(("media-track", i), |ui| {
            ui.separator();
            ui.label(format!("{} {}", tr("Track"), i + 1));
            let names: Vec<&'static str> = KINDS.iter().map(|k| kind_name(*k)).collect();
            let at = KINDS.iter().position(|k| *k == track.kind).unwrap_or(0);
            if let Some(picked) = radios(
                ui,
                tr("Kind"),
                tr("What the track holds: captions of what is said and heard, a translation, a description of what is seen, or chapters."),
                &names,
                at,
            ) && let Some(kind) = KINDS.get(picked).copied()
            {
                change(edits, i, &|t| t.kind = kind);
            }
            if let Some(typed) = text_on_leave(state, ui, TRACK_LANG[i], tr("Language"), &track.lang, true).commit {
                let typed = typed.trim().to_owned();
                change(edits, i, &|t| t.lang.clone_from(&typed));
            }
            if let Some(typed) = text_on_leave(state, ui, TRACK_LABEL[i], tr("Label"), &track.label, true).commit {
                let typed = typed.trim().to_owned();
                change(edits, i, &|t| t.label.clone_from(&typed));
            }
            if let Some(typed) = text_on_leave(state, ui, TRACK_FILE[i], tr("WebVTT file"), &track.src, true).commit {
                let typed = typed.trim().to_owned();
                change(edits, i, &|t| t.src.clone_from(&typed));
            }
            let mut on = track.default;
            if ui.checkbox(&mut on, tr("On at the start")).tip(tr("Shows this track when the video starts; one of each kind may be.")).changed() {
                change(edits, i, &|t| t.default = on);
            }
            if ui.button(tr("Remove the track")).tip(tr("Takes this track off the video; its file stays in the folder.")).clicked() {
                set(edits, &|t| {
                    if let Tag::Media { tracks, .. } = t
                        && i < tracks.len()
                    {
                        tracks.remove(i);
                    }
                });
            }
        });
    }
    if tracks.len() < MAX_MEDIA_TRACKS {
        if ui.button(tr("Add a captions track")).tip(tr("Adds captions beside the first file, as a WebVTT file of the same name.")).clicked() {
            let track = new_track(sources, tracks, lang);
            set(edits, &|t| {
                if let Tag::Media { tracks, .. } = t {
                    tracks.push(track.clone());
                }
            });
        }
        if ui
            .button(tr("Add a track from a file…"))
            .tip(tr("Asks you for a WebVTT or SRT file, copies it into the site's media folder (SRT turned into WebVTT), and adds it."))
            .clicked()
        {
            edits.push(Edit::ChooseMedia(MediaPick::Track));
        }
    }
}
