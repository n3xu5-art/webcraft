//! The one place a request leaves this crate. One request at a time, a `User-Agent` that names WebCraft and its version, a
//! timeout on each request, redirects followed by hand (at most five, so a loop ends), and an answer read only up to a limit.

use std::io::Read as _;
use std::time::{Duration, Instant};

use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};
use url::Url;

/// The most time one request may take, redirects not included: connecting, the answer and reading it.
pub const TIMEOUT: Duration = Duration::from_secs(10);
/// The most redirects followed for one address.
pub const MAX_REDIRECTS: u32 = 5;
/// The longest `Location` read.
const MAX_LOCATION: usize = 2048;

/// What a request is for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Head,
}

impl Method {
    fn name(self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Head => "HEAD",
        }
    }
}

/// One answer, headers and as much of the body as was asked for.
pub struct Reply {
    pub status: u16,
    pub content_type: Option<String>,
    pub location: Option<String>,
    /// What `X-Robots-Tag` says: rules for keeping the page, which `robots.txt` has no words for.
    pub robots_tag: Option<String>,
    pub body: Vec<u8>,
    /// The body is longer than the limit read.
    pub truncated: bool,
    pub ttfb: Duration,
    pub total: Duration,
}

pub struct Fetcher {
    agent: ureq::Agent,
    last: Option<Instant>,
}

/// `WebCraft/<version> (webcraft-cli check)`: names the product and its version, as `robots.txt` groups expect.
pub fn user_agent() -> String {
    format!("WebCraft/{} (webcraft-cli check)", env!("CARGO_PKG_VERSION"))
}

/// Finds a name's addresses and keeps to the public ones, so a stranger's site can't have a page of this machine's or this network's read.
#[derive(Debug)]
struct Outside(DefaultResolver);

impl Resolver for Outside {
    fn resolve(&self, uri: &ureq::http::Uri, config: &ureq::config::Config, timeout: NextTimeout) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let found = self.0.resolve(uri, config, timeout)?;
        if found.iter().all(|a| webcraft_model::is_public(a.ip())) {
            Ok(found)
        } else {
            Err(ureq::Error::Other("its address is on a private network".into()))
        }
    }
}

impl Fetcher {
    pub fn new() -> Fetcher {
        Fetcher { agent: ureq::Agent::new_with_config(Self::config(user_agent()).build()), last: None }
    }

    /// For [`crate::gather`]: it says who gathers, and unless `near` it reaches only addresses of the internet at large, itself and not
    /// through a proxy, which would look names up elsewhere.
    pub fn gathering(agent: String, near: bool) -> Fetcher {
        let config = Self::config(agent);
        let agent = if near {
            ureq::Agent::new_with_config(config.build())
        } else {
            ureq::Agent::with_parts(config.proxy(None).build(), DefaultConnector::default(), Outside(DefaultResolver::default()))
        };
        Fetcher { agent, last: None }
    }

    fn config(user_agent: String) -> ureq::config::ConfigBuilder<ureq::typestate::AgentScope> {
        let tls = ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
        ureq::Agent::config_builder()
            .tls_config(tls)
            .max_redirects(0)
            .max_redirects_will_error(false)
            .http_status_as_error(false)
            .timeout_global(Some(TIMEOUT))
            .user_agent(user_agent)
    }

    /// One request, no redirect followed: waits out `delay` since the last request, sends it, and reads at most `cap` bytes of the
    /// body. An error is a sentence.
    pub fn once(&mut self, method: Method, url: &Url, cap: u64, delay: Option<Duration>) -> Result<Reply, String> {
        if let (Some(delay), Some(last)) = (delay, self.last) {
            let wait = delay.saturating_sub(last.elapsed());
            if !wait.is_zero() {
                std::thread::sleep(wait);
            }
        }
        let started = Instant::now();
        let result = self.send(method, url, cap, started);
        self.last = Some(Instant::now());
        result
    }

    fn send(&self, method: Method, url: &Url, cap: u64, started: Instant) -> Result<Reply, String> {
        let request = ureq::http::Request::builder().method(method.name()).uri(url.as_str()).body(()).map_err(|e| sentence(&e.to_string()))?;
        let response = self.agent.run(request).map_err(|e| describe(&e))?;
        let ttfb = started.elapsed();
        let header =
            |name: &str, limit: usize| response.headers().get(name).and_then(|v| v.to_str().ok()).map(|v| v.chars().take(limit).collect::<String>());
        let status = response.status().as_u16();
        let content_type = header("content-type", 200);
        let location = header("location", MAX_LOCATION);
        let robots_tag = header("x-robots-tag", 200);
        let mut body = Vec::new();
        let mut truncated = false;
        if method == Method::Get && cap > 0 {
            let mut reader = response.into_body().into_reader().take(cap + 1);
            reader.read_to_end(&mut body).map_err(|e| describe_io(&e))?;
            if body.len() as u64 > cap {
                body.truncate(usize::try_from(cap).unwrap_or(usize::MAX));
                truncated = true;
            }
        }
        Ok(Reply { status, content_type, location, robots_tag, body, truncated, ttfb, total: started.elapsed() })
    }
}

/// What a failed request is, in words.
fn describe(error: &ureq::Error) -> String {
    match error {
        ureq::Error::Timeout(_) => "timed out".to_owned(),
        ureq::Error::Io(e) => describe_io(e),
        other => sentence(&other.to_string()),
    }
}

fn describe_io(error: &std::io::Error) -> String {
    match error.kind() {
        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => "timed out".to_owned(),
        std::io::ErrorKind::ConnectionRefused => "connection refused".to_owned(),
        _ => sentence(&error.to_string()),
    }
}

/// A message cut to a sentence's length: what a server or library says is not trusted to be short.
fn sentence(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).take(160).collect()
}
