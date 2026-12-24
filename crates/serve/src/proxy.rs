//! `serve --onion` (WC-25b, `docs/design.md` §21.1): what stands between Tor and the server.
//!
//! Tor, told `HiddenServiceExportCircuitID haproxy`, writes one line of PROXY protocol **version 1** (a text line, not version 2's
//! binary header) at the start of every connection it makes to the service, e.g. `PROXY TCP6 fc00:dead:beef:4dad::0:2a ::1 65535 80`
//! and CRLF. The source address is not an address: it is `fc00:dead:beef:4dad::/64` with the circuit's id in its last 32 bits.
//! Tor's spec: <https://spec.torproject.org/haproxy-proxy.html>.
//!
//! [`OnionListener`] reads that line before axum sees the connection and closes, sending nothing, any connection whose first bytes are
//! anything else: a Tor that isn't set to export circuit ids, or a program on this machine that isn't Tor, fails closed. The line is
//! read by hand, one byte at a time so nothing after it is taken from the request, at most [`MAX_LINE`] bytes, in at most
//! [`HEADER_WAIT`], into a buffer on the stack. Nothing here panics, and nothing is kept past the connection but the 32-bit id,
//! which goes only to the rate limiter's in-memory table; **it is never logged**.

use std::net::Ipv6Addr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use axum::extract::connect_info::Connected;
use axum::serve::{IncomingStream, Listener};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Semaphore, mpsc};

use crate::Log;
use crate::rate::Peer;

/// The longest line version 1 allows, CRLF included (PROXY protocol spec §2.1).
pub const MAX_LINE: usize = 107;
/// How long a connection has to send the line before it is closed.
pub const HEADER_WAIT: Duration = Duration::from_secs(5);
/// The connections that have sent a good line and wait for the server to take them.
const READY_QUEUE: usize = 64;

/// What a line must begin with. Only `TCP6`: Tor writes a circuit id as an IPv6 address, and `TCP4` and `UNKNOWN` carry none.
const PREFIX: &[u8] = b"PROXY TCP6 ";
/// The first 64 bits of every source address Tor writes (Tor's spec: `fc00:dead:beef:4dad::/64`).
const TOR_PREFIX: [u16; 4] = [0xfc00, 0xdead, 0xbeef, 0x4dad];

/// The circuit id of a PROXY line, or `None` for anything that isn't exactly one from Tor: `PROXY TCP6 <source> <destination>
/// <source port> <destination port>` and CRLF, the source inside Tor's block, the ports numbers, at most [`MAX_LINE`] bytes.
pub fn parse_line(line: &[u8]) -> Option<u32> {
    if line.len() > MAX_LINE {
        return None;
    }
    let body = line.strip_suffix(b"\r\n")?.strip_prefix(PREFIX)?;
    let text = std::str::from_utf8(body).ok()?;
    let mut parts = text.split(' ');
    let (source, destination, source_port, destination_port) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    let source: Ipv6Addr = source.parse().ok()?;
    let _destination: Ipv6Addr = destination.parse().ok()?;
    port(source_port)?;
    port(destination_port)?;
    if source.segments().get(..4)? != TOR_PREFIX {
        return None;
    }
    u32::try_from(source.to_bits() & 0xffff_ffff).ok()
}

/// A port as the digits of a number up to 65535, and nothing else (no sign, no space).
fn port(text: &str) -> Option<u16> {
    if text.is_empty() || text.len() > 5 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// Reads the PROXY line from the start of `io`, no more than the line itself, and gives the circuit id. `None` when the first bytes
/// aren't one, when it runs past [`MAX_LINE`], when the stream ends first or when `wait` runs out.
pub async fn read_header<R: AsyncRead + Unpin>(io: &mut R, wait: Duration) -> Option<u32> {
    tokio::time::timeout(wait, read_line(io)).await.ok().flatten()
}

async fn read_line<R: AsyncRead + Unpin>(io: &mut R) -> Option<u32> {
    let mut line = [0u8; MAX_LINE];
    let mut n = 0;
    loop {
        let mut one = [0u8; 1];
        io.read_exact(&mut one).await.ok()?;
        let byte = one[0];
        // Refuse at the first byte that can't belong to the line, so a version 2 header or an HTTP request costs one read.
        if n < PREFIX.len() && PREFIX.get(n) != Some(&byte) {
            return None;
        }
        *line.get_mut(n)? = byte;
        n += 1;
        if byte == b'\n' {
            return parse_line(line.get(..n)?);
        }
        if n == MAX_LINE {
            return None;
        }
    }
}

/// A listener for axum that gives it only the connections that began with a good PROXY line, each with its circuit.
///
/// A task accepts, and a task of its own per connection reads the line (so one slow connection waits for nothing but its own five
/// seconds); good ones come through a small queue. The listener's [`Listener::Addr`] is the connection's [`Peer`]; the address of
/// the other end of the socket (Tor, on this machine) is never looked at.
pub struct OnionListener {
    ready: mpsc::Receiver<(TcpStream, Peer)>,
    accepting: tokio::task::JoinHandle<()>,
}

impl OnionListener {
    /// Starts accepting on `listener`. `wait` is how long a connection has for its line ([`HEADER_WAIT`] in the command line). The
    /// first connection that is refused is logged, once, as a hint about `torrc`; none after it, and never with a circuit.
    ///
    /// At most `most_waiting` connections wait to send their line at once (`onion.waiting` in `limits.toml`; `None` is no limit); the
    /// rest are closed unread, so a flood of idle connections can't hold more tasks than the operator allows.
    pub fn new(listener: TcpListener, wait: Duration, most_waiting: crate::limits::Most, log: Log) -> Self {
        let (tx, ready) = mpsc::channel(READY_QUEUE);
        let waiting = Arc::new(Semaphore::new(crate::Limits::count(most_waiting).min(Semaphore::MAX_PERMITS)));
        let told = Arc::new(AtomicBool::new(false));
        let accepting = tokio::spawn(async move {
            loop {
                let accepted = tokio::select! {
                    a = listener.accept() => a,
                    () = tx.closed() => return,
                };
                let Ok((mut stream, _)) = accepted else {
                    // A failed accept (no file handles left, a connection reset) is waited out, not spun on.
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    continue;
                };
                let Ok(slot) = waiting.clone().try_acquire_owned() else {
                    continue;
                };
                let (tx, told, log) = (tx.clone(), told.clone(), log.clone());
                tokio::spawn(async move {
                    let circuit = read_header(&mut stream, wait).await;
                    drop(slot);
                    match circuit {
                        Some(id) => {
                            let _ = tx.send((stream, Peer::Circuit(id))).await;
                        }
                        None => {
                            if !told.swap(true, Ordering::Relaxed) {
                                log(
                                    "a connection that didn't begin with Tor's PROXY line was closed (is HiddenServiceExportCircuitID haproxy in torrc? --print-torrc shows the lines); later ones are closed without a message",
                                );
                            }
                        }
                    }
                });
            }
        });
        Self { ready, accepting }
    }
}

impl Drop for OnionListener {
    fn drop(&mut self) {
        self.accepting.abort();
    }
}

impl Listener for OnionListener {
    type Io = TcpStream;
    type Addr = Peer;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        match self.ready.recv().await {
            Some(ready) => ready,
            // The accepting task only ends when this listener is dropped, so this is never reached; waiting forever is the safe answer.
            None => std::future::pending().await,
        }
    }

    fn local_addr(&self) -> std::io::Result<Self::Addr> {
        // There is no address to give that isn't Tor's, and nothing asks.
        Ok(Peer::Circuit(0))
    }
}

impl Connected<IncomingStream<'_, OnionListener>> for Peer {
    fn connect_info(stream: IncomingStream<'_, OnionListener>) -> Self {
        *stream.remote_addr()
    }
}

impl Connected<IncomingStream<'_, TcpListener>> for Peer {
    fn connect_info(stream: IncomingStream<'_, TcpListener>) -> Self {
        Peer::Ip(stream.remote_addr().ip())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const GOOD: &[u8] = b"PROXY TCP6 fc00:dead:beef:4dad::0:2a ::1 65535 80\r\n";

    /// A small deterministic generator (xorshift64*), so the fuzzing below is the same on every run.
    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
        }
        fn below(&mut self, n: usize) -> usize {
            usize::try_from(self.next() % (n as u64).max(1)).unwrap_or(0)
        }
    }

    #[test]
    fn tors_own_example_gives_its_circuit() {
        assert_eq!(parse_line(GOOD), Some(0x2a));
        assert_eq!(parse_line(b"PROXY TCP6 fc00:dead:beef:4dad:0:0:dead:beef ::1 1 2\r\n"), Some(0xdead_beef));
    }

    #[test]
    fn anything_but_one_good_line_is_refused() {
        let refused: &[&[u8]] = &[
            b"",
            b"\r\n",
            b"PROXY TCP4 192.0.2.1 192.0.2.2 1 2\r\n",
            b"PROXY UNKNOWN\r\n",
            b"PROXY TCP6 fc00:dead:beef:4dae::0:2a ::1 65535 80\r\n",
            b"PROXY TCP6 2001:db8::2a ::1 65535 80\r\n",
            b"PROXY TCP6 fc00:dead:beef:4dad::0:2a ::1 65535 80\n",
            b"PROXY TCP6 fc00:dead:beef:4dad::0:2a ::1 65535 80",
            b"PROXY TCP6 fc00:dead:beef:4dad::0:2a ::1 65535\r\n",
            b"PROXY TCP6 fc00:dead:beef:4dad::0:2a ::1 65535 80 9\r\n",
            b"PROXY TCP6 fc00:dead:beef:4dad::0:2a ::1 65536 80\r\n",
            b"PROXY TCP6 fc00:dead:beef:4dad::0:2a ::1 +1 80\r\n",
            b"PROXY TCP6 fc00:dead:beef:4dad::0:2a ::1 -1 80\r\n",
            b"PROXY TCP6 fc00:dead:beef:4dad::0:2a ::1  1 80\r\n",
            b"PROXY TCP6 fc00:dead:beef:4dad::0:2a nope 1 80\r\n",
            b"PROXY TCP6 fc00:dead:beef:4dad::0:2a 127.0.0.1 1 80\r\n",
            b"proxy TCP6 fc00:dead:beef:4dad::0:2a ::1 1 80\r\n",
            b"PROXY TCP6 fc00:dead:beef:4dad::0:2a ::1 1 80\r\r\n",
            b"PROXY TCP6 fc00:dead:beef:4dad::0:2a ::1 1 80\r\n\r\n",
            b"PROXY TCP6 fc00:dead:beef:4dad::0:2a\xff ::1 1 80\r\n",
            b"\r\n\r\n\0\r\nQUIT\n\x21\x11\x00\x0c",
            b"GET / HTTP/1.1\r\n",
        ];
        for line in refused {
            assert_eq!(parse_line(line), None, "{:?}", String::from_utf8_lossy(line));
        }
    }

    #[test]
    fn the_longest_good_line_is_accepted_and_one_over_107_is_not() {
        let longest = b"PROXY TCP6 fc00:dead:beef:4dad:0000:0000:ffff:ffff ffff:ffff:ffff:ffff:ffff:ffff:ffff:ffff 65535 65535\r\n";
        assert!(longest.len() <= MAX_LINE);
        assert_eq!(parse_line(longest), Some(u32::MAX));
        let mut long = longest.to_vec();
        long.splice(long.len() - 2..long.len() - 2, std::iter::repeat_n(b' ', MAX_LINE));
        assert!(long.len() > MAX_LINE);
        assert_eq!(parse_line(&long), None);
    }

    #[tokio::test]
    async fn it_reads_the_line_and_nothing_after_it() {
        let mut bytes = GOOD.to_vec();
        bytes.extend_from_slice(b"GET / HTTP/1.1\r\n\r\n");
        let mut io = &bytes[..];
        assert_eq!(read_header(&mut io, Duration::from_secs(1)).await, Some(0x2a));
        assert_eq!(io, b"GET / HTTP/1.1\r\n\r\n");
    }

    #[tokio::test]
    async fn it_stops_reading_at_the_first_wrong_byte_and_at_107() {
        let mut io = &b"\r\n\r\n\0\r\nQUIT\n and more"[..];
        assert_eq!(read_header(&mut io, Duration::from_secs(1)).await, None);
        assert_eq!(io.len(), "\r\n\r\n\0\r\nQUIT\n and more".len() - 1, "one byte was read");
        let mut long = b"PROXY TCP6 ".to_vec();
        long.extend(std::iter::repeat_n(b'f', 500));
        let mut io = &long[..];
        assert_eq!(read_header(&mut io, Duration::from_secs(1)).await, None);
        assert_eq!(io.len(), long.len() - MAX_LINE, "no more than 107 bytes were read");
    }

    #[tokio::test]
    async fn a_slow_line_runs_out_of_time() {
        let (mut client, mut server) = tokio::io::duplex(64);
        tokio::io::AsyncWriteExt::write_all(&mut client, b"PROXY TCP6 fc00:").await.unwrap();
        assert_eq!(read_header(&mut server, Duration::from_millis(100)).await, None);
    }

    #[tokio::test]
    async fn fuzzed_garbage_truncations_and_mutations_never_panic() {
        let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
        let mut accepted = 0;
        for case in 0..10_000 {
            let bytes: Vec<u8> = match case % 4 {
                // Pure garbage of any length, some past the limit.
                0 => (0..rng.below(260)).map(|_| rng.next().to_le_bytes()[0]).collect(),
                // A good line cut short.
                1 => GOOD[..rng.below(GOOD.len() + 1)].to_vec(),
                // A good line with a few bytes changed.
                2 => {
                    let mut line = GOOD.to_vec();
                    for _ in 0..=rng.below(4) {
                        let at = rng.below(line.len());
                        line[at] = rng.next().to_le_bytes()[0];
                    }
                    line
                }
                // Printable noise that begins like a line.
                _ => {
                    let mut line = b"PROXY TCP6 ".to_vec();
                    line.extend((0..rng.below(130)).map(|_| b" :0123456789abcdefABCDEF\r\n"[rng.below(26)]));
                    line
                }
            };
            let parsed = parse_line(&bytes);
            let mut io = &bytes[..];
            let read = read_header(&mut io, Duration::from_secs(1)).await;
            if parsed.is_some() {
                accepted += 1;
                assert_eq!(read, parsed, "the reader and the parser agree on a whole line");
            }
            assert!(bytes.len() - io.len() <= MAX_LINE, "never reads past the limit");
        }
        assert!(accepted > 0, "the fuzzing does reach good lines");
    }
}
