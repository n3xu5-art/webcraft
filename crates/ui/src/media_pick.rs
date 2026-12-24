//! Choosing a file for audio or a video (issue #196c2, `docs/design.md` §35.2): Properties' Add a file…, Choose a poster… and Add a track
//! from a file… buttons ask the person in their own picker, the file is copied into the site's `media/` folder (an SRT track converted to
//! WebVTT on the way), and the element gets it as one ordinary change. **The person chooses the file**; no agent tool names one.

use webcraft_edit::{Command, ElementPath};
use webcraft_model::{MediaKind, Tag};

use crate::files::{Answer, MediaPick};
use crate::layers::element_at;
use crate::properties::new_track;
use crate::{App, tr};

/// A name for a copied file, from the chosen file's: a-z, 0-9 and `-`, else "media".
fn stem_of(name: &str) -> String {
    let base = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let mut out = String::new();
    for c in base.chars() {
        let c = c.to_ascii_lowercase();
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    // 200 characters: room in a file name's 255 bytes (POSIX NAME_MAX on common file systems) for the extension and a number that
    // keeps it apart from another. It was 40, for taste.
    let out: String = out.trim_end_matches('-').chars().take(200).collect();
    let out = out.trim_end_matches('-').to_owned();
    if out.is_empty() { "media".to_owned() } else { out }
}

/// `tag` with the file at `src` added where `pick` says: another file it plays, the poster, or a new track. `lang` is the site's.
pub(crate) fn with_file(tag: &Tag, pick: MediaPick, src: &str, lang: &str) -> Tag {
    let mut tag = tag.clone();
    if let Tag::Media { sources, poster, tracks, .. } = &mut tag {
        match pick {
            MediaPick::Audio | MediaPick::Video => {
                if !sources.iter().any(|s| s == src) {
                    sources.push(src.to_owned());
                }
            }
            MediaPick::Poster => *poster = Some(src.to_owned()),
            MediaPick::Track => {
                let mut track = new_track(sources, tracks, lang);
                track.src = src.to_owned();
                tracks.push(track);
            }
        }
    }
    tag
}

impl App {
    /// Asks the person for a file for the audio or video at `path` of the open page. Nothing changes until they choose one.
    pub(crate) fn choose_media(&mut self, path: ElementPath, pick: MediaPick) {
        match self.files.choose_media(pick) {
            Some(ask) => self.pending.push((ask, crate::app::Pending::Media { page: self.doc.page(), path, pick })),
            None => self.status = tr("Choosing a file isn't available here.").to_owned(),
        }
    }

    /// The picker's answer: the file is copied into `media/` and the element gets it. The change is judged on a copy of the document
    /// first, so a file the element can't take (a ninth file, a seventeenth track, a locked part) is never copied.
    pub(crate) fn media_answered(&mut self, page: usize, path: ElementPath, pick: MediaPick, answer: Answer) {
        let Answer::Path(file) = answer else { return };
        match self.add_media_file(page, &path, pick, &file) {
            Ok(src) => self.status = format!("{} {}", tr("Added"), crate::i18n::stop(&src)),
            Err(why) => self.status = format!("{} {why}", tr("Couldn't add the file:")),
        }
    }

    fn add_media_file(&mut self, page: usize, path: &ElementPath, pick: MediaPick, file: &std::path::Path) -> Result<String, String> {
        let dir = self
            .path
            .as_deref()
            .and_then(std::path::Path::parent)
            .map(std::path::Path::to_path_buf)
            .ok_or_else(|| tr("Save the site first, so it has a folder to keep the file in.").to_owned())?;
        let tag = self
            .doc
            .site()
            .pages
            .get(page)
            .and_then(|p| element_at(&p.body, path))
            .map(|el| el.tag.clone())
            .filter(|t| matches!(t, Tag::Media { .. }))
            .ok_or_else(|| tr("The audio or video is gone.").to_owned())?;
        let wrong_kind = matches!(
            (&tag, pick),
            (Tag::Media { kind: MediaKind::Audio, .. }, MediaPick::Poster | MediaPick::Track | MediaPick::Video)
                | (Tag::Media { kind: MediaKind::Video, .. }, MediaPick::Audio)
        );
        if wrong_kind {
            return Err(tr("That kind of file isn't for this element.").to_owned());
        }
        let lang = self.doc.site().lang.clone();
        let name = file.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let stem = stem_of(&name);
        // Judged first with the name it would likely get; the real name, which may end in -2 or another ending, is judged again below.
        let likely = match pick {
            MediaPick::Audio => "mp3",
            MediaPick::Video => "mp4",
            MediaPick::Poster => "png",
            MediaPick::Track => "vtt",
        };
        let mut trial = self.doc.clone();
        trial.set_page(page).map_err(|why| why.to_string())?;
        let likely_tag = with_file(&tag, pick, &format!("media/{stem}.{likely}"), &lang);
        trial.apply(Command::SetTag { path: path.clone(), tag: likely_tag }).map_err(|why| why.to_string())?;
        let src = self.files.copy_media(&dir, file, &stem, pick)?;
        if page != self.doc.page() {
            self.doc.set_page(page).map_err(|why| why.to_string())?;
            self.layers.forget_rows();
        }
        self.apply(Command::SetTag { path: path.clone(), tag: with_file(&tag, pick, &src, &lang) }).map_err(|why| why.to_string())?;
        let _ = self.doc.select(Some(path.clone()));
        Ok(src)
    }
}
