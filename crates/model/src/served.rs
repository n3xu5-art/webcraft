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
use crate::seal::sealed_by;
use crate::{Element, Page, Provider, ReviewMark, Site, Tag, form_fields};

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
    /// What a form of the same page sends is sealed, and what that protects.
    Sealed,
    /// [`ServedPart::Sealed`], with the fingerprint of each key.
    SealedKeys,
    /// When the operator last signed the site's canary, and whether that is recent.
    Canary,
}

impl ServedPart {
    /// Every part, in the order a person is offered them.
    pub const ALL: [ServedPart; 9] = [
        ServedPart::SignIn,
        ServedPart::SignUp,
        ServedPart::Recover,
        ServedPart::Password,
        ServedPart::RecoveryCode,
        ServedPart::Sessions,
        ServedPart::Sealed,
        ServedPart::SealedKeys,
        ServedPart::Canary,
    ];

    /// The word that names it in markup, in an address and in the catalogue.
    pub fn id(self) -> &'static str {
        match self {
            ServedPart::SignIn => "sign-in",
            ServedPart::SignUp => "sign-up",
            ServedPart::Recover => "recover",
            ServedPart::Password => "password",
            ServedPart::RecoveryCode => "recovery-code",
            ServedPart::Sessions => "sessions",
            ServedPart::Sealed => "sealed",
            ServedPart::SealedKeys => "sealed-keys",
            ServedPart::Canary => "canary",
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
            ServedPart::Sessions | ServedPart::Sealed | ServedPart::SealedKeys | ServedPart::Canary => false,
        }
    }

    /// Whether it says that what a form sends is sealed.
    pub fn is_about_sealing(self) -> bool {
        matches!(self, ServedPart::Sealed | ServedPart::SealedKeys)
    }

    /// Whether it is about who a person is: signing in, or their account.
    pub fn is_about_signing_in(self) -> bool {
        !self.is_about_sealing() && self != ServedPart::Canary
    }

    /// Whether it is about an account that the site itself keeps, and not about signing in however a person does.
    pub fn is_of_the_site_s_accounts(self) -> bool {
        self.is_about_signing_in() && !matches!(self, ServedPart::SignIn | ServedPart::Sessions)
    }

    /// Why it has nothing to do, or would say what isn't true, on this page of `site`; `None` when it is right there.
    pub fn idle(self, site: &Site, page: &Page) -> Option<Idle> {
        let auth = &site.backend.auth;
        if self.is_about_sealing() {
            return sealed_to(site, page).err();
        }
        if self.is_of_the_site_s_accounts() {
            return (!auth.iter().any(Provider::is_local)).then_some(Idle::NoAccounts);
        }
        (self.is_about_signing_in() && auth.is_empty()).then_some(Idle::NoSignIn)
    }
}

/// Why a part can't be published where it stands ([`ServedPart::idle`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Idle {
    /// The site has no way to sign in.
    NoSignIn,
    /// The site keeps no accounts of its own.
    NoAccounts,
    /// The page has no form.
    NoForm,
    /// A form of the page goes to no flow that seals.
    NotSealed,
    /// A form of the page sends this too, and nothing seals it.
    LeftOut(String),
    /// The flow of a form takes one way or another before it seals, or by what it seals.
    Chooses,
    /// The flow of a form keeps or sends who the person is, beside what it seals.
    KeepsWho,
    /// The page has a part for a password, whose form isn't sealed.
    BesideAccount,
    /// The forms of the page are sealed to more than one list of keys.
    ManyLists,
}

impl Idle {
    /// The sentence about `part` that says so, after the words for where it is.
    pub fn said_of(&self, part: ServedPart) -> String {
        let id = part.id();
        let why = match self {
            Idle::NoSignIn => "the site has no way to sign in: add one in Backend \u{203a} Sign-in before publishing".to_owned(),
            Idle::NoAccounts => {
                "the site keeps no accounts of its own: add accounts on this site in Backend \u{203a} Sign-in before publishing".to_owned()
            }
            Idle::NoForm => "the page has no form: put the part on the page of the form that it is about".to_owned(),
            Idle::NotSealed => "a form of the page isn't sealed: seal what it sends in Backend, or take the part away".to_owned(),
            Idle::LeftOut(field) => {
                format!(
                    "a form of the page sends {field:?}, which isn't sealed: seal it too, or take the part away, since it says that everything is"
                )
            }
            Idle::Chooses => {
                "the flow of a form of the page chooses what to do before it seals, or by what it seals, which can show what was sent: seal first, and choose by nothing \
                 that is sealed, or take the part away"
                    .to_owned()
            }
            Idle::KeepsWho => {
                "the flow of a form of the page keeps or sends who the person is, unsealed: seal that too, or take the part away, since it says that nothing else \
                 is kept"
                    .to_owned()
            }
            Idle::BesideAccount => "the page also has a part for a password, whose form isn't sealed: put them on a page each".to_owned(),
            Idle::ManyLists => "the forms of the page are sealed to different lists of keys: put them on a page each".to_owned(),
        };
        format!("a {id} part, and {why}")
    }
}

/// The list of keys that everything the forms of `page` send is sealed to, or why the page can't say so. A form in a question for the client isn't
/// published, so it isn't looked at.
pub fn sealed_to<'a>(site: &'a Site, page: &'a Page) -> Result<&'a str, Idle> {
    if parts(page).any(|(_, part, _)| part.has_secrets()) {
        return Err(Idle::BesideAccount);
    }
    let mut todo: Vec<&Element> = page.body.iter().collect();
    let mut list = None;
    while let Some(el) = todo.pop() {
        if matches!(el.review, Some(ReviewMark::Ask { .. })) {
            continue;
        }
        todo.extend(&el.children);
        let Tag::Form { flow, .. } = &el.tag else { continue };
        let flow = flow.as_ref().and_then(|id| site.backend.flow(id)).ok_or(Idle::NotSealed)?;
        let (to, sealed) = sealed_by(flow)?;
        if list.is_some_and(|other| other != to) {
            return Err(Idle::ManyLists);
        }
        list = Some(to);
        let sent = form_fields(el).map_err(|_| Idle::NotSealed)?;
        if let Some(out) = sent.iter().find(|f| !sealed.contains(&f.name)) {
            return Err(Idle::LeftOut(out.name.clone()));
        }
    }
    list.ok_or(Idle::NoForm)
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
            if (part.has_secrets() || part.is_about_sealing()) && has_code(page) {
                return fail("is on a page that also holds code, which could read what is typed there: put it on a page without any");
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
        if let Some((part, why)) = parts(page).find_map(|(_, part, round)| part.idle(site, page).filter(|_| !round.asked).map(|why| (part, why))) {
            return Err(BackendError { place: format!("page {:?}", page.slug), why: format!("the page has {}", why.said_of(part)) });
        }
    }
    Ok(())
}
