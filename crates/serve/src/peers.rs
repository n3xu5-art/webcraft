//! Services apart: messages between `serve` processes over CloudEvents (WC-26c, `docs/design.md` §22.1).
//!
//! **Sending.** The dispatcher of WC-26b, for a message whose receiving service is run by another process, POSTs it to that peer's
//! `/_webcraft/events` as a CloudEvent in structured mode (`application/cloudevents+json`), signed with HMAC-SHA256 over
//! `timestamp + "." + body`, keyed with the cluster key. The request is ureq 3 in `spawn_blocking` (as sign-in's is): no redirect is
//! followed, it has 10 seconds, and at most 1 MiB of the answer is read.
//!
//! **Receiving.** An event is judged in this order, so a hostile one costs as little as possible, and **nothing is parsed before its
//! signature has verified**: its size and its content type, then its timestamp (within 300 s of now), then the signature (the `hmac`
//! crate's `verify_slice`, which compares in constant time; a MAC is never compared with `==`), and only then the JSON. A bad signature
//! and a bad timestamp get the same answer, a 401, so neither is told apart. Then exactly WC-26b's delivery (`messages::run_message`).
//!
//! **Secrets.** The key is read from the environment, is never printed, and `Debug` hides it. No log line, answer or status holds the
//! key, a signature, a body or `data`: the only words that leave here are fixed phrases, a service's id from the site file and a status
//! number.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use axum::body::to_bytes;
use axum::extract::Request;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::response::Response;
use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
use chrono::{DateTime, SecondsFormat};
use hmac::{Hmac, Mac};
use openidconnect::url::{Host, Url};
use serde_json::{Value, json};
use sha2::Sha256;
use webcraft_model::{Profile, SITE_SERVICE, Site, Trigger};

use crate::app::{AppState, error, respond};
use crate::messages::{Outcome, plain, run_message, taker};
use crate::rate::Peer;
use crate::{Env, Log, ServeError};

/// The path an event is POSTed to.
pub const EVENTS_PATH: &str = "/_webcraft/events";
/// The environment variable the cluster key is read from.
pub const KEY_VARIABLE: &str = "WEBCRAFT_CLUSTER_KEY";
/// The fewest bytes the key has once decoded.
pub const MIN_KEY: usize = 32;
/// How far a timestamp may be from now, in seconds, either way.
pub const SKEW: i64 = 300;
/// The most bytes of an event's body with the default limits (`Limits::event_bytes` is the operator's).
pub const MAX_EVENT: usize = 2 * 64 * 1024 + 4096;
/// The header the timestamp (unix seconds, in decimal) is in.
pub const TIMESTAMP_HEADER: &str = "X-WebCraft-Timestamp";
/// The header the signature (`v1=` and the hex of the MAC) is in.
pub const SIGNATURE_HEADER: &str = "X-WebCraft-Signature";
/// The media type of a CloudEvent in structured mode with a JSON body.
pub const CONTENT_TYPE: &str = "application/cloudevents+json";
/// What `type` begins with: the rest is the message's name.
const TYPE_PREFIX: &str = "webcraft.message.";
/// How long one POST to a peer may take.
const SEND_TIME: Duration = Duration::from_secs(10);
/// The longest `id` or `source` taken, in characters.
const MAX_ATTRIBUTE: usize = 256;

type HmacSha256 = Hmac<Sha256>;

/// The key the services of one site share. Never printed: [`Debug`] says nothing of it.
pub struct Key(Vec<u8>);

impl std::fmt::Debug for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Key(..)")
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.is_ascii() {
        return None;
    }
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok()).collect()
}

impl Key {
    /// Reads and decodes `WEBCRAFT_CLUSTER_KEY` (base64, standard or URL-safe, padded or not). A refusal names the variable and never a
    /// value.
    pub fn from_env(env: &Env) -> Result<Self, ServeError> {
        let Some(text) = env(KEY_VARIABLE).map(|v| v.trim().to_owned()).filter(|v| !v.is_empty()) else {
            return Err(ServeError::new(format!(
                "{KEY_VARIABLE} is not set: services run apart share a key of at least {MIN_KEY} random bytes, written in base64 (for example from `openssl rand -base64 32`)"
            )));
        };
        let Ok(bytes) = STANDARD
            .decode(&text)
            .or_else(|_| STANDARD_NO_PAD.decode(&text))
            .or_else(|_| URL_SAFE.decode(&text))
            .or_else(|_| URL_SAFE_NO_PAD.decode(&text))
        else {
            return Err(ServeError::new(format!("{KEY_VARIABLE} is not base64")));
        };
        if bytes.len() < MIN_KEY {
            return Err(ServeError::new(format!("{KEY_VARIABLE} is too short: it must decode to at least {MIN_KEY} bytes")));
        }
        Ok(Self(bytes))
    }

    /// The MAC over `timestamp + "." + body`, not yet finished.
    fn mac(&self, timestamp: &str, body: &[u8]) -> Option<HmacSha256> {
        let mut mac = HmacSha256::new_from_slice(&self.0).ok()?;
        mac.update(timestamp.as_bytes());
        mac.update(b".");
        mac.update(body);
        Some(mac)
    }

    /// The signature header's value for a body sent at `timestamp`: `v1=` and the hex of the MAC.
    pub fn sign(&self, timestamp: &str, body: &[u8]) -> Option<String> {
        Some(format!("v1={}", hex(&self.mac(timestamp, body)?.finalize().into_bytes())))
    }

    /// Whether `signature` (a header's value) is this key's signature of the body. The comparison is `verify_slice`'s, in constant time.
    pub fn verify(&self, timestamp: &str, body: &[u8], signature: &str) -> bool {
        let Some(tag) = signature.strip_prefix("v1=").and_then(unhex) else { return false };
        match self.mac(timestamp, body) {
            Some(mac) => mac.verify_slice(&tag).is_ok(),
            None => false,
        }
    }
}

/// What the receiver has refused, by kind (the status counts these).
#[derive(Clone, Copy)]
enum Kind {
    Signature,
    Timestamp,
    Format,
    Unknown,
}

/// What the sender knows of one peer.
pub struct PeerState {
    /// The address events are POSTed to.
    url: String,
    /// When the last event was delivered, in seconds since 1970; 0 when none has been.
    last_delivered: AtomicI64,
    /// Events that were not delivered by a try, since the start.
    failures: AtomicU64,
    last_reason: Mutex<Option<String>>,
    /// Whether the last try failed: the log says so when this changes, not at every try.
    failing: AtomicBool,
}

/// What the status says of one peer.
pub struct PeerStats {
    pub last_delivered: Option<i64>,
    pub failures: u64,
    pub last_failure_reason: Option<String>,
}

/// What the receiver has refused since the start.
#[derive(Default)]
pub struct Refused {
    signature: AtomicU64,
    timestamp: AtomicU64,
    format: AtomicU64,
    unknown: AtomicU64,
}

impl Refused {
    /// The counts: signature, timestamp, format, unknown.
    pub fn counts(&self) -> [u64; 4] {
        [&self.signature, &self.timestamp, &self.format, &self.unknown].map(|c| c.load(Ordering::Relaxed))
    }
}

/// How one send ended.
pub enum Sent {
    /// A 2xx.
    Delivered,
    /// A 409 `{"seen": true}`: the peer ran it before.
    Again,
    /// It can't get better.
    Dead(String),
    /// Try again later.
    Retry(String),
}

/// What a service run apart needs: the key, its peers, and the one HTTP client.
pub struct Cluster {
    key: Key,
    pub peers: BTreeMap<String, PeerState>,
    agent: ureq::Agent,
    refused: Refused,
    log: Log,
}

/// An address a peer may have, as the address events are POSTed to. `service` is only named in a refusal, never the address, which can
/// hold what shouldn't be repeated.
///
/// With `private_network` (`--private-network`, WC-26d), `http://` is also allowed to a host that is a single DNS label (no dot: a
/// container's or a Compose service's name) or a private address (RFC 1918, RFC 4193 or loopback). See [`private_host`].
fn event_url(service: &str, text: &str, onion_profile: bool, private_network: bool) -> Result<String, ServeError> {
    let wrong = |why: &str| ServeError::new(format!("the --peer address of {service} {why}"));
    let url = Url::parse(text.trim()).map_err(|_| wrong("isn't an address"))?;
    if !url.username().is_empty() || url.password().is_some() || url.query().is_some() || url.fragment().is_some() {
        return Err(wrong("can't hold a name, a password, a query or a fragment"));
    }
    let loopback = match url.host() {
        Some(Host::Ipv4(a)) => a.is_loopback(),
        Some(Host::Ipv6(a)) => a.is_loopback(),
        Some(Host::Domain(d)) => d.eq_ignore_ascii_case("localhost") || d.to_ascii_lowercase().ends_with(".localhost"),
        None => return Err(wrong("has no host")),
    };
    let onion = matches!(url.host(), Some(Host::Domain(d)) if d.to_ascii_lowercase().ends_with(".onion"));
    // `--private-network` is refused under the onion profile before this is reached; it is also not honoured here, whatever the caller says.
    let private = private_network && !onion_profile && url.host().as_ref().is_some_and(private_host);
    // Reaching an .onion address needs Tor's SOCKS proxy, and the HTTP client here has none: accepting one would let every message to
    // it fail for seven days and then die. Refused until that exists; services under the onion profile run on one machine meanwhile.
    if onion {
        return Err(wrong(
            "is an .onion address, which needs Tor's SOCKS proxy, and webcraft-cli serve can't use one yet: run these services on one machine",
        ));
    }
    let allowed = match url.scheme() {
        "https" => !onion_profile || onion,
        "http" => loopback || private || (onion_profile && onion),
        _ => false,
    };
    if !allowed {
        return Err(wrong(if onion_profile {
            "must be http:// on this machine: the onion profile allows services only on one machine for now (between machines they will go over onion addresses)"
        } else if private_network {
            "must be https://, or http:// to a service name with no dot or a private address (with --private-network), or loopback"
        } else {
            "must be https://, or http:// on this machine (loopback); inside a private network that you keep private, --private-network allows a service name or a private address"
        }));
    }
    Ok(format!("{}{EVENTS_PATH}", url.as_str().trim_end_matches('/')))
}

/// Whether a peer's host is one `--private-network` allows plain `http://` to (WC-26d, `docs/design.md` §22.1): a single DNS label with no
/// dot (a container's or a Compose service's name, which only that network resolves), an RFC 1918 IPv4 address (`10/8`, `172.16/12`,
/// `192.168/16`), an RFC 4193 IPv6 address (`fc00::/7`), or a loopback address. A name with a dot is public DNS's to answer, so it is not
/// allowed, and neither is a link-local address, an IPv4 address written inside an IPv6 one, or anything unspecified.
fn private_host(host: &Host<&str>) -> bool {
    match host {
        Host::Domain(d) => {
            !d.is_empty()
                && !d.contains('.')
                && d.len() <= 63
                && d.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
                && !d.bytes().all(|b| b.is_ascii_digit())
        }
        Host::Ipv4(a) => a.is_private() || a.is_loopback(),
        Host::Ipv6(a) => a.is_unique_local() || a.is_loopback(),
    }
}

/// `--peer <service-id>=<address>` as `(id, address)`. A refusal never repeats what was typed.
pub fn parse_peer(text: &str) -> Result<(String, String), ServeError> {
    match text.split_once('=') {
        Some((id, url)) if !id.is_empty() && !url.is_empty() && !id.chars().any(char::is_control) => Ok((id.to_owned(), url.to_owned())),
        _ => Err(ServeError::new("--peer is <service-id>=<address>, like orders=https://orders.example.org")),
    }
}

impl Cluster {
    /// Checks everything a service run apart needs and makes it: the key, each peer's address, and a peer for each service this one
    /// sends to.
    pub fn setup(site: &Site, local: &str, peers: &[(String, String)], private_network: bool, env: &Env, log: Log) -> Result<Self, ServeError> {
        let key = Key::from_env(env)?;
        let onion_profile = site.profile == Profile::Onion;
        if private_network && onion_profile {
            return Err(ServeError::new(
                "--private-network can't be used with a site that has the onion profile: its peers are on one machine or over onion addresses, never on a network read in plain",
            ));
        }
        let mut known = BTreeMap::new();
        for (id, address) in peers {
            let others = crate::store::service_ids(&site.backend);
            if !others.iter().any(|s| s == id) {
                return Err(ServeError::new(format!("--peer names {id:?}, which is not a service of this site")));
            }
            if id == local {
                return Err(ServeError::new(format!("--peer names {id:?}, the service this process runs")));
            }
            if known.contains_key(id) {
                return Err(ServeError::new(format!("--peer {id} is given twice")));
            }
            let url = event_url(id, address, onion_profile, private_network)?;
            known.insert(
                id.clone(),
                PeerState {
                    url,
                    last_delivered: AtomicI64::new(0),
                    failures: AtomicU64::new(0),
                    last_reason: Mutex::new(None),
                    failing: AtomicBool::new(false),
                },
            );
        }
        // Each service this one sends to needs a peer.
        for flow in &site.backend.flows {
            if site.backend.service_of_flow(&flow.id).unwrap_or(SITE_SERVICE) != local {
                continue;
            }
            for node in &flow.nodes {
                if let webcraft_model::NodeKind::Send { message } = &node.kind
                    && let Some((receiver, _)) = taker_of(site, message)
                    && receiver != local
                    && !known.contains_key(receiver)
                {
                    return Err(ServeError::new(format!(
                        "the service {receiver} has no --peer: {local} sends it the message {message} (use --peer {receiver}=https://...)"
                    )));
                }
            }
        }
        // No redirect is followed: one is the way an address could send an event, and the signature with it, somewhere it was not meant to go.
        let tls = ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
        let config = ureq::Agent::config_builder()
            .tls_config(tls)
            .timeout_global(Some(SEND_TIME))
            .max_redirects(0)
            // A refusal is an answer to read, not an error.
            .http_status_as_error(false)
            .build();
        Ok(Self { key, peers: known, agent: ureq::Agent::new_with_config(config), refused: Refused::default(), log })
    }

    /// What the receiver has refused since the start.
    pub fn refused(&self) -> &Refused {
        &self.refused
    }

    /// What the status says of one peer.
    pub fn stats(&self, peer: &PeerState) -> PeerStats {
        let at = peer.last_delivered.load(Ordering::Relaxed);
        PeerStats {
            last_delivered: (at > 0).then_some(at),
            failures: peer.failures.load(Ordering::Relaxed),
            last_failure_reason: peer.last_reason.lock().map(|r| r.clone()).unwrap_or_default(),
        }
    }

    fn delivered(&self, sender: &str, service: &str, peer: &PeerState, now: i64) {
        peer.last_delivered.store(now.max(1), Ordering::Relaxed);
        if peer.failing.swap(false, Ordering::Relaxed) {
            (self.log)(&format!("service {sender}: the peer {service} answers again"));
        }
    }

    fn failed(&self, sender: &str, service: &str, peer: &PeerState, reason: &str) {
        peer.failures.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut last) = peer.last_reason.lock() {
            *last = Some(reason.to_owned());
        }
        if !peer.failing.swap(true, Ordering::Relaxed) {
            (self.log)(&format!("service {sender}: the peer {service} is failing: {reason}"));
        }
    }

    /// Sends one message from `sender` to the peer that runs `receiver`, as a CloudEvent.
    pub async fn send(&self, st: &AppState, sender: &str, receiver: &str, id: &str, message: &str, data: serde_json::Map<String, Value>) -> Sent {
        let Some(peer) = self.peers.get(receiver) else { return Sent::Dead(format!("the service {} has no peer", plain(receiver, 64))) };
        let now = (st.clock)();
        let time = DateTime::from_timestamp(now, 0).map_or_else(String::new, |t| t.to_rfc3339_opts(SecondsFormat::Secs, true));
        let event = json!({
            "specversion": "1.0",
            "id": id,
            "source": format!("/services/{sender}"),
            "type": format!("{TYPE_PREFIX}{message}"),
            "time": time,
            "datacontenttype": "application/json",
            "data": data,
        });
        let body = event.to_string().into_bytes();
        if body.len() > st.limits.event_bytes() {
            return Sent::Dead(format!("the event is over {} KiB", st.limits.event_bytes() / 1024));
        }
        let timestamp = now.to_string();
        let Some(signature) = self.key.sign(&timestamp, &body) else { return Sent::Dead("the event couldn't be signed".to_owned()) };
        let (agent, url) = (self.agent.clone(), peer.url.clone());
        let answer_bytes = st.limits.answer_bytes.unwrap_or(u64::MAX);
        let answer = tokio::task::spawn_blocking(move || {
            let sent = agent
                .post(&url)
                .header("Content-Type", CONTENT_TYPE)
                .header(TIMESTAMP_HEADER, &timestamp)
                .header(SIGNATURE_HEADER, &signature)
                .send(&body[..]);
            match sent {
                Ok(mut response) => {
                    let status = response.status().as_u16();
                    // Only a 409's body is read, and only for `{"seen": true}`.
                    let seen = status == 409
                        && response
                            .body_mut()
                            .with_config()
                            .limit(answer_bytes)
                            .read_to_vec()
                            .ok()
                            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
                            .is_some_and(|v| v.get("seen") == Some(&Value::Bool(true)));
                    Some((status, seen))
                }
                Err(_) => None,
            }
        })
        .await
        .unwrap_or(None);
        let service = plain(receiver, 64);
        match answer {
            Some((200..=299, _)) | Some((409, true)) => {
                let again = matches!(answer, Some((409, _)));
                self.delivered(sender, &service, peer, now);
                if again { Sent::Again } else { Sent::Delivered }
            }
            Some((status, _)) if (400..500).contains(&status) && !matches!(status, 408 | 409 | 429) => {
                let reason = format!("the peer {service} refused it ({status})");
                self.failed(sender, &service, peer, &reason);
                Sent::Dead(reason)
            }
            Some((status, _)) => {
                let reason = format!("the peer {service} answered {status}");
                self.failed(sender, &service, peer, &reason);
                Sent::Retry(reason)
            }
            None => {
                let reason = format!("the peer {service} didn't answer");
                self.failed(sender, &service, peer, &reason);
                Sent::Retry(reason)
            }
        }
    }
}

/// The service whose flow takes `message`, and the flow, from the site alone.
fn taker_of<'a>(site: &'a Site, message: &str) -> Option<(&'a str, &'a webcraft_model::Flow)> {
    let flow = site.backend.flow_taking(message)?;
    Some((site.backend.service_of_flow(&flow.id).unwrap_or(SITE_SERVICE), flow))
}

/// Whether a service run here takes messages: the events path is answered only then.
pub fn takes_messages(st: &AppState) -> bool {
    st.cluster.is_some()
        && st
            .site
            .backend
            .flows
            .iter()
            .any(|f| matches!(f.trigger, Trigger::Message { .. }) && st.is_local(st.site.backend.service_of_flow(&f.id).unwrap_or(SITE_SERVICE)))
}

fn media_type(headers: &HeaderMap) -> String {
    headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.split(';').next().unwrap_or("").trim().to_ascii_lowercase())
        .unwrap_or_default()
}

fn declared_length(headers: &HeaderMap) -> Option<usize> {
    headers.get(header::CONTENT_LENGTH)?.to_str().ok()?.trim().parse().ok()
}

fn said(status: StatusCode, text: &str) -> Response {
    error(true, status, "", None, text)
}

/// A refusal of the receiver: counted, answered in a few words, and never echoing the body.
fn refuse(cluster: &Cluster, kind: Kind, status: StatusCode, why: &str) -> Response {
    let counter = match kind {
        Kind::Signature => &cluster.refused.signature,
        Kind::Timestamp => &cluster.refused.timestamp,
        Kind::Format => &cluster.refused.format,
        Kind::Unknown => &cluster.refused.unknown,
    };
    counter.fetch_add(1, Ordering::Relaxed);
    said(status, why)
}

/// A bad signature or a bad timestamp: the same answer for both, and it counts against the sender's address, so a guesser is slowed.
fn unauthorized(st: &AppState, cluster: &Cluster, peer: Peer, kind: Kind) -> Response {
    let mut r = refuse(cluster, kind, StatusCode::UNAUTHORIZED, "the signature or the timestamp isn't accepted");
    if !st.limiter.allow(peer, Instant::now()) {
        r = said(StatusCode::TOO_MANY_REQUESTS, "too many requests from here");
        if let Ok(v) = HeaderValue::try_from(st.limiter.retry_after().as_secs().to_string()) {
            r.headers_mut().insert(header::RETRY_AFTER, v);
        }
    }
    r
}

/// A string attribute of an event: 1 to [`MAX_ATTRIBUTE`] characters and no control character.
fn attribute<'a>(event: &'a serde_json::Map<String, Value>, name: &str) -> Option<&'a str> {
    let text = event.get(name)?.as_str()?;
    (!text.is_empty() && text.chars().count() <= MAX_ATTRIBUTE && !text.chars().any(char::is_control)).then_some(text)
}

/// `POST /_webcraft/events`.
pub async fn receive(st: &AppState, peer: Peer, req: Request) -> Response {
    let Some(cluster) = &st.cluster else { return said(StatusCode::NOT_FOUND, "nothing here") };
    if req.method() != Method::POST {
        let mut r = said(StatusCode::METHOD_NOT_ALLOWED, "events are POSTed here");
        r.headers_mut().insert(header::ALLOW, HeaderValue::from_static("POST"));
        return r;
    }
    let (parts, body) = req.into_parts();
    // 1. Size and content type.
    let declared = declared_length(&parts.headers);
    let most = st.limits.event_bytes();
    if declared.is_some_and(|n| n > most) {
        return refuse(cluster, Kind::Format, StatusCode::PAYLOAD_TOO_LARGE, "the event is too big");
    }
    if media_type(&parts.headers) != CONTENT_TYPE {
        return refuse(cluster, Kind::Format, StatusCode::UNSUPPORTED_MEDIA_TYPE, "an event is application/cloudevents+json");
    }
    let bytes = match crate::limits::within(crate::Limits::time(st.limits.request_seconds), to_bytes(body, most)).await {
        Some(Ok(b)) => b,
        Some(Err(_)) if declared.is_none_or(|n| n > most) => {
            return refuse(cluster, Kind::Format, StatusCode::PAYLOAD_TOO_LARGE, "the event is too big");
        }
        Some(Err(_)) => return refuse(cluster, Kind::Format, StatusCode::BAD_REQUEST, "the event couldn't be read"),
        None => return refuse(cluster, Kind::Format, StatusCode::REQUEST_TIMEOUT, "the event took too long to arrive"),
    };
    // 2. The timestamp: decimal digits, within SKEW seconds of now (the clock seam applies).
    let stamp = parts
        .headers
        .get(TIMESTAMP_HEADER)
        .and_then(|v| v.to_str().ok())
        .filter(|t| !t.is_empty() && t.len() <= 20 && t.bytes().all(|b| b.is_ascii_digit()));
    let now = (st.clock)();
    let Some(stamp) = stamp.filter(|t| t.parse::<i64>().is_ok_and(|t| now.saturating_sub(t).abs() <= SKEW)) else {
        return unauthorized(st, cluster, peer, Kind::Timestamp);
    };
    // 3. The signature, in constant time.
    let signed = parts.headers.get(SIGNATURE_HEADER).and_then(|v| v.to_str().ok()).is_some_and(|s| cluster.key.verify(stamp, &bytes, s));
    if !signed {
        return unauthorized(st, cluster, peer, Kind::Signature);
    }
    // 4. Only now the JSON.
    let bad = |why: &str| refuse(cluster, Kind::Format, StatusCode::BAD_REQUEST, why);
    let Ok(Value::Object(event)) = serde_json::from_slice::<Value>(&bytes) else { return bad("the event isn't a JSON object") };
    if event.get("specversion").and_then(Value::as_str) != Some("1.0") {
        return bad("specversion must be 1.0");
    }
    let (Some(id), Some(_source), Some(kind)) = (attribute(&event, "id"), attribute(&event, "source"), attribute(&event, "type")) else {
        return bad("id, source and type are required text");
    };
    if event.get("time").is_some_and(|t| t.as_str().is_none_or(|t| DateTime::parse_from_rfc3339(t).is_err())) {
        return bad("time must be an RFC 3339 time");
    }
    if event
        .get("datacontenttype")
        .is_some_and(|t| t.as_str().is_none_or(|t| !t.split(';').next().unwrap_or("").trim().eq_ignore_ascii_case("application/json")))
    {
        return bad("datacontenttype must be application/json");
    }
    if event.contains_key("data_base64") {
        return bad("the data must be JSON");
    }
    let Some(name) = kind.strip_prefix(TYPE_PREFIX) else { return bad("the type isn't a webcraft message") };
    let object = match event.get("data") {
        None | Some(Value::Null) => serde_json::Map::new(),
        Some(Value::Object(o)) => o.clone(),
        Some(_) => return bad("data must be a JSON object"),
    };
    let Some((receiver, flow)) = taker(st, name).filter(|(receiver, _)| st.is_local(receiver)) else {
        return refuse(cluster, Kind::Unknown, StatusCode::NOT_FOUND, "this service doesn't take that message");
    };
    // 5. Exactly the delivery of messages in one process.
    match run_message(st, receiver, flow, id, &object, &st.slots).await {
        Outcome::Delivered => {
            let mut r = respond(StatusCode::ACCEPTED, "application/json", json!({"accepted": true}).to_string());
            r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            r
        }
        Outcome::Again => {
            let mut r = respond(StatusCode::CONFLICT, "application/json", json!({"seen": true}).to_string());
            r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
            r
        }
        Outcome::Dead(reason) => bad(&plain(&reason, 200)),
        Outcome::Retry(reason) => {
            st.log(&format!("service {}: an event couldn't be run: {}", plain(receiver, 64), plain(&reason, 200)));
            let mut r = said(StatusCode::SERVICE_UNAVAILABLE, "busy: try again");
            r.headers_mut().insert(header::RETRY_AFTER, HeaderValue::from_static("1"));
            r
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// RFC 4231, test case 2: the primitive is HMAC-SHA256.
    #[test]
    fn hmac_sha256_matches_rfc_4231() {
        let mut mac = HmacSha256::new_from_slice(b"Jefe").unwrap();
        mac.update(b"what do ya want for nothing?");
        assert_eq!(hex(&mac.finalize().into_bytes()), "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
    }

    fn key() -> Key {
        Key((0u8..32).collect())
    }

    /// A signature worked out apart from this code (Python's `hmac`) for key bytes 0..32, timestamp 1800000000 and this body.
    const BODY: &[u8] = br#"{"specversion":"1.0","id":"abc","source":"/services/web","type":"webcraft.message.order_placed","data":{"item":"lamp"}}"#;
    const KNOWN: &str = "v1=e43bad36ec72bc9885962944ee9bd531bc4977440523dbc3729d5ae5da23f3f2";

    #[test]
    fn the_signature_is_the_known_vector_and_only_that_verifies() {
        let k = key();
        assert_eq!(k.sign("1800000000", BODY).unwrap(), KNOWN);
        assert!(k.verify("1800000000", BODY, KNOWN));
        // One thing changed at a time: the timestamp, the body, a hex digit, the version, the length, the case of nothing else.
        assert!(!k.verify("1800000001", BODY, KNOWN));
        assert!(!k.verify("1800000000", b"{}", KNOWN));
        let mut flipped = KNOWN.to_owned();
        flipped.pop();
        flipped.push(if KNOWN.ends_with('0') { '1' } else { '0' });
        assert!(!k.verify("1800000000", BODY, &flipped));
        assert!(!k.verify("1800000000", BODY, &KNOWN.replace("v1=", "v2=")));
        assert!(!k.verify("1800000000", BODY, &KNOWN[..KNOWN.len() - 2]));
        assert!(!k.verify("1800000000", BODY, ""));
        assert!(!k.verify("1800000000", BODY, "v1="));
        assert!(!k.verify("1800000000", BODY, "v1=zz"));
    }

    #[test]
    fn a_key_is_never_shown() {
        assert_eq!(format!("{:?}", key()), "Key(..)");
    }

    #[test]
    fn peer_addresses_follow_the_rules() {
        let ok = |t: &str, onion: bool| event_url("orders", t, onion, false);
        assert_eq!(ok("https://orders.example.org", false).unwrap(), "https://orders.example.org/_webcraft/events");
        assert_eq!(ok("http://127.0.0.1:9000/", false).unwrap(), "http://127.0.0.1:9000/_webcraft/events");
        assert!(ok("http://[::1]:9000", false).is_ok());
        assert!(ok("http://localhost:9000", false).is_ok());
        assert!(ok("http://orders.example.org", false).is_err());
        assert!(ok("http://abcdefgh.onion", false).is_err());
        // An .onion peer is refused in either case until serve can reach one through Tor's SOCKS proxy.
        assert!(ok("http://abcdefgh.onion", true).unwrap_err().to_string().contains("SOCKS"));
        assert!(ok("https://abcdefgh.onion", true).is_err());
        assert!(ok("https://orders.example.org", true).is_err());
        assert!(ok("http://127.0.0.1:9000", true).is_ok());
        assert!(ok("ftp://127.0.0.1", false).is_err());
        assert!(ok("https://user:pw@orders.example.org", false).is_err());
        assert!(ok("not an address", false).is_err());
    }

    #[test]
    fn a_private_network_allows_plain_http_to_a_service_name_or_a_private_address_only() {
        let ok = |t: &str, private: bool| event_url("orders", t, false, private);
        for allowed in [
            "http://orders:8080",
            "http://orders",
            "http://my-orders_2:8080/",
            "http://ORDERS:8080",
            "http://10.1.2.3:8080",
            "http://172.16.0.1",
            "http://172.31.255.255",
            "http://192.168.1.20:9000",
            "http://127.0.0.1:9000",
            "http://[::1]:9000",
            "http://[fc00::1]:8080",
            "http://[fd12:3456:789a::1]:8080",
        ] {
            assert!(ok(allowed, true).is_ok(), "{allowed} is allowed with --private-network");
        }
        assert_eq!(ok("http://orders:8080", true).unwrap(), "http://orders:8080/_webcraft/events");
        // The same addresses are refused without the flag, except loopback.
        for needs_flag in ["http://orders:8080", "http://10.1.2.3:8080", "http://192.168.1.20", "http://[fd12::1]:8080"] {
            assert!(ok(needs_flag, false).is_err(), "{needs_flag} needs --private-network");
        }
        assert!(ok("http://127.0.0.1:9000", false).is_ok());
        // Not allowed even with it: public names (any dot, a trailing one too), public and edge addresses.
        for refused in [
            "http://orders.example.org",
            "http://orders.local",
            "http://orders.",
            "http://orders.internal:8080",
            "http://8.8.8.8",
            "http://172.15.0.1",
            "http://172.32.0.1",
            "http://192.169.0.1",
            "http://11.0.0.1",
            "http://169.254.1.1",
            "http://0.0.0.0",
            "http://[fe80::1]:8080",
            "http://[2001:db8::1]:8080",
            "http://[::ffff:10.0.0.1]:8080",
            "http://[::]:8080",
            "http://abcdefgh.onion",
        ] {
            assert!(ok(refused, true).is_err(), "{refused} is refused even with --private-network");
        }
        // https and a password's refusal are as before.
        assert!(ok("https://orders.example.org", true).is_ok());
        assert!(ok("http://user:pw@orders:8080", true).is_err());
        assert!(ok("http://orders:8080?x=1", true).is_err());
        // The flag is not honoured under the onion profile, even if it got this far.
        assert!(event_url("orders", "http://orders:8080", true, true).is_err());
    }

    #[test]
    fn a_refusal_of_an_address_never_repeats_it() {
        let e = event_url("orders", "http://user:hunter2@example.org", false, false).unwrap_err().to_string();
        assert!(!e.contains("hunter2") && e.contains("orders"), "{e}");
    }

    #[test]
    fn the_key_is_read_and_judged_without_being_shown() {
        let env = |v: Option<&str>| -> Env {
            let v = v.map(str::to_owned);
            std::sync::Arc::new(move |n| if n == KEY_VARIABLE { v.clone() } else { None })
        };
        let good = STANDARD.encode([7u8; 32]);
        assert!(Key::from_env(&env(Some(&good))).is_ok());
        assert!(Key::from_env(&env(Some(&URL_SAFE_NO_PAD.encode([255u8; 40])))).is_ok());
        for bad in [None, Some(""), Some("!!!not base64!!!")] {
            assert!(Key::from_env(&env(bad)).is_err());
        }
        let short = STANDARD.encode([7u8; 31]);
        let e = Key::from_env(&env(Some(&short))).unwrap_err().to_string();
        assert!(e.contains(KEY_VARIABLE) && !e.contains(&short), "{e}");
    }
}
