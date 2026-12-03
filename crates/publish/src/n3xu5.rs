//! n3xu5's member sites, as a host of their own (WC-16g). The server is n3xu5-rs `docs/design/MEMBER-SITES.md` (§5.1 is the API this
//! calls, §11 maps WebCraft's [`Host`] onto it) as built in RS-118 to RS-123, read from its routes (`crates/web/src/apps/sites.rs`).
//!
//! Where this differs from the brief in `docs/gaps.md` (n3xu5's documents win):
//!
//! - The brief says `approve` is the address n3xu5 gives. The server builds it as `https://{its tenant's domain}/sites/{id}/approve/{r}`,
//!   which is not the address WebCraft reached it by when n3xu5d runs locally. So WebCraft checks that the path n3xu5 names is
//!   `/sites/{site}/approve/{request}` and then builds the address from its own `api` setting, so the browser is only ever sent to
//!   the origin the person connected.
//! - `GET versions` answers `{versions, more}` with `?before=` paging and `GET notes` `{notes, more}` with `?since=<note number>`; a
//!   note's time is `received_at` (Unix seconds), so `since` (an RFC 3339 time) is applied here, after the page.
//!
//! **The token** is read from the keychain with [`token`], which never opens a browser: an ended sign-in is a sentence ("Sign in to
//! n3xu5 again from WebCraft's window"), and only the window starts a sign-in ([`crate::oidc`]). The token goes only in
//! `Authorization: Bearer`, to the `api` the person connected, and every sentence that quotes n3xu5 passes through [`redact`].
//!
//! **Going live is asked for, never done** (MEMBER-SITES §9): `POST golive` makes a request and mails the owners; the version goes
//! live only when an owner approves it on n3xu5's own page, in their own signed-in browser. [`Approve::promote`] and
//! [`Approve::restore`] therefore answer [`Outcome::Asked`], and [`Approve::decision`] reads where the request stands.

use std::time::{SystemTime, UNIX_EPOCH};

use craft_suite_account::{Secret, TokenStore};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use webcraft_model::HostRef;

use crate::api::{Api, Body, MAX_JSON, Service, message_of, text_at};
use crate::secrets::{self, redact};
use crate::store::{MAX_FILE_BYTES, MAX_SITE_FILES};
use crate::web::Reply;
use crate::{Addresses, Approve, Asset, Can, Decision, Draft, DraftBuild, Host, NoteFile, Outcome, PublishError, Version};

/// What a person is told when the token is gone or ended.
pub const SIGN_IN_AGAIN: &str = "Your n3xu5 sign-in has ended. Sign in again from WebCraft's window.";
/// The most pages of versions read, 100 each.
const MAX_VERSION_PAGES: usize = 50;
/// The most pages of notes read, 50 each.
const MAX_NOTE_PAGES: usize = 100;
/// The largest reader's file fetched.
const MAX_UPLOAD: u64 = 26_000_000;
/// A token with less than this left is treated as ended, so it doesn't end halfway through a draft.
const SPARE_SECONDS: u64 = 60;

/// The keychain's token for a host, and nothing else: an ended or missing sign-in is [`SIGN_IN_AGAIN`], never a browser.
pub fn token(store: &dyn TokenStore, host: &HostRef) -> Result<Secret, PublishError> {
    let ended = || {
        let mut e = PublishError::new(SIGN_IN_AGAIN);
        e.set_needs_sign_in();
        e
    };
    let Some(token) = secrets::get(store, host, secrets::TOKEN)? else { return Err(ended()) };
    let Some(until) = secrets::get(store, host, secrets::EXPIRES)? else { return Err(ended()) };
    let until = until.expose().trim().parse::<u64>().unwrap_or(0);
    if token.is_empty() || until <= unix_now().saturating_add(SPARE_SECONDS) {
        return Err(ended());
    }
    Ok(token)
}

/// Keeps a signed-in token and when it ends.
pub fn keep_token(store: &dyn TokenStore, host: &HostRef, token: &Secret, expires_in: u64) -> Result<(), PublishError> {
    let until = unix_now().saturating_add(expires_in);
    secrets::put(store, host, secrets::TOKEN, token)?;
    if let Err(e) = secrets::put(store, host, secrets::EXPIRES, &Secret::new(until.to_string())) {
        let _ = secrets::forget(store, host);
        return Err(e);
    }
    Ok(())
}

fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// An n3xu5 member site.
pub struct N3xu5 {
    api: Api,
    /// The co-op's origin, no trailing slash.
    base: String,
    site: u64,
    /// The quota left, as the last look at the site said.
    left: Option<u64>,
}

/// The host a [`HostRef::N3xu5`] names, with its token.
pub fn open(host: &HostRef, token: Secret) -> Result<N3xu5, PublishError> {
    webcraft_model::host_ref_ok(host).map_err(|e| PublishError::new(format!("The n3xu5 host's settings can't be used: {e}.")))?;
    let HostRef::N3xu5 { api, site, .. } = host else {
        return Err(PublishError::new("That isn't an n3xu5 host."));
    };
    let client = Api::new(Service::N3xu5, "Bearer", token, vec![("Accept", "application/json".to_owned()), ("User-Agent", "WebCraft".to_owned())]);
    Ok(N3xu5 { api: client, base: api.trim_end_matches('/').to_owned(), site: *site, left: None })
}

/// What `GET /api/sites/{id}` said, as far as WebCraft reads it.
pub struct SiteInfo {
    pub name: String,
    pub address: String,
    pub role: String,
    pub left: Option<u64>,
    pub max_file_bytes: u64,
    pub max_files: usize,
}

impl N3xu5 {
    fn url(&self, rest: &str) -> String {
        format!("{}/api/sites/{}{rest}", self.base, self.site)
    }

    /// Sends one request; a status that isn't a success is its sentence.
    fn call(&mut self, method: &str, rest: &str, body: Body<'_>, cap: u64, doing: &str) -> Result<Reply, PublishError> {
        let reply = self.api.send(method, &self.url(rest), body, cap, doing)?;
        if (200..300).contains(&reply.status) {
            return Ok(reply);
        }
        Err(self.refused(&reply, doing))
    }

    fn json(&mut self, method: &str, rest: &str, body: Body<'_>, doing: &str) -> Result<Value, PublishError> {
        let reply = self.call(method, rest, body, MAX_JSON, doing)?;
        serde_json::from_slice(&reply.body).map_err(|_| PublishError::new(format!("n3xu5's answer wasn't one WebCraft can read while {doing}.")))
    }

    /// The plain sentence for a status that isn't a success. What n3xu5 said is quoted once, redacted and cut short.
    fn refused(&self, reply: &Reply, doing: &str) -> PublishError {
        let said = message_of(&reply.body, &[self.api.token()]);
        let quoted = if said.is_empty() { String::new() } else { format!(" It said: {said}") };
        match reply.status {
            401 => {
                let mut e = PublishError::new(SIGN_IN_AGAIN);
                e.set_needs_sign_in();
                e
            }
            // 403's text is n3xu5's own and fixed: it is said as it came.
            403 if !said.is_empty() => PublishError::new(said),
            403 => PublishError::new(format!("n3xu5 refused while {doing}.")),
            413 => PublishError::new(format!("n3xu5 says there isn't room for this while {doing}. {}", self.quota_words())),
            451 => PublishError::new("n3xu5 is holding this site. Nothing can be changed until that's resolved."),
            429 => {
                let wait = reply
                    .header("retry-after")
                    .and_then(|v| v.trim().parse::<u64>().ok())
                    .filter(|s| *s <= 86_400)
                    .map_or_else(|| "a minute".to_owned(), |s| if s == 1 { "1 second".to_owned() } else { format!("{s} seconds") });
                PublishError::new(format!("n3xu5 asks WebCraft to slow down while {doing}. Wait {wait} and try again.{quoted}"))
            }
            404 => PublishError::new(format!(
                "n3xu5 says what was asked for isn't there while {doing}: the site may have been deleted, or you may no longer be on it.{quoted}"
            )),
            400 | 422 => PublishError::new(format!("n3xu5 wouldn't accept what WebCraft sent while {doing}.{quoted}")),
            409 => PublishError::new(format!("n3xu5 says something changed while {doing}, so it stopped.{quoted}")),
            // After every status with a sentence of its own: only an otherwise unnamed refusal that talks of the quota is "full".
            _ if said.to_ascii_lowercase().contains("quota") => {
                PublishError::new(format!("n3xu5 says the storage is full while {doing}. {}", self.quota_words()))
            }
            500..=599 => {
                PublishError::new(format!("n3xu5 had a problem of its own while {doing} (status {}). Try again in a few minutes.", reply.status))
            }
            status => PublishError::new(format!("n3xu5 refused while {doing} (status {status}).{quoted}")),
        }
    }

    fn quota_words(&self) -> String {
        match self.left {
            Some(left) => format!("{} of storage is left.", bytes_words(left)),
            None => "Look at the site's page on n3xu5 to see how much storage is left.".to_owned(),
        }
    }

    /// `GET /api/sites/{id}`.
    pub fn info(&mut self) -> Result<SiteInfo, PublishError> {
        let found = self.json("GET", "", Body::None, "reading the site")?;
        if found.get("id").and_then(Value::as_u64) != Some(self.site) {
            return Err(PublishError::new("n3xu5's answer about the site was for a different site."));
        }
        let clip = |s: &str, n: usize| s.chars().filter(|c| !c.is_control()).take(n).collect::<String>();
        let address = text_at(&found, &["address"]);
        let address =
            if (address.starts_with("https://") || address.starts_with("http://")) && !address.chars().any(|c| c.is_control() || c.is_whitespace()) {
                address.to_owned()
            } else {
                String::new()
            };
        let left = found.get("quota").and_then(|q| q.get("left")).and_then(Value::as_u64);
        self.left = left;
        let limits = found.get("limits");
        let limit = |key: &str| limits.and_then(|l| l.get(key)).and_then(Value::as_u64);
        Ok(SiteInfo {
            name: clip(text_at(&found, &["name"]), 100),
            address,
            role: clip(text_at(&found, &["role"]), 16),
            left,
            max_file_bytes: limit("max_file_bytes").unwrap_or(MAX_FILE_BYTES).min(MAX_FILE_BYTES),
            max_files: usize::try_from(limit("max_files").unwrap_or(MAX_SITE_FILES as u64)).unwrap_or(MAX_SITE_FILES).min(MAX_SITE_FILES),
        })
    }

    /// WebCraft's limits and n3xu5's, whichever is lower, before anything is sent.
    fn check_files(files: &[Asset], info: &SiteInfo) -> Result<(), PublishError> {
        if files.len() > info.max_files {
            return Err(PublishError::new(format!("The site has {} files; n3xu5 takes at most {} for this site.", files.len(), info.max_files)));
        }
        for file in files {
            if !crate::relative_path_ok(&file.path) || file.path.len() > 255 || file.path == "_n3xu5" || file.path.starts_with("_n3xu5/") {
                return Err(PublishError::new(format!("A file was named {:?}, which n3xu5 can't take.", file.path)));
            }
            if u64::try_from(file.bytes.len()).unwrap_or(u64::MAX) > info.max_file_bytes {
                return Err(PublishError::new(format!(
                    "{} is {} MB; n3xu5 takes files of at most {} MB for this site.",
                    file.path,
                    file.bytes.len() / 1_000_000 + 1,
                    info.max_file_bytes / 1_000_000
                )));
            }
        }
        Ok(())
    }

    /// A version number that WebCraft gave out: a positive whole number.
    fn number(text: &str, what: &str) -> Result<u64, PublishError> {
        text.parse::<u64>()
            .ok()
            .filter(|n| *n > 0 && *n <= webcraft_model::MAX_N3XU5_SITE)
            .ok_or_else(|| PublishError::new(format!("{text:?} isn't {what} of this site.")))
    }

    /// Asks for a version to go live: the request, and the address where an owner decides.
    fn ask(&mut self, version: &str, doing: &str) -> Result<Outcome, PublishError> {
        let v = N3xu5::number(version, "a version")?;
        let made = self.json("POST", "/golive", Body::Json(&json!({ "version": v })), doing)?;
        let request = made.get("request").and_then(Value::as_u64).filter(|r| *r > 0 && *r <= webcraft_model::MAX_N3XU5_SITE);
        let Some(request) = request else {
            return Err(PublishError::new("n3xu5's answer to the request wasn't one WebCraft can read."));
        };
        // The path n3xu5 names must be the approval page of this site and request. The address that is opened is built from the
        // `api` the person connected: n3xu5 builds its own from its tenant's name, and a server must not choose where WebCraft
        // sends the browser.
        let named = text_at(&made, &["approve"]);
        let path = url::Url::parse(named).ok().map(|u| u.path().to_owned());
        let wanted = format!("/sites/{}/approve/{request}", self.site);
        if path.as_deref() != Some(wanted.as_str()) {
            return Err(PublishError::new("n3xu5 named a page for the approval that WebCraft doesn't recognise, so it won't open it."));
        }
        Ok(Outcome::Asked { approve: format!("{}{wanted}", self.base), request: request.to_string() })
    }
}

/// Bytes in words: "12 MB", "3.4 GB".
fn bytes_words(n: u64) -> String {
    let (unit, div) = if n >= 1_000_000_000 {
        ("GB", 1_000_000_000.0)
    } else if n >= 1_000_000 {
        ("MB", 1_000_000.0)
    } else if n >= 1_000 {
        ("KB", 1_000.0)
    } else {
        ("bytes", 1.0)
    };
    if div == 1.0 {
        return format!("{n} {unit}");
    }
    #[allow(clippy::cast_precision_loss)]
    let value = n as f64 / div;
    if value >= 100.0 { format!("{value:.0} {unit}") } else { format!("{value:.1} {unit}") }
}

fn rfc3339(secs: i64) -> String {
    chrono::DateTime::from_timestamp(secs, 0).map_or_else(String::new, |t| t.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn hash_ok(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// A reader's file key: what n3xu5's draft host hands out is opaque; WebCraft takes only letters, digits, `-` and `_`.
fn key_ok(text: &str) -> bool {
    !text.is_empty() && text.len() <= 128 && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

impl Host for N3xu5 {
    fn capabilities(&self) -> Can {
        Can { draft: true, promote: true, versions: true, restore: true, notes: true }
    }

    fn describe(&self) -> String {
        format!("n3xu5, site {}", self.site)
    }

    /// Relative, on the draft's own host (MEMBER-SITES §5.2). `X-Review-Key` is harmless there.
    fn addresses(&self) -> Addresses {
        Addresses { notes: Some("/_n3xu5/notes".to_owned()), uploads: Some("/_n3xu5/uploads".to_owned()) }
    }

    /// The member site's own address, as n3xu5 reports it for the site.
    fn public_address(&mut self) -> Option<String> {
        let address = self.info().ok()?.address;
        webcraft_model::public_address_ok(&address).then_some(address)
    }

    fn test(&mut self) -> Result<String, PublishError> {
        let info = self.info()?;
        let name = if info.name.is_empty() { format!("number {}", self.site) } else { info.name.clone() };
        let live = if info.address.is_empty() { String::new() } else { format!(" Its live address is {}.", info.address) };
        let room = info.left.map_or_else(String::new, |l| format!(" {} of storage is left.", bytes_words(l)));
        let extra = if info.role == "editor" { " You can make drafts and ask an owner to make them live." } else { "" };
        let role = match info.role.as_str() {
            "owner" => "an owner",
            "editor" => "an editor",
            _ => "a member",
        };
        Ok(format!("You are signed in to n3xu5 and can reach the site {name}.{live} You are {role} of it.{room}{extra}"))
    }

    fn draft(&mut self, build: &DraftBuild) -> Result<Draft, PublishError> {
        let info = self.info()?;
        build.check_assets()?;
        let (live, review) = (build.live_blobs(), build.review_blobs());
        N3xu5::check_files(&live, &info)?;
        N3xu5::check_files(&review, &info)?;
        let entry = |f: &Asset| json!({ "path": f.path, "sha256": sha256_hex(&f.bytes), "size": f.bytes.len() });
        let label = format!("WebCraft draft, {}", crate::now_rfc3339().get(..10).unwrap_or_default());
        let body = json!({
            "label": label,
            "files": live.iter().map(entry).collect::<Vec<_>>(),
            "review": review.iter().map(entry).collect::<Vec<_>>(),
        });
        let made = self.json("POST", "/drafts", Body::Json(&body), "making the draft")?;
        let version = made.get("version").and_then(Value::as_u64).filter(|v| *v > 0);
        let Some(version) = version else {
            return Err(PublishError::new("n3xu5's answer about the new draft wasn't one WebCraft can read."));
        };
        // Only the blobs n3xu5 says it lacks, each once, and only ones WebCraft listed.
        let wanted: Vec<&str> =
            made.get("missing").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
        let mut sent: Vec<&str> = Vec::new();
        for sha in wanted {
            if !hash_ok(sha) || sent.contains(&sha) {
                continue;
            }
            sent.push(sha);
            let file = live.iter().chain(review.iter()).find(|f| sha256_hex(&f.bytes) == sha);
            let Some(file) = file else { continue };
            self.call("PUT", &format!("/blobs/{sha}"), Body::Raw(&file.bytes), MAX_JSON, "uploading a file")?;
        }
        let done = self.json("POST", &format!("/drafts/{version}/finish"), Body::None, "finishing the draft")?;
        let url = text_at(&done, &["url"]);
        if !(url.starts_with("https://") || url.starts_with("http://"))
            || url.chars().any(|c| c.is_control() || c.is_whitespace())
            || url.len() > 2048
        {
            return Err(PublishError::new("n3xu5 made the draft but gave no link WebCraft can use. Look at the site's page on n3xu5."));
        }
        Ok(Draft { id: version.to_string(), label: version.to_string(), url: url.to_owned() })
    }

    fn versions(&mut self) -> Result<Vec<Version>, PublishError> {
        let mut out = Vec::new();
        let mut before: Option<u64> = None;
        for _ in 0..MAX_VERSION_PAGES {
            let rest = before.map_or_else(|| "/versions".to_owned(), |b| format!("/versions?before={b}"));
            let page = self.json("GET", &rest, Body::None, "listing the versions")?;
            let Some(list) = page.get("versions").and_then(Value::as_array) else {
                return Err(PublishError::new("n3xu5's list of versions wasn't one WebCraft can read."));
            };
            let mut last = None;
            for item in list {
                let Some(id) = item.get("version").and_then(Value::as_u64).filter(|v| *v > 0) else { continue };
                last = Some(id);
                let kind = text_at(item, &["kind"]);
                let state = text_at(item, &["state"]);
                let live_from = item.get("live_from").and_then(Value::as_i64);
                let was_live = live_from.is_some();
                // An unfinished draft has no link and can't be asked for; a closed one that was never live is gone.
                if !was_live && state != "draft" {
                    continue;
                }
                let when = live_from.or_else(|| item.get("made_at").and_then(Value::as_i64)).map_or_else(String::new, rfc3339);
                out.push(Version { id: id.to_string(), label: id.to_string(), when, live: kind == "live", was_live });
            }
            let more = page.get("more").and_then(Value::as_bool).unwrap_or(false);
            match (more, last) {
                (true, Some(last)) => before = Some(last),
                _ => return Ok(out),
            }
        }
        Ok(out)
    }

    fn notes(&mut self, since: Option<&str>) -> Result<Vec<NoteFile>, PublishError> {
        let after = since.and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok()).map(|t| t.timestamp());
        let mut out = Vec::new();
        let mut at = 0u64;
        for _ in 0..MAX_NOTE_PAGES {
            let page = self.json("GET", &format!("/notes?since={at}"), Body::None, "getting the notes")?;
            let Some(list) = page.get("notes").and_then(Value::as_array) else {
                return Err(PublishError::new("n3xu5's list of notes wasn't one WebCraft can read."));
            };
            let mut last = None;
            for item in list {
                let Some(id) = item.get("id").and_then(Value::as_u64).filter(|v| *v > 0) else { continue };
                last = Some(id);
                let received = item.get("received_at").and_then(Value::as_i64).unwrap_or(0);
                if after.is_some_and(|a| received <= a) {
                    continue;
                }
                let json = match item.get("body") {
                    Some(Value::String(text)) => text.clone(),
                    Some(other) => other.to_string(),
                    None => continue,
                };
                out.push(NoteFile { id: id.to_string(), json });
            }
            let more = page.get("more").and_then(Value::as_bool).unwrap_or(false);
            match (more, last) {
                (true, Some(last)) if last > at => at = last,
                _ => return Ok(out),
            }
        }
        Ok(out)
    }

    fn upload(&mut self, key: &str) -> Result<Vec<u8>, PublishError> {
        if !key_ok(key) {
            return Err(PublishError::new("A file's key isn't one n3xu5 gives."));
        }
        Ok(self.call("GET", &format!("/uploads/{key}"), Body::None, MAX_UPLOAD, "fetching a reader's file")?.body)
    }
}

impl Approve for N3xu5 {
    fn promote(&mut self, draft_id: &str) -> Result<Outcome, PublishError> {
        self.ask(draft_id, "asking for the draft to go live")
    }

    fn restore(&mut self, version_id: &str) -> Result<Outcome, PublishError> {
        self.ask(version_id, "asking for the version to be put back")
    }

    fn decision(&mut self, request: &str) -> Result<Decision, PublishError> {
        let r = N3xu5::number(request, "a request")?;
        let found = self.json("GET", &format!("/golive/{r}"), Body::None, "looking at the request")?;
        Ok(match text_at(&found, &["state"]) {
            "pending" => Decision::Pending,
            "approved" => Decision::Approved,
            "declined" => Decision::Declined,
            "superseded" => Decision::Superseded,
            "expired" => Decision::Expired,
            other => return Err(PublishError::new(format!("n3xu5 gave a state WebCraft doesn't know: {}.", redact(other, &[self.api.token()])))),
        })
    }
}
