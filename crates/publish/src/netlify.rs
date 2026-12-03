//! Netlify, as a host of its own (WC-16f2): its deploys already are versions, so this isn't a [`crate::store::Store`].
//!
//! Docs read for each call: Netlify's API reference (<https://open-api.netlify.com/>, read 2026-11-30), "Get started with the Netlify
//! API" (<https://docs.netlify.com/api-and-cli-guides/api-guides/get-started-with-api/>: the personal access token as `Authorization:
//! Bearer`, the base address `https://api.netlify.com/api/v1`) and the file-digest deploy steps at <https://docs.netlify.com/api/get-started/>.
//! There is no API version to name: the address says `v1`.
//!
//! - `GET /sites/{site}`: the site's `id`, `name`, address and `published_deploy`. A bare name gets `.netlify.app`, which Netlify accepts as
//!   a `site_id`; every later call uses the `id` the answer gives.
//! - `GET /sites/{id}/deploys?per_page=100&page=N`: the deploys, newest first (at most five pages), each with `id`, `title`, `state`,
//!   `created_at`, `published_at` and `deploy_ssl_url`.
//! - **A draft** is two deploys, both made with `draft: true` (which, as the guide says, doesn't change what is published):
//!   the **review** copy (what the person is shown, at the deploy's own address) and the **plain** copy (what goes live), each
//!   made by `POST /sites/{id}/deploys?title=WebCraft draft N[ review]` with `{files: {"/path": sha1}, draft: true, async: true}`, then
//!   `GET /sites/{id}/deploys/{deploy}` until the state leaves `preparing` (with `async`, as the guide advises for large deploys, so no
//!   request runs near Netlify's 30-second limit), then `PUT /deploys/{deploy}/files/{path}` (`application/octet-stream`) for only the
//!   SHA-1s listed in `required`, then `GET /deploys/{deploy}` until `ready`. Two deploys, because going live restores a deploy as it is
//!   and the review layer must never go live. The `title` query parameter is in the reference for `createSiteDeploy`; its use to tell
//!   WebCraft's deploys apart is this host's own, and the first real check confirms it.
//! - **Make live** is `POST /sites/{id}/deploys/{deploy}/restore` on the plain copy ("Publishes a previous deploy of the site"), then
//!   `GET /sites/{id}` to see that it is the published deploy. **Put back** is the same call on an earlier deploy that was live.
//!
//! Limits (from the guide): 3 deploys a minute and 100 a day through the API, 500 requests a minute otherwise. A draft is two deploys,
//! so a person can make a draft about every 40 seconds and about 50 a day; the sentence for a 429 says so.
//!
//! A Netlify deploy is the whole site. Making a deploy live replaces everything on the site with that deploy's files, including
//! files that someone else put on it: the Connect dialog says so, and suggests a site that WebCraft alone publishes to.

use std::time::{Duration, Instant};

use craft_suite_account::Secret;
use serde_json::{Value, json};
use sha1::{Digest as _, Sha1};
use webcraft_model::HostRef;

use crate::api::{Api, Body, Service, text_at};
use crate::cloudflare::Endpoints;
use crate::store::{MAX_FILE_BYTES, MAX_SITE_FILES};
use crate::web::encode_path;
use crate::{Addresses, Approve, Asset, Can, Draft, DraftBuild, Host, NoteFile, PublishError, Version};

const API: &str = "https://api.netlify.com/api/v1";
/// The most pages of deploys read, 100 each.
const MAX_PAGES: usize = 5;
const TITLE: &str = "WebCraft draft ";
const REVIEW: &str = " review";
/// How long a deploy may take to be prepared or processed.
const WAIT: Duration = Duration::from_secs(600);

/// A Netlify site.
pub struct Netlify {
    api: Api,
    base: String,
    /// The site as typed, as Netlify's `site_id`.
    site: String,
    /// The id Netlify gave it, once read.
    id: Option<String>,
    /// The site's own address (`ssl_url`, else `url`), once read and found fit to show.
    public: Option<String>,
    poll: Duration,
}

/// The host a [`HostRef::Netlify`] names, with its token from the keychain. `endpoints` is `None` in the app.
pub fn open(host: &HostRef, token: Secret, endpoints: Option<&Endpoints>) -> Result<Netlify, PublishError> {
    webcraft_model::host_ref_ok(host).map_err(|e| PublishError::new(format!("The Netlify host's settings can't be used: {e}.")))?;
    let HostRef::Netlify { site, .. } = host else {
        return Err(PublishError::new("That isn't a Netlify host."));
    };
    let (base, poll) = match endpoints.and_then(Endpoints::stand_in_base) {
        Some(local) => (format!("{local}/api/v1"), Duration::from_millis(5)),
        None => (API.to_owned(), Duration::from_secs(2)),
    };
    let named = if site.contains('.') || looks_like_id(site) { site.clone() } else { format!("{site}.netlify.app") };
    let api = Api::new(Service::Netlify, "Bearer", token, vec![("Accept", "application/json".to_owned()), ("User-Agent", "WebCraft".to_owned())]);
    Ok(Netlify { api, base, site: named, id: None, public: None, poll })
}

fn looks_like_id(text: &str) -> bool {
    text.len() >= 32 && text.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

/// A deploy's or site's id from Netlify: letters, digits and `-`, short.
fn id_ok(text: &str) -> bool {
    !text.is_empty() && text.len() <= 64 && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// One deploy, as far as WebCraft reads it.
struct Deploy {
    id: String,
    title: String,
    state: String,
    created: String,
    published: String,
    link: String,
    site_id: String,
}

impl Deploy {
    fn from(value: &Value) -> Option<Deploy> {
        let id = text_at(value, &["id"]);
        if !id_ok(id) {
            return None;
        }
        let link = [text_at(value, &["deploy_ssl_url"]), text_at(value, &["deploy_url"])]
            .into_iter()
            .find(|l| (l.starts_with("https://") || l.starts_with("http://")) && !l.chars().any(|c| c.is_control() || c.is_whitespace()))
            .unwrap_or("")
            .to_owned();
        let clip = |s: &str, n: usize| s.chars().filter(|c| !c.is_control()).take(n).collect::<String>();
        Some(Deploy {
            id: id.to_owned(),
            title: clip(text_at(value, &["title"]), 200),
            state: clip(text_at(value, &["state"]), 32),
            created: clip(text_at(value, &["created_at"]), 40),
            published: clip(text_at(value, &["published_at"]), 40),
            link,
            site_id: clip(text_at(value, &["site_id"]), 64),
        })
    }

    /// The number of a WebCraft draft's plain copy: "WebCraft draft 4".
    fn plain(&self) -> Option<u64> {
        self.title.strip_prefix(TITLE).and_then(|n| n.parse::<u64>().ok())
    }

    /// The number of a draft's review copy: "WebCraft draft 4 review".
    fn review(&self) -> Option<u64> {
        self.title.strip_prefix(TITLE).and_then(|n| n.strip_suffix(REVIEW)).and_then(|n| n.parse::<u64>().ok())
    }
}

impl Netlify {
    fn url(&self, rest: &str) -> String {
        format!("{}{rest}", self.base)
    }

    /// The site, once: its id and the id of the deploy that is published.
    fn site_info(&mut self) -> Result<(String, String, String), PublishError> {
        let found = self.api.json("GET", &self.url(&format!("/sites/{}", encode_path(&self.site))), Body::None, "reading the site")?;
        let id = text_at(&found, &["id"]);
        if !id_ok(id) {
            return Err(PublishError::new("Netlify's answer about the site wasn't one WebCraft can read."));
        }
        self.id = Some(id.to_owned());
        self.public = ["ssl_url", "url"]
            .iter()
            .map(|key| text_at(&found, &[key]))
            .find(|address| webcraft_model::public_address_ok(address))
            .map(str::to_owned);
        let name: String = text_at(&found, &["name"]).chars().filter(|c| !c.is_control()).take(100).collect();
        Ok((id.to_owned(), text_at(&found, &["published_deploy", "id"]).to_owned(), name))
    }

    fn site_id(&mut self) -> Result<String, PublishError> {
        match &self.id {
            Some(id) => Ok(id.clone()),
            None => Ok(self.site_info()?.0),
        }
    }

    fn deploys(&mut self) -> Result<Vec<Deploy>, PublishError> {
        let id = self.site_id()?;
        let mut out = Vec::new();
        for page in 1..=MAX_PAGES {
            let found = self.api.json(
                "GET",
                &self.url(&format!("/sites/{id}/deploys?per_page=100&page={page}")),
                Body::None,
                "listing the site's deploys",
            )?;
            let Some(items) = found.as_array() else {
                return Err(PublishError::new("Netlify's list of deploys wasn't one WebCraft can read."));
            };
            out.extend(items.iter().filter_map(Deploy::from));
            if items.len() < 100 {
                break;
            }
        }
        Ok(out)
    }

    fn deploy(&mut self, deploy: &str) -> Result<Deploy, PublishError> {
        if !id_ok(deploy) {
            return Err(PublishError::new(format!("{deploy:?} isn't a deploy of this site.")));
        }
        let id = self.site_id()?;
        let found = self.api.json("GET", &self.url(&format!("/sites/{id}/deploys/{deploy}")), Body::None, "reading the deploy")?;
        let read = Deploy::from(&found).ok_or_else(|| PublishError::new("Netlify's answer about the deploy wasn't one WebCraft can read."))?;
        if read.id != deploy || (!read.site_id.is_empty() && read.site_id != id) {
            return Err(PublishError::new(format!("{deploy} isn't a deploy of this site.")));
        }
        Ok(read)
    }

    fn check_files(files: &[Asset]) -> Result<(), PublishError> {
        if files.len() > MAX_SITE_FILES {
            return Err(PublishError::new(format!("The site has {} files; a host can take at most {MAX_SITE_FILES}.", files.len())));
        }
        for file in files {
            if !crate::relative_path_ok(&file.path) || file.path.contains(['#', '?', '%']) {
                return Err(PublishError::new(format!("A file was named {:?}, which can't be sent to Netlify.", file.path)));
            }
            if u64::try_from(file.bytes.len()).unwrap_or(u64::MAX) > MAX_FILE_BYTES {
                return Err(crate::store::too_large(&file.path, file.bytes.len()));
            }
        }
        Ok(())
    }

    /// Makes one draft deploy of `files` and waits until it is ready; the answer is the deploy.
    fn make_deploy(&mut self, files: &[Asset], title: &str) -> Result<Deploy, PublishError> {
        let site = self.site_id()?;
        let digests: Vec<(String, String)> =
            files.iter().map(|f| (f.path.clone(), Sha1::digest(&f.bytes).iter().map(|b| format!("{b:02x}")).collect::<String>())).collect();
        let manifest: serde_json::Map<String, Value> = digests.iter().map(|(p, d)| (format!("/{p}"), Value::String(d.clone()))).collect();
        let body = json!({"files": manifest, "draft": true, "async": true});
        let url = self.url(&format!("/sites/{site}/deploys?title={}", encode_title(title)));
        let made = self.api.json("POST", &url, Body::Json(&body), "making the deploy")?;
        let id = text_at(&made, &["id"]).to_owned();
        if !id_ok(&id) {
            return Err(PublishError::new("Netlify's answer about the new deploy wasn't one WebCraft can read."));
        }
        // With `async`, the deploy is prepared in the background: wait for the list of what it still needs.
        let prepared = self.wait(&site, &id, &["prepared", "uploading", "uploaded", "ready", "current"], "preparing the deploy")?;
        let wanted: Vec<&str> =
            prepared.get("required").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
        let mut sent: Vec<&str> = Vec::new();
        for sha in wanted {
            if sent.contains(&sha) {
                continue;
            }
            sent.push(sha);
            let Some((path, _)) = digests.iter().find(|(_, d)| d == sha) else { continue };
            let Some(file) = files.iter().find(|f| &f.path == path) else { continue };
            let url = self.url(&format!("/deploys/{id}/files/{}", encode_path(path)));
            let reply = self.api.send("PUT", &url, Body::Raw(&file.bytes), crate::api::MAX_JSON, "uploading a file")?;
            self.api.ok(&reply, "uploading a file")?;
        }
        let done = self.wait(&site, &id, &["ready", "current"], "finishing the deploy")?;
        Deploy::from(&done).ok_or_else(|| PublishError::new("Netlify's answer about the new deploy wasn't one WebCraft can read."))
    }

    /// Reads the deploy until its state is one of `states`; an `error` state, or taking longer than ten minutes, is a sentence.
    fn wait(&self, site: &str, deploy: &str, states: &[&str], doing: &str) -> Result<Value, PublishError> {
        let started = Instant::now();
        loop {
            let found = self.api.json("GET", &self.url(&format!("/sites/{site}/deploys/{deploy}")), Body::None, doing)?;
            let state = text_at(&found, &["state"]);
            if states.contains(&state) {
                return Ok(found);
            }
            if state == "error" {
                let why = crate::secrets::redact(text_at(&found, &["error_message"]), &[self.api.token()]);
                return Err(PublishError::new(format!("Netlify couldn't finish the deploy while {doing}. It said: {why}")));
            }
            if started.elapsed() > WAIT {
                return Err(PublishError::new(format!(
                    "Netlify is taking too long while {doing}. Look at the site's Deploys page in Netlify, then try again."
                )));
            }
            std::thread::sleep(self.poll);
        }
    }

    fn restore_deploy(&mut self, deploy: &str, doing: &str) -> Result<(), PublishError> {
        let site = self.site_id()?;
        let reply = self.api.send("POST", &self.url(&format!("/sites/{site}/deploys/{deploy}/restore")), Body::None, crate::api::MAX_JSON, doing)?;
        self.api.ok(&reply, doing)?;
        // Look: the deploy must be the published one now.
        let (_, published, _) = self.site_info()?;
        if published != deploy {
            return Err(PublishError::new(
                "Netlify accepted the request, but the site's live deploy isn't the one asked for yet. Look at the site's Deploys page in Netlify.",
            ));
        }
        Ok(())
    }
}

/// A deploy's title as a query value: letters, digits and the space as `%20`; WebCraft's own titles have nothing else.
fn encode_title(title: &str) -> String {
    title.bytes().map(|b| if b.is_ascii_alphanumeric() { char::from(b).to_string() } else { format!("%{b:02X}") }).collect()
}

impl Host for Netlify {
    fn capabilities(&self) -> Can {
        Can { draft: true, promote: true, versions: true, restore: true, notes: false }
    }

    fn describe(&self) -> String {
        format!("Netlify, site {}", self.site)
    }

    fn addresses(&self) -> Addresses {
        Addresses::default()
    }

    /// The site's own address from the deploy API's site record (`ssl_url`, else `url`); a custom domain Netlify has made primary is in
    /// those fields too.
    fn public_address(&mut self) -> Option<String> {
        if self.id.is_none() {
            self.site_info().ok()?;
        }
        self.public.clone()
    }

    fn test(&mut self) -> Result<String, PublishError> {
        let (_, published, name) = self.site_info()?;
        let deploys = self.deploys()?;
        let ours = deploys.iter().filter(|d| d.plain().is_some()).count();
        let live = if published.is_empty() { "nothing is live yet".to_owned() } else { "something is live".to_owned() };
        Ok(format!(
            "The Netlify site {name} can be read with this token, and {live}. It holds {ours} {} WebCraft made. Making a draft live replaces everything on the site with the draft's files.",
            if ours == 1 { "draft or version" } else { "drafts or versions" }
        ))
    }

    fn draft(&mut self, build: &DraftBuild) -> Result<Draft, PublishError> {
        build.check_assets()?;
        let (live, review) = (build.live_blobs(), build.review_blobs());
        Netlify::check_files(&live)?;
        Netlify::check_files(&review)?;
        let existing = self.deploys()?;
        let n = existing.iter().filter_map(|d| d.plain().into_iter().chain(d.review()).max()).max().unwrap_or(0) + 1;
        // The review copy first: if the plain copy then fails, what is left is a deploy nothing points at.
        let review = build.review_blobs_numbered(&n.to_string());
        let review = self.make_deploy(&review, &format!("{TITLE}{n}{REVIEW}"))?;
        let plain = self.make_deploy(&live, &format!("{TITLE}{n}"))?;
        if review.link.is_empty() {
            return Err(PublishError::new("Netlify made the draft but gave no address for it. Look at the site's Deploys page in Netlify."));
        }
        Ok(Draft { id: plain.id, label: n.to_string(), url: review.link })
    }

    fn versions(&mut self) -> Result<Vec<Version>, PublishError> {
        let (_, live, _) = self.site_info()?;
        let mut out = Vec::new();
        for d in self.deploys()? {
            if d.review().is_some() || d.state == "error" {
                continue;
            }
            let was_live = !d.published.is_empty() || d.id == live;
            if d.plain().is_none() && !was_live {
                continue;
            }
            let label = d.plain().map_or_else(|| format!("Netlify deploy of {}", d.created.get(..10).unwrap_or(&d.created)), |n| n.to_string());
            out.push(Version {
                id: d.id.clone(),
                label,
                when: if d.published.is_empty() { d.created.clone() } else { d.published.clone() },
                live: d.id == live,
                was_live,
            });
        }
        Ok(out)
    }

    fn notes(&mut self, _since: Option<&str>) -> Result<Vec<NoteFile>, PublishError> {
        Ok(Vec::new())
    }

    fn upload(&mut self, _key: &str) -> Result<Vec<u8>, PublishError> {
        Err(PublishError::new("Netlify keeps no notes or pictures for WebCraft: a reader's draft saves a notes file, and pictures travel inside it."))
    }
}

impl Approve for Netlify {
    fn promote(&mut self, draft_id: &str) -> Result<crate::Outcome, PublishError> {
        let d = self.deploy(draft_id)?;
        let Some(n) = d.plain() else {
            return Err(PublishError::new("That deploy isn't a draft WebCraft made, so WebCraft won't make it live."));
        };
        if d.state != "ready" && d.state != "current" {
            return Err(PublishError::new(format!("Draft {n} isn't ready (Netlify says {:?}), so it can't be made live.", d.state)));
        }
        self.restore_deploy(&d.id, "making the draft live").map(|()| crate::Outcome::Live)
    }

    fn restore(&mut self, version_id: &str) -> Result<crate::Outcome, PublishError> {
        let d = self.deploy(version_id)?;
        if d.review().is_some() || d.published.is_empty() {
            return Err(PublishError::new("That version was never live, so there is nothing to put back. Make the draft live instead."));
        }
        if d.state != "ready" && d.state != "current" {
            return Err(PublishError::new(format!("That deploy isn't ready (Netlify says {:?}), so it can't be put back.", d.state)));
        }
        self.restore_deploy(&d.id, "putting the version back").map(|()| crate::Outcome::Live)
    }
}
