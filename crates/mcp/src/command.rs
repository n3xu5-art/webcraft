//! The schema of an edit command (`webcraft_edit::Command`).

use serde_json::{Value, json};

use crate::model::{agent_model_defs, component_file, component_sha256, part_name, version_id};
use crate::parts::{DIALECT, array, boolean, constant, def, defs, integer, nullable, number, obj, one_of, path, string, without_empty_descriptions};

/// One command: `{"command": name, ...}`, the fields of `webcraft_edit::Command`'s variant in camelCase.
fn command(name: &str, props: Value, required: &[&str], desc: &str) -> Value {
    let mut all = serde_json::Map::new();
    all.insert("command".to_owned(), constant(name));
    if let Value::Object(own) = props {
        all.extend(own);
    }
    let mut required: Vec<&str> = required.to_vec();
    required.insert(0, "command");
    obj(Value::Object(all), &required, desc)
}

fn group() -> Value {
    nullable(integer("Ties together the edits of one typing session or gesture: one undo step. Null or left out for none."))
}

/// The JSON Schema of one edit command. `webcraft-cli apply` reads an array of them.
pub fn command_schema() -> Value {
    let p = || path("Child indices from the page body down: [1, 0] is the first child of the second element.");
    let at = |what: &str| path(what);
    let index = |what: &str| integer(what);
    let commands = vec![
        command(
            "add",
            json!({"parent": at("The parent; [] is the page body."), "index": index("Where among its children; the number of children appends."), "element": def("element")}),
            &["parent", "index", "element"],
            "Inserts an element into the open page.",
        ),
        command("delete", json!({"path": p()}), &["path"], "Removes the element and everything in it."),
        command("duplicate", json!({"path": p()}), &["path"], "Inserts a copy of the element right after it."),
        command(
            "move",
            json!({"path": p(), "parent": at("The new parent, as the page is before the move."), "index": index("The position after the element has left its old place.")}),
            &["path", "parent", "index"],
            "Moves an element; refused into itself.",
        ),
        command("setTag", json!({"path": p(), "tag": def("tag")}), &["path", "tag"], "Changes the element's HTML tag."),
        command(
            "setName",
            json!({"path": p(), "name": string("The layer name."), "group": group()}),
            &["path", "name"],
            "Renames the element's layer.",
        ),
        command(
            "setText",
            json!({"path": p(), "text": nullable(string("The text, or null for none.")), "group": group()}),
            &["path"],
            "Sets the text inside the element.",
        ),
        command(
            "setIsland",
            json!({"path": p(), "source": string("The code, as text; at most 65536 bytes."), "group": group()}),
            &["path", "source"],
            "Sets the source of a code island; refused for any other element.",
        ),
        command(
            "setPageCode",
            json!({"page": index("The page."), "code": nullable(def("pageCode")), "group": group()}),
            &["page"],
            "Sets a page's code, or clears it with null; refused without exactly one marker line.",
        ),
        command(
            "setLayout",
            json!({"path": p(), "layout": def("layout")}),
            &["path", "layout"],
            "Sets the element's own layout; free is refused (use unlayout).",
        ),
        command("setWidth", json!({"path": p(), "length": def("length")}), &["path", "length"], "Sets the element's width."),
        command("setHeight", json!({"path": p(), "length": def("length")}), &["path", "length"], "Sets the element's height."),
        command("setStyle", json!({"path": p(), "style": def("style")}), &["path", "style"], "Sets the element's style."),
        command(
            "setOverride",
            json!({"path": p(), "breakpoint": string("A breakpoint id of the site."), "overrides": nullable(def("overrides"))}),
            &["path", "breakpoint"],
            "Sets the element's overrides at a breakpoint, or clears them with null.",
        ),
        command(
            "addPage",
            json!({"index": index("Where; the number of pages appends."), "page": def("page")}),
            &["index", "page"],
            "Inserts a page.",
        ),
        command(
            "editPage",
            json!({"index": index("The page."), "slug": string("a-z, 0-9 and -."), "title": string("The document title.")}),
            &["index", "slug", "title"],
            "Changes a page's name and title.",
        ),
        command(
            "removePage",
            json!({"index": index("The page.")}),
            &["index"],
            "Removes a page; refused for the last page and for one still linked to.",
        ),
        command("movePage", json!({"from": index("The page."), "to": index("Where it ends up.")}), &["from", "to"], "Moves a page."),
        command("addBreakpoint", json!({"breakpoint": def("breakpoint")}), &["breakpoint"], "Adds a breakpoint."),
        command(
            "editBreakpoint",
            json!({"id": string("The breakpoint."), "minWidth": number("The new minimum width in CSS pixels, 0 or more.")}),
            &["id", "minWidth"],
            "Changes a breakpoint's width; its id stays.",
        ),
        command(
            "removeBreakpoint",
            json!({"id": string("The breakpoint.")}),
            &["id"],
            "Removes a breakpoint; refused while an element overrides it.",
        ),
        command("addToken", json!({"token": def("token")}), &["token"], "Adds a colour to the end of the site's list."),
        command(
            "editToken",
            json!({"id": string("The colour."), "token": def("token")}),
            &["id", "token"],
            "Replaces a colour; a new id is written into everything that used the old one.",
        ),
        command("removeToken", json!({"id": string("The colour.")}), &["id"], "Removes a colour; refused while the theme or an element uses it."),
        command("addFont", json!({"font": def("font")}), &["font"], "Adds a font to the end of the site's list."),
        command(
            "editFont",
            json!({"id": string("The font."), "font": def("font")}),
            &["id", "font"],
            "Replaces a font; a new id is written into everything that used the old one.",
        ),
        command("removeFont", json!({"id": string("The font.")}), &["id"], "Removes a font; refused while the theme or an element uses it."),
        command(
            "setTheme",
            json!({"theme": def("theme")}),
            &["theme"],
            "Sets the page's background and text paints, its font and line height, and where a light/dark switch saves its choice.",
        ),
        command(
            "setProfile",
            json!({"profile": def("profile")}),
            &["profile"],
            "Sets the profile the site holds itself to: none, or onion (no script, nothing loaded from another origin, no sign-in on another origin). Under onion what breaks a rule is a problem, and export and serve refuse the site. Refused while the site is handed over.",
        ),
        command(
            "setCanaryDays",
            json!({"days": json!({"type": "integer", "minimum": webcraft_model::MIN_CANARY_DAYS, "maximum": webcraft_model::MAX_CANARY_DAYS, "description": "After how many days the operator's signed canary is called stale in `webcraft-cli serve`'s status, at least 1."})}),
            &["days"],
            "Sets after how many days the signed canary is called stale (14 unless set). Refused while the site is handed over.",
        ),
        command(
            "setStyleIsland",
            json!({
                "source": string("The stylesheet code, or empty to clear it. At most 262144 bytes. No @import, and url() only to a file in the site's folder."),
                "group": group()
            }),
            &["source"],
            "Sets the site's stylesheet code, kept as text and written at the end of style.css, or clears it. It is never parsed.",
        ),
        command(
            "addMirror",
            json!({"mirror": def("mirror")}),
            &["mirror"],
            "Adds a mirror: another version of the site, published from the same design with its own profile, name and sign-in. Refused while the site is handed over.",
        ),
        command(
            "editMirror",
            json!({"id": version_id(), "mirror": def("mirror")}),
            &["id", "mirror"],
            "Replaces a mirror; a new id is written into the elements that named the old one. Refused while the site is handed over.",
        ),
        command(
            "removeMirror",
            json!({"id": version_id()}),
            &["id"],
            "Removes a mirror; refused while an element is shown only there, and while the site is handed over.",
        ),
        command(
            "setShownOn",
            json!({"path": p(), "on": json!({"type": "array", "items": version_id(), "maxItems": webcraft_model::MAX_MIRRORS + 1, "description": "main and mirrors' ids; empty for every version."})}),
            &["path", "on"],
            "Says which versions of the site show an element and what is in it. Refused while the site is handed over.",
        ),
        command(
            "setPart",
            json!({"path": p(), "part": nullable(part_name())}),
            &["path", "part"],
            "Makes an element a part that pages share, with every element of the site that is the same as it: from then on a change of one, by any command, is a change of all in the same undo step. Of a part, the new name of all its copies. null makes this copy an element of its own page again. To put a part on another page, add {\"part\": \"its-name\"}. Refused when another part has the name, when the element is in a part or holds one, and while the site is handed over.",
        ),
        command(
            "setIslandScripts",
            json!({"scripts": json!({"type": "string", "enum": webcraft_model::IslandScripts::ALL.map(webcraft_model::IslandScripts::word), "description": "blocked: island scripts don't run under `webcraft-cli serve` (the default). hashed: each page's policy allows the inline scripts its HTML islands hold, by their exact text."})}),
            &["scripts"],
            "Sets whether the inline scripts of the site's HTML islands may run when `webcraft-cli serve` serves it. Each script is allowed by its exact text; a changed script is blocked until the site is served again. Refused while the site is handed over.",
        ),
        command(
            "setSitemap",
            json!({"on": boolean("true: export writes sitemap.xml when the version has a public address (the default). false: it writes none.")}),
            &["on"],
            "Sets whether export writes sitemap.xml, listing every page anyone may see, when the version has a public address. Refused while the site is handed over.",
        ),
        command(
            "editSite",
            json!({"name": string("Not empty."), "lang": string("A BCP 47 language tag.")}),
            &["name", "lang"],
            "Sets the site's name and language.",
        ),
        command(
            "unlayout",
            json!({"path": p(), "rects": array(def("rect"), "One rectangle per child, in order.")}),
            &["path", "rects"],
            "Makes the element a drawing and gives its children these rectangles.",
        ),
        command(
            "setDrawn",
            json!({"path": p(), "rect": def("rect"), "group": group()}),
            &["path", "rect"],
            "Moves or resizes a drawn child of a drawing.",
        ),
        command("draw", json!({"parent": at("A drawing."), "rect": def("rect")}), &["parent", "rect"], "Adds a box at the end of a drawing."),
        command(
            "applyProposal",
            json!({"path": p(), "proposal": def("proposal")}),
            &["path", "proposal"],
            "Replaces a drawing with a reflow proposal.",
        ),
        command(
            "setReviewMark",
            json!({"path": p(), "mark": nullable(def("reviewMark"))}),
            &["path"],
            "Sets the review mark of an element (a blank to fill, a question, a section to comment on, a slot for a picture), or clears it with null.",
        ),
        command(
            "setRole",
            json!({"path": p(), "role": def("role")}),
            &["path", "role"],
            "Sets who may change an element once the site is handed over. Only the designer at the window can do this: it is refused here.",
        ),
        command(
            "setTokenRole",
            json!({"id": string("The colour."), "role": def("role")}),
            &["id", "role"],
            "Sets who may change a colour once the site is handed over. Only the designer at the window can do this: it is refused here.",
        ),
        command(
            "setHandover",
            json!({"on": crate::parts::boolean("True hands the site over: roles then decide who may change what. False takes it back.")}),
            &["on"],
            "Hands the site over or takes it back. Only the designer at the window can do either: it is refused here.",
        ),
        command(
            "setDesigner",
            json!({"who": nullable(json!({"type": "string", "maxLength": webcraft_model::MAX_DESIGNER_CHARS, "description": "Who the client should ask, in one line."}))}),
            &[],
            "Sets who the client should ask, or clears it with null. Only the designer at the window can do this: it is refused here.",
        ),
        command(
            "addThirdParty",
            json!({"parent": at("The parent; [] is the page body."), "index": index("Where among its children."), "element": def("element")}),
            &["parent", "index", "element"],
            "Adds a video from another party. Only the designer at the window can do this, after confirming what it sends: it is refused here.",
        ),
        command(
            "setVideo",
            json!({
                "path": p(),
                "host": json!({"type": "string", "enum": ["youtube"]}),
                "id": string("The host's video id: exactly 11 letters, digits, - or _."),
                "title": string("The video's title."),
                "poster": nullable(string("A picture inside the site's folder, or null.")),
                "load": json!({"type": "string", "enum": ["player", "posterFirst"]}),
            }),
            &["path", "host", "id", "title", "load"],
            "Changes a video's fields. Only the designer at the window can do this: it is refused here.",
        ),
        command(
            "setHandoverNote",
            json!({"note": nullable(json!({"type": "string", "maxLength": webcraft_model::MAX_HANDOVER_NOTE_CHARS, "description": "The designer's own words to the client."}))}),
            &[],
            "Sets the designer's note to the client, or clears it with null. Only the designer at the window can do this: it is refused here.",
        ),
        command(
            "addCollection",
            json!({"collection": def("collection")}),
            &["collection"],
            "Adds a collection to the site's backend; refused when its name is used or a field kind isn't valid.",
        ),
        command(
            "renameCollection",
            json!({"from": string("The collection."), "to": string("The new name.")}),
            &["from", "to"],
            "Renames a collection, and every reference and node that named it.",
        ),
        command(
            "removeCollection",
            json!({"name": string("The collection.")}),
            &["name"],
            "Removes a collection; refused while a reference or a node names it.",
        ),
        command(
            "addField",
            json!({"collection": string("The collection."), "field": def("field")}),
            &["collection", "field"],
            "Adds a field to the end of a collection.",
        ),
        command(
            "renameField",
            json!({"collection": string("The collection."), "from": string("The field."), "to": string("The new name.")}),
            &["collection", "from", "to"],
            "Renames a field, and the filters, inputs and wires that named it.",
        ),
        command(
            "removeField",
            json!({"collection": string("The collection."), "name": string("The field.")}),
            &["collection", "name"],
            "Removes a field; refused while a node's input names it.",
        ),
        command("addFlow", json!({"flow": def("flow")}), &["flow"], "Adds a flow: a trigger and, optionally, its nodes."),
        command(
            "renameFlow",
            json!({"from": string("The flow."), "to": string("The new name.")}),
            &["from", "to"],
            "Renames a flow, and every form and service that named it.",
        ),
        command("removeFlow", json!({"id": string("The flow.")}), &["id"], "Removes a flow; refused while a form names it."),
        command(
            "addNode",
            json!({"flow": string("The flow."), "node": def("node")}),
            &["flow", "node"],
            "Adds a node to a flow. Its wires and exits must name nodes the flow already has.",
        ),
        command(
            "renameNode",
            json!({"flow": string("The flow."), "from": string("The node."), "to": string("The new name.")}),
            &["flow", "from", "to"],
            "Renames a node, and the start, exits and wires that named it.",
        ),
        command(
            "removeNode",
            json!({"flow": string("The flow."), "node": string("The node.")}),
            &["flow", "node"],
            "Removes a node; refused while the flow starts at it or a node goes on to it or reads from it.",
        ),
        command(
            "wireInput",
            json!({"flow": string("The flow."), "node": string("The node."), "input": string("The node's input."), "from": nullable(def("input"))}),
            &["flow", "node", "input"],
            "Wires an input from another node's output or a literal, or clears it with null; refused unless the kinds match.",
        ),
        command(
            "setNext",
            json!({
                "flow": string("The flow."),
                "node": string("The node."),
                "port": json!({"type": "string", "enum": ["next", "then", "else", "each", "done"], "description": "The exit; only the exits the node's kind has."}),
                "to": nullable(string("The node that runs after, or null for none.")),
            }),
            &["flow", "node", "port"],
            "Sets which node runs after a node at an exit; refused when the nodes would run in a circle that isn't a forEach's each.",
        ),
        command(
            "setStart",
            json!({"flow": string("The flow."), "to": nullable(string("The first node, or null for none."))}),
            &["flow"],
            "Sets the first node a flow runs.",
        ),
        command(
            "setField",
            json!({"collection": string("The collection."), "field": def("field")}),
            &["collection", "field"],
            "Replaces the field of the collection that has this field's name with this one (its kind, settings and whether it is required); rename a field with renameField.",
        ),
        command(
            "setTrigger",
            json!({"flow": string("The flow."), "trigger": def("trigger")}),
            &["flow", "trigger"],
            "Replaces a flow's trigger; refused while a wire reads a request value the new trigger doesn't have.",
        ),
        command(
            "setNodeKind",
            json!({"flow": string("The flow."), "node": string("The node."), "kind": def("nodeKind")}),
            &["flow", "node", "kind"],
            "Replaces a node's settings with others of the same kind (a store goes to another collection); inputs the new settings no longer have are dropped.",
        ),
        command(
            "setComponent",
            json!({
                "flow": string("The flow."),
                "node": string("The node, which must be a component."),
                "file": component_file(),
                "sha256": component_sha256(),
                "inputs": array(def("field"), "The inputs it declares, at most 32."),
                "outputs": array(def("field"), "The outputs it declares, at most 32."),
            }),
            &["flow", "node", "file", "sha256", "inputs", "outputs"],
            "Sets a component node's file, hash and declared inputs and outputs; its grants stay as they are. What a component may reach is granted by the designer alone, in WebCraft's window, and no command here can grant anything: a component you add reaches nothing.",
        ),
        command(
            "insertNode",
            json!({
                "flow": string("The flow."),
                "node": def("node"),
                "after": nullable(obj(
                    json!({
                        "node": string("The node to put it after."),
                        "port": json!({"type": "string", "enum": ["next", "then", "else", "each", "done"], "description": "The exit of that node; only the exits its kind has."}),
                    }),
                    &["node", "port"],
                    "Where it goes: the new node's next exit takes over where this exit went, and this exit goes to it. Null or left out: it becomes the start.",
                )),
            }),
            &["flow", "node"],
            "Adds a node and links it in, as one step; refused when a node that ends or branches the flow would have to go in front of another.",
        ),
        command(
            "liftNode",
            json!({"flow": string("The flow."), "node": string("The node.")}),
            &["flow", "node"],
            "Removes a node and closes the gap: whatever went to it goes where its next went. Refused while a node reads data from it or an exit other than next still goes somewhere.",
        ),
        command(
            "moveNode",
            json!({
                "flow": string("The flow."),
                "node": string("The node to move."),
                "after": nullable(obj(
                    json!({
                        "node": string("The node to put it after."),
                        "port": json!({"type": "string", "enum": ["next", "then", "else", "each", "done"], "description": "The exit of that node; only the exits its kind has."}),
                    }),
                    &["node", "port"],
                    "Where it goes, as for insertNode. Null or left out: it becomes the start.",
                )),
            }),
            &["flow", "node"],
            "Moves a node to another place in its flow, as one step: out as liftNode takes it out, in as insertNode puts it in. Its inputs and other exits go with it. Refused where it already is, inside its own branches, and where insertNode would refuse it.",
        ),
        command(
            "sealForm",
            json!({
                "flow": string("A flow a form starts."),
                "to": string("The list of keys to seal for: the file seal/<to>.pub.asc in the folder serve keeps its data in. a-z first, then a-z, 0-9 and _, at most 32."),
            }),
            &["flow", "to"],
            "Seals what the form sends, as one step: a Seal node first, taking every value of the form; stores keep its sealed value and no plain one, a notice carries the sealed value, and nothing else gets a plain value. Refused when the flow already seals what its form sends. It seals more and never less, so it is open to agents.",
        ),
        command(
            "addProvider",
            json!({"provider": def("provider")}),
            &["provider"],
            "Adds a way to sign in; refused for a used id, a bad label or issuer, or a ninth provider.",
        ),
        command(
            "removeProvider",
            json!({"id": string("The provider's id.")}),
            &["id"],
            "Removes a provider; refused while it is the last and a page or flow still needs sign-in.",
        ),
        command(
            "setProvider",
            json!({"provider": def("provider")}),
            &["provider"],
            "Replaces the provider that has this id with this one (its kind and label).",
        ),
        command(
            "addRole",
            json!({"name": string("The role's name: a-z first, then a-z, 0-9 and _, at most 32.")}),
            &["name"],
            "Adds a role for an access to name.",
        ),
        command(
            "removeRole",
            json!({"name": string("The role.")}),
            &["name"],
            "Removes a role; refused while an access of a page or a flow names it.",
        ),
        command(
            "renameRole",
            json!({"from": string("The role."), "to": string("Its new name.")}),
            &["from", "to"],
            "Renames a role, and every access that named it.",
        ),
        command(
            "keepRoleApart",
            json!({"role": string("The role."), "notWith": {"type": "array", "items": string("Another role."), "maxItems": webcraft_model::MAX_ROLES}}),
            &["role", "notWith"],
            "Says which other roles nobody has while they have this one, such as a mediator who can't be one of the people who run the site. An empty list lets it go.",
        ),
        command(
            "setFlowAccess",
            json!({"flow": string("The flow."), "access": def("access")}),
            &["flow", "access"],
            "Sets who may ask for a flow; refused for a role the site doesn't have, with no provider, and for a flow a schedule or a message starts.",
        ),
        command(
            "setPageAccess",
            json!({"index": index("The page."), "access": def("access")}),
            &["index", "access"],
            "Sets who may see a page, as setFlowAccess does for a flow. A static export can't keep it private: only webcraft-cli serve does.",
        ),
        command(
            "setPageFeed",
            json!({"index": index("The page."), "feed": nullable(def("pageFeed"))}),
            &["index", "feed"],
            "Gives a page a feed (Atom, or a podcast's RSS 2.0 when it names an audio field), or takes it away with null. Refused unless the page and the collection are for anyone, the page repeats the collection, and the collection has an item page.",
        ),
        command(
            "setPageInputs",
            json!({"index": index("The page."), "inputs": json!({"type": "array", "items": def("field"), "maxItems": webcraft_model::MAX_PAGE_INPUTS, "description": "The values a flow's answer gives the page."})}),
            &["index", "inputs"],
            "Sets the inputs of a page: what a hole outside a repeat may name, and what a flow's answer gives it. Refused for an item page.",
        ),
        command(
            "setPageItem",
            json!({"index": index("The page."), "item": nullable(string("The collection; null makes it an ordinary page."))}),
            &["index", "item"],
            "Makes a page an item page, reached at /<slug>/<id> and showing that row of the collection, or an ordinary page with null. Refused unless the collection is shown to people the page is for: only the designer sets that.",
        ),
        command(
            "addService",
            json!({"id": string("The service's name: a-z first, then a-z, 0-9 and _, at most 32.")}),
            &["id"],
            "Adds a service. The first one takes every collection and flow the backend has; a later one starts empty.",
        ),
        command("removeService", json!({"id": string("The service.")}), &["id"], "Removes a service; refused while it owns a collection or a flow."),
        command(
            "renameService",
            json!({"from": string("The service."), "to": string("Its new name.")}),
            &["from", "to"],
            "Renames a service, and the front that named it.",
        ),
        command(
            "moveToService",
            json!({
                "flow": nullable(string("The flow to move.")),
                "collection": nullable(string("The collection to move.")),
                "service": string("The service it goes to."),
            }),
            &["service"],
            "Moves a flow, a collection or both (give at least one; both together is how a flow goes with the collection it uses) to another service. Refused when a flow would then read a collection of another service; the sentence names the node.",
        ),
        command(
            "setFront",
            json!({"service": nullable(string("The service that serves the pages."))}),
            &["service"],
            "Sets the service that serves the pages, or clears it with null.",
        ),
    ];
    let mut defs_list = agent_model_defs();
    defs_list.extend(proposal_defs());
    let mut schema = json!({"oneOf": commands});
    schema["$schema"] = json!(DIALECT);
    schema["title"] = json!("WebCraft edit command");
    schema["description"] = json!(
        "One change to a site, as webcraft-cli apply reads it (an array of these). Each is judged by the document: a command that matches may still be refused."
    );
    schema["$defs"] = defs(defs_list);
    without_empty_descriptions(schema)
}

/// `webcraft_reflow`'s `Proposal`, `Item` and `Note`.
fn proposal_defs() -> Vec<(&'static str, Value)> {
    use crate::parts::{bare, variant};
    vec![
        (
            "proposal",
            obj(
                json!({"layout": def("layout"), "items": array(def("item"), "In reading order."), "notes": array(def("note"), "")}),
                &["layout", "items", "notes"],
                "A layout for one drawing, as the reflow step proposes it.",
            ),
        ),
        (
            "item",
            one_of(vec![
                variant(
                    "child",
                    obj(
                        json!({"index": integer("An original child."), "width": def("length"), "height": def("length")}),
                        &["index", "width", "height"],
                        "",
                    ),
                ),
                variant(
                    "group",
                    obj(
                        json!({"name": string("The new group's layer name."), "rect": def("rect"), "width": def("length"), "height": def("length"), "proposal": def("proposal")}),
                        &["name", "rect", "width", "height", "proposal"],
                        "",
                    ),
                ),
            ]),
        ),
        (
            "note",
            one_of(vec![
                variant("unevenGaps", array(number(""), "")),
                bare("mixedAlignment"),
                bare("reordered"),
                bare("fixedColumns"),
                variant("rowGapDiffers", obj(json!({"column": number(""), "row": number("")}), &["column", "row"], "")),
            ]),
        ),
    ]
}
