//! The fixture page (`docs/design.md` §15.3): an entry's fragment inside a page with a language, a title, a
//! sticky `header` and a `main` with an `h1`, in the Blueprint preset (its tokens, theme and breakpoint, so
//! light and dark both exist), exported as plain HTML. The files it is made of are what the run serves, and
//! what a record's hash covers.

use sha2::{Digest, Sha256};
use webcraft_export::{OutFile, export};
use webcraft_model::{Align, Direction, Element, Layout, Length, Page, Paint, Site, Stack, Tag};

/// The Blueprint preset, the site a fixture is made from.
const BLUEPRINT: &str = include_str!("../../../presets/blueprint/blueprint.webcraft");

/// The page's name in the fixture.
pub const PAGE: &str = "index.html";

/// The fixture's own rules, written after the stylesheet export wrote. WebCraft's model has no sticky
/// position (and export writes none), so the top bar's is here, with the scroll padding a real page with a
/// sticky bar needs so that focus isn't left under it. They belong to the fixture, not to any entry, and
/// the hash covers them.
const FIXTURE_RULES: &str = "
/* The fixture page's own rules, not an entry's: a sticky top bar, and room under it for focus to scroll into. */
body > header {
  position: sticky;
  top: 0;
  z-index: 1;
}

html {
  scroll-padding-top: 5rem;
}
";

/// A picture an entry may name as `photo.svg`: the server has to have something to send for it. It is
/// part of the fixture and so of the hash.
const PHOTO: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"120\" height=\"80\" viewBox=\"0 0 120 80\"><rect width=\"120\" height=\"80\" fill=\"#335\"/><circle cx=\"60\" cy=\"40\" r=\"24\" fill=\"#fc3\"/></svg>\n";

/// A fixture: the site, and the files export wrote for it plus the fixture's own.
#[derive(Clone, Debug)]
pub struct Fixture {
    pub site: Site,
    pub files: Vec<OutFile>,
    /// SHA-256 of the files, in hex.
    pub hash: String,
}

/// Why a fixture can't be made. Holds the sentence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FixtureError(pub String);

impl std::fmt::Display for FixtureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for FixtureError {}

fn token(id: &str) -> Option<Paint> {
    Some(Paint::Token(id.to_owned()))
}

/// The site the fixture is made from: Blueprint's tokens, theme and breakpoints, one page, no font files
/// (the preset's are fetched, not kept in the repository, and a rating can't depend on what is installed).
fn blueprint() -> Result<Site, FixtureError> {
    let mut site = webcraft_model::file::from_json(BLUEPRINT).map_err(|e| FixtureError(format!("the Blueprint preset: {e}")))?;
    site.fonts.clear();
    site.theme.font = None;
    Ok(site)
}

/// The fixture of `fragment`: `header`, then `main` with an `h1`, the fragment, and room below it to scroll.
/// A fragment that is itself a `main` is the page's `main`, and gets the `h1` first and the room last.
pub fn build(fragment: &[Element]) -> Result<Fixture, FixtureError> {
    let site = site_of(fragment)?;
    from_site(site)
}

/// The fixture's site for `fragment`.
pub fn site_of(fragment: &[Element]) -> Result<Site, FixtureError> {
    let mut site = blueprint()?;
    let mut bar = Element::new(Tag::Header, "Fixture bar").with_text("Fixture site");
    bar.style.background = token("panel-2");
    bar.style.color = token("panel-ink");
    bar.layout = Layout::Stack(Stack { padding: [14.0, 20.0, 14.0, 20.0], ..Stack::default() });
    let mut h1 = Element::new(Tag::Heading(1), "Fixture heading").with_text("Fixture page");
    h1.style.font_size = None;
    let mut room = Element::new(Tag::Div, "Room below");
    room.height = Length::Px(1600.0);
    let main_layout =
        Layout::Stack(Stack { direction: Direction::Column, gap: 16.0, padding: [20.0; 4], main: Align::Start, cross: Align::Start, wrap: false });
    let own_main = fragment.iter().position(|e| matches!(e.tag, Tag::Main));
    let body = match own_main {
        Some(at) => {
            let mut body = vec![bar];
            for (i, el) in fragment.iter().enumerate() {
                let mut el = el.clone();
                if i == at {
                    el.children.insert(0, h1.clone());
                    el.children.push(room.clone());
                }
                body.push(el);
            }
            body
        }
        None => {
            let mut children = vec![h1];
            children.extend(fragment.iter().cloned());
            children.push(room);
            let mut main = Element::new(Tag::Main, "Fixture main").with_children(children);
            main.layout = main_layout;
            vec![bar, main]
        }
    };
    site.pages = vec![Page {
        slug: "index".to_owned(),
        title: "Fixture page".to_owned(),
        body,
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    }];
    if crate::data::shows_data(&site) {
        crate::data::add_sample(&mut site);
        crate::data::add_sealed_form(&mut site);
    }
    Ok(site)
}

/// The files of a fixture site: export's (the plain HTML target), the fixture's rules, the picture.
pub fn from_site(site: Site) -> Result<Fixture, FixtureError> {
    let mut files = export(&site).map_err(|e| FixtureError(format!("export: {e:?}")))?;
    // A page that shows data is rated as `serve` fills it (#206f2), not as the empty boxes a static export writes.
    if crate::data::shows_data(&site) {
        crate::data::fill_pages(&site, &mut files)?;
    }
    match files.iter_mut().find(|f| f.path == "style.css") {
        Some(css) => css.contents.push_str(FIXTURE_RULES),
        None => return Err(FixtureError("export wrote no style.css".to_owned())),
    }
    files.push(OutFile { path: "photo.svg".to_owned(), contents: PHOTO.to_owned() });
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let hash = hash_of(&files);
    Ok(Fixture { site, files, hash })
}

/// SHA-256 (hex) of files: each path and contents, with lengths, in path order.
pub fn hash_of(files: &[OutFile]) -> String {
    let mut sorted: Vec<&OutFile> = files.iter().collect();
    sorted.sort_by(|a, b| a.path.cmp(&b.path));
    let mut hasher = Sha256::new();
    for f in sorted {
        hasher.update(f.path.len().to_string().as_bytes());
        hasher.update(b":");
        hasher.update(f.path.as_bytes());
        hasher.update(f.contents.len().to_string().as_bytes());
        hasher.update(b":");
        hasher.update(f.contents.as_bytes());
    }
    hasher.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Half a second of silence as an MP3 (22.05 kHz mono, 32 kbit/s), served for every `.mp3` an entry's audio names (#196e): a player
/// whose file is missing shows an error and drops out of the Tab order, so the run has to have a file to send. Made for this with
/// `ffmpeg -f lavfi -i anullsrc=r=22050:cl=mono -t 0.5 -c:a libmp3lame -b:a 32k -map_metadata -1 -id3v2_version 0 -write_xing 0`:
/// silence, so nobody's work, and served as bytes like the poster.
pub const SILENCE_MP3: &[u8] = include_bytes!("silence.mp3");

/// Half a second of a plain dark frame with silent sound, as an MP4 (64 × 36, H.264 baseline and AAC), served for every `.mp4` an
/// entry's video names (#196f), for the same reason. Made for this with FFmpeg's `color` and `anullsrc` sources: nobody's work.
pub const BLANK_MP4: &[u8] = include_bytes!("blank.mp4");

/// A WebVTT file served for every track an entry's video names (#196f): one cue, so the browser has a track to load.
pub const TRACK_VTT: &str = "WEBVTT\n\n00:00:00.000 --> 00:00:00.500\nA plain dark frame, with no sound.\n";

/// The text served for every transcript file an entry's audio or video names (#196f).
pub const TRANSCRIPT_TXT: &str = "Transcript: half a second of silence.\n";

/// A poster a fixture may name as `poster.png`: a 1 × 1 picture, served as bytes by the run (the files of a fixture are
/// text, and a picture isn't). A poster is a file of the site's own folder, so the run has to have one to send.
pub const POSTER_PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01,
    0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53, 0xde, 0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41, 0x54, 0x08, 0xd7, 0x63, 0xf8, 0xcf, 0xc0, 0x00,
    0x00, 0x03, 0x01, 0x01, 0x00, 0x18, 0xdd, 0x8d, 0xb0, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];
