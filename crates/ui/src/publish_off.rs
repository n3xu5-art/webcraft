//! The Publish area in a build without `webcraft-publish` (the web build, WC-18a1): the same names the window and the agent
//! tools call, and nothing to publish with. The real one is `publish.rs`, behind the `publish` feature.

use egui::{Context, Ui};

use crate::asked::{AgentVersion, Asked};
use crate::{App, tr};

fn unavailable() -> String {
    tr("Publishing isn't available here.").to_owned()
}

impl App {
    /// Nothing to forget.
    pub(crate) fn reset_publish(&mut self) {}

    /// No agent question and no draft exist here.
    pub(crate) fn publish_status_parts(&self) -> (Option<Asked>, Option<(String, String)>) {
        (None, None)
    }

    pub(crate) fn publish_busy(&self) -> bool {
        false
    }

    pub(crate) fn publish_dialog_open(&self) -> bool {
        false
    }

    pub(crate) fn publish_poll(&mut self, _ctx: &Context) {}

    pub(crate) fn publish_modals(&mut self, _ctx: &Context) {}

    pub(crate) fn agent_make_draft(&mut self) -> Result<(), String> {
        Err(unavailable())
    }

    pub(crate) fn agent_versions(&mut self) -> Result<(Vec<AgentVersion>, bool), String> {
        Err(unavailable())
    }

    pub(crate) fn claude_asks(&mut self, _put_back: bool, _which: Option<&str>) -> Result<String, String> {
        Err(unavailable())
    }

    /// Nothing to list.
    pub(crate) fn files_opened(&mut self) {}

    /// The Files area's contents: a sentence saying so.
    pub(crate) fn files_panel(&mut self, ui: &mut Ui) {
        ui.label(unavailable());
    }

    /// The Publish area's contents: a sentence saying so.
    pub(crate) fn publish_panel(&mut self, ui: &mut Ui) {
        ui.label(unavailable());
    }
}
