//! The translator's tools (#17b, `docs/design.md` §31.3): every English string the editor shows, as a `webcraft.tsv` to fill in,
//! and what a filled-in one still lacks or gets wrong. `webcraft-cli strings` prints both and the editor's Preferences shows the second.
//! `build.rs` reads the list from the editor's sources, so the CLI has it without linking the editor. What a row may be is craft-i18n's
//! to say.

use std::collections::BTreeSet;

use craft_i18n::catalog;

include!(concat!(env!("OUT_DIR"), "/strings.rs"));

/// Every English string the editor shows with its context (`""` for most), sorted, each once.
pub fn strings() -> &'static [(&'static str, &'static str)] {
    STRINGS
}

/// Every string as a `webcraft.tsv` with the translations left empty: `context⇥English⇥translation`, after a few `#` lines that say what
/// to do with it. The strings stand in the order of the editor's sources, a `#` line naming each file, so that words shown together are
/// near each other.
pub fn template(version: &str) -> String {
    let mut out = format!("# WebCraft {version}{HEAD}");
    for (place, texts) in PLACES {
        out.push_str(&format!("\n# {place}\n"));
        for (context, english) in *texts {
            out.push_str(&format!("{}\t{}\t\n", catalog::escape(context), catalog::escape(english)));
        }
    }
    out
}

/// The template's first lines, after `# WebCraft <version>`, for the translator: in English, like the rows under them.
const HEAD: &str = ": every string the editor shows, as craft-i18n's webcraft.tsv.
# Write each translation in the third column, after the second tab; what is left empty shows in English.
# {name} placeholders stay as they are, in the order the language needs. A backslash and n is a line break, a backslash and t a tab.
# A word in the first column says which of two meanings the English has there. Rows shown together are near each other.
# Write the language's own name here, as its speakers do:
@id\tlanguage.name\t
";

/// What a translation file has and what it lacks.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Check {
    /// How many of [`strings`] it translates.
    pub translated: usize,
    /// The strings it has no translation for, with their contexts.
    pub missing: Vec<(&'static str, &'static str)>,
    /// Translations of English the editor doesn't show, so nobody sees them: (line, the English).
    pub unused: Vec<(usize, String)>,
    /// Rows craft-i18n can't use: (line, why).
    pub problems: Vec<(usize, String)>,
}

/// `tsv` with the rows nobody has filled in yet as empty lines, which craft-i18n would call errors. Each line keeps its number.
pub fn filled(tsv: &str) -> String {
    let empty = |line: &str| line.trim_end_matches('\r').split('\t').nth(2).is_some_and(|t| t.trim().is_empty()) && line.matches('\t').count() == 2;
    tsv.split('\n').map(|line| if empty(line) { "" } else { line }).collect::<Vec<_>>().join("\n")
}

/// Holds a `webcraft.tsv` against the strings the editor has now and craft-i18n's rules.
pub fn check(tsv: &str) -> Check {
    let tsv = filled(tsv);
    // One plural form: the editor has no `@plural` strings yet, so a file has no such rows to count the forms of.
    let (_, problems) = catalog::parse(&tsv, 1);
    // Each problem reads "line N: why".
    let split = |problem: String| {
        let (line, why) = problem.strip_prefix("line ")?.split_once(": ")?;
        Some((line.parse().ok()?, why.to_owned()))
    };
    let mut out = Check { problems: problems.into_iter().filter_map(split).collect(), ..Check::default() };
    let mut has = BTreeSet::new();
    for (i, line) in tsv.trim_start_matches('\u{feff}').split('\n').enumerate() {
        // `parse_row` doesn't know a comment from a row.
        let Some(row) = (!line.starts_with('#')).then(|| catalog::parse_row(line.trim_end_matches('\r'), 1).ok()).flatten() else { continue };
        if row.context.starts_with('@') {
            continue;
        }
        match STRINGS.binary_search(&(row.context.as_str(), row.source.as_str())) {
            Ok(at) => _ = has.insert(at),
            Err(_) => out.unused.push((i + 1, row.source)),
        }
    }
    out.translated = has.len();
    out.missing = STRINGS.iter().enumerate().filter(|(at, _)| !has.contains(at)).map(|(_, text)| *text).collect();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_sorted_once_each_and_has_the_words_of_the_editor_and_its_apps() {
        assert!(STRINGS.windows(2).all(|w| w[0] < w[1]), "sorted, each once");
        assert!(STRINGS.contains(&("", "Save")) && STRINGS.contains(&("", "Preferences")), "the editor's");
        assert!(STRINGS.contains(&("", "Open a site")), "a file dialog's title, which the desktop app says");
    }

    #[test]
    fn a_word_with_two_meanings_has_a_row_for_each() {
        assert!(STRINGS.contains(&("", "Fill")) && STRINGS.contains(&("size", "Fill")));
        let one = check("\tFill\tRellenar\n");
        assert!(one.missing.contains(&("size", "Fill")) && !one.missing.contains(&("", "Fill")));
    }

    #[test]
    fn the_template_holds_every_string_once_and_nothing_in_it_is_a_mistake() {
        let template = template("0.1");
        assert!(template.starts_with("# WebCraft 0.1: "));
        assert_eq!(PLACES.iter().map(|(_, texts)| texts.len()).sum::<usize>(), STRINGS.len());
        let empty = check(&template);
        assert_eq!((empty.translated, empty.missing.len()), (0, STRINGS.len()));
        assert_eq!((empty.unused, empty.problems), (vec![], vec![]), "a row not filled in yet is no mistake");
        // Filled in, whatever the English holds (tabs, line breaks, placeholders), it is a whole translation.
        let full: String = template
            .lines()
            .map(|line| match line.split('\t').collect::<Vec<_>>()[..] {
                [_, english, ""] => format!("{line}{english}\n"),
                _ => format!("{line}\n"),
            })
            .collect();
        assert_eq!(check(&full), Check { translated: STRINGS.len(), ..Check::default() });
    }

    #[test]
    fn mistakes_are_named_by_their_line_and_the_other_rows_still_count() {
        let tsv = "\u{feff}# a comment\r\n\tSave\tGuardar\r\n\tA string the editor no longer has\tx\r\n\tCanvas\t\r\nnot a row\r\n\t1 of {n}\tuno\r\n\tSave\tSalvar\r\n@id\tlanguage.name\tEspañol\r\n";
        let found = check(tsv);
        assert_eq!(found.translated, 1);
        assert_eq!(found.unused, vec![(3, "A string the editor no longer has".to_owned())]);
        let lines: Vec<usize> = found.problems.iter().map(|(line, _)| *line).collect();
        assert_eq!(lines, [5, 6, 7], "{:?}", found.problems);
        assert_eq!(found.missing.len(), STRINGS.len() - 1);
    }

    #[test]
    fn hostile_files_are_read_to_the_end() {
        for tsv in ["", "\t\t", "\t\t\t\t", "\n\n\n", "\u{feff}", "\t\\\t\\", "@id\t\t", "\tSave\t\u{0}", "\r\r\n\t"] {
            assert_eq!(check(tsv).translated, 0, "{tsv:?}");
        }
    }
}
