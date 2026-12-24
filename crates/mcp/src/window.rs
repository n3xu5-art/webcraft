//! The window's side of the control channel (WC-11b): what the open WebCraft window tells
//! craft-control's server about its requests, and how a request that arrived is answered. The
//! desktop app and the end-to-end test both use it, so the test runs the code that ships.
//!
//! The window runs each request on its own thread, from its own frame loop, through
//! `webcraft_ui::App::control`. This crate does not depend on the window: [`handle`] takes the
//! function that runs a tool.

use std::sync::atomic::Ordering;

use craft_control::server::{Hub, Protocol, Summary};
use craft_control::{ControlRequest, Effect};
use serde_json::{Value, json};

use crate::tools::{TOOL_NAMES, effect};

/// The longest request line the control server reads, by default an `apply` of a few hundred commands: `agents.line_bytes` in
/// `[limits]` (`usize::MAX` for no limit).
fn max_line() -> usize {
    webcraft_model::limits::most(webcraft_model::limits::current().agents.line_bytes)
}

/// WebCraft's requests, as the control server needs to know them: each tool is a request named
/// after it, and only `apply`, `undo`, `redo`, `select`, `accept_note` and `dismiss_note` do more than read.
pub struct WindowProtocol;

impl Protocol for WindowProtocol {
    fn summary(&self, method: &str, params: &Value) -> Summary {
        let tool = TOOL_NAMES.iter().copied().find(|name| *name == method);
        let reads = tool.is_some_and(|name| effect(name) == Some(craft_mcp_server::Effect::ReadOnly));
        let steps = (method == "apply").then(|| params.get("commands").and_then(Value::as_array).map_or(0, Vec::len));
        Summary { what: format!("`{method}`"), effect: if reads { Effect::ReadsOnly } else { Effect::Changes }, command: tool, steps, long: false }
    }

    fn document(&self) -> &'static str {
        "site"
    }

    fn change_event(&self) -> &'static str {
        "site.changed"
    }

    fn revision_method(&self) -> &'static str {
        "outline"
    }

    fn docs(&self) -> &'static str {
        "docs/editor.md (Scripts and agents)"
    }

    fn capabilities(&self) -> Value {
        json!({"app": "WebCraft", "tools": TOOL_NAMES, "subscribe": false})
    }
}

/// The control server for the window: loopback only, and `wake` asks the window for a frame when a
/// request is waiting.
pub fn hub(wake: impl Fn() + Send + Sync + 'static) -> Hub {
    Hub::new(WindowProtocol, wake, max_line())
}

/// Answers `request` with what `run` makes of its method and arguments, as the window does on its
/// own thread. A request cancelled while it waited is dropped unrun.
pub fn handle(request: ControlRequest, run: impl FnOnce(&str, &Value) -> Result<Value, String>) {
    if request.refuse_cancelled_chat() || !request.ticket.take() {
        return;
    }
    request.started.store(true, Ordering::Relaxed);
    let reply = match run(&request.method, &request.params) {
        Ok(result) => json!({"ok": true, "result": result}),
        Err(error) => json!({"ok": false, "error": error}),
    };
    // The connection that asked may have gone; there is nobody to tell then.
    let _ = request.reply.send(reply);
}
