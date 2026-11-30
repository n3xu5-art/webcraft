//! What WebCraft remembers between runs.

use craft_control::agents::AgentSettings;
use craft_settings::Settings;
use serde::{Deserialize, Serialize};
use webcraft_ui::AreaSizes;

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
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            recent: Vec::new(),
            left_width: None,
            right_width: None,
            bottom_height: None,
            simple: false,
            agents: webcraft_mcp::webcraft_agent_defaults(),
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

#[cfg(test)]
mod tests {
    use std::path::Path;

    use craft_settings::SettingsStore;

    use super::*;

    #[test]
    fn the_recent_files_survive_a_restart() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-scratch/prefs");
        let _ = std::fs::remove_dir_all(&dir);
        let (mut store, _) = SettingsStore::<Prefs>::open_at(&dir);
        assert!(store.get().recent.is_empty(), "nothing is remembered before anything is opened");
        store.update(|p| p.recent = vec!["/a.webcraft".into(), "/b.webcraft".into()]);
        assert!(store.flush().is_ok());
        let (again, _) = SettingsStore::<Prefs>::open_at(&dir);
        assert_eq!(again.get().recent, ["/a.webcraft", "/b.webcraft"]);
    }

    #[test]
    fn the_area_sizes_survive_a_restart_and_bad_ones_fall_back() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-scratch/prefs-sizes");
        let _ = std::fs::remove_dir_all(&dir);
        let (mut store, _) = SettingsStore::<Prefs>::open_at(&dir);
        assert_eq!(store.get().area_sizes(), AreaSizes::default(), "nothing remembered: the defaults");
        let sizes = AreaSizes { left: 320.0, right: 300.0, bottom: 200.0 };
        store.update(|p| p.set_area_sizes(sizes));
        assert!(store.flush().is_ok());
        let (again, _) = SettingsStore::<Prefs>::open_at(&dir);
        assert_eq!(again.get().area_sizes(), sizes);

        // A value that is missing or out of range falls back to that area's default.
        let odd = Prefs { left_width: Some(5000.0), right_width: None, bottom_height: Some(f32::NAN), ..Prefs::default() };
        assert_eq!(odd.area_sizes(), AreaSizes::default());
    }

    #[test]
    fn the_agent_settings_survive_a_restart_and_the_cli_reads_what_the_app_wrote() {
        use craft_control::agents::WhenAppClosed;

        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-scratch/prefs-agents");
        let _ = std::fs::remove_dir_all(&dir);
        let (mut store, _) = SettingsStore::<Prefs>::open_at(&dir);
        assert!(!store.get().agents.allow_agent_control, "agents are off until the person turns them on in Preferences");
        assert_eq!(webcraft_mcp::read_agent_settings(&dir), store.get().agents, "no file yet: the same defaults on both sides");

        let mut agents = store.get().agents.clone();
        agents.allow_agent_control = true;
        agents.when_app_closed = WhenAppClosed::Error;
        store.update(|p| p.agents = agents.clone());
        assert!(store.flush().is_ok());
        let (again, _) = SettingsStore::<Prefs>::open_at(&dir);
        assert_eq!(again.get().agents, agents);
        // The CLI reads the one section the app wrote, from the same folder, in the same names.
        assert_eq!(webcraft_mcp::read_agent_settings(&dir), agents);
        let text = std::fs::read_to_string(dir.join("config.toml")).unwrap();
        assert!(text.contains("[agents]") && text.contains("allowAgentControl = true") && text.contains("whenAppClosed = \"error\""), "{text}");
        assert_eq!(<Prefs as Settings>::APP_ID, webcraft_mcp::APP_ID, "one folder for both");
    }
}
