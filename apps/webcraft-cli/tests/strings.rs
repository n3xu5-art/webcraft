//! `webcraft-cli strings [--compare FILE]` (#17b, docs/design.md §31.3): the editor's English as a webcraft.tsv for a translator,
//! and how a translation file compares with it.

mod common;

use common::{fresh_folder, run};

fn out(output: &std::process::Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn the_template_is_a_file_to_fill_in_with_no_mistakes_in_it() {
    let done = run(&["strings".as_ref()]);
    assert!(done.status.success());
    let text = out(&done);
    assert!(text.starts_with("# WebCraft ") && text.lines().any(|l| l == "\tSave\t"));
    let fresh = fresh_folder("strings-fresh").join("webcraft.tsv");
    std::fs::write(&fresh, text).unwrap();
    let done = run(&["strings".as_ref(), "--compare".as_ref(), fresh.as_os_str()]);
    assert!(done.status.success(), "{}", out(&done));
    assert!(out(&done).ends_with(&format!("\n0 of {} translated, 0 unused, 0 that can't be read\n", webcraft_strings::strings().len())));
}

#[test]
fn a_file_with_mistakes_fails_and_names_their_lines() {
    let stale = fresh_folder("strings-compare").join("stale.tsv");
    std::fs::write(&stale, "\tSave\tEnregistrer\n\tA button that went away\tx\nnot a row\n").unwrap();
    let done = run(&["strings".as_ref(), "--compare".as_ref(), stale.as_os_str(), "--json".as_ref()]);
    assert_eq!(done.status.code(), Some(1));
    let json: serde_json::Value = serde_json::from_str(&out(&done)).unwrap();
    assert_eq!(json["translated"], 1);
    assert_eq!(json["unused"], serde_json::json!([{"line": 2, "english": "A button that went away"}]));
    assert!(json["problems"][0].as_str().unwrap().starts_with("line 3: "));
    let missing = json["missing"].as_array().unwrap();
    assert!(!missing.iter().any(|s| s["english"] == "Save"));
    assert!(missing.contains(&serde_json::json!({"context": "size", "english": "Fill"})));
}
