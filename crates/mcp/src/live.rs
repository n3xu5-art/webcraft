//! The CLI's side of agents in the open window (WC-11b), following craft-control's "Adding an app":
//! before every tool call [`Live::resolve`] finds the open WebCraft window (or starts it, or
//! refuses, as the person's settings say) and the call goes to it as a control request. The window
//! answers on its own thread through `webcraft_ui::App::control`, so an agent edits the same
//! document the person is looking at.
//!
//! The MCP client's configuration never holds a port or a token: the window publishes where it
//! listens in its settings folder, and the token is read from the owner-only file that names. It
//! lives in memory in the control connection and is never printed, logged or put in an error.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use craft_control::Effect as Wait;
use craft_control::agents::{Consent, Live, LiveConfig, Route, Window, agents_allowed, launcher, launcher_allows, mcp_flag};
use craft_control::auth::App as Channel;
use craft_control::client::{Connection, Request};
use craft_mcp_server::{Contents, Effect, Info, Options, Server, Tools, text_result};
use serde_json::Value;

use crate::settings::{self, read_agent_settings};
use crate::tools::{effect, tool_list};

/// What a call is answered with when there is no open window to take it, because the person has
/// turned agents off or WebCraft is closed and set to say so. The saved settings and the launcher's
/// switch decide; this says which.
pub const NOT_ALLOWED: &str = "Agents may not use WebCraft: turn on \"Let agents use this window\" in WebCraft's Preferences \
(Edit menu), and, where the ArtCraft Launcher asks, \"Let AI agents use Craft apps\" for WebCraft there; then open WebCraft.";

/// What every call is answered with on the headless route, and with `--headless`.
pub const HEADLESS: &str = "WebCraft works with agents through its open window for now; working without it waits for the suite's shared \
folder lock (RFC-0015).";

/// The longest request line the server reads, by default a few hundred commands with their elements: `agents.line_bytes` in
/// `[limits]` (`usize::MAX` for no limit).
fn max_line() -> usize {
    webcraft_model::limits::most(webcraft_model::limits::current().agents.line_bytes)
}

/// A control connection to one open window, shared by the calls of this session.
type Client = Arc<Mutex<Connection>>;

/// How the CLI finds out whether agents may use WebCraft, and how it starts the app.
#[non_exhaustive]
pub struct Config {
    /// The app's settings folder: where the window publishes its connection.
    pub config_dir: PathBuf,
    /// Whether the person lets agents use WebCraft now, read before every call.
    pub consent: Box<dyn Fn(&Path) -> Consent + Send + Sync>,
    /// Starts the app when it is closed and the settings say to; `None` where this install can't.
    pub launch: Option<craft_control::agents::LaunchFn>,
    /// Overrides what the person set for a closed app (the CLI's `--when-closed`).
    pub when_closed: Option<craft_control::agents::WhenAppClosed>,
}

impl Config {
    /// The settings of `config_dir` for the person who owns it: the saved agent settings, and the
    /// suite's switch (`AI-MCP`, and the ArtCraft Launcher's list naming WebCraft). Without the flag,
    /// the app's own consent decides: "Let agents use this window" in Preferences, off until the
    /// person turns it on. The app is started from beside `cli`.
    pub fn from_environment(config_dir: PathBuf, cli: &Path) -> Self {
        Self {
            config_dir,
            consent: Box::new(|dir| {
                let saved = read_agent_settings(dir);
                let allowed = agents_allowed(mcp_flag(), launcher_allows(settings::APP_ID), saved.allow_agent_control);
                Consent::new(allowed, saved)
            }),
            launch: launcher(cli, settings::APP_ID),
            when_closed: None,
        }
    }

    /// A configuration with its own idea of consent, for tests.
    pub fn new(config_dir: PathBuf, consent: impl Fn(&Path) -> Consent + Send + Sync + 'static) -> Self {
        Self { config_dir, consent: Box::new(consent), launch: None, when_closed: None }
    }
}

/// The control channel's identity: the CLI uses only its name, since the window's token is given
/// explicitly; the window uses it to write its token file.
pub fn channel() -> Channel {
    Channel {
        name: "WebCraft",
        data_dir: || None,
        env: |name| std::env::var_os(format!("WEBCRAFT_{name}")),
        utc: |secs| format!("{secs} s after the start of 1970 (UTC)"),
        default_port: 0,
    }
}

/// WebCraft's tools, served to an MCP client over stdio by [`serve`].
pub struct WebTools {
    /// `None` with `--headless`: every call gets the one sentence.
    live: Option<Live<Client, String>>,
}

impl WebTools {
    /// Tools that go to the open window as `config` says.
    pub fn new(config: Config) -> Self {
        let Config { config_dir, consent, launch, when_closed } = config;
        // Whether the last consent let agents in, for the sentence a refused call is answered with.
        let allowed = Arc::new(AtomicBool::new(false));
        let seen = allowed.clone();
        let consent = move |dir: &Path| {
            let c = consent(dir);
            seen.store(c.allowed && c.settings.allow_agent_control, Ordering::Relaxed);
            c
        };
        let connect = |window: &Window| -> Result<Client, String> {
            // The token goes only to the loopback address the window published, in memory.
            let connection = Connection::new(channel(), &window.addr(), Some(&window.token)).with_document("site");
            Ok(Arc::new(Mutex::new(connection)))
        };
        // No window and no say-so: not a session of its own (nothing to open or save yet), one sentence.
        let headless = move |_: &craft_control::agents::HeadlessFolders| {
            Ok(if allowed.load(Ordering::Relaxed) { HEADLESS.to_owned() } else { NOT_ALLOWED.to_owned() })
        };
        let mut cfg = LiveConfig::new("WebCraft", config_dir, consent, connect, headless);
        cfg.launch = launch;
        cfg.when_closed = when_closed;
        Self { live: Some(Live::new(cfg)) }
    }

    /// Tools that answer every call with [`HEADLESS`] (`--headless`).
    pub fn headless() -> Self {
        Self { live: None }
    }

    /// The site guide as the open window writes it, or the sentence for why there is none now.
    fn guide_text(&mut self) -> Result<String, String> {
        let Some(live) = &self.live else { return Err(HEADLESS.to_owned()) };
        let client = match live.resolve() {
            Ok(Route::Window(client)) => client,
            Ok(Route::Headless(sentence)) => return Err(sentence),
            Err(why) => return Err(why),
        };
        let answer = Self::send(&client, "site_guide", &Value::Object(serde_json::Map::new()));
        let text = answer["content"][0]["text"].as_str().unwrap_or_default();
        if answer["isError"] == true {
            return Err(text.to_owned());
        }
        let parsed: Value = serde_json::from_str(text).map_err(|_| "WebCraft answered with something that isn't the guide".to_owned())?;
        parsed["guide"].as_str().map(str::to_owned).ok_or_else(|| "WebCraft answered with no guide".to_owned())
    }

    /// Sends the call to the window as a control request and gives its answer.
    fn send(client: &Client, name: &str, args: &Value) -> Value {
        let mut request = Request::new(name, args.clone());
        // What a request still running does when it outlasts its wait, and whether it may be sent
        // twice: an undo must never be.
        let reads = effect(name) == Some(Effect::ReadOnly);
        request.effect = if reads { Wait::ReadsOnly } else { Wait::Changes };
        request.once = !reads;
        let mut connection = client.lock().unwrap_or_else(PoisonError::into_inner);
        match connection.call(request) {
            Ok(answer) => text_result(answer.to_string(), false),
            Err(e) => text_result(e.message(), true),
        }
    }
}

impl Tools for WebTools {
    fn instructions(&self) -> String {
        "WebCraft is a visual web design app that writes plain HTML and CSS. These tools edit the site open in the person's WebCraft window, \
         so the person sees every change and can undo it. Start with outline, then apply edit commands; fits says what is allowed where and \
         check lists problems. Paths are child indices: [1, 0] is the first child of the second top-level element. Nothing here opens, saves \
         or exports files. For a site that has been handed over to its client, read the resource webcraft://site-guide (or call site_guide) \
         first: it says what may be changed. Then use pages and find, change_text, replace_picture and add_section_like, make a draft with \
         make_draft, and ask the person with ask_to_publish; only they can make anything live, and a part the designer locked is not yours \
         to unlock."
            .to_owned()
    }

    fn list(&mut self) -> Vec<Value> {
        tool_list()
    }

    fn resources(&self) -> Vec<Value> {
        vec![serde_json::json!({
            "uri": webcraft_edit::guide::GUIDE_URI,
            "name": "site-guide",
            "title": "The site guide",
            "description": "What the site is, what may be changed, what is locked, the brand, who to ask and how to publish. Read it first.",
            "mimeType": "text/markdown",
        })]
    }

    /// The site guide, from the open window: the same text the tool `site_guide` returns.
    fn read_resource(&mut self, uri: &str) -> Option<Result<Contents, String>> {
        (uri == webcraft_edit::guide::GUIDE_URI).then(|| self.guide_text().map(|text| Contents::Text { mime_type: "text/markdown".to_owned(), text }))
    }

    fn call(&mut self, name: &str, args: &Value) -> Value {
        let Some(live) = &self.live else { return text_result(HEADLESS, true) };
        match live.resolve() {
            Ok(Route::Window(client)) => Self::send(&client, name, args),
            Ok(Route::Headless(sentence)) => text_result(sentence, true),
            Err(why) => text_result(why, true),
        }
    }
}

/// Serves `tools` over `input` and `output` (stdio, for `webcraft-cli mcp`) until the input closes.
///
/// # Errors
/// When reading or writing fails.
pub fn serve(tools: WebTools, input: impl BufRead, output: impl Write) -> std::io::Result<()> {
    let info = Info { name: "webcraft", title: "WebCraft", version: env!("CARGO_PKG_VERSION"), max_line: max_line() };
    let options = Options { tool_errors_as_results: true, ..Options::default() };
    Server::new(info, tools).with_options(options).serve(input, output)
}
