//! Editing text in the person's own browser, the editor's half (WC-20b, `docs/design.md` §33). `webcraft-live` serves the edit build and
//! passes each change on; here each change is judged against the document and applied as an ordinary `SetText` through `App::apply`:
//! one undo step, grouped with the next change of the same element as typing is, seen by agents and the Problems list like any other.
//! WC-20c adds View > Edit in browser, which starts it, opens the open page in the person's browser and says so in the status line, and
//! stops it when chosen again.

use std::time::{Duration, Instant};

use egui::Context;
use webcraft_edit::{Command, ElementPath};
use webcraft_live::{Answer, Change, LiveEdit};

use crate::App;
use crate::layers::element_at;
use crate::{tf, tr};

/// The typing groups of browser changes start here, far above the properties form's, so the two never share one.
const FIRST_GROUP: u64 = 1 << 62;
/// The least time between two builds made because the document changed in the editor. A build after a change from the browser is made
/// at once, so the version the browser is told is the one it is then served.
const BUILD_GAP: Duration = Duration::from_millis(300);

/// The server, while editing in the browser is on, and what it serves.
#[derive(Default)]
pub(crate) struct LiveState {
    server: Option<LiveEdit>,
    /// When the build it serves was made.
    built_at: Option<Instant>,
    /// The typing groups handed out.
    groups: u64,
    /// The last change from the browser, to group the next one of the same element with it.
    last: Option<Typed>,
}

/// A change from the browser that was applied.
struct Typed {
    page: usize,
    path: ElementPath,
    group: u64,
    /// The document's version right after it.
    revision: u64,
}

impl App {
    /// Starts editing in the browser, or rebuilds if it is on: starts the server on `127.0.0.1`, builds the site into it, and gives the
    /// address of the open page for the person's browser. `ctx` is woken when a change arrives. The words of a refusal, through `tr`.
    pub fn start_live_edit(&mut self, ctx: &Context) -> Result<String, String> {
        if self.live.server.is_none() {
            let wake = ctx.clone();
            let server =
                LiveEdit::start(move || wake.request_repaint()).map_err(|e| format!("{} {e}", tr("Couldn't start editing in the browser:")))?;
            self.live = LiveState { server: Some(server), groups: FIRST_GROUP, ..LiveState::default() };
        }
        if let Err(why) = self.live_build() {
            self.live = LiveState::default();
            return Err(why);
        }
        Ok(self.live_edit_address().unwrap_or_default())
    }

    /// View > Edit in browser (WC-20c): starts editing in the browser and opens the open page there, or stops it if it is on. The
    /// status line says which, and where; it names the port, never the address, which holds the session's token.
    pub(crate) fn toggle_live_edit(&mut self, ctx: &Context) {
        if self.live.server.is_some() {
            self.stop_live_edit();
            self.status = tr("Stopped editing in the browser.").to_owned();
            return;
        }
        let address = match self.start_live_edit(ctx) {
            Ok(address) => address,
            Err(why) => {
                self.status = why;
                return;
            }
        };
        if !self.files.open_link(&address) {
            self.stop_live_edit();
            self.status = tr("Couldn't open your browser, so editing in the browser stopped.").to_owned();
            return;
        }
        let port = self.live.server.as_ref().map_or(0, LiveEdit::port);
        self.status = tf("Editing in your browser, at 127.0.0.1:{n}. Choose Edit in browser again to stop.", &[("n", &port.to_string())]);
    }

    /// Stops editing in the browser. The page there can no longer reach the editor.
    pub fn stop_live_edit(&mut self) {
        self.live = LiveState::default();
    }

    /// The address of the open page in the edit build, while editing in the browser is on. For the person's browser only: it holds the
    /// session's token, so it is never written to a file or a log.
    pub fn live_edit_address(&self) -> Option<String> {
        let server = self.live.server.as_ref()?;
        let slug = self.doc.open_page().map_or("index", |p| p.slug.as_str());
        Some(server.page_address(&format!("{slug}.html")))
    }

    /// Takes the changes that came from the browser and keeps what it serves up to date. Called once a frame; says when to look again
    /// when a build waits for its gap, `None` when nothing waits.
    pub fn live_edit_step(&mut self) -> Option<Duration> {
        let server = self.live.server.as_ref()?;
        let changes = server.take_changes();
        let mut answers = Vec::with_capacity(changes.len());
        for change in changes {
            let answer = self.take_change(&change);
            answers.push((change, answer));
        }
        let served = self.live.server.as_ref().map_or(0, LiveEdit::version);
        let mut wait = None;
        if served != self.doc.revision() || self.live.built_at.is_none() {
            let since = self.live.built_at.map_or(BUILD_GAP, |at| at.elapsed());
            if !answers.is_empty() || since >= BUILD_GAP {
                if let Err(why) = self.live_build() {
                    self.status = why;
                }
            } else {
                wait = Some(BUILD_GAP.saturating_sub(since));
            }
        }
        // The answers go once the build they name is served, so the browser never sees a version it can't load.
        for (change, answer) in answers {
            let _ = change.answer.send(answer);
        }
        wait
    }

    /// Builds the site into the server, as the document is now.
    fn live_build(&mut self) -> Result<(), String> {
        let Some(server) = self.live.server.as_ref() else { return Ok(()) };
        let files = webcraft_export::edit_build(self.doc.site()).map_err(|e| format!("{} {e}", tr("Couldn't build the pages for the browser:")))?;
        server.set(self.doc.revision(), files.into_iter().map(|f| (f.path, f.contents)));
        self.live.built_at = Some(Instant::now());
        Ok(())
    }

    /// Judges one change against the document and applies it. The page the person has open in the editor stays open.
    fn take_change(&mut self, change: &Change) -> Answer {
        let revision = self.doc.revision();
        if change.version != revision {
            return Answer::Stale;
        }
        let Some(index) = self.doc.site().pages.iter().position(|p| p.slug == change.page) else { return Answer::Stale };
        let Some(el) = element_at(&self.doc.site().pages[index].body, &change.path) else { return Answer::Stale };
        // The edit build marks only elements whose words are their own and that hold no element (§33, as built for WC-20a).
        if !el.children.is_empty() {
            return Answer::Refused(tr("That element holds others. Change its words in WebCraft.").to_owned());
        }
        let text = (!change.text.is_empty()).then(|| change.text.clone());
        if el.text == text {
            return Answer::Done(revision);
        }
        let group = match &self.live.last {
            Some(last) if last.page == index && last.path == change.path && last.revision == revision => last.group,
            _ => {
                self.live.groups = self.live.groups.saturating_add(1);
                self.live.groups
            }
        };
        let open = self.doc.page();
        let selection = self.doc.selection().cloned();
        if index != open && self.doc.set_page(index).is_err() {
            return Answer::Stale;
        }
        let applied = self.apply(Command::SetText { path: change.path.clone(), text, group: Some(group) });
        if index != open {
            let _ = self.doc.set_page(open);
            let _ = self.doc.select(selection);
        }
        match applied {
            Ok(()) => {
                let revision = self.doc.revision();
                self.live.last = Some(Typed { page: index, path: change.path.clone(), group, revision });
                self.status = tr("Changed words from the browser.").to_owned();
                Answer::Done(revision)
            }
            Err(e) => Answer::Refused(format!("{} {e}", tr("Couldn't change the page:"))),
        }
    }
}
