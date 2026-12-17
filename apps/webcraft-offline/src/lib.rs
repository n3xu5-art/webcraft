//! WebCraft Offline, the sidecar's window (WC-37b, `docs/design.md` §28): a parcel opened, each of its needs walked through a step at a time,
//! by keyboard and screen reader, and only what the need's kind lets back written into `out/`. What it does is `webcraft-offline`'s; this is the
//! window around it.
//!
//! - **Every step says what it is for, in a sentence, before it asks for anything.** The person may not be technical, and the machine may be borrowed.
//! - **The network is looked at** at the start and before every step that touches a secret ([`network`]). An interface other than loopback that
//!   is up is said plainly; the person may go on, but says so first, and is asked again if another comes up.
//! - **Secret keys are kept on this machine, or on a second medium** ([`store`]), never in the parcel: a folder inside it is refused.
//! - **Nothing is sent.** The last screen says what is in `out/`, in words, before the stick is taken away.
//!
//! There is no network code here, and none may come: `cargo xtask ci` checks this crate's dependencies and every source file, as it does the core's.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

pub mod network;
pub mod store;

use std::path::{Path, PathBuf};

use egui::accesskit::{Live, Role};
use egui::{Key, RichText, TextEdit, Ui};
use webcraft_offline::{Made, OfflineError, Secret, Tip, check_keys, import_key, make_key, make_keys, open_tips, read_secret, save_tip, send_read};
use webcraft_parcel::{Manifest, Need, Returned, returns};
use zeroize::Zeroize as _;

pub use network::Network;

/// Marks `english` as words a person reads, so a translation can map it in one place later.
pub fn tr(english: &'static str) -> &'static str {
    english
}

/// A fingerprint in groups of four, as `parcel take` shows it, to read one against the other.
pub fn grouped(fingerprint: &str) -> String {
    fingerprint.chars().collect::<Vec<_>>().chunks(4).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join(" ")
}

/// A passphrase being typed or held: wiped from memory when it is let go.
#[derive(Default)]
struct Pass(String);

impl Drop for Pass {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl Pass {
    fn clear(&mut self) {
        self.0.zeroize();
    }
}

/// Where the window looks for things: the machine's own places, or a test's.
#[derive(Clone, Debug, Default)]
pub struct Places {
    /// The parcel to open first, from the command line.
    pub parcel: Option<PathBuf>,
    /// The folder secret keys are kept in, suggested.
    pub keys: PathBuf,
    /// Where the system lists network interfaces (`/sys/class/net`); `None` where it doesn't.
    pub interfaces: Option<PathBuf>,
    /// Where removable media are mounted (`/media/<user>`), to offer the parcels and sticks found there.
    pub media: Vec<PathBuf>,
}

impl Places {
    /// This machine's: the keys in Tails' Persistent Storage when there is one, else in the home folder.
    pub fn of_this_machine(parcel: Option<PathBuf>) -> Self {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
        let persistent = home.join("Persistent");
        let keys = if persistent.is_dir() { persistent.join("WebCraft Offline keys") } else { home.join("WebCraft Offline keys") };
        let user = std::env::var_os("USER").map(PathBuf::from).unwrap_or_default();
        let media =
            if user.as_os_str().is_empty() { Vec::new() } else { vec![PathBuf::from("/media").join(&user), PathBuf::from("/run/media").join(&user)] };
        Places { parcel, keys, interfaces: network::system_root(), media }
    }
}

/// The parcel open now.
struct Opened {
    dir: PathBuf,
    manifest: Manifest,
}

/// One screen of the window.
enum Screen {
    /// Which parcel.
    Open,
    /// What the parcel asks for.
    Needs,
    Make(Box<MakeFlow>),
    Check(Box<CheckFlow>),
    Tips(Box<TipsFlow>),
    /// What is in `out/`, before the stick is taken away.
    Leave,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MakeStage {
    Intro,
    Main,
    Spare,
    ReadBack,
    Send,
}

#[derive(Default)]
struct KeyForm {
    name: String,
    import: bool,
    file: String,
    pass: Pass,
    repeat: Pass,
}

struct MakeFlow {
    index: usize,
    list: String,
    stage: MakeStage,
    keys: String,
    main: KeyForm,
    spare: KeyForm,
    spare_folder: String,
    again: Pass,
    main_made: Option<Made>,
    spare_made: Option<Made>,
    spare_path: Option<PathBuf>,
    disk_ok: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CheckStage {
    Intro,
    Key,
    Run,
}

#[derive(Default)]
struct CheckEntry {
    file: String,
    pass: Pass,
    held: Option<Secret>,
    skipped: bool,
}

struct CheckFlow {
    index: usize,
    list: String,
    stage: CheckStage,
    keys: String,
    fingerprints: Vec<String>,
    at: usize,
    entries: Vec<CheckEntry>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TipsStage {
    Intro,
    Key,
    Read,
    Finish,
}

/// `openTips` (WC-37c). The tips are opened once, when a key is unlocked, and held only here: what they say is wiped from memory when the flow
/// ends ([`Tip`]'s drop), and goes nowhere but a file the person saves outside the parcel. They are shown as labels, never in a text field,
/// whose undo history would keep a copy; what egui lays out to draw is let go, not wiped, so wiping is best effort (`docs/design.md` §28.5).
struct TipsFlow {
    index: usize,
    list: String,
    count: usize,
    stage: TipsStage,
    keys: String,
    file: String,
    pass: Pass,
    tips: Vec<Tip>,
    at: usize,
    read: Vec<bool>,
    folder: String,
    disk_ok: bool,
    send: bool,
}

/// The window.
pub struct Sidecar {
    places: Places,
    parcel_text: String,
    opened: Option<Opened>,
    screen: Screen,
    network: Network,
    /// The interfaces the person said they'd go on with.
    allowed: Option<Vec<String>>,
    status: String,
    problem: Option<String>,
    /// What each need of the open parcel came to, this time.
    finished: Vec<Option<String>>,
    focus: bool,
    contrast: bool,
}

impl Sidecar {
    pub fn new(places: Places) -> Self {
        let network = network::look(places.interfaces.as_deref());
        let parcel_text = places.parcel.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
        let mut sidecar = Sidecar {
            places,
            parcel_text,
            opened: None,
            screen: Screen::Open,
            network,
            allowed: None,
            status: String::new(),
            problem: None,
            finished: Vec::new(),
            focus: true,
            contrast: false,
        };
        if sidecar.places.parcel.is_some() {
            sidecar.open_parcel();
        }
        sidecar
    }

    /// What the status line says now: the last thing done, read out without moving focus.
    pub fn status(&self) -> &str {
        &self.status
    }

    /// Why the last step couldn't be done, while its screen is showing.
    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    /// The network as last looked at.
    pub fn network(&self) -> &Network {
        &self.network
    }

    fn say(&mut self, words: impl Into<String>) {
        self.status = words.into();
        self.problem = None;
    }

    fn refuse(&mut self, why: impl Into<String>) {
        let why = why.into();
        self.status = why.clone();
        self.problem = Some(why);
    }

    fn go(&mut self, screen: Screen) {
        self.screen = screen;
        self.problem = None;
        self.focus = true;
    }

    /// Looks at the network again.
    fn look(&mut self) {
        self.network = network::look(self.places.interfaces.as_deref());
    }

    /// Whether a step that touches a secret may go on: the network is off, can't be told, or the person said they'd go on with what is up.
    fn may_go_on(&self) -> bool {
        match &self.network {
            Network::On(up) => self.allowed.as_ref() == Some(up),
            Network::Off | Network::Unknown => true,
        }
    }

    fn open_parcel(&mut self) {
        let dir = PathBuf::from(self.parcel_text.trim());
        if dir.as_os_str().is_empty() {
            return self.refuse(tr("Say where the parcel is: the folder whose name ends in .parcel."));
        }
        match Manifest::read(&dir) {
            Ok(manifest) => {
                let site = manifest.site.clone();
                self.finished = vec![None; manifest.needs.len()];
                self.opened = Some(Opened { dir, manifest });
                self.go(Screen::Needs);
                self.say(format!("Opened the parcel from {site}."));
            }
            Err(e) => self.refuse(format!("That can't be opened: the parcel {e}.")),
        }
    }

    /// Whether the answer to need `index` is already in `out/`.
    fn answered(&self, index: usize) -> bool {
        let Some(opened) = &self.opened else { return false };
        let Some(need) = opened.manifest.needs.get(index) else { return false };
        returns(need).returns.iter().all(|(file, _)| std::fs::symlink_metadata(opened.dir.join("out").join(file)).is_ok())
    }

    fn start(&mut self, index: usize) {
        let Some(opened) = &self.opened else { return };
        let Some(need) = opened.manifest.needs.get(index).cloned() else { return };
        let keys = self.places.keys.display().to_string();
        let site = opened.manifest.site.clone();
        self.look();
        match need {
            Need::MakeKeys { list } => {
                let name = format!("{site} {list}");
                self.go(Screen::Make(Box::new(MakeFlow {
                    index,
                    stage: MakeStage::Intro,
                    keys,
                    main: KeyForm { name: name.clone(), ..KeyForm::default() },
                    spare: KeyForm { name: format!("{name} spare"), ..KeyForm::default() },
                    spare_folder: String::new(),
                    again: Pass::default(),
                    main_made: None,
                    spare_made: None,
                    spare_path: None,
                    disk_ok: false,
                    list,
                })));
            }
            Need::CheckKeys { list, keys: fingerprints } => {
                let entries = fingerprints.iter().map(|_| CheckEntry::default()).collect();
                self.go(Screen::Check(Box::new(CheckFlow { index, list, stage: CheckStage::Intro, keys, fingerprints, at: 0, entries })));
            }
            Need::OpenTips { list, tips } => {
                self.go(Screen::Tips(Box::new(TipsFlow {
                    index,
                    count: tips.len(),
                    list,
                    stage: TipsStage::Intro,
                    keys,
                    file: String::new(),
                    pass: Pass::default(),
                    tips: Vec::new(),
                    at: 0,
                    read: Vec::new(),
                    folder: String::new(),
                    disk_ok: false,
                    send: false,
                })));
            }
        }
    }

    /// Draws the window, in `ui`.
    pub fn ui(&mut self, ui: &mut Ui) {
        self.view_options(ui);
        ui.separator();
        egui::ScrollArea::vertical().auto_shrink([false, true]).max_height((ui.available_height() - 40.0).max(120.0)).show(ui, |ui| {
            ui.set_max_width(760.0);
            match std::mem::replace(&mut self.screen, Screen::Open) {
                Screen::Open => {
                    self.screen = Screen::Open;
                    self.open_screen(ui);
                }
                Screen::Needs => {
                    self.screen = Screen::Needs;
                    self.needs_screen(ui);
                }
                Screen::Make(mut flow) => {
                    let next = self.make_screen(ui, &mut flow);
                    if matches!(self.screen, Screen::Open) {
                        self.screen = next.unwrap_or(Screen::Make(flow));
                    }
                }
                Screen::Check(mut flow) => {
                    let next = self.check_screen(ui, &mut flow);
                    if matches!(self.screen, Screen::Open) {
                        self.screen = next.unwrap_or(Screen::Check(flow));
                    }
                }
                Screen::Tips(mut flow) => {
                    let next = self.tips_screen(ui, &mut flow);
                    if matches!(self.screen, Screen::Open) {
                        self.screen = next.unwrap_or(Screen::Tips(flow));
                    }
                }
                Screen::Leave => {
                    self.screen = Screen::Leave;
                    self.leave_screen(ui);
                }
            }
        });
        ui.separator();
        self.status_line(ui);
    }

    /// Larger text and high contrast, for whoever is at the machine.
    fn view_options(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let zoom = ui.ctx().zoom_factor();
            if ui.button(tr("Smaller text")).clicked() {
                ui.ctx().set_zoom_factor((zoom - 0.25).max(1.0));
            }
            if ui.button(tr("Larger text")).clicked() {
                ui.ctx().set_zoom_factor((zoom + 0.25).min(3.0));
            }
            if ui.checkbox(&mut self.contrast, tr("High contrast")).changed() {
                set_contrast(ui.ctx(), self.contrast);
            }
        });
    }

    /// A polite live region: what it says is read out without moving focus.
    fn status_line(&self, ui: &mut Ui) {
        let response = ui.label(self.status.as_str());
        let text = self.status.clone();
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_role(Role::Status);
            node.set_label(text);
            node.set_live(Live::Polite);
        });
    }

    /// What the network is, said at the top of a screen. With `secret`, a step here touches a secret, so an interface that is up is said as a
    /// warning and the person is asked to say they'll go on.
    fn network_note(&mut self, ui: &mut Ui, secret: bool) {
        match self.network.clone() {
            Network::Off => {
                ui.label(tr("This machine is offline: no network but its own loopback is up."));
            }
            Network::Unknown => {
                ui.label(tr("WebCraft Offline can't tell whether this machine is online. Make sure its network is off: unplug its cable and turn its wireless off."));
            }
            Network::On(up) => {
                let names = up.join(", ");
                ui.label(RichText::new(format!("This machine is online ({names}). Unplug it, or turn its network off, before you go on.")).strong());
                ui.horizontal(|ui| {
                    if ui.button(tr("Look again")).clicked() {
                        self.look();
                        let said = match &self.network {
                            Network::Off => tr("This machine is offline now."),
                            Network::On(_) => tr("This machine is still online."),
                            Network::Unknown => tr("WebCraft Offline can't tell whether this machine is online."),
                        };
                        self.say(said);
                    }
                    if secret {
                        let mut going_on = self.allowed.as_ref() == Some(&up);
                        if ui.checkbox(&mut going_on, tr("I know it's online, and I'll go on")).changed() {
                            self.allowed = going_on.then(|| up.clone());
                        }
                    }
                });
            }
        }
    }

    /// A field with its label: the label names it for a screen reader. The first field of a screen takes the keyboard when the screen opens.
    fn field(&mut self, ui: &mut Ui, label: &str, text: &mut String, secret: bool) -> egui::Response {
        let named = ui.label(label);
        let response = ui.add(TextEdit::singleline(text).password(secret).desired_width(520.0)).labelled_by(named.id);
        if secret {
            // egui keeps a field's undo history, in plain text, for as long as the window is open; a passphrase's is emptied every frame,
            // so no copy outlives the one this window wipes.
            if let Some(mut state) = egui::text_edit::TextEditState::load(ui.ctx(), response.id) {
                state.set_undoer(Default::default());
                state.store(ui.ctx(), response.id);
            }
        }
        if std::mem::take(&mut self.focus) {
            response.request_focus();
        }
        response
    }

    /// The first button of a screen with no field takes the keyboard when the screen opens.
    fn first_button(&mut self, ui: &mut Ui, label: &str, enabled: bool) -> bool {
        let response = ui.add_enabled(enabled, egui::Button::new(label));
        if enabled && std::mem::take(&mut self.focus) {
            response.request_focus();
        }
        response.clicked()
    }

    fn problem_line(&self, ui: &mut Ui) {
        if let Some(problem) = &self.problem {
            ui.label(RichText::new(problem.as_str()).strong());
        }
    }

    fn heading(ui: &mut Ui, words: &str) {
        let response = ui.heading(words);
        let name = words.to_owned();
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_role(Role::Heading);
            node.set_label(name);
        });
    }

    // ---- Screens -------------------------------------------------------------------------------------------------------------------

    fn open_screen(&mut self, ui: &mut Ui) {
        Self::heading(ui, tr("Open a parcel"));
        ui.label(tr(
            "A parcel is a folder brought from the online machine on a stick. It says what is needed here, and carries back only what may go back.",
        ));
        self.network_note(ui, false);
        ui.add_space(8.0);
        let mut text = std::mem::take(&mut self.parcel_text);
        let response = self.field(ui, tr("The parcel's folder (its name ends in .parcel)"), &mut text, false);
        self.parcel_text = text;
        let enter = response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let found = store::parcels_on(&self.places.media);
        if !found.is_empty() {
            ui.label(tr("Found on the sticks plugged in:"));
            for path in found {
                if ui.button(format!("Use {}", path.display())).clicked() {
                    self.parcel_text = path.display().to_string();
                }
            }
        }
        self.problem_line(ui);
        if ui.button(tr("Open")).clicked() || enter {
            self.open_parcel();
        }
    }

    fn needs_screen(&mut self, ui: &mut Ui) {
        let Some(opened) = &self.opened else { return self.go(Screen::Open) };
        let site = opened.manifest.site.clone();
        let made = opened.manifest.made.clone();
        let needs = opened.manifest.needs.clone();
        let dir = opened.dir.display().to_string();
        Self::heading(ui, &format!("What {site} asks for"));
        ui.label(format!(
            "The parcel at {dir} was made on {made}. Do each of these in turn; each step says what it is for before it asks for anything."
        ));
        self.network_note(ui, false);
        ui.add_space(8.0);
        let mut chosen = None;
        for (index, need) in needs.iter().enumerate() {
            ui.label(RichText::new(describe(need)).strong());
            let finished = self.finished.get(index).cloned().flatten();
            if let Some(said) = finished {
                ui.label(format!("Done: {said}"));
            } else if self.answered(index) {
                ui.label(tr("Done: its answer is already in out/."));
            } else if self.first_button(ui, &format!("Start: {}", short(need)), true) {
                chosen = Some(index);
            }
            ui.add_space(6.0);
        }
        if let Some(index) = chosen {
            return self.start(index);
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button(tr("I'm done here")).clicked() {
                self.go(Screen::Leave);
            }
            if ui.button(tr("Open another parcel")).clicked() {
                self.opened = None;
                self.go(Screen::Open);
            }
        });
    }

    fn leave_screen(&mut self, ui: &mut Ui) {
        let Some(opened) = &self.opened else { return self.go(Screen::Open) };
        let out = opened.dir.join("out");
        let mut lines = Vec::new();
        for need in &opened.manifest.needs {
            for (file, kind) in returns(need).returns {
                if std::fs::symlink_metadata(out.join(&file)).is_ok() {
                    let what = match kind {
                        Returned::PublicKeys => tr("the public parts of the keys, for the server. Nothing secret."),
                        Returned::CheckLines => tr("one line for each key: whether it opened its own test. Nothing a test held but its value."),
                        Returned::ReadIds => tr("the ids of the tips you chose to say you read, or none. Nothing any tip said."),
                    };
                    lines.push(format!("out/{file}: {what}"));
                }
            }
        }
        let left = (0..opened.manifest.needs.len()).filter(|i| !self.answered(*i)).count();
        Self::heading(ui, tr("Before you take the stick away"));
        if lines.is_empty() {
            ui.label(tr("Nothing has been written into out/, so the parcel goes back as it came."));
        } else {
            ui.label(tr("This is everything in out/, the only part of the parcel the online machine reads:"));
            for line in &lines {
                ui.label(line.as_str());
            }
        }
        if left > 0 {
            ui.label(format!("{left} of the parcel's needs aren't done. They can be done another time, with the same parcel."));
        }
        ui.label(tr(
            "Nothing is sent from this machine: take the stick back yourself. On the online machine, give the parcel's folder to webcraft-cli parcel take. Never plug the stick that holds the spare key into the online machine.",
        ));
        ui.add_space(8.0);
        if self.first_button(ui, tr("Back to the list"), true) {
            self.go(Screen::Needs);
        }
    }

    // ---- makeKeys ------------------------------------------------------------------------------------------------------------------

    /// `makeKeys`. Gives the screen to go to when the flow ends.
    fn make_screen(&mut self, ui: &mut Ui, flow: &mut MakeFlow) -> Option<Screen> {
        let total = 5;
        let step = match flow.stage {
            MakeStage::Intro => 1,
            MakeStage::Main => 2,
            MakeStage::Spare => 3,
            MakeStage::ReadBack => 4,
            MakeStage::Send => 5,
        };
        Self::heading(ui, &format!("Make the keys for {}: step {step} of {total}", flow.list));
        match flow.stage {
            MakeStage::Intro => {
                ui.label(format!(
                    "You'll make two keys for {}: the key in use, kept on this machine, and a spare, kept on a second stick in a safe place. If the key in use is lost, or this machine breaks, the spare still opens what was sealed.",
                    flow.list
                ));
                ui.label(tr(
                    "Each key has its own passphrase. Choose several words you'll remember, write each passphrase down on paper, and keep the paper apart from what it opens. A lost passphrase loses everything sealed to its key: no one can open it, WebCraft included.",
                ));
                ui.label(tr(
                    "These keys aren't post-quantum: whoever keeps sealed messages today could open them with a large enough quantum computer one day.",
                ));
                ui.add_space(6.0);
                ui.label(tr(
                    "The key in use is kept in this folder on this machine. On Tails, keep it in Persistent Storage, so it is there next time.",
                ));
                let mut keys = std::mem::take(&mut flow.keys);
                self.field(ui, tr("The folder for the key in use"), &mut keys, false);
                flow.keys = keys;
                self.problem_line(ui);
                self.back_next(ui, tr("Continue"), true, |me, _| {
                    let keys = PathBuf::from(flow.keys.trim());
                    if let Some(why) = me.not_for_keys(&keys) {
                        me.refuse(why);
                        return None;
                    }
                    flow.stage = MakeStage::Main;
                    me.look();
                    me.focus = true;
                    me.say(tr("Next: the key in use."));
                    None
                })
            }
            MakeStage::Main => {
                ui.label(tr("The key in use opens what is sealed day to day. You can make a new one, or use a key you exported from GnuPG."));
                self.network_note(ui, true);
                key_form(self, ui, &mut flow.main, false);
                let keys = PathBuf::from(flow.keys.trim());
                let same = self.opened.as_ref().is_some_and(|o| store::same_disk(&keys, &o.dir));
                if same {
                    ui.label(tr(
                        "That folder is on the same disk as the parcel, and the parcel goes back to the online machine. Keep the key on a disk that stays here.",
                    ));
                    ui.checkbox(&mut flow.disk_ok, tr("This disk stays here: the parcel was copied onto it"));
                }
                self.problem_line(ui);
                let ready = self.may_go_on() && (!same || flow.disk_ok);
                let label = if flow.main.import { tr("Use this key") } else { tr("Make the key") };
                self.back_next(ui, label, ready, |me, _| {
                    let list = flow.list.clone();
                    match me.keep(&flow.main, &keys, &list, None) {
                        Ok((made, path)) => {
                            let fingerprint = grouped(&made.fingerprint);
                            flow.main_made = Some(made);
                            flow.stage = MakeStage::Spare;
                            flow.disk_ok = false;
                            me.look();
                            me.focus = true;
                            me.say(format!("The key in use is kept as {}. Its fingerprint is {fingerprint}. Next: the spare.", path.display()));
                        }
                        Err(why) => me.refuse(why),
                    }
                    None
                })
            }
            MakeStage::Spare => {
                ui.label(tr(
                    "The spare is a second key, saved to another stick. Keep that stick somewhere safe, away from this machine, and never plug it into the online one.",
                ));
                self.network_note(ui, true);
                key_form(self, ui, &mut flow.spare, true);
                let mut folder = std::mem::take(&mut flow.spare_folder);
                self.field(ui, tr("The folder on the spare's stick"), &mut folder, false);
                flow.spare_folder = folder;
                for volume in store::volumes(&self.places.media) {
                    if self.opened.as_ref().is_some_and(|o| o.dir.starts_with(&volume)) {
                        continue;
                    }
                    if ui.button(format!("Use {}", volume.display())).clicked() {
                        flow.spare_folder = volume.display().to_string();
                    }
                }
                let spare = PathBuf::from(flow.spare_folder.trim());
                let near_keys = !flow.spare_folder.trim().is_empty() && store::same_disk(&spare, Path::new(flow.keys.trim()));
                let near_parcel = !flow.spare_folder.trim().is_empty() && self.opened.as_ref().is_some_and(|o| store::same_disk(&spare, &o.dir));
                if near_parcel {
                    ui.label(tr(
                        "That folder is on the same disk as the parcel, which goes back to the online machine. The spare needs a stick of its own.",
                    ));
                } else if near_keys {
                    ui.label(tr("That folder is on the same disk as the key in use. A spare is safe only on a second medium."));
                }
                if near_parcel || near_keys {
                    ui.checkbox(&mut flow.disk_ok, tr("I know, and I'll keep the spare there"));
                }
                self.problem_line(ui);
                let ready = self.may_go_on() && (!(near_parcel || near_keys) || flow.disk_ok);
                let label = if flow.spare.import { tr("Use this key as the spare") } else { tr("Make the spare and save it") };
                self.back_next(ui, label, ready, |me, _| {
                    if flow.spare_folder.trim().is_empty() {
                        me.refuse(tr("Say where the spare goes: a folder on its own stick."));
                        return None;
                    }
                    if !flow.spare.import && flow.spare.pass.0 == flow.main.pass.0 {
                        me.refuse(tr("The spare needs a passphrase of its own, not the one of the key in use."));
                        return None;
                    }
                    let list = flow.list.clone();
                    let other = flow.main_made.as_ref().map(|m| m.fingerprint.clone());
                    match me.keep(&flow.spare, &spare, &list, other.as_deref()) {
                        Ok((made, path)) => {
                            flow.spare_made = Some(made);
                            flow.spare_path = Some(path.clone());
                            flow.stage = MakeStage::ReadBack;
                            flow.main.pass.clear();
                            flow.main.repeat.clear();
                            me.look();
                            me.focus = true;
                            me.say(format!("The spare is saved as {}. Next: read it back.", path.display()));
                        }
                        Err(why) => me.refuse(why),
                    }
                    None
                })
            }
            MakeStage::ReadBack => {
                ui.label(tr(
                    "To be sure the spare can be read back, type its passphrase once more. WebCraft Offline reads the copy from its stick and unlocks all of it.",
                ));
                self.network_note(ui, true);
                let mut again = std::mem::take(&mut flow.again.0);
                let response = self.field(ui, tr("The spare's passphrase"), &mut again, true);
                flow.again.0 = again;
                let enter = response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                self.problem_line(ui);
                let ready = self.may_go_on();
                let read = self.back_next(ui, tr("Read the spare back"), ready, |me, _| {
                    me.read_back(flow);
                    None
                });
                if enter && ready && flow.stage == MakeStage::ReadBack {
                    self.read_back(flow);
                }
                read
            }
            MakeStage::Send => {
                ui.label(tr(
                    "These are the fingerprints of the two keys. When you take the parcel back, the online machine shows them again: read them against this screen, four characters at a time, before the keys are put in place.",
                ));
                if let Some(main) = &flow.main_made {
                    ui.label(format!("The key in use: {}", grouped(&main.fingerprint)));
                }
                if let Some(spare) = &flow.spare_made {
                    ui.label(format!("The spare: {}", grouped(&spare.fingerprint)));
                }
                ui.label(tr("Write them down, or keep this window open, until they've been compared."));
                ui.label(tr("Unplug the spare's stick now, and put it away somewhere safe."));
                self.problem_line(ui);
                self.back_next(ui, tr("Put the public keys in the parcel"), true, |me, _| {
                    let (Some(main), Some(spare)) = (&flow.main_made, &flow.spare_made) else {
                        me.refuse(tr("Both keys are needed first."));
                        return None;
                    };
                    let Some(opened) = &me.opened else { return Some(Screen::Open) };
                    let Some(need) = opened.manifest.needs.get(flow.index).cloned() else { return Some(Screen::Needs) };
                    match make_keys(&opened.dir, &need, &[main, spare]) {
                        Ok(()) => {
                            let said = format!(
                                "out/{}.pub.asc holds the public parts of both keys: the key in use, {}, and the spare, {}. Nothing secret is in the parcel.",
                                flow.list,
                                grouped(&main.fingerprint),
                                grouped(&spare.fingerprint)
                            );
                            if let Some(slot) = me.finished.get_mut(flow.index) {
                                *slot = Some(said.clone());
                            }
                            me.say(said);
                            me.focus = true;
                            Some(Screen::Needs)
                        }
                        Err(OfflineError(why)) => {
                            me.refuse(why);
                            None
                        }
                    }
                })
            }
        }
    }

    fn read_back(&mut self, flow: &mut MakeFlow) {
        if !self.may_go_on() {
            return;
        }
        let Some(path) = flow.spare_path.clone() else { return };
        let read = store::read(&path).and_then(|text| read_secret(&text, &flow.again.0).map_err(|OfflineError(why)| why));
        flow.again.clear();
        match read {
            Ok(secret) if flow.spare_made.as_ref().is_some_and(|m| m.fingerprint == secret.fingerprint) => {
                flow.stage = MakeStage::Send;
                flow.spare.pass.clear();
                flow.spare.repeat.clear();
                self.focus = true;
                self.say(tr("The spare reads back whole, and its passphrase unlocks it. Next: the fingerprints."));
            }
            Ok(_) => self.refuse(tr("The file on the spare's stick holds another key. Make the spare again.")),
            Err(why) => self.refuse(format!("The spare can't be read back: {why} Check the passphrase you wrote down, or make the spare again.")),
        }
    }

    /// Why `folder` can't hold a secret key: it is the parcel or inside it, or isn't a path.
    fn not_for_keys(&self, folder: &Path) -> Option<String> {
        if folder.as_os_str().is_empty() {
            return Some(tr("Say which folder: one on this machine.").to_owned());
        }
        if !folder.is_absolute() {
            return Some(tr("Give the whole folder, starting with /.").to_owned());
        }
        let parcel = self.opened.as_ref().map(|o| o.dir.clone())?;
        if store::inside(folder, &parcel) {
            return Some(
                tr("A secret key is never kept in the parcel, which goes back to the online machine. Choose a folder outside it.").to_owned(),
            );
        }
        None
    }

    /// Makes or reads the key `form` asks for, and keeps its secret part in `folder`. `other` is the fingerprint of a key already kept for this
    /// list, which this one must not be.
    fn keep(&mut self, form: &KeyForm, folder: &Path, list: &str, other: Option<&str>) -> Result<(Made, PathBuf), String> {
        if let Some(why) = self.not_for_keys(folder) {
            return Err(why);
        }
        let made = if form.import {
            if form.file.trim().is_empty() {
                return Err(tr("Say where the exported key is: the file gpg --export-secret-keys --armor wrote.").to_owned());
            }
            let text = store::read(Path::new(form.file.trim()))?;
            import_key(&text, &form.pass.0).map_err(|OfflineError(why)| why)?
        } else {
            if form.pass.0 != form.repeat.0 {
                return Err(tr("The two passphrases aren't the same. Type it again, twice.").to_owned());
            }
            make_key(&form.name, &form.pass.0).map_err(|OfflineError(why)| why)?
        };
        if other.is_some_and(|o| o == made.fingerprint) {
            return Err(tr("That is the key in use. The spare must be another key.").to_owned());
        }
        let path = store::save(folder, list, &made)?;
        Ok((made, path))
    }

    // ---- checkKeys -----------------------------------------------------------------------------------------------------------------

    fn check_screen(&mut self, ui: &mut Ui, flow: &mut CheckFlow) -> Option<Screen> {
        let n = flow.fingerprints.len();
        match flow.stage {
            CheckStage::Intro => {
                Self::heading(ui, &format!("Check the keys of {}", flow.list));
                ui.label(format!(
                    "This checks that each of the {n} keys of {} still opens what is sealed to it. The server sealed a test to each key alone; each key opens its own, and the answer is one line for each key: opened, with the test's value, or not opened. Nothing else of what is opened goes back.",
                    flow.list
                ));
                for fingerprint in &flow.fingerprints {
                    ui.label(grouped(fingerprint));
                }
                ui.label(tr("WebCraft Offline looks for each key in this folder on this machine. A key kept elsewhere, like the spare on its own stick, you'll point to."));
                let mut keys = std::mem::take(&mut flow.keys);
                self.field(ui, tr("The folder the keys are kept in"), &mut keys, false);
                flow.keys = keys;
                self.problem_line(ui);
                self.back_next(ui, tr("Continue"), true, |me, _| {
                    flow.stage = CheckStage::Key;
                    flow.at = 0;
                    me.prefill(flow);
                    me.look();
                    me.focus = true;
                    me.say(format!("Key 1 of {n}."));
                    None
                })
            }
            CheckStage::Key => {
                let at = flow.at;
                let Some(fingerprint) = flow.fingerprints.get(at).cloned() else {
                    flow.stage = CheckStage::Run;
                    return None;
                };
                Self::heading(ui, &format!("Check the keys of {}: key {} of {n}", flow.list, at + 1));
                ui.label(format!("This key's fingerprint is {}. Its passphrase unlocks it here, on this machine only.", grouped(&fingerprint)));
                self.network_note(ui, true);
                let keys = PathBuf::from(flow.keys.trim());
                if let Some(entry) = flow.entries.get_mut(at) {
                    if store::find(&keys, &fingerprint).is_some_and(|p| p.display().to_string() == entry.file) {
                        ui.label(format!("Found in {}.", keys.display()));
                    } else {
                        ui.label(format!("It isn't in {}. If it's the spare, plug in its stick and say where its file is.", keys.display()));
                    }
                    let mut file = std::mem::take(&mut entry.file);
                    self.field(ui, tr("The key's file"), &mut file, false);
                    entry.file = file;
                    let mut pass = std::mem::take(&mut entry.pass.0);
                    let response = self.field(ui, tr("Its passphrase"), &mut pass, true);
                    entry.pass.0 = pass;
                    let enter = response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    self.problem_line(ui);
                    let ready = self.may_go_on();
                    let mut unlock = enter && ready;
                    let mut skip = false;
                    let mut back = false;
                    ui.horizontal(|ui| {
                        back = ui.button(tr("Back")).clicked();
                        skip = ui.button(tr("This key isn't here")).clicked();
                        unlock |= ui.add_enabled(ready, egui::Button::new(tr("Unlock"))).clicked();
                    });
                    if back {
                        flow.stage = if at == 0 { CheckStage::Intro } else { CheckStage::Key };
                        flow.at = at.saturating_sub(1);
                        self.focus = true;
                        self.problem = None;
                    } else if skip {
                        entry.skipped = true;
                        entry.held = None;
                        entry.pass.clear();
                        self.next_key(flow, format!("Key {} will be answered not opened.", at + 1));
                    } else if unlock {
                        let read = store::read(Path::new(entry.file.trim()))
                            .and_then(|text| read_secret(&text, &entry.pass.0).map_err(|OfflineError(why)| why));
                        match read {
                            Ok(secret) if secret.fingerprint.eq_ignore_ascii_case(&fingerprint) => {
                                entry.held = Some(secret);
                                entry.skipped = false;
                                self.next_key(flow, format!("Key {} is unlocked.", at + 1));
                            }
                            Ok(_) => {
                                entry.pass.clear();
                                self.refuse(tr("That file holds another key, not this one."));
                            }
                            Err(why) => {
                                entry.pass.clear();
                                self.refuse(why);
                            }
                        }
                    }
                }
                None
            }
            CheckStage::Run => {
                Self::heading(ui, &format!("Check the keys of {}: open the tests", flow.list));
                ui.label(tr(
                    "Each key that was unlocked now opens its own test, and the answer is written into out/ for the online machine to read.",
                ));
                self.network_note(ui, true);
                for (fingerprint, entry) in flow.fingerprints.iter().zip(&flow.entries) {
                    let state = if entry.held.is_some() { tr("unlocked") } else { tr("not here: answered not opened") };
                    ui.label(format!("{}: {state}", grouped(fingerprint)));
                }
                self.problem_line(ui);
                let ready = self.may_go_on();
                self.back_next(ui, tr("Open the tests"), ready, |me, _| {
                    let Some(opened) = &me.opened else { return Some(Screen::Open) };
                    let Some(need) = opened.manifest.needs.get(flow.index).cloned() else { return Some(Screen::Needs) };
                    let held: Vec<(&Secret, &str)> = flow.entries.iter().filter_map(|e| e.held.as_ref().map(|s| (s, e.pass.0.as_str()))).collect();
                    let answer = check_keys(&opened.dir, &need, &held);
                    match answer {
                        Ok(said) => {
                            let opened_count = said.iter().filter(|(_, ok)| *ok).count();
                            let words: Vec<String> = flow
                                .fingerprints
                                .iter()
                                .map(|fp| {
                                    let ok = said.iter().any(|(f, ok)| f.eq_ignore_ascii_case(fp) && *ok);
                                    format!("{}: {}", grouped(fp), if ok { tr("opened") } else { tr("not opened") })
                                })
                                .collect();
                            let summary = format!(
                                "{opened_count} of {n} keys opened their test. out/{}.check.txt holds the answer. {}",
                                flow.list,
                                words.join("; ")
                            );
                            if let Some(slot) = me.finished.get_mut(flow.index) {
                                *slot = Some(summary.clone());
                            }
                            me.say(summary);
                            me.focus = true;
                            Some(Screen::Needs)
                        }
                        Err(OfflineError(why)) => {
                            me.refuse(why);
                            None
                        }
                    }
                })
            }
        }
    }

    // ---- openTips ------------------------------------------------------------------------------------------------------------------

    fn tips_screen(&mut self, ui: &mut Ui, flow: &mut TipsFlow) -> Option<Screen> {
        let n = flow.count;
        match flow.stage {
            TipsStage::Intro => {
                Self::heading(ui, &format!("Read the tips of {}", flow.list));
                ui.label(format!(
                    "This parcel carries {n} tips sealed to the keys of {}. Here a key of {} opens them, and they are shown one at a time. Only this machine ever sees what they say.",
                    flow.list, flow.list
                ));
                ui.label(tr(
                    "Anyone with the public keys can seal a message, so a tip says who wrote it only if its words do: one could even have been put on the stick on the way.",
                ));
                ui.label(tr(
                    "You can save any tip as a plain file on this machine, or on a stick of your own; never in the parcel, which goes back to the online machine. Nothing a tip says goes back. At the end you choose whether to send back which tips you marked read: only their numbers, nothing else.",
                ));
                ui.label(tr(
                    "A screen can be watched, or filmed. Read where no one, and no camera, can see it. Text you copy goes to the clipboard, which some programs keep.",
                ));
                let mut keys = std::mem::take(&mut flow.keys);
                self.field(ui, tr("The folder the keys are kept in"), &mut keys, false);
                flow.keys = keys;
                self.problem_line(ui);
                self.back_next(ui, tr("Continue"), true, |me, _| {
                    if flow.file.is_empty()
                        && let Some(first) = store::for_list(Path::new(flow.keys.trim()), &flow.list).into_iter().next()
                    {
                        flow.file = first.display().to_string();
                    }
                    flow.stage = TipsStage::Key;
                    me.look();
                    me.focus = true;
                    me.say(tr("Next: unlock a key."));
                    None
                })
            }
            TipsStage::Key => {
                Self::heading(ui, &format!("Read the tips of {}: unlock a key", flow.list));
                ui.label(tr(
                    "Either key of the list opens every tip: the key in use, or the spare. Its passphrase unlocks it here, on this machine only.",
                ));
                self.network_note(ui, true);
                for path in store::for_list(Path::new(flow.keys.trim()), &flow.list) {
                    if ui.button(format!("Use {}", path.display())).clicked() {
                        flow.file = path.display().to_string();
                    }
                }
                let mut file = std::mem::take(&mut flow.file);
                self.field(ui, tr("The key's file"), &mut file, false);
                flow.file = file;
                let mut pass = std::mem::take(&mut flow.pass.0);
                let response = self.field(ui, tr("Its passphrase"), &mut pass, true);
                flow.pass.0 = pass;
                let enter = response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                self.problem_line(ui);
                let ready = self.may_go_on();
                let next = self.back_next(ui, tr("Unlock and open the tips"), ready, |me, _| {
                    me.unlock_tips(flow);
                    None
                });
                if enter && ready && flow.stage == TipsStage::Key {
                    self.unlock_tips(flow);
                }
                next
            }
            TipsStage::Read => {
                let at = flow.at.min(flow.tips.len().saturating_sub(1));
                Self::heading(ui, &format!("Tip {} of {}", at + 1, flow.tips.len()));
                self.network_note(ui, true);
                let Some(tip) = flow.tips.get(at) else {
                    flow.stage = TipsStage::Finish;
                    return None;
                };
                match &tip.text {
                    Ok(text) => {
                        ui.label(tr("What it says:"));
                        // A label, not a text field: selectable and read by a screen reader, with no undo history to keep a copy.
                        egui::Frame::group(ui.style()).show(ui, |ui| {
                            ui.set_max_width(720.0);
                            ui.add(egui::Label::new(text.as_str()).selectable(true).wrap());
                        });
                        if let Some(read) = flow.read.get_mut(at) {
                            let response = ui.checkbox(read, tr("I've read this one"));
                            if std::mem::take(&mut self.focus) {
                                response.request_focus();
                            }
                        }
                        ui.add_space(6.0);
                        ui.label(tr("To keep it, save it as a plain file: on this machine, or on a stick of your own. Never in the parcel."));
                        let mut folder = std::mem::take(&mut flow.folder);
                        let named = ui.label(tr("The folder to save it in"));
                        if ui.add(TextEdit::singleline(&mut folder).desired_width(520.0)).labelled_by(named.id).changed() {
                            // A tick given for one folder isn't one for another.
                            flow.disk_ok = false;
                        }
                        flow.folder = folder;
                        let target = PathBuf::from(flow.folder.trim());
                        let near_parcel = !flow.folder.trim().is_empty() && self.opened.as_ref().is_some_and(|o| store::same_disk(&target, &o.dir));
                        if near_parcel {
                            ui.label(tr(
                                "That folder is on the same disk as the parcel, and the parcel goes back to the online machine. Save it on a disk that stays here.",
                            ));
                            ui.checkbox(&mut flow.disk_ok, tr("This disk stays here: the parcel was copied onto it"));
                        }
                        let ready = self.may_go_on() && (!near_parcel || flow.disk_ok);
                        if ui.add_enabled(ready, egui::Button::new(tr("Save this tip as a file"))).clicked() {
                            let parcel = self.opened.as_ref().map(|o| o.dir.clone()).unwrap_or_default();
                            match save_tip(&target, &parcel, &flow.list, tip) {
                                Ok(path) => self.say(format!("Saved as {}. Nothing of it is in the parcel.", path.display())),
                                Err(OfflineError(why)) => self.refuse(why),
                            }
                        }
                    }
                    Err(OfflineError(why)) => {
                        ui.label(RichText::new(format!("This tip couldn't be opened. {why}")).strong());
                    }
                }
                self.problem_line(ui);
                ui.add_space(8.0);
                let (mut previous, mut next, mut done) = (false, false, false);
                ui.horizontal(|ui| {
                    previous = ui.add_enabled(at > 0, egui::Button::new(tr("Previous tip"))).clicked();
                    next = ui.add_enabled(at + 1 < flow.tips.len(), egui::Button::new(tr("Next tip"))).clicked();
                    done = ui.button(tr("I've finished reading")).clicked();
                });
                if previous || next {
                    flow.at = if previous { at.saturating_sub(1) } else { at + 1 };
                    self.focus = true;
                    self.say(format!("Tip {} of {}.", flow.at + 1, flow.tips.len()));
                } else if done {
                    flow.stage = TipsStage::Finish;
                    self.focus = true;
                    self.say(tr("Next: what goes back."));
                }
                None
            }
            TipsStage::Finish => {
                Self::heading(ui, &format!("Read the tips of {}: what goes back", flow.list));
                let marked: Vec<String> = flow.tips.iter().zip(&flow.read).filter(|(_, r)| **r).map(|(t, _)| t.id.clone()).collect();
                ui.label(format!(
                    "You marked {} of {} tips read. Nothing any tip said goes back. You can send back which ones you marked, so the online machine knows, or say nothing.",
                    marked.len(),
                    flow.tips.len()
                ));
                ui.checkbox(&mut flow.send, tr("Send back the numbers of the tips I marked read"));
                ui.label(if flow.send {
                    tr("out/ will list those tips' numbers, and nothing else.")
                } else {
                    tr("out/ will say only that the tips were opened.")
                });
                self.problem_line(ui);
                self.back_next(ui, tr("Finish, and forget the tips"), true, |me, _| {
                    let Some(opened) = &me.opened else { return Some(Screen::Open) };
                    let Some(need) = opened.manifest.needs.get(flow.index).cloned() else { return Some(Screen::Needs) };
                    let sent: &[String] = if flow.send { &marked } else { &[] };
                    match send_read(&opened.dir, &need, sent) {
                        Ok(()) => {
                            let said = if flow.send {
                                format!(
                                    "out/{}.read.txt lists which tips you marked read ({}). Nothing they said is in the parcel.",
                                    flow.list,
                                    sent.len()
                                )
                            } else {
                                format!("out/{}.read.txt says only that the tips were opened. Nothing they said is in the parcel.", flow.list)
                            };
                            if let Some(slot) = me.finished.get_mut(flow.index) {
                                *slot = Some(said.clone());
                            }
                            // Wiped from memory as the flow ends.
                            flow.tips.clear();
                            me.say(said);
                            me.focus = true;
                            Some(Screen::Needs)
                        }
                        Err(OfflineError(why)) => {
                            me.refuse(why);
                            None
                        }
                    }
                })
            }
        }
    }

    /// Unlocks the key the flow names and opens every tip with it, once; the passphrase is wiped either way.
    fn unlock_tips(&mut self, flow: &mut TipsFlow) {
        if !self.may_go_on() {
            return;
        }
        // Taken out of the field at once: wiped when this returns, whichever way.
        let pass = std::mem::take(&mut flow.pass);
        let Some(opened) = &self.opened else { return };
        let Some(need) = opened.manifest.needs.get(flow.index).cloned() else { return };
        let read = store::read(Path::new(flow.file.trim())).and_then(|text| read_secret(&text, &pass.0).map_err(|OfflineError(why)| why));
        let secret = match read {
            Ok(secret) => secret,
            Err(why) => return self.refuse(why),
        };
        let tips = open_tips(&opened.dir, &need, &[(&secret, pass.0.as_str())]);
        drop(pass);
        match tips {
            Ok(tips) => {
                let opened_count = tips.iter().filter(|t| t.text.is_ok()).count();
                if opened_count == 0 {
                    return self.refuse(tr("This key opened none of the tips: they were sealed to other keys. Try the list's other key."));
                }
                flow.read = vec![false; tips.len()];
                flow.tips = tips;
                flow.at = 0;
                flow.stage = TipsStage::Read;
                self.look();
                self.focus = true;
                self.say(format!("Opened {opened_count} of {} tips. Tip 1 of {}.", flow.tips.len(), flow.tips.len()));
            }
            Err(OfflineError(why)) => self.refuse(why),
        }
    }

    /// Fills each key's file with where it was found, when it was.
    fn prefill(&self, flow: &mut CheckFlow) {
        let keys = PathBuf::from(flow.keys.trim());
        for (fingerprint, entry) in flow.fingerprints.iter().zip(flow.entries.iter_mut()) {
            if entry.file.is_empty()
                && let Some(path) = store::find(&keys, fingerprint)
            {
                entry.file = path.display().to_string();
            }
        }
    }

    fn next_key(&mut self, flow: &mut CheckFlow, said: String) {
        flow.at += 1;
        if flow.at >= flow.fingerprints.len() {
            flow.stage = CheckStage::Run;
        }
        self.look();
        self.focus = true;
        self.say(said);
    }

    /// The Back button and the screen's next step, in that order: Back goes to the list (or the step before, as the flow says).
    fn back_next(&mut self, ui: &mut Ui, label: &str, enabled: bool, next: impl FnOnce(&mut Self, &mut Ui) -> Option<Screen>) -> Option<Screen> {
        ui.add_space(8.0);
        let mut back = false;
        let mut go = false;
        ui.horizontal(|ui| {
            back = ui.button(tr("Back to the list")).clicked();
            let response = ui.add_enabled(enabled, egui::Button::new(label));
            go = response.clicked();
        });
        if back {
            self.focus = true;
            self.problem = None;
            self.say(tr("Back to the list. Nothing of that step was sent."));
            return Some(Screen::Needs);
        }
        if go { next(self, ui) } else { None }
    }
}

/// The fields of a key: made here (a name and its passphrase twice), or brought in from GnuPG (its file and passphrase).
fn key_form(me: &mut Sidecar, ui: &mut Ui, form: &mut KeyForm, spare: bool) {
    ui.horizontal(|ui| {
        ui.radio_value(&mut form.import, false, if spare { tr("Make a new spare") } else { tr("Make a new key") });
        ui.radio_value(&mut form.import, true, tr("Use a key exported from GnuPG"));
    });
    if form.import {
        let mut file = std::mem::take(&mut form.file);
        me.field(ui, tr("The exported key's file"), &mut file, false);
        form.file = file;
        ui.label(tr("It must be protected by a passphrase, all of it. WebCraft Offline keeps a copy and leaves the file as it is."));
        let mut pass = std::mem::take(&mut form.pass.0);
        me.field(ui, tr("Its passphrase"), &mut pass, true);
        form.pass.0 = pass;
    } else {
        let mut name = std::mem::take(&mut form.name);
        me.field(ui, tr("A name for the key (no address is needed)"), &mut name, false);
        form.name = name;
        let mut pass = std::mem::take(&mut form.pass.0);
        me.field(ui, tr("A passphrase (at least 12 characters)"), &mut pass, true);
        form.pass.0 = pass;
        let mut repeat = std::mem::take(&mut form.repeat.0);
        me.field(ui, tr("The passphrase again"), &mut repeat, true);
        form.repeat.0 = repeat;
        ui.label(tr("Write the passphrase down now, on paper, before you go on."));
    }
}

/// What a need asks, in a sentence.
fn describe(need: &Need) -> String {
    match need {
        Need::MakeKeys { list } => format!("Make the keys for {list}: a key in use and a spare, each with its own passphrase."),
        Need::CheckKeys { list, keys } => format!("Check that the {} keys of {list} still open what is sealed to them.", keys.len()),
        Need::OpenTips { list, tips } => format!("Read the {} sealed tips of {list}, one at a time, with a key of {list}.", tips.len()),
    }
}

/// A need, in a few words, for its button.
fn short(need: &Need) -> String {
    match need {
        Need::MakeKeys { list } => format!("make the keys for {list}"),
        Need::CheckKeys { list, .. } => format!("check the keys of {list}"),
        Need::OpenTips { list, .. } => format!("read the tips of {list}"),
    }
}

/// Strong text on a plain ground, and outlines that stand out, when asked for.
fn set_contrast(ctx: &egui::Context, on: bool) {
    let dark = ctx.theme() == egui::Theme::Dark;
    let mut visuals = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    if on {
        let (text, ground) = if dark { (egui::Color32::WHITE, egui::Color32::BLACK) } else { (egui::Color32::BLACK, egui::Color32::WHITE) };
        visuals.override_text_color = Some(text);
        visuals.panel_fill = ground;
        visuals.window_fill = ground;
        visuals.extreme_bg_color = ground;
        for widget in [&mut visuals.widgets.inactive, &mut visuals.widgets.hovered, &mut visuals.widgets.active, &mut visuals.widgets.open] {
            widget.bg_stroke = egui::Stroke::new(2.0, text);
            widget.fg_stroke = egui::Stroke::new(2.0, text);
        }
        visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.5, text);
        visuals.selection.stroke = egui::Stroke::new(2.0, text);
    }
    ctx.set_visuals(visuals);
}
