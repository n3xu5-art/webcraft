//! How a part that `serve` draws is written (WC-36, `docs/design.md` §48.1): the one writer for a part on a designer's page, for the plain pages
//! under `/_webcraft/auth/`, and for the page the rating run reads. `serve` decides what is so and gives it as [`Block`]s; this only writes them,
//! with no script, and escapes every value.
//!
//! - **An error** is a sentence beside its field, which names it (`aria-describedby`, `aria-invalid`); the first field with one takes the focus as
//!   the page opens (`autofocus`), so a person with a screen reader hears the field and what to do about it.
//! - **A password never comes back.** [`Field::password`] has no value to give, and none is written for a field of that kind.
//! - **A code** stands in one read-only field, which Tab selects whole, so one copy takes it; a link saves it as a text file, and a list has each
//!   of its characters.

use std::fmt::Write as _;

use craft_html::escape;

/// A piece of a part, in the order a person meets them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    /// A paragraph.
    Say(String),
    /// What was just done: the page opens at it, so that nobody looks for it down a long page.
    Done(String),
    Form(Form),
    /// Links in a list: where each goes, a path on the site, and its words.
    Links(Vec<(String, String)>),
    Code(Code),
    /// Things in a list, each in words, and a form with a button about it if there is something to do.
    Each(Vec<(String, Option<Form>)>),
}

/// A form, posted to a path on the site.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Form {
    /// What the ids of its fields start with, so that two parts on a page have no id in common.
    pub id: String,
    pub action: String,
    /// What it sends that a person doesn't see.
    pub hidden: Vec<(String, String)>,
    /// Why the last try didn't work, when no one field is to blame.
    pub note: Option<String>,
    pub fields: Vec<Field>,
    pub button: String,
    /// Whether its button is one of several with the same words, and the words beside it say which it is about.
    pub of_a_list: bool,
}

/// A field of a [`Form`]. Every one must be filled in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Field {
    pub name: String,
    pub label: String,
    /// What fits here, before a person types it.
    pub hint: Option<String>,
    /// Its `autocomplete`: what a password manager goes by.
    pub autocomplete: String,
    password: bool,
    /// Shown, and not to be changed.
    fixed: bool,
    value: String,
    /// What to do about what was typed.
    pub error: Option<String>,
}

impl Field {
    /// A field whose text comes back when the form does.
    pub fn text(name: &str, label: &str, autocomplete: &str, value: &str) -> Self {
        Self { name: name.into(), label: label.into(), autocomplete: autocomplete.into(), value: value.into(), ..Self::default() }
    }

    /// A field for a password, which starts empty each time.
    pub fn password(name: &str, label: &str, autocomplete: &str) -> Self {
        Self { name: name.into(), label: label.into(), autocomplete: autocomplete.into(), password: true, ..Self::default() }
    }

    /// Shown and not to be changed.
    pub fn fixed(mut self) -> Self {
        self.fixed = true;
        self
    }

    pub fn hint(mut self, hint: &str) -> Self {
        self.hint = Some(hint.into());
        self
    }
}

/// A code that a person keeps, shown once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Code {
    pub id: String,
    pub label: String,
    /// In groups, with a hyphen between two.
    pub code: String,
    /// What the text file says before the code, and the file's name.
    pub about: String,
    pub file: String,
}

/// Whether a part with these blocks says that something went wrong, which the page's title says first.
pub fn has_error(blocks: &[Block]) -> bool {
    blocks.iter().any(|b| matches!(b, Block::Form(f) if f.note.is_some() || f.fields.iter().any(|f| f.error.is_some())))
}

/// `blocks` as lines of HTML, unindented.
pub fn lines(blocks: &[Block]) -> Vec<String> {
    let mut out = Vec::new();
    for block in blocks {
        match block {
            Block::Say(words) => out.push(format!("<p>{}</p>", escape(words))),
            // A page has one autofocus, and a code that is shown once is what to go to.
            Block::Done(words) if blocks.iter().any(|b| matches!(b, Block::Code(_))) => out.push(format!("<p>{}</p>", escape(words))),
            Block::Done(words) => out.push(format!("<p tabindex=\"-1\" autofocus>{}</p>", escape(words))),
            Block::Form(form) => form_lines(form, &mut out),
            Block::Links(links) => {
                out.push("<ul>".to_owned());
                out.extend(links.iter().map(|(to, words)| format!("  <li><a href=\"{}\">{}</a></li>", escape(to), escape(words))));
                out.push("</ul>".to_owned());
            }
            Block::Code(code) => code_lines(code, &mut out),
            Block::Each(things) => {
                out.push("<ul>".to_owned());
                for (words, form) in things {
                    let about = form.as_ref().map(|f| format!(" id=\"{}-about\"", escape(&f.id))).unwrap_or_default();
                    out.push(format!("  <li><p{about}>{}</p>", escape(words)));
                    if let Some(form) = form {
                        let mut lines = Vec::new();
                        form_lines(form, &mut lines);
                        out.extend(lines.into_iter().map(|line| format!("    {line}")));
                    }
                    out.push("  </li>".to_owned());
                }
                out.push("</ul>".to_owned());
            }
        }
    }
    out
}

fn form_lines(form: &Form, out: &mut Vec<String>) {
    out.push(format!("<form method=\"post\" action=\"{}\">", escape(&form.action)));
    for (name, value) in &form.hidden {
        out.push(format!("  <input type=\"hidden\" name=\"{}\" value=\"{}\">", escape(name), escape(value)));
    }
    let note = form.note.as_ref().map(|note| {
        let id = format!("{}-note", form.id);
        out.push(format!("  <p id=\"{}\" role=\"alert\">{}</p>", escape(&id), escape(note)));
        id
    });
    // The first field at fault, or the first of all when the fault is no one field's.
    let first = form.fields.iter().position(|f| f.error.is_some()).or(note.as_ref().and_then(|_| form.fields.iter().position(|f| !f.fixed)));
    for (i, field) in form.fields.iter().enumerate() {
        let id = format!("{}-{}", form.id, field.name);
        let mut about = Vec::new();
        out.push("  <p>".to_owned());
        out.push(format!("    <label for=\"{}\">{}</label><br>", escape(&id), escape(&field.label)));
        if let Some(hint) = &field.hint {
            out.push(format!("    <span id=\"{}-hint\">{}</span><br>", escape(&id), escape(hint)));
            about.push(format!("{id}-hint"));
        }
        if let Some(error) = &field.error {
            out.push(format!("    <strong id=\"{}-error\">Error: {}</strong><br>", escape(&id), escape(error)));
            about.push(format!("{id}-error"));
        }
        if first == Some(i) {
            about.extend(note.clone());
        }
        let mut input = format!(
            "    <input id=\"{}\" name=\"{}\" type=\"{}\" autocomplete=\"{}\" required",
            escape(&id),
            escape(&field.name),
            if field.password { "password" } else { "text" },
            escape(&field.autocomplete)
        );
        if !field.password {
            // Names and codes aren't words to correct.
            input.push_str(" autocapitalize=\"none\" spellcheck=\"false\"");
            if !field.value.is_empty() {
                let _ = write!(input, " value=\"{}\"", escape(&field.value));
            }
        }
        if field.fixed {
            input.push_str(" readonly");
        }
        if field.error.is_some() {
            input.push_str(" aria-invalid=\"true\"");
        }
        if !about.is_empty() {
            let _ = write!(input, " aria-describedby=\"{}\"", escape(&about.join(" ")));
        }
        input.push_str(if first == Some(i) { " autofocus>" } else { ">" });
        out.push(input);
        out.push("  </p>".to_owned());
    }
    // A button that stands for one of several things says which: its words are the same for each.
    let about = if form.of_a_list { format!(" aria-describedby=\"{}-about\"", escape(&form.id)) } else { String::new() };
    out.push(format!("  <p><button type=\"submit\"{about}>{}</button></p>", escape(&form.button)));
    out.push("</form>".to_owned());
}

fn code_lines(code: &Code, out: &mut Vec<String>) {
    let id = escape(&code.id);
    out.push("<p>".to_owned());
    out.push(format!("  <label for=\"{id}\">{}</label><br>", escape(&code.label)));
    out.push(format!(
        "  <input id=\"{id}\" type=\"text\" value=\"{}\" autocomplete=\"off\" spellcheck=\"false\" aria-describedby=\"{id}-about\" data-code readonly autofocus>",
        escape(&code.code)
    ));
    out.push("</p>".to_owned());
    out.push(format!("<p id=\"{id}-about\">It has no letter I, L, O or U. A round character is always a zero.</p>"));
    let mut href = "data:text/plain;charset=utf-8,".to_owned();
    for b in format!("{}\r\n{}\r\n", code.about, code.code).bytes() {
        let _ = if b.is_ascii_alphanumeric() { write!(href, "{}", char::from(b)) } else { write!(href, "%{b:02X}") };
    }
    out.push(format!("<p><a href=\"{href}\" download=\"{}\">Save it as a text file</a></p>", escape(&code.file)));
    out.push("<details>".to_owned());
    out.push("  <summary>Read it one character at a time</summary>".to_owned());
    out.push("  <ol>".to_owned());
    for group in code.code.split('-') {
        let apart: Vec<String> = group.chars().map(String::from).collect();
        out.push(format!("    <li>{}</li>", escape(&apart.join(", "))));
    }
    out.push("  </ol>".to_owned());
    out.push("</details>".to_owned());
}

/// The rules of the parts on a designer's page: fields and buttons big enough to read and press, room between them, and nothing wider than a
/// phone. Colours and letters are the page's, but for a code, whose characters are all as wide so that it fits its field on a phone.
pub const SERVED_RULES: &str = "
[data-served] {
  overflow-wrap: anywhere;
}

[data-served] p, [data-served] ul, [data-served] details {
  margin-block: 16px;
}

[data-served] > :first-child {
  margin-block-start: 0;
}

[data-served] ul {
  padding: 0;
  list-style: none;
}

[data-served] a, [data-served] summary {
  padding-block: 10px;
}

[data-served] a {
  display: inline-block;
}

[data-served] input {
  box-sizing: border-box;
  width: 100%;
  max-width: 24rem;
  margin-block-start: 4px;
}

[data-served] input[data-code] {
  font-family: ui-monospace, monospace;
  font-size: min(1em, 4.2vw);
}
";

#[cfg(test)]
mod tests {
    use super::*;

    const HOSTILE: &str = "\"><script>alert('x')</script>&";

    fn html(blocks: &[Block]) -> String {
        lines(blocks).join("\n")
    }

    fn sign_in() -> Form {
        Form {
            id: "sign-in".into(),
            action: "/in".into(),
            fields: vec![Field::text("name", "Name", "username", "ada"), Field::password("password", "Password", "current-password")],
            button: "Sign in".into(),
            ..Form::default()
        }
    }

    #[test]
    fn every_value_is_text_wherever_it_stands() {
        let h = || HOSTILE.to_owned();
        let mut field = Field::text(HOSTILE, HOSTILE, HOSTILE, HOSTILE).hint(HOSTILE);
        field.error = Some(h());
        let form = Form { id: h(), action: h(), hidden: vec![(h(), h())], note: Some(h()), fields: vec![field], button: h(), of_a_list: true };
        let code = Code { id: h(), label: h(), code: h(), about: h(), file: h() };
        let out = html(&[
            Block::Say(h()),
            Block::Each(vec![(h(), Some(form.clone())), (h(), None)]),
            Block::Form(form),
            Block::Links(vec![(h(), h())]),
            Block::Code(code),
        ]);
        assert!(!out.contains("<script") && !out.contains("\">alert") && !out.contains("('x')"), "{out}");
    }

    #[test]
    fn an_error_is_beside_its_field_and_the_first_one_has_the_focus() {
        let mut form = sign_in();
        assert!(!has_error(&[Block::Form(form.clone())]));
        assert!(!html(&[Block::Form(form.clone())]).contains("autofocus"));
        form.fields[1].error = Some("Type it again.".into());
        let out = html(&[Block::Form(form.clone())]);
        assert!(has_error(&[Block::Form(form)]));
        let wrong = out.lines().find(|l| l.contains("aria-invalid")).expect("the field at fault");
        assert!(wrong.contains("id=\"sign-in-password\"") && wrong.contains("aria-describedby=\"sign-in-password-error\""), "{wrong}");
        assert!(wrong.contains(" autofocus"), "{wrong}");
        assert_eq!(out.matches("autofocus").count(), 1, "{out}");
        assert!(out.contains("<strong id=\"sign-in-password-error\">Error: Type it again.</strong>"), "{out}");
        assert!(out.contains("value=\"ada\""), "the name is kept: {out}");
    }

    #[test]
    fn a_note_belongs_to_the_first_field_when_no_field_is_at_fault() {
        let form = Form { note: Some("They don't match.".into()), ..sign_in() };
        let out = html(&[Block::Form(form)]);
        let first = out.lines().find(|l| l.contains("autofocus")).expect("a field with the focus");
        assert!(first.contains("id=\"sign-in-name\"") && first.contains("aria-describedby=\"sign-in-note\""), "{first}");
        assert!(!out.contains("aria-invalid"), "{out}");
    }

    #[test]
    fn a_code_is_one_field_a_file_and_its_characters() {
        let code = Code { id: "c".into(), label: "Your code".into(), code: "AB12-CD34".into(), about: "For é".into(), file: "code.txt".into() };
        let out = html(&[Block::Code(code)]);
        assert_eq!(out.matches("<input").count(), 1, "one field, never one for each character: {out}");
        assert!(out.contains("value=\"AB12-CD34\"") && out.contains(" readonly"), "{out}");
        assert!(out.contains("href=\"data:text/plain;charset=utf-8,For%20%C3%A9%0D%0AAB12%2DCD34%0D%0A\" download=\"code.txt\""), "{out}");
        assert!(out.contains("<li>A, B, 1, 2</li>") && out.contains("<li>C, D, 3, 4</li>"), "{out}");
    }
}
