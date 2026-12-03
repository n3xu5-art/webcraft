//! The Cloudflare provider: one Worker per site, on the account the person's API token can reach.
//!
//! A site is one Worker with static assets and an R2 bucket. Each **draft** is a Worker *version* uploaded without
//! being deployed, so it has a private preview address; the version holds the plain site at `/` and the review build
//! at `/_draft/` (the Worker serves `/_draft/` on preview addresses only). **Promoting** deploys that version at 100%;
//! **restoring** deploys an earlier one. Notes and files the review layer collects go to the Worker, which keeps them
//! in the bucket; WebCraft reads them back with a random key it made and keeps in the keychain.
//!
//! Nothing here is run against Cloudflare without the person's go: the tests use a stand-in server on this machine
//! (`tests/stand_in`), and the one real check is `#[ignore]`d.
//!
//! Every call below follows Cloudflare's documentation as read on 2026-11-28, cited above the call.

mod http;

use craft_suite_account::{Secret, TokenStore};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use webcraft_model::HostRef;

use self::http::{Body, Http, Multipart, api_result};
use crate::{Addresses, Approve, Can, Draft, DraftBuild, Host, NoteFile, OutFile, PublishError, Version, relative_path_ok, secrets};

/// The Worker, as a file the version upload carries.
pub const WORKER_JS: &str = include_str!("../../assets/cloudflare/worker.js");

const API: &str = "https://api.cloudflare.com/client/v4";
/// The runtime's behaviour date for the Worker (Cloudflare's compatibility dates).
const COMPATIBILITY_DATE: &str = "2025-09-01";
/// The most files, and the most bytes of them, one draft may hold.
pub const MAX_FILES: usize = 2000;
pub const MAX_TOTAL_BYTES: usize = 60 * 1024 * 1024;
/// The most one file may be (Cloudflare's own limit is 25 MiB).
pub const MAX_FILE_BYTES: usize = 25 * 1024 * 1024;
/// The path the review build is served under.
pub const DRAFT_ROOT: &str = "/_draft";
/// Where the Worker takes notes, files, and gives them back.
pub const NOTES_PATH: &str = "/_webcraft/notes";
pub const UPLOADS_PATH: &str = "/_webcraft/uploads";

/// Where requests go. [`Endpoints::cloudflare`] in the app; [`Endpoints::stand_in`] in tests.
#[derive(Clone, Debug)]
pub struct Endpoints {
    api: String,
    /// Replaces the Worker's own address (`https://<prefix>-<worker>.<subdomain>.workers.dev`), for the stand-in.
    site: Option<String>,
    https_only: bool,
    /// What opens an address in a browser, for a test that acts as the browser (n3xu5's sign-in). `None` in the app: the real one.
    browser: Option<Browser>,
    /// How long n3xu5's sign-in waits for the browser to come back. `None` in the app: five minutes.
    sign_in_wait: Option<std::time::Duration>,
}

/// A test's stand-in for the person's browser.
#[derive(Clone)]
pub struct Browser(pub std::sync::Arc<crate::oidc::OpenFn>);

impl std::fmt::Debug for Browser {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Browser")
    }
}

impl Endpoints {
    /// Cloudflare's own addresses.
    pub fn cloudflare() -> Endpoints {
        Endpoints { api: API.to_owned(), site: None, https_only: true, browser: None, sign_in_wait: None }
    }

    /// The stand-in server's address, for the hosts that take the same override (git and Netlify); `None` for the real services.
    pub(crate) fn stand_in_base(&self) -> Option<&str> {
        self.site.as_deref()
    }

    /// A stand-in server on this machine (`127.0.0.1:port`): the API and the Worker's address are both it. Anything that
    /// isn't `http://127.0.0.1` or `http://localhost` is refused, so a test can't reach a real server by mistake.
    pub fn stand_in(base: &str) -> Result<Endpoints, PublishError> {
        let local = base.starts_with("http://127.0.0.1:") || base.starts_with("http://localhost:");
        if !local || base.ends_with('/') {
            return Err(PublishError::new("A stand-in server must be http://127.0.0.1:<port> with no trailing slash."));
        }
        Ok(Endpoints { api: format!("{base}/client/v4"), site: Some(base.to_owned()), https_only: false, browser: None, sign_in_wait: None })
    }

    /// A test acts as the person's browser: `open` is given each address the sign-in would open.
    #[must_use]
    pub fn with_browser(mut self, open: impl Fn(&str) -> Result<(), String> + Send + Sync + 'static) -> Endpoints {
        self.browser = Some(Browser(std::sync::Arc::new(open)));
        self
    }

    /// A test's shorter wait for the browser to come back.
    #[must_use]
    pub fn with_sign_in_wait(mut self, wait: std::time::Duration) -> Endpoints {
        self.sign_in_wait = Some(wait);
        self
    }

    pub(crate) fn browser(&self) -> Option<&Browser> {
        self.browser.as_ref()
    }

    pub(crate) fn sign_in_wait(&self) -> Option<std::time::Duration> {
        self.sign_in_wait
    }
}

/// A Cloudflare Worker as a host.
pub struct Cloudflare {
    account: String,
    worker: String,
    token: Secret,
    read_key: Secret,
    endpoints: Endpoints,
    http: Http,
    subdomain: Option<String>,
}

/// What a person gives to connect: kept in the keychain, never in the site file.
pub struct Connection {
    pub account: String,
    pub worker: String,
    pub token: Secret,
    pub gate: Option<Secret>,
}

/// Connects a Cloudflare Worker: makes the host's id and the Worker's read key, keeps the token, the read key and the shared
/// word in the keychain, and returns what the site file holds. Nothing is sent to Cloudflare; [`Host::test`] does that.
pub fn connect(store: &dyn TokenStore, connection: Connection) -> Result<HostRef, PublishError> {
    secrets::require(store)?;
    if connection.token.expose().trim().is_empty() {
        return Err(PublishError::new("Type the API token first."));
    }
    let host = HostRef::Cloudflare {
        id: secrets::new_host_id()?,
        account: connection.account.trim().to_owned(),
        worker: connection.worker.trim().to_owned(),
        public: None,
    };
    webcraft_model::host_ref_ok(&host).map_err(|e| PublishError::new(e.to_string()))?;
    let token = Secret::new(connection.token.expose().trim());
    secrets::put(store, &host, secrets::TOKEN, &token)?;
    let kept = secrets::put(store, &host, secrets::READ_KEY, &secrets::new_read_key()?).and_then(|()| match &connection.gate {
        Some(gate) if !gate.is_empty() => secrets::put(store, &host, secrets::GATE, gate),
        _ => Ok(()),
    });
    if let Err(e) = kept {
        // Leave nothing half-kept.
        let _ = secrets::forget(store, &host);
        return Err(e);
    }
    Ok(host)
}

impl Cloudflare {
    /// Opens the host: reads its token and read key from the keychain.
    pub fn open(host: &HostRef, store: &dyn TokenStore, endpoints: Endpoints) -> Result<Cloudflare, PublishError> {
        let HostRef::Cloudflare { account, worker, .. } = host else {
            return Err(PublishError::new("That host isn't a Cloudflare Worker."));
        };
        let token = secrets::need(store, host, secrets::TOKEN)?;
        let read_key = secrets::need(store, host, secrets::READ_KEY)?;
        let http = Http::new(endpoints.https_only);
        Ok(Cloudflare { account: account.clone(), worker: worker.clone(), token, read_key, endpoints, http, subdomain: None })
    }

    fn hidden(&self) -> [&Secret; 2] {
        [&self.token, &self.read_key]
    }

    fn account_url(&self, rest: &str) -> String {
        format!("{}/accounts/{}{rest}", self.endpoints.api, self.account)
    }

    fn script_url(&self, rest: &str) -> String {
        self.account_url(&format!("/workers/scripts/{}{rest}", self.worker))
    }

    /// One API call with the account token; the answer's `result`.
    fn call(&self, method: &str, url: &str, body: Body<'_>, doing: http::Doing) -> Result<Value, PublishError> {
        let reply = self.http.send(method, url, Some(&self.token), body, doing, &[&self.read_key])?;
        api_result(&reply, doing, &self.hidden())
    }

    /// The account's workers.dev subdomain.
    ///
    /// Cloudflare: "Get Subdomain", `GET /accounts/{account_id}/workers/subdomain`, answer `result.subdomain`
    /// (https://developers.cloudflare.com/api/resources/workers/subresources/subdomains/methods/get/).
    fn subdomain(&mut self) -> Result<String, PublishError> {
        if let Some(sub) = &self.subdomain {
            return Ok(sub.clone());
        }
        let result = self.call("GET", &self.account_url("/workers/subdomain"), Body::None, "looking up the account's workers.dev address")?;
        let sub = result.get("subdomain").and_then(Value::as_str).unwrap_or("").to_owned();
        // Hostile input: it becomes part of an address.
        if sub.is_empty() || sub.len() > 63 || !sub.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') {
            return Err(PublishError::new(
                "This Cloudflare account has no workers.dev address yet. In Cloudflare, open Workers & Pages and choose a subdomain, then try again.",
            ));
        }
        self.subdomain = Some(sub.clone());
        Ok(sub)
    }

    /// The bucket for this site's notes and files.
    fn bucket(&self) -> String {
        let name: String = format!("webcraft-{}", self.worker).chars().take(63).collect();
        name.trim_end_matches('-').to_owned()
    }

    /// One R2 bucket per site, made when first needed; one that is already there is fine.
    ///
    /// Cloudflare: "Create Bucket", `POST /accounts/{account_id}/r2/buckets` with `{"name": …}`; needs the token's
    /// "Workers R2 Storage Write" (https://developers.cloudflare.com/api/resources/r2/subresources/buckets/methods/create/).
    /// The "already exists" answer is code 10004 with status 409.
    fn ensure_bucket(&self) -> Result<(), PublishError> {
        let body = json!({ "name": self.bucket() });
        let reply = self.http.send(
            "POST",
            &self.account_url("/r2/buckets"),
            Some(&self.token),
            Body::Json(&body),
            "making the bucket for notes",
            &[&self.read_key],
        )?;
        if reply.status == 409
            || reply
                .json()
                .get("errors")
                .and_then(Value::as_array)
                .is_some_and(|e| e.iter().any(|e| e.get("code").and_then(Value::as_i64) == Some(10004)))
        {
            return Ok(());
        }
        api_result(&reply, "making the bucket for notes", &self.hidden()).map(|_| ())
    }

    /// The files a version holds, by the path they are served at: the plain site at `/`, the review build under `/_draft/`.
    fn assets(build: &DraftBuild) -> Result<Vec<(String, Vec<u8>)>, PublishError> {
        let mut out: Vec<(String, Vec<u8>)> = Vec::new();
        let mut total = 0usize;
        build.check_assets()?;
        for (prefix, files) in [("", &build.live), (DRAFT_ROOT, &build.review)] {
            for asset in &build.assets {
                if asset.bytes.len() > MAX_FILE_BYTES {
                    return Err(PublishError::new(format!("{} is larger than Cloudflare takes (25 MB).", asset.path)));
                }
                total = total.saturating_add(asset.bytes.len());
                out.push((format!("{prefix}/{}", asset.path), asset.bytes.clone()));
            }
            for OutFile { path, contents } in files.iter() {
                if !relative_path_ok(path) {
                    return Err(PublishError::new(format!("A file was named {path:?}, which can't be published.")));
                }
                if contents.len() > MAX_FILE_BYTES {
                    return Err(PublishError::new(format!("{path} is larger than Cloudflare takes (25 MB).")));
                }
                total = total.saturating_add(contents.len());
                out.push((format!("{prefix}/{path}"), contents.clone().into_bytes()));
            }
        }
        if out.is_empty() || out.len() > MAX_FILES || total > MAX_TOTAL_BYTES {
            return Err(PublishError::new(format!("A draft must hold 1 to {MAX_FILES} files and at most {} MB.", MAX_TOTAL_BYTES / 1_048_576)));
        }
        Ok(out)
    }

    /// Sends the files Cloudflare doesn't have yet and gives back the completion token that names the set.
    ///
    /// Cloudflare, Workers static assets, "Direct Uploads"
    /// (https://developers.cloudflare.com/workers/static-assets/direct-upload/):
    /// 1. `POST /accounts/{account_id}/workers/scripts/{script_name}/assets-upload-session` with
    ///    `{"manifest": {"/path": {"hash": <32 hex>, "size": <bytes>}}}`, every file of the new version included, answers
    ///    `result.jwt` (an upload token) and `result.buckets` (lists of hashes still to send; none when all are known,
    ///    and then the jwt is already the completion token).
    /// 2. `POST /accounts/{account_id}/workers/assets/upload?base64=true`, `multipart/form-data`, one part per hash holding
    ///    the file's bytes base64-encoded, `Authorization: Bearer <upload jwt>`. The last bucket answers 201 with the
    ///    completion token in `result.jwt`.
    ///
    /// The hash is, as the page's own example computes it, the first 32 hex digits of SHA-256 over the base64 text of the
    /// file followed by its extension without the dot.
    fn upload_assets(&self, files: &[(String, Vec<u8>)]) -> Result<Secret, PublishError> {
        use base64::Engine as _;
        let b64 = base64::engine::general_purpose::STANDARD;
        let mut manifest = serde_json::Map::new();
        let mut by_hash: std::collections::BTreeMap<String, (String, Vec<u8>)> = std::collections::BTreeMap::new();
        for (path, bytes) in files {
            let encoded = b64.encode(bytes);
            let extension = path.rsplit_once('.').map_or("", |(_, e)| e);
            let digest = Sha256::digest(format!("{encoded}{extension}").as_bytes());
            let hash: String = digest.iter().take(16).map(|b| format!("{b:02x}")).collect();
            manifest.insert(path.clone(), json!({ "hash": hash, "size": bytes.len() }));
            by_hash.insert(hash, (encoded, content_type(path).as_bytes().to_vec()));
        }
        let body = json!({ "manifest": manifest });
        let session = self.call("POST", &self.script_url("/assets-upload-session"), Body::Json(&body), "starting the upload of the site's files")?;
        let jwt = Secret::new(session.get("jwt").and_then(Value::as_str).unwrap_or(""));
        if jwt.is_empty() {
            return Err(PublishError::new("Cloudflare didn't give an upload token for the site's files."));
        }
        let buckets: Vec<Vec<String>> = session
            .get("buckets")
            .and_then(Value::as_array)
            .map(|all| {
                all.iter()
                    .map(|b| b.as_array().map(|h| h.iter().filter_map(|h| h.as_str().map(str::to_owned)).collect()).unwrap_or_default())
                    .collect()
            })
            .unwrap_or_default();
        if buckets.iter().all(Vec::is_empty) {
            return Ok(jwt);
        }
        let mut complete: Option<Secret> = None;
        for bucket in buckets.iter().filter(|b| !b.is_empty()) {
            let mut form = Multipart::new()?;
            for hash in bucket {
                // Only a hash the manifest named: a hostile answer can't ask for anything else.
                let Some((encoded, ct)) = by_hash.get(hash) else {
                    return Err(PublishError::new("Cloudflare asked for a file WebCraft didn't list."));
                };
                form.part(hash, Some(hash), Some(std::str::from_utf8(ct).unwrap_or("application/octet-stream")), encoded.as_bytes());
            }
            let reply = self.http.send(
                "POST",
                &self.account_url("/workers/assets/upload?base64=true"),
                Some(&jwt),
                form.finish(),
                "uploading the site's files",
                &[&self.token, &self.read_key],
            )?;
            let result = api_result(&reply, "uploading the site's files", &[&self.token, &self.read_key, &jwt])?;
            if let Some(done) = result.get("jwt").and_then(Value::as_str).filter(|j| !j.is_empty()) {
                complete = Some(Secret::new(done));
            }
        }
        complete.ok_or_else(|| PublishError::new("Cloudflare took the files but didn't say the set was complete. Try making the draft again."))
    }

    /// The bindings and the Worker's own file, which a version upload and the first set-up both carry.
    fn metadata(&self, assets: Option<&Secret>, tag: &str) -> Value {
        let mut bindings = vec![
            json!({ "name": "ASSETS", "type": "assets" }),
            json!({ "name": "NOTES", "type": "r2_bucket", "bucket_name": self.bucket() }),
            json!({ "name": "READ_KEY", "type": "secret_text", "text": self.read_key.expose() }),
            json!({ "name": "WORKER_NAME", "type": "plain_text", "text": self.worker }),
        ];
        if assets.is_none() {
            bindings.retain(|b| b.get("name").and_then(Value::as_str) != Some("ASSETS"));
        }
        let mut meta = json!({
            "main_module": "worker.js",
            "compatibility_date": COMPATIBILITY_DATE,
            "bindings": bindings,
            "annotations": { "workers/message": "Published from WebCraft", "workers/tag": tag },
        });
        if let (Some(jwt), Some(obj)) = (assets, meta.as_object_mut()) {
            obj.insert(
                "assets".to_owned(),
                json!({ "jwt": jwt.expose(), "config": { "html_handling": "auto-trailing-slash", "run_worker_first": [format!("{DRAFT_ROOT}/*"), "/_webcraft/*"] } }),
            );
        }
        meta
    }

    /// The versions Cloudflare keeps, with which was deployed.
    ///
    /// Cloudflare, "List Versions": `GET /accounts/{account_id}/workers/scripts/{script_name}/versions?per_page=100`,
    /// `result.items[]` with `id`, `number`, `metadata.created_on`
    /// (https://developers.cloudflare.com/api/resources/workers/subresources/scripts/subresources/versions/methods/list/);
    /// and "List Deployments": `GET …/deployments`, `result.deployments[]`, the first the one serving traffic, each with
    /// `versions[]` of `version_id` and `percentage`
    /// (https://developers.cloudflare.com/api/resources/workers/subresources/scripts/subresources/deployments/methods/list/).
    fn list(&self) -> Result<Vec<(Version, u64)>, PublishError> {
        let versions = self.call("GET", &self.script_url("/versions?per_page=100"), Body::None, "listing the Worker's versions")?;
        let deployments = self.call("GET", &self.script_url("/deployments"), Body::None, "listing the Worker's deployments")?;
        let list = deployments.get("deployments").and_then(Value::as_array).cloned().unwrap_or_default();
        let ids_of = |d: &Value| -> Vec<String> {
            d.get("versions")
                .and_then(Value::as_array)
                .map(|v| v.iter().filter_map(|v| v.get("version_id").and_then(Value::as_str).map(str::to_owned)).collect())
                .unwrap_or_default()
        };
        let live_ids: Vec<String> = list.first().map(ids_of).unwrap_or_default();
        let was_live: std::collections::BTreeSet<String> = list.iter().flat_map(ids_of).collect();
        let mut out = Vec::new();
        for item in versions.get("items").and_then(Value::as_array).into_iter().flatten() {
            let Some(id) = item.get("id").and_then(Value::as_str).filter(|id| version_id_ok(id)) else { continue };
            let number = item.get("number").and_then(Value::as_u64).unwrap_or(0);
            let when =
                item.get("metadata").and_then(|m| m.get("created_on")).and_then(Value::as_str).unwrap_or("").chars().take(40).collect::<String>();
            out.push((
                Version {
                    id: id.to_owned(),
                    label: if number > 0 { number.to_string() } else { id.chars().take(8).collect() },
                    when,
                    live: live_ids.len() == 1 && live_ids.first().map(String::as_str) == Some(id),
                    was_live: was_live.contains(id),
                },
                number,
            ));
        }
        out.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        Ok(out)
    }

    /// The address of one version's preview, or the stand-in's.
    fn preview_base(&mut self, version_id: &str) -> Result<String, PublishError> {
        if let Some(site) = &self.endpoints.site {
            return Ok(site.clone());
        }
        let sub = self.subdomain()?;
        // `<version-prefix>-<worker>.<subdomain>.workers.dev`
        // (https://developers.cloudflare.com/workers/configuration/previews/). The page doesn't define the prefix; it is
        // the first eight characters of the version's id, as Wrangler prints it.
        let prefix: String = version_id.chars().take(8).collect();
        Ok(format!("https://{prefix}-{}.{sub}.workers.dev", self.worker))
    }

    /// Where to read notes and files: the newest version's preview address, which answers whether or not anything is live.
    fn read_base(&mut self) -> Result<String, PublishError> {
        let newest = self.list()?.into_iter().next().map(|(v, _)| v.id);
        match newest {
            Some(id) => self.preview_base(&id),
            None => Err(PublishError::new("Nothing has been published to this Worker yet, so there are no notes. Make a draft first.")),
        }
    }

    /// A GET on the Worker with the read key.
    fn read(&mut self, path_and_query: &str, doing: http::Doing) -> Result<http::Reply, PublishError> {
        let base = self.read_base()?;
        let reply = self.http.send("GET", &format!("{base}{path_and_query}"), Some(&self.read_key), Body::None, doing, &[&self.token])?;
        if reply.status == 401 {
            return Err(PublishError::new(
                "The Worker didn't accept WebCraft's read key. Connect the host again so the Worker gets a new one, then make a draft.",
            ));
        }
        if !(200..300).contains(&reply.status) {
            return Err(PublishError::new(format!(
                "The Worker answered {} while {doing}. Make a new draft so it has the current Worker.",
                reply.status
            )));
        }
        Ok(reply)
    }
}

/// A Worker version id is a UUID: hex digits and dashes.
fn version_id_ok(id: &str) -> bool {
    id.len() == 36 && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

/// The media type a file is served with.
fn content_type(path: &str) -> &'static str {
    match path.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).as_deref() {
        Some("html") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("json") => "application/json",
        Some("svg") => "image/svg+xml",
        Some("txt") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

impl Host for Cloudflare {
    fn capabilities(&self) -> Can {
        Can { draft: true, promote: true, versions: true, restore: true, notes: true }
    }

    fn describe(&self) -> String {
        format!("Cloudflare, Worker {}", self.worker)
    }

    fn addresses(&self) -> Addresses {
        Addresses { notes: Some(NOTES_PATH.to_owned()), uploads: Some(UPLOADS_PATH.to_owned()) }
    }

    /// The Worker's workers.dev address, which is all Cloudflare tells the token about: the account's workers.dev name is read and
    /// checked, and the Worker's name is the host's own. A custom domain added in Cloudflare isn't known (it needs a zone permission
    /// the token doesn't ask for), so the person can type it with "Use another address".
    fn public_address(&mut self) -> Option<String> {
        let sub = self.subdomain().ok()?;
        let address = format!("https://{}.{sub}.workers.dev/", self.worker);
        webcraft_model::public_address_ok(&address).then_some(address)
    }

    fn test(&mut self) -> Result<String, PublishError> {
        let sub = self.subdomain()?;
        match self.list() {
            Ok(versions) => Ok(format!(
                "Connected to Cloudflare. The Worker {} is at {}.{sub}.workers.dev and has {} version{}.",
                self.worker,
                self.worker,
                versions.len(),
                if versions.len() == 1 { "" } else { "s" }
            )),
            Err(e) if e.needs_set_up() => Ok(format!(
                "Connected to Cloudflare. The Worker {} doesn't exist yet; WebCraft will make it, after you confirm, when you first make a draft.",
                self.worker
            )),
            Err(e) => Err(e),
        }
    }

    fn draft(&mut self, build: &DraftBuild) -> Result<Draft, PublishError> {
        let files = Cloudflare::assets(build)?;
        self.ensure_bucket()?;
        let jwt = self.upload_assets(&files)?;

        // Cloudflare, "Upload Version": `POST /accounts/{account_id}/workers/scripts/{script_name}/versions`,
        // `multipart/form-data` with a `metadata` part (JSON: `main_module`, `compatibility_date`, `bindings`, `annotations`,
        // `assets`) and the module as a file part; it creates a version and deploys nothing
        // (https://developers.cloudflare.com/api/resources/workers/subresources/scripts/subresources/versions/methods/create/).
        // Bindings are of the types `assets`, `r2_bucket` (`bucket_name`), `secret_text` (`text`: the read key, the Worker's
        // secret) and `plain_text`. `assets.jwt` is the completion token, `assets.config` the routing options
        // (https://developers.cloudflare.com/workers/static-assets/direct-upload/); `run_worker_first` takes route patterns
        // (https://developers.cloudflare.com/workers/static-assets/binding/).
        let meta = self.metadata(Some(&jwt), "webcraft-draft");
        let mut form = Multipart::new()?;
        form.part(
            "metadata",
            None,
            Some("application/json"),
            &serde_json::to_vec(&meta).map_err(|_| PublishError::new("The Worker's settings couldn't be written."))?,
        );
        form.part("worker.js", Some("worker.js"), Some("application/javascript+module"), WORKER_JS.as_bytes());
        let reply = self.http.send(
            "POST",
            &self.script_url("/versions"),
            Some(&self.token),
            form.finish(),
            "uploading the draft as a Worker version",
            &[&self.read_key, &jwt],
        )?;
        let result = api_result(&reply, "uploading the draft as a Worker version", &[&self.token, &self.read_key, &jwt])?;
        let id = result
            .get("id")
            .and_then(Value::as_str)
            .filter(|id| version_id_ok(id))
            .ok_or_else(|| PublishError::new("Cloudflare didn't give the new version's id."))?
            .to_owned();
        let label = match result.get("number").and_then(Value::as_u64) {
            Some(n) if n > 0 => n.to_string(),
            _ => id.chars().take(8).collect(),
        };

        // Cloudflare, "Create Script Subdomain": `POST …/scripts/{script_name}/subdomain` with
        // `{"enabled": true, "previews_enabled": true}` makes the workers.dev address and the version preview addresses work
        // (https://developers.cloudflare.com/api/resources/workers/subresources/scripts/subresources/subdomain/methods/create/).
        let on = json!({ "enabled": true, "previews_enabled": true });
        self.call("POST", &self.script_url("/subdomain"), Body::Json(&on), "turning on the Worker's preview addresses")?;
        let base = self.preview_base(&id)?;
        Ok(Draft { id, label, url: format!("{base}{DRAFT_ROOT}/") })
    }

    fn versions(&mut self) -> Result<Vec<Version>, PublishError> {
        Ok(self.list()?.into_iter().map(|(v, _)| v).collect())
    }

    fn notes(&mut self, since: Option<&str>) -> Result<Vec<NoteFile>, PublishError> {
        let mut query = String::new();
        if let Some(since) = since {
            let ok = since.len() <= 40 && since.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'-' | b':' | b'T' | b'Z' | b'.' | b'+'));
            if !ok {
                return Err(PublishError::new("The time to read notes since isn't a date."));
            }
            query = format!("?since={}", since.replace('+', "%2B"));
        }
        let reply = self.read(&format!("{NOTES_PATH}{query}"), "reading the notes")?;
        let json = reply.json();
        let mut out = Vec::new();
        for item in json.get("notes").and_then(Value::as_array).into_iter().flatten() {
            let id = item.get("id").and_then(Value::as_str).unwrap_or("");
            let ok_id = !id.is_empty() && id.len() <= 80 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
            let Some(snapshot) = item.get("snapshot").filter(|_| ok_id) else { continue };
            if let Ok(text) = serde_json::to_string(snapshot) {
                out.push(NoteFile { id: id.to_owned(), json: text });
            }
        }
        Ok(out)
    }

    fn upload(&mut self, key: &str) -> Result<Vec<u8>, PublishError> {
        if key.len() != 32 || !key.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()) {
            return Err(PublishError::new("A file's key isn't one this Worker gives."));
        }
        Ok(self.read(&format!("{UPLOADS_PATH}/{key}"), "fetching a reader's file")?.body)
    }
}

impl Approve for Cloudflare {
    fn promote(&mut self, draft_id: &str) -> Result<crate::Outcome, PublishError> {
        self.deploy(draft_id, "Made live from WebCraft").map(|()| crate::Outcome::Live)
    }

    fn restore(&mut self, version_id: &str) -> Result<crate::Outcome, PublishError> {
        self.deploy(version_id, "Put back from WebCraft").map(|()| crate::Outcome::Live)
    }

    fn set_up(&mut self) -> Result<(), PublishError> {
        self.ensure_bucket()?;
        // Cloudflare, "Upload Worker Module" (the Direct Uploads page's "script upload"):
        // `PUT /accounts/{account_id}/workers/scripts/{script_name}` multipart, `metadata` (`main_module`, `bindings`) and the
        // module; it creates the Worker and deploys it, which is why the person confirms first
        // (https://developers.cloudflare.com/workers/static-assets/direct-upload/).
        let meta = {
            let mut m = self.metadata(None, "webcraft-placeholder");
            if let Some(obj) = m.as_object_mut() {
                obj.remove("annotations");
            }
            m
        };
        let mut form = Multipart::new()?;
        form.part(
            "metadata",
            None,
            Some("application/json"),
            &serde_json::to_vec(&meta).map_err(|_| PublishError::new("The Worker's settings couldn't be written."))?,
        );
        form.part("worker.js", Some("worker.js"), Some("application/javascript+module"), PLACEHOLDER_JS.as_bytes());
        let reply = self.http.send("PUT", &self.script_url(""), Some(&self.token), form.finish(), "making the Worker", &[&self.read_key])?;
        api_result(&reply, "making the Worker", &self.hidden())?;
        let on = json!({ "enabled": true, "previews_enabled": true });
        self.call("POST", &self.script_url("/subdomain"), Body::Json(&on), "turning on the Worker's addresses")?;
        Ok(())
    }
}

/// What the Worker says until a draft is made live: nothing of the site, and no way in.
const PLACEHOLDER_JS: &str = "export default { fetch() { return new Response('This site is not published yet.', { status: 503, headers: { 'Content-Type': 'text/plain; charset=utf-8', 'Cache-Control': 'no-store' } }); } };\n";

impl Cloudflare {
    /// Deploys one version at 100%.
    ///
    /// Cloudflare, "Create Deployment": `POST /accounts/{account_id}/workers/scripts/{script_name}/deployments` with
    /// `{"strategy": "percentage", "versions": [{"percentage": 100, "version_id": …}], "annotations": {"workers/message": …}}`
    /// (https://developers.cloudflare.com/api/resources/workers/subresources/scripts/subresources/deployments/methods/create/).
    fn deploy(&self, version_id: &str, message: &str) -> Result<(), PublishError> {
        if !version_id_ok(version_id) {
            return Err(PublishError::new("That isn't a version of this Worker."));
        }
        let body = json!({
            "strategy": "percentage",
            "versions": [{ "percentage": 100, "version_id": version_id }],
            "annotations": { "workers/message": message },
        });
        self.call("POST", &self.script_url("/deployments"), Body::Json(&body), "making the version live").map(|_| ())
    }
}
