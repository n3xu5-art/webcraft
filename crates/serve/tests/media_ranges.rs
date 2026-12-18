//! Audio, video and large files sent from disk with `Range` (issue #196b, `docs/design.md` §35.2): a seeking player's requests, a range
//! outside the file, several ranges, `HEAD`, a file over 8 MiB, and a link put in the folder before and after the server starts. Run against
//! the contact example with a video added.

mod common;

use std::path::{Path, PathBuf};

use common::{Reply, request};
use webcraft_model::file::from_json;
use webcraft_model::{Element, Href, MediaKind, MediaTrack, Site, Tag, TrackKind};
use webcraft_serve::{Options, Running, start};

const CONTACT: &str = include_str!("../../../docs/examples/wc13b1/contact.webcraft");

/// 9 MiB: past the 8 MiB over which any file is sent from disk.
const BIG: usize = 9 * 1024 * 1024;

fn dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("media-ranges-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// Bytes that differ at every offset a test reads, so a wrong range shows.
fn pattern(len: usize) -> Vec<u8> {
    (0..len).map(|i| u8::try_from((i * 7 + i / 251) % 256).unwrap_or(0)).collect()
}

/// The contact example with a video on its home page whose transcript is a 9 MiB file, and the folder holding them.
fn site() -> Site {
    let mut site: Site = from_json(CONTACT).expect("the example opens");
    let video = Element::new(
        Tag::Media {
            kind: MediaKind::Video,
            sources: vec!["media/talk.mp4".into()],
            poster: Some("media/talk.png".into()),
            tracks: vec![MediaTrack {
                src: "media/talk.vtt".into(),
                kind: TrackKind::Captions,
                lang: "en".into(),
                label: "English".into(),
                default: true,
            }],
            transcript: Some(Href::Url("files/talk.txt".into())),
            loops: false,
            speech: true,
        },
        "Talk",
    )
    .with_text("The talk");
    site.pages[0].body.push(video);
    site
}

fn write(folder: &Path, video: &[u8]) {
    std::fs::create_dir_all(folder.join("media")).expect("a folder");
    std::fs::create_dir_all(folder.join("files")).expect("a folder");
    std::fs::write(folder.join("media/talk.mp4"), video).expect("the video");
    std::fs::write(folder.join("media/talk.png"), b"\x89PNG small").expect("the poster");
    std::fs::write(folder.join("media/talk.vtt"), b"WEBVTT\n").expect("the captions");
    std::fs::write(folder.join("files/talk.txt"), pattern(BIG)).expect("the transcript");
}

struct Fixture {
    running: Running,
    folder: PathBuf,
}

async fn launch(name: &str, video: &[u8]) -> Fixture {
    let folder = dir(&format!("{name}-site"));
    write(&folder, video);
    let mut options = Options::new("127.0.0.1:0".parse().expect("an address"), dir(name));
    options.assets = Some(folder.clone());
    let running = start(site(), options).await.expect("starts");
    Fixture { running, folder }
}

async fn ask(f: &Fixture, method: &str, path: &str, headers: &[(&str, &str)]) -> Reply {
    request(f.running.addr(), method, path, headers, b"").await
}

#[tokio::test]
async fn a_seeking_player_gets_the_parts_it_asks_for() {
    let video = pattern(100_000);
    let f = launch("seek", &video).await;

    let whole = ask(&f, "GET", "/media/talk.mp4", &[]).await;
    assert_eq!(whole.status, 200);
    assert_eq!(whole.header("content-type"), Some("video/mp4"));
    assert_eq!(whole.header("accept-ranges"), Some("bytes"));
    assert_eq!(whole.header("content-length"), Some("100000"));
    assert_eq!(whole.body, video);

    // What a browser sends first, then when the reader drags to the middle, then for the last part.
    for (range, from, to) in [("bytes=0-", 0, 99_999), ("bytes=50000-50999", 50_000, 50_999), ("bytes=-1000", 99_000, 99_999)] {
        let part = ask(&f, "GET", "/media/talk.mp4", &[("Range", range)]).await;
        assert_eq!(part.status, 206, "{range}");
        assert_eq!(part.header("content-range"), Some(format!("bytes {from}-{to}/100000").as_str()), "{range}");
        assert_eq!(part.header("content-length"), Some((to - from + 1).to_string().as_str()), "{range}");
        assert_eq!(part.body, video[from..=to], "{range}");
    }

    let outside = ask(&f, "GET", "/media/talk.mp4", &[("Range", "bytes=100000-")]).await;
    assert_eq!(outside.status, 416);
    assert_eq!(outside.header("content-range"), Some("bytes */100000"));

    // Several ranges, or one this server can't judge against `If-Range`: the whole file.
    let several = ask(&f, "GET", "/media/talk.mp4", &[("Range", "bytes=0-1,5-6")]).await;
    assert_eq!((several.status, several.body.len()), (200, 100_000));
    let judged = ask(&f, "GET", "/media/talk.mp4", &[("Range", "bytes=0-1"), ("If-Range", "\"x\"")]).await;
    assert_eq!((judged.status, judged.body.len()), (200, 100_000));

    let head = ask(&f, "HEAD", "/media/talk.mp4", &[("Range", "bytes=10-19")]).await;
    assert_eq!(head.status, 206);
    assert_eq!(head.header("content-length"), Some("10"));
    assert!(head.body.is_empty());

    // A small picture and the captions are held in memory and answered whole, as before.
    let poster = ask(&f, "GET", "/media/talk.png", &[("Range", "bytes=0-1")]).await;
    assert_eq!((poster.status, poster.header("accept-ranges")), (200, None));
    assert_eq!(poster.body, b"\x89PNG small");
    f.running.stop().await;
    let _ = std::fs::remove_dir_all(&f.folder);
}

#[tokio::test]
async fn a_file_over_8_mib_is_sent_from_disk_whole_and_in_parts() {
    let f = launch("big", b"video").await;
    let expected = pattern(BIG);
    let whole = ask(&f, "GET", "/files/talk.txt", &[]).await;
    assert_eq!(whole.status, 200);
    assert_eq!(whole.header("accept-ranges"), Some("bytes"));
    assert_eq!(whole.body.len(), BIG);
    assert!(whole.body == expected, "the whole file, in order");
    let tail = ask(&f, "GET", "/files/talk.txt", &[("Range", "bytes=9000000-")]).await;
    assert_eq!(tail.status, 206);
    assert!(tail.body == expected[9_000_000..]);
    f.running.stop().await;
    let _ = std::fs::remove_dir_all(&f.folder);
}

#[cfg(unix)]
#[tokio::test]
async fn a_link_or_a_gap_put_in_the_folder_after_start_is_never_followed() {
    let f = launch("swap", b"the video").await;
    assert_eq!(ask(&f, "GET", "/media/talk.mp4", &[]).await.body, b"the video");

    // The video is swapped for a link to a file outside the folder: nothing of it is sent.
    let secret = dir("swap-outside");
    std::fs::create_dir_all(&secret).expect("a folder");
    std::fs::write(secret.join("secret"), b"not for readers").expect("a file");
    std::fs::remove_file(f.folder.join("media/talk.mp4")).expect("removed");
    std::os::unix::fs::symlink(secret.join("secret"), f.folder.join("media/talk.mp4")).expect("a link");
    let linked = ask(&f, "GET", "/media/talk.mp4", &[]).await;
    assert_eq!(linked.status, 404);
    assert!(!linked.text().contains("not for readers"));

    // The folder on the way is swapped for a link: the same.
    std::fs::rename(f.folder.join("media"), f.folder.join("media-old")).expect("moved");
    std::fs::create_dir_all(secret.join("media")).expect("a folder");
    std::fs::write(secret.join("media/talk.mp4"), b"not for readers").expect("a file");
    std::os::unix::fs::symlink(secret.join("media"), f.folder.join("media")).expect("a link");
    assert_eq!(ask(&f, "GET", "/media/talk.mp4", &[]).await.status, 404);

    // Gone: not found.
    std::fs::remove_file(f.folder.join("media")).expect("removed");
    assert_eq!(ask(&f, "GET", "/media/talk.mp4", &[]).await.status, 404);
    f.running.stop().await;
    let _ = std::fs::remove_dir_all(&f.folder);
    let _ = std::fs::remove_dir_all(&secret);
}

#[cfg(unix)]
#[tokio::test]
async fn a_link_in_the_folder_at_start_is_refused_then() {
    let folder = dir("link-at-start-site");
    write(&folder, b"x");
    let outside = dir("link-at-start-outside");
    std::fs::create_dir_all(&outside).expect("a folder");
    std::fs::write(outside.join("v.mp4"), b"not for readers").expect("a file");
    std::fs::remove_file(folder.join("media/talk.mp4")).expect("removed");
    std::os::unix::fs::symlink(outside.join("v.mp4"), folder.join("media/talk.mp4")).expect("a link");
    let mut options = Options::new("127.0.0.1:0".parse().expect("an address"), dir("link-at-start"));
    options.assets = Some(folder.clone());
    let running = start(site(), options).await.expect("starts");
    let got = request(running.addr(), "GET", "/media/talk.mp4", &[], b"").await;
    assert_eq!(got.status, 404);
    running.stop().await;
    let _ = std::fs::remove_dir_all(&folder);
    let _ = std::fs::remove_dir_all(&outside);
}
