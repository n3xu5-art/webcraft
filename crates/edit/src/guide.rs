//! The site guide (`docs/design.md` §14.6): a short plain-language Markdown file written from the site alone, so it
//! never goes stale. It says what the site is, what the client may change and what is locked, the brand's colours
//! and fonts, who to ask, the designer's note, how to publish, and what the client's Claude should and should not
//! do. "Hand over…" writes it beside the site file; the MCP server serves it as the resource `webcraft://site-guide`
//! and the tool `site_guide`.
//!
//! The words about a part of the page (its kind, its label, whether it may be changed) are here too, so the guide
//! and the agent tools say the same thing the same way. Everything that came from the site (names, titles, text) is
//! flattened to one short plain line first, so a page title or a layer name can't add headings or links to the guide.

use webcraft_model::{Element, HostRef, Role, ServedPart, Site, Tag};

/// The file name the guide is written under, beside the `.webcraft` file.
pub const GUIDE_FILE: &str = "SITE-GUIDE.md";

/// The resource URI the MCP server serves the guide as.
pub const GUIDE_URI: &str = "webcraft://site-guide";

/// The first line of every guide WebCraft writes. A file called `SITE-GUIDE.md` that doesn't hold it was not written by
/// WebCraft, and "Hand over…" does not replace it.
pub const GUIDE_MARK: &str = "<!-- Written by WebCraft from the site file. Handing the site over again rewrites this file. -->";

/// Whether a file already called `SITE-GUIDE.md`, holding `existing`, is WebCraft's own and may be replaced.
pub fn may_replace(existing: &str) -> bool {
    existing.lines().next().is_some_and(|first| first.trim() == GUIDE_MARK)
}

/// What the client may do with a part of the page right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// Anything: nothing is protected, or the site has not been handed over.
    Anything,
    /// Its words, pictures and links, and nothing about how it looks or is laid out.
    WordsAndPictures,
    /// Nothing.
    Nothing,
}

impl Change {
    /// The name an agent tool reports.
    pub fn name(self) -> &'static str {
        match self {
            Change::Anything => "anything",
            Change::WordsAndPictures => "words_and_pictures",
            Change::Nothing => "nothing",
        }
    }
}

/// What may be changed about `el` in `site` right now: with the handover off, anything.
pub fn change_of(site: &Site, el: &Element) -> Change {
    if !site.handover {
        return Change::Anything;
    }
    match el.role {
        Role::Free => Change::Anything,
        Role::Content => Change::WordsAndPictures,
        Role::Locked => Change::Nothing,
    }
}

/// What kind of thing `tag` is, in a word a client knows.
pub fn kind_word(tag: &Tag) -> &'static str {
    match tag {
        Tag::Header => "header",
        Tag::Nav => "menu",
        Tag::Main => "main part",
        Tag::Section | Tag::Article | Tag::Aside | Tag::Div => "section",
        Tag::Footer => "footer",
        Tag::Heading(_) => "heading",
        Tag::P => "paragraph",
        Tag::Ul | Tag::Ol => "list",
        Tag::Li => "list item",
        Tag::A { .. } => "link",
        Tag::Button => "button",
        Tag::ModeSwitch { .. } => "light and dark switch",
        Tag::Img { .. } => "picture",
        Tag::Figure => "figure",
        Tag::Figcaption => "caption",
        Tag::Blockquote => "quotation",
        Tag::Table => "table",
        Tag::Caption => "table caption",
        Tag::Thead | Tag::Tbody | Tag::Tr => "table part",
        Tag::Th { .. } | Tag::Td => "table cell",
        Tag::Details => "disclosure",
        Tag::Summary => "disclosure label",
        Tag::Form { .. } => "form",
        Tag::Label { .. } => "label",
        Tag::Input { .. } | Tag::Textarea { .. } | Tag::Select { .. } => "form field",
        Tag::SelectOption { .. } => "choice",
        Tag::Submit => "send button",
        Tag::SignOut => "sign-out button",
        Tag::Video { .. } => "video",
        Tag::Markdown { .. } => "Markdown text",
        Tag::Media { kind: webcraft_model::MediaKind::Audio, .. } => "audio",
        Tag::Media { kind: webcraft_model::MediaKind::Video, .. } => "video file",
        Tag::Carousel => "carousel",
        Tag::MonthGrid { .. } => "month grid",
        Tag::Served { part: ServedPart::SignIn } => "sign-in part",
        Tag::Served { part: ServedPart::SignUp } => "sign-up part",
        Tag::Served { part: ServedPart::Recover } => "part to get an account back",
        Tag::Served { part: ServedPart::Password } => "part to change a password",
        Tag::Served { part: ServedPart::RecoveryCode } => "part for a new recovery code",
        Tag::Served { part: ServedPart::Sessions } => "list of where a person is signed in",
        Tag::Served { part: ServedPart::Sealed } => "part that says a form is sealed",
        Tag::Served { part: ServedPart::SealedKeys } => "part that says a form is sealed, with its keys",
        Tag::Served { part: ServedPart::Canary } => "part that says when the operator signed the canary",
        Tag::Island { .. } => "piece of code",
        Tag::Hole { .. } => "value from the site's data",
        Tag::Total { .. } => "total",
        Tag::Repeat { .. } => "repeated section",
    }
}

/// `text` as one short plain line: control characters and line breaks become spaces, runs of spaces become one, the
/// characters Markdown acts on in a line (backticks, angle brackets, backslashes) are dropped, and a long one is cut.
pub fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut space = true;
    for c in text.chars() {
        if matches!(c, '`' | '<' | '>' | '\\') {
            continue;
        }
        if c.is_whitespace() || c.is_control() {
            if !space {
                out.push(' ');
                space = true;
            }
            continue;
        }
        out.push(c);
        space = false;
    }
    out.trim_end().to_owned()
}

/// How the guide and the tools call `el`: its layer name and its kind ("Hero section"; "Opening hours paragraph"), or
/// its kind and the start of its words when it has no name ("paragraph starting “Open daily”").
pub fn label(el: &Element) -> String {
    let kind = kind_word(&el.tag);
    let name = plain(&el.name);
    if !name.is_empty() {
        return if name.to_lowercase().contains(kind) { name } else { format!("{name} {kind}") };
    }
    let words = plain(el.text.as_deref().unwrap_or_default());
    if words.is_empty() {
        return format!("unnamed {kind}");
    }
    let start: String = words.chars().take(30).collect();
    let more = if words.chars().count() > 30 { "…" } else { "" };
    format!("{kind} starting “{}{more}”", start.trim_end())
}

/// The sentence for what the client may do with a protected part, as the guide lists it.
fn may_item(el: &Element, with_inside: bool) -> String {
    let label = label(el);
    match &el.tag {
        Tag::Img { .. } => format!("the picture and its description of the {label}"),
        Tag::A { .. } => format!("the words and the address of the {label}"),
        _ if with_inside => format!("the words and pictures of the {label}"),
        _ => format!("the words of the {label}"),
    }
}

/// The items of one page: the top of each run of parts that share one setting, in the page's order. Iterative, with its
/// own stack, so a page nested deeper than the export allows can't overflow it.
fn regions(body: &[Element], role: Role) -> Vec<String> {
    let mut items = Vec::new();
    let mut stack: Vec<(&Element, Option<Role>)> = body.iter().rev().map(|e| (e, None)).collect();
    while let Some((el, parent)) = stack.pop() {
        if el.role == role && parent != Some(role) {
            let with_inside = el.children.iter().any(|c| c.role == role);
            items.push(match role {
                Role::Locked if with_inside => format!("the {} and what is inside it", label(el)),
                Role::Locked => format!("the {}", label(el)),
                _ => may_item(el, with_inside),
            });
        }
        stack.extend(el.children.iter().rev().map(|c| (c, Some(el.role))));
    }
    items
}

/// Whether anything on the site is protected: an element or a colour with a role.
fn has_protection(site: &Site) -> bool {
    site.tokens.iter().any(|t| !t.role.is_free())
        || site.pages.iter().any(|p| !regions(&p.body, Role::Locked).is_empty() || !regions(&p.body, Role::Content).is_empty())
}

fn bullets(out: &mut String, items: &[String]) {
    for item in items {
        out.push_str("- ");
        out.push_str(item);
        out.push('\n');
    }
}

/// How the connected host is said in words. Nothing secret or personal: no account, no folder path.
fn host_words(host: &HostRef) -> String {
    match host {
        HostRef::Folder { .. } => "a folder on the designer's computer".to_owned(),
        HostRef::Sftp { .. } => "a server the designer signs in to over SFTP".to_owned(),
        HostRef::WebDav { .. } => "a WebDAV folder on a web server".to_owned(),
        HostRef::S3 { .. } => "a storage bucket".to_owned(),
        HostRef::GitHub { .. } => "a branch of a GitHub repository that GitHub Pages serves".to_owned(),
        HostRef::Forgejo { .. } => "a branch of a repository on a Forgejo or Gitea server".to_owned(),
        HostRef::Netlify { .. } => "a Netlify site".to_owned(),
        HostRef::N3xu5 { .. } => "a member site on n3xu5, where an owner makes a draft live".to_owned(),
        HostRef::Cloudflare { worker, .. } => format!("Cloudflare, as the site called {}", plain(worker)),
    }
}

/// The common languages, by the first part of their tag. A tag not in the table is said as a tag.
const LANGUAGES: &[(&str, &str)] = &[
    ("ar", "Arabic"),
    ("bn", "Bengali"),
    ("cs", "Czech"),
    ("da", "Danish"),
    ("de", "German"),
    ("el", "Greek"),
    ("en", "English"),
    ("es", "Spanish"),
    ("fa", "Persian"),
    ("fi", "Finnish"),
    ("fr", "French"),
    ("he", "Hebrew"),
    ("hi", "Hindi"),
    ("hu", "Hungarian"),
    ("id", "Indonesian"),
    ("it", "Italian"),
    ("ja", "Japanese"),
    ("ko", "Korean"),
    ("nl", "Dutch"),
    ("no", "Norwegian"),
    ("pl", "Polish"),
    ("pt", "Portuguese"),
    ("ro", "Romanian"),
    ("ru", "Russian"),
    ("sv", "Swedish"),
    ("th", "Thai"),
    ("tr", "Turkish"),
    ("uk", "Ukrainian"),
    ("vi", "Vietnamese"),
    ("zh", "Chinese"),
];

/// The site's language in words: "English" for `en`, "English (tagged en-GB)" for a regional tag, and for one not in the
/// table, "the language tagged xx".
fn language_words(tag: &str) -> String {
    let tag = plain(tag);
    let first = tag.split(['-', '_']).next().unwrap_or("").to_ascii_lowercase();
    match LANGUAGES.iter().find(|(code, _)| *code == first) {
        Some((_, name)) if tag.eq_ignore_ascii_case(&first) => (*name).to_owned(),
        Some((_, name)) => format!("{name} (tagged {tag})"),
        None => format!("the language tagged {tag}"),
    }
}

/// The guide for `site`, as Markdown. It reads the site alone: the same site always gives the same guide.
pub fn site_guide(site: &Site) -> String {
    let name = plain(&site.name);
    let ask = site.designer.as_deref().map(plain).filter(|a| !a.is_empty());
    let ask_words = ask.clone().unwrap_or_else(|| "the person who made the site".to_owned());
    let mut out = String::new();
    out.push_str(GUIDE_MARK);
    out.push_str("\n\n");
    out.push_str(&format!("# {name}: guide to this site\n\n"));
    out.push_str(
        "WebCraft wrote this from the site itself, so it matches the site as it was when it was handed over. If it ever disagrees with \
         what WebCraft's tools tell you, trust the tools and tell the person.\n\n",
    );

    out.push_str("## What this site is\n\n");
    let pages = site.pages.len();
    out.push_str(&format!(
        "{name} is a website of {pages} {}, written in {}. The pages are:\n\n",
        if pages == 1 { "page" } else { "pages" },
        language_words(&site.lang)
    ));
    for page in &site.pages {
        out.push_str(&format!("- {} (the file {}.html)\n", plain(&page.title), plain(&page.slug)));
    }
    out.push('\n');

    out.push_str("## What you may change\n\n");
    if !site.handover {
        out.push_str("This site has not been handed over, so nothing in it is locked.\n\n");
    } else if !has_protection(site) {
        out.push_str("Everything on this site may be changed.\n\n");
    } else {
        out.push_str(
            "You may change the words, pictures and links in the parts listed here, and nothing about how they look or are laid out. \
             Anything not listed here or under \"What is locked\" may be changed freely, but nothing can be added to, taken out of or \
             moved around inside a part that is listed.\n\n",
        );
        let mut any = false;
        for page in &site.pages {
            let items = regions(&page.body, Role::Content);
            if items.is_empty() {
                continue;
            }
            any = true;
            out.push_str(&format!("On {}:\n\n", plain(&page.title)));
            bullets(&mut out, &items);
            out.push('\n');
        }
        if !any {
            out.push_str("No part has been set to words and pictures only.\n\n");
        }
    }

    out.push_str("## What is locked\n\n");
    if !site.handover {
        out.push_str("Nothing yet.\n\n");
    } else {
        let mut any = false;
        for page in &site.pages {
            let items = regions(&page.body, Role::Locked);
            if items.is_empty() {
                continue;
            }
            any = true;
            out.push_str(&format!("On {}:\n\n", plain(&page.title)));
            bullets(&mut out, &items);
            out.push('\n');
        }
        let colours: Vec<String> = site.tokens.iter().filter(|t| !t.role.is_free()).map(|t| format!("the colour {}", plain(&t.name))).collect();
        if !colours.is_empty() {
            any = true;
            out.push_str("Colours:\n\n");
            bullets(&mut out, &colours);
            out.push('\n');
        }
        if !any {
            out.push_str("No part of a page is locked.\n\n");
        }
        out.push_str(
            "Always locked once a site is handed over: the page's colours and type, how the site changes with the width of the screen, and \
             any code. Who may change what is the designer's to decide.\n\n",
        );
    }

    out.push_str("## The brand\n\n");
    if site.tokens.is_empty() {
        out.push_str("The site has no named colours.\n\n");
    } else {
        out.push_str("Colours:\n\n");
        let colours: Vec<String> = site
            .tokens
            .iter()
            .map(|t| {
                let dark = t.dark.as_ref().map_or(String::new(), |d| format!(", {} in dark mode", d.hex()));
                let locked = if site.handover && !t.role.is_free() { " (locked)" } else { "" };
                format!("{}: {}{dark}{locked}", plain(&t.name), t.light.hex())
            })
            .collect();
        bullets(&mut out, &colours);
        out.push('\n');
    }
    if site.fonts.is_empty() {
        out.push_str("The site has no named fonts.\n\n");
    } else {
        out.push_str("Fonts:\n\n");
        let fonts: Vec<String> = site
            .fonts
            .iter()
            .map(|f| {
                let families = f.families.iter().map(|x| plain(x)).filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ");
                if families.is_empty() { plain(&f.name) } else { format!("{}: {families}", plain(&f.name)) }
            })
            .collect();
        bullets(&mut out, &fonts);
        out.push('\n');
    }

    out.push_str("## Who to ask\n\n");
    out.push_str(&format!("For anything this guide says is locked, or anything you are unsure about, ask {ask_words}.\n\n"));

    if let Some(note) = site.handover_note.as_deref().filter(|n| !n.trim().is_empty()) {
        out.push_str("## A note from the designer\n\n");
        for line in note.lines() {
            let line: String = line.chars().filter(|c| !c.is_control() || *c == '\t').collect();
            out.push_str(&format!("> {}\n", line.trim_end()));
        }
        out.push('\n');
    }

    out.push_str("## How to publish\n\n");
    match &site.host {
        Some(host) => out.push_str(&format!("The site is published to {}. ", host_words(host))),
        None => out.push_str("No place to publish is connected yet, so ask the designer to connect one. "),
    }
    out.push_str(
        "Every change is made as a draft first: a private page that shows the site as it would be. You approve every change before it goes \
         live, in the WebCraft window, and an older version can be put back the same way.\n\n",
    );

    out.push_str("## For Claude\n\n");
    out.push_str(
        "You are helping a person keep this site up. Use WebCraft's tools, and nothing else, to read and change it.\n\n\
         1. Read this guide first, then call `pages` to see the site, or `find` to look for words.\n\
         2. Change only what this guide allows. `change_text`, `replace_picture` and `add_section_like` do the usual jobs, and the person \
         sees each change in the WebCraft window and can undo it.\n\
         3. If a change is refused, say what the refusal says, and suggest asking the designer. Never try to unlock a part or to get round a \
         lock another way.\n\
         4. Always make a draft with `make_draft` and give the person its link. Then call `ask_to_publish`: it only asks, and the person \
         decides in the window. You can't approve a change yourself, and you can't put an older version back; `ask_to_put_back` only asks.\n\
         5. Say what you did in plain words, without code.\n",
    );
    out
}

/// What a designer has set aside, page by page, as the Hand over… dialog lists it before the site is handed over.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Protected {
    /// For each page with any: its title and what stays changeable (words and pictures only).
    pub changeable: Vec<(String, Vec<String>)>,
    /// For each page with any: its title and what is locked.
    pub locked: Vec<(String, Vec<String>)>,
    /// The locked or words-only colours.
    pub colours: Vec<String>,
}

/// What `site` protects, whether or not it is handed over yet.
pub fn protected(site: &Site) -> Protected {
    let mut out = Protected::default();
    for page in &site.pages {
        let title = plain(&page.title);
        let content = regions(&page.body, Role::Content);
        if !content.is_empty() {
            out.changeable.push((title.clone(), content));
        }
        let locked = regions(&page.body, Role::Locked);
        if !locked.is_empty() {
            out.locked.push((title, locked));
        }
    }
    out.colours = site.tokens.iter().filter(|t| !t.role.is_free()).map(|t| plain(&t.name)).collect();
    out
}
