//! The definitions of what the model holds, as `serde` writes it (`webcraft-model`): the same names,
//! tags and camelCase keys. Shared by both schemas.

use serde_json::{Value, json};

use crate::parts::{array, bare, boolean, def, nullable, number, numbers, obj, one_of, one_of_strings, string, variant};

/// Every definition of the model, for `$defs`.
pub(crate) fn model_defs() -> Vec<(&'static str, Value)> {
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
                json!({"id": string("a-z, 0-9 and -, as a page name."), "name": string("What the editor shows."), "light": def("colour"), "dark": nullable(def("colour"))}),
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
        ("href", one_of(vec![variant("page", string("A page's slug.")), variant("url", string("Any other address."))])),
        ("alt", one_of(vec![variant("text", string("What the image shows.")), bare("decorative")])),
        ("scope", one_of_strings(&["col", "row"], "Which cells a header cell heads.")),
        (
            "islandSyntax",
            one_of_strings(
                &["jsx", "tsx", "solidJsx", "solidTsx", "vue", "svelte", "astro", "nunjucks", "liquid", "goTemplate", "jinja"],
                "The language a piece of code is written in.",
            ),
        ),
        (
            "pageCode",
            obj(
                json!({
                    "syntax": def("islandSyntax"),
                    "source": string("The rest of a component file, as text: kept as it is, never read or run by WebCraft; at most 1048576 bytes. Exactly one line holds only the syntax's marker, where the page's markup goes: {/* webcraft:content */} in jsx, tsx, solidJsx and solidTsx, <!-- webcraft:content --> in vue, svelte and astro, {# webcraft:content #} in nunjucks and jinja, {% comment %}webcraft:content{% endcomment %} in liquid, {{/* webcraft:content */}} in goTemplate."),
                }),
                &["syntax", "source"],
                "What is around a page's markup in a framework's component file.",
            ),
        ),
        (
            "tag",
            one_of(vec![
                json!({"type": "object", "properties": {"type": {"type": "string", "enum": ["header", "nav", "main", "section", "article", "aside", "footer", "div", "p", "ul", "ol", "li", "button", "figure", "figcaption", "blockquote", "table", "caption", "thead", "tbody", "tr", "td"]}}, "required": ["type"], "additionalProperties": false}),
                variant(
                    "heading",
                    json!({"type": "integer", "minimum": 0, "maximum": 255, "description": "1 to 6; others are written as the nearest."}),
                ),
                variant("a", obj(json!({"href": def("href")}), &["href"], "")),
                variant("img", obj(json!({"src": string("The image's address."), "alt": def("alt")}), &["src", "alt"], "")),
                variant("th", obj(json!({"scope": def("scope")}), &["scope"], "")),
                variant(
                    "modeSwitch",
                    obj(
                        json!({"toDark": string("The label shown in light mode."), "toLight": string("The label shown in dark mode.")}),
                        &["toDark", "toLight"],
                        "A button that switches the page between light and dark mode; it holds no text and no children. Labels are 1 to 80 characters on one line.",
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
            ]),
        ),
        (
            "element",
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
                }),
                &["tag", "name", "layout", "width", "height", "style", "at", "children"],
                "One element of a page.",
            ),
        ),
        (
            "page",
            obj(
                json!({"slug": string("The file name without .html."), "title": string("The document title."), "body": array(def("element"), "The children of body."), "code": nullable(def("pageCode"))}),
                &["slug", "title", "body"],
                "One HTML file.",
            ),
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
                }),
                &["name", "lang", "pages", "breakpoints"],
                "A whole site.",
            ),
        ),
    ]
}
