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

/// The tools, in the order the README lists them.
pub const TOOL_NAMES: [&str; 9] = ["outline", "get_element", "apply", "undo", "redo", "select", "check", "fits", "page_html"];

/// What a tool does to the open site, for the client's approval prompts and for the window's wait
/// on a request that outlasts its time. `None` for a name that is not a tool.
pub fn effect(name: &str) -> Option<Effect> {
    match name {
        "outline" | "get_element" | "check" | "fits" | "page_html" => Some(Effect::ReadOnly),
        // Select moves the person's selection and open page, which the site does not hold.
        "apply" | "undo" | "redo" | "select" => Some(Effect::Edits),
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
    ]
}
