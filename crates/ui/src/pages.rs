//! The Pages area and the Site menu's page commands: a list box of the site's pages that opens
//! one as you move through it, and a small dialog to add or rename a page (`docs/editor.md` §4).

use egui::accesskit::Role;
use egui::{Context, Key, Modifiers, RichText, ScrollArea, TextEdit, Ui};
use webcraft_edit::{Command, valid_slug};
use webcraft_model::{Element, Page, Tag};

use crate::App;
use crate::commands;
use crate::listbox::{Event, ListBox, Shift};
use crate::tips::Tip;
use crate::tr;

/// What the Pages area remembers. It is dropped when another document opens.
#[derive(Default)]
pub struct PagesState {
    /// The question that adds or renames a page, while it is open.
    pub(crate) dialog: Option<PageDialog>,
    /// Give the list the keyboard this frame.
    pub(crate) focus: bool,
    /// The document and page the list last scrolled to.
    seen: Option<(u64, usize)>,
}

/// The question that adds a page after the open one, or renames the open one.
pub struct PageDialog {
    /// The index of the page being renamed; `None` for a new page.
    rename: Option<usize>,
    title: String,
    slug: String,
    /// The page name has been edited by hand, so it no longer follows the title.
    touched: bool,
    /// The title field has not had the keyboard yet.
    fresh: bool,
    /// Why the last attempt was refused.
    error: Option<String>,
}

/// A page name from a title: lowercase, anything but `a-z` and `0-9` turned into `-`, runs of `-`
/// collapsed and the ends trimmed. It may be empty; [`valid_slug`] has the last word.
pub(crate) fn suggest_slug(title: &str) -> String {
    let mut out = String::new();
    for c in title.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_owned()
}

impl App {
    /// The Pages area's contents.
    pub(crate) fn pages(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        // A page that isn't for anyone says so in its words, and a lock stands beside them (WC-24d).
        let rows: Vec<String> = self
            .doc
            .site()
            .pages
            .iter()
            .map(|p| match crate::signin::page_lock_words(&p.access) {
                Some(who) => format!("{} ({}), {who}", p.title, p.slug),
                None => format!("{} ({})", p.title, p.slug),
            })
            .collect();
        let locked: Vec<bool> = self.doc.site().pages.iter().map(|p| !p.access.is_anyone()).collect();
        let open = self.doc.page();
        let focus = std::mem::take(&mut self.page_state.focus);
        let now = Some((self.generation, open));
        let reveal = self.page_state.seen != now;
        self.page_state.seen = now;
        let listening = self.lists_listening(&ctx);
        let events = ScrollArea::vertical()
            .auto_shrink([false, false])
            .id_salt("webcraft-pages-scroll")
            .show(ui, |ui| {
                ListBox::new(tr("Site pages"), &rows, Some(open))
                    .request_focus(focus)
                    .listening(listening)
                    .shifting(true)
                    .locked(&locked)
                    .reveal_active(reveal)
                    .show(ui)
            })
            .inner;
        for event in events {
            match event {
                Event::Move(index) => {
                    if index != self.doc.page()
                        && let Err(why) = self.doc.set_page(index)
                    {
                        self.fail(tr("Couldn't open the page"), why);
                    }
                }
                Event::Activate(_) => {}
                Event::Delete(_) => self.remove_page(),
                Event::Shift(_, Shift::Up) => self.move_page(false),
                Event::Shift(_, Shift::Down) => self.move_page(true),
            }
        }
    }

    /// Hands the keyboard to the Pages list.
    pub(crate) fn focus_pages(&mut self) {
        self.page_state.focus = true;
    }

    /// A Site menu command.
    pub(crate) fn site_command(&mut self, id: &str) {
        match id {
            commands::SITE_ADD_PAGE => {
                self.page_state.dialog =
                    Some(PageDialog { rename: None, title: String::new(), slug: String::new(), touched: false, fresh: true, error: None });
            }
            commands::SITE_RENAME_PAGE => {
                let index = self.doc.page();
                if let Some(page) = self.doc.open_page() {
                    let (title, slug) = (page.title.clone(), page.slug.clone());
                    self.page_state.dialog = Some(PageDialog { rename: Some(index), title, slug, touched: true, fresh: true, error: None });
                }
            }
            commands::SITE_REMOVE_PAGE => self.remove_page(),
            commands::SITE_MOVE_PAGE_UP => self.move_page(false),
            commands::SITE_MOVE_PAGE_DOWN => self.move_page(true),
            commands::SITE_SETTINGS => self.open_site_dialog(),
            _ => {}
        }
    }

    /// Applies a command that adds, removes or moves pages. The layer tree's open rows are kept by
    /// page number, so they start again.
    pub(crate) fn apply_page_command(&mut self, command: Command) -> Result<(), webcraft_edit::EditError> {
        self.apply(command)?;
        self.layers.forget_rows();
        Ok(())
    }

    fn remove_page(&mut self) {
        let index = self.doc.page();
        let title = self.doc.open_page().map(|p| p.title.clone()).unwrap_or_default();
        self.status = match self.apply_page_command(Command::RemovePage { index }) {
            Ok(()) => format!("{}: {title}", tr("Removed page")),
            Err(why) => format!("{} {why}", tr("Couldn't remove the page:")),
        };
    }

    fn move_page(&mut self, down: bool) {
        let from = self.doc.page();
        let count = self.doc.site().pages.len();
        let to = if down { from.saturating_add(1) } else { from.saturating_sub(1) };
        if to == from || to >= count {
            self.status =
                if down { tr("It can't move down: it is already the last page.") } else { tr("It can't move up: it is already the first page.") }
                    .to_owned();
            return;
        }
        self.status = match self.apply_page_command(Command::MovePage { from, to }) {
            Ok(()) => if down { tr("Moved page down.") } else { tr("Moved page up.") }.to_owned(),
            Err(why) => format!("{} {why}", tr("Couldn't move the page:")),
        };
    }

    /// The question that adds or renames a page, while there is one: Title and Page name fields
    /// (the name follows the title until it is edited), the file the name makes, Add or Rename, and
    /// Cancel. Esc cancels; Enter in either field answers. A refusal from the document is shown in
    /// the dialog, which stays open. The keyboard goes back to the Pages list afterwards.
    pub(crate) fn page_modal(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.page_state.dialog.take() else { return };
        let mut answer = None;
        crate::dialog::show(ctx, "webcraft-page-dialog", |ui| {
            let renaming = dialog.rename.is_some();
            let name = if renaming { tr("Rename page") } else { tr("Add page") };
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::Dialog);
                node.set_modal();
                node.set_label(name);
            });
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                answer = Some(false);
            }
            ui.heading(name);
            ui.add_space(4.0);
            let title_label = ui.label(tr("Title"));
            let title = ui
                .add(TextEdit::singleline(&mut dialog.title).desired_width(320.0))
                .labelled_by(title_label.id)
                .tip(tr("The name readers see for the page, in the browser tab and in links."));
            if std::mem::take(&mut dialog.fresh) {
                title.request_focus();
            }
            if title.changed() && !dialog.touched {
                dialog.slug = suggest_slug(&dialog.title);
            }
            let slug_label = ui.label(tr("Page name"));
            let slug = ui
                .add(TextEdit::singleline(&mut dialog.slug).desired_width(320.0))
                .labelled_by(slug_label.id)
                .tip(tr("The name of the page's file, and its address on the site."));
            if slug.changed() {
                dialog.touched = true;
            }
            if title.changed() || slug.changed() {
                dialog.error = None;
            }
            if valid_slug(&dialog.slug) {
                ui.label(format!("{}: {}.html", tr("File"), dialog.slug));
            } else {
                ui.label(tr("No file yet: a page name uses a-z, 0-9 and - only."));
            }
            if let Some(error) = &dialog.error {
                crate::dialog::answer(ui, RichText::new(error.as_str()).color(ui.visuals().error_fg_color));
            }
            let enter = (title.lost_focus() || slug.lost_focus()) && ui.input(|i| i.key_pressed(Key::Enter));
            if enter {
                answer = Some(true);
            }
            ui.add_space(4.0);
            crate::dialog::last_row(ui, |ui| {
                if ui.button(if renaming { tr("Rename") } else { tr("Add") }).tip(tr("Makes the change and closes this window.")).clicked() {
                    answer = Some(true);
                }
                if ui.button(tr("Cancel")).tip(tr("Closes this window and changes nothing.")).clicked() {
                    answer = Some(false);
                }
            });
        });
        match answer {
            None => self.page_state.dialog = Some(dialog),
            Some(false) => {
                self.focus_pages();
                self.status = tr("Cancelled.").to_owned();
            }
            Some(true) => match self.answer_page_dialog(&dialog) {
                Ok(done) => {
                    self.focus_pages();
                    self.status = done;
                }
                Err(why) => {
                    let what = if dialog.rename.is_some() { tr("Couldn't rename the page:") } else { tr("Couldn't add the page:") };
                    self.status = format!("{what} {why}");
                    dialog.error = Some(why);
                    dialog.fresh = false;
                    self.page_state.dialog = Some(dialog);
                }
            },
        }
    }

    /// Adds or renames the page as the dialog says. The sentence is what to say, or why not.
    fn answer_page_dialog(&mut self, dialog: &PageDialog) -> Result<String, String> {
        let title = dialog.title.trim().to_owned();
        if title.is_empty() {
            return Err(tr("A page needs a title.").to_owned());
        }
        let slug = dialog.slug.clone();
        match dialog.rename {
            Some(index) => {
                let command = Command::EditPage { index, slug, title: title.clone() };
                self.apply_page_command(command).map_err(|why| why.to_string())?;
                Ok(format!("{}: {title}", tr("Renamed page")))
            }
            None => {
                let index = self.doc.page().saturating_add(1);
                let page = Page {
                    slug,
                    title: title.clone(),
                    body: vec![Element::new(Tag::Main, "")],
                    code: None,
                    access: Default::default(),
                    inputs: Vec::new(),
                    item: None,
                    feed: None,
                };
                self.apply_page_command(Command::AddPage { index, page }).map_err(|why| why.to_string())?;
                self.doc.set_page(index).map_err(|why| why.to_string())?;
                Ok(format!("{}: {title}", tr("Added page")))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::suggest_slug;

    #[test]
    fn a_slug_is_suggested_from_a_title() {
        assert_eq!(suggest_slug("About us"), "about-us");
        assert_eq!(suggest_slug("  Hello,   World!  "), "hello-world");
        assert_eq!(suggest_slug("A -- B"), "a-b");
        assert_eq!(suggest_slug("Café 2"), "caf-2");
        assert_eq!(suggest_slug("!!!"), "");
    }
}
