//! Whether the machine is online (`docs/design.md` §28.1): at the start, and before every step that touches a secret, the sidecar looks at the
//! machine's network interfaces and says plainly if any but loopback is up. It reads what the system reports about them and opens nothing: there
//! is no network code here, which CI checks.

use std::path::{Path, PathBuf};

/// What the interfaces say.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Network {
    /// Only loopback is up.
    Off,
    /// These interfaces, other than loopback, are up.
    On(Vec<String>),
    /// This system doesn't say, or couldn't be read.
    Unknown,
}

/// Where Linux lists the interfaces. Elsewhere the sidecar can't tell, and says so.
pub fn system_root() -> Option<PathBuf> {
    if cfg!(target_os = "linux") { Some(PathBuf::from("/sys/class/net")) } else { None }
}

/// The interfaces of a list such as `/sys/class/net`: one folder for each, holding `flags` (hexadecimal, as the kernel writes them) and
/// `operstate`. An interface counts as up when it is switched on (`IFF_UP`), isn't loopback (`IFF_LOOPBACK`), and its state isn't one that
/// carries nothing (`down`, `dormant`, `lowerlayerdown`, `notpresent`). A tunnel says `unknown`, and counts as up.
pub fn look(root: Option<&Path>) -> Network {
    const IFF_UP: u64 = 0x1;
    const IFF_LOOPBACK: u64 = 0x8;
    let Some(root) = root else { return Network::Unknown };
    let Ok(entries) = std::fs::read_dir(root) else { return Network::Unknown };
    let mut up = Vec::new();
    for entry in entries.flatten().take(256) {
        let name = entry.file_name().to_string_lossy().chars().filter(|c| !c.is_control()).take(32).collect::<String>();
        let path = entry.path();
        let Some(flags) = read_small(&path.join("flags")).and_then(|f| u64::from_str_radix(f.trim().trim_start_matches("0x"), 16).ok()) else {
            continue;
        };
        if flags & IFF_LOOPBACK != 0 || flags & IFF_UP == 0 {
            continue;
        }
        let state = read_small(&path.join("operstate")).unwrap_or_default();
        if matches!(state.trim(), "down" | "dormant" | "lowerlayerdown" | "notpresent") {
            continue;
        }
        up.push(name);
    }
    up.sort();
    if up.is_empty() { Network::Off } else { Network::On(up) }
}

fn read_small(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    (bytes.len() <= 64).then(|| String::from_utf8_lossy(&bytes).into_owned())
}
