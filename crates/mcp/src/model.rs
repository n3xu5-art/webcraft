//! The definitions of what the model holds, as `serde` writes it (`webcraft-model`): the same names,
//! tags and camelCase keys. Shared by both schemas.

use serde_json::{Value, json};

use crate::parts::{array, bare, boolean, def, nullable, number, numbers, obj, one_of, one_of_strings, string, variant};

/// Every definition of the model, for `$defs`.
pub(crate) fn model_defs() -> Vec<(&'static str, Value)> {
    let mut all = backend_defs(true);
    all.extend(base_defs());
    all
}

/// The definitions an agent's commands are checked against: as [`model_defs`], except that a component node has no `grants` at all. What a
/// component may reach is the designer's to grant (WC-27a, `docs/design.md` §23.1), so the schema an agent is shown has no word for it,
/// and a command that carries one doesn't match.
pub(crate) fn agent_model_defs() -> Vec<(&'static str, Value)> {
    let mut all = backend_defs(false);
    all.extend(base_defs());
    all
}

fn base_defs() -> Vec<(&'static str, Value)> {
    vec![
        (
            "colour",
            json!({"type": "string", "pattern": "^#([0-9a-fA-F]{6}|[0-9a-fA-F]{8})$", "description": "A colour as #rrggbb, or #rrggbbaa when it is not opaque."}),
        ),
        (
            "paint",
            json!({"anyOf": [def("colour"), obj(json!({"token": string("The id of a colour of the site.")}), &["token"], "")],
                   "description": "A colour, or {\"token\": id} for a colour the site names."}),
        ),
        (
            "token",
            obj(
                json!({"id": string("a-z, 0-9 and -, as a page name."), "name": string("What the editor shows."), "light": def("colour"), "dark": nullable(def("colour")), "role": def("role")}),
                &["id", "name", "light"],
                "A colour chosen once and used by id.",
            ),
        ),
        (
            "generic",
            one_of_strings(
                &[
                    "serif",
                    "sans-serif",
                    "monospace",
                    "cursive",
                    "fantasy",
                    "system-ui",
                    "ui-serif",
                    "ui-sans-serif",
                    "ui-monospace",
                    "ui-rounded",
                    "math",
                    "emoji",
                    "fangsong",
                ],
                "The CSS generic family that ends a font's stack.",
            ),
        ),
        (
            "fontFile",
            obj(
                json!({
                    "family": string("Which of the font's families this face is of."),
                    "src": string("A file in the site's own folder, like fonts/Barlow-600.woff2: no scheme, no leading /, no ..; a .woff2, .woff, .ttf or .otf file."),
                    "weight": json!({"type": "integer", "minimum": 1, "maximum": 1000, "description": "The face's weight."}),
                    "italic": boolean("An italic face."),
                }),
                &["family", "src", "weight"],
                "One face of a family, written as @font-face.",
            ),
        ),
        (
            "font",
            obj(
                json!({
                    "id": string("a-z, 0-9 and -, as a page name; not a colour's id."),
                    "name": string("What the editor shows."),
                    "families": array(string("1 to 64 characters, none of \" ' \\ ; , { } < >, not a CSS keyword."), "Up to 8 families to try in order."),
                    "generic": def("generic"),
                    "files": array(def("fontFile"), "Up to 32 faces from the site's own folder."),
                }),
                &["id", "name", "generic"],
                "A font chosen once and used by id.",
            ),
        ),
        ("case", one_of_strings(&["asWritten", "upper", "lower", "capitalize"], "How text is cased when shown; the text stays as typed.")),
        (
            "theme",
            obj(
                json!({
                    "page": def("paint"),
                    "text": def("paint"),
                    "font": nullable(string("The body's font, by id.")),
                    "lineHeight": nullable(number("The body's line height, a multiple of the font size above 0 and at most 10.")),
                    "remember": nullable(string("The localStorage key a light/dark switch saves the reader's choice under: 1 to 64 of A-Z, a-z, 0-9, -, _, . and :. Without one the choice lasts until the page is left.")),
                }),
                &["page", "text"],
                "The page's own paints, font and line height, and where a light/dark switch saves its choice.",
            ),
        ),
        (
            "style",
            obj(
                json!({
                    "background": nullable(def("paint")),
                    "color": nullable(def("paint")),
                    "fontSize": nullable(number("Font size in CSS pixels.")),
                    "font": nullable(string("A font of the site, by id.")),
                    "weight": nullable(json!({"type": "integer", "minimum": 1, "maximum": 1000, "description": "Font weight; 700 is bold."})),
                    "lineHeight": nullable(number("A multiple of the font size, above 0 and at most 10.")),
                    "letterSpacing": nullable(number("In em, -1 to 1.")),
                    "case": nullable(def("case")),
                    "align": nullable(one_of_strings(&["start", "center", "end"], "The side the lines stand against, by the way the language is read. A child has its parent's.")),
                }),
                &[],
                "Visual styling.",
            ),
        ),
        (
            "rect",
            obj(
                json!({"x": number("CSS pixels from the left."), "y": number("CSS pixels from the top."), "w": number("Width above 0."), "h": number("Height above 0.")}),
                &["x", "y", "w", "h"],
                "A drawn rectangle in CSS pixels, within 100000 of the origin.",
            ),
        ),
        (
            "length",
            one_of(vec![
                bare("auto"),
                bare("fill"),
                variant("px", number("CSS pixels.")),
                variant("max", number("Fill the parent up to this many CSS pixels.")),
            ]),
        ),
        ("track", one_of(vec![variant("fr", number("A share of the free space.")), variant("px", number("CSS pixels.")), bare("auto")])),
        ("align", one_of_strings(&["start", "center", "end", "stretch", "spaceBetween"], "")),
        ("direction", one_of_strings(&["row", "column"], "")),
        (
            "stack",
            obj(
                json!({"direction": def("direction"), "gap": number("CSS pixels."), "wrap": boolean(""), "padding": numbers(4, "Top, right, bottom, left, in CSS pixels."), "main": def("align"), "cross": def("align")}),
                &["direction", "gap", "wrap", "padding", "main", "cross"],
                "A row or column of children (flexbox).",
            ),
        ),
        (
            "grid",
            obj(
                json!({"columns": array(def("track"), ""), "gap": number("CSS pixels."), "padding": numbers(4, "Top, right, bottom, left, in CSS pixels.")}),
                &["columns", "gap", "padding"],
                "A grid of tracks.",
            ),
        ),
        ("layout", one_of(vec![bare("flow"), variant("stack", def("stack")), variant("grid", def("grid")), bare("free")])),
        (
            "overrides",
            obj(
                json!({"layout": nullable(def("layout")), "width": nullable(def("length"))}),
                &[],
                "What a breakpoint changes; null keeps the value from below.",
            ),
        ),
        (
            "href",
            one_of(vec![
                variant("page", string("A page's slug.")),
                variant("url", string("Any other address.")),
                variant(
                    "hole",
                    string(
                        "The name of a hole (a field of the repeat's row or of the item page, or an input of the page) that webcraft-cli serve fills the address with: only a path on the site or an https:// or http:// address is let through there. contact.name follows the reference contact.",
                    ),
                ),
                variant(
                    "row",
                    obj(
                        json!({
                            "page": string("An item page, by its slug: it shows one row of the row's collection, and everyone who sees the link may open it."),
                            "row": string("Which row, where the link stands: id for that row itself, or a reference's name for the row it refers to. Left out: id."),
                        }),
                        &["page"],
                        "One row's own page, /page/id: webcraft-cli serve writes the address.",
                    ),
                ),
            ]),
        ),
        ("alt", one_of(vec![variant("text", string("What the image shows.")), bare("decorative")])),
        ("scope", one_of_strings(&["col", "row"], "Which cells a header cell heads.")),
        (
            "rowFilter",
            one_of(vec![
                obj(
                    json!({"field": backend_name("A field of the collection."), "value": string("An input of the page; on an item page, id or a field of its row. person.id is whoever is signed in, for a person field, on a page that isn't for anyone. In a flow's total, the name of an input of the node, which a value is wired into."), "and": nullable(def("rowFilter"))}),
                    &["field", "value"],
                    "Keeps the rows whose field equals that value, and that pass and's filter too, if there is one.",
                ),
                obj(
                    json!({"field": backend_name("A field of the collection."), "is": def("literal"), "and": nullable(def("rowFilter"))}),
                    &["field", "is"],
                    "Keeps the rows whose field is this, whatever the page: a value the field can hold.",
                ),
                obj(
                    json!({"field": backend_name("A field of the collection."), "isNot": def("literal"), "and": nullable(def("rowFilter"))}),
                    &["field", "isNot"],
                    "Keeps the rows whose field is anything but this, no value included.",
                ),
                obj(
                    json!({"field": backend_name("A date field of the collection."), "beforeDay": days(), "and": nullable(def("rowFilter"))}),
                    &["field", "beforeDay"],
                    "Keeps the rows whose day is before the one this many days from today, in the site's time zone. 0: before today, which is late.",
                ),
                obj(
                    json!({"field": backend_name("A date field of the collection."), "fromDay": days(), "and": nullable(def("rowFilter"))}),
                    &["field", "fromDay"],
                    "Keeps the rows whose day is the one this many days from today, or later.",
                ),
                obj(
                    json!({
                        "field": backend_name("A text, email, address or choice field of the collection."),
                        "finds": obj(
                            json!({
                                "input": backend_name("The name of a text input of the page, in a form with no action and no flow: a search form, which asks for the page again. Not month, and nothing that starts with after."),
                                "also": json!({"type": "array", "items": backend_name("Another such field to look in.")}),
                            }),
                            &["input"],
                            "What the visitor typed, and where else to look for it.",
                        ),
                        "and": nullable(def("rowFilter")),
                    }),
                    &["field", "finds"],
                    "A search: keeps the rows that have each word typed as the start of a word in one of the fields, and every row when nothing is typed. On a page only, not in a flow.",
                ),
            ]),
        ),
        (
            "holeWhen",
            one_of(vec![
                obj(json!({"is": def("literal")}), &["is"], "The value is this: one the field can hold."),
                obj(json!({"isNot": def("literal")}), &["isNot"], "The value is anything but this, or there is none."),
                obj(
                    json!({"value": {"const": "person.id"}}),
                    &["value"],
                    "The value, of a person field, is whoever is signed in. On a page that isn't for anyone.",
                ),
            ]),
        ),
        (
            "islandSyntax",
            one_of_strings(
                &["jsx", "tsx", "solidJsx", "solidTsx", "vue", "svelte", "astro", "nunjucks", "liquid", "goTemplate", "jinja", "html"],
                "The language a piece of code is written in. html is an element only: a page's code is never HTML.",
            ),
        ),
        (
            "pageCode",
            obj(
                json!({
                    "syntax": def("islandSyntax"),
                    "source": string("The rest of a component file, as text: kept as it is, never read or run by WebCraft; at most 1048576 bytes. Exactly one line holds only the syntax's marker, where the page's markup goes: {/* webcraft:content */} in jsx, tsx, solidJsx and solidTsx, <!-- webcraft:content --> in vue, svelte and astro, {# webcraft:content #} in nunjucks and jinja, {% comment %}webcraft:content{% endcomment %} in liquid, {{/* webcraft:content */}} in goTemplate. html is not a page's code."),
                }),
                &["syntax", "source"],
                "What is around a page's markup in a framework's component file.",
            ),
        ),
        (
            "tag",
            one_of(vec![
                json!({"type": "object", "properties": {"type": {"type": "string", "enum": ["header", "nav", "main", "section", "article", "aside", "footer", "div", "p", "ul", "ol", "li", "button", "figure", "figcaption", "blockquote", "table", "caption", "thead", "tbody", "tr", "td", "details", "summary", "submit", "signOut"]}}, "required": ["type"], "additionalProperties": false}),
                json!({"type": "object", "properties": {"type": {"const": "carousel"}}, "required": ["type"], "additionalProperties": false, "description": format!("Slides seen one at a time, moved by the visitor and never by themselves. The element's text is its label, spoken and never drawn (one line, at most {} characters). Its children are the slides, at least {}, each anything a div may hold. Never inside a link, a button or another carousel.", webcraft_model::MAX_CAROUSEL_LABEL_CHARS, webcraft_model::MIN_SLIDES)}),
                variant(
                    "heading",
                    json!({"type": "integer", "minimum": 0, "maximum": 255, "description": "1 to 6; others are written as the nearest."}),
                ),
                variant("a", obj(json!({"href": def("href")}), &["href"], "")),
                variant(
                    "img",
                    obj(
                        json!({"src": string("The image's address, or hole:name for a value of the row it stands in: a picture a visitor sent, or the path of a file of the site. Its alt text may then hold other values of the row, such as {title}. Without a value the image is left out."), "alt": def("alt")}),
                        &["src", "alt"],
                        "",
                    ),
                ),
                variant("th", obj(json!({"scope": def("scope")}), &["scope"], "")),
                variant(
                    "form",
                    obj(
                        json!({
                            "action": json!({"type": "string", "maxLength": webcraft_model::MAX_ACTION_BYTES, "pattern": "^(/[^\\s\"'<>\\\\?#`]*)?$", "description": "A path on the site's own server, like /contact, or empty for not set (the check says so). It posts with method post and needs no script."}),
                            "flow": json!({"type": "string", "pattern": NAME_PATTERN, "description": "The flow of the site's backend this form sends to: its controls are the flow's fields, so each control's name is a field name (a-z, 0-9 and _). The flow must exist and be triggered by a form."}),
                        }),
                        &[],
                        "A form. Fields, labels and the submit button stand only inside one; a form is never inside another.",
                    ),
                ),
                variant(
                    "label",
                    obj(
                        json!({"for": json!({"type": "string", "pattern": "^[A-Za-z0-9_-]{1,64}$", "description": "The id of a field, text area or select of the same form this label names. Left out when the label wraps its control instead. Never free text: an id that names no control is refused."})}),
                        &[],
                        "The words that name a control.",
                    ),
                ),
                variant(
                    "input",
                    obj(
                        json!({
                            "kind": json!({"type": "string", "enum": ["text", "email", "url", "tel", "number", "date", "checkbox", "radio", "picture", "hidden"], "description": "The input's type; picture is a file field that takes a JPEG, PNG or WebP."}),
                            "name": json!({"type": "string", "pattern": "^[A-Za-z0-9_-]{1,64}$", "description": "What the form sends it as. Unique in its form, except radios (or checkboxes) with different values that share a name."}),
                            "id": json!({"type": "string", "pattern": "^[A-Za-z0-9_-]{1,64}$", "description": "For a label to point at; unique on the page; not on a hidden field."}),
                            "required": json!({"type": "boolean", "description": "Not for a hidden field."}),
                            "placeholder": json!({"type": "string", "maxLength": webcraft_model::MAX_PLACEHOLDER_CHARS, "description": "One line; text, email, url, tel and number only. Not a label."}),
                            "value": json!({"type": "string", "maxLength": webcraft_model::MAX_VALUE_CHARS, "description": "The starting value; what a radio or hidden field sends (required for those); what a checkbox sends when ticked."}),
                            "min": json!({"type": "string", "description": "The smallest number, or the earliest day as YYYY-MM-DD. Number and date only."}),
                            "max": json!({"type": "string", "description": "The largest number, or the latest day as YYYY-MM-DD. Number and date only."}),
                            "from": string("In place of value: the hole it starts from, filled by webcraft-cli serve, such as id (hidden) or email on an item page. The field must hold every value the hole may have. A radio or checkbox keeps its value and is ticked when the hole's says so. The flow must check what comes back, like anything a browser sends."),
                        }),
                        &["kind", "name"],
                        "A field. It holds no children and no text. It needs a label (a wrapping one, or one that points at its id), or the check reports it.",
                    ),
                ),
                variant(
                    "textarea",
                    obj(
                        json!({
                            "name": json!({"type": "string", "pattern": "^[A-Za-z0-9_-]{1,64}$"}),
                            "id": json!({"type": "string", "pattern": "^[A-Za-z0-9_-]{1,64}$"}),
                            "required": json!({"type": "boolean"}),
                            "placeholder": json!({"type": "string", "maxLength": webcraft_model::MAX_PLACEHOLDER_CHARS}),
                            "value": json!({"type": "string", "maxLength": webcraft_model::MAX_VALUE_CHARS, "description": "The starting text: no control characters but line breaks, and no line break first."}),
                            "from": string("In place of value: the hole it starts from, a text, filled by webcraft-cli serve."),
                        }),
                        &["name"],
                        "Several lines of text. It holds no children and no text of its own.",
                    ),
                ),
                variant(
                    "select",
                    obj(
                        json!({
                            "name": json!({"type": "string", "pattern": "^[A-Za-z0-9_-]{1,64}$"}),
                            "id": json!({"type": "string", "pattern": "^[A-Za-z0-9_-]{1,64}$"}),
                            "required": json!({"type": "boolean"}),
                            "from": string("The hole whose value is chosen to begin with, filled by webcraft-cli serve: a choice whose options are all here, or with rows a reference to a row of them. When the value may be left out, the first option has an empty value."),
                            "rows": obj(
                                json!({"collection": backend_name(""), "label": backend_name("The field whose value names the row: required, and one short value.")}),
                                &["collection", "label"],
                                "The rows it chooses among, filled by webcraft-cli serve: it sends the id of the row chosen, so its field is a reference. Its only option child is then the empty one. The page is at least as strict as the collection's shownTo.",
                            ),
                        }),
                        &["name"],
                        "A choice among its option children, and nothing else.",
                    ),
                ),
                variant(
                    "option",
                    obj(
                        json!({"value": json!({"type": "string", "maxLength": webcraft_model::MAX_VALUE_CHARS, "description": "What the form sends; empty for no choice made, on the first option only. The words a reader sees are the element's text: one line, no space at either end."})}),
                        &["value"],
                        "One choice; only directly inside a select.",
                    ),
                ),
                variant(
                    "markdown",
                    obj(
                        json!({"flavour": json!({"type": "string", "enum": ["gfm"], "description": "Which Markdown: gfm is CommonMark with GitHub's tables and strikethrough, the default."}),
                            "from": string("In place of its own text: the hole whose text is read as Markdown, filled by webcraft-cli serve. For what visitors write: their headings go under the page's, their links lead only to http, https and the site itself, and pictures are written as their words.")}),
                        &[],
                        "Markdown kept as written, in the element's text (at most 256 KiB); export writes headings, lists, quotes, code, tables and links from it, never raw HTML. It holds no children.",
                    ),
                ),
                variant(
                    "media",
                    obj(
                        json!({
                            "kind": json!({"type": "string", "enum": ["audio", "video"], "description": "Audio or a video."}),
                            "sources": json!({"type": "array", "minItems": 1, "maxItems": webcraft_model::MAX_MEDIA_SOURCES, "items": json!({"type": "string", "maxLength": webcraft_model::MAX_MEDIA_PATH_BYTES}), "description": "The files it plays, paths inside the site's folder in the order the browser tries them, each once: .mp4, .m4v or .webm for a video; .mp3, .m4a, .ogg, .oga, .opus, .webm, .flac or .wav for audio."}),
                            "poster": json!({"type": "string", "maxLength": webcraft_model::MAX_POSTER_BYTES, "description": "A video's picture inside the site's folder, shown before it plays: .jpg, .jpeg, .png, .webp or .avif. Not for audio."}),
                            "tracks": json!({"type": "array", "maxItems": webcraft_model::MAX_MEDIA_TRACKS, "description": "A video's WebVTT tracks; not for audio. At most one of each kind is on at the start.", "items": obj(
                                json!({
                                    "src": json!({"type": "string", "maxLength": webcraft_model::MAX_MEDIA_PATH_BYTES, "description": "A .vtt file inside the site's folder."}),
                                    "kind": json!({"type": "string", "enum": ["captions", "subtitles", "descriptions", "chapters"], "description": "What the track holds."}),
                                    "lang": string("Its language, a BCP 47 tag like en or fr-CA."),
                                    "label": json!({"type": "string", "minLength": 1, "maxLength": webcraft_model::MAX_TRACK_LABEL_CHARS, "description": "What the player's menu calls it: one line."}),
                                    "default": json!({"type": "boolean", "description": "Whether it is on at the start."}),
                                }),
                                &["src", "kind", "lang", "label"],
                                "",
                            )}),
                            "transcript": def("href"),
                            "loops": json!({"type": "boolean", "description": "Whether it starts again when it ends."}),
                            "speech": json!({"type": "boolean", "description": "Whether it has speech, true unless said; with speech the checks ask for captions, a transcript and descriptions as WCAG does."}),
                        }),
                        &["kind", "sources"],
                        "Audio or a video of the site's own files, played by the browser's own player in a figure with its caption: never autoplayed, never from another site. The element's text is its title (one line, at most 200 characters). The transcript is a page of the site or a file of its folder. It holds no children.",
                    ),
                ),
                variant(
                    "modeSwitch",
                    obj(
                        json!({"toDark": string("The label shown in light mode."), "toLight": string("The label shown in dark mode.")}),
                        &["toDark", "toLight"],
                        "A button that switches the page between light and dark mode; it holds no text and no children. Labels are 1 to 80 characters on one line.",
                    ),
                ),
                variant(
                    "video",
                    obj(
                        json!({
                            "host": json!({"type": "string", "enum": ["youtube"], "description": "Whose player it is."}),
                            "id": json!({"type": "string", "pattern": "^[A-Za-z0-9_-]{11}$", "description": "The host's video id: exactly 11 letters, digits, - or _."}),
                            "title": json!({"type": "string", "minLength": 1, "maxLength": webcraft_model::MAX_VIDEO_TITLE_CHARS, "description": "The video's title: one line, it names the player and the link."}),
                            "poster": json!({"type": "string", "maxLength": webcraft_model::MAX_POSTER_BYTES, "description": "A .jpg, .jpeg, .png, .webp or .avif picture inside the site's folder, for the poster-first form only."}),
                            "load": json!({"type": "string", "enum": ["player", "posterFirst"], "description": "player loads the host as the page loads; posterFirst loads it only when the reader asks."}),
                        }),
                        &["host", "id", "title", "load"],
                        "A video from another party. Only the designer, in WebCraft's window, adds or changes one; an agent's command that would is refused. It holds no children and no text.",
                    ),
                ),
                variant(
                    "island",
                    obj(
                        json!({"syntax": def("islandSyntax"), "source": string("The code, as text: kept as it is, never read or run by WebCraft; at most 65536 bytes. An island holds no children and no text.")}),
                        &["syntax", "source"],
                        "Code WebCraft can't draw, kept for the framework that can.",
                    ),
                ),
                variant(
                    "hole",
                    obj(
                        json!({"name": string("What the hole is filled with: inside a repeat a field of its collection or id, on an item page a field of the item collection or id, elsewhere an input of the page. A dot follows one reference: contact.name is the name of the row that contact refers to."), "needed": boolean("Leaves out the element that holds this hole when there is no value, so a paragraph \"Phone:\" isn't drawn with no number after it. Not directly in a repeat, main, table cell, summary or label."), "when": nullable(def("holeWhen"))}),
                        &["name"],
                        "Inline text that webcraft-cli serve fills with a value; a static export leaves it empty. It holds no children and no text.",
                    ),
                ),
                variant(
                    "total",
                    obj(
                        json!({
                            "collection": backend_name("The collection whose rows are counted; the page must be at least as strict as its shownTo."),
                            "filter": nullable(def("rowFilter")),
                            "sum": nullable(backend_name("A number field of the collection to add up. Left out: how many rows there are.")),
                        }),
                        &["collection"],
                        "How many rows there are, or what a number field of theirs comes to, as text where a hole may stand, but not inside a repeat. webcraft-cli serve works it out for each visit; a static export leaves it empty.",
                    ),
                ),
                variant(
                    "repeat",
                    obj(
                        json!({
                            "collection": backend_name("The collection whose rows it draws; its shownTo is set by the designer, and the page must be at least as strict."),
                            "filter": nullable(def("rowFilter")),
                            "empty": nullable(string("The words drawn as a paragraph when there are no rows: one line, no space at either end.")),
                            "order": nullable(obj(
                                json!({"field": backend_name("A field of the collection."), "desc": boolean("Largest first.")}),
                                &["field"],
                                "Orders the rows by a field; newest first when left out.",
                            )),
                            "limit": json!({"type": "integer", "minimum": 1, "description": "The most rows it draws at once, the rest a More link away. Left out: every row."}),
                            "group": nullable(obj(
                                json!({
                                    "field": backend_name("A required date or date-and-time field of the collection."),
                                    "by": json!({"type": "string", "enum": ["month"], "description": "What the rows are grouped by."}),
                                    "level": json!({"type": "integer", "minimum": 2, "maximum": 6, "description": "The level of each group's heading. Left out: 2."}),
                                }),
                                &["field", "by"],
                                "Groups the rows by the month of a date field, each group under a heading with the month and year in the site's language and time zone. A grouped repeat is ordered by that field, earliest first unless order says desc.",
                            )),
                        }),
                        &["collection"],
                        "A container drawn once for each row of a collection by webcraft-cli serve; it holds what a div holds, and a hole inside it names a field of the row. A static export draws its children once with the holes empty. Not inside another repeat.",
                    ),
                ),
                variant(
                    "monthGrid",
                    obj(
                        json!({
                            "collection": backend_name("The collection whose rows it shows; an item page must show one row of it, and the page must be at least as strict as its shownTo."),
                            "field": backend_name("A required date or date-and-time field: the day each row is on, in the site's time zone."),
                            "title": backend_name("The field each row's link is named by, or id."),
                        }),
                        &["collection", "field", "title"],
                        "A month of rows as a calendar, filled by webcraft-cli serve: a table with the month as its caption, a column a weekday and a row a week, each day linking to the item page of every row on it. Previous month and Next month are links (?month=2026-11). At most one a page, outside every repeat, never inside a link or button. It holds no children and no text; a static export writes an empty box.",
                    ),
                ),
                variant(
                    "served",
                    obj(
                        json!({
                            "part": json!({"type": "string", "enum": ["signIn", "signUp", "recover", "password", "recoveryCode", "sessions", "sealed", "sealedKeys", "canary"], "description": "signIn: the form for the site's own accounts, and a link for each other provider. signUp: the form that makes an account, then its recovery code, once. recover: a new password with that code. password: changes the password of whoever is signed in. recoveryCode: gives them a new code in place of the old one. sessions: lists where they are signed in, by day, with a button to sign out there. sealed: says that everything the forms of its page send is sealed, what that protects and what it doesn't, and that the form is closed when no key can be used; publishing is refused if a field of them isn't sealed. sealedKeys: the same, with each key's fingerprint, which can lead to a person's name on a key server. canary: when the operator last signed the site's canary, whether that is too old, and how to check it without this site. The parts for a password and an account need accounts of the site's own (a local provider)."}),
                        }),
                        &["part"],
                        "A part whose fields and words are fixed, drawn by webcraft-cli serve with no script. No other element can ask for a password, and what is typed there goes to serve. Each at most once a page, outside every form, repeat, details, link and button, never on an item page, never on one that holds code (sessions, sealed, sealedKeys and canary may be), and signIn, signUp and recover only on a page for anyone. It holds no children and no text; a static export writes an empty box. On a site that seals, only the designer adds, changes or removes one.",
                    ),
                ),
            ]),
        ),
        ("element", json!({"anyOf": [def("wholeElement"), def("place")]})),
        (
            "place",
            obj(
                json!({"part": part_name(), "drawn": nullable(def("rect"))}),
                &["part"],
                "A place for a part that the site has: the part stands here, the same as everywhere else. A file has each part once, in parts, and a place wherever it stands; an add command takes one too.",
            ),
        ),
        (
            "wholeElement",
            obj(
                json!({
                    "tag": def("tag"),
                    "name": string("The layer name."),
                    "text": nullable(string("Text inside the element, before its children.")),
                    "layout": def("layout"),
                    "width": def("length"),
                    "height": def("length"),
                    "style": def("style"),
                    "at": json!({"type": "object", "additionalProperties": def("overrides"), "description": "Overrides from a breakpoint up, by breakpoint id."}),
                    "children": array(def("element"), ""),
                    "drawn": nullable(def("rect")),
                    "review": nullable(def("reviewMark")),
                    "role": def("role"),
                    "entry": nullable(def("entryRef")),
                    "part": nullable(part_name()),
                    "shownOn": json!({"type": "array", "items": version_id(), "maxItems": webcraft_model::MAX_MIRRORS + 1, "description": "The versions of the site that show this element and what is in it: main and mirrors' ids. Left out or empty: every version."}),
                }),
                &["tag", "name", "layout", "width", "height", "style", "at", "children"],
                "One element of a page.",
            ),
        ),
        (
            "page",
            obj(
                json!({
                    "slug": string("The file name without .html."),
                    "title": string("The document title. On a page that shows data, a name between braces is the value a hole of that name shows outside every repeat: {title}: My shop."),
                    "body": array(def("element"), "The children of body."),
                    "code": nullable(def("pageCode")),
                    "access": def("access"),
                    "inputs": json!({"type": "array", "items": def("field"), "maxItems": webcraft_model::MAX_PAGE_INPUTS, "description": "The values a flow's answer gives the page; a hole outside a repeat names one. Not on an item page."}),
                    "item": nullable(backend_name("An item page: reached at /<slug>/<id>, showing that row of this collection.")),
                    "feed": nullable(def("pageFeed")),
                }),
                &["slug", "title", "body"],
                "One HTML file.",
            ),
        ),
        (
            "pageFeed",
            obj(
                json!({
                    "collection": backend_name("The collection whose rows are the entries: one the page repeats, shown to anyone."),
                    "title": backend_name("The text field that is an entry's title."),
                    "date": backend_name("The date or date-and-time field that dates an entry; newest first."),
                    "summary": nullable(backend_name("The text field that is an entry's summary.")),
                    "audio": nullable(backend_name("The text field naming each episode's audio, a file in the site's media/ folder such as media/one.mp3. Makes the feed a podcast.")),
                    "transcript": nullable(backend_name("The text field naming each episode's transcript, a WebVTT file in the site's media/ folder. Needs audio.")),
                }),
                &["collection", "title", "date"],
                "The page's feed: Atom at /<slug>.atom, or with audio a podcast, RSS 2.0 at /<slug>.rss. An entry for each row, linked to the row on the collection's item page. The page and the collection must be for anyone.",
            ),
        ),
        (
            "entryRef",
            obj(
                json!({
                    "id": {"type": "string", "pattern": "^[a-z0-9]([a-z0-9-]{0,62}[a-z0-9])?$", "description": "The catalogue entry's id."},
                    "hash": {"type": "string", "pattern": "^[0-9a-f]{64}$", "description": "The structural signature of the entry as it was placed: its elements with the words left out. The element rates as the entry only while it still has that structure."},
                }),
                &["id", "hash"],
                "The catalogue entry (a widget) this element was placed from, on the outermost element of the placed widget. Normally written by Insert → Widget or insert_widget, not by hand.",
            ),
        ),
        (
            "role",
            one_of_strings(
                &["free", "content", "locked"],
                "Who may change an element or a colour once the site is handed over. free (the default, left out of the file): anyone. content: its words, pictures and links, and nothing else; for a colour, the same as locked. locked: nothing, and nothing added to it, taken out of it or moved in it.",
            ),
        ),
        (
            "reviewMark",
            one_of(vec![
                mark(
                    "fill",
                    json!({"id": mark_id(), "label": mark_text("What the client is asked to fill in.")}),
                    &["id", "label"],
                    "A blank to fill: the element's text is a guess to confirm or replace. Sits on an element with text.",
                ),
                mark(
                    "ask",
                    json!({"id": mark_id(), "question": mark_text("The question to the client; line breaks are allowed.")}),
                    &["id", "question"],
                    "A question to the client. The element holds it, has no children, and is left out of the live site.",
                ),
                mark(
                    "note",
                    json!({"label": mark_text("What the comment button says.")}),
                    &["label"],
                    "A section the client may comment on. Sits on a header, footer, main, section, article, aside, nav or div.",
                ),
                mark(
                    "slot",
                    json!({
                        "id": mark_id(),
                        "label": mark_text("What the client is asked to supply."),
                        "ratio": nullable(json!({"type": "array", "items": {"type": "integer", "minimum": 1, "maximum": 65535}, "minItems": 2, "maxItems": 2, "description": "The shape asked for: width, then height, each at least 1."})),
                    }),
                    &["id", "label"],
                    "A place for a picture or video. Sits on an image or an element with no text.",
                ),
            ]),
        ),
        (
            "breakpoint",
            obj(
                json!({"id": string("a-z, 0-9 and -."), "minWidth": number("Minimum viewport width in CSS pixels.")}),
                &["id", "minWidth"],
                "One width from which overrides apply.",
            ),
        ),
        (
            "host",
            json!({
                "description": "Where the site is published, with the settings that are not secret. Never a credential: those are in the keychain.",
                "oneOf": [
                    obj(
                        json!({"provider": {"const": "folder"}, "id": host_id(), "public": public_address(), "path": string("The folder, 1 to 4096 characters with no control characters."), "gate": boolean("Whether a shared word for the draft is kept in the keychain (never the word itself). Left out or false: none is kept."), "liveAtTop": boolean("The live site is at the folder itself and WebCraft's other parts are under _webcraft/. Left out or false: the live site is in live/.")}),
                        &["provider", "id", "path"],
                        "A folder (any host that syncs a folder).",
                    ),
                    obj(
                        json!({
                            "provider": {"const": "sftp"},
                            "id": host_id(), "public": public_address(),
                            "host": string("The server's name or address: letters, digits, . - _ and :, at most 253, not starting with -."),
                            "user": string("The user name: letters, digits, . - and _, not starting with -."),
                            "port": json!({"type": "integer", "minimum": 1, "maximum": 65535, "description": "The SSH port. Left out: 22."}),
                            "path": string("The folder on the server, at most 1024 characters, no .. and not starting with -. Left out or empty: the login folder."),
                            "gate": boolean("Whether a shared word for the draft is kept in the keychain. Left out or false: none is kept."),
                            "liveAtTop": boolean("The live site is at the folder itself and WebCraft's other parts are under _webcraft/. Left out or false: the live site is in live/.")
                        }),
                        &["provider", "id", "host", "user"],
                        "A folder on a server, reached with the computer's own sftp program and the person's own SSH keys. No secret is kept.",
                    ),
                    obj(
                        json!({
                            "provider": {"const": "webdav"},
                            "id": host_id(), "public": public_address(),
                            "url": string("The folder's address: https://, or http:// only to this computer. No user name, spaces, ? or #."),
                            "user": string("The user name for Basic authentication; the password is in the keychain. Left out or empty: none."),
                            "gate": boolean("Whether a shared word for the draft is kept in the keychain. Left out or false: none is kept."),
                            "liveAtTop": boolean("The live site is at the folder itself and WebCraft's other parts are under _webcraft/. Left out or false: the live site is in live/.")
                        }),
                        &["provider", "id", "url"],
                        "A folder on a WebDAV server.",
                    ),
                    obj(
                        json!({
                            "provider": {"const": "s3"},
                            "id": host_id(), "public": public_address(),
                            "endpoint": string("The service's address, such as https://s3.example.com, with no folder after it."),
                            "region": string("1 to 64 characters of a-z, 0-9 and -."),
                            "bucket": string("3 to 63 characters of a-z, 0-9, - and ., not starting or ending with - or .."),
                            "prefix": string("A key prefix inside the bucket, at most 1024 characters, no .., no // and not starting with /. Left out or empty: the top of the bucket."),
                            "pathStyle": boolean("Address the bucket in the path (endpoint/bucket/key) rather than the host name (bucket.endpoint/key). Left out or false: the host name."),
                            "gate": boolean("Whether a shared word for the draft is kept in the keychain. Left out or false: none is kept."),
                            "liveAtTop": boolean("The live site is at the prefix itself and WebCraft's other parts are under _webcraft/. Left out or false: the live site is under live/.")
                        }),
                        &["provider", "id", "endpoint", "region", "bucket"],
                        "An S3-compatible bucket. The access key id and secret are in the keychain.",
                    ),
                    obj(
                        json!({
                            "provider": {"const": "github"},
                            "id": host_id(), "public": public_address(),
                            "owner": string("The account or organisation that owns the repository: letters, digits and -, at most 39, not starting or ending with -."),
                            "repo": string("The repository's name: 1 to 100 characters of letters, digits, - . and _."),
                            "branch": string("The branch GitHub Pages serves, as git names it: no .., no spaces or control characters, not starting with -."),
                            "folder": string("The folder of the repository the site is at the top of (GitHub Pages serves the top or docs). Left out or empty: the top. No .., no //, not starting with - or /."),
                            "gate": boolean("Whether a shared word for the draft is kept in the keychain. Left out or false: none is kept.")
                        }),
                        &["provider", "id", "owner", "repo", "branch"],
                        "A branch of a GitHub repository served by GitHub Pages. The site is always at the top of the folder and WebCraft's other parts are under _webcraft/. The access token is in the keychain.",
                    ),
                    obj(
                        json!({
                            "provider": {"const": "forgejo"},
                            "id": host_id(), "public": public_address(),
                            "base": string("The server's address, such as https://codeberg.org: https://, or http:// only to this computer. No user name, spaces, ? or #."),
                            "owner": string("The user or organisation that owns the repository: letters, digits, - . and _, at most 100."),
                            "repo": string("The repository's name: 1 to 100 characters of letters, digits, - . and _."),
                            "branch": string("The branch the server's pages feature serves, as git names it: no .., no spaces or control characters, not starting with -."),
                            "folder": string("The folder of the repository the site is at the top of. Left out or empty: the top. No .., no //, not starting with - or /."),
                            "gate": boolean("Whether a shared word for the draft is kept in the keychain. Left out or false: none is kept.")
                        }),
                        &["provider", "id", "base", "owner", "repo", "branch"],
                        "A branch of a repository on a Forgejo or Gitea server (Codeberg, or one's own). The site is always at the top of the folder and WebCraft's other parts are under _webcraft/. The access token is in the keychain.",
                    ),
                    obj(
                        json!({
                            "provider": {"const": "netlify"},
                            "id": host_id(), "public": public_address(),
                            "site": string("The Netlify site's id or name: letters, digits, - and ., at most 253, not starting with - or .."),
                            "gate": boolean("Whether a shared word for the draft is kept in the keychain. Left out or false: none is kept.")
                        }),
                        &["provider", "id", "site"],
                        "A Netlify site. Its deploys are the versions. The personal access token is in the keychain.",
                    ),
                    obj(
                        json!({
                            "provider": {"const": "n3xu5"},
                            "id": host_id(), "public": public_address(),
                            "issuer": string("The n3xu5 sign-in address, such as https://sso.n3xu5.art: an origin, https:// (http:// only for 127.0.0.1, [::1] and names ending .test or .localhost), with no path, user name, spaces, ? or #."),
                            "api": string("The n3xu5 co-op's address, such as https://n3xu5.art: an origin, with the same rules as issuer."),
                            "site": {"type": "integer", "minimum": 1, "maximum": 9_007_199_254_740_991u64, "description": "n3xu5's number for the site."},
                            "name": string("The site's name on n3xu5, for people to read. At most 253 characters, no control characters.")
                        }),
                        &["provider", "id", "issuer", "api", "site"],
                        "A member site on n3xu5. Drafts are private links with the review layer; only an owner, signed in on n3xu5.art, makes one live. The sign-in token is in the keychain.",
                    ),
                    obj(
                        json!({
                            "provider": {"const": "cloudflare"},
                            "id": host_id(), "public": public_address(),
                            "account": string("The Cloudflare account id: letters and digits, at most 64."),
                            "worker": string("The Worker's name: 1 to 63 characters of a-z, 0-9 and -, not starting or ending with -.")
                        }),
                        &["provider", "id", "account", "worker"],
                        "One Cloudflare Worker for the site.",
                    ),
                ]
            }),
        ),
        (
            "site",
            obj(
                json!({
                    "name": string(""),
                    "lang": string("A BCP 47 language tag."),
                    "pages": array(def("page"), ""),
                    "breakpoints": array(def("breakpoint"), ""),
                    "tokens": array(def("token"), ""),
                    "fonts": array(def("font"), ""),
                    "theme": def("theme"),
                    "handover": boolean("Whether the site has been handed over: while it is, each element's and colour's role decides who may change it. Left out or false: roles change nothing."),
                    "designer": json!({"type": "string", "maxLength": webcraft_model::MAX_DESIGNER_CHARS, "description": "Who the client should ask, in one line. Agents may read it and never write it."}),
                    "handoverNote": json!({"type": "string", "maxLength": webcraft_model::MAX_HANDOVER_NOTE_CHARS, "description": "The designer's own words to the client. Agents may read it and never write it."}),
                    "host": def("host"),
                    "backend": def("backend"),
                    "profile": def("profile"),
                    "islandScripts": json!({"type": "string", "enum": webcraft_model::IslandScripts::ALL.map(webcraft_model::IslandScripts::word), "description": "Whether the inline scripts of the site's HTML islands may run under `webcraft-cli serve`: hashed allows each by its exact text. Left out: blocked."}),
                    "canaryDays": json!({"type": "integer", "minimum": webcraft_model::MIN_CANARY_DAYS, "maximum": webcraft_model::MAX_CANARY_DAYS, "description": "After how many days the operator's signed canary is called stale in the status of `webcraft-cli serve`. Left out: 14."}),
                    "styleIsland": json!({"type": "string", "maxLength": webcraft_model::MAX_STYLE_ISLAND_BYTES, "description": "Stylesheet rules the model can't hold, kept as text and written at the end of style.css. Left out when empty. No @import, and url() only to a file in the site's folder. Nothing is fetched."}),
                    "timeZone": json!({"type": "string", "maxLength": webcraft_model::MAX_TIME_ZONE_CHARS, "pattern": "^[A-Za-z][A-Za-z0-9_+-]*(/[A-Za-z][A-Za-z0-9_+-]*)*$", "description": "The IANA time zone the site's dates and times are shown in, such as America/New_York. Left out: UTC."}),
                    "sitemap": boolean("Whether export writes sitemap.xml when the version has a public address. Left out: true."),
                    "mirrors": json!({"type": "array", "items": def("mirror"), "maxItems": webcraft_model::MAX_MIRRORS, "description": "Other versions published from this design, such as an onion mirror. The site itself is the version main."}),
                }),
                &["name", "lang", "pages", "breakpoints"],
                "A whole site.",
            ),
        ),
    ]
}

/// The id of a version of the site: `main`, or a mirror's.
pub(crate) fn version_id() -> Value {
    json!({"type": "string", "minLength": 1, "maxLength": webcraft_model::MAX_MIRROR_ID_CHARS, "pattern": "^[a-z0-9-]+$", "description": "A version of the site: 1 to 32 of a-z, 0-9 and -. main is the site itself, and no mirror's id."})
}

/// The name of a part that pages share.
pub(crate) fn part_name() -> Value {
    json!({"type": "string", "pattern": "^[a-z0-9-]+$", "description": "The name of a part that pages share: a-z, 0-9 and -. This element is a copy of it, the same as every other."})
}

/// The id of a host: names its keychain entries.
fn host_id() -> Value {
    json!({"type": "string", "minLength": 1, "maxLength": 64, "pattern": "^[a-z0-9-]{1,64}$", "description": "1 to 64 characters of a-z, 0-9 and -, made when the host is connected."})
}

/// A mirror's address (#203e): judged as a host's public address is.
fn mirror_address() -> Value {
    let mut address = public_address();
    address["description"] = json!(
        "Where people see this version, written as a host's public address is: what the addresses in its sitemap start with. Left out: none, and no sitemap is written for it."
    );
    address
}

/// A host's public address (WC-22b2): where people see the live site.
fn public_address() -> Value {
    json!({"type": "string", "minLength": 1, "maxLength": 2048, "pattern": "^https?://[^@?#\\s\\\\]+$", "description": "Where people see the live site, so the Status tab can check it: https:// or http://, with no user name, password, spaces, ? or #. Left out: not known (a GitHub Pages branch's address is worked out from its settings)."})
}

/// The id of a review mark: unique on its page.
fn mark_id() -> Value {
    json!({"type": "string", "minLength": 1, "maxLength": 64, "pattern": "^[a-z0-9-]{1,64}$", "description": "1 to 64 characters of a-z, 0-9 and -, unique on its page."})
}

/// The words of a review mark.
fn mark_text(desc: &str) -> Value {
    json!({"type": "string", "minLength": 1, "maxLength": 500, "description": format!("1 to 500 characters of plain text, not only spaces. {desc}")})
}

/// One kind of review mark: `{"kind": name, ...}`.
fn mark(kind: &str, props: Value, required: &[&str], desc: &str) -> Value {
    let mut all = serde_json::Map::new();
    all.insert("kind".to_owned(), crate::parts::constant(kind));
    if let Value::Object(own) = props {
        all.extend(own);
    }
    let mut required: Vec<&str> = required.to_vec();
    required.insert(0, "kind");
    obj(Value::Object(all), &required, desc)
}

/// The pattern of a collection's, field's, flow's or node's name (`webcraft_model::name_ok`).
pub(crate) const NAME_PATTERN: &str = "^[a-z][a-z0-9_]{0,31}$";

/// A number of days from today, in a filter.
fn days() -> Value {
    json!({"type": "integer", "minimum": i32::MIN, "maximum": i32::MAX, "description": "Days from today; 0 is today."})
}

fn backend_name(desc: &str) -> Value {
    json!({"type": "string", "pattern": NAME_PATTERN, "description": format!("a-z first, then a-z, 0-9 and _, at most 32. {desc}")})
}

/// The kinds of a field; a list's own `of` is one of these but a list.
fn field_kinds(with_list: bool) -> Value {
    use webcraft_model::{MAX_LONG_TEXT, MAX_OPTION_CHARS, MAX_OPTIONS, MAX_TEXT};
    let tagged = typed;
    let mut kinds = vec![
        tagged(
            "text",
            json!({"max": json!({"type": "integer", "minimum": 1, "maximum": MAX_TEXT, "description": "The most characters."})}),
            &["max"],
            "One line of text.",
        ),
        tagged(
            "longText",
            json!({"max": json!({"type": "integer", "minimum": 1, "maximum": MAX_LONG_TEXT, "description": "The most characters."})}),
            &["max"],
            "Several lines of text.",
        ),
        tagged("email", json!({}), &[], "An email address."),
        tagged("url", json!({}), &[], "An http or https address."),
        tagged(
            "number",
            json!({"min": number("The smallest."), "max": number("The largest."), "whole": boolean("Whole numbers only. Left out or false: any number.")}),
            &[],
            "A number.",
        ),
        tagged("bool", json!({}), &[], "Yes or no."),
        tagged("date", json!({}), &[], "A day, YYYY-MM-DD."),
        tagged("dateTime", json!({}), &[], "A moment, RFC 3339."),
        tagged(
            "choice",
            json!({"options": json!({"type": "array", "items": json!({"type": "string", "minLength": 1, "maxLength": MAX_OPTION_CHARS}), "minItems": 1, "maxItems": MAX_OPTIONS, "description": "One line each, none twice."})}),
            &["options"],
            "One of these.",
        ),
        tagged(
            "ref",
            json!({"collection": backend_name("The collection it refers to; it must exist.")}),
            &["collection"],
            "The id of a row of a collection.",
        ),
        tagged(
            "person",
            json!({}),
            &[],
            "A person, by their opaque id (43 characters of a-z, A-Z, 0-9, - and _): never an email or a name. Kept as text.",
        ),
    ];
    if with_list {
        kinds.push(tagged(
            "sealed",
            json!({}),
            &[],
            "A text encrypted to the operator's OpenPGP keys. Only a seal node makes one, and nothing else fits. For a collection's or a message's field; it can't be compared, filtered or sorted by.",
        ));
        kinds.push(tagged(
            "picture",
            json!({"side": json!({"type": "integer", "minimum": 1, "maximum": webcraft_model::MAX_PICTURE_SIDE, "description": "The most pixels its longer side is kept with. Left out: as many as it has."})}),
            &[],
            "A JPEG, PNG or WebP that a visitor sends with an input of the kind picture. For a collection's or a validate node's field; an image shows it by src hole:name. Nothing can be found, sorted or compared by it. In an update, a wired picture that wasn't sent stays as it was, and an empty literal takes it away.",
        ));
        kinds.push(tagged(
            "sealedPicture",
            json!({}),
            &[],
            "A picture encrypted to the operator's OpenPGP keys. Only a seal node makes one. For a collection's field; a hole of its name on a page offers it as a file, and an image can't show it.",
        ));
        kinds.push(tagged("list", json!({"of": def("itemKind")}), &["of"], "Several of one kind that is not itself a list."));
    }
    one_of(kinds)
}

/// `{"type": name, ...}` for a node, trigger or response.
fn typed(name: &str, props: Value, required: &[&str], desc: &str) -> Value {
    let mut all = serde_json::Map::new();
    all.insert("type".to_owned(), crate::parts::constant(name));
    if let Value::Object(own) = props {
        all.extend(own);
    }
    let mut required: Vec<&str> = required.to_vec();
    required.insert(0, "type");
    obj(Value::Object(all), &required, desc)
}

/// A component's `file`: `components/<name>.wasm`, the name as a collection's is (`webcraft_model::component_name`).
pub(crate) fn component_file() -> Value {
    json!({"type": "string", "pattern": "^components/[a-z][a-z0-9_]{0,31}\\.wasm$", "description": "The component's file in the site's folder: components/<name>.wasm, the name as a collection's is."})
}

/// A component's `sha256`: 64 lower case hexadecimal characters (`webcraft_model::sha256_ok`).
pub(crate) fn component_sha256() -> Value {
    json!({"type": "string", "pattern": "^[0-9a-f]{64}$", "description": "The SHA-256 of the file's exact bytes, in 64 lower case hexadecimal characters. A file that changes doesn't run until the designer accepts the new hash."})
}

/// The `component` node kind (WC-27a, `docs/design.md` §23). `grants` is there only when `with_grants`: an agent is never shown it.
fn component_kind(fields: &dyn Fn(&str) -> Value, with_grants: bool) -> Value {
    let mut props = json!({
        "file": component_file(),
        "sha256": component_sha256(),
        "inputs": fields("The inputs it declares, at most 32: each is an input of that name and kind."),
        "outputs": fields("The outputs it declares, at most 32: each is an output of that name and kind."),
    });
    if with_grants && let Value::Object(map) = &mut props {
        map.insert("grants".to_owned(), def("grants"));
    }
    typed(
        "component",
        props,
        &["file", "sha256"],
        "A WebAssembly component kept in the site's folder, run sandboxed by the server. It reaches nothing but what the designer grants it.",
    )
}

/// What the backend of a site holds (`docs/design.md` §18), as `webcraft-model` writes it.
fn backend_defs(with_grants: bool) -> Vec<(&'static str, Value)> {
    use webcraft_model::{
        MAX_COLLECTIONS, MAX_FIELDS, MAX_FLOWS, MAX_LIST_LIMIT, MAX_NODES, MAX_PROVIDERS, MAX_ROLES, MAX_SERVICES, MAX_SUBJECT_CHARS,
    };
    let fields = |desc: &str| json!({"type": "array", "items": def("field"), "maxItems": MAX_FIELDS, "description": desc});
    let value_ref = || {
        obj(
            json!({"node": json!({"type": "string", "description": "A node of the flow, or trigger for a value of the request."}), "output": string("The output of that node.")}),
            &["node", "output"],
            "A wire: another node's output, or a request value.",
        )
    };
    let mut all = vec![
        (
            "access",
            one_of(vec![
                typed("anyone", json!({}), &[], "Everyone. The default: left out of the file."),
                typed("signedIn", json!({}), &[], "A person who has signed in; the site needs a provider."),
                typed(
                    "role",
                    json!({"name": backend_name("One of the site's roles.")}),
                    &["name"],
                    "A signed-in person with this role, which the site must declare. Never for a flow started by a schedule or a message.",
                ),
                typed(
                    "named",
                    json!({
                        "fields": {"type": "array", "items": string("A person field of the collection."), "minItems": 1, "description": "The fields that name the people a row is for."},
                        "role": nullable(backend_name("A role that sees every row, if there is one.")),
                    }),
                    &["fields"],
                    "Only as a collection's shownTo: each row is for the people it names, such as an order's buyer and seller. An item page answers anyone else as if the row weren't there, and a repeat or total has a filter that keeps the rows where one of those fields is person.id, unless the page is for the role.",
                ),
            ]),
        ),
        (
            "profile",
            one_of_strings(
                &["none", "onion"],
                "The profile the site holds itself to. none is the default and is left out of the file. onion is a hidden service for Tor: no script (no code in the pages, no video, no review layer), nothing loaded from another origin, no sign-in provider on another origin, and a policy that allows nothing else. It proves what WebCraft writes and serves, not your Tor or your server.",
            ),
        ),
        (
            "providerKind",
            one_of(vec![
                typed("n3xu5", json!({}), &[], "Sign in with n3xu5 (https://sso.n3xu5.art). Takes no issuer."),
                typed("google", json!({}), &[], "Sign in with Google. Takes no issuer."),
                typed("github", json!({}), &[], "Sign in with GitHub, by OAuth 2. Takes no issuer."),
                typed(
                    "openId",
                    json!({"issuer": json!({"type": "string", "pattern": "^https://[^@?#\\s\\\\]+$", "maxLength": webcraft_model::MAX_ISSUER_CHARS, "description": "The provider's address: https:// and a host, no user info, query or fragment."})}),
                    &["issuer"],
                    "Any OpenID Connect provider.",
                ),
                typed(
                    "local",
                    json!({"signUp": one_of_strings(
                        &["closed", "invite", "open"],
                        "Who may make an account. closed (the default): only someone holding a code made for one name by `webcraft-cli people add <name>`. invite: anyone holding a code from `webcraft-cli people invite`, which works once, for any name. open: anyone.",
                    )}),
                    &[],
                    "Accounts kept by the site itself: a name and a password, no email, so a lost password and recovery code can't be recovered. The one kind an onion site may use. A site has at most one.",
                ),
            ]),
        ),
        (
            "mirror",
            obj(
                json!({
                    "id": version_id(),
                    "name": json!({"type": ["string", "null"], "minLength": 1, "maxLength": webcraft_model::MAX_MIRROR_NAME_CHARS, "description": "This version's name, when it isn't the site's."}),
                    "profile": def("profile"),
                    "signIn": json!({"type": ["array", "null"], "items": def("provider"), "maxItems": MAX_PROVIDERS, "description": "The ways to sign in to this version, when they aren't the site's. Left out: the site's."}),
                    "address": mirror_address(),
                }),
                &["id"],
                "Another version of the site, published from the same design with its own profile: `webcraft-cli export --mirror` and `serve --mirror` take its id.",
            ),
        ),
        (
            "provider",
            obj(
                json!({
                    "id": backend_name("It names the environment variables the server reads the provider's client id and secret from."),
                    "kind": def("providerKind"),
                    "label": json!({"type": "string", "minLength": 1, "maxLength": webcraft_model::MAX_LABEL_CHARS, "description": "What people see, as plain text on one line."}),
                }),
                &["id", "kind", "label"],
                "A way to sign in.",
            ),
        ),
        ("fieldKind", field_kinds(true)),
        ("itemKind", field_kinds(false)),
        (
            "field",
            obj(
                json!({"name": backend_name("Not id: that is the row's own."), "kind": def("fieldKind"), "required": boolean("A value must be given (a text, not empty). Left out or false: it may be left out."), "unique": boolean("Only on a collection's field, not a longText, bool, list, sealed or picture: no two rows may have the same value; an email's capitals don't count."), "looks": nullable(def("looks"))}),
                &["name", "kind"],
                "One named, typed value.",
            ),
        ),
        (
            "looks",
            obj(
                json!({
                    "starts": {"type": "array", "items": json!({"type": "string", "minLength": 1, "maxLength": webcraft_model::MAX_STARTS_CHARS}), "maxItems": webcraft_model::MAX_STARTS, "description": "What it may begin with. Left out: anything."},
                    "letters": {"enum": ["digits", "hex", "plain", "base64"], "description": "The only characters it may be made of; plain is 0-9, A-Z and a-z."},
                    "min": {"type": "integer", "minimum": 1, "description": "The fewest characters."},
                    "without": json!({"type": "string", "minLength": 1, "maxLength": webcraft_model::MAX_STARTS_CHARS}),
                }),
                &[],
                "What a text must look like, for a value a person pastes in, such as a key or an address. Only on a text or longText of a validate node.",
            ),
        ),
        (
            "collection",
            obj(
                json!({
                    "name": backend_name(""),
                    "fields": fields("Every row also has an id the server makes."),
                    "shownTo": nullable(def("access")),
                }),
                &["name"],
                "A table of rows of the same fields.",
            ),
        ),
        (
            "literal",
            json!({"anyOf": [{"type": "boolean"}, {"type": "number"}, {"type": "string", "maxLength": webcraft_model::MAX_LITERAL_CHARS}], "description": "A value written in the site: yes or no, a number, or text."}),
        ),
        ("input", json!({"anyOf": [value_ref(), def("literal")], "description": "What is wired to an input: another node's output, or a literal."})),
        (
            "trigger",
            one_of(vec![
                typed("form", json!({}), &[], "A form of the site is sent. The forms that name the flow give its fields: their controls."),
                typed(
                    "request",
                    json!({
                        "method": json!({"type": "string", "enum": ["get", "post", "put", "delete"]}),
                        "path": json!({"type": "string", "minLength": 1, "maxLength": webcraft_model::MAX_ACTION_BYTES, "description": "A path on the site's server, like /api/contact, with no query."}),
                        "fields": fields("The query of a get, the JSON body of the rest."),
                    }),
                    &["method", "path"],
                    "An HTTP request.",
                ),
                typed("schedule", json!({"every": json!({"type": "string", "enum": ["hour", "day", "week"]})}), &["every"], "A schedule."),
                typed(
                    "message",
                    json!({"name": backend_name("Another flow sends the message by this name."), "fields": fields("")}),
                    &["name"],
                    "A message from another flow.",
                ),
            ]),
        ),
        (
            "response",
            one_of(vec![
                typed(
                    "page",
                    json!({
                        "page": string("A page of the site, by its slug."),
                        "values": json!({"type": "object", "additionalProperties": def("input"), "maxProperties": webcraft_model::MAX_PAGE_INPUTS, "description": "The page's inputs by name, each wired like a node's input; every required input is given and none the page doesn't have. An item page's one value is id, a row of its collection: the visitor is sent to that row's address."}),
                    }),
                    &["page"],
                    "A page of the site.",
                ),
                typed("redirect", json!({"to": string("A path on the site's server.")}), &["to"], "A redirect."),
                typed("json", json!({"fields": fields("One input each.")}), &["fields"], "A JSON object."),
            ]),
        ),
        (
            "nodeKind",
            one_of(vec![
                typed(
                    "validate",
                    json!({"fields": fields("Each is an input of that name and kind, and an output.")}),
                    &["fields"],
                    "Checks the values wired to it.",
                ),
                typed(
                    "store",
                    json!({"collection": backend_name("The collection; one input per field, and the output id.")}),
                    &["collection"],
                    "Stores a row.",
                ),
                typed(
                    "get",
                    json!({"collection": backend_name("The collection; the input id, and the row's fields as outputs.")}),
                    &["collection"],
                    "Reads a row.",
                ),
                typed(
                    "update",
                    json!({"collection": backend_name("The collection; the input id, and one input for each field to change.")}),
                    &["collection"],
                    "Changes a row; not in a flow for a get. A field that isn't wired stays as it was; one that is wired and has no value is emptied. A row that isn't there stops the flow. The output is id.",
                ),
                typed(
                    "delete",
                    json!({
                        "collection": backend_name("The collection; the input id."),
                        "withReferrers": json!({"type": "boolean", "description": "Remove the rows that refer to it too, and the rows that refer to those. Left out: a row that others refer to isn't removed."}),
                    }),
                    &["collection"],
                    "Removes a row, for good; not in a flow for a get. Ask first, on a page of its own. No outputs.",
                ),
                typed(
                    "total",
                    json!({
                        "collection": backend_name("The collection whose rows are counted."),
                        "filter": nullable(def("rowFilter")),
                        "sum": nullable(backend_name("A number field of the collection to add up. Left out: how many rows there are.")),
                    }),
                    &["collection"],
                    "How many rows there are, or what a number field of theirs comes to. A filter's value is an input of the node: {\"field\": \"thread\", \"value\": \"thread\"} counts the replies of the thread wired into thread. A value that is missing finds no rows. The output is total, a number.",
                ),
                typed(
                    "text",
                    json!({"text": string("The words, with a name between braces where a value goes: {late} answers are late.")}),
                    &["text"],
                    "Words with values in them, such as a notify's message. Its inputs are the names between braces, each any one value. The output is text.",
                ),
                typed(
                    "list",
                    json!({
                        "collection": backend_name("The collection; the output items."),
                        "filter": backend_name("A field that must equal the input value. Left out: every row."),
                        "limit": json!({"type": "integer", "minimum": 1, "maximum": MAX_LIST_LIMIT, "description": "The most rows."}),
                    }),
                    &["collection", "limit"],
                    "Reads rows.",
                ),
                typed("respond", json!({"response": def("response")}), &["response"], "Answers the request and ends the flow."),
                typed(
                    "notify",
                    json!({"subject": json!({"type": "string", "minLength": 1, "maxLength": MAX_SUBJECT_CHARS, "description": "One line. The input message is the body."})}),
                    &["subject"],
                    "Emails the site's owner; the address is the server's configuration, never the site's file.",
                ),
                typed(
                    "if",
                    json!({"op": json!({"type": "string", "enum": ["eq", "ne", "lt", "le", "gt", "ge"]})}),
                    &["op"],
                    "Compares the inputs left and right.",
                ),
                typed("forEach", json!({}), &[], "Runs each once for every item of the input items; then done."),
                typed(
                    "value",
                    json!({"source": one_of(vec![
                        typed("literal", json!({"kind": def("fieldKind"), "value": def("literal")}), &["kind", "value"], "A value written here."),
                        typed("request", json!({"field": backend_name("A field of the flow's trigger.")}), &["field"], "A field of the request."),
                    ])}),
                    &["source"],
                    "A value; its output is value.",
                ),
                typed(
                    "send",
                    json!({"message": backend_name("The message's name; the flow whose trigger is that message takes it. One input per field of that trigger.")}),
                    &["message"],
                    "Publishes a message to the flow that takes it, which may be in another service. No outputs.",
                ),
                component_kind(&fields, with_grants),
                typed(
                    "seal",
                    json!({
                        "to": backend_name("The operator's list of public keys: the file seal/<to>.pub.asc in the folder the server keeps its data in. tips, for example."),
                        "fields": fields("What to seal, together: one input per field. None is itself sealed."),
                    }),
                    &["to", "fields"],
                    "Encrypts its inputs as one OpenPGP message, the output sealed; a field of the kind picture is a message of its own, the output of that field's name, for a collection's field of the kind sealedPicture. Put it in the flow that takes the form, before anything is stored or sent, and wire nothing else to the values it seals. An agent can add one and can't take one away.",
                ),
            ]),
        ),
        (
            "node",
            obj(
                json!({
                    "id": backend_name("Not trigger."),
                    "kind": def("nodeKind"),
                    "inputs": json!({"type": "object", "additionalProperties": def("input"), "maxProperties": MAX_FIELDS, "description": "Data into its inputs, by the input's name."}),
                    "next": obj(
                        json!({"next": backend_name("A node that doesn't branch."), "then": backend_name("An if, when it holds."), "else": backend_name("An if, when it doesn't."), "each": backend_name("A forEach, for each item."), "done": backend_name("A forEach, after the last.")}),
                        &[],
                        "The node that runs after this one, by exit; only the exits the node's kind has.",
                    ),
                }),
                &["id", "kind"],
                "One step of a flow.",
            ),
        ),
        (
            "flow",
            obj(
                json!({
                    "id": backend_name(""),
                    "trigger": def("trigger"),
                    "start": backend_name("The first node to run. Left out: none yet."),
                    "access": def("access"),
                    "nodes": json!({"type": "array", "items": def("node"), "maxItems": MAX_NODES, "description": "The flow's nodes. Their next exits go among them and may only loop through a forEach's each."}),
                }),
                &["id", "trigger"],
                "A trigger and the nodes that follow it.",
            ),
        ),
        (
            "service",
            obj(
                json!({
                    "id": backend_name(""),
                    "collections": json!({"type": "array", "items": backend_name("A collection of this service."), "maxItems": MAX_COLLECTIONS}),
                    "flows": json!({"type": "array", "items": backend_name("A flow of this service."), "maxItems": MAX_FLOWS}),
                }),
                &["id"],
                "A named part of the backend that keeps its own data: its flows use only its collections, and it talks to other services by messages.",
            ),
        ),
        (
            "backend",
            obj(
                json!({
                    "collections": json!({"type": "array", "items": def("collection"), "maxItems": MAX_COLLECTIONS}),
                    "flows": json!({"type": "array", "items": def("flow"), "maxItems": MAX_FLOWS}),
                    "auth": json!({"type": "array", "items": def("provider"), "maxItems": MAX_PROVIDERS, "description": "The ways to sign in. Never credentials: those come from the server's environment."}),
                    "roles": json!({"type": "array", "items": backend_name("A role an access may name."), "maxItems": MAX_ROLES, "description": "The roles the site declares, each once."}),
                    "rolesApart": json!({
                        "type": "array",
                        "maxItems": MAX_ROLES,
                        "description": "Roles that one person can't have together: nobody has role while they have one of notWith. Each role at most once.",
                        "items": {
                            "type": "object",
                            "properties": {
                                "role": backend_name("The role that goes."),
                                "notWith": {"type": "array", "items": backend_name("Another role."), "minItems": 1, "maxItems": MAX_ROLES},
                            },
                            "required": ["role", "notWith"],
                            "additionalProperties": false,
                        },
                    }),
                    "services": json!({"type": "array", "items": def("service"), "maxItems": MAX_SERVICES, "description": "The named parts of the backend. Left out: one service, site, that has everything. Otherwise every collection and flow is in exactly one."}),
                    "front": backend_name("The service that serves the pages, when more than one owns no collections."),
                }),
                &[],
                "What the site's server holds and does. Left out when there is nothing.",
            ),
        ),
    ];
    if with_grants {
        let origins = |what: &str| json!({"type": "array", "items": {"type": "string", "pattern": "^https://[^/?#@\\s\\\\]+$"}, "maxItems": webcraft_model::MAX_HTTP_GRANTS, "description": what});
        let names =
            |what: &str| json!({"type": "array", "items": backend_name(""), "maxItems": MAX_COLLECTIONS, "uniqueItems": true, "description": what});
        all.push((
            "grants",
            obj(
                json!({
                    "read": names("Collections of the flow's own service it may read."),
                    "write": names("Collections of the flow's own service it may change."),
                    "http": origins("https:// origins it may send requests to: a host and an optional port, no path. Never under the onion profile."),
                }),
                &[],
                "What a component may reach. Each list is left out when empty. Only the designer grants anything.",
            ),
        ));
    }
    all
}
