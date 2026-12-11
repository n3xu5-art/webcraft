//! The MCP tools (WC-11b): each tool's schema accepts what it should and refuses what it
//! shouldn't, the list is what the README says, none takes a file, and a call goes where the
//! person's settings say.

mod common;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use common::strategies::command;
use common::validate::validate;
use craft_control::agents::{AgentSettings, Consent, WhenAppClosed};
use craft_mcp_server::{Effect, Server, Tools, check_arguments};
use proptest::prelude::*;
use serde_json::{Value, json};
use webcraft_mcp::{Config, HEADLESS, MAX_COMMANDS, NOT_ALLOWED, TOOL_NAMES, WebTools, effect, read_agent_settings, tool_list};

fn scratch(name: &str) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "webcraft-mcp-{}-{}-{name}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).expect("makes a scratch folder");
    dir
}

#[test]
fn the_tool_list_is_the_names_in_order_and_each_is_well_formed() {
    let tools = tool_list();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().expect("a name")).collect();
    assert_eq!(names, TOOL_NAMES);
    for tool in &tools {
        let name = tool["name"].as_str().expect("a name");
        assert!(tool["title"].as_str().is_some_and(|t| !t.is_empty()), "{name}");
        assert!(tool["description"].as_str().is_some_and(|t| t.len() > 40), "{name} describes itself");
        assert_eq!(tool["inputSchema"]["type"], "object");
        assert_eq!(tool["inputSchema"]["additionalProperties"], false, "{name} takes no argument it does not name");
        assert!(effect(name).is_some());
    }
    assert_eq!(effect("open_file"), None);
}

#[test]
fn apply_undo_redo_and_select_are_marked_as_changing_things_and_the_rest_as_reading() {
    for tool in tool_list() {
        let name = tool["name"].as_str().expect("a name");
        let changes = matches!(
            name,
            "apply"
                | "undo"
                | "redo"
                | "select"
                | "accept_note"
                | "dismiss_note"
                | "change_text"
                | "replace_picture"
                | "add_section_like"
                | "ask_to_publish"
                | "ask_to_put_back"
                | "insert_widget"
        );
        // The one tool that reaches outside the window: a draft on the host the person connected, never the live site.
        if name == "make_draft" {
            assert_eq!(effect(name), Some(Effect::Files));
            assert_eq!(tool["annotations"]["openWorldHint"], true);
            continue;
        }
        assert_eq!(tool["annotations"]["readOnlyHint"], !changes, "{name}");
        assert_eq!(effect(name), Some(if changes { Effect::Edits } else { Effect::ReadOnly }), "{name}");
        // Never destructive or open-world: nothing is deleted and no file is touched.
        assert_eq!(tool["annotations"]["destructiveHint"], false, "{name}");
        assert_eq!(tool["annotations"]["openWorldHint"], false, "{name}");
        let description = tool["description"].as_str().expect("a description");
        assert!(description.to_lowercase().contains("changes"), "{name} says what it changes: {description}");
    }
}

#[test]
fn no_tool_takes_a_file_a_folder_or_an_address() {
    for tool in tool_list() {
        let name = tool["name"].as_str().expect("a name");
        let props = tool["inputSchema"]["properties"].as_object().expect("properties");
        for (argument, schema) in props {
            // `text` and `href` are words and a link's address (change_text), `draft` and `version` a version's label: none is a file.
            assert!(
                ["commands", "page", "path", "note_id", "text", "href", "draft", "version", "id", "min"].contains(&argument.as_str()),
                "{name} takes `{argument}`"
            );
            if ["text", "href", "draft", "version"].contains(&argument.as_str()) {
                assert_eq!(schema["type"], "string", "{name}.{argument}");
            }
            if argument == "note_id" {
                assert_eq!(schema["type"], "string", "{name}: a note is named, never found by a file path");
            }
            if argument == "path" {
                assert_eq!(schema["type"], "array");
                assert_eq!(schema["items"]["type"], "integer", "{name}: a path is child indices");
            }
        }
        for banned in ["open", "save", "export", "import", "folder", "directory"] {
            assert_ne!(name, banned, "no tool named like a file action");
        }
    }
}

#[test]
fn every_tool_checks_good_and_bad_arguments() {
    let tools = tool_list();
    let good: [(&str, Value); 28] = [
        ("outline", json!({})),
        ("outline", json!({"page": 1})),
        ("get_element", json!({"path": [1, 0]})),
        ("get_element", json!({"path": [], "page": 0})),
        ("apply", json!({"commands": [{"command": "delete", "path": [0]}]})),
        ("undo", json!({})),
        ("redo", json!({})),
        ("select", json!({})),
        ("select", json!({"page": 1, "path": [0, 1]})),
        ("check", json!({})),
        ("fits", json!({"path": [2]})),
        ("page_html", json!({"page": 0})),
        ("review_notes", json!({})),
        ("accept_note", json!({"note_id": "blank:index:headline:0a1b2c3d"})),
        ("dismiss_note", json!({"note_id": "answer:index:name:0a1b2c3d"})),
        ("pages", json!({})),
        ("find", json!({"text": "opening hours"})),
        ("change_text", json!({"path": [1, 0], "text": "Hello"})),
        ("change_text", json!({"path": [1, 0], "page": 1, "href": "about"})),
        ("replace_picture", json!({"path": [1, 2]})),
        ("add_section_like", json!({"path": [1], "page": 0})),
        ("make_draft", json!({})),
        ("ask_to_publish", json!({})),
        ("ask_to_publish", json!({"draft": "4"})),
        ("publish_status", json!({})),
        ("ask_to_put_back", json!({"version": "3"})),
        ("versions", json!({})),
        ("site_guide", json!({})),
    ];
    for (tool, args) in &good {
        check_arguments(&tools, tool, args).unwrap_or_else(|e| panic!("{tool} {args}: {e}"));
    }
    let bad: [(&str, Value); 28] = [
        ("outline", json!({"page": "one"})),
        ("outline", json!({"file": "/etc/passwd"})),
        ("get_element", json!({})),
        ("get_element", json!({"path": "0"})),
        ("apply", json!({})),
        ("apply", json!({"commands": {}})),
        ("undo", json!({"steps": 2})),
        ("select", json!({"path": 3})),
        ("check", json!({"strict": true})),
        ("fits", json!({"path": null, "page": 1})),
        ("page_html", json!({"page": 1.5})),
        ("review_notes", json!({"note_id": "x"})),
        ("accept_note", json!({})),
        ("accept_note", json!({"note_id": "x", "path": "/tmp/a.json"})),
        ("dismiss_note", json!({"note_id": 3})),
        ("find", json!({})),
        ("find", json!({"text": 4})),
        ("change_text", json!({"text": "x"})),
        ("change_text", json!({"path": [0], "text": "x", "designer": true})),
        ("replace_picture", json!({"path": [0], "file": "/home/me/photo.png"})),
        ("replace_picture", json!({"path": [0], "src": "photo.png"})),
        ("ask_to_put_back", json!({})),
        ("ask_to_publish", json!({"designer": true})),
        ("make_draft", json!({"path": "/tmp/out"})),
        ("site_guide", json!({"file": "/tmp/guide.md"})),
        ("open_file", json!({"path": "/tmp/x.webcraft"})),
        ("save", json!({})),
        ("export", json!({"folder": "/tmp"})),
    ];
    for (tool, args) in &bad {
        assert!(check_arguments(&tools, tool, args).is_err(), "{tool} {args} should be refused");
    }
}

#[test]
fn applys_schema_holds_the_command_schema_and_every_reference_resolves() {
    let tools = tool_list();
    let apply = tools.iter().find(|t| t["name"] == "apply").expect("apply");
    let schema = &apply["inputSchema"];
    assert_eq!(schema["properties"]["commands"]["maxItems"], MAX_COMMANDS);
    assert_eq!(schema["properties"]["commands"]["minItems"], 1);
    let text = serde_json::to_string(schema).expect("json");
    for part in text.split("\"$ref\":\"#/$defs/").skip(1) {
        let name = part.split('"').next().expect("a name");
        assert!(schema["$defs"].get(name).is_some(), "no definition {name}");
    }
    assert!(schema["$defs"].get("command").is_some());
    assert!(schema["$defs"]["command"].get("$schema").is_none(), "the dialect is declared once, at the root of a schema");
    validate(schema, &json!({"commands": [{"command": "setText", "path": [0, 1], "text": "Hi", "group": null}]})).expect("a command matches");
    for bad in [
        json!({"commands": []}),
        json!({"commands": [{"command": "delete"}]}),
        json!({"commands": [{"command": "reformat"}]}),
        json!({"commands": [{"command": "delete", "path": ["0"]}]}),
        json!({}),
        json!({"commands": "delete"}),
    ] {
        assert!(validate(schema, &bad).is_err(), "{bad} should not match");
    }
}

proptest! {
    #[test]
    fn any_command_the_model_can_write_matches_the_apply_schema(c in command()) {
        let value = serde_json::to_value(&c).expect("a command is JSON");
        let apply = tool_list().into_iter().find(|t| t["name"] == "apply").expect("apply");
        let args = json!({"commands": [value]});
        prop_assert!(validate(&apply["inputSchema"], &args).is_ok(), "{}", args);
    }
}

/// The agents guide's tool table, in its order: the first column's names in code.
fn readme_tools() -> Vec<String> {
    let text = std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/guide/agents.md")).expect("reads the agents guide");
    let section = text.split("The tools (").nth(1).expect("the guide has the tools section");
    section
        .lines()
        .skip_while(|l| !l.starts_with("| Tool"))
        .skip(2)
        .take_while(|l| l.starts_with('|'))
        .filter_map(|l| l.trim_start_matches('|').split('|').next().map(|c| c.trim().trim_matches('`').to_owned()))
        .collect()
}

#[test]
fn the_tool_list_is_what_the_readme_says() {
    assert_eq!(readme_tools(), TOOL_NAMES);
}

// ---- The server -------------------------------------------------------------------------------------

#[test]
fn the_server_lists_the_tools_and_refuses_bad_arguments_as_a_result() {
    let dir = scratch("server");
    let mut server = Server::new(
        craft_mcp_server::Info { name: "webcraft", title: "WebCraft", version: "0", max_line: 1 << 20 },
        WebTools::new(Config::new(dir, |_| Consent::new(false, AgentSettings::default()))),
    )
    .with_options(craft_mcp_server::Options { tool_errors_as_results: true, ..Default::default() });
    let listed = server.handle_line(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#).expect("a reply");
    let listed: Value = serde_json::from_str(&listed).expect("json");
    assert_eq!(listed["result"]["tools"].as_array().map(Vec::len), Some(TOOL_NAMES.len()));
    let refused = server
        .handle_line(r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"apply","arguments":{"commands":7}}}"#)
        .expect("a reply");
    let refused: Value = serde_json::from_str(&refused).expect("json");
    assert_eq!(refused["result"]["isError"], true, "{refused}");
    assert!(refused["result"]["content"][0]["text"].as_str().is_some_and(|t| t.contains("commands")), "{refused}");
}

// ---- Where a call goes -------------------------------------------------------------------------------

fn tools_for(dir: &Path, allowed: bool, closed: WhenAppClosed) -> WebTools {
    let mut settings = AgentSettings::default();
    settings.when_app_closed = closed;
    WebTools::new(Config::new(dir.to_owned(), move |_| Consent::new(allowed, settings.clone())))
}

fn text(result: &Value) -> (bool, String) {
    (result["isError"].as_bool().unwrap_or(false), result["content"][0]["text"].as_str().unwrap_or_default().to_owned())
}

#[test]
fn with_no_window_the_persons_settings_decide_the_answer() {
    let dir = scratch("route");
    // Not let in (the launcher's switch, or the setting): one sentence that says what to turn on.
    let mut tools = tools_for(&dir, false, WhenAppClosed::Launch);
    assert_eq!(text(&tools.call("outline", &json!({}))), (true, NOT_ALLOWED.to_owned()));
    // Let in, but WebCraft is closed and the person chose to be told.
    let mut tools = tools_for(&dir, true, WhenAppClosed::Error);
    assert_eq!(text(&tools.call("outline", &json!({}))), (true, "WebCraft isn't running: open it, then try again.".to_owned()));
    // Let in, closed, and headless: the one sentence of WC-11b.
    let mut tools = tools_for(&dir, true, WhenAppClosed::Headless);
    assert_eq!(text(&tools.call("outline", &json!({}))), (true, HEADLESS.to_owned()));
    // Open it: this install has nothing to start from here, and says so rather than guessing.
    let mut tools = tools_for(&dir, true, WhenAppClosed::Launch);
    let (is_error, said) = text(&tools.call("outline", &json!({})));
    assert!(is_error && said.contains("can't start it from here"), "{said}");
}

#[test]
fn the_headless_tools_answer_every_call_with_the_one_sentence() {
    let mut tools = WebTools::headless();
    for tool in TOOL_NAMES {
        assert_eq!(text(&tools.call(tool, &json!({}))), (true, HEADLESS.to_owned()), "{tool}");
    }
    assert_eq!(
        HEADLESS,
        "WebCraft works with agents through its open window for now; working without it waits for the suite's shared folder lock (RFC-0015)."
    );
}

// ---- The settings file --------------------------------------------------------------------------------

fn write_config(dir: &Path, text: &str) {
    std::fs::write(dir.join("config.toml"), text).expect("writes the settings");
}

#[test]
fn the_saved_agent_settings_are_read_and_a_file_that_cant_be_understood_shuts_agents_out() {
    let dir = scratch("settings");
    assert_eq!(read_agent_settings(&dir), webcraft_mcp::webcraft_agent_defaults(), "no file: the defaults, as the app has them");
    assert!(!read_agent_settings(&dir).allow_agent_control, "agents are off until the person turns them on");

    write_config(&dir, "schema_version = 1\nrecent = [\"/a.webcraft\"]\n");
    assert!(!read_agent_settings(&dir).allow_agent_control, "a file without the section: the defaults (off)");

    write_config(
        &dir,
        "schema_version = 1\n[agents]\nallowAgentControl = false\nwhenAppClosed = \"error\"\ncontrolPort = 0\nreadRoot = \"\"\nwriteRoot = \"\"\n",
    );
    let off = read_agent_settings(&dir);
    assert!(!off.allow_agent_control);
    assert_eq!(off.when_app_closed, WhenAppClosed::Error);

    for broken in [
        "schema_version = 1\n[agents]\nallowAgentControl = \"yes\"\n",
        "schema_version = 1\n[agents]\nwhenAppClosed = \"sometimes\"\n",
        "this is = = not toml [",
    ] {
        write_config(&dir, broken);
        assert!(!read_agent_settings(&dir).allow_agent_control, "{broken:?} fails shut");
    }
    // Other sections may be wrong without shutting agents out.
    write_config(&dir, "schema_version = 1\n[agents]\nallowAgentControl = true\n");
    assert!(read_agent_settings(&dir).allow_agent_control);

    // Not a regular file, or too big: shut.
    std::fs::remove_file(dir.join("config.toml")).expect("removes the file");
    std::fs::create_dir(dir.join("config.toml")).expect("a folder in its place");
    assert!(!read_agent_settings(&dir).allow_agent_control);
    std::fs::remove_dir(dir.join("config.toml")).expect("removes the folder");
    write_config(&dir, &"# padding\n".repeat(200_000));
    assert!(!read_agent_settings(&dir).allow_agent_control, "a settings file over 1 MiB is not one");
}
