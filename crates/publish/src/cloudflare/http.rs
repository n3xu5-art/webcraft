//! The one place a request leaves this crate. It puts the bearer secret in `Authorization` and nowhere else, never
//! follows a redirect (a redirect could carry the header elsewhere), reads at most a set size, and turns every failure
//! into a sentence with each secret blanked.

use std::time::Duration;

use craft_suite_account::Secret;
use serde_json::Value;

use crate::PublishError;
use crate::secrets::redact;

/// The largest response read.
pub const MAX_RESPONSE: u64 = 40 * 1024 * 1024;

/// What a request is for, in words: "checking the account".
pub type Doing = &'static str;

/// A response: its status and body.
pub struct Reply {
    pub status: u16,
    pub body: Vec<u8>,
}

impl Reply {
    /// The body as JSON, or `Null` when it isn't.
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }
}

/// A body to send.
pub enum Body<'a> {
    None,
    Json(&'a Value),
    Multipart { content_type: String, bytes: Vec<u8> },
}

pub struct Http {
    agent: ureq::Agent,
}

impl Http {
    /// `https_only` is true for Cloudflare itself; the test stand-in is plain `http` on this machine.
    pub fn new(https_only: bool) -> Http {
        let tls = ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
        let agent = ureq::Agent::config_builder()
            .tls_config(tls)
            .https_only(https_only)
            .max_redirects(0)
            .max_redirects_will_error(false)
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(10)))
            .timeout_global(Some(Duration::from_secs(300)))
            .user_agent("WebCraft")
            .build()
            .new_agent();
        Http { agent }
    }

    /// Sends one request. `bearer` goes in `Authorization: Bearer …` and is blanked from any sentence; `others` are
    /// blanked as well. A transport failure is a sentence that says what was being done.
    pub fn send(
        &self,
        method: &str,
        url: &str,
        bearer: Option<&Secret>,
        body: Body<'_>,
        doing: Doing,
        others: &[&Secret],
    ) -> Result<Reply, PublishError> {
        let mut hidden: Vec<&Secret> = others.to_vec();
        hidden.extend(bearer);
        let fail = |why: String| PublishError::clean(&format!("Couldn't reach Cloudflare while {doing}: "), &why, &hidden);
        let mut builder = ureq::http::Request::builder().method(method).uri(url);
        if let Some(secret) = bearer {
            builder = builder.header("Authorization", format!("Bearer {}", secret.expose()));
        }
        let (content_type, bytes): (Option<String>, Vec<u8>) = match body {
            Body::None => (None, Vec::new()),
            Body::Json(value) => {
                (Some("application/json".to_owned()), serde_json::to_vec(value).map_err(|_| PublishError::new("A request couldn't be written."))?)
            }
            Body::Multipart { content_type, bytes } => (Some(content_type), bytes),
        };
        if let Some(ct) = content_type {
            builder = builder.header("Content-Type", ct);
        }
        let request = builder.body(bytes).map_err(|e| fail(e.to_string()))?;
        let response = self.agent.run(request).map_err(|e| fail(e.to_string()))?;
        let status = response.status().as_u16();
        let body = response.into_body().with_config().limit(MAX_RESPONSE).read_to_vec().map_err(|e| fail(e.to_string()))?;
        Ok(Reply { status, body })
    }
}

/// A Cloudflare API answer: `Ok` with its `result`, or a sentence for what went wrong. `need_worker` marks the
/// "no such Worker" answer.
pub fn api_result(reply: &Reply, doing: Doing, hidden: &[&Secret]) -> Result<Value, PublishError> {
    let json = reply.json();
    let ok = (200..300).contains(&reply.status) && json.get("success").and_then(Value::as_bool) != Some(false);
    if ok {
        return Ok(json.get("result").cloned().unwrap_or(Value::Null));
    }
    let first = json.get("errors").and_then(Value::as_array).and_then(|a| a.first());
    let code = first.and_then(|e| e.get("code")).and_then(Value::as_i64);
    let message = first.and_then(|e| e.get("message")).and_then(Value::as_str).unwrap_or("");
    let said = if message.is_empty() { String::new() } else { format!(" Cloudflare said: {}", redact(message, hidden)) };
    let code_text = code.map_or_else(String::new, |c| format!(" (code {c})"));
    // 10007: "This Worker does not exist on your account".
    if code == Some(10007) || (reply.status == 404 && doing == "uploading the draft as a Worker version") {
        return Err(PublishError::no_worker(format!("This Cloudflare account has no Worker of that name yet{code_text}.{said}")));
    }
    Err(PublishError::new(match reply.status {
        401 | 403 => format!(
            "Cloudflare didn't accept the token while {doing}{code_text}.{said} Make a token with Workers Scripts: Edit, Workers R2 Storage: Edit and Account Settings: Read for this account, and connect again."
        ),
        404 => format!("Cloudflare doesn't know what was asked while {doing}{code_text}.{said} Check the account id."),
        409 => format!("Cloudflare says that already exists, or changed, while {doing}{code_text}.{said}"),
        429 => format!("Cloudflare asks WebCraft to slow down while {doing}. Wait a minute and try again."),
        500..=599 => format!("Cloudflare had a problem of its own while {doing} (status {}). Try again in a few minutes.", reply.status),
        status => format!("Cloudflare refused while {doing} (status {status}{}).{said}", code.map_or_else(String::new, |c| format!(", code {c}"))),
    }))
}

/// A multipart body made by hand (ureq has none). Names and file names here are WebCraft's own, never a person's.
pub struct Multipart {
    boundary: String,
    bytes: Vec<u8>,
}

impl Multipart {
    pub fn new() -> Result<Multipart, PublishError> {
        Ok(Multipart { boundary: format!("webcraft{}", crate::random_hex(12)?), bytes: Vec::new() })
    }

    pub fn part(&mut self, name: &str, file_name: Option<&str>, content_type: Option<&str>, data: &[u8]) {
        let mut head = format!("--{}\r\nContent-Disposition: form-data; name=\"{name}\"", self.boundary);
        if let Some(file) = file_name {
            head.push_str(&format!("; filename=\"{file}\""));
        }
        head.push_str("\r\n");
        if let Some(ct) = content_type {
            head.push_str(&format!("Content-Type: {ct}\r\n"));
        }
        head.push_str("\r\n");
        self.bytes.extend_from_slice(head.as_bytes());
        self.bytes.extend_from_slice(data);
        self.bytes.extend_from_slice(b"\r\n");
    }

    pub fn finish(mut self) -> Body<'static> {
        self.bytes.extend_from_slice(format!("--{}--\r\n", self.boundary).as_bytes());
        Body::Multipart { content_type: format!("multipart/form-data; boundary={}", self.boundary), bytes: self.bytes }
    }
}
