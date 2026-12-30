//! The parts that `webcraft-cli serve` draws (WC-36, `docs/design.md` §48): sign-in, sign-up and what a person does with an account the site keeps. A part is
//! one element, [`Tag::Served`], that holds nothing: its fields and its words are fixed, so the elements of a design can neither ask for a password nor
//! change what a part says it protects (a designer's own code and styles can: no part protects from those, and it says so). What the types can't say is judged here:
//!
//! - a page has each part at most once, never in a repeat or a box that opens and closes, and never on a page that shows one row ([`served_ok`], run by [`crate::backend_ok`]);
//! - a page with a part that takes a password or a code has no code on it: code there could read what is typed;
//! - a page where people sign in or make an account is for anyone, since nobody there is signed in yet;
//! - a part that needs accounts has a way to sign in, but only to be published ([`served_fault`]), so that either can be made first.

use serde::{Deserialize, Serialize};

use crate::backend::BackendError;
use crate::{Element, Page, Provider, ReviewMark, Site, Tag};

/// What a [`Tag::Served`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ServedPart {
    /// Signing in: the site's own accounts, when it has them, and a link for each other provider.
    SignIn,
    /// Making one of the site's own accounts, and then the recovery code, once.
    SignUp,
    /// Setting a new password with the recovery code, and then a new code, once.
    Recover,
    /// Changing the password, for someone who is signed in.
    Password,
    /// A new recovery code in place of the old one, for someone who is signed in.
    RecoveryCode,
    /// Every place where a person is signed in, and a way to sign out there.
    Sessions,
}

impl ServedPart {
    /// Every part, in the order a person is offered them.
    pub const ALL: [ServedPart; 6] =
        [ServedPart::SignIn, ServedPart::SignUp, ServedPart::Recover, ServedPart::Password, ServedPart::RecoveryCode, ServedPart::Sessions];

    /// The word that names it in markup, in an address and in the catalogue.
    pub fn id(self) -> &'static str {
        match self {
            ServedPart::SignIn => "sign-in",
            ServedPart::SignUp => "sign-up",
            ServedPart::Recover => "recover",
            ServedPart::Password => "password",
            ServedPart::RecoveryCode => "recovery-code",
            ServedPart::Sessions => "sessions",
        }
    }

    /// The part a word names.
    pub fn from_id(id: &str) -> Option<ServedPart> {
        ServedPart::ALL.into_iter().find(|p| p.id() == id)
    }

    /// Whether it is for someone who isn't signed in yet.
    pub fn is_before_sign_in(self) -> bool {
        matches!(self, ServedPart::SignIn | ServedPart::SignUp | ServedPart::Recover)
    }

    /// Whether a person types a password or a code in it, or is shown one.
    fn has_secrets(self) -> bool {
        match self {
            ServedPart::SignIn | ServedPart::SignUp | ServedPart::Recover | ServedPart::Password | ServedPart::RecoveryCode => true,
            ServedPart::Sessions => false,
        }
    }

    /// Whether it is about an account that the site itself keeps, and not about signing in however a person does.
    pub fn is_of_the_site_s_accounts(self) -> bool {
        !matches!(self, ServedPart::SignIn | ServedPart::Sessions)
    }

    /// Whether `site` gives it something to do.
    pub fn works_on(self, site: &Site) -> bool {
        let auth = &site.backend.auth;
        if self.is_of_the_site_s_accounts() { auth.iter().any(Provider::is_local) } else { !auth.is_empty() }
    }

    /// Why it can't be published on a site where it doesn't work: the end of a sentence that starts with where it is.
    pub fn needs(self) -> String {
        let id = self.id();
        if self.is_of_the_site_s_accounts() {
            return format!(
                "a {id} part, and the site keeps no accounts of its own: add accounts on this site in Backend \u{203a} Sign-in before publishing"
            );
        }
        format!("a {id} part, and the site has no way to sign in: add one in Backend \u{203a} Sign-in before publishing")
    }
}

/// What stands round an element, as far as a part cares.
#[derive(Clone, Copy, Default)]
struct Round {
    repeat: bool,
    /// A box that is closed until it is opened.
    details: bool,
    /// A question for the client: neither it nor what it holds is published.
    asked: bool,
}

/// Every part of `page` with its path, in document order, and what stands round it.
fn parts(page: &Page) -> impl Iterator<Item = (Vec<usize>, ServedPart, Round)> {
    let mut todo: Vec<(Vec<usize>, &Element, Round)> = page.body.iter().enumerate().rev().map(|(i, e)| (vec![i], e, Round::default())).collect();
    std::iter::from_fn(move || {
        while let Some((path, el, mut round)) = todo.pop() {
            round.asked |= matches!(el.review, Some(ReviewMark::Ask { .. }));
            let inside = Round {
                repeat: round.repeat || matches!(el.tag, Tag::Repeat { .. }),
                details: round.details || matches!(el.tag, Tag::Details),
                ..round
            };
            for (i, child) in el.children.iter().enumerate().rev() {
                let mut at = path.clone();
                at.push(i);
                todo.push((at, child, inside));
            }
            if let Tag::Served { part } = el.tag {
                return Some((path, part, round));
            }
        }
        None
    })
}

/// Every part of `page` with its path, but for those in a question for the client, which aren't published.
pub fn served_parts(page: &Page) -> Vec<(Vec<usize>, ServedPart)> {
    parts(page).filter(|(.., round)| !round.asked).map(|(path, part, _)| (path, part)).collect()
}

fn has_code(page: &Page) -> bool {
    let mut todo: Vec<&Element> = page.body.iter().collect();
    while let Some(el) = todo.pop() {
        if matches!(el.tag, Tag::Island { .. }) {
            return true;
        }
        todo.extend(&el.children);
    }
    page.code.is_some()
}

/// Judges where the parts of a site stand (see the module's list); the first break is returned. Run by [`crate::backend_ok`].
pub fn served_ok(site: &Site) -> Result<(), BackendError> {
    for page in &site.pages {
        let mut seen = Vec::new();
        for (_, part, round) in parts(page) {
            let fail = |why: &str| Err(BackendError { place: format!("page {:?}", page.slug), why: format!("the {} part {why}", part.id()) });
            if round.repeat {
                return fail("stands inside a repeat, and a page has it only once: put it before or after the rows");
            }
            if round.details {
                return fail("stands in a box that opens and closes, and what it answers would be out of sight: put it outside the box");
            }
            if page.item.is_some() {
                return fail("stands on a page that shows one row of the site's data: put it on a page of its own");
            }
            if seen.contains(&part) {
                return fail("is on the page twice: remove one of them");
            }
            if part.is_before_sign_in() && !page.access.is_anyone() {
                return fail("is on a page for signed-in people only, whom nobody could join: let anyone see the page");
            }
            if part.has_secrets() && has_code(page) {
                return fail("is on a page that also holds code, which could read a password as it is typed: put it on a page without any");
            }
            seen.push(part);
        }
    }
    Ok(())
}

/// The first part that can't be published yet: its page, and why. Not part of [`crate::backend_ok`], as [`crate::sign_out_ok`] isn't: export runs
/// it, and the editor reports it as a problem.
pub fn served_fault(site: &Site) -> Result<(), BackendError> {
    for page in &site.pages {
        if let Some((_, part, _)) = parts(page).find(|(_, part, _)| !part.works_on(site)) {
            return Err(BackendError { place: format!("page {:?}", page.slug), why: format!("the page has {}", part.needs()) });
        }
    }
    Ok(())
}
