//! Lists every English string the editor shows (#17b, `docs/design.md` §31.3) in `$OUT_DIR/strings.rs`: each string literal
//! written straight inside `tr(…)`, `tf(…)` or `tc(context, …)` in the editor's crate and its two apps, before a file's `#[cfg(test)]` and
//! leaving out `tests.rs` files, the rule `crates/ui/tests/strings.rs` holds the editor's sources to. A crate of its own so
//! `webcraft-cli strings` needn't link the editor.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn main() {
    strings();
}

/// Where the editor's words are: its crate, then the desktop app and the web app around it (file dialogs, errors from the disk).
const SOURCES: [&str; 3] = ["../ui/src", "../../apps/webcraft/src", "../../apps/webcraft-web/src"];

/// A string and the context that tells apart two meanings of it, `""` for most: (context, English).
type Text = (String, String);

/// Writes `$OUT_DIR/strings.rs`: `STRINGS`, each string once and sorted, and `PLACES`, the same strings file by file in the order they
/// stand there, each at the first place that shows it.
fn strings() {
    let here = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"));
    let mut all = std::collections::BTreeSet::new();
    let mut places: Vec<(String, Vec<Text>)> = Vec::new();
    for source in SOURCES {
        let root = here.join(source);
        println!("cargo::rerun-if-changed={}", root.display());
        for path in rust_files(&root) {
            let Ok(source) = std::fs::read_to_string(&path) else { continue };
            // A file's unit tests come last, after `#[cfg(test)]`, or in a `tests.rs` of their own: test data, not words anyone reads.
            let shown = source.split("\n#[cfg(test)]").next().unwrap_or(&source);
            let new: Vec<Text> = tr_literals(shown).into_iter().filter(|text| all.insert(text.clone())).collect();
            if !new.is_empty() {
                let place = path.strip_prefix(&root).unwrap_or(&path).with_extension("").to_string_lossy().replace('\\', "/");
                places.push((place, new));
            }
        }
    }
    let mut code = String::from("static STRINGS: &[(&str, &str)] = &[\n");
    for text in &all {
        let _ = writeln!(code, "    {text:?},");
    }
    code.push_str("];\nstatic PLACES: &[(&str, &[(&str, &str)])] = &[\n");
    for (place, texts) in &places {
        let _ = writeln!(code, "    ({place:?}, &{texts:?}),");
    }
    code.push_str("];\n");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR")).join("strings.rs");
    if let Err(e) = std::fs::write(&out, code) {
        println!("cargo::error=can't write {}: {e}", out.display());
    }
}

/// The `.rs` files under `folder`, its own folders too, without `tests.rs`, sorted.
fn rust_files(folder: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for path in std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()) {
        if path.is_dir() {
            out.extend(rust_files(&path));
        } else if path.extension().is_some_and(|e| e == "rs") && path.file_name().is_some_and(|n| n != "tests.rs") {
            out.push(path);
        }
    }
    out.sort();
    out
}

/// The string literals written straight inside `tr(…)`, `tf(…)` or `tc(context, …)` in `src`, with their escapes read. Comments, character
/// literals and other literals are stepped over, as `tests/strings.rs`'s scanner does.
fn tr_literals(src: &str) -> Vec<Text> {
    let chars: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    // The context a `tc(` gave, until the literal after it: its English.
    let mut context: Option<String> = None;
    let mut i = 0;
    while i < chars.len() {
        let next = chars.get(i + 1).copied();
        match (chars[i], next) {
            ('/', Some('/')) => {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
            }
            ('/', Some('*')) => {
                i += 2;
                while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                    i += 1;
                }
                i += 2;
            }
            ('\'', _) => {
                if next == Some('\\') {
                    i += 2;
                    while i < chars.len() && chars[i] != '\'' {
                        i += 1;
                    }
                    i += 1;
                } else if chars.get(i + 2) == Some(&'\'') {
                    i += 3;
                } else {
                    i += 1;
                }
            }
            ('"', _) => {
                let before: String = chars[..i].iter().collect();
                let before = before.trim_end();
                let called = |name: &str| before.strip_suffix(name).is_some_and(|b| !b.ends_with(|c: char| c.is_alphanumeric() || c == '_'));
                let (in_tr, in_tc) = (called("tr(") || called("tf("), called("tc("));
                let mut text = String::new();
                i += 1;
                while i < chars.len() && chars[i] != '"' {
                    if chars[i] == '\\' {
                        i += 1;
                        match chars.get(i) {
                            Some('n') => text.push('\n'),
                            Some('t') => text.push('\t'),
                            Some('r') => text.push('\r'),
                            Some('0') => text.push('\0'),
                            Some('\\') => text.push('\\'),
                            Some('"') => text.push('"'),
                            Some('\'') => text.push('\''),
                            // A line continuation: the line break and the next line's leading space are not part of the string.
                            Some('\n') => {
                                while chars.get(i + 1).is_some_and(|c| c.is_whitespace()) {
                                    i += 1;
                                }
                            }
                            Some('u') => {
                                let end = (i..chars.len()).find(|&j| chars[j] == '}').unwrap_or(i);
                                let hex: String = chars[i + 2..end].iter().collect();
                                if let Some(c) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                                    text.push(c);
                                }
                                i = end;
                            }
                            Some(&c) => text.push(c),
                            None => {}
                        }
                        i += 1;
                        continue;
                    }
                    text.push(chars[i]);
                    i += 1;
                }
                i += 1;
                match context.take() {
                    _ if in_tc => context = Some(text),
                    Some(context) => out.push((context, text)),
                    None if in_tr => out.push((String::new(), text)),
                    None => {}
                }
            }
            _ => i += 1,
        }
    }
    out
}
