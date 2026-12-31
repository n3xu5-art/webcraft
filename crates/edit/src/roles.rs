//! Who may change what once a site is handed over (`docs/design.md` §14.6).
//!
//! With [`Site::handover`] off nothing here refuses. With it on, every command is judged against the
//! roles of what it changes, before anything is changed, so it holds for people and agents alike:
//!
//! - a **locked** element or colour can't be changed in any way, and neither can the list of what is
//!   inside a locked element (nothing is added to it, removed from it or moved in it);
//! - a **content** element's words, pictures and links can change and nothing else; the same list rule
//!   holds for it, and a content colour is as locked as a locked one, since it has no words;
//! - a role doesn't pass down: what is inside a locked section has the role it was given;
//! - removing, moving or copying an element that is, or holds, anything but a free element is refused,
//!   because it would change where protected parts sit, or make more of them;
//! - a command that sets a role, hands the site over or back, or writes the designer's line or note is
//!   refused without the designer's own say-so ([`Command::SetRole`] has the rule), handed over or not; no
//!   command may carry a new role in with it.
//!
//! Every refusal is a sentence for someone who has never seen a web page's source: it says what is
//! protected and that the designer is the one to ask. Site-wide settings that have no role are the
//! designer's outright while handed over: the page theme, adding or removing fonts, every breakpoint
//! command, a page's code, an island's source, and adding an island (by itself, inside an element,
//! by copying one, or on a new page with its own code or islands). The site's name and language, page
//! order and review marks stay open.

use webcraft_model::{Element, Paint, Role, Site, Tag};

use crate::command::Command;
use crate::path::at;
use crate::{Document, EditError};

/// `Ok` when `command` may be applied to `doc` as far as roles go.
pub(crate) fn allowed(doc: &Document, command: &Command) -> Result<(), EditError> {
    // What is the designer's own is judged first, handed over or not: no agent, file or script can set a role, hand the
    // site over or back, or write the designer's line or note, because the flag never comes from JSON.
    if let Command::SetRole { designer: false, .. }
    | Command::SetTokenRole { designer: false, .. }
    | Command::SetHandover { designer: false, .. }
    | Command::SetDesigner { designer: false, .. }
    | Command::SetHandoverNote { designer: false, .. } = command
    {
        return Err(designers_own());
    }
    // Who may see a collection's rows on a page is the designer's too, handed over or not (WC-28a).
    if let Command::SetShownTo { designer: false, .. } = command {
        return Err(protected(
            "Who may see a collection's rows on a page is the designer's own to set, in WebCraft's window; ask the designer.".to_owned(),
        ));
    }
    if !doc.site.handover {
        return Ok(());
    }
    let body = doc.body()?;
    let el = |path: &[usize]| at(body, path);
    match command {
        // Another party is the designer's outright while handed over, as code is: taking the site back is the way.
        Command::AddThirdParty { .. } | Command::SetVideo { .. } => {
            Err(protected("Another party's video can only be added or changed by the designer; ask the designer.".to_owned()))
        }
        Command::Add { parent, element, .. } => {
            if holds_island(element) {
                return Err(code_is_the_designers());
            }
            list_free(body, parent)?;
            no_new_roles(holds_role(element))
        }
        Command::Draw { parent, .. } => list_free(body, parent),
        Command::Delete { path } => {
            list_free(body, parent_path(path))?;
            el(path).map_or(Ok(()), whole_free)
        }
        Command::Duplicate { path } => {
            list_free(body, parent_path(path))?;
            match el(path) {
                // A copy of a piece of code is more code.
                Some(e) if holds_island(e) => Err(code_is_the_designers()),
                Some(e) => whole_free(e),
                None => Ok(()),
            }
        }
        Command::Move { path, parent, .. } => {
            list_free(body, parent_path(path))?;
            list_free(body, parent)?;
            el(path).map_or(Ok(()), whole_free)
        }
        Command::SetText { path, .. } => match el(path) {
            Some(e) if e.role == Role::Locked => Err(locked(e)),
            _ => Ok(()),
        },
        Command::SetTag { path, tag, .. } => match el(path) {
            Some(e) if e.role == Role::Content && !content_may_become(&e.tag, tag) => Err(content_only(e)),
            Some(e) if e.role == Role::Locked => Err(locked(e)),
            _ => Ok(()),
        },
        Command::SetName { path, .. }
        | Command::SetWidth { path, .. }
        | Command::SetHeight { path, .. }
        | Command::SetStyle { path, .. }
        | Command::SetOverride { path, .. }
        | Command::SetDrawn { path, .. } => el(path).map_or(Ok(()), own_free),
        // Marks are review, not design: anyone may set one.
        Command::SetReviewMark { .. } => Ok(()),
        // Code, and the site's colours, type and breakpoints, have no role: while handed over they are the designer's.
        Command::SetIsland { .. } | Command::SetPageCode { .. } => Err(code_is_the_designers()),
        Command::SetTheme { .. } | Command::AddFont { .. } | Command::RemoveFont { .. } => {
            Err(protected("The site's colours and type are part of the design; ask the designer to change them.".to_owned()))
        }
        Command::SetStyleIsland { .. } => {
            Err(protected("The site's stylesheet code is part of the design; ask the designer to change it.".to_owned()))
        }
        Command::SetProfile { .. } => Err(protected("The site's profile is part of the design; ask the designer to change it.".to_owned())),
        Command::AddMirror { .. } | Command::EditMirror { .. } | Command::RemoveMirror { .. } | Command::SetShownOn { .. } => {
            Err(protected("The site's mirrors, and what each one shows, are part of the design; ask the designer to change them.".to_owned()))
        }
        Command::SetPart { .. } => Err(protected("Which parts the pages share is part of the design; ask the designer to change it.".to_owned())),
        Command::SetIslandScripts { .. } => {
            Err(protected("Whether island scripts may run when the site is served is part of the design; ask the designer to change it.".to_owned()))
        }
        Command::SetSitemap { .. } => {
            Err(protected("Whether the site writes a sitemap is part of the design; ask the designer to change it.".to_owned()))
        }
        Command::SetCanaryDays { .. } => {
            Err(protected("How long the canary may age before it is called stale is part of the design; ask the designer to change it.".to_owned()))
        }
        Command::AddBreakpoint { .. } | Command::EditBreakpoint { .. } | Command::RemoveBreakpoint { .. } => {
            Err(protected("How the site changes with the width of the screen is part of the design; ask the designer to change it.".to_owned()))
        }
        Command::SetLayout { path, .. } => match el(path) {
            Some(e) => {
                own_free(e)?;
                // From a drawing, the children stop being drawn: that changes them.
                if e.layout == webcraft_model::Layout::Free { children_free(e) } else { Ok(()) }
            }
            None => Ok(()),
        },
        Command::Unlayout { path, .. } | Command::ApplyProposal { path, .. } => match el(path) {
            Some(e) => {
                own_free(e)?;
                children_free(e)
            }
            None => Ok(()),
        },
        Command::EditSite { .. } | Command::MovePage { .. } => Ok(()),
        // A new page may not bring code with it, around its markup or among it.
        Command::AddPage { page, .. } if page.code.is_some() || page.body.iter().any(holds_island) => Err(code_is_the_designers()),
        // Who may see a page is the backend's, so the designer's: a locked design can't have a page made private under it.
        Command::AddPage { page, .. } if !page.access.is_anyone() => {
            Err(protected("Who may see a page can only be changed by the designer; ask the designer.".to_owned()))
        }
        Command::AddPage { page, .. } => no_new_roles(page.body.iter().any(holds_role)),
        Command::EditPage { index, slug, .. } => match doc.site.pages.get(*index) {
            Some(page) if page.slug != *slug && locked_link_to(&doc.site, &page.slug) => Err(protected(
                "Renaming this page would change a link inside a part of the design that is locked; ask the designer to rename it.".to_owned(),
            )),
            _ => Ok(()),
        },
        Command::RemovePage { index } => match doc.site.pages.get(*index) {
            Some(page) if page.body.iter().any(holds_role) => {
                Err(protected("This page holds parts of the design that are locked, so it can't be removed; ask the designer.".to_owned()))
            }
            _ => Ok(()),
        },
        Command::AddToken { token } => no_new_roles(!token.role.is_free()),
        Command::EditToken { id, token } => match doc.site.tokens.iter().find(|t| t.id == *id) {
            Some(old) if !old.role.is_free() => Err(colour_locked(&old.name)),
            Some(_) if !token.role.is_free() => no_new_roles(true),
            Some(old) if token.id != *id && protected_user(&doc.site, |e| uses_colour(e, id)) => Err(protected(format!(
                "The colour {} is used by parts of the design that are locked, so it can't be renamed; ask the designer.",
                quote(&old.name)
            ))),
            _ => Ok(()),
        },
        Command::RemoveToken { id } => match doc.site.tokens.iter().find(|t| t.id == *id) {
            Some(old) if !old.role.is_free() => Err(colour_locked(&old.name)),
            _ => Ok(()),
        },
        Command::EditFont { id, font } => match doc.site.fonts.iter().find(|f| f.id == *id) {
            Some(old) if font.id != *id && protected_user(&doc.site, |e| e.style.font.as_deref() == Some(id.as_str())) => Err(protected(format!(
                "The font {} is used by parts of the design that are locked, so it can't be renamed; ask the designer.",
                quote(&old.name)
            ))),
            _ => Ok(()),
        },
        // Roles, the handover and the designer's line and note are the designer's own; the flag was judged first.
        Command::SetRole { .. }
        | Command::SetTokenRole { .. }
        | Command::SetHandover { .. }
        | Command::SetDesigner { .. }
        | Command::SetHandoverNote { .. } => Ok(()),
        // The backend is the designer's, as code is: a locked design can't have a server grown under it.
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
        | Command::SetFront { .. } => Err(protected("The backend can only be changed by the designer; ask the designer.".to_owned())),
    }
}

/// The sentence for a command only the designer, at the window, can give.
fn designers_own() -> EditError {
    protected(
        "Who may change what, handing the site over, and who to ask are the designer's own to set, in WebCraft's window; ask the designer."
            .to_owned(),
    )
}

fn code_is_the_designers() -> EditError {
    protected("Code can only be added or changed by the designer; ask the designer.".to_owned())
}

/// Whether `el` or anything inside it is a piece of code.
fn holds_island(el: &Element) -> bool {
    let mut stack = vec![el];
    while let Some(e) = stack.pop() {
        if matches!(e.tag, Tag::Island { .. }) {
            return true;
        }
        stack.extend(e.children.iter());
    }
    false
}

fn protected(sentence: String) -> EditError {
    EditError::Protected(sentence)
}

/// How a person calls `el`: its layer name in quotes, or "this part of the page" when it has none.
fn called(el: &Element) -> String {
    if el.name.trim().is_empty() { "this part of the page".to_owned() } else { quote(&el.name) }
}

fn quote(name: &str) -> String {
    format!("\u{201c}{name}\u{201d}")
}

/// `phrase` with its first letter in capitals, to start a sentence.
fn cap(phrase: &str) -> String {
    let mut chars = phrase.chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

fn locked(el: &Element) -> EditError {
    protected(format!("{} is part of the design and is locked; ask the designer to change it.", cap(&called(el))))
}

fn content_only(el: &Element) -> EditError {
    protected(format!(
        "You can change the words, pictures and links of {}, but how it looks and is laid out are part of the design; ask the designer to change those.",
        called(el)
    ))
}

fn colour_locked(name: &str) -> EditError {
    protected(format!("The colour {} is part of the design; ask the designer to change it.", quote(name)))
}

fn no_new_roles(sets: bool) -> Result<(), EditError> {
    if sets {
        Err(protected("Who may change what is the designer's to decide, and the designer has kept it; ask the designer.".to_owned()))
    } else {
        Ok(())
    }
}

/// Anything but a free element is refused any change to its own look, layout, name or code.
fn own_free(el: &Element) -> Result<(), EditError> {
    match el.role {
        Role::Free => Ok(()),
        Role::Content => Err(content_only(el)),
        Role::Locked => Err(locked(el)),
    }
}

/// The list of things inside the element at `parent` (`[]` is the page itself, which is free) may
/// change only when the element is free.
fn list_free(body: &Vec<Element>, parent: &[usize]) -> Result<(), EditError> {
    match at(body, parent) {
        Some(el) if !el.role.is_free() => Err(protected(format!(
            "{} is part of the design, so nothing can be added to it, taken out of it or moved around inside it; ask the designer to change it.",
            cap(&called(el))
        ))),
        _ => Ok(()),
    }
}

/// Every child is free, as a command that redraws the children of `el` needs.
fn children_free(el: &Element) -> Result<(), EditError> {
    match el.children.iter().find(|child| !child.role.is_free()) {
        Some(child) => {
            Err(protected(format!("{} is part of the design, so it can't be moved or resized here; ask the designer.", cap(&called(child)))))
        }
        None => Ok(()),
    }
}

/// `el` and everything inside it is free: the whole can be removed, moved or copied.
fn whole_free(el: &Element) -> Result<(), EditError> {
    if holds_role(el) {
        Err(protected(format!(
            "{} is, or holds, parts of the design that are locked, so it can't be removed, moved or copied; ask the designer.",
            cap(&called(el))
        )))
    } else {
        Ok(())
    }
}

/// Whether `el` or anything inside it has a role other than free. Walks with its own stack.
fn holds_role(el: &Element) -> bool {
    let mut stack = vec![el];
    while let Some(e) = stack.pop() {
        if !e.role.is_free() {
            return true;
        }
        stack.extend(e.children.iter());
    }
    false
}

/// The path of the parent of `path`; `[]` (the page) for an element at the top.
fn parent_path(path: &[usize]) -> &[usize] {
    path.split_last().map_or(&[], |(_, parents)| parents)
}

/// What a content element's tag may become: another image or link. Its source, text alternative and
/// target are what the client may change; anything else about the tag is the design's.
fn content_may_become(old: &Tag, new: &Tag) -> bool {
    old == new || matches!((old, new), (Tag::Img { .. }, Tag::Img { .. }) | (Tag::A { .. }, Tag::A { .. }))
}

/// Whether an element that is not free satisfies `uses`, on any page. Walks with its own stack.
fn protected_user(site: &Site, uses: impl Fn(&Element) -> bool) -> bool {
    site.pages.iter().any(|page| {
        let mut stack: Vec<&Element> = page.body.iter().collect();
        while let Some(e) = stack.pop() {
            if !e.role.is_free() && uses(e) {
                return true;
            }
            stack.extend(e.children.iter());
        }
        false
    })
}

fn uses_colour(el: &Element, id: &str) -> bool {
    [&el.style.background, &el.style.color].into_iter().flatten().any(|paint| matches!(paint, Paint::Token(used) if used == id))
}

/// Whether a locked element, on any page, links to the page `slug`.
fn locked_link_to(site: &Site, slug: &str) -> bool {
    site.pages.iter().any(|page| {
        let mut stack: Vec<&Element> = page.body.iter().collect();
        while let Some(e) = stack.pop() {
            if e.role == Role::Locked && matches!(&e.tag, Tag::A { href } if href.page() == Some(slug)) {
                return true;
            }
            stack.extend(e.children.iter());
        }
        false
    })
}
