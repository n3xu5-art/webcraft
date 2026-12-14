//! What the window asks of a host, as data, and the one function that does it. The window starts a [`Request`] on a thread
//! (or, in tests, inline), and gets a [`Reply`] back.

use std::path::Path;

use webcraft_model::{HostRef, Site};

use crate::files::{FilesHost, Layout};
use crate::folder::LocalDir;
use crate::s3::S3;
use crate::sftp::Sftp;
use crate::store::Store;
use crate::webdav::WebDav;
use crate::{Approve, Asset, Decision, Draft, DraftBuild, Host, NoteFile, Outcome, PublishError, Version, cloudflare, n3xu5, notes, oidc, secrets};
use craft_suite_account::{Secret, TokenStore};

/// Opens the host with every power: only the window's confirmed button holds the result.
pub fn open(host: &HostRef, store: &dyn TokenStore, endpoints: Option<cloudflare::Endpoints>) -> Result<Box<dyn Approve>, PublishError> {
    match host {
        HostRef::Cloudflare { .. } => {
            Ok(Box::new(cloudflare::Cloudflare::open(host, store, endpoints.unwrap_or_else(cloudflare::Endpoints::cloudflare))?))
        }
        HostRef::Netlify { .. } => {
            let token = secrets::need(store, host, secrets::TOKEN)?;
            Ok(Box::new(crate::netlify::open(host, token, endpoints.as_ref())?))
        }
        HostRef::N3xu5 { .. } => Ok(Box::new(n3xu5::open(host, n3xu5::token(store, host)?)?)),
        _ => files_host(host, store, false, endpoints.as_ref()),
    }
}

/// The host that holds files, opened (its marker must name it) or claimed (its marker is written, as Connect does once).
fn files_host(
    host: &HostRef,
    store: &dyn TokenStore,
    claim: bool,
    endpoints: Option<&cloudflare::Endpoints>,
) -> Result<Box<dyn Approve>, PublishError> {
    Ok(Box::new(files_host_of(host, store, claim, endpoints)?))
}

/// [`files_host`], with the store under it still in reach (the Files area reads and writes single files through it).
fn files_host_of(
    host: &HostRef,
    store: &dyn TokenStore,
    claim: bool,
    endpoints: Option<&cloudflare::Endpoints>,
) -> Result<FilesHost<Box<dyn Store>>, PublishError> {
    fn make<S: Store + 'static>(files: S, layout: Layout, id: &str, claim: bool) -> Result<FilesHost<Box<dyn Store>>, PublishError> {
        let files: Box<dyn Store> = Box::new(files);
        if claim { FilesHost::claim_store(files, layout, id) } else { FilesHost::open_store(files, layout, id) }
    }
    fn lazily<S: Store + 'static>(files: S, layout: Layout, id: &str) -> Result<FilesHost<Box<dyn Store>>, PublishError> {
        FilesHost::open_lazily(Box::new(files) as Box<dyn Store>, layout, id)
    }
    let id = host.id();
    let top = host.live_at_top();
    match host {
        // A folder served from its own top shows drafts to anyone who can reach the folder, so they get a token like the others.
        HostRef::Folder { path, .. } => make(LocalDir::new(Path::new(path))?, Layout { live_at_top: top, draft_tokens: top }, id, claim),
        HostRef::Sftp { .. } => make(Sftp::new(host)?, Layout::for_remote(top), id, claim),
        HostRef::WebDav { user, .. } => {
            let password = if user.is_empty() { None } else { Some(secrets::need(store, host, secrets::PASSWORD)?) };
            make(WebDav::new(host, password)?, Layout::for_remote(top), id, claim)
        }
        HostRef::S3 { .. } => {
            let key = secrets::need(store, host, secrets::ACCESS_KEY)?;
            let secret = secrets::need(store, host, secrets::SECRET_KEY)?;
            make(S3::new(host, &key, &secret)?, Layout::for_remote(top), id, claim)
        }
        // A branch: every write is a commit, so the marker is written with the first write (connecting and testing commit nothing).
        HostRef::GitHub { .. } => {
            let token = secrets::need(store, host, secrets::TOKEN)?;
            lazily(crate::github::open(host, token, endpoints)?, Layout::for_remote(true), id)
        }
        HostRef::Forgejo { .. } => {
            let token = secrets::need(store, host, secrets::TOKEN)?;
            lazily(crate::forgejo::open(host, token)?, Layout::for_remote(true), id)
        }
        HostRef::Cloudflare { .. } | HostRef::Netlify { .. } | HostRef::N3xu5 { .. } => Err(PublishError::new("That host doesn't hold files.")),
    }
}

/// Whether the host is a place that holds files, so the Files area can list and move them. Cloudflare and Netlify take a built
/// site, and n3xu5 keeps versions: none of them is a folder.
pub fn holds_files(host: &HostRef) -> bool {
    !matches!(host, HostRef::Cloudflare { .. } | HostRef::Netlify { .. } | HostRef::N3xu5 { .. })
}

/// The host opened for the Files area, or the sentence that says it has no files.
fn files_of(host: &HostRef, store: &dyn TokenStore, endpoints: Option<&cloudflare::Endpoints>) -> Result<FilesHost<Box<dyn Store>>, PublishError> {
    match host {
        HostRef::N3xu5 { .. } => {
            Err(PublishError::new("n3xu5 keeps versions of a site, not a folder of files, so there are no files to list or move here."))
        }
        HostRef::Cloudflare { .. } | HostRef::Netlify { .. } => {
            Err(PublishError::new("This host takes a built site, not a folder of files, so there are no files to list or move here."))
        }
        _ => files_host_of(host, store, false, endpoints),
    }
}

/// Opens the host for what anyone may do: the result has no way to go live or put a version back.
pub fn open_for_reading(host: &HostRef, store: &dyn TokenStore, endpoints: Option<cloudflare::Endpoints>) -> Result<Box<dyn Host>, PublishError> {
    let all: Box<dyn Approve> = open(host, store, endpoints)?;
    Ok(all)
}

/// What a person typed to connect a host. The secrets are kept in the keychain and nowhere else.
pub enum Setup {
    Folder {
        path: String,
        gate: Option<Secret>,
        live_at_top: bool,
    },
    Cloudflare {
        account: String,
        worker: String,
        token: Secret,
        gate: Option<Secret>,
    },
    /// A folder on a server, through the computer's own `sftp`: no secret except an optional shared word.
    Sftp {
        host: String,
        user: String,
        port: u16,
        path: String,
        gate: Option<Secret>,
        live_at_top: bool,
    },
    /// A WebDAV folder. `password` is kept only when there is a user name.
    WebDav {
        url: String,
        user: String,
        password: Option<Secret>,
        gate: Option<Secret>,
        live_at_top: bool,
    },
    /// A branch of a GitHub repository that GitHub Pages serves. `token` is a fine-grained personal access token with
    /// Contents: Read and write on that repository.
    GitHub {
        owner: String,
        repo: String,
        branch: String,
        folder: String,
        token: Secret,
        gate: Option<Secret>,
    },
    /// A branch of a repository on a Forgejo or Gitea server (Codeberg, or one's own).
    Forgejo {
        base: String,
        owner: String,
        repo: String,
        branch: String,
        folder: String,
        token: Secret,
        gate: Option<Secret>,
    },
    /// A Netlify site, with a personal access token.
    Netlify {
        site: String,
        token: Secret,
        gate: Option<Secret>,
    },
    /// A member site on n3xu5. Nothing is typed that is secret: the person signs in in the browser and chooses the site there.
    /// `issuer` is the sign-in server and `api` the co-op's address, both origins (the defaults are n3xu5.art's own).
    N3xu5 {
        issuer: String,
        api: String,
    },
    /// An S3-compatible bucket.
    S3 {
        endpoint: String,
        region: String,
        bucket: String,
        prefix: String,
        path_style: bool,
        key_id: Secret,
        secret: Secret,
        gate: Option<Secret>,
        live_at_top: bool,
    },
}

/// What a host can do, from its settings alone (nothing is asked of the host).
pub fn capabilities_of(host: &HostRef) -> crate::Can {
    match host {
        HostRef::Folder { .. }
        | HostRef::Cloudflare { .. }
        | HostRef::Sftp { .. }
        | HostRef::WebDav { .. }
        | HostRef::S3 { .. }
        | HostRef::GitHub { .. }
        | HostRef::Forgejo { .. } => crate::Can { draft: true, promote: true, versions: true, restore: true, notes: true },
        // Netlify keeps no notes of its own: a reader's draft saves a notes file.
        HostRef::Netlify { .. } => crate::Can { draft: true, promote: true, versions: true, restore: true, notes: false },
        HostRef::N3xu5 { .. } => crate::Can { draft: true, promote: true, versions: true, restore: true, notes: true },
    }
}

/// One file on a host's live site, as the Files area lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostFile {
    /// Its path in the site, with `/`.
    pub path: String,
    pub size: Option<u64>,
    /// When it was last changed, as seconds since 1970, when the host says.
    pub modified: Option<i64>,
}

/// One thing the window asks. [`Request::Promote`], [`Request::Restore`] and [`Request::SetUp`] are made by the confirmed
/// buttons of the Publish area and by nothing else.
pub enum Request {
    /// Keeps the host's secrets in the keychain and checks the connection. A host that fails the check is forgotten again.
    Connect {
        setup: Setup,
    },
    /// Checks the connection of a host that is already kept.
    Test {
        host: HostRef,
    },
    /// Makes a draft of the site: builds it, uploads it, gives the link.
    Draft {
        host: HostRef,
        site: Box<Site>,
        /// The local files the pages refer to, read from the site's folder by the window ([`assets_of`]).
        assets: Vec<Asset>,
    },
    Versions {
        host: HostRef,
    },
    /// Reads the notes stored after `since`, with the files they were waiting for.
    Notes {
        host: HostRef,
        since: Option<String>,
    },
    Promote {
        host: HostRef,
        draft: String,
    },
    Restore {
        host: HostRef,
        version: String,
    },
    SetUp {
        host: HostRef,
    },
    /// Looks at where a request to make a version live stands (n3xu5). It reads; it changes nothing. Made by the window while it
    /// shows "n3xu5 opened a page in your browser", and by nothing else.
    Decision {
        host: HostRef,
        request: String,
    },
    /// Signs in to an n3xu5 host again, in the browser, after its token ended. Only the window's button makes it.
    SignIn {
        host: HostRef,
    },
    /// Checks the live site at `address` (`webcraft_check::check`, WC-22b): fetches its pages one at a time. It reads; it changes
    /// nothing, and needs no keychain.
    Check {
        address: String,
    },
    /// Reads a served site's own status at `address` (`webcraft_check::fetch_status`, issue 69): one request. It reads; it changes
    /// nothing, and needs no keychain.
    Status {
        address: String,
    },
    /// Removes the host's secrets from the keychain.
    Disconnect {
        host: HostRef,
    },
    /// Lists the files of the live site on a host that holds files (the Files area). It reads; it changes nothing.
    HostFiles {
        host: HostRef,
    },
    /// Reads one file of the live site (the Files area's Get, after the person was asked where it goes).
    HostGet {
        host: HostRef,
        path: String,
    },
    /// Writes one file of the live site (the Files area's Put). `replace` is true only when the person was asked about replacing
    /// the file that is there; a file that is there while `replace` is false is not written over. Nothing is ever deleted.
    HostPut {
        host: HostRef,
        path: String,
        bytes: Vec<u8>,
        replace: bool,
    },
}

/// What came back.
pub enum Reply {
    /// The host is kept and works: what it is, and what the check found.
    Connected {
        host: HostRef,
        said: String,
    },
    Tested(String),
    Drafted(Draft),
    Versions(Vec<Version>),
    Notes {
        files: Vec<NoteFile>,
        said: Vec<String>,
    },
    /// What making a draft live came to: live at once, or asked for ([`Outcome::Asked`]).
    Promoted(Outcome),
    Restored(Outcome),
    /// Where a request to make a version live stands.
    Decided(Decision),
    /// The person signed in to the host again.
    SignedIn(String),
    SetUp,
    /// What a check of the live site found, and when it finished (RFC 3339, UTC).
    Checked {
        report: Box<webcraft_check::Report>,
        at: String,
    },
    /// What a status address answered, and when (RFC 3339, UTC).
    Status {
        status: webcraft_check::ServedStatus,
        at: String,
    },
    Disconnected,
    /// The files of the live site, sorted by path.
    HostFiles(Vec<HostFile>),
    /// One file read from the host.
    HostGot {
        path: String,
        bytes: Vec<u8>,
    },
    /// One file written to the host; whether it replaced one.
    HostPut {
        path: String,
        replaced: bool,
    },
    Failed(PublishError),
}

/// Does one request against the keychain `store`. `endpoints` is `None` in the app.
pub fn perform(request: Request, store: &dyn TokenStore, endpoints: Option<cloudflare::Endpoints>) -> Reply {
    match run(request, store, endpoints) {
        Ok(reply) => reply,
        Err(e) => Reply::Failed(e),
    }
}

fn run(request: Request, store: &dyn TokenStore, endpoints: Option<cloudflare::Endpoints>) -> Result<Reply, PublishError> {
    Ok(match request {
        Request::Connect { setup } => {
            let host = match setup {
                Setup::Folder { path, gate, live_at_top } => {
                    // No shared word, no keychain: only a word given needs somewhere to be kept.
                    let gate = gate.filter(|g| !g.is_empty());
                    if gate.is_some() {
                        secrets::require(store)?;
                    }
                    let id = secrets::new_host_id()?;
                    let host = HostRef::Folder { id: id.clone(), path: path.clone(), gate: gate.is_some(), live_at_top, public: None };
                    webcraft_model::host_ref_ok(&host).map_err(|e| PublishError::new(e.to_string()))?;
                    // The person chose this folder: it is marked as this host's, and only then written to.
                    files_host(&host, store, true, None)?;
                    if let Some(gate) = gate {
                        secrets::put(store, &host, secrets::GATE, &gate)?;
                    }
                    host
                }
                Setup::Cloudflare { account, worker, token, gate } => {
                    cloudflare::connect(store, cloudflare::Connection { account, worker, token, gate })?
                }
                Setup::Sftp { host: server, user, port, path, gate, live_at_top } => {
                    let gate = gate.filter(|g| !g.is_empty());
                    let host = HostRef::Sftp {
                        id: secrets::new_host_id()?,
                        host: server,
                        user,
                        port,
                        path,
                        gate: gate.is_some(),
                        live_at_top,
                        public: None,
                    };
                    webcraft_model::host_ref_ok(&host).map_err(|e| PublishError::new(e.to_string()))?;
                    if let Some(gate) = gate {
                        secrets::put(store, &host, secrets::GATE, &gate)?;
                    }
                    claim_kept(&host, store)?;
                    host
                }
                Setup::WebDav { url, user, password, gate, live_at_top } => {
                    let gate = gate.filter(|g| !g.is_empty());
                    let password = password.filter(|p| !p.is_empty());
                    let host = HostRef::WebDav { id: secrets::new_host_id()?, url, user, gate: gate.is_some(), live_at_top, public: None };
                    webcraft_model::host_ref_ok(&host).map_err(|e| PublishError::new(e.to_string()))?;
                    keep(store, &host, &[(secrets::PASSWORD, password.as_ref()), (secrets::GATE, gate.as_ref())])?;
                    claim_kept(&host, store)?;
                    host
                }
                Setup::GitHub { owner, repo, branch, folder, token, gate } => {
                    let gate = gate.filter(|g| !g.is_empty());
                    let host = HostRef::GitHub { id: secrets::new_host_id()?, owner, repo, branch, folder, gate: gate.is_some(), public: None };
                    kept_token(store, &host, token, gate.as_ref())?;
                    host
                }
                Setup::Forgejo { base, owner, repo, branch, folder, token, gate } => {
                    let gate = gate.filter(|g| !g.is_empty());
                    let host =
                        HostRef::Forgejo { id: secrets::new_host_id()?, base, owner, repo, branch, folder, gate: gate.is_some(), public: None };
                    kept_token(store, &host, token, gate.as_ref())?;
                    host
                }
                Setup::Netlify { site, token, gate } => {
                    let gate = gate.filter(|g| !g.is_empty());
                    let host = HostRef::Netlify { id: secrets::new_host_id()?, site, gate: gate.is_some(), public: None };
                    kept_token(store, &host, token, gate.as_ref())?;
                    host
                }
                Setup::N3xu5 { issuer, api } => connect_n3xu5(store, &issuer, &api, endpoints.as_ref())?,
                Setup::S3 { endpoint, region, bucket, prefix, path_style, key_id, secret, gate, live_at_top } => {
                    let gate = gate.filter(|g| !g.is_empty());
                    let host = HostRef::S3 {
                        id: secrets::new_host_id()?,
                        endpoint,
                        region,
                        bucket,
                        prefix,
                        path_style,
                        gate: gate.is_some(),
                        live_at_top,
                        public: None,
                    };
                    webcraft_model::host_ref_ok(&host).map_err(|e| PublishError::new(e.to_string()))?;
                    keep(
                        store,
                        &host,
                        &[(secrets::ACCESS_KEY, Some(&key_id)), (secrets::SECRET_KEY, Some(&secret)), (secrets::GATE, gate.as_ref())],
                    )?;
                    claim_kept(&host, store)?;
                    host
                }
            };
            // The check also asks the provider where people see the site (Netlify, n3xu5, Cloudflare); a git host's pages address is
            // worked out from its settings. A folder, SFTP, WebDAV or S3 host can't know: the person types it, or it stays empty.
            let checked = open(&host, store, endpoints).and_then(|mut h| {
                let said = h.test()?;
                Ok((said, h.public_address()))
            });
            match checked {
                Ok((said, found)) => {
                    let mut host = host;
                    if host.public().is_none() {
                        let known = found.filter(|a| webcraft_model::public_address_ok(a)).or_else(|| host.derived_public());
                        host.set_public(known);
                    }
                    Reply::Connected { host, said }
                }
                Err(e) => {
                    let _ = secrets::forget(store, &host);
                    return Err(e);
                }
            }
        }
        Request::Test { host } => Reply::Tested(open(&host, store, endpoints)?.test()?),
        Request::Draft { host, site, assets } => {
            let mut opened = open(&host, store, endpoints)?;
            Reply::Drafted(make_draft(&mut *opened, store, &host, &site, assets)?)
        }
        Request::Check { address } => {
            let report = webcraft_check::check(&address, webcraft_check::Options::default()).map_err(PublishError::new)?;
            Reply::Checked { report: Box::new(report), at: crate::now_rfc3339() }
        }
        Request::Status { address } => {
            let status = webcraft_check::fetch_status(&address).map_err(PublishError::new)?;
            Reply::Status { status, at: crate::now_rfc3339() }
        }
        Request::Versions { host } => Reply::Versions(open(&host, store, endpoints)?.versions()?),
        Request::Notes { host, since } => {
            let mut opened = open(&host, store, endpoints)?;
            let (files, said) = notes::fetch(&mut *opened, since.as_deref())?;
            Reply::Notes { files, said }
        }
        Request::Promote { host, draft } => Reply::Promoted(open(&host, store, endpoints)?.promote(&draft)?),
        Request::Restore { host, version } => Reply::Restored(open(&host, store, endpoints)?.restore(&version)?),
        Request::Decision { host, request } => Reply::Decided(open(&host, store, endpoints)?.decision(&request)?),
        Request::SignIn { host } => Reply::SignedIn(sign_in_again(store, &host, endpoints.as_ref())?),
        Request::SetUp { host } => {
            open(&host, store, endpoints)?.set_up()?;
            Reply::SetUp
        }
        Request::Disconnect { host } => {
            secrets::forget(store, &host)?;
            Reply::Disconnected
        }
        Request::HostFiles { host } => {
            let files = files_of(&host, store, endpoints.as_ref())?.live_files()?;
            Reply::HostFiles(files.into_iter().map(|f| HostFile { path: f.path, size: f.size, modified: f.modified }).collect())
        }
        Request::HostGet { host, path } => {
            let bytes = files_of(&host, store, endpoints.as_ref())?.live_get(&path)?;
            Reply::HostGot { path, bytes }
        }
        Request::HostPut { host, path, bytes, replace } => {
            let replaced = files_of(&host, store, endpoints.as_ref())?.live_put(&path, &bytes, replace)?;
            Reply::HostPut { path, replaced }
        }
    })
}

/// What opens the browser: a test's stand-in, or the system's.
fn browser_of(endpoints: Option<&cloudflare::Endpoints>) -> Box<crate::oidc::OpenFn> {
    match endpoints.and_then(cloudflare::Endpoints::browser) {
        Some(stand_in) => {
            let open = stand_in.0.clone();
            Box::new(move |url| open(url))
        }
        None => Box::new(crate::browser::open),
    }
}

/// Connects an n3xu5 member site: the person signs in in the browser and picks (or makes) the site on n3xu5's own page; the token
/// comes back for that one site and is kept in the keychain with when it ends.
fn connect_n3xu5(store: &dyn TokenStore, issuer: &str, api: &str, endpoints: Option<&cloudflare::Endpoints>) -> Result<HostRef, PublishError> {
    let (issuer, api) = (issuer.trim().trim_end_matches('/').to_owned(), api.trim().trim_end_matches('/').to_owned());
    // The addresses are checked before the person is sent anywhere.
    let probe = HostRef::N3xu5 { id: "probe".to_owned(), issuer: issuer.clone(), api: api.clone(), site: 1, name: String::new(), public: None };
    webcraft_model::host_ref_ok(&probe).map_err(|e| PublishError::new(e.to_string()))?;
    secrets::require(store)?;
    let wait = endpoints.and_then(cloudflare::Endpoints::sign_in_wait).unwrap_or(oidc::WAIT);
    let signed = oidc::sign_in(&issuer, "openid site:pick", &*browser_of(endpoints), wait)?;
    let Some(site) = oidc::site_of(&signed.scope) else {
        return Err(PublishError::new("n3xu5 signed you in but didn't say which site you chose. Sign in again and choose one on n3xu5's page."));
    };
    let mut host = HostRef::N3xu5 { id: secrets::new_host_id()?, issuer, api, site, name: String::new(), public: None };
    // The name is read once, with the token in hand, so the site file can say which site this is.
    let name = n3xu5::open(&host, signed.token.clone())?.info()?.name;
    if let HostRef::N3xu5 { name: kept, .. } = &mut host {
        *kept = name;
    }
    webcraft_model::host_ref_ok(&host).map_err(|e| PublishError::new(e.to_string()))?;
    n3xu5::keep_token(store, &host, &signed.token, signed.expires_in)?;
    Ok(host)
}

/// Signs in to an n3xu5 host again for the same site, after its token ended.
fn sign_in_again(store: &dyn TokenStore, host: &HostRef, endpoints: Option<&cloudflare::Endpoints>) -> Result<String, PublishError> {
    let HostRef::N3xu5 { issuer, site, .. } = host else {
        return Err(PublishError::new("That host doesn't sign in."));
    };
    secrets::require(store)?;
    let wait = endpoints.and_then(cloudflare::Endpoints::sign_in_wait).unwrap_or(oidc::WAIT);
    let signed = oidc::sign_in(issuer, &format!("openid site:{site}"), &*browser_of(endpoints), wait)?;
    if oidc::site_of(&signed.scope) != Some(*site) {
        return Err(PublishError::new("n3xu5 gave a sign-in for a different site, so WebCraft kept the old one. Try again."));
    }
    n3xu5::keep_token(store, host, &signed.token, signed.expires_in)?;
    n3xu5::open(host, signed.token)?.test()
}

/// Keeps each secret that is given, after checking the keychain is there (a host with none to keep never asks it). If one can't be
/// kept, those already kept are removed again.
fn keep(store: &dyn TokenStore, host: &HostRef, secrets_in: &[(&str, Option<&Secret>)]) -> Result<(), PublishError> {
    if secrets_in.iter().all(|(_, s)| s.is_none()) {
        return Ok(());
    }
    secrets::require(store)?;
    for (what, value) in secrets_in {
        if let Some(value) = value
            && let Err(e) = secrets::put(store, host, what, value)
        {
            let _ = secrets::forget(store, host);
            return Err(e);
        }
    }
    Ok(())
}

/// Checks a git host's or Netlify's settings and keeps its token (and shared word). Nothing is sent to the service: the test that
/// follows reads the branch or the site, and a host that fails it is forgotten again. A branch is not claimed here (no commit):
/// its marker is written with the first draft.
fn kept_token(store: &dyn TokenStore, host: &HostRef, token: Secret, gate: Option<&Secret>) -> Result<(), PublishError> {
    webcraft_model::host_ref_ok(host).map_err(|e| PublishError::new(e.to_string()))?;
    if token.expose().trim().is_empty() {
        return Err(PublishError::new("Type the access token first."));
    }
    keep(store, host, &[(secrets::TOKEN, Some(&token)), (secrets::GATE, gate)])
}

/// Claims the host's base (writes its marker) once its secrets are kept; if that fails the secrets go again.
fn claim_kept(host: &HostRef, store: &dyn TokenStore) -> Result<(), PublishError> {
    files_host(host, store, true, None).map(|_| ()).inspect_err(|_| {
        let _ = secrets::forget(store, host);
    })
}

/// Reads the local files the site's pages and fonts name (pictures, a video's poster, font files, files a link points at) with
/// `read`, which is given a plain relative path of the site's folder and gives the file's bytes or why not (the window reads
/// through `Files`, the command line through [`crate::read_site_file`]). What export writes itself is not read. Remote addresses
/// are never read. The answer is the files to give [`make_draft`], or a Problem for each file that can't be used, so it is
/// shown before anything is sent.
pub fn assets_of(
    site: &Site,
    read: impl FnMut(&str) -> Result<Vec<u8>, webcraft_export::FileFault>,
) -> Result<Vec<Asset>, Vec<webcraft_export::Problem>> {
    let generated: Vec<String> = webcraft_export::export(site).map(|files| files.into_iter().map(|f| f.path).collect()).unwrap_or_default();
    let (files, problems) = webcraft_export::check_files(site, &generated, read);
    if problems.is_empty() { Ok(files.into_iter().map(|(path, bytes)| Asset { path, bytes }).collect()) } else { Err(problems) }
}

/// Builds the site for the host and makes a draft: the plain export (what goes live) and the review build (what the person is
/// shown), with the host's notes addresses and the site's shared word from the keychain, and the local files the pages refer to
/// (`assets`, from [`assets_of`]) beside them in both.
pub fn make_draft(host: &mut dyn Host, store: &dyn TokenStore, host_ref: &HostRef, site: &Site, assets: Vec<Asset>) -> Result<Draft, PublishError> {
    if !host.capabilities().draft {
        return Err(PublishError::new("This host can't make drafts."));
    }
    // A folder that keeps no shared word has nothing in the keychain: it isn't asked.
    let gate: Option<Secret> = if host_ref.has_gate() { secrets::get(store, host_ref, secrets::GATE)? } else { None };
    let addresses = host.addresses();
    let options =
        webcraft_export::ReviewOptions { gate: gate.as_ref().map(|g| g.expose().to_owned()), notes: addresses.notes, uploads: addresses.uploads };
    let live = webcraft_export::export(site).map_err(|e| PublishError::new(format!("The site can't be exported: {e}")))?;
    // The client's status page: what the host says now about its versions (it is not asked when it can't list them, and a host that
    // fails to answer is not guessed at), and how approval works on this kind of host.
    let versions = if host.capabilities().versions {
        match host.versions() {
            Ok(list) => Some(list),
            Err(e) if e.needs_set_up() => Some(Vec::new()),
            Err(_) => None,
        }
    } else {
        None
    };
    let facts = crate::status::facts(host_ref, &site.name, versions.as_deref());
    let review = webcraft_export::review_with_status(site, &options, &facts)
        .map_err(|e| PublishError::new(format!("The review draft can't be built: {e}")))?;
    host.draft(&DraftBuild { live, review, assets })
}
