//! What WebCraft remembers between runs. The settings type itself is `webcraft_ui::Prefs`, shared with the web build
//! (which keeps the same TOML in the browser's storage); this file keeps what only the desktop does with it.
//! `agents_asked` on that type is the desktop's first-run question (WC-21). The web build never asks.

pub use webcraft_ui::Prefs;

#[cfg(test)]
mod tests {
    use std::path::Path;

    use craft_settings::{Settings, SettingsStore};
    use webcraft_ui::AreaSizes;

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
    fn the_limits_survive_a_restart_and_the_cli_reads_what_the_app_wrote() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-scratch/prefs-limits");
        let _ = std::fs::remove_dir_all(&dir);
        let (mut store, _) = SettingsStore::<Prefs>::open_at(&dir);
        assert_eq!(store.get().limits, webcraft_model::limits::AppLimits::default(), "today's values before anything is set");
        store.update(|p| {
            p.limits.files.site_bytes = 0;
            p.limits.import.folder_pages = 9;
            p.limits.publish.listing_pages = 3;
            p.limits.check.pages = 7;
            p.limits.notes.open_bytes = 1;
        });
        assert!(store.flush().is_ok());
        let (again, _) = SettingsStore::<Prefs>::open_at(&dir);
        assert_eq!(again.get().limits, store.get().limits);
        assert_eq!(webcraft_mcp::read_app_limits(&dir), store.get().limits, "the CLI reads the same section");
    }

    #[test]
    fn the_defaults_are_the_same_on_the_desktop_and_for_the_cli() {
        assert_eq!(Prefs::default().agents, webcraft_mcp::webcraft_agent_defaults());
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

    #[test]
    fn an_older_file_keeps_its_agent_choice_and_still_needs_the_question() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-scratch/prefs-asked");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(std::fs::create_dir_all(&dir).is_ok());
        // A file from before the question: the agent's switch stays, and the question is still to come.
        let older = "schema_version = 1\n[agents]\nallowAgentControl = true\n";
        assert!(std::fs::write(dir.join("config.toml"), older).is_ok());
        let (mut store, _) = SettingsStore::<Prefs>::open_at(&dir);
        assert!(store.get().agents.allow_agent_control, "an existing file keeps what it says");
        assert!(!store.get().agents_asked, "no agents_asked key: the desktop still asks");

        store.update(|p| p.agents_asked = true);
        assert!(store.flush().is_ok());
        let text = std::fs::read_to_string(dir.join("config.toml")).unwrap_or_default();
        assert!(text.contains("agents_asked = true") && text.contains("allowAgentControl = true"), "{text}");
        let (again, _) = SettingsStore::<Prefs>::open_at(&dir);
        assert!(again.get().agents_asked);
        assert!(again.get().agents.allow_agent_control);
    }
}
