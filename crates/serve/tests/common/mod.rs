//! What the serve tests share: one HTTP/1.1 exchange with a running server on this machine, its answer read back, and keys
//! to seal with.

#![allow(dead_code)] // each test binary uses a different part

#[cfg(unix)]
pub mod monero;

use std::net::SocketAddr;
use std::time::Duration;

use pgp::composed::{ArmorOptions, EncryptionCaps, KeyType, Message, SecretKeyParamsBuilder, SignedPublicKey, SignedSecretKey, SubkeyParamsBuilder};
use pgp::types::Password;
use rand08::SeedableRng;
use rand08::rngs::StdRng;
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// An answer: its status, its headers in order, and its body cut to its `Content-Length`.
pub struct Reply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Reply {
    /// The first header of this name, in any case.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
    /// Every header of this name, in order.
    pub fn all(&self, name: &str) -> Vec<&str> {
        self.headers.iter().filter(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str()).collect()
    }
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
    /// The body as JSON, or `null` when it isn't.
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }
}

/// Sends `raw` and reads the answer to the end (every request says `Connection: close`). Whatever was received before an error
/// counts: a server that answers early and closes may reset the rest.
pub async fn exchange(addr: SocketAddr, raw: &[u8]) -> Vec<u8> {
    let mut stream = TcpStream::connect(addr).await.expect("connects");
    let (mut read, mut write) = stream.split();
    let writing = async {
        let _ = write.write_all(raw).await;
    };
    let mut got = Vec::new();
    let reading = async {
        let mut buf = [0u8; 8192];
        loop {
            match read.read(&mut buf).await {
                Ok(0) | Err(_) => break,
                Ok(n) => got.extend_from_slice(&buf[..n]),
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(30), async {
        tokio::join!(writing, reading);
    })
    .await
    .expect("answers in time");
    got
}

/// Reads an answer. The answer to a HEAD has no body, whatever its `Content-Length` says.
pub fn parse(got: &[u8], head_only: bool) -> Reply {
    let split = got.windows(4).position(|w| w == b"\r\n\r\n").expect("a whole head");
    let head = String::from_utf8_lossy(&got[..split]).into_owned();
    let mut lines = head.lines();
    let status = lines.next().and_then(|l| l.split(' ').nth(1)).and_then(|s| s.parse().ok()).expect("a status");
    let headers: Vec<(String, String)> = lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned())).collect();
    let mut body = got[split + 4..].to_vec();
    if head_only {
        body.clear();
    } else if let Some(n) = headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("content-length")).and_then(|(_, v)| v.parse::<usize>().ok()) {
        body.truncate(n);
    }
    Reply { status, headers, body }
}

/// A request to `localhost` that closes the connection after the answer, with these headers and a `Content-Length`.
pub fn request_bytes(method: &str, path: &str, headers: &[(&str, &str)], body: &[u8]) -> Vec<u8> {
    let mut head = format!("{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n");
    for (k, v) in headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str(&format!("Content-Length: {}\r\n\r\n", body.len()));
    let mut raw = head.into_bytes();
    raw.extend_from_slice(body);
    raw
}

/// Sends one request and reads its answer.
pub async fn request(addr: SocketAddr, method: &str, path: &str, headers: &[(&str, &str)], body: &[u8]) -> Reply {
    parse(&exchange(addr, &request_bytes(method, path, headers, body)).await, method == "HEAD")
}

/// An OpenPGP key made from a number, so good for tests only.
pub fn secret(seed: u64) -> SignedSecretKey {
    let mut sub = SubkeyParamsBuilder::default();
    sub.key_type(KeyType::ECDH(pgp::crypto::ecc_curve::ECCCurve::Curve25519Legacy)).can_sign(false).can_encrypt(EncryptionCaps::All);
    let mut params = SecretKeyParamsBuilder::default();
    params.key_type(KeyType::Ed25519Legacy).can_certify(true).can_sign(true).primary_user_id(format!("Wren {seed} <wren{seed}@test.invalid>"));
    params.subkeys(vec![sub.build().expect("a subkey")]);
    params.build().expect("params").generate(StdRng::seed_from_u64(seed)).expect("a key")
}

pub fn public(key: &SignedSecretKey) -> String {
    SignedPublicKey::from(key.clone()).to_armored_string(ArmorOptions::default()).expect("armours")
}

/// What `sealed` says, opened with `key`.
pub fn open(key: &SignedSecretKey, sealed: &str) -> String {
    let (message, _) = Message::from_armor(sealed.as_bytes()).expect("a message");
    let mut open = message.decrypt(&Password::empty(), key).expect("opens");
    open.as_data_string().expect("text")
}

/// Gives every element the looks a file writes out, which are nothing here.
pub fn looks(v: &mut Value) {
    if v.get("tag").is_some() {
        for (key, value) in
            [("layout", r#"{"type": "flow"}"#), ("width", r#"{"type": "auto"}"#), ("height", r#"{"type": "auto"}"#), ("style", "{}"), ("at", "{}")]
        {
            v[key] = serde_json::from_str(value).expect("JSON");
        }
        if v.get("children").is_none() {
            v["children"] = serde_json::json!([]);
        }
    }
    match v {
        Value::Object(o) => o.values_mut().for_each(looks),
        Value::Array(a) => a.iter_mut().for_each(looks),
        _ => {}
    }
}
