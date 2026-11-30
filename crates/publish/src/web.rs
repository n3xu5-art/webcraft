//! The one place a request to a WebDAV or an S3-style host leaves this crate (the Cloudflare provider has its own, in
//! `cloudflare/http.rs`). It follows no redirect (a redirect could carry a credential elsewhere), reads at most a set size, never
//! puts a URL in a sentence, and blanks every secret from what it says.

use std::time::Duration;

use craft_suite_account::Secret;

use crate::PublishError;

/// A response.
pub(crate) struct Reply {
    pub status: u16,
    pub body: Vec<u8>,
    /// The few headers a caller reads (lowercase names): `retry-after` and the rate-limit ones.
    pub headers: Vec<(String, String)>,
}

impl Reply {
    /// A header's value, by lowercase name.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }
}

pub(crate) struct Web {
    agent: ureq::Agent,
}

impl Web {
    pub fn new() -> Web {
        let tls = ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
        let agent = ureq::Agent::config_builder()
            .tls_config(tls)
            // WebDAV's PROPFIND and MKCOL aren't among the methods ureq knows; the callers send only their own fixed ones.
            .allow_non_standard_methods(true)
            .max_redirects(0)
            .max_redirects_will_error(false)
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_global(Some(Duration::from_secs(120)))
            .user_agent("WebCraft")
            .build()
            .new_agent();
        Web { agent }
    }

    /// Sends one request. `hidden` are blanked from any sentence; a URL that carries a signature goes in `hidden` as well.
    pub fn send(&self, call: &Call<'_>) -> Result<Reply, PublishError> {
        let Call { method, url, headers, body, cap, doing, hidden } = call;
        let fail = |why: String| PublishError::clean(&format!("Couldn't reach the server while {doing}: "), &why, hidden);
        let mut builder = ureq::http::Request::builder().method(*method).uri(*url);
        for (name, value) in headers.iter() {
            builder = builder.header(*name, value.as_str());
        }
        let request = builder.body(body.map(<[u8]>::to_vec).unwrap_or_default()).map_err(|e| fail(e.to_string()))?;
        let response = self.agent.run(request).map_err(|e| fail(e.to_string()))?;
        let status = response.status().as_u16();
        let headers: Vec<(String, String)> = ["retry-after", "x-ratelimit-remaining", "x-ratelimit-reset", "x-ratelimit-limit"]
            .iter()
            .filter_map(|name| {
                response.headers().get(*name).and_then(|v| v.to_str().ok()).map(|v| ((*name).to_owned(), v.chars().take(64).collect::<String>()))
            })
            .collect();
        let body = response.into_body().with_config().limit(*cap).read_to_vec().map_err(|e| fail(e.to_string()))?;
        Ok(Reply { status, body, headers })
    }
}

/// One request: what is sent, how much of the answer is read, and what to say it was for ("listing the folder").
pub(crate) struct Call<'a> {
    pub method: &'a str,
    pub url: &'a str,
    pub headers: &'a [(&'a str, String)],
    pub body: Option<&'a [u8]>,
    pub cap: u64,
    pub doing: &'a str,
    pub hidden: &'a [&'a Secret],
}

/// What a status that isn't a success means to a person.
pub(crate) fn status_sentence(status: u16, doing: &str) -> PublishError {
    PublishError::new(match status {
        401 => format!("The server didn't accept the sign-in while {doing}. Check the user name and password (or the access key) and connect again."),
        403 => format!("The server refused while {doing}: this account may not be allowed to write there."),
        404 => format!("The server says what was asked for isn't there while {doing}. Check the address."),
        405 => format!("The server doesn't allow that while {doing}. Is the address a WebDAV folder?"),
        409 => format!("The server says a folder above is missing while {doing}."),
        413 | 507 => format!("The server says it is full, or the file is too large, while {doing}."),
        423 => format!("The server says the file is locked while {doing}."),
        429 => format!("The server asks WebCraft to slow down while {doing}. Wait a minute and try again."),
        500..=599 => format!("The server had a problem of its own while {doing} (status {status}). Try again in a few minutes."),
        _ => format!("The server refused while {doing} (status {status})."),
    })
}

/// `text` percent-encoded for a URL path: everything but `A-Z a-z 0-9 - . _ ~` and `/`.
pub(crate) fn encode_path(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~' | b'/') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// `text` with its `%XX` sequences read as bytes, and what they make as UTF-8 (a bad sequence stays as it is).
pub(crate) fn decode_path(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        if b == b'%'
            && let Some(hex) = text.get(i + 1..i + 3)
            && let Ok(v) = u8::from_str_radix(hex, 16)
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(b);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
