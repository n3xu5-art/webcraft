//! Edit → Preferences…: what the person decides about the app itself: the editor's Language (issue #17, `docs/design.md`
//! §31) and Agents (`docs/design.md` §11.2): whether agents may use this window, and what an agent's call does
//! while WebCraft is closed. The folders agents may read and write are not offered until WC-11c.
//!
//! The dialog changes the settings at once, as the Site settings dialog changes the site. The
//! settings themselves live in the desktop app (it saves them and listens for agents when they
//! allow it); this crate only shows and edits them: [`App::agent_settings`] and
//! [`App::take_agent_settings_change`].

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use craft_control::agents::{AgentSettings, WhenAppClosed};
use egui::accesskit::Role;
use egui::{Context, Key, Modifiers};
use webcraft_strings::Check;

use crate::App;
use crate::app::Pending;
use crate::tips::Tip;
use crate::{ltr, tf, tr};

/// What the editor knows about agents: the saved settings, whether the launcher's switch lets
/// them in, and whether one used the window lately.
#[derive(Default)]
pub(crate) struct AgentsState {
    pub(crate) settings: AgentSettings,
    /// The settings were changed here since the app last took them.
    changed: bool,
    /// The ArtCraft Launcher's switch names WebCraft (and the suite's flag is on).
    pub(crate) switch_on: bool,
    /// An agent has used the window lately.
    pub(crate) connected: bool,
    /// The first-run question, while it is open. The desktop shows it; the web build never does.
    pub(crate) question: Option<AgentsQuestion>,
    /// The person has answered the first-run question, in this visit or before.
    asked: bool,
}

/// The first-run question, while it is open.
pub(crate) struct AgentsQuestion {
    /// The No button has not had the keyboard yet.
    fresh: bool,
}

/// The language as chosen: [`crate::LANGUAGE_AUTO`] or a language's code.
pub(crate) struct LanguageState {
    choice: String,
    /// Chosen here since the app last took it.
    changed: bool,
    /// The translation file the editor is shown in (Try a translation file…, #17b2), until another language is chosen or WebCraft closes.
    trial: Option<Trial>,
}

/// A translation file somebody is working on, and how it held up when it was last read.
struct Trial {
    file: PathBuf,
    found: Result<Check, String>,
    /// Its letters that the editor's font can't draw.
    undrawn: String,
}

impl Default for LanguageState {
    fn default() -> Self {
        Self { choice: crate::i18n::AUTO.to_owned(), changed: false, trial: None }
    }
}

/// The Preferences dialog, while it is open.
pub struct PrefsDialog {
    /// The first control has not had the keyboard yet.
    fresh: bool,
}

impl App {
    /// The agent settings as shown in Preferences.
    pub fn agent_settings(&self) -> &AgentSettings {
        &self.agents.settings
    }

    /// The language as chosen in Preferences: [`crate::LANGUAGE_AUTO`] or a language's code.
    pub fn language(&self) -> &str {
        &self.language.choice
    }

    /// Sets the language, for restoring it at start-up, and shows the editor in it. This is not a change by the person:
    /// [`App::take_language_change`] stays empty.
    pub fn set_language(&mut self, choice: &str) {
        self.language = LanguageState { choice: choice.to_owned(), ..LanguageState::default() };
        crate::i18n::set_language(choice);
        self.forget_words();
        self.status = tr("Ready.").to_owned();
    }

    /// Preferences, Try a translation file…: asks which.
    fn ask_translation(&mut self) {
        match self.files.choose_translation() {
            Some(ask) => self.pending.push((ask, Pending::Translation)),
            None => self.status = tr("Trying a translation file isn't available here.").to_owned(),
        }
    }

    /// Reads `file` and shows the editor in it. Nothing is saved: the language kept is still the one chosen before.
    pub(crate) fn try_translation(&mut self, ctx: &Context, file: &Path) {
        let mut undrawn = String::new();
        let found = self.files.read(file).map(|tsv| {
            crate::i18n::try_catalog(&tsv);
            undrawn = undrawn_letters(ctx, &tsv);
            webcraft_strings::check(&tsv)
        });
        self.forget_words();
        self.language.trial = Some(Trial { file: file.to_owned(), found, undrawn });
        self.status = self.language.trial.as_ref().map(Trial::said).unwrap_or_default();
    }

    /// Goes back from a tried file to the language chosen before.
    fn end_trial(&mut self) {
        self.language.trial = None;
        crate::i18n::set_language(&self.language.choice);
        self.forget_words();
        self.status = tr("Stopped trying the translation file.").to_owned();
    }

    /// The language, once the person has chosen another in Preferences, for the app to save.
    pub fn take_language_change(&mut self) -> Option<String> {
        std::mem::take(&mut self.language.changed).then(|| self.language.choice.clone())
    }

    /// Sets the agent settings, for restoring them at start-up. This is not a change by the person:
    /// [`App::take_agent_settings_change`] stays empty.
    pub fn set_agent_settings(&mut self, settings: AgentSettings) {
        self.agents.settings = settings;
        self.agents.changed = false;
    }

    /// The settings, once the person has changed them in Preferences, for the app to save and
    /// apply. Nothing until they change again.
    pub fn take_agent_settings_change(&mut self) -> Option<AgentSettings> {
        std::mem::take(&mut self.agents.changed).then(|| self.agents.settings.clone())
    }

    /// Whether the ArtCraft Launcher's switch lets agents use WebCraft; Preferences says so when
    /// it doesn't.
    pub fn set_agents_switch(&mut self, on: bool) {
        self.agents.switch_on = on;
    }

    /// Whether an agent has used this window lately: the title says so.
    pub fn set_agents_connected(&mut self, connected: bool) {
        self.agents.connected = connected;
    }

    /// Says `sentence` in the status line, for what the desktop app has to tell the person (agents
    /// that couldn't be let in, say).
    pub fn set_status(&mut self, sentence: &str) {
        self.status = sentence.to_owned();
    }

    /// On the desktop, when `agents_asked` is false: asks whether an AI agent may use WebCraft.
    /// The web build never calls this. It has no control server, so the question never appears there.
    pub fn consider_agents_question(&mut self, agents_asked: bool) {
        self.agents.asked = agents_asked;
        if agents_asked {
            self.agents.question = None;
        } else if self.agents.question.is_none() {
            self.agents.question = Some(AgentsQuestion { fresh: true });
        }
    }

    /// Whether the person has answered the first-run question.
    pub fn agents_asked(&self) -> bool {
        self.agents.asked
    }

    /// Opens the Preferences dialog.
    pub(crate) fn open_preferences(&mut self) {
        self.prefs_dialog = Some(PrefsDialog { fresh: true });
    }

    /// The first-run question. No is the default: it has the keyboard, Enter activates it, and Esc
    /// is No too. Either answer is a change Preferences would save, and the keyboard goes back to
    /// the Pages list.
    pub(crate) fn agents_question_modal(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.agents.question.take() else { return };
        let mut choice = None;
        crate::dialog::show(ctx, "webcraft-agents-dialog", |ui| {
            let title = tr("Let AI agents use WebCraft?");
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::Dialog);
                node.set_modal();
                node.set_label(title);
            });
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                choice = Some(false);
            }
            ui.heading(title);
            ui.add_space(4.0);
            ui.label(tr("Agents connect only from this computer. You can change this later in Preferences."));
            ui.add_space(4.0);
            crate::dialog::last_row(ui, |ui| {
                let no = ui.button(tr("No")).tip(tr("Keeps agents out. You can change this in Preferences."));
                if std::mem::take(&mut dialog.fresh) {
                    no.request_focus();
                }
                if no.clicked() {
                    choice = Some(false);
                }
                if ui.button(tr("Yes, on this computer only")).tip(tr("Lets agents on this computer use this window.")).clicked() {
                    choice = Some(true);
                }
            });
        });
        if let Some(allow) = choice {
            self.finish_agents_question(allow);
        } else {
            self.agents.question = Some(dialog);
        }
    }

    /// Records the first-run answer. Always a change, even when the switch was already that way,
    /// so the desktop can remember that the question was answered.
    fn finish_agents_question(&mut self, allow: bool) {
        self.agents.settings.allow_agent_control = allow;
        self.agents.changed = true;
        self.agents.asked = true;
        self.agents.question = None;
        self.focus_pages();
        self.status = if allow { tr("Agents may use this window.").to_owned() } else { tr("Agents may not use this window.").to_owned() };
    }

    /// The Preferences dialog, while it is open. Esc or Close closes it and gives the keyboard
    /// back to the Pages list.
    pub(crate) fn preferences_modal(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.prefs_dialog.take() else { return };
        let mut close = false;
        let mut settings = self.agents.settings.clone();
        let switch_on = self.agents.switch_on;
        crate::dialog::show(ctx, "webcraft-preferences-dialog", |ui| {
            let name = tr("Preferences");
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::Dialog);
                node.set_modal();
                node.set_label(name);
            });
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                close = true;
            }
            ui.heading(name);
            ui.add_space(4.0);
            if let Some(choice) = language_choice(ui, &self.language.choice) {
                crate::i18n::set_language(&choice);
                self.forget_words();
                self.language = LanguageState { choice, changed: true, trial: None };
            }
            match trial_section(ui, self.language.trial.as_ref()) {
                Some(TrialAsk::Choose) => self.ask_translation(),
                Some(TrialAsk::Again(file)) => self.try_translation(ctx, &file),
                Some(TrialAsk::Stop) => self.end_trial(),
                None => {}
            }
            ui.add_space(6.0);
            ui.strong(tr("Agents"));
            let allow = ui
                .checkbox(&mut settings.allow_agent_control, tr("Let agents use this window"))
                .tip(tr("Lets agents on this computer look at and change the site in this window."));
            if std::mem::take(&mut dialog.fresh) {
                allow.request_focus();
            }
            if !switch_on {
                ui.label(tr("Agents can't connect yet: the ArtCraft Launcher's switch \"Let AI agents use Craft apps\" is off for WebCraft."));
            }
            ui.add_space(4.0);
            ui.label(tr("When WebCraft is closed and an agent asks for something:"));
            ui.scope(|ui| {
                ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                    node.set_role(Role::RadioGroup);
                    node.set_label(tr("When WebCraft is closed and an agent asks for something:"));
                });
                for (choice, label) in [(WhenAppClosed::Launch, tr("Open WebCraft")), (WhenAppClosed::Error, tr("Say that WebCraft is closed"))] {
                    if ui.radio(settings.when_app_closed == choice, label).tip(when_closed_tip(choice)).clicked() {
                        settings.when_app_closed = choice;
                    }
                }
            });
            ui.add_space(6.0);
            crate::dialog::last_row(ui, |ui| {
                if ui.button(tr("Close")).tip(tr("Closes Preferences.")).clicked() {
                    close = true;
                }
            });
        });
        if settings != self.agents.settings {
            self.agents.settings = settings;
            self.agents.changed = true;
            self.status = if self.agents.settings.allow_agent_control {
                tr("Agents may use this window.").to_owned()
            } else {
                tr("Agents may not use this window.").to_owned()
            };
        }
        if close {
            self.focus_pages();
            self.status = tr("Closed the preferences.").to_owned();
        } else {
            self.prefs_dialog = Some(dialog);
        }
    }
}

impl Trial {
    /// How the file held up, in a sentence.
    fn said(&self) -> String {
        let name = self.file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        match &self.found {
            Ok(found) => tf(
                "Showing {file}: {done} of {all} texts translated, the rest in English.",
                &[("file", &ltr(&name)), ("done", &found.translated.to_string()), ("all", &webcraft_strings::strings().len().to_string())],
            ),
            Err(why) => tf("Couldn't read {file}: {why}. A translation file is text saved as UTF-8.", &[("file", &ltr(&name)), ("why", why)]),
        }
    }

    /// A sentence for each row that won't show, by line.
    fn mistakes(&self) -> Vec<String> {
        let Ok(found) = &self.found else { return Vec::new() };
        let unused =
            found.unused.iter().map(|(line, english)| (*line, tf("WebCraft shows no text that reads exactly “{english}”", &[("english", english)])));
        let mut rows: Vec<(usize, String)> = found.problems.iter().cloned().chain(unused).collect();
        rows.sort();
        rows.iter().map(|(line, why)| tf("line {n}: {why}", &[("n", &line.to_string()), ("why", why)])).collect()
    }
}

/// The letters of the translations in `tsv` that the editor's font doesn't have, each once.
fn undrawn_letters(ctx: &Context, tsv: &str) -> String {
    let translations = tsv.lines().filter(|line| !line.starts_with('#')).filter_map(|line| line.split('\t').nth(2));
    let letters: BTreeSet<char> = translations.flat_map(str::chars).filter(|c| !c.is_whitespace()).collect();
    ctx.fonts_mut(|fonts| letters.into_iter().filter(|c| !fonts.has_glyph(&egui::FontId::default(), *c)).collect())
}

/// What was asked for in the part of Preferences about trying a translation file.
enum TrialAsk {
    Choose,
    Again(PathBuf),
    Stop,
}

/// Try a translation file…, and while one is tried, a way to read it again after an edit and how it held up, line by line. What was
/// found stands below the buttons, so that they keep the keyboard when it changes.
fn trial_section(ui: &mut egui::Ui, trial: Option<&Trial>) -> Option<TrialAsk> {
    let mut asked = None;
    ui.horizontal_wrapped(|ui| {
        let choose = ui
            .button(tr("Try a translation file…"))
            .tip(tr("Shows WebCraft in a webcraft.tsv you are working on, until you close WebCraft. Nothing is saved or sent."));
        if choose.clicked() {
            asked = Some(TrialAsk::Choose);
        }
        if let Some(trial) = trial {
            if ui.button(tr("Read it again")).tip(tr("Reads the file again, for the changes you have saved in it since.")).clicked() {
                asked = Some(TrialAsk::Again(trial.file.clone()));
            }
            if ui.button(tr("Stop trying it")).tip(tr("Goes back to the language chosen above.")).clicked() {
                asked = Some(TrialAsk::Stop);
                choose.request_focus();
            }
        }
    });
    let Some(trial) = trial else { return asked };
    ui.label(trial.said());
    if !trial.undrawn.is_empty() {
        ui.label(tf("WebCraft's font doesn't have these letters yet: {letters}", &[("letters", &trial.undrawn)]));
    }
    let mistakes = trial.mistakes();
    if !mistakes.is_empty() {
        ui.label(tf("Rows that don't show ({n}):", &[("n", &mistakes.len().to_string())]));
        let row = ui.text_style_height(&egui::TextStyle::Body);
        if crate::dialog::is_tight(ui.ctx()) {
            for mistake in &mistakes {
                ui.add(egui::Label::new(mistake).truncate());
            }
            return asked;
        }
        egui::ScrollArea::vertical().id_salt("webcraft-translation-mistakes").max_height(row * 8.0).show_rows(
            ui,
            row,
            mistakes.len(),
            |ui, shown| {
                for mistake in mistakes.get(shown).into_iter().flatten() {
                    ui.add(egui::Label::new(mistake).truncate());
                }
            },
        );
    }
    asked
}

/// What each choice of "when WebCraft is closed" does.
fn when_closed_tip(choice: WhenAppClosed) -> &'static str {
    match choice {
        WhenAppClosed::Launch => tr("Opens WebCraft by itself when an agent asks for something."),
        _ => tr("Tells the agent that WebCraft is closed, and opens nothing."),
    }
}

/// The Language box: "Same as the system" first, then each language by its own name, English always. The new choice when one was
/// made.
fn language_choice(ui: &mut egui::Ui, chosen: &str) -> Option<String> {
    let languages = crate::i18n::languages();
    let auto = tr("Same as the system");
    let shown = if chosen == crate::i18n::AUTO {
        auto.to_owned()
    } else {
        languages.iter().find(|(code, _)| code == chosen).map_or_else(|| chosen.to_owned(), |(_, name)| name.clone())
    };
    let mut picked = None;
    ui.horizontal(|ui| {
        let label = ui.label(tr("Language"));
        egui::ComboBox::from_id_salt("webcraft-preferences-language")
            .selected_text(shown)
            .show_ui(ui, |ui| {
                if crate::dialog::is_tight(ui.ctx()) {
                    crate::narrow::for_a_finger(ui);
                }
                let follow = ui
                    .selectable_label(chosen == crate::i18n::AUTO, auto)
                    .tip(tr("Shows WebCraft in your system's language, or in English when WebCraft doesn't have that one yet."));
                if follow.clicked() && chosen != crate::i18n::AUTO {
                    picked = Some(crate::i18n::AUTO.to_owned());
                }
                for (code, name) in &languages {
                    if ui.selectable_label(chosen == code, name.as_str()).tip(tr("Shows WebCraft in this language.")).clicked() && chosen != code {
                        picked = Some(code.clone());
                    }
                }
            })
            .response
            .labelled_by(label.id)
            .tip(tr("The language WebCraft's menus and panels are shown in. Words with no translation yet are shown in English."));
    });
    picked
}
