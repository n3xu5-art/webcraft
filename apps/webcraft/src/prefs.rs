//! What WebCraft remembers between runs.

use craft_settings::Settings;
use serde::{Deserialize, Serialize};

/// The settings file's contents. Missing keys fall back to these defaults.
#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Prefs {
    /// Full paths of the files opened or saved most recently, the newest first (at most five).
    pub recent: Vec<String>,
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
}
