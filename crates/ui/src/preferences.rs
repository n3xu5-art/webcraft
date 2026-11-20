//! Edit → Preferences…: what the person decides about the app itself. For now that is Agents
//! (`docs/design.md` §11.2): whether agents may use this window, and what an agent's call does
//! while WebCraft is closed. The folders agents may read and write are not offered until WC-11c.
//!
//! The dialog changes the settings at once, as the Site settings dialog changes the site. The
//! settings themselves live in the desktop app (it saves them and listens for agents when they
//! allow it); this crate only shows and edits them: [`App::agent_settings`] and
//! [`App::take_agent_settings_change`].

use craft_control::agents::{AgentSettings, WhenAppClosed};
use egui::accesskit::Role;
use egui::{Context, Id, Key, Modifiers};

use crate::App;
use crate::tr;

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

    /// Opens the Preferences dialog.
    pub(crate) fn open_preferences(&mut self) {
        self.prefs_dialog = Some(PrefsDialog { fresh: true });
    }

    /// The Preferences dialog, while it is open. Esc or Close closes it and gives the keyboard
    /// back to the Pages list.
    pub(crate) fn preferences_modal(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.prefs_dialog.take() else { return };
        let mut close = false;
        let mut settings = self.agents.settings.clone();
        let switch_on = self.agents.switch_on;
        egui::Modal::new(Id::unique("webcraft-preferences-dialog")).show(ctx, |ui| {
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
            ui.strong(tr("Agents"));
            let allow = ui.checkbox(&mut settings.allow_agent_control, tr("Let agents use this window"));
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
                    if ui.radio(settings.when_app_closed == choice, label).clicked() {
                        settings.when_app_closed = choice;
                    }
                }
            });
            ui.add_space(6.0);
            if ui.button(tr("Close")).clicked() {
                close = true;
            }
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
