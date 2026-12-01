//! Embeds the catalogue: reads `catalogue/*/` at the repository root and writes `embedded.rs` into `OUT_DIR`, one
//! `include_str!` for each entry's `entry.json` and `fragment.webcraft` and for its `rating.json` when it has one.
//! What the editor shows is therefore the very text that was committed, read through the same parsers at run time.
//! A folder with no `entry.json` or no fragment stops the build, with its name.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn main() {
    if let Err(why) = run() {
        println!("cargo::error=webcraft-catalogue: {why}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let manifest = std::env::var("CARGO_MANIFEST_DIR").map_err(|e| e.to_string())?;
    let out = PathBuf::from(std::env::var("OUT_DIR").map_err(|e| e.to_string())?);
    let root = Path::new(&manifest).join("../../catalogue");
    println!("cargo::rerun-if-changed={}", root.display());
    let mut ids: Vec<String> = Vec::new();
    for item in std::fs::read_dir(&root).map_err(|e| format!("{}: {e}", root.display()))?.flatten() {
        if item.path().is_dir()
            && let Some(name) = item.file_name().to_str()
        {
            ids.push(name.to_owned());
        }
    }
    ids.sort();
    let mut text = String::from("/// Each entry's folder name, then its `entry.json`, `fragment.webcraft` and, when it has one, `rating.json`.\n");
    text.push_str("pub(crate) static EMBEDDED: &[(&str, &str, &str, Option<&str>)] = &[\n");
    for id in &ids {
        let dir = root.join(id);
        for needed in ["entry.json", "fragment.webcraft"] {
            if !dir.join(needed).is_file() {
                return Err(format!("catalogue/{id}/ has no {needed}"));
            }
        }
        let path = |name: &str| format!("concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/../../catalogue/{id}/{name}\")");
        let record = if dir.join("rating.json").is_file() { format!("Some(include_str!({}))", path("rating.json")) } else { "None".to_owned() };
        writeln!(text, "    ({id:?}, include_str!({}), include_str!({}), {record}),", path("entry.json"), path("fragment.webcraft"))
            .map_err(|e| e.to_string())?;
    }
    text.push_str("];\n");
    std::fs::write(out.join("embedded.rs"), text).map_err(|e| e.to_string())
}
