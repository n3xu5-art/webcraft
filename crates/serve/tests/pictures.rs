//! Pictures that visitors send (WC-48, `docs/design.md` §47.2), against a real server on a free port: what is kept of a photo, what is refused, who
//! may see it, and when it goes.

mod common;

use std::io::Cursor;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use common::{Reply, looks, request};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Rgb, RgbImage, Rgba, RgbaImage};
use tokio::io::AsyncWriteExt;
use webcraft_model::file::from_json;
use webcraft_serve::{Limits, Options, Running, start};

/// Advertisements anyone may see, each with a photo no longer than 64 pixels and words for it; and letters, each with a photo its writer alone may.
const SITE: &str = r##"{"format": "webcraft", "version": 4, "site": {"name": "Ads", "lang": "en", "breakpoints": [], "tokens": [],
"theme": {"page": "#ffffff", "text": "#1a1a1a"},
"pages": [{"slug": "ad", "title": "{title}", "item": "ads", "body": [
    {"tag": {"type": "figure"}, "name": "", "children": [
      {"tag": {"type": "img", "value": {"src": "hole:photo", "alt": {"type": "text", "value": "{title}: {shows}"}}}, "name": ""},
      {"tag": {"type": "figcaption"}, "name": "", "text": "As the seller sent it"}]},
    {"tag": {"type": "form", "value": {"action": "/change", "flow": "change"}}, "name": "", "children": [
      {"tag": {"type": "input", "value": {"kind": "hidden", "name": "ad", "from": "id"}}, "name": ""},
      {"tag": {"type": "input", "value": {"kind": "picture", "name": "photo"}}, "name": ""}]},
    {"tag": {"type": "form", "value": {"action": "/bare", "flow": "bare"}}, "name": "", "children": [
      {"tag": {"type": "input", "value": {"kind": "hidden", "name": "ad", "from": "id"}}, "name": ""}]},
    {"tag": {"type": "form", "value": {"action": "/remove", "flow": "remove"}}, "name": "", "children": [
      {"tag": {"type": "input", "value": {"kind": "hidden", "name": "ad", "from": "id"}}, "name": ""}]}]},
  {"slug": "index", "title": "New", "body": [
    {"tag": {"type": "form", "value": {"action": "/add", "flow": "add"}}, "name": "", "children": [
      {"tag": {"type": "input", "value": {"kind": "text", "name": "title", "required": true}}, "name": ""},
      {"tag": {"type": "input", "value": {"kind": "text", "name": "shows"}}, "name": ""},
      {"tag": {"type": "input", "value": {"kind": "picture", "name": "photo"}}, "name": ""}]}]},
  {"slug": "letter", "title": "Letter", "access": {"type": "signedIn"}, "item": "letters", "body": [
    {"tag": {"type": "img", "value": {"src": "hole:photo", "alt": {"type": "decorative"}}}, "name": ""}]},
  {"slug": "write", "title": "Write", "access": {"type": "signedIn"}, "body": [
    {"tag": {"type": "form", "value": {"action": "/write", "flow": "write"}}, "name": "", "children": [
      {"tag": {"type": "input", "value": {"kind": "picture", "name": "photo", "required": true}}, "name": ""}]}]}],
"backend": {"auth": [{"id": "local", "kind": {"type": "local", "signUp": "open"}, "label": "Here"}],
  "collections": [
    {"name": "ads", "shownTo": {"type": "anyone"}, "fields": [{"name": "title", "kind": {"type": "text", "max": 1000}, "required": true},
      {"name": "shows", "kind": {"type": "text", "max": 1000}}, {"name": "photo", "kind": {"type": "picture", "side": 64}}]},
    {"name": "letters", "shownTo": {"type": "named", "fields": ["owner"]}, "fields": [
      {"name": "owner", "kind": {"type": "person"}, "required": true}, {"name": "photo", "kind": {"type": "picture"}, "required": true}]}],
  "flows": [
    {"id": "add", "trigger": {"type": "form"}, "start": "store", "nodes": [
      {"id": "store", "kind": {"type": "store", "collection": "ads"}, "next": {"next": "show"}, "inputs": {"title": {"node": "trigger", "output": "title"},
        "shows": {"node": "trigger", "output": "shows"}, "photo": {"node": "trigger", "output": "photo"}}},
      {"id": "show", "kind": {"type": "respond", "response": {"type": "page", "page": "ad", "values": {"id": {"node": "store", "output": "id"}}}}}]},
    {"id": "change", "trigger": {"type": "form"}, "start": "check", "nodes": [
      {"id": "check", "kind": {"type": "validate", "fields": [{"name": "ad", "kind": {"type": "ref", "collection": "ads"}, "required": true},
        {"name": "photo", "kind": {"type": "picture"}}]}, "next": {"next": "put"},
        "inputs": {"ad": {"node": "trigger", "output": "ad"}, "photo": {"node": "trigger", "output": "photo"}}},
      {"id": "put", "kind": {"type": "update", "collection": "ads"},
        "inputs": {"id": {"node": "check", "output": "ad"}, "photo": {"node": "check", "output": "photo"}}}]},
    {"id": "bare", "trigger": {"type": "form"}, "start": "check", "nodes": [
      {"id": "check", "kind": {"type": "validate", "fields": [{"name": "ad", "kind": {"type": "ref", "collection": "ads"}, "required": true}]},
        "next": {"next": "put"}, "inputs": {"ad": {"node": "trigger", "output": "ad"}}},
      {"id": "put", "kind": {"type": "update", "collection": "ads"}, "inputs": {"id": {"node": "check", "output": "ad"}, "photo": ""}}]},
    {"id": "remove", "trigger": {"type": "form"}, "start": "check", "nodes": [
      {"id": "check", "kind": {"type": "validate", "fields": [{"name": "ad", "kind": {"type": "ref", "collection": "ads"}, "required": true}]},
        "next": {"next": "go"}, "inputs": {"ad": {"node": "trigger", "output": "ad"}}},
      {"id": "go", "kind": {"type": "delete", "collection": "ads"}, "inputs": {"id": {"node": "check", "output": "ad"}}}]},
    {"id": "write", "trigger": {"type": "form"}, "access": {"type": "signedIn"}, "start": "store", "nodes": [
      {"id": "store", "kind": {"type": "store", "collection": "letters"}, "next": {"next": "show"},
        "inputs": {"owner": {"node": "trigger", "output": "person.id"}, "photo": {"node": "trigger", "output": "photo"}}},
      {"id": "show", "kind": {"type": "respond", "response": {"type": "page", "page": "letter", "values": {"id": {"node": "store", "output": "id"}}}}}]}]}}}"##;

const EDGE: &str = "----WebKitFormBoundaryx7Ma4YWxkTrZu0gW";
const PICTURES: &str = "/_webcraft/pictures/";

struct Server {
    running: Running,
    addr: SocketAddr,
    data: PathBuf,
}

async fn launch(name: &str, limits: impl FnOnce(&mut Limits)) -> Server {
    let mut file = serde_json::from_str(SITE).expect("JSON");
    looks(&mut file);
    let site = from_json(&file.to_string()).unwrap_or_else(|why| panic!("{why}"));
    let data = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("pictures-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    let mut options = Options::new("127.0.0.1:0".parse().expect("an address"), data.clone());
    options.limits.set_posts(0, 0);
    limits(&mut options.limits);
    options.log = Arc::new(|_: &str| {});
    let running = start(site, options).await.unwrap_or_else(|why| panic!("{why}"));
    let addr = running.addr();
    Server { running, addr, data }
}

/// One part of a form: its name, the name of its file if it is one, and what is in it.
type Part<'a> = (&'a str, Option<&'a str>, &'a [u8]);

/// The parts as a browser sends them.
fn form(parts: &[Part<'_>]) -> Vec<u8> {
    let mut body = Vec::new();
    for (name, file, bytes) in parts {
        let file = file.map_or(String::new(), |f| format!("; filename=\"{f}\"\r\nContent-Type: image/jpeg"));
        body.extend(format!("--{EDGE}\r\nContent-Disposition: form-data; name=\"{name}\"{file}\r\n\r\n").as_bytes());
        body.extend(*bytes);
        body.extend(b"\r\n");
    }
    body.extend(format!("--{EDGE}--\r\n").as_bytes());
    body
}

impl Server {
    async fn post(&self, to: &str, cookie: &str, body: &[u8]) -> Reply {
        let kind = format!("multipart/form-data; boundary={EDGE}");
        request(self.addr, "POST", to, &[("Content-Type", &kind), ("Cookie", cookie), ("Sec-Fetch-Site", "same-origin")], body).await
    }

    async fn get(&self, path: &str, cookie: &str) -> Reply {
        request(self.addr, "GET", path, &[("Cookie", cookie)], b"").await
    }

    /// Adds an advertisement with `photo` and gives the address of its page.
    async fn add(&self, photo: &[u8]) -> String {
        let added =
            self.post("/add", "", &form(&[("title", None, b"A boat"), ("shows", None, b"red \"hull\""), ("photo", Some("IMG_1.jpg"), photo)])).await;
        assert_eq!(added.status, 303, "{}", added.text());
        added.header("location").expect("its page").to_owned()
    }

    /// What is said to someone who sends `photo`, which isn't kept.
    async fn refused(&self, photo: &[u8]) -> String {
        let answer = self.post("/add", "", &form(&[("title", None, b"A boat"), ("photo", Some("x.jpg"), photo)])).await;
        assert_eq!(answer.status, 400, "{}", answer.text());
        assert_eq!(self.count("ads").await + self.count("_pictures").await, 0);
        answer.text()
    }

    /// The address of the picture on the page `path`, if it shows one.
    async fn picture_on(&self, path: &str, cookie: &str) -> Option<String> {
        let page = self.get(path, cookie).await;
        assert_eq!(page.status, 200);
        let text = page.text();
        let at = text.split_once(&format!("src=\"{PICTURES}"))?.1.split('"').next()?;
        Some(format!("{PICTURES}{at}"))
    }

    async fn count(&self, table: &str) -> i64 {
        let pool = sqlx::SqlitePool::connect(&format!("sqlite://{}", self.data.join("site.db").display())).await.expect("opens");
        let n = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT COUNT(*) FROM {table}"))).fetch_one(&pool).await.expect("counts");
        pool.close().await;
        n
    }

    async fn sign_up(&self, name: &str) -> String {
        let cookie = |r: &Reply, name: &str| {
            let start = format!("{name}=");
            let found = r.all("set-cookie").iter().find_map(|c| c.strip_prefix(&start)?.split(';').next().map(str::to_owned));
            found.expect("the cookie")
        };
        let path = "/_webcraft/auth/local/sign-up";
        let page = self.get(path, "").await;
        let browser = format!("webcraft-signin={}", cookie(&page, "webcraft-signin"));
        let text = page.text();
        let token = text.split_once("name=\"t\" value=\"").and_then(|(_, rest)| rest.split('"').next()).expect("a token");
        let word = "correct horse battery staple";
        let body = form_urlencoded::Serializer::new(String::new())
            .extend_pairs([("t", token), ("name", name), ("password", word), ("again", word)])
            .finish();
        let headers = [("Cookie", browser.as_str()), ("Sec-Fetch-Site", "same-origin"), ("Content-Type", "application/x-www-form-urlencoded")];
        let made = request(self.addr, "POST", path, &headers, body.as_bytes()).await;
        assert_eq!(made.status, 200, "{}", made.text());
        format!("webcraft-session={}", cookie(&made, "webcraft-session"))
    }
}

/// A photo as wide as `w` and as high as `h`: dark on its left half, light on its right.
fn photo(w: u32, h: u32, format: ImageFormat) -> Vec<u8> {
    let image = RgbImage::from_fn(w, h, |x, y| if x < w / 2 { Rgb([20, 30, (y % 40) as u8]) } else { Rgb([230, 220, (y % 40) as u8]) });
    written(&DynamicImage::ImageRgb8(image), format)
}

fn written(image: &DynamicImage, format: ImageFormat) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    image.write_to(&mut out, format).expect("writes");
    out.into_inner()
}

/// What a camera writes beside a photo, as TIFF: which way up it was held (6, turned to the right) and where it was.
fn exif() -> Vec<u8> {
    let mut t = b"MM\0\x2A\0\0\0\x08\0\x02".to_vec();
    t.extend(b"\x01\x12\0\x03\0\0\0\x01\0\x06\0\0"); // Orientation
    t.extend(b"\x88\x25\0\x04\0\0\0\x01\0\0\0\x26"); // where its places are
    t.extend(b"\0\0\0\0\0\x01\0\x01\0\x02\0\0\0\x02N\0\0\0\0\0\0\0GPS 52.5163 13.3777");
    t
}

/// `jpeg` with what a camera writes beside it.
fn from_a_camera(jpeg: &[u8]) -> Vec<u8> {
    let exif = [b"Exif\0\0".to_vec(), exif()].concat();
    let length = u16::try_from(exif.len() + 2).expect("short").to_be_bytes();
    [&jpeg[..2], b"\xFF\xE1", &length, &exif, &jpeg[2..]].concat()
}

fn read(bytes: &[u8]) -> DynamicImage {
    image::load_from_memory(bytes).expect("a picture")
}

#[tokio::test]
async fn a_photo_is_shown_without_where_it_was_taken_and_goes_with_its_row() {
    let s = launch("photo", |_| {}).await;
    let sent = from_a_camera(&photo(400, 200, ImageFormat::Jpeg));
    let mut decoder = ImageReader::with_format(Cursor::new(&sent[..]), ImageFormat::Jpeg).into_decoder().expect("opens");
    assert_eq!(decoder.orientation().expect("reads").to_exif(), 6, "the camera's note is one a program reads");
    assert!(sent.windows(7).any(|w| w == b"52.5163"));

    let form_page = s.get("/", "").await.text();
    assert!(
        form_page.contains("enctype=\"multipart/form-data\"")
            && form_page.contains("type=\"file\" name=\"photo\" accept=\"image/jpeg,image/png,image/webp\""),
        "{form_page}"
    );

    let page = s.add(&sent).await;
    let text = s.get(&page, "").await.text();
    assert!(text.contains(" width=\"32\" height=\"64\" alt=\"A boat: red &quot;hull&quot;\""), "{text}");
    assert!(text.contains(&format!("<img loading=\"lazy\" src=\"{PICTURES}")), "{text}");
    let at = s.picture_on(&page, "").await.expect("a picture");
    let kept = s.get(&at, "").await;
    assert_eq!((kept.status, kept.header("content-type")), (200, Some("image/jpeg")));
    let header = |name| kept.header(name).unwrap_or_default().to_owned();
    assert_eq!(header("x-content-type-options"), "nosniff");
    assert_eq!(header("cross-origin-resource-policy"), "same-origin");
    assert_eq!(header("cache-control"), "no-cache");
    for left in [&b"Exif"[..], b"GPS", b"52.5163", b"MM\0\x2A"] {
        assert!(!kept.body.windows(left.len()).any(|w| w == left), "{} is still in it", String::from_utf8_lossy(left));
    }
    // Turned as it was held, so what was its left is up, and made as small as the site asks.
    let image = read(&kept.body).to_rgb8();
    assert_eq!(image.dimensions(), (32, 64));
    assert!(image.get_pixel(16, 8).0[0] < 80 && image.get_pixel(16, 56).0[0] > 170);

    // Asked for again, it isn't sent again; and its size is told without it.
    let again = request(s.addr, "GET", &at, &[("If-None-Match", &header("etag"))], b"").await;
    assert_eq!((again.status, again.body.len()), (304, 0));
    let head = request(s.addr, "HEAD", &at, &[], b"").await;
    assert_eq!(head.header("content-length"), Some(kept.body.len().to_string().as_str()));
    assert_eq!(request(s.addr, "POST", &at, &[], b"").await.status, 404);

    // A form sent with no file chosen leaves the picture; another takes its place, and the first is gone.
    let id = page.rsplit('/').next().expect("an id").as_bytes();
    assert_eq!(s.post("/change", "", &form(&[("ad", None, id), ("photo", Some(""), b"")])).await.status, 204);
    assert_eq!(s.picture_on(&page, "").await.as_deref(), Some(at.as_str()));
    assert_eq!(s.post("/change", "", &form(&[("ad", None, id), ("photo", Some("b.png"), &photo(30, 20, ImageFormat::Png))])).await.status, 204);
    let other = s.picture_on(&page, "").await.expect("a picture");
    assert_ne!(other, at);
    assert_eq!((s.get(&at, "").await.status, s.count("_pictures").await), (404, 1));
    // One that is smaller already keeps its size, and a drawing keeps its every pixel.
    let kept = s.get(&other, "").await;
    assert_eq!(kept.header("content-type"), Some("image/png"));
    assert_eq!(read(&kept.body).to_rgb8(), read(&photo(30, 20, ImageFormat::Png)).to_rgb8());

    // Taken away, neither it nor what stands around it is on the page; and a row takes its picture along.
    assert_eq!(s.post("/bare", "", &form(&[("ad", None, id)])).await.status, 415, "a form with no picture is an ordinary one");
    let plain = [("Content-Type", "application/x-www-form-urlencoded")];
    let ad = format!("ad={}", String::from_utf8_lossy(id));
    assert_eq!(request(s.addr, "POST", "/bare", &plain, ad.as_bytes()).await.status, 204);
    let text = s.get(&page, "").await.text();
    assert!(!text.contains("<figure") && !text.contains("<img") && !text.contains("As the seller"), "{text}");
    assert_eq!((s.get(&other, "").await.status, s.count("_pictures").await), (404, 0));
    let last = s.add(&sent).await;
    let id = last.rsplit('/').next().expect("an id");
    assert_eq!(request(s.addr, "POST", "/remove", &plain, format!("ad={id}").as_bytes()).await.status, 204);
    assert_eq!((s.count("ads").await, s.count("_pictures").await, s.count("_picture_bytes").await), (1, 0, 0));
    s.running.stop().await;
}

#[tokio::test]
async fn what_a_file_really_is_decides_and_nothing_but_its_pixels_is_kept() {
    let s = launch("kinds", |_| {}).await;
    // Whatever stands after the picture, or in it beside the pixels, stays out: a page, an archive, a comment.
    let trailing = [photo(40, 40, ImageFormat::Png), b"PK\x03\x04<script>alert(1)</script>".to_vec()].concat();
    let jpeg = photo(40, 40, ImageFormat::Jpeg);
    let comment = [&jpeg[..2], b"\xFF\xFE\0\x1B<script>alert(1)</script>", &jpeg[2..]].concat();
    // A phone may put a film after a photo, in which anything can stand, a scan's mark too.
    let film = [jpeg.clone(), b"ftypmp42\xFF\xDA<script>".repeat(500)].concat();
    for sent in [trailing, comment, film] {
        let page = s.add(&sent).await;
        let kept = s.get(&s.picture_on(&page, "").await.expect("a picture"), "").await.body;
        assert_eq!((read(&kept).width(), kept.windows(6).any(|w| w == b"script")), (40, false));
    }
    // A picture that is clear in places stays so; one that never was needs no PNG.
    for (alpha, kind) in [(0, "image/png"), (255, "image/jpeg")] {
        let clear = RgbaImage::from_fn(50, 50, |x, _| Rgba([200, 10, 10, if x < 25 { alpha } else { 255 }]));
        let page = s.add(&written(&DynamicImage::ImageRgba8(clear), ImageFormat::WebP)).await;
        let kept = s.get(&s.picture_on(&page, "").await.expect("a picture"), "").await;
        assert_eq!(kept.header("content-type"), Some(kind));
        assert_eq!(read(&kept.body).to_rgba8().get_pixel(5, 25).0[3], alpha);
    }
    // Shades of grey, sixteen bits a colour and one bit a pixel are pictures too.
    let grey = DynamicImage::ImageLuma8(image::GrayImage::from_pixel(20, 10, image::Luma([90])));
    let deep = DynamicImage::ImageRgb16(image::ImageBuffer::from_pixel(20, 10, Rgb([60_000u16, 0, 0])));
    for (image, format) in [(&grey, ImageFormat::Jpeg), (&grey, ImageFormat::Png), (&deep, ImageFormat::Png)] {
        s.add(&written(image, format)).await;
    }
    s.running.stop().await;
}

#[tokio::test]
async fn what_is_no_picture_is_refused_in_words_and_nothing_is_kept() {
    let s = launch("refused", |_| {}).await;
    let jpeg = photo(300, 300, ImageFormat::Jpeg);
    let png = photo(300, 300, ImageFormat::Png);
    let gif = b"GIF89a\x01\0\x01\0\0\0\0;";
    let svg = b"<svg xmlns=\"http://www.w3.org/2000/svg\"><script>alert(1)</script></svg>";
    for file in [
        &b"hello"[..],
        svg,
        gif,
        b"<!doctype html><script>alert(1)</script>",
        &jpeg[..200],
        &png[..60],
        &png[..png.len() / 2],
        b"\xFF\xD8\xFF",
        b"RIFF\0\0\0\0WEBP",
    ] {
        let said = s.refused(file).await;
        assert!(said.contains("photo must be a picture: a JPEG, PNG or WebP file."), "{said}");
    }
    // One made of a thousand small scans, each of which a reader would go over every pixel for, is refused before it is opened.
    let scans = [&jpeg[..jpeg.len() - 2], &b"\xFF\xDA\0\x0C\x03\x01\0\x02\x11\x03\x11\0\x3F\0\0".repeat(1000), b"\xFF\xD9"].concat();
    assert!(s.refused(&scans).await.contains("photo must be a picture"));
    // One that says it is enormous is refused by what it says, before a pixel is read.
    let mut vast = png.clone();
    vast[16..24].copy_from_slice(&[0, 0, 0xEA, 0x60, 0, 0, 0xEA, 0x60]);
    let crc = crc32(&vast[12..29]).to_be_bytes();
    vast[29..33].copy_from_slice(&crc);
    let said = s.refused(&vast).await;
    assert!(said.contains("too many pixels"), "{said}");

    // Nor is an id one: nobody puts another's picture in a row of their own by naming it.
    for parts in [
        &[("title", None, &b"A boat"[..]), ("photo", None, b"00000000000000000000000000000000")][..],
        &[("title", None, b"A boat"), ("photo", Some("a"), &jpeg), ("photo", Some("b"), &jpeg)],
        &[("photo", Some("a"), &jpeg)],
        &[("title", None, b"\xFF\xFE")],
    ] {
        assert_eq!(s.post("/add", "", &form(parts)).await.status, 400);
    }
    let whole = form(&[("title", None, b"A boat"), ("photo", Some("a"), &jpeg)]);
    for broken in [&whole[..whole.len() - 8], &whole[5..], b"", b"--", format!("--{EDGE}\r\n\r\n\r\n--{EDGE}--").as_bytes()] {
        assert_eq!(s.post("/add", "", broken).await.status, 400);
    }
    let plain = [("Content-Type", "application/x-www-form-urlencoded")];
    assert_eq!(request(s.addr, "POST", "/add", &plain, b"title=A+boat&photo=00000000000000000000000000000000").await.status, 400);
    assert_eq!(request(s.addr, "POST", "/add", &[("Content-Type", "multipart/form-data")], &whole).await.status, 400);
    assert_eq!((s.count("ads").await, s.count("_pictures").await), (0, 0));
    // With none chosen, by either way of sending a form, there is an advertisement without one.
    assert_eq!(s.post("/add", "", &form(&[("title", None, b"A boat"), ("photo", Some(""), b"")])).await.status, 303);
    assert_eq!(request(s.addr, "POST", "/add", &plain, b"title=A+boat&photo=").await.status, 303);
    s.running.stop().await;
}

fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0u32, |c, b| (0..8).fold(c ^ u32::from(*b), |c, _| if c & 1 == 1 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 }))
}

#[tokio::test]
async fn a_picture_is_seen_by_those_its_row_is_for_and_is_not_there_for_anyone_else() {
    let s = launch("private", |_| {}).await;
    let (one, two) = (s.sign_up("wren").await, s.sign_up("rook").await);
    let sent = form(&[("photo", Some("a.jpg"), &photo(500, 300, ImageFormat::Jpeg))]);
    let stranger = s.post("/write", "", &sent).await;
    assert!(stranger.header("location").is_some_and(|to| to.contains("sign-in")), "{}", stranger.status);
    let cross = [("Content-Type", &*format!("multipart/form-data; boundary={EDGE}")), ("Cookie", &one), ("Sec-Fetch-Site", "cross-site")];
    assert_eq!(request(s.addr, "POST", "/write", &cross, &sent).await.status, 403);
    assert_eq!(s.post("/write", &one, &form(&[("photo", Some(""), b"")])).await.status, 400, "it has to have one");
    assert_eq!(s.count("_pictures").await, 0);

    let answer = s.post("/write", &one, &sent).await;
    let page = answer.header("location").expect("its page").to_owned();
    let at = s.picture_on(&page, &one).await.expect("a picture");
    let seen = s.get(&at, &one).await;
    assert_eq!((seen.status, seen.header("cache-control"), seen.header("etag")), (200, Some("no-store"), None));
    assert_eq!(read(&seen.body).width(), 500, "no side was asked for");
    // One of many pieces comes whole, and all of them go with it.
    let mut n = 1u32;
    let noise = RgbImage::from_fn(700, 500, |_, _| {
        n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        Rgb([(n >> 24) as u8, (n >> 16) as u8, (n >> 8) as u8])
    });
    let sent = form(&[("photo", Some("b.jpg"), &written(&DynamicImage::ImageRgb8(noise), ImageFormat::Jpeg))]);
    let large = s.post("/write", &one, &sent).await.header("location").expect("its page").to_owned();
    let large = s.get(&s.picture_on(&large, &one).await.expect("a picture"), &one).await;
    assert!(large.body.len() > 200_000 && read(&large.body).width() == 700, "{}", large.body.len());
    assert_eq!(large.header("content-length"), Some(large.body.len().to_string().as_str()));
    // To anyone else it is what an address that never was is.
    let never = s.get(&format!("{PICTURES}{}", "0".repeat(32)), &two).await;
    for cookie in ["", &two] {
        let answer = s.get(&at, cookie).await;
        assert_eq!((answer.status, answer.text()), (404, never.text()));
    }
    for odd in ["", "x", "../ads", &"0".repeat(31), &"A".repeat(32)] {
        assert_eq!(s.get(&format!("{PICTURES}{odd}"), &one).await.status, 404, "{odd}");
    }
    s.running.stop().await;
}

#[tokio::test]
async fn the_operators_limits_hold_and_a_refusal_reaches_a_browser_that_is_still_sending() {
    let s = launch("limits", |l| {
        l.picture_bytes = Some(200_000);
        l.picture_pixels = Some(1_000_000);
        l.pictures_kept_bytes = Some(20_000);
        l.pictures_arriving = Some(1);
        l.picture_seconds = Some(5);
    })
    .await;
    let big = s.post("/add", "", &form(&[("title", None, b"A boat"), ("photo", Some("a"), &vec![0; 600_000])])).await;
    assert!(big.status == 413 && big.text().contains("choose a smaller picture"), "{} {}", big.status, big.text());
    let wide = form(&[("title", None, b"A boat"), ("photo", Some("a"), &photo(1100, 1000, ImageFormat::Jpeg))]);
    assert!(s.post("/add", "", &wide).await.text().contains("too many pixels"));

    // Someone who sends slowly holds the one place, and it is given back when they stop.
    let mut slow = tokio::net::TcpStream::connect(s.addr).await.expect("connects");
    let head =
        format!("POST /add HTTP/1.1\r\nHost: localhost\r\nContent-Type: multipart/form-data; boundary={EDGE}\r\nContent-Length: 1000\r\n\r\n--");
    slow.write_all(head.as_bytes()).await.expect("sends");
    tokio::time::sleep(Duration::from_millis(300)).await;
    let small = form(&[("title", None, b"A boat"), ("photo", Some("a"), &photo(64, 64, ImageFormat::Jpeg))]);
    let turned = s.post("/add", "", &small).await;
    assert_eq!((turned.status, turned.header("retry-after")), (503, Some("10")));
    let plain = [("Content-Type", "application/x-www-form-urlencoded")];
    assert_eq!(request(s.addr, "POST", "/add", &plain, b"title=No+photo").await.status, 303, "nobody else waits for it");
    drop(slow);
    tokio::time::sleep(Duration::from_millis(300)).await;

    let mut kept = 0;
    let full = loop {
        let answer = s.post("/add", "", &small).await;
        if answer.status != 303 {
            break answer;
        }
        kept += 1;
    };
    assert!(full.status == 507 && full.text().contains("no room here for more pictures"), "{} {}", full.status, full.text());
    assert!((1..100).contains(&kept));
    assert_eq!((s.count("ads").await, s.count("_pictures").await), (kept + 1, kept), "the row that had no room for its picture isn't there");
    s.running.stop().await;
}
