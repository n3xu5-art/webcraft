//! Words people read, and the language they are read in (issue #17, `docs/design.md` §31).
//!
//! The translations are craft-i18n's: its catalogs (`locales/<locale>/webcraft.tsv` beside a shared `common.tsv`, in the craft-i18n
//! repository), embedded by `build.rs` when the build is given them, and its lookup with fallback. A string with no translation is
//! shown in English.

use std::sync::{LazyLock, RwLock};

use craft_i18n::{I18n, Lang};

include!(concat!(env!("OUT_DIR"), "/craft_i18n.rs"));

/// The languages the editor offers besides English, by code. A catalog in craft-i18n doesn't by itself put a language in the menu:
/// it is added here once the editor can show it (`docs/design.md` §31.2). Empty until a catalog exists.
const OFFERED: &[&str] = &[];

/// The value of [`crate::Prefs::language`] that follows the system's language.
pub const AUTO: &str = "auto";

/// The catalogs, indexed once; parsed on first use.
pub(crate) static I18N: LazyLock<I18n> = LazyLock::new(|| {
    let (i18n, problems) = I18n::new(CRAFT_I18N, OFFERED);
    for problem in problems {
        // A bad catalog never stops the editor; it shows English where it can't read the rows.
        eprintln!("translation catalog: {problem}");
    }
    i18n
});

/// The language strings are shown in now.
static CURRENT: RwLock<Lang> = RwLock::new(Lang::EN);

fn current() -> Lang {
    CURRENT.read().map_or(Lang::EN, |l| *l)
}

/// Shows the editor in the language `choice` names: [`AUTO`] for the system's (English when the system's isn't offered), else a
/// language's code. A code that isn't offered is English. Takes effect on the next frame: egui draws every string again.
pub fn set_language(choice: &str) {
    let lang = if choice == AUTO { I18N.system_lang() } else { I18N.from_code(choice).unwrap_or(Lang::EN) };
    if let Ok(mut current) = CURRENT.write() {
        *current = lang;
    }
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
    I18N.t(current(), english)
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
    fn with_no_catalogs_english_is_the_one_language_and_every_choice_shows_it() {
        assert_eq!(languages(), vec![("en".to_owned(), "English".to_owned())]);
        for choice in [AUTO, "en", "fr", "nonsense"] {
            set_language(choice);
            assert_eq!(tr("Preferences"), "Preferences", "{choice}");
        }
        set_language("en");
    }

    #[test]
    fn a_whole_sentence_fills_its_placeholders_and_english_keeps_no_direction_marks() {
        let said = tf("Put {path} on the host?", &[("path", &ltr("blog/index.html"))]);
        assert_eq!(said, "Put blog/index.html on the host?");
        assert_eq!(tf("The host has {n} files.", &[("n", "{n}")]), "The host has {n} files.", "a value is never read as a template");
    }
}
