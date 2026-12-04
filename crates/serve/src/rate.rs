//! A per-address limit on posts: a token bucket, in memory, nothing written down.
//!
//! Each address has a bucket that holds up to `burst` tokens and gets `per_second` back every second; a post takes one. An
//! IPv6 address counts as its /64, the smallest block one subscriber is given. The addresses are kept only as long as the
//! bucket is below full, and at most [`MAX_BUCKETS`] of them; nothing is logged.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// The most addresses remembered at once. Past it, the table is emptied: a flood of addresses can't use more memory than this.
const MAX_BUCKETS: usize = 10_000;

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
    limit: RateLimit,
    buckets: Mutex<HashMap<IpAddr, Bucket>>,
    /// Posts refused since the start.
    limited: AtomicU64,
}

/// The address a bucket is kept under: an IPv6 address as its /64.
fn key(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v6) => {
            let s = v6.segments();
            IpAddr::V6(std::net::Ipv6Addr::new(s[0], s[1], s[2], s[3], 0, 0, 0, 0))
        }
        v4 => v4,
    }
}

impl Limiter {
    pub fn new(limit: RateLimit) -> Self {
        Self { limit, buckets: Mutex::new(HashMap::new()), limited: AtomicU64::new(0) }
    }

    /// Whether `ip` may post at `now`; takes a token when it may.
    pub fn allow(&self, ip: IpAddr, now: Instant) -> bool {
        let burst = f64::from(self.limit.burst);
        // A panic elsewhere can't have left the table half-written: take it back as it is.
        let mut buckets = self.buckets.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if buckets.len() >= MAX_BUCKETS && !buckets.contains_key(&key(ip)) {
            buckets.clear();
        }
        let bucket = buckets.entry(key(ip)).or_insert(Bucket { tokens: burst, at: now });
        let waited = now.saturating_duration_since(bucket.at);
        bucket.tokens = (bucket.tokens + waited.as_secs_f64() * self.limit.per_second).min(burst);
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

    /// How long until `ip` has a token again, rounded up to whole seconds, for `Retry-After`.
    pub fn retry_after(&self) -> Duration {
        if self.limit.per_second <= 0.0 {
            return Duration::from_secs(60);
        }
        Duration::from_secs_f64((1.0 / self.limit.per_second).ceil().clamp(1.0, 3600.0))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_bucket_runs_dry_and_fills_again() {
        let limiter = Limiter::new(RateLimit { burst: 2, per_second: 1.0 });
        let ip: IpAddr = "192.0.2.1".parse().unwrap();
        let t = Instant::now();
        assert!(limiter.allow(ip, t));
        assert!(limiter.allow(ip, t));
        assert!(!limiter.allow(ip, t));
        assert!(limiter.allow(ip, t + Duration::from_millis(1100)));
        assert!(!limiter.allow(ip, t + Duration::from_millis(1100)));
    }

    #[test]
    fn addresses_have_their_own_and_a_v6_block_shares_one() {
        let limiter = Limiter::new(RateLimit { burst: 1, per_second: 0.001 });
        let t = Instant::now();
        assert!(limiter.allow("192.0.2.1".parse().unwrap(), t));
        assert!(limiter.allow("192.0.2.2".parse().unwrap(), t));
        assert!(limiter.allow("2001:db8:0:1::1".parse().unwrap(), t));
        assert!(!limiter.allow("2001:db8:0:1:ffff::2".parse().unwrap(), t));
    }
}
