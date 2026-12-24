//! A per-peer limit on posts: a token bucket, in memory, nothing written down.
//!
//! Each peer has a bucket that holds up to `burst` tokens and gets `per_second` back every second; a post takes one. A peer is an
//! address (an IPv6 address counts as its /64, the smallest block one subscriber is given) or, behind Tor (`serve --onion`, WC-25b),
//! a circuit id. A peer is kept only as long as its bucket is below full (a sweep, at most once a second, drops the full ones), and
//! at most [`MAX_BUCKETS`] of them; nothing is logged.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// The most peers remembered at once in the tests. A server keeps to `posts.peers_remembered` in `limits.toml`: past it, full buckets
/// are dropped and, if that isn't enough, the table is emptied, so a flood of peers can't use more memory than the operator allows.
#[cfg(test)]
const MAX_BUCKETS: usize = 10_000;
/// How often at most the buckets that have filled up again are dropped.
const SWEEP_EVERY: Duration = Duration::from_secs(1);

/// Who a request is counted against.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Peer {
    /// The address the connection came from.
    Ip(IpAddr),
    /// The circuit id Tor put in the PROXY line (WC-25b). It is the only thing kept of an onion visitor.
    Circuit(u32),
}

impl std::fmt::Debug for Peer {
    /// Never shows the value: a peer is not something to log.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Peer::Ip(_) => f.write_str("Peer::Ip(..)"),
            Peer::Circuit(_) => f.write_str("Peer::Circuit(..)"),
        }
    }
}

/// How generous the limit is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RateLimit {
    /// Posts in a row an address may make.
    pub burst: u32,
    /// Posts per second it gets back.
    pub per_second: f64,
}

impl Default for RateLimit {
    /// Sixty posts at once, then one a second: far more than a person with a form, far less than a flood.
    fn default() -> Self {
        Self { burst: 60, per_second: 1.0 }
    }
}

struct Bucket {
    tokens: f64,
    at: Instant,
}

/// The buckets of every address seen.
pub struct Limiter {
    /// `None` when the operator set no post limit (`posts.burst` or `posts.per_hour` 0): every post is let through.
    limit: Option<RateLimit>,
    /// The most peers remembered at once (`posts.peers_remembered`).
    most_peers: usize,
    buckets: Mutex<Table>,
    /// Posts refused since the start.
    limited: AtomicU64,
}

struct Table {
    map: HashMap<Peer, Bucket>,
    swept: Option<Instant>,
}

/// What a bucket is kept under: an IPv6 address as its /64; a circuit as itself.
fn key(peer: Peer) -> Peer {
    match peer {
        Peer::Ip(IpAddr::V6(v6)) => {
            let s = v6.segments();
            Peer::Ip(IpAddr::V6(std::net::Ipv6Addr::new(s[0], s[1], s[2], s[3], 0, 0, 0, 0)))
        }
        other => other,
    }
}

impl Limiter {
    /// The limiter the operator's limits say: `posts.burst`, `posts.per_hour` and `posts.peers_remembered`.
    pub fn new(limits: &crate::Limits) -> Self {
        let limit = match (limits.post_burst, limits.post_per_hour) {
            (Some(burst), Some(per_hour)) => {
                Some(RateLimit { burst: u32::try_from(burst).unwrap_or(u32::MAX), per_second: per_hour as f64 / 3600.0 })
            }
            _ => None,
        };
        Self::with(limit, crate::Limits::count(limits.peers_remembered))
    }

    fn with(limit: Option<RateLimit>, most_peers: usize) -> Self {
        Self { limit, most_peers, buckets: Mutex::new(Table { map: HashMap::new(), swept: None }), limited: AtomicU64::new(0) }
    }

    /// Drops every bucket that has filled up again, at most once a second: a full bucket is the same as no bucket, so nothing is kept
    /// of a peer that has gone quiet.
    pub fn sweep(&self, now: Instant) {
        let mut table = self.buckets.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        self.sweep_table(&mut table, now);
    }

    fn sweep_table(&self, table: &mut Table, now: Instant) {
        if table.swept.is_some_and(|at| now.saturating_duration_since(at) < SWEEP_EVERY) {
            return;
        }
        table.swept = Some(now);
        let Some(limit) = self.limit else { return };
        let burst = f64::from(limit.burst);
        let rate = limit.per_second;
        table.map.retain(|_, b| b.tokens + now.saturating_duration_since(b.at).as_secs_f64() * rate < burst);
    }

    /// Whether `peer` may post at `now`; takes a token when it may.
    pub fn allow(&self, peer: Peer, now: Instant) -> bool {
        let Some(limit) = self.limit else { return true };
        let burst = f64::from(limit.burst);
        // A panic elsewhere can't have left the table half-written: take it back as it is.
        let mut table = self.buckets.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        self.sweep_table(&mut table, now);
        let peer = key(peer);
        if table.map.len() >= self.most_peers && !table.map.contains_key(&peer) {
            table.map.clear();
        }
        let bucket = table.map.entry(peer).or_insert(Bucket { tokens: burst, at: now });
        let waited = now.saturating_duration_since(bucket.at);
        bucket.tokens = (bucket.tokens + waited.as_secs_f64() * limit.per_second).min(burst);
        bucket.at = now;
        if bucket.tokens >= 1.0 {
            bucket.tokens -= 1.0;
            true
        } else {
            self.limited.fetch_add(1, Ordering::Relaxed);
            false
        }
    }

    /// How many posts have been refused since the start.
    pub fn limited(&self) -> u64 {
        self.limited.load(Ordering::Relaxed)
    }

    /// How many peers are remembered now (for the tests of what is kept).
    #[cfg(test)]
    fn remembered(&self) -> usize {
        self.buckets.lock().map(|t| t.map.len()).unwrap_or(0)
    }

    /// How long until a peer has a token again, rounded up to whole seconds, for `Retry-After`.
    pub fn retry_after(&self) -> Duration {
        let Some(limit) = self.limit else { return Duration::from_secs(1) };
        if limit.per_second <= 0.0 {
            return Duration::from_secs(60);
        }
        Duration::from_secs_f64((1.0 / limit.per_second).ceil().clamp(1.0, 3600.0))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn ip(text: &str) -> Peer {
        Peer::Ip(text.parse().unwrap())
    }

    #[test]
    fn a_bucket_runs_dry_and_fills_again() {
        let limiter = Limiter::with(Some(RateLimit { burst: 2, per_second: 1.0 }), MAX_BUCKETS);
        let peer = ip("192.0.2.1");
        let t = Instant::now();
        assert!(limiter.allow(peer, t));
        assert!(limiter.allow(peer, t));
        assert!(!limiter.allow(peer, t));
        assert!(limiter.allow(peer, t + Duration::from_millis(1100)));
        assert!(!limiter.allow(peer, t + Duration::from_millis(1100)));
    }

    #[test]
    fn addresses_have_their_own_and_a_v6_block_shares_one() {
        let limiter = Limiter::with(Some(RateLimit { burst: 1, per_second: 0.001 }), MAX_BUCKETS);
        let t = Instant::now();
        assert!(limiter.allow(ip("192.0.2.1"), t));
        assert!(limiter.allow(ip("192.0.2.2"), t));
        assert!(limiter.allow(ip("2001:db8:0:1::1"), t));
        assert!(!limiter.allow(ip("2001:db8:0:1:ffff::2"), t));
    }

    #[test]
    fn circuits_have_their_own_buckets() {
        let limiter = Limiter::with(Some(RateLimit { burst: 1, per_second: 0.001 }), MAX_BUCKETS);
        let t = Instant::now();
        assert!(limiter.allow(Peer::Circuit(1), t));
        assert!(!limiter.allow(Peer::Circuit(1), t));
        assert!(limiter.allow(Peer::Circuit(2), t));
        assert_eq!(limiter.limited(), 1);
    }

    #[test]
    fn a_peer_is_dropped_once_its_bucket_is_full_again() {
        let limiter = Limiter::with(Some(RateLimit { burst: 2, per_second: 1.0 }), MAX_BUCKETS);
        let t = Instant::now();
        assert!(limiter.allow(Peer::Circuit(7), t));
        assert!(limiter.allow(Peer::Circuit(8), t));
        assert_eq!(limiter.remembered(), 2);
        // Not yet full (half a token back of the one it needs), so still kept.
        limiter.sweep(t + Duration::from_millis(500));
        assert_eq!(limiter.remembered(), 2);
        // Full again: nothing is kept, whether the sweep is asked for or a post from another circuit comes.
        limiter.sweep(t + Duration::from_secs(3));
        assert_eq!(limiter.remembered(), 0);
        assert!(limiter.allow(Peer::Circuit(9), t + Duration::from_secs(3)));
        assert_eq!(limiter.remembered(), 1);
        assert!(limiter.allow(Peer::Circuit(10), t + Duration::from_secs(10)));
        assert_eq!(limiter.remembered(), 1, "9 filled up again and was dropped by the post from 10");
    }

    #[test]
    fn the_table_is_bounded() {
        let limiter = Limiter::with(Some(RateLimit { burst: 1, per_second: 0.0001 }), MAX_BUCKETS);
        let t = Instant::now();
        for n in 0..(MAX_BUCKETS as u32 + 50) {
            assert!(limiter.allow(Peer::Circuit(n), t));
        }
        assert!(limiter.remembered() <= MAX_BUCKETS);
    }

    #[test]
    fn a_peer_never_shows_its_value() {
        assert_eq!(format!("{:?}", Peer::Circuit(0xdead_beef)), "Peer::Circuit(..)");
        assert!(!format!("{:?}", ip("192.0.2.1")).contains("192"));
    }
}
