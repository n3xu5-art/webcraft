//! `webcraft-cli mcp` end to end (WC-11b): the real binary, driven over stdio as an MCP client does,
//! talking to a stand-in for the open window. The stand-in is craft-control's own control server
//! with WebCraft's own protocol and handler (`webcraft_mcp::hub`, `handle`), answering through the
//! editor's `App::control` on a test site, on a thread of its own as the window does. The test never
//! touches the real settings folder, the real launcher or a running WebCraft: every run gets a
//! scratch settings folder, and the suite's flag is forced off.

mod common;

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::fresh_folder;
use craft_control::agents::{CONNECTION_FILE, Connection, TOKEN_FILE, remove_connection, write_connection};
use craft_control::auth::App as Channel;
use craft_control::server::{Stop, new_token};
use serde_json::{Value, json};
use webcraft_model::Site;
use webcraft_ui::{Answer, App, Ask, Files, SiteFiles};

/// An editor that touches no files: the window of these tests only answers tool calls.
struct NoFiles;

impl Files for NoFiles {
    fn open(&mut self) -> Ask {
        Ask(1)
    }
    fn save_as(&mut self, _: &str) -> Ask {
        Ask(2)
    }
    fn open_site_folder(&mut self) -> Ask {
        Ask(3)
    }
    fn export_folder(&mut self) -> Ask {
        Ask(4)
    }
    fn confirm_discard(&mut self, _: &str) -> Ask {
        Ask(5)
    }
    fn read(&mut self, _: &Path) -> Result<String, String> {
        Err("no files in this test".into())
    }
    fn read_site_folder(&mut self, _: &Path) -> Result<SiteFiles, String> {
        Err("no files in this test".into())
    }
    fn write(&mut self, _: &Path, _: &str) -> Result<(), String> {
        Err("no files in this test".into())
    }
    fn write_site(
        &mut self,
        _: &Path,
        _: &Site,
        _: webcraft_ui::Target,
        _: webcraft_ui::Styles,
    ) -> Result<(usize, webcraft_export::targets::Report), String> {
        Err("no files in this test".into())
    }
    fn tell(&mut self, _: &str) {}
    fn answers(&mut self) -> Vec<(Ask, Answer)> {
        Vec::new()
    }
}

/// What the stand-in window shows after each request, for the test to look at.
#[derive(Default)]
struct Shown {
    status: String,
    site: Option<Site>,
    requests: Vec<String>,
}

/// A stand-in for the open window: listening on loopback with a token, its connection published in
/// `dir`, answering on a thread of its own.
struct Window {
    dir: PathBuf,
    stop: Option<Stop>,
    shown: Arc<Mutex<Shown>>,
    token: String,
    port: u16,
}

fn channel_for_tests() -> Channel {
    Channel { name: "WebCraft test window", data_dir: || None, env: |_| None, utc: |secs| secs.to_string(), default_port: 0 }
}

impl Window {
    /// Starts one, as the app does when agents may connect: token first, then the server, then the
    /// connection file.
    fn open(dir: &Path) -> Window {
        Self::open_with(dir, None)
    }

    /// As `open`, with `site` open in the window's editor.
    fn open_with(dir: &Path, site: Option<Site>) -> Window {
        let token = new_token().expect("a token");
        let token_file = dir.join(TOKEN_FILE);
        channel_for_tests().write_token_file(&token_file, &token).expect("writes the token file");
        let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
        let port = listener.local_addr().expect("an address").port();
        let (tx, rx) = channel();
        let hub = Arc::new(webcraft_mcp::hub(|| {}));
        let stop = hub.listen_stoppable(listener, token.clone(), tx, false).expect("listens");
        write_connection(dir, &Connection::new(port, token_file, "test")).expect("publishes the connection");
        let shown = Arc::new(Mutex::new(Shown::default()));
        let seen = shown.clone();
        std::thread::spawn(move || {
            // The editor is built on the thread that answers, as the window's is.
            let mut app = App::new(Box::new(NoFiles));
            if let Some(site) = site {
                app.open_document(webcraft_edit::Document::new(site), None);
            }
            for request in rx {
                let method = request.method.clone();
                let mut recorded = false;
                webcraft_mcp::handle(request, |method, params| {
                    let answer = app.control(method, params);
                    // Recorded before the answer goes back: the agent's next step (and the test reading what the
                    // window shows) must never see the window as it was before this request.
                    let mut shown = seen.lock().expect("the lock");
                    shown.status = app.status().to_owned();
                    shown.site = Some(app.document().site().clone());
                    shown.requests.push(method.to_owned());
                    recorded = true;
                    answer
                });
                if !recorded {
                    // A request the hub answered itself (it never reached the window) is still counted.
                    seen.lock().expect("the lock").requests.push(method);
                }
            }
        });
        Window { dir: dir.to_owned(), stop: Some(stop), shown, token, port }
    }

    fn status(&self) -> String {
        self.shown.lock().expect("the lock").status.clone()
    }

    fn site(&self) -> Site {
        self.shown.lock().expect("the lock").site.clone().expect("a request has been answered")
    }

    fn requests(&self) -> Vec<String> {
        self.shown.lock().expect("the lock").requests.clone()
    }

    /// The window closes the way a crash does: its server stops and the connection file stays.
    fn crash(&mut self) {
        if let Some(stop) = self.stop.take() {
            stop.stop();
        }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        self.crash();
        remove_connection(&self.dir, std::process::id());
    }
}

/// An MCP client: `webcraft-cli mcp` on pipes, with the settings in `dir` and the suite's agents
/// flag forced off, so nothing is read from, or started on, the person's own machine.
struct Client {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<String>,
    next: u64,
}

impl Client {
    fn start(dir: &Path, args: &[&str]) -> Client {
        let mut child = Command::new(env!("CARGO_BIN_EXE_webcraft-cli"))
            .arg("mcp")
            .args(args)
            .env("WEBCRAFT_CONFIG_DIR", dir)
            .env("CRAFT_FLAGS", "-AI-MCP")
            .env("CRAFT_FLAGS_FILE", dir.join("no-flags.toml"))
            .env("CRAFT_AI_AGENTS_DIR", dir.join("no-launcher"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("starts webcraft-cli mcp");
        let stdin = child.stdin.take();
        let stdout = child.stdout.take().expect("a stdout");
        let (tx, lines) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        let mut client = Client { child, stdin, lines, next: 1 };
        let init = client
            .request("initialize", json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "1"}}));
        assert_eq!(init["result"]["serverInfo"]["name"], "webcraft", "{init}");
        client.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        client
    }

    fn send(&mut self, message: &Value) {
        let stdin = self.stdin.as_mut().expect("stdin is open");
        writeln!(stdin, "{message}").expect("writes a line");
        stdin.flush().expect("flushes");
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.next;
        self.next += 1;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        let line = self.lines.recv_timeout(Duration::from_secs(30)).expect("an answer within 30 s");
        let reply: Value = serde_json::from_str(&line).unwrap_or_else(|e| panic!("not JSON ({e}): {line}"));
        assert_eq!(reply["id"], id, "{reply}");
        reply
    }

    /// A tool call: `(is_error, text)`.
    fn call(&mut self, tool: &str, args: Value) -> (bool, String) {
        let reply = self.request("tools/call", json!({"name": tool, "arguments": args}));
        let result = &reply["result"];
        assert!(result.is_object(), "{reply}");
        (result["isError"].as_bool().unwrap_or(false), result["content"][0]["text"].as_str().unwrap_or_default().to_owned())
    }

    fn call_json(&mut self, tool: &str, args: Value) -> Value {
        let (is_error, text) = self.call(tool, args);
        assert!(!is_error, "{tool} failed: {text}");
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("{tool}: not JSON ({e}): {text}"))
    }

    /// Closes stdin and returns what the process printed on stderr.
    fn finish(mut self) -> String {
        drop(self.stdin.take());
        let status = self.child.wait().expect("exits when stdin closes");
        assert!(status.success(), "exit {status}");
        let mut err = String::new();
        std::io::Read::read_to_string(self.child.stderr.as_mut().expect("stderr"), &mut err).expect("reads stderr");
        err
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn add_box() -> Value {
    json!({"command": "add", "parent": [0], "index": 0, "element": serde_json::to_value(webcraft_model::Element::new(webcraft_model::Tag::Div, "Box")).expect("an element")})
}

#[test]
fn an_agent_lists_the_tools_reads_the_site_changes_it_and_the_window_shows_it() {
    let dir = fresh_folder("mcp-window");
    let window = Window::open(&dir);
    let mut client = Client::start(&dir, &[]);

    // The tools: the ones the window answers, each saying what it changes.
    let listed = client.request("tools/list", json!({}));
    let tools = listed["result"]["tools"].as_array().expect("a list");
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().expect("a name")).collect();
    assert_eq!(names, webcraft_ui::TOOLS, "the CLI offers what the window answers");
    assert_eq!(webcraft_mcp::MAX_COMMANDS, webcraft_ui::MAX_COMMANDS);
    for tool in tools {
        let name = tool["name"].as_str().expect("a name");
        let changes = [
            "apply",
            "undo",
            "redo",
            "select",
            "accept_note",
            "dismiss_note",
            "change_text",
            "replace_picture",
            "add_section_like",
            "make_draft",
            "ask_to_publish",
            "ask_to_put_back",
            "insert_widget",
        ]
        .contains(&name);
        assert_eq!(tool["annotations"]["readOnlyHint"], !changes, "{name}");
        assert!(tool["description"].as_str().is_some_and(|d| d.to_lowercase().contains("changes")), "{name} says what it changes");
        // No argument names a file, a folder or an address; a `path` is an element's child indices.
        for (argument, schema) in tool["inputSchema"]["properties"].as_object().expect("properties") {
            assert!(
                ["commands", "page", "path", "note_id", "text", "href", "draft", "version", "id", "min"].contains(&argument.as_str()),
                "{name} takes `{argument}`"
            );
            if argument == "path" {
                assert!(schema["description"].as_str().is_some_and(|d| d.contains("Child indices")), "{name}: {schema}");
                assert_eq!(schema["items"]["type"], "integer");
            }
        }
    }

    // Read, change, read again.
    let outline = client.call_json("outline", json!({}));
    assert_eq!(outline["pages"][0]["slug"], "index");
    assert_eq!(outline["elements"][0]["tag"], "main");
    assert!(!window.site().pages.is_empty());

    let applied = client.call_json("apply", json!({"commands": [add_box()]}));
    assert_eq!(applied["applied"], 1);
    assert!(window.status().starts_with("An agent: Added: Box"), "{}", window.status());
    assert_eq!(window.site().pages[0].body[0].children[0].name, "Box", "the window's own document changed");
    let outline = client.call_json("outline", json!({}));
    assert_eq!(outline["elements"][0]["children"][0]["name"], "Box");

    // A refusal is a result with the document's sentence, and changes nothing.
    let (is_error, text) = client.call("apply", json!({"commands": [{"command": "delete", "path": [9, 9]}]}));
    assert!(is_error && text.contains("was refused") && text.contains("nothing was changed"), "{text}");
    assert_eq!(window.site().pages[0].body[0].children.len(), 1);

    // Undo it in the window's terms, then read the page.
    assert_eq!(client.call_json("undo", json!({}))["changed"], true);
    assert!(window.site().pages[0].body[0].children.is_empty());
    assert_eq!(window.status(), "An agent: Undone.");
    let html = client.call_json("page_html", json!({}));
    assert_eq!(html["htmlFile"], "index.html");
    assert!(html["html"].as_str().is_some_and(|h| h.contains("<main")), "{html}");
    let fits = client.call_json("fits", json!({}));
    assert!(fits["insert"].as_array().is_some_and(|i| !i.is_empty()));
    let check = client.call_json("check", json!({}));
    assert!(check["count"].as_u64().is_some_and(|n| n >= 1), "a new site has no h1: {check}");
    client.call_json("select", json!({"path": [0]}));
    assert_eq!(window.requests().last().map(String::as_str), Some("select"));

    // The rated catalogue (WC-17b): the widgets, with a minimum, one inserted, and how the site rates.
    let ids = |listed: &Value| {
        listed["widgets"].as_array().expect("a list").iter().map(|w| w["id"].as_str().expect("an id").to_owned()).collect::<Vec<_>>()
    };
    let all = client.call_json("list_widgets", json!({}));
    assert_eq!(
        ids(&all),
        [
            "audio-playlist",
            "canary",
            "card",
            "contact-form",
            "navigation-bar",
            "password",
            "questions",
            "recover",
            "recovery-code",
            "sealed",
            "sealed-keys",
            "sessions",
            "sign-in",
            "sign-up"
        ]
    );
    let nav = &all["widgets"][4];
    assert_eq!((nav["name"].as_str(), nav["code"].as_str()), (Some("Navigation bar"), Some("AS54")));
    assert!(nav["meaning"].as_str().is_some_and(|m| m.contains("keyboard and screen reader names checked")), "{nav}");
    assert!(nav["rated"].as_str().is_some_and(|d| d.len() == 10), "the day it was rated: {nav}");
    assert_eq!(
        ids(&client.call_json("list_widgets", json!({"min": "AS54"}))),
        ["audio-playlist", "canary", "card", "contact-form", "navigation-bar", "questions", "sealed", "sealed-keys"],
        "min keeps those at or above it on both digits: not the parts that sign people in, whose cookie holds them at S2"
    );
    assert_eq!(ids(&client.call_json("list_widgets", json!({"min": "AS34"}))).len(), 8);
    assert_eq!(ids(&client.call_json("list_widgets", json!({"min": "ASXX"}))).len(), ids(&all).len(), "nothing asked of either digit");
    let (is_error, text) = client.call("list_widgets", json!({"min": "AS55"}));
    assert!(is_error && text.contains("min is a code"), "{text}");

    let inserted = client.call_json("insert_widget", json!({"id": "questions"}));
    assert_eq!(inserted["changed"], true);
    assert!(window.status().starts_with("An agent: Added: Questions"), "{}", window.status());
    // It goes last in the selected container, or right after the selection (so not necessarily last on the page).
    let site = window.site();
    let mut todo: Vec<&webcraft_model::Element> = site.pages[0].body.iter().collect();
    let mut found = None;
    while let Some(el) = todo.pop() {
        if el.entry.as_ref().is_some_and(|e| e.id == "questions") {
            found = Some(el.clone());
        }
        todo.extend(el.children.iter());
    }
    let placed = found.expect("the widget");
    assert_eq!(placed.entry.as_ref().map(|e| e.id.as_str()), Some("questions"), "it is placed as the catalogue's entry");
    assert_eq!(placed.children.len(), 4, "a heading and three questions");
    let (is_error, text) = client.call("insert_widget", json!({"id": "no-such-widget"}));
    assert!(is_error && text.contains("no catalogue entry called"), "{text}");
    let (is_error, text) = client.call("insert_widget", json!({"id": "paragraph"}));
    assert!(is_error && text.contains("is an element"), "{text}");

    let rated = client.call_json("site_rating", json!({}));
    let code = rated["code"].as_str().expect("a code");
    assert!(code.starts_with("AS"), "{rated}");
    assert!(rated["said"].as_str().is_some_and(|s| s.starts_with(&format!("This site rates {code}"))), "{rated}");
    assert!(rated["parts"].as_array().is_some_and(|p| !p.is_empty()), "{rated}");

    let stderr = client.finish();
    assert!(!stderr.contains(&window.token), "the token is never printed");
}

/// The cafe of the guide's golden, cut down: handed over, with a locked banner and a words-only paragraph.
fn handed_over_site() -> Site {
    use webcraft_model::{Element, Page, Role, Tag};
    let mut banner = Element::new(Tag::Header, "Banner").with_children(vec![Element::new(Tag::Heading(1), "Shop name").with_text("The Daily Bean")]);
    banner.role = Role::Locked;
    let mut hours = Element::new(Tag::P, "Hours").with_text("Open every day, 8 until 5.");
    hours.role = Role::Content;
    let mut site = webcraft_ui::blank_site();
    site.name = "The Daily Bean".into();
    site.pages = vec![Page {
        slug: "index".into(),
        title: "Home".into(),
        body: vec![banner, Element::new(Tag::Main, "Main").with_children(vec![hours])],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    }];
    site.handover = true;
    site.designer = Some("Nova, nova@example.org".into());
    site
}

#[test]
fn the_site_guide_is_a_resource_and_a_tool_and_both_say_the_same() {
    let dir = fresh_folder("mcp-guide");
    let site = handed_over_site();
    let _window = Window::open_with(&dir, Some(site.clone()));
    let mut client = Client::start(&dir, &[]);
    let want = webcraft_edit::guide::site_guide(&site);

    let listed = client.request("resources/list", json!({}));
    let resources = listed["result"]["resources"].as_array().expect("a list");
    assert_eq!(resources.len(), 1, "{listed}");
    assert_eq!(resources[0]["uri"], "webcraft://site-guide");
    assert_eq!(resources[0]["mimeType"], "text/markdown");

    let read = client.request("resources/read", json!({"uri": "webcraft://site-guide"}));
    let contents = &read["result"]["contents"][0];
    assert_eq!(contents["uri"], "webcraft://site-guide", "{read}");
    assert_eq!(contents["mimeType"], "text/markdown");
    assert_eq!(contents["text"].as_str(), Some(want.as_str()));
    assert!(want.contains("the Banner header") && want.contains("Nova, nova@example.org"), "{want}");

    // The tool says the same, for a client that reads no resources.
    let tool = client.call_json("site_guide", json!({}));
    assert_eq!(tool["guide"].as_str(), Some(want.as_str()));
    assert_eq!(tool["file"], "SITE-GUIDE.md");
    assert_eq!(tool["handedOver"], true);

    // Another address is not a resource.
    let other = client.request("resources/read", json!({"uri": "file:///etc/passwd"}));
    assert!(other["error"].is_object(), "{other}");
    let other = client.request("resources/read", json!({"uri": "webcraft://site-guide/../../x"}));
    assert!(other["error"].is_object(), "{other}");
}

#[test]
fn with_no_window_the_guide_resource_says_why() {
    let dir = fresh_folder("mcp-guide-none");
    let mut client = Client::start(&dir, &[]);
    let listed = client.request("resources/list", json!({}));
    assert_eq!(listed["result"]["resources"][0]["uri"], "webcraft://site-guide", "listed even with no window");
    let read = client.request("resources/read", json!({"uri": "webcraft://site-guide"}));
    assert!(read["error"].is_object(), "{read}");
    let message = read["error"]["message"].as_str().unwrap_or_default();
    assert!(!message.is_empty() && !message.contains("password"), "{message}");
}

#[test]
fn the_arguments_are_checked_before_anything_is_sent_to_the_window() {
    let dir = fresh_folder("mcp-arguments");
    let window = Window::open(&dir);
    let mut client = Client::start(&dir, &[]);
    for (tool, args) in [
        ("apply", json!({})),
        ("apply", json!({"commands": "delete"})),
        ("apply", json!({"commands": [], "extra": 1})),
        ("get_element", json!({"path": "0"})),
        ("select", json!({"path": [0], "file": "/etc/passwd"})),
        ("outline", json!({"page": "first"})),
        ("open_file", json!({"path": "/etc/passwd"})),
        ("save", json!({})),
    ] {
        let (is_error, text) = client.call(tool, args.clone());
        assert!(is_error, "{tool} {args}: {text}");
        assert!(!text.is_empty());
    }
    assert!(window.requests().is_empty(), "the window was asked nothing: {:?}", window.requests());
}

#[test]
fn the_token_lives_only_in_its_owner_only_file() {
    let dir = fresh_folder("mcp-token");
    let window = Window::open(&dir);
    let connection = std::fs::read_to_string(dir.join(CONNECTION_FILE)).expect("the connection file");
    assert!(!connection.contains(&window.token), "the connection file holds no secret");
    assert!(connection.contains(&window.port.to_string()));
    let held = std::fs::read_to_string(dir.join(TOKEN_FILE)).expect("the token file");
    assert_eq!(held.trim(), window.token);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(dir.join(TOKEN_FILE)).expect("metadata").permissions().mode();
        assert_eq!(mode & 0o077, 0, "only the owner can read the token file: {mode:o}");
    }
    let mut client = Client::start(&dir, &[]);
    client.call_json("outline", json!({}));
    let tools = client.request("tools/list", json!({}));
    assert!(!tools.to_string().contains(&window.token));
}

#[test]
fn without_a_window_every_call_is_refused_with_a_sentence() {
    let dir = fresh_folder("mcp-no-window");
    let mut client = Client::start(&dir, &[]);
    let (is_error, text) = client.call("outline", json!({}));
    assert!(is_error);
    assert_eq!(text, webcraft_mcp::NOT_ALLOWED, "agents are not allowed here: the suite's flag is off");
    assert!(text.contains("Preferences"));
}

#[test]
fn a_window_that_crashed_leaves_a_file_behind_and_calls_are_refused() {
    let dir = fresh_folder("mcp-crashed");
    let mut window = Window::open(&dir);
    window.crash();
    assert!(dir.join(CONNECTION_FILE).is_file(), "the crash left its file");
    let mut client = Client::start(&dir, &[]);
    let (is_error, text) = client.call("outline", json!({}));
    assert!(is_error, "{text}");
    assert_eq!(text, webcraft_mcp::NOT_ALLOWED);
}

#[test]
fn headless_answers_every_call_with_the_one_sentence() {
    let dir = fresh_folder("mcp-headless");
    let window = Window::open(&dir);
    let mut client = Client::start(&dir, &["--headless"]);
    for tool in webcraft_ui::TOOLS {
        let args = match tool {
            "get_element" => json!({"path": [0]}),
            "apply" => json!({"commands": [add_box()]}),
            "accept_note" | "dismiss_note" => json!({"note_id": "blank:index:headline:0a1b2c3d"}),
            "find" => json!({"text": "hello"}),
            "change_text" => json!({"path": [0], "text": "Hello"}),
            "replace_picture" | "add_section_like" => json!({"path": [0]}),
            "ask_to_put_back" => json!({"version": "1"}),
            "insert_widget" => json!({"id": "questions"}),
            _ => json!({}),
        };
        let (is_error, text) = client.call(tool, args);
        assert!(is_error, "{tool}");
        assert_eq!(
            text,
            "WebCraft works with agents through its open window for now; working without it waits for the suite's shared folder lock (RFC-0015)."
        );
    }
    assert!(window.requests().is_empty(), "--headless never looks for the window");
    let tools = client.request("tools/list", json!({}));
    assert_eq!(tools["result"]["tools"].as_array().map(Vec::len), Some(webcraft_ui::TOOLS.len()));
}

#[test]
fn a_session_without_a_settings_folder_says_so() {
    let dir = fresh_folder("mcp-no-folder");
    let out = Command::new(env!("CARGO_BIN_EXE_webcraft-cli"))
        .arg("mcp")
        .env("WEBCRAFT_CONFIG_DIR", "")
        .current_dir(&dir)
        .stdin(Stdio::null())
        .output()
        .expect("runs");
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.starts_with("webcraft-cli: WebCraft keeps no settings here"), "{stderr}");
    assert!(out.stdout.is_empty(), "only protocol messages go to stdout");
}
