//! What the window asks of a host, as data, and the one function that does it. The window starts a [`Request`] on a thread
//! (or, in tests, inline), and gets a [`Reply`] back.

use std::path::Path;

use webcraft_model::{HostRef, Site};

use crate::{Approve, Draft, DraftBuild, Host, NoteFile, PublishError, Version, cloudflare, folder, notes, secrets};
use craft_suite_account::{Secret, TokenStore};

/// Opens the host with every power: only the window's confirmed button holds the result.
pub fn open(host: &HostRef, store: &dyn TokenStore, endpoints: Option<cloudflare::Endpoints>) -> Result<Box<dyn Approve>, PublishError> {
    match host {
        HostRef::Folder { path, .. } => Ok(Box::new(folder::Folder::open(Path::new(path))?)),
        HostRef::Cloudflare { .. } => {
            Ok(Box::new(cloudflare::Cloudflare::open(host, store, endpoints.unwrap_or_else(cloudflare::Endpoints::cloudflare))?))
        }
    }
}

/// Opens the host for what anyone may do: the result has no way to go live or put a version back.
pub fn open_for_reading(host: &HostRef, store: &dyn TokenStore, endpoints: Option<cloudflare::Endpoints>) -> Result<Box<dyn Host>, PublishError> {
    let all: Box<dyn Approve> = open(host, store, endpoints)?;
    Ok(all)
}

/// One thing the window asks. [`Request::Promote`], [`Request::Restore`] and [`Request::SetUp`] are made by the confirmed
/// buttons of the Publish area and by nothing else.
pub enum Request {
    /// Checks the connection of a host that is already kept.
    Test {
        host: HostRef,
    },
    /// Makes a draft of the site: builds it, uploads it, gives the link.
    Draft {
        host: HostRef,
        site: Box<Site>,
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
    /// Removes the host's secrets from the keychain.
    Disconnect {
        host: HostRef,
    },
}

/// What came back.
pub enum Reply {
    Tested(String),
    Drafted(Draft),
    Versions(Vec<Version>),
    Notes { files: Vec<NoteFile>, said: Vec<String> },
    Promoted,
    Restored,
    SetUp,
    Disconnected,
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
        Request::Test { host } => Reply::Tested(open(&host, store, endpoints)?.test()?),
        Request::Draft { host, site } => {
            let mut opened = open(&host, store, endpoints)?;
            Reply::Drafted(make_draft(&mut *opened, store, &host, &site)?)
        }
        Request::Versions { host } => Reply::Versions(open(&host, store, endpoints)?.versions()?),
        Request::Notes { host, since } => {
            let mut opened = open(&host, store, endpoints)?;
            let (files, said) = notes::fetch(&mut *opened, since.as_deref())?;
            Reply::Notes { files, said }
        }
        Request::Promote { host, draft } => {
            open(&host, store, endpoints)?.promote(&draft)?;
            Reply::Promoted
        }
        Request::Restore { host, version } => {
            open(&host, store, endpoints)?.restore(&version)?;
            Reply::Restored
        }
        Request::SetUp { host } => {
            open(&host, store, endpoints)?.set_up()?;
            Reply::SetUp
        }
        Request::Disconnect { host } => {
            secrets::forget(store, &host)?;
            Reply::Disconnected
        }
    })
}

/// Builds the site for the host and makes a draft: the plain export (what goes live) and the review build (what the person is
/// shown), with the host's notes addresses and the site's shared word from the keychain.
pub fn make_draft(host: &mut dyn Host, store: &dyn TokenStore, host_ref: &HostRef, site: &Site) -> Result<Draft, PublishError> {
    if !host.capabilities().draft {
        return Err(PublishError::new("This host can't make drafts."));
    }
    let gate: Option<Secret> = secrets::get(store, host_ref, secrets::GATE)?;
    let addresses = host.addresses();
    let options =
        webcraft_export::ReviewOptions { gate: gate.as_ref().map(|g| g.expose().to_owned()), notes: addresses.notes, uploads: addresses.uploads };
    let live = webcraft_export::export(site).map_err(|e| PublishError::new(format!("The site can't be exported: {e}")))?;
    let review = webcraft_export::review(site, &options).map_err(|e| PublishError::new(format!("The review draft can't be built: {e}")))?;
    host.draft(&DraftBuild { live, review })
}
