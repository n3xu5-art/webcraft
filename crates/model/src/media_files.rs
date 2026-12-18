//! What a file chosen for audio or a video is, by its first bytes, and SRT captions turned into WebVTT (issue #196c2, `docs/design.md`
//! §35.2). Both are pure, so the editor's file side and its tests share them: a file is never taken by its name alone, and a browser only
//! reads WebVTT tracks.

use crate::MediaKind;

/// The most a captions file may be: 1 MiB, far more than the words of a long film.
pub const MAX_TRACK_FILE_BYTES: usize = 1024 * 1024;
/// How many bytes [`sniff_media`] needs to see.
pub const SNIFF_BYTES: usize = 16;

/// The file ending a file of `kind` gets from what its first bytes say it is, or `None` when it isn't one `kind` plays. An MP4 or M4A
/// box says which by its brand; WebM, Ogg, FLAC, WAV and MP3 say so by their marks.
pub fn sniff_media(kind: MediaKind, head: &[u8]) -> Option<&'static str> {
    let at = |from: usize, mark: &[u8]| head.get(from..from + mark.len()) == Some(mark);
    let found = if at(4, b"ftyp") {
        // The box's major brand: M4A/M4B for audio, anything else is video in an MP4 box.
        if at(8, b"M4A ") || at(8, b"M4B ") { "m4a" } else { "mp4" }
    } else if at(0, &[0x1A, 0x45, 0xDF, 0xA3]) {
        "webm"
    } else if at(0, b"OggS") {
        "ogg"
    } else if at(0, b"fLaC") {
        "flac"
    } else if at(0, b"RIFF") && at(8, b"WAVE") {
        "wav"
    } else if at(0, b"ID3") || (head.len() >= 2 && head[0] == 0xFF && head[1] & 0xE0 == 0xE0) {
        "mp3"
    } else {
        return None;
    };
    let plays = match kind {
        MediaKind::Video => matches!(found, "mp4" | "webm"),
        MediaKind::Audio => matches!(found, "m4a" | "mp4" | "webm" | "ogg" | "flac" | "wav" | "mp3"),
    };
    // Audio in an MP4 box with a video brand is still audio a browser plays; it is kept as .m4a so the ending says what it is.
    plays.then_some(if kind == MediaKind::Audio && found == "mp4" { "m4a" } else { found })
}

/// Whether `text` is a WebVTT file: it starts with `WEBVTT` (after a byte order mark), then a space, a tab or the end of the line.
pub fn is_vtt(text: &str) -> bool {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    text.strip_prefix("WEBVTT").is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', '\t', '\n', '\r']))
}

/// SRT captions as WebVTT: the `WEBVTT` line, then each cue with its number dropped and its times written with a full stop
/// (`00:00:01,500` becomes `00:00:01.500`). The words are kept as they are, tags and all; WebVTT reads SRT's `<i>`, `<b>` and `<u>`.
/// `Err` says why the text isn't SRT, so nothing half-converted is saved.
pub fn srt_to_vtt(text: &str) -> Result<String, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text).replace("\r\n", "\n").replace('\r', "\n");
    let mut out = String::from("WEBVTT\n");
    let mut cues = 0usize;
    for (n, block) in text.split("\n\n").map(|b| b.trim_matches('\n')).filter(|b| !b.trim().is_empty()).enumerate() {
        let mut lines = block.lines();
        let mut first = lines.next().unwrap_or_default().trim();
        // The cue's number, when it has one; some files leave it out.
        if !first.contains("-->") {
            first = lines.next().unwrap_or_default().trim();
        }
        let Some((from, to)) = first.split_once("-->") else {
            return Err(format!("cue {} has no times (00:00:01,000 --> 00:00:02,000)", n + 1));
        };
        let (from, to) = (srt_time(from.trim()), srt_time(to.split_whitespace().next().unwrap_or_default()));
        let (Some(from), Some(to)) = (from, to) else {
            return Err(format!("cue {} has a time that isn't hours:minutes:seconds,milliseconds", n + 1));
        };
        let words: Vec<&str> = lines.collect();
        if words.iter().any(|l| l.contains("-->")) {
            return Err(format!("cue {} holds a line with --> in it, which WebVTT would read as a time", n + 1));
        }
        out.push('\n');
        out.push_str(&format!("{from} --> {to}\n"));
        for line in words {
            out.push_str(line);
            out.push('\n');
        }
        cues += 1;
    }
    if cues == 0 {
        return Err("it has no cues".to_owned());
    }
    Ok(out)
}

/// An SRT time (`00:00:01,500`, or with a full stop) as WebVTT writes it, or `None` when it isn't one.
fn srt_time(time: &str) -> Option<String> {
    let (clock, millis) = time.split_once([',', '.'])?;
    let parts: Vec<&str> = clock.split(':').collect();
    let digits = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| b.is_ascii_digit());
    let ok = parts.len() == 3
        && (2..=3).contains(&parts[0].len())
        && parts[0].bytes().all(|b| b.is_ascii_digit())
        && digits(parts[1], 2)
        && digits(parts[2], 2)
        && parts[1] < "60"
        && parts[2] < "60"
        && digits(millis, 3);
    ok.then(|| format!("{}:{}:{}.{millis}", parts[0], parts[1], parts[2]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_known_by_its_first_bytes_and_only_where_its_kind_plays_it() {
        let mp4 = b"\0\0\0\x18ftypisom\0\0\x02\0";
        let m4a = b"\0\0\0\x20ftypM4A \0\0\0\0";
        assert_eq!(sniff_media(MediaKind::Video, mp4), Some("mp4"));
        assert_eq!(sniff_media(MediaKind::Audio, mp4), Some("m4a"), "audio in an MP4 box is kept as .m4a");
        assert_eq!(sniff_media(MediaKind::Audio, m4a), Some("m4a"));
        assert_eq!(sniff_media(MediaKind::Video, m4a), None, "an M4A brand says the box holds audio, not a video");
        assert_eq!(sniff_media(MediaKind::Video, &[0x1A, 0x45, 0xDF, 0xA3, 0, 0]), Some("webm"));
        assert_eq!(sniff_media(MediaKind::Audio, b"OggS\0\x02"), Some("ogg"));
        assert_eq!(sniff_media(MediaKind::Audio, b"fLaC\0\0"), Some("flac"));
        assert_eq!(sniff_media(MediaKind::Audio, b"RIFF\x24\0\0\0WAVEfmt "), Some("wav"));
        assert_eq!(sniff_media(MediaKind::Audio, b"ID3\x04\0\0"), Some("mp3"));
        assert_eq!(sniff_media(MediaKind::Audio, &[0xFF, 0xFB, 0x90, 0x64]), Some("mp3"));
        for (kind, head) in [
            (MediaKind::Video, &b"OggS\0\x02"[..]),
            (MediaKind::Video, b"ID3\x04"),
            (MediaKind::Audio, b"\x89PNG\r\n\x1a\n"),
            (MediaKind::Audio, b""),
        ] {
            assert_eq!(sniff_media(kind, head), None, "{kind:?} {head:?}");
        }
    }

    #[test]
    fn srt_becomes_webvtt_cue_for_cue() {
        let srt = "\u{feff}1\r\n00:00:01,500 --> 00:00:03,000\r\nHello, <i>world</i>.\r\n\r\n2\r\n00:01:00,000 --> 00:01:02,250\r\nTwo\r\nlines\r\n";
        assert_eq!(
            srt_to_vtt(srt).unwrap(),
            "WEBVTT\n\n00:00:01.500 --> 00:00:03.000\nHello, <i>world</i>.\n\n00:01:00.000 --> 00:01:02.250\nTwo\nlines\n"
        );
        assert!(is_vtt(&srt_to_vtt(srt).unwrap()));
        // A cue with no number, and position words after the end time, which WebVTT doesn't take from SRT.
        assert_eq!(srt_to_vtt("00:00:01,000 --> 00:00:02,000 X1:10\nHi\n").unwrap(), "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nHi\n");
        for bad in [
            "",
            "1\nHello\n",
            "1\n00:00:01 --> 00:00:02\nHi\n",
            "1\n00:61:01,000 --> 00:00:02,000\nHi\n",
            "1\n00:00:01,000 --> 00:00:02,000\na --> b\n",
        ] {
            assert!(srt_to_vtt(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn webvtt_is_known_by_its_first_line() {
        for vtt in ["WEBVTT", "WEBVTT\n\n00:00.000 --> 00:01.000\nHi", "\u{feff}WEBVTT - title\n", "WEBVTT\r\n"] {
            assert!(is_vtt(vtt), "{vtt:?}");
        }
        for not in ["WEBVTTX", "webvtt\n", "1\n00:00:01,000 --> 00:00:02,000\n", ""] {
            assert!(!is_vtt(not), "{not:?}");
        }
    }
}
