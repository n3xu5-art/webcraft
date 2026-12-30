//! The site a new document starts as, and the Site settings dialog: the site's name and language
//! and its breakpoints (`docs/editor.md` §4). The dialog changes only the site, never a page's
//! content. Each change is its own command, applied on Enter or when its field loses the keyboard,
//! and a refusal is shown under the field it is about.

use std::collections::HashMap;

use egui::accesskit::Role;
use egui::{Context, Key, Modifiers, RichText, TextEdit, Ui};
use webcraft_edit::Command;
use webcraft_model::{Breakpoint, Colour, Element, IslandScripts, Mirror, Page, Paint, Profile, Provider, ProviderKind, Site, Tag, Theme, Token};

use crate::App;
use crate::colours::{Picker, PickerState, paint_picker};
use crate::properties::number_text;
use crate::tips::Tip;
use crate::tr;

/// One page, `index`, titled "Home", holding an empty `main`.
pub fn blank_site() -> Site {
    let home = Page {
        slug: "index".into(),
        title: tr("Home").into(),
        body: vec![Element::new(Tag::Main, "")],
        code: None,
        access: Default::default(),
        inputs: Vec::new(),
        item: None,
        feed: None,
    };
    Site {
        style_island: None,
        fonts: Vec::new(),
        handover: false,
        designer: None,
        handover_note: None,
        backend: Default::default(),
        profile: Default::default(),
        canary_days: webcraft_model::DEFAULT_CANARY_DAYS,
        island_scripts: Default::default(),
        time_zone: None,
        sitemap: true,
        version_address: None,
        mirrors: Vec::new(),
        mirror: None,
        host: None,
        name: tr("Untitled").into(),
        lang: "en".into(),
        pages: vec![home],
        breakpoints: Vec::new(),
        // The page and text colours of `docs/design.md` §9, each above 15:1 in both modes.
        tokens: vec![
            Token {
                id: "page".into(),
                name: tr("Page").into(),
                light: Colour::rgb(0xff, 0xff, 0xff),
                dark: Some(Colour::rgb(0x12, 0x12, 0x12)),
                role: Default::default(),
            },
            Token {
                id: "text".into(),
                name: tr("Text").into(),
                light: Colour::rgb(0x1a, 0x1a, 0x1a),
                dark: Some(Colour::rgb(0xe8, 0xe8, 0xe8)),
                role: Default::default(),
            },
        ],
        theme: Theme { font: None, line_height: None, remember: None, page: Paint::Token("page".into()), text: Paint::Token("text".into()) },
    }
}

/// The field a refusal is about.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Field {
    Name,
    Lang,
    /// The width field of the breakpoint with this id.
    Width(String),
    /// The Remove button of the breakpoint with this id.
    Remove(String),
    NewId,
    NewWidth,
    /// A field of the colour with this id.
    Colour(String, Col),
    /// The Remove button of the colour with this id.
    RemoveColour(String),
    /// A field of the new colour's row.
    NewColour(Col),
    /// The page background and page text.
    Theme,
    /// The profile choice.
    Profile,
    /// Whether island scripts may run when the site is served.
    IslandScripts,
    Sitemap,
    /// The number of days after which the canary is called stale.
    Canary,
    /// The stylesheet code.
    Style,
    /// Add a mirror.
    AddMirror,
    /// The chosen mirror's id, name, profile, sign-in or Remove.
    MirrorId,
    MirrorName,
    MirrorAddress,
    MirrorProfile,
    MirrorSignIn,
    RemoveMirror,
}

/// The four fields of a colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Col {
    Name,
    Id,
    Light,
    Dark,
}

impl Col {
    const ALL: [Col; 4] = [Col::Name, Col::Id, Col::Light, Col::Dark];

    /// The visible label, which the field's name starts with.
    fn label(self) -> &'static str {
        match self {
            Col::Name => tr("Colour name"),
            Col::Id => tr("Colour id"),
            Col::Light => tr("Light"),
            Col::Dark => tr("Dark"),
        }
    }

    /// The visible label of the new colour's field.
    fn new_label(self) -> &'static str {
        match self {
            Col::Name => tr("New colour name"),
            Col::Id => tr("New colour id"),
            Col::Light => tr("New colour light value"),
            Col::Dark => tr("New colour dark value"),
        }
    }

    /// What the field shows for `token`.
    fn shown(self, token: &Token) -> String {
        match self {
            Col::Name => token.name.clone(),
            Col::Id => token.id.clone(),
            Col::Light => token.light.hex(),
            Col::Dark => token.dark.map(|c| c.hex()).unwrap_or_default(),
        }
    }
}

/// The Site settings dialog's state.
pub struct SiteDialog {
    name: String,
    lang: String,
    /// What is typed in each breakpoint's width field, by id. An id that isn't here shows the
    /// breakpoint's own width.
    widths: HashMap<String, String>,
    new_id: String,
    new_width: String,
    /// What is typed in the Canary field: the number of days the site has, until it is changed.
    canary: String,
    /// What is typed in each colour's fields, by id and field. A field that isn't here shows the
    /// colour's own value.
    colours: HashMap<(String, Col), String>,
    /// The new colour's name, id, light and dark values, in the order of [`Col::ALL`].
    new_colour: [String; 4],
    /// The Page background and Page text pickers' state.
    pickers: PickerState,
    /// The Name field has not had the keyboard yet.
    fresh: bool,
    /// The last refusal and the field it is about.
    error: Option<(Field, String)>,
    /// The stylesheet code field, including text the document refused.
    style: String,
    /// The typing group of the current stay in that field.
    style_group: u64,
    /// The mirror chosen in the Mirrors group; none is the first.
    mirror: Option<String>,
    /// The mirror whose id and name the two fields below hold, so a newly chosen one starts from its own.
    typed_for: Option<String>,
    mirror_id: String,
    mirror_name: String,
    /// What is typed in the chosen mirror's Address field.
    mirror_address: String,
    /// What is typed in each of the chosen mirror's sign-in labels, by provider id.
    provider_labels: HashMap<String, String>,
}

impl App {
    /// Opens the Site settings dialog on the site as it is.
    pub(crate) fn open_site_dialog(&mut self) {
        let site = self.doc.site();
        self.site_dialog = Some(SiteDialog {
            name: site.name.clone(),
            lang: site.lang.clone(),
            widths: HashMap::new(),
            new_id: String::new(),
            new_width: String::new(),
            canary: site.canary_days.to_string(),
            colours: HashMap::new(),
            new_colour: Default::default(),
            pickers: PickerState::default(),
            fresh: true,
            error: None,
            style: site.style_island.clone().unwrap_or_default(),
            style_group: 0,
            mirror: None,
            typed_for: None,
            mirror_id: String::new(),
            mirror_name: String::new(),
            mirror_address: String::new(),
            provider_labels: HashMap::new(),
        });
    }

    /// Applies `command` for the dialog: a refusal goes under `field`, a success clears it.
    /// A refused width goes under `width_field` when there is one.
    fn site_change(&mut self, dialog: &mut SiteDialog, field: Field, width_field: Option<Field>, command: Command, done: &str) -> bool {
        let at = field.clone();
        self.site_apply(dialog, field, command, done, |why| match (why, width_field) {
            (webcraft_edit::EditError::BadWidth, Some(width)) => width,
            _ => at,
        })
    }

    /// Applies `command` for the dialog; a refusal goes under the field `under_field` picks for it,
    /// and a success clears a refusal that is under `field`.
    fn site_apply(
        &mut self,
        dialog: &mut SiteDialog,
        field: Field,
        command: Command,
        done: &str,
        under_field: impl FnOnce(&webcraft_edit::EditError) -> Field,
    ) -> bool {
        match self.apply(command) {
            Ok(()) => {
                if dialog.error.as_ref().is_some_and(|(at, _)| *at == field) {
                    dialog.error = None;
                }
                self.status = done.to_owned();
                true
            }
            Err(why) => {
                self.status = format!("{} {why}", tr("Couldn't change the site:"));
                dialog.error = Some((under_field(&why), why.to_string()));
                false
            }
        }
    }

    /// The Site settings dialog, while it is open: Name and Language, the breakpoints smallest
    /// first with Remove, and a row to add one. Esc or Close closes it and gives the keyboard back
    /// to the Pages list.
    pub(crate) fn site_modal(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.site_dialog.take() else { return };
        let mut close = false;
        let tokens = self.doc.site().tokens.clone();
        let mut breakpoints = self.doc.site().breakpoints.clone();
        breakpoints.sort_by(|a, b| a.min_width.total_cmp(&b.min_width).then_with(|| a.id.cmp(&b.id)));
        // What the fields commit, collected while drawing and applied after.
        let mut commits: Vec<Commit> = Vec::new();
        crate::dialog::show(ctx, "webcraft-site-dialog", |ui| {
            let name = tr("Site settings");
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::Dialog);
                node.set_modal();
                node.set_label(name);
            });
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                close = true;
            }
            ui.heading(name);
            ui.add_space(4.0);

            let label = ui.label(tr("Site name"));
            let field = ui.add(TextEdit::singleline(&mut dialog.name).desired_width(320.0)).labelled_by(label.id).tip(tr("The name of the site."));
            if std::mem::take(&mut dialog.fresh) {
                field.request_focus();
            }
            if field.lost_focus() && dialog.name.trim() != self.doc.site().name {
                commits.push(Commit::Name);
            }
            under(ui, &dialog.error, &Field::Name);

            let label = ui.label(tr("Language"));
            let field = ui
                .add(TextEdit::singleline(&mut dialog.lang).desired_width(120.0))
                .labelled_by(label.id)
                .tip(tr("The language of the site's words, as a short code like en or fr."));
            if field.lost_focus() && dialog.lang.trim() != self.doc.site().lang {
                commits.push(Commit::Lang);
            }
            under(ui, &dialog.error, &Field::Lang);

            ui.add_space(6.0);
            self.profile_section(ui, &mut commits, &dialog.error);
            ui.add_space(6.0);
            self.island_scripts_section(ui, &mut commits, &dialog.error);
            ui.add_space(6.0);
            self.sitemap_section(ui, &mut commits, &dialog.error);
            ui.add_space(6.0);
            self.mirrors_section(ui, &mut dialog, &mut commits);

            // The canary's age (WC-25c): shown with the onion profile and without it.
            ui.add_space(6.0);
            ui.heading(tr("Canary"));
            crate::dialog::row(ui, |ui| {
                let label = ui.label(tr("Canary is stale after (days)"));
                let field = ui
                    .add(TextEdit::singleline(&mut dialog.canary).desired_width(60.0))
                    .labelled_by(label.id)
                    .tip(tr("How many days old the signed canary may be before the server says it is stale."));
                if field.lost_focus() && dialog.canary.trim() != self.doc.site().canary_days.to_string() {
                    commits.push(Commit::Canary(dialog.canary.clone()));
                }
            });
            ui.label(tr("The server's status says when the signed canary the operator keeps with it is older than this, in days (at least 1)."));
            under(ui, &dialog.error, &Field::Canary);

            ui.add_space(6.0);
            ui.heading(tr("Breakpoints"));
            if breakpoints.is_empty() {
                ui.label(tr("No breakpoints yet."));
            }
            for breakpoint in &breakpoints {
                let id = breakpoint.id.clone();
                crate::dialog::row(ui, |ui| {
                    let label = ui.label(format!("{} ({id})", tr("From")));
                    let shown = dialog.widths.entry(id.clone()).or_insert_with(|| number_text(breakpoint.min_width));
                    let field = ui
                        .add(TextEdit::singleline(shown).desired_width(80.0))
                        .labelled_by(label.id)
                        .tip(tr("The width, in pixels, from which this breakpoint's rules apply."));
                    if field.lost_focus() && *shown != number_text(breakpoint.min_width) {
                        commits.push(Commit::Width(id.clone(), shown.clone()));
                    }
                    ui.label(tr("px"));
                    if ui.button(format!("{} {id}", tr("Remove"))).tip(tr("Takes this breakpoint away.")).clicked() {
                        commits.push(Commit::Remove(id.clone()));
                    }
                });
                under(ui, &dialog.error, &Field::Width(id.clone()));
                under(ui, &dialog.error, &Field::Remove(id));
            }

            ui.add_space(4.0);
            crate::dialog::row(ui, |ui| {
                let label = ui.label(tr("New breakpoint name"));
                let id = ui
                    .add(TextEdit::singleline(&mut dialog.new_id).desired_width(100.0))
                    .labelled_by(label.id)
                    .tip(tr("A short name for the new breakpoint, like tablet."));
                let label = ui.label(tr("New breakpoint from (px)"));
                let width = ui
                    .add(TextEdit::singleline(&mut dialog.new_width).desired_width(80.0))
                    .labelled_by(label.id)
                    .tip(tr("The width, in pixels, from which the new breakpoint's rules apply."));
                let enter = (id.lost_focus() || width.lost_focus()) && ui.input(|i| i.key_pressed(Key::Enter));
                if ui.button(tr("Add breakpoint")).tip(tr("Adds a breakpoint with this name and width.")).clicked() || enter {
                    commits.push(Commit::Add);
                }
            });
            under(ui, &dialog.error, &Field::NewId);
            under(ui, &dialog.error, &Field::NewWidth);

            ui.add_space(6.0);
            ui.heading(tr("Colours"));
            if tokens.is_empty() {
                ui.label(tr("No colours yet."));
            }
            for token in &tokens {
                let id = token.id.clone();
                ui.horizontal_wrapped(|ui| {
                    for col in Col::ALL {
                        let label = ui.label(format!("{} ({id})", col.label()));
                        let shown = col.shown(token);
                        let typed = dialog.colours.entry((id.clone(), col)).or_insert_with(|| shown.clone());
                        let width = if matches!(col, Col::Name) { 120.0 } else { 80.0 };
                        let field = ui
                            .add(TextEdit::singleline(typed).desired_width(width))
                            .labelled_by(label.id)
                            .tip(tr("Part of this colour: its name, or its light or dark value."));
                        if field.lost_focus() && *typed != shown {
                            commits.push(Commit::Colour(id.clone(), col, typed.clone()));
                        }
                    }
                    if ui.button(format!("{} {id}", tr("Remove colour"))).tip(tr("Takes this colour away from the site.")).clicked() {
                        commits.push(Commit::RemoveColour(id.clone()));
                    }
                });
                // Who may change it once the site is handed over: the designer's own choice.
                ui.horizontal_wrapped(|ui| {
                    let group = format!("{} ({id})", tr("Who may change this colour"));
                    ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                        node.set_role(Role::RadioGroup);
                        node.set_label(group.as_str());
                    });
                    ui.label(group.as_str());
                    for (role, name) in crate::handover::who_order().into_iter().zip(crate::handover::who_names()) {
                        if ui
                            .radio(token.role == role, format!("{name} ({id})"))
                            .tip(tr("Sets who may change this colour once the site is handed over."))
                            .clicked()
                            && token.role != role
                        {
                            commits.push(Commit::ColourRole(id.clone(), role));
                        }
                    }
                });
                for col in Col::ALL {
                    under(ui, &dialog.error, &Field::Colour(id.clone(), col));
                }
                under(ui, &dialog.error, &Field::RemoveColour(id));
            }

            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                for (at, col) in Col::ALL.into_iter().enumerate() {
                    let label = ui.label(col.new_label());
                    let field = ui
                        .add(TextEdit::singleline(&mut dialog.new_colour[at]).desired_width(80.0))
                        .labelled_by(label.id)
                        .tip(tr("Part of the new colour: its name, or its light or dark value."));
                    if field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        commits.push(Commit::AddColour);
                    }
                }
                if ui.button(tr("Add colour")).tip(tr("Adds the new colour to the site.")).clicked() {
                    commits.push(Commit::AddColour);
                }
            });
            for col in Col::ALL {
                under(ui, &dialog.error, &Field::NewColour(col));
            }

            ui.add_space(6.0);
            ui.heading(tr("Page colours"));
            let site = self.doc.site();
            let theme = site.theme.clone();
            let mode = self.canvas_mode();
            let page = Picker { key: "theme-page", label: tr("Page background"), site, mode, current: Some(&theme.page), none: false };
            let picked = paint_picker(ui, &mut dialog.pickers, &page);
            if let Some(Some(paint)) = picked.change {
                commits.push(Commit::Theme(Theme { page: paint, ..theme.clone() }));
            }
            let text = Picker { key: "theme-text", label: tr("Page text"), site, mode, current: Some(&theme.text), none: false };
            let picked = paint_picker(ui, &mut dialog.pickers, &text);
            if let Some(Some(paint)) = picked.change {
                commits.push(Commit::Theme(Theme { text: paint, ..theme.clone() }));
            }
            under(ui, &dialog.error, &Field::Theme);

            ui.add_space(6.0);
            ui.heading(tr("Stylesheet"));
            let label = ui.label(tr("Stylesheet code"));
            let mut text = dialog.style.clone();
            let font = egui::TextStyle::Monospace.resolve(ui.style());
            let ink = ui.visuals().text_color();
            let mut layouter = |ui: &Ui, buf: &dyn egui::TextBuffer, _wrap: f32| {
                let job = egui::text::LayoutJob::simple(buf.as_str().to_owned(), font.clone(), ink, f32::INFINITY);
                ui.fonts_mut(|f| f.layout_job(job))
            };
            let response = ui
                .add(
                    TextEdit::multiline(&mut text)
                        .font(egui::TextStyle::Monospace)
                        .layouter(&mut layouter)
                        .desired_rows(6)
                        .desired_width(f32::INFINITY),
                )
                .labelled_by(label.id)
                .tip(tr("Stylesheet rules WebCraft keeps as written and adds to the end of style.css."));
            if response.gained_focus() {
                dialog.style_group = dialog.style_group.saturating_add(1);
            }
            if response.changed() {
                if dialog.style_group == 0 {
                    dialog.style_group = 1;
                }
                dialog.style = text.clone();
                commits.push(Commit::Style(text));
            }
            under(ui, &dialog.error, &Field::Style);

            ui.add_space(6.0);
            crate::dialog::last_row(ui, |ui| {
                if ui.button(tr("Close")).tip(tr("Closes site settings.")).clicked() {
                    close = true;
                }
            });
        });
        for commit in commits {
            self.commit_site(&mut dialog, commit);
        }
        if close {
            self.focus_pages();
            self.status = tr("Closed the site settings.").to_owned();
        } else {
            self.site_dialog = Some(dialog);
        }
    }

    /// Applies one field's change as its own command.
    fn commit_site(&mut self, dialog: &mut SiteDialog, commit: Commit) {
        let site = self.doc.site();
        let (name, lang) = (site.name.clone(), site.lang.clone());
        match commit {
            Commit::Name => {
                let command = Command::EditSite { name: dialog.name.trim().to_owned(), lang };
                self.site_change(dialog, Field::Name, None, command, tr("Renamed the site."));
            }
            Commit::Lang => {
                let command = Command::EditSite { name, lang: dialog.lang.trim().to_owned() };
                self.site_change(dialog, Field::Lang, None, command, tr("Changed the language."));
            }
            Commit::Width(id, text) => {
                let field = Field::Width(id.clone());
                match text.trim().parse::<f64>() {
                    Ok(min_width) => {
                        if self.site_change(
                            dialog,
                            field,
                            None,
                            Command::EditBreakpoint { id: id.clone(), min_width },
                            tr("Changed a breakpoint's width."),
                        ) {
                            dialog.widths.remove(&id);
                        }
                    }
                    Err(_) => dialog.error = Some((field, tr("A width is a number of pixels, like 768.").to_owned())),
                }
            }
            Commit::Remove(id) => {
                if self.site_change(
                    dialog,
                    Field::Remove(id.clone()),
                    None,
                    Command::RemoveBreakpoint { id: id.clone() },
                    tr("Removed a breakpoint."),
                ) {
                    dialog.widths.remove(&id);
                }
            }
            Commit::Colour(id, col, text) => self.commit_colour(dialog, id, col, &text),
            Commit::RemoveColour(id) => {
                let field = Field::RemoveColour(id.clone());
                if self.site_change(dialog, field, None, Command::RemoveToken { id: id.clone() }, tr("Removed a colour.")) {
                    dialog.colours.retain(|(at, _), _| *at != id);
                }
            }
            Commit::AddColour => self.add_colour(dialog),
            Commit::ColourRole(id, role) => self.designer_sets_colour_role(&id, role),
            Commit::Theme(theme) => {
                self.site_change(dialog, Field::Theme, None, Command::SetTheme { theme }, tr("Changed the page colours."));
            }
            Commit::Profile(profile) => {
                self.site_change(dialog, Field::Profile, None, Command::SetProfile { profile }, tr("Changed the site's profile."));
            }
            Commit::IslandScripts(scripts) => {
                let done = tr("Changed whether island scripts may run when served.");
                self.site_change(dialog, Field::IslandScripts, None, Command::SetIslandScripts { scripts }, done);
            }
            Commit::Sitemap(on) => {
                let done = if on { tr("The site writes a sitemap.") } else { tr("The site writes no sitemap.") };
                self.site_change(dialog, Field::Sitemap, None, Command::SetSitemap { on }, done);
            }
            Commit::AddMirror => self.add_mirror(dialog),
            Commit::ChooseMirror(id) => {
                self.status = format!("{} {}", tr("Showing the mirror"), id);
                dialog.mirror = Some(id);
            }
            Commit::EditMirror(id, mirror, done, field) => {
                let new_id = mirror.id.clone();
                if self.site_change(dialog, field, None, Command::EditMirror { id, mirror }, done) {
                    dialog.mirror = Some(new_id);
                    dialog.typed_for = None;
                    dialog.provider_labels.clear();
                }
            }
            Commit::RemoveMirror(id) => {
                if self.site_change(dialog, Field::RemoveMirror, None, Command::RemoveMirror { id }, tr("Removed a mirror.")) {
                    dialog.mirror = None;
                    dialog.typed_for = None;
                    dialog.provider_labels.clear();
                }
            }
            Commit::Canary(text) => match text.trim().parse::<u16>() {
                Ok(days) => {
                    if self.site_change(dialog, Field::Canary, None, Command::SetCanaryDays { days }, tr("Changed when the canary is called stale."))
                    {
                        dialog.canary = days.to_string();
                    }
                }
                Err(_) => dialog.error = Some((Field::Canary, tr("A whole number of days, at least 1.").to_owned())),
            },
            Commit::Style(source) => {
                let command = Command::SetStyleIsland { source, group: Some(dialog.style_group) };
                self.site_change(dialog, Field::Style, None, command, tr("Changed the stylesheet code."));
            }
            Commit::Add => {
                let id = dialog.new_id.trim().to_owned();
                let Ok(min_width) = dialog.new_width.trim().parse::<f64>() else {
                    dialog.error = Some((Field::NewWidth, tr("A width is a number of pixels, like 768.").to_owned()));
                    return;
                };
                let command = Command::AddBreakpoint { breakpoint: Breakpoint { id, min_width } };
                if self.site_change(dialog, Field::NewId, Some(Field::NewWidth), command, tr("Added a breakpoint.")) {
                    dialog.new_id.clear();
                    dialog.new_width.clear();
                }
            }
        }
    }
}

/// What the editor calls a profile.
fn profile_name(profile: Profile) -> &'static str {
    match profile {
        Profile::None => tr("None"),
        Profile::Onion => tr("Onion (Tor, no script)"),
    }
}

impl App {
    /// The profile the site holds itself to (WC-25a): a choice, the chosen profile's rules in words, and, under a profile, the links
    /// the site makes to other sites, each of which loads nothing until it is followed but which the designer should see.
    fn profile_section(&mut self, ui: &mut Ui, commits: &mut Vec<Commit>, error: &Option<(Field, String)>) {
        let site = self.doc.site();
        let chosen = site.profile;
        ui.heading(tr("Profile"));
        ui.horizontal_wrapped(|ui| {
            let group = tr("Profile choice");
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::RadioGroup);
                node.set_label(group);
            });
            for profile in Profile::ALL {
                let name = format!("{} {}", tr("Profile:"), profile_name(profile));
                if ui.radio(chosen == profile, name).tip(tr("Chooses the profile, which sets the rules the site is checked against.")).clicked()
                    && chosen != profile
                {
                    commits.push(Commit::Profile(profile));
                }
            }
        });
        under(ui, error, &Field::Profile);
        if chosen == Profile::None {
            ui.label(tr("No profile: the site is held to nothing beyond its own problems."));
            return;
        }
        ui.label(tr("The site is held to these rules. Breaking one is a problem, and the site can't be exported or served until it is mended."));
        for rule in chosen.rules() {
            ui.label(tr(rule.allows));
        }
        ui.label(tr(webcraft_model::ONION_LIMIT));
        let links = site.outside_links();
        ui.strong(tr("Links to other sites"));
        if links.is_empty() {
            ui.label(tr("No links to other sites."));
        }
        for link in links {
            let title =
                site.pages.iter().find(|p| p.slug == link.page).map(|p| if p.title.trim().is_empty() { p.slug.as_str() } else { p.title.as_str() });
            ui.label(format!("{}: {}", title.unwrap_or(link.page.as_str()), link.url));
        }
    }

    /// Whether the inline scripts of the site's HTML islands may run when `webcraft-cli serve` serves it (#85c, `docs/design.md` §29):
    /// off by default, and greyed out under the onion profile, which lets no script run.
    fn island_scripts_section(&mut self, ui: &mut Ui, commits: &mut Vec<Commit>, error: &Option<(Field, String)>) {
        let site = self.doc.site();
        let onion = site.profile == Profile::Onion;
        let mut on = !site.island_scripts.is_blocked();
        ui.heading(tr("Island scripts"));
        let changed = ui
            .add_enabled_ui(!onion, |ui| {
                ui.checkbox(&mut on, tr("Let island scripts run when served"))
                    .tip(tr("Lets the inline scripts of the site's HTML islands run when webcraft-cli serve serves it."))
                    .changed()
            })
            .inner;
        if changed && !onion {
            commits.push(Commit::IslandScripts(if on { IslandScripts::Hashed } else { IslandScripts::Blocked }));
        }
        under(ui, error, &Field::IslandScripts);
        if onion {
            ui.label(tr("The onion profile lets no script run, so there is nothing to allow."));
        } else {
            ui.label(tr("Each script is allowed by its exact text. A changed script is blocked until the site is served again."));
        }
    }

    /// Whether the site writes `sitemap.xml` (#203e, `docs/design.md` §37.4), and the sentence that says at which address, or why none
    /// is written.
    fn sitemap_section(&mut self, ui: &mut Ui, commits: &mut Vec<Commit>, error: &Option<(Field, String)>) {
        let site = self.doc.site();
        let mut on = site.sitemap;
        let address = site.published().public_address();
        ui.heading(tr("Sitemap"));
        if ui
            .checkbox(&mut on, tr("Write a sitemap"))
            .tip(tr("Writes sitemap.xml, which lists every page anyone may see, so search engines find them."))
            .changed()
        {
            commits.push(Commit::Sitemap(on));
        }
        under(ui, error, &Field::Sitemap);
        match address {
            Some(address) if on => {
                ui.label(format!("{} {}", tr("It lists every page anyone may see, at"), address));
            }
            Some(_) => {
                ui.label(tr("No sitemap is written."));
            }
            None => {
                ui.label(tr("No sitemap is written yet: the site has no public address. Give one where it is published."));
            }
        }
    }

    /// Applies a change to one field of a colour as its own command (a new id rewrites every use).
    fn commit_colour(&mut self, dialog: &mut SiteDialog, id: String, col: Col, text: &str) {
        let Some(old) = self.doc.site().tokens.iter().find(|t| t.id == id).cloned() else { return };
        let field = Field::Colour(id.clone(), col);
        let mut token = old;
        match col {
            Col::Name => token.name = text.trim().to_owned(),
            Col::Id => token.id = text.trim().to_owned(),
            Col::Light => match Colour::parse(text) {
                Ok(colour) => token.light = colour,
                Err(why) => {
                    dialog.error = Some((field, why.to_string()));
                    return;
                }
            },
            Col::Dark if text.trim().is_empty() => token.dark = None,
            Col::Dark => match Colour::parse(text) {
                Ok(colour) => token.dark = Some(colour),
                Err(why) => {
                    dialog.error = Some((field, why.to_string()));
                    return;
                }
            },
        }
        if self.site_change(dialog, field, None, Command::EditToken { id: id.clone(), token }, tr("Changed a colour.")) {
            dialog.colours.retain(|(at, _), _| *at != id);
        }
    }

    /// Adds the colour in the new colour's row.
    fn add_colour(&mut self, dialog: &mut SiteDialog) {
        let [name, id, light, dark] = dialog.new_colour.clone();
        let light = match Colour::parse(&light) {
            Ok(colour) => colour,
            Err(why) => {
                dialog.error = Some((Field::NewColour(Col::Light), why.to_string()));
                return;
            }
        };
        let dark = if dark.trim().is_empty() {
            None
        } else {
            match Colour::parse(&dark) {
                Ok(colour) => Some(colour),
                Err(why) => {
                    dialog.error = Some((Field::NewColour(Col::Dark), why.to_string()));
                    return;
                }
            }
        };
        let token = Token { id: id.trim().to_owned(), name: name.trim().to_owned(), light, dark, role: Default::default() };
        let done = self.site_apply(dialog, Field::NewColour(Col::Id), Command::AddToken { token }, tr("Added a colour."), |why| match why {
            webcraft_edit::EditError::EmptyTokenName => Field::NewColour(Col::Name),
            _ => Field::NewColour(Col::Id),
        });
        if done {
            if matches!(dialog.error, Some((Field::NewColour(_), _))) {
                dialog.error = None;
            }
            dialog.new_colour = Default::default();
        }
    }
}

impl App {
    /// The site's mirrors (WC-34b, `docs/design.md` §26): a choice of mirror, Add a mirror, and for the chosen one its id, name,
    /// profile and sign-in, and Remove. Every change is one command, so undo takes it back.
    fn mirrors_section(&mut self, ui: &mut Ui, dialog: &mut SiteDialog, commits: &mut Vec<Commit>) {
        let site = self.doc.site();
        ui.heading(tr("Mirrors"));
        ui.label(tr(
            "Other versions of this one design, each published on its own, like an onion mirror. Properties says which versions show an element.",
        ));
        let chosen = dialog.mirror.as_ref().and_then(|id| site.mirrors.iter().find(|m| m.id == *id)).or_else(|| site.mirrors.first()).cloned();
        if site.mirrors.is_empty() {
            ui.label(tr("No mirrors: the site is published as one version."));
        } else {
            ui.horizontal_wrapped(|ui| {
                let group = tr("Mirror choice");
                ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                    node.set_role(Role::RadioGroup);
                    node.set_label(group);
                });
                for mirror in &site.mirrors {
                    let on = chosen.as_ref().is_some_and(|c| c.id == mirror.id);
                    let name = format!("{} {}", tr("Mirror:"), crate::properties::mirror_label(mirror));
                    if ui.radio(on, name).tip(tr("Shows this mirror's settings below.")).clicked() && !on {
                        commits.push(Commit::ChooseMirror(mirror.id.clone()));
                    }
                }
            });
        }
        if ui
            .button(tr("Add a mirror"))
            .tip(tr("Adds another version of the site, with no profile and the site's sign-in until you change them."))
            .clicked()
        {
            commits.push(Commit::AddMirror);
        }
        under(ui, &dialog.error, &Field::AddMirror);
        let Some(mirror) = chosen else { return };
        if dialog.typed_for.as_deref() != Some(mirror.id.as_str()) {
            dialog.typed_for = Some(mirror.id.clone());
            dialog.mirror_id.clone_from(&mirror.id);
            dialog.mirror_name = mirror.name.clone().unwrap_or_default();
            dialog.mirror_address = mirror.address.clone().unwrap_or_default();
            dialog.provider_labels.clear();
        }
        let edit = |commits: &mut Vec<Commit>, new: Mirror, done: &'static str, field: Field| {
            commits.push(Commit::EditMirror(mirror.id.clone(), new, done, field));
        };

        let label = ui.label(tr("Mirror id"));
        let field = ui
            .add(TextEdit::singleline(&mut dialog.mirror_id).desired_width(160.0))
            .labelled_by(label.id)
            .tip(tr("What webcraft-cli takes after --mirror: a-z, 0-9 and -. Elements that name the old id are changed to the new one."));
        if field.lost_focus() && dialog.mirror_id.trim() != mirror.id {
            edit(commits, Mirror { id: dialog.mirror_id.trim().to_owned(), ..mirror.clone() }, tr("Changed the mirror's id."), Field::MirrorId);
        }
        under(ui, &dialog.error, &Field::MirrorId);

        let label = ui.label(tr("Mirror name"));
        let field = ui
            .add(TextEdit::singleline(&mut dialog.mirror_name).desired_width(240.0))
            .labelled_by(label.id)
            .tip(tr("The name this version goes by; empty for the site's own name."));
        let typed = dialog.mirror_name.trim();
        let name = (!typed.is_empty()).then(|| typed.to_owned());
        if field.lost_focus() && name != mirror.name {
            edit(commits, Mirror { name, ..mirror.clone() }, tr("Changed the mirror's name."), Field::MirrorName);
        }
        ui.label(tr("Empty: it goes by the site's own name."));
        under(ui, &dialog.error, &Field::MirrorName);

        let label = ui.label(tr("Mirror address"));
        let field = ui
            .add(TextEdit::singleline(&mut dialog.mirror_address).desired_width(320.0))
            .labelled_by(label.id)
            .tip(tr("Where people see this version, such as its onion address. Its sitemap's addresses start with it."));
        let typed = dialog.mirror_address.trim();
        let address = (!typed.is_empty()).then(|| typed.to_owned());
        if field.lost_focus() && address != mirror.address {
            edit(commits, Mirror { address, ..mirror.clone() }, tr("Changed the mirror's address."), Field::MirrorAddress);
        }
        ui.label(tr("Empty: this version has no address, and no sitemap is written for it."));
        under(ui, &dialog.error, &Field::MirrorAddress);

        ui.horizontal_wrapped(|ui| {
            let group = tr("Mirror profile choice");
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::RadioGroup);
                node.set_label(group);
            });
            for profile in Profile::ALL {
                let name = format!("{} {}", tr("Mirror profile:"), profile_name(profile));
                if ui
                    .radio(mirror.profile == profile, name)
                    .tip(tr("Chooses the rules this version is checked against, whatever the site's are."))
                    .clicked()
                    && mirror.profile != profile
                {
                    edit(commits, Mirror { profile, ..mirror.clone() }, tr("Changed the mirror's profile."), Field::MirrorProfile);
                }
            }
        });
        under(ui, &dialog.error, &Field::MirrorProfile);
        if mirror.profile == Profile::None {
            ui.label(tr("No profile: this version is held to nothing beyond its own problems."));
        } else {
            ui.label(tr("This version is held to these rules, and can't be exported or served until it keeps them."));
            for rule in mirror.profile.rules() {
                ui.label(tr(rule.allows));
            }
        }

        self.mirror_sign_in(ui, dialog, &mirror, commits);

        if ui
            .button(tr("Remove this mirror"))
            .tip(tr("Takes this version away. Elements that named it are shown on the versions they name besides."))
            .clicked()
        {
            commits.push(Commit::RemoveMirror(mirror.id.clone()));
        }
        under(ui, &dialog.error, &Field::RemoveMirror);
    }

    /// The chosen mirror's sign-in: the site's, or its own list, each way with its label, kind and Remove.
    fn mirror_sign_in(&self, ui: &mut Ui, dialog: &mut SiteDialog, mirror: &Mirror, commits: &mut Vec<Commit>) {
        let edit = |commits: &mut Vec<Commit>, sign_in: Option<Vec<Provider>>, done: &'static str| {
            commits.push(Commit::EditMirror(mirror.id.clone(), Mirror { sign_in, ..mirror.clone() }, done, Field::MirrorSignIn));
        };
        ui.horizontal_wrapped(|ui| {
            let group = tr("Mirror sign-in");
            ui.ctx().accesskit_node_builder(ui.unique_id(), |node| {
                node.set_role(Role::RadioGroup);
                node.set_label(group);
            });
            let own = mirror.sign_in.is_some();
            if ui.radio(!own, tr("Sign-in: the site's")).tip(tr("People sign in to this version as they do to the site.")).clicked() && own {
                edit(commits, None, tr("This mirror now signs people in as the site does."));
            }
            if ui.radio(own, tr("Sign-in: its own")).tip(tr("This version has its own ways to sign in, or none.")).clicked() && !own {
                edit(commits, Some(Vec::new()), tr("This mirror now has its own ways to sign in."));
            }
        });
        let Some(providers) = &mirror.sign_in else {
            under(ui, &dialog.error, &Field::MirrorSignIn);
            return;
        };
        if providers.is_empty() {
            ui.label(tr("No way to sign in: no one can sign in on this version."));
        }
        let kinds = crate::signin::kind_words();
        for (at, provider) in providers.iter().enumerate() {
            let set = |commits: &mut Vec<Commit>, new: Provider, done: &'static str| {
                let mut list = providers.clone();
                if let Some(slot) = list.get_mut(at) {
                    *slot = new;
                }
                edit(commits, Some(list), done);
            };
            ui.horizontal_wrapped(|ui| {
                let label = ui.label(format!("{} ({})", tr("Label"), provider.id));
                let typed = dialog.provider_labels.entry(provider.id.clone()).or_insert_with(|| provider.label.clone());
                let field = ui.add(TextEdit::singleline(typed).desired_width(180.0)).labelled_by(label.id).tip(tr("What people see, like Sign in."));
                if field.lost_focus() && typed.trim() != provider.label {
                    set(commits, Provider { label: typed.trim().to_owned(), ..provider.clone() }, tr("Changed a way to sign in."));
                }
                let list = crate::pick::entries(&kinds);
                let kind_label = format!("{} ({})", tr("Kind"), provider.id);
                let (response, picked) =
                    crate::pick::Pick::new(("webcraft-signin-kind", &provider.id), kind_label, &list, crate::signin::kind_index(&provider.kind))
                        .show(ui);
                let _ = response.tip(tr("How people sign in this way."));
                if let Some(selected) = picked {
                    set(
                        commits,
                        Provider { kind: crate::signin::kind_of(selected, &provider.kind), ..provider.clone() },
                        tr("Changed a way to sign in."),
                    );
                }
                if ui
                    .button(format!("{} ({})", tr("Remove way to sign in"), provider.id))
                    .tip(tr("Takes this way to sign in away from this version."))
                    .clicked()
                {
                    let mut list = providers.clone();
                    list.remove(at);
                    edit(commits, Some(list), tr("Removed a way to sign in from the mirror."));
                }
            });
            if let ProviderKind::OpenId { issuer } = &provider.kind {
                ui.label(format!("{} {}", tr("Issuer:"), issuer));
            }
        }
        if ui.button(tr("Add a way to sign in")).tip(tr("Adds accounts on this version (name and password), or n3xu5 when it has those.")).clicked() {
            let mut list = providers.clone();
            list.push(new_provider(providers));
            edit(commits, Some(list), tr("Added a way to sign in to the mirror."));
        }
        under(ui, &dialog.error, &Field::MirrorSignIn);
    }

    /// Adds a mirror with the first free id of `mirror`, `mirror-2` and on, and chooses it.
    fn add_mirror(&mut self, dialog: &mut SiteDialog) {
        let site = self.doc.site();
        let taken = |id: &str| id == webcraft_model::MAIN || site.mirrors.iter().any(|m| m.id == id);
        let id = first_free(NEW_MIRROR_ID, taken);
        let mirror = Mirror { id: id.clone(), name: None, profile: Profile::None, sign_in: None, address: None };
        if self.site_change(dialog, Field::AddMirror, None, Command::AddMirror { mirror }, tr("Added a mirror.")) {
            dialog.mirror = Some(id);
        }
    }
}

/// The id a new mirror starts with, numbered when it is taken: an id, as `--mirror` takes it, never translated.
const NEW_MIRROR_ID: &str = "mirror";

/// A new way to sign in for a mirror's own list: accounts on the site when it has none, else n3xu5, with an id the list hasn't used.
fn new_provider(providers: &[Provider]) -> Provider {
    let local = !providers.iter().any(Provider::is_local);
    let (base, kind, label) = if local {
        ("accounts", ProviderKind::Local { sign_up: Default::default() }, tr("Sign in"))
    } else {
        ("n3xu5", ProviderKind::N3xu5, tr("Sign in with n3xu5"))
    };
    let id = first_free(base, |id| providers.iter().any(|p| p.id == id));
    Provider { id, kind, label: label.to_owned() }
}

/// `base`, or `base-2`, `base-3` and on: the first that isn't `taken`.
fn first_free(base: &str, taken: impl Fn(&str) -> bool) -> String {
    (1..).map(|n: usize| if n == 1 { base.to_owned() } else { format!("{base}-{n}") }).find(|id| !taken(id)).unwrap_or_default()
}

/// What a field of the dialog asks to apply.
enum Commit {
    Name,
    Lang,
    Width(String, String),
    Remove(String),
    Add,
    /// A colour's field and what was typed in it.
    Colour(String, Col, String),
    RemoveColour(String),
    AddColour,
    /// Who may change a colour: the designer's choice.
    ColourRole(String, webcraft_model::Role),
    Theme(Theme),
    /// The profile the site holds itself to.
    Profile(Profile),
    /// Whether island scripts may run when the site is served (#85c).
    IslandScripts(IslandScripts),
    /// Whether the site writes a sitemap (#203e).
    Sitemap(bool),
    /// What was typed in the Canary field.
    Canary(String),
    /// The stylesheet code field.
    Style(String),
    /// Add a mirror with an id no other version has.
    AddMirror,
    /// Choose the mirror the group shows.
    ChooseMirror(String),
    /// Replace the mirror `.0` with `.1`; `.2` says it in the status line, and a refusal goes under `.3`.
    EditMirror(String, Mirror, &'static str, Field),
    RemoveMirror(String),
}

/// The refusal under `field`, if the last one is about it.
fn under(ui: &mut Ui, error: &Option<(Field, String)>, field: &Field) {
    if let Some((at, why)) = error
        && at == field
    {
        ui.label(RichText::new(why.as_str()).color(ui.visuals().error_fg_color));
    }
}
