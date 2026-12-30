//! Pictures that visitors send (WC-48, `docs/design.md` §47.2): read from a form, opened, written anew, kept in a table of their own, and sent
//! to those who may see a row that names one.
//!
//! **What comes in is never kept.** A file is judged by its first bytes, not by its name or what the browser says it is; its size in pixels is
//! judged before a pixel is read; and what is kept is a new JPEG or PNG made from the pixels alone. So where and when a photo was taken, on what,
//! and anything else a file can carry beside its picture stays behind.
//!
//! **What goes out** has the type of what was written here, and is asked for as the row is: through [`webcraft_model::Access`] of its
//! collection. A picture that isn't there, isn't in any row, or is in a row that isn't for whoever asks gets one answer, a 404.
//!
//! **One that a flow seals** (WC-48c, §47.3) is written anew like any other, and only what a key kept elsewhere opens is ever put in the database.

use std::collections::BTreeMap;
use std::future::poll_fn;
use std::io::Cursor;
use std::pin::Pin;
use std::sync::Arc;

use axum::body::{Body, Bytes};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::response::Response;
use http_body::Body as _;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use webcraft_model::{Backend, Field, FieldKind, Flow, NodeKind, SITE_SERVICE};

use crate::app::{AppState, not_found, respond};
use crate::auth::Gate;
use crate::limits::Limits;
use crate::render::id_ok;
use crate::sealing::Sealing;
use crate::store::{Db, Match, RowQuery, RowSet, new_id};
use crate::value::Value;
use webcraft_seal::SealFault;

/// Where a picture is asked for, before its id.
pub const PATH: &str = "/_webcraft/pictures/";
/// The type of a form that carries files.
pub const FORM: &str = "multipart/form-data";
/// What the id of a picture that was sealed ends with (WC-48c), and the file it is given out as: so a sealed one never fits a field for one that
/// anyone can open, nor the other way round.
const SEALED: &str = ".gpg";
/// How well a JPEG is written, of 100.
const QUALITY: u8 = 85;

/// A picture as it is kept: written here, whatever was sent. Of a sealed one only the bytes are known, and the rest is 0.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Picture {
    pub png: bool,
    pub width: u32,
    pub height: u32,
    pub bytes: Vec<u8>,
}

/// The pictures a request brought, by the id each will be kept under.
pub type Pictures = BTreeMap<String, Picture>;

/// Why a file isn't taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wrong {
    /// It is no JPEG, PNG or WebP, or a broken one.
    NotOne,
    /// It has more pixels than `pictures.pixels` in `limits.toml`.
    TooLarge,
}

/// How many may be read, and opened or sealed, at once.
#[derive(Default)]
pub struct Desk {
    arriving: Option<Arc<Semaphore>>,
    opening: Option<Arc<Semaphore>>,
    /// As many as are opened, and apart from them: sealing is quick and waits inside a flow, whose time is short, and opening can take seconds.
    sealing: Option<Arc<Semaphore>>,
}

impl Desk {
    pub fn new(limits: &Limits) -> Self {
        let of = |most: crate::limits::Most| most.map(|_| Arc::new(Semaphore::new(Limits::count(most).min(Semaphore::MAX_PERMITS))));
        Self { arriving: of(limits.pictures_arriving), opening: of(limits.pictures_opening), sealing: of(limits.pictures_opening) }
    }

    /// A place among those whose pictures are on their way, `None` within when there is no limit, and `Err` when there is none left.
    pub fn arrive(&self) -> Result<Option<OwnedSemaphorePermit>, ()> {
        self.arriving.clone().map(|s| s.try_acquire_owned().map_err(|_| ())).transpose()
    }

    /// `picture` sealed to the keys of the list `to`, under the id it will be kept by.
    pub async fn seal(&self, sealing: &Arc<Sealing>, to: &str, picture: &Picture) -> Result<(String, Picture), SealFault> {
        let place = place(&self.sealing).await;
        let bytes = sealing.seal_file(to, picture.bytes.clone(), place).await?;
        let id = new_id().map_err(|_| SealFault::Failed)? + SEALED;
        Ok((id, Picture { bytes, ..Picture::default() }))
    }
}

/// A place of `of`, waited for; `None` when there is no limit.
async fn place(of: &Option<Arc<Semaphore>>) -> Option<OwnedSemaphorePermit> {
    of.clone()?.acquire_owned().await.ok()
}

/// The body, `None` when it is larger than `most` or says that it is. What is too large is still read, up to four times `most`, and let go: a
/// browser that is still sending doesn't read the answer, and its reader would see a broken connection instead of the reason.
pub async fn read(mut body: Body, declared: Option<usize>, most: usize) -> Result<Option<Bytes>, ()> {
    let mut whole = declared.is_none_or(|n| n <= most).then(Vec::new);
    let mut seen = 0usize;
    while let Some(frame) = poll_fn(|cx| Pin::new(&mut body).poll_frame(cx)).await {
        let Ok(chunk) = frame.map_err(|_| ())?.into_data() else { continue };
        seen = seen.saturating_add(chunk.len());
        if seen > most {
            whole = None;
        }
        match &mut whole {
            Some(bytes) => bytes.extend_from_slice(&chunk),
            None if seen > most.saturating_mul(4) => break,
            None => {}
        }
    }
    Ok(whole.map(Bytes::from))
}

/// The files of `fields` that are pictures, opened and written anew for `flow`: each is a value, the id it will be kept under.
pub async fn take(
    desk: &Desk,
    limits: &Limits,
    side: Option<u32>,
    files: Vec<(&Field, Bytes)>,
) -> Result<(BTreeMap<String, Value>, Pictures), (String, Wrong)> {
    let (mut values, mut pictures) = (BTreeMap::new(), Pictures::new());
    let pixels = limits.picture_pixels.unwrap_or(u64::MAX);
    for (field, bytes) in files {
        let place = place(&desk.opening).await;
        // On a thread of its own, since it takes a while; one that panics read no picture. The place is given back when the work is done, even
        // if nobody waits for it any more.
        let work = tokio::task::spawn_blocking(move || {
            let _place = place;
            anew(&bytes, side, pixels)
        });
        let picture = work.await.unwrap_or(Err(Wrong::NotOne)).map_err(|w| (field.name.clone(), w))?;
        // Pixels can take more room than what they came in.
        if picture.bytes.len() > Limits::count(limits.picture_bytes) {
            return Err((field.name.clone(), Wrong::TooLarge));
        }
        let id = new_id().map_err(|_| (field.name.clone(), Wrong::NotOne))?;
        values.insert(field.name.clone(), Value::Text(id.clone()));
        pictures.insert(id, picture);
    }
    Ok((values, pictures))
}

/// The most pixels the longer side of a picture is kept with by `flow`: the least that any field it puts a picture in, or seals one as, asks for.
pub fn side_of(backend: &Backend, flow: &Flow) -> Option<u32> {
    let kept = flow.nodes.iter().filter_map(|n| match &n.kind {
        NodeKind::Store { collection } | NodeKind::Update { collection } => Some((n, &backend.collection(collection)?.fields)),
        NodeKind::Seal { fields, .. } => Some((n, fields)),
        _ => None,
    });
    let sides = kept.flat_map(|(n, fields)| fields.iter().filter(|f| n.inputs.contains_key(&f.name)));
    sides.filter_map(|f| if let FieldKind::Picture { side } = f.kind { side } else { None }).min()
}

/// The most scans a JPEG that comes in pieces from coarse to fine is opened with, and one that comes whole. A camera writes about ten and one.
const SCANS: [usize; 2] = [100, 16];

/// A JPEG up to its end, without what a phone hides after it (a film, a second picture), or `None` for one with so many scans that it was made
/// to keep the server busy: each can go over every pixel again, and a million fit in a small file. They are counted wherever their mark
/// stands, even inside another part, so that no two readings of the file give two counts.
fn one_jpeg(file: &[u8]) -> Option<&[u8]> {
    let (mut at, mut coarse_to_fine, mut end) = (2, false, file.len());
    while let Some(found) = file.get(at..).and_then(|rest| rest.windows(2).position(|w| w[0] == 0xFF && !matches!(w[1], 0 | 1 | 0xD0..=0xD8 | 0xFF)))
    {
        at += found + 2;
        match file.get(at - 1..at + 2) {
            Some([0xD9, ..]) => {
                end = at;
                break;
            }
            Some([mark, high, low]) => {
                coarse_to_fine |= *mark == 0xC2;
                at += usize::from(u16::from_be_bytes([*high, *low]));
            }
            _ => break,
        }
    }
    let whole = file.get(..end)?;
    let scans = whole.windows(2).filter(|w| *w == [0xFF, 0xDA]).count();
    (scans <= SCANS[usize::from(!coarse_to_fine)]).then_some(whole)
}

/// The picture in `file`, written anew: turned as its camera said, its longer side at most `side`, and nothing in it but its pixels.
pub fn anew(file: &[u8], side: Option<u32>, pixels: u64) -> Result<Picture, Wrong> {
    let format = match image::guess_format(file) {
        Ok(f @ (ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP)) => f,
        _ => return Err(Wrong::NotOne),
    };
    let file = if format == ImageFormat::Jpeg { one_jpeg(file).ok_or(Wrong::NotOne)? } else { file };
    // Room for four samples of a byte for each pixel, the most a photo or a drawing has. Sixteen bits a sample take twice that.
    let room = pixels.saturating_mul(4);
    let mut reader = ImageReader::with_format(Cursor::new(file), format);
    let mut most = image::Limits::no_limits();
    most.max_alloc = Some(room.saturating_mul(2));
    reader.limits(most);
    let mut decoder = reader.into_decoder().map_err(|_| Wrong::NotOne)?;
    let (width, height) = decoder.dimensions();
    if u64::from(width).saturating_mul(u64::from(height)) > pixels || decoder.total_bytes() > room {
        return Err(Wrong::TooLarge);
    }
    let turned = decoder.orientation().map_err(|_| Wrong::NotOne)?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(|_| Wrong::NotOne)?;
    if let Some(side) = side.filter(|s| *s < width.max(height)) {
        image = image.thumbnail(side, side);
    }
    image.apply_orientation(turned);
    write(image, format == ImageFormat::Png).ok_or(Wrong::NotOne)
}

/// `image` as a JPEG, or as a PNG when a JPEG would lose something: it is clear in places, or it was a PNG and is drawn rather than photographed,
/// which its own size tells (a photo takes more than a byte a pixel).
fn write(mut image: DynamicImage, was_png: bool) -> Option<Picture> {
    let (width, height) = (image.width(), image.height());
    // Each step uses up the pixels of the one before, which are most of what this takes.
    let mut clear = false;
    if image.color().has_alpha() {
        let pixels = image.into_rgba8();
        clear = pixels.pixels().any(|p| p.0[3] < u8::MAX);
        image = pixels.into();
    }
    if !clear {
        image = image.into_rgb8().into();
    }
    if clear || was_png {
        let mut bytes = Vec::new();
        image.write_with_encoder(PngEncoder::new(&mut bytes)).ok()?;
        let pixels = u64::from(width).saturating_mul(u64::from(height));
        if clear || u64::try_from(bytes.len()).ok()? <= pixels.max(4096) {
            return Some(Picture { png: true, width, height, bytes });
        }
    }
    let mut bytes = Vec::new();
    image.write_with_encoder(JpegEncoder::new_with_quality(&mut bytes, QUALITY)).ok()?;
    Some(Picture { png: false, width, height, bytes })
}

/// One part of a form that carries files.
#[derive(Debug, PartialEq, Eq)]
pub struct Part<'a> {
    pub name: &'a str,
    /// Whether it is a file, which says so by having a file name. The name itself is never read.
    pub file: bool,
    pub bytes: &'a [u8],
}

/// The parts of a `multipart/form-data` body (RFC 7578) whose `Content-Type` is `kind`, as a browser writes them: at most `most`. `None` for one
/// that isn't well formed.
pub fn parts<'a>(kind: &str, body: &'a [u8], most: usize) -> Option<Vec<Part<'a>>> {
    let boundary = param(kind, "boundary").filter(|b| (1..=70).contains(&b.len()))?;
    let line = format!("\r\n--{boundary}");
    let mut out = Vec::new();
    // The first line has no line break before it.
    let mut rest = body.strip_prefix(line.as_bytes().get(2..)?)?;
    while !rest.starts_with(b"--") {
        if out.len() == most {
            return None;
        }
        let part = rest.strip_prefix(b"\r\n")?;
        let (head, after) = split(part, b"\r\n\r\n")?;
        let (bytes, next) = split(after, line.as_bytes())?;
        let head = std::str::from_utf8(head).ok()?;
        let says = head.split("\r\n").find_map(|l| l.split_once(':').filter(|(n, _)| n.eq_ignore_ascii_case("content-disposition")))?.1;
        let file = param(says, "filename").or_else(|| param(says, "filename*")).is_some();
        out.push(Part { name: param(says, "name")?, file, bytes });
        rest = next;
    }
    Some(out)
}

/// `bytes` before and after the first `mark` in it.
fn split<'a>(bytes: &'a [u8], mark: &[u8]) -> Option<(&'a [u8], &'a [u8])> {
    let at = bytes.windows(mark.len()).position(|w| w == mark)?;
    Some((bytes.get(..at)?, bytes.get(at + mark.len()..)?))
}

/// The parameter `name` of a header's value (`form-data; name="photo"; filename="a;b.jpg"`): a browser writes a quote inside one as `%22`.
fn param<'a>(value: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = value.split_once(';')?.1;
    loop {
        let (key, after) = rest.split_once('=')?;
        let (found, next) = match after.strip_prefix('"') {
            Some(quoted) => quoted.split_once('"')?,
            None => (after.split(';').next()?.trim(), after.split_once(';').map_or("", |(_, next)| next)),
        };
        if key.trim().eq_ignore_ascii_case(name) {
            return Some(found);
        }
        rest = next.trim_start().strip_prefix(';').unwrap_or(next);
    }
}

/// Whether `id` could be that of a picture in a field of the kind `kind`: what [`new_id`] makes, and [`SEALED`] after it for a sealed one.
pub fn id_fits(kind: &FieldKind, id: &str) -> bool {
    match kind {
        FieldKind::Picture { .. } => id_ok(id),
        FieldKind::SealedPicture => id.strip_suffix(SEALED).is_some_and(id_ok),
        _ => false,
    }
}

/// Whether `path` is where a picture that a page can show is asked for.
pub fn is_address(path: &str) -> bool {
    path.strip_prefix(PATH).is_some_and(id_ok)
}

/// The picture `id`, if a row that whoever asks may be shown names it. A sealed one is a file to save, and goes out as sealed as it is kept.
pub async fn send(st: &AppState, id: &str, method: &Method, headers: &HeaderMap) -> Response {
    if !matches!(*method, Method::GET | Method::HEAD) {
        return not_found();
    }
    for c in &st.site.backend.collections {
        let Some(to) = &c.shown_to else { continue };
        let Some(db) = st.db_of(st.site.backend.service_of_collection(&c.name).unwrap_or(SITE_SERVICE)) else { continue };
        for f in c.fields.iter().filter(|f| id_fits(&f.kind, id)) {
            let naming = [Match::is(&f.name, Value::Text(id.to_owned()))];
            let query = RowQuery { collection: &c.name, filter: &naming, between: None, order: None, after: None, limit: None };
            let Ok(RowSet { rows, .. }) = db.read_rows(&query).await else { return unavailable() };
            if rows.is_empty() {
                continue;
            }
            let person = match &st.auth {
                Some(auth) => match auth.gate(st, headers, to).await {
                    Gate::Open(person) => person,
                    Gate::Unavailable => return unavailable(),
                    _ => continue,
                },
                None if to.is_anyone() => None,
                None => continue,
            };
            let (who, roles) = person.as_ref().map_or(("", &[][..]), |p| (p.id.as_str(), p.roles.as_slice()));
            let is_for = |row: &BTreeMap<String, Value>| {
                to.row_is_for(who, roles, |name| if let Some(Value::Text(t)) = row.get(name) { Some(t.as_str()) } else { None })
            };
            if rows.iter().any(|(_, row)| is_for(row)) {
                return match db.picture(id).await {
                    Ok(Some(kept)) => answer(db, id, kept, to.is_anyone(), method, headers),
                    Ok(None) => not_found(),
                    Err(_) => unavailable(),
                };
            }
        }
    }
    not_found()
}

fn unavailable() -> Response {
    crate::app::error(false, StatusCode::SERVICE_UNAVAILABLE, "Try again", None, "The site is busy. Please try again in a moment.")
}

/// A picture for anyone is asked about each time it is shown, so that one that is taken away is gone; one for some is kept by nobody.
fn answer(db: &Db, id: &str, (png, size): (bool, u64), for_anyone: bool, method: &Method, headers: &HeaderMap) -> Response {
    let tag = format!("\"{id}\"");
    let same = headers.get(header::IF_NONE_MATCH).is_some_and(|v| v.as_bytes() == tag.as_bytes());
    let sealed = id.ends_with(SEALED);
    let kind = match png {
        _ if sealed => "application/octet-stream",
        true => "image/png",
        false => "image/jpeg",
    };
    let length = HeaderValue::from(size);
    let mut r = match (for_anyone && same, *method == Method::HEAD) {
        (true, _) => respond(StatusCode::NOT_MODIFIED, kind, Body::empty()),
        (false, true) => respond(StatusCode::OK, kind, Body::empty()),
        (false, false) => respond(StatusCode::OK, kind, Body::new(db.picture_bytes(id, size))),
    };
    let h = r.headers_mut();
    if !(for_anyone && same) {
        h.insert(header::CONTENT_LENGTH, length);
    }
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static(if for_anyone { "no-cache" } else { "no-store" }));
    if let (true, Ok(tag)) = (for_anyone, HeaderValue::try_from(tag)) {
        h.insert(header::ETAG, tag);
    }
    if sealed {
        h.insert(header::CONTENT_DISPOSITION, HeaderValue::from_static("attachment"));
    }
    // No other site may show it as its own, or learn from trying who is signed in here.
    h.insert(header::HeaderName::from_static("cross-origin-resource-policy"), HeaderValue::from_static("same-origin"));
    r
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    /// Opening a large photo takes seconds, and a flow that seals has few: with every place to open one taken, a photo is sealed all the same.
    #[tokio::test]
    async fn sealing_doesnt_wait_for_pictures_that_are_being_opened() {
        let dir = std::env::temp_dir().join(format!("webcraft-desk-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("seal")).expect("makes the folder");
        std::fs::write(dir.join("seal/tips.pub.asc"), include_str!("../../seal/tests/keys/good.asc")).expect("writes the key");
        let sealing = Sealing::start(dir.clone(), ["tips".to_owned()], Arc::new(|| 1_796_990_400), Arc::new(|_: &str| {})).expect("starts");
        let _ = std::fs::remove_dir_all(&dir);
        let desk = Desk::new(&Limits::default());
        let _busy = place(&desk.opening).await.expect("the one place");
        let picture = Picture { bytes: vec![7; 300], ..Picture::default() };
        let sealed = tokio::time::timeout(std::time::Duration::from_secs(20), desk.seal(&Arc::new(sealing), "tips", &picture)).await;
        let (id, kept) = sealed.expect("in time").expect("sealed");
        assert!(id_fits(&FieldKind::SealedPicture, &id) && !id_fits(&FieldKind::Picture { side: None }, &id));
        assert!(kept.bytes.len() > webcraft_seal::FILE_STEP);
    }
}
