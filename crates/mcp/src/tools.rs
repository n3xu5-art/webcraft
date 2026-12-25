//! The tools an agent is offered (WC-11b): what each one does, what it changes and what it takes,
//! as `craft-mcp-server`'s definitions. Each tool's name is the method the open window answers
//! (`webcraft_ui::App::control`), and its arguments are checked here by `check_arguments` and
//! again by the window.
//!
//! Every tool acts on the document open in the person's WebCraft window, through the same commands
//! and the same `Document` as the editor, so the person sees each change and can undo it. None of
//! them takes a file path: opening, saving, exporting and importing wait for the suite's shared
//! folder lock (RFC-0015), which is WC-11c. A `path` is the child indices of an element.

use craft_mcp_server::{Effect, object, tool};
use serde_json::{Value, json};

use crate::command::command_schema;
use crate::parts::{integer, path};

/// The most commands one `apply` takes; the window refuses a longer list.
pub const MAX_COMMANDS: usize = 500;

/// The tools, in the order the README lists them. The last eleven speak in the client's terms (`docs/design.md` §14.6). None
/// of them, and nothing else here, can set the designer's say-so, hand a site over or take it back, set who may change what,
/// make a draft the live site, put a version back, or name a file.
pub const TOOL_NAMES: [&str; 26] = [
    "outline",
    "get_element",
    "apply",
    "undo",
    "redo",
    "select",
    "check",
    "fits",
    "page_html",
    "review_notes",
    "accept_note",
    "dismiss_note",
    "pages",
    "find",
    "change_text",
    "replace_picture",
    "add_section_like",
    "make_draft",
    "ask_to_publish",
    "publish_status",
    "ask_to_put_back",
    "versions",
    "site_guide",
    "list_widgets",
    "insert_widget",
    "site_rating",
];

/// What a tool does to the open site, for the client's approval prompts and for the window's wait
/// on a request that outlasts its time. `None` for a name that is not a tool.
pub fn effect(name: &str) -> Option<Effect> {
    match name {
        "outline" | "get_element" | "check" | "fits" | "page_html" | "review_notes" | "pages" | "find" | "publish_status" | "versions"
        | "site_guide" | "list_widgets" | "site_rating" => Some(Effect::ReadOnly),
        // Select moves the person's selection and open page, which the site does not hold. The two asks put a question in the
        // person's window and change nothing themselves; replace_picture opens a picker for the person.
        "apply" | "undo" | "redo" | "select" | "accept_note" | "dismiss_note" | "change_text" | "replace_picture" | "add_section_like"
        | "ask_to_publish" | "ask_to_put_back" | "insert_widget" => Some(Effect::Edits),
        // Makes a draft on the host the person connected: a private copy, never the live site.
        "make_draft" => Some(Effect::Files),
        _ => None,
    }
}

fn page(what: &str) -> Value {
    integer(what)
}

/// The definition of `apply`'s argument: the command schema's definitions, and the command itself
/// as one more, so every `$ref` resolves from the root of the argument's schema.
fn apply_schema() -> Value {
    let mut command = command_schema();
    let mut defs = match command.get_mut("$defs").map(Value::take) {
        Some(Value::Object(defs)) => defs,
        _ => serde_json::Map::new(),
    };
    if let Some(root) = command.as_object_mut() {
        root.remove("$schema");
        root.remove("$defs");
    }
    defs.insert("command".to_owned(), command);
    let mut schema = object(
        json!({"commands": {
            "type": "array",
            "items": {"$ref": "#/$defs/command"},
            "minItems": 1,
            "maxItems": MAX_COMMANDS,
            "description": "The commands, applied in order to the open page. All or nothing: the first one the document refuses stops everything and nothing is changed.",
        }}),
        &["commands"],
    );
    schema["$defs"] = Value::Object(defs);
    schema
}

/// Every tool's definition, as `tools/list` serves it.
pub fn tool_list() -> Vec<Value> {
    let element_path = || path("Child indices from the page body down: [1, 0] is the first child of the second element.");
    vec![
        tool(
            "outline",
            "Outline of the site",
            "Reads the open site: its name and language, its pages (number, slug and title), which page is open, what is selected, and the \
             element tree of a page with each element's path, HTML tag, layer name and an excerpt of its text. Changes nothing.",
            object(json!({"page": page("A page by its number, from 0; the open page when left out.")}), &[]),
            Effect::ReadOnly,
        ),
        tool(
            "get_element",
            "One element",
            "Reads one element of a page as the site file holds it (tag, name, text, layout, sizes, style, overrides, children). Changes nothing.",
            object(json!({"path": element_path(), "page": page("A page by its number; the open page when left out.")}), &["path"]),
            Effect::ReadOnly,
        ),
        tool(
            "apply",
            "Change the site",
            "Changes the site open in the person's WebCraft window: applies edit commands to the open page (select another page first), in \
             order, all or nothing. The person sees each change, and each command is one undo step they can undo in the window. The document \
             judges every command and refuses one that breaks its rules, with a sentence saying why; use fits to see what is allowed.",
            apply_schema(),
            Effect::Edits,
        ),
        tool(
            "undo",
            "Undo one step",
            "Changes the site open in the person's WebCraft window by undoing the last change there, whoever made it. Says whether there was anything to undo.",
            object(json!({}), &[]),
            Effect::Edits,
        ),
        tool(
            "redo",
            "Redo one step",
            "Changes the site open in the person's WebCraft window by redoing the step that was last undone there. Says whether there was anything to redo.",
            object(json!({}), &[]),
            Effect::Edits,
        ),
        tool(
            "select",
            "Select an element",
            "Selects an element, opening its page first when it is on another, so the person sees what you mean. Changes nothing in the site; \
             it moves the selection and the open page in the person's window. With no arguments it clears the selection.",
            object(json!({"page": page("A page by its number; stays on the open page when left out."), "path": element_path()}), &[]),
            Effect::Edits,
        ),
        tool(
            "check",
            "Check the site",
            "Lists the problems a designer should look at (a page with no main element or no h1, skipped heading levels, empty links and \
             buttons, low contrast), as the Problems area shows them, with the page and the element's path. Changes nothing.",
            object(json!({}), &[]),
            Effect::ReadOnly,
        ),
        tool(
            "fits",
            "What fits where",
            "Says what the editor would offer for the selected element (or the one at path): where each Insert item would go or why it \
             can't, which of Delete, Duplicate and the moves work, and which tags the element can become. Changes nothing.",
            object(json!({"path": path("Child indices from the page body down, of an element of the open page; the selection when left out.")}), &[]),
            Effect::ReadOnly,
        ),
        tool(
            "page_html",
            "A page as HTML and CSS",
            "Reads the page as export would write it: its HTML file and the site's stylesheet, as text, from the document in memory. Writes \
             no file and changes nothing.",
            object(json!({"page": page("A page by its number; the open page when left out.")}), &[]),
            Effect::ReadOnly,
        ),
        tool(
            "review_notes",
            "The reader's notes",
            "Lists the notes a reader of a review draft sent or saved, which the person opened in their WebCraft window (File, Open Notes). \
             Each has a stable note_id, its kind (blank, answer, comment, photo, file or general), its page, the element's path and layer \
             name, the reader's words, and whether accepting it would apply something (has_proposal, with a sentence saying what). Answers \
             and comments are read, not applied. Notes the person hasn't opened are not here, and no tool opens a file by path. Changes \
             nothing.",
            object(json!({}), &[]),
            Effect::ReadOnly,
        ),
        tool(
            "accept_note",
            "Accept a reader's note",
            "Changes the site open in the person's WebCraft window by accepting one proposal from review_notes: a blank's words go into its \
             element, or a picture is saved into the site's folder under images/ (never over a file) and shown in its slot. One undo step \
             in the window. The document judges it as it does any change, so a handed-over site refuses what its designer protected, with a \
             sentence. A video is saved and not placed. A note with has_proposal false has nothing to accept.",
            object(json!({"note_id": {"type": "string", "minLength": 1, "description": "The note_id from review_notes."}}), &["note_id"]),
            Effect::Edits,
        ),
        tool(
            "dismiss_note",
            "Dismiss a reader's note",
            "Puts one note from review_notes away for this session, after it has been read or handled. Changes nothing in the site; it is \
             not saved, so opening the same notes again lists it again if it is still open.",
            object(json!({"note_id": {"type": "string", "minLength": 1, "description": "The note_id from review_notes."}}), &["note_id"]),
            Effect::Edits,
        ),
        tool(
            "pages",
            "The site's pages and what is on them",
            "Reads every page of the open site: its sections and their elements, each with its path, layer name, what kind of thing it is \
             (heading, paragraph, picture, link, button, section), its words, a picture's description, where a link goes, and whether you may \
             change it (mayChange: anything, words_and_pictures or nothing). Changes nothing. Read the site guide first.",
            object(json!({}), &[]),
            Effect::ReadOnly,
        ),
        tool(
            "find",
            "Find words on the site",
            "Looks on every page for elements whose visible words contain the text, ignoring case, and says where each is (page, path, name, \
             kind) and whether you may change it. At most 100 are listed. Changes nothing.",
            object(json!({"text": {"type": "string", "minLength": 1, "maxLength": 200, "description": "The words to look for."}}), &["text"]),
            Effect::ReadOnly,
        ),
        tool(
            "change_text",
            "Change an element's words",
            "Changes the words of one element (a heading, a paragraph, a button, a link's words), or where a link goes (href: a page of this \
             site by its name, or an address). The person watches it happen in their window and can undo it. A part the designer locked \
             refuses with a sentence saying who to ask. Say at least one of text and href.",
            object(
                json!({
                    "path": element_path(),
                    "page": page("A page by its number; the open page when left out."),
                    "text": {"type": "string", "maxLength": 20000, "description": "The new words."},
                    "href": {"type": "string", "maxLength": 2000, "description": "For a link: the name of a page of this site, or a web address."},
                }),
                &["path"],
            ),
            Effect::Edits,
        ),
        tool(
            "replace_picture",
            "Ask for a new picture",
            "Opens a question in the person's WebCraft window asking them to choose a new picture for one picture element; the picture keeps \
             its description unless they write a new one. You never name a file: the person chooses it in their own file picker. Returns at \
             once, and changes the picture's file only when the person has chosen one. Use get_element afterwards to see the result.",
            object(json!({"path": element_path(), "page": page("A page by its number; the open page when left out.")}), &["path"]),
            Effect::Edits,
        ),
        tool(
            "add_section_like",
            "Add a section like another",
            "Changes the site by copying one element and everything in it, right after the original, and selects the copy; then change its \
             words with change_text. Refused with a sentence for a part the designer locked.",
            object(json!({"path": element_path(), "page": page("A page by its number; the open page when left out.")}), &["path"]),
            Effect::Edits,
        ),
        tool(
            "make_draft",
            "Make a draft",
            "Makes a private draft of the site on the host the person connected, as the Publish area's Make a draft button does. Changes \
             nothing in the site and never the live site. Returns at once; call publish_status in a moment for the draft's link.",
            object(json!({}), &[]),
            Effect::Files,
        ),
        tool(
            "ask_to_publish",
            "Ask to make a draft the live site",
            "Shows the person the question \"Claude asks: make draft N the live site?\" in their WebCraft window and returns at once. It changes \
             nothing: only the person's own click on the confirm button makes anything live, and Esc or Cancel declines. Call publish_status to \
             see whether they said waiting, approved or declined. Only one question is open at a time.",
            object(
                json!({"draft": {"type": "string", "description": "The draft's label or id from versions; the newest draft when left out."}}),
                &[],
            ),
            Effect::Edits,
        ),
        tool(
            "publish_status",
            "Where the last question stands",
            "Says whether the last ask_to_publish or ask_to_put_back is waiting, approved or declined, what came of it once approved, the \
             latest draft's link and whether WebCraft is still working with the host. Changes nothing.",
            object(json!({}), &[]),
            Effect::ReadOnly,
        ),
        tool(
            "ask_to_put_back",
            "Ask to put an older version back",
            "Shows the person the question \"Claude asks: put version N back as the live site?\" and returns at once. It changes nothing; only \
             the person's confirm button does. Call publish_status to see their answer.",
            object(json!({"version": {"type": "string", "minLength": 1, "description": "The version's label or id from versions."}}), &["version"]),
            Effect::Edits,
        ),
        tool(
            "versions",
            "The host's versions",
            "Lists the versions the host keeps (drafts waiting for approval, the live one and ones that were live), with a state for each. \
             WebCraft asks the host as it answers, so call it again in a moment if the list is empty. Changes nothing.",
            object(json!({}), &[]),
            Effect::ReadOnly,
        ),
        tool(
            "site_guide",
            "The site guide",
            "Returns the site guide: what the site is, what may be changed, what is locked, the brand, who to ask and how to publish. Read it \
             first. The same text is the resource webcraft://site-guide. Changes nothing.",
            object(json!({}), &[]),
            Effect::ReadOnly,
        ),
        tool(
            "list_widgets",
            "The rated widgets",
            "Lists the catalogue's widgets (a navigation bar, a card, a question-and-answer list) with each one's id, name, rating, what the \
             rating means in words, who gets to see a visitor's data because of it (visitorsData) and the day it was rated. A rating is a code like AS42-JD: the first digit is accessibility (0 to 5), \
             the second security and privacy (0 to 4), X is not rated, and letters say needs JavaScript (J), contacts another origin (T), \
             stores something on the device (D) or checked by a person (M). Every digit is decided by checks a machine ran, not by hand. \
             min keeps only the widgets at or above it on both digits (min: \"AS32\"); a digit that isn't rated is below every digit. Changes \
             nothing.",
            object(
                json!({"min": {"type": "string", "pattern": "^AS[0-5X][0-4X]$", "description": "The lowest rating wanted, like AS32: accessibility 3 or more and security 2 or more."}}),
                &[],
            ),
            Effect::ReadOnly,
        ),
        tool(
            "insert_widget",
            "Insert a widget",
            "Changes the site open in the person's WebCraft window by inserting a widget from list_widgets into the open page, as Insert, Widget… does: after the element at path (or inside it, when \
             it doesn't fit after), or after the selection, or at the end of the page. The document judges it like any added element, so a \
             part the designer locked refuses it, with a sentence saying who to ask. The person sees it happen and can undo it. Anything \
             that brings another party in (a third-party feature) is refused: those are added in WebCraft's window.",
            object(
                json!({"id": {"type": "string", "minLength": 1, "maxLength": 64, "description": "The widget's id from list_widgets."}, "path": element_path()}),
                &["id"],
            ),
            Effect::Edits,
        ),
        tool(
            "site_rating",
            "The site's rating",
            "Says how the whole site rates: its code (the weakest of its pages, each the weakest of its parts), what the code means in \
             words, the part that sets each digit (so you know what to change to raise it), every page's code, and who gets to see a visitor's data and because of what. A hand-drawn page of text \
             and images can rate well; its links and buttons hold it at A2; widgets placed from the catalogue and left as they were rate \
             what they were rated; code WebCraft can't check makes a page X. Changes nothing.",
            object(json!({}), &[]),
            Effect::ReadOnly,
        ),
    ]
}
