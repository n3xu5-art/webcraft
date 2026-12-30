//! The words and fields of the parts for a site's own accounts (WC-36, `docs/design.md` §48.5), as [`Block`]s for [`crate::served`] to write. They
//! are here and not in `serve`, which alone knows whether a password is right, so that the page the rating run reads and the example on the
//! editor's canvas are the form that a visitor gets.

use std::collections::HashMap;

use webcraft_model::SignUp;

use crate::served::{Block, Code, Field, Form};

/// Where the forms are sent: each to its own name under this.
const TO: &str = "/_webcraft/auth/local/";

/// What every form of a page carries, and what comes back in it.
pub struct Sent<'a> {
    pub token: &'a str,
    pub next: &'a str,
    /// The page of the site it stands on, if it isn't a plain one of `serve`'s own.
    pub page: Option<&'a str>,
    /// What was typed the last time, by the names of the fields.
    pub typed: Option<&'a HashMap<String, String>>,
    /// Who may make an account.
    pub sign_up: SignUp,
    /// The address of the form of this name: `sign-in`, `sign-up` or `recover`.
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
        Block::Form(Form { id: id.to_owned(), action: format!("{TO}{id}"), hidden, note: note.map(str::to_owned), fields, button: button.to_owned() })
    }

    /// The links under a form: to the other things a person may have come for.
    fn links(&self, but: &str) -> Block {
        let make = match self.sign_up {
            SignUp::Open => "Make an account",
            SignUp::Invite | SignUp::Closed => "Make an account with a code",
        };
        let all = [("sign-in", "Sign in"), ("sign-up", make), ("recover", "I lost my password")];
        let mut out: Vec<_> = all.into_iter().filter(|(to, _)| *to != but).map(|(to, words)| ((self.leads)(to), words.to_owned())).collect();
        if self.page.is_none() {
            out.push(back());
        }
        Block::Links(out)
    }
}

fn back() -> (String, String) {
    ("/".to_owned(), "Back to the site".to_owned())
}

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
    let fields = vec![
        Field::password("current", "Your password now", "current-password"),
        Field::password("password", "A new password", "new-password").hint(PASSWORD_HINT),
        Field::password("again", "The new password again", "new-password"),
    ];
    vec![sent.form("password", note, fields, wrong, "Change it"), Block::Links(vec![back()])]
}

/// What shows the recovery code of an account at `site`, once, on the way to `next`.
pub fn code(site: &str, code: &str, next: &str) -> Vec<Block> {
    let words = "Write it down or keep it in a password manager. It is shown only now. With it you can set a new password if you forget yours; \
                 without both, the account can't be got back.";
    vec![
        Block::Code(Code {
            id: "recovery-code".to_owned(),
            label: "Your recovery code".to_owned(),
            code: code.to_owned(),
            about: format!("Recovery code for your account at {site}:"),
            file: "recovery-code.txt".to_owned(),
        }),
        Block::Say(words.to_owned()),
        Block::Links(vec![(next.to_owned(), "I've kept it. Go on".to_owned())]),
    ]
}
