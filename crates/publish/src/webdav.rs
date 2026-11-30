//! WebDAV: a folder on a web server, over `ureq` (WC-16f1).
//!
//! The calls are `PROPFIND` (a listing, and whether something is there; the answer is read by craft-libs' `craft-dav`, a bounded
//! reader for hostile XML), `GET`, `PUT`, `DELETE` and `MKCOL`, as RFC 4918 describes them. Basic authentication goes only over
//! `https` (or to this computer): the user name is in the site file, the password in the keychain. No redirect is followed, so a
//! password never travels to another address. A collection (a folder) is never deleted, because deleting one deletes what is in
//! it; empty folders stay.
//!
//! `PUT` replaces a file in one request, which is as atomic as WebDAV is: a reader may see a file mid-upload on a server that
//! doesn't write to a temporary file itself.

use std::collections::BTreeSet;

use base64::Engine as _;
use craft_suite_account::Secret;
use webcraft_model::HostRef;

use crate::PublishError;
use crate::store::{Listed, MAX_FILE_BYTES, MAX_GET_BYTES, MAX_LISTED, Store, parents, path_ok, prefix_ok, too_large};
use crate::web::{Call, Web, decode_path, encode_path, status_sentence};

/// The deepest a listing goes.
const MAX_DEPTH: usize = 32;
/// The most bytes of one `PROPFIND` answer read.
const MAX_ANSWER: u64 = craft_dav::MAX_BYTES as u64;

/// One entry of a listing: path under the base, folder?, size, modified.
type Found = (String, bool, Option<u64>, Option<i64>);

const PROPFIND_BODY: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?><d:propfind xmlns:d=\"DAV:\"><d:prop><d:resourcetype/><d:getcontentlength/><d:getlastmodified/></d:prop></d:propfind>";

/// A WebDAV folder, as a [`Store`].
pub struct WebDav {
    web: Web,
    /// The folder's address without a trailing `/`.
    base: String,
    /// Its path part, decoded, without a trailing `/`: what a listing's addresses start with.
    base_path: String,
    /// Its scheme and host (and port), lowercase: an address in a listing that names another place is not this folder's.
    origin: String,
    user: String,
    password: Option<Secret>,
    made: BTreeSet<String>,
}

impl std::fmt::Debug for WebDav {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WebDav").field("base", &self.base).field("user", &self.user).field("password", &self.password).finish()
    }
}

impl WebDav {
    /// The folder a [`HostRef::WebDav`] names. `password` is from the keychain; a host with no user name needs none.
    pub fn new(host: &HostRef, password: Option<Secret>) -> Result<WebDav, PublishError> {
        webcraft_model::host_ref_ok(host).map_err(|e| PublishError::new(format!("The WebDAV host's settings can't be used: {e}.")))?;
        let HostRef::WebDav { url, user, .. } = host else {
            return Err(PublishError::new("That isn't a WebDAV host."));
        };
        let base = url.trim_end_matches('/').to_owned();
        let after_scheme = base.split_once("://").map_or("", |(_, rest)| rest);
        let path = after_scheme.find('/').map_or("", |i| after_scheme.get(i..).unwrap_or(""));
        let origin = base
            .split_once("://")
            .map(|(scheme, rest)| format!("{scheme}://{}", rest.split('/').next().unwrap_or("")))
            .unwrap_or_default()
            .to_ascii_lowercase();
        Ok(WebDav { web: Web::new(), base_path: decode_path(path), origin, base, user: user.clone(), password, made: BTreeSet::new() })
    }

    fn url(&self, rel: &str) -> String {
        if rel.is_empty() { format!("{}/", self.base) } else { format!("{}/{}", self.base, encode_path(rel)) }
    }

    /// The `Authorization` header, and what to blank from sentences.
    fn auth(&self) -> (Vec<(&'static str, String)>, Vec<Secret>) {
        let mut headers = Vec::new();
        let mut hidden = Vec::new();
        if !self.user.is_empty() || self.password.is_some() {
            let pass = self.password.as_ref().map(Secret::expose).unwrap_or_default();
            let encoded = base64::engine::general_purpose::STANDARD.encode(format!("{}:{pass}", self.user));
            headers.push(("Authorization", format!("Basic {encoded}")));
            hidden.push(Secret::new(encoded));
            if let Some(p) = &self.password {
                hidden.push(p.clone());
            }
        }
        (headers, hidden)
    }

    fn call(
        &self,
        method: &str,
        rel: &str,
        extra: &[(&str, String)],
        body: Option<&[u8]>,
        cap: u64,
        doing: &str,
    ) -> Result<crate::web::Reply, PublishError> {
        let (mut headers, hidden) = self.auth();
        for (k, v) in extra {
            headers.push((k, v.clone()));
        }
        let hidden_refs: Vec<&Secret> = hidden.iter().collect();
        let url = self.url(rel);
        self.web.send(&Call { method, url: &url, headers: &headers, body, cap, doing, hidden: &hidden_refs })
    }

    /// `PROPFIND` of one folder, one level deep: its children as (path relative to the base, folder?, size, modified), or
    /// `None` when it isn't there.
    fn propfind(&self, rel: &str, depth: &str) -> Result<Option<Vec<Found>>, PublishError> {
        let reply = self.call(
            "PROPFIND",
            rel,
            &[("Depth", depth.to_owned()), ("Content-Type", "application/xml; charset=utf-8".to_owned())],
            Some(PROPFIND_BODY.as_bytes()),
            MAX_ANSWER,
            "listing the folder",
        )?;
        if reply.status == 404 {
            return Ok(None);
        }
        if reply.status != 207 {
            return Err(status_sentence(reply.status, "listing the folder"));
        }
        let tree = craft_dav::parse_multistatus(&reply.body)
            .map_err(|e| PublishError::clean("The server's answer to a listing wasn't a WebDAV answer WebCraft can read: ", &e.to_string(), &[]))?;
        let mut out = Vec::new();
        for response in craft_dav::responses(&tree) {
            let Some(href) = craft_dav::href(response) else { continue };
            // An address is a full URL or a path, percent-encoded.
            let path_part = match href.split_once("://") {
                Some((scheme, rest)) => {
                    let authority = rest.split('/').next().unwrap_or("");
                    if format!("{scheme}://{authority}").to_ascii_lowercase() != self.origin {
                        continue;
                    }
                    rest.find('/').map_or("", |i| rest.get(i..).unwrap_or(""))
                }
                None => href.as_str(),
            };
            let decoded = decode_path(path_part.split(['?', '#']).next().unwrap_or(""));
            let trimmed = decoded.trim_end_matches('/');
            let Some(rest) = trimmed.strip_prefix(self.base_path.as_str()) else { continue };
            if !rest.is_empty() && !rest.starts_with('/') {
                continue;
            }
            let rel_path = rest.trim_start_matches('/').to_owned();
            let mut is_dir = false;
            let mut size = None;
            let mut modified = None;
            for prop in craft_dav::properties(response) {
                match prop.name.as_str() {
                    "d:resourcetype" => is_dir = prop.child("d:collection").is_some(),
                    "d:getcontentlength" => size = prop.text().trim().parse::<u64>().ok(),
                    "d:getlastmodified" => modified = chrono::DateTime::parse_from_rfc2822(prop.text().trim()).ok().map(|t| t.timestamp()),
                    _ => {}
                }
            }
            out.push((rel_path, is_dir, size, modified));
            if out.len() > MAX_LISTED {
                return Err(PublishError::new("The folder holds too many files for WebCraft to list."));
            }
        }
        Ok(Some(out))
    }

    /// `MKCOL` for each folder above `rel` that this program hasn't made yet.
    fn make_folders(&mut self, rel: &str) -> Result<(), PublishError> {
        for dir in parents(rel) {
            if self.made.contains(&dir) {
                continue;
            }
            let reply = self.call("MKCOL", &dir, &[], None, 64 * 1024, "making a folder")?;
            // 201 made it; 405 is "already there"; a server that answers 301 or 200 for an existing folder is let through too.
            if !matches!(reply.status, 200 | 201 | 204 | 301 | 405) {
                return Err(status_sentence(reply.status, "making a folder"));
            }
            self.made.insert(dir);
        }
        Ok(())
    }
}

impl Store for WebDav {
    fn describe(&self) -> String {
        format!("the WebDAV folder {}", self.base)
    }

    fn noun(&self) -> &'static str {
        "WebDAV folder"
    }

    fn address(&self, path: &str) -> String {
        self.url(path)
    }

    fn list(&mut self, prefix: &str) -> Result<Vec<Listed>, PublishError> {
        prefix_ok(prefix)?;
        let prefix = prefix.trim_end_matches('/');
        let mut out: Vec<Listed> = Vec::new();
        let mut round = vec![prefix.to_owned()];
        for depth in 0..=MAX_DEPTH {
            let mut next = Vec::new();
            for dir in &round {
                let Some(children) = self.propfind(dir, "1")? else {
                    if depth == 0 {
                        return Ok(Vec::new());
                    }
                    continue;
                };
                for (path, is_dir, size, modified) in children {
                    if path == *dir || path.is_empty() && dir.is_empty() {
                        continue;
                    }
                    let Some(name) = (if dir.is_empty() { Some(path.as_str()) } else { path.strip_prefix(&format!("{dir}/")) }) else { continue };
                    if name.is_empty() || name.contains('/') || path_ok(&path).is_err() {
                        continue;
                    }
                    if is_dir {
                        next.push(path);
                    } else {
                        out.push(Listed { path, size, modified, link: false });
                    }
                    if out.len() + next.len() > MAX_LISTED {
                        return Err(PublishError::new("The folder holds too many files for WebCraft to list."));
                    }
                }
            }
            if next.is_empty() {
                out.sort_by(|a, b| a.path.cmp(&b.path));
                return Ok(out);
            }
            round = next;
        }
        Err(PublishError::new("A folder is nested too deeply."))
    }

    fn get(&mut self, path: &str) -> Result<Option<Vec<u8>>, PublishError> {
        path_ok(path)?;
        let reply = self.call("GET", path, &[], None, MAX_GET_BYTES, "reading a file")?;
        match reply.status {
            200 => Ok(Some(reply.body)),
            404 | 410 => Ok(None),
            status => Err(status_sentence(status, "reading a file")),
        }
    }

    fn put(&mut self, path: &str, bytes: &[u8]) -> Result<(), PublishError> {
        path_ok(path)?;
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_FILE_BYTES {
            return Err(too_large(path, bytes.len()));
        }
        self.make_folders(path)?;
        let reply = self.call("PUT", path, &[("Content-Type", "application/octet-stream".to_owned())], Some(bytes), 64 * 1024, "putting a file")?;
        if matches!(reply.status, 200 | 201 | 204) { Ok(()) } else { Err(status_sentence(reply.status, "putting a file")) }
    }

    fn delete(&mut self, path: &str) -> Result<(), PublishError> {
        path_ok(path)?;
        let reply = self.call("DELETE", path, &[], None, 64 * 1024, "removing a file")?;
        if matches!(reply.status, 200 | 202 | 204 | 404 | 410) { Ok(()) } else { Err(status_sentence(reply.status, "removing a file")) }
    }

    fn exists(&mut self, path: &str) -> Result<bool, PublishError> {
        path_ok(path)?;
        Ok(self.propfind(path, "0")?.is_some())
    }
}
