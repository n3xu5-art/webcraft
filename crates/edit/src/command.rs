//! Every change to a site, as data. Each command carries everything it needs. Element commands
//! act on the open page.

use serde::{Deserialize, Serialize};
use webcraft_model::{
    Access, Breakpoint, Collection, Element, Field, Flow, Font, Grants, Input, IslandScripts, Layout, Length, Mirror, Node, NodeKind, Overrides,
    Page, PageCode, Port, Profile, Provider, Rect, ReviewMark, Role, Style, Tag, Theme, Token, Trigger, VideoHost, VideoLoad,
};
use webcraft_reflow::Proposal;

use crate::ElementPath;

/// A change to the site. Commands are short-lived (one is built, applied and dropped), so the size of
/// the largest variant does not matter; boxing `Element` would make every caller wrap it.
///
/// A command is also data (WC-11a): internally tagged by `command`, camelCase, for example
/// `{"command": "setText", "path": [0, 1], "text": "Hi", "group": null}`. Reading one trusts nothing: a
/// command that parses is still judged by [`crate::Document::apply`].
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Command {
    /// Inserts `element` into the children of `parent` at `index` (`index` may equal the number
    /// of children, to append). `parent` may be `[]`, the page body.
    Add {
        parent: ElementPath,
        index: usize,
        element: Element,
    },
    /// Inserts a video, an element that brings another party into the page (`docs/design.md` §15.6), as [`Command::Add`]
    /// does. The designer's alone: refused without `designer`, which is never read from JSON, so an agent, the command
    /// line or a file can't add one. `element` is a [`Tag::Video`] and nothing else; the window sends this only after
    /// the person has read the confirmation of what the video sends and to whom. Every other command that would leave
    /// the site holding more third-party elements than it did is refused ([`crate::Document::apply`]).
    AddThirdParty {
        parent: ElementPath,
        index: usize,
        element: Element,
        #[serde(skip)]
        designer: bool,
    },
    /// Sets the fields of the video at `path`. The designer's alone, as [`Command::AddThirdParty`]: another video id
    /// is another thing sent to another page.
    SetVideo {
        path: ElementPath,
        host: VideoHost,
        id: String,
        title: String,
        poster: Option<String>,
        load: VideoLoad,
        #[serde(skip)]
        designer: bool,
    },
    /// Removes the element and everything in it.
    Delete {
        path: ElementPath,
    },
    /// Inserts a copy of the element right after the original.
    Duplicate {
        path: ElementPath,
    },
    /// Moves the element into `parent` at `index`. `index` is the position in the parent's
    /// children after the element has left its old place. `parent` is given as the page is
    /// before the move. Refused when `parent` is `path` or inside it.
    Move {
        path: ElementPath,
        parent: ElementPath,
        index: usize,
    },
    SetTag {
        path: ElementPath,
        tag: Tag,
    },
    /// `group` ties together the edits of one typing session: see [`crate::Document::apply`].
    SetName {
        path: ElementPath,
        name: String,
        group: Option<u64>,
    },
    SetText {
        path: ElementPath,
        text: Option<String>,
        group: Option<u64>,
    },
    /// Sets the element's own layout. `Free` is refused (use [`Command::Unlayout`]); from `Free`
    /// to any other layout the children's drawn rectangles are cleared in the same command.
    SetLayout {
        path: ElementPath,
        layout: Layout,
    },
    SetWidth {
        path: ElementPath,
        length: Length,
    },
    SetHeight {
        path: ElementPath,
        length: Length,
    },
    SetStyle {
        path: ElementPath,
        style: Style,
    },
    /// Sets the element's overrides at a breakpoint, or clears them with `None`. A `Free` layout
    /// is refused, and so is any layout on an element that is `Free`.
    SetOverride {
        path: ElementPath,
        breakpoint: String,
        overrides: Option<Overrides>,
    },
    /// Inserts a page at `index` (`index` may equal the number of pages).
    AddPage {
        index: usize,
        page: Page,
    },
    EditPage {
        index: usize,
        slug: String,
        title: String,
    },
    RemovePage {
        index: usize,
    },
    /// Moves a page so that it ends up at index `to`.
    MovePage {
        from: usize,
        to: usize,
    },
    AddBreakpoint {
        breakpoint: Breakpoint,
    },
    /// Changes the width of a breakpoint. Its id stays the same.
    EditBreakpoint {
        id: String,
        min_width: f64,
    },
    RemoveBreakpoint {
        id: String,
    },
    /// Adds a colour to the end of the site's list.
    AddToken {
        token: Token,
    },
    /// Replaces the colour `id` (its name and values, and its id too). A new id is written into
    /// every element and the theme that used the old one, in the same undo step.
    EditToken {
        id: String,
        token: Token,
    },
    /// Removes a colour, refused while the theme or an element uses it.
    RemoveToken {
        id: String,
    },
    /// Adds a font to the end of the site's list (`docs/design.md` §13).
    AddFont {
        font: Font,
    },
    /// Replaces the font `id` (its name, families and files, and its id too). A new id is written
    /// into every element and the theme that used the old one, in the same undo step.
    EditFont {
        id: String,
        font: Font,
    },
    /// Removes a font, refused while the theme or an element uses it.
    RemoveFont {
        id: String,
    },
    /// Sets the page's background and text paints, its font and line height, and where a light/dark
    /// switch saves the reader's choice.
    SetTheme {
        theme: Theme,
    },
    /// Sets the site's name and its language tag.
    EditSite {
        name: String,
        lang: String,
    },
    /// Sets the site's stylesheet code, kept as text and written at the end of `style.css`, or clears
    /// it with an empty `source`. It is never parsed. Capped at [`webcraft_model::MAX_STYLE_ISLAND_BYTES`],
    /// with no `@import` and `url()` only to a file in the site's folder. `group` ties together the
    /// edits of one typing session, as for [`Command::SetText`].
    SetStyleIsland {
        source: String,
        group: Option<u64>,
    },
    /// Makes the element `Free` (drawn, not laid out) and gives its children, in order, these
    /// drawn rectangles. Refused when `rects` isn't one per child, a rectangle breaks the drawing
    /// rule, or the element has layout overrides.
    Unlayout {
        path: ElementPath,
        rects: Vec<Rect>,
    },
    /// Moves or resizes a drawn child: the child of a `Free` element at `path`. `group` ties
    /// together the `SetDrawn`s of one gesture on one element (a drag, a run of keys, one stay in
    /// a field): they are one undo step, as for [`Command::SetText`].
    SetDrawn {
        path: ElementPath,
        rect: Rect,
        group: Option<u64>,
    },
    /// Sets the source of the code island at `path` (an element whose tag is `Tag::Island`; any other
    /// is refused). The source is text: it is never read, only capped at
    /// [`webcraft_model::MAX_ISLAND_BYTES`].
    /// `group` ties together the edits of one typing session, as for [`Command::SetText`].
    SetIsland {
        path: ElementPath,
        source: String,
        group: Option<u64>,
    },
    /// Sets the code of the page at index `page`, or clears it with `None`. The code needs exactly
    /// one line holding only its syntax's marker, and is capped at [`webcraft_model::MAX_PAGE_CODE_BYTES`].
    /// `group` ties together the edits of one typing session, as for [`Command::SetText`].
    SetPageCode {
        page: usize,
        code: Option<PageCode>,
        group: Option<u64>,
    },
    /// Adds a `div` named "Box" ("Box 2", and so on: the first name no sibling has) at the end of
    /// a `Free` parent, drawn at `rect`.
    Draw {
        parent: ElementPath,
        rect: Rect,
    },
    /// Replaces a `Free` element's drawing with a reflow proposal, as one command: the layout, the
    /// children rebuilt in the proposal's order with its new groups, and every `drawn` cleared.
    ApplyProposal {
        path: ElementPath,
        proposal: Proposal,
    },
    /// Sets the review mark of the element at `path`, or clears it with `None` (`docs/design.md` §14.3).
    /// A mark's id, words and shape are bounded and its id is unique on its page; where it sits is the
    /// check's business.
    SetReviewMark {
        path: ElementPath,
        mark: Option<ReviewMark>,
    },
    /// Sets who may change the element at `path` once the site is handed over (`docs/design.md` §14.6).
    ///
    /// `designer` is the designer's own say-so. A command that sets a role is refused without it, whether or
    /// not the site is handed over. It is never written to or read from JSON: only code that builds the
    /// command itself, as the editor does for the person at the window, can set it, so an agent,
    /// whether it speaks through MCP, the command line or a file, can't unlock a design.
    SetRole {
        path: ElementPath,
        role: Role,
        #[serde(skip)]
        designer: bool,
    },
    /// Sets who may change the colour `id` once the site is handed over. `designer` as for
    /// [`Command::SetRole`].
    SetTokenRole {
        id: String,
        role: Role,
        #[serde(skip)]
        designer: bool,
    },
    /// Hands the site over (`on`) or takes it back. Refused without `designer`, both ways, as for
    /// [`Command::SetRole`].
    SetHandover {
        on: bool,
        #[serde(skip)]
        designer: bool,
    },
    /// Sets who the client should ask, or clears it with `None` (`docs/design.md` §14.6). The designer's alone, as for
    /// [`Command::SetRole`]: refused without `designer`, which is never read from JSON, so no agent can set it.
    SetDesigner {
        who: Option<String>,
        #[serde(skip)]
        designer: bool,
    },
    /// Sets the designer's own words to the client, or clears them with `None`. `designer` as for
    /// [`Command::SetDesigner`].
    SetHandoverNote {
        note: Option<String>,
        #[serde(skip)]
        designer: bool,
    },
    /// Sets the site's profile (WC-25a, `docs/design.md` §21): `none`, or `onion`, which makes a script, another origin or a sign-in
    /// on another origin a problem, and a reason for export and `serve` to refuse the site. Open to agents; while the site is handed
    /// over it is the designer's, as the theme is.
    SetProfile {
        profile: Profile,
    },
    /// Sets after how many days the operator's signed canary is called stale in `serve`'s status (WC-25c, `docs/design.md` §21.1):
    /// at least 1 (14 is the default and is left out of the file). Open to agents; while the site is handed over it is the designer's.
    SetCanaryDays {
        days: u16,
    },
    /// Sets whether the inline scripts of the site's HTML islands may run when `webcraft-cli serve` serves it (issue #85,
    /// `docs/design.md` §29): `blocked` (the default, left out of the file) or `hashed`, where each page's policy allows them by their
    /// exact text. Open to agents; while the site is handed over it is the designer's.
    SetIslandScripts {
        scripts: IslandScripts,
    },
    /// Sets whether export writes `sitemap.xml` when the version has a public address (#203e, `docs/design.md` §37.4): on (the
    /// default, left out of the file) or off. Open to agents; while the site is handed over it is the designer's.
    SetSitemap {
        on: bool,
    },
    /// Adds a mirror, another version of the site published from the same design (WC-34, `docs/design.md` §26). Open to agents; while the site
    /// is handed over it is the designer's, as the profile is, and so are the next three.
    AddMirror {
        mirror: Mirror,
    },
    /// Replaces the mirror `id`. A new id is written into every element that named the old one.
    EditMirror {
        id: String,
        mirror: Mirror,
    },
    /// Removes a mirror, and its id from the elements that name it. Refused while an element is shown only there: it would then be shown
    /// everywhere.
    RemoveMirror {
        id: String,
    },
    /// Says which versions of the site show an element and what is in it: `main` and mirrors' ids, or none for every version.
    SetShownOn {
        path: ElementPath,
        on: Vec<String>,
    },
    /// Makes an element a part that pages share (`docs/design.md` §40), with every element of the site that is the same as it: from then on a
    /// change of one is a change of all. Of a part, the new name of all its copies. `None` makes this one copy an element of its own again.
    /// Refused when the site has another part of that name, or the element stands in a part or holds one.
    SetPart {
        path: ElementPath,
        part: Option<String>,
    },
    /// Adds a collection to the end of the site's backend (`docs/design.md` §18.1). Refused when it breaks the backend's rules:
    /// a name used, a field kind that isn't valid, a `Ref` to a collection that doesn't exist.
    AddCollection {
        collection: Collection,
    },
    /// Renames a collection, and every `Ref`, node and wire that named it, in one step.
    RenameCollection {
        from: String,
        to: String,
    },
    /// Removes a collection, refused while a `Ref` or a node still names it.
    RemoveCollection {
        name: String,
    },
    /// Adds a field to the end of a collection.
    AddField {
        collection: String,
        field: Field,
    },
    /// Renames a field, and the filters, inputs and wires that named it, in one step.
    RenameField {
        collection: String,
        from: String,
        to: String,
    },
    /// Removes a field, refused while a node's input still names it.
    RemoveField {
        collection: String,
        name: String,
    },
    /// Adds a flow (`docs/design.md` §18.2): a trigger, and optionally its nodes.
    AddFlow {
        flow: Flow,
    },
    /// Renames a flow, and every form and service that named it, in one step.
    RenameFlow {
        from: String,
        to: String,
    },
    /// Removes a flow, refused while a form names it.
    RemoveFlow {
        id: String,
    },
    /// Adds a node to the end of a flow's nodes. Its wires and exits must name nodes the flow already has.
    AddNode {
        flow: String,
        node: Node,
    },
    /// Renames a node, and the start, exits and wires that named it, in one step.
    RenameNode {
        flow: String,
        from: String,
        to: String,
    },
    /// Removes a node, refused while the flow starts at it, or a node goes on to it or reads from it.
    RemoveNode {
        flow: String,
        node: String,
    },
    /// Wires an input of a node from another node's output or a literal, or clears it with `null`. Refused unless the kinds
    /// match.
    WireInput {
        flow: String,
        node: String,
        input: String,
        from: Option<Input>,
    },
    /// Sets which node runs after `node` at `port`, or clears it with `null`. Refused for a port the node's kind doesn't have,
    /// and when the nodes would run in a circle (only a `forEach`'s `each` may loop).
    SetNext {
        flow: String,
        node: String,
        port: Port,
        to: Option<String>,
    },
    /// Sets the first node a flow runs, or clears it with `null`.
    SetStart {
        flow: String,
        to: Option<String>,
    },
    /// Replaces a field of a collection (found by the name the new one has) with this one: its kind, its settings and whether it is
    /// required (WC-13b2: the editor's field form). The name stays; `RenameField` changes it. Refused when a node still reads the
    /// field as what it was.
    SetField {
        collection: String,
        field: Field,
    },
    /// Replaces a flow's trigger: its kind, and its method, path, schedule, message name or fields (WC-13b2). Refused when a wire
    /// still reads a request value the new trigger doesn't have, or a form still names a flow that isn't triggered by a form.
    SetTrigger {
        flow: String,
        trigger: Trigger,
    },
    /// Replaces a node's settings (WC-13b2): a node's kind is chosen when it is added, so the new one is of the same kind (a
    /// `store` stays a `store` and goes to another collection; a `respond` may go from a page to a redirect). Inputs the new
    /// settings no longer have are dropped with it, in the same step; the rest are judged as for any change.
    SetNodeKind {
        flow: String,
        node: String,
        kind: NodeKind,
    },
    /// Adds `node` to a flow and links it in (WC-13d1a). With `after`, the new node's `next` exit takes over where
    /// `after.node`'s `port` went, and that port now goes to the new node. Without it, the new node becomes the flow's start,
    /// and its `next` goes to the old start. Refused for a node that ends the flow or branches (it has no `next` exit) when
    /// something would have to follow it.
    InsertNode {
        flow: String,
        node: Node,
        after: Option<After>,
    },
    /// Removes a node and closes the gap (WC-13d1a): whatever went to it now goes where its `next` went, and a start at it moves
    /// to its `next`. Refused while another node reads data from it, or while an exit other than `next` still goes somewhere.
    LiftNode {
        flow: String,
        node: String,
    },
    /// Moves a node to another place in its flow, as one step (WC-13d1b, a block dragged in the block view): it comes out as
    /// [`Command::LiftNode`] takes it out (whatever went to it goes where its `next` went), and goes back in at `after` as
    /// [`Command::InsertNode`] puts a node in. Its inputs and its other exits go with it, so a C-block moves with its branches.
    /// Refused where it already is, inside its own branches, and where `InsertNode` would refuse it.
    MoveNode {
        flow: String,
        node: String,
        after: Option<After>,
    },
    /// "Seal what this form sends" (WC-35d, `docs/design.md` §27.6): a `Seal` of every field the form sends, to the operator's list `to`,
    /// becomes the flow's first node, and nothing in the flow is given those values unsealed any more. A `Store` or a `Send` is given the
    /// sealed value instead, in a field of the `Sealed` kind that is added to its collection or message when there is none (`sealed`), and the
    /// fields it no longer fills stop being required; a `Notify` mails the sealed value; a `Validate` and an `If` keep theirs; any other node
    /// loses those wires, and the problems list says what it needs. Refused for a flow no form starts, one a form sends nothing to, or one
    /// that already seals what its form sends. Open to agents: it seals more and never less.
    SealForm {
        flow: String,
        to: String,
    },
    /// Sets a component node's file, its hash and its declared inputs and outputs (WC-27a, `docs/design.md` §23.2), keeping its grants. Open
    /// to agents: a different file or hash reaches nothing more, since what a component may reach is only what it is granted
    /// ([`Command::SetGrants`]). Refused for a node that isn't a component, and judged as any node is (the file's name, the hash's form,
    /// typed fields, wires that still fit).
    SetComponent {
        flow: String,
        node: String,
        file: String,
        sha256: String,
        inputs: Vec<Field>,
        outputs: Vec<Field>,
    },
    /// Sets what a component node may reach: collections to read and change, and `https://` origins to send requests to (WC-27a,
    /// `docs/design.md` §23.1). **The designer's alone**: refused without `designer`, which is never read from JSON and which no tool of an
    /// agent offers, so an agent, the command line or a file can't grant anything. The editor sends it for the person at the window. No
    /// other command sets a grant either: a component node added by [`Command::AddNode`], [`Command::InsertNode`], [`Command::AddFlow`]
    /// or [`Command::SetNodeKind`] has none, or the command is refused. While the site is handed over it is refused, as the rest of the
    /// backend is.
    SetGrants {
        flow: String,
        node: String,
        grants: Grants,
        #[serde(skip)]
        designer: bool,
    },
    /// Adds a way to sign in (WC-24a, `docs/design.md` §20.1) to the end of the site's providers. Refused for a used id, a label
    /// that isn't plain text of 1 to 80 characters, an `openId` issuer that isn't an `https://` address, or a ninth provider.
    AddProvider {
        provider: Provider,
    },
    /// Removes a provider, refused while it is the last and a page or flow still needs sign-in.
    RemoveProvider {
        id: String,
    },
    /// Replaces a provider (found by the id the new one has) with this one: its kind and its label. The id stays.
    SetProvider {
        provider: Provider,
    },
    /// Adds a role to the site's roles, for an `access` to name.
    AddRole {
        name: String,
    },
    /// Removes a role, refused while an `access` of a page or a flow names it.
    RemoveRole {
        name: String,
    },
    /// Renames a role, and every `access` that named it, in one step.
    RenameRole {
        from: String,
        to: String,
    },
    /// Says which other roles nobody has while they have this one. An empty list lets anyone have it again.
    KeepRoleApart {
        role: String,
        not_with: Vec<String>,
    },
    /// Sets who may ask for a flow: `anyone`, `signedIn` or a `role`. Refused for a role the site doesn't have, with no provider
    /// to sign in with, and for a flow a schedule or a message starts.
    SetFlowAccess {
        flow: String,
        access: Access,
    },
    /// Sets who may see the page at `index`, as [`Command::SetFlowAccess`] does for a flow.
    SetPageAccess {
        index: usize,
        access: Access,
    },
    /// Sets the values the page at `index` shows that a flow's answer gives (WC-28a, `docs/design.md` §24.1): at most
    /// [`webcraft_model::MAX_PAGE_INPUTS`] fields. Refused when a hole, a repeat's filter or a flow's answer would name an input that is
    /// no longer there (`webcraft_model::data_pages_ok` judges the result).
    SetPageInputs {
        index: usize,
        inputs: Vec<Field>,
    },
    /// Makes the page at `index` an item page of `item`, a collection, reached at `/<slug>/<id>`, or an ordinary page with `None`
    /// (WC-28a). The page's `access` must be at least as strict as the collection's `shown_to`.
    SetPageItem {
        index: usize,
        item: Option<String>,
    },
    /// Gives the page at `index` an Atom feed at `/<slug>.atom` (#203g, `docs/design.md` §37.5), or takes it away with `None`. The
    /// page and its collection must be for anyone, and the page repeats the collection (`webcraft_model::data_pages_ok` judges it).
    SetPageFeed {
        index: usize,
        feed: Option<webcraft_model::PageFeed>,
    },
    /// Sets who a page may show the rows of `collection` to, or hides them again with `None` (WC-28a, `docs/design.md` §24.1). The
    /// designer's alone, as [`Command::SetRole`]: refused without `designer`, which is never read from JSON, so no agent, file or
    /// script can open data to a page. It is not in the agent tool schema.
    SetShownTo {
        collection: String,
        shown_to: Option<Access>,
        #[serde(skip)]
        designer: bool,
    },
    /// Adds a service to the backend (WC-26a, `docs/design.md` §22): a name, owning nothing. The first service takes everything the
    /// backend has (every collection and flow), so a site never sits half-split; a later one starts empty.
    AddService {
        id: String,
    },
    /// Removes a service, refused while it owns a collection or a flow: move them first. If it was the front, there is none.
    RemoveService {
        id: String,
    },
    /// Renames a service, and the `front` that named it.
    RenameService {
        from: String,
        to: String,
    },
    /// Moves a flow, a collection, or both (give `flow`, `collection` or both) to another service. Both in one step is how a flow
    /// goes with the collection it uses. Refused when it would break the data rule: a flow only reads its own service's
    /// collections, and the sentence names the node that would.
    MoveToService {
        #[serde(default)]
        flow: Option<String>,
        #[serde(default)]
        collection: Option<String>,
        service: String,
    },
    /// Sets the service that serves the pages (`front`), or clears it with `null`.
    SetFront {
        service: Option<String>,
    },
}

/// Where [`Command::InsertNode`] puts a node: at this exit of this node.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct After {
    pub node: String,
    pub port: Port,
}
