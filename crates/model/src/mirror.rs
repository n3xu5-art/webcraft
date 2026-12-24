//! Mirrors (WC-34, `docs/design.md` §26): one design published more than once, such as a clearnet site and an onion site.
//!
//! The site itself is the **main** version ([`MAIN`]). Each [`Mirror`] is another version of it: an id, the profile it holds itself to
//! and, when they differ from the site's, its own name and ways to sign in. An element may say which versions show it
//! ([`Element::shown_on`]); with none named, every version does.
//!
//! [`Site::version`] turns a site into the plain site one version is: the elements it doesn't show are gone, and so are the list of mirrors
//! and every `shown_on`. Export, `serve` and the checks work on that plain site, so nothing after this module knows what a mirror is, and
//! nothing meant for one version can reach another.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::auth::providers_ok;
use crate::{Element, Profile, Provider, Site, public_address_ok, valid_slug};

/// What the site itself is called among its versions. No mirror may have this id.
pub const MAIN: &str = "main";
/// The most mirrors a site has.
pub const MAX_MIRRORS: usize = 8;
/// The longest a mirror's id is, in characters.
pub const MAX_MIRROR_ID_CHARS: usize = 32;
/// The longest a mirror's own name is, in characters.
pub const MAX_MIRROR_NAME_CHARS: usize = 200;

/// Another version of the site, published from the same design.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mirror {
    /// Lower-case letters, digits and hyphens: what `--mirror` takes and [`Element::shown_on`] names.
    pub id: String,
    /// The name of this version, when it isn't the site's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The profile this version holds itself to: its own, whatever the site's is.
    #[serde(default, skip_serializing_if = "Profile::is_none")]
    pub profile: Profile,
    /// The ways to sign in to this version, when they aren't the site's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sign_in: Option<Vec<Provider>>,
    /// Where people see this version, when it has an address (#203e, `docs/design.md` §37.4): what its sitemap's addresses start
    /// with. Judged as a host's public address is ([`public_address_ok`]). A mirror never takes the main version's address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
}

/// Why a site's mirrors can't be used; holds the sentence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MirrorError(pub String);

impl fmt::Display for MirrorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for MirrorError {}

impl Element {
    /// Whether the version `id` shows this element: every version does when it names none.
    pub fn shows_on(&self, id: &str) -> bool {
        self.shown_on.is_empty() || self.shown_on.iter().any(|v| v == id)
    }
}

/// Judges the mirrors and every [`Element::shown_on`]: `file` applies this to every site it reads and `edit` to every command. That a
/// version can be published is judged when it is exported or served, and shown as a problem before that.
pub fn mirrors_ok(site: &Site) -> Result<(), MirrorError> {
    let fail = |why: String| Err(MirrorError(why));
    if site.mirrors.len() > MAX_MIRRORS {
        return fail(format!("a site has at most {MAX_MIRRORS} mirrors, not {}", site.mirrors.len()));
    }
    let mut ids = BTreeSet::from([MAIN]);
    for m in &site.mirrors {
        if !valid_slug(&m.id) || m.id.chars().count() > MAX_MIRROR_ID_CHARS {
            return fail(format!("the mirror id {:?} isn't 1 to {MAX_MIRROR_ID_CHARS} of a-z, 0-9 and -", m.id));
        }
        if m.id == MAIN {
            return fail(format!("a mirror can't be called {MAIN:?}: that is the site itself"));
        }
        if !ids.insert(&m.id) {
            return fail(format!("two mirrors are called {:?}", m.id));
        }
        if let Some(name) = &m.name
            && (name.trim().is_empty() || name.chars().count() > MAX_MIRROR_NAME_CHARS || name.chars().any(char::is_control))
        {
            return fail(format!("the name of the mirror {:?} isn't one line of 1 to {MAX_MIRROR_NAME_CHARS} characters", m.id));
        }
        if let Some(providers) = &m.sign_in {
            providers_ok(providers).map_err(|e| MirrorError(format!("the mirror {:?}: {e}", m.id)))?;
        }
        if let Some(address) = &m.address
            && !public_address_ok(address)
        {
            return fail(format!("the mirror {:?}: {}", m.id, crate::PUBLIC_ADDRESS_SENTENCE));
        }
    }
    for page in &site.pages {
        let mut todo: Vec<&Element> = page.body.iter().rev().collect();
        while let Some(el) = todo.pop() {
            for (i, id) in el.shown_on.iter().enumerate() {
                if !ids.contains(id.as_str()) {
                    return fail(format!("the element {:?} on page {:?} is shown on {id:?}, which isn't a mirror of the site", el.name, page.slug));
                }
                if el.shown_on.iter().take(i).any(|before| before == id) {
                    return fail(format!("the element {:?} on page {:?} says twice that it is shown on {id:?}", el.name, page.slug));
                }
            }
            todo.extend(el.children.iter().rev());
        }
    }
    Ok(())
}

/// Keeps what the version `id` shows, and forgets what was said about versions.
fn keep(elements: &mut Vec<Element>, id: &str) {
    elements.retain(|el| el.shows_on(id));
    for el in elements {
        el.shown_on.clear();
        keep(&mut el.children, id);
    }
}

impl Site {
    /// The plain site the version `id` is: [`MAIN`] or a mirror's id; `None` for any other. It has no mirrors and no `shown_on`. A mirror's
    /// has that mirror's profile, name and sign-in, its id in [`Site::mirror`], and no host, since the site's host is where the main version is
    /// published.
    pub fn version(&self, id: &str) -> Option<Site> {
        let mirror = self.mirrors.iter().find(|m| m.id == id);
        if mirror.is_none() && id != MAIN {
            return None;
        }
        let mut site = self.clone();
        site.mirrors.clear();
        for page in &mut site.pages {
            keep(&mut page.body, id);
        }
        if let Some(m) = mirror {
            site.mirror = Some(m.id.clone());
            site.host = None;
            site.profile = m.profile;
            if let Some(name) = &m.name {
                site.name.clone_from(name);
            }
            if let Some(providers) = &m.sign_in {
                site.backend.auth.clone_from(providers);
            }
            site.version_address.clone_from(&m.address);
        }
        Some(site)
    }

    /// Where people see this version of the site (#203e, `docs/design.md` §37.4): a mirror's own address for a mirror's version
    /// ([`Site::version`]), and otherwise its host's ([`HostRef::public_address`]). `None` when it has none: nothing is guessed.
    pub fn public_address(&self) -> Option<String> {
        if self.mirror.is_some() {
            return self.version_address.clone();
        }
        self.host.as_ref().and_then(crate::HostRef::public_address)
    }

    /// The site as its main version is published: itself when it has no mirrors.
    pub fn published(&self) -> Cow<'_, Site> {
        match self.mirrors.is_empty() {
            true => Cow::Borrowed(self),
            false => self.version(MAIN).map_or(Cow::Borrowed(self), Cow::Owned),
        }
    }

    /// Where the element at `path` on the page `slug` of the version `id` is in this site, which holds every version's elements. A path that
    /// leads nowhere is given back as it is.
    pub fn path_in_all(&self, id: &str, slug: &str, path: &[usize]) -> Vec<usize> {
        let mut out = Vec::with_capacity(path.len());
        let mut level = self.pages.iter().find(|p| p.slug == slug).map_or(&[][..], |p| &p.body);
        for &index in path {
            let Some((at, el)) = level.iter().enumerate().filter(|(_, el)| el.shows_on(id)).nth(index) else { return path.to_vec() };
            out.push(at);
            level = &el.children;
        }
        out
    }
}
