//! Audio, video and large files sent from disk (issue #196b, `docs/design.md` §35.2): opened again for each request, the same safe way the
//! folder is read at start, and sent a part at a time. One byte range (RFC 9110 §14) gives `206 Partial Content`, a range outside the
//! file gives `416`, and anything else (no range, several, another unit, an `If-Range` this server can't judge) gives the whole file.

use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::Path;
use std::pin::Pin;
use std::task::{Context, Poll};

use axum::body::{Body, Bytes, HttpBody};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::response::Response;
use http_body::{Frame, SizeHint};
use tokio::sync::mpsc;

use crate::files::MAX_DISK_FILE_BYTES;
use crate::store::picture_piece;

/// How much is read from disk at a time: 64 KiB.
const PIECE: usize = 64 * 1024;
/// How many pieces may wait to be sent: what a slow reader makes the server hold, at most, is this many pieces.
const WAITING: usize = 4;

/// What a request's `Range` asks of a file of `len` bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Want {
    /// The whole file.
    Whole,
    /// The bytes from `.0` to `.1`, both included.
    Part(u64, u64),
    /// A range wholly outside the file.
    Outside,
}

/// What `range`, a `Range` header's value, asks of a file of `len` bytes. With `if_range` (the request had an `If-Range`, which this
/// server keeps no validator to judge), the whole file, as RFC 9110 §13.1.5 says.
pub(crate) fn want(range: Option<&str>, if_range: bool, len: u64) -> Want {
    let Some(spec) = range.filter(|_| !if_range).and_then(|r| r.trim().strip_prefix("bytes=")) else { return Want::Whole };
    if spec.contains(',') {
        return Want::Whole; // Several ranges: the whole file, which RFC 9110 allows, rather than a multipart answer.
    }
    let Some((first, last)) = spec.trim().split_once('-') else { return Want::Whole };
    let number = |s: &str| (!s.is_empty() && s.len() <= 20 && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse::<u64>().ok()).flatten();
    match (first.trim(), last.trim()) {
        ("", suffix) => match number(suffix) {
            Some(0) => Want::Outside,
            Some(_) if len == 0 => Want::Outside,
            Some(n) => Want::Part(len.saturating_sub(n), len - 1),
            None => Want::Whole,
        },
        (from, "") => match number(from) {
            Some(a) if a < len => Want::Part(a, len - 1),
            Some(_) => Want::Outside,
            None => Want::Whole,
        },
        (from, to) => match (number(from), number(to)) {
            (Some(a), Some(b)) if a > b => Want::Whole, // Not a valid range: ignored.
            (Some(a), Some(b)) if a < len => Want::Part(a, b.min(len - 1)),
            (Some(_), Some(_)) => Want::Outside,
            _ => Want::Whole,
        },
    }
}

/// The answer for `relative`, a file of the site's folder `root` that is sent from disk.
pub(crate) async fn from_disk(root: &Path, relative: &str, content_type: &'static str, method: &Method, headers: &HeaderMap) -> Response {
    let (root, rel) = (root.to_path_buf(), relative.to_owned());
    let Ok(Ok((file, len))) = tokio::task::spawn_blocking(move || webcraft_export::open_plain(&root, &rel, MAX_DISK_FILE_BYTES)).await else {
        // Gone, or no longer a plain file, since the server started.
        return crate::app::not_found();
    };
    let range = headers.get(header::RANGE).and_then(|v| v.to_str().ok());
    let (status, start, count) = match want(range, headers.contains_key(header::IF_RANGE), len) {
        Want::Whole => (StatusCode::OK, 0, len),
        Want::Part(a, b) => (StatusCode::PARTIAL_CONTENT, a, b - a + 1),
        Want::Outside => {
            let mut r = Response::new(Body::empty());
            *r.status_mut() = StatusCode::RANGE_NOT_SATISFIABLE;
            insert(&mut r, header::CONTENT_RANGE, format!("bytes */{len}"));
            r.headers_mut().insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
            return r;
        }
    };
    let body = if *method == Method::HEAD { Body::empty() } else { Body::new(pieces(file, start, count)) };
    let mut r = Response::new(body);
    *r.status_mut() = status;
    r.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    r.headers_mut().insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    insert(&mut r, header::CONTENT_LENGTH, count.to_string());
    if status == StatusCode::PARTIAL_CONTENT {
        insert(&mut r, header::CONTENT_RANGE, format!("bytes {start}-{}/{len}", start + count - 1));
    }
    r
}

fn insert(r: &mut Response, name: header::HeaderName, value: String) {
    if let Ok(v) = HeaderValue::try_from(value) {
        r.headers_mut().insert(name, v);
    }
}

/// `count` bytes of `file` from `start`, read on a blocking thread a piece at a time and sent as they are asked for. The reading stops when
/// the answer is dropped (the reader went away) or the bytes are all sent; a file that came up short ends the answer with an error, so the
/// connection is closed rather than the answer left shorter than its `Content-Length` says.
fn pieces(mut file: std::fs::File, start: u64, count: u64) -> Pieces {
    let (tx, rx) = mpsc::channel(WAITING);
    tokio::task::spawn_blocking(move || {
        if let Err(e) = file.seek(SeekFrom::Start(start)) {
            let _ = tx.blocking_send(Err(e));
            return;
        }
        let mut left = count;
        let mut buf = vec![0u8; PIECE];
        while left > 0 {
            let want = usize::try_from(left).map_or(PIECE, |l| l.min(PIECE));
            let piece = match file.read(&mut buf[..want]) {
                Ok(0) => Err(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "the file came up short")),
                Ok(n) => Ok(Bytes::copy_from_slice(&buf[..n])),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => Err(e),
            };
            let failed = piece.is_err();
            if let Ok(p) = &piece {
                left -= p.len() as u64;
            }
            if tx.blocking_send(piece).is_err() || failed {
                return;
            }
        }
    });
    Pieces { rx, left: count }
}

/// The picture `id` of `size` bytes, read from the database a piece at a time as it is asked for: someone who asks for many and reads none makes
/// the server hold a piece or two of each. One that is taken away meanwhile ends the answer with an error.
pub(crate) fn kept(reader: sqlx::SqlitePool, id: String, size: u64) -> Pieces {
    let (tx, rx) = mpsc::channel(1);
    tokio::spawn(async move {
        for at in 0.. {
            let piece = match picture_piece(&reader, &id, at).await {
                Ok(Some(piece)) => Ok(Bytes::from(piece)),
                Ok(None) => return,
                Err(_) => Err(std::io::Error::other("the picture couldn't be read")),
            };
            let failed = piece.is_err();
            if tx.send(piece).await.is_err() || failed {
                return;
            }
        }
    });
    Pieces { rx, left: size }
}

/// The body of an answer sent from disk.
pub(crate) struct Pieces {
    rx: mpsc::Receiver<std::io::Result<Bytes>>,
    left: u64,
}

impl HttpBody for Pieces {
    type Data = Bytes;
    type Error = std::io::Error;

    fn poll_frame(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Result<Frame<Bytes>, std::io::Error>>> {
        if self.left == 0 {
            return Poll::Ready(None);
        }
        match self.rx.poll_recv(cx) {
            Poll::Ready(Some(Ok(piece))) => {
                self.left = self.left.saturating_sub(piece.len() as u64);
                Poll::Ready(Some(Ok(Frame::data(piece))))
            }
            Poll::Ready(Some(Err(e))) => Poll::Ready(Some(Err(e))),
            Poll::Ready(None) => Poll::Ready(Some(Err(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "the file came up short")))),
            Poll::Pending => Poll::Pending,
        }
    }

    fn is_end_stream(&self) -> bool {
        self.left == 0
    }

    fn size_hint(&self) -> SizeHint {
        SizeHint::with_exact(self.left)
    }
}

#[cfg(test)]
mod tests {
    use std::future::poll_fn;
    use std::pin::Pin;

    use axum::body::HttpBody;

    use super::{Want, kept, want};

    #[tokio::test]
    async fn a_picture_that_nobody_reads_on_is_not_held() {
        let one = sqlx::sqlite::SqlitePoolOptions::new().max_connections(1);
        let pool = one.connect("sqlite::memory:").await.expect("opens");
        sqlx::query("CREATE TABLE _picture_bytes (id, at, bytes)").execute(&pool).await.expect("makes");
        for at in 0..50i64 {
            sqlx::query("INSERT INTO _picture_bytes VALUES ('a', ?1, ?2)").bind(at).bind(vec![7u8; 10]).execute(&pool).await.expect("keeps");
        }
        let mut whole = kept(pool.clone(), "a".into(), 500);
        let mut next = async || poll_fn(|cx| Pin::new(&mut whole).poll_frame(cx)).await;
        assert!(next().await.is_some_and(|f| f.is_ok()));
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        sqlx::query("DELETE FROM _picture_bytes").execute(&pool).await.expect("deletes");
        let mut more = 0;
        while next().await.expect("an end that says it is short").is_ok() {
            more += 1;
        }
        assert!(more <= 3, "{more} pieces were held for a reader who asked for one");
    }

    #[test]
    fn one_range_is_read_as_rfc_9110_says() {
        let w = |r: &str| want(Some(r), false, 100);
        assert_eq!(w("bytes=0-9"), Want::Part(0, 9));
        assert_eq!(w("bytes=90-"), Want::Part(90, 99));
        assert_eq!(w("bytes=90-500"), Want::Part(90, 99), "a last byte past the end is the end");
        assert_eq!(w("bytes=-10"), Want::Part(90, 99));
        assert_eq!(w("bytes=-500"), Want::Part(0, 99), "a suffix longer than the file is the whole of it");
        assert_eq!(w("bytes=100-"), Want::Outside);
        assert_eq!(w("bytes=100-200"), Want::Outside);
        assert_eq!(w("bytes=-0"), Want::Outside);
        assert_eq!(want(Some("bytes=0-"), false, 0), Want::Outside, "an empty file has no first byte");
        for whole in ["bytes=0-1,5-6", "items=0-1", "bytes=9-1", "bytes=a-b", "bytes=-", "bytes=", "0-1", "bytes=1-2-3", "bytes=+1-2"] {
            assert_eq!(w(whole), Want::Whole, "{whole}");
        }
        assert_eq!(want(None, false, 100), Want::Whole);
        assert_eq!(want(Some("bytes=0-9"), true, 100), Want::Whole, "an If-Range this server can't judge");
        assert_eq!(w("bytes=99999999999999999999999-"), Want::Whole, "a number too large to read is no range");
    }
}
