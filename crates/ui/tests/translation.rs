//! Showing the editor in another language (issue #17): a translation file tried from Preferences (#17b2), what it does to the words on
//! the screen, what is said about its mistakes, and the way back. The language is the whole process's, so these tests take turns.

mod common;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Mutex, MutexGuard, PoisonError};

use common::{Log, editor, focused_role, press};
use egui::Key;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use webcraft_ui::{Answer, App};

/// Holds the language for one test and puts English back after it, also when it fails.
struct Turn(#[expect(dead_code, reason = "held until the test ends")] MutexGuard<'static, ()>);

impl Turn {
    fn take() -> Self {
        static TURNS: Mutex<()> = Mutex::new(());
        Self(TURNS.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        webcraft_ui::set_language("en");
    }
}

/// Opens Preferences from the English menus by keyboard, and gives the button `label` the keyboard and Enter.
fn in_preferences(harness: &mut Harness<'_, App>, label: &str) {
    if !harness.state().dialog_open() {
        press(harness, Key::F10);
        press(harness, Key::ArrowRight);
        press(harness, Key::ArrowDown);
        harness.get_by_role_and_label(Role::MenuItem, "Preferences…").click();
        harness.run();
    }
    harness.get_by_role_and_label(Role::Button, label).focus();
    harness.run();
    press(harness, Key::Enter);
    harness.run();
}

/// Tries `tsv` as the person would, from Preferences.
fn try_file(harness: &mut Harness<'_, App>, log: &Rc<RefCell<Log>>, tsv: &str) {
    log.borrow_mut().files.insert("es/webcraft.tsv".into(), tsv.to_owned());
    log.borrow_mut().answer("choose_translation", Answer::Path("es/webcraft.tsv".into()));
    in_preferences(harness, "Try a translation file…");
}

/// The menus' names on the bar.
fn menus(harness: &Harness<'_, App>) -> Vec<String> {
    let bar = harness.get_by_role(Role::MenuBar);
    bar.children().filter_map(|menu| menu.accesskit_node().label()).collect()
}

#[test]
fn a_tried_file_shows_at_once_also_in_what_is_kept_between_frames_and_is_not_saved() {
    let _turn = Turn::take();
    let (mut harness, log) = editor();
    harness.run();
    assert!(menus(&harness).contains(&"File".to_owned()));
    try_file(
        &mut harness,
        &log,
        "\tFile\tArchivo\n\tPreferences\tPreferencias de edición\n\tClose\tCerrar\n\tEdit\t\n\tClosed the preferences.\tSe cerraron las preferencias.\n\
         \tthe page has no h1 heading.\tla página no tiene un encabezado h1.\n",
    );
    harness.get_by_role_and_label(Role::Dialog, "Preferencias de edición");
    let all = webcraft_strings::strings().len();
    assert_eq!(harness.state().status(), format!("Showing webcraft.tsv: 5 of {all} texts translated, the rest in English."));
    assert!(harness.query_by_label_contains("Rows that don't show").is_none(), "an empty translation is no mistake");
    assert!(harness.state_mut().take_language_change().is_none(), "nothing to save");
    assert_eq!(harness.state().language(), "auto", "the language chosen before is still the one kept");

    harness.get_by_role_and_label(Role::Button, "Cerrar").click();
    harness.run();
    assert_eq!(harness.state().status(), "Se cerraron las preferencias.");
    let menus = menus(&harness);
    assert!(menus.contains(&"Archivo".to_owned()) && menus.contains(&"Edit".to_owned()) && !menus.contains(&"File".to_owned()), "{menus:?}");
    harness.get_by_label_contains("la página no tiene un encabezado h1.");
}

#[test]
fn rows_that_dont_show_are_named_by_line_until_they_are_mended_and_the_file_read_again() {
    let _turn = Turn::take();
    let (mut harness, log) = editor();
    try_file(&mut harness, &log, "\tSave\tGuardar\n\t1 of {n}\tuno\n\tSaev\tGuardar\nno tabs here\n");
    harness.get_by_label("Rows that don't show (3):");
    harness.get_by_label_contains("line 2: placeholders");
    harness.get_by_label_contains("line 4: ");
    harness.get_by_label("line 3: WebCraft shows no text that reads exactly “Saev”");
    assert_eq!(webcraft_ui::tr("Save"), "Guardar", "the rows without a mistake show");

    log.borrow_mut().files.insert("es/webcraft.tsv".into(), "\tSave\tGuardar\n\t1 of {n}\t1 de {n}\n".to_owned());
    in_preferences(&mut harness, "Read it again");
    assert!(harness.query_by_label_contains("Rows that don't show").is_none());
    assert_eq!(webcraft_ui::tr("1 of {n}"), "1 de {n}");
    assert_eq!(focused_role(&harness), Some((Role::Button, "Read it again".to_owned())), "ready for the next change");

    // The file went away: said, and the words read before stay.
    log.borrow_mut().files.clear();
    in_preferences(&mut harness, "Read it again");
    assert!(harness.state().status().starts_with("Couldn't read webcraft.tsv: "), "{}", harness.state().status());
    assert_eq!(webcraft_ui::tr("Save"), "Guardar");

    in_preferences(&mut harness, "Stop trying it");
    assert_eq!(webcraft_ui::tr("Save"), "Save");
    assert!(harness.query_by_role_and_label(Role::Button, "Read it again").is_none());
    assert_eq!(focused_role(&harness), Some((Role::Button, "Try a translation file…".to_owned())), "the button that had the keyboard is gone");
}

#[test]
fn choosing_a_language_ends_the_trial_and_is_kept() {
    let _turn = Turn::take();
    let (mut harness, log) = editor();
    try_file(&mut harness, &log, "\tSave\tGuardar\n");
    harness.get_by_role_and_label(Role::ComboBox, "Language").click();
    harness.run();
    harness.get_by_label("English").click();
    harness.run();
    assert_eq!(webcraft_ui::tr("Save"), "Save");
    assert!(harness.query_by_role_and_label(Role::Button, "Stop trying it").is_none());
    assert_eq!(harness.state_mut().take_language_change().as_deref(), Some("en"));
}

#[test]
fn a_word_with_two_meanings_shows_the_row_of_the_one_it_has_there() {
    let _turn = Turn::take();
    let (mut harness, log) = editor();
    try_file(&mut harness, &log, "\tFill\tRellenar\n\tLight\tClaro\nfont weight\tLight\tFina\n");
    assert_eq!((webcraft_ui::tr("Light"), webcraft_ui::tc("font weight", "Light")), ("Claro", "Fina"));
    assert_eq!(webcraft_ui::tc("size", "Fill"), "Rellenar", "no row for this meaning: the plain one");
}

/// Why the translation `tsv` can't be offered as the language `code` yet, tried in the window; `None` when it can. A row whose English is
/// gone is no reason: the English changes, and nothing waits for a translation.
fn unfit(code: &str, tsv: &str) -> Option<String> {
    let (mut harness, log) = editor();
    // A letter the font lacks is a box, as in the app, where a test's window would stop at it.
    harness.ctx.set_missing_glyph_policy(egui::epaint::text::MissingGlyphPolicy::Tofu);
    try_file(&mut harness, &log, tsv);
    if let Some((line, why)) = webcraft_strings::check(tsv).problems.first() {
        return Some(format!("line {line}: {why}"));
    }
    if !tsv.lines().any(|line| line.strip_prefix("@id\tlanguage.name\t").is_some_and(|name| !name.trim().is_empty())) {
        return Some("no row with the language's own name (@id, language.name)".to_owned());
    }
    if craft_i18n::direction(code) == craft_i18n::Direction::Rtl {
        return Some("reads right to left, and the panels aren't mirrored yet (docs/design.md §31.2)".to_owned());
    }
    harness.query_by_label_contains("doesn't have these letters").and_then(|label| label.accesskit_node().label().or(label.accesskit_node().value()))
}

#[test]
fn every_language_in_locales_reads_whole_can_be_drawn_and_is_offered_by_its_name() {
    let _turn = Turn::take();
    let locales = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../locales");
    for folder in std::fs::read_dir(locales).unwrap().map(|entry| entry.unwrap().path()).filter(|path| path.is_dir()) {
        let code = folder.file_name().unwrap().to_str().unwrap();
        let tsv = std::fs::read_to_string(folder.join("webcraft.tsv")).unwrap();
        assert_eq!(unfit(code, &tsv), None, "locales/{code}/webcraft.tsv");
        assert!(webcraft_ui::languages().iter().any(|(offered, name)| offered == code && name != code), "{code} is in the Language menu");
    }
}

#[test]
fn a_language_the_editor_cant_show_yet_is_refused_with_the_reason() {
    let _turn = Turn::take();
    let named = |rows: &str| format!("@id\tlanguage.name\tLengua\n{rows}");
    assert_eq!(unfit("es", &named("\tSave\tGuardar ¿áéíóúüñ?\n\tGone\tIdo\n\tUndo\t\n")), None);
    assert_eq!(unfit("uk", &named("\tSave\tЗберегти ґїє\n")), None);
    assert!(unfit("es", "\tSave\tGuardar\n").unwrap().contains("own name"));
    assert!(unfit("es", &named("\t1 of {n}\tuno\n")).unwrap().starts_with("line 2: "));
    assert!(unfit("ar", &named("\tSave\tx\n")).unwrap().contains("right to left"));
    assert!(unfit("vi", &named("\tClose\tĐợi\n")).unwrap().ends_with(": ợ"), "a letter the font lacks");
    assert!(unfit("ja", &named("\tClose\t閉\n")).is_some());
}
