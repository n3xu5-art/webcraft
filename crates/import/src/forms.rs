//! Forms read from HTML (WC-13a): `form`, `label`, `input`, `textarea`, `select`, `option` and the submit button, and the
//! repair that leaves what is read obeying the model's rules for them (`webcraft_model::forms_ok`).
//!
//! Each element is read into a tag whose fields the model accepts, or, when a field can't be kept, the field is left out
//! and the report says so; an element that can't be a tag at all (an `input` of a type the model doesn't have, a field with
//! no usable name) is left out and what it holds stays. [`repair`] then makes the references between elements hold: an id
//! used twice keeps its first, a `for` that names no control of its form is dropped, a name two controls may not share is
//! made another.

use std::collections::{BTreeMap, BTreeSet};

use webcraft_htmlread::Element as HtmlEl;
use webcraft_model::{
    Element, InputFields, InputKind, MAX_IDENT_CHARS, MAX_PLACEHOLDER_CHARS, MAX_VALUE_CHARS, Tag, action_ok, ident_ok, input_error, option_error,
};

use crate::report::Report;

/// What is said about an element read: the thing, and why it wasn't kept as it was.
pub(crate) type Say<'a> = &'a mut dyn FnMut(String, &str);

/// The tag an HTML element is, when it is one of the form elements; `None` for any other. `in_form` says whether a `form` is
/// above it, which decides what a `button` without a type is (a submit button inside a form, as HTML reads it).
pub(crate) fn read(el: &HtmlEl, in_form: bool, say: Say<'_>) -> Option<Result<Tag, String>> {
    match el.name.as_str() {
        "form" => Some(Ok(form(el, say))),
        "label" => Some(Ok(label(el, say))),
        "input" => input(el, say),
        "textarea" => textarea(el, say),
        "select" => select(el, say),
        "option" => option(el, say),
        "button" => {
            let submit = match el.attr("type") {
                Some(t) => t.eq_ignore_ascii_case("submit"),
                None => in_form,
            };
            if !submit {
                return None;
            }
            if in_form {
                Some(Ok(Tag::Submit))
            } else {
                say("the submit button".to_owned(), "it is outside any form, so it sends nothing; it was kept as a plain button");
                None
            }
        }
        "optgroup" => Some(Err("WebCraft has no groups of choices; the choices stay in the list".to_owned())),
        _ => None,
    }
}

/// The button of a sign-out form, when `el` is exactly the form export writes for the `SignOut` element: a `form` that posts to
/// `/_webcraft/auth/sign-out` with one `button` of type `submit` in it and nothing else (only a layer name is the importer's own).
/// Anything that differs is a form as any other.
pub(crate) fn sign_out_button(el: &HtmlEl) -> Option<&HtmlEl> {
    if el.name != "form" || el.attr("method") != Some("post") || el.attr("action") != Some(webcraft_export::SIGN_OUT_PATH) {
        return None;
    }
    if !el.attrs.iter().all(|(n, _)| matches!(n.as_str(), "method" | "action") || n == crate::page::NAME_ATTR) {
        return None;
    }
    let mut buttons = Vec::new();
    for node in &el.children {
        match node {
            webcraft_htmlread::Node::Element(e) => buttons.push(e),
            webcraft_htmlread::Node::Text(t) if t.trim().is_empty() => {}
            webcraft_htmlread::Node::Text(_) => return None,
        }
    }
    match buttons.as_slice() {
        [button] if button.name == "button" && button.attr("type") == Some("submit") => Some(button),
        _ => None,
    }
}

fn form(el: &HtmlEl, say: Say<'_>) -> Tag {
    let method = el.attr("method").map(str::trim);
    if !method.is_some_and(|m| m.eq_ignore_ascii_case("post")) {
        let what = method.map_or("the form's method".to_owned(), |m| format!("the method {m:?}"));
        say(what, "WebCraft forms post, so this one does; a form that gets would need its own address");
    }
    let action = match el.attr("action") {
        None | Some("") => String::new(),
        Some(a) => match action_ok(a) {
            Ok(()) => a.to_owned(),
            Err(why) => {
                say(format!("the form's action {a:?}"), &format!("{why}; the action was left empty"));
                String::new()
            }
        },
    };
    Tag::Form { action, flow: None }
}

fn label(el: &HtmlEl, say: Say<'_>) -> Tag {
    let control = el.attr("for").and_then(|f| match ident_ok("id", f) {
        Ok(()) => Some(f.to_owned()),
        Err(why) => {
            say(format!("the label's `for` {f:?}"), &format!("{why}; the label points at nothing"));
            None
        }
    });
    Tag::Label { control }
}

/// An id, kept if the model takes it.
fn id_of(el: &HtmlEl, say: Say<'_>) -> Option<String> {
    let id = el.attr("id")?;
    match ident_ok("id", id) {
        Ok(()) => Some(id.to_owned()),
        Err(why) => {
            say(format!("the id {id:?}"), &format!("{why}; it was left out"));
            None
        }
    }
}

/// A name the model takes, or why the element can't be kept.
fn name_of(el: &HtmlEl, what: &str) -> Result<String, String> {
    let Some(name) = el.attr("name") else {
        return Err(format!("{what} needs a `name`: it is what the form sends it as"));
    };
    ident_ok("name", name).map(|()| name.to_owned()).map_err(|why| format!("{what} was left out: {why}"))
}

fn input(el: &HtmlEl, say: Say<'_>) -> Option<Result<Tag, String>> {
    let word = el.attr("type").map(str::trim).filter(|t| !t.is_empty()).unwrap_or("text");
    if word.eq_ignore_ascii_case("submit") {
        return Some(Ok(Tag::Submit));
    }
    // The model's file is a picture: a field that asks for anything else has nothing to be.
    let asks = el.attr("accept").unwrap_or_default();
    let picture = asks.split(',').all(|kind| kind.trim().to_ascii_lowercase().starts_with("image/"));
    let Some(kind) = InputKind::from_html(word).filter(|k| *k != InputKind::Picture || picture) else {
        return Some(Err(format!("WebCraft has no `{word}` field")));
    };
    let name = match name_of(el, "a field") {
        Ok(n) => n,
        Err(why) => return Some(Err(why)),
    };
    let id = if kind.is_visible() { id_of(el, say) } else { None };
    let required = el.attr("required").is_some() && kind.is_visible();
    // Each optional field is tried alone, with a value where the kind must have one; one the model can't keep is left out, and
    // the report says why.
    let base = matches!(kind, InputKind::Radio | InputKind::Hidden).then_some("x");
    let probe = |placeholder: Option<&str>, value: Option<&str>, min: Option<&str>, max: Option<&str>| {
        input_error(&InputFields { kind, name: &name, id: None, required: false, placeholder, value: value.or(base), min, max, from: None })
    };
    let placeholder = keep(say, "placeholder", el.attr("placeholder"), el.attr("placeholder").and_then(|p| probe(Some(p), None, None, None)));
    let min = keep(say, "smallest", el.attr("min"), el.attr("min").and_then(|v| probe(None, None, Some(v), None)));
    let mut max = keep(say, "largest", el.attr("max"), el.attr("max").and_then(|v| probe(None, None, None, Some(v))));
    if let (Some(lo), Some(hi)) = (&min, &max)
        && probe(None, None, Some(lo), Some(hi)).is_some()
    {
        say(format!("the largest {hi:?}"), "it is under the smallest; it was left out");
        max = None;
    }
    let value = match (kind, el.attr("value")) {
        // HTML sends "on" for a radio with no value.
        (InputKind::Radio, None) => Some("on".to_owned()),
        (InputKind::Hidden, None) => return Some(Err("a hidden field needs a `value`: it is what the form sends".to_owned())),
        (InputKind::Radio | InputKind::Hidden, Some(v)) => match probe(None, Some(v), None, None) {
            None => Some(v.to_owned()),
            Some(why) => return Some(Err(format!("a {} field can't be kept: {why}", kind.html()))),
        },
        (_, v) => keep(say, "starting value", v, v.and_then(|v| probe(None, Some(v), None, None))),
    };
    Some(Ok(Tag::Input { kind, name, id, required, placeholder, value, min, max, from: None }))
}

/// `text` when `why` (the model's refusal of it) is `None`; otherwise nothing, and the report says why it was left out.
fn keep(say: Say<'_>, what: &str, text: Option<&str>, why: Option<String>) -> Option<String> {
    match (text, why) {
        (Some(t), None) => Some(t.to_owned()),
        (Some(t), Some(why)) => {
            say(format!("the {what} {t:?}"), &format!("{why}; it was left out"));
            None
        }
        (None, _) => None,
    }
}

fn textarea(el: &HtmlEl, say: Say<'_>) -> Option<Result<Tag, String>> {
    let name = match name_of(el, "a text area") {
        Ok(n) => n,
        Err(why) => return Some(Err(why)),
    };
    let id = id_of(el, say);
    let required = el.attr("required").is_some();
    let placeholder = el.attr("placeholder").and_then(|p| {
        let one_line = !p.chars().any(char::is_control) && p.chars().count() <= MAX_PLACEHOLDER_CHARS;
        if !one_line {
            say("the placeholder".to_owned(), "a placeholder is one short line; it was left out");
        }
        one_line.then(|| p.to_owned())
    });
    // Its starting text is read when the element's text is (`page.rs`), where it is not folded into one line.
    Some(Ok(Tag::Textarea { name, id, required, placeholder, value: None, from: None }))
}

fn select(el: &HtmlEl, say: Say<'_>) -> Option<Result<Tag, String>> {
    let name = match name_of(el, "a choice list") {
        Ok(n) => n,
        Err(why) => return Some(Err(why)),
    };
    let id = id_of(el, say);
    if el.attr("multiple").is_some() {
        say("the choice list's `multiple`".to_owned(), "WebCraft's choice lists take one choice");
    }
    Some(Ok(Tag::Select { name, id, required: el.attr("required").is_some(), from: None, rows: None }))
}

fn option(el: &HtmlEl, say: Say<'_>) -> Option<Result<Tag, String>> {
    // HTML sends the words when there is no value.
    let words: String = collapse(&text_of(el)).unwrap_or_default();
    let value = el.attr("value").map(str::to_owned).unwrap_or_else(|| words.clone());
    let value = clean(&value).chars().take(MAX_VALUE_CHARS).collect::<String>();
    if value.is_empty() && words.is_empty() {
        say("a choice with no value and no words".to_owned(), "there is nothing to send or to show; it was left out");
        return Some(Err("a choice needs words to show".to_owned()));
    }
    Some(Ok(Tag::SelectOption { value }))
}

fn text_of(el: &HtmlEl) -> String {
    let mut out = String::new();
    let mut todo: Vec<&webcraft_htmlread::Node> = el.children.iter().rev().collect();
    while let Some(node) = todo.pop() {
        match node {
            webcraft_htmlread::Node::Text(t) => out.push_str(t),
            webcraft_htmlread::Node::Element(e) => todo.extend(e.children.iter().rev()),
        }
    }
    out
}

fn collapse(text: &str) -> Option<String> {
    let words: Vec<&str> = text.split(|c: char| c.is_ascii_whitespace()).filter(|w| !w.is_empty()).collect();
    if words.is_empty() { None } else { Some(words.join(" ")) }
}

/// One line of plain text: control characters dropped, runs of white space one space, no space at either end.
fn clean(text: &str) -> String {
    let kept: String = text.chars().filter(|c| !c.is_control() || c.is_whitespace()).collect();
    kept.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A text area's starting text as the model keeps it: one line break in the file's way is one `\n`, no leading line break (HTML
/// drops the first, and the model's rule drops the rest), no control characters, at most the longest value.
pub(crate) fn textarea_value(raw: &str) -> Option<String> {
    let text = raw.replace("\r\n", "\n").replace('\r', "\n");
    let text: String = text.chars().filter(|c| !c.is_control() || *c == '\n').collect();
    let text: String = text.trim_start_matches('\n').chars().take(MAX_VALUE_CHARS).collect();
    (!text.is_empty()).then_some(text)
}

/// Where an element is, for the report.
type Path = Vec<usize>;

/// What is to be done to the element at a path.
enum Fix {
    DropId,
    DropFor,
    Rename(String),
    Words(String),
    Value(String),
}

struct Control {
    path: Path,
    scope: usize,
    name: String,
    kind: Option<InputKind>,
    value: String,
}

/// Makes the forms of a page obey `webcraft_model::forms_ok`, saying what it changed.
pub(crate) fn repair(file: &str, body: &mut [Element], report: &mut Report) {
    let mut fixes: Vec<(Path, Fix, String, String)> = Vec::new();
    let mut ids: BTreeSet<String> = BTreeSet::new();
    let mut controls: Vec<Control> = Vec::new();
    let mut labelable: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
    let mut labels: Vec<(Path, usize, String, bool)> = Vec::new();
    let mut forms = 0usize;
    let mut todo: Vec<(&Element, Path, Option<usize>)> = body.iter().enumerate().rev().map(|(i, e)| (e, vec![i], None)).collect();
    while let Some((el, path, scope)) = todo.pop() {
        let mut here = scope;
        if matches!(el.tag, Tag::Form { .. }) {
            forms = forms.saturating_add(1);
            here = Some(forms);
        }
        let id = match &el.tag {
            Tag::Input { id, .. } | Tag::Textarea { id, .. } | Tag::Select { id, .. } => id.as_deref(),
            _ => None,
        };
        let mut kept_id = None;
        if let Some(id) = id {
            if ids.insert(id.to_owned()) {
                kept_id = Some(id);
            } else {
                fixes.push((
                    path.clone(),
                    Fix::DropId,
                    format!("the id {id:?}"),
                    "another control of the page has this id, and a label points at one by its id; it was left out".to_owned(),
                ));
            }
        }
        if let Some(s) = here {
            if let Some(id) = kept_id {
                labelable.entry(s).or_default().insert(id.to_owned());
            }
            match &el.tag {
                Tag::Label { control: Some(c) } => {
                    labels.push((
                        path.clone(),
                        s,
                        c.clone(),
                        el.children.iter().any(|k| matches!(k.tag, Tag::Input { .. } | Tag::Textarea { .. } | Tag::Select { .. })),
                    ));
                }
                Tag::Input { kind, name, value, .. } => {
                    let value = match kind {
                        InputKind::Checkbox => value.clone().unwrap_or_else(|| "on".to_owned()),
                        _ => value.clone().unwrap_or_default(),
                    };
                    controls.push(Control { path: path.clone(), scope: s, name: name.clone(), kind: Some(*kind), value });
                }
                Tag::Textarea { name, .. } | Tag::Select { name, .. } => {
                    controls.push(Control { path: path.clone(), scope: s, name: name.clone(), kind: None, value: String::new() });
                }
                _ => {}
            }
        }
        // An empty value is no choice made, and only the first choice can be that.
        if let (Tag::SelectOption { value }, Some(words)) = (&el.tag, &el.text)
            && value.is_empty()
            && path.last().is_some_and(|at| *at > 0)
        {
            fixes.push((
                path.clone(),
                Fix::Value(clean(words).chars().take(MAX_VALUE_CHARS).collect()),
                format!("the empty value of the choice {words:?}"),
                "only the first choice of a list may have none; it sends its words".to_owned(),
            ));
        }
        if let Tag::SelectOption { value } = &el.tag
            && option_error(value, el.text.as_deref()).is_some()
        {
            let words = el.text.as_deref().map(clean).filter(|t| !t.is_empty()).unwrap_or_else(|| value.clone());
            fixes.push((
                path.clone(),
                Fix::Words(words),
                "the words of a choice".to_owned(),
                "they are one line with no space at either end; they were tidied".to_owned(),
            ));
        }
        for (i, kid) in el.children.iter().enumerate().rev() {
            let mut p = path.clone();
            p.push(i);
            todo.push((kid, p, here));
        }
    }
    for (path, scope, target, wraps) in labels {
        let found = labelable.get(&scope).is_some_and(|set| set.contains(&target));
        if wraps || !found {
            let why = if wraps {
                "it wraps its control already".to_owned()
            } else {
                format!("no field, text area or choice list of its form has the id {target:?}")
            };
            fixes.push((path, Fix::DropFor, format!("a label's `for` {target:?}"), format!("{why}; the label points at nothing")));
        }
    }
    // Names: radios, or checkboxes, with different values may share one; anything else is made another.
    let all: BTreeSet<String> = controls.iter().map(|c| c.name.clone()).collect();
    let mut taken = all.clone();
    let mut groups: BTreeMap<(usize, String), (Option<InputKind>, BTreeSet<String>)> = BTreeMap::new();
    for c in controls {
        match groups.get_mut(&(c.scope, c.name.clone())) {
            None => {
                groups.insert((c.scope, c.name.clone()), (c.kind, BTreeSet::from([c.value])));
            }
            Some((kind, values)) => {
                let groupable = matches!(c.kind, Some(InputKind::Radio | InputKind::Checkbox)) && c.kind == *kind;
                if groupable && values.insert(c.value.clone()) {
                    continue;
                }
                let mut n = 2usize;
                let other = loop {
                    let suffix = format!("-{n}");
                    let stem: String = c.name.chars().take(MAX_IDENT_CHARS.saturating_sub(suffix.len())).collect();
                    let candidate = format!("{stem}{suffix}");
                    if !taken.contains(&candidate) {
                        break candidate;
                    }
                    n = n.saturating_add(1);
                };
                taken.insert(other.clone());
                fixes.push((
                    c.path,
                    Fix::Rename(other),
                    format!("the name {:?}", c.name),
                    "another control of its form has it, and only radios, or only checkboxes, with a value each may share one; it was given another"
                        .to_owned(),
                ));
            }
        }
    }
    for (path, fix, what, why) in fixes {
        let Some(el) = at_mut(body, &path) else { continue };
        match (fix, &mut el.tag) {
            (Fix::DropId, Tag::Input { id, .. } | Tag::Textarea { id, .. } | Tag::Select { id, .. }) => *id = None,
            (Fix::DropFor, Tag::Label { control }) => *control = None,
            (Fix::Rename(to), Tag::Input { name, .. } | Tag::Textarea { name, .. } | Tag::Select { name, .. }) => *name = to,
            (Fix::Words(words), Tag::SelectOption { .. }) => el.text = Some(words),
            (Fix::Value(to), Tag::SelectOption { value }) => *value = to,
            _ => continue,
        }
        report.add(file, &path, what, why);
    }
}

fn at_mut<'a>(body: &'a mut [Element], path: &[usize]) -> Option<&'a mut Element> {
    let (first, rest) = path.split_first()?;
    let mut el = body.get_mut(*first)?;
    for i in rest {
        el = el.children.get_mut(*i)?;
    }
    Some(el)
}
