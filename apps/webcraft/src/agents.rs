//! The window's side of agents (WC-11b), following craft-control's "Adding an app".
//!
//! While the person allows it, WebCraft listens on loopback for an agent's `webcraft-cli mcp`: the
//! person's own setting (Edit → Preferences…) and the ArtCraft Launcher's switch must both say yes.
//! It then makes a fresh token, keeps it in a file only the owner can read, serves craft-control's
//! channel and publishes where in its settings folder (`agent-connection.json`, which holds no
//! secret). Each request that arrives is answered here, on the window's thread, by
//! `webcraft_ui::App::control`, so an agent's change is exactly the person's own kind of change.
//! Turning either switch off, and quitting, stop listening and remove both files.
//!
//! There is one connection file per settings folder: a second WebCraft on the same folder takes
//! over the file while it listens, and the first one's agents are then out of luck. Nothing here
//! lets a second one in by accident: an app that finds a live connection of another process leaves
//! it alone.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use craft_control::ControlRequest;
use craft_control::agents::{AgentSettings, AgentSwitch, Connection, TOKEN_FILE, remove_connection, remove_stale_connection, write_connection};
use craft_control::auth::remove_token_file;
use craft_control::server::{Hub, Stop, new_token};
use serde_json::Value;
use webcraft_ui::tr;

/// How long after its last request an agent still counts as connected, for the window's title.
/// The control server counts no connections, so use is what shows.
pub const RECENT: Duration = Duration::from_secs(300);

/// What a request that arrives while nothing is let in is answered with.
fn refused() -> String {
    tr("Agents may not use this window.").to_owned()
}

/// A running control server and where it keeps its token.
struct Listening {
    stop: Stop,
    token: String,
    token_file: PathBuf,
}

/// What was wanted the last time listening was tried: whether and on which port, so a failure is
/// reported once and tried again only when something changes.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Wanted {
    on: bool,
    port: u16,
}

/// The window's agents: the launcher's switch, the control server while it is on, and the requests
/// waiting for the window's thread.
pub struct Agents {
    /// The settings folder, where the connection and token files go; `None` when WebCraft keeps
    /// nothing on disk, so there is nowhere for an agent to find it.
    dir: Option<PathBuf>,
    switch: AgentSwitch,
    hub: Arc<Hub>,
    sender: Sender<ControlRequest>,
    requests: Receiver<ControlRequest>,
    listening: Option<Listening>,
    tried: Option<Wanted>,
    last_use: Option<Instant>,
    recent: Duration,
}

impl Agents {
    /// At start: removes a connection file left by a WebCraft that crashed, then watches the
    /// launcher's switch. `wake` asks the window for a frame, from any thread.
    pub fn start(dir: Option<PathBuf>, wake: impl Fn() + Send + Sync + Clone + 'static) -> Agents {
        if let Some(dir) = &dir {
            remove_stale_connection(dir);
        }
        let watched = wake.clone();
        let switch = AgentSwitch::watch("webcraft", watched);
        Self::with_switch(dir, switch, wake)
    }

    /// [`Agents::start`] with a switch of its own, for tests.
    pub fn with_switch(dir: Option<PathBuf>, switch: AgentSwitch, wake: impl Fn() + Send + Sync + 'static) -> Agents {
        let (sender, requests) = channel();
        Agents { dir, switch, hub: Arc::new(webcraft_mcp::hub(wake)), sender, requests, listening: None, tried: None, last_use: None, recent: RECENT }
    }

    /// Whether the suite lets agents use WebCraft when the person does: with the `AI-MCP` flag the
    /// launcher's switch decides; without it nothing stands in the way, and the person's own "Let
    /// agents use this window" decides alone. Preferences explains the launcher only when this is
    /// false.
    pub fn switch_on(&self) -> bool {
        self.switch.allows(true)
    }

    /// Whether the control server is listening now.
    #[cfg(test)]
    fn is_listening(&self) -> bool {
        self.listening.is_some()
    }

    /// The loopback port it listens on.
    #[cfg(test)]
    fn port(&self) -> Option<u16> {
        self.listening.as_ref().map(|l| l.stop.port())
    }

    /// Makes listening match what the person and the launcher allow: starts it when both say yes
    /// and it isn't, stops it when either says no. Cheap when nothing changed, so it can run every
    /// frame. The sentence is for the status line when listening could not start.
    pub fn sync(&mut self, settings: &AgentSettings) -> Option<String> {
        let port = u16::try_from(settings.control_port).unwrap_or(0);
        let on = self.dir.is_some() && settings.allow_agent_control && self.switch.allows(settings.allow_agent_control);
        if !on {
            self.stop();
            self.tried = None;
            return None;
        }
        // A changed port number restarts the server; the same wish that failed is not retried each frame.
        if self.listening.as_ref().is_some_and(|l| port != 0 && l.stop.port() != port) {
            self.stop();
        }
        let wanted = Wanted { on, port };
        if self.listening.is_some() || self.tried == Some(wanted) {
            return None;
        }
        self.tried = Some(wanted);
        match self.listen(port) {
            Ok(()) => None,
            Err(why) => Some(format!("{} {why}", tr("Agents can't connect:"))),
        }
    }

    /// Listens on loopback port `port` (0 for any free one) with a fresh token, and publishes it.
    fn listen(&mut self, port: u16) -> Result<(), String> {
        let Some(dir) = self.dir.clone() else { return Err(tr("WebCraft keeps no settings folder.").to_owned()) };
        let token = new_token().ok_or_else(|| tr("there are no random numbers for a token.").to_owned())?;
        let token_file = dir.join(TOKEN_FILE);
        let listener = std::net::TcpListener::bind(("127.0.0.1", port)).map_err(|e| e.to_string())?;
        // The token goes into its owner-only file before anything listens with it, and nowhere else.
        webcraft_mcp::channel().write_token_file(&token_file, &token).map_err(|e| e.to_string())?;
        let stop = match self.hub.listen_stoppable(listener, token.clone(), self.sender.clone(), false) {
            Ok(stop) => stop,
            Err(e) => {
                remove_token_file(&token_file, &token);
                return Err(e.to_string());
            }
        };
        let connection = Connection::new(stop.port(), token_file.clone(), env!("CARGO_PKG_VERSION"));
        if let Err(e) = write_connection(&dir, &connection) {
            stop.stop();
            remove_token_file(&token_file, &token);
            return Err(e.to_string());
        }
        self.listening = Some(Listening { stop, token, token_file });
        Ok(())
    }

    /// Stops listening, closes what agents had open and removes the connection and token files.
    fn stop(&mut self) {
        let Some(Listening { stop, token, token_file }) = self.listening.take() else { return };
        stop.stop();
        if let Some(dir) = &self.dir {
            remove_connection(dir, std::process::id());
        }
        remove_token_file(&token_file, &token);
    }

    /// Answers the requests that came in, one by one, with `run` (the editor's `App::control`).
    /// While nothing is let in a request that was already on its way is refused, unrun.
    pub fn poll(&mut self, mut run: impl FnMut(&str, &Value) -> Result<Value, String>) {
        while let Ok(request) = self.requests.try_recv() {
            self.last_use = Some(Instant::now());
            if self.listening.is_some() {
                webcraft_mcp::handle(request, &mut run);
            } else {
                webcraft_mcp::handle(request, |_, _| Err(refused()));
            }
        }
    }

    /// Whether an agent has used the window lately.
    pub fn connected(&self) -> bool {
        self.last_use.is_some_and(|at| at.elapsed() < self.recent)
    }

    /// When to look again whether an agent still counts as connected.
    pub fn next_check(&self) -> Option<Duration> {
        self.last_use.and_then(|at| self.recent.checked_sub(at.elapsed())).filter(|left| !left.is_zero())
    }

    /// For tests: counts an agent as connected for this long after its last request.
    #[cfg(test)]
    fn recent_for(mut self, recent: Duration) -> Agents {
        self.recent = recent;
        self
    }

    /// At quit: stops listening and removes the files.
    pub fn shutdown(&mut self) {
        self.stop();
    }
}

impl Drop for Agents {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use std::path::Path;

    use craft_control::agents::{CONNECTION_FILE, read_connection, remove_stale_connection};
    use craft_control::client::{Connection as Client, Request};
    use serde_json::json;
    use webcraft_ui::{Answer, App, Ask, Files, SiteFiles};

    use super::*;

    /// A scratch settings folder under the system's temporary folder, fresh and removed by `Drop`.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Scratch {
            let dir = std::env::temp_dir().join(format!("webcraft-agents-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            assert!(std::fs::create_dir_all(&dir).is_ok());
            Scratch(dir)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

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
            Err(String::new())
        }
        fn read_site_folder(&mut self, _: &Path) -> Result<SiteFiles, String> {
            Err(String::new())
        }
        fn write(&mut self, _: &Path, _: &str) -> Result<(), String> {
            Err(String::new())
        }
        fn write_site(
            &mut self,
            _: &Path,
            _: &webcraft_model::Site,
            _: webcraft_ui::Target,
            _: webcraft_ui::Styles,
        ) -> Result<(usize, webcraft_export::targets::Report), String> {
            Err(String::new())
        }
        fn tell(&mut self, _: &str) {}
        fn answers(&mut self) -> Vec<(Ask, Answer)> {
            Vec::new()
        }
    }

    fn agents(dir: &Path, flag: bool, launcher: bool) -> Agents {
        Agents::with_switch(Some(dir.to_owned()), AgentSwitch::fixed(flag, launcher), || {})
    }

    fn settings() -> AgentSettings {
        AgentSettings::default()
    }

    fn token(dir: &Path) -> String {
        std::fs::read_to_string(dir.join(TOKEN_FILE)).unwrap_or_default().trim().to_owned()
    }

    /// Sends `tool` as an agent's CLI does, from a thread of its own, and answers on this one the
    /// way the window does until the reply is in.
    fn call(agents: &mut Agents, app: &mut App, dir: &Path, tool: &str, params: Value, token: &str) -> Result<Value, String> {
        let port = agents.port().expect("listening");
        let (tool, token) = (tool.to_owned(), token.to_owned());
        let asked = std::thread::spawn(move || {
            let mut client = Client::new(webcraft_mcp::channel(), &format!("127.0.0.1:{port}"), Some(&token));
            client.call(Request::new(&tool, params)).map_err(|e| e.message().to_owned())
        });
        let started = Instant::now();
        while !asked.is_finished() && started.elapsed() < Duration::from_secs(20) {
            agents.poll(|m, p| app.control(m, p));
            std::thread::sleep(Duration::from_millis(2));
        }
        let _ = dir;
        asked.join().expect("the client thread")
    }

    #[test]
    fn listening_publishes_the_connection_and_an_owner_only_token_and_stopping_removes_both() {
        let dir = Scratch::new("files");
        let mut agents = agents(&dir.0, true, true);
        assert!(agents.sync(&settings()).is_none());
        assert!(agents.is_listening());
        let connection = read_connection(&dir.0).expect("readable").expect("published");
        assert_eq!(Some(connection.port), agents.port());
        assert_eq!(connection.token_file, dir.0.join(TOKEN_FILE));
        let secret = token(&dir.0);
        assert!(secret.len() >= 32, "a long random token");
        let published = std::fs::read_to_string(dir.0.join(CONNECTION_FILE)).expect("the connection file");
        assert!(!published.contains(&secret), "the connection file holds no secret");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.0.join(TOKEN_FILE)).expect("metadata").permissions().mode();
            assert_eq!(mode & 0o077, 0, "only the owner reads the token: {mode:o}");
        }
        let port = connection.port;
        assert!(craft_control::agents::probe(port, Duration::from_secs(1)));

        agents.shutdown();
        assert!(!agents.is_listening());
        assert!(!dir.0.join(CONNECTION_FILE).exists());
        assert!(!dir.0.join(TOKEN_FILE).exists());
        assert!(!craft_control::agents::probe(port, Duration::from_millis(200)), "nothing listens any more");
    }

    #[test]
    fn a_request_with_the_token_is_answered_by_the_editor_and_one_without_it_is_not() {
        let dir = Scratch::new("answer");
        let mut agents = agents(&dir.0, true, true);
        assert!(agents.sync(&settings()).is_none());
        let mut app = App::new(Box::new(NoFiles));
        let secret = token(&dir.0);

        let outline = call(&mut agents, &mut app, &dir.0, "outline", json!({}), &secret).expect("answered");
        assert_eq!(outline["pages"][0]["slug"], "index");
        let said = call(&mut agents, &mut app, &dir.0, "outline", json!({"page": 4}), &secret).unwrap_err();
        assert!(said.contains("no page number 4"), "{said}");
        let changed = json!({"commands": [{"command": "delete", "path": [0]}]});
        call(&mut agents, &mut app, &dir.0, "apply", changed, &secret).expect("applied by the editor's own call");
        assert!(app.document().site().pages[0].body.is_empty());
        assert!(app.status().starts_with("An agent: Deleted"), "{}", app.status());

        let before = app.document().revision();
        let wrong = call(&mut agents, &mut app, &dir.0, "undo", json!({}), "not-the-token-not-the-token-not-the-token").unwrap_err();
        assert!(wrong.contains("unauthorized") || wrong.contains("token"), "{wrong}");
        assert_eq!(app.document().revision(), before, "a stranger changed nothing");
        assert!(!wrong.contains(&secret), "and the refusal does not repeat the real token");
    }

    #[test]
    fn saying_no_on_first_run_leaves_the_control_server_quiet() {
        let dir = Scratch::new("first-run");
        // The launcher would allow it. The person's No, which is also the first-run default, still wins.
        let mut agents = agents(&dir.0, true, true);
        let prefs = webcraft_ui::Prefs::default();
        assert!(!prefs.agents_asked);
        assert!(!prefs.agents.allow_agent_control);
        assert!(agents.sync(&prefs.agents).is_none());
        assert!(!agents.is_listening());
        assert!(!dir.0.join(CONNECTION_FILE).exists() && !dir.0.join(TOKEN_FILE).exists());
    }

    #[test]
    fn turning_the_setting_off_stops_listening_and_the_next_start_has_a_new_token() {
        let dir = Scratch::new("switch");
        let mut agents = agents(&dir.0, true, true);
        agents.sync(&settings());
        let (first, port) = (token(&dir.0), agents.port().expect("listening"));

        let mut off = settings();
        off.allow_agent_control = false;
        assert!(agents.sync(&off).is_none());
        assert!(!agents.is_listening());
        assert!(!dir.0.join(CONNECTION_FILE).exists() && !dir.0.join(TOKEN_FILE).exists());
        assert!(!craft_control::agents::probe(port, Duration::from_millis(200)));

        assert!(agents.sync(&settings()).is_none());
        assert!(agents.is_listening());
        assert_ne!(token(&dir.0), first, "a fresh token every time");
    }

    #[test]
    fn with_the_suites_flag_the_launcher_decides_and_without_it_the_person_does() {
        // (flag, launcher) → listening, with the person's setting on.
        for (flag, launcher, listens) in [(false, false, true), (false, true, true), (true, false, false), (true, true, true)] {
            let dir = Scratch::new("launcher");
            let mut agents = agents(&dir.0, flag, launcher);
            assert!(agents.sync(&settings()).is_none());
            assert_eq!(agents.is_listening(), listens, "flag {flag}, launcher {launcher}");
            assert_eq!(agents.switch_on(), listens);
            assert_eq!(dir.0.join(CONNECTION_FILE).exists(), listens);
            agents.stop();
        }
        // The person's setting off: nothing listens, whatever the suite says.
        let dir = Scratch::new("launcher-off");
        let mut agents = agents(&dir.0, false, false);
        let mut off = settings();
        off.allow_agent_control = false;
        assert!(agents.sync(&off).is_none());
        assert!(!agents.is_listening());
    }

    #[test]
    fn a_window_with_no_settings_folder_listens_for_nobody() {
        let mut agents = Agents::with_switch(None, AgentSwitch::fixed(true, true), || {});
        assert!(agents.sync(&settings()).is_none());
        assert!(!agents.is_listening());
    }

    #[test]
    fn a_port_that_cant_be_had_is_said_once_and_leaves_nothing_behind() {
        let dir = Scratch::new("busy");
        let taken = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
        let mut wish = settings();
        wish.control_port = u32::from(taken.local_addr().expect("an address").port());
        let mut agents = agents(&dir.0, true, true);
        let said = agents.sync(&wish).expect("it says why not");
        assert!(said.starts_with("Agents can't connect:"), "{said}");
        assert!(!agents.is_listening());
        assert!(!dir.0.join(CONNECTION_FILE).exists() && !dir.0.join(TOKEN_FILE).exists());
        assert!(agents.sync(&wish).is_none(), "not said again each frame");
        drop(taken);
        wish.control_port = 0;
        assert!(agents.sync(&wish).is_none());
        assert!(agents.is_listening(), "a changed wish is tried");
    }

    #[test]
    fn a_connection_file_left_by_a_crash_is_removed_at_start_and_a_live_one_is_kept() {
        let dir = Scratch::new("stale");
        let gone = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
        let port = gone.local_addr().expect("an address").port();
        drop(gone);
        assert!(write_connection(&dir.0, &Connection::new(port, dir.0.join(TOKEN_FILE), "crashed")).is_ok());
        let agents = Agents::start(Some(dir.0.clone()), || {});
        assert!(!dir.0.join(CONNECTION_FILE).exists(), "nothing listens there: removed");
        drop(agents);

        let live = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
        let port = live.local_addr().expect("an address").port();
        assert!(write_connection(&dir.0, &Connection::new(port, dir.0.join(TOKEN_FILE), "another")).is_ok());
        remove_stale_connection(&dir.0);
        assert!(dir.0.join(CONNECTION_FILE).exists(), "something listens there: kept");
    }

    #[test]
    fn an_agent_counts_as_connected_for_a_while_after_its_last_request() {
        let dir = Scratch::new("recent");
        let mut agents = agents(&dir.0, true, true).recent_for(Duration::from_millis(400));
        agents.sync(&settings());
        let mut app = App::new(Box::new(NoFiles));
        assert!(!agents.connected() && agents.next_check().is_none());
        let secret = token(&dir.0);
        call(&mut agents, &mut app, &dir.0, "check", json!({}), &secret).expect("answered");
        assert!(agents.connected());
        assert!(agents.next_check().is_some());
        std::thread::sleep(Duration::from_millis(450));
        assert!(!agents.connected());
        assert!(agents.next_check().is_none());
    }

    #[test]
    fn a_request_still_on_its_way_when_agents_are_turned_off_is_refused_unrun() {
        let dir = Scratch::new("late");
        let mut agents = agents(&dir.0, true, true);
        agents.sync(&settings());
        let (tx, rx) = channel();
        let (request, reply) = ControlRequest::new("apply", json!({"commands": [{"command": "delete", "path": [0]}]}));
        assert!(tx.send(request).is_ok());
        // The request is in the queue when the person turns agents off.
        let mut off = settings();
        off.allow_agent_control = false;
        agents.sync(&off);
        agents.requests = rx;
        let mut ran = false;
        agents.poll(|_, _| {
            ran = true;
            Ok(Value::Null)
        });
        assert!(!ran, "it never ran");
        let answer = reply.recv_timeout(Duration::from_secs(1)).expect("an answer");
        assert_eq!(answer["ok"], false);
        assert_eq!(answer["error"], "Agents may not use this window.");
    }
}
