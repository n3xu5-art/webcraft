//! `webcraft-cli strings [--compare FILE]` (#17b, docs/design.md §31.3): the editor's English as a webcraft.tsv for a translator,
//! and how a translation file compares with it.

mod common;

use common::{fresh_folder, run};

fn out(output: &std::process::Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn the_template_has_a_row_for_every_string_with_the_translation_empty() {
    let done = run(&["strings".as_ref()]);
    assert!(done.status.success());
    let text = out(&done);
    assert!(text.starts_with("# WebCraft "));
    let rows: Vec<&str> = text.lines().filter(|l| !l.starts_with('#')).collect();
    assert_eq!(rows.len(), webcraft_strings::strings().len());
    assert!(rows.iter().all(|r| r.starts_with('\t') && r.ends_with('\t') && r.matches('\t').count() == 2));
    assert!(rows.contains(&"\tSave\t"));
}

#[test]
fn the_template_compares_clean_and_a_stale_file_names_its_lines() {
    let dir = fresh_folder("strings-compare");
    let fresh = dir.join("fresh.tsv");
    std::fs::write(&fresh, out(&run(&["strings".as_ref()]))).unwrap();
    let done = run(&["strings".as_ref(), "--compare".as_ref(), fresh.as_os_str()]);
    assert!(done.status.success(), "{}", out(&done));
    assert!(out(&done).ends_with("0 gone, 0 missing, 0 unreadable\n"));

    let stale = dir.join("stale.tsv");
    std::fs::write(&stale, "\tSave\tEnregistrer\n\tA button that went away\tx\nnot a row\n").unwrap();
    let done = run(&["strings".as_ref(), "--compare".as_ref(), stale.as_os_str(), "--json".as_ref()]);
    assert_eq!(done.status.code(), Some(1));
    let json: serde_json::Value = serde_json::from_str(&out(&done)).unwrap();
    assert_eq!(json["gone"][0]["line"], 2);
    assert_eq!(json["gone"][0]["english"], "A button that went away");
    assert_eq!(json["unreadable"], serde_json::json!([3]));
    assert!(!json["missing"].as_array().unwrap().iter().any(|s| s == "Save"));
}
