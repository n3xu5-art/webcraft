//! What the client's status page says (`docs/design.md` §16.3, WC-22c): the facts the publishing side knows when a draft is made,
//! and, for each kind of host, the plain words for how the client approves a draft and puts the last version back. The page
//! itself is written by `webcraft_export` ([`webcraft_export::StatusFacts`]).
//!
//! Whoever reads the page only ever holds two controls, and both are the Publish area's own confirmed buttons (`docs/design.md`
//! §14.5): the page says where they are and what the host then does, and links nowhere that approves anything.

use webcraft_export::{LiveState, StatusFacts};
use webcraft_model::HostRef;

use crate::Version;

/// How a date is written on the page: "3 December 2026", in UTC.
fn date_words(rfc3339: &str) -> Option<String> {
    let t = chrono::DateTime::parse_from_rfc3339(rfc3339).ok()?;
    Some(t.with_timezone(&chrono::Utc).format("%-d %B %Y").to_string())
}

/// The facts of a draft being made now. `versions` is what the host said about its versions, or `None` when it couldn't say
/// (or doesn't list them): the page then claims nothing about what is live.
pub(crate) fn facts(host: &HostRef, site_name: &str, versions: Option<&[Version]>) -> StatusFacts {
    let live = match versions {
        None => LiveState::Unknown,
        Some(list) => match list.iter().find(|v| v.live) {
            Some(v) => LiveState::Version { label: v.label.clone(), since: date_words(&v.when) },
            None => LiveState::Nothing,
        },
    };
    // The last version that can be put back is one that has been live and is not now.
    let can_put_back = versions.is_some_and(|list| list.iter().any(|v| v.was_live && !v.live));
    let (approve, put_back) = approval_words(host);
    let put_back = match versions {
        Some(_) if !can_put_back => "there is nothing to put back yet, because no earlier version has been live.".to_owned(),
        _ => put_back,
    };
    StatusFacts {
        site: site_name.to_owned(),
        draft: None,
        made: date_words(&crate::now_rfc3339()).unwrap_or_default(),
        live,
        notes: 0,
        approve,
        put_back,
    }
}

/// How the client approves a draft and puts the last version back, on `host`, in plain words. The first words follow "To approve
/// this draft:" and "To put the last version back:".
pub fn approval_words(host: &HostRef) -> (String, String) {
    const ONLY_A_PERSON: &str = "Only a person can do this: no one else, and no AI agent, can approve a draft for you.";
    let window = "in WebCraft, open Publish, choose this draft and press Make live, then confirm.";
    let back = "in WebCraft, open Publish, choose the earlier version that was live and press Put back, then confirm.";
    match host {
        HostRef::Folder { .. } | HostRef::Sftp { .. } | HostRef::WebDav { .. } | HostRef::S3 { .. } => (
            format!("{window} WebCraft then copies this draft over the live site and keeps what was live as a version. {ONLY_A_PERSON}"),
            format!("{back} WebCraft copies that version back over the live site."),
        ),
        HostRef::GitHub { branch, .. } | HostRef::Forgejo { branch, .. } => (
            format!("{window} WebCraft then saves this draft to the {} branch, which is the live site. {ONLY_A_PERSON}", clean(branch)),
            format!("{back} WebCraft saves that version's files to the {} branch again.", clean(branch)),
        ),
        HostRef::Netlify { .. } => (
            format!("{window} Netlify then replaces everything on the site with this draft's files. {ONLY_A_PERSON}"),
            format!("{back} Netlify switches the site back to that version."),
        ),
        HostRef::Cloudflare { .. } => (
            format!("{window} WebCraft then makes this draft the version that visitors get. {ONLY_A_PERSON}"),
            format!("{back} WebCraft makes that version the one visitors get again."),
        ),
        HostRef::N3xu5 { .. } => (
            "in WebCraft, open Publish, choose this draft and press Ask to make live. WebCraft then asks the site's owners on n3xu5, and the draft goes live only when an owner approves it on n3xu5's own go-live page, signed in as themselves. An editor can ask but cannot approve. Only a person can do this: no one else, and no AI agent, can approve a draft for you."
                .to_owned(),
            "in WebCraft, open Publish, choose the earlier version that was live and press Ask to put back. An owner approves that on n3xu5's go-live page the same way, and until they do the site stays as it is."
                .to_owned(),
        ),
    }
}

/// A branch name as it is written into the page: printable and short.
fn clean(branch: &str) -> String {
    branch.chars().filter(|c| !c.is_control()).take(100).collect()
}
