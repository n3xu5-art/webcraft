//! The one table of media types that `webcraft-cli serve` and the Cloudflare host share.

use webcraft_export::media_type;

const DOWNLOAD: &str = "application/octet-stream";

#[test]
fn pictures_fonts_and_media_get_their_own_type_not_the_download_one() {
    // The Cloudflare host had its own, shorter table, which sent these as a download.
    for path in ["a.png", "b.JPG", "c.webp", "d.woff2", "e.mp4", "f.pdf", "g.vtt", "h.m4a", "i.flac", "j.opus", "k.oga", "l.m4v"] {
        assert_ne!(media_type(path), DOWNLOAD, "{path}");
    }
}

#[test]
fn an_unknown_or_missing_ending_is_never_guessed_at() {
    for path in ["a.exe", "b", "c.", "html"] {
        assert_eq!(media_type(path), DOWNLOAD, "{path}");
    }
}
