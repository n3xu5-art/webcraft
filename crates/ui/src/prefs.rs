//! What WebCraft remembers between runs: the one settings type for both builds. The desktop app keeps it in
//! `config.toml` (`craft_settings::SettingsStore`); the web build keeps the same TOML text in the browser's storage.
//! Same app id, same schema version, same migrations.

use craft_control::agents::AgentSettings;
use craft_settings::Settings;
use serde::{Deserialize, Serialize};

use crate::AreaSizes;

/// The settings file's contents. Missing keys fall back to these defaults.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Prefs {
    /// Full paths of the files opened or saved most recently, the newest first (at most five).
    pub recent: Vec<String>,
    /// The width of the left area (Pages and Layers), in points. Missing or out of range, the
    /// editor uses its default.
    pub left_width: Option<f32>,
    /// The width of the right area (Properties), in points.
    pub right_width: Option<f32>,
    /// The height of the bottom area (Code and Problems), in points.
    pub bottom_height: Option<f32>,
    /// Simple mode, as the person last chose it on this computer (View, Simple mode); a site that was handed over turns it
    /// on whatever this says.
    pub simple: bool,
    /// Whether agents may use the window and what to do when it is closed: the `[agents]` section,
    /// in the camelCase craft-control writes it. `webcraft-cli mcp` reads this one section.
    pub agents: AgentSettings,
    /// The person has answered the first-run question about agents (WC-21). Missing, or false, the
    /// desktop asks again. The web build keeps the key and never asks: it has no agents.
    pub agents_asked: bool,
    /// The person has been offered the tour (WC-30), whatever they answered. The web build keeps the key and never offers.
    pub tour_offered: bool,
    /// The step of the tour to pick up at, 0 to 6; 0 for a tour not started or finished.
    pub tour_step: u8,
    /// The editor's language (issue #17): `"auto"` for the system's (the browser's in the web build), else a language's code. One
    /// that isn't offered shows English.
    pub language: String,
    /// The limits WebCraft keeps on this machine against hostile files and hosts (`[limits]`, design §38): today's values by
    /// default, 0 for no limit. The desktop app, the web build and `webcraft-cli` read them at start.
    pub limits: webcraft_model::limits::AppLimits,
}

/// WebCraft's agent settings before the person chooses: agents off (craft-control's own default lets them in; WebCraft asks
/// first, as the privacy bar wants). The CLI's `webcraft_mcp::webcraft_agent_defaults` is the same; a desktop test holds them equal.
fn agent_defaults() -> AgentSettings {
    let mut settings = AgentSettings::default();
    settings.allow_agent_control = false;
    settings
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            recent: Vec::new(),
            left_width: None,
            right_width: None,
            bottom_height: None,
            simple: false,
            agents: agent_defaults(),
            agents_asked: false,
            tour_offered: false,
            tour_step: 0,
            language: crate::i18n::AUTO.to_owned(),
            limits: webcraft_model::limits::AppLimits::default(),
        }
    }
}

impl Prefs {
    /// The area sizes as remembered, with the editor's defaults for what is missing or out of range.
    pub fn area_sizes(&self) -> AreaSizes {
        AreaSizes::from_saved(self.left_width, self.right_width, self.bottom_height)
    }

    /// Remembers `sizes`.
    pub fn set_area_sizes(&mut self, sizes: AreaSizes) {
        self.left_width = Some(sizes.left);
        self.right_width = Some(sizes.right);
        self.bottom_height = Some(sizes.bottom);
    }
}

impl Settings for Prefs {
    const APP_ID: &'static str = "webcraft";
    const SCHEMA_VERSION: u32 = 1;
}
