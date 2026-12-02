//! The one place a request to a git host's API or to Netlify leaves this crate (WC-16f2).
//!
//! The access token goes in the `Authorization` header and nowhere else: not in an address, not in a body. No redirect is
//! followed, so it can't travel to another address. Every answer is read up to a cap. Every sentence that quotes outside text goes
//! through [`crate::secrets::redact`] with the token, so a service that echoes the token back doesn't print it.

use craft_suite_account::Secret;
use serde_json::Value;

use crate::PublishError;
use crate::secrets::redact;
use crate::web::{Call, Reply, Web};

/// The most bytes of an ordinary answer (a tree of 100,000 entries is about 20 MB).
pub(crate) const MAX_JSON: u64 = 40 * 1024 * 1024;

/// Which service answers, for the sentences.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Service {
    GitHub,
    Forgejo,
    Netlify,
    N3xu5,
}

impl Service {
    /// How the service is named in a sentence.
    pub fn name(self) -> &'static str {
        match self {
            Service::GitHub => "GitHub",
            Service::Forgejo => "The Forgejo or Gitea server",
            Service::Netlify => "Netlify",
            Service::N3xu5 => "n3xu5",
        }
    }

    /// What to do about a token that isn't accepted or isn't allowed.
    fn token_advice(self) -> &'static str {
        match self {
            Service::GitHub => {
                "Make a fine-grained personal access token for this one repository with Contents set to Read and write, and nothing else, then connect again."
            }
            Service::Forgejo => {
                "Make an access token in the server's settings (Applications) that can read and write repositories, and connect again."
            }
            Service::Netlify => "Make a new personal access token in Netlify (User settings, Applications) and connect again.",
            Service::N3xu5 => "Sign in to n3xu5 again from WebCraft's window.",
        }
    }
}

/// A client for one service, holding its token.
pub(crate) struct Api {
    web: Web,
    token: Secret,
    /// `Bearer` or `token`: the word before the token in `Authorization`.
    word: &'static str,
    pub service: Service,
    /// Headers every request of this service carries (not secret).
    fixed: Vec<(&'static str, String)>,
}

impl Api {
    pub fn new(service: Service, word: &'static str, token: Secret, fixed: Vec<(&'static str, String)>) -> Api {
        Api { web: Web::new(), token, word, service, fixed }
    }

    pub fn token(&self) -> &Secret {
        &self.token
    }

    /// Sends one request: `body` as JSON (or bytes with `raw`). Any status comes back as a [`Reply`]; a failure to talk at all is a
    /// sentence.
    pub fn send(&self, method: &str, url: &str, body: Body<'_>, cap: u64, doing: &str) -> Result<Reply, PublishError> {
        let mut headers: Vec<(&str, String)> = self.fixed.clone();
        headers.push(("Authorization", format!("{} {}", self.word, self.token.expose())));
        let owned;
        let bytes: Option<&[u8]> = match body {
            Body::None => None,
            Body::Json(value) => {
                owned = serde_json::to_vec(value).map_err(|_| PublishError::new("A request couldn't be written."))?;
                headers.push(("Content-Type", "application/json".to_owned()));
                Some(owned.as_slice())
            }
            Body::Raw(data) => {
                headers.push(("Content-Type", "application/octet-stream".to_owned()));
                Some(data)
            }
        };
        let hidden = [&self.token];
        self.web.send(&Call { method, url, headers: &headers, body: bytes, cap, doing, hidden: &hidden })
    }

    /// Sends a request and reads the answer as JSON: `Ok` for a 2xx, a sentence for anything else.
    pub fn json(&self, method: &str, url: &str, body: Body<'_>, doing: &str) -> Result<Value, PublishError> {
        let reply = self.send(method, url, body, MAX_JSON, doing)?;
        self.ok(&reply, doing)
    }

    /// `reply`'s body as JSON when its status is a success, or the sentence for its status.
    pub fn ok(&self, reply: &Reply, doing: &str) -> Result<Value, PublishError> {
        if (200..300).contains(&reply.status) {
            return Ok(serde_json::from_slice(&reply.body).unwrap_or(Value::Null));
        }
        Err(self.error(reply, doing))
    }

    /// The plain sentence for a status that isn't a success. What the service said is quoted once, redacted and cut short.
    pub fn error(&self, reply: &Reply, doing: &str) -> PublishError {
        let said = message_of(&reply.body, &[&self.token]);
        let said = if said.is_empty() { String::new() } else { format!(" It said: {said}") };
        let who = self.service.name();
        let status = reply.status;
        if rate_limited(reply, &said) {
            let wait = reply
                .header("retry-after")
                .and_then(|v| v.trim().parse::<u64>().ok())
                .filter(|s| *s <= 86_400)
                .map_or_else(|| "a minute".to_owned(), |s| format!("{s} seconds"));
            let extra = if self.service == Service::Netlify { " Netlify allows 3 deploys a minute and 100 a day." } else { "" };
            return PublishError::new(format!("{who} asks WebCraft to slow down while {doing}. Wait {wait} and try again.{extra}"));
        }
        PublishError::new(match status {
            401 => format!("{who} didn't accept the token while {doing}. {}", self.service.token_advice()),
            403 => format!("{who} refused while {doing}: the token may not be allowed to do this.{said} {}", self.service.token_advice()),
            404 => match self.service {
                Service::Netlify => format!(
                    "Netlify says what was asked for isn't there while {doing}: the site or deploy may not exist, or the token can't see it.{said}"
                ),
                _ => format!(
                    "{who} says what was asked for isn't there while {doing}: the repository, branch or file may not exist, or the token can't see it (a private repository shows as not found).{said}"
                ),
            },
            301 | 302 | 307 | 308 => format!(
                "{who} says what was asked for has moved while {doing}. The repository may have been renamed or transferred: connect the host again with its new name."
            ),
            409 => format!(
                "{who} says something changed while {doing}, so it stopped (a conflict). WebCraft reads the current state again the next time.{said}"
            ),
            422 => format!("{who} wouldn't accept what WebCraft sent while {doing}.{said}"),
            500..=599 => format!("{who} had a problem of its own while {doing} (status {status}). Try again in a few minutes."),
            _ => format!("{who} refused while {doing} (status {status}).{said}"),
        })
    }
}

/// A request body.
pub(crate) enum Body<'a> {
    None,
    Json(&'a Value),
    Raw(&'a [u8]),
}

/// The service's own `message`, redacted and cut short, or empty.
pub(crate) fn message_of(body: &[u8], secrets: &[&Secret]) -> String {
    let json: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let text = json.get("message").and_then(Value::as_str).or_else(|| json.get("error").and_then(Value::as_str)).unwrap_or("");
    redact(text, secrets)
}

/// Whether an answer is a rate limit: 429, or a 403 that says so (a header, or the words).
fn rate_limited(reply: &Reply, said: &str) -> bool {
    reply.status == 429
        || (reply.status == 403
            && (reply.header("x-ratelimit-remaining") == Some("0")
                || reply.header("retry-after").is_some()
                || said.to_ascii_lowercase().contains("rate limit")))
}

/// A string at a path in JSON, or empty.
pub(crate) fn text_at<'a>(value: &'a Value, path: &[&str]) -> &'a str {
    let mut at = value;
    for key in path {
        match at.get(*key) {
            Some(next) => at = next,
            None => return "",
        }
    }
    at.as_str().unwrap_or("")
}

/// A git object id: 40 (SHA-1) or 64 (SHA-256) lowercase hex digits. Anything else from a service is hostile.
pub(crate) fn object_id_ok(text: &str) -> bool {
    (text.len() == 40 || text.len() == 64) && text.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
