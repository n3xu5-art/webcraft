//! `webcraft-cli publish` (WC-16d): draft, versions and notes use the site's host and the keychain; going live and putting a
//! version back are not here, and no tool of an agent reaches them either.

mod common;

use std::path::Path;
use std::process::Command;

use common::{fresh_folder, run};
use webcraft_model::HostRef;

fn site_file(dir: &Path, host: Option<HostRef>) -> std::path::PathBuf {
    let mut site = common::site();
    site.host = host;
    let path = dir.join("site.webcraft");
    // The pictures the site's pages refer to, beside the site file, as a draft carries them.
    std::fs::write(dir.join("hero.png"), [0x89, b'P', 0xff, 0x00]).expect("picture");
    std::fs::write(dir.join("rule.png"), [1u8, 2, 3]).expect("picture");
    std::fs::write(&path, webcraft_model::file::to_json(&site).expect("json")).expect("write");
    path
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn a_site_with_no_host_is_told_to_connect_one() {
    let dir = fresh_folder("publish-no-host");
    let site = site_file(&dir, None);
    for action in ["draft", "versions", "notes"] {
        let out = run(&["publish".as_ref(), action.as_ref(), site.as_ref()]);
        assert_eq!(out.status.code(), Some(1), "{action}");
        assert!(text(&out.stderr).contains("no host"), "{action}: {}", text(&out.stderr));
    }
}

#[test]
fn with_no_keychain_it_says_so_and_stops_without_writing() {
    let dir = fresh_folder("publish-no-keychain");
    let published = dir.join("published");
    std::fs::create_dir(&published).expect("mkdir");
    // The folder as Connect a host leaves it: marked as this host's (see `webcraft_publish::folder::MARKER`).
    std::fs::write(published.join(".webcraft-host"), "chairs\n").expect("marker");
    let site = site_file(
        &dir,
        Some(HostRef::Folder { id: "chairs".into(), path: published.display().to_string(), gate: true, live_at_top: false, public: None }),
    );
    // A machine with no session bus has no Secret Service: that is a headless machine to the keychain.
    let out = Command::new(env!("CARGO_BIN_EXE_webcraft-cli"))
        .args(["publish", "draft"])
        .arg(&site)
        .env_remove("DBUS_SESSION_BUS_ADDRESS")
        .env("XDG_RUNTIME_DIR", dir.join("nowhere"))
        .output()
        .expect("runs");
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
    let said = text(&out.stderr);
    assert!(said.contains("no keychain"), "{said}");
    assert!(said.contains("never writes one to a file"), "{said}");
    let written = std::fs::read_dir(&published).expect("ls").flatten().filter(|e| e.file_name() != ".webcraft-host").count();
    assert_eq!(written, 0, "nothing was written");
}

#[test]
fn a_folder_with_no_shared_word_drafts_on_a_machine_with_no_keychain() {
    let dir = fresh_folder("publish-no-word");
    let published = dir.join("published");
    std::fs::create_dir(&published).expect("mkdir");
    std::fs::write(published.join(".webcraft-host"), "chairs\n").expect("marker");
    let site = site_file(
        &dir,
        Some(HostRef::Folder { id: "chairs".into(), path: published.display().to_string(), gate: false, live_at_top: false, public: None }),
    );
    let out = Command::new(env!("CARGO_BIN_EXE_webcraft-cli"))
        .args(["publish", "draft"])
        .arg(&site)
        .env_remove("DBUS_SESSION_BUS_ADDRESS")
        .env("XDG_RUNTIME_DIR", dir.join("nowhere"))
        .output()
        .expect("runs");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(published.join("drafts/1/index.html").exists(), "the draft was made without a keychain");
    assert_eq!(std::fs::read(published.join("drafts/1/hero.png")).expect("picture"), [0x89, b'P', 0xff, 0x00], "and carries the pictures");
    assert_eq!(std::fs::read(published.join("staged/1/rule.png")).expect("picture"), [1u8, 2, 3]);
}

#[test]
fn a_missing_picture_stops_the_draft_with_the_problem_and_writes_nothing() {
    let dir = fresh_folder("publish-missing-picture");
    let published = dir.join("published");
    std::fs::create_dir(&published).expect("mkdir");
    std::fs::write(published.join(".webcraft-host"), "chairs\n").expect("marker");
    let site = site_file(
        &dir,
        Some(HostRef::Folder { id: "chairs".into(), path: published.display().to_string(), gate: false, live_at_top: false, public: None }),
    );
    std::fs::remove_file(dir.join("hero.png")).expect("remove");
    let out = Command::new(env!("CARGO_BIN_EXE_webcraft-cli"))
        .args(["publish", "draft"])
        .arg(&site)
        .env_remove("DBUS_SESSION_BUS_ADDRESS")
        .env("XDG_RUNTIME_DIR", dir.join("nowhere"))
        .output()
        .expect("runs");
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stderr).contains("refers to the file hero.png, which isn't in the site's folder"), "{}", text(&out.stderr));
    assert!(!published.join("drafts").exists(), "nothing was written");
}

#[test]
fn going_live_and_putting_back_are_not_commands() {
    let dir = fresh_folder("publish-no-promote");
    let site = site_file(&dir, None);
    for word in ["promote", "restore", "live", "approve", "publish", "make-live", "put-back"] {
        let out = run(&["publish".as_ref(), word.as_ref(), site.as_ref()]);
        assert_eq!(out.status.code(), Some(2), "{word} must be refused by the parser: {}", text(&out.stderr));
    }
    for args in [["promote", "x"], ["restore", "x"]] {
        let out = run(&[args[0].as_ref(), args[1].as_ref()]);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
    }
    // Nor does the help offer them.
    let help = text(&run(&["publish".as_ref(), "--help".as_ref()]).stdout).to_lowercase();
    assert!(!help.contains("promote") && !help.contains("restore") && !help.contains("go live"), "{help}");
    assert!(help.contains("draft") && help.contains("versions") && help.contains("notes"));
}

/// Every file under `dir` with the extension `rs` (and `Cargo.toml`), as (path, text).
fn sources(dir: &Path, out: &mut Vec<(String, String)>) {
    for entry in std::fs::read_dir(dir).expect("ls").flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n != "tests" && n != "target") {
                sources(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") || path.file_name().is_some_and(|n| n == "Cargo.toml") {
            out.push((path.display().to_string(), std::fs::read_to_string(&path).expect("read")));
        }
    }
}

#[test]
fn no_command_line_code_and_no_agent_tool_names_what_only_the_window_may_do() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    // The command line, the MCP tools' crate, and the editor's tool table and its dispatcher.
    sources(&root.join("apps/webcraft-cli/src"), &mut files);
    sources(&root.join("crates/mcp"), &mut files);
    files.push(("crates/ui/src/control.rs".to_owned(), std::fs::read_to_string(root.join("crates/ui/src/control.rs")).expect("control.rs")));
    assert!(files.len() > 5);
    for (path, text) in &files {
        // The one place the command line may name the publishing crate is the read-only entry.
        for word in [
            "Approve",
            "promote",
            "Promote",
            "restore(",
            "Request::Restore",
            "Request::Promote",
            "Request::SetUp",
            "set_up",
            "webcraft_publish::open(",
            // n3xu5 (WC-16g): going live is asked for by the window and decided by an owner in their own browser. No command-line
            // or agent path asks, looks at the request, signs in, opens a browser or keeps a token.
            "golive",
            "go_live",
            "oidc",
            "browser::",
            "open_link",
            "xdg-open",
            "Request::SignIn",
            "Request::Decision",
            "Setup::N3xu5",
            "Outcome::Asked",
            "Decision::",
            "keep_token",
            "sign_in(",
        ] {
            assert!(!text.contains(word), "{path} names {word:?}");
        }
    }
    // The MCP crate doesn't even depend on the publishing crate.
    let mcp = std::fs::read_to_string(root.join("crates/mcp/Cargo.toml")).expect("Cargo.toml");
    assert!(!mcp.contains("webcraft-publish"));
}

/// WC-16g: where n3xu5's sign-in, the browser and the request to go live are named, across the whole workspace's sources.
#[test]
fn the_browser_the_sign_in_and_the_request_to_go_live_are_named_only_where_they_belong() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    sources(&root.join("apps"), &mut files);
    sources(&root.join("crates"), &mut files);
    assert!(files.len() > 50);
    let allowed = |path: &str, parts: &[&str]| parts.iter().any(|p| path.contains(p));
    for (path, text) in &files {
        let path = path.replace('\\', "/");
        // Opening a browser: the publishing crate's own opener, and the one place the desktop app hands it an address.
        if text.contains("browser::open") {
            assert!(allowed(&path, &["crates/publish/src/", "apps/webcraft/src/desktop.rs"]), "{path} opens a browser");
        }
        if text.contains("xdg-open") || text.contains("explorer.exe") {
            assert!(path.ends_with("crates/publish/src/browser.rs"), "{path} runs an opener");
        }
        // The sign-in and the request to go live: the publishing crate and the editor window's Publish area.
        for word in ["Request::SignIn", "Request::Decision", "oidc::sign_in"] {
            if text.contains(word) {
                assert!(allowed(&path, &["crates/publish/src/", "crates/ui/src/publish.rs"]), "{path} names {word}");
            }
        }
        // `POST golive` is written in one place.
        if text.contains("\"/golive\"") {
            assert!(path.ends_with("crates/publish/src/n3xu5.rs"), "{path} asks to go live");
        }
    }
}
