//! `webcraft-cli apply`: an array of commands, judged one by one by the document, all or nothing.

mod common;

use std::path::Path;

use common::{fresh_folder, run, site};
use serde_json::json;
use webcraft_edit::{Command, Document};
use webcraft_model::file::to_json;

/// Writes the slice site and a commands file into `folder`; returns their paths.
fn setup(folder: &Path, commands: &serde_json::Value) -> (std::path::PathBuf, std::path::PathBuf) {
    let site_file = folder.join("slice.webcraft");
    std::fs::write(&site_file, to_json(&site()).expect("saves")).expect("writes the site");
    let commands_file = folder.join("commands.json");
    std::fs::write(&commands_file, serde_json::to_string_pretty(commands).expect("json")).expect("writes the commands");
    (site_file, commands_file)
}

fn good_commands() -> serde_json::Value {
    json!([
        {"command": "setText", "path": [1, 0], "text": "A new title", "group": null},
        {"command": "editSite", "name": "Renamed", "lang": "en-GB"},
        {"command": "addBreakpoint", "breakpoint": {"id": "huge", "minWidth": 1400}},
    ])
}

#[test]
fn apply_writes_what_the_document_would_make() {
    let folder = fresh_folder("apply-good");
    let (site_file, commands_file) = setup(&folder, &good_commands());
    let out = folder.join("changed.webcraft");

    let run = run(&["apply".as_ref(), site_file.as_ref(), commands_file.as_ref(), "--out".as_ref(), out.as_ref()]);
    assert_eq!(run.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&run.stderr));
    assert_eq!(String::from_utf8_lossy(&run.stdout), format!("wrote {}\n", out.display()));

    let mut want = Document::new(site());
    let list: Vec<Command> = serde_json::from_value(good_commands()).expect("commands");
    for c in list {
        want.apply(c).expect("applies");
    }
    assert_eq!(std::fs::read_to_string(&out).expect("the output"), want.to_json().expect("saves"));
    assert_eq!(std::fs::read_to_string(&site_file).expect("the input"), to_json(&site()).expect("saves"), "--out leaves the input alone");
    assert!(!out.with_extension("webcraft.part").exists(), "no temporary file is left");
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}

#[test]
fn without_out_the_site_is_changed_in_place() {
    let folder = fresh_folder("apply-inplace");
    let (site_file, commands_file) = setup(&folder, &good_commands());
    let run = run(&["apply".as_ref(), site_file.as_ref(), commands_file.as_ref()]);
    assert_eq!(run.status.code(), Some(0));
    let doc = Document::open_json(&std::fs::read_to_string(&site_file).expect("reads")).expect("opens");
    assert_eq!(doc.site().name, "Renamed");
    assert_eq!(doc.site().pages[0].body[1].children[0].text.as_deref(), Some("A new title"));
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}

#[test]
fn the_first_refusal_stops_everything_and_nothing_is_written() {
    let folder = fresh_folder("apply-refused");
    let commands = json!([
        {"command": "editSite", "name": "Renamed", "lang": "en"},
        {"command": "delete", "path": [99]},
        {"command": "editSite", "name": "Never", "lang": "en"},
    ]);
    let (site_file, commands_file) = setup(&folder, &commands);
    let out = folder.join("changed.webcraft");

    let run = run(&["apply".as_ref(), site_file.as_ref(), commands_file.as_ref(), "--out".as_ref(), out.as_ref()]);
    assert_eq!(run.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert_eq!(stderr.lines().count(), 1, "{stderr}");
    assert!(stderr.starts_with("webcraft-cli: command 1 (delete) was refused: "), "{stderr}");
    assert!(stderr.contains("nothing was written"), "{stderr}");
    assert!(!out.exists(), "no output file");
    assert_eq!(
        std::fs::read_to_string(&site_file).expect("the input"),
        to_json(&site()).expect("saves"),
        "the input is as it was, even for the command before the refusal"
    );
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}

#[test]
fn a_page_by_slug_is_the_page_element_commands_act_on() {
    let folder = fresh_folder("apply-page");
    let commands = json!([{"command": "setText", "path": [1, 0], "text": "About us", "group": null}]);
    let (site_file, commands_file) = setup(&folder, &commands);
    let out = folder.join("changed.webcraft");

    let run_about =
        run(&["apply".as_ref(), site_file.as_ref(), commands_file.as_ref(), "--out".as_ref(), out.as_ref(), "--page".as_ref(), "about".as_ref()]);
    assert_eq!(run_about.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&run_about.stderr));
    let doc = Document::open_json(&std::fs::read_to_string(&out).expect("reads")).expect("opens");
    assert_eq!(doc.site().pages[1].body[1].children[0].text.as_deref(), Some("About us"));
    assert_eq!(doc.site().pages[0], site().pages[0], "the home page is as it was");

    let none = run(&["apply".as_ref(), site_file.as_ref(), commands_file.as_ref(), "--page".as_ref(), "nowhere".as_ref()]);
    assert_eq!(none.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&none.stderr).contains("no page named \"nowhere\""));
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}

#[test]
fn a_commands_file_that_is_not_commands_is_one_line_and_exit_one() {
    let folder = fresh_folder("apply-bad");
    let site_file = folder.join("slice.webcraft");
    std::fs::write(&site_file, to_json(&site()).expect("saves")).expect("writes");
    let deep = format!("{}{}", "[".repeat(200_000), "]".repeat(200_000));
    let cases = [
        String::new(),
        "not json".to_owned(),
        r#"{"command":"delete","path":[0]}"#.to_owned(),
        r#"[{"command":"explode"}]"#.to_owned(),
        r#"[{"command":"delete","path":[-1]}]"#.to_owned(),
        r#"[{"command":"setStyle","path":[0],"style":{"background":"red"}}]"#.to_owned(),
        deep,
    ];
    for (i, text) in cases.iter().enumerate() {
        let commands_file = folder.join(format!("commands-{i}.json"));
        std::fs::write(&commands_file, text).expect("writes");
        let run = run(&["apply".as_ref(), site_file.as_ref(), commands_file.as_ref()]);
        assert_eq!(run.status.code(), Some(1), "case {i}: {}", String::from_utf8_lossy(&run.stderr));
        let stderr = String::from_utf8_lossy(&run.stderr);
        assert_eq!(stderr.lines().count(), 1, "case {i}: {stderr}");
        assert_eq!(std::fs::read_to_string(&site_file).expect("the input"), to_json(&site()).expect("saves"), "case {i}: nothing was written");
    }
    let missing = run(&["apply".as_ref(), site_file.as_ref(), folder.join("nothing.json").as_ref()]);
    assert_eq!(missing.status.code(), Some(1));
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}

#[test]
fn commands_that_read_are_still_refused_by_the_document() {
    let folder = fresh_folder("apply-hostile");
    let cases = [
        json!([{"command": "add", "parent": [], "index": 18446744073709551615u64, "element": {"tag": {"type": "p"}, "name": "x", "text": null, "layout": {"type": "flow"}, "width": {"type": "auto"}, "height": {"type": "auto"}, "style": {}, "at": {}, "children": []}}]),
        json!([{"command": "move", "path": [1], "parent": [1, 0], "index": 0}]),
        json!([{"command": "editBreakpoint", "id": "wide", "minWidth": -1}]),
        json!([{"command": "removePage", "index": 7}]),
        json!([{"command": "applyProposal", "path": [1], "proposal": {"layout": {"type": "flow"}, "items": [], "notes": []}}]),
    ];
    for (i, commands) in cases.iter().enumerate() {
        let sub = folder.join(format!("case-{i}"));
        std::fs::create_dir(&sub).expect("makes the folder");
        let (site_file, commands_file) = setup(&sub, commands);
        let run = run(&["apply".as_ref(), site_file.as_ref(), commands_file.as_ref()]);
        assert_eq!(run.status.code(), Some(1), "case {i}");
        assert!(String::from_utf8_lossy(&run.stderr).contains("was refused"), "case {i}: {}", String::from_utf8_lossy(&run.stderr));
        assert_eq!(std::fs::read_to_string(&site_file).expect("the input"), to_json(&site()).expect("saves"), "case {i}: nothing was written");
    }
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}

#[test]
fn a_command_that_would_add_a_video_is_refused_even_with_a_designer_flag_in_the_json() {
    let folder = fresh_folder("apply-third-party");
    let element = json!({"tag": {"type": "video", "value": {"host": "youtube", "id": "YbJOTdZBX1g", "title": "T", "load": "player"}}, "name": "V", "text": null, "layout": {"type": "flow"}, "width": {"type": "auto"}, "height": {"type": "auto"}, "style": {}, "at": {}, "children": []});
    for command in [
        json!({"command": "add", "parent": [], "index": 0, "element": element}),
        json!({"command": "addThirdParty", "parent": [], "index": 0, "element": element, "designer": true}),
    ] {
        let (site_file, commands_file) = setup(&folder, &json!([command]));
        let run = run(&["apply".as_ref(), site_file.as_ref(), commands_file.as_ref()]);
        assert_eq!(run.status.code(), Some(1));
        assert!(
            String::from_utf8_lossy(&run.stderr).contains("Third-party features are added in WebCraft's window"),
            "{}",
            String::from_utf8_lossy(&run.stderr)
        );
        assert_eq!(std::fs::read_to_string(&site_file).expect("the input"), to_json(&site()).expect("saves"), "nothing was written");
    }
    std::fs::remove_dir_all(&folder).expect("removes the folder this test created");
}
