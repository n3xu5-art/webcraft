//! Lists every English string the editor shows (#17b, `docs/design.md` §31.3) in `$OUT_DIR/strings.rs`: each string literal
//! written straight inside `tr(…)` or `tf(…)` in `crates/ui/src/`, before a file's `#[cfg(test)]` and leaving out `tests.rs` files, the rule
//! `crates/ui/tests/strings.rs` holds those sources to. A crate of its own so `webcraft-cli strings` needn't link the editor.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn main() {
    strings();
}

/// Writes `$OUT_DIR/strings.rs`: the English strings inside `tr(…)` or `tf(…)` in `crates/ui/src/`, sorted, each once.
fn strings() {
    let src = Path::new(&std::env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR")).join("../ui/src");
    println!("cargo::rerun-if-changed={}", src.display());
    let mut found = std::collections::BTreeSet::new();
    let mut folders = vec![src];
    while let Some(folder) = folders.pop() {
        let Ok(read) = std::fs::read_dir(&folder) else { continue };
        for entry in read.flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") && path.file_name().is_some_and(|n| n != "tests.rs") {
                println!("cargo::rerun-if-changed={}", path.display());
                let Ok(source) = std::fs::read_to_string(&path) else { continue };
                // A file's unit tests come last, after `#[cfg(test)]`, or in a `tests.rs` of their own: test data, not words anyone reads.
                let shown = source.split("\n#[cfg(test)]").next().unwrap_or(&source);
                found.extend(tr_literals(shown));
            }
        }
    }
    let mut code = String::from("/// Every English string the editor shows, written by `build.rs`.\npub static STRINGS: &[&str] = &[\n");
    for text in &found {
        let _ = writeln!(code, "    {text:?},");
    }
    code.push_str("];\n");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR")).join("strings.rs");
    if let Err(e) = std::fs::write(&out, code) {
        println!("cargo::error=can't write {}: {e}", out.display());
    }
}

/// The string literals written straight inside `tr(…)` or `tf(…)` in `src`, with their escapes read. Comments, character literals and other
/// literals are stepped over, as `tests/strings.rs`'s scanner does.
fn tr_literals(src: &str) -> Vec<String> {
    let chars: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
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
                let in_tr = (before.ends_with("tr(") || before.ends_with("tf("))
                    && !before[..before.len() - 3].ends_with(|c: char| c.is_alphanumeric() || c == '_');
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
                if in_tr {
                    out.push(text);
                }
            }
            _ => i += 1,
        }
    }
    out
}
