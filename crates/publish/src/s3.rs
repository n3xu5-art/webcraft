//! S3-compatible buckets (AWS S3, Cloudflare R2, Backblaze B2, MinIO and others), over `ureq` with AWS Signature Version 4
//! (WC-16f1).
//!
//! **Signing is `rusty-s3`'s** (BSD-2-Clause, on the licence allowlist; its `rustcrypto` signer only). Each request is a short-lived
//! (five minutes) presigned URL for one object call (`PutObject`, `GetObject`, `HeadObject`, `DeleteObject`, `ListObjectsV2`);
//! (a listing is `ListObjectsV2`, signed with `rusty_s3::signing::sign` because rusty-s3's own `ListObjectsV2` needs its XML feature, and
//! craft-xml reads the answer instead);
//! the signature is in the query string, so a request carries no `Authorization` header and signs only the `host` header, and a
//! body is sent as an unsigned payload, which every S3-compatible service accepts for a presigned URL. Its output is checked against
//! AWS's published Signature Version 4 example in `crates/publish/tests/s3.rs`.
//!
//! The access key id and secret come from the keychain and go to this one store: nothing but the signature, the key id and the
//! date leaves the computer, and a signed URL is never put in a sentence. No redirect is followed. A listing is read with
//! craft-libs' `craft-xml`. A put replaces an object in one request, which S3 does atomically.

use craft_suite_account::Secret;
use rusty_s3::actions::S3Action;
use rusty_s3::signing::sign;
use rusty_s3::{Bucket, Credentials, Method, UrlStyle};
use std::time::Duration;
use webcraft_model::HostRef;

use crate::PublishError;
use crate::store::{Listed, MAX_FILE_BYTES, MAX_GET_BYTES, MAX_LISTED, Store, path_ok, prefix_ok, too_large};
use crate::web::{Call, Web, status_sentence};

/// How long a presigned URL is good for.
const EXPIRES: Duration = Duration::from_secs(300);
/// The most bytes of one listing page read.
const MAX_PAGE: u64 = 16 * 1024 * 1024;
/// The most pages of a listing.
const MAX_PAGES: usize = 200;

/// Bytes read as XML for hostile input: no document type declaration, strict, and craft-xml's limits.
fn read_xml(bytes: &[u8]) -> Result<craft_xml::El, craft_xml::Error> {
    craft_xml::Options { doctype: craft_xml::Doctype::Reject, strict: true, ..craft_xml::Options::default() }.parse(bytes)
}

/// A bucket (or a prefix in one), as a [`Store`].
pub struct S3 {
    web: Web,
    bucket: Bucket,
    credentials: Credentials,
    /// The key prefix without a trailing `/`; empty for the top of the bucket.
    prefix: String,
    hidden: Vec<Secret>,
    label: String,
}

impl std::fmt::Debug for S3 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("S3").field("bucket", &self.bucket.name()).field("prefix", &self.prefix).finish_non_exhaustive()
    }
}

impl S3 {
    /// The bucket a [`HostRef::S3`] names, with the keys from the keychain.
    pub fn new(host: &HostRef, key_id: &Secret, secret: &Secret) -> Result<S3, PublishError> {
        webcraft_model::host_ref_ok(host).map_err(|e| PublishError::new(format!("The bucket's settings can't be used: {e}.")))?;
        let HostRef::S3 { endpoint, region, bucket, prefix, path_style, .. } = host else {
            return Err(PublishError::new("That isn't an S3 host."));
        };
        let url = url::Url::parse(endpoint).map_err(|_| PublishError::new("The bucket's endpoint isn't an address WebCraft can read."))?;
        let style = if *path_style { UrlStyle::Path } else { UrlStyle::VirtualHost };
        let made = Bucket::new(url, style, bucket.clone(), region.clone()).map_err(|_| {
            PublishError::new(
                "WebCraft can't make the bucket's address from that endpoint and name. For a server on an IP address, or one that doesn't give each bucket its own host name, turn on path-style addressing.",
            )
        })?;
        Ok(S3 {
            web: Web::new(),
            bucket: made,
            credentials: Credentials::new(key_id.expose(), secret.expose()),
            prefix: prefix.trim_matches('/').to_owned(),
            hidden: vec![key_id.clone(), secret.clone()],
            label: format!("the bucket {bucket}"),
        })
    }

    fn key(&self, rel: &str) -> String {
        match (self.prefix.is_empty(), rel.is_empty()) {
            (true, _) => rel.to_owned(),
            (false, true) => self.prefix.clone(),
            (false, false) => format!("{}/{rel}", self.prefix),
        }
    }

    /// One signed request. The signed URL is blanked from any sentence, with the keys.
    fn send(&self, method: &str, url: &url::Url, body: Option<&[u8]>, cap: u64, doing: &str) -> Result<crate::web::Reply, PublishError> {
        let signed = Secret::new(url.as_str().to_owned());
        let mut hidden: Vec<&Secret> = self.hidden.iter().collect();
        hidden.push(&signed);
        let headers: Vec<(&str, String)> = if body.is_some() { vec![("Content-Type", "application/octet-stream".to_owned())] } else { Vec::new() };
        let reply = self.web.send(&Call { method, url: url.as_str(), headers: &headers, body, cap, doing, hidden: &hidden })?;
        Ok(reply)
    }

    /// A failed call as a sentence, using the service's own error code when it gives one.
    fn failed(&self, reply: &crate::web::Reply, doing: &str) -> PublishError {
        let code = read_xml(&reply.body).ok().and_then(|root| root.child_text("Code").map(|c| c.trim().to_owned())).unwrap_or_default();
        let hint = match code.as_str() {
            "SignatureDoesNotMatch" => " The secret key or the region may be wrong.",
            "InvalidAccessKeyId" => " The access key id isn't known to this service.",
            "RequestTimeTooSkewed" => " This computer's clock is off by more than the service allows; set the time and try again.",
            "NoSuchBucket" => " The bucket isn't there: check its name, the endpoint and the region.",
            "AccessDenied" => " The key isn't allowed to do that in this bucket.",
            "AuthorizationQueryParametersError" | "InvalidRegion" | "AuthorizationHeaderMalformed" => " The region may be wrong for this endpoint.",
            _ => "",
        };
        let base = status_sentence(reply.status, doing);
        if hint.is_empty() { base } else { PublishError::new(format!("{}{hint}", base.sentence())) }
    }

    /// The signed address of one page of `ListObjectsV2`.
    fn list_url(&self, prefix: &str, token: Option<&str>, max_keys: usize) -> url::Url {
        let max = max_keys.to_string();
        // Sorted by name, as `sign` wants.
        let mut query: Vec<(&str, &str)> = vec![("list-type", "2"), ("max-keys", max.as_str()), ("prefix", prefix)];
        if let Some(token) = token {
            query.insert(0, ("continuation-token", token));
        }
        sign(
            &jiff::Timestamp::now(),
            Method::Get,
            self.bucket.base_url().clone(),
            self.credentials.key(),
            self.credentials.secret(),
            None,
            self.bucket.region(),
            EXPIRES.as_secs(),
            query.into_iter(),
            std::iter::empty(),
        )
    }

    fn list_page(&self, prefix: &str, token: Option<&str>) -> Result<(Vec<Listed>, Option<String>), PublishError> {
        let url = self.list_url(prefix, token, 1000);
        let reply = self.send("GET", &url, None, MAX_PAGE, "listing the bucket")?;
        if reply.status != 200 {
            return Err(self.failed(&reply, "listing the bucket"));
        }
        let root = read_xml(&reply.body)
            .map_err(|e| PublishError::clean("The bucket's listing wasn't an answer WebCraft can read: ", &e.to_string(), &[]))?;
        if root.name != "ListBucketResult" {
            return Err(PublishError::new("The bucket's listing wasn't a listing: is the endpoint an S3 service?"));
        }
        let mut out = Vec::new();
        let skip = if self.prefix.is_empty() { String::new() } else { format!("{}/", self.prefix) };
        for contents in root.children("Contents") {
            let Some(key) = contents.child_text("Key") else { continue };
            let Some(rel) = key.strip_prefix(skip.as_str()) else { continue };
            if rel.ends_with('/') || path_ok(rel).is_err() {
                continue;
            }
            let size = contents.child_text("Size").and_then(|s| s.trim().parse::<u64>().ok());
            let modified =
                contents.child_text("LastModified").and_then(|t| chrono::DateTime::parse_from_rfc3339(t.trim()).ok()).map(|t| t.timestamp());
            out.push(Listed { path: rel.to_owned(), size, modified, link: false });
        }
        let more = root.child_text("IsTruncated").is_some_and(|t| t.trim() == "true");
        let next = if more { root.child_text("NextContinuationToken").map(|t| t.trim().to_owned()).filter(|t| !t.is_empty()) } else { None };
        Ok((out, next))
    }
}

impl Store for S3 {
    fn describe(&self) -> String {
        if self.prefix.is_empty() { self.label.clone() } else { format!("{}, under {}/", self.label, self.prefix) }
    }

    fn noun(&self) -> &'static str {
        "bucket"
    }

    fn address(&self, path: &str) -> String {
        self.bucket.object_url(&self.key(path)).to_string()
    }

    fn list(&mut self, prefix: &str) -> Result<Vec<Listed>, PublishError> {
        prefix_ok(prefix)?;
        let wanted = self.key(prefix.trim_end_matches('/'));
        let wanted = if wanted.is_empty() { wanted } else { format!("{wanted}/") };
        let mut out: Vec<Listed> = Vec::new();
        let mut token: Option<String> = None;
        for _ in 0..MAX_PAGES {
            let (page, next) = self.list_page(&wanted, token.as_deref())?;
            out.extend(page);
            if out.len() > MAX_LISTED {
                return Err(PublishError::new("The bucket holds too many files for WebCraft to list."));
            }
            match next {
                Some(t) => token = Some(t),
                None => {
                    out.sort_by(|a, b| a.path.cmp(&b.path));
                    return Ok(out);
                }
            }
        }
        Err(PublishError::new("The bucket's listing went on for too long."))
    }

    fn get(&mut self, path: &str) -> Result<Option<Vec<u8>>, PublishError> {
        path_ok(path)?;
        let url = self.bucket.get_object(Some(&self.credentials), &self.key(path)).sign(EXPIRES);
        let reply = self.send("GET", &url, None, MAX_GET_BYTES, "reading a file")?;
        match reply.status {
            200 => Ok(Some(reply.body)),
            404 => Ok(None),
            _ => Err(self.failed(&reply, "reading a file")),
        }
    }

    fn put(&mut self, path: &str, bytes: &[u8]) -> Result<(), PublishError> {
        path_ok(path)?;
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_FILE_BYTES {
            return Err(too_large(path, bytes.len()));
        }
        let url = self.bucket.put_object(Some(&self.credentials), &self.key(path)).sign(EXPIRES);
        let reply = self.send("PUT", &url, Some(bytes), 256 * 1024, "putting a file")?;
        if matches!(reply.status, 200 | 201 | 204) { Ok(()) } else { Err(self.failed(&reply, "putting a file")) }
    }

    fn delete(&mut self, path: &str) -> Result<(), PublishError> {
        path_ok(path)?;
        let url = self.bucket.delete_object(Some(&self.credentials), &self.key(path)).sign(EXPIRES);
        let reply = self.send("DELETE", &url, None, 256 * 1024, "removing a file")?;
        if matches!(reply.status, 200 | 202 | 204 | 404) { Ok(()) } else { Err(self.failed(&reply, "removing a file")) }
    }

    fn exists(&mut self, path: &str) -> Result<bool, PublishError> {
        path_ok(path)?;
        let url = self.bucket.head_object(Some(&self.credentials), &self.key(path)).sign(EXPIRES);
        let reply = self.send("HEAD", &url, None, 64 * 1024, "looking for a file")?;
        match reply.status {
            200 => return Ok(true),
            404 => {}
            _ => return Err(self.failed(&reply, "looking for a file")),
        }
        // Not an object of that name: is it a folder, that is, a prefix with something under it?
        let url = self.list_url(&format!("{}/", self.key(path)), None, 1);
        let reply = self.send("GET", &url, None, MAX_PAGE, "looking for a folder")?;
        if reply.status != 200 {
            return Err(self.failed(&reply, "looking for a folder"));
        }
        let root = read_xml(&reply.body)
            .map_err(|e| PublishError::clean("The bucket's listing wasn't an answer WebCraft can read: ", &e.to_string(), &[]))?;
        Ok(root.children("Contents").next().is_some())
    }
}
