//! Applying a command: every check first, then the change, then the undo step.

use webcraft_export::MAX_DEPTH;
use webcraft_model::{
    CodeError, Element, Layout, Length, NodeKind, Paint, PaintPlace, Rect, Response, ReviewError, Site, Tag, Token, backend_ok, code_ok, content_ok,
    drawing_ok, font_ok, forms_ok, island_source_error, page_code_error, paints, rect_ok, review_ok, style_island_error, style_island_ok,
    third_party_count, tokens_ok, type_ok, valid_slug as model_slug, video_ok,
};
use webcraft_reflow::{Item, Proposal};

use crate::command::Command;
use crate::path::{at, children_of, children_of_mut, missing, slot_mut};
use crate::{Document, EditError, ElementPath};

/// The kind of a typing command, for merging.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Text,
    Name,
    Drawn,
    Island,
    /// A page's code; its typing's path is the page's index alone.
    PageCode,
    /// The site's stylesheet code. Its path is empty.
    Style,
}

/// A typing command that the next one may merge with: its kind, its path and its group.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Typing {
    pub(crate) kind: Kind,
    pub(crate) path: ElementPath,
    pub(crate) group: u64,
}

impl Document {
    /// Applies a command to the open page, or refuses it and changes nothing.
    ///
    /// On success the document is dirty and its revision goes up. Unless the command merges with
    /// the one before (a `SetText`, `SetName`, `SetDrawn`, `SetIsland` or `SetPageCode` with the same group, path and kind), a snapshot of
    /// the site is kept first, so one undo step takes back one command.
    pub fn apply(&mut self, command: Command) -> Result<(), EditError> {
        // Another party comes into a site only by the designer's own command from the window: judged first, before any
        // other refusal can say anything else.
        designers_only(&command)?;
        // What a component may reach is the designer's to grant, whatever else is wrong with the command.
        grants_designers_only(&command)?;
        validate(self, &command)?;
        // Who may change what, once the site is handed over; with it off, nothing here refuses.
        crate::roles::allowed(self, &command)?;
        let typing = typing_of(&command);
        // A change of roles or of the handover while the site is, or becomes, handed over is a
        // barrier: undo and redo can't cross it, so nobody can undo the designer's say-so.
        let barrier = matches!(
            command,
            Command::SetRole { .. }
                | Command::SetTokenRole { .. }
                | Command::SetHandover { .. }
                | Command::SetDesigner { .. }
                | Command::SetHandoverNote { .. }
        );
        let was_handed_over = self.site.handover;
        let merge = typing.is_some() && typing == self.typed;
        let before = self.snapshot();
        let third_before = third_party_count(&self.site);
        let designer_added = matches!(&command, Command::AddThirdParty { designer, .. } if *designer);
        // The rule for drawn elements has one function, in the model. It runs on what the command
        // made, so no command, whatever it carries, can leave a site that a file would refuse.
        // The same for tokens: no command can leave a paint naming a colour the site doesn't have.
        // The parts that pages share are kept the same first, so that the rest is judged of every page they stand on.
        let was = webcraft_model::parts(&self.site);
        let adds = matches!(command, Command::Add { .. } | Command::AddPage { .. } | Command::AddThirdParty { .. });
        let done = perform(self, command)
            .and_then(|()| {
                webcraft_model::keep_parts(&mut self.site, &was, adds);
                webcraft_model::parts_ok(&self.site).map_err(EditError::Part)
            })
            .and_then(|()| drawing_ok(&self.site).map_err(EditError::Drawing))
            .and_then(|()| tokens_ok(&self.site).map_err(EditError::from))
            // And the same for what each element may hold: no command can leave a `div` in a `p`.
            .and_then(|()| content_ok(&self.site).map_err(EditError::Content))
            // And for code: no command can leave an island holding children, or source over the cap.
            .and_then(|()| code_ok(&self.site).map_err(EditError::Code))
            .and_then(|()| style_island_ok(&self.site).map_err(EditError::Style))
            // And for fonts and text: no command can leave an element naming a font the site
            // doesn't have, a weight out of range, or a font with a colour's id.
            .and_then(|()| type_ok(&self.site).map_err(EditError::from))
            // And for review marks: no command can leave a mark with a bad id or an id used twice on a page.
            .and_then(|()| review_ok(&self.site).map_err(EditError::Review))
            // And for videos: no command can leave one whose id, title or poster the model refuses.
            .and_then(|()| video_ok(&self.site).map_err(EditError::Video))
            // And for Markdown: no command can leave one longer than an element holds.
            .and_then(|()| webcraft_model::markdown_ok(&self.site).map_err(EditError::Markdown))
            // And for audio and video: no command can leave one whose files, tracks or transcript the model refuses.
            .and_then(|()| webcraft_model::media_ok(&self.site).map_err(|e| EditError::Media(e.to_string())))
            // And for carousels: no command can leave one with no label, or fewer than two or more than thirty slides.
            .and_then(|()| webcraft_model::carousel_ok(&self.site).map_err(EditError::Carousel))
            // And for forms: no command can leave a label pointing at nothing, an id used twice or a name a form can't send.
            .and_then(|()| forms_ok(&self.site).map_err(EditError::Form))
            // And for the backend: no command can leave a node wired to a kind it can't fill, a loop that isn't a forEach, a
            // collection a node still uses, or a form naming a flow that isn't there.
            .and_then(|()| backend_ok(&self.site).map_err(EditError::Backend))
            // And for the canary's age: no command can leave a number of days below 1.
            .and_then(|()| webcraft_model::site_canary_ok(&self.site).map_err(|e| EditError::Canary(e.to_string())))
            // And for mirrors: no command can leave two with one id, or an element shown on one the site doesn't have.
            .and_then(|()| webcraft_model::mirrors_ok(&self.site).map_err(|e| EditError::Mirror(e.to_string())))
            // And the one gate: whatever the command is, the site doesn't end up holding more third-party elements than
            // it did, unless it was the designer's own `AddThirdParty`, which adds exactly one. Removing one is always
            // allowed.
            .and_then(|()| third_party_gate(third_before, third_party_count(&self.site), designer_added));
        if let Err(err) = done {
            // Checks run first, so a failure in `perform` should not happen; the one above can, for
            // an element that brings its own drawing. Either way nothing is left half changed.
            self.put(before);
            return Err(err);
        }
        if barrier && (was_handed_over || self.site.handover) {
            self.undo.clear();
        } else if !merge {
            self.push_undo(before);
        }
        self.redo.clear();
        self.typed = typing;
        self.changed();
        Ok(())
    }
}

/// The sentence for a third-party element that came by any road but the designer's confirmation in the window.
pub(crate) const THIRD_PARTY_IS_THE_WINDOWS: &str = "Third-party features are added in WebCraft's window";

/// Refuses, before anything else is looked at, what only the designer at the window may give: `AddThirdParty` and
/// `SetVideo` without `designer` (the flag is never read from JSON), and a `SetTag` that would make a video.
fn designers_only(command: &Command) -> Result<(), EditError> {
    let refused = match command {
        Command::AddThirdParty { designer, .. } | Command::SetVideo { designer, .. } => !*designer,
        Command::SetTag { tag, .. } => matches!(tag, Tag::Video { .. }),
        _ => false,
    };
    if refused { Err(EditError::ThirdParty(THIRD_PARTY_IS_THE_WINDOWS.to_owned())) } else { Ok(()) }
}

/// The sentence for a grant that came by any road but the designer's own command from the window.
pub(crate) const GRANTS_ARE_THE_DESIGNERS: &str = "What a component may reach can only be granted by the designer, in WebCraft's window; an agent can add a component, and the designer decides what it may do";

/// Refuses `SetGrants` without `designer` (the flag is never read from JSON), before anything else is looked at.
fn grants_designers_only(command: &Command) -> Result<(), EditError> {
    match command {
        Command::SetGrants { designer: false, .. } => Err(EditError::Protected(GRANTS_ARE_THE_DESIGNERS.to_owned())),
        _ => Ok(()),
    }
}

/// `Ok` when a command that took the site from `before` to `after` third-party elements was allowed to: it added none, or it
/// was the designer's `AddThirdParty` and added one.
fn third_party_gate(before: usize, after: usize, designer_added: bool) -> Result<(), EditError> {
    let allowed = if designer_added { after == before.saturating_add(1) } else { after <= before };
    if allowed { Ok(()) } else { Err(EditError::ThirdParty(THIRD_PARTY_IS_THE_WINDOWS.to_owned())) }
}

fn typing_of(command: &Command) -> Option<Typing> {
    match command {
        Command::SetText { path, group: Some(group), .. } => Some(Typing { kind: Kind::Text, path: path.clone(), group: *group }),
        Command::SetName { path, group: Some(group), .. } => Some(Typing { kind: Kind::Name, path: path.clone(), group: *group }),
        Command::SetDrawn { path, group: Some(group), .. } => Some(Typing { kind: Kind::Drawn, path: path.clone(), group: *group }),
        Command::SetIsland { path, group: Some(group), .. } => Some(Typing { kind: Kind::Island, path: path.clone(), group: *group }),
        Command::SetPageCode { page, group: Some(group), .. } => Some(Typing { kind: Kind::PageCode, path: vec![*page], group: *group }),
        Command::SetStyleIsland { group: Some(group), .. } => Some(Typing { kind: Kind::Style, path: Vec::new(), group: *group }),
        _ => None,
    }
}

/// Every check a command can fail. Nothing is changed here.
fn validate(doc: &Document, command: &Command) -> Result<(), EditError> {
    if crate::backend::is_backend(command) {
        return crate::backend::validate(doc, command);
    }
    match command {
        Command::Add { parent, index, .. } => {
            let children = children_of(doc.body()?, parent).ok_or_else(|| missing(parent))?;
            position(*index, children.len())
        }
        Command::AddThirdParty { parent, index, element, .. } => {
            if !matches!(element.tag, Tag::Video { .. }) {
                return Err(EditError::ThirdParty("Only a video is added as a third-party feature".to_owned()));
            }
            let children = children_of(doc.body()?, parent).ok_or_else(|| missing(parent))?;
            position(*index, children.len())
        }
        Command::SetVideo { path, .. } => {
            let el = at(doc.body()?, path).ok_or_else(|| missing(path))?;
            if matches!(el.tag, Tag::Video { .. }) { Ok(()) } else { Err(EditError::NotAVideo(path.clone())) }
        }
        Command::Delete { path }
        | Command::Duplicate { path }
        | Command::SetTag { path, .. }
        | Command::SetName { path, .. }
        | Command::SetText { path, .. }
        | Command::SetWidth { path, .. }
        | Command::SetHeight { path, .. }
        | Command::SetStyle { path, .. } => element_exists(doc, path),
        Command::SetIsland { path, source, .. } => {
            let el = at(doc.body()?, path).ok_or_else(|| missing(path))?;
            if !matches!(el.tag, Tag::Island { .. }) {
                return Err(EditError::NotAnIsland(path.clone()));
            }
            match island_source_error(source) {
                Some(why) => Err(EditError::Code(code_error(doc, el, why))),
                None => Ok(()),
            }
        }
        Command::SetPageCode { page, code, .. } => {
            page_exists(&doc.site, *page)?;
            match code.as_ref().and_then(page_code_error) {
                Some(why) => Err(EditError::Code(CodeError {
                    page: doc.site.pages.get(*page).map(|p| p.slug.clone()).unwrap_or_default(),
                    element: String::new(),
                    why,
                })),
                None => Ok(()),
            }
        }
        Command::Move { path, parent, index } => {
            element_exists(doc, path)?;
            if parent.starts_with(path) {
                return Err(EditError::MoveIntoItself);
            }
            let children = children_of(doc.body()?, parent).ok_or_else(|| missing(parent))?;
            // The element leaves its old place first, so a parent that is that same list has one
            // child fewer by the time `index` is used.
            let (_, old_parents) = path.split_last().ok_or(EditError::BodyPath)?;
            let leaves = usize::from(parent.as_slice() == old_parents);
            position(*index, children.len().saturating_sub(leaves))
        }
        Command::SetLayout { path, layout } => {
            element_exists(doc, path)?;
            if *layout == Layout::Free { Err(EditError::FreeNeedsRects) } else { Ok(()) }
        }
        Command::SetOverride { path, breakpoint, overrides } => {
            element_exists(doc, path)?;
            breakpoint_exists(&doc.site, breakpoint)?;
            let layout = overrides.as_ref().and_then(|o| o.layout.as_ref());
            if layout == Some(&Layout::Free) {
                return Err(EditError::FreeAtBreakpoint);
            }
            let free = at(doc.body()?, path).is_some_and(|el| el.layout == Layout::Free);
            if free && layout.is_some() { Err(EditError::DrawingAtBreakpoint(breakpoint.clone())) } else { Ok(()) }
        }
        Command::Unlayout { path, rects } => {
            let el = at(doc.body()?, path).ok_or_else(|| missing(path))?;
            if let Some((breakpoint, _)) = el.at.iter().find(|(_, o)| o.layout.is_some()) {
                return Err(EditError::HasLayoutOverrides(breakpoint.clone()));
            }
            if rects.len() != el.children.len() {
                return Err(EditError::WrongCount { expected: el.children.len(), got: rects.len() });
            }
            if rects.iter().all(rect_ok) { Ok(()) } else { Err(EditError::BadRect) }
        }
        Command::SetDrawn { path, rect, .. } => {
            element_exists(doc, path)?;
            let (_, parent) = path.split_last().ok_or(EditError::BodyPath)?;
            drawing_rect(doc, parent, rect)
        }
        Command::Draw { parent, rect } => drawing_rect(doc, parent, rect),
        Command::ApplyProposal { path, proposal } => {
            let el = at(doc.body()?, path).ok_or_else(|| missing(path))?;
            if el.layout != Layout::Free {
                return Err(EditError::NotDrawn);
            }
            let mut seen = vec![false; el.children.len()];
            proposal_uses(proposal, &mut seen, 0)?;
            if seen.iter().all(|used| *used) { Ok(()) } else { Err(EditError::StaleProposal) }
        }
        Command::AddPage { index, page } => {
            position(*index, doc.site.pages.len())?;
            slug_free(&doc.site, &page.slug, None)
        }
        Command::EditPage { index, slug, .. } => {
            page_exists(&doc.site, *index)?;
            slug_free(&doc.site, slug, Some(*index))
        }
        Command::RemovePage { index } => {
            page_exists(&doc.site, *index)?;
            if doc.site.pages.len() <= 1 {
                return Err(EditError::LastPage);
            }
            let slug = doc.site.pages.get(*index).map(|p| p.slug.clone()).unwrap_or_default();
            match first_link_to(&doc.site, &slug, *index) {
                Some((element, from)) => Err(EditError::Linked { page: slug, element, from }),
                None => Ok(()),
            }
        }
        Command::MovePage { from, to } => {
            page_exists(&doc.site, *from)?;
            page_exists(&doc.site, *to)
        }
        Command::AddBreakpoint { breakpoint } => {
            if !valid_slug(&breakpoint.id) {
                return Err(EditError::BadBreakpointId(breakpoint.id.clone()));
            }
            if doc.site.breakpoints.iter().any(|b| b.id == breakpoint.id) {
                return Err(EditError::BreakpointExists(breakpoint.id.clone()));
            }
            width_ok(breakpoint.min_width)
        }
        Command::EditBreakpoint { id, min_width } => {
            breakpoint_exists(&doc.site, id)?;
            width_ok(*min_width)
        }
        Command::EditSite { name, lang } => {
            if name.trim().is_empty() {
                return Err(EditError::EmptySiteName);
            }
            if !valid_language(lang) {
                return Err(EditError::BadLanguage(lang.clone()));
            }
            Ok(())
        }
        Command::AddToken { token } => {
            token_ok(token)?;
            if doc.site.tokens.iter().any(|t| t.id == token.id) { Err(EditError::TokenExists(token.id.clone())) } else { Ok(()) }
        }
        Command::EditToken { id, token } => {
            token_exists(&doc.site, id)?;
            token_ok(token)?;
            if token.id != *id && doc.site.tokens.iter().any(|t| t.id == token.id) { Err(EditError::TokenExists(token.id.clone())) } else { Ok(()) }
        }
        Command::RemoveToken { id } => {
            token_exists(&doc.site, id)?;
            match first_token_user(&doc.site, id) {
                Some((element, page)) => Err(EditError::TokenUsed { token: id.clone(), element, page }),
                None => Ok(()),
            }
        }
        Command::AddFont { font } => {
            font_ok(font)?;
            id_free(&doc.site, &font.id, None)
        }
        Command::EditFont { id, font } => {
            font_exists(&doc.site, id)?;
            font_ok(font)?;
            id_free(&doc.site, &font.id, Some(id))
        }
        Command::RemoveFont { id } => {
            font_exists(&doc.site, id)?;
            match first_font_user(&doc.site, id) {
                Some((element, page)) => Err(EditError::FontUsed { font: id.clone(), element, page }),
                None => Ok(()),
            }
        }
        // Paints naming a colour the site doesn't have, and a font, a value or a key that breaks the
        // rule, are refused after the change, for every command.
        Command::SetTheme { .. } | Command::SetProfile { .. } | Command::SetIslandScripts { .. } | Command::SetSitemap { .. } => Ok(()),
        // The whole list is judged after the change, for every command.
        Command::AddMirror { .. } => Ok(()),
        Command::EditMirror { id, .. } => mirror_at(&doc.site, id).map(|_| ()),
        Command::RemoveMirror { id } => {
            mirror_at(&doc.site, id)?;
            match only_shown_on(&doc.site, id) {
                Some((element, page)) => Err(EditError::Mirror(format!(
                    "the element {element:?} on page {page:?} is shown only on the mirror {id:?}; delete it, or show it elsewhere, first"
                ))),
                None => Ok(()),
            }
        }
        Command::SetShownOn { path, .. } => element_exists(doc, path),
        Command::SetPart { path, part } => {
            let el = at(doc.body()?, path).ok_or_else(|| missing(path))?;
            // The rest of the rule is judged after the change, for every command.
            match part.as_ref().and_then(|name| Some((name, webcraft_model::parts(&doc.site).remove(name)?))) {
                Some((name, there)) if !there.same(&Element { part: Some(name.clone()), ..el.clone() }) => {
                    Err(EditError::Part(format!("the site has a part {name:?} already, and it isn't the same as this: choose another name")))
                }
                _ => Ok(()),
            }
        }
        Command::SetCanaryDays { days } => webcraft_model::canary_days_ok(*days).map_err(|e| EditError::Canary(e.to_string())),
        Command::SetStyleIsland { source, .. } => match style_island_error(source) {
            Some(why) => Err(EditError::Style(why)),
            None => Ok(()),
        },
        Command::SetReviewMark { path, mark } => {
            let el = at(doc.body()?, path).ok_or_else(|| missing(path))?;
            match mark.as_ref().and_then(webcraft_model::ReviewMark::error) {
                Some(why) => Err(EditError::Review(ReviewError {
                    page: doc.site.pages.get(doc.page).map(|p| p.slug.clone()).unwrap_or_default(),
                    element: el.name.clone(),
                    why,
                })),
                None => Ok(()),
            }
        }
        Command::SetRole { path, .. } => element_exists(doc, path),
        Command::SetTokenRole { id, .. } => token_exists(&doc.site, id),
        Command::SetHandover { .. } => Ok(()),
        Command::SetDesigner { who: Some(who), .. } => webcraft_model::designer_ok(who).map_err(|e| EditError::Handover(e.to_string())),
        Command::SetHandoverNote { note: Some(note), .. } => webcraft_model::handover_note_ok(note).map_err(|e| EditError::Handover(e.to_string())),
        Command::SetDesigner { who: None, .. } | Command::SetHandoverNote { note: None, .. } => Ok(()),
        Command::RemoveBreakpoint { id } => {
            breakpoint_exists(&doc.site, id)?;
            match first_override(&doc.site, id) {
                Some((element, page)) => Err(EditError::Overridden { breakpoint: id.clone(), element, page }),
                None => Ok(()),
            }
        }
        // The backend's commands were judged above, by `backend::validate`.
        Command::AddCollection { .. }
        | Command::RenameCollection { .. }
        | Command::RemoveCollection { .. }
        | Command::AddField { .. }
        | Command::RenameField { .. }
        | Command::RemoveField { .. }
        | Command::AddFlow { .. }
        | Command::RenameFlow { .. }
        | Command::RemoveFlow { .. }
        | Command::AddNode { .. }
        | Command::RenameNode { .. }
        | Command::RemoveNode { .. }
        | Command::WireInput { .. }
        | Command::SetNext { .. }
        | Command::SetStart { .. }
        | Command::SetField { .. }
        | Command::SetTrigger { .. }
        | Command::SetNodeKind { .. }
        | Command::SetComponent { .. }
        | Command::SetGrants { .. }
        | Command::InsertNode { .. }
        | Command::LiftNode { .. }
        | Command::MoveNode { .. }
        | Command::SealForm { .. }
        | Command::AddProvider { .. }
        | Command::RemoveProvider { .. }
        | Command::SetProvider { .. }
        | Command::AddRole { .. }
        | Command::RemoveRole { .. }
        | Command::RenameRole { .. }
        | Command::KeepRoleApart { .. }
        | Command::SetFlowAccess { .. }
        | Command::SetPageAccess { .. }
        | Command::SetPageInputs { .. }
        | Command::SetPageItem { .. }
        | Command::SetPageFeed { .. }
        | Command::SetShownTo { .. }
        | Command::AddService { .. }
        | Command::RemoveService { .. }
        | Command::RenameService { .. }
        | Command::MoveToService { .. }
        | Command::SetFront { .. } => Ok(()),
    }
}

/// The change itself. Called only after `validate` has passed; it still checks each index it
/// uses, so it never panics.
fn perform(doc: &mut Document, command: Command) -> Result<(), EditError> {
    if crate::backend::is_backend(&command) {
        return crate::backend::perform(doc, command);
    }
    match command {
        Command::AddThirdParty { parent, index, element, .. } => return perform(doc, Command::Add { parent, index, element }),
        Command::SetVideo { path, host, id, title, poster, load, .. } => {
            doc.element_mut(&path)?.tag = Tag::Video { host, id, title, poster, load };
        }
        Command::Add { parent, index, mut element } => {
            let free = is_free(doc.body()?, &parent);
            let children = children_of_mut(doc.body_mut()?, &parent).ok_or_else(|| missing(&parent))?;
            position(index, children.len())?;
            // An element arriving in a drawing is drawn below its lowest sibling; anywhere else it isn't drawn.
            element.drawn = free.then(|| next_drawn_rect(children, 160.0, 48.0));
            children.insert(index, element);
            let mut path = parent;
            path.push(index);
            doc.selection = Some(path);
        }
        Command::Delete { path } => {
            let (children, index) = slot_mut(doc.body_mut()?, &path).ok_or_else(|| missing(&path))?;
            children.remove(index);
            doc.selection = parent_of(&path);
        }
        Command::Duplicate { path } => {
            let free = parent_of(&path).is_some_and(|parent| is_free(doc.body().map_or(&[], Vec::as_slice), &parent));
            let (children, index) = slot_mut(doc.body_mut()?, &path).ok_or_else(|| missing(&path))?;
            let mut copy = children.get(index).cloned().ok_or_else(|| missing(&path))?;
            // In a drawing the copy keeps the original's size and is drawn below the lowest sibling.
            copy.drawn = free.then(|| {
                let (w, h) = copy.drawn.as_ref().map_or((160.0, 48.0), |r| (r.w, r.h));
                next_drawn_rect(children, w, h)
            });
            children.insert(index.saturating_add(1), copy);
            let mut copy_path = path;
            if let Some(last) = copy_path.last_mut() {
                *last = last.saturating_add(1);
            }
            doc.selection = Some(copy_path);
        }
        Command::Move { path, parent, index } => {
            let (old, old_index) = slot_mut(doc.body_mut()?, &path).ok_or_else(|| missing(&path))?;
            let mut moved = old.remove(old_index);
            let mut target = after_removal(&parent, &path);
            let free = is_free(doc.body()?, &target);
            let children = children_of_mut(doc.body_mut()?, &target).ok_or_else(|| missing(&parent))?;
            position(index, children.len())?;
            // Moving within one parent keeps the drawing. Arriving in a drawing from elsewhere draws
            // the element below its lowest sibling; leaving one drops its rectangle.
            if parent_of(&path).unwrap_or_default() != parent {
                moved.drawn = free.then(|| next_drawn_rect(children, 160.0, 48.0));
            }
            children.insert(index, moved);
            target.push(index);
            doc.selection = Some(target);
        }
        Command::SetTag { path, tag } => {
            doc.element_mut(&path)?.tag = tag;
        }
        Command::SetName { path, name, .. } => {
            doc.element_mut(&path)?.name = name;
        }
        Command::SetText { path, text, .. } => {
            doc.element_mut(&path)?.text = text;
        }
        Command::SetIsland { path, source, .. } => {
            let el = doc.element_mut(&path)?;
            if let Tag::Island { source: held, .. } = &mut el.tag {
                *held = source;
            }
        }
        Command::SetPageCode { page, code, .. } => {
            doc.site.pages.get_mut(page).ok_or(EditError::NoPage(page))?.code = code;
        }
        Command::SetLayout { path, layout } => {
            let el = doc.element_mut(&path)?;
            // From a drawing to anything else, the children stop being drawn.
            if el.layout == Layout::Free {
                el.children.iter_mut().for_each(|child| child.drawn = None);
            }
            el.layout = layout;
        }
        Command::Unlayout { path, rects } => {
            let el = doc.element_mut(&path)?;
            el.layout = Layout::Free;
            for (child, rect) in el.children.iter_mut().zip(rects) {
                child.drawn = Some(rect);
            }
        }
        Command::SetDrawn { path, rect, .. } => {
            doc.element_mut(&path)?.drawn = Some(rect);
        }
        Command::Draw { parent, rect } => {
            let el = doc.element_mut(&parent)?;
            let name = first_free_name("Box", &el.children);
            let mut drawn = Element::new(Tag::Div, name);
            drawn.drawn = Some(rect);
            el.children.push(drawn);
            let mut path = parent;
            path.push(el.children.len().saturating_sub(1));
            doc.selection = Some(path);
        }
        Command::ApplyProposal { path, proposal } => {
            let el = doc.element_mut(&path)?;
            let mut pool: Vec<Option<Element>> = std::mem::take(&mut el.children).into_iter().map(Some).collect();
            el.children = rebuild(&proposal.items, &mut pool)?;
            el.layout = proposal.layout;
            doc.selection = Some(path);
        }
        Command::SetWidth { path, length } => {
            doc.element_mut(&path)?.width = length;
        }
        Command::SetHeight { path, length } => {
            doc.element_mut(&path)?.height = length;
        }
        Command::SetStyle { path, style } => {
            doc.element_mut(&path)?.style = style;
        }
        Command::SetOverride { path, breakpoint, overrides } => {
            let element = doc.element_mut(&path)?;
            match overrides {
                Some(overrides) => {
                    element.at.insert(breakpoint, overrides);
                }
                None => {
                    element.at.remove(&breakpoint);
                }
            }
        }
        Command::AddPage { index, page } => {
            position(index, doc.site.pages.len())?;
            doc.site.pages.insert(index, page);
            if index <= doc.page {
                doc.page = doc.page.saturating_add(1);
            }
        }
        Command::EditPage { index, slug, title } => {
            let page = doc.site.pages.get_mut(index).ok_or(EditError::NoPage(index))?;
            let old = std::mem::replace(&mut page.slug, slug.clone());
            page.title = title;
            // Links to the page, and the flows that answer with it, follow it to its new name, in the same undo step.
            if old != slug {
                for page in &mut doc.site.pages {
                    relink(&mut page.body, &old, &slug, 1);
                }
                for node in doc.site.backend.flows.iter_mut().flat_map(|f| &mut f.nodes) {
                    if let NodeKind::Respond { response: Response::Page { page, .. } } = &mut node.kind
                        && *page == old
                    {
                        page.clone_from(&slug);
                    }
                }
            }
        }
        Command::RemovePage { index } => {
            page_exists(&doc.site, index)?;
            doc.site.pages.remove(index);
            match index.cmp(&doc.page) {
                std::cmp::Ordering::Less => doc.page = doc.page.saturating_sub(1),
                std::cmp::Ordering::Equal => {
                    // The page before the removed one opens, or the first page if there is none.
                    doc.page = index.saturating_sub(1);
                    doc.selection = None;
                }
                std::cmp::Ordering::Greater => {}
            }
        }
        Command::MovePage { from, to } => {
            page_exists(&doc.site, from)?;
            page_exists(&doc.site, to)?;
            let page = doc.site.pages.remove(from);
            doc.site.pages.insert(to, page);
            doc.page = moved_index(doc.page, from, to);
        }
        Command::AddBreakpoint { breakpoint } => {
            doc.site.breakpoints.push(breakpoint);
        }
        Command::EditBreakpoint { id, min_width } => {
            let breakpoint = doc.site.breakpoints.iter_mut().find(|b| b.id == id).ok_or_else(|| EditError::NoBreakpoint(id.clone()))?;
            breakpoint.min_width = min_width;
        }
        Command::EditSite { name, lang } => {
            doc.site.name = name;
            doc.site.lang = lang;
        }
        Command::AddToken { token } => {
            doc.site.tokens.push(token);
        }
        Command::EditToken { id, token } => {
            let slot = doc.site.tokens.iter_mut().find(|t| t.id == id).ok_or_else(|| EditError::NoToken(id.clone()))?;
            let new_id = token.id.clone();
            *slot = token;
            // Everything that used the colour follows it to its new id, in the same undo step.
            if new_id != id {
                reference(&mut doc.site, &id, &new_id);
            }
        }
        Command::RemoveToken { id } => {
            let index = doc.site.tokens.iter().position(|t| t.id == id).ok_or_else(|| EditError::NoToken(id.clone()))?;
            doc.site.tokens.remove(index);
        }
        Command::AddFont { font } => {
            doc.site.fonts.push(font);
        }
        Command::EditFont { id, font } => {
            let slot = doc.site.fonts.iter_mut().find(|f| f.id == id).ok_or_else(|| EditError::NoFont(id.clone()))?;
            let new_id = font.id.clone();
            *slot = font;
            // Everything that used the font follows it to its new id, in the same undo step.
            if new_id != id {
                reference_font(&mut doc.site, &id, &new_id);
            }
        }
        Command::RemoveFont { id } => {
            let index = doc.site.fonts.iter().position(|f| f.id == id).ok_or_else(|| EditError::NoFont(id.clone()))?;
            doc.site.fonts.remove(index);
        }
        Command::SetProfile { profile } => {
            doc.site.profile = profile;
        }
        Command::AddMirror { mirror } => doc.site.mirrors.push(mirror),
        Command::EditMirror { id, mirror } => {
            let index = mirror_at(&doc.site, &id)?;
            let new_id = mirror.id.clone();
            if let Some(slot) = doc.site.mirrors.get_mut(index) {
                *slot = mirror;
            }
            each_shown_on(&mut doc.site, |on| on.iter_mut().filter(|v| **v == id).for_each(|v| v.clone_from(&new_id)));
        }
        Command::RemoveMirror { id } => {
            let index = mirror_at(&doc.site, &id)?;
            doc.site.mirrors.remove(index);
            each_shown_on(&mut doc.site, |on| on.retain(|v| *v != id));
        }
        Command::SetShownOn { path, on } => {
            doc.element_mut(&path)?.shown_on = on;
        }
        Command::SetPart { path, part } => {
            let el = doc.element_mut(&path)?;
            let old = el.part.take();
            let plain = el.clone();
            el.part.clone_from(&part);
            if let Some(name) = part {
                // The part's other copies go by the new name too, and what is the same without being one becomes one.
                webcraft_model::each_outside(&mut doc.site, |el| {
                    let was = el.part.take();
                    let joins = if was.is_some() { was == old } else { el.same(&plain) };
                    el.part = if joins { Some(name.clone()) } else { was };
                });
            }
        }
        Command::SetCanaryDays { days } => {
            doc.site.canary_days = days;
        }
        Command::SetIslandScripts { scripts } => {
            doc.site.island_scripts = scripts;
        }
        Command::SetSitemap { on } => {
            doc.site.sitemap = on;
        }
        Command::SetStyleIsland { source, .. } => {
            doc.site.style_island = if source.is_empty() { None } else { Some(source) };
        }
        Command::SetTheme { theme } => {
            doc.site.theme = theme;
        }
        Command::SetReviewMark { path, mark } => {
            doc.element_mut(&path)?.review = mark;
        }
        Command::SetRole { path, role, .. } => {
            doc.element_mut(&path)?.role = role;
        }
        Command::SetTokenRole { id, role, .. } => {
            doc.site.tokens.iter_mut().find(|t| t.id == id).ok_or_else(|| EditError::NoToken(id.clone()))?.role = role;
        }
        Command::SetHandover { on, .. } => {
            doc.site.handover = on;
        }
        Command::SetDesigner { who, .. } => {
            doc.site.designer = who;
        }
        Command::SetHandoverNote { note, .. } => {
            doc.site.handover_note = note;
        }
        Command::RemoveBreakpoint { id } => {
            let index = doc.site.breakpoints.iter().position(|b| b.id == id).ok_or_else(|| EditError::NoBreakpoint(id.clone()))?;
            doc.site.breakpoints.remove(index);
        }
        // The backend's commands were performed above, by `backend::perform`.
        Command::AddCollection { .. }
        | Command::RenameCollection { .. }
        | Command::RemoveCollection { .. }
        | Command::AddField { .. }
        | Command::RenameField { .. }
        | Command::RemoveField { .. }
        | Command::AddFlow { .. }
        | Command::RenameFlow { .. }
        | Command::RemoveFlow { .. }
        | Command::AddNode { .. }
        | Command::RenameNode { .. }
        | Command::RemoveNode { .. }
        | Command::WireInput { .. }
        | Command::SetNext { .. }
        | Command::SetStart { .. }
        | Command::SetField { .. }
        | Command::SetTrigger { .. }
        | Command::SetNodeKind { .. }
        | Command::SetComponent { .. }
        | Command::SetGrants { .. }
        | Command::InsertNode { .. }
        | Command::LiftNode { .. }
        | Command::MoveNode { .. }
        | Command::SealForm { .. }
        | Command::AddProvider { .. }
        | Command::RemoveProvider { .. }
        | Command::SetProvider { .. }
        | Command::AddRole { .. }
        | Command::RemoveRole { .. }
        | Command::RenameRole { .. }
        | Command::KeepRoleApart { .. }
        | Command::SetFlowAccess { .. }
        | Command::SetPageAccess { .. }
        | Command::SetPageInputs { .. }
        | Command::SetPageItem { .. }
        | Command::SetPageFeed { .. }
        | Command::SetShownTo { .. }
        | Command::AddService { .. }
        | Command::RemoveService { .. }
        | Command::RenameService { .. }
        | Command::MoveToService { .. }
        | Command::SetFront { .. } => {}
    }
    Ok(())
}

/// Whether the element at `path` is a drawing. The page body (`[]`) and a path that doesn't exist
/// are not.
fn is_free(body: &[Element], path: &[usize]) -> bool {
    let Some((last, parents)) = path.split_last() else {
        return false;
    };
    let mut list = body;
    for index in parents {
        match list.get(*index) {
            Some(el) => list = &el.children,
            None => return false,
        }
    }
    list.get(*last).is_some_and(|el| el.layout == Layout::Free)
}

/// The rectangle for an element arriving in a drawing: at the left edge, 16 pixels below the
/// lowest drawn sibling (at the top when there is none), `w` by `h`. `Add`, `Duplicate` and
/// `Move` use it, and so does the editor when it proposes where a new box goes: one rule.
pub fn next_drawn_rect(siblings: &[Element], w: f64, h: f64) -> Rect {
    let lowest = siblings.iter().filter_map(|el| el.drawn.as_ref()).map(|r| r.y + r.h).reduce(f64::max);
    Rect { x: 0.0, y: lowest.map_or(0.0, |bottom| bottom + 16.0), w, h }
}

/// The first name among `siblings` that is `base`, `base 2`, `base 3`, and so on.
fn first_free_name(base: &str, siblings: &[Element]) -> String {
    let taken = |name: &str| siblings.iter().any(|el| el.name == name);
    // Among n siblings, at most n of the n + 1 candidates are taken.
    let candidates = std::iter::once(base.to_owned()).chain((2..=siblings.len().saturating_add(2)).map(|n| format!("{base} {n}")));
    candidates.into_iter().find(|name| !taken(name)).unwrap_or_else(|| format!("{base} {}", siblings.len().saturating_add(2)))
}

/// Whether `rect` may be drawn into the element at `parent`: it must be a drawing, and the
/// rectangle must pass the model's rule.
fn drawing_rect(doc: &Document, parent: &[usize], rect: &Rect) -> Result<(), EditError> {
    children_of(doc.body()?, parent).ok_or_else(|| missing(parent))?;
    if !is_free(doc.body()?, parent) {
        return Err(EditError::NotDrawn);
    }
    if rect_ok(rect) { Ok(()) } else { Err(EditError::BadRect) }
}

/// Marks each child a proposal's items use. Stale when an index is out of range or used twice,
/// when a layout is `Free`, or when groups nest deeper than reflow's own limit. `depth` is the
/// number of groups around `proposal`, which bounds the recursion.
fn proposal_uses(proposal: &Proposal, seen: &mut [bool], depth: usize) -> Result<(), EditError> {
    if proposal.layout == Layout::Free {
        return Err(EditError::StaleProposal);
    }
    for item in &proposal.items {
        match item {
            Item::Child { index, .. } => match seen.get_mut(*index) {
                Some(used) if !*used => *used = true,
                _ => return Err(EditError::StaleProposal),
            },
            Item::Group { proposal, .. } => {
                if depth >= webcraft_reflow::MAX_DEPTH {
                    return Err(EditError::StaleProposal);
                }
                proposal_uses(proposal, seen, depth.saturating_add(1))?;
            }
        }
    }
    Ok(())
}

/// The children a proposal's items make, taking each used child out of `pool`. A child keeps its
/// element with the item's sizes (an image's width becomes `Max` of the width it was drawn at, as
/// `docs/reflow.md` §4 says) and loses its rectangle; a group is a new `div`.
fn rebuild(items: &[Item], pool: &mut [Option<Element>]) -> Result<Vec<Element>, EditError> {
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        match item {
            Item::Child { index, width, height } => {
                let mut el = pool.get_mut(*index).and_then(Option::take).ok_or(EditError::StaleProposal)?;
                // An element with no text and no children has no natural size to hug, so it keeps
                // the size it was drawn at unless the proposal made it fill.
                let empty = el.text.is_none() && el.children.is_empty();
                el.width = match (&el.tag, &el.drawn) {
                    (Tag::Img { .. }, Some(r)) => Length::Max(r.w),
                    (_, Some(r)) if empty && *width != Length::Fill => Length::Max(r.w),
                    _ => *width,
                };
                el.height = match (&el.tag, &el.drawn) {
                    (Tag::Img { .. }, _) => *height,
                    (_, Some(r)) if empty && *height != Length::Fill => Length::Px(r.h),
                    _ => *height,
                };
                el.drawn = None;
                out.push(el);
            }
            Item::Group { name, width, height, proposal, .. } => {
                let mut group = Element::new(Tag::Div, name.clone()).with_layout(proposal.layout.clone());
                group.width = *width;
                group.height = *height;
                group.children = rebuild(&proposal.items, pool)?;
                out.push(group);
            }
        }
    }
    Ok(out)
}

/// The path of a parent once the element at `path` has left its place. Only a sibling that comes
/// after the element, on the element's own level, moves; everything else is unchanged.
fn after_removal(parent: &[usize], path: &[usize]) -> ElementPath {
    let mut out = parent.to_vec();
    if let Some((last, shared)) = path.split_last() {
        let inside = parent.starts_with(shared);
        match out.get_mut(shared.len()) {
            Some(here) if inside && *here > *last => *here -= 1,
            _ => {}
        }
    }
    out
}

/// The index of a page after the page at `from` has moved to `to`.
fn moved_index(index: usize, from: usize, to: usize) -> usize {
    if index == from {
        return to;
    }
    let without = if index > from { index - 1 } else { index };
    if without >= to { without + 1 } else { without }
}

/// The parent of the element at `path`, or `None` when it is on the page body's top level.
fn parent_of(path: &[usize]) -> Option<ElementPath> {
    let (_, parents) = path.split_last()?;
    (!parents.is_empty()).then(|| parents.to_vec())
}

/// The refusal for the island `el` (on the open page) with `why` as its sentence.
fn code_error(doc: &Document, el: &Element, why: String) -> CodeError {
    let page = doc.site.pages.get(doc.page).map(|p| p.slug.clone()).unwrap_or_default();
    CodeError { page, element: if el.name.is_empty() { "code".to_owned() } else { el.name.clone() }, why }
}

fn element_exists(doc: &Document, path: &[usize]) -> Result<(), EditError> {
    at(doc.body()?, path).map(|_| ()).ok_or_else(|| missing(path))
}

/// `index` may be the length itself, which means "at the end".
fn position(index: usize, len: usize) -> Result<(), EditError> {
    if index <= len { Ok(()) } else { Err(EditError::NoPosition { index, len }) }
}

fn page_exists(site: &Site, index: usize) -> Result<(), EditError> {
    if index < site.pages.len() { Ok(()) } else { Err(EditError::NoPage(index)) }
}

fn breakpoint_exists(site: &Site, id: &str) -> Result<(), EditError> {
    if site.breakpoints.iter().any(|b| b.id == id) { Ok(()) } else { Err(EditError::NoBreakpoint(id.to_owned())) }
}

fn width_ok(min_width: f64) -> Result<(), EditError> {
    if min_width.is_finite() && min_width >= 0.0 { Ok(()) } else { Err(EditError::BadWidth) }
}

/// The page name rule: non-empty, and only `a-z`, `0-9` and `-`. The same rule `export` applies,
/// and the one breakpoint ids follow.
pub fn valid_slug(slug: &str) -> bool {
    model_slug(slug)
}

/// A colour's id follows the page name rule and its name isn't empty.
fn token_ok(token: &Token) -> Result<(), EditError> {
    if !valid_slug(&token.id) {
        return Err(EditError::BadTokenId(token.id.clone()));
    }
    if token.name.trim().is_empty() { Err(EditError::EmptyTokenName) } else { Ok(()) }
}

fn font_exists(site: &Site, id: &str) -> Result<(), EditError> {
    if site.fonts.iter().any(|f| f.id == id) { Ok(()) } else { Err(EditError::NoFont(id.to_owned())) }
}

/// Whether `id` is free for a colour or font: no other colour or font has it. `keeping` is the id of
/// the font being edited, which may keep its own id.
fn id_free(site: &Site, id: &str, keeping: Option<&str>) -> Result<(), EditError> {
    let taken = site.tokens.iter().any(|t| t.id == id) || site.fonts.iter().any(|f| f.id == id && Some(f.id.as_str()) != keeping);
    if taken { Err(EditError::TokenExists(id.to_owned())) } else { Ok(()) }
}

/// The first place that uses font `id`: "the page theme", or an element's name and its page's slug,
/// in document order.
fn first_font_user(site: &Site, id: &str) -> Option<(String, String)> {
    if site.theme.font.as_deref() == Some(id) {
        return Some(("the page theme".to_owned(), String::new()));
    }
    for page in &site.pages {
        let mut stack: Vec<&Element> = page.body.iter().rev().collect();
        while let Some(el) = stack.pop() {
            if el.style.font.as_deref() == Some(id) {
                return Some((el.name.clone(), page.slug.clone()));
            }
            stack.extend(el.children.iter().rev());
        }
    }
    None
}

/// Points the theme and every element that use font `old` at font `new`.
fn reference_font(site: &mut Site, old: &str, new: &str) {
    let points = |font: &mut Option<String>| {
        if font.as_deref() == Some(old) {
            *font = Some(new.to_owned());
        }
    };
    points(&mut site.theme.font);
    for page in &mut site.pages {
        let mut stack: Vec<&mut Element> = page.body.iter_mut().collect();
        while let Some(el) = stack.pop() {
            points(&mut el.style.font);
            stack.extend(el.children.iter_mut());
        }
    }
}

fn token_exists(site: &Site, id: &str) -> Result<(), EditError> {
    if site.tokens.iter().any(|t| t.id == id) { Ok(()) } else { Err(EditError::NoToken(id.to_owned())) }
}

/// The first place that uses colour `id`, in the order of [`paints`]: the element's name and its
/// page's slug, or "the page theme" with no page.
fn first_token_user(site: &Site, id: &str) -> Option<(String, String)> {
    paints(site).into_iter().find_map(|(place, paint)| match (paint, place) {
        (Paint::Token(used), PaintPlace::Theme) if used == id => Some(("the page theme".to_owned(), String::new())),
        (Paint::Token(used), PaintPlace::Element { page, element }) if used == id => Some((element.to_owned(), page.to_owned())),
        _ => None,
    })
}

/// Points every paint that names token `old` at token `new`: the theme's and every element's.
fn reference(site: &mut Site, old: &str, new: &str) {
    let mut points = |paint: &mut Paint| {
        if let Paint::Token(id) = paint
            && id == old
        {
            *id = new.to_owned();
        }
    };
    points(&mut site.theme.page);
    points(&mut site.theme.text);
    for page in &mut site.pages {
        let mut stack: Vec<&mut Element> = page.body.iter_mut().collect();
        while let Some(el) = stack.pop() {
            el.style.background.iter_mut().chain(el.style.color.iter_mut()).for_each(&mut points);
            stack.extend(el.children.iter_mut());
        }
    }
}

/// A plausible BCP 47 language tag: 2 to 35 characters, ASCII letters, digits and `-`, starting
/// with a letter, no `--`, not ending with `-`; and the way real tags are built: a language of 2
/// or 3 letters first (`en`, `fil`), then subtags of 1 to 8 letters or digits (`CA`, `Hant`,
/// `1996`). So `english` is not a tag.
pub fn valid_language(lang: &str) -> bool {
    let shaped = (2..=35).contains(&lang.len())
        && lang.starts_with(|c: char| c.is_ascii_alphabetic())
        && !lang.ends_with('-')
        && !lang.contains("--")
        && lang.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    let mut subtags = lang.split('-');
    let language = subtags.next().unwrap_or_default();
    shaped && matches!(language.len(), 2 | 3) && language.bytes().all(|b| b.is_ascii_alphabetic()) && subtags.all(|s| s.len() <= 8)
}

/// Whether `slug` is a valid name and no page other than `except` already has it.
fn slug_free(site: &Site, slug: &str, except: Option<usize>) -> Result<(), EditError> {
    if !valid_slug(slug) {
        return Err(EditError::BadSlug(slug.to_owned()));
    }
    let taken = site.pages.iter().enumerate().any(|(index, page)| page.slug == slug && Some(index) != except);
    if taken { Err(EditError::DuplicateSlug(slug.to_owned())) } else { Ok(()) }
}

/// The first element, in document order, that overrides the breakpoint: its name and its page's
/// slug. Walks at most [`MAX_DEPTH`] levels, as `export` does.
fn first_override(site: &Site, id: &str) -> Option<(String, String)> {
    site.pages.iter().find_map(|page| overrider(&page.body, id, 1).map(|name| (name, page.slug.clone())))
}

fn overrider(elements: &[Element], id: &str, depth: usize) -> Option<String> {
    if depth > MAX_DEPTH {
        return None;
    }
    elements.iter().find_map(|el| if el.at.contains_key(id) { Some(el.name.clone()) } else { overrider(&el.children, id, depth.saturating_add(1)) })
}

/// Points every link to page `old` at page `new`, at most [`MAX_DEPTH`] levels down (deeper
/// elements are refused by export anyway).
fn relink(elements: &mut [Element], old: &str, new: &str, depth: usize) {
    if depth > MAX_DEPTH {
        return;
    }
    for el in elements {
        if let Tag::A { href } = &mut el.tag
            && let Some(slug) = href.page_mut()
            && slug == old
        {
            *slug = new.to_owned();
        }
        relink(&mut el.children, old, new, depth.saturating_add(1));
    }
}

/// The first element on a page other than `except` that links to page `slug`: its name and its
/// page's slug. A page's links to itself go with it.
fn first_link_to(site: &Site, slug: &str, except: usize) -> Option<(String, String)> {
    site.pages
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != except)
        .find_map(|(_, page)| linker(&page.body, slug, 1).map(|name| (name, page.slug.clone())))
}

fn linker(elements: &[Element], slug: &str, depth: usize) -> Option<String> {
    if depth > MAX_DEPTH {
        return None;
    }
    elements.iter().find_map(|el| match &el.tag {
        Tag::A { href } if href.page() == Some(slug) => Some(el.name.clone()),
        _ => linker(&el.children, slug, depth.saturating_add(1)),
    })
}

/// Where the mirror `id` is in the site's list.
fn mirror_at(site: &Site, id: &str) -> Result<usize, EditError> {
    site.mirrors.iter().position(|m| m.id == id).ok_or_else(|| EditError::Mirror(format!("there is no mirror called {id:?}")))
}

/// The first element shown on the mirror `id` and on no other version: its name and its page's.
fn only_shown_on(site: &Site, id: &str) -> Option<(String, String)> {
    site.pages.iter().find_map(|page| {
        let mut todo: Vec<&Element> = page.body.iter().rev().collect();
        while let Some(el) = todo.pop() {
            if el.shown_on.iter().all(|v| v == id) && !el.shown_on.is_empty() {
                return Some((el.name.clone(), page.slug.clone()));
            }
            todo.extend(el.children.iter().rev());
        }
        None
    })
}

/// Runs `change` on what every element of the site is shown on.
fn each_shown_on(site: &mut Site, change: impl Fn(&mut Vec<String>)) {
    let mut todo: Vec<&mut Element> = site.pages.iter_mut().flat_map(|p| p.body.iter_mut()).collect();
    while let Some(el) = todo.pop() {
        change(&mut el.shown_on);
        todo.extend(el.children.iter_mut());
    }
}
