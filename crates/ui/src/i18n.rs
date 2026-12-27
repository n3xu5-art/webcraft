//! Words people read, and the language they are read in (issue #17, `docs/design.md` §31).
//!
//! The translations are `locales/<language>/webcraft.tsv` in this repository, embedded by `build.rs` in craft-i18n's format, and its
//! lookup with fallback finds a string in them. A string with no translation is shown in English.

use std::sync::{LazyLock, RwLock};

use craft_i18n::{I18n, Lang};

include!(concat!(env!("OUT_DIR"), "/craft_i18n.rs"));

/// The value of [`crate::Prefs::language`] that follows the system's language.
pub const AUTO: &str = "auto";

/// The catalogs, indexed once; parsed on first use.
pub(crate) static I18N: LazyLock<I18n> = LazyLock::new(|| {
    let catalogs = CRAFT_I18N.iter().map(|&(code, shared, app)| (code.to_owned(), shared.to_owned(), webcraft_strings::filled(app)));
    let (i18n, problems) = I18n::from_owned(catalogs, CRAFT_I18N_OFFERED);
    for problem in problems {
        // A bad catalog never stops the editor; it shows English where it can't read the rows.
        eprintln!("translation catalog: {problem}");
    }
    i18n
});

/// The catalogs strings are looked up in and the language they are shown in now. `None` is [`I18N`] in English.
static CURRENT: RwLock<Option<(&'static I18n, Lang)>> = RwLock::new(None);

fn current() -> (&'static I18n, Lang) {
    CURRENT.read().ok().and_then(|now| *now).unwrap_or_else(|| (&I18N, Lang::EN))
}

fn show(i18n: &'static I18n, lang: Lang) {
    if let Ok(mut now) = CURRENT.write() {
        *now = Some((i18n, lang));
    }
}

/// Shows the editor in the language `choice` names: [`AUTO`] for the system's (English when the system's isn't offered), else a
/// language's code. A code that isn't offered is English. Takes effect on the next frame: egui draws every string again.
pub fn set_language(choice: &str) {
    show(&I18N, if choice == AUTO { I18N.system_lang() } else { I18N.from_code(choice).unwrap_or(Lang::EN) });
}

/// Shows the editor in the rows of `tsv`, a `webcraft.tsv` somebody is working on, until [`set_language`] is called.
pub(crate) fn try_catalog(tsv: &str) {
    const TRIED: &str = "und";
    let (i18n, _) = I18n::from_owned([(TRIED.to_owned(), String::new(), webcraft_strings::filled(tsv))], &[TRIED]);
    // `tr` hands out `&'static str`, so a tried file is kept until the editor closes: under a megabyte each time one is read.
    let i18n: &'static I18n = Box::leak(Box::new(i18n));
    show(i18n, i18n.from_code(TRIED).unwrap_or(Lang::EN));
}

/// The languages the Preferences menu offers: (code, the language's own name), English first. "Same as the system" is not in it.
pub fn languages() -> Vec<(String, String)> {
    let mut out = vec![("en".to_owned(), I18N.name(Lang::EN).to_owned())];
    for lang in I18N.languages() {
        if lang != Lang::EN {
            out.push((I18N.code(lang).to_owned(), I18N.name(lang).to_owned()));
        }
    }
    out
}

/// `name` followed by a full stop, unless it already ends with `.`, `!` or `?`: a name is whatever a person typed, and
/// "Chair Co." must not become "Chair Co..".
pub fn stop(name: &str) -> String {
    if name.ends_with(['.', '!', '?']) { name.to_owned() } else { format!("{name}.") }
}

/// `english` in the editor's language, or `english` itself. The English text is the key. Every string the editor shows goes
/// through here; `tests/strings.rs` checks that no other literal in this crate is one.
pub fn tr(english: &'static str) -> &'static str {
    let (i18n, lang) = current();
    i18n.t(lang, english)
}

/// [`tr`] for a word that has another meaning elsewhere in the editor: `context` says which one this is, in a word or two for the
/// translator ("size"), and gives it a row of its own. Without that row, the word's plain one.
pub fn tc(context: &'static str, english: &'static str) -> &'static str {
    let (i18n, lang) = current();
    i18n.tc(lang, context, english)
}

/// A whole sentence with `{name}` placeholders, in the current language, the placeholders filled from `args` (issue #17c): one string a
/// translator can put the words of in any order, where `format!` around two `tr()` pieces fixed the English order. Pass a path, a
/// number or a code through [`ltr`], which reads left to right in every language; in English text the marks come off again.
pub fn tf(english: &'static str, args: &[(&str, &str)]) -> String {
    craft_i18n::fmt(tr(english), args)
}

pub use craft_i18n::ltr;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_language_is_offered_when_its_catalog_reads_whole_and_its_script_is_one_the_editor_draws() {
        assert_eq!(languages().first(), Some(&("en".to_owned(), "English".to_owned())));
        assert_eq!(I18N.check_all(), Vec::<String>::new(), "rows craft-i18n can't use, by language and line");
        for (code, _, tsv) in CRAFT_I18N {
            let name = tsv.lines().find_map(|l| l.strip_prefix("@id\tlanguage.name\t")).map(str::trim).unwrap_or_default();
            assert!(!name.is_empty(), "locales/{code}/webcraft.tsv has no row with the language's own name (@id, language.name)");
            let drawn = |s: &craft_i18n::Script| matches!(s, craft_i18n::Script::Latn | craft_i18n::Script::Cyrl | craft_i18n::Script::Grek);
            assert!(
                craft_i18n::scripts(code).iter().all(drawn),
                "{name}: the editor's fonts and panels aren't ready for this script (docs/design.md §31.2)"
            );
        }
    }

    #[test]
    fn a_whole_sentence_fills_its_placeholders_and_english_keeps_no_direction_marks() {
        let said = tf("Put {path} on the host?", &[("path", &ltr("blog/index.html"))]);
        assert_eq!(said, "Put blog/index.html on the host?");
        assert_eq!(tf("The host has {n} files.", &[("n", "{n}")]), "The host has {n} files.", "a value is never read as a template");
    }
}
