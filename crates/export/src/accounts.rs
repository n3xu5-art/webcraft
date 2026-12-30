//! The words and fields of the parts for a site's own accounts (WC-36, `docs/design.md` §48.5), as [`Block`]s for [`crate::served`] to write. They
//! are here and not in `serve`, which alone knows whether a password is right, so that the page the rating run reads and the example on the
//! editor's canvas are the form that a visitor gets.

use std::collections::HashMap;

use webcraft_model::SignUp;

use crate::served::{Block, Code, Field, Form};

/// Where the forms are sent: each to its own name under this.
const TO: &str = "/_webcraft/auth/local/";
const SESSIONS: &str = "/_webcraft/auth/sessions";

/// What every form of a page carries, and what comes back in it.
pub struct Sent<'a> {
    pub token: &'a str,
    pub next: &'a str,
    /// The page of the site it stands on, if it isn't a plain one of `serve`'s own.
    pub page: Option<&'a str>,
    /// What was typed the last time, by the names of the fields.
    pub typed: Option<&'a HashMap<String, String>>,
    /// The name of whoever is signed in, for a form about their account.
    pub who: Option<&'a str>,
    /// Who may make an account.
    pub sign_up: SignUp,
    /// The address of the form of this name, which is a part's ([`webcraft_model::ServedPart::id`]).
    pub leads: &'a (dyn Fn(&str) -> String + Sync),
}

/// What to do about each field at fault, by its name.
pub type Wrong = [(&'static str, String)];

impl Sent<'_> {
    fn typed(&self, field: &str) -> &str {
        self.typed.and_then(|t| t.get(field)).map_or("", String::as_str)
    }

    fn form(&self, id: &str, note: Option<&str>, mut fields: Vec<Field>, wrong: &Wrong, button: &str) -> Block {
        let mut hidden = vec![("t".to_owned(), self.token.to_owned()), ("next".to_owned(), self.next.to_owned())];
        hidden.extend(self.page.map(|p| ("page".to_owned(), p.to_owned())));
        for field in &mut fields {
            field.error = wrong.iter().find(|(name, _)| *name == field.name).map(|(_, why)| why.clone());
        }
        Block::Form(Form {
            id: id.to_owned(),
            action: format!("{TO}{id}"),
            hidden,
            note: note.map(str::to_owned),
            fields,
            button: button.to_owned(),
            of_a_list: false,
        })
    }

    /// A link to the form `to`, unless it stands on this very page.
    fn way(&self, to: &str, words: &str) -> Option<(String, String)> {
        let address = (self.leads)(to);
        let here =
            self.page.is_some_and(|p| address.split('?').next().and_then(|a| a.strip_prefix('/')).and_then(|a| a.strip_suffix(".html")) == Some(p));
        (!here).then(|| (address, words.to_owned()))
    }

    /// The name of whoever is signed in, to read and not to change: a password manager keeps the new password under it.
    fn whose(&self) -> Vec<Field> {
        self.who.map(|who| Field::text("name", "Name", "username", who).fixed()).into_iter().collect()
    }

    /// The links under a form: to the other things a person may have come for.
    fn links(&self, but: &str) -> Block {
        let make = match self.sign_up {
            SignUp::Open => "Make an account",
            SignUp::Invite | SignUp::Closed => "Make an account with a code",
        };
        let all = [("sign-in", "Sign in"), ("sign-up", make), ("recover", "I lost my password")];
        let mut out: Vec<_> = all.into_iter().filter(|(to, _)| *to != but).filter_map(|(to, words)| self.way(to, words)).collect();
        if self.page.is_none() {
            out.push(back());
        }
        Block::Links(out)
    }
}

fn back() -> (String, String) {
    ("/".to_owned(), "Back to the site".to_owned())
}

/// What someone is told who signs in with another provider, where a part is about a password.
pub const ELSEWHERE: &str = "You sign in through another service, so this site has no password of yours.";

const PASSWORD_HINT: &str = "At least 12 characters. A few words in a row are easy to remember.";
const CODE_HINT: &str = "Capital or small letters, with or without the hyphens.";

pub fn sign_in(sent: &Sent<'_>, note: Option<&str>) -> Vec<Block> {
    let fields = vec![Field::text("name", "Name", "username", sent.typed("name")), Field::password("password", "Password", "current-password")];
    vec![sent.form("sign-in", note, fields, &[], "Sign in"), sent.links("sign-in")]
}

pub fn sign_up(sent: &Sent<'_>, note: Option<&str>, wrong: &Wrong) -> Vec<Block> {
    let mut fields = vec![
        Field::text("name", "Name", "username", sent.typed("name")).hint("3 to 32 of a to z, 0 to 9, _ and -"),
        Field::password("password", "Password", "new-password").hint(PASSWORD_HINT),
        Field::password("again", "The password again", "new-password"),
    ];
    if sent.sign_up != SignUp::Open {
        fields.push(Field::text("code", "Your code", "off", sent.typed("code")).hint(CODE_HINT));
    }
    let warning = "There is no email here. When the account is made you'll be shown a recovery code once. Keep it somewhere safe: if you lose both \
                   your password and that code, the account can't be got back.";
    vec![Block::Say(warning.to_owned()), sent.form("sign-up", note, fields, wrong, "Make the account"), sent.links("sign-up")]
}

pub fn recover(sent: &Sent<'_>, note: Option<&str>, wrong: &Wrong) -> Vec<Block> {
    let fields = vec![
        Field::text("name", "Name", "username", sent.typed("name")),
        Field::text("code", "Recovery code", "off", sent.typed("code")).hint(CODE_HINT),
        Field::password("password", "A new password", "new-password").hint(PASSWORD_HINT),
        Field::password("again", "The new password again", "new-password"),
    ];
    vec![sent.form("recover", note, fields, wrong, "Set the new password"), sent.links("recover")]
}

pub fn password(sent: &Sent<'_>, note: Option<&str>, wrong: &Wrong) -> Vec<Block> {
    let words = "You get a new recovery code with the new password, and every other place where you are signed in is signed out.";
    let mut fields = sent.whose();
    fields.extend([
        Field::password("current", "Your password now", "current-password"),
        Field::password("password", "A new password", "new-password").hint(PASSWORD_HINT),
        Field::password("again", "The new password again", "new-password"),
    ]);
    let mut links: Vec<_> = sent.way("recovery-code", "Make a new recovery code only").into_iter().collect();
    links.extend(sent.page.is_none().then(back));
    vec![Block::Say(words.to_owned()), sent.form("password", note, fields, wrong, "Change it"), Block::Links(links)]
}

pub fn recovery_code(sent: &Sent<'_>, note: Option<&str>, wrong: &Wrong) -> Vec<Block> {
    let words = "Lost your recovery code, or did someone see it? Make a new one. The old one stops working at once, and the new one is shown once.";
    let mut fields = sent.whose();
    fields.push(Field::password("current", "Your password", "current-password"));
    let mut links: Vec<_> = sent.way("password", "Change your password").into_iter().collect();
    links.extend(sent.page.is_none().then(back));
    vec![Block::Say(words.to_owned()), sent.form("recovery-code", note, fields, wrong, "Make a new code"), Block::Links(links)]
}

/// A place where a person is signed in, as far as the site knows it: by its days.
pub struct Place {
    /// What names it in the form that signs it out: useful to this person alone. `None` for the one that asks.
    pub handle: Option<String>,
    /// The days, in the site's language, on which the person signed in there and last used it.
    pub since: String,
    pub used: String,
    /// The provider they signed in with, on a site with more than one.
    pub with: Option<String>,
}

/// What a form of [`sessions`] ends in place of one handle.
pub const OTHERS: &str = "others";

/// The places where a person is signed in, the one that asks first. `kept` is whether the site itself keeps their password.
pub fn sessions(sent: &Sent<'_>, places: &[Place], kept: bool) -> Vec<Block> {
    let form = |id: String, end: &str, button: &str| {
        let Block::Form(form) = sent.form("sessions", None, Vec::new(), &[], button) else { return Form::default() };
        let mut hidden = form.hidden;
        hidden.push(("end".to_owned(), end.to_owned()));
        Form { id, action: SESSIONS.to_owned(), hidden, ..form }
    };
    let what =
        "The list shows days only, because the site doesn't keep which device, browser or network it was. One browser can be in it more than once.";
    let then = if kept {
        "If you don't know one of these places, sign out there, and then change your password."
    } else {
        "If you don't know one of these places, sign out there, and at the service that you sign in with too: from there, someone can come back."
    };
    let each = places
        .iter()
        .enumerate()
        .map(|(n, place)| {
            let with = place.with.as_ref().map(|with| format!(" with {with}")).unwrap_or_default();
            let here = if place.handle.is_none() { "Here, where you are now.".to_owned() } else { format!("Place {}.", n + 1) };
            let words = format!("{here} Signed in on {}{with}, last used on {}.", place.since, place.used);
            let form = place.handle.as_ref().map(|handle| Form { of_a_list: true, ..form(format!("sessions-{n}"), handle, "Sign out there") });
            (words, form)
        })
        .collect();
    let mut out = vec![Block::Say(what.to_owned()), Block::Say(then.to_owned()), Block::Each(each)];
    if places.iter().any(|p| p.handle.is_some()) {
        out.push(Block::Form(form("sessions-others".to_owned(), OTHERS, "Sign out everywhere but here")));
    } else {
        out.push(Block::Say("You are signed in nowhere else.".to_owned()));
    }
    let links: Vec<_> = sent.page.is_none().then(back).into_iter().collect();
    if !links.is_empty() {
        out.push(Block::Links(links));
    }
    out
}

/// What shows the recovery code of the account `name` at `site`, once, on the way to `next`.
pub fn code(site: &str, name: &str, code: &str, next: &str) -> Vec<Block> {
    let words = "Write it down or keep it in a password manager. It is shown only now. With it you can set a new password if you forget yours; \
                 without both, the account can't be got back.";
    vec![
        Block::Code(Code {
            id: "recovery-code".to_owned(),
            label: format!("The recovery code of {name}"),
            code: code.to_owned(),
            about: format!("Recovery code of {name} at {site}:"),
            file: "recovery-code.txt".to_owned(),
        }),
        Block::Say(words.to_owned()),
        Block::Links(vec![(next.to_owned(), "I've kept it. Go on".to_owned())]),
    ]
}
