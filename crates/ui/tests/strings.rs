//! Every string a person sees goes through `tr`. This reads the crate's sources, finds every
//! string literal, and checks that each one is either an argument of `tr(…)` (the user-visible
//! ones, listed by running this test with `--nocapture`) or one of the literals below, which are
//! not shown to anyone: command ids, shortcut chords, file extensions, accessibility glyph
//! stand-ins and format templates with no words in them. A new literal fails this test until it
//! is wrapped in `tr` or added here with the reason.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Literals that are not user-visible text, each with why.
const NOT_SHOWN: &[(&str, &str)] = &[
    // Trying a translation file (#17b2).
    ("und", "the language code of a file that is tried: BCP 47's for undetermined"),
    ("done", "a placeholder's name in a sentence"),
    ("all", "a placeholder's name in a sentence"),
    ("english", "a placeholder's name in a sentence"),
    ("letters", "a placeholder's name in a sentence"),
    ("webcraft-translation-mistakes", "egui id"),
    // A new site from a sample (WC-38h1).
    ("file.new_from_sample", "command id"),
    ("webcraft-samples-dialog", "egui id"),
    ("webcraft-area-bar", "egui id"),
    ("webcraft-canvas-toolbar", "egui id"),
    ("webcraft-tour-above", "egui id"),
    ("webcraft-field-in-view", "egui id"),
    ("webcraft-dialog-room", "egui id"),
    ("webcraft-dialog-open", "egui id"),
    ("webcraft-dialog-content", "egui id"),
    ("webcraft-dialog-scroll", "egui id"),
    ("webcraft-dialog-list", "egui id"),
    ("webcraft-dialog-keyboard", "egui id"),
    ("webcraft-dialog-answer", "egui id"),
    ("webcraft-focus-in-view", "egui id"),
    ("tight", "egui id"),
    ("revealed", "egui id"),
    ("a dialog has room again", "why a pass is drawn again"),
    ("Undo and Redo have another width", "why a pass is drawn again, for egui's own log"),
    ("sizes.json", "a file's name"),
    ("pinned", "egui id: how high the last row of a dialog stands below what scrolls"),
    ("row", "egui id: the height of the last row of a dialog"),
    ("the last row of a dialog has a new place", "why a pass is drawn again, for egui's own log"),
    ("a phone's keyboard covers the field", "why a pass is drawn again, for egui's own log"),
    ("area", "egui id: what a scroll area calls its background"),
    ("what", "a placeholder's name in a sentence"),
    // Pages that show data (WC-28c).
    ("collection/shown-to", "an egui id key"),
    ("value", "the layer tree's tag column for a value of the site's data, beside the HTML element names"),
    ("total", "the layer tree's tag column for a total, beside the HTML element names"),
    ("rows", "the layer tree's tag column for a repeat, beside the HTML element names"),
    ("month", "the layer tree's tag column for a month grid, beside the HTML element names"),
    ("webcraft-page-item", "egui id"),
    ("who", "a placeholder's name in a sentence"),
    // Parts that pages share (WC-39).
    ("{label} ({})", "format template of a layer's name and a tr(…) word"),
    ("part", "the key of a text field"),
    // The web build (WC-18a1).
    ("publish", "a Cargo feature name in a cfg"),
    ("publish_off.rs", "a module's file name"),
    // Editing text in the browser (WC-20b).
    ("live-edit", "a Cargo feature name in a cfg"),
    ("{} {e}", "format template of tr(…) words and an error"),
    ("view.edit_in_browser", "command id"),
    ("{slug}.html", "format template of a page's file in the edit build, its slug and the extension"),
    ("only the Publish area asks questions", "the reason of a lint expectation"),
    // Forms (WC-13a).
    ("{base}-{n}", "format template of a field's name and a number, so two fields of a form never share a name"),
    ("form", "an HTML element name"),
    ("label", "an HTML element name"),
    ("input", "an HTML element name"),
    ("textarea", "an HTML element name"),
    ("option", "an HTML element name"),
    ("message", "the name a text area's data is sent under"),
    ("choice", "the name a choice list's data is sent under, and the value a new choice sends"),
    ("field", "the name a field's data is sent under"),
    ("-", "the separator of a value made from a choice's words"),
    // Sign-in and roles (WC-24d).
    ("provider", "a name suggested for a new provider (an identifier, not prose)"),
    ("role", "a name suggested for a new role (an identifier, not prose)"),
    ("{} {file}", "format template of a tr(…) word and a component's file path"),
    ("component", "the word an agent's tool reports for a rating part, as the other parts are"),
    ("sign-in", "the word an agent's tool reports for a rating part, as the other parts are"),
    ("{} {from} {} {to}", "format template of tr(…) words and two names"),
    ("{} {flow} {} {}", "format template of tr(…) words, a flow's name and who may ask, through tr"),
    ("{} {title} {} {}", "format template of tr(…) words, a page's title and who may ask, through tr"),
    ("{} {r}", "format template of tr(…) words and a role's name"),
    ("{} ({}), {who}", "format template of a page's title and name and the words that say who may see it, through tr"),
    ("flow/access", "an egui id key"),
    ("provider/label", "an egui id key"),
    ("provider/kind", "an egui id key"),
    ("provider/issuer", "an egui id key"),
    ("provider/sign-up", "an egui id key"),
    ("provider/sign-up-taken", "an egui id key"),
    ("role/name", "an egui id key"),
    ("webcraft-page-access", "egui id"),
    ("webcraft-pick", "egui id"),
    ("webcraft-signin-kind", "egui id"),
    ("CLIENT_ID", "the end of the environment variable `webcraft-cli serve` reads a provider's client id from"),
    ("SECRET", "the end of the environment variable `webcraft-cli serve` reads a provider's secret from"),
    ("WEBCRAFT_AUTH_{}_{suffix}", "the environment variable `webcraft-cli serve` reads a provider's credentials from"),
    ("https://id.example.org", "an address reserved for examples, which a provider made another OpenID provider starts with"),
    // Profiles (WC-25a).
    ("{place} {what}. {} {}", "format template of a place's words, what breaks a rule, and tr(…) words with the rule in words"),
    // The third-party features (WC-17c).
    ("iframe", "an HTML element name, as the layer tree's tag column writes every other one"),
    ("markdown", "the layer tree's tag column for a Markdown element, beside the HTML element names"),
    ("media/audio.mp3", "the path in the site's folder a new audio element plays, which the designer replaces"),
    ("media", "the stem of a copied media file whose own name has no letters or digits: a file name"),
    ("mp3", "a file ending: the name a copied file is judged under before it is copied"),
    ("vtt", "a file ending: the name a copied track is judged under before it is copied"),
    ("media/{stem}.{likely}", "the path a copied media file is judged under before it is copied"),
    ("media/video.mp4", "the path in the site's folder a new video file plays, which the designer replaces"),
    ("youtube-player", "a catalogue entry id"),
    ("youtube-poster-first", "a catalogue entry id"),
    (" ({ago})", "format template around a sentence of the catalogue's words"),
    ("{}: {id}", "format template of tr(…) words and a video id"),
    ("{}: {how}", "format template of tr(…) words and a phrase through tr"),
    ("{}: {poster}", "format template of tr(…) words and a path"),
    ("webcraft-third-party-dialog", "egui id"),
    ("{} ({terms})", "format template of tr(…) words and the provider's address"),
    ("webcraft-widget-list", "egui id"),
    ("webcraft-discard-dialog", "egui id"),
    ("webcraft-party-list", "egui id"),
    // Command ids (commands.rs).
    ("webcraft-simple", "egui id"),
    ("{said} ({})", "format template of a sentence and the word locked, through tr"),
    ("{}. {d}", "format template of tr(…) words and a description"),
    ("view.files", "command id"),
    ("%Y-%m-%d %H:%M UTC", "chrono's date format, a pattern with no words"),
    (", {}", "format template: a comma and a phrase through tr"),
    ("{what} {file} {why}", "format template of tr(…) sentences and a file's path"),
    ("webcraft-files-scroll", "egui id"),
    ("webcraft-files-site", "egui id"),
    ("webcraft-files-host", "egui id"),
    ("webcraft-files-confirm", "egui id"),
    ("{}, {}{state}", "format template of a file's path, a size and a phrase through tr"),
    ("{}{size}{when}", "format template of a file's path, a size and a time"),
    ("view.simple", "command id"),
    ("site.hand_over", "command id"),
    ("site.take_back", "command id"),
    ("pages", "tool name"),
    ("find", "tool name"),
    ("change_text", "tool name"),
    ("replace_picture", "tool name"),
    ("add_section_like", "tool name"),
    ("make_draft", "tool name"),
    ("ask_to_publish", "tool name"),
    ("publish_status", "tool name"),
    ("ask_to_put_back", "tool name"),
    ("versions", "tool name"),
    ("site_guide", "tool name"),
    ("list_widgets", "tool name"),
    ("insert_widget", "tool name"),
    ("site_rating", "tool name"),
    ("{said} {}", "format template of tr(…) words"),
    ("{} {most} {}", "format template of tr(…) words and a limit"),
    ("{} {kind}{}", "format template of tr(…) words and a kind of part"),
    ("{} {label}. {}", "format template of tr(…) words and a version's label"),
    ("none", "a word in a tool's answer, read by a program"),
    ("approved", "a word in a tool's answer, read by a program"),
    ("declined", "a word in a tool's answer, read by a program"),
    ("live", "a word in a tool's answer, read by a program"),
    ("was_live", "a word in a tool's answer, read by a program"),
    ("draft", "a word in a tool's answer, read by a program"),
    ("{}: {name} ({n} {})", "format template of tr(…) words, a name and a count"),
    ("webcraft-hand-over", "egui id"),
    ("webcraft-hand-over-lists", "egui id"),
    ("webcraft-take-back", "egui id"),
    ("{title}: {item}", "format template of a page's title and an item"),
    ("picture", "the stem a picture's file gets when its name has no letters: a file name, not words"),
    ("webcraft-replace-picture", "egui id"),
    ("images/{stem}.{}", "the path a picture is planned under: a file name, not words"),
    ("{} {designer} {}", "format template of tr(…) words and the designer's name"),
    ("{} {sentence}?", "format template of tr(…) words and a sentence"),
    ("{} {question}", "format template of tr(…) words and a question"),
    ("{name} ({id})", "format template of a name and an id"),
    ("{} {label} {}. {}", "format template of tr(…) words and a version's label"),
    ("{} {} {} {file} {}. {}", "format template of tr(…) words, the site's name and the guide's file name"),
    ("{name}.", "a name and its full stop, unless it has one"),
    ("{} {noun} {} {drafts}", "format template of tr(…) words, a kind of folder and a sentence"),
    ("{} {noun} {} {at}. {drafts}", "format template of tr(…) words, a kind of folder, a path and a sentence"),
    ("file.new", "command id"),
    ("backend.add", "command id"),
    ("backend.blocks", "command id"),
    ("backend.nodes", "command id"),
    ("help.tour", "command id"),
    ("help.tour_skip", "command id"),
    ("Cmd+1", "chord"),
    ("Cmd+2", "chord"),
    ("webcraft-tour", "egui id"),
    ("webcraft-tour-offer", "egui id"),
    ("about", "the slug of the sample site's second page"),
    ("{} {} {} {STEPS}: {sentence}", "format template of tr(…) words, a step's number and its sentence"),
    ("{} {} {} {STEPS}", "format template of tr(…) words and a step's number"),
    ("file.open", "command id"),
    ("file.open_folder", "command id"),
    ("file.open_notes", "command id"),
    ("file.open_notes_folder", "command id"),
    ("view.notes", "command id"),
    ("view.publish", "command id"),
    ("webcraft-publish-confirm", "egui id"),
    ("webcraft-publish-connect", "egui id"),
    ("webcraft-publish-scroll", "egui id"),
    ("webcraft-publish-token", "egui id"),
    ("webcraft-publish-dav-password", "egui id"),
    ("webcraft-publish-s3-key", "egui id"),
    ("webcraft-publish-s3-secret", "egui id"),
    ("{} {user}@{host}", "template: a phrase and a server's user and name"),
    ("{} {url}", "template: a phrase and a WebDAV folder's address"),
    ("{} {bucket}", "template: a phrase and a bucket's name"),
    ("{} {owner}/{repo}, {} {branch}", "template: a phrase, a repository's name and a phrase and a branch's name"),
    ("{base}, {} {owner}/{repo}, {} {branch}", "template: a server's address, a phrase, a repository's name and a phrase and a branch's name"),
    ("{} {site}", "template: a phrase and a site's name"),
    ("https://sso.n3xu5.art", "the sign-in address the n3xu5 field starts with: a value to edit, not words"),
    ("https://n3xu5.art", "the co-op address the n3xu5 field starts with: a value to edit, not words"),
    ("{} {name}", "format template of a tr(…) phrase and a site's name"),
    ("{} {approve}", "format template of a tr(…) sentence and the address of the approval page"),
    ("webcraft-publish-n3xu5-advanced", "egui id"),
    ("https://codeberg.org", "the address the Forgejo or Gitea server field starts with: a value to edit, not words"),
    ("22", "the SSH port the Connect dialog starts with: a number, not words"),
    ("webcraft-publish-versions", "egui id"),
    ("webcraft-notes-list", "egui id"),
    ("my-site", "the Worker name suggested when a site's name has no letters: a slug, not words"),
    ("x", "the filler that overwrites a typed secret in place"),
    ("{} {worker}", "format template: tr(\"Cloudflare, Worker\") and the Worker's name"),
    ("{}: {state}", "format template: a version's label and tr(state)"),
    ("{}: {state} ({})", "format template: a version's label, tr(state) and its time"),
    ("{} {}. {} {}", "format template of tr(…) words and a draft's label and link"),
    ("{} {} {} {}", "format template of tr(…) words, a draft's label and its link"),
    ("{} {label} {}", "format template of tr(…) words and a version's label"),
    ("{} {} {} {site} {}", "format template of tr(…) words, a label and the site's name"),
    ("{} {site} {}", "format template of tr(…) words and the site's name"),
    ("file.save", "command id"),
    ("file.save_as", "command id"),
    ("file.export", "command id"),
    ("edit.undo", "command id"),
    ("edit.redo", "command id"),
    ("edit.lay_out", "command id"),
    ("edit.paste_text", "command id"),
    ("edit.paste_markdown", "command id"),
    ("insert.box", "command id"),
    ("insert.island", "command id"),
    ("insert.widget", "command id"),
    ("insert.search", "command id"),
    ("insert.outline", "command id"),
    ("file.export_outline", "command id"),
    ("outline.opml", "the file name suggested for an exported outline: a file name, not words"),
    ("details", "an HTML element name"),
    ("summary", "an HTML element name"),
    ("{scripts} {what} {fate}", "template: a count of an island's scripts and two phrases through tr()"),
    ("widget", "a word in a tool's answer, read by a program"),
    ("page code", "a word in a tool's answer, read by a program"),
    ("stylesheet code", "a word in a tool's answer, read by a program"),
    ("accessibility", "a word in a tool's answer, read by a program"),
    ("security", "a word in a tool's answer, read by a program"),
    ("{} {text:?}: {}", "format template of tr(…) words, what an agent sent and tr(…) words"),
    ("{} {id:?}; {}", "format template of tr(…) words, what an agent sent and tr(…) words"),
    ("{} {at:?}", "format template of tr(…) words and a path"),
    ("webcraft-widget-dialog", "egui id"),
    ("webcraft-insert-dialog", "egui id"),
    ("{label} ({group})", "format template of a tr(…) item name and the tr(…) name of its group"),
    ("form_flow", "the name suggested for a flow a form is sent to (an identifier, not prose)"),
    ("element", "a word in a tool's answer, read by a program"),
    ("view.code", "command id"),
    ("view.problems", "command id"),
    ("view.next_area", "command id"),
    ("view.previous_area", "command id"),
    ("help.about", "command id"),
    ("WebCraft {}. {what}", "format template of the app's name, its version and a tr(…) sentence, for About"),
    ("CARGO_PKG_VERSION", "the variable cargo keeps the version in"),
    ("app.quit", "command id"),
    ("element.delete", "command id"),
    ("element.duplicate", "command id"),
    ("element.move_up", "command id"),
    ("element.move_down", "command id"),
    ("element.move_out", "command id"),
    ("element.move_in", "command id"),
    ("insert.", "command id prefix"),
    ("file.open_recent.", "command id prefix"),
    ("file.no_recent", "command id"),
    ("site.add_page", "command id"),
    ("site.rename_page", "command id"),
    ("site.remove_page", "command id"),
    ("site.move_page_up", "command id"),
    ("site.move_page_down", "command id"),
    ("site.settings", "command id"),
    ("view.left_larger", "command id"),
    ("view.left_smaller", "command id"),
    ("view.right_larger", "command id"),
    ("view.right_smaller", "command id"),
    ("view.bottom_larger", "command id"),
    ("view.bottom_smaller", "command id"),
    ("{bytes} {}", "template; the words are tr() arguments"),
    ("{}, {}", "template; the words are tr() arguments"),
    ("{what}: {}", "template; the words are tr() arguments"),
    ("{layer}: ", "template; the words are tr() arguments"),
    ("{}: {}: {place}{words} ({state})", "template; the words are tr() arguments"),
    ("{} {layer} {} “{}”", "template; the words are tr() arguments"),
    ("{} {layer}", "template; the words are tr() arguments"),
    ("{name}: {why}", "template; the words are tr() arguments"),
    ("{sentence} {} {} {}", "template; the words are tr() arguments"),
    ("{sentence} {} {}", "template; the words are tr() arguments"),
    ("{sentence} {} {why}", "template; the words are tr() arguments"),
    ("{sentence} {more} {}", "template; the words are tr() arguments"),
    ("webcraft-notes-scroll", "an egui id, not shown"),
    ("webcraft-publish-details", "an egui id, not shown"),
    ("webcraft-version", "an egui id, not shown"),
    ("mirror", "a new mirror's id, which --mirror takes; ids aren't translated"),
    ("accounts", "a new sign-in provider's id, which names its variables and path; ids aren't translated"),
    ("n3xu5", "a new sign-in provider's id, which names its variables and path; ids aren't translated"),
    ("wasm32", "a cfg target name, not shown"),
    ("webcraft", "the settings app id, not shown"),
    ("{}: {}.", "template; the words are tr() arguments"),
    ("{said} {next}", "template; the words are tr() arguments"),
    ("images/{}.{}", "template; the words are tr() arguments"),
    ("{} {layer} {} “{}”.", "template; the words are tr() arguments"),
    ("open", "template; the words are tr() arguments"),
    ("gone", "template; the words are tr() arguments"),
    ("waiting", "template; the words are tr() arguments"),
    ("unplaced", "template; the words are tr() arguments"),
    ("png", "template; the words are tr() arguments"),
    ("jpeg", "template; the words are tr() arguments"),
    ("gif", "template; the words are tr() arguments"),
    ("webp", "template; the words are tr() arguments"),
    ("avif", "template; the words are tr() arguments"),
    ("mp4", "template; the words are tr() arguments"),
    ("webm", "template; the words are tr() arguments"),
    ("other", "template; the words are tr() arguments"),
    ("std::ops::Not::not", "template; the words are tr() arguments"),
    ("{}.{} {}", "format template with no words: a size in MB, its unit through tr"),
    // Hover texts (tips.rs).
    ("/options", "the end of a form key in the backend inspector, which says what a field is (hover text lookup)"),
    ("/name", "the end of a form key in the backend inspector, which says what a field is (hover text lookup)"),
    ("/kind", "the end of a form key in the backend inspector, which says what a field is (hover text lookup)"),
    ("/max", "the end of a form key in the backend inspector, which says what a field is (hover text lookup)"),
    ("/ref", "the end of a form key in the backend inspector, which says what a field is (hover text lookup)"),
    ("/0", "the end of a form key in the backend inspector, which says what a field is (hover text lookup)"),
    ("/1", "the end of a form key in the backend inspector, which says what a field is (hover text lookup)"),
    ("/exit/", "the end of a form key in the backend inspector, which says what a field is (hover text lookup)"),
    ("/value", "the end of a form key in the backend inspector, which says what a field is (hover text lookup)"),
    ("form-action", "the key of a Properties field, which picks its hover text"),
    ("field-name", "the key of a Properties field, which picks its hover text"),
    ("field-id", "the key of a Properties field, which picks its hover text"),
    ("field-placeholder", "the key of a Properties field, which picks its hover text"),
    ("field-value", "the key of a Properties field, which picks its hover text"),
    ("field-lines", "the key of a Properties field, which picks its hover text"),
    ("field-min", "the key of a Properties field, which picks its hover text"),
    ("field-max", "the key of a Properties field, which picks its hover text"),
    ("option-value", "the key of a Properties field, which picks its hover text"),
    ("media-title", "the key of a Properties field, which picks its hover text"),
    ("media-files", "the key of a Properties field, which picks its hover text"),
    ("media-poster", "the key of a Properties field, which picks its hover text"),
    ("media-transcript", "the key of a Properties field, which picks its hover text"),
    ("track-file", "the start of the keys of a video track's Properties fields, which picks their hover text"),
    ("track-lang", "the start of the keys of a video track's Properties fields, which picks their hover text"),
    ("track-label", "the start of the keys of a video track's Properties fields, which picks their hover text"),
    ("webcraft-shortcut-table", "egui id"),
    ("{text} ({keys})", "format template of a hover text (tr(…) words) and a command's shortcut"),
    // Default shortcut chords, in craft-keymap's text form.
    ("Cmd+N", "chord"),
    ("Cmd+O", "chord"),
    ("Cmd+S", "chord"),
    ("Cmd+Shift+S", "chord"),
    ("Cmd+E", "chord"),
    ("Cmd+Q", "chord"),
    ("Cmd+Z", "chord"),
    ("Cmd+Shift+Z", "chord"),
    ("Cmd+Y", "chord"),
    ("Cmd+L", "chord"),
    ("Cmd+I", "chord"),
    ("Cmd+Shift+K", "chord"),
    ("Cmd+Shift+M", "chord"),
    ("Delete", "chord"),
    ("Backspace", "chord"),
    ("Cmd+D", "chord"),
    ("Alt+Up", "chord"),
    ("Alt+Down", "chord"),
    ("Alt+Left", "chord"),
    ("Alt+Right", "chord"),
    ("F6", "chord"),
    ("Insert", "chord"),
    ("Shift+F6", "chord"),
    // Format templates: punctuation and placeholders only, or a file name.
    ("{}: {}", "template"),
    ("{} ({})", "template"),
    ("{name} ({}) — {}", "template; the words are tr() arguments"),
    ("{name} — {}", "template; the words are tr() arguments"),
    ("{what}: {why}", "template"),
    ("{} {}", "template"),
    ("{}, {}, {} {} {} {}", "template: where a box is, `x, y, w × h px`; the words are tr() arguments"),
    ("{name}: {}", "template: a box's name and where it is"),
    (", ", "punctuation between the items of a list"),
    ("{OPEN_RECENT}{index}", "command id with the recent file's index"),
    ("", "the name of an element that has none"),
    ("{count} {}", "template"),
    ("{name}.webcraft", "the file extension of a site"),
    (".html", "the file extension of a page"),
    ("webcraft-not-kept", "widget id"),
    ("{pages} {}", "template; the words are tr() arguments"),
    ("{n} {}", "template; the words are tr() arguments"),
    ("{} {pages} {} \\\"{folder}\\\"; {outcome}", "template; the words are tr() arguments"),
    ("{file}: {} — {}", "template: a file, what was left out and why"),
    ("{INSERT}{index}", "command id with the Insert item's index"),
    ("{} {why}", "template; the words are tr() arguments"),
    ("{} {}: {why}", "template; the words are tr() arguments"),
    ("{}: {label}", "template; the words are tr() arguments"),
    ("{}: {label} ({relation} {})", "template; the words are tr() arguments"),
    ("{} {} {}", "template; the words are tr() arguments"),
    ("{} {} {} ({})", "template; the words are tr() arguments"),
    ("{}: {} {}", "template; the words are tr() arguments"),
    ("{}: {title}", "template; the words are tr() arguments"),
    ("{}: {}.html", "template: the file a page name makes"),
    ("{title}: {}", "template: a problem's sentence after the page's title"),
    ("{title}: {why}", "template: a problem's sentence after the page's title"),
    ("{what} {why}", "template; the words are tr() arguments"),
    ("{} {path}", "template: a phrase and a file's path"),
    ("{path}: {} — {}", "template: a file, what was left alone and why"),
    ("{path}: {}", "template: a file and what happens to it"),
    ("{beside}: {} {path}", "template: the file beside and the file it is a new version of"),
    ("{same} {}", "template; the words are tr() arguments"),
    ("webcraft-export-plan", "egui id"),
    ("webcraft-export-report", "widget id"),
    ("{} ({id})", "template: a label and a breakpoint's id"),
    ("{} {id}", "template: a button's label and a breakpoint's id"),
    ("webcraft-listbox", "egui id"),
    ("webcraft-listbox-rows", "egui id"),
    ("webcraft-pages-scroll", "egui id"),
    ("webcraft-problems-scroll", "egui id"),
    ("webcraft-page-dialog", "egui id"),
    ("webcraft-site-dialog", "egui id"),
    ("webcraft-box-dialog", "egui id"),
    ("webcraft-layout-dialog", "egui id"),
    ("webcraft-preferences-dialog", "egui id"),
    ("webcraft-agents-dialog", "egui id"),
    ("webcraft-export-dialog", "egui id"),
    ("webcraft-review-draft", "egui id"),
    ("webcraft-island-dialog", "egui id"),
    ("webcraft-remove-code-dialog", "egui id"),
    ("webcraft-code-scroll", "egui id"),
    ("webcraft-page-code-syntax", "egui id"),
    ("island", "field id"),
    ("page-code", "field id"),
    ("\\n", "a line break inside a page's code, which is text"),
    ("{indent}{}", "template: a line's indent and a marker line, which is code"),
    ("{}: {name}", "template: what an island is called and its layer name; the words are tr() arguments"),
    ("{} {title}", "template; the words are tr() arguments"),
    ("{} {title} {}", "template; the words are tr() arguments"),
    ("{title}, {} {element}: {} {}", "template: a page, an element, what was kept; the words are tr() arguments"),
    ("{title}: {} {}", "template; the words are tr() arguments"),
    ("{}, {} {}", "template: a page, `element` and its name; the words are tr() arguments"),
    ("{place}: {}: {} {} ({how})", "template: where, a declaration and what became of it; the words are tr() arguments"),
    ("{} {n} {}", "template; the words are tr() arguments"),
    ("class", "the name of a tf(…) placeholder for a class name"),
    ("from", "the name of a tf(…) placeholder for a heading level"),
    ("{title}: {what}", "template: a page's title and a problem's words through tr()"),
    ("{flow:?}", "format template of a flow's id, quoted"),
    ("{node:?}", "format template of a node's id, quoted"),
    ("{message:?}", "format template of a message's name, quoted"),
    ("{}.{}", "format template of a contrast ratio's whole and tenths"),
    ("to", "the name of a tf(…) placeholder for a heading level"),
    ("what", "the name of a tf(…) placeholder for a phrase through tr"),
    ("ratio", "the name of a tf(…) placeholder for a contrast ratio"),
    ("mode", "the name of a tf(…) placeholder for light or dark mode, through tr"),
    ("needs", "the name of a tf(…) placeholder for the contrast a text needs, through tr"),
    ("edit.preferences", "command id"),
    // The tools an agent calls (control.rs): the names of the MCP tools, not words anyone reads here.
    ("outline", "tool name"),
    ("get_element", "tool name"),
    ("apply", "tool name"),
    ("undo", "tool name"),
    ("redo", "tool name"),
    ("select", "tool name"),
    ("check", "tool name"),
    ("fits", "tool name"),
    ("page_html", "tool name"),
    ("review_notes", "tool name"),
    ("accept_note", "tool name"),
    ("dismiss_note", "tool name"),
    ("camelCase", "serde attribute: the case the tools' JSON is written in"),
    ("Option::is_none", "serde attribute: a path to a function"),
    ("Vec::is_empty", "serde attribute: a path to a function"),
    ("command", "the key that names a command in its JSON"),
    ("after", "the value of `place` in the fits tool's JSON; the words in the status line go through tr"),
    ("inside", "the value of `place` in the fits tool's JSON"),
    ("end", "the value of `place` in the fits tool's JSON"),
    ("; ", "punctuation between the changes an agent made"),
    ("{title} — {}", "template; the words are tr() arguments"),
    ("{}: {why}", "template; the words are tr() arguments"),
    ("{} {index}", "template; the words are tr() arguments"),
    ("{}: {label} ({} {sibling})", "template; the words are tr() arguments"),
    ("{}: {label} ({} {})", "template; the words are tr() arguments"),
    ("{} {} {} {name}", "template; the words are tr() arguments"),
    ("{said}; {more} {}", "template; the words are tr() arguments"),
    ("{}: {said}", "template; the words are tr() arguments"),
    ("{} {other}", "template; the words are tr() arguments"),
    ("{} {path:?}", "template; the words are tr() arguments"),
    ("{} {MAX_COMMANDS} {}", "template; the words are tr() arguments"),
    ("{}: {} {why}", "template; the words are tr() arguments"),
    ("{} {at} ({name}) {} {why}; {}", "template; the words are tr() arguments"),
    ("{}: {}: {}", "template; the words are tr() arguments"),
    ("{} {}: {}", "template; the words are tr() arguments"),
    // The Columns field's words: CSS grid track sizes.
    ("auto", "CSS grid track size"),
    ("fr", "CSS grid unit"),
    ("px", "CSS unit"),
    ("{n}fr", "template: a CSS grid track"),
    ("{n}px", "template: a CSS grid track"),
    (" ", "a space between tracks"),
    // What an address may not start with (the rule `export` applies).
    // Ids of the properties form's fields.
    ("webcraft-text", "egui id"),
    // The paint picker (colours.rs) and the colours of a new site (site.rs).
    ("webcraft-paint", "egui id"),
    ("webcraft-paint-hex", "egui id"),
    ("theme-page", "picker id"),
    ("theme-text", "picker id"),
    ("page", "the id of the page colour of a new site"),
    ("{} {}, {} {}", "template: a colour's name, light hex, `dark` and dark hex; the words are tr() arguments"),
    ("{label} {}", "template: a picker's label and a word"),
    ("webcraft-number", "egui id"),
    ("webcraft-scope", "egui id"),
    ("webcraft-tag", "egui id"),
    ("webcraft-page", "egui id"),
    ("webcraft-length", "egui id"),
    ("name", "field id"),
    ("text", "field id"),
    ("alt", "field id"),
    ("url", "field id"),
    ("columns", "field id"),
    ("gap", "field id"),
    ("padding-top", "field id"),
    ("padding-right", "field id"),
    ("padding-bottom", "field id"),
    ("padding-left", "field id"),
    ("drawn-x", "field id"),
    ("drawn-y", "field id"),
    ("drawn-width", "field id"),
    ("drawn-height", "field id"),
    ("width", "field id"),
    ("height", "field id"),
    ("background", "field id"),
    ("color", "field id"),
    ("font-size", "field id"),
    ("letter-spacing", "field id"),
    ("line-height", "field id"),
    (". ", "punctuation"),
    ("\\n- ", "a list bullet"),
    // HTML element names, as the layer tree shows them before the layer name.
    ("h{}", "template: h1 to h6"),
    ("header", "HTML element name"),
    ("nav", "HTML element name"),
    ("main", "HTML element name"),
    ("section", "HTML element name"),
    ("article", "HTML element name"),
    ("aside", "HTML element name"),
    ("footer", "HTML element name"),
    ("div", "HTML element name"),
    ("p", "HTML element name"),
    ("ul", "HTML element name"),
    ("ol", "HTML element name"),
    ("li", "HTML element name"),
    ("a", "HTML element name"),
    ("button", "HTML element name"),
    ("img", "HTML element name"),
    ("figure", "HTML element name"),
    ("figcaption", "HTML element name"),
    ("blockquote", "HTML element name"),
    ("code", "HTML element name, as the layer tree shows a code island before its layer name"),
    ("table", "HTML element name"),
    ("caption", "HTML element name"),
    ("thead", "HTML element name"),
    ("tbody", "HTML element name"),
    ("tr", "HTML element name"),
    ("th", "HTML element name"),
    ("td", "HTML element name"),
    ("{} {} ({})", "template; the words are tr() arguments"),
    ("{} {why}.", "template; the words are tr() arguments, and the sentence's full stop"),
    ("webcraft-code-html", "egui id"),
    ("webcraft-code-css", "egui id"),
    ("{role}, {name}", "template: a role and a name, as the status line says a selection"),
    ("webcraft-canvas-page", "egui id"),
    ("webcraft-canvas-box", "egui id"),
    ("webcraft-canvas-node", "egui id"),
    ("webcraft-canvas-handle", "egui id"),
    // The Backend area (WC-13b2).
    ("/", "the start of a path"),
    ("{}/{}/{}", "format template of tr(…) words, names and ids the person typed"),
    ("{base}{n}", "format template of tr(…) words, names and ids the person typed"),
    ("{} {message}", "format template of a tr(…) phrase and a message name the person typed"),
    // Services in the editor (WC-26e).
    ("service", "a name suggested for a new service (an identifier, not prose)"),
    ("{} {name}. {}", "format template of tr(…) words, a service's name and a tr(…) sentence"),
    ("{} {} {name}", "format template of tr(…) words and a message's name"),
    ("{done}. {} {id}", "format template of a sentence, tr(…) words and a flow's id"),
    ("{done} {} {service}", "format template of a sentence, tr(…) words and a service's name"),
    ("service/name", "an egui id key"),
    ("flow/service", "an egui id key"),
    ("collection/service", "an egui id key"),
    ("node/message-choice", "an egui id key"),
    ("{} {id} {} {to}", "format template of tr(…) words and two names"),
    ("{} {message}, {} {flow}", "format template of tr(…) words, a message's name and a flow's id"),
    ("{} {name}, {} {}", "format template of tr(…) words, a message's name and a flow's id"),
    ("{} {service}, {} {}", "format template of tr(…) words, a service's name and a flow's id"),
    ("{} {place}", "format template of tr(…) words and where a message goes: a service's name and a flow's id"),
    ("{} {message}, {goes}", "format template of tr(…) words, a message's name and where it goes in words"),
    ("{} {message}, {label}", "format template of tr(…) words, a message's name and where it comes from in words"),
    ("{} {n} {} {f}", "format template of tr(…) words, a node's id and a flow's id"),
    ("{name}, {} {service}", "format template of a name for assistive technology and tr(…) words with a service's name"),
    ("{} {message} {} {service}", "format template of tr(…) words, a message's name and a service's name"),
    ("{} {message}: {}", "format template of tr(…) words, a message's name and tr(…) words"),
    ("{service} › {flow}", "a service's name and a flow's id, joined by a pointer"),
    ("{}: {} {only}", "format template of a service's name, tr(…) words and a collection's name"),
    ("{} {} {} {only} {} {}", "format template of tr(…) words, a flow's id, a collection's name and a service's name"),
    ("{} {collection} {} {}", "format template of tr(…) words, a collection's name and a service's name"),
    ("{} {collection} {} {} {} {}", "format template of tr(…) words, a collection's name, a flow's id and a service's name"),
    ("{} {c}", "format template of tr(…) words, names and ids the person typed"),
    ("collection", "a name suggested for what is added, or a name the model gives an output (an identifier, not prose)"),
    ("collection/name", "egui id of an inspector field"),
    ("{}/{}/exit/{}", "format template of tr(…) words, names and ids the person typed"),
    ("{} {f}", "format template of tr(…) words, names and ids the person typed"),
    ("false", "the words a yes or no is typed as in a value field"),
    ("field{n}", "format template of tr(…) words, names and ids the person typed"),
    ("field/name", "egui id of an inspector field"),
    ("flow", "a name suggested for what is added, or a name the model gives an output (an identifier, not prose)"),
    ("flow/start", "egui id of an inspector field"),
    ("{forms} {}", "format template of tr(…) words, names and ids the person typed"),
    ("{} {from}.{output}", "format template of tr(…) words, names and ids the person typed"),
    ("/{id}", "format template of tr(…) words, names and ids the person typed"),
    ("id", "a name suggested for what is added, or a name the model gives an output (an identifier, not prose)"),
    ("item", "a name suggested for what is added, or a name the model gives an output (an identifier, not prose)"),
    ("items", "a name suggested for what is added, or a name the model gives an output (an identifier, not prose)"),
    ("total", "a name the model gives an output (an identifier, not prose)"),
    ("{value}", "the text a new Text node starts with: one named input and no words"),
    ("{key}/{end}", "format template of tr(…) words, names and ids the person typed"),
    ("{key}/{i}", "format template of tr(…) words, names and ids the person typed"),
    ("{key}/{i}/name", "format template of tr(…) words, names and ids the person typed"),
    ("{key}/kind", "format template of tr(…) words, names and ids the person typed"),
    ("{key}/max", "format template of tr(…) words, names and ids the person typed"),
    ("{key}/of", "format template of tr(…) words, names and ids the person typed"),
    ("{key}/options", "format template of tr(…) words, names and ids the person typed"),
    ("{key}/ref", "format template of tr(…) words, names and ids the person typed"),
    ("{key}/side", "format template of tr(…) words, names and ids the person typed"),
    ("{} {n}", "format template of tr(…) words, names and ids the person typed"),
    ("{} {n}.{o}", "format template of tr(…) words, names and ids the person typed"),
    ("{} {node}", "format template of tr(…) words, names and ids the person typed"),
    ("node", "a name suggested for what is added, or a name the model gives an output (an identifier, not prose)"),
    ("node/collection", "egui id of an inspector field"),
    ("node/fields", "egui id of an inspector field"),
    ("node/seal-to", "egui id of an inspector field"),
    ("tips", "the name a new seal's list of keys starts with, a file name the operator may change"),
    ("node/filter", "egui id of an inspector field"),
    ("node/json", "egui id of an inspector field"),
    ("node/limit", "egui id of an inspector field"),
    ("node/literal", "egui id of an inspector field"),
    ("node/message", "egui id of an inspector field"),
    ("node/op", "egui id of an inspector field"),
    ("node/page", "egui id of an inspector field"),
    ("node/redirect", "egui id of an inspector field"),
    ("node/request", "egui id of an inspector field"),
    ("node/response", "egui id of an inspector field"),
    ("node/source", "egui id of an inspector field"),
    ("node/subject", "egui id of an inspector field"),
    ("node/sum", "egui id of an inspector field"),
    ("node/text", "egui id of an inspector field"),
    ("node/value", "egui id of an inspector field"),
    ("{} {} {target}", "format template of tr(…) words, names and ids the person typed"),
    ("{} {to}", "format template of tr(…) words, names and ids the person typed"),
    ("trigger/every", "egui id of an inspector field"),
    ("trigger/fields", "egui id of an inspector field"),
    ("trigger/kind", "egui id of an inspector field"),
    ("trigger/message", "egui id of an inspector field"),
    ("trigger/method", "egui id of an inspector field"),
    ("trigger/path", "egui id of an inspector field"),
    ("true", "the words a yes or no is typed as in a value field"),
    ("{}/{}/{}/value", "format template of tr(…) words, names and ids the person typed"),
    ("value", "a name suggested for what is added, or a name the model gives an output (an identifier, not prose)"),
    ("view.backend", "command id"),
    ("webcraft-backend-dialog", "egui id"),
    ("webcraft-backend-inspector", "egui id"),
    ("webcraft-backend-lines", "egui id"),
    ("webcraft-backend-list", "egui id"),
    ("webcraft-backend-pick", "egui id"),
    ("webcraft-backend-text", "egui id"),
    ("{} {who}", "format template of tr(…) words, names and ids the person typed"),
    // The block view (WC-13d1a).
    ("{} › {}", "format template of a node's name, an arrow and one of its outputs' names"),
    ("“{}”", "format template of a text a person typed, in quotation marks"),
    ("webcraft-blocks", "egui id"),
    ("webcraft-blocks-dialog", "egui id"),
    ("webcraft-blocks-holder", "egui id"),
    ("webcraft-blocks-line", "egui id"),
    ("webcraft-blocks-scroll", "egui id"),
    ("webcraft-blocks-palette-scroll", "egui id"),
    ("{who} {}", "format template of tr(…) words, names and ids the person typed"),
    ("{word} {} {}", "format template of tr(…) words, names and ids the person typed"),
    ("{word} {} {collection}", "format template of tr(…) words, names and ids the person typed"),
    // The node view (WC-13d2a).
    ("{} {}, {}", "format template of a socket's or exit's name, a tr(…) word and what it is wired to or from"),
    ("{} · {}", "format template of a tr(…) kind word, a dot and the node's id"),
    ("{} {}%", "format template of a tr(…) word and a percentage"),
    ("{} {flow_id}", "format template of a tr(…) word and the id of the flow"),
    ("webcraft-nodes", "egui id"),
    ("webcraft-nodes-heading", "egui id"),
    ("webcraft-nodes-holder", "egui id"),
    // Identifiers.
    ("index", "the slug of the first page"),
    ("en", "a language tag"),
    ("webcraft-menu", "egui panel id"),
    ("webcraft-status", "egui panel id"),
    ("webcraft-bottom", "egui panel id"),
    ("webcraft-left", "egui panel id"),
    ("webcraft-pages", "egui panel id"),
    ("webcraft-properties", "egui panel id"),
    ("webcraft-image-dialog", "egui id"),
    ("webcraft-tree", "egui id"),
    ("held-for-others", "egui id"),
    ("webcraft-tree-rows", "egui id"),
    // Translations (issue #17).
    ("OUT_DIR", "the environment variable Cargo names the build script's output folder by"),
    ("/craft_i18n.rs", "the file build.rs writes the embedded catalogs to"),
    ("translation catalog: {problem}", "a line on standard error about a catalog that can't be used, for whoever built the editor"),
    ("webcraft-preferences-language", "egui id"),
    // Whole sentences (#17c): the names of a `tf` sentence's placeholders, and a number written for one.
    ("n", "the name of a tf(…) placeholder for a number"),
    ("path", "the name of a tf(…) placeholder for a file's path"),
    ("when", "the name of a tf(…) placeholder for a time"),
    ("why", "the name of a tf(…) placeholder for a reason someone else wrote"),
    ("how", "the name of a tf(…) placeholder for a phrase through tr"),
    ("host", "the name of a tf(…) placeholder for a host's description"),
    ("file", "the name of a tf(…) placeholder for what is known of a file"),
    ("{:.1}", "a number with one decimal, for a tf(…) placeholder"),
];

/// One string literal found in a source file.
struct Literal {
    file: String,
    line: usize,
    text: String,
    in_tr: bool,
}

fn scan(file: &str, src: &str) -> Vec<Literal> {
    let chars: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    let mut line = 1;
    let mut after_context = false;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        match (c, next) {
            ('\n', _) => {
                line += 1;
                i += 1;
            }
            ('/', Some('/')) => {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
            }
            ('/', Some('*')) => {
                i += 2;
                while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                    if chars[i] == '\n' {
                        line += 1;
                    }
                    i += 1;
                }
                i += 2;
            }
            ('\'', _) => {
                // A character literal ('x', '\n') or a lifetime ('a).
                if next == Some('\\') {
                    i += 2;
                    while i < chars.len() && chars[i] != '\'' {
                        i += 1;
                    }
                    i += 1;
                } else if chars.get(i + 2) == Some(&'\'') {
                    i += 3;
                } else {
                    i += 1;
                }
            }
            ('"', _) => {
                let before: String = chars[..i].iter().collect();
                let before = before.trim_end();
                let called = |name: &str| before.strip_suffix(name).is_some_and(|b| !b.ends_with(|c: char| c.is_alphanumeric() || c == '_'));
                // `tf(` is a whole sentence with placeholders (#17c), as shown as `tr(`'s text. `tc(` takes two: a context, which the
                // translator reads, and the word.
                let in_tr = called("tr(") || called("tf(") || called("tc(") || std::mem::take(&mut after_context);
                after_context = called("tc(");
                let start_line = line;
                let mut text = String::new();
                i += 1;
                while i < chars.len() && chars[i] != '"' {
                    if chars[i] == '\\' {
                        text.push(chars[i]);
                        i += 1;
                    }
                    if chars[i] == '\n' {
                        line += 1;
                    }
                    text.push(chars[i]);
                    i += 1;
                }
                i += 1;
                out.push(Literal { file: file.to_owned(), line: start_line, text, in_tr });
            }
            _ => i += 1,
        }
    }
    out
}

fn literals() -> Vec<Literal> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut out = Vec::new();
    let mut files: Vec<_> =
        std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "rs")).collect();
    files.sort();
    for path in files {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        // A file's unit tests come last, after `#[cfg(test)]`: their literals are test data, not
        // words anyone reads.
        let source = std::fs::read_to_string(&path).unwrap();
        let shown = source.split("\n#[cfg(test)]").next().unwrap_or(&source);
        out.extend(scan(&name, shown));
    }
    out
}

#[test]
fn every_user_visible_string_goes_through_tr() {
    let all = literals();
    let allowed: BTreeSet<&str> = NOT_SHOWN.iter().map(|(text, _)| *text).collect();
    let unknown: Vec<String> =
        all.iter().filter(|l| !l.in_tr && !allowed.contains(l.text.as_str())).map(|l| format!("{}:{}: {:?}", l.file, l.line, l.text)).collect();
    assert!(unknown.is_empty(), "string literals that are neither tr(…) nor listed as not shown:\n{}", unknown.join("\n"));

    let visible: BTreeSet<&str> = all.iter().filter(|l| l.in_tr).map(|l| l.text.as_str()).collect();
    println!("{} user-visible strings:", visible.len());
    for text in &visible {
        println!("  {text}");
    }
    assert!(visible.contains("Save") && visible.contains("Pages"), "the scan finds the strings it should");
}

#[test]
fn the_allowlist_has_no_dead_entries() {
    let all = literals();
    let used: BTreeSet<&str> = all.iter().filter(|l| !l.in_tr).map(|l| l.text.as_str()).collect();
    let dead: Vec<&str> = NOT_SHOWN.iter().map(|(text, _)| *text).filter(|text| !used.contains(text)).collect();
    assert!(dead.is_empty(), "listed as not shown but not in the sources: {dead:?}");
}

#[test]
fn the_scanner_reads_comments_chars_and_escapes() {
    let src = "// \"in a comment\"\nlet a = tr(\"One\"); let b = 'x'; let c = '\\''; let d = \"a \\\" quote\"; fn f<'a>() {} /* \"c\" */ let e = tr( \"Two\" ); let g = other_tr(\"Three\"); tc(\"menu\", \"Four\"); f(\"Five\");\n";
    let found = scan("x.rs", src);
    let seen: Vec<(&str, bool)> = found.iter().map(|l| (l.text.as_str(), l.in_tr)).collect();
    assert_eq!(seen, [("One", true), ("a \\\" quote", false), ("Two", true), ("Three", false), ("menu", true), ("Four", true), ("Five", false)]);
}

/// The scanner's escapes read, for comparing with the list `build.rs` makes; `None` for one it doesn't read (`\u{…}`, a line
/// continuation).
fn unescape(raw: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        out.push(match chars.next()? {
            'n' => '\n',
            't' => '\t',
            'r' => '\r',
            '0' => '\0',
            c @ ('\\' | '"' | '\'') => c,
            _ => return None,
        });
    }
    Some(out)
}

#[test]
fn the_list_for_translators_has_every_string_the_scan_finds() {
    let listed: BTreeSet<&str> = webcraft_strings::strings().iter().flat_map(|(context, english)| [*context, *english]).collect();
    let missing: Vec<String> = literals()
        .iter()
        .filter(|l| l.in_tr)
        .filter_map(|l| unescape(&l.text).map(|text| (l, text)))
        .filter(|(_, text)| !listed.contains(text.as_str()))
        .map(|(l, text)| format!("{}:{}: {text:?}", l.file, l.line))
        .collect();
    assert!(missing.is_empty(), "strings in tr(…) that `webcraft-cli strings` leaves out:\n{}", missing.join("\n"));
}

/// How many `format!` calls in each file join two or more `tr()` pieces (#17c, `docs/design.md` §31.2), which fixes the English word
/// order. Each such line becomes one sentence through `tf`, file by file, and this list only shrinks: a new one fails the test, and a
/// count left higher than the file's fails it too, so whoever moves a file lowers its line here.
const PIECED: &[(&str, usize)] = &[
    ("app.rs", 4),
    ("backend_area.rs", 3),
    ("backend_inspector.rs", 5),
    ("canvas.rs", 2),
    ("canvas/sizing.rs", 1),
    ("control.rs", 18),
    ("discard.rs", 1),
    ("drawing.rs", 1),
    ("export_dialog.rs", 2),
    ("flow_edit.rs", 3),
    ("handover.rs", 3),
    ("island.rs", 1),
    ("layers.rs", 1),
    ("nodes.rs", 1),
    ("notes.rs", 10),
    ("picture.rs", 1),
    ("properties.rs", 3),
    ("publish.rs", 23),
    ("publish/status.rs", 12),
    ("services.rs", 6),
    ("signin.rs", 4),
    ("third_party.rs", 1),
    ("tour.rs", 2),
    ("widget_tools.rs", 2),
];

/// `src` with comments taken out and every string literal's text blanked, so a `tr(` or a bracket inside one isn't counted.
fn code_only(src: &str) -> String {
    let chars: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len());
    let mut i = 0;
    while i < chars.len() {
        let next = chars.get(i + 1).copied();
        match (chars[i], next) {
            ('/', Some('/')) => {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
            }
            ('/', Some('*')) => {
                i += 2;
                while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                    i += 1;
                }
                i += 2;
            }
            ('\'', _) if next == Some('\\') || chars.get(i + 2) == Some(&'\'') => {
                i += 1;
                while i < chars.len() && chars[i] != '\'' {
                    if chars[i] == '\\' {
                        i += 1;
                    }
                    i += 1;
                }
                i += 1;
                out.push_str("' '");
            }
            ('"', _) => {
                i += 1;
                while i < chars.len() && chars[i] != '"' {
                    if chars[i] == '\\' {
                        i += 1;
                    }
                    i += 1;
                }
                i += 1;
                out.push_str("\"\"");
            }
            (c, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

/// The `format!` calls that hold two or more `tr(` calls, counted per file under `src/` (folders too; unit tests left out).
fn pieced() -> BTreeMap<String, usize> {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut counts = BTreeMap::new();
    let mut folders = vec![src.clone()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            if path.extension().is_none_or(|e| e != "rs") || path.file_name().is_some_and(|n| n == "tests.rs") {
                continue;
            }
            let source = std::fs::read_to_string(&path).unwrap();
            let code = code_only(source.split("\n#[cfg(test)]").next().unwrap_or(&source));
            let bytes = code.as_bytes();
            let mut found = 0;
            for (start, _) in code.match_indices("format!(") {
                let (mut depth, mut end) = (0usize, start + "format!".len());
                for (i, b) in bytes.iter().enumerate().skip(end) {
                    match b {
                        b'(' | b'[' | b'{' => depth += 1,
                        b')' | b']' | b'}' => depth -= 1,
                        _ => {}
                    }
                    if depth == 0 {
                        end = i;
                        break;
                    }
                }
                let body = &code[start + "format!(".len()..end];
                let calls = body.match_indices("tr(").filter(|(at, _)| !body[..*at].ends_with(|c: char| c.is_alphanumeric() || c == '_')).count();
                if calls >= 2 {
                    found += 1;
                }
            }
            if found > 0 {
                let name = path.strip_prefix(&src).unwrap().to_string_lossy().replace('\\', "/");
                counts.insert(name, found);
            }
        }
    }
    counts
}

#[test]
fn sentences_pieced_from_tr_with_format_only_get_fewer() {
    let now = pieced();
    let listed: BTreeMap<String, usize> = PIECED.iter().map(|(file, n)| ((*file).to_owned(), *n)).collect();
    let mut wrong = Vec::new();
    for (file, n) in &now {
        match listed.get(file) {
            None => wrong.push(format!("{file}: {n} new `format!` joining `tr()` pieces; write each as one sentence with `tf`")),
            Some(&was) if *n > was => wrong.push(format!("{file}: {n} `format!` joining `tr()` pieces, more than the {was} listed; use `tf`")),
            Some(&was) if *n < was => wrong.push(format!("{file}: {n} now, fewer than the {was} listed: lower its line in PIECED")),
            Some(_) => {}
        }
    }
    for file in listed.keys().filter(|f| !now.contains_key(*f)) {
        wrong.push(format!("{file}: none left: take its line out of PIECED"));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn the_pieced_check_counts_only_code() {
    let code = code_only("let a = format!(\"{} {}\", tr(\"x\"), tr(\"y\")); // format!(tr(tr(\n let b = \"tr(\";");
    assert_eq!(code.matches("tr(").count(), 2);
}
