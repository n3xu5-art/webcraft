//! What WebCraft's settings file says about agents, read by the CLI before every tool call.
//!
//! The desktop app keeps `[agents]` in its `config.toml` (`craft_control::agents::AgentSettings`,
//! saved in camelCase as craft-control writes it) beside its own preferences. The CLI reads that
//! one section and nothing else, never writes the file and never creates the folder. A file it
//! cannot read or understand counts as agents not allowed: failing shut is the safe side.

use std::io::Read;
use std::path::{Path, PathBuf};

use craft_control::agents::AgentSettings;
use craft_settings::paths::{Location, Portable, Probe, Rule, resolve};
use craft_settings::store::CONFIG_FILE;
use craft_settings::{Settings, document};
use serde::{Deserialize, Serialize};

/// The id of the app's settings folder (`~/.config/webcraft`, or `WEBCRAFT_CONFIG_DIR`), and the id
/// the launcher's list names.
pub const APP_ID: &str = "webcraft";

/// The largest settings file read; anything bigger is not one.
const MAX_BYTES: u64 = 1 << 20;

/// The key of the section in `config.toml`.
const SECTION: &str = "agents";

/// WebCraft's agent settings before the person chooses: agents off. craft-control's own default
/// lets them in; WebCraft asks the person first (in Preferences), as n3xu5's privacy bar wants
/// stronger options opt-in. The app and the CLI both start from this.
pub fn webcraft_agent_defaults() -> AgentSettings {
    let mut settings = AgentSettings::default();
    settings.allow_agent_control = false;
    settings
}

/// The one section of the settings file the CLI reads. The app's own preferences have the same key
/// with the same type; a test of the app reads what it wrote through this.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct AgentPrefs {
    pub agents: AgentSettings,
}

impl Default for AgentPrefs {
    fn default() -> Self {
        AgentPrefs { agents: webcraft_agent_defaults() }
    }
}

impl Settings for AgentPrefs {
    const APP_ID: &'static str = APP_ID;
    const SCHEMA_VERSION: u32 = 1;
}

/// The app's settings folder, by the rules every Craft app follows; `None` when there is none
/// (`WEBCRAFT_CONFIG_DIR` set but empty: the app keeps nothing on disk then).
pub fn settings_dir() -> Option<PathBuf> {
    let portable = Portable { markers: AgentPrefs::PORTABLE_MARKERS, dir: AgentPrefs::PORTABLE_DIR };
    let resolved = resolve(APP_ID, &portable, &Location::Auto, &Probe::default());
    match resolved.rule {
        Rule::Isolated(_) | Rule::Memory => None,
        _ => resolved.dir,
    }
}

/// What the settings file in `dir` says about agents: the defaults when there is no file, and
/// agents not allowed when there is one that can't be read, parsed or understood.
pub fn read_agent_settings(dir: &Path) -> AgentSettings {
    let shut = webcraft_agent_defaults();
    let path = dir.join(CONFIG_FILE);
    let file = match std::fs::File::open(&path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return webcraft_agent_defaults(),
        Err(_) => return shut,
    };
    let mut text = String::new();
    if file.take(MAX_BYTES + 1).read_to_string(&mut text).is_err() || text.len() as u64 > MAX_BYTES {
        return shut;
    }
    let Ok(doc) = document::parse(&text) else { return shut };
    let (prefs, errors) = document::deserialize_sections::<AgentPrefs>(&doc);
    if errors.iter().any(|e| e.section == SECTION) { shut } else { prefs.agents }
}

/// The one section of the settings file that holds the person's limits (`[limits]`, design §38).
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct LimitPrefs {
    pub limits: webcraft_model::limits::AppLimits,
}

impl Settings for LimitPrefs {
    const APP_ID: &'static str = APP_ID;
    const SCHEMA_VERSION: u32 = 1;
}

/// What the settings file in `dir` says about limits: today's values when there is no file, or one that can't be read, parsed or
/// understood. The defaults are the guards, so a damaged file keeps them.
pub fn read_app_limits(dir: &Path) -> webcraft_model::limits::AppLimits {
    let Ok(file) = std::fs::File::open(dir.join(CONFIG_FILE)) else { return Default::default() };
    let mut text = String::new();
    if file.take(MAX_BYTES + 1).read_to_string(&mut text).is_err() || text.len() as u64 > MAX_BYTES {
        return Default::default();
    }
    let Ok(doc) = document::parse(&text) else { return Default::default() };
    let (prefs, errors) = document::deserialize_sections::<LimitPrefs>(&doc);
    if errors.iter().any(|e| e.section == "limits") { Default::default() } else { prefs.limits }
}

/// Reads `[limits]` from the app's settings file, when there is one, and keeps to it from here on.
pub fn install_app_limits() {
    if let Some(dir) = settings_dir() {
        webcraft_model::limits::install(read_app_limits(&dir));
    }
}
