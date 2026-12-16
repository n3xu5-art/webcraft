//! The translator's tools (#17b, `docs/design.md` §31.3): every English string the editor shows, as a `webcraft.tsv` to fill in,
//! and a comparison of a catalog with the strings the editor has now. `webcraft-cli strings` prints both. `build.rs` reads the list
//! from `crates/ui/src`, so the CLI has it without linking the editor.

include!(concat!(env!("OUT_DIR"), "/strings.rs"));

/// Every English string the editor shows, sorted, each once: the literals inside `tr(…)` and `tf(…)` in `crates/ui/src` (`build.rs` lists them).
pub fn strings() -> &'static [&'static str] {
    STRINGS
}

/// craft-i18n's escaping for a column: a backslash, a tab and a line break written as `\\`, `\t` and `\n`.
fn escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n")
}

/// The reverse of [`escape`], or `None` for an escape craft-i18n doesn't have.
fn unescape(text: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next()? {
            'n' => out.push('\n'),
            't' => out.push('\t'),
            '\\' => out.push('\\'),
            _ => return None,
        }
    }
    Some(out)
}

/// Every string as a `webcraft.tsv` with the translations left empty: `context⇥English⇥translation`, after a few `#` lines that say
/// what to do with it.
pub fn template(version: &str) -> String {
    let mut out = format!("# WebCraft {version}");
    for line in HEAD {
        out.push_str(line);
        out.push('\n');
    }
    for text in STRINGS {
        out.push('\t');
        out.push_str(&escape(text));
        out.push('\t');
        out.push('\n');
    }
    out
}

/// The template's first lines, after `# WebCraft <version>`, for the translator: in English, like the rows under them.
const HEAD: [&str; 3] = [
    ": every string the editor shows, as craft-i18n's webcraft.tsv.",
    "# Write each translation in the third column, after the second tab; leave a row out to show it in English.",
    "# {name} placeholders stay as they are, in the order the language needs. A backslash and n is a line break, a backslash and t a tab.",
];

/// What a catalog has that the editor doesn't, and the reverse.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Comparison {
    /// Rows whose English the editor no longer shows: (line, the English).
    pub gone: Vec<(usize, String)>,
    /// Strings the editor shows that the catalog has no row for.
    pub missing: Vec<&'static str>,
    /// Lines that aren't a row of three columns with escapes craft-i18n reads.
    pub unreadable: Vec<usize>,
}

/// Compares a `webcraft.tsv` with the strings the editor has now. Rows in a reserved context (`@plural`, `@id`, `@msg`) are left
/// out: the editor has none of those yet. A row with an empty translation still counts as a row.
pub fn compare(tsv: &str) -> Comparison {
    let mut out = Comparison::default();
    let mut has = std::collections::BTreeSet::new();
    let tsv = tsv.strip_prefix('\u{feff}').unwrap_or(tsv);
    for (i, line) in tsv.split('\n').enumerate() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let columns: Vec<&str> = line.split('\t').collect();
        let [context, source, _] = columns.as_slice() else {
            out.unreadable.push(i + 1);
            continue;
        };
        if context.starts_with('@') {
            continue;
        }
        let Some(source) = unescape(source) else {
            out.unreadable.push(i + 1);
            continue;
        };
        if STRINGS.binary_search(&source.as_str()).is_err() {
            out.gone.push((i + 1, source.clone()));
        }
        has.insert(source);
    }
    out.missing = STRINGS.iter().copied().filter(|s| !has.contains(*s)).collect();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_sorted_once_each_and_has_the_editors_words() {
        assert!(STRINGS.windows(2).all(|w| w[0] < w[1]), "sorted, each once");
        assert!(STRINGS.contains(&"Save") && STRINGS.contains(&"Preferences"), "the list has the editor's words");
    }

    #[test]
    fn the_template_holds_every_string_and_reads_back_with_nothing_missing() {
        let t = template("0.1");
        assert!(t.lines().next().is_some_and(|l| l.starts_with("# WebCraft 0.1")));
        assert_eq!(t.lines().filter(|l| !l.starts_with('#')).count(), STRINGS.len());
        assert_eq!(compare(&t), Comparison::default());
    }

    #[test]
    fn a_comparison_names_rows_gone_strings_missing_and_lines_it_cant_read() {
        let tsv = "# a comment\n\tSave\tEnregistrer\n\tA string the editor no longer has\tx\n@plural\t{n} page|{n} pages\t{n} page|{n} pages\nnot a row\n\tbad \\q escape\tx\n";
        let c = compare(tsv);
        assert_eq!(c.gone, vec![(3, "A string the editor no longer has".to_owned())]);
        assert_eq!(c.unreadable, vec![5, 6]);
        assert!(!c.missing.contains(&"Save") && c.missing.contains(&"Preferences"));
        assert_eq!(c.missing.len(), STRINGS.len() - 1);
    }

    #[test]
    fn escapes_go_both_ways() {
        let text = "a\tb\nc\\d";
        assert_eq!(unescape(&escape(text)).as_deref(), Some(text));
    }
}
