//! A fake `Files` that records what it was asked and answers from a script, and a kittest
//! harness around `App::ui` with the accessibility check on.

#![allow(dead_code)]

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use egui::accesskit::Role;
use egui::os::OperatingSystem;
use egui_kittest::kittest::Queryable;
use egui_kittest::{Harness, kittest::NodeT};
use webcraft_model::Site;

pub mod backend_area;
pub mod chairs;
pub mod slice;
use webcraft_ui::{Answer, App, Ask, Files, NotesFolder, Region, SiteFiles};

/// What the fake was asked, and what it was told to answer.
#[derive(Default)]
pub struct Log {
    next: u64,
    /// The kind of each question asked, in order: `open`, `open_folder`, `save_as`, `export_folder`,
    /// `confirm_discard`.
    pub asks: Vec<String>,
    /// The name or file name each question carried.
    pub details: Vec<String>,
    /// Answers to give to the next questions of a kind, one each.
    pub script: HashMap<&'static str, VecDeque<Answer>>,
    ready: Vec<(Ask, Answer)>,
    /// Files that can be read.
    pub files: HashMap<PathBuf, String>,
    /// What `read_site_folder` gives for a folder: the files, or the error sentence.
    pub folders: HashMap<PathBuf, Result<SiteFiles, String>>,
    /// Files written, in order.
    pub written: Vec<(PathBuf, String)>,
    /// Folders the site was exported into.
    pub exports: Vec<PathBuf>,
    /// The format each of those exports was asked for, in order.
    pub targets: Vec<webcraft_ui::Target>,
    /// Every file of each of those exports, its text all in one, in order.
    pub exported: Vec<String>,
    pub styles: Vec<webcraft_ui::Styles>,
    /// The folders a plan into a project was made for, and the plans' sizes (files to write), in order.
    pub plans: Vec<PathBuf>,
    /// The number of files each `write_into` wrote.
    pub into_writes: Vec<usize>,
    /// The folder and options of each review draft written, in order.
    pub reviews: Vec<(PathBuf, webcraft_export::ReviewOptions)>,
    /// What `read_notes_folder` gives for a folder.
    pub notes_folders: HashMap<PathBuf, Result<NotesFolder, String>>,
    /// The pictures saved, in order: the folder, the name each got and the number of bytes.
    pub images: Vec<(PathBuf, String, usize)>,
    /// Names (`images/x.png`) that already exist in the site's folder, so a new one has to be numbered.
    pub taken: std::collections::HashSet<String>,
    /// The picture the next `read_image` gives: its extension and bytes; with none, a read fails.
    pub picture: Option<(String, Vec<u8>)>,
    /// The bytes of the OPML outline the person chooses (#203f).
    pub outline: Option<Vec<u8>>,
    /// The guides written: the site file each was written beside, and its text. `guide_taken` is a SITE-GUIDE.md that is
    /// someone else's, so the write is refused.
    pub guides: Vec<(PathBuf, String)>,
    pub guide_taken: bool,
    /// Make `write_image` fail with this.
    pub image_fails: Option<String>,
    /// The media files copied, in order: the file chosen and the name it got (#196c2). `media_fails` makes a copy fail with this.
    pub media: Vec<(PathBuf, String)>,
    pub media_fails: Option<String>,
    /// Messages told.
    pub told: Vec<String>,
    /// The keychain publishing uses (clones share their entries), and the kind of each publishing request, in order.
    pub keychain: webcraft_publish::Memory,
    pub published: Vec<&'static str>,
    /// The web addresses the window asked to open in the browser.
    pub opened: Vec<String>,
    /// Where a Cloudflare host's requests go: a stand-in on this machine. With none, a request for Cloudflare is refused
    /// by the fake, so no test can reach the real one.
    pub endpoints: Option<webcraft_publish::cloudflare::Endpoints>,
    publish_ready: Vec<(Ask, webcraft_publish::Reply)>,
    /// While true, a publishing request waits (as if the host or the keychain were slow) until `release_publish`.
    pub hold_publish: bool,
    held: Vec<(Ask, webcraft_publish::Request)>,
    /// Ask about unsaved changes in the editor's own window, as the web build does, and take the choice through
    /// `answer_discard` instead of from the script.
    pub in_window: bool,
    /// The files in the site's folder, by relative path (`images/hero.png`, `style.css`), for the Files area: what it lists,
    /// reads and, when a Get writes one, what it wrote: the path, the number of bytes and whether it replaced one.
    pub site_folder: HashMap<String, Vec<u8>>,
    pub site_writes: Vec<(String, usize, bool)>,
    /// Make `write` fail with this.
    pub write_fails: Option<String>,
    /// Declarations with no utility class, added to the report of every plan (the table has a
    /// utility for all the model can hold, so a test says one).
    pub unmapped: Vec<webcraft_export::tailwind::Unmapped>,
}

impl Log {
    /// Lets every held publishing request run now (against the fake's keychain, with no Cloudflare), and answers it.
    pub fn release_publish(&mut self) {
        for (ask, request) in std::mem::take(&mut self.held) {
            let reply = webcraft_publish::perform(request, &self.keychain.clone(), None);
            self.publish_ready.push((ask, reply));
        }
    }

    pub fn answer(&mut self, kind: &'static str, answer: Answer) {
        self.script.entry(kind).or_default().push_back(answer);
    }
}

pub struct Fake(pub Rc<RefCell<Log>>);

impl Fake {
    fn ask(&mut self, kind: &'static str, detail: &str) -> Ask {
        let mut log = self.0.borrow_mut();
        log.next += 1;
        let ask = Ask(log.next);
        log.asks.push(kind.to_owned());
        log.details.push(detail.to_owned());
        if let Some(answer) = log.script.get_mut(kind).and_then(VecDeque::pop_front) {
            log.ready.push((ask, answer));
        }
        ask
    }
}

impl Files for Fake {
    fn open(&mut self) -> Ask {
        self.ask("open", "")
    }
    fn save_as(&mut self, suggested: &str) -> Ask {
        self.ask("save_as", suggested)
    }
    fn open_site_folder(&mut self) -> Ask {
        self.ask("open_folder", "")
    }
    fn export_folder(&mut self) -> Ask {
        self.ask("export_folder", "")
    }
    fn confirm_discard(&mut self, name: &str) -> Ask {
        self.ask("confirm_discard", name)
    }
    fn discard_in_window(&self) -> bool {
        self.0.borrow().in_window
    }
    fn answer_discard(&mut self, ask: Ask, choice: webcraft_ui::Choice) {
        self.0.borrow_mut().ready.push((ask, Answer::Choice(choice)));
    }
    fn read(&mut self, path: &Path) -> Result<String, String> {
        self.0.borrow().files.get(path).cloned().ok_or_else(|| "no such file".to_owned())
    }
    fn read_site_folder(&mut self, dir: &Path) -> Result<SiteFiles, String> {
        self.0.borrow().folders.get(dir).cloned().unwrap_or_else(|| Err("no such folder".to_owned()))
    }
    fn write(&mut self, path: &Path, text: &str) -> Result<(), String> {
        let mut log = self.0.borrow_mut();
        if let Some(why) = log.write_fails.clone() {
            return Err(why);
        }
        log.written.push((path.to_owned(), text.to_owned()));
        Ok(())
    }
    fn write_site(
        &mut self,
        dir: &Path,
        site: &Site,
        target: webcraft_ui::Target,
        styles: webcraft_ui::Styles,
    ) -> Result<(usize, webcraft_export::targets::Report), String> {
        self.0.borrow_mut().exports.push(dir.to_owned());
        self.0.borrow_mut().targets.push(target);
        self.0.borrow_mut().styles.push(styles);
        let (files, mut report) = webcraft_export::targets::export_report(site, target, styles).map_err(|e| e.to_string())?;
        self.0.borrow_mut().exported.push(files.iter().map(|f| f.contents.as_str()).collect());
        report.unmapped.extend(self.0.borrow().unmapped.clone());
        Ok((files.len(), report))
    }
    fn write_review(&mut self, dir: &Path, site: &Site, options: &webcraft_export::ReviewOptions) -> Result<usize, String> {
        self.0.borrow_mut().reviews.push((dir.to_owned(), options.clone()));
        webcraft_export::review(site, options).map(|files| files.len()).map_err(|e| e.to_string())
    }
    fn plan_into(
        &mut self,
        dir: &Path,
        site: &Site,
        target: webcraft_ui::Target,
        styles: webcraft_ui::Styles,
    ) -> Result<(webcraft_export::into::Plan, webcraft_export::targets::Report), String> {
        self.0.borrow_mut().plans.push(dir.to_owned());
        let (plan, mut report) = webcraft_export::into::plan_site(site, dir, target, styles).map_err(|e| e.to_string())?;
        report.unmapped.extend(self.0.borrow().unmapped.clone());
        Ok((plan, report))
    }
    fn write_into(&mut self, plan: &webcraft_export::into::Plan) -> Result<usize, String> {
        let written = webcraft_export::into::apply(plan).map(|w| w.files.len()).map_err(|e| e.to_string())?;
        self.0.borrow_mut().into_writes.push(written);
        Ok(written)
    }
    fn open_notes(&mut self, folder: bool) -> Option<Ask> {
        Some(self.ask(if folder { "open_notes_folder" } else { "open_notes" }, ""))
    }
    fn read_notes_folder(&mut self, dir: &Path) -> Result<NotesFolder, String> {
        self.0.borrow().notes_folders.get(dir).cloned().unwrap_or_else(|| Err("no such folder".to_owned()))
    }
    fn write_image(&mut self, dir: &Path, stem: &str, extension: &str, bytes: &[u8]) -> Result<String, String> {
        let mut log = self.0.borrow_mut();
        if let Some(why) = log.image_fails.clone() {
            return Err(why);
        }
        let name = (1..)
            .map(|n| if n == 1 { format!("images/{stem}.{extension}") } else { format!("images/{stem}-{n}.{extension}") })
            .find(|name| !log.taken.contains(name))
            .unwrap_or_default();
        log.taken.insert(name.clone());
        log.images.push((dir.to_owned(), name.clone(), bytes.len()));
        Ok(name)
    }
    fn site_images(&mut self, _dir: &Path) -> Result<Vec<(String, webcraft_ui::FileInfo)>, String> {
        let log = self.0.borrow();
        let mut found: Vec<_> = log
            .site_folder
            .iter()
            .filter(|(path, _)| path.starts_with("images/"))
            .map(|(path, bytes)| (path.clone(), webcraft_ui::FileInfo { size: bytes.len() as u64, modified: Some(1_700_000_000) }))
            .collect();
        found.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(found)
    }
    fn site_file_info(&mut self, _dir: &Path, rel: &str) -> Result<Option<webcraft_ui::FileInfo>, String> {
        Ok(self.0.borrow().site_folder.get(rel).map(|b| webcraft_ui::FileInfo { size: b.len() as u64, modified: Some(1_700_000_000) }))
    }
    fn site_file_read(&mut self, _dir: &Path, rel: &str) -> Result<Vec<u8>, String> {
        self.0.borrow().site_folder.get(rel).cloned().ok_or_else(|| "no such file".to_owned())
    }
    fn site_asset_read(&mut self, _dir: &Path, rel: &str) -> Result<Vec<u8>, webcraft_export::FileFault> {
        self.0.borrow().site_folder.get(rel).cloned().ok_or(webcraft_export::FileFault::Missing)
    }
    fn site_file_write(&mut self, _dir: &Path, rel: &str, bytes: &[u8], replace: bool) -> Result<(), String> {
        let mut log = self.0.borrow_mut();
        if log.site_folder.contains_key(rel) && !replace {
            return Err("a file of that name is there".to_owned());
        }
        log.site_writes.push((rel.to_owned(), bytes.len(), replace));
        log.site_folder.insert(rel.to_owned(), bytes.to_vec());
        Ok(())
    }
    fn host_folder(&mut self) -> Option<Ask> {
        Some(self.ask("host_folder", ""))
    }
    fn choose_media(&mut self, pick: webcraft_ui::MediaPick) -> Option<Ask> {
        Some(self.ask("choose_media", &format!("{pick:?}")))
    }
    fn copy_media(&mut self, _dir: &Path, from: &Path, stem: &str, pick: webcraft_ui::MediaPick) -> Result<String, String> {
        let mut log = self.0.borrow_mut();
        if let Some(why) = log.media_fails.clone() {
            return Err(why);
        }
        let extension = match pick {
            webcraft_ui::MediaPick::Audio => "ogg",
            webcraft_ui::MediaPick::Video => "webm",
            webcraft_ui::MediaPick::Poster => "jpg",
            webcraft_ui::MediaPick::Track => "vtt",
        };
        let name = (1..)
            .map(|n| if n == 1 { format!("media/{stem}.{extension}") } else { format!("media/{stem}-{n}.{extension}") })
            .find(|name| !log.taken.contains(name))
            .unwrap_or_default();
        log.taken.insert(name.clone());
        log.media.push((from.to_owned(), name.clone()));
        Ok(name)
    }
    fn choose_image(&mut self) -> Option<Ask> {
        Some(self.ask("choose_image", ""))
    }
    fn choose_outline(&mut self) -> Option<Ask> {
        Some(self.ask("choose_outline", ""))
    }
    fn choose_translation(&mut self) -> Option<Ask> {
        Some(self.ask("choose_translation", ""))
    }
    fn read_outline(&mut self, _path: &Path) -> Result<Vec<u8>, String> {
        self.0.borrow().outline.clone().ok_or_else(|| "no such outline".to_owned())
    }
    fn save_outline(&mut self, suggested: &str) -> Option<Ask> {
        Some(self.ask("save_outline", suggested))
    }
    fn read_image(&mut self, _path: &Path) -> Result<(String, Vec<u8>), String> {
        self.0.borrow().picture.clone().ok_or_else(|| "no such picture".to_owned())
    }
    fn write_guide(&mut self, site_file: &Path, text: &str) -> Result<PathBuf, String> {
        let mut log = self.0.borrow_mut();
        if log.guide_taken {
            return Err("a file called SITE-GUIDE.md is there and WebCraft didn't write it".to_owned());
        }
        log.guides.push((site_file.to_owned(), text.to_owned()));
        Ok(site_file.with_file_name(webcraft_edit::guide::GUIDE_FILE))
    }
    fn publish(&mut self, request: webcraft_publish::Request) -> Option<Ask> {
        use webcraft_publish::Request as R;
        let kind = match &request {
            R::Connect { .. } => "connect",
            R::Test { .. } => "test",
            R::Draft { .. } => "draft",
            R::Versions { .. } => "versions",
            R::Notes { .. } => "notes",
            R::Promote { .. } => "promote",
            R::Restore { .. } => "restore",
            R::SetUp { .. } => "set_up",
            R::Disconnect { .. } => "disconnect",
            R::Decision { .. } => "decision",
            R::SignIn { .. } => "sign_in",
            R::Check { .. } => "check",
            R::Status { .. } => "status",
            R::HostFiles { .. } => "host_files",
            R::HostGet { .. } => "host_get",
            R::HostPut { .. } => "host_put",
        };
        let mut log = self.0.borrow_mut();
        log.next += 1;
        let ask = Ask(log.next);
        log.published.push(kind);
        if log.hold_publish {
            log.held.push((ask, request));
            return Some(ask);
        }
        // A service that has a real address of its own: a test reaches it only through a stand-in's `endpoints` (a Forgejo or Gitea
        // server is wherever its address says, so one that isn't on this computer is refused).
        let real = |host: &webcraft_publish::HostRef| match host {
            webcraft_publish::HostRef::Cloudflare { .. }
            | webcraft_publish::HostRef::GitHub { .. }
            | webcraft_publish::HostRef::Netlify { .. }
            | webcraft_publish::HostRef::N3xu5 { .. } => true,
            webcraft_publish::HostRef::Forgejo { base, .. } => !base.starts_with("http://127.0.0.1:") && !base.starts_with("http://localhost:"),
            _ => false,
        };
        let cloudflare = match &request {
            R::Connect { setup } => match setup {
                webcraft_publish::Setup::Cloudflare { .. }
                | webcraft_publish::Setup::GitHub { .. }
                | webcraft_publish::Setup::Netlify { .. }
                | webcraft_publish::Setup::N3xu5 { .. } => true,
                webcraft_publish::Setup::Forgejo { base, .. } => !base.starts_with("http://127.0.0.1:") && !base.starts_with("http://localhost:"),
                _ => false,
            },
            R::Test { host } | R::Draft { host, .. } | R::Versions { host } | R::Notes { host, .. } | R::Promote { host, .. } => real(host),
            R::Restore { host, .. } | R::SetUp { host } | R::Decision { host, .. } | R::SignIn { host } => real(host),
            R::Disconnect { .. } | R::Check { .. } => false,
            // A status address is a server the test started on this computer, or nothing.
            R::Status { address } => !address.trim_start().starts_with("http://127.0.0.1:"),
            R::HostFiles { host } | R::HostGet { host, .. } | R::HostPut { host, .. } => real(host),
        };
        let reply = if cloudflare && log.endpoints.is_none() {
            webcraft_publish::Reply::Failed(webcraft_publish::PublishError::new("The test refused to reach a real service."))
        } else {
            webcraft_publish::perform(request, &log.keychain.clone(), log.endpoints.clone())
        };
        log.publish_ready.push((ask, reply));
        Some(ask)
    }
    fn publish_answers(&mut self) -> Vec<(Ask, webcraft_publish::Reply)> {
        std::mem::take(&mut self.0.borrow_mut().publish_ready)
    }
    fn open_link(&mut self, url: &str) -> bool {
        self.0.borrow_mut().opened.push(url.to_owned());
        true
    }
    fn tell(&mut self, message: &str) {
        self.0.borrow_mut().told.push(message.to_owned());
    }
    fn answers(&mut self) -> Vec<(Ask, Answer)> {
        std::mem::take(&mut self.0.borrow_mut().ready)
    }
}

/// An editor with a fake `Files`, in a harness that checks every widget a person can act on has
/// a name after each run.
pub fn editor() -> (Harness<'static, App>, Rc<RefCell<Log>>) {
    let log = Rc::new(RefCell::new(Log::default()));
    let app = App::new(Box::new(Fake(log.clone())));
    (harness(app), log)
}

pub fn harness(app: App) -> Harness<'static, App> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1100.0, 720.0))
        .with_os(OperatingSystem::Nix)
        .with_accessibility_check(true)
        // A menu choice runs once the runtime's bar has closed its menus, a pass after the pick, and its dialog or
        // focus move settles in the passes after that: more than egui_kittest's default of four.
        .with_max_steps(8)
        .build_eframe(|cc| {
            // The Craft runtime the window hosts, headless: no native windows, jobs run inline.
            if let Err(e) = App::install(&cc.egui_ctx, craft_ui::testing::install_spec()) {
                panic!("the UI runtime should install: {e}");
            }
            app
        });
    harness.run();
    harness
}

/// The text of every node in the accessibility tree: labels, values and descriptions.
pub fn tree_text(harness: &Harness<'_, App>) -> String {
    let mut out = String::new();
    for node in harness.root().children_recursive() {
        let n = node.accesskit_node();
        out.push_str(&n.label().unwrap_or_default());
        out.push('\n');
        out.push_str(&n.value().unwrap_or_default());
        out.push('\n');
        out.push_str(&n.description().unwrap_or_default());
        out.push('\n');
    }
    out
}

/// The name of the node that has the keyboard, if any.
pub fn focused(harness: &Harness<'_, App>) -> Option<String> {
    harness.root().children_recursive().find(|n| n.accesskit_node().is_focused()).and_then(|n| n.accesskit_node().label())
}

/// The role and name of the node that has the keyboard.
pub fn focused_role(harness: &Harness<'_, App>) -> Option<(Role, String)> {
    harness
        .root()
        .children_recursive()
        .find(|n| n.accesskit_node().is_focused())
        .map(|n| (n.accesskit_node().role(), n.accesskit_node().label().unwrap_or_default()))
}

pub fn press(harness: &mut Harness<'_, App>, key: egui::Key) {
    harness.key_press(key);
    harness.run();
}

pub fn press_with(harness: &mut Harness<'_, App>, modifiers: egui::Modifiers, key: egui::Key) {
    harness.key_press_modifiers(modifiers, key);
    harness.run();
}

pub fn region_names() -> Vec<&'static str> {
    Region::ALL.iter().map(|r| r.name()).collect()
}

/// Whether a node with this role and name is in the tree.
pub fn has(harness: &Harness<'_, App>, role: Role, label: &str) -> bool {
    harness.query_by_role_and_label(role, label).is_some()
}

/// The labels of the menu items in the tree now, each with whether it is disabled.
pub fn menu_items(harness: &Harness<'_, App>) -> Vec<(String, bool)> {
    harness
        .root()
        .children_recursive()
        .filter(|n| n.accesskit_node().role() == Role::MenuItem)
        .map(|n| (n.accesskit_node().label().unwrap_or_default(), n.accesskit_node().is_disabled()))
        .collect()
}

/// The labels of the open menus' items now, each with whether it is disabled: the menu items that are not the bar's
/// titles.
pub fn menu_rows(harness: &Harness<'_, App>) -> Vec<(String, bool)> {
    harness
        .root()
        .children_recursive()
        .filter(|n| n.accesskit_node().role() == Role::MenuItem && n.accesskit_node().parent().is_none_or(|p| p.role() != Role::MenuBar))
        .map(|n| (n.accesskit_node().label().unwrap_or_default(), n.accesskit_node().is_disabled()))
        .collect()
}

/// Opens the Insert menu from the keyboard (F10, Right, Right, Down).
pub fn open_insert_menu(harness: &mut Harness<'_, App>) {
    press(harness, egui::Key::F10);
    for _ in 0..2 {
        press(harness, egui::Key::ArrowRight);
    }
    press(harness, egui::Key::ArrowDown);
}

/// With the Insert menu open, goes Down to the submenu `group` and opens it with Right. The keyboard is then on its first item.
pub fn open_insert_group(harness: &mut Harness<'_, App>, group: &str) -> Vec<(String, bool)> {
    let before = menu_items(harness);
    let rows = &menu_rows(harness);
    let at = rows.iter().position(|(label, _)| label == group).unwrap_or_else(|| panic!("no submenu {group}: {rows:?}"));
    for _ in 0..rows[..at].iter().filter(|(_, disabled)| !disabled).count() {
        press(harness, egui::Key::ArrowDown);
    }
    press(harness, egui::Key::ArrowRight);
    harness.run();
    // The keyboard goes into a submenu on its first item; when the submenu was left open before, the first Right
    // only shows it, so Right again.
    if focused_role(harness).is_some_and(|(_, name)| name == group) {
        press(harness, egui::Key::ArrowRight);
    }
    // The submenu's items are the ones that were not in the tree before it opened.
    let mut fresh = menu_items(harness);
    for (label, _) in &before {
        if let Some(at) = fresh.iter().position(|(l, _)| l == label) {
            fresh.remove(at);
        }
    }
    fresh
}

/// With an Insert submenu open and the keyboard on its first item, goes Down past the enabled items of `items` (what
/// [`open_insert_group`] returned) before `item`. The accessibility tree shows where the keyboard is a frame late, so this runs one
/// more before it returns.
pub fn down_to_insert_item(harness: &mut Harness<'_, App>, items: &[(String, bool)], item: &str) {
    let at = items.iter().position(|(label, _)| label == item).unwrap_or_else(|| panic!("no {item} in the submenu: {items:?}"));
    assert!(!items[at].1, "{item} is enabled");
    for _ in 0..items[..at].iter().filter(|(_, disabled)| !disabled).count() {
        press(harness, egui::Key::ArrowDown);
    }
    harness.run();
}

/// Chooses `item` of Insert's submenu `group`: the menu and the submenu are opened by keyboard (F10, Right, Down, Right), the item is
/// then activated as assistive technology does (the arrow keys inside a submenu are read a frame late, so a count of them is brittle). Panics when the item is not there or not enabled.
pub fn insert_in(harness: &mut Harness<'_, App>, group: &str, item: &str) {
    open_insert_menu(harness);
    let items = open_insert_group(harness, group);
    let at = items.iter().find(|(label, _)| label == item).unwrap_or_else(|| panic!("no {item} in {group}: {items:?}"));
    assert!(!at.1, "{item} is enabled");
    harness.get_by_role_and_label(Role::MenuItem, item).click();
    harness.run();
}

/// The Insert submenu an item is in.
pub fn insert_group_of(item: &str) -> &'static str {
    match item {
        "Header" | "Navigation" | "Main content" | "Section" | "Article" | "Aside" | "Footer" | "Box" | "Disclosure" | "Disclosure label" => {
            "Structure"
        }
        "Image" | "Figure" | "Caption" | "Audio" | "Video file" | "Carousel" => "Media",
        "Table" | "Table caption" | "Table head" | "Table body" | "Table row" | "Header cell" | "Cell" => "Tables",
        "Form" | "Label" | "Field" | "Text area" | "Choice list" | "Choice" | "Send button" | "Sign out button" => "Forms",
        "Widget…" | "Drawn box…" | "Code island…" | "Outline from OPML…" => "Parts",
        _ => "Text",
    }
}

/// [`insert_in`] for an item whose submenu is [`insert_group_of`].
pub fn insert_item(harness: &mut Harness<'_, App>, item: &str) {
    insert_in(harness, insert_group_of(item), item);
}

/// Opens the Insert menu and the submenu of `item`, leaving the keyboard on the submenu's first item, so a test can look at which
/// items are enabled.
pub fn open_insert_item_menu(harness: &mut Harness<'_, App>, item: &str) {
    open_insert_menu(harness);
    open_insert_group(harness, insert_group_of(item));
}

/// Whether Insert's `item` is enabled, found by opening its submenu from the keyboard and closing the menus again.
pub fn insert_item_enabled(harness: &mut Harness<'_, App>, item: &str) -> bool {
    let selection = harness.state().document().selection().cloned();
    open_insert_item_menu(harness, item);
    let enabled = !harness.get_by_role_and_label(Role::MenuItem, item).accesskit_node().is_disabled();
    // Escape closes the submenu, the menu, and then leaves the bar; the last may reach the page, so the selection is
    // put back.
    for _ in 0..4 {
        let on_bar = focused_role(harness).is_some_and(|(role, _)| role == Role::MenuItem);
        if !on_bar && !menu_items(harness).iter().any(|(label, _)| label == "Parts") {
            break;
        }
        press(harness, egui::Key::Escape);
    }
    if harness.state().document().selection().cloned() != selection {
        harness.state_mut().document_mut().select(selection).unwrap();
        harness.run();
    }
    enabled
}

/// The entry the open list of the picker `combo` has highlighted: the keyboard stays on the picker while its list is
/// open, and the arrows move the highlight.
pub fn picker_highlight(harness: &Harness<'_, App>, combo: &str) -> Option<String> {
    let list = harness
        .root()
        .children_recursive()
        .find(|n| n.accesskit_node().role() == Role::ListBox && n.accesskit_node().label().as_deref() == Some(combo))?;
    list.children_recursive()
        .find(|n| n.accesskit_node().role() == Role::ListBoxOption && n.accesskit_node().is_selected() == Some(true))
        .and_then(|n| n.accesskit_node().label())
}

/// Whether the picker `combo` has its list open.
pub fn picker_open(harness: &Harness<'_, App>, combo: &str) -> bool {
    harness.query_by_role_and_label(Role::ComboBox, combo).is_some_and(|n| n.accesskit_node().data().is_expanded() == Some(true))
}

/// Chooses `item` in the picker `combo`, which has the keyboard, by keys: Enter opens its list, the arrow `key` moves
/// the highlight (the other way once it stops at an end of the list), and Enter takes the highlighted entry. The
/// keyboard stays on the picker.
pub fn choose_by_keys(harness: &mut Harness<'_, App>, combo: &str, item: &str, key: egui::Key) {
    assert_eq!(focused_role(harness), Some((Role::ComboBox, combo.to_owned())), "the picker has the keyboard");
    if !picker_open(harness, combo) {
        press(harness, egui::Key::Enter);
    }
    let mut key = key;
    let mut turned = false;
    for _ in 0..64 {
        let at = picker_highlight(harness, combo);
        if at.as_deref() == Some(item) {
            press(harness, egui::Key::Enter);
            return;
        }
        press(harness, key);
        if picker_highlight(harness, combo) == at {
            if turned {
                break;
            }
            turned = true;
            key = if key == egui::Key::ArrowDown { egui::Key::ArrowUp } else { egui::Key::ArrowDown };
        }
    }
    let entries: Vec<_> = harness
        .root()
        .children_recursive()
        .filter(|n| n.accesskit_node().role() == Role::ListBoxOption)
        .map(|n| (n.accesskit_node().label(), n.accesskit_node().is_disabled()))
        .collect();
    panic!("the keyboard never reached {item:?} in {combo:?}: highlight {:?} of {entries:?}", picker_highlight(harness, combo));
}

/// Chooses `item` in the picker `combo` with the pointer: a click opens its list and a click on the entry takes it.
pub fn pick_by_pointer(harness: &mut Harness<'_, App>, combo: &str, item: &str) {
    harness.get_by_role_and_label(Role::ComboBox, combo).click();
    harness.run();
    // A long list draws only the rows in view: bring the entry into it before pointing at it.
    reveal_entry(harness, combo, item);
    harness.get_by_role_and_label(Role::ListBox, combo).get_by_role_and_label(Role::ListBoxOption, item).click();
    harness.run();
}

/// The entries of the open list of the picker `combo`, in order.
pub fn picker_entries(harness: &Harness<'_, App>, combo: &str) -> Vec<String> {
    harness
        .root()
        .children_recursive()
        .find(|n| n.accesskit_node().role() == Role::ListBox && n.accesskit_node().label().as_deref() == Some(combo))
        .map(|list| {
            list.children_recursive()
                .filter(|n| n.accesskit_node().role() == Role::ListBoxOption)
                .filter_map(|n| n.accesskit_node().label())
                .collect()
        })
        .unwrap_or_default()
}

/// Scrolls the open list of the picker `combo` with the wheel until its entry `item` is shown: the list draws only the
/// rows in view. Panics when the wheel runs out of list first.
pub fn reveal_entry(harness: &mut Harness<'_, App>, combo: &str, item: &str) {
    for _ in 0..40 {
        if picker_entries(harness, combo).iter().any(|e| e == item) {
            return;
        }
        let list = harness.get_by_role_and_label(Role::ListBox, combo).rect();
        harness.hover_at(list.center());
        harness.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            delta: egui::vec2(0.0, -60.0),
            modifiers: egui::Modifiers::NONE,
        });
        harness.run();
    }
    panic!("the list of {combo:?} never showed {item:?}: {:?}", picker_entries(harness, combo));
}

/// The dialog that is open, seen in the smallest phone's window (`docs/editor.md` §13.2): nothing of it goes past the window's sides, its
/// controls are high enough for a finger, and the buttons that answer it show, also over the phone's keyboard. The window then has its size again.
pub fn fits_a_phone(harness: &mut Harness<'_, App>) {
    let desktop = harness.ctx.content_rect().size();
    for (size, covered) in [(egui::vec2(320.0, 568.0), 0.0), (egui::vec2(320.0, 568.0), 250.0), (egui::vec2(568.0, 320.0), 0.0)] {
        harness.state_mut().set_whole_size(Some(size));
        let window = size - egui::vec2(0.0, covered);
        harness.set_size(window);
        harness.run_steps(4);
        let dialog = harness
            .root()
            .children_recursive()
            .find(|n| matches!(n.accesskit_node().role(), Role::Dialog | Role::AlertDialog))
            .expect("a dialog is open");
        let layer = harness.ctx.memory(egui::Memory::top_modal_layer).expect("a dialog is open");
        let area = egui::AreaState::load(&harness.ctx, layer.id).expect("a dialog is open").rect();
        let mut wrong = Vec::new();
        let mut answers = 0;
        for node in dialog.children_recursive() {
            let at = node.accesskit_node();
            let (role, label) = (at.role(), at.label().unwrap_or_default());
            let Some(b) = at.raw_bounds() else { continue };
            let rect = egui::Rect::from_min_max(egui::pos2(b.x0 as f32, b.y0 as f32), egui::pos2(b.x1 as f32, b.y1 as f32));
            if matches!(role, Role::GenericContainer | Role::ScrollView | Role::ScrollBar | Role::TextRun) || !rect.is_positive() {
                continue;
            }
            if rect.left() < 17.0 || rect.right() > window.x - 17.0 {
                wrong.push(format!("{role:?} {label:?} is at {rect:?}"));
            }
            let least = match role {
                Role::Button | Role::TextInput | Role::PasswordInput | Role::MultilineTextInput => 44.0,
                Role::CheckBox | Role::RadioButton | Role::ComboBox | Role::ListBoxOption => 44.0,
                _ => 0.0,
            };
            // The part of it that shows can be less, where the dialog scrolls.
            let whole = rect.top() > 60.0 && rect.bottom() < window.y - 80.0;
            if whole && rect.height() < least - 0.5 {
                wrong.push(format!("{role:?} {label:?} is {} high", rect.height()));
            }
            if role == Role::Button && matches!(label.as_str(), "Cancel" | "Close" | "Back" | "No" | "Not now") {
                answers += 1;
                // With each button that is in the same row.
                for button in node.parent().map(|row| row.children().collect::<Vec<_>>()).unwrap_or_default() {
                    let (label, rect) = (button.accesskit_node().label(), button.rect());
                    if !area.contains_rect(rect) || rect.top() < 0.0 || rect.bottom() > window.y || rect.height() < 43.5 {
                        wrong.push(format!("{label:?} is at {rect:?}"));
                    }
                }
            }
        }
        assert!(answers > 0, "{size} less {covered}: a button that closes it");
        assert!(wrong.is_empty(), "{size} less {covered}: {wrong:#?}");
    }
    harness.state_mut().set_whole_size(None);
    harness.set_size(desktop);
    harness.run_steps(4);
}
