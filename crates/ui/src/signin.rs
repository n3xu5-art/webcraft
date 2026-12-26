//! Sign-in and roles in the editor's words (WC-24d, `docs/design.md` §20): what each of the eight commands of WC-24a says in the
//! status line, and the choice of who may ask. The Backend area's Sign-in and Roles groups, a flow's and a page's "who may ask",
//! and an agent's change to any of them all say it here, so one change is never told two ways.

use webcraft_edit::Command;
use webcraft_model::{Access, Provider, ProviderKind, SignUp, Site};

use crate::tr;

/// An issuer a provider starts with when it is made "another OpenID provider": an address that passes the model's check and is
/// reserved for examples (RFC 2606), so it never names a real provider by accident. The inspector's issuer field is where it
/// is replaced.
pub(crate) const PLACEHOLDER_ISSUER: &str = "https://id.example.org";

/// The words for a provider's kind, as a choice and in the list.
pub(crate) fn kind_words() -> [&'static str; 5] {
    [tr("n3xu5"), tr("Google"), tr("GitHub"), tr("Another OpenID provider"), tr("Accounts on this site (name and password)")]
}

/// The kinds `provider` may be changed to: all of them, except that "accounts on this site" is left out while another provider of
/// the site already is that (a site has at most one; it is the last entry, so the others keep their places).
pub(crate) fn kind_choices(site: &Site, provider: &Provider) -> Vec<String> {
    let taken = other_local(site, provider).is_some();
    kind_words().iter().take(if taken { 4 } else { 5 }).map(|s| (*s).to_owned()).collect()
}

/// The id of another provider of the site that is already "accounts on this site", if there is one.
pub(crate) fn other_local<'a>(site: &'a Site, provider: &Provider) -> Option<&'a str> {
    site.backend.auth.iter().find(|p| p.is_local() && p.id != provider.id).map(|p| p.id.as_str())
}

/// The words for who may make an account, as a choice.
pub(crate) fn sign_up_words() -> [&'static str; 3] {
    [tr("Only people I give a code to"), tr("Anyone with an invite code"), tr("Anyone")]
}

/// One plain sentence for each of [`sign_up_words`].
pub(crate) fn sign_up_sentences() -> [&'static str; 3] {
    [
        tr("Only people I give a code to: I make a code for one name, and only that name can make an account with it."),
        tr("Anyone with an invite code: I make invite codes, each works once for any name, and whoever holds one can make an account."),
        tr("Anyone: anyone who finds the site can make an account, with no code."),
    ]
}

/// Where [`sign_up_words`] puts a setting.
pub(crate) fn sign_up_index(sign_up: SignUp) -> usize {
    match sign_up {
        SignUp::Closed => 0,
        SignUp::Invite => 1,
        SignUp::Open => 2,
    }
}

/// The setting the n-th entry of [`sign_up_words`] stands for.
pub(crate) fn sign_up_of(index: usize) -> SignUp {
    match index {
        0 => SignUp::Closed,
        1 => SignUp::Invite,
        _ => SignUp::Open,
    }
}

/// Where [`kind_words`] puts a kind.
pub(crate) fn kind_index(kind: &ProviderKind) -> usize {
    match kind {
        ProviderKind::N3xu5 => 0,
        ProviderKind::Google => 1,
        ProviderKind::Github => 2,
        ProviderKind::OpenId { .. } => 3,
        ProviderKind::Local { .. } => 4,
    }
}

/// The kind of the n-th entry of [`kind_words`], keeping `old`'s issuer when it was another OpenID provider already.
pub(crate) fn kind_of(index: usize, old: &ProviderKind) -> ProviderKind {
    match index {
        0 => ProviderKind::N3xu5,
        1 => ProviderKind::Google,
        2 => ProviderKind::Github,
        3 => match old {
            ProviderKind::OpenId { .. } => old.clone(),
            _ => ProviderKind::OpenId { issuer: PLACEHOLDER_ISSUER.to_owned() },
        },
        _ => match old {
            ProviderKind::Local { .. } => old.clone(),
            _ => ProviderKind::Local { sign_up: SignUp::default() },
        },
    }
}

/// The words for a provider's kind.
pub(crate) fn kind_word(kind: &ProviderKind) -> &'static str {
    kind_words()[kind_index(kind)]
}

/// Who may ask, in a sentence's words: "anyone", "signed-in people", "people with the role editor".
pub(crate) fn who_words(access: &Access) -> String {
    match access {
        Access::Anyone => tr("anyone").to_owned(),
        Access::SignedIn => tr("signed-in people").to_owned(),
        Access::Role { name } => format!("{} {name}", tr("people with the role")),
        Access::Named { fields, .. } => format!("{} {}", tr("the people each row names in"), fields.join(", ")),
    }
}

/// The entries of the "who may ask" choice: anyone, signed-in people, then each role by name.
pub(crate) fn access_entries(site: &Site) -> Vec<String> {
    let mut entries = vec![tr("Anyone").to_owned(), tr("Signed-in people").to_owned()];
    entries.extend(site.backend.roles.iter().map(|r| format!("{} {r}", tr("The role"))));
    entries
}

/// Where [`access_entries`] puts `access`.
pub(crate) fn access_index(site: &Site, access: &Access) -> usize {
    match access {
        Access::Anyone => 0,
        // The rule by row has no entry of its own yet: the words beside the choice say it.
        Access::SignedIn | Access::Named { .. } => 1,
        Access::Role { name } => site.backend.roles.iter().position(|r| r == name).map_or(0, |at| at.saturating_add(2)),
    }
}

/// The access the n-th entry of [`access_entries`] stands for.
pub(crate) fn access_of(site: &Site, index: usize) -> Access {
    match index {
        0 => Access::Anyone,
        1 => Access::SignedIn,
        n => site.backend.roles.get(n.saturating_sub(2)).map_or(Access::Anyone, |name| Access::Role { name: name.clone() }),
    }
}

/// The name of a provider's environment variable for `suffix` (`CLIENT_ID` or `SECRET`): `WEBCRAFT_AUTH_<ID>_<SUFFIX>`, the id in
/// capitals, as `webcraft-cli serve` reads it.
pub(crate) fn variable(id: &str, suffix: &str) -> String {
    format!("WEBCRAFT_AUTH_{}_{suffix}", id.to_uppercase())
}

/// What the status line says `command` does, for the eight sign-in commands, worked out against `site` as it is before the command
/// runs; `None` for any other command.
pub(crate) fn said(site: &Site, command: &Command) -> Option<String> {
    let provider_of = |p: &Provider| site.backend.auth.iter().find(|old| old.id == p.id);
    Some(match command {
        Command::AddProvider { provider } => format!("{} {}", tr("Added the provider"), provider.id),
        Command::RemoveProvider { id } => format!("{} {id}", tr("Removed the provider")),
        Command::SetProvider { provider } => match provider_of(provider) {
            Some(old) if old.kind != provider.kind => {
                format!("{} {} {} {}", tr("The provider"), provider.id, tr("now signs people in through"), kind_in_sentence(&provider.kind))
            }
            Some(old) if old.label != provider.label => format!("{} {}", tr("Changed the label of the provider"), provider.id),
            _ => format!("{} {}", tr("Changed the provider"), provider.id),
        },
        Command::AddRole { name } => format!("{} {name}", tr("Added the role")),
        Command::RemoveRole { name } => format!("{} {name}", tr("Removed the role")),
        Command::RenameRole { from, to } => format!("{} {from} {} {to}", tr("Renamed the role"), tr("to")),
        Command::KeepRoleApart { role: name, .. } => format!("{} {name}", tr("Set who can't have the role")),
        Command::SetFlowAccess { flow, access } => format!("{} {flow} {} {}", tr("The flow"), tr("is now for"), who_words(access)),
        Command::SetPageAccess { index, access } => {
            let title = site.pages.get(*index).map(|p| p.title.as_str()).unwrap_or_default();
            format!("{} {title} {} {}", tr("The page"), tr("is now for"), who_words(access))
        }
        _ => return None,
    })
}

/// A kind in the middle of a sentence: a name stays as it is, and "another OpenID provider" begins with a small letter.
fn kind_in_sentence(kind: &ProviderKind) -> &'static str {
    match kind {
        ProviderKind::OpenId { .. } => tr("another OpenID provider"),
        ProviderKind::Local { .. } => tr("accounts on this site (name and password)"),
        other => kind_word(other),
    }
}

/// The words after a page's name in the Pages list, when the page isn't for anyone: "members only" or "for editor".
pub(crate) fn page_lock_words(access: &Access) -> Option<String> {
    match access {
        Access::Anyone => None,
        Access::SignedIn | Access::Named { .. } => Some(tr("members only").to_owned()),
        Access::Role { name } => Some(format!("{} {name}", tr("for"))),
    }
}
