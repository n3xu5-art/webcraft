//! Sign-in and roles in the model (WC-24a, `docs/design.md` §20): the **providers** a site offers, the **roles** it declares,
//! and **who may ask** ([`Access`]) of a page or a flow. The site file names providers and never credentials; `serve` (WC-24b)
//! reads those from its environment. What the types can't say is judged here ([`auth_ok`], run by [`crate::backend_ok`]):
//!
//! - at most [`MAX_PROVIDERS`] providers, with unique ids, a label of 1 to [`MAX_LABEL_CHARS`] characters, and, for an `openId`
//!   provider, an `https://` issuer with a host and no query, fragment or user info (at most [`MAX_ISSUER_CHARS`] characters);
//! - at most [`MAX_ROLES`] roles, unique, named as other names are;
//! - an [`Access`] that names a role names one that exists, and one other than `anyone` needs at least one provider;
//! - a flow triggered by a schedule or a message is `anyone`: nobody is asking;
//! - a sign-out button ([`Tag::SignOut`]) needs at least one provider, but only to be published: [`sign_out_ok`], run by export,
//!   judges that, so a button can be made before the provider;
//! - no page slug, form action or request path starts with the reserved `_webcraft` (§20.1's paths), or is `canary.txt` or
//!   `mirrors.txt` (the operator's signed files, WC-25c).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::backend::{BackendError, Trigger, name_ok};
use crate::{Element, Site, Tag};

/// The most providers a site offers.
pub const MAX_PROVIDERS: usize = 8;
/// The most roles a site declares.
pub const MAX_ROLES: usize = 32;
/// The longest a provider's label is, in characters.
pub const MAX_LABEL_CHARS: usize = 80;
/// The longest an `openId` issuer is, in characters.
pub const MAX_ISSUER_CHARS: usize = 512;
/// n3xu5's issuer: its sign-in is OpenID Connect, found at this address. The one place it is written.
pub const N3XU5_ISSUER: &str = "https://sso.n3xu5.art";
/// Google's issuer.
pub const GOOGLE_ISSUER: &str = "https://accounts.google.com";
/// The provider kinds this release knows, as the file writes them.
pub const PROVIDER_KINDS: [&str; 5] = ["n3xu5", "google", "github", "openId", "local"];
/// The issuer of a person who signed in with a local account (`docs/design.md` §21.3): not an address, since nothing is fetched.
pub const LOCAL_ISSUER: &str = "webcraft:local";
/// What no page slug, form action or request path may start with: WebCraft's own paths are under `/_webcraft/`.
pub const RESERVED: &str = "_webcraft";
/// The two files `webcraft-cli serve` answers itself, the operator's signed canary and mirrors list (WC-25c, `docs/design.md` §21.1):
/// no page slug, form action or request path may be either, with or without the leading slash.
pub const RESERVED_FILES: [&str; 2] = ["canary.txt", "mirrors.txt"];

/// A way to sign in. Credentials are never here (`docs/design.md` §20.1).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Provider {
    /// A name, as a flow's is: it names the environment variables `serve` reads and the path of the sign-in.
    pub id: String,
    pub kind: ProviderKind,
    /// What people see, like "Sign in with n3xu5": plain text, 1 to [`MAX_LABEL_CHARS`] characters.
    pub label: String,
}

/// The variable a provider's client id is read from: `WEBCRAFT_AUTH_<ID>_CLIENT_ID`, the id upper case and `-` as `_`.
pub fn client_id_variable(id: &str) -> String {
    format!("WEBCRAFT_AUTH_{}_CLIENT_ID", variable_part(id))
}

/// The variable a provider's client secret is read from: `WEBCRAFT_AUTH_<ID>_SECRET`.
pub fn secret_variable(id: &str) -> String {
    format!("WEBCRAFT_AUTH_{}_SECRET", variable_part(id))
}

fn variable_part(id: &str) -> String {
    id.chars().map(|c| if c == '-' { '_' } else { c.to_ascii_uppercase() }).collect()
}

impl Provider {
    /// The issuer whose `/.well-known/openid-configuration` describes the provider, when it has one: n3xu5's, Google's, or the
    /// `openId` provider's own. GitHub has no OpenID Connect for people.
    pub fn issuer(&self) -> Option<&str> {
        match &self.kind {
            ProviderKind::N3xu5 => Some(N3XU5_ISSUER),
            ProviderKind::Google => Some(GOOGLE_ISSUER),
            ProviderKind::Github => None,
            ProviderKind::OpenId { issuer } => Some(issuer),
            ProviderKind::Local { .. } => None,
        }
    }

    /// Whether people sign in on this site itself, with a name and a password ([`ProviderKind::Local`]), rather than on another origin.
    pub fn is_local(&self) -> bool {
        matches!(self.kind, ProviderKind::Local { .. })
    }
}

/// Who may make a local account (`docs/design.md` §21.3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SignUp {
    /// Only someone holding a code the operator made for one name (`webcraft-cli people add <name>`). The default.
    #[default]
    Closed,
    /// Anyone holding a code from `webcraft-cli people invite`, which works once, for any name.
    Invite,
    /// Anyone. Under the onion profile Tor's proof-of-work stands in front of it; elsewhere the per-address limit does.
    Open,
}

/// What a provider is. `n3xu5`, `google` and `github` take no issuer: a file that gives one is refused when it is read
/// ([`crate::unknown_kind`]), since serde would otherwise ignore it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ProviderKind {
    N3xu5,
    Google,
    Github,
    /// Any OpenID Connect provider, found at `issuer` (an `https://` address).
    OpenId {
        issuer: String,
    },
    /// Accounts kept by the site itself: a name and a password, no email (`docs/design.md` §21.3). The one kind an onion site may use.
    Local {
        #[serde(default)]
        sign_up: SignUp,
    },
}

/// Who may ask for a page or a flow (`docs/design.md` §20.1).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Access {
    /// Everyone: the default, and every site written before sign-in.
    #[default]
    Anyone,
    /// A person who has signed in.
    SignedIn,
    /// A signed-in person who has this role, one of the site's `roles`.
    Role { name: String },
    /// On a collection's `shownTo` alone: each row is for the people that these fields of it name, and for a role when there is one. An order is its
    /// buyer's and its seller's.
    Named {
        fields: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        role: Option<String>,
    },
}

impl Access {
    /// Whether this is `anyone`; the file leaves it out then.
    pub fn is_anyone(&self) -> bool {
        matches!(self, Access::Anyone)
    }

    /// Whether a row is for the person `id` with these `roles`, `field` being a value of the row: a question only for [`Access::Named`], since any
    /// other is judged by the page.
    pub fn row_is_for<'a>(&self, id: &str, roles: &[String], field: impl Fn(&str) -> Option<&'a str>) -> bool {
        let Access::Named { fields, role } = self else { return true };
        role.as_ref().is_some_and(|r| roles.contains(r)) || fields.iter().any(|f| field(f) == Some(id))
    }
}

/// Whether `issuer` can be an `openId` provider's issuer, or why not (a sentence): an `https://` address with a host, and no query,
/// fragment or user info.
pub fn issuer_ok(issuer: &str) -> Result<(), String> {
    let bad = |why: &str| Err(format!("the issuer {issuer:?} {why}"));
    if issuer.chars().count() > MAX_ISSUER_CHARS {
        return Err(format!("an issuer is at most {MAX_ISSUER_CHARS} characters"));
    }
    let Some(rest) = issuer.strip_prefix("https://") else {
        return bad("isn't an https:// address: sign-in over plain http isn't offered");
    };
    if issuer.chars().any(|c| c.is_control() || c.is_whitespace() || c == '\\') {
        return bad("has a space, control or backslash character");
    }
    if issuer.contains('?') || issuer.contains('#') {
        return bad("has a query or a fragment; an issuer is an address with neither");
    }
    let authority = rest.split('/').next().unwrap_or_default();
    if authority.contains('@') {
        return bad("has user info before the host");
    }
    let (host, port) = match authority.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (authority, None),
    };
    if host.is_empty() || !host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-') || host.starts_with('.') || host.starts_with('-')
    {
        return bad("has no host a name can be looked up for");
    }
    if port.is_some_and(|p| p.is_empty() || p.len() > 5 || !p.bytes().all(|b| b.is_ascii_digit())) {
        return bad("has a port that isn't a number");
    }
    Ok(())
}

/// Whether `text` is, or starts a path with, the reserved word: `_webcraft`, `/_webcraft` or `/_webcraft/...`, but not
/// `_webcrafty`; or is one of [`RESERVED_FILES`] (`canary.txt`, `/mirrors.txt`).
fn reserved(text: &str) -> bool {
    let bare = text.strip_prefix('/').unwrap_or(text);
    RESERVED_FILES.contains(&bare) || bare.strip_prefix(RESERVED).is_some_and(|after| after.is_empty() || after.starts_with('/'))
}

fn fail<T>(place: impl Into<String>, why: impl Into<String>) -> Result<T, BackendError> {
    Err(BackendError { place: place.into(), why: why.into() })
}

/// A page or a flow is for people, and only a collection has rows that name some.
fn not_by_row(access: &Access, place: &str) -> Result<(), BackendError> {
    match access {
        Access::Named { .. } => fail(place, "it is for the people a row names, and only a collection has rows: choose signed-in people"),
        _ => Ok(()),
    }
}

pub(crate) fn access_ok(site: &Site, access: &Access, place: &str) -> Result<(), BackendError> {
    match access {
        Access::Anyone => Ok(()),
        Access::SignedIn | Access::Role { .. } | Access::Named { .. } if site.backend.auth.is_empty() => {
            fail(place, "only signed-in people may ask for this, and the site has no way to sign in: add a provider first")
        }
        Access::Role { name } | Access::Named { role: Some(name), .. } if !site.backend.roles.contains(name) => {
            fail(place, format!("the role {name:?} isn't one of the site's roles: add it first"))
        }
        _ => Ok(()),
    }
}

/// Judges a list of providers: how many there are, their ids, labels and issuers. The first break is returned. For the site's and for a
/// mirror's own (`crate::mirror`).
pub(crate) fn providers_ok(providers: &[Provider]) -> Result<(), BackendError> {
    if providers.len() > MAX_PROVIDERS {
        return fail("sign-in", format!("a site has at most {MAX_PROVIDERS} sign-in providers, not {}", providers.len()));
    }
    if providers.iter().filter(|p| p.is_local()).count() > 1 {
        return fail("sign-in", "a site has at most one provider of local accounts");
    }
    let mut ids = BTreeSet::new();
    for p in providers {
        let place = format!("provider {}", p.id);
        name_ok("provider id", &p.id).or_else(|why| fail(place.clone(), why))?;
        if !ids.insert(p.id.as_str()) {
            return fail(place, format!("two providers are called {:?}", p.id));
        }
        let chars = p.label.chars().count();
        if chars == 0 || chars > MAX_LABEL_CHARS || p.label.chars().any(char::is_control) || p.label.trim().is_empty() {
            return fail(place, format!("a provider's label is one line of plain text, 1 to {MAX_LABEL_CHARS} characters"));
        }
        if let ProviderKind::OpenId { issuer } = &p.kind {
            issuer_ok(issuer).or_else(|why| fail(place.clone(), why))?;
        }
    }
    Ok(())
}

/// Judges providers, roles, every `access` and the reserved paths of a site; the first break is returned. Run by
/// [`crate::backend_ok`].
pub fn auth_ok(site: &Site) -> Result<(), BackendError> {
    let backend = &site.backend;
    providers_ok(&backend.auth)?;
    if backend.roles.len() > MAX_ROLES {
        return fail("roles", format!("a site has at most {MAX_ROLES} roles, not {}", backend.roles.len()));
    }
    let mut roles = BTreeSet::new();
    for r in &backend.roles {
        name_ok("role name", r).or_else(|why| fail(format!("role {r}"), why))?;
        if !roles.insert(r.as_str()) {
            return fail(format!("role {r}"), format!("two roles are called {r:?}"));
        }
    }
    let mut apart = BTreeSet::new();
    for a in &backend.roles_apart {
        let place = format!("role {}", a.role);
        if let Some(r) = std::iter::once(&a.role).chain(&a.not_with).find(|r| !roles.contains(r.as_str())) {
            return fail(place, format!("the role {r:?} isn't one of the site's roles: add it first"));
        }
        if !apart.insert(a.role.as_str()) || a.not_with.is_empty() || a.not_with.iter().collect::<BTreeSet<_>>().len() != a.not_with.len() {
            return fail(place, "say once which other roles nobody has beside it, each once and at least one");
        }
        if a.not_with.contains(&a.role) {
            return fail(place, "a role can't be kept apart from itself: nobody could have it");
        }
    }
    for flow in &backend.flows {
        let place = format!("flow {}", flow.id);
        access_ok(site, &flow.access, &place)?;
        not_by_row(&flow.access, &place)?;
        if !flow.access.is_anyone() && matches!(flow.trigger, Trigger::Schedule { .. } | Trigger::Message { .. }) {
            return fail(place, "a flow that a schedule or a message starts is for anyone: nobody is asking, so nobody can be signed in");
        }
        if let Trigger::Request { path, .. } = &flow.trigger
            && reserved(path)
        {
            return fail(
                place,
                format!(
                    "the path {path:?} is WebCraft's own: paths under /{RESERVED}/ are kept for sign-in, and /canary.txt and /mirrors.txt for the operator's signed files"
                ),
            );
        }
    }
    for page in &site.pages {
        let place = format!("page {:?}", page.slug);
        access_ok(site, &page.access, &place)?;
        not_by_row(&page.access, &place)?;
        if reserved(&page.slug) {
            return fail(
                place,
                format!(
                    "the page name {:?} is WebCraft's own: names starting {RESERVED} are kept for sign-in, and canary.txt and mirrors.txt for the operator's signed files",
                    page.slug
                ),
            );
        }
        let mut todo: Vec<&Element> = page.body.iter().rev().collect();
        while let Some(el) = todo.pop() {
            if let Tag::Form { action, .. } = &el.tag
                && reserved(action)
            {
                return fail(
                    format!("form {:?} on page {:?}", el.name, page.slug),
                    format!(
                        "the action {action:?} is WebCraft's own: paths under /{RESERVED}/ are kept for sign-in, and /canary.txt and /mirrors.txt for the operator's signed files"
                    ),
                );
            }
            todo.extend(el.children.iter().rev());
        }
    }
    Ok(())
}

/// The sentence for a sign-out button on a site with no provider, shared by the model's refusal, export's check and the editor.
pub const SIGN_OUT_NO_PROVIDER: &str = "a Sign out button, and the site has no way to sign in: add one in Backend \u{203a} Sign-in before publishing";

/// A site with a sign-out button has a provider to sign in with; the first button that has none is refused. Not part of
/// [`backend_ok`], so the button and the provider can be made in either order (as [`crate::form_flows_ok`]): export runs this,
/// and the editor reports it as a problem.
pub fn sign_out_ok(site: &Site) -> Result<(), BackendError> {
    if !site.backend.auth.is_empty() {
        return Ok(());
    }
    for page in &site.pages {
        let mut todo: Vec<&Element> = page.body.iter().rev().collect();
        while let Some(el) = todo.pop() {
            if el.tag == Tag::SignOut {
                return fail(format!("sign-out button {:?} on page {:?}", el.name, page.slug), SIGN_OUT_NO_PROVIDER);
            }
            todo.extend(el.children.iter().rev());
        }
    }
    Ok(())
}
