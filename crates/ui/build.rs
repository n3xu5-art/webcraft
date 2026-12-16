//! Embeds the editor's translations (issue #17, `docs/design.md` §31) from a checkout of the craft-i18n catalogs.
//!
//! `CRAFT_I18N_DIR` is an absolute path to that checkout. For each folder in its `locales/`, `$OUT_DIR/craft_i18n.rs` holds the
//! locale's shared `common.tsv` and WebCraft's own `webcraft.tsv` (either may be missing). Unset, the list is empty and the editor is
//! English only, so a developer's build and CI need nothing. With `CRAFT_I18N_REQUIRED=1` (releases) an unset or unreadable folder
//! stops the build, so a release can't ship English only by mistake.
//!
//! Nothing here parses a catalog: craft-i18n does that on first use, and its own CI checks every row.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// The catalog name WebCraft's rows are under in craft-i18n.
const APP: &str = "webcraft";

fn main() {
    println!("cargo::rerun-if-env-changed=CRAFT_I18N_DIR");
    println!("cargo::rerun-if-env-changed=CRAFT_I18N_REQUIRED");
    let required = std::env::var("CRAFT_I18N_REQUIRED").is_ok_and(|v| v.trim() == "1");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR")).join("craft_i18n.rs");
    let entries = match std::env::var_os("CRAFT_I18N_DIR").filter(|d| !d.is_empty()) {
        None if required => {
            println!("cargo::error=CRAFT_I18N_REQUIRED=1 but CRAFT_I18N_DIR is unset: a release must embed the translations");
            Vec::new()
        }
        None => Vec::new(),
        Some(dir) => match locales(Path::new(&dir)) {
            Ok(entries) => entries,
            Err(why) => {
                let level = if required { "error" } else { "warning" };
                println!("cargo::{level}=CRAFT_I18N_DIR: {why}; webcraft-ui embeds no translations");
                Vec::new()
            }
        },
    };
    let mut code = String::from("/// The embedded catalogs: (locale, shared catalog, WebCraft's catalog), written by `build.rs`.\n");
    code.push_str("pub static CRAFT_I18N: &craft_i18n::Embedded = &[\n");
    for (locale, common, app) in &entries {
        let _ = writeln!(code, "    ({locale:?}, {}, {}),", include(common.as_deref()), include(app.as_deref()));
    }
    code.push_str("];\n");
    if let Err(e) = std::fs::write(&out, code) {
        println!("cargo::error=can't write {}: {e}", out.display());
    }
}

/// `include_str!` of the file, or `""` when there is none.
fn include(path: Option<&Path>) -> String {
    match path.and_then(|p| p.to_str()) {
        Some(p) => format!("include_str!({p:?})"),
        None => "\"\"".to_owned(),
    }
}

type Entry = (String, Option<PathBuf>, Option<PathBuf>);

/// Each locale folder under `dir/locales`, sorted, with its two catalogs where they exist.
fn locales(dir: &Path) -> Result<Vec<Entry>, String> {
    if !dir.is_absolute() {
        return Err(format!("{} is not an absolute path", dir.display()));
    }
    let root = dir.join("locales");
    println!("cargo::rerun-if-changed={}", root.display());
    let read = std::fs::read_dir(&root).map_err(|e| format!("{}: {e}", root.display()))?;
    let mut out = Vec::new();
    for entry in read {
        let entry = entry.map_err(|e| format!("{}: {e}", root.display()))?;
        if !entry.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let Some(locale) = entry.file_name().to_str().map(str::to_owned) else { continue };
        // A locale code is letters, digits and hyphens; anything else isn't a locale folder.
        if locale.is_empty() || !locale.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            continue;
        }
        let file = |name: &str| {
            let path = entry.path().join(name);
            println!("cargo::rerun-if-changed={}", path.display());
            // `include_str!` takes a string, so a path that isn't UTF-8 can't be embedded.
            path.is_file().then_some(path).filter(|p| p.to_str().is_some())
        };
        let (common, app) = (file("common.tsv"), file(&format!("{APP}.tsv")));
        if common.is_some() || app.is_some() {
            out.push((locale, common, app));
        }
    }
    out.sort();
    Ok(out)
}
