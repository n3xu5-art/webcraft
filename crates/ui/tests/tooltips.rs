//! Every control in the editor has a hover text. This reads the crate's sources, finds each place that makes a button, a
//! choice, a check box, a field, a number box, a link or a drop-down list, and checks that the statement that makes it also
//! gives it a hover text with `.tip(tr(…))` or `.tip_command(tr(…), …)` (see `src/tips.rs`). A new control fails this test until
//! it has one or is listed below with the reason it needs none.
//!
//! The hover text is also the control's accessible description: the egui fork this builds against sets it in
//! `Response::on_hover_text`, which `tip` calls, and `a_control_has_its_hover_text_as_its_description` below checks that.

use std::path::{Path, PathBuf};

mod common;

use common::{editor, press};
use egui::Key;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_ui::App;

/// What makes a control: the text that starts its constructor.
const CONSTRUCTORS: &[&str] = &[
    "ui.button(",
    "ui.small_button(",
    "ui.checkbox(",
    "ui.radio(",
    "ui.radio_value(",
    "ui.selectable_label(",
    "ui.selectable_value(",
    "ui.toggle_value(",
    "ui.link(",
    "ui.hyperlink_to(",
    "ui.hyperlink(",
    "ui.text_edit_singleline(",
    "ui.text_edit_multiline(",
    "ui.drag_value(",
    "Button::new(",
    "Button::selectable(",
    "TextEdit::singleline(",
    "TextEdit::multiline(",
    "DragValue::new(",
    "Slider::new(",
    "Checkbox::new(",
    "RadioButton::new(",
    "ComboBox::new(",
];

/// What gives a statement a hover text.
const TIPS: &[&str] = &[".tip(", ".tip_command(", ".on_hover_text("];

/// Controls that need no hover text of their own, each with where it is (a file and some text of its statement) and why. An
/// entry that matches nothing fails the test, so the list cannot go stale.
const NEEDS_NONE: &[(&str, &str, &str)] = &[
    (
        "colours.rs",
        "ui.selectable_label(selected == 0",
        "an entry in the colour list, which is named by the colour it is; the list itself has a hover text",
    ),
    (
        "colours.rs",
        "ui.selectable_label(selected == at + offset",
        "an entry in the colour list, which is named by the colour it is; the list itself has a hover text",
    ),
    (
        "colours.rs",
        "ui.selectable_label(selected == custom_at",
        "an entry in the colour list, which is named by the colour it is; the list itself has a hover text",
    ),
    (
        "properties.rs",
        "Button::selectable(i == selected",
        "an entry in the tag list; the list has a hover text, and a tag the part cannot become says why it is greyed out",
    ),
    (
        "properties.rs",
        "TextEdit::multiline(&mut text).desired_rows(rows)",
        "a field built here and added by the `ui.add` below it, whose response has the hover text",
    ),
    ("properties.rs", "TextEdit::singleline(&mut text)", "a field built here and added by the `ui.add` below it, whose response has the hover text"),
    (
        "properties.rs",
        "TextEdit::multiline(&mut text).id(id).font(",
        "the code field, inside a scroll area; the hover text is on the response the scroll area returns",
    ),
    (
        "publish.rs",
        "TextEdit::singleline(value).desired_width(width)",
        "a field built here and added by the `ui.add` below it, whose response has the hover text",
    ),
    ("canvas.rs", "DragValue::new(&mut width)", "the width box, built here and added by the `ui.add` below it, whose response has the hover text"),
    (
        "canvas/text.rs",
        "TextEdit::multiline(&mut editing.text)",
        "the box that edits a part's words on the page, whose response has the hover text just after it is shown",
    ),
    ("code.rs", "TextEdit::multiline(&mut buffer)", "the read-only code view, whose response has the hover text just after it is shown"),
];

/// One control found in a source file.
struct Control {
    file: String,
    line: usize,
    statement: String,
    tipped: bool,
}

/// `src` with the inside of comments and of string and character literals made into spaces, so that what is left is code, and
/// every position and line is where it was.
fn blank(src: &str) -> String {
    let chars: Vec<char> = src.chars().collect();
    let mut out: Vec<char> = chars.clone();
    let mut i = 0;
    let wipe = |out: &mut Vec<char>, from: usize, to: usize| {
        for slot in out.iter_mut().take(to).skip(from) {
            if *slot != '\n' {
                *slot = ' ';
            }
        }
    };
    while i < chars.len() {
        let next = chars.get(i + 1).copied();
        match (chars[i], next) {
            ('/', Some('/')) => {
                let from = i;
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
                wipe(&mut out, from, i);
            }
            ('/', Some('*')) => {
                let from = i;
                i += 2;
                while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                    i += 1;
                }
                i += 2;
                wipe(&mut out, from, i.min(chars.len()));
            }
            ('\'', _) => {
                // A character literal ('x', '\n') or a lifetime ('a).
                let from = i + 1;
                if next == Some('\\') {
                    i += 2;
                    while i < chars.len() && chars[i] != '\'' {
                        i += 1;
                    }
                    wipe(&mut out, from, i);
                    i += 1;
                } else if chars.get(i + 2) == Some(&'\'') {
                    wipe(&mut out, from, i + 2);
                    i += 3;
                } else {
                    i += 1;
                }
            }
            ('"', _) => {
                i += 1;
                let from = i;
                while i < chars.len() && chars[i] != '"' {
                    if chars[i] == '\\' {
                        i += 1;
                    }
                    i += 1;
                }
                wipe(&mut out, from, i.min(chars.len()));
                i += 1;
            }
            _ => i += 1,
        }
    }
    out.into_iter().collect()
}

/// The end of the statement that a constructor at `at` is part of: the next `;`, `{` or `}` that is not inside brackets opened after
/// the constructor, or inside the ones the constructor closes (a statement can start before it).
fn statement_end(code: &[char], at: usize) -> usize {
    let mut depth: i32 = 0;
    let mut i = at;
    while i < code.len() {
        match code[i] {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            '{' if depth > 0 => depth += 1,
            '}' if depth > 0 => depth -= 1,
            ';' | '{' | '}' if depth <= 0 => return i,
            _ => {}
        }
        i += 1;
    }
    code.len()
}

fn controls_in(file: &str, source: &str) -> Vec<Control> {
    // A file's unit tests come last, after `#[cfg(test)]`.
    let source = source.split("\n#[cfg(test)]").next().unwrap_or(source);
    let code: Vec<char> = blank(source).chars().collect();
    let original: Vec<char> = source.chars().collect();
    let text: String = code.iter().collect();
    let mut found = Vec::new();
    for constructor in CONSTRUCTORS {
        let mut from = 0;
        while let Some(offset) = text[from..].find(constructor) {
            let byte = from + offset;
            from = byte + constructor.len();
            // A longer name that ends the same way is not this constructor (`MyButton::new(`).
            if text[..byte].ends_with(|c: char| c.is_alphanumeric() || c == '_') && constructor.starts_with(|c: char| c.is_uppercase()) {
                continue;
            }
            let at = text[..byte].chars().count();
            let end = statement_end(&code, at);
            let statement: String = original[at..end].iter().collect();
            let tipped = TIPS.iter().any(|tip| statement.contains(tip));
            let line = text[..byte].matches('\n').count() + 1;
            found.push(Control { file: file.to_owned(), line, statement, tipped });
        }
    }
    found.sort_by_key(|c| (c.line, c.statement.clone()));
    found.dedup_by(|a, b| a.line == b.line && a.statement == b.statement);
    found
}

fn sources() -> Vec<(String, String)> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut paths = Vec::new();
    walk(&root, &mut paths);
    paths.sort();
    paths
        .into_iter()
        // `tips.rs` makes the hover texts, and `commands.rs` makes menu items, which the platform's menu draws.
        .filter(|p| !p.ends_with("tips.rs") && !p.ends_with("commands.rs"))
        .map(|p| {
            let name = p.strip_prefix(&root).unwrap().to_string_lossy().into_owned();
            (name, std::fs::read_to_string(&p).unwrap())
        })
        .collect()
}

fn all_controls() -> Vec<Control> {
    sources().iter().flat_map(|(name, source)| controls_in(name, source)).collect()
}

fn listed(control: &Control) -> bool {
    NEEDS_NONE.iter().any(|(file, needle, _)| control.file == *file && control.statement.contains(needle))
}

#[test]
fn every_control_has_a_hover_text() {
    let all = all_controls();
    let missing: Vec<String> = all
        .iter()
        .filter(|c| !c.tipped && !listed(c))
        .map(|c| format!("{}:{}: {}", c.file, c.line, c.statement.split_whitespace().collect::<Vec<_>>().join(" ")))
        .collect();
    assert!(
        missing.is_empty(),
        "controls with no hover text: add `.tip(tr(\"what it does\"))` (or `.tip_command` when a command has its shortcut), or list it in NEEDS_NONE with a reason:\n{}",
        missing.join("\n")
    );
    let tipped = all.iter().filter(|c| c.tipped).count();
    println!("{tipped} controls have a hover text and {} are listed as needing none", all.iter().filter(|c| !c.tipped).count());
    assert!(tipped > 100, "the scan finds the controls it should");
}

#[test]
fn the_list_of_controls_that_need_none_has_no_dead_entries() {
    let all = all_controls();
    let dead: Vec<String> = NEEDS_NONE
        .iter()
        .filter(|(file, needle, _)| !all.iter().any(|c| c.file == *file && c.statement.contains(needle) && !c.tipped))
        .map(|(file, needle, _)| format!("{file}: {needle}"))
        .collect();
    assert!(dead.is_empty(), "listed as needing no hover text but not found without one:\n{}", dead.join("\n"));
}

#[test]
fn the_scanner_reads_statements_strings_and_comments() {
    let src = "fn f() {\n    // ui.button(\"in a comment\");\n    let a = ui.button(\"x ; y\").tip(tr(\"Does it.\"));\n    if ui.button(tr(\"b\")).clicked() {\n        let c = ui.add_enabled(true, Button::new(\"c\"))\n            .tip(tr(\"d\"));\n    }\n    let e = ui.add(TextEdit::singleline(&mut s));\n}\n";
    let found = controls_in("x.rs", src);
    let seen: Vec<(usize, bool)> = found.iter().map(|c| (c.line, c.tipped)).collect();
    assert_eq!(seen, [(3, true), (4, false), (5, true), (8, false)]);
}

// ---- The accessible description --------------------------------------------------------------------------------------------

/// The roles of the nodes that a person can act on. A link is left out: the links in the tree of the editor are drawn from the
/// design on the page, which is its content; the editor's own links are in the sources and checked there.
const CONTROL_ROLES: &[Role] =
    &[Role::Button, Role::CheckBox, Role::RadioButton, Role::ComboBox, Role::TextInput, Role::MultilineTextInput, Role::Slider, Role::SpinButton];

/// Controls the accessibility tree shows that have no description of their own, each with where and why. Menu items and the
/// platform's own buttons are not in the roles above; the canvas, the layer tree and the lists publish their own nodes.
const UNDESCRIBED: &[(&str, &str, &str)] = &[];

/// The controls in the tree with no description, as `role: name`, less those in `UNDESCRIBED` for `place`.
fn undescribed(harness: &Harness<'_, App>, place: &str) -> Vec<String> {
    harness
        .root()
        .children_recursive()
        .filter(|n| CONTROL_ROLES.contains(&n.accesskit_node().role()))
        .filter(|n| n.accesskit_node().description().is_none_or(|d| d.trim().is_empty()))
        .map(|n| format!("{:?}: {}", n.accesskit_node().role(), n.accesskit_node().label().unwrap_or_default()))
        .filter(|text| !UNDESCRIBED.iter().any(|(at, name, _)| *at == place && text.ends_with(name)))
        .collect()
}

/// Opens an item of a menu from the keyboard: F10, Right to the menu, Down, then the item.
fn open_menu_item(harness: &mut Harness<'_, App>, menu: usize, item: &str) {
    press(harness, Key::F10);
    for _ in 0..menu {
        press(harness, Key::ArrowRight);
    }
    press(harness, Key::ArrowDown);
    harness.get_by_role_and_label(Role::MenuItem, item).click();
    harness.run();
}

const EDIT: usize = 1;
const SITE: usize = 3;

#[test]
fn a_control_has_its_hover_text_as_its_description() {
    let (mut harness, _log) = editor();
    open_menu_item(&mut harness, EDIT, "Preferences…");
    let allow = harness.get_by_role_and_label(Role::CheckBox, "Let agents use this window");
    assert_eq!(allow.accesskit_node().description().as_deref(), Some("Lets agents on this computer look at and change the site in this window."));
    let close = harness.get_by_role_and_label(Role::Button, "Close");
    assert_eq!(close.accesskit_node().description().as_deref(), Some("Closes Preferences."));
}

#[test]
fn the_window_and_its_dialogs_have_no_control_without_a_description() {
    let (mut harness, _log) = editor();
    let none = undescribed(&harness, "window");
    assert!(none.is_empty(), "the window: {none:?}");

    open_menu_item(&mut harness, EDIT, "Preferences…");
    let none = undescribed(&harness, "preferences");
    assert!(none.is_empty(), "Preferences: {none:?}");
    press(&mut harness, Key::Escape);

    open_menu_item(&mut harness, SITE, "Add page…");
    let none = undescribed(&harness, "add page");
    assert!(none.is_empty(), "Add page: {none:?}");
    press(&mut harness, Key::Escape);

    open_menu_item(&mut harness, SITE, "Site settings…");
    let none = undescribed(&harness, "site settings");
    assert!(none.is_empty(), "Site settings: {none:?}");
    press(&mut harness, Key::Escape);
}

#[test]
fn the_properties_of_each_kind_of_part_have_no_control_without_a_description() {
    use webcraft_edit::Document;
    let (mut harness, _log) = editor();
    harness.state_mut().open_document(Document::new(common::slice::slice_site()), None);
    harness.run();
    let mut checked = 0;
    for path in [vec![0], vec![1], vec![1, 0], vec![1, 1], vec![1, 2], vec![2]] {
        if harness.state_mut().document_mut().select(Some(path.clone())).is_err() {
            continue;
        }
        harness.run();
        checked += 1;
        let none = undescribed(&harness, "properties");
        assert!(none.is_empty(), "the part at {path:?}: {none:?}");
    }
    assert!(checked >= 3, "the test selects parts");
}
